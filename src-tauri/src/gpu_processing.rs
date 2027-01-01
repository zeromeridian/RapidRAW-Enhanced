use std::borrow::Cow;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use half::f16;
use image::{DynamicImage, GenericImageView, ImageBuffer, Luma, Rgba};
use std::num::NonZero;

#[cfg(not(any(target_os = "android", target_os = "linux")))]
use tauri::Manager;
use wgpu::util::{DeviceExt, TextureDataOrder};

use crate::app_state::GpuLane;
use crate::custom_profile::ProfileTable;
use crate::dehaze::DehazeVersion;
use crate::guided_filter::{
    DISPLAY_HAZE_BINDING, GUIDED_BINDINGS, GuidedFilterPipelines, GuidedNeed, GuidedTextures,
};
use crate::image_processing::{AllAdjustments, GpuContext, MAX_MASKS};
use crate::lut_processing::Lut;
use crate::render_source::RenderSource;
use crate::{AppState, GpuImageCache};

#[derive(Clone, Copy, Debug)]
pub struct Roi {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenderOutputPrecision {
    #[default]
    EightBit,
    SixteenBit,
}

/// The 16-bit output's storage format: 16-bit integer codes, read back unchanged.
const HIGH_PRECISION_OUTPUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Uint;

/// A render that returns, instead of finished pixels, the colour a targeted adjustment
/// reads at its stage of `shader.wgsl` (its `SAMPLE_PROBE_*` constants are in
/// `shaders/image/sample_probe.wgsl`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SampleProbe {
    /// Hue, saturation and value before the colour mixer.
    Hsl,
    /// Red, green, blue and luma before the global tone curve.
    Curve,
    /// Red, green, blue and luma before the mask tone curves.
    MaskCurve,
    /// The perceptual hue, saturation and luma Point Color selects by, after the colour mixer.
    PointColor,
    /// The OKLab lightness Zone Tint picks its zones by, in red; in green the same after mask
    /// smoothing, which weighs the colour.
    ZoneTint,
    /// The colour before any white balance, as channel ratios (`white_balance::pick`).
    WhiteBalance,
    /// The colour a LUT is applied to: display-encoded, after the tone curves and the mask
    /// curves, before the LUT and everything after it (LUT Studio's preview photos).
    LutInput,
    /// The backdrop the mask blend modes composite against, 0–1, made monochrome and
    /// zone-tinted when the photo is Black & White (LUT Studio's preview runs the blends).
    BlendBackdrop,
    /// Zone Tint's mask smoothing factors, the photo's in red and the custom profile's in
    /// green, each `f` stored as `f / (1 + f)` (LUT Studio's preview runs the tints).
    ZoneSmoothing,
    /// The picture before Dehaze version 2's positive Dehaze, on the haze grid, which the
    /// render measures the haze on (`GpuProcessor::run`; never asked for by the editor).
    DehazeBase,
}

impl SampleProbe {
    const COUNT: usize = 10;

    fn index(self) -> usize {
        self as usize
    }

    /// The shader's `SAMPLE_PROBE` value; 0 is the normal render.
    fn shader_value(self) -> f64 {
        (self.index() + 1) as f64
    }
}

pub struct RenderRequest<'a> {
    pub adjustments: AllAdjustments,
    pub mask_bitmaps: &'a [ImageBuffer<Luma<u8>, Vec<u8>>],
    pub lut: Option<Arc<Lut>>,
    /// The edit's custom profile table (`custom_profile::table_for_adjustments`).
    pub profile: Option<Arc<ProfileTable>>,
    pub roi: Option<Roi>,
    pub motion_blur: crate::motion_blur::MotionBlurs,
    pub probe: Option<SampleProbe>,
    pub on_noise_reduction_failure: NoiseReductionFailure<'a>,
}

/// What a render does when its noise reduction fails on the GPU (out of memory on a very
/// large photo, for example), which has no CPU fallback (owner decision, Plan item 127).
#[derive(Clone, Copy)]
pub enum NoiseReductionFailure<'a> {
    /// The render fails: an export never writes a file without the noise reduction set.
    Fail,
    /// The render carries on without noise reduction.
    Skip,
    /// The render carries on without it and sets the flag, so the editor can say so.
    Report(&'a std::sync::atomic::AtomicBool),
}

fn flare_generation_amount(adjustments: &AllAdjustments) -> f32 {
    adjustments.mask_adjustments[..(adjustments.mask_count as usize).min(MAX_MASKS)]
        .iter()
        .fold(adjustments.global.flare_amount, |amount, mask| {
            amount.max(mask.flare_amount)
        })
        .max(0.0)
}

/// Whether Dehaze version 2's positive Dehaze is set on the photo or a mask, so the render
/// first measures the haze on the picture before it (decision 22).
fn clears_haze_v2(adjustments: &AllAdjustments) -> bool {
    adjustments.global.dehaze_version >= DehazeVersion::V2.gpu_value()
        && std::iter::once(adjustments.global.dehaze)
            .chain(
                adjustments.mask_adjustments[..(adjustments.mask_count as usize).min(MAX_MASKS)]
                    .iter()
                    .map(|mask| mask.dehaze),
            )
            .any(|dehaze| dehaze > 0.0)
}

/// The main shader's bind group entries: `shared` with the output at binding 1 and
/// Dehaze version 2's haze at `DISPLAY_HAZE_BINDING`.
fn main_entries<'a>(
    shared: &[wgpu::BindGroupEntry<'a>],
    output: &'a wgpu::TextureView,
    display_haze: &'a wgpu::TextureView,
) -> Vec<wgpu::BindGroupEntry<'a>> {
    let mut entries = shared.to_vec();
    entries.push(wgpu::BindGroupEntry {
        binding: 1,
        resource: wgpu::BindingResource::TextureView(output),
    });
    entries.push(wgpu::BindGroupEntry {
        binding: DISPLAY_HAZE_BINDING,
        resource: wgpu::BindingResource::TextureView(display_haze),
    });
    entries
}

/// What Dehaze version 2's probe renders (`SampleProbe::DehazeBase`): the edit without the
/// effects one probe pixel, standing for many input pixels, cannot show, as they read the
/// full-size blurs (Sharpening, Gaussian Blur, Glow, Halation) or neighbouring pixels
/// (chromatic aberration).
fn dehaze_probe_adjustments(adjustments: &AllAdjustments) -> AllAdjustments {
    let mut probe = *adjustments;
    let global = &mut probe.global;
    global.sharpness = 0.0;
    global.gaussian_blur_amount = 0.0;
    global.glow_amount = 0.0;
    global.halation_amount = 0.0;
    global.chromatic_aberration_red_cyan = 0.0;
    global.chromatic_aberration_blue_yellow = 0.0;
    for mask in &mut probe.mask_adjustments {
        mask.sharpness = 0.0;
        mask.gaussian_blur_amount = 0.0;
        mask.glow_amount = 0.0;
        mask.halation_amount = 0.0;
    }
    probe.tile_offset_x = 0;
    probe.tile_offset_y = 0;
    probe
}

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DisplayTransform {
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub window: [f32; 2],
    pub image_size: [f32; 2],
    pub texture_size: [f32; 2],
    pub pixelated: f32,
    pub _pad: f32,
    pub bg_primary: [f32; 4],
    pub bg_secondary: [f32; 4],
    /// Compare: the Before photo's size in `WgpuDisplay::original_texture`.
    pub original_size: [f32; 2],
    /// Compare: window pixels on the negative side of the line through `split_origin` with
    /// normal `split_normal` show the Before photo, sampled `split_offset` pixels further on
    /// (Side by Side). A zero normal shows only the edited photo.
    pub split_origin: [f32; 2],
    pub split_normal: [f32; 2],
    pub split_offset: [f32; 2],
}

/// Which photo a Develop preview render draws on the display: the edit, or the Before photo
/// that Compare and Show Original show beside or instead of it.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum DisplayLayer {
    Edited,
    Original,
}

pub struct WgpuDisplay {
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    pub transform_buffer: wgpu::Buffer,
    pub latest_transform: DisplayTransform,
    pub current_bind_group: Option<wgpu::BindGroup>,
    pub is_visible: bool,
    /// Keeps the last presented frame on screen: while set, nothing is presented, so a new photo can finish
    /// rendering behind the previous one and appear only once the frontend has moved the display to it.
    pub hold_frame: bool,
    /// The edited photo's texture, as last rendered.
    pub edited_view: Option<wgpu::TextureView>,
    /// The Before photo, while Compare or Show Original needs it.
    pub original_texture: Option<(wgpu::Texture, wgpu::TextureView)>,
}

impl WgpuDisplay {
    /// The Before photo's texture at this size, made anew when the size changes.
    fn original_texture(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> &wgpu::Texture {
        if self
            .original_texture
            .as_ref()
            .is_none_or(|(texture, _)| texture.width() != width || texture.height() != height)
        {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Original Display Texture"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.original_texture = Some((texture, view));
        }
        &self.original_texture.as_ref().unwrap().0
    }

    /// Points the display at the current textures; without a Before photo its slot holds the
    /// edit, which the frontend then does not split off.
    pub fn rebind(&mut self, device: &wgpu::Device) {
        let Some(edited_view) = &self.edited_view else {
            return;
        };
        let original_view = self
            .original_texture
            .as_ref()
            .map_or(edited_view, |(_, view)| view);
        self.current_bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.transform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(edited_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(original_view),
                },
            ],
            label: None,
        }));
    }

    pub fn render(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.hold_frame {
            return;
        }
        let output = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex)
            | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(device, &self.config);
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(tex)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
                    _ => panic!("Failed to acquire surface texture"),
                }
            }
            _ => return,
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: if self.is_visible {
                                self.latest_transform.bg_primary[0] as f64
                            } else {
                                0.0
                            },
                            g: if self.is_visible {
                                self.latest_transform.bg_primary[1] as f64
                            } else {
                                0.0
                            },
                            b: if self.is_visible {
                                self.latest_transform.bg_primary[2] as f64
                            } else {
                                0.0
                            },
                            a: if self.is_visible {
                                self.latest_transform.bg_primary[3] as f64
                            } else {
                                0.0
                            },
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: NonZero::new(0),
            });
            let clip_x1 = self.latest_transform.clip[0].max(0.0);
            let clip_y1 = self.latest_transform.clip[1].max(0.0);
            let clip_x2 = (self.latest_transform.clip[0] + self.latest_transform.clip[2]).max(0.0);
            let clip_y2 = (self.latest_transform.clip[1] + self.latest_transform.clip[3]).max(0.0);

            let final_clip_x = clip_x1.floor() as u32;
            let final_clip_y = clip_y1.floor() as u32;
            let final_clip_w = (clip_x2.ceil() as u32).saturating_sub(final_clip_x);
            let final_clip_h = (clip_y2.ceil() as u32).saturating_sub(final_clip_y);

            let max_x = self.config.width;
            let max_y = self.config.height;

            if self.is_visible
                && let Some(bind_group) = &self.current_bind_group
                && final_clip_x < max_x
                && final_clip_y < max_y
            {
                let clamped_width = final_clip_w.min(max_x - final_clip_x);
                let clamped_height = final_clip_h.min(max_y - final_clip_y);

                if clamped_width > 0 && clamped_height > 0 {
                    rpass.set_scissor_rect(
                        final_clip_x,
                        final_clip_y,
                        clamped_width,
                        clamped_height,
                    );

                    rpass.set_pipeline(&self.pipeline);
                    rpass.set_bind_group(0, bind_group, &[]);
                    rpass.draw(0..4, 0..1);
                }
            }
        }
        queue.submit(Some(encoder.finish()));
        queue.present(output);
    }
}

pub fn get_or_init_gpu_context(
    state: &tauri::State<AppState>,
    _app_handle: &tauri::AppHandle,
) -> Result<GpuContext, String> {
    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    let app_handle = _app_handle;

    let mut context_lock = state.gpu_context.lock().unwrap();
    if let Some(context) = &*context_lock {
        return Ok(context.clone());
    }

    #[allow(unused_mut)]
    let mut instance_desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();

    #[cfg(target_os = "windows")]
    if std::env::var("WGPU_BACKEND").is_err() {
        instance_desc.backends = wgpu::Backends::PRIMARY;
    }

    let flag_path = state.gpu_crash_flag_path.lock().unwrap().clone();
    if let Some(p) = &flag_path {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(p, "initializing_gpu");
    }

    let instance = wgpu::Instance::new(instance_desc);

    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    let surface_opt = {
        let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();
        let use_wgpu_renderer = settings.use_wgpu_renderer.unwrap_or(true);

        if use_wgpu_renderer {
            if let Some(window) = app_handle.get_webview_window("main") {
                match instance.create_surface(window) {
                    Ok(surface) => Some(surface),
                    Err(e) => {
                        log::warn!(
                            "Failed to create surface, falling back to compute-only: {}",
                            e
                        );
                        if let Some(p) = &flag_path {
                            let _ = std::fs::remove_file(p);
                        }
                        None
                    }
                }
            } else {
                None
            }
        } else {
            None
        }
    };

    #[cfg(any(target_os = "android", target_os = "linux"))]
    let surface_opt: Option<wgpu::Surface> = None;

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: surface_opt.as_ref(),
        ..Default::default()
    }))
    .map_err(|e| {
        if let Some(p) = &flag_path {
            let _ = std::fs::remove_file(p);
        }
        format!("Failed to find a wgpu adapter: {}", e)
    })?;

    let mut required_features = wgpu::Features::empty();
    if adapter
        .features()
        .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
    {
        required_features |= wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
    }

    let limits = adapter.limits();

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("Processing Device"),
        required_features,
        required_limits: limits.clone(),
        experimental_features: wgpu::ExperimentalFeatures::default(),
        memory_hints: wgpu::MemoryHints::Performance,
        trace: wgpu::Trace::Off,
    }))
    .map_err(|e| {
        if let Some(p) = &flag_path {
            let _ = std::fs::remove_file(p);
        }
        e.to_string()
    })?;

    if let Some(p) = &flag_path {
        let _ = std::fs::remove_file(p);
    }

    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    let display_opt = if let Some(surface) = surface_opt {
        let window = app_handle
            .get_webview_window("main")
            .ok_or("Failed to get main window")?;

        let swapchain_caps = surface.get_capabilities(&adapter);
        let swapchain_format = swapchain_caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(swapchain_caps.formats[0]);

        let alpha_mode = if cfg!(target_os = "windows")
            && swapchain_caps
                .alpha_modes
                .contains(&wgpu::CompositeAlphaMode::Opaque)
        {
            wgpu::CompositeAlphaMode::Opaque
        } else if swapchain_caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else if swapchain_caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PostMultiplied)
        {
            wgpu::CompositeAlphaMode::PostMultiplied
        } else {
            swapchain_caps.alpha_modes[0]
        };

        let size = window
            .inner_size()
            .unwrap_or(tauri::PhysicalSize::new(1280, 720));
        let config = wgpu::SurfaceConfiguration {
            width: size.width.max(1),
            height: size.height.max(1),
            format: swapchain_format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Display Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/display.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Display BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Display Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Display Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: swapchain_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: NonZero::new(0),
            cache: None,
        });

        let transform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Transform Buffer"),
            size: std::mem::size_of::<DisplayTransform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Display Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Some(WgpuDisplay {
            surface,
            config,
            pipeline,
            bind_group_layout,
            transform_buffer,
            latest_transform: DisplayTransform {
                rect: [0.0, 0.0, 100.0, 100.0],
                clip: [0.0, 0.0, 10000.0, 10000.0],
                window: [1280.0, 720.0],
                image_size: [100.0, 100.0],
                texture_size: [100.0, 100.0],
                pixelated: 0.0,
                _pad: 0.0,
                bg_primary: [24.0 / 255.0, 24.0 / 255.0, 24.0 / 255.0, 1.0],
                bg_secondary: [35.0 / 255.0, 35.0 / 255.0, 35.0 / 255.0, 1.0],
                original_size: [100.0, 100.0],
                split_origin: [0.0, 0.0],
                split_normal: [0.0, 0.0],
                split_offset: [0.0, 0.0],
            },
            sampler,
            current_bind_group: None,
            is_visible: true,
            hold_frame: false,
            edited_view: None,
            original_texture: None,
        })
    } else {
        None
    };

    #[cfg(any(target_os = "android", target_os = "linux"))]
    let display_opt = None;

    let new_context = GpuContext {
        device: Arc::new(device),
        queue: Arc::new(queue),
        limits,
        has_half_precision: adapter.features().contains(wgpu::Features::SHADER_F16),
        display: Arc::new(std::sync::Mutex::new(display_opt)),
        pipelines: Arc::new(std::sync::OnceLock::new()),
        compute: Arc::new(std::sync::OnceLock::new()),
    };
    let warm_context = new_context.clone();
    std::thread::spawn(move || {
        crate::demosaic::use_gpu(&warm_context);
        warm_context.compute().warm(&warm_context.device);
    });
    *context_lock = Some(new_context.clone());
    Ok(new_context)
}

