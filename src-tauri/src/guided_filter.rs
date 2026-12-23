//! Upstream's guided filter and tone base (`shaders/guided.wgsl`, upstream `66fa1600`,
//! `9fc41e4a`, `93d60247` and the Furka tone commits up to `30cbd32d`), which Highlights,
//! Shadows, Whites, Blacks, Contrast, Clarity, Structure, Centré's clarity, Dehaze and
//! Sharpening build on. The textures are built once per input texture, at most
//! `GF_SHORT_EDGE` px on the short side, and read by the main shader at the `*_BINDING`
//! slots below.

use wgpu::util::DeviceExt;

use crate::image_processing::{AllAdjustments, GpuContext, MAX_MASKS};

pub(crate) const GF_SHORT_EDGE: u32 = 1080;
const GF_COARSE_DIV: u32 = 4;
const GF_TONAL_RADIUS: f32 = 10.0;
const GF_TONAL_EPS: f32 = 0.25;
const TB_FINE_DIV: u32 = 2;
const TB_FINE_RADIUS: f32 = 8.0;
const TB_FINE_RANGE: f32 = 0.3;
const TB_FINE_ITERATIONS: usize = 3;
const TB_BROAD_DIV: u32 = 8;
const TB_BROAD_RADIUS: f32 = 64.0;
const TB_CLIP_RADIUS: f32 = 48.0;
const HZ_DIV: u32 = 2;
pub(crate) const HZ_PATCH_RADIUS: f32 = 12.0;
pub(crate) const HZ_GF_RADIUS: f32 = 48.0;
const HZ_GF_EPS: f32 = 1.0e-3;
/// Texels of the airlight texture: Dehaze's airlight and scene mean, then the tone stats
/// (`tb_peak`).
const AIRLIGHT_TEXELS: u32 = 3;
const WORKGROUP: u32 = 8;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// `gf_coeffs_texture` in `shader.wgsl`: [`GuidedTextures::coeffs_view`].
pub const GUIDED_COEFFS_BINDING: u32 = 14;
/// `tone_base_texture` in `shader.wgsl`: [`GuidedTextures::tone_base_view`].
pub const TONE_BASE_BINDING: u32 = 15;
/// `haze_texture` in `shader.wgsl`: [`GuidedTextures::haze_view`].
pub const HAZE_BINDING: u32 = 16;
/// `airlight_texture` in `shader.wgsl`: [`GuidedTextures::airlight_view`].
pub const AIRLIGHT_BINDING: u32 = 17;
/// `display_haze_texture` in `shader.wgsl`: [`build_display_haze`]'s result.
pub const DISPLAY_HAZE_BINDING: u32 = 18;
/// Every binding the main shader reads the guided textures at.
pub const GUIDED_BINDINGS: [u32; 4] = [
    GUIDED_COEFFS_BINDING,
    TONE_BASE_BINDING,
    HAZE_BINDING,
    AIRLIGHT_BINDING,
];

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct GfParams {
    radius: u32,
    is_raw: u32,
    eps: f32,
    _pad: f32,
}

/// What a render reads from the guided textures, from least to most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GuidedNeed {
    /// Nothing: the filter is not built and the main shader gets placeholders.
    None,
    /// Only Sharpening's band (`sh_level`, `sh_band`): positive Sharpening on the photo or
    /// a mask, without any slider below.
    SharpenBand,
    /// Everything: a slider built on the tone base or Dehaze is used.
    All,
}

/// The guided filter's textures of one input texture.
pub struct GuidedTextures {
    /// Fine grid: the tonal guided filter's (a, b) of log2 luminance (the local mean is
    /// `a * i + b`), Dehaze's local brightness; then Sharpening's wide band and local level
    /// (`sh_band`). Built for [`GuidedNeed::SharpenBand`] too, with (a, b) left unset.
    pub coeffs_view: wgpu::TextureView,
    /// The rest, built only for [`GuidedNeed::All`].
    tone: Option<ToneViews>,
}

/// [`GuidedTextures`] built for [`GuidedNeed::All`] only.
struct ToneViews {
    /// Fine grid: the tone base (`tb_stamp`).
    tone_base_view: wgpu::TextureView,
    /// Half grid: Dehaze's haze veil (a, b) over its brightness guide (`encode_haze`).
    haze_view: wgpu::TextureView,
    /// `AIRLIGHT_TEXELS` × 1: Dehaze's airlight, the scene mean and the tone stats.
    airlight_view: wgpu::TextureView,
}

