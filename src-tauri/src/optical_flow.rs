//! Optical flow between two images on the GPU (Plan item 108): the part of upstream's
//! `video/engine/flow.rs` (`19c99d4c`) that Photo Merge uses, through `merge/flow.rs` (HDR
//! deghosting, Burst Denoise) and `merge/burst/shutter.rs` (Long Exposure's Smooth Motion). The
//! fork has no video engine, so upstream's video stages of that file (links, carries, chains,
//! frame interpolation) stay out until a fork feature needs them; their shader,
//! `shaders/optical_flow.wgsl`, is upstream's unchanged.

use crate::gpu_compute::{Bind, ComputeEncoder, Grid, Group, Out, Slot, Tex};
use std::sync::Arc;

const BASE_LONGEST: f32 = 960.0;
const MIN_LEVEL_SIDE: u32 = 16;
const PATCH: u32 = 8;
const STRIDE: u32 = 4;
const RIDGE: f32 = 1.0e-5;
const FINE_ITERATIONS: f32 = 8.0;
const COARSE_ITERATIONS: f32 = 6.0;

/// `Params` of `optical_flow.wgsl`.
#[repr(C)]
#[derive(Debug, Default, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params {
    pub grid: Grid,
    pub values: [[f32; 4]; 2],
    pub modes: [u32; 4],
    /// A steadied camera's motion, which only upstream's video uses.
    pub steady: [[f32; 4]; 4],
}

impl Params {
    pub fn new(size: (u32, u32)) -> Self {
        Self {
            grid: Grid::new(size),
            ..Default::default()
        }
    }
}

fn dispatch(enc: &mut ComputeEncoder, entry: &str, params: Params, out: Out, bind: Bind) {
    let size = (params.grid.dst[0], params.grid.dst[1]);
    enc.run(Group::Flow, entry, &params, size, out, bind);
}

fn run(
    enc: &mut ComputeEncoder,
    entry: &str,
    params: Params,
    inputs: &[&wgpu::TextureView],
    out: Out,
) {
    dispatch(enc, entry, params, out, Bind::reading(inputs));
}

/// The size of an image fitted within `longest`, never enlarged.
pub fn fitted((width, height): (u32, u32), longest: f32) -> (u32, u32) {
    let scale = (longest / width.max(height) as f32).min(1.0);
    let side = |value: u32| ((value as f32 * scale).round() as u32).max(PATCH);
    (side(width), side(height))
}

/// The size the flow is estimated at: the image fitted within `BASE_LONGEST`.
pub fn base_size(size: (u32, u32)) -> (u32, u32) {
    fitted(size, BASE_LONGEST)
}

fn patches(side: u32) -> u32 {
    side.saturating_sub(PATCH).div_ceil(STRIDE) + 1
}

struct Pyramid {
    levels: Vec<(Slot, Slot)>,
}

fn pyramid(enc: &mut ComputeEncoder, frame: &Slot) -> Pyramid {
    let mut size = base_size(frame.size);
    let mut luma = enc.texture("Flow Luma", size, wgpu::TextureFormat::R32Float);
    run(
        enc,
        "fl_luma",
        Params {
            grid: Grid::new(size).with_src(frame.size),
            ..Default::default()
        },
        &[&frame.view],
        Out::R32(&luma.view),
    );
    let mut levels = Vec::new();
    loop {
        let gradient = enc.texture("Flow Gradient", size, wgpu::TextureFormat::Rgba32Float);
        run(
            enc,
            "fl_grad",
            Params::new(size),
            &[&luma.view],
            Out::F32(&gradient.view),
        );
        let next = (size.0.div_ceil(2), size.1.div_ceil(2));
        let coarser = (next.0.min(next.1) >= MIN_LEVEL_SIDE).then(|| {
            let down = enc.texture("Flow Luma", next, wgpu::TextureFormat::R32Float);
            run(
                enc,
                "fl_down",
                Params::new(next),
                &[&luma.view],
                Out::R32(&down.view),
            );
            down
        });
        levels.push((luma.detach(), gradient.detach()));
        match coarser {
            Some(down) => {
                luma = down;
                size = next;
            }
            None => break,
        }
    }
    Pyramid { levels }
}

