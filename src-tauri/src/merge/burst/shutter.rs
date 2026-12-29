//! Smooth Motion's blur (Plan item 108): a frame smeared along its motion to the frames before
//! and after it, as if the shutter had stayed open for the whole time between frames. From
//! upstream's `video/engine/shutter.rs` (`19c99d4c`) without its video parts: the frames follow
//! each other at an even pace, the exposure is always the full interval, and nothing steadies the
//! camera (`merge/burst` has aligned the frames already).

use crate::gpu_compute::{self, Bind, ComputeEncoder, F32X4, Grid, Group, IMAGE_FORMAT, Out};
use crate::gpu_compute::{Slot, Tex};
use crate::image_processing::GpuContext;
use crate::motion_blur::shutter_blur;
use crate::optical_flow::{FlowCache, Frame, Params, base_size, fitted};

const SELECT_LONGEST: f32 = 2048.0;
const FAR_CANDIDATE: u32 = 4;
const FRONT_REACH: f32 = 0.06;
const RESPONSE_REFERENCE: f32 = 1.0 / 480.0;
const TRUST_NOISE: f32 = 1.0e-3;
const FILL_GAIN: f32 = 4.0;
const FILL_SIDE: u32 = 4;
const AGREEMENT_BYTES: u64 = 16;

const PREVIOUS_KEY: u64 = 0;
const CURRENT_KEY: u64 = 1;
const NEXT_KEY: u64 = 2;

/// How far each pixel moves while the shutter is open, for `motion_blur::shutter_blur`.
struct Field {
    blur: Tex,
    front: Tex,
}

fn dispatch(enc: &mut ComputeEncoder, entry: &str, params: Params, out: Out, bind: Bind) {
    let size = (params.grid.dst[0], params.grid.dst[1]);
    enc.run(Group::Shutter, entry, &params, size, out, bind);
}

/// How well the flow to the next (`ahead`) and the previous frame (`behind`) agrees with the
/// flow back, counted for the stages that weigh the two.
fn agreement(enc: &mut ComputeEncoder, pairs: [Option<&Slot>; 2]) -> wgpu::Buffer {
    let counts = enc.scratch("Flow Agreement", AGREEMENT_BYTES);
    for (side, pair) in pairs.into_iter().enumerate() {
        let Some(pair) = pair else {
            continue;
        };
        dispatch(
            enc,
            "fl_agree",
            Params {
                modes: [side as u32, 0, 0, 0],
                ..Params::new((pair.size.0 / 2, pair.size.1))
            },
            Out::None,
            Bind::reading(&[&pair.view]).with_scratch(&counts),
        );
    }
    counts
}

/// `steps` with the motion of areas without structure filled in from around them.
fn trusted(enc: &mut ComputeEncoder, steps: &Tex, gradient: &Slot) -> Tex {
    let size = steps.size;
    let trust = enc.texture("Flow Trust", size, F32X4);
    dispatch(
        enc,
        "fl_trust",
        Params {
            values: [[TRUST_NOISE, 0.0, 0.0, 0.0], [0.0; 4]],
            ..Params::new(size)
        },
        Out::F32(&trust.view),
        Bind::reading(&[&steps.view, &gradient.view]),
    );
    let mut levels = vec![trust];
    loop {
        let finest = &levels[levels.len() - 1];
        let next = (finest.size.0.div_ceil(2), finest.size.1.div_ceil(2));
        if next.0.min(next.1) < FILL_SIDE {
            break;
        }
        let pulled = enc.texture("Flow Pull", next, F32X4);
        dispatch(
            enc,
            "fl_pull",
            Params::new(next),
            Out::F32(&pulled.view),
            Bind::reading(&[&finest.view]),
        );
        levels.push(pulled);
    }
    let mut coarse: Option<Tex> = None;
    for (index, level) in levels.iter().enumerate().rev() {
        let pushed = enc.texture("Flow Push", level.size, F32X4);
        dispatch(
            enc,
            "fl_push",
            Params {
                values: [[0.0, FILL_GAIN, 0.0, 0.0], [0.0; 4]],
                modes: [coarse.is_some() as u32, (index == 0) as u32, 0, 0],
                ..Params::new(level.size)
            },
            Out::F32(&pushed.view),
            Bind::reading(&[
                &level.view,
                &coarse.as_ref().unwrap_or(level).view,
                &steps.view,
            ]),
        );
        coarse = Some(pushed);
    }
    coarse.expect("the fill has at least one level")
}