impl GuidedTextures {
    /// Whether these textures hold everything `need` reads.
    pub fn covers(&self, need: GuidedNeed) -> bool {
        self.tone.is_some() || need <= GuidedNeed::SharpenBand
    }

    /// The views in the order of [`GUIDED_BINDINGS`], `placeholder` for those not built.
    pub fn views<'a>(
        &'a self,
        placeholder: &'a wgpu::TextureView,
    ) -> [&'a wgpu::TextureView; GUIDED_BINDINGS.len()] {
        match &self.tone {
            Some(tone) => [
                &self.coeffs_view,
                &tone.tone_base_view,
                &tone.haze_view,
                &tone.airlight_view,
            ],
            None => [&self.coeffs_view, placeholder, placeholder, placeholder],
        }
    }
}

pub struct GuidedFilterPipelines {
    bgl: wgpu::BindGroupLayout,
    downsample: wgpu::ComputePipeline,
    box_down: wgpu::ComputePipeline,
    blur_h: wgpu::ComputePipeline,
    blur_v: wgpu::ComputePipeline,
    coeffs: wgpu::ComputePipeline,
    sh_level: wgpu::ComputePipeline,
    sh_band: wgpu::ComputePipeline,
    tb_bilateral: wgpu::ComputePipeline,
    tb_refine: wgpu::ComputePipeline,
    tb_decimate: wgpu::ComputePipeline,
    tb_fit: wgpu::ComputePipeline,
    tb_merge: wgpu::ComputePipeline,
    tb_pack: wgpu::ComputePipeline,
    tb_tone: wgpu::ComputePipeline,
    tb_peak: wgpu::ComputePipeline,
    tb_clip: wgpu::ComputePipeline,
    tb_stamp: wgpu::ComputePipeline,
    hz_downsample: wgpu::ComputePipeline,
    hz_airlight: wgpu::ComputePipeline,
    hz_min_h: wgpu::ComputePipeline,
    hz_min_v: wgpu::ComputePipeline,
    hz_max_h: wgpu::ComputePipeline,
    hz_max_v: wgpu::ComputePipeline,
    hz_coeffs: wgpu::ComputePipeline,
}

impl GuidedFilterPipelines {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Guided Filter Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/guided.wgsl").into()),
        });

        let entry = |binding: u32, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Guided Filter BGL"),
            entries: &[
                entry(0, texture),
                entry(1, texture),
                entry(
                    2,
                    wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: FORMAT,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                ),
                entry(
                    3,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Guided Filter Pipeline Layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };

        Self {
            downsample: pipeline("gf_downsample"),
            box_down: pipeline("gf_box_down"),
            blur_h: pipeline("gf_blur_h"),
            blur_v: pipeline("gf_blur_v"),
            coeffs: pipeline("gf_coeffs"),
            sh_level: pipeline("sh_level"),
            sh_band: pipeline("sh_band"),
            tb_bilateral: pipeline("tb_bilateral"),
            tb_refine: pipeline("tb_refine"),
            tb_decimate: pipeline("tb_decimate"),
            tb_fit: pipeline("tb_fit"),
            tb_merge: pipeline("tb_merge"),
            tb_pack: pipeline("tb_pack"),
            tb_tone: pipeline("tb_tone"),
            tb_peak: pipeline("tb_peak"),
            tb_clip: pipeline("tb_clip"),
            tb_stamp: pipeline("tb_stamp"),
            hz_downsample: pipeline("hz_downsample"),
            hz_airlight: pipeline("hz_airlight"),
            hz_min_h: pipeline("hz_min_h"),
            hz_min_v: pipeline("hz_min_v"),
            hz_max_h: pipeline("hz_max_h"),
            hz_max_v: pipeline("hz_max_v"),
            hz_coeffs: pipeline("hz_coeffs"),
            bgl,
        }
    }

    /// Records `pipeline` over a grid of `size`, reading `src_a` and `src_b` and writing `dst`.
    fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        [src_a, src_b, dst]: [&wgpu::TextureView; 3],
        params: &wgpu::Buffer,
        (width, height): (u32, u32),
    ) {
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Guided Filter BG"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src_a),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src_b),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(dst),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        let mut cpass = encoder.begin_compute_pass(&Default::default());
        cpass.set_pipeline(pipeline);
        cpass.set_bind_group(0, &bind_group, &[]);
        cpass.dispatch_workgroups(width.div_ceil(WORKGROUP), height.div_ceil(WORKGROUP), 1);
    }
}