pub(crate) fn read_texture_data_roi(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    origin: wgpu::Origin3d,
    size: wgpu::Extent3d,
    bytes_per_pixel: u32,
) -> Result<Vec<u8>, String> {
    let unpadded_bytes_per_row = bytes_per_pixel * size.width;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bytes_per_row = (unpadded_bytes_per_row + align - 1) & !(align - 1);
    let output_buffer_size = (padded_bytes_per_row * size.height) as u64;

    let output_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Readback Buffer"),
        size: output_buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &output_buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(size.height),
            },
        },
        size,
    );

    queue.submit(Some(encoder.finish()));
    let buffer_slice = output_buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(60)),
        })
        .map_err(|e| format!("Failed while polling mapped GPU buffer: {}", e))?;
    let map_result = rx
        .recv()
        .map_err(|e| format!("Failed receiving GPU map result: {}", e))?;
    map_result.map_err(|e| e.to_string())?;

    let padded_data = buffer_slice
        .get_mapped_range()
        .map_err(|e| format!("Failed to get mapped GPU buffer range: {}", e))?
        .to_vec();
    output_buffer.unmap();

    if padded_bytes_per_row == unpadded_bytes_per_row {
        Ok(padded_data)
    } else {
        let mut unpadded_data = Vec::with_capacity((unpadded_bytes_per_row * size.height) as usize);
        for chunk in padded_data.chunks(padded_bytes_per_row as usize) {
            unpadded_data.extend_from_slice(&chunk[..unpadded_bytes_per_row as usize]);
        }
        Ok(unpadded_data)
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct BlurParams {
    radius: u32,
    tile_offset_x: u32,
    tile_offset_y: u32,
    input_width: u32,
    input_height: u32,
    /// The tile's output rectangle in image coordinates (end exclusive). The vertical pass
    /// stores only these pixels, at their image position, so the blurs of every tile can
    /// stay in the blur textures together and be reused while the input does not change.
    output_start_x: u32,
    output_start_y: u32,
    output_end_x: u32,
    output_end_y: u32,
    _pad1: u32,
    _pad2: u32,
    _pad3: u32,
}

/// What the blur textures of a [`GpuProcessor`] currently hold: the blurs of one input
/// texture over one render region. The blurs depend on nothing else, so a render with the
/// same key (e.g. every tick of a slider drag) reuses them instead of running the passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BlurCacheKey {
    input_generation: u64,
    bounds: (u32, u32, u32, u32),
}

/// Opt-in timing of a render's GPU stages, on when the app starts with
/// `THISISRAW_GPU_PROFILE=1`. It waits for the GPU after every stage, so it slows rendering and
/// is meant for finding where a frame's time goes. A render runs on one thread, so the profile
/// of the render in progress is kept per thread.
struct GpuProfile {
    last: Instant,
    stages: Vec<(&'static str, std::time::Duration)>,
}

thread_local! {
    static GPU_PROFILE: std::cell::RefCell<Option<GpuProfile>> =
        const { std::cell::RefCell::new(None) };
}

fn gpu_profile_wait(device: &wgpu::Device) {
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(std::time::Duration::from_secs(10)),
    });
}

/// Starts profiling this thread's render, when profiling is on.
fn profile_start(device: &wgpu::Device) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ENABLED
        .get_or_init(|| std::env::var_os("THISISRAW_GPU_PROFILE").is_some_and(|value| value == "1"))
    {
        return;
    }
    gpu_profile_wait(device);
    GPU_PROFILE.with_borrow_mut(|profile| {
        *profile = Some(GpuProfile {
            last: Instant::now(),
            stages: Vec::new(),
        })
    });
}

/// Waits for the GPU and adds the time since the last mark to `stage`.
fn profile_mark(device: &wgpu::Device, stage: &'static str) {
    GPU_PROFILE.with_borrow_mut(|profile| {
        let Some(profile) = profile else {
            return;
        };
        gpu_profile_wait(device);
        let now = Instant::now();
        let elapsed = now - profile.last;
        profile.last = now;
        match profile.stages.iter_mut().find(|(name, _)| *name == stage) {
            Some((_, total)) => *total += elapsed,
            None => profile.stages.push((stage, elapsed)),
        }
    });
}

/// Ends this thread's profile with a last `stage` and logs it.
fn profile_finish(device: &wgpu::Device, stage: &'static str, caller_id: &str, size: (u32, u32)) {
    profile_mark(device, stage);
    let Some(profile) = GPU_PROFILE.with_borrow_mut(Option::take) else {
        return;
    };
    let stages: Vec<String> = profile
        .stages
        .iter()
        .map(|(stage, time)| format!("{stage} {:.1} ms", time.as_secs_f64() * 1e3))
        .collect();
    log::info!(
        "[gpu-profile] {caller_id} {}x{}: {}",
        size.0,
        size.1,
        stages.join(", ")
    );
}

/// Uploaded sources a [`GpuLane`] keeps: the editor's interactive (drag) and full-size source,
/// so starting and ending a drag does not rebuild the source stages.
const GPU_SOURCE_SLOTS: usize = 2;

/// Pixels a lane's sources may hold together (16 MP, about 128 MB as half floats): a
/// 3072 × 2048 preview and its drag-size copy fit; a larger source is kept alone.
const GPU_SOURCE_PIXEL_BUDGET: u64 = 16_000_000;

/// Gives every uploaded input texture its own [`crate::app_state::GpuImageCache::generation`].
static NEXT_INPUT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Motion blurred inputs and mask results kept per processor (an interactive and a final input).
const MOTION_CACHE_ENTRIES: usize = 2;

/// Noise-reduced inputs kept per processor, for the same two inputs.
const DENOISE_CACHE_ENTRIES: usize = 2;

/// Guided filter textures kept per processor, one set per input texture its lane holds.
const GUIDED_CACHE_ENTRIES: usize = GPU_SOURCE_SLOTS;

/// An input texture's generation and whether it is read as RAW (linear) data.
type GuidedCacheKey = (u64, u32);

/// The texture the main shader reads: the uploaded input, its noise-reduced copy, or the
/// motion-blurred copy of either.
#[derive(Clone, Copy)]
struct RenderInput<'a> {
    texture_view: &'a wgpu::TextureView,
    width: u32,
    height: u32,
    /// Identifies the texture's contents for the blur cache.
    generation: u64,
    /// The texture the guided filter is built from, and its generation: the input before
    /// noise reduction, so moving a noise reduction slider does not rebuild it (as upstream).
    guide_view: &'a wgpu::TextureView,
    guide_generation: u64,
}

impl<'a> RenderInput<'a> {
    fn from_cache(cache: &'a crate::app_state::GpuImageCache) -> Self {
        Self {
            texture_view: &cache.texture_view,
            width: cache.width,
            height: cache.height,
            generation: cache.generation,
            guide_view: &cache.texture_view,
            guide_generation: cache.generation,
        }
    }

    /// `view` of `generation` in place of this input, guiding the filter itself too.
    fn replaced(self, view: &'a wgpu::TextureView, generation: u64) -> Self {
        Self {
            texture_view: view,
            generation,
            guide_view: view,
            guide_generation: generation,
            ..self
        }
    }
}

/// Identifies the contents of `mask_bitmaps`, for caches of results that read the masks.
fn mask_key(mask_bitmaps: &[ImageBuffer<Luma<u8>, Vec<u8>>]) -> u64 {
    let mut hasher = blake3::Hasher::new();
    for mask in mask_bitmaps {
        hasher.update(&mask.width().to_le_bytes());
        hasher.update(&mask.height().to_le_bytes());
        hasher.update(mask.as_raw());
    }
    u64::from_le_bytes(hasher.finalize().as_bytes()[..8].try_into().unwrap())
}

/// A noise-reduced input.
struct Denoised {
    slot: crate::gpu_compute::Slot,
    generation: u64,
}

/// A motion-blurred input; `mask_view` holds the masks blurred along with it, when any are.
struct MotionBlurred {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    mask_view: Option<wgpu::TextureView>,
    generation: u64,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct FlareParams {
    amount: f32,
    is_raw: u32,
    exposure: f32,
    brightness: f32,
    contrast: f32,
    whites: f32,
    aspect_ratio: f32,
    _pad: f32,
}

/// Size-independent GPU state (shaders, pipelines, layouts, samplers, placeholder textures),
/// built once per GPU context. A `GpuProcessor` is recreated whenever an image needs larger
/// working textures (zooming in, a portrait after landscapes, a full-size export); it shares
/// these instead of compiling every pipeline again.
pub struct GpuPipelines {
    blur_bgl: wgpu::BindGroupLayout,
    h_blur_pipeline: wgpu::ComputePipeline,
    v_blur_pipeline: wgpu::ComputePipeline,
    flare_bgl_0: wgpu::BindGroupLayout,
    flare_bgl_1: wgpu::BindGroupLayout,
    flare_threshold_pipeline: wgpu::ComputePipeline,
    flare_ghosts_pipeline: wgpu::ComputePipeline,
    flare_sampler: wgpu::Sampler,
    main_bgl_entries: Vec<wgpu::BindGroupLayoutEntry>,
    main_bgl: wgpu::BindGroupLayout,
    main_pipeline_layout: wgpu::PipelineLayout,
    main_shader_module: wgpu::ShaderModule,
    main_pipeline: wgpu::ComputePipeline,
    sample_probes: [std::sync::OnceLock<wgpu::ComputePipeline>; SampleProbe::COUNT],
    high_precision: std::sync::OnceLock<HighPrecisionPipeline>,
    motion_blur: std::sync::OnceLock<crate::motion_blur::MotionBlurPipelines>,
    guided: GuidedFilterPipelines,
    dummy_blur_view: wgpu::TextureView,
    dummy_lut_view: wgpu::TextureView,
    dummy_lut_sampler: wgpu::Sampler,
}

struct HighPrecisionPipeline {
    bgl: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    module: wgpu::ShaderModule,
    pipeline: wgpu::ComputePipeline,
    sample_probes: [std::sync::OnceLock<wgpu::ComputePipeline>; SampleProbe::COUNT],
}

/// The 16-bit output constant, set in every pipeline built from the 16-bit shader.
const HIGH_PRECISION_OUTPUT: (&str, f64) = ("HIGH_PRECISION_OUTPUT", 1.0);

impl HighPrecisionPipeline {
    /// A sample probe's 16-bit pipeline, compiled on first use.
    fn sample_probe(&self, device: &wgpu::Device, probe: SampleProbe) -> &wgpu::ComputePipeline {
        self.sample_probes[probe.index()].get_or_init(|| {
            sample_probe_pipeline(
                device,
                &self.layout,
                &self.module,
                &[
                    HIGH_PRECISION_OUTPUT,
                    ("SAMPLE_PROBE", probe.shader_value()),
                ],
            )
        })
    }
}

/// A sample probe's pipeline: the image shader's `main` with `SAMPLE_PROBE` overridden.
fn sample_probe_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    constants: &[(&str, f64)],
) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Sample Probe Pipeline"),
        layout: Some(layout),
        module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions {
            constants,
            ..Default::default()
        },
        cache: None,
    })
}

pub struct GpuProcessor {
    context: GpuContext,
    pipelines: Arc<GpuPipelines>,
    blur_params_buffer: wgpu::Buffer,

    flare_params_buffer: wgpu::Buffer,
    flare_threshold_view: wgpu::TextureView,
    flare_ghosts_view: wgpu::TextureView,
    flare_final_view: wgpu::TextureView,

    high_precision_tile: std::sync::OnceLock<HighPrecisionTile>,
    tile_output_size: wgpu::Extent3d,
    adjustments_buffer: wgpu::Buffer,
    ping_pong_view: wgpu::TextureView,
    sharpness_blur_view: wgpu::TextureView,
    tonal_blur_view: wgpu::TextureView,
    clarity_blur_view: wgpu::TextureView,
    structure_blur_view: wgpu::TextureView,
    /// What the four blur textures hold; `None` until a render has filled them all.
    blur_cache: std::sync::Mutex<Option<BlurCacheKey>>,
    /// Motion-blurred inputs by `motion_blur::cache_key`, newest last.
    motion_cache: std::sync::Mutex<Vec<(u64, Arc<MotionBlurred>)>>,
    /// The grain level of each input texture (by generation), measured once per upload.
    motion_grain: std::sync::Mutex<Vec<(u64, f32)>>,
    /// The noise profile of each input texture (by generation), measured once per upload.
    noise_profiles: std::sync::Mutex<Vec<(u64, Arc<crate::noise_reduction::NoiseProfile>)>>,
    /// Noise-reduced inputs by `noise_reduction::Denoise::cache_key`, newest last.
    denoise_cache: std::sync::Mutex<Vec<(u64, Arc<Denoised>)>>,
    /// The guided filter's textures of each input texture, newest last.
    guided_cache: std::sync::Mutex<Vec<(GuidedCacheKey, Arc<GuidedTextures>)>>,

    pub tile_output_texture: wgpu::Texture,
    pub tile_output_texture_view: wgpu::TextureView,
    pub working_texture: wgpu::Texture,
    pub working_texture_view: wgpu::TextureView,
    pub output_texture: wgpu::Texture,
    pub output_texture_view: wgpu::TextureView,
}

