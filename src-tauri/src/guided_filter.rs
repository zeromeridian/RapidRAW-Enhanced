//! Upstream's log-space guided filter (`66fa1600`, `shaders/guided.wgsl`): edge-aware local
//! means of an input texture's log2 luminance and log2 dark channel, which upstream's
//! Furka tone sliders (Shadows, Blacks, Highlights, Clarity, Structure, Dehaze) build on.
//! The coefficients are built once per input texture, at most `GF_SHORT_EDGE` px on the
//! short side, and read by the main shader at `GUIDED_COEFFS_BINDING` and
//! `GUIDED_DEHAZE_BINDING`.

use wgpu::util::DeviceExt;

use crate::image_processing::{AllAdjustments, GpuContext, MAX_MASKS};

const GF_SHORT_EDGE: u32 = 1080;
const GF_CLARITY_RADIUS: f32 = 8.0;
const GF_STRUCTURE_RADIUS: f32 = 40.0;
const GF_CLARITY_EPS: f32 = 0.25;
const GF_STRUCTURE_EPS: f32 = 0.5;
const GF_COARSE_DIV: u32 = 4;
const GF_TONAL_RADIUS: f32 = 10.0;
const GF_TONAL_EPS: f32 = 0.25;
const WORKGROUP: u32 = 8;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// `gf_coeffs_texture` in `shader.wgsl`: [`GuidedCoeffs::coeffs_view`].
pub const GUIDED_COEFFS_BINDING: u32 = 14;
/// `gf_dehaze_texture` in `shader.wgsl`: [`GuidedCoeffs::dehaze_view`].
pub const GUIDED_DEHAZE_BINDING: u32 = 15;

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct GfParams {
    radius: u32,
    is_raw: u32,
    eps: f32,
    _pad: f32,
}

/// The guided filter's coefficients of one input texture. Each (a, b) pair gives the local
/// mean of a log2 signal `i` as `a * i + b`.
pub struct GuidedCoeffs {
    /// Fine grid: clarity (a, b) and tonal (a, b) of log2 luminance.
    pub coeffs_view: wgpu::TextureView,
    /// Coarse grid (a quarter of the fine one): structure (a, b) of log2 luminance and
    /// (a, b) of the log2 dark channel.
    pub dehaze_view: wgpu::TextureView,
}

pub struct GuidedFilterPipelines {
    bgl: wgpu::BindGroupLayout,
    downsample: wgpu::ComputePipeline,
    box_down: wgpu::ComputePipeline,
    blur_h: wgpu::ComputePipeline,
    blur_v: wgpu::ComputePipeline,
    coeffs: wgpu::ComputePipeline,
    pack: wgpu::ComputePipeline,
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
            pack: pipeline("gf_pack"),
            bgl,
        }
    }
}

/// Whether a render needs the coefficients: a slider that moves onto the guided filter in
/// 19b-tone phase (b) is set on the photo or a mask (Shadows, Blacks, Highlights, Clarity,
/// Structure, Dehaze; Centré's clarity on the photo). Otherwise the filter is not built and
/// the main shader gets a placeholder, so photos without them pay nothing (owner 2026-12-03).
pub fn is_needed(adjustments: &AllAdjustments) -> bool {
    let global = &adjustments.global;
    let masks = adjustments.mask_adjustments[..(adjustments.mask_count as usize).min(MAX_MASKS)]
        .iter()
        .flat_map(|mask| {
            [
                mask.shadows,
                mask.blacks,
                mask.highlights,
                mask.clarity,
                mask.structure,
                mask.dehaze,
            ]
        });
    [
        global.shadows,
        global.blacks,
        global.highlights,
        global.clarity,
        global.structure,
        global.dehaze,
        global.centré,
    ]
    .into_iter()
    .chain(masks)
    .any(|value| value != 0.0)
}

/// The fine grid (the input scaled to at most `GF_SHORT_EDGE` px on the short side, never
/// enlarged) and the coarse grid (`GF_COARSE_DIV` times smaller).
fn grid_sizes(width: u32, height: u32) -> ((u32, u32), (u32, u32)) {
    let short = width.min(height).max(1);
    let k = (GF_SHORT_EDGE as f32 / short as f32).min(1.0);
    let fine_width = ((width as f32 * k).round() as u32).max(1);
    let fine_height = ((height as f32 * k).round() as u32).max(1);
    let coarse = (
        fine_width.div_ceil(GF_COARSE_DIV).max(1),
        fine_height.div_ceil(GF_COARSE_DIV).max(1),
    );
    ((fine_width, fine_height), coarse)
}