/// What a render reads from the guided textures. [`GuidedNeed::All`] when a slider built on
/// the tone base or Dehaze is set on the photo or a mask (Highlights, Shadows, Whites,
/// Blacks, Contrast, Clarity, Structure, Dehaze; Centré's clarity on the photo);
/// otherwise [`GuidedNeed::SharpenBand`] when Sharpening is positive on the photo or a mask
/// (negative Sharpening only softens toward the sharpness blur). Photos without either pay
/// nothing (owner 2026-12-03), and sharpened ones only the two sharpening passes.
pub fn need(adjustments: &AllAdjustments) -> GuidedNeed {
    let global = &adjustments.global;
    let masks = &adjustments.mask_adjustments[..(adjustments.mask_count as usize).min(MAX_MASKS)];
    let tone_masks = masks.iter().flat_map(|mask| {
        [
            mask.highlights,
            mask.shadows,
            mask.whites,
            mask.blacks,
            mask.contrast,
            mask.clarity,
            mask.structure,
            mask.dehaze,
        ]
    });
    let tone = [
        global.highlights,
        global.shadows,
        global.whites,
        global.blacks,
        global.contrast,
        global.clarity,
        global.structure,
        global.dehaze,
        global.centré,
    ]
    .into_iter()
    .chain(tone_masks)
    .any(|value| value != 0.0);
    let sharpen = std::iter::once(global.sharpness)
        .chain(masks.iter().map(|mask| mask.sharpness))
        .any(|value| value > 0.0);
    if tone {
        GuidedNeed::All
    } else if sharpen {
        GuidedNeed::SharpenBand
    } else {
        GuidedNeed::None
    }
}

/// The fine grid: the input scaled to at most `GF_SHORT_EDGE` px on the short side, never
/// enlarged. The tone base, Dehaze and their coarser grids divide it further.
fn fine_size(width: u32, height: u32) -> (u32, u32) {
    let short = width.min(height).max(1);
    let k = (GF_SHORT_EDGE as f32 / short as f32).min(1.0);
    (
        ((width as f32 * k).round() as u32).max(1),
        ((height as f32 * k).round() as u32).max(1),
    )
}

/// `size` divided by `div`, rounded up, at least 1 px.
fn divided((width, height): (u32, u32), div: u32) -> (u32, u32) {
    (width.div_ceil(div).max(1), height.div_ceil(div).max(1))
}

/// A blur radius given for a 1080 px short side, scaled to a fine grid whose short side is
/// `fine_short` and divided by `div` (the grid's factor below the fine one).
fn scaled_radius(base_radius: f32, fine_short: u32, div: f32) -> u32 {
    (base_radius * fine_short as f32 / GF_SHORT_EDGE as f32 / div)
        .ceil()
        .max(1.0) as u32
}

/// Builds the guided textures `need` reads of `input` (`width` × `height`; display-encoded
/// unless `is_raw` is 1, as the main shader reads it). `need` must not be
/// [`GuidedNeed::None`].
pub fn build(
    context: &GpuContext,
    pipelines: &GuidedFilterPipelines,
    input: &wgpu::TextureView,
    size: (u32, u32),
    is_raw: u32,
    need: GuidedNeed,
) -> GuidedTextures {
    let textures = build_textures(context, pipelines, input, size, is_raw, need);
    let view = |texture: &wgpu::Texture| texture.create_view(&Default::default());
    GuidedTextures {
        coeffs_view: view(&textures.coeffs),
        tone: textures.tone.map(|tone| ToneViews {
            tone_base_view: view(&tone.tone_base),
            haze_view: view(&tone.haze),
            airlight_view: view(&tone.airlight),
        }),
    }
}

/// [`build`]'s textures.
struct BuiltTextures {
    coeffs: wgpu::Texture,
    tone: Option<ToneTextures>,
}