struct HighPrecisionTile {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

enum RenderedPixels {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

/// The image-processing shader's files, joined in this order: upstream's `shader.wgsl`
/// (bindings, adjustment layout, `main`), then one file per fork feature, so engine ports
/// from upstream touch only `shader.wgsl`. WGSL declarations may come in any order.
const IMAGE_SHADER_FILES: [&str; 11] = [
    include_str!("shaders/shader.wgsl"),
    include_str!("shaders/image/output.wgsl"),
    include_str!("shaders/image/sample_probe.wgsl"),
    include_str!("shaders/image/blend_modes.wgsl"),
    include_str!("shaders/image/point_color.wgsl"),
    include_str!("shaders/image/monochrome_mix.wgsl"),
    include_str!("shaders/image/natural_tonemap.wgsl"),
    include_str!("shaders/image/glow_colour.wgsl"),
    include_str!("shaders/image/custom_profile.wgsl"),
    include_str!("shaders/image/zone_tint.wgsl"),
    include_str!("shaders/image/slider_preview.wgsl"),
];

/// The image-processing shader with the constants it shares with Rust.
pub(crate) fn image_shader_source() -> String {
    let mut source = crate::tone_mapping::natural_wgsl_constants();
    source.push_str(&crate::monochrome_mix::wgsl_constants());
    for file in IMAGE_SHADER_FILES {
        source.push('\n');
        source.push_str(file);
    }
    source
}

/// The 16-bit output shader: `main` writes 16-bit integer codes (`rgba16uint`)
/// through `store_output`, so 16-bit TIFFs keep full precision (half floats keep
/// only 11 bits, steps of about 32 codes near white).
fn high_precision_shader_source() -> String {
    image_shader_source()
        .replace(
            "output_texture: texture_storage_2d<rgba8unorm, write>",
            "output_texture: texture_storage_2d<rgba16uint, write>",
        )
        .replace(
            "textureStore(output_texture, coords, color);",
            "textureStore(output_texture, coords, encode_unorm16(color));",
        )
}

/// A custom profile's table as a 3D texture, in full float: its shaper-encoded values are
/// indexed exactly (`textureLoad`), so half floats would cost precision for nothing.
pub(crate) fn upload_profile_table(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    profile: &ProfileTable,
) -> wgpu::TextureView {
    let rgba: Vec<f32> = profile
        .data
        .chunks_exact(3)
        .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 1.0])
        .collect();
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("Custom Profile 3D Texture"),
                size: wgpu::Extent3d {
                    width: profile.size,
                    height: profile.size,
                    depth_or_array_layers: profile.size,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            TextureDataOrder::MipMajor,
            bytemuck::cast_slice(&rgba),
        )
        .create_view(&Default::default())
}

const FLARE_MAP_SIZE: u32 = 512;
/// The custom profile's table (`profile_texture` in `shader.wgsl`).
const PROFILE_BINDING: u32 = 12;

impl GpuPipelines {
    /// Motion Blur's pipelines, compiled on first use.
    pub(crate) fn motion_blur(
        &self,
        device: &wgpu::Device,
    ) -> &crate::motion_blur::MotionBlurPipelines {
        self.motion_blur
            .get_or_init(|| crate::motion_blur::MotionBlurPipelines::new(device))
    }

    pub(crate) fn new(device: &wgpu::Device) -> Self {
        const MAX_MASK_BINDINGS: u32 = 1;

        let blur_shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Blur Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/blur.wgsl").into()),
        });

        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Blur BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let blur_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Blur Pipeline Layout"),
            bind_group_layouts: &[Some(&blur_bgl)],
            immediate_size: 0,
        });

        let h_blur_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Horizontal Blur Pipeline"),
            layout: Some(&blur_pipeline_layout),
            module: &blur_shader_module,
            entry_point: Some("horizontal_blur"),
            compilation_options: Default::default(),
            cache: None,
        });

        let v_blur_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Vertical Blur Pipeline"),
            layout: Some(&blur_pipeline_layout),
            module: &blur_shader_module,
            entry_point: Some("vertical_blur"),
            compilation_options: Default::default(),
            cache: None,
        });

        let flare_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Flare Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/flare.wgsl").into()),
        });

        let flare_bgl_0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Flare BGL 0"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let flare_bgl_1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Flare BGL 1"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });

        let flare_threshold_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Flare Threshold Layout"),
                bind_group_layouts: &[Some(&flare_bgl_0)],
                immediate_size: 0,
            });

        let flare_ghosts_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Flare Ghosts Layout"),
            bind_group_layouts: &[Some(&flare_bgl_0), Some(&flare_bgl_1)],
            immediate_size: 0,
        });

        let flare_threshold_pipeline =
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Flare Threshold Pipeline"),
                layout: Some(&flare_threshold_layout),
                module: &flare_shader,
                entry_point: Some("threshold_main"),
                compilation_options: Default::default(),
                cache: None,
            });

        let flare_ghosts_pipeline =
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Flare Ghosts Pipeline"),
                layout: Some(&flare_ghosts_layout),
                module: &flare_shader,
                entry_point: Some("ghosts_main"),
                compilation_options: Default::default(),
                cache: None,
            });

        let flare_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Flare Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Image Processing Shader"),
            source: wgpu::ShaderSource::Wgsl(image_shader_source().into()),
        });

        let mut bind_group_layout_entries = vec![
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ];

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        });

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 3 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 4 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
            count: None,
        });

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 5 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 6 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 7 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 8 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 9 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 10 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: PROFILE_BINDING,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
            count: None,
        });
        for binding in GUIDED_BINDINGS.into_iter().chain([DISPLAY_HAZE_BINDING]) {
            bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            });
        }

        let main_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Main BGL"),
            entries: &bind_group_layout_entries,
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Pipeline Layout"),
            bind_group_layouts: &[Some(&main_bgl)],
            immediate_size: 0,
        });

        let main_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader_module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let dummy_texture_desc = wgpu::TextureDescriptor {
            label: Some("Dummy Texture"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let dummy_blur_texture = device.create_texture(&dummy_texture_desc);
        let dummy_blur_view = dummy_blur_texture.create_view(&Default::default());

        let dummy_lut_texture = device.create_texture(&wgpu::TextureDescriptor {
            dimension: wgpu::TextureDimension::D3,
            ..dummy_texture_desc
        });
        let dummy_lut_view = dummy_lut_texture.create_view(&Default::default());
        let dummy_lut_sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());

        Self {
            blur_bgl,
            h_blur_pipeline,
            v_blur_pipeline,
            flare_bgl_0,
            flare_bgl_1,
            flare_threshold_pipeline,
            flare_ghosts_pipeline,
            flare_sampler,
            main_bgl_entries: bind_group_layout_entries,
            main_bgl,
            main_pipeline_layout: pipeline_layout,
            main_shader_module: shader_module,
            main_pipeline,
            sample_probes: Default::default(),
            high_precision: std::sync::OnceLock::new(),
            motion_blur: std::sync::OnceLock::new(),
            guided: GuidedFilterPipelines::new(device),
            dummy_blur_view,
            dummy_lut_view,
            dummy_lut_sampler,
        }
    }

    /// A sample probe's pipeline, compiled on first use (only targeted adjustments need it).
    fn sample_probe(&self, device: &wgpu::Device, probe: SampleProbe) -> &wgpu::ComputePipeline {
        self.sample_probes[probe.index()].get_or_init(|| {
            sample_probe_pipeline(
                device,
                &self.main_pipeline_layout,
                &self.main_shader_module,
                &[("SAMPLE_PROBE", probe.shader_value())],
            )
        })
    }

    /// The 16-bit output pipeline, compiled on first use (only 16-bit exports need it).
    fn high_precision(&self, device: &wgpu::Device) -> &HighPrecisionPipeline {
        self.high_precision.get_or_init(|| {
            let mut bind_group_layout_entries = self.main_bgl_entries.clone();
            bind_group_layout_entries[1].ty = wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format: HIGH_PRECISION_OUTPUT_FORMAT,
                view_dimension: wgpu::TextureViewDimension::D2,
            };
            let high_precision_bgl =
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("High Precision Main BGL"),
                    entries: &bind_group_layout_entries,
                });
            let high_precision_pipeline_layout =
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("High Precision Pipeline Layout"),
                    bind_group_layouts: &[Some(&high_precision_bgl)],
                    immediate_size: 0,
                });
            let high_precision_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("High Precision Image Processing Shader"),
                source: wgpu::ShaderSource::Wgsl(high_precision_shader_source().into()),
            });
            let high_precision_pipeline =
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("High Precision Compute Pipeline"),
                    layout: Some(&high_precision_pipeline_layout),
                    module: &high_precision_shader,
                    entry_point: Some("main"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[HIGH_PRECISION_OUTPUT],
                        ..Default::default()
                    },
                    cache: None,
                });
            HighPrecisionPipeline {
                bgl: high_precision_bgl,
                layout: high_precision_pipeline_layout,
                module: high_precision_shader,
                pipeline: high_precision_pipeline,
                sample_probes: Default::default(),
            }
        })
    }
}

impl GpuProcessor {
    pub fn new(context: GpuContext, max_width: u32, max_height: u32) -> Result<Self, String> {
        let pipelines = context.pipelines();
        let device = &context.device;

        let blur_params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Blur Params Buffer"),
            size: std::mem::size_of::<BlurParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let flare_params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Flare Params Buffer"),
            size: std::mem::size_of::<FlareParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let flare_tex_desc = wgpu::TextureDescriptor {
            label: Some("Flare Tex"),
            size: wgpu::Extent3d {
                width: FLARE_MAP_SIZE,
                height: FLARE_MAP_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        };

        let flare_threshold_texture = device.create_texture(&flare_tex_desc);
        let flare_threshold_view = flare_threshold_texture.create_view(&Default::default());
        let flare_ghosts_texture = device.create_texture(&flare_tex_desc);
        let flare_ghosts_view = flare_ghosts_texture.create_view(&Default::default());
        let flare_final_texture = device.create_texture(&flare_tex_desc);
        let flare_final_view = flare_final_texture.create_view(&Default::default());

        let adjustments_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Adjustments Buffer"),
            size: std::mem::size_of::<AllAdjustments>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let max_tile_size = wgpu::Extent3d {
            width: max_width,
            height: max_height,
            depth_or_array_layers: 1,
        };

        let reusable_texture_desc = wgpu::TextureDescriptor {
            label: None,
            size: max_tile_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        };

        let ping_pong_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Ping Pong Texture"),
            ..reusable_texture_desc
        });
        let ping_pong_view = ping_pong_texture.create_view(&Default::default());