/// A blur radius given for a 1080 px short side, scaled to a grid whose short side is
/// `fine_short` and divided by `div` (the coarse grid's factor).
fn scaled_radius(base_radius: f32, fine_short: u32, div: f32) -> u32 {
    (base_radius * fine_short as f32 / GF_SHORT_EDGE as f32 / div)
        .ceil()
        .max(1.0) as u32
}

/// Builds the guided filter's coefficients of `input` (`width` × `height`; display-encoded
/// unless `is_raw` is 1, as the main shader reads it).
pub fn build(
    context: &GpuContext,
    pipelines: &GuidedFilterPipelines,
    input: &wgpu::TextureView,
    size: (u32, u32),
    is_raw: u32,
) -> GuidedCoeffs {
    let (coeffs, dehaze) = build_textures(context, pipelines, input, size, is_raw);
    GuidedCoeffs {
        coeffs_view: coeffs.create_view(&Default::default()),
        dehaze_view: dehaze.create_view(&Default::default()),
    }
}

/// [`build`]'s fine and coarse coefficient textures.
fn build_textures(
    context: &GpuContext,
    pipelines: &GuidedFilterPipelines,
    input: &wgpu::TextureView,
    (width, height): (u32, u32),
    is_raw: u32,
) -> (wgpu::Texture, wgpu::Texture) {
    let device = &context.device;
    let (fine, coarse) = grid_sizes(width, height);
    let fine_short = fine.0.min(fine.1);

    let make_texture = |label: &'static str, (w, h): (u32, u32)| {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            // COPY_SRC: the tests read the coefficients back.
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        (texture, view)
    };
    let make_view = |label: &'static str, size: (u32, u32)| make_texture(label, size).1;

    let make_params = |base_radius: f32, eps: f32, div: f32| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Guided Filter Params"),
            contents: bytemuck::bytes_of(&GfParams {
                radius: scaled_radius(base_radius, fine_short, div),
                is_raw,
                eps,
                _pad: 0.0,
            }),
            usage: wgpu::BufferUsages::UNIFORM,
        })
    };

    let moments = make_view("GF Moments", fine);
    let tmp = make_view("GF Ping Pong", fine);
    let blurred = make_view("GF Blurred", fine);
    let ab = make_view("GF Coeffs Scratch", fine);
    let ab_clarity = make_view("GF Coeffs Clarity", fine);
    let (coeffs, coeffs_view) = make_texture("GF Coeffs", fine);
    let c_moments = make_view("GF Coarse Moments", coarse);
    let c_tmp = make_view("GF Coarse Ping Pong", coarse);
    let c_blurred = make_view("GF Coarse Blurred", coarse);
    let c_ab = make_view("GF Coarse Coeffs Scratch", coarse);
    let (dehaze, dehaze_view) = make_texture("GF Coarse Coeffs", coarse);

    let params_clarity = make_params(GF_CLARITY_RADIUS, GF_CLARITY_EPS, 1.0);
    let params_tonal = make_params(GF_TONAL_RADIUS, GF_TONAL_EPS, 1.0);
    let params_coarse = make_params(GF_STRUCTURE_RADIUS, GF_STRUCTURE_EPS, GF_COARSE_DIV as f32);

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Guided Filter Encoder"),
    });
    let mut pass = |pipeline: &wgpu::ComputePipeline,
                    src_a: &wgpu::TextureView,
                    src_b: &wgpu::TextureView,
                    dst: &wgpu::TextureView,
                    params: &wgpu::Buffer,
                    (w, h): (u32, u32)| {
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Guided Filter BG"),
            layout: &pipelines.bgl,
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
        cpass.dispatch_workgroups(w.div_ceil(WORKGROUP), h.div_ceil(WORKGROUP), 1);
    };

    // Log2 luminance and dark channel with their squares, on the fine grid.
    pass(
        &pipelines.downsample,
        input,
        input,
        &moments,
        &params_clarity,
        fine,
    );

    // Structure and dark channel: box down to the coarse grid, blur the moments, solve
    // for (a, b), blur those.
    pass(
        &pipelines.box_down,
        &moments,
        &moments,
        &c_moments,
        &params_coarse,
        coarse,
    );
    pass(
        &pipelines.blur_h,
        &c_moments,
        &c_moments,
        &c_tmp,
        &params_coarse,
        coarse,
    );
    pass(
        &pipelines.blur_v,
        &c_tmp,
        &c_tmp,
        &c_blurred,
        &params_coarse,
        coarse,
    );
    pass(
        &pipelines.coeffs,
        &c_blurred,
        &c_blurred,
        &c_ab,
        &params_coarse,
        coarse,
    );
    pass(
        &pipelines.blur_h,
        &c_ab,
        &c_ab,
        &c_tmp,
        &params_coarse,
        coarse,
    );
    pass(
        &pipelines.blur_v,
        &c_tmp,
        &c_tmp,
        &dehaze_view,
        &params_coarse,
        coarse,
    );

    // Clarity and tonal: the same on the fine grid with their own radius and eps.
    for (params, out) in [(&params_clarity, &ab_clarity), (&params_tonal, &blurred)] {
        pass(&pipelines.blur_h, &moments, &moments, &tmp, params, fine);
        pass(&pipelines.blur_v, &tmp, &tmp, &blurred, params, fine);
        pass(&pipelines.coeffs, &blurred, &blurred, &ab, params, fine);
        pass(&pipelines.blur_h, &ab, &ab, &tmp, params, fine);
        pass(&pipelines.blur_v, &tmp, &tmp, out, params, fine);
    }

    pass(
        &pipelines.pack,
        &ab_clarity,
        &blurred,
        &coeffs_view,
        &params_clarity,
        fine,
    );

    context.queue.submit(Some(encoder.finish()));
    (coeffs, dehaze)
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
    fn only_the_sliders_moving_onto_the_filter_need_it() {
        let mut adjustments = AllAdjustments::default();
        adjustments.global.exposure = 1.0;
        adjustments.global.sharpness = 0.5;
        assert!(!is_needed(&adjustments));

        adjustments.global.centré = 0.3;
        assert!(is_needed(&adjustments));
        adjustments.global.centré = 0.0;

        // A mask counts only while it is among the active ones.
        adjustments.mask_adjustments[1].clarity = -0.2;
        adjustments.mask_count = 1;
        assert!(!is_needed(&adjustments));
        adjustments.mask_count = 2;
        assert!(is_needed(&adjustments));
    }

    #[test]
    fn grids_cap_the_short_side_and_never_enlarge() {
        assert_eq!(grid_sizes(6000, 4000), ((1620, 1080), (405, 270)));
        assert_eq!(grid_sizes(4000, 6000), ((1080, 1620), (270, 405)));
        assert_eq!(grid_sizes(800, 600), ((800, 600), (200, 150)));
        assert_eq!(grid_sizes(1, 1), ((1, 1), (1, 1)));
        assert_eq!(scaled_radius(GF_CLARITY_RADIUS, 1080, 1.0), 8);
        assert_eq!(scaled_radius(GF_STRUCTURE_RADIUS, 1080, 4.0), 10);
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
        .expect("read back the coefficients");
        let values: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        values
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect()
    }

    /// Left half dark, right half bright (linear values, as a RAW input): far from the edge
    /// the local mean is the side's own level (a ≈ 0, b ≈ its log2), while across the edge
    /// the filter follows the photo (a near 1), so it does not halo.
    #[test]
    fn coefficients_keep_flat_areas_and_follow_edges() {
        let Some(context) = crate::gpu_processing::headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the guided filter test.");
            return;
        };
        let (width, height) = (400, 300);
        let (dark, bright) = (0.02_f32, 0.5_f32);
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, _| {
                let v = if x < width / 2 { dark } else { bright };
                image::Rgb([v, v, v])
            }));
        let input = crate::gpu_compute::upload_image(&context, &image);
        let pipelines = GuidedFilterPipelines::new(&context.device);
        let (fine_texture, coarse_texture) =
            build_textures(&context, &pipelines, &input.view, (width, height), 1);

        let fine = read_rgba32(&context, &fine_texture);
        let row = (height / 2 * width) as usize;
        for (x, level) in [(10, dark), (width - 10, bright)] {
            let [clarity_a, clarity_b, tonal_a, tonal_b] = fine[row + x as usize];
            for (a, b) in [(clarity_a, clarity_b), (tonal_a, tonal_b)] {
                assert!(a.abs() < 1e-3, "x {x}: a {a}");
                assert!((b - level.log2()).abs() < 1e-2, "x {x}: b {b}");
            }
        }
        let [edge_a, _, _, _] = fine[row + (width / 2) as usize];
        assert!(edge_a > 0.5, "edge a {edge_a}");

        let coarse_size = coarse_texture.size();
        let coarse = read_rgba32(&context, &coarse_texture);
        let coarse_row = (coarse_size.height / 2 * coarse_size.width) as usize;
        // Grey input: the dark channel equals the luminance.
        let [structure_a, structure_b, dark_a, dark_b] = coarse[coarse_row + 1];
        assert!(structure_a.abs() < 1e-3 && dark_a.abs() < 1e-3);
        assert!((structure_b - dark.log2()).abs() < 1e-2);
        assert!((dark_b - dark.log2()).abs() < 1e-2);
    }
}