/// [`BuiltTextures`] built for [`GuidedNeed::All`] only.
struct ToneTextures {
    tone_base: wgpu::Texture,
    haze: wgpu::Texture,
    airlight: wgpu::Texture,
}

/// [`build`]'s passes, in upstream's order (`build_guided_coeffs`, `30cbd32d`); for
/// [`GuidedNeed::SharpenBand`] only the sharpening passes at its end.
fn build_textures(
    context: &GpuContext,
    pipelines: &GuidedFilterPipelines,
    input: &wgpu::TextureView,
    (width, height): (u32, u32),
    is_raw: u32,
    need: GuidedNeed,
) -> BuiltTextures {
    let device = &context.device;
    let fine = fine_size(width, height);
    let fine_short = fine.0.min(fine.1);

    let make_texture = |label: &'static str, size: (u32, u32)| guided_texture(device, label, size);
    let make_view = |label: &'static str, size: (u32, u32)| make_texture(label, size).1;
    let make_params = |base_radius: f32, eps: f32, div: u32| {
        guided_params(device, base_radius, eps, div, fine_short, is_raw)
    };

    let tmp = make_view("GF Ping Pong", fine);
    // The result (`sh_band`); before it, the tone passes' scratch.
    let (coeffs, ab) = make_texture("GF Coeffs", fine);
    let params_tonal = make_params(GF_TONAL_RADIUS, GF_TONAL_EPS, 1);

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Guided Filter Encoder"),
    });
    let mut pass = |pipeline: &wgpu::ComputePipeline,
                    src_a: &wgpu::TextureView,
                    src_b: &wgpu::TextureView,
                    dst: &wgpu::TextureView,
                    params: &wgpu::Buffer,
                    size: (u32, u32)| {
        pipelines.encode(
            device,
            &mut encoder,
            pipeline,
            [src_a, src_b, dst],
            params,
            size,
        );
    };
    let p = pipelines;

    // With the tone passes: the tone textures and the tonal (a, b) `sh_band` keeps.
    let tone_passes = if need == GuidedNeed::All {
        let tone = divided(fine, TB_FINE_DIV);
        let broad = divided(fine, TB_BROAD_DIV);
        let half = haze_grid(width, height);

        let (tone_base, moments) = make_texture("GF Moments / Tone Base", fine);
        let blurred = make_view("GF Tonal Coeffs", fine);
        let tb_luma = make_view("Tone Base Luma", tone);
        let mut tb_ping = make_view("Tone Base Ping", tone);
        let mut tb_pong = make_view("Tone Base Pong", tone);
        let tb_coarse = make_view("Tone Base Coarse", broad);
        let tb_wide = make_view("Tone Base Wide", broad);
        let tb_fit = make_view("Tone Base Fit", broad);
        let (airlight, airlight_view) = make_texture("Haze Airlight", (AIRLIGHT_TEXELS, 1));

        let params_tb_fine = make_params(TB_FINE_RADIUS, TB_FINE_RANGE, TB_FINE_DIV);
        let params_tb_broad = make_params(TB_BROAD_RADIUS, 0.0, TB_BROAD_DIV);
        let params_tb_clip = make_params(TB_CLIP_RADIUS, 0.0, TB_BROAD_DIV);
        let params_hz_patch = make_params(HZ_PATCH_RADIUS, HZ_GF_EPS, HZ_DIV);
        let params_hz_gf = make_params(HZ_GF_RADIUS, HZ_GF_EPS, HZ_DIV);

        // Log2 luminance moments, then the tonal guided filter's (a, b), blurred: Dehaze's
        // local brightness.
        pass(&p.downsample, input, input, &moments, &params_tonal, fine);
        pass(&p.blur_h, &moments, &moments, &tmp, &params_tonal, fine);
        pass(&p.blur_v, &tmp, &tmp, &blurred, &params_tonal, fine);
        pass(&p.coeffs, &blurred, &blurred, &ab, &params_tonal, fine);
        pass(&p.blur_h, &ab, &ab, &tmp, &params_tonal, fine);
        pass(&p.blur_v, &tmp, &tmp, &blurred, &params_tonal, fine);

        let haze = encode_haze(
            device,
            p,
            &mut pass,
            input,
            half,
            &airlight_view,
            [&params_hz_patch, &params_hz_gf],
        );

        // Tone base: a bilateral fine level on the half grid, refined at full grid, its broad
        // fit, tone guide, white level, key and clipped areas, stamped into one texture.
        pass(
            &p.box_down,
            &moments,
            &moments,
            &tb_luma,
            &params_tb_fine,
            tone,
        );
        pass(
            &p.blur_h,
            &tb_luma,
            &tb_luma,
            &tb_ping,
            &params_tb_fine,
            tone,
        );
        pass(
            &p.blur_v,
            &tb_ping,
            &tb_ping,
            &tb_pong,
            &params_tb_fine,
            tone,
        );
        for _ in 0..TB_FINE_ITERATIONS {
            pass(
                &p.tb_bilateral,
                &tb_luma,
                &tb_pong,
                &tb_ping,
                &params_tb_fine,
                tone,
            );
            std::mem::swap(&mut tb_ping, &mut tb_pong);
        }
        pass(
            &p.tb_refine,
            &tb_pong,
            &moments,
            &tmp,
            &params_tb_fine,
            fine,
        );
        pass(
            &p.tb_decimate,
            &tmp,
            &tmp,
            &tb_coarse,
            &params_tb_broad,
            broad,
        );
        pass(&p.box_down, &tmp, &tmp, &tb_wide, &params_tb_broad, broad);
        pass(
            &p.blur_h,
            &tb_wide,
            &tb_wide,
            &tb_fit,
            &params_tb_broad,
            broad,
        );
        pass(
            &p.blur_v,
            &tb_fit,
            &tb_fit,
            &tb_wide,
            &params_tb_broad,
            broad,
        );
        pass(
            &p.tb_fit,
            &tb_wide,
            &tb_wide,
            &tb_fit,
            &params_tb_broad,
            broad,
        );
        pass(
            &p.blur_h,
            &tb_fit,
            &tb_fit,
            &tb_wide,
            &params_tb_broad,
            broad,
        );
        pass(
            &p.blur_v,
            &tb_wide,
            &tb_wide,
            &tb_fit,
            &params_tb_broad,
            broad,
        );
        pass(
            &p.tb_merge,
            &tb_fit,
            &tb_coarse,
            &tb_wide,
            &params_tb_broad,
            broad,
        );
        pass(&p.tb_pack, &tb_wide, &tmp, &ab, &params_tb_broad, fine);
        pass(&p.tb_tone, &tb_fit, &ab, &tmp, &params_tb_broad, fine);
        pass(
            &p.tb_peak,
            &tb_coarse,
            &tb_coarse,
            &airlight_view,
            &params_tb_broad,
            (1, 1),
        );
        pass(
            &p.tb_clip,
            &tb_coarse,
            &airlight_view,
            &tb_wide,
            &params_tb_clip,
            broad,
        );
        pass(
            &p.blur_h,
            &tb_wide,
            &tb_wide,
            &tb_fit,
            &params_tb_clip,
            broad,
        );
        pass(
            &p.blur_v,
            &tb_fit,
            &tb_fit,
            &tb_wide,
            &params_tb_clip,
            broad,
        );
        pass(
            &p.tb_stamp,
            &tmp,
            &tb_wide,
            &moments,
            &params_tb_broad,
            fine,
        );

        Some((
            ToneTextures {
                tone_base,
                haze,
                airlight,
            },
            blurred,
        ))
    } else {
        None
    };

    // Sharpening: the local level (sqrt of linear luminance), then its wide band, stored
    // beside the tonal (a, b) (without the tone passes `sh_band` copies unused values).
    pass(&p.sh_level, input, input, &tmp, &params_tonal, fine);
    let tonal_coeffs = tone_passes.as_ref().map_or(&tmp, |(_, blurred)| blurred);
    pass(&p.sh_band, &tmp, tonal_coeffs, &ab, &params_tonal, fine);

    context.queue.submit(Some(encoder.finish()));
    BuiltTextures {
        coeffs,
        tone: tone_passes.map(|(textures, _)| textures),
    }
}