        let sharpness_blur_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Sharpness Blur Texture"),
            ..reusable_texture_desc
        });
        let sharpness_blur_view = sharpness_blur_texture.create_view(&Default::default());

        let tonal_blur_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Tonal Blur Texture"),
            ..reusable_texture_desc
        });
        let tonal_blur_view = tonal_blur_texture.create_view(&Default::default());

        let clarity_blur_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Clarity Blur Texture"),
            ..reusable_texture_desc
        });
        let clarity_blur_view = clarity_blur_texture.create_view(&Default::default());

        let structure_blur_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Structure Blur Texture"),
            ..reusable_texture_desc
        });
        let structure_blur_view = structure_blur_texture.create_view(&Default::default());

        let tile_output_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Tile Output Texture"),
            size: max_tile_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let tile_output_texture_view = tile_output_texture.create_view(&Default::default());

        let working_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Working Output Texture"),
            size: max_tile_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let working_texture_view = working_texture.create_view(&Default::default());

        let output_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Full Output Texture"),
            size: max_tile_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let output_texture_view = output_texture.create_view(&Default::default());

        Ok(Self {
            context,
            pipelines,
            blur_params_buffer,
            flare_params_buffer,
            flare_threshold_view,
            flare_ghosts_view,
            flare_final_view,
            high_precision_tile: std::sync::OnceLock::new(),
            tile_output_size: max_tile_size,
            adjustments_buffer,
            ping_pong_view,
            sharpness_blur_view,
            tonal_blur_view,
            clarity_blur_view,
            structure_blur_view,
            blur_cache: std::sync::Mutex::new(None),
            motion_cache: std::sync::Mutex::new(Vec::new()),
            motion_grain: std::sync::Mutex::new(Vec::new()),
            noise_profiles: std::sync::Mutex::new(Vec::new()),
            denoise_cache: std::sync::Mutex::new(Vec::new()),
            guided_cache: std::sync::Mutex::new(Vec::new()),
            tile_output_texture,
            tile_output_texture_view,
            working_texture,
            working_texture_view,
            output_texture,
            output_texture_view,
        })
    }

    /// The mask bitmaps as one texture array (at least two layers, as the shader binds an array).
    fn mask_texture_view(
        &self,
        mask_bitmaps: &[ImageBuffer<Luma<u8>, Vec<u8>>],
        width: u32,
        height: u32,
    ) -> wgpu::TextureView {
        let mask_layer_count = mask_bitmaps
            .len()
            .clamp(crate::gpu_compute::MIN_ARRAY_LAYERS as usize, MAX_MASKS)
            as u32;
        let buffer_size = (width as usize) * (height as usize) * (mask_layer_count as usize);
        let mut mask_texture_data = Vec::with_capacity(buffer_size);
        for mask_bitmap in mask_bitmaps.iter().take(MAX_MASKS) {
            mask_texture_data.extend_from_slice(mask_bitmap.as_raw());
        }
        mask_texture_data.resize(buffer_size, 0);
        let mask_texture = self.context.device.create_texture_with_data(
            &self.context.queue,
            &wgpu::TextureDescriptor {
                label: Some("Full Mask Texture Array"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: mask_layer_count,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                // COPY_SRC: motion blur copies the masks before blurring them with the image.
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            },
            TextureDataOrder::MipMajor,
            &mask_texture_data,
        );
        mask_texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    }

    /// Runs the request's motion blurs on `input` (cached per input, masks, depth and blur
    /// settings), or `None` when there is nothing to blur.
    fn motion_blurred(
        &self,
        input: &RenderInput,
        request: &RenderRequest,
        mask_view: &wgpu::TextureView,
    ) -> Result<Option<Arc<MotionBlurred>>, String> {
        let motion = &request.motion_blur;
        if motion.blurs.is_empty() {
            return Ok(None);
        }

        let key = crate::motion_blur::cache_key(
            input.generation,
            mask_key(request.mask_bitmaps),
            motion.depth.as_deref(),
            &motion.blurs,
        );
        let mut cache = self.motion_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, blurred)) = cache.iter().find(|(k, _)| *k == key) {
            return Ok(Some(Arc::clone(blurred)));
        }

        let is_raw = request.adjustments.global.is_raw_image;
        let grain = {
            let mut grains = self.motion_grain.lock().unwrap_or_else(|e| e.into_inner());
            match grains
                .iter()
                .find(|(generation, _)| *generation == input.generation)
            {
                Some((_, grain)) => *grain,
                None => {
                    let grain = crate::motion_blur::estimate_grain(
                        &self.context,
                        input.texture_view,
                        (input.width, input.height),
                        is_raw == 1,
                    )
                    .unwrap_or_else(|error| {
                        log::warn!("Motion blur grain estimate failed: {}", error);
                        0.0
                    });
                    if grains.len() >= MOTION_CACHE_ENTRIES {
                        grains.remove(0);
                    }
                    grains.push((input.generation, grain));
                    grain
                }
            }
        };
        let device = &self.context.device;
        let pipelines = self.pipelines.motion_blur(device);
        let depth = motion.depth.as_deref().map(|map| {
            (
                pipelines.upload_depth(device, &self.context.queue, map),
                map,
            )
        });

        let Some(output) = crate::motion_blur::render(
            &self.context,
            pipelines,
            input.texture_view,
            (input.width, input.height),
            is_raw,
            grain,
            &motion.blurs,
            request.mask_bitmaps,
            mask_view,
            depth.as_ref().map(|(view, map)| (view, *map)),
        )?
        else {
            return Ok(None);
        };
        let blurred = Arc::new(MotionBlurred {
            _texture: output.texture,
            view: output.view,
            mask_view: output.mask_view,
            generation: NEXT_INPUT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        });
        if cache.len() >= MOTION_CACHE_ENTRIES {
            cache.remove(0);
        }
        cache.push((key, Arc::clone(&blurred)));
        Ok(Some(blurred))
    }

    /// The noise profile of `input`'s guide (the input before noise reduction), measured on
    /// its first render with noise reduction. `unblurred` gives the guide without lens blur
    /// (`RenderSource::render_without_lens_blur`), which is measured in its place.
    fn noise_profile(
        &self,
        input: &RenderInput,
        is_raw: bool,
        unblurred: impl FnOnce() -> Option<Result<crate::gpu_compute::Slot, String>>,
    ) -> Result<Arc<crate::noise_reduction::NoiseProfile>, String> {
        let mut profiles = self
            .noise_profiles
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((_, profile)) = profiles
            .iter()
            .find(|(generation, _)| *generation == input.guide_generation)
        {
            return Ok(Arc::clone(profile));
        }
        let unblurred = unblurred().transpose()?;
        let profile = Arc::new(crate::noise_reduction::estimate(
            &self.context,
            unblurred
                .as_ref()
                .map_or(input.guide_view, |slot| &slot.view),
            (input.width, input.height),
            is_raw,
        )?);
        if profiles.len() >= GUIDED_CACHE_ENTRIES {
            profiles.remove(0);
        }
        profiles.push((input.guide_generation, Arc::clone(&profile)));
        Ok(profile)
    }

    /// The request's noise reduction of `input` (cached per input, masks and amounts), or
    /// `None` when it sets none or the photo is too small to measure its noise. `texel_scale`
    /// is `RenderSource::texel_scale`; `unblurred` is `noise_profile`'s.
    fn denoised(
        &self,
        input: &RenderInput,
        request: &RenderRequest,
        mask_view: &wgpu::TextureView,
        texel_scale: f32,
        unblurred: impl FnOnce() -> Option<Result<crate::gpu_compute::Slot, String>>,
    ) -> Result<Option<Arc<Denoised>>, String> {
        let layers = request.mask_bitmaps.len().min(MAX_MASKS) as u32;
        let Some(denoise) = crate::noise_reduction::Denoise::new(&request.adjustments, layers)
        else {
            return Ok(None);
        };
        let masks = if denoise.masked() {
            mask_key(request.mask_bitmaps)
        } else {
            0
        };
        let key = denoise.cache_key(input.generation, masks);
        let mut cache = self.denoise_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, denoised)) = cache.iter().find(|(k, _)| *k == key) {
            return Ok(Some(Arc::clone(denoised)));
        }
        let is_raw = request.adjustments.global.is_raw_image == 1;
        let profile = self.noise_profile(input, is_raw, unblurred)?;
        if !profile.usable() {
            return Ok(None);
        }
        let size = (input.width, input.height);
        let slot = crate::gpu_compute::encode(&self.context, |enc| {
            denoise.encode(
                enc,
                input.texture_view,
                size,
                texel_scale,
                is_raw,
                mask_view,
                &profile,
            )
        })?;
        let denoised = Arc::new(Denoised {
            slot,
            generation: NEXT_INPUT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        });
        if cache.len() >= DENOISE_CACHE_ENTRIES {
            cache.remove(0);
        }
        cache.push((key, Arc::clone(&denoised)));
        Ok(Some(denoised))
    }

    /// The guided filter's textures of `input`'s guide, built on its first render that needs
    /// them and rebuilt in full when a later render needs more than Sharpening's band.
    fn guided_textures(
        &self,
        input: &RenderInput,
        is_raw: u32,
        need: GuidedNeed,
    ) -> Arc<GuidedTextures> {
        let key = (input.guide_generation, is_raw);
        let mut cache = self.guided_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = cache.iter().position(|(k, _)| *k == key) {
            if cache[index].1.covers(need) {
                return Arc::clone(&cache[index].1);
            }
            cache.remove(index);
        }
        let textures = Arc::new(crate::guided_filter::build(
            &self.context,
            &self.pipelines.guided,
            input.guide_view,
            (input.width, input.height),
            is_raw,
            need,
        ));
        if cache.len() >= GUIDED_CACHE_ENTRIES {
            cache.remove(0);
        }
        cache.push((key, Arc::clone(&textures)));
        textures
    }

    fn high_precision_tile(&self) -> &HighPrecisionTile {
        self.high_precision_tile.get_or_init(|| {
            let texture = self
                .context
                .device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("High Precision Tile Output Texture"),
                    size: self.tile_output_size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: HIGH_PRECISION_OUTPUT_FORMAT,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
            let view = texture.create_view(&Default::default());
            HighPrecisionTile { texture, view }
        })
    }

    fn run(
        &self,
        input: RenderInput,
        mask_texture_view: &wgpu::TextureView,
        request: RenderRequest,
        skip_cpu_readback: bool,
        output_to_display: bool,
        output_precision: RenderOutputPrecision,
    ) -> Result<(RenderedPixels, u32, u32, u32, u32), String> {
        let input_texture_view = input.texture_view;
        let (width, height) = (input.width, input.height);
        let device = &self.context.device;
        let queue = &self.context.queue;
        let scale = (width.min(height) as f32) / 1080.0;
        const MAX_MASK_BINDINGS: u32 = 1;

        if output_precision == RenderOutputPrecision::SixteenBit
            && (skip_cpu_readback || output_to_display)
        {
            return Err(
                "High-precision GPU output is only supported for CPU-readback renders.".to_string(),
            );
        }
        if request.probe.is_some() && (skip_cpu_readback || output_to_display) {
            return Err("Sample probes are only supported for CPU-readback renders.".into());
        }

        let high_precision_tile = if output_precision == RenderOutputPrecision::SixteenBit {
            Some(self.high_precision_tile())
        } else {
            None
        };
        let (output_pipeline, output_bgl, output_tile_texture, output_tile_view, bytes_per_pixel) =
            if let Some(high_precision_tile) = high_precision_tile {
                let high_precision = self.pipelines.high_precision(&self.context.device);
                (
                    match request.probe {
                        Some(probe) => high_precision.sample_probe(device, probe),
                        None => &high_precision.pipeline,
                    },
                    &high_precision.bgl,
                    &high_precision_tile.texture,
                    &high_precision_tile.view,
                    8,
                )
            } else {
                (
                    match request.probe {
                        Some(probe) => self.pipelines.sample_probe(device, probe),
                        None => &self.pipelines.main_pipeline,
                    },
                    &self.pipelines.main_bgl,
                    &self.tile_output_texture,
                    &self.tile_output_texture_view,
                    4,
                )
            };

        let bounds = request.roi.unwrap_or(Roi {
            x: 0,
            y: 0,
            width,
            height,
        });
        let out_width = bounds.width;
        let out_height = bounds.height;
        let (lut_texture_view, lut_sampler) = if let Some(lut_arc) = &request.lut {
            let lut_data = &lut_arc.data;
            let size = lut_arc.size;
            let mut rgba_lut_data_f16 = Vec::with_capacity(lut_data.len() / 3 * 4);
            for chunk in lut_data.chunks_exact(3) {
                rgba_lut_data_f16.push(f16::from_f32(chunk[0]));
                rgba_lut_data_f16.push(f16::from_f32(chunk[1]));
                rgba_lut_data_f16.push(f16::from_f32(chunk[2]));
                rgba_lut_data_f16.push(f16::ONE);
            }
            let lut_texture = device.create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("LUT 3D Texture"),
                    size: wgpu::Extent3d {
                        width: size,
                        height: size,
                        depth_or_array_layers: size,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D3,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                },
                TextureDataOrder::MipMajor,
                bytemuck::cast_slice(&rgba_lut_data_f16),
            );
            let view = lut_texture.create_view(&Default::default());
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            });
            (view, sampler)
        } else {
            (
                self.pipelines.dummy_lut_view.clone(),
                self.pipelines.dummy_lut_sampler.clone(),
            )
        };

        let profile_texture_view = request
            .profile
            .as_ref()
            .map(|profile| upload_profile_table(device, queue, profile));

        let mut adjustments = request.adjustments;
        // Without its table a profile or LUT cannot render (a LUT file moved or missing on
        // this machine), so the photo renders without it rather than mixing in the empty
        // placeholder's black.
        if profile_texture_view.is_none() {
            adjustments.global.has_profile = 0;
        }
        if request.lut.is_none() {
            adjustments.global.has_lut = 0;
        }
        let flare_amount = flare_generation_amount(&adjustments);
        if flare_amount > 0.0 {
            let mut encoder = device.create_command_encoder(&Default::default());

            let aspect_ratio = if height > 0 {
                width as f32 / height as f32
            } else {
                1.0
            };
            let f_params = FlareParams {
                amount: flare_amount,
                is_raw: adjustments.global.is_raw_image,
                exposure: adjustments.global.exposure,
                brightness: adjustments.global.brightness,
                contrast: adjustments.global.contrast,
                whites: adjustments.global.whites,
                aspect_ratio,
                _pad: 0.0,
            };
            queue.write_buffer(&self.flare_params_buffer, 0, bytemuck::bytes_of(&f_params));

            let bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Flare BG0"),
                layout: &self.pipelines.flare_bgl_0,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(input_texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.flare_threshold_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.flare_params_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.pipelines.flare_sampler),
                    },
                ],
            });

            {
                let mut cpass = encoder.begin_compute_pass(&Default::default());
                cpass.set_pipeline(&self.pipelines.flare_threshold_pipeline);
                cpass.set_bind_group(0, &bg0, &[]);
                cpass.dispatch_workgroups(FLARE_MAP_SIZE / 16, FLARE_MAP_SIZE / 16, 1);
            }

            let bg0_ghosts = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Flare BG0 Ghosts"),
                layout: &self.pipelines.flare_bgl_0,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(input_texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.flare_final_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.flare_params_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.pipelines.flare_sampler),
                    },
                ],
            });

            let bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Flare BG1"),
                layout: &self.pipelines.flare_bgl_1,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.flare_threshold_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.flare_ghosts_view),
                    },
                ],
            });

            {
                let mut cpass = encoder.begin_compute_pass(&Default::default());
                cpass.set_pipeline(&self.pipelines.flare_ghosts_pipeline);
                cpass.set_bind_group(0, &bg0_ghosts, &[]);
                cpass.set_bind_group(1, &bg1, &[]);
                cpass.dispatch_workgroups(FLARE_MAP_SIZE / 16, FLARE_MAP_SIZE / 16, 1);
            }

            queue.submit(Some(encoder.finish()));
        }
        profile_mark(device, "LUT and flare");

        const TILE_SIZE: u32 = 2048;
        const TILE_OVERLAP: u32 = 128;

        let output_len = if skip_cpu_readback {
            0
        } else {
            (out_width * out_height * 4) as usize
        };
        let mut final_pixels = match output_precision {
            RenderOutputPrecision::EightBit => RenderedPixels::U8(vec![0u8; output_len]),
            RenderOutputPrecision::SixteenBit => RenderedPixels::U16(vec![0u16; output_len]),
        };

        let guided_need = crate::guided_filter::need(&adjustments);
        let guided = (guided_need != GuidedNeed::None)
            .then(|| self.guided_textures(&input, adjustments.global.is_raw_image, guided_need));
        let guided_views = match &guided {
            Some(guided) => guided.views(&self.pipelines.dummy_blur_view),
            None => [&self.pipelines.dummy_blur_view; GUIDED_BINDINGS.len()],
        };
        profile_mark(device, "guided filter");

        // The main shader's bindings but its output and `DISPLAY_HAZE_BINDING`, the same for
        // the Dehaze probe and every tile.
        let mut shared_entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(input_texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: self.adjustments_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(mask_texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 3 + MAX_MASK_BINDINGS,
                resource: wgpu::BindingResource::TextureView(&lut_texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 4 + MAX_MASK_BINDINGS,
                resource: wgpu::BindingResource::Sampler(&lut_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 5 + MAX_MASK_BINDINGS,
                resource: wgpu::BindingResource::TextureView(&self.sharpness_blur_view),
            },
            wgpu::BindGroupEntry {
                binding: 6 + MAX_MASK_BINDINGS,
                resource: wgpu::BindingResource::TextureView(&self.tonal_blur_view),
            },
            wgpu::BindGroupEntry {
                binding: 7 + MAX_MASK_BINDINGS,
                resource: wgpu::BindingResource::TextureView(&self.clarity_blur_view),
            },
            wgpu::BindGroupEntry {
                binding: 8 + MAX_MASK_BINDINGS,
                resource: wgpu::BindingResource::TextureView(&self.structure_blur_view),
            },
            wgpu::BindGroupEntry {
                binding: 9 + MAX_MASK_BINDINGS,
                resource: wgpu::BindingResource::TextureView(if flare_amount > 0.0 {
                    &self.flare_ghosts_view
                } else {
                    &self.pipelines.dummy_blur_view
                }),
            },
            wgpu::BindGroupEntry {
                binding: 10 + MAX_MASK_BINDINGS,
                resource: wgpu::BindingResource::Sampler(&self.pipelines.flare_sampler),
            },
            wgpu::BindGroupEntry {
                binding: PROFILE_BINDING,
                resource: wgpu::BindingResource::TextureView(
                    profile_texture_view
                        .as_ref()
                        .unwrap_or(&self.pipelines.dummy_lut_view),
                ),
            },
        ];
        shared_entries.extend(GUIDED_BINDINGS.into_iter().zip(guided_views).map(
            |(binding, view)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            },
        ));

        // Dehaze version 2's positive Dehaze measures its haze on the picture before it
        // (decision 22): a probe renders the photo on the haze grid, without the effects it
        // cannot show (`dehaze_probe_adjustments`), and the haze passes run on that.
        let display_haze = clears_haze_v2(&adjustments).then(|| {
            let (probe_width, probe_height) = crate::guided_filter::haze_grid(width, height);
            let probe = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Dehaze Probe"),
                size: wgpu::Extent3d {
                    width: probe_width,
                    height: probe_height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let probe_view = probe.create_view(&Default::default());
            queue.write_buffer(
                &self.adjustments_buffer,
                0,
                bytemuck::bytes_of(&dehaze_probe_adjustments(&adjustments)),
            );
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Dehaze Probe Bind Group"),
                layout: &self.pipelines.main_bgl,
                entries: &main_entries(
                    &shared_entries,
                    &probe_view,
                    &self.pipelines.dummy_blur_view,
                ),
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(self.pipelines.sample_probe(device, SampleProbe::DehazeBase));
                pass.set_bind_group(0, &bind_group, &[]);
                pass.dispatch_workgroups(probe_width.div_ceil(8), probe_height.div_ceil(8), 1);
            }
            queue.submit(Some(encoder.finish()));
            crate::guided_filter::build_display_haze(
                &self.context,
                &self.pipelines.guided,
                &probe_view,
                (width, height),
            )
        });
        let display_haze_view = display_haze
            .as_ref()
            .unwrap_or(&self.pipelines.dummy_blur_view);
        profile_mark(device, "dehaze probe");

        let blur_cache_key = BlurCacheKey {
            input_generation: input.generation,
            bounds: (bounds.x, bounds.y, bounds.width, bounds.height),
        };
        let blurs_are_cached = {
            let mut blur_cache = self.blur_cache.lock().unwrap();
            let cached = *blur_cache == Some(blur_cache_key);
            if !cached {
                // Cleared until every tile below has refreshed its part.
                *blur_cache = None;
            }
            cached
        };

        let start_tile_x = bounds.x / TILE_SIZE;
        let start_tile_y = bounds.y / TILE_SIZE;
        let end_tile_x = (bounds.x + bounds.width).div_ceil(TILE_SIZE);
        let end_tile_y = (bounds.y + bounds.height).div_ceil(TILE_SIZE);

        for tile_y in start_tile_y..end_tile_y {
            for tile_x in start_tile_x..end_tile_x {
                let x_start_unclamped = tile_x * TILE_SIZE;
                let y_start_unclamped = tile_y * TILE_SIZE;

                let x_start = x_start_unclamped.max(bounds.x);
                let y_start = y_start_unclamped.max(bounds.y);
                let x_end = (x_start_unclamped + TILE_SIZE)
                    .min(bounds.x + bounds.width)
                    .min(width);
                let y_end = (y_start_unclamped + TILE_SIZE)
                    .min(bounds.y + bounds.height)
                    .min(height);

                let tile_width = x_end - x_start;
                let tile_height = y_end - y_start;

                let input_x_start = (x_start as i32 - TILE_OVERLAP as i32).max(0) as u32;
                let input_y_start = (y_start as i32 - TILE_OVERLAP as i32).max(0) as u32;
                let input_x_end = (x_end + TILE_OVERLAP).min(width);
                let input_y_end = (y_end + TILE_OVERLAP).min(height);
                let input_width = input_x_end - input_x_start;
                let input_height = input_y_end - input_y_start;

                let input_texture_size = wgpu::Extent3d {
                    width: input_width,
                    height: input_height,
                    depth_or_array_layers: 1,
                };

                let run_blur = |base_radius: f32, output_view: &wgpu::TextureView| {
                    let radius = (base_radius * scale).ceil().max(1.0) as u32;

                    let params = BlurParams {
                        radius,
                        tile_offset_x: input_x_start,
                        tile_offset_y: input_y_start,
                        input_width,
                        input_height,
                        output_start_x: x_start,
                        output_start_y: y_start,
                        output_end_x: x_end,
                        output_end_y: y_end,
                        _pad1: 0,
                        _pad2: 0,
                        _pad3: 0,
                    };
                    queue.write_buffer(&self.blur_params_buffer, 0, bytemuck::bytes_of(&params));

                    let mut blur_encoder = device.create_command_encoder(&Default::default());

                    let h_blur_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("H-Blur BG"),
                        layout: &self.pipelines.blur_bgl,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(input_texture_view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(&self.ping_pong_view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: self.blur_params_buffer.as_entire_binding(),
                            },
                        ],
                    });

                    {
                        let mut cpass = blur_encoder.begin_compute_pass(&Default::default());
                        cpass.set_pipeline(&self.pipelines.h_blur_pipeline);
                        cpass.set_bind_group(0, &h_blur_bg, &[]);
                        cpass.dispatch_workgroups(input_width.div_ceil(256), input_height, 1);
                    }

                    let v_blur_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("V-Blur BG"),
                        layout: &self.pipelines.blur_bgl,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(&self.ping_pong_view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(output_view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: self.blur_params_buffer.as_entire_binding(),
                            },
                        ],
                    });

                    {
                        let mut cpass = blur_encoder.begin_compute_pass(&Default::default());
                        cpass.set_pipeline(&self.pipelines.v_blur_pipeline);
                        cpass.set_bind_group(0, &v_blur_bg, &[]);
                        cpass.dispatch_workgroups(input_width, input_height.div_ceil(256), 1);
                    }

                    queue.submit(Some(blur_encoder.finish()));
                };

                if !blurs_are_cached {
                    run_blur(1.0, &self.sharpness_blur_view);
                    run_blur(3.5, &self.tonal_blur_view);
                    run_blur(8.0, &self.clarity_blur_view);
                    run_blur(40.0, &self.structure_blur_view);
                }
                profile_mark(device, "blurs");

                let mut main_encoder = device.create_command_encoder(&Default::default());

                let mut tile_adjustments = adjustments;
                tile_adjustments.tile_offset_x = input_x_start;
                tile_adjustments.tile_offset_y = input_y_start;
                queue.write_buffer(
                    &self.adjustments_buffer,
                    0,
                    bytemuck::bytes_of(&tile_adjustments),
                );

                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Tile Bind Group"),
                    layout: output_bgl,
                    entries: &main_entries(&shared_entries, output_tile_view, display_haze_view),
                });

                {
                    let mut compute_pass = main_encoder.begin_compute_pass(&Default::default());
                    compute_pass.set_pipeline(output_pipeline);
                    compute_pass.set_bind_group(0, &bind_group, &[]);
                    compute_pass.dispatch_workgroups(
                        input_width.div_ceil(8),
                        input_height.div_ceil(8),
                        1,
                    );
                }

                let crop_x_start = x_start - input_x_start;
                let crop_y_start = y_start - input_y_start;

                if output_to_display {
                    main_encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &self.tile_output_texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d {
                                x: crop_x_start,
                                y: crop_y_start,
                                z: 0,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: &self.working_texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d {
                                x: x_start,
                                y: y_start,
                                z: 0,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: tile_width,
                            height: tile_height,
                            depth_or_array_layers: 1,
                        },
                    );
                }

                queue.submit(Some(main_encoder.finish()));
                profile_mark(device, "main shader");

                if !skip_cpu_readback {
                    let processed_tile_data = read_texture_data_roi(
                        device,
                        queue,
                        output_tile_texture,
                        wgpu::Origin3d::ZERO,
                        input_texture_size,
                        bytes_per_pixel,
                    )?;

                    match &mut final_pixels {
                        RenderedPixels::U8(final_pixels) => {
                            for row in 0..tile_height {
                                let final_y = y_start + row - bounds.y;
                                let final_x = x_start - bounds.x;
                                let final_row_offset = (final_y * out_width + final_x) as usize * 4;
                                let source_y = crop_y_start + row;
                                let source_row_offset =
                                    (source_y * input_width + crop_x_start) as usize * 4;
                                let copy_bytes = (tile_width * 4) as usize;

                                final_pixels[final_row_offset..final_row_offset + copy_bytes]
                                    .copy_from_slice(
                                        &processed_tile_data
                                            [source_row_offset..source_row_offset + copy_bytes],
                                    );
                            }
                        }
                        RenderedPixels::U16(final_pixels) => {
                            for row in 0..tile_height {
                                let final_y = y_start + row - bounds.y;
                                let final_x = x_start - bounds.x;
                                let final_row_offset = (final_y * out_width + final_x) as usize * 4;
                                let source_y = crop_y_start + row;
                                let source_pixel_offset =
                                    (source_y * input_width + crop_x_start) as usize;

                                for sample in 0..(tile_width as usize * 4) {
                                    let source_byte_offset = (source_pixel_offset * 4 + sample) * 2;
                                    final_pixels[final_row_offset + sample] = u16::from_ne_bytes([
                                        processed_tile_data[source_byte_offset],
                                        processed_tile_data[source_byte_offset + 1],
                                    ]);
                                }
                            }
                        }
                    }
                    profile_mark(device, "readback");
                }
            }
        }

        // Every tile has stored its blurs, so the next render of this input and region
        // can reuse them. A failed tile returned above and leaves the cache empty.
        *self.blur_cache.lock().unwrap() = Some(blur_cache_key);

        Ok((final_pixels, out_width, out_height, bounds.x, bounds.y))
    }
}