fn pair_flow(enc: &mut ComputeEncoder, from: &Pyramid, to: &Pyramid) -> Slot {
    let mut dense: Option<Tex> = None;
    let coarsest = from.levels.len() - 1;
    for level in (0..from.levels.len()).rev() {
        let (from_luma, from_gradient) = &from.levels[level];
        let (to_luma, to_gradient) = &to.levels[level];
        let size = from_gradient.size;
        let grid = (2 * patches(size.0), patches(size.1));
        let iterations = if level == 0 {
            FINE_ITERATIONS
        } else {
            COARSE_ITERATIONS
        };
        let found = enc.texture("Flow Patches", grid, wgpu::TextureFormat::Rgba32Float);
        let mut inputs = vec![
            &from_gradient.view,
            &to_luma.view,
            &to_gradient.view,
            &from_luma.view,
        ];
        inputs.extend(dense.as_ref().map(|tex| &tex.view));
        dispatch(
            enc,
            "fl_patch",
            Params {
                grid: Grid {
                    radius: STRIDE,
                    ..Grid::new(grid)
                },
                values: [[RIDGE, iterations, 0.0, 0.0], [0.0; 4]],
                modes: [(level != coarsest) as u32, 0, 0, 0],
                ..Default::default()
            },
            Out::F32(&found.view),
            Bind::reading(&inputs).with_groups(grid),
        );
        let pair = (2 * size.0, size.1);
        let next = enc.texture("Flow Dense", pair, wgpu::TextureFormat::Rgba32Float);
        run(
            enc,
            "fl_densify",
            Params {
                grid: Grid {
                    radius: STRIDE,
                    ..Grid::new(pair)
                },
                ..Default::default()
            },
            &[
                &from_gradient.view,
                &to_luma.view,
                &to_gradient.view,
                &from_luma.view,
                &found.view,
            ],
            Out::F32(&next.view),
        );
        dense = Some(next);
    }
    dense
        .map(Tex::detach)
        .expect("pyramids have at least one level")
}

/// An image in `IMAGE_FORMAT` or `F32X4`, with a key naming it in a `FlowCache`.
#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub key: u64,
    pub slot: &'a Slot,
}

/// The flow from one frame to another: forward vectors on the left half of `field` and
/// backward ones on the right, at `base_size`.
pub struct Flow {
    pub field: Slot,
}

/// The pyramids and flows already built, by frame key.
#[derive(Default)]
pub struct FlowCache {
    pyramids: Vec<(u64, Arc<Pyramid>)>,
    pairs: Vec<([u64; 2], Slot)>,
}

impl FlowCache {
    fn pyramid(&mut self, enc: &mut ComputeEncoder, frame: Frame) -> Arc<Pyramid> {
        if let Some((_, found)) = self.pyramids.iter().find(|(at, _)| *at == frame.key) {
            return Arc::clone(found);
        }
        let built = Arc::new(pyramid(enc, frame.slot));
        self.pyramids.push((frame.key, Arc::clone(&built)));
        built
    }

    /// The finest brightness gradient of `frame`, at `base_size`.
    pub fn gradient(&mut self, enc: &mut ComputeEncoder, frame: Frame) -> Slot {
        self.pyramid(enc, frame).levels[0].1.clone()
    }

    pub fn between(&mut self, enc: &mut ComputeEncoder, from: Frame, to: Frame) -> Flow {
        let keys = [from.key, to.key];
        if let Some((_, found)) = self.pairs.iter().find(|(at, _)| *at == keys) {
            return Flow {
                field: found.clone(),
            };
        }
        let from_pyramid = self.pyramid(enc, from);
        let to_pyramid = self.pyramid(enc, to);
        let field = pair_flow(enc, &from_pyramid, &to_pyramid);
        self.pairs.push((keys, field.clone()));
        Flow { field }
    }
}