/// The half grid Dehaze measures its haze on, for a `width` × `height` input.
pub fn haze_grid(width: u32, height: u32) -> (u32, u32) {
    divided(fine_size(width, height), HZ_DIV)
}

/// Dehaze version 2's haze (decision 22): the haze passes on `probe`, the picture before
/// positive Dehaze on the [`haze_grid`] of a `size` input (display-encoded), with the radii
/// of that input. The veil in z, the airlight in w, both in linear display light; read at
/// [`DISPLAY_HAZE_BINDING`].
pub fn build_display_haze(
    context: &GpuContext,
    pipelines: &GuidedFilterPipelines,
    probe: &wgpu::TextureView,
    (width, height): (u32, u32),
) -> wgpu::TextureView {
    let device = &context.device;
    let fine = fine_size(width, height);
    let fine_short = fine.0.min(fine.1);
    let params =
        |base_radius: f32| guided_params(device, base_radius, HZ_GF_EPS, HZ_DIV, fine_short, 0);
    let (patch, blur) = (params(HZ_PATCH_RADIUS), params(HZ_GF_RADIUS));
    let (_, airlight) = guided_texture(device, "Display Haze Airlight", (AIRLIGHT_TEXELS, 1));
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Display Haze Encoder"),
    });
    let mut pass = |pipeline: &wgpu::ComputePipeline,
                    src_a: &wgpu::TextureView,
                    src_b: &wgpu::TextureView,
                    dst: &wgpu::TextureView,
                    params: &wgpu::Buffer,
                    size: (u32, u32)| {
        pipelines.encode(
            device,
            &mut encoder,
            pipeline,
            [src_a, src_b, dst],
            params,
            size,
        );
    };
    let haze = encode_haze(
        device,
        pipelines,
        &mut pass,
        probe,
        haze_grid(width, height),
        &airlight,
        [&patch, &blur],
    );
    context.queue.submit(Some(encoder.finish()));
    haze.create_view(&Default::default())
}