pub fn process_and_get_dynamic_image(
    context: &GpuContext,
    state: &tauri::State<AppState>,
    source: &RenderSource,
    request: RenderRequest,
    caller_id: &str,
) -> Result<DynamicImage, String> {
    process_and_get_dynamic_image_inner(
        context,
        &state.editor_gpu,
        source,
        request,
        caller_id,
        RenderOutputPrecision::EightBit,
        None,
        None,
    )
}

/// `process_and_get_dynamic_image` for a library or filmstrip thumbnail, on its own GPU lane.
pub fn process_thumbnail_image(
    context: &GpuContext,
    state: &tauri::State<AppState>,
    source: &RenderSource,
    request: RenderRequest,
) -> Result<DynamicImage, String> {
    process_and_get_dynamic_image_inner(
        context,
        &state.thumbnail_gpu,
        source,
        request,
        "generate_thumbnail_data",
        RenderOutputPrecision::EightBit,
        None,
        None,
    )
}

pub fn process_and_get_dynamic_image_with_precision(
    context: &GpuContext,
    state: &tauri::State<AppState>,
    source: &RenderSource,
    request: RenderRequest,
    caller_id: &str,
    output_precision: RenderOutputPrecision,
) -> Result<DynamicImage, String> {
    process_on_lane(
        context,
        &state.editor_gpu,
        source,
        request,
        caller_id,
        output_precision,
    )
}

/// `process_and_get_dynamic_image_with_precision` on `lane`, so a render can run without the
/// app's state (the reference renders keep their own lane).
pub(crate) fn process_on_lane(
    context: &GpuContext,
    lane: &GpuLane,
    source: &RenderSource,
    request: RenderRequest,
    caller_id: &str,
    output_precision: RenderOutputPrecision,
) -> Result<DynamicImage, String> {
    process_and_get_dynamic_image_inner(
        context,
        lane,
        source,
        request,
        caller_id,
        output_precision,
        None,
        None,
    )
}

pub fn process_and_get_dynamic_image_with_analytics(
    context: &GpuContext,
    state: &tauri::State<AppState>,
    source: &RenderSource,
    request: RenderRequest,
    caller_id: &str,
    display_layer: Option<DisplayLayer>,
    analytics_config: Option<crate::AnalyticsConfig>,
) -> Result<DynamicImage, String> {
    process_and_get_dynamic_image_inner(
        context,
        &state.editor_gpu,
        source,
        request,
        caller_id,
        RenderOutputPrecision::EightBit,
        display_layer,
        analytics_config,
    )
}

/// A compute-only context for tests, or `None` on machines without a usable GPU adapter.
#[cfg(test)]
pub(crate) fn headless_gpu_context() -> Option<GpuContext> {
    let instance = wgpu::Instance::default();
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .ok()?;
    let limits = adapter.limits();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: limits.clone(),
        ..Default::default()
    }))
    .ok()?;
    Some(GpuContext {
        device: Arc::new(device),
        queue: Arc::new(queue),
        limits,
        has_half_precision: adapter.features().contains(wgpu::Features::SHADER_F16),
        display: Default::default(),
        pipelines: Default::default(),
        compute: Default::default(),
    })
}

/// How much `fit_to_gpu` shrinks an image of this size: 1 when it fits.
pub fn gpu_fit_scale(context: &GpuContext, width: u32, height: u32) -> f32 {
    let max_dim = context.limits.max_texture_dimension_2d;
    let largest = width.max(height);
    if largest <= max_dim {
        1.0
    } else {
        max_dim as f32 / largest as f32
    }
}

/// `image` shrunk to the GPU's texture limit when it is larger, and the scale
/// applied (1 when it already fits). Full-size renders call this first, so a
/// Super Resolution base or a large panorama renders instead of failing.
pub fn fit_to_gpu<'a>(
    context: &GpuContext,
    image: &'a DynamicImage,
) -> (Cow<'a, DynamicImage>, f32) {
    let max_dim = context.limits.max_texture_dimension_2d;
    let (width, height) = image.dimensions();
    if gpu_fit_scale(context, width, height) >= 1.0 {
        return (Cow::Borrowed(image), 1.0);
    }
    let fitted = crate::image_processing::downscale_f32_image(image, max_dim, max_dim);
    let scale = fitted.width() as f32 / width.max(1) as f32;
    log::info!(
        "Shrinking {}x{} to {}x{} to fit the GPU texture limit ({})",
        width,
        height,
        fitted.width(),
        fitted.height(),
        max_dim
    );
    (Cow::Owned(fitted), scale)
}

/// Renders on `lane`, failing cleanly when the GPU reports an error (out of memory, a rejected
/// stage) instead of the device's handler aborting the render with the lane locked, which left
/// every later render broken until a restart (upstream `7ad22121`). The lane's processor and
/// cached sources may be half-written then, so the next render builds them afresh.
#[allow(clippy::too_many_arguments)]
fn process_and_get_dynamic_image_inner(
    context: &GpuContext,
    lane: &GpuLane,
    source: &RenderSource,
    request: RenderRequest,
    caller_id: &str,
    output_precision: RenderOutputPrecision,
    display_layer: Option<DisplayLayer>,
    analytics_config: Option<crate::AnalyticsConfig>,
) -> Result<DynamicImage, String> {
    let (rendered, gpu_error) = crate::demosaic::capture_gpu_error(&context.device, || {
        render_on_lane(
            context,
            lane,
            source,
            request,
            caller_id,
            output_precision,
            display_layer,
            analytics_config,
        )
    });
    let Some(error) = gpu_error else {
        return rendered;
    };
    log::error!("GPU render failed for {caller_id}: {error}");
    *lock_or_reset(&lane.processor) = None;
    lock_or_reset(&lane.sources).clear();
    Err(format!("The GPU could not render the image: {error}"))
}

/// Locks a lane's GPU state; a render that panicked while holding it leaves the state unknown,
/// so it starts afresh instead of every later render failing on the poisoned lock.
fn lock_or_reset<T: Default>(state: &Mutex<T>) -> MutexGuard<'_, T> {
    state.lock().unwrap_or_else(|poisoned| {
        state.clear_poison();
        let mut guard = poisoned.into_inner();
        *guard = T::default();
        guard
    })
}