/// The motion of `current`, from its flows with the frames around it (`behind`, `ahead`).
fn field(
    enc: &mut ComputeEncoder,
    current: &Slot,
    gradient: &Slot,
    [previous, next]: [Option<&Slot>; 2],
    [behind, ahead]: [Option<&Slot>; 2],
) -> Field {
    let base = base_size(current.size);
    let ratio = current.size.0 as f32 / base.0 as f32;
    let longest = base.0.max(base.1) as f32;
    let response = RESPONSE_REFERENCE * longest;
    let rate = |flow: Option<&Slot>| if flow.is_some() { 1.0 } else { 0.0 };
    let (back_rate, ahead_rate) = (rate(behind), rate(ahead));
    let modes = [ahead.is_some() as u32, behind.is_some() as u32, 0, 0];
    let dummy = &current.view;
    let counts = agreement(enc, [ahead, behind]);

    let measured = enc.texture("Flow Field", base, F32X4);
    dispatch(
        enc,
        "fl_field",
        Params {
            values: [[ahead_rate, back_rate, 0.0, 0.0], [0.0; 4]],
            modes,
            ..Params::new(base)
        },
        Out::F32(&measured.view),
        Bind::reading(&[
            ahead.map_or(dummy, |slot| &slot.view),
            behind.map_or(dummy, |slot| &slot.view),
        ])
        .with_scratch(&counts),
    );
    let steps = trusted(enc, &measured, gradient);
    let front = enc.texture("Flow Front", base, IMAGE_FORMAT);
    dispatch(
        enc,
        "fl_front",
        Params {
            values: [[ratio, FRONT_REACH * longest, 0.0, response], [0.0; 4]],
            modes,
            ..Params::new(base)
        },
        Out::F16(&front.view),
        Bind::reading(&[&steps.view]).with_scratch(&counts),
    );

    let size = fitted(current.size, SELECT_LONGEST);
    let select = Params {
        grid: Grid {
            radius: FAR_CANDIDATE,
            ..Grid::new(size)
        },
        values: [
            [ratio, ratio * ahead_rate, ratio * back_rate, response],
            [current.size.0 as f32 / size.0 as f32, 0.0, 0.0, 0.0],
        ],
        modes,
        ..Default::default()
    };
    let selected = enc.texture("Flow Selected", size, IMAGE_FORMAT);
    dispatch(
        enc,
        "fl_select",
        select,
        Out::F16(&selected.view),
        Bind::reading(&[
            &current.view,
            next.map_or(dummy, |slot| &slot.view),
            previous.map_or(dummy, |slot| &slot.view),
            &steps.view,
            &measured.view,
        ])
        .with_scratch(&counts),
    );
    let blur = enc.texture("Flow Blur", size, IMAGE_FORMAT);
    dispatch(
        enc,
        "fl_clean",
        select,
        Out::F16(&blur.view),
        Bind::reading(&[&selected.view, dummy, dummy, &steps.view]).with_scratch(&counts),
    );
    Field { blur, front }
}

/// `current` (display-encoded, `IMAGE_FORMAT`) smeared over the whole time to its neighbours, the
/// frame before and the one after it; at the ends of a burst one of them is missing.
pub fn render(
    context: &GpuContext,
    current: &Slot,
    [previous, next]: [Option<&Slot>; 2],
) -> Result<Slot, String> {
    let pipelines = context.pipelines();
    let motion = pipelines.motion_blur(&context.device);
    gpu_compute::encode(context, |enc| {
        let mut cache = FlowCache::default();
        let centre = Frame {
            key: CURRENT_KEY,
            slot: current,
        };
        let behind = previous.map(|slot| {
            let key = PREVIOUS_KEY;
            cache.between(enc, Frame { key, slot }, centre).field
        });
        let ahead = next.map(|slot| {
            let key = NEXT_KEY;
            cache.between(enc, centre, Frame { key, slot }).field
        });
        let gradient = cache.gradient(enc, centre);
        let Field { blur, front } = field(
            enc,
            current,
            &gradient,
            [previous, next],
            [behind.as_ref(), ahead.as_ref()],
        );
        let views = [0, 1, 2].map(|_| enc.texture("Shutter Blur", current.size, IMAGE_FORMAT));
        shutter_blur(
            motion,
            &context.device,
            &mut enc.encoder,
            &current.view,
            [&blur.view, &front.view],
            [&views[0].view, &views[1].view, &views[2].view],
            current.size,
        );
        let [_, _, output] = views;
        output.detach()
    })
}