/// Dehaze's haze passes on `input`: the airlight from the brightest dark channel into
/// `airlight` (texels 0 and 1), then on the grid `half` the dark channel's opening and the
/// haze veil, an edge-aware guided filter of it (`hz_coeffs`), returned. `params`: the patch
/// and the blur passes' parameters.
fn encode_haze(
    device: &wgpu::Device,
    p: &GuidedFilterPipelines,
    pass: &mut impl FnMut(
        &wgpu::ComputePipeline,
        &wgpu::TextureView,
        &wgpu::TextureView,
        &wgpu::TextureView,
        &wgpu::Buffer,
        (u32, u32),
    ),
    input: &wgpu::TextureView,
    half: (u32, u32),
    airlight: &wgpu::TextureView,
    [patch, blur]: [&wgpu::Buffer; 2],
) -> wgpu::Texture {
    let half_coarse = divided(half, GF_COARSE_DIV);
    let (_, hz_a) = guided_texture(device, "Haze Ping", half);
    let (_, hz_b) = guided_texture(device, "Haze Pong", half);
    let (_, hz_coarse) = guided_texture(device, "Haze Coarse", half_coarse);
    let (haze, haze_view) = guided_texture(device, "Haze Coeffs", half);
    pass(&p.hz_downsample, input, input, &hz_a, patch, half);
    pass(&p.box_down, &hz_a, &hz_a, &hz_coarse, patch, half_coarse);
    pass(
        &p.hz_airlight,
        &hz_coarse,
        &hz_coarse,
        airlight,
        patch,
        (1, 1),
    );
    pass(&p.hz_min_h, &hz_a, airlight, &hz_b, patch, half);
    pass(&p.hz_min_v, &hz_b, &hz_b, &hz_a, patch, half);
    pass(&p.hz_max_h, &hz_a, &hz_a, &hz_b, patch, half);
    pass(&p.hz_max_v, &hz_b, &hz_b, &hz_a, patch, half);
    pass(&p.blur_h, &hz_a, &hz_a, &hz_b, blur, half);
    pass(&p.blur_v, &hz_b, &hz_b, &hz_a, blur, half);
    pass(&p.hz_coeffs, &hz_a, airlight, &hz_b, blur, half);
    pass(&p.blur_h, &hz_b, &hz_b, &hz_a, blur, half);
    pass(&p.blur_v, &hz_a, &hz_a, &haze_view, blur, half);
    haze
}