#[allow(clippy::too_many_arguments)]
fn render_on_lane(
    context: &GpuContext,
    lane: &GpuLane,
    source: &RenderSource,
    mut request: RenderRequest,
    caller_id: &str,
    output_precision: RenderOutputPrecision,
    display_layer: Option<DisplayLayer>,
    analytics_config: Option<crate::AnalyticsConfig>,
) -> Result<DynamicImage, String> {
    let start_time = Instant::now();
    let output_to_display = display_layer.is_some();
    profile_start(&context.device);
    let (width, height) = source.size();
    let source_size = source.image.dimensions();
    let device = &context.device;
    let queue = &context.queue;

    let max_dim = context.limits.max_texture_dimension_2d;
    if width.max(source_size.0) > max_dim || height.max(source_size.1) > max_dim {
        return Err(format!(
            "Image dimensions ({}x{}) exceed the GPU texture limit ({}). The image could not be processed; try reducing its dimensions.",
            source_size.0, source_size.1, max_dim
        ));
    }

    let mut processor_lock = lock_or_reset(&lane.processor);
    let mut needs_new_processor = false;
    let new_width = (width + 255) & !255;
    let new_height = (height + 255) & !255;

    if let Some(p) = processor_lock.as_ref() {
        if p.width < width || p.height < height {
            needs_new_processor = true;
        }
    } else {
        needs_new_processor = true;
    }

    if needs_new_processor {
        log::info!(
            "Creating new GPU Processor for dimensions up to {}x{}",
            new_width,
            new_height
        );

        let old_processor = processor_lock.take();
        drop(old_processor);

        let _ = context.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_millis(500)),
        });

        let new_processor = GpuProcessor::new(context.clone(), new_width, new_height)?;

        *processor_lock = Some(crate::GpuProcessorState {
            processor: new_processor,
            width: new_width,
            height: new_height,
        });
    }

    let processor_state = processor_lock.as_ref().unwrap();
    let processor = &processor_state.processor;

    let mut sources = lock_or_reset(&lane.sources);
    let source_key = source.key();
    match sources.iter().position(|cache| {
        cache.source_key == source_key && cache.width == width && cache.height == height
    }) {
        Some(index) => {
            let cache = sources.remove(index);
            sources.insert(0, cache);
        }
        None => {
            // Free older sources first, so a full-size export does not stay next to the editor's.
            let pixels = |cache: &GpuImageCache| cache.width as u64 * cache.height as u64;
            let mut held = sources.iter().map(pixels).sum::<u64>();
            let mut evicted = false;
            while let Some(oldest) = sources.last()
                && (sources.len() >= GPU_SOURCE_SLOTS
                    || held + width as u64 * height as u64 > GPU_SOURCE_PIXEL_BUDGET)
            {
                held -= pixels(oldest);
                sources.pop();
                evicted = true;
            }
            if evicted {
                let _ = context.device.poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(std::time::Duration::from_millis(500)),
                });
            }

            let input = source.render(context).unwrap_or_else(|error| {
                log::warn!(
                    "GPU source stages failed for {} ({}); preparing the image on the CPU",
                    caller_id,
                    error
                );
                crate::gpu_compute::upload_image(context, &source.render_on_cpu())
            });

            sources.insert(
                0,
                GpuImageCache {
                    texture: input.texture,
                    texture_view: input.view,
                    width,
                    height,
                    source_key,
                    generation: NEXT_INPUT_GENERATION
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                },
            );
        }
    }

    let cache = &sources[0];
    profile_mark(device, "processor and source");

    let mask_view = processor.mask_texture_view(request.mask_bitmaps, width, height);
    profile_mark(device, "mask upload");
    let source_input = RenderInput::from_cache(cache);
    let texel_scale = source.texel_scale();
    request.adjustments.global.texel_scale = texel_scale;
    let denoised = processor
        .denoised(&source_input, &request, &mask_view, texel_scale, || {
            source.render_without_lens_blur(context)
        })
        .or_else(|error| match request.on_noise_reduction_failure {
            NoiseReductionFailure::Fail => Err(format!("Noise reduction failed: {}", error)),
            NoiseReductionFailure::Skip | NoiseReductionFailure::Report(_) => {
                log::warn!(
                    "Noise reduction failed for {} ({}); rendering without it",
                    caller_id,
                    error
                );
                if let NoiseReductionFailure::Report(failed) = request.on_noise_reduction_failure {
                    failed.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                Ok(None)
            }
        })?;
    profile_mark(device, "noise reduction");
    // The guided filter keeps reading the input before noise reduction.
    let input = match &denoised {
        Some(denoised) => RenderInput {
            texture_view: &denoised.slot.view,
            generation: denoised.generation,
            ..source_input
        },
        None => source_input,
    };
    let motion = processor.motion_blurred(&input, &request, &mask_view)?;
    profile_mark(device, "motion blur");
    let (input, mask_view) = match &motion {
        Some(blurred) => (
            input.replaced(&blurred.view, blurred.generation),
            blurred.mask_view.as_ref().unwrap_or(&mask_view),
        ),
        None => (input, &mask_view),
    };

    let skip_readback = output_to_display;

    let (processed_pixels, out_w, out_h, out_x, out_y) = processor.run(
        input,
        mask_view,
        request,
        skip_readback,
        output_to_display,
        output_precision,
    )?;

    let mut final_encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Final Passes Encoder"),
    });
    let mut submit_final_encoder = false;

    let mut async_readback_buffer: Option<wgpu::Buffer> = None;
    let mut async_padded_bpr: u32 = 0;
    let mut async_unpadded_bpr: u32 = 0;

    if analytics_config.is_some() && skip_readback {
        let unpadded_bytes_per_row = 4 * out_w;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = (unpadded_bytes_per_row + align - 1) & !(align - 1);
        let output_buffer_size = (padded_bytes_per_row * out_h) as u64;

        let output_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Async Analytics Readback Buffer"),
            size: output_buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        final_encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &processor.working_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: out_x,
                    y: out_y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &output_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(out_h),
                },
            },
            wgpu::Extent3d {
                width: out_w,
                height: out_h,
                depth_or_array_layers: 1,
            },
        );

        async_readback_buffer = Some(output_buffer);
        async_padded_bpr = padded_bytes_per_row;
        async_unpadded_bpr = unpadded_bytes_per_row;
        submit_final_encoder = true;
    }

    let mut display_lock =
        output_to_display.then(|| context.display.lock().unwrap_or_else(|e| e.into_inner()));
    let mut display = display_lock.as_mut().and_then(|lock| lock.as_mut());

    let display_target = match display_layer {
        Some(DisplayLayer::Edited) => Some(&processor.output_texture),
        Some(DisplayLayer::Original) => display
            .as_deref_mut()
            .map(|display| display.original_texture(device, width, height)),
        None => None,
    };

    if let Some(target) = display_target {
        final_encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &processor.working_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: out_x,
                    y: out_y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: out_x,
                    y: out_y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: out_w,
                height: out_h,
                depth_or_array_layers: 1,
            },
        );
        submit_final_encoder = true;
    }

    if submit_final_encoder {
        queue.submit(Some(final_encoder.finish()));
    }
    profile_mark(device, "final copy");

    if let Some(analytics) = analytics_config {
        if let Some(buffer) = async_readback_buffer {
            let output_buffer: wgpu::Buffer = buffer;
            let padded_bytes_per_row: u32 = async_padded_bpr;
            let unpadded_bytes_per_row: u32 = async_unpadded_bpr;
            let device_clone = context.device.clone();

            std::thread::spawn(move || {
                let buffer_slice = output_buffer.slice(..);
                let (tx, rx) = std::sync::mpsc::channel::<Result<(), wgpu::BufferAsyncError>>();

                buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
                    let _ = tx.send(result);
                });

                if let Err(e) = device_clone.poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(std::time::Duration::from_secs(60)),
                }) {
                    log::error!("Async analytics readback poll failed: {}", e);
                    return;
                }

                if let Ok(Ok(())) = rx.recv() {
                    let padded_data = match buffer_slice.get_mapped_range() {
                        Ok(range) => range.to_vec(),
                        Err(e) => {
                            log::error!("Failed to get mapped GPU buffer range: {}", e);
                            return;
                        }
                    };
                    output_buffer.unmap();

                    let mut unpadded_data =
                        Vec::with_capacity((unpadded_bytes_per_row * out_h) as usize);
                    if padded_bytes_per_row == unpadded_bytes_per_row {
                        unpadded_data = padded_data;
                    } else {
                        for chunk in padded_data.chunks(padded_bytes_per_row as usize) {
                            unpadded_data
                                .extend_from_slice(&chunk[..unpadded_bytes_per_row as usize]);
                        }
                    }

                    if let Some(img_buf) =
                        ImageBuffer::<Rgba<u8>, _>::from_raw(out_w, out_h, unpadded_data)
                    {
                        let dynamic_img = DynamicImage::ImageRgba8(img_buf);
                        let _ = analytics.sender.send(crate::AnalyticsJob {
                            path: analytics.path,
                            image: std::sync::Arc::new(dynamic_img),
                            compute_waveform: analytics.compute_waveform,
                            active_waveform_channel: analytics.active_waveform_channel,
                            clipping_overlay: analytics.clipping_overlay,
                        });
                    }
                }
            });
        } else {
            if let RenderedPixels::U8(pixels) = &processed_pixels {
                let pixels_clone = pixels.clone();
                std::thread::spawn(move || {
                    if let Some(img_buf) =
                        ImageBuffer::<Rgba<u8>, _>::from_raw(out_w, out_h, pixels_clone)
                    {
                        let dynamic_img = DynamicImage::ImageRgba8(img_buf);
                        let _ = analytics.sender.send(crate::AnalyticsJob {
                            path: analytics.path,
                            image: std::sync::Arc::new(dynamic_img),
                            compute_waveform: analytics.compute_waveform,
                            active_waveform_channel: analytics.active_waveform_channel,
                            clipping_overlay: analytics.clipping_overlay,
                        });
                    }
                });
            } else {
                log::warn!("Skipping analytics for a high-precision CPU readback");
            }
        }
    }

    if let (Some(layer), Some(display)) = (display_layer, display) {
        match layer {
            DisplayLayer::Edited => {
                display.latest_transform.image_size = [width as f32, height as f32];
                display.latest_transform.texture_size =
                    [processor_state.width as f32, processor_state.height as f32];
                display.edited_view = Some(processor.output_texture_view.clone());
            }
            DisplayLayer::Original => {
                display.latest_transform.original_size = [width as f32, height as f32];
            }
        }

        queue.write_buffer(
            &display.transform_buffer,
            0,
            bytemuck::bytes_of(&display.latest_transform),
        );
        display.rebind(device);
        display.render(device, queue);
    }
    profile_finish(device, "display", caller_id, (width, height));

    if skip_readback {
        let duration = start_time.elapsed();
        let fps = 1.0 / duration.as_secs_f64();
        log::info!(
            "[{}] {}x{} native WGPU display updated in {:?} ({:.2} FPS)",
            caller_id,
            width,
            height,
            duration,
            fps
        );
        return Ok(DynamicImage::new_rgba8(0, 0));
    }

    let duration = start_time.elapsed();
    let fps = 1.0 / duration.as_secs_f64();
    log::info!(
        "[{}] {}x{} processed (ROI: {}x{}) on GPU in {:?} ({:.2} FPS)",
        caller_id,
        width,
        height,
        out_w,
        out_h,
        duration,
        fps
    );

    match processed_pixels {
        RenderedPixels::U8(pixels) => {
            let img_buf = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(out_w, out_h, pixels)
                .ok_or("Failed to create 8-bit image buffer from GPU data")?;
            Ok(DynamicImage::ImageRgba8(img_buf))
        }
        RenderedPixels::U16(pixels) => {
            let img_buf = ImageBuffer::<Rgba<u16>, Vec<u16>>::from_raw(out_w, out_h, pixels)
                .ok_or("Failed to create 16-bit image buffer from GPU data")?;
            Ok(DynamicImage::ImageRgba16(img_buf))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SampleProbe, flare_generation_amount, high_precision_shader_source, image_shader_source,
        lock_or_reset,
    };
    use crate::image_processing::AllAdjustments;
    use std::sync::Mutex;

    #[test]
    fn a_lane_state_poisoned_by_a_panic_starts_afresh() {
        let state = Mutex::new(vec![1, 2, 3]);
        let _ = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = state.lock().unwrap();
                    panic!("a render panicked");
                })
                .join()
        });
        assert!(state.is_poisoned());
        assert!(lock_or_reset(&state).is_empty());
        assert!(!state.is_poisoned());
        assert_eq!(*lock_or_reset(&state), Vec::<i32>::new());
    }

    #[test]
    fn sample_probes_match_the_shader_constants() {
        let source = image_shader_source();
        assert!(source.contains("override SAMPLE_PROBE: u32 = 0u;"));
        for (probe, name) in [
            (SampleProbe::Hsl, "SAMPLE_PROBE_HSL"),
            (SampleProbe::Curve, "SAMPLE_PROBE_CURVE"),
            (SampleProbe::MaskCurve, "SAMPLE_PROBE_MASK_CURVE"),
            (SampleProbe::PointColor, "SAMPLE_PROBE_POINT_COLOR"),
            (SampleProbe::ZoneTint, "SAMPLE_PROBE_ZONE_TINT"),
            (SampleProbe::WhiteBalance, "SAMPLE_PROBE_WHITE_BALANCE"),
            (SampleProbe::LutInput, "SAMPLE_PROBE_LUT_INPUT"),
            (SampleProbe::BlendBackdrop, "SAMPLE_PROBE_BLEND_BACKDROP"),
            (SampleProbe::ZoneSmoothing, "SAMPLE_PROBE_ZONE_SMOOTHING"),
            (SampleProbe::DehazeBase, "SAMPLE_PROBE_DEHAZE_BASE"),
        ] {
            let constant = format!("const {name}: u32 = {}u;", probe.shader_value());
            assert!(source.contains(&constant), "missing `{constant}`");
            assert!(source.contains(&format!("if (SAMPLE_PROBE == {name})")));
        }
        assert_eq!(
            serde_json::from_str::<SampleProbe>("\"maskCurve\"").unwrap(),
            SampleProbe::MaskCurve
        );
    }

    #[test]
    fn high_precision_shader_keeps_shared_transfer_and_changes_storage_format() {
        let source = high_precision_shader_source();
        assert!(source.contains("texture_storage_2d<rgba16uint, write>"));
        assert!(!source.contains("texture_storage_2d<rgba8unorm, write>"));
        assert!(source.contains("textureStore(output_texture, coords, encode_unorm16(color));"));
        assert!(!source.contains("textureStore(output_texture, coords, color);"));
        assert!(source.contains("override HIGH_PRECISION_OUTPUT: u32 = 0u"));
        assert!(source.contains("base_srgb = linear_to_srgb"));
    }

    /// The 16-bit variant stores integer codes, so a write to `output_texture` left
    /// outside `store_output` fails to type-check here (the 8-bit shader is validated in
    /// `image_processing_shader_parses_and_validates`).
    #[test]
    fn high_precision_shader_parses_and_validates() {
        let module = wgpu::naga::front::wgsl::parse_str(&high_precision_shader_source())
            .expect("16-bit WGSL should parse");
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("16-bit WGSL should validate");
    }

    /// The display shader validates, and its `Transform` matches `DisplayTransform` byte for
    /// byte, so Compare's split fields arrive where the shader reads them.
    #[test]
    fn display_shader_validates_and_matches_its_transform() {
        let module = wgpu::naga::front::wgsl::parse_str(include_str!("shaders/display.wgsl"))
            .expect("display WGSL should parse");
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("display WGSL should validate");
        assert_eq!(
            crate::gpu_compute::struct_span(&module, "Transform"),
            std::mem::size_of::<super::DisplayTransform>()
        );
    }

    /// A tone curve through `points` (0–255), as the editor sends it.
    fn tone_curve(points: &[(f32, f32)]) -> ([crate::image_processing::Point; 16], u32) {
        let mut curve = [crate::image_processing::Point::default(); 16];
        for (slot, &(x, y)) in curve.iter_mut().zip(points) {
            *slot = bytemuck::cast([x, y, 0.0f32, 0.0]);
        }
        (curve, points.len() as u32)
    }

    /// The shader's curve evaluation (`apply_curve`), on 0–1 values.
    fn reference_curve(value: f32, points: &[(f32, f32)]) -> f32 {
        let points: Vec<(f64, f64)> = points
            .iter()
            .map(|&(x, y)| (f64::from(x), f64::from(y)))
            .collect();
        (crate::lightroom_curves::this_is_raw_curve(&points, f64::from(value) * 255.0) / 255.0)
            as f32
    }

    #[test]
    fn tone_curves_follow_their_points() {
        let Some(context) = headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the tone curve render test.");
            return;
        };
        let (width, height) = (256, 2);
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, _| {
                let value = x as f32 / 255.0;
                image::Rgb([value, value * 0.8, value * 0.55])
            }));
        let input = upload_test_image(&context, &image);
        let processor = super::GpuProcessor::new(context, width, 256).expect("processor");
        let mask_view = processor.mask_texture_view(&[], width, height);
        let probe = |adjustments: AllAdjustments, probe: super::SampleProbe| -> Vec<u8> {
            let request = super::RenderRequest {
                adjustments,
                mask_bitmaps: &[],
                lut: None,
                profile: None,
                roi: None,
                probe: Some(probe),
                on_noise_reduction_failure: super::NoiseReductionFailure::Fail,
                motion_blur: Default::default(),
            };
            match processor
                .run(
                    super::RenderInput::from_cache(&input),
                    &mask_view,
                    request,
                    false,
                    false,
                    super::RenderOutputPrecision::EightBit,
                )
                .expect("render")
                .0
            {
                super::RenderedPixels::U8(pixels) => pixels,
                super::RenderedPixels::U16(_) => unreachable!("8-bit render"),
            }
        };

        let identity = [(0.0, 0.0), (255.0, 255.0)];
        let luma = [
            (0.0, 0.0),
            (64.0, 30.0),
            (128.0, 160.0),
            (200.0, 220.0),
            (255.0, 250.0),
        ];
        let red = [(0.0, 10.0), (100.0, 60.0), (255.0, 255.0)];
        for red_points in [&identity[..], &red[..]] {
            let mut adjustments = AllAdjustments::default();
            let global = &mut adjustments.global;
            (global.luma_curve, global.luma_curve_count) = tone_curve(&luma);
            (global.red_curve, global.red_curve_count) = tone_curve(red_points);
            (global.green_curve, global.green_curve_count) = tone_curve(&identity);
            (global.blue_curve, global.blue_curve_count) = tone_curve(&identity);

            // The photo's curve takes the `Curve` probe's colour to the `MaskCurve` probe's.
            let before = probe(adjustments, super::SampleProbe::Curve);
            let after = probe(adjustments, super::SampleProbe::MaskCurve);
            for (pixel, (input, output)) in before.chunks(4).zip(after.chunks(4)).enumerate() {
                let rgb = [0, 1, 2].map(|c| input[c] as f32 / 255.0);
                let expected = if red_points.len() == 2 {
                    rgb.map(|value| reference_curve(value, &luma))
                } else {
                    let luma_of = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    let graded = [
                        reference_curve(rgb[0], red_points),
                        reference_curve(rgb[1], &identity),
                        reference_curve(rgb[2], &identity),
                    ];
                    let target = reference_curve(luma_of(rgb), &luma);
                    let graded_luma = luma_of(graded);
                    let mut result = if graded_luma > 0.001 {
                        graded.map(|value| value * target / graded_luma)
                    } else {
                        [target; 3]
                    };
                    let max = result[0].max(result[1]).max(result[2]);
                    if max > 1.0 {
                        result = result.map(|value| value / max);
                    }
                    result
                };
                for c in 0..3 {
                    let got = output[c] as f32;
                    let want = expected[c].clamp(0.0, 1.0) * 255.0;
                    assert!(
                        (got - want).abs() <= 2.5,
                        "pixel {pixel}, channel {c}: {got} vs {want} (red curve {red_points:?})"
                    );
                }
            }
        }
    }

    /// The `LutInput` probe returns the colour the LUT stage reads: a cube applied to it with
    /// LUT Studio's interpolation (`cube_io::Cube::sample`) matches the render with that cube
    /// applied, within 1/1023 (`LUT_STUDIO_PLAN.md` phase 0). Most of the difference is the
    /// half-precision table the shader samples.
    #[test]
    fn lut_input_probe_and_lut_studio_cube_match_the_rendered_lut() {
        let Some(context) = headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the LUT input parity test.");
            return;
        };
        let (width, height) = (128, 128);
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, y| {
                let ripple = ((x * 7 + y * 13) % 97) as f32 / 96.0;
                image::Rgb([x as f32 / 127.0, y as f32 / 127.0, ripple])
            }));
        let input = upload_test_image(&context, &image);
        let processor = super::GpuProcessor::new(context, 256, 256).expect("processor");
        let mask_view = processor.mask_texture_view(&[], width, height);
        let cube = cube_io::Cube::from_fn(17, |[r, g, b]| {
            [
                r.powf(0.8) * 0.9 + 0.1 * b,
                0.7 * g * g + 0.3 * r,
                1.0 - (1.0 - b).powf(1.5) * 0.95,
            ]
        });
        let lut = std::sync::Arc::new(crate::lut_processing::Lut {
            size: cube.size as u32,
            data: cube.data.iter().flatten().map(|&v| v as f32).collect(),
        });
        let render = |lut, probe| -> Vec<u16> {
            let mut adjustments = AllAdjustments::default();
            adjustments.global.has_lut = 1;
            adjustments.global.lut_intensity = 1.0;
            let request = super::RenderRequest {
                adjustments,
                mask_bitmaps: &[],
                lut,
                profile: None,
                roi: None,
                probe,
                on_noise_reduction_failure: super::NoiseReductionFailure::Fail,
                motion_blur: Default::default(),
            };
            match processor
                .run(
                    super::RenderInput::from_cache(&input),
                    &mask_view,
                    request,
                    false,
                    false,
                    super::RenderOutputPrecision::SixteenBit,
                )
                .expect("render")
                .0
            {
                super::RenderedPixels::U16(pixels) => pixels,
                super::RenderedPixels::U8(_) => unreachable!("16-bit render"),
            }
        };
        let applied = render(Some(lut), None);
        let lut_input = render(None, Some(SampleProbe::LutInput));
        assert_ne!(applied, lut_input, "the cube changes the photo");

        let mut worst = 0.0f64;
        for (rendered, read) in applied.chunks(4).zip(lut_input.chunks(4)) {
            let expected = cube.sample([0, 1, 2].map(|c| f64::from(read[c]) / 65535.0));
            for c in 0..3 {
                let got = f64::from(rendered[c]) / 65535.0;
                worst = worst.max((got - expected[c].clamp(0.0, 1.0)).abs());
            }
        }
        eprintln!("LUT input parity: worst {:.3}/1023", worst * 1023.0);
        assert!(worst <= 1.0 / 1023.0, "worst {:.3}/1023", worst * 1023.0);
    }

    /// LUT Studio's preview runs the steps after the LUT itself (`afterLut.glsl`): on the
    /// `LutInput` probe through the cube, with the `BlendBackdrop` and `ZoneSmoothing` probes and
    /// the masks, the GLSL run here on wgpu matches the render with the cube applied within
    /// 1/1023 (`LUT_STUDIO_PLAN.md` phase 7), for a colour and a Black & White photo with Zone
    /// tints (the photo's and the profile's), a Black & White mask and blend modes. Grain is a
    /// look-alike in the preview, so it is left out.
    #[test]
    fn after_lut_glsl_matches_the_rendered_steps_after_the_lut() {
        use crate::lut_studio::render::AfterLutSteps;
        use crate::zone_tint::ZoneTintSettings;

        // The GLSL parses and validates without a GPU, so that much is checked everywhere.
        let module = wgpu::naga::front::glsl::Frontend::default()
            .parse(
                &wgpu::naga::front::glsl::Options::from(wgpu::naga::ShaderStage::Compute),
                &after_lut_test_source(),
            )
            .unwrap_or_else(|errors| panic!("afterLut.glsl does not parse: {errors:?}"));
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .expect("afterLut.glsl validates");

        let Some(context) = headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the after-LUT parity test.");
            return;
        };
        let (width, height) = (96u32, 64u32);
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, y| {
                let ripple = ((x * 7 + y * 13) % 89) as f32 / 88.0;
                image::Rgb([x as f32 / 95.0, y as f32 / 63.0, ripple])
            }));
        let input = upload_test_image(&context, &image);
        let processor = super::GpuProcessor::new(context.clone(), 256, 256).expect("processor");
        let ramp = |value: &dyn Fn(u32, u32) -> f32| {
            image::GrayImage::from_fn(width, height, |x, y| {
                image::Luma([(value(x, y).clamp(0.0, 1.0) * 255.0).round() as u8])
            })
        };
        let masks = [
            ramp(&|x, _| x as f32 / (width - 1) as f32),
            ramp(&|_, y| y as f32 / (height - 1) as f32),
            ramp(&|x, y| 1.0 - (x as f32 - 48.0).hypot(y as f32 - 32.0) / 40.0),
        ];
        let mask_view = processor.mask_texture_view(&masks, width, height);
        let cube = cube_io::Cube::from_fn(17, |[r, g, b]| {
            [
                r.powf(0.8) * 0.9 + 0.1 * b,
                0.7 * g * g + 0.3 * r,
                1.0 - (1.0 - b).powf(1.5) * 0.95,
            ]
        });
        let lut = std::sync::Arc::new(crate::lut_processing::Lut {
            size: cube.size as u32,
            data: cube.data.iter().flatten().map(|&v| v as f32).collect(),
        });
        // An identity table, so the profile's Zone Editor runs (a profile needs a table).
        let profile = std::sync::Arc::new(crate::custom_profile::ProfileTable {
            size: 2,
            data: (0..8)
                .flat_map(|point| [point % 2, point / 2 % 2, point / 4].map(|v| v as f32))
                .collect(),
        });
        let zone_tint = |strength: f32, smoothing: f32| {
            let mut tint = ZoneTintSettings {
                enabled: 1,
                protect: 0.05,
                luminance_weight_cap: 40.0,
                has_luminance: 1,
                smoothing: [smoothing, 0.0, 0.0, 0.0],
                ..Default::default()
            };
            for n in 0..tint.zones.len() {
                let angle = n as f32 * 0.7;
                let centre = n as f32 / 10.0;
                tint.zones[n] = [
                    strength * angle.cos(),
                    strength * angle.sin(),
                    centre,
                    1.0 / (2.0 * 0.07 * 0.07),
                ];
                tint.luminance[n / 4][n % 4] = 0.03 * (n as f32 * 1.3).sin();
            }
            tint
        };

        for monochrome in [0, 1] {
            let mut adjustments = AllAdjustments::default();
            adjustments.global.monochrome = monochrome;
            adjustments.global.zone_tint = zone_tint(0.04, 1.5);
            adjustments.global.has_profile = 1;
            adjustments.global.profile_amount = 0.7;
            adjustments.global.profile_zone_tint = zone_tint(0.03, 0.8);
            adjustments.mask_count = 3;
            adjustments.mask_adjustments[0].monochrome = 1;
            adjustments.mask_adjustments[1].blend_mode = 10; // Soft Light
            adjustments.mask_adjustments[2].blend_mode = 18; // Color
            let render = |lut: Option<std::sync::Arc<crate::lut_processing::Lut>>,
                          probe: Option<SampleProbe>|
             -> Vec<u16> {
                let mut adjustments = adjustments;
                adjustments.global.has_lut = u32::from(lut.is_some());
                adjustments.global.lut_intensity = 1.0;
                let request = super::RenderRequest {
                    adjustments,
                    mask_bitmaps: &masks,
                    lut,
                    profile: Some(profile.clone()),
                    roi: None,
                    probe,
                    on_noise_reduction_failure: super::NoiseReductionFailure::Fail,
                    motion_blur: Default::default(),
                };
                match processor
                    .run(
                        super::RenderInput::from_cache(&input),
                        &mask_view,
                        request,
                        false,
                        false,
                        super::RenderOutputPrecision::SixteenBit,
                    )
                    .expect("render")
                    .0
                {
                    super::RenderedPixels::U16(pixels) => pixels,
                    super::RenderedPixels::U8(_) => unreachable!("16-bit render"),
                }
            };
            let unit = |value: u16| f32::from(value) / 65535.0;
            let rendered = render(Some(lut.clone()), None);
            let lut_input = render(None, Some(SampleProbe::LutInput));
            let backdrop = render(None, Some(SampleProbe::BlendBackdrop));
            let smoothing = render(None, Some(SampleProbe::ZoneSmoothing));

            let steps = AfterLutSteps::of(&adjustments);
            assert_eq!(steps.masks, vec![0, 1, 2]);
            let colours: Vec<[f32; 4]> = lut_input
                .chunks(4)
                .map(|read| {
                    let [r, g, b] = cube.sample([0, 1, 2].map(|c| f64::from(unit(read[c]))));
                    [r as f32, g as f32, b as f32, 1.0]
                })
                .collect();
            let backdrops: Vec<[f32; 4]> = backdrop
                .chunks(4)
                .map(|p| [unit(p[0]), unit(p[1]), unit(p[2]), 1.0])
                .collect();
            let smoothings: Vec<[f32; 2]> = smoothing
                .chunks(4)
                .map(|p| [unit(p[0]), unit(p[1])])
                .collect();
            let influences: Vec<f32> = steps
                .masks
                .iter()
                .flat_map(|&index| masks[index].as_raw().iter().map(|&v| f32::from(v) / 255.0))
                .collect();
            let finished = run_after_lut_glsl(
                &context,
                bytemuck::bytes_of(&steps.settings),
                &colours,
                &backdrops,
                &smoothings,
                &influences,
            );
            assert_ne!(
                finished.iter().map(|p| p[..3].to_vec()).collect::<Vec<_>>(),
                colours.iter().map(|p| p[..3].to_vec()).collect::<Vec<_>>(),
                "the steps change the photo"
            );

            let mut worst = 0.0f32;
            for (pixel, (expected, got)) in rendered.chunks(4).zip(&finished).enumerate() {
                for c in 0..3 {
                    let difference = (unit(expected[c]) - got[c].clamp(0.0, 1.0)).abs();
                    assert!(
                        difference <= 1.0 / 1023.0,
                        "B&W {monochrome}, pixel {pixel}, channel {c}: {:.3}/1023",
                        difference * 1023.0
                    );
                    worst = worst.max(difference);
                }
            }
            eprintln!(
                "After-LUT parity (B&W {monochrome}): worst {:.3}/1023",
                worst * 1023.0
            );
        }
    }

    /// A compute shader running `afterLut.glsl`'s `after_lut` on each pixel, with this test's
    /// planes as the host functions it reads.
    fn after_lut_test_source() -> String {
        const HOST: &str = r"#version 450
layout(local_size_x = 64) in;
layout(set = 0, binding = 0, std430) readonly buffer Colours { vec4 colours[]; };
layout(set = 0, binding = 1, std430) readonly buffer Backdrops { vec4 backdrops[]; };
layout(set = 0, binding = 2, std430) readonly buffer Smoothings { vec2 smoothings[]; };
layout(set = 0, binding = 3, std430) readonly buffer Influences { float influences[]; };
layout(set = 0, binding = 5, std430) buffer Results { vec4 results[]; };
uint pixel;
float mask_influence(uint i) { return influences[i * uint(colours.length()) + pixel]; }
vec3 blend_backdrop() { return backdrops[pixel].rgb; }
vec2 zone_smoothing_encoded() { return smoothings[pixel]; }
#define AFTER_LUT_LAYOUT layout(std140, set = 0, binding = 4)
";
        const MAIN: &str = r"
void main() {
  pixel = gl_GlobalInvocationID.x;
  if (pixel >= uint(colours.length())) { return; }
  results[pixel] = vec4(after_lut(colours[pixel].rgb, vec2(0.0), 1.0), 1.0);
}
";
        [
            HOST,
            include_str!("../../src/utils/lutStudio/afterLut.glsl"),
            MAIN,
        ]
        .concat()
    }

    /// Runs [`after_lut_test_source`] on the GPU.
    fn run_after_lut_glsl(
        context: &crate::image_processing::GpuContext,
        settings: &[u8],
        colours: &[[f32; 4]],
        backdrops: &[[f32; 4]],
        smoothings: &[[f32; 2]],
        influences: &[f32],
    ) -> Vec<[f32; 4]> {
        use wgpu::util::DeviceExt;
        let device = &context.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("After-LUT parity"),
            source: wgpu::ShaderSource::Glsl {
                shader: after_lut_test_source().into(),
                stage: wgpu::naga::ShaderStage::Compute,
                defines: &[],
            },
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("After-LUT parity"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        // A buffer may not be empty.
        let buffer = |bytes: &[u8], usage| {
            let mut contents = bytes.to_vec();
            contents.resize(contents.len().max(16), 0);
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: &contents,
                usage,
            })
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let inputs = [
            buffer(bytemuck::cast_slice(colours), storage),
            buffer(bytemuck::cast_slice(backdrops), storage),
            buffer(bytemuck::cast_slice(smoothings), storage),
            buffer(bytemuck::cast_slice(influences), storage),
            buffer(settings, wgpu::BufferUsages::UNIFORM),
        ];
        let size = std::mem::size_of_val(colours) as u64;
        let results = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entries: Vec<wgpu::BindGroupEntry> = inputs
            .iter()
            .chain([&results])
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups((colours.len() as u32).div_ceil(64), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&results, 0, &readback, 0, size);
        context.queue.submit(Some(encoder.finish()));
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |result| result.expect("map"));
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(60)),
            })
            .expect("poll");
        let pixels = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
        readback.unmap();
        pixels
    }

    #[test]
    fn mask_only_flare_activates_flare_generation() {
        let mut adjustments = AllAdjustments {
            mask_count: 1,
            ..Default::default()
        };
        adjustments.mask_adjustments[0].flare_amount = 0.65;

        assert_eq!(flare_generation_amount(&adjustments), 0.65);
    }

    use super::headless_gpu_context;

    fn upload_test_image(
        context: &crate::image_processing::GpuContext,
        image: &image::DynamicImage,
    ) -> crate::app_state::GpuImageCache {
        let input = crate::gpu_compute::upload_image(context, image);
        crate::app_state::GpuImageCache {
            texture: input.texture,
            texture_view: input.view,
            width: input.size.0,
            height: input.size.1,
            source_key: 0,
            generation: super::NEXT_INPUT_GENERATION
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }

    #[test]
    fn reused_blurs_render_the_same_pixels_as_fresh_ones() {
        let Some(context) = headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the blur cache render test.");
            return;
        };
        // Wider than one 2048 px tile, so the blurs of two tiles share the blur textures.
        let (width, height) = (2600, 1500);
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, y| {
                let ripple = ((x * 7 + y * 13) % 97) as f32 / 97.0;
                image::Rgb([x as f32 / width as f32, y as f32 / height as f32, ripple])
            }));
        let input = upload_test_image(&context, &image);
        let processor =
            super::GpuProcessor::new(context, (width + 255) & !255, (height + 255) & !255)
                .expect("processor");

        let mut adjustments = AllAdjustments::default();
        adjustments.global.exposure = 0.3;
        adjustments.global.shadows = 40.0;
        adjustments.global.highlights = -30.0;
        adjustments.global.sharpness = 60.0;
        adjustments.global.clarity = 35.0;
        adjustments.global.structure = 45.0;
        adjustments.global.dehaze = 20.0;

        let mask_view = processor.mask_texture_view(&[], width, height);
        let render = |roi: Option<super::Roi>| -> Vec<u8> {
            let request = super::RenderRequest {
                adjustments,
                mask_bitmaps: &[],
                lut: None,
                profile: None,
                roi,
                probe: None,
                on_noise_reduction_failure: super::NoiseReductionFailure::Fail,
                motion_blur: Default::default(),
            };
            match processor
                .run(
                    super::RenderInput::from_cache(&input),
                    &mask_view,
                    request,
                    false,
                    false,
                    super::RenderOutputPrecision::EightBit,
                )
                .expect("render")
                .0
            {
                super::RenderedPixels::U8(pixels) => pixels,
                super::RenderedPixels::U16(_) => unreachable!("8-bit render"),
            }
        };
        let roi = Some(super::Roi {
            x: 1900,
            y: 300,
            width: 500,
            height: 900,
        });

        let fresh_full = render(None);
        assert_eq!(render(None), fresh_full, "reused blurs, whole image");
        let fresh_roi = render(roi);
        assert_eq!(render(roi), fresh_roi, "reused blurs, region");
        assert_eq!(render(None), fresh_full, "blurs refreshed after the region");
    }

    /// RAW values below black (read noise, kept since upstream `798e846a`) go through the
    /// main shader without bright specks: under strong tone, detail and colour sliders, a
    /// noisy black frame, half of it negative, renders no brighter than the same noise
    /// clipped at black.
    #[test]
    fn noise_below_black_renders_without_specks() {
        let Some(context) = headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the below-black render test.");
            return;
        };
        let (width, height) = (256, 192);
        let noise = |clip: bool| {
            let mut state = 7u32;
            let mut sample = move || {
                let mut sum = 0.0;
                for _ in 0..12 {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    sum += (state >> 8) as f32 / (1u32 << 24) as f32;
                }
                let value: f32 = 0.02 * (sum - 6.0);
                if clip { value.max(0.0) } else { value }
            };
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |_, _| {
                image::Rgb([sample(), sample(), sample()])
            }))
        };
        let processor = super::GpuProcessor::new(context.clone(), 256, 256).expect("processor");
        let mask_view = processor.mask_texture_view(&[], width, height);
        let brightest = |image: &image::DynamicImage| {
            let input = upload_test_image(&context, image);
            let adjustments = crate::image_processing::get_all_adjustments_from_json(
                &serde_json::json!({
                    "exposure": 1.0, "contrast": 30, "shadows": 60, "blacks": 30,
                    "clarity": 40, "structure": 40, "dehaze": 30, "sharpness": 80,
                    "saturation": 30, "vibrance": 40,
                }),
                true,
                None,
            );
            let request = super::RenderRequest {
                adjustments,
                mask_bitmaps: &[],
                lut: None,
                profile: None,
                roi: None,
                probe: None,
                on_noise_reduction_failure: super::NoiseReductionFailure::Fail,
                motion_blur: Default::default(),
            };
            let pixels = match processor
                .run(
                    super::RenderInput::from_cache(&input),
                    &mask_view,
                    request,
                    false,
                    false,
                    super::RenderOutputPrecision::SixteenBit,
                )
                .expect("render")
                .0
            {
                super::RenderedPixels::U16(pixels) => pixels,
                super::RenderedPixels::U8(_) => unreachable!("16-bit render"),
            };
            pixels
                .chunks_exact(4)
                .flat_map(|pixel| &pixel[..3])
                .max()
                .copied()
                .unwrap_or(0)
        };
        let signed = brightest(&noise(false));
        let clipped = brightest(&noise(true));
        assert!(
            u32::from(signed) <= u32::from(clipped) + u32::from(u16::MAX) / 100,
            "below-black noise peaks at {signed}, the same noise clipped at black at {clipped}"
        );
    }

    /// OKLab of a display sRGB pixel, for checking the shader's Zone Tint.
    fn srgb_to_oklab(pixel: &[u16]) -> [f32; 3] {
        let linear = |value: u16| crate::zone_tint::srgb_to_linear(value as f32 / u16::MAX as f32);
        crate::zone_tint::linear_srgb_to_oklab([
            linear(pixel[0]),
            linear(pixel[1]),
            linear(pixel[2]),
        ])
    }

    #[test]
    fn sixteen_bit_output_keeps_full_precision_near_white() {
        let Some(context) = headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the 16-bit precision test.");
            return;
        };
        // A fine ramp near white: about one 16-bit code per pixel, where half floats
        // step by 32 codes.
        let (width, height) = (2048, 2);
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, _| {
                let value = 0.9 + 0.1 * x as f32 / (width - 1) as f32;
                image::Rgb([value, value, value])
            }));
        let input = upload_test_image(&context, &image);
        let processor = super::GpuProcessor::new(context, width, 256).expect("processor");
        let mask_view = processor.mask_texture_view(&[], width, height);
        let request = super::RenderRequest {
            adjustments: AllAdjustments::default(),
            mask_bitmaps: &[],
            lut: None,
            profile: None,
            roi: None,
            probe: None,
            on_noise_reduction_failure: super::NoiseReductionFailure::Fail,
            motion_blur: Default::default(),
        };
        let super::RenderedPixels::U16(pixels) = processor
            .run(
                super::RenderInput::from_cache(&input),
                &mask_view,
                request,
                false,
                false,
                super::RenderOutputPrecision::SixteenBit,
            )
            .expect("render")
            .0
        else {
            unreachable!("16-bit render");
        };
        let reds: Vec<u16> = pixels[..width as usize * 4]
            .iter()
            .step_by(4)
            .copied()
            .collect();
        let unclipped: Vec<u16> = reds.iter().copied().filter(|&v| v < u16::MAX).collect();
        assert!(
            unclipped.iter().any(|&v| v > 60_000),
            "the ramp should render near white: {:?}…",
            &unclipped[unclipped.len().saturating_sub(4)..]
        );
        let largest_step = unclipped
            .windows(2)
            .map(|w| w[0].abs_diff(w[1]))
            .max()
            .unwrap_or(0);
        assert!(
            largest_step < 16,
            "steps of {largest_step} codes near white"
        );
    }

    #[test]
    fn zone_tint_colours_its_zones_and_keeps_every_tone() {
        let Some(context) = headless_gpu_context() else {
            eprintln!("No GPU adapter; skipping the Zone Tint render test.");
            return;
        };
        // A grey ramp even in OKLab L (linear value = L³).
        let (width, height) = (1024, 4);
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, _| {
                let value = (x as f32 / (width - 1) as f32).powi(3);
                image::Rgb([value, value, value])
            }));
        let input = upload_test_image(&context, &image);
        let processor = super::GpuProcessor::new(context, width, 256).expect("processor");
        let mask_view = processor.mask_texture_view(&[], width, height);
        let render = |zone_tint: serde_json::Value| -> Vec<[u16; 3]> {
            let mut adjustments = AllAdjustments::default();
            adjustments.global.monochrome = 1;
            adjustments.global.zone_tint =
                crate::zone_tint::ZoneTintSettings::from_json(Some(&zone_tint), true);
            let request = super::RenderRequest {
                adjustments,
                mask_bitmaps: &[],
                lut: None,
                profile: None,
                roi: None,
                probe: None,
                on_noise_reduction_failure: super::NoiseReductionFailure::Fail,
                motion_blur: Default::default(),
            };
            match processor
                .run(
                    super::RenderInput::from_cache(&input),
                    &mask_view,
                    request,
                    false,
                    false,
                    super::RenderOutputPrecision::SixteenBit,
                )
                .expect("render")
                .0
            {
                super::RenderedPixels::U16(pixels) => pixels[..width as usize * 4]
                    .chunks(4)
                    .map(|pixel| [pixel[0], pixel[1], pixel[2]])
                    .collect(),
                super::RenderedPixels::U8(_) => unreachable!("16-bit render"),
            }
        };
        let chroma = |lab: &[f32; 3]| lab[1].hypot(lab[2]);
        // In the deepest shadows one 16-bit step is about 0.01 in OKLab L (the cube root is
        // steep there), so L is compared as the range each pixel's rounding allows (every
        // channel ±½ step): the tinted and plain ranges must meet within 1e-3. Away from black
        // the ranges are far narrower than 1e-3, so this is the plain comparison there.
        let lightness = |pixel: &[u16; 3], offset: f32| {
            let linear = |value: u16| {
                let display = (value as f32 + offset).clamp(0.0, u16::MAX as f32);
                crate::zone_tint::srgb_to_linear(display / u16::MAX as f32)
            };
            crate::zone_tint::linear_srgb_to_oklab([
                linear(pixel[0]),
                linear(pixel[1]),
                linear(pixel[2]),
            ])[0]
        };
        let keeps_lightness = |tinted: &[u16; 3], plain: &[u16; 3]| {
            let below = lightness(plain, -0.5) - lightness(tinted, 0.5);
            let above = lightness(tinted, -0.5) - lightness(plain, 0.5);
            below.max(above) < 1e-3
        };
        // A pixel within one step of the plain one carries no measurable colour either.
        let within_one_step =
            |a: &[u16; 3], b: &[u16; 3]| a.iter().zip(b).all(|(x, y)| x.abs_diff(*y) <= 1);
        let to_lab = |pixels: &[[u16; 3]]| -> Vec<[f32; 3]> {
            pixels.iter().map(|pixel| srgb_to_oklab(pixel)).collect()
        };

        let plain_pixels = render(serde_json::json!({}));
        let mut zones = vec![serde_json::json!({}); 11];
        zones[7] = serde_json::json!({ "hue": 60, "strength": 100 });
        let seven_pixels = render(serde_json::json!({ "zones": zones }));
        let all_pixels = render(serde_json::json!({
            "zones": vec![serde_json::json!({ "hue": 200, "strength": 50 }); 11],
        }));
        let (plain, zone_seven, all_zones) = (
            to_lab(&plain_pixels),
            to_lab(&seven_pixels),
            to_lab(&all_pixels),
        );

        let mut checked_peak = 0;
        for (index, ((plain, seven), all)) in
            plain.iter().zip(&zone_seven).zip(&all_zones).enumerate()
        {
            let l = plain[0];
            let all_unchanged = within_one_step(&all_pixels[index], &plain_pixels[index]);
            assert!(
                keeps_lightness(&seven_pixels[index], &plain_pixels[index]),
                "Zone VII tint moved L {l} to {}",
                seven[0]
            );
            assert!(
                keeps_lightness(&all_pixels[index], &plain_pixels[index]),
                "full tint moved L {l} to {}",
                all[0]
            );
            if (l - 0.7).abs() < 0.01 {
                // About 92 % of strength 100 (chroma 0.10) at the zone's centre.
                assert!(chroma(seven) > 0.08, "Zone VII centre at L {l}");
                checked_peak += 1;
            }
            if (l - 0.4).abs() < 0.02 {
                assert!(chroma(seven) < 2e-3, "Zone IV stays neutral at L {l}");
            }
            if (0.3..0.8).contains(&l) {
                assert!((chroma(all) - 0.05).abs() < 3e-3, "uniform tint at L {l}");
            }
            if !(0.005..=0.995).contains(&l) {
                assert!(
                    all_unchanged || chroma(all) < 2e-3,
                    "Protect keeps the ends neutral at L {l}"
                );
            }
        }
        assert!(checked_peak > 0, "the ramp crosses Zone VII");

        // Luminance keeps every tone in order, compared as the range each pixel's rounding
        // allows (a ramp step is ≈ 0.001 in L, a reversal drops more than half of that per
        // step): Zone V up and Zone VI down by the most at the narrowest softness, and the
        // same zones moved apart in Advanced mode, the steepest case.
        let in_order = |pixels: &[[u16; 3]], case: &str| {
            for pair in pixels.windows(2) {
                assert!(
                    lightness(&pair[1], 0.5) >= lightness(&pair[0], -0.5),
                    "{case}: tones keep their order at L {}",
                    lightness(&pair[0], 0.0)
                );
            }
        };
        let mut zones = vec![serde_json::json!({}); 11];
        zones[5] = serde_json::json!({ "luminance": 100 });
        zones[6] = serde_json::json!({ "luminance": -100 });
        in_order(
            &render(serde_json::json!({ "softness": 0.02, "zones": zones })),
            "neighbours",
        );
        zones[5] = serde_json::json!({ "luminance": 100, "centerOffset": -0.05 });
        zones[6] = serde_json::json!({ "luminance": -100, "centerOffset": 0.05 });
        in_order(
            &render(serde_json::json!({ "zones": zones })),
            "moved apart",
        );

        // Zone V alone at +100 lifts its centre by about 0.08: the 1.5-zone shift, shared with
        // its neighbours by the luminance spread (σ 0.075).
        let mut zones = vec![serde_json::json!({}); 11];
        zones[5] = serde_json::json!({ "luminance": 100 });
        let moved_pixels = render(serde_json::json!({ "softness": 0.02, "zones": zones }));
        in_order(&moved_pixels, "Zone V");
        let moved = to_lab(&moved_pixels);
        let mut checked_centre = 0;
        for (index, (plain, moved)) in plain.iter().zip(&moved).enumerate() {
            let l = plain[0];
            let unchanged = within_one_step(&moved_pixels[index], &plain_pixels[index]);
            assert!(
                unchanged || chroma(moved) < 2e-3,
                "luminance alone stays neutral at L {l}"
            );
            if (l - 0.5).abs() < 0.005 {
                assert!((moved[0] - l - 0.08).abs() < 0.01, "Zone V lifted at L {l}");
                checked_centre += 1;
            }
        }
        assert!(checked_centre > 0, "the ramp crosses Zone V");
    }

    #[test]
    fn inactive_masks_do_not_activate_flare_generation() {
        let mut adjustments = AllAdjustments::default();
        adjustments.mask_adjustments[0].flare_amount = 0.65;

        assert_eq!(flare_generation_amount(&adjustments), 0.0);
    }
}