/// A guided-filter texture of `size` and its view.
fn guided_texture(
    device: &wgpu::Device,
    label: &'static str,
    (width, height): (u32, u32),
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        // COPY_SRC: the tests read the results back.
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}

/// A pass's parameters: `base_radius` scaled as [`scaled_radius`] does.
fn guided_params(
    device: &wgpu::Device,
    base_radius: f32,
    eps: f32,
    div: u32,
    fine_short: u32,
    is_raw: u32,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Guided Filter Params"),
        contents: bytemuck::bytes_of(&GfParams {
            radius: scaled_radius(base_radius, fine_short, div as f32),
            is_raw,
            eps,
            _pad: 0.0,
        }),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guided_shader_validates_and_matches_the_rust_params() {
        let module = wgpu::naga::front::wgsl::parse_str(include_str!("shaders/guided.wgsl"))
            .expect("guided filter WGSL should parse");
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("guided filter WGSL should validate");
        let span = module
            .types
            .iter()
            .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
                (Some(name), wgpu::naga::TypeInner::Struct { span, .. }) if name == "GfParams" => {
                    Some(*span as usize)
                }
                _ => None,
            })
            .expect("GfParams missing from the shader");
        assert_eq!(span, size_of::<GfParams>());
    }

    #[test]
    fn only_the_sliders_built_on_the_filter_need_it() {
        let mut adjustments = AllAdjustments::default();
        adjustments.global.exposure = 1.0;
        adjustments.global.sharpness = -0.5;
        assert_eq!(need(&adjustments), GuidedNeed::None);
        adjustments.global.sharpness = 0.5;
        assert_eq!(need(&adjustments), GuidedNeed::SharpenBand);

        adjustments.global.centré = 0.3;
        assert_eq!(need(&adjustments), GuidedNeed::All);
        adjustments.global.centré = 0.0;
        adjustments.global.contrast = 0.2;
        assert_eq!(need(&adjustments), GuidedNeed::All);
        adjustments.global.contrast = 0.0;
        adjustments.global.sharpness = 0.0;

        // A mask counts only while it is among the active ones.
        adjustments.mask_adjustments[1].sharpness = 0.4;
        adjustments.mask_adjustments[2].whites = -0.2;
        adjustments.mask_count = 1;
        assert_eq!(need(&adjustments), GuidedNeed::None);
        adjustments.mask_count = 2;
        assert_eq!(need(&adjustments), GuidedNeed::SharpenBand);
        adjustments.mask_count = 3;
        assert_eq!(need(&adjustments), GuidedNeed::All);
    }

    #[test]
    fn grids_cap_the_short_side_and_never_enlarge() {
        assert_eq!(fine_size(6000, 4000), (1620, 1080));
        assert_eq!(fine_size(4000, 6000), (1080, 1620));
        assert_eq!(fine_size(800, 600), (800, 600));
        assert_eq!(fine_size(1, 1), (1, 1));
        assert_eq!(divided((1620, 1080), TB_BROAD_DIV), (203, 135));
        assert_eq!(divided((1, 1), TB_BROAD_DIV), (1, 1));
        assert_eq!(scaled_radius(TB_FINE_RADIUS, 1080, TB_FINE_DIV as f32), 4);
        assert_eq!(scaled_radius(TB_BROAD_RADIUS, 1080, TB_BROAD_DIV as f32), 8);
        assert_eq!(scaled_radius(GF_TONAL_RADIUS, 100, 1.0), 1);
    }

    fn read_rgba32(context: &GpuContext, texture: &wgpu::Texture) -> Vec<[f32; 4]> {
        let size = texture.size();
        let bytes = crate::gpu_processing::read_texture_data_roi(
            &context.device,
            &context.queue,
            texture,
            wgpu::Origin3d::ZERO,
            size,
            16,
        )
        .expect("read back the guided textures");
        let values: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        values
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect()
    }

    /// Left half dark, right half bright (linear values, as a RAW input).
    fn split_input(
        context: &GpuContext,
        (width, height): (u32, u32),
        dark: f32,
        bright: f32,
    ) -> crate::gpu_compute::Slot {
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, _| {
                let v = if x < width / 2 { dark } else { bright };
                image::Rgb([v, v, v])
            }));
        crate::gpu_compute::upload_image(context, &image)
    }

    /// On [`split_input`], far from the edge the tonal local mean and the tone base keep
    /// the side's own level (a ≈ 0, b ≈ its log2), while across the edge the filter follows
    /// the photo (a near 1), so it does not halo. The tone stats find the brightest level
    /// and a key between the two halves. Sharpening's band is 0 on flat areas, its level
    /// the sqrt of the side's luminance, and it leaves the strong edge out.
    #[test]
    fn tone_base_keeps_flat_areas_and_follows_edges() {
        let Some(context) = crate::gpu_processing::headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the guided filter test.");
            return;
        };
        let (width, height) = (400, 300);
        let (dark, bright) = (0.02_f32, 0.5_f32);
        let input = split_input(&context, (width, height), dark, bright);
        let pipelines = GuidedFilterPipelines::new(&context.device);
        let textures = build_textures(
            &context,
            &pipelines,
            &input.view,
            (width, height),
            1,
            GuidedNeed::All,
        );
        let tone = textures.tone.expect("All builds the tone textures");

        let coeffs = read_rgba32(&context, &textures.coeffs);
        let tone_base = read_rgba32(&context, &tone.tone_base);
        let row = (height / 2 * width) as usize;
        for (x, level) in [(10, dark), (width - 10, bright)] {
            let [a, b, band, sh_level] = coeffs[row + x as usize];
            assert!(a.abs() < 1e-3, "x {x}: a {a}");
            assert!((b - level.log2()).abs() < 1e-2, "x {x}: b {b}");
            assert!(band.abs() < 1e-4, "x {x}: band {band}");
            assert!(
                (sh_level - level.sqrt()).abs() < 1e-3,
                "x {x}: level {sh_level}"
            );
            let base_level = tone_base[row + x as usize][0];
            assert!(
                (base_level - level.log2()).abs() < 1e-2,
                "x {x}: tone base {base_level}"
            );
        }
        let [edge_a, _, _, _] = coeffs[row + (width / 2) as usize];
        assert!(edge_a > 0.5, "edge a {edge_a}");
        // A strong edge is left out of the wide band (range weight), so it does not halo.
        for x in [width / 2 - 1, width / 2] {
            let [_, _, band, _] = coeffs[row + x as usize];
            assert!(band.abs() < 1e-4, "strong edge x {x}: band {band}");
        }

        let [_, _, peak, key] = read_rgba32(&context, &tone.airlight)[2];
        assert!((peak - bright.log2()).abs() < 1e-2, "peak {peak}");
        assert!(
            key > dark.log2() - 1e-2 && key < bright.log2() + 1e-2,
            "key {key}"
        );
    }

    /// Across a soft edge Sharpening's band is negative on the dark side and positive on
    /// the bright one; Sharpening alone builds only that band, the same as the full build.
    #[test]
    fn sharpen_band_alone_matches_the_full_build() {
        let Some(context) = crate::gpu_processing::headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the guided filter test.");
            return;
        };
        // A 1080 px short side: the wide band's full radius (`SH_REF_SHORT`).
        let (width, height) = (1200, 1080);
        let input = split_input(&context, (width, height), 0.18, 0.22);
        let pipelines = GuidedFilterPipelines::new(&context.device);
        let alone = build_textures(
            &context,
            &pipelines,
            &input.view,
            (width, height),
            1,
            GuidedNeed::SharpenBand,
        );
        let full = build_textures(
            &context,
            &pipelines,
            &input.view,
            (width, height),
            1,
            GuidedNeed::All,
        );
        assert!(alone.tone.is_none());

        let band = |texture: &wgpu::Texture| {
            read_rgba32(&context, texture)
                .into_iter()
                .map(|c| [c[2], c[3]])
                .collect::<Vec<_>>()
        };
        let alone_band = band(&alone.coeffs);
        assert_eq!(alone_band, band(&full.coeffs));
        let row = (height / 2 * width) as usize;
        let [dark_side, _] = alone_band[row + (width / 2 - 1) as usize];
        let [bright_side, _] = alone_band[row + (width / 2) as usize];
        assert!(
            dark_side < -1e-3 && bright_side > 1e-3,
            "band across the edge {dark_side}, {bright_side}"
        );
    }
}
