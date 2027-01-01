#[cfg(not(all(target_os = "windows", target_arch = "aarch64")))]
use mimalloc::MiMalloc;

#[cfg(not(all(target_os = "windows", target_arch = "aarch64")))]
#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

mod adjustment_utils;
mod ai_background;
mod ai_base_cache;
mod ai_commands;
mod ai_connector;
mod ai_denoise;
mod ai_processing;
mod ai_upscale;
mod album_publish;
mod android_integration;
mod app_settings;
mod app_state;
mod auto_straighten;
mod background_activity;
mod baseline_exposure;
mod blend_pad;
mod blocking_command;
mod cache_codec;
mod cache_utils;
mod camera_import;
mod capture_sharpening;
mod color_label_check;
mod color_labels;
mod colour_profile;
mod culling;
mod custom_profile;
mod dehaze;
mod demosaic;
mod denoising;
mod duplicate_finder;
mod edit_history;
mod editor_round_trip;
mod effect_maps;
mod embedded_xmp;
mod exif_processing;
mod export_processing;
mod file_management;
mod focus_point;
mod fog;
mod formats;
mod geometry_analysis;
mod gpu_compute;
mod gpu_processing;
mod guided_filter;
mod guided_perspective;
mod heif;
mod hot_pixels;
mod identifier_migration;
mod image_fingerprint;
mod image_loader;
mod image_preload;
mod image_processing;
mod import_duplicates;
mod inpainting;
mod keyword_index;
mod launch_request;
mod layered_tiff;
mod lens_blur;
mod lens_correction;
mod library;
mod library_catalog;
mod lightroom_acr;
mod lightroom_curves;
mod lightroom_masks;
mod lightroom_xmp;
mod lights_out_cover;
mod lut_processing;
mod lut_studio;
mod mask_generation;
mod memory_budget;
mod merge;
mod models_location;
mod modifier_keys;
mod monochrome_mix;
mod motion_blur;
mod multi_exposure;
mod naming;
mod negative_conversion;
mod noise_reduction;
mod optical_flow;
mod path_changes;
mod photo_import;
mod preset_converter;
mod preset_file;
mod preview_jpeg;
mod previous_import;
mod raw_processing;
#[cfg(test)]
mod reference_benchmark;
#[cfg(test)]
mod reference_edits;
#[cfg(test)]
mod reference_renders;
mod relight;
mod rename;
mod render_source;
mod retouch;
mod settings_backup;
mod sftp;
mod sidecar_cleanup;
mod sidecar_store;
mod smart_albums;
mod tagging;
mod tagging_utils;
mod tiff_metadata;
mod tone_mapping;
#[cfg(target_os = "linux")]
mod wayland_nvidia_quirk;
mod white_balance;
mod window_customizer;
mod zone_tint;

use std::collections::{HashMap, hash_map::DefaultHasher};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::io::Write;
use std::panic;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use std::borrow::Cow;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GenericImageView, ImageBuffer, Luma, RgbImage, Rgba};
use imageproc::drawing::draw_line_segment_mut;
use imageproc::edges::canny;
use imageproc::hough::{LineDetectionOptions, detect_lines};
use imgref::ImgRef;
use mozjpeg_rs::{Encoder, Preset};
use rgb::{FromSlice, RGBA8};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{Emitter, Manager, ipc::Response};
use tempfile::NamedTempFile;
use tokio::sync::Mutex as TokioMutex;

use crate::cache_utils::{
    DecodedImageCache, GEOMETRY_KEYS, WarpedImageCache, calculate_full_job_hash,
    calculate_geometry_hash, calculate_patch_hash, calculate_transform_hash, calculate_visual_hash,
};
use crate::file_management::{parse_virtual_path, read_file_mapped};
use crate::formats::is_raw_file;
use crate::gpu_processing::DisplayLayer;
use crate::image_loader::{BaseSize, load_and_composite, prepare_base_image};
use crate::image_processing::{
    Crop, GeometryParams, GpuContext, NoiseReductionFailure, RenderRequest, apply_coarse_rotation,
    apply_flip, apply_geometry_warp, build_full_source_image, downscale_f32_image,
    get_adjustments_for_file, get_or_init_gpu_context, process_and_get_dynamic_image,
    resolve_tonemapper_override, resolve_tonemapper_override_from_handle, warp_image_geometry,
};
use crate::mask_generation::{
    MaskDefinition, MaskPhotoSource, generate_mask_bitmap, get_cached_or_generate_mask,
};
use crate::render_source::{Effects, Frame, RenderSource};
use crate::white_balance::{CameraWhite, FoundWhite, TemperatureTint};
use crate::window_customizer::{MAIN_WINDOW_LABEL, PinchZoomDisablePlugin};
pub use adjustment_utils::*;
pub use android_integration::*;
pub use app_settings::*;
pub use app_state::*;
pub use launch_request::*;
use tagging_utils::{candidates, hierarchy};

#[cfg(target_os = "macos")]
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
extern "C" fn mark_shutting_down() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
}

#[cfg(target_os = "macos")]
extern "C" fn force_exit(_signal: libc::c_int) {
    if SHUTTING_DOWN.load(Ordering::SeqCst) {
        unsafe {
            libc::_exit(process_exit_code());
        }
    }
}

#[cfg(target_os = "macos")]
pub fn register_exit_handler() {
    static ATEXIT: std::sync::Once = std::sync::Once::new();
    unsafe {
        libc::signal(libc::SIGABRT, force_exit as *const () as libc::sighandler_t);
    }
    ATEXIT.call_once(|| unsafe {
        libc::atexit(mark_shutting_down);
    });
}

#[cfg(not(target_os = "macos"))]
pub fn register_exit_handler() {}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CommunityPreset {
    pub name: String,
    pub creator: String,
    pub adjustments: Value,
    #[serde(rename = "includeMasks")]
    pub include_masks: Option<bool>,
    #[serde(rename = "includeCropTransform")]
    pub include_crop_transform: Option<bool>,
}

#[derive(serde::Serialize)]
struct ImageDimensions {
    width: u32,
    height: u32,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WgpuTransformPayload {
    pub window_width: f32,
    pub window_height: f32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub clip_x: f32,
    pub clip_y: f32,
    pub clip_width: f32,
    pub clip_height: f32,
    pub bg_primary: [f32; 4],
    pub bg_secondary: [f32; 4],
    pub pixelated: bool,
    pub visible: bool,
    /// Keep showing the last frame and ignore this transform; see `WgpuDisplay::hold_frame`.
    #[serde(default)]
    pub hold_frame: bool,
    /// Compare's split, in window pixels; see `DisplayTransform::split_origin`. Zero: no split.
    #[serde(default)]
    pub split_origin: [f32; 2],
    #[serde(default)]
    pub split_normal: [f32; 2],
    #[serde(default)]
    pub split_offset: [f32; 2],
}

fn get_or_compute_stage(
    cache: &Mutex<Option<(u64, Arc<DynamicImage>)>>,
    key: u64,
    compute: impl FnOnce() -> Result<Arc<DynamicImage>, String>,
) -> Result<Arc<DynamicImage>, String> {
    let mut cache_lock = cache.lock().unwrap_or_else(|e| e.into_inner());

    if let Some((hash, img)) = cache_lock.as_ref()
        && *hash == key
    {
        return Ok(Arc::clone(img));
    }

    let img = compute()?;
    *cache_lock = Some((key, Arc::clone(&img)));
    Ok(img)
}

pub(crate) fn into_stage_image(
    image: Cow<'_, DynamicImage>,
    source: &Arc<DynamicImage>,
) -> Arc<DynamicImage> {
    match image {
        Cow::Borrowed(_) => Arc::clone(source),
        Cow::Owned(img) => Arc::new(img),
    }
}

/// How much larger than the preview the editor preview is warped (upstream `346a49ea`,
/// decision 2 in `GPU_COMPUTE_PLAN.md`), so the warp's resampling stays sharp.
pub(crate) const GEOMETRY_PREVIEW_SUPERSAMPLE: f64 = 2.0;

/// Identifies a photo's patched full-resolution base in `AppState::patched_cache`.
pub(crate) fn patched_key(path: &str, patch_hash: u64) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    patch_hash.hash(&mut hasher);
    hasher.finish()
}

/// The sizes an edit's preview is made at (`preview_sizes`).
pub(crate) struct PreviewSizes {
    /// The patched base's pixels per decoded-photo pixel.
    base_scale: f64,
    crop: Option<Crop>,
    /// The cropped photo's width, in decoded-photo pixels.
    full_w: f64,
    /// The whole frame at the preview size.
    target: (u32, u32),
    /// What the patched base is shrunk to for upload; `None` uploads it as it is.
    pub(crate) upload: Option<(u32, u32)>,
}

/// The sizes of the preview of `adjustments` at `preview_dim` on the long side, for a photo
/// decoded `decoded_w` wide whose patched base is `patched_w` by `patched_h`.
pub(crate) fn preview_sizes(
    context: &GpuContext,
    adjustments: &serde_json::Value,
    decoded_w: u32,
    (patched_w, patched_h): (u32, u32),
    preview_dim: u32,
) -> PreviewSizes {
    // The crop and the returned scale are in decoded-photo pixels; the patched
    // base is `base_scale` times larger with Super Resolution.
    let base_scale = patched_w as f64 / decoded_w.max(1) as f64;
    let orientation_steps = adjustments["orientationSteps"].as_u64().unwrap_or(0);
    let (oriented_w, oriented_h) = if orientation_steps % 2 == 1 {
        (patched_h as f64 / base_scale, patched_w as f64 / base_scale)
    } else {
        (patched_w as f64 / base_scale, patched_h as f64 / base_scale)
    };

    let crop: Option<Crop> = serde::Deserialize::deserialize(&adjustments["crop"]).ok();
    let (full_w, full_h) = crop
        .as_ref()
        .and_then(|c| {
            let (x, y) = (c.x.round().max(0.0), c.y.round().max(0.0));
            let (w, h) = (c.width.round(), c.height.round());
            (w > 0.0 && h > 0.0 && x < oriented_w && y < oriented_h)
                .then(|| ((oriented_w - x).min(w), (oriented_h - y).min(h)))
        })
        .unwrap_or((oriented_w, oriented_h));

    let target_scale = (preview_dim as f64 / (full_w.max(full_h) * base_scale)).min(1.0);
    let scaled = |scale: f64| {
        (
            ((patched_w as f64 * scale).round() as u32).max(1),
            ((patched_h as f64 * scale).round() as u32).max(1),
        )
    };
    let upload_scale = if crate::render_source::warp_of(adjustments).is_some() {
        target_scale * GEOMETRY_PREVIEW_SUPERSAMPLE
    } else {
        target_scale
    }
    .min(gpu_processing::gpu_fit_scale(context, patched_w, patched_h) as f64)
    .min(1.0);

    PreviewSizes {
        base_scale,
        crop,
        full_w,
        target: scaled(target_scale),
        upload: (upload_scale < 1.0).then(|| scaled(upload_scale)),
    }
}

/// Builds the editor preview: the patched full-resolution base (cached), shrunk (cached, or
/// prepared ahead by `image_preload`) to the preview size, or to
/// `GEOMETRY_PREVIEW_SUPERSAMPLE` times it when the edit warps; the warp, the shrink to the
/// preview size, relight, fog, lens blur, orientation, rotation and crop follow on the GPU
/// (the returned stages), so adjusting any of them only re-runs the GPU stages.
pub fn prepare_preview_source(
    state: &tauri::State<AppState>,
    context: &GpuContext,
    loaded_image: &LoadedImage,
    adjustments: &serde_json::Value,
    preview_dim: u32,
) -> Result<PreviewSource, String> {
    let patch_hash = calculate_patch_hash(adjustments);
    let patched_key = patched_key(&loaded_image.path, patch_hash);
    let patched = || {
        get_or_compute_stage(&state.patched_cache, patched_key, || {
            compute_patched(loaded_image, adjustments)
        })
    };
    let prepared = state
        .prepared_previews
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&loaded_image.path, &loaded_image.image, patch_hash);

    let (patched_w, patched_h) = match &prepared {
        Some(prepared) => prepared.base_size,
        None => patched()?.dimensions(),
    };
    let PreviewSizes {
        base_scale,
        crop,
        full_w,
        target: (target_w, target_h),
        upload,
    } = preview_sizes(
        context,
        adjustments,
        loaded_image.image.width(),
        (patched_w, patched_h),
        preview_dim,
    );

    let uploaded = match (upload, prepared) {
        (Some(size), Some(prepared)) if prepared.upload_size == size => prepared.image,
        (Some(size), _) => {
            let mut hasher = DefaultHasher::new();
            patched_key.hash(&mut hasher);
            size.hash(&mut hasher);

            get_or_compute_stage(&state.upload_cache, hasher.finish(), || {
                Ok(Arc::new(downscale_f32_image(&*patched()?, size.0, size.1)))
            })?
        }
        (None, _) => patched()?,
    };
    let warp = crate::render_source::warp_of(adjustments);

    let mut hasher = DefaultHasher::new();
    patched_key.hash(&mut hasher);
    uploaded.dimensions().hash(&mut hasher);
    let uploaded_key = hasher.finish();

    // The supersampled upload shrinks to the preview size after the warp.
    let working_fit =
        (warp.is_some() && uploaded.width() > target_w).then_some((target_w, target_h));
    let working_size = crate::render_source::RenderSource::plain(&uploaded, uploaded_key)
        .with_working_fit(working_fit)
        .working_size();
    let working_scale = working_size.0 as f64 / patched_w.max(1) as f64 * base_scale;

    let max_dim = preview_dim as f64;
    let frame = Frame {
        crop: crop.as_ref().map(|c| Crop {
            x: c.x * working_scale,
            y: c.y * working_scale,
            width: (c.width * working_scale).min(max_dim),
            height: (c.height * working_scale).min(max_dim),
        }),
        ..Frame::from_adjustments(adjustments)
    };

    let scale = if full_w > 0.0 {
        (frame.size(working_size).0 as f64 / full_w) as f32
    } else {
        1.0
    };

    Ok(PreviewSource {
        warp,
        working_fit,
        effects: Effects::prepare(adjustments, working_size),
        image: uploaded,
        id: uploaded_key,
        frame,
        scale,
        unscaled_crop_offset: crop.map_or((0.0, 0.0), |c| (c.x as f32, c.y as f32)),
    })
}

pub(crate) fn compute_patched(
    loaded_image: &LoadedImage,
    adjustments: &serde_json::Value,
) -> Result<Arc<DynamicImage>, String> {
    let prepared = prepare_base_image(
        &loaded_image.image,
        &loaded_image.path,
        adjustments,
        BaseSize::Upscaled,
    )
    .map_err(|e| format!("Failed to prepare base image: {}", e))?;
    Ok(into_stage_image(prepared, &loaded_image.image))
}

#[tauri::command]
fn get_image_dimensions(path: String) -> Result<ImageDimensions, String> {
    let (source_path, _) = parse_virtual_path(&path);
    image::image_dimensions(&source_path)
        .map(|(width, height)| ImageDimensions { width, height })
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_thumbnail_generation(
    state: tauri::State<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    state
        .thumbnail_cancellation_token
        .store(true, Ordering::SeqCst);

    let mut tracker = state.thumbnail_progress.lock().unwrap();
    tracker.total = 0;
    tracker.completed = 0;
    drop(tracker);

    let _ = app_handle.emit(
        "thumbnail-progress",
        serde_json::json!({ "current": 0, "total": 0 }),
    );
    Ok(())
}

/// The ONNX Runtime library bundled in `resources/` (`ORT_DYLIB_PATH`).
#[cfg(not(target_os = "android"))]
pub(crate) const ORT_LIBRARY_NAME: &str = if cfg!(target_os = "windows") {
    "onnxruntime.dll"
} else if cfg!(target_os = "macos") {
    "libonnxruntime.dylib"
} else {
    "libonnxruntime.so"
};

/// The decoded photo with its geometry (`js_adjustments` already carrying the lens profile), as
/// masks and the AI tools sample it.
pub fn full_warped_image(
    decoded: &DynamicImage,
    is_raw: bool,
    js_adjustments: &serde_json::Value,
) -> DynamicImage {
    apply_geometry_warp(build_full_source_image(decoded, is_raw), js_adjustments).into_owned()
}

/// The open photo as `full_warped_image` warps it for `js_adjustments`, cached.
pub fn get_cached_full_warped_image(
    state: &tauri::State<AppState>,
    js_adjustments: &serde_json::Value,
) -> Result<Arc<DynamicImage>, String> {
    cached_warped_image(state, open_photo(state)?, js_adjustments)
}

/// `get_cached_full_warped_image`, refused when the open photo is not `path`: a request sent
/// before another photo opened, whose result the AI caches would file under `path`.
pub fn get_cached_full_warped_image_of(
    state: &tauri::State<AppState>,
    path: &str,
    js_adjustments: &serde_json::Value,
) -> Result<Arc<DynamicImage>, String> {
    let loaded = open_photo(state)?;
    if loaded.path != path {
        return Err("Another photo was opened while this one was being processed".to_string());
    }
    cached_warped_image(state, loaded, js_adjustments)
}

/// The open photo's path and image, read together so they belong to the same photo.
fn open_photo(state: &tauri::State<AppState>) -> Result<LoadedImage, String> {
    state
        .original_image
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "No original image loaded".to_string())
}

fn cached_warped_image(
    state: &tauri::State<AppState>,
    loaded: LoadedImage,
    js_adjustments: &serde_json::Value,
) -> Result<Arc<DynamicImage>, String> {
    let with_profile = lens_correction::with_lens_profile(&loaded.path, js_adjustments);
    let js_adjustments = with_profile.as_ref();
    let geo_hash = calculate_geometry_hash(js_adjustments);

    if let Some(cached) = state
        .full_warped_cache
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|cache| cache.get(&loaded.image, geo_hash))
    {
        return Ok(cached);
    }

    let warped = Arc::new(full_warped_image(
        loaded.image.as_ref(),
        loaded.is_raw,
        js_adjustments,
    ));

    // Stored only while its photo is still open (`load_image` clears the cache when another
    // opens), so a request that outlives the switch leaves nothing behind.
    let open = state.original_image.lock().unwrap();
    if open
        .as_ref()
        .is_some_and(|open| Arc::ptr_eq(&open.image, &loaded.image))
    {
        *state.full_warped_cache.lock().unwrap() = Some(WarpedImageCache::new(
            &loaded.image,
            geo_hash,
            Arc::clone(&warped),
        ));
    }

    Ok(warped)
}

#[tauri::command]
async fn update_wgpu_transform(
    payload: WgpuTransformPayload,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let context = match state.gpu_context.lock().unwrap().as_ref() {
        Some(c) => c.clone(),
        None => return Ok(()),
    };

    tokio::task::spawn_blocking(move || {
        let mut display_lock = context.display.lock().unwrap();
        if let Some(display) = display_lock.as_mut() {
            display.hold_frame = payload.hold_frame;
            if payload.hold_frame {
                return;
            }
            display.latest_transform.rect = [payload.x, payload.y, payload.width, payload.height];
            display.latest_transform.clip = [
                payload.clip_x,
                payload.clip_y,
                payload.clip_width,
                payload.clip_height,
            ];
            display.latest_transform.window = [payload.window_width, payload.window_height];
            display.latest_transform.bg_primary = payload.bg_primary;
            display.latest_transform.bg_secondary = payload.bg_secondary;
            display.latest_transform.pixelated = if payload.pixelated { 1.0 } else { 0.0 };
            display.latest_transform.split_origin = payload.split_origin;
            display.latest_transform.split_normal = payload.split_normal;
            display.latest_transform.split_offset = payload.split_offset;
            display.is_visible = payload.visible;

            context.queue.write_buffer(
                &display.transform_buffer,
                0,
                bytemuck::bytes_of(&display.latest_transform),
            );
            display.render(&context.device, &context.queue);
        }
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?;

    Ok(())
}

/// Frees the Before photo once Compare and Show Original are off: its preview source and its
/// texture on the display.
#[tauri::command]
async fn release_original_preview(state: tauri::State<'_, AppState>) -> Result<(), String> {
    *state.cached_original_preview.lock().unwrap() = None;
    let Some(context) = state.gpu_context.lock().unwrap().clone() else {
        return Ok(());
    };

    tokio::task::spawn_blocking(move || {
        if let Some(display) = context
            .display
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            display.original_texture = None;
            display.rebind(&context.device);
        }
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))
}

/// Everything the Develop preview renders besides its base image. The preview job and
/// `sample_adjustment_probe` both build it, so a probe reads exactly what the preview shows.
struct EditorRender {
    adjustments: crate::image_processing::AllAdjustments,
    mask_bitmaps: Vec<ImageBuffer<Luma<u8>, Vec<u8>>>,
    lut: Option<Arc<lut_processing::Lut>>,
    profile: Option<Arc<custom_profile::ProfileTable>>,
    motion_blur: crate::motion_blur::MotionBlurs,
}

impl EditorRender {
    fn prepare(
        app_handle: &tauri::AppHandle,
        state: &tauri::State<AppState>,
        loaded_image: &LoadedImage,
        adjustments: &serde_json::Value,
        (width, height): (u32, u32),
        scale: f32,
        unscaled_crop_offset: (f32, f32),
    ) -> Self {
        let mask_definitions: Vec<MaskDefinition> = adjustments
            .get("masks")
            .and_then(|m| serde::Deserialize::deserialize(m).ok())
            .unwrap_or_default();
        let crop_offset = (
            unscaled_crop_offset.0 * scale,
            unscaled_crop_offset.1 * scale,
        );
        let mask_bitmaps = mask_definitions
            .iter()
            .filter_map(|def| {
                get_cached_or_generate_mask(
                    state,
                    def,
                    width,
                    height,
                    scale,
                    crop_offset,
                    adjustments,
                    &MaskPhotoSource::editor(),
                )
            })
            .collect();

        let is_raw = loaded_image.is_raw;
        let tm_override = resolve_tonemapper_override_from_handle(app_handle, is_raw);
        let all_adjustments =
            get_adjustments_for_file(adjustments, is_raw, tm_override, &loaded_image.path);

        Self {
            adjustments: all_adjustments,
            mask_bitmaps,
            lut: lut_processing::lut_for_adjustments(state, adjustments),
            profile: custom_profile::table_for_adjustments(adjustments),
            motion_blur: crate::motion_blur::MotionBlurs::new(
                adjustments,
                (width, height),
                crop_offset,
                crate::motion_blur::render_extent(&loaded_image.image, scale),
            ),
        }
    }

    fn request<'a>(
        &'a self,
        roi: Option<crate::gpu_processing::Roi>,
        probe: Option<crate::gpu_processing::SampleProbe>,
        on_noise_reduction_failure: NoiseReductionFailure<'a>,
    ) -> RenderRequest<'a> {
        RenderRequest {
            adjustments: self.adjustments,
            mask_bitmaps: &self.mask_bitmaps,
            lut: self.lut.clone(),
            profile: self.profile.clone(),
            roi,
            motion_blur: self.motion_blur.clone(),
            probe,
            on_noise_reduction_failure,
        }
    }
}

/// The pixels in a rectangle of the Develop preview as a targeted adjustment reads them at
/// `probe`'s stage, RGBA8: centred on `x`, `y`, reaching `radius_x` and `radius_y` to each
/// side (`x` and `radius_x` as fractions of its width, `y` and `radius_y` of its height).
#[tauri::command]
async fn sample_adjustment_probe(
    js_adjustments: serde_json::Value,
    x: f32,
    y: f32,
    radius_x: f32,
    radius_y: f32,
    probe: crate::gpu_processing::SampleProbe,
    app_handle: tauri::AppHandle,
) -> Result<Response, String> {
    tokio::task::spawn_blocking(move || {
        let sample = render_adjustment_probe(
            &app_handle,
            js_adjustments,
            probe,
            probe_region(x, y, radius_x, radius_y),
        )?;
        Ok(Response::new(sample.into_bytes()))
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?
}

/// A rectangle of a probe render centred on `x`, `y`, reaching `radius_x` and `radius_y` to
/// each side (fractions of its width and height), at least one pixel.
fn probe_region(
    x: f32,
    y: f32,
    radius_x: f32,
    radius_y: f32,
) -> impl FnOnce(u32, u32) -> crate::gpu_processing::Roi {
    move |width, height| {
        let half_x = (radius_x * width as f32).max(1.0);
        let half_y = (radius_y * height as f32).max(1.0);
        let x0 = (x * width as f32 - half_x).clamp(0.0, width as f32 - 1.0) as u32;
        let y0 = (y * height as f32 - half_y).clamp(0.0, height as f32 - 1.0) as u32;
        let x1 = ((x * width as f32 + half_x).ceil() as u32).clamp(x0 + 1, width);
        let y1 = ((y * height as f32 + half_y).ceil() as u32).clamp(y0 + 1, height);
        crate::gpu_processing::Roi {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }
}

/// How the open photo's camera sees whites, when its white is wanted in Kelvin (`kelvin`) and
/// it is a RAW with a usable colour matrix.
fn open_photo_camera(photo: &LoadedImage, kelvin: bool) -> Option<CameraWhite> {
    (kelvin && photo.is_raw)
        .then(|| white_balance::camera_white(&photo.path))
        .flatten()
}

/// The white balance eyedropper: the white that renders the Develop preview neutral in a
/// rectangle (placed as in `sample_adjustment_probe`), in Kelvin when `kelvin` and the photo is
/// a RAW with a usable colour matrix, else relative (`white_balance::find_white`). `None` for a
/// black spot.
#[tauri::command]
async fn pick_white_balance(
    js_adjustments: serde_json::Value,
    x: f32,
    y: f32,
    radius_x: f32,
    radius_y: f32,
    kelvin: bool,
    app_handle: tauri::AppHandle,
) -> Result<Option<TemperatureTint>, String> {
    tokio::task::spawn_blocking(move || {
        let probe = render_adjustment_probe(
            &app_handle,
            js_adjustments,
            crate::gpu_processing::SampleProbe::WhiteBalance,
            probe_region(x, y, radius_x, radius_y),
        )?
        .to_rgba8();
        let colour = white_balance::mean_probe_colour(&probe);
        let photo = open_photo(&app_handle.state::<AppState>())?;
        let camera = open_photo_camera(&photo, kelvin);
        Ok(
            white_balance::find_white(camera, |camera| camera.white_of(colour?))
                .map(FoundWhite::value),
        )
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?
}

/// Auto white balance of the open photo (`white_balance::auto_white`), in Kelvin or relative
/// as `pick_white_balance` finds it. `None` when there is nothing to judge by.
#[tauri::command]
async fn estimate_auto_white_balance(
    kelvin: bool,
    app_handle: tauri::AppHandle,
) -> Result<Option<TemperatureTint>, String> {
    tokio::task::spawn_blocking(move || {
        let photo = open_photo(&app_handle.state::<AppState>())?;
        let camera = open_photo_camera(&photo, kelvin);
        Ok(white_balance::auto_white(&photo.image, photo.is_raw, camera).map(FoundWhite::value))
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?
}

/// Fits the white balance of a preset or a paste (`white`, its white balance keys) to the open
/// photo, whose edit is `edit` (`white_balance::fit_to_photo`; Auto is measured on it): the
/// keys to set, none when the photo keeps its own white.
#[tauri::command]
async fn fit_white_balance(
    mut white: serde_json::Map<String, Value>,
    edit: Value,
    app_handle: tauri::AppHandle,
) -> Result<serde_json::Map<String, Value>, String> {
    tokio::task::spawn_blocking(move || {
        let photo = open_photo(&app_handle.state::<AppState>())?;
        let camera = open_photo_camera(&photo, true);
        let target = white_balance::FitTarget {
            edit: &edit,
            kelvin: camera.is_some(),
        };
        white_balance::fit_to_photo(&mut white, target, || {
            white_balance::auto_white(&photo.image, photo.is_raw, camera)
        });
        Ok(white)
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?
}

/// "Upgrade to Kelvin" for the open photo, whose edit is `edit`
/// (`white_balance::upgrade_to_kelvin`): the keys to set, `None` when it has no relative white or
/// is not a RAW with a usable colour matrix.
#[tauri::command]
async fn upgrade_white_balance(
    edit: Value,
    app_handle: tauri::AppHandle,
) -> Result<Option<serde_json::Map<String, Value>>, String> {
    tokio::task::spawn_blocking(move || {
        let photo = open_photo(&app_handle.state::<AppState>())?;
        Ok(open_photo_camera(&photo, true)
            .and_then(|camera| white_balance::upgrade_to_kelvin(&edit, &camera)))
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?
}

/// Zone Color Grading's Alt/Option mask preview: where the chosen `zones` colour the Develop
/// preview (`zone_tint::ZoneWeights` over the `zoneTint` probe's smoothed lightness), as the mask
/// overlay's red PNG data URL at the preview's size.
#[tauri::command]
async fn generate_zone_tint_overlay(
    js_adjustments: serde_json::Value,
    zones: Vec<usize>,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let weights = zone_tint::ZoneWeights::from_json(js_adjustments.get("zoneTint"), &zones);
        let lightness = render_adjustment_probe(
            &app_handle,
            js_adjustments,
            crate::gpu_processing::SampleProbe::ZoneTint,
            |width, height| crate::gpu_processing::Roi {
                x: 0,
                y: 0,
                width,
                height,
            },
        )?
        .to_rgba8();
        let strength = image::GrayImage::from_fn(lightness.width(), lightness.height(), |x, y| {
            // Green: the lightness the colour is weighed by, after mask smoothing.
            let l = lightness.get_pixel(x, y)[1] as f32 / 255.0;
            Luma([(weights.weight(l) * 255.0).round() as u8])
        });
        mask_generation::mask_overlay_data_url(&strength)
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?
}

/// The Develop preview rendered at `probe`'s stage inside the rectangle `region` chooses from
/// the preview's size; fails while the preview for these adjustments is not ready.
fn render_adjustment_probe(
    app_handle: &tauri::AppHandle,
    mut adjustments: serde_json::Value,
    probe: crate::gpu_processing::SampleProbe,
    region: impl FnOnce(u32, u32) -> crate::gpu_processing::Roi,
) -> Result<DynamicImage, String> {
    let state = app_handle.state::<AppState>();
    let context = get_or_init_gpu_context(&state, app_handle)?;
    let loaded_image = state
        .original_image
        .lock()
        .unwrap()
        .clone()
        .ok_or("No original image loaded")?;
    hydrate_adjustments(&state, &mut adjustments);

    let transform_hash = calculate_transform_hash(&adjustments);
    let preview = state
        .cached_preview
        .lock()
        .unwrap()
        .as_ref()
        .filter(|cached| cached.transform_hash == transform_hash)
        .map(|cached| cached.preview.clone())
        .ok_or("The Develop preview is not ready")?;
    let source = preview.render_source();

    let (width, height) = source.size();
    let editor_render = EditorRender::prepare(
        app_handle,
        &state,
        &loaded_image,
        &adjustments,
        (width, height),
        preview.scale,
        preview.unscaled_crop_offset,
    );
    process_and_get_dynamic_image(
        &context,
        &state,
        &source,
        editor_render.request(
            Some(region(width, height)),
            Some(probe),
            NoiseReductionFailure::Skip,
        ),
        "sample_adjustment_probe",
    )
}

#[allow(clippy::too_many_arguments)]
fn process_preview_job(
    app_handle: &tauri::AppHandle,
    state: tauri::State<AppState>,
    mut adjustments_json: serde_json::Value,
    layer: DisplayLayer,
    is_interactive: bool,
    interactive_scale: Option<f32>,
    target_resolution: Option<u32>,
    roi: Option<(f32, f32, f32, f32)>,
    compute_analytics: bool,
    compute_waveform: bool,
    active_waveform_channel: Option<&str>,
) -> Result<Vec<u8>, String> {
    let fn_start = std::time::Instant::now();
    let _interactive = state.interactive_work.begin();
    let context = get_or_init_gpu_context(&state, app_handle)?;
    // Clone and Heal strokes being painted are drawn on the small preview, every frame anew.
    let painted_repairs = inpainting::take_painted_repairs(&mut adjustments_json);
    hydrate_adjustments(&state, &mut adjustments_json);
    let adjustments_clone = adjustments_json;

    let loaded_image_guard = state.original_image.lock().unwrap();
    let loaded_image = loaded_image_guard
        .as_ref()
        .ok_or("No original image loaded")?
        .clone();
    drop(loaded_image_guard);

    crate::ai_denoise::ensure_generated(app_handle, &loaded_image, &adjustments_clone);
    crate::ai_upscale::ensure_generated(app_handle, &loaded_image, &adjustments_clone);

    let new_transform_hash = calculate_transform_hash(&adjustments_clone);
    let settings = app_settings::settings_snapshot(app_handle).unwrap_or_default();
    let live_quality = settings.live_preview_quality.as_deref().unwrap_or("high");

    let default_preview_dim = settings.editor_preview_resolution.unwrap_or(1920);
    let preview_dim = target_resolution.unwrap_or(default_preview_dim);
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let use_wgpu_renderer = settings.use_wgpu_renderer.unwrap_or(true);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let use_wgpu_renderer = false;

    let has_roi = roi.is_some();
    let (interactive_divisor, interactive_quality) = match live_quality {
        "full" => (1.0_f32, 85_u8),
        "performance" => (if has_roi { 1.8_f32 } else { 1.5_f32 }, 65_u8),
        _ => (1.4_f32, 75_u8),
    };
    // A mask shape drag asks for a smaller frame still (`interactive_scale`), as Lightroom
    // Classic does: it keeps up with the pointer, and the release renders it sharp again.
    let divisor = interactive_divisor / interactive_scale.unwrap_or(1.0).clamp(0.1, 1.0);
    // A painted repair changes the source itself, so that is made at the frame's size already.
    let (preview_dim, divisor) = if !painted_repairs.is_empty() && divisor > 1.0 {
        ((preview_dim as f32 / divisor) as u32, 1.0)
    } else {
        (preview_dim, divisor)
    };

    // The Before photo keeps its own source, so rendering it never replaces the edit's, which
    // the next edited frame, the colour probe and export reuse.
    let cached_preview = match layer {
        DisplayLayer::Edited => &state.cached_preview,
        DisplayLayer::Original => &state.cached_original_preview,
    };
    let mut cached_preview_lock = cached_preview.lock().unwrap();
    let mut preview = match cached_preview_lock
        .as_ref()
        .filter(|c| c.transform_hash == new_transform_hash && c.preview_dim == preview_dim)
    {
        Some(cached) => cached.preview.clone(),
        None => {
            let preview = prepare_preview_source(
                &state,
                &context,
                &loaded_image,
                &adjustments_clone,
                preview_dim,
            )?;
            *cached_preview_lock = Some(CachedPreview {
                preview: preview.clone(),
                transform_hash: new_transform_hash,
                preview_dim,
            });
            preview
        }
    };
    drop(cached_preview_lock);

    if !painted_repairs.is_empty() {
        let scale = preview.image.width() as f32 / loaded_image.image.width().max(1) as f32;
        if let Some(image) = inpainting::draw_painted_repairs(
            &preview.image,
            scale,
            &painted_repairs,
            &adjustments_clone,
            loaded_image.is_raw,
            &mut state.painted_sources.lock().unwrap(),
        ) {
            let mut hasher = DefaultHasher::new();
            preview.id.hash(&mut hasher);
            for painted in &painted_repairs {
                serde_json::to_string(&painted.sub_masks)
                    .unwrap_or_default()
                    .hash(&mut hasher);
            }
            preview.id = hasher.finish();
            preview.image = Arc::new(image);
        }
    }

    let full_source = preview.render_source();
    let full_size = full_source.size();
    let (processing_source, jpeg_quality) = if is_interactive {
        let source = if divisor > 1.0 {
            let target_size = (preview_dim as f32 / divisor) as u32;
            let (w, h) = full_size;
            full_source.fitted(if w > h {
                let ratio = h as f32 / w as f32;
                (target_size, (target_size as f32 * ratio) as u32)
            } else {
                let ratio = w as f32 / h as f32;
                ((target_size as f32 * ratio) as u32, target_size)
            })
        } else {
            full_source
        };
        (source, interactive_quality)
    } else {
        (full_source, 94)
    };

    let (preview_width, preview_height) = processing_source.size();
    let effective_scale = if full_size.0 > 0 {
        preview.scale * preview_width as f32 / full_size.0 as f32
    } else {
        preview.scale
    };
    let unscaled_crop_offset = preview.unscaled_crop_offset;

    let pixel_roi = if is_interactive {
        roi.map(|(nx, ny, nw, nh)| crate::gpu_processing::Roi {
            x: (nx * preview_width as f32).round() as u32,
            y: (ny * preview_height as f32).round() as u32,
            width: (nw * preview_width as f32).round() as u32,
            height: (nh * preview_height as f32).round() as u32,
        })
    } else {
        None
    };

    let editor_render = EditorRender::prepare(
        app_handle,
        &state,
        &loaded_image,
        &adjustments_clone,
        (preview_width, preview_height),
        effective_scale,
        unscaled_crop_offset,
    );
    let final_adjustments = editor_render.adjustments;

    // The histogram and waveform always describe the edit, so not a slider preview's view.
    let wants_analytics = layer == DisplayLayer::Edited
        && final_adjustments.global.slider_preview == 0
        && (!is_interactive || compute_analytics);
    let channel_filter = if is_interactive {
        active_waveform_channel.map(|s| s.to_string())
    } else {
        None
    };

    let analytics_config = if wants_analytics {
        state
            .analytics_worker_tx
            .lock()
            .unwrap()
            .clone()
            .map(|tx| crate::AnalyticsConfig {
                path: loaded_image.path.clone(),
                compute_waveform,
                active_waveform_channel: channel_filter,
                clipping_overlay: final_adjustments.global.show_clipping != 0,
                sender: tx,
            })
    } else {
        None
    };

    let noise_reduction_failed = std::sync::atomic::AtomicBool::new(false);
    let final_processed_image_result =
        crate::image_processing::process_and_get_dynamic_image_with_analytics(
            &context,
            &state,
            &processing_source,
            editor_render.request(
                pixel_roi,
                None,
                NoiseReductionFailure::Report(&noise_reduction_failed),
            ),
            "apply_adjustments",
            use_wgpu_renderer.then_some(layer),
            analytics_config,
        );
    if noise_reduction_failed.into_inner() {
        let _ = app_handle.emit(
            "noise-reduction-failed",
            serde_json::json!({ "path": loaded_image.path }),
        );
    }

    if let Ok(final_processed_image) = final_processed_image_result {
        if use_wgpu_renderer {
            let _ = context.device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_millis(500)),
            });
            if layer == DisplayLayer::Original {
                return Ok(b"WGPU_RENDER".to_vec());
            }
            // The display line above times only the submission; this includes the GPU's work.
            log::info!(
                "[process_preview_job] {} {}x{} shown, total {:.2?}",
                if is_interactive {
                    "interactive"
                } else {
                    "full"
                },
                preview_width,
                preview_height,
                fn_start.elapsed()
            );
            let _ = app_handle.emit(
                "wgpu-frame-ready",
                serde_json::json!({ "path": loaded_image.path }),
            );
            return Ok(b"WGPU_RENDER".to_vec());
        }

        let final_processed_image = Arc::new(final_processed_image);
        let final_rgba_image = match &*final_processed_image {
            DynamicImage::ImageRgba8(img) => img,
            _ => return Err("Expected Rgba8 image from GPU for encoding".to_string()),
        };

        let raw_bytes: &[u8] = final_rgba_image.as_raw();
        let rgba8_pixels: &[RGBA8] = raw_bytes.as_rgba();

        let img_ref = ImgRef::new(
            rgba8_pixels,
            final_rgba_image.width() as usize,
            final_rgba_image.height() as usize,
        );

        let step_start = std::time::Instant::now();

        let encode_result = preview_jpeg::encode_rgba(img_ref, jpeg_quality, true);

        match encode_result {
            Ok(jpeg_bytes) => {
                if is_interactive {
                    let (roi_w, roi_h) = final_rgba_image.dimensions();
                    let (rx, ry) = if let Some(r) = pixel_roi {
                        (r.x, r.y)
                    } else {
                        (0, 0)
                    };

                    let mut response = Vec::with_capacity(24 + jpeg_bytes.len());
                    response.extend_from_slice(&rx.to_le_bytes());
                    response.extend_from_slice(&ry.to_le_bytes());
                    response.extend_from_slice(&roi_w.to_le_bytes());
                    response.extend_from_slice(&roi_h.to_le_bytes());
                    response.extend_from_slice(&preview_width.to_le_bytes());
                    response.extend_from_slice(&preview_height.to_le_bytes());
                    response.extend_from_slice(&jpeg_bytes);

                    log::info!(
                        "[process_preview_job] interactive ROI {}x{} encode in {:.2?}, total {:.2?}",
                        roi_w,
                        roi_h,
                        step_start.elapsed(),
                        fn_start.elapsed()
                    );
                    Ok(response)
                } else {
                    let (width, height) = final_rgba_image.dimensions();
                    log::info!(
                        "[process_preview_job] full {}x{} q={} encode in {:.2?}, total {:.2?}",
                        width,
                        height,
                        jpeg_quality,
                        step_start.elapsed(),
                        fn_start.elapsed()
                    );
                    Ok(jpeg_bytes)
                }
            }
            Err(e) => Err(format!("Failed to encode preview: {}", e)),
        }
    } else {
        log::error!(
            "[process_preview_job] processing failed after {:.2?}",
            fn_start.elapsed()
        );
        Err("Processing failed".to_string())
    }
}

fn start_analytics_worker(app_handle: tauri::AppHandle) {
    let state = app_handle.state::<AppState>();
    let worker_handle = app_handle.clone();
    *state.analytics_worker_tx.lock().unwrap() = Some(blocking_command::spawn_latest_job_worker(
        move |job: AnalyticsJob| {
            let app_handle = &worker_handle;
            let histogram_data =
                image_processing::calculate_histogram_from_image(&job.image, job.clipping_overlay)
                    .ok();

            let waveform_data = if job.compute_waveform {
                image_processing::calculate_waveform_from_image(
                    &job.image,
                    job.active_waveform_channel.as_deref(),
                )
                .ok()
            } else {
                None
            };

            if histogram_data.is_some() || waveform_data.is_some() {
                let _ = app_handle.emit(
                    "analytics-update",
                    serde_json::json!({
                        "path": job.path,
                        "histogram": histogram_data,
                        "waveform": waveform_data,
                    }),
                );
            }
        },
    ));
}

/// The edit and the Before photo each have a worker, so a stream of edited frames never
/// replaces a Before render still waiting.
fn start_preview_workers(app_handle: tauri::AppHandle) {
    let state = app_handle.state::<AppState>();
    *state.preview_worker_tx.lock().unwrap() = Some(spawn_preview_worker(
        app_handle.clone(),
        DisplayLayer::Edited,
    ));
    *state.original_preview_worker_tx.lock().unwrap() = Some(spawn_preview_worker(
        app_handle.clone(),
        DisplayLayer::Original,
    ));
}

fn spawn_preview_worker(app_handle: tauri::AppHandle, layer: DisplayLayer) -> Sender<PreviewJob> {
    blocking_command::spawn_latest_job_worker(move |job: PreviewJob| {
        let state = app_handle.state::<AppState>();
        let responder = job.responder;
        let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
            process_preview_job(
                &app_handle,
                state,
                job.adjustments,
                layer,
                job.is_interactive,
                job.interactive_scale,
                job.target_resolution,
                job.roi,
                job.compute_analytics,
                job.compute_waveform,
                job.active_waveform_channel.as_deref(),
            )
        }))
        .unwrap_or_else(|_| Err("Preview rendering panicked".to_string()));
        match result {
            Ok(bytes) => {
                let _ = responder.send(bytes);
            }
            Err(e) => {
                log::error!("Preview worker error: {}", e);
            }
        }
    })
}

fn start_uncropped_preview_worker(app_handle: tauri::AppHandle) {
    let state = app_handle.state::<AppState>();
    let worker_handle = app_handle.clone();
    *state.uncropped_preview_worker_tx.lock().unwrap() = Some(
        blocking_command::spawn_latest_job_worker(move |job: UncroppedPreviewJob| {
            // A panic must not end the worker, or Crop would get no further previews.
            let render = || render_uncropped_preview(&worker_handle, job);
            if panic::catch_unwind(panic::AssertUnwindSafe(render)).is_err() {
                log::error!("Uncropped preview rendering panicked");
            }
        }),
    );
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviewAnalyticsOptions {
    compute_analytics: bool,
    compute_waveform: bool,
    active_waveform_channel: Option<String>,
}

/// Sends the job `make_job` builds around its responder to `worker`, and waits for the frame.
async fn run_preview_job(
    worker: &Mutex<Option<Sender<PreviewJob>>>,
    make_job: impl FnOnce(tokio::sync::oneshot::Sender<Vec<u8>>) -> PreviewJob,
) -> Result<Response, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    worker
        .lock()
        .unwrap()
        .as_ref()
        .ok_or("Preview worker not running")?
        .send(make_job(tx))
        .map_err(|e| format!("Failed to send to preview worker: {}", e))?;

    match rx.await {
        Ok(bytes) => Ok(Response::new(bytes)),
        Err(_) => Err("Superseded or worker failed".to_string()),
    }
}

#[tauri::command]
async fn apply_adjustments(
    js_adjustments: serde_json::Value,
    is_interactive: bool,
    interactive_scale: Option<f32>,
    target_resolution: Option<u32>,
    roi: Option<(f32, f32, f32, f32)>,
    analytics_options: PreviewAnalyticsOptions,
    state: tauri::State<'_, AppState>,
) -> Result<Response, String> {
    run_preview_job(&state.preview_worker_tx, |responder| PreviewJob {
        adjustments: js_adjustments,
        is_interactive,
        interactive_scale,
        target_resolution,
        roi,
        compute_analytics: analytics_options.compute_analytics,
        compute_waveform: analytics_options.compute_waveform,
        active_waveform_channel: analytics_options.active_waveform_channel,
        responder,
    })
    .await
}

/// The Before photo for Compare and Show Original, rendered like a full Develop preview: on the
/// display beside the edit with the WGPU renderer, otherwise returned as a JPEG.
#[tauri::command]
async fn render_original_preview(
    js_adjustments: serde_json::Value,
    target_resolution: Option<u32>,
    state: tauri::State<'_, AppState>,
) -> Result<Response, String> {
    run_preview_job(&state.original_preview_worker_tx, |responder| PreviewJob {
        adjustments: js_adjustments,
        is_interactive: false,
        interactive_scale: None,
        target_resolution,
        roi: None,
        compute_analytics: false,
        compute_waveform: false,
        active_waveform_channel: None,
        responder,
    })
    .await
}

#[tauri::command]
fn generate_uncropped_preview(
    js_adjustments: serde_json::Value,
    state: tauri::State<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let context = get_or_init_gpu_context(&state, &app_handle)?;
    let mut adjustments = js_adjustments;
    hydrate_adjustments(&state, &mut adjustments);

    let loaded_image = state
        .original_image
        .lock()
        .unwrap()
        .clone()
        .ok_or("No original image loaded")?;

    // Crop sends one per change; the worker renders only the newest (they used to pile up).
    let tx_guard = state.uncropped_preview_worker_tx.lock().unwrap();
    let worker_tx = tx_guard
        .as_ref()
        .ok_or("Uncropped preview worker not running")?;
    worker_tx
        .send(UncroppedPreviewJob {
            adjustments,
            loaded_image,
            context,
        })
        .map_err(|e| format!("Failed to send to uncropped preview worker: {}", e))
}

fn render_uncropped_preview(app_handle: &tauri::AppHandle, job: UncroppedPreviewJob) {
    let UncroppedPreviewJob {
        adjustments: adjustments_clone,
        loaded_image,
        context,
    } = job;
    let state = app_handle.state::<AppState>();
    let _interactive = state.interactive_work.begin();
    let path = loaded_image.path.clone();
    let is_raw = loaded_image.is_raw;
    let unique_hash = calculate_full_job_hash(&path, &adjustments_clone);
    let patched_image = prepare_base_image(
        &loaded_image.image,
        &loaded_image.path,
        &adjustments_clone,
        BaseSize::Original,
    )
    .unwrap_or_else(|e| {
        eprintln!("Failed to prepare base image for uncropped preview: {}", e);
        Cow::Borrowed(loaded_image.image.as_ref())
    });

    let settings = app_settings::settings_snapshot(app_handle).unwrap_or_default();
    let preview_dim = settings.editor_preview_resolution.unwrap_or(1920);

    // Uncropped and unrotated: only orientation and flips, at preview size.
    let source = RenderSource::new(
        &patched_image,
        unique_hash,
        Frame {
            rotation: 0.0,
            crop: None,
            ..Frame::from_adjustments(&adjustments_clone)
        },
    )
    .with_warp(crate::render_source::warp_of(&adjustments_clone))
    .with_effects(Effects::prepare(
        &adjustments_clone,
        patched_image.dimensions(),
    ))
    .fitted((preview_dim, preview_dim));
    let (preview_width, preview_height) = source.size();
    let oriented_width = source.framed_size().0;
    let scale_for_gpu = if oriented_width > 0 {
        preview_width as f32 / oriented_width as f32
    } else {
        1.0
    };

    let mask_definitions: Vec<MaskDefinition> = adjustments_clone
        .get("masks")
        .and_then(|m| serde::Deserialize::deserialize(m).ok())
        .unwrap_or_default();

    let mask_bitmaps: Vec<ImageBuffer<Luma<u8>, Vec<u8>>> = mask_definitions
        .iter()
        .filter_map(|def| {
            get_cached_or_generate_mask(
                &state,
                def,
                preview_width,
                preview_height,
                scale_for_gpu,
                (0.0, 0.0),
                &adjustments_clone,
                &MaskPhotoSource::editor(),
            )
        })
        .collect();

    let tm_override = resolve_tonemapper_override_from_handle(app_handle, is_raw);
    let uncropped_adjustments =
        get_adjustments_for_file(&adjustments_clone, is_raw, tm_override, &path);
    let lut = lut_processing::lut_for_adjustments(&state, &adjustments_clone);

    if let Ok(processed_image) = process_and_get_dynamic_image(
        &context,
        &state,
        &source,
        RenderRequest {
            adjustments: uncropped_adjustments,
            mask_bitmaps: &mask_bitmaps,
            lut,
            profile: custom_profile::table_for_adjustments(&adjustments_clone),
            roi: None,
            probe: None,
            on_noise_reduction_failure: NoiseReductionFailure::Skip,
            motion_blur: crate::motion_blur::MotionBlurs::new(
                &adjustments_clone,
                (preview_width, preview_height),
                (0.0, 0.0),
                crate::motion_blur::render_extent(&loaded_image.image, scale_for_gpu),
            ),
        },
        "generate_uncropped_preview",
    ) {
        let (width, height) = processed_image.dimensions();
        let rgb_pixels = processed_image.to_rgb8().into_vec();
        match Encoder::new(Preset::BaselineFastest)
            .quality(80)
            .encode_rgb(&rgb_pixels, width, height)
        {
            Ok(bytes) => {
                let base64_str = general_purpose::STANDARD.encode(&bytes);
                let data_url = format!("data:image/jpeg;base64,{}", base64_str);
                let _ = app_handle.emit("preview-update-uncropped", data_url);
            }
            Err(e) => {
                log::error!("Failed to encode uncropped preview with mozjpeg-rs: {}", e);
            }
        }
    }
}

#[tauri::command]
async fn preview_geometry_transform(
    params: GeometryParams,
    js_adjustments: serde_json::Value,
    show_lines: bool,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    let (loaded_image_path, is_raw) = {
        let guard = state.original_image.lock().unwrap();
        let loaded = guard.as_ref().ok_or("No image loaded")?;
        (loaded.path.clone(), loaded.is_raw)
    };

    let visual_hash = calculate_visual_hash(&loaded_image_path, &js_adjustments);

    let base_image_to_warp = {
        let maybe_cached_image = state
            .geometry_cache
            .lock()
            .unwrap()
            .get(&visual_hash)
            .cloned();

        if let Some(cached_image) = maybe_cached_image {
            cached_image
        } else {
            let context = get_or_init_gpu_context(&state, &app_handle)?;

            let original_image = {
                let guard = state.original_image.lock().unwrap();
                let loaded = guard.as_ref().ok_or("No image loaded")?;
                loaded.image.clone()
            };

            let settings = load_settings(app_handle.clone()).unwrap_or_default();
            let interactive_divisor = 1.5;
            let final_preview_dim = settings.editor_preview_resolution.unwrap_or(1920);
            let target_dim = (final_preview_dim as f32 / interactive_divisor) as u32;

            let preview_base = tokio::task::spawn_blocking(move || -> DynamicImage {
                downscale_f32_image(&original_image, target_dim, target_dim)
            })
            .await
            .map_err(|e| e.to_string())?;

            let mut temp_adjustments = js_adjustments.clone();
            hydrate_adjustments(&state, &mut temp_adjustments);

            if let Some(obj) = temp_adjustments.as_object_mut() {
                obj.insert("crop".to_string(), serde_json::Value::Null);
                obj.insert("rotation".to_string(), serde_json::json!(0.0));
                obj.insert("orientationSteps".to_string(), serde_json::json!(0));
                obj.insert("flipHorizontal".to_string(), serde_json::json!(false));
                obj.insert("flipVertical".to_string(), serde_json::json!(false));
                obj.insert("lensBlurEnabled".to_string(), serde_json::json!(false));
                for key in GEOMETRY_KEYS {
                    match *key {
                        "transformScale"
                        | "lensDistortionAmount"
                        | "lensVignetteAmount"
                        | "lensTcaAmount" => {
                            obj.insert(key.to_string(), serde_json::json!(100.0));
                        }
                        "lensDistortionParams"
                        | "resolvedLensProfile"
                        | "lensMaker"
                        | "lensModel"
                        | "lensCorrectionMode" => {
                            obj.insert(key.to_string(), serde_json::Value::Null);
                        }
                        "lensDistortionEnabled" | "lensTcaEnabled" | "lensVignetteEnabled" => {
                            obj.insert(key.to_string(), serde_json::json!(true));
                        }
                        "transformConstrainCrop" => {
                            obj.insert(key.to_string(), serde_json::json!(false));
                        }
                        _ => {
                            obj.insert(key.to_string(), serde_json::json!(0.0));
                        }
                    }
                }
            }

            let tm_override = resolve_tonemapper_override_from_handle(&app_handle, is_raw);
            let all_adjustments = get_adjustments_for_file(
                &temp_adjustments,
                is_raw,
                tm_override,
                &loaded_image_path,
            );
            let lut = lut_processing::lut_for_adjustments(&state, &temp_adjustments);
            let mask_bitmaps = Vec::new();

            let processed_base = process_and_get_dynamic_image(
                &context,
                &state,
                &RenderSource::plain(&preview_base, visual_hash),
                RenderRequest {
                    adjustments: all_adjustments,
                    mask_bitmaps: &mask_bitmaps,
                    lut,
                    profile: custom_profile::table_for_adjustments(&temp_adjustments),
                    roi: None,
                    probe: None,
                    on_noise_reduction_failure: NoiseReductionFailure::Skip,
                    motion_blur: Default::default(),
                },
                "preview_geometry_transform_base_gen",
            )?;

            let mut cache = state.geometry_cache.lock().unwrap();
            if cache.len() > 5 {
                cache.clear();
            }
            cache.insert(visual_hash, processed_base.clone());

            processed_base
        }
    };

    let final_image = tokio::task::spawn_blocking(move || -> DynamicImage {
        let mut adjusted_params = params;
        // The dialog sends version 1's stored profile terms; a version 2 edit gets its photo's
        // profile here instead.
        let lens_edit = lens_correction::with_lens_profile(&loaded_image_path, &js_adjustments);
        let edit_geometry = crate::image_processing::get_geometry_params_from_json(&lens_edit);
        adjusted_params.lens_version = edit_geometry.lens_version;
        adjusted_params.lens = edit_geometry.lens;

        if is_raw {
            // approximate linear vignetting correction on gamma-baked & tonemapped geometry preview
            adjusted_params.lens_vignette_amount *= 0.4;
        } else {
            adjusted_params.lens_vignette_amount *= 0.8;
        }

        let warped_image = warp_image_geometry(&base_image_to_warp, adjusted_params);
        let orientation_steps = js_adjustments["orientationSteps"].as_u64().unwrap_or(0) as u8;
        let flip_horizontal = js_adjustments["flipHorizontal"].as_bool().unwrap_or(false);
        let flip_vertical = js_adjustments["flipVertical"].as_bool().unwrap_or(false);

        let coarse_rotated_image =
            apply_coarse_rotation(Cow::Owned(warped_image), orientation_steps);
        let flipped_image =
            apply_flip(coarse_rotated_image, flip_horizontal, flip_vertical).into_owned();

        if show_lines {
            let gray_image = flipped_image.to_luma8();
            let mut visualization = flipped_image.to_rgba8();
            let edges = canny(&gray_image, 50.0, 100.0);

            let min_dim = gray_image.width().min(gray_image.height());

            let options = LineDetectionOptions {
                vote_threshold: (min_dim as f32 * 0.24) as u32,
                suppression_radius: 15,
            };

            let lines = detect_lines(&edges, options);

            for line in lines {
                let angle_deg = line.angle_in_degrees as f32;
                let angle_norm = angle_deg % 180.0;
                let alignment_threshold = 0.5;
                let is_vertical =
                    angle_norm < alignment_threshold || angle_norm > (180.0 - alignment_threshold);
                let is_horizontal = (angle_norm - 90.0).abs() < alignment_threshold;

                let color = if is_vertical || is_horizontal {
                    Rgba([0, 255, 0, 255])
                } else {
                    Rgba([255, 0, 0, 255])
                };

                let r = line.r;
                let theta_rad = angle_deg.to_radians();
                let a = theta_rad.cos();
                let b = theta_rad.sin();
                let x0 = a * r;
                let y0 = b * r;

                let dist = (visualization.width().max(visualization.height()) * 2) as f32;

                let x1 = x0 + dist * (-b);
                let y1 = y0 + dist * (a);
                let x2 = x0 - dist * (-b);
                let y2 = y0 - dist * (a);

                draw_line_segment_mut(&mut visualization, (x1, y1), (x2, y2), color);
                draw_line_segment_mut(
                    &mut visualization,
                    (x1 + a, y1 + b),
                    (x2 + a, y2 + b),
                    color,
                );
            }

            DynamicImage::ImageRgba8(visualization)
        } else {
            flipped_image
        }
    })
    .await
    .map_err(|e| e.to_string())?;

    let (width, height) = final_image.dimensions();
    let rgb_pixels = final_image.to_rgb8().into_vec();

    let bytes = Encoder::new(Preset::BaselineFastest)
        .quality(75)
        .encode_rgb(&rgb_pixels, width, height)
        .map_err(|e| format!("Failed to encode with mozjpeg-rs: {}", e))?;

    let base64_str = general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:image/jpeg;base64,{}", base64_str))
}

pub fn get_original_image(
    state: &tauri::State<AppState>,
) -> Result<(std::sync::Arc<image::DynamicImage>, bool), String> {
    let original_image_lock = state.original_image.lock().unwrap();
    let loaded_image = original_image_lock
        .as_ref()
        .ok_or("No original image loaded")?;
    Ok((
        std::sync::Arc::clone(&loaded_image.image),
        loaded_image.is_raw,
    ))
}

#[tauri::command]
async fn generate_preset_preview(
    js_adjustments: serde_json::Value,
    app_handle: tauri::AppHandle,
) -> Result<Response, String> {
    blocking_command::run_blocking(move || {
        generate_preset_preview_blocking(js_adjustments, &app_handle)
    })
    .await
}

fn generate_preset_preview_blocking(
    mut js_adjustments: serde_json::Value,
    app_handle: &tauri::AppHandle,
) -> Result<Response, String> {
    let state = app_handle.state::<AppState>();
    let context = get_or_init_gpu_context(&state, app_handle)?;

    let loaded_image = state
        .original_image
        .lock()
        .unwrap()
        .clone()
        .ok_or("No original image loaded for preset preview")?;
    let is_raw = loaded_image.is_raw;
    lens_correction::insert_lens_profile(&loaded_image.path, &mut js_adjustments);

    const PRESET_PREVIEW_DIM: u32 = 400;

    let preview = prepare_preview_source(
        &state,
        &context,
        &loaded_image,
        &js_adjustments,
        PRESET_PREVIEW_DIM,
    )?;
    let source = preview.render_source();
    let (scale_for_gpu, unscaled_crop_offset) = (preview.scale, preview.unscaled_crop_offset);

    let (img_w, img_h) = source.size();

    let mask_definitions: Vec<MaskDefinition> = js_adjustments
        .get("masks")
        .and_then(|m| serde::Deserialize::deserialize(m).ok())
        .unwrap_or_default();

    let scaled_crop_offset = (
        unscaled_crop_offset.0 * scale_for_gpu,
        unscaled_crop_offset.1 * scale_for_gpu,
    );

    let mask_bitmaps: Vec<ImageBuffer<Luma<u8>, Vec<u8>>> = mask_definitions
        .iter()
        .filter_map(|def| {
            get_cached_or_generate_mask(
                &state,
                def,
                img_w,
                img_h,
                scale_for_gpu,
                scaled_crop_offset,
                &js_adjustments,
                &MaskPhotoSource::editor(),
            )
        })
        .collect();

    let tm_override = resolve_tonemapper_override_from_handle(app_handle, is_raw);
    let all_adjustments =
        get_adjustments_for_file(&js_adjustments, is_raw, tm_override, &loaded_image.path);
    let lut = lut_processing::lut_for_adjustments(&state, &js_adjustments);

    let processed_image = process_and_get_dynamic_image(
        &context,
        &state,
        &source,
        RenderRequest {
            adjustments: all_adjustments,
            mask_bitmaps: &mask_bitmaps,
            lut,
            profile: custom_profile::table_for_adjustments(&js_adjustments),
            roi: None,
            probe: None,
            on_noise_reduction_failure: NoiseReductionFailure::Skip,
            motion_blur: crate::motion_blur::MotionBlurs::new(
                &js_adjustments,
                (img_w, img_h),
                scaled_crop_offset,
                crate::motion_blur::render_extent(&loaded_image.image, scale_for_gpu),
            ),
        },
        "generate_preset_preview",
    )?;

    let mut buf = Cursor::new(Vec::new());
    processed_image
        .to_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut buf, 80))
        .map_err(|e| e.to_string())?;

    Ok(Response::new(buf.into_inner()))
}

#[tauri::command]
async fn fetch_community_presets() -> Result<Vec<CommunityPreset>, String> {
    let client = reqwest::Client::new();
    let url = "https://raw.githubusercontent.com/CyberTimon/RapidRAW-Presets/main/manifest.json";

    let response = client
        .get(url)
        .header("User-Agent", "ThisIsRAW")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch manifest from GitHub: {}", e))?;

    if !response.status().is_success() {
        return Err(format!("GitHub returned an error: {}", response.status()));
    }

    let presets: Vec<CommunityPreset> = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse manifest.json: {}", e))?;

    Ok(presets)
}

#[tauri::command]
async fn generate_all_community_previews(
    image_paths: Vec<String>,
    presets: Vec<CommunityPreset>,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<HashMap<String, Vec<u8>>, String> {
    let context = get_or_init_gpu_context(&state, &app_handle)?;
    let mut results: HashMap<String, Vec<u8>> = HashMap::new();

    const TILE_DIM: u32 = 360;
    const PROCESSING_DIM: u32 = TILE_DIM * 2;

    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    let mut base_thumbnails: Vec<(DynamicImage, bool, f32, String)> = Vec::new();
    for image_path in image_paths.iter() {
        let (source_path, _) = parse_virtual_path(image_path);
        let source_path_str = source_path.to_string_lossy().to_string();
        let image_bytes = fs::read(&source_path).map_err(|e| e.to_string())?;
        let original_image = crate::image_loader::load_base_image_from_bytes(
            &image_bytes,
            &source_path_str,
            true,
            &settings,
            None,
        )
        .map_err(|e| e.to_string())?;

        let is_raw = is_raw_file(&source_path_str);
        let (orig_w, orig_h) = original_image.dimensions();
        let (base_image, base_scale) = if orig_w > PROCESSING_DIM || orig_h > PROCESSING_DIM {
            let downscaled = downscale_f32_image(&original_image, PROCESSING_DIM, PROCESSING_DIM);
            let scale = downscaled.width() as f32 / orig_w as f32;
            (downscaled, scale)
        } else {
            (original_image, 1.0)
        };

        base_thumbnails.push((base_image, is_raw, base_scale, source_path_str));
    }

    for preset in presets.iter() {
        let mut processed_tiles: Vec<RgbImage> = Vec::new();
        let js_adjustments = &preset.adjustments;

        let mut preset_hasher = DefaultHasher::new();
        preset.name.hash(&mut preset_hasher);
        let preset_hash = preset_hasher.finish();

        for (i, (base_image, is_raw, base_scale, source_path)) in base_thumbnails.iter().enumerate()
        {
            let with_profile = lens_correction::with_lens_profile(source_path, js_adjustments);
            let scaled_adjustments =
                crate::image_processing::with_crop_scaled(&with_profile, *base_scale);

            let source = RenderSource::edited(
                base_image,
                preset_hash.wrapping_add(i as u64),
                &scaled_adjustments,
            );
            let actual_scaled_crop_offset = source.crop_offset();
            let (img_w, img_h) = source.size();

            let mask_definitions: Vec<MaskDefinition> = scaled_adjustments
                .get("masks")
                .and_then(|m| serde::Deserialize::deserialize(m).ok())
                .unwrap_or_default();

            let mask_bitmaps: Vec<ImageBuffer<Luma<u8>, Vec<u8>>> = mask_definitions
                .iter()
                .filter_map(|def| {
                    generate_mask_bitmap(
                        def,
                        img_w,
                        img_h,
                        *base_scale,
                        actual_scaled_crop_offset,
                        None,
                    )
                })
                .collect();

            let tm_override = resolve_tonemapper_override_from_handle(&app_handle, *is_raw);
            let all_adjustments = get_adjustments_for_file(
                &scaled_adjustments,
                *is_raw,
                tm_override,
                &image_paths[i],
            );
            let lut = lut_processing::lut_for_adjustments(&state, js_adjustments);

            let processed_image_dynamic = crate::image_processing::process_and_get_dynamic_image(
                &context,
                &state,
                &source,
                RenderRequest {
                    adjustments: all_adjustments,
                    mask_bitmaps: &mask_bitmaps,
                    lut,
                    profile: custom_profile::table_for_adjustments(js_adjustments),
                    roi: None,
                    probe: None,
                    on_noise_reduction_failure: NoiseReductionFailure::Skip,
                    motion_blur: crate::motion_blur::MotionBlurs::new(
                        &scaled_adjustments,
                        (img_w, img_h),
                        actual_scaled_crop_offset,
                        crate::motion_blur::render_extent(base_image, 1.0),
                    ),
                },
                "generate_all_community_previews",
            )?;

            let processed_image = processed_image_dynamic.to_rgb8();

            let (proc_w, proc_h) = processed_image.dimensions();
            let size = proc_w.min(proc_h);
            let cropped_processed_image = image::imageops::crop_imm(
                &processed_image,
                (proc_w - size) / 2,
                (proc_h - size) / 2,
                size,
                size,
            )
            .to_image();

            let final_tile = image::imageops::resize(
                &cropped_processed_image,
                TILE_DIM,
                TILE_DIM,
                image::imageops::FilterType::Lanczos3,
            );
            processed_tiles.push(final_tile);
        }

        let final_image_buffer = match processed_tiles.len() {
            1 => processed_tiles.remove(0),
            2 => {
                let mut canvas = RgbImage::new(TILE_DIM * 2, TILE_DIM);
                image::imageops::overlay(&mut canvas, &processed_tiles[0], 0, 0);
                image::imageops::overlay(&mut canvas, &processed_tiles[1], TILE_DIM as i64, 0);
                canvas
            }
            4 => {
                let mut canvas = RgbImage::new(TILE_DIM * 2, TILE_DIM * 2);
                image::imageops::overlay(&mut canvas, &processed_tiles[0], 0, 0);
                image::imageops::overlay(&mut canvas, &processed_tiles[1], TILE_DIM as i64, 0);
                image::imageops::overlay(&mut canvas, &processed_tiles[2], 0, TILE_DIM as i64);
                image::imageops::overlay(
                    &mut canvas,
                    &processed_tiles[3],
                    TILE_DIM as i64,
                    TILE_DIM as i64,
                );
                canvas
            }
            _ => continue,
        };

        let mut buf = Cursor::new(Vec::new());
        if final_image_buffer
            .write_with_encoder(JpegEncoder::new_with_quality(&mut buf, 75))
            .is_ok()
        {
            results.insert(preset.name.clone(), buf.into_inner());
        }
    }

    Ok(results)
}

#[tauri::command]
async fn save_temp_file(bytes: Vec<u8>) -> Result<String, String> {
    let mut temp_file = NamedTempFile::new().map_err(|e| e.to_string())?;
    temp_file.write_all(&bytes).map_err(|e| e.to_string())?;
    let (_file, path) = temp_file.keep().map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
async fn save_collage(base64_data: String, first_path_str: String) -> Result<String, String> {
    let data_url_prefix = "data:image/png;base64,";
    if !base64_data.starts_with(data_url_prefix) {
        return Err("Invalid base64 data format".to_string());
    }
    let encoded_data = &base64_data[data_url_prefix.len()..];

    let decoded_bytes = general_purpose::STANDARD
        .decode(encoded_data)
        .map_err(|e| format!("Failed to decode base64: {}", e))?;

    let (first_path, _) = parse_virtual_path(&first_path_str);
    let parent_dir = first_path
        .parent()
        .ok_or_else(|| "Could not determine parent directory of the first image.".to_string())?;
    let stem = first_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("collage");

    let output_path =
        crate::file_management::unique_output_path(parent_dir, &format!("{}_Collage", stem), "png");

    fs::write(&output_path, &decoded_bytes)
        .map_err(|e| format!("Failed to save collage image: {}", e))?;

    Ok(output_path.to_string_lossy().to_string())
}

#[tauri::command]
async fn generate_preview_for_path(
    path: String,
    mut js_adjustments: Value,
    app_handle: tauri::AppHandle,
) -> Result<Response, String> {
    tokio::task::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        let context = get_or_init_gpu_context(&state, &app_handle)?;
        let (source_path, _) = parse_virtual_path(&path);
        let source_path_str = source_path.to_string_lossy().to_string();
        lens_correction::insert_lens_profile(&source_path_str, &mut js_adjustments);
        let is_raw = is_raw_file(&source_path_str);
        let settings = load_settings(app_handle.clone()).unwrap_or_default();

        let base_image = match read_file_mapped(&source_path) {
            Ok(mmap) => load_and_composite(
                &mmap,
                &source_path_str,
                &js_adjustments,
                false,
                &settings,
                None,
            )
            .map_err(|e| e.to_string())?,
            Err(e) => {
                log::warn!(
                    "Failed to memory-map file '{}': {}. Falling back to standard read.",
                    source_path_str,
                    e
                );
                let bytes = fs::read(&source_path).map_err(|io_err| io_err.to_string())?;
                load_and_composite(
                    &bytes,
                    &source_path_str,
                    &js_adjustments,
                    false,
                    &settings,
                    None,
                )
                .map_err(|e| e.to_string())?
            }
        };

        let source = RenderSource::edited(
            &base_image,
            calculate_full_job_hash(&source_path_str, &js_adjustments),
            &js_adjustments,
        );
        let unscaled_crop_offset = source.crop_offset();
        let (img_w, img_h) = source.size();
        let mask_definitions: Vec<MaskDefinition> = js_adjustments
            .get("masks")
            .and_then(|m| serde::Deserialize::deserialize(m).ok())
            .unwrap_or_default();

        let warped_image = MaskPhotoSource::decoded(&source_path_str, &base_image, 1.0, is_raw)
            .for_masks(&state, &js_adjustments, &mask_definitions);
        let mask_bitmaps: Vec<ImageBuffer<Luma<u8>, Vec<u8>>> = mask_definitions
            .iter()
            .filter_map(|def| {
                generate_mask_bitmap(
                    def,
                    img_w,
                    img_h,
                    1.0,
                    unscaled_crop_offset,
                    warped_image.as_ref(),
                )
            })
            .collect();

        let tm_override = resolve_tonemapper_override(&settings, is_raw);
        let all_adjustments = get_adjustments_for_file(&js_adjustments, is_raw, tm_override, &path);
        let lut = lut_processing::lut_for_adjustments(&state, &js_adjustments);

        let final_image = process_and_get_dynamic_image(
            &context,
            &state,
            &source,
            RenderRequest {
                adjustments: all_adjustments,
                mask_bitmaps: &mask_bitmaps,
                lut,
                profile: custom_profile::table_for_adjustments(&js_adjustments),
                roi: None,
                probe: None,
                on_noise_reduction_failure: NoiseReductionFailure::Skip,
                motion_blur: crate::motion_blur::MotionBlurs::new(
                    &js_adjustments,
                    (img_w, img_h),
                    unscaled_crop_offset,
                    crate::motion_blur::render_extent(&base_image, 1.0),
                ),
            },
            "generate_preview_for_path",
        )?;

        let rgba = final_image.into_rgba8();
        let (width, height) = rgba.dimensions();
        let pixels = ImgRef::new(rgba.as_raw().as_rgba(), width as usize, height as usize);
        let bytes = preview_jpeg::encode_rgba(pixels, 92, false)
            .map_err(|e| format!("Failed to encode with mozjpeg-rs: {}", e))?;

        Ok(Response::new(bytes))
    })
    .await
    .map_err(|e| format!("Task execution failed: {}", e))?
}

fn setup_logging(app_handle: &tauri::AppHandle) {
    let log_dir = match app_handle.path().app_log_dir() {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("Failed to get app log directory: {}", e);
            return;
        }
    };

    if let Err(e) = fs::create_dir_all(&log_dir) {
        eprintln!("Failed to create log directory at {:?}: {}", log_dir, e);
    }

    let log_file_path = log_dir.join("app.log");

    let log_file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&log_file_path)
        .ok();

    let var = std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string());
    let level: log::LevelFilter = var.parse().unwrap_or(log::LevelFilter::Info);

    let mut dispatch = fern::Dispatch::new()
        .format(|out, message, record| {
            out.finish(format_args!(
                "{} [{}] {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.level(),
                message
            ))
        })
        // rawler warnings must reach the filter even below the chosen level: they
        // tell `read_from_prefix` that a prefix cut off metadata.
        .level(level.max(log::LevelFilter::Warn))
        .filter(move |metadata| {
            !raw_processing::swallow_prefix_log(metadata) && metadata.level() <= level
        })
        .chain(std::io::stderr());

    if let Some(file) = log_file {
        dispatch = dispatch.chain(file);
    } else {
        eprintln!(
            "Failed to open log file at {:?}. Logging to console only.",
            log_file_path
        );
    }

    if let Err(e) = dispatch.apply() {
        eprintln!("Failed to apply logger configuration: {}", e);
    }

    panic::set_hook(Box::new(|info| {
        if raw_processing::is_reading_prefix() {
            return;
        }
        let message = if let Some(s) = info.payload().downcast_ref::<&'static str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            format!("{:?}", info.payload())
        };
        let location = info.location().map_or_else(
            || "at an unknown location".to_string(),
            |loc| format!("at {}:{}:{}", loc.file(), loc.line(), loc.column()),
        );
        log::error!("PANIC! {} - {}", location, message.trim());
    }));

    log::info!(
        "Logger initialized successfully. Log file at: {:?}",
        log_file_path
    );
}

#[tauri::command]
fn get_log_file_path(app_handle: tauri::AppHandle) -> Result<String, String> {
    let log_dir = app_handle.path().app_log_dir().map_err(|e| e.to_string())?;
    let log_file_path = log_dir.join("app.log");
    Ok(log_file_path.to_string_lossy().to_string())
}

#[tauri::command]
fn frontend_log(level: String, message: String) -> Result<(), String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let log_line = |line: &str| match level.to_lowercase().as_str() {
        "error" => log::error!("[frontend] {}", line),
        "warn" => log::warn!("[frontend] {}", line),
        "debug" => log::debug!("[frontend] {}", line),
        "trace" => log::trace!("[frontend] {}", line),
        _ => log::info!("[frontend] {}", line),
    };

    for line in trimmed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        log_line(line);
    }

    Ok(())
}

#[derive(Clone, Copy, Debug)]
struct MonitorBounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

fn saved_window_state_is_usable(state: &WindowState, monitors: &[MonitorBounds]) -> bool {
    if state.width < 800 || state.height < 600 {
        return false;
    }

    if monitors.is_empty() {
        return true;
    }

    let window_left = state.x as i64;
    let window_top = state.y as i64;
    let window_right = window_left + state.width as i64;
    let window_bottom = window_top + state.height as i64;

    monitors.iter().any(|monitor| {
        let monitor_left = monitor.x as i64;
        let monitor_top = monitor.y as i64;
        let monitor_right = monitor_left + monitor.width as i64;
        let monitor_bottom = monitor_top + monitor.height as i64;

        let overlap_width = window_right.min(monitor_right) - window_left.max(monitor_left);
        let overlap_height = window_bottom.min(monitor_bottom) - window_top.max(monitor_top);

        overlap_width >= 100 && overlap_height >= 100
    })
}

/// The saved frame moved and, if needed, shrunk into the monitor area it overlaps most, so a
/// frame saved at full-screen size (or for a screen since rearranged) cannot open under the
/// macOS menu bar or Dock.
#[cfg(target_os = "macos")]
fn fit_window_state(state: WindowState, monitors: &[MonitorBounds]) -> WindowState {
    let overlap = |monitor: &&MonitorBounds| {
        let width = (state.x as i64 + state.width as i64)
            .min(monitor.x as i64 + monitor.width as i64)
            - (state.x as i64).max(monitor.x as i64);
        let height = (state.y as i64 + state.height as i64)
            .min(monitor.y as i64 + monitor.height as i64)
            - (state.y as i64).max(monitor.y as i64);
        width.max(0) * height.max(0)
    };
    let Some(monitor) = monitors.iter().max_by_key(overlap) else {
        return state;
    };
    let width = state.width.min(monitor.width);
    let height = state.height.min(monitor.height);
    WindowState {
        width,
        height,
        x: state
            .x
            .clamp(monitor.x, monitor.x + (monitor.width - width) as i32),
        y: state
            .y
            .clamp(monitor.y, monitor.y + (monitor.height - height) as i32),
        ..state
    }
}

/// The window frame saved at the last quit, if there is a readable one.
#[cfg(not(target_os = "android"))]
fn read_window_state(app_handle: &tauri::AppHandle) -> Option<WindowState> {
    let path = app_handle
        .path()
        .app_config_dir()
        .ok()?
        .join("window_state.json");
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The monitors a saved frame may be restored to. On macOS only their work area counts (below
/// the menu bar, beside the Dock), so a restored window always lies inside it.
#[cfg(not(target_os = "android"))]
fn available_monitor_bounds(window: &tauri::WebviewWindow) -> Vec<MonitorBounds> {
    window
        .available_monitors()
        .map(|monitors| {
            monitors
                .into_iter()
                .map(|monitor| {
                    #[cfg(target_os = "macos")]
                    let (position, size) = {
                        let area = monitor.work_area();
                        (area.position, area.size)
                    };
                    #[cfg(not(target_os = "macos"))]
                    let (position, size) = (*monitor.position(), *monitor.size());
                    MonitorBounds {
                        x: position.x,
                        y: position.y,
                        width: size.width,
                        height: size.height,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(target_os = "android")]
fn available_monitor_bounds(_window: &tauri::WebviewWindow) -> Vec<MonitorBounds> {
    Vec::new()
}

#[tauri::command]
fn frontend_ready(
    app_handle: tauri::AppHandle,
    window: tauri::Window,
    state: tauri::State<AppState>,
) -> Result<LaunchPayload, String> {
    let is_first_run = !state
        .window_setup_complete
        .swap(true, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_os = "android")]
    let _ = (is_first_run, &window, &app_handle);

    #[cfg(not(target_os = "android"))]
    {
        if is_first_run {
            keyword_index::rescan_shared_folders(&app_handle);
        }
        let saved_state = is_first_run
            .then(|| read_window_state(&app_handle))
            .flatten();
        #[cfg(any(windows, target_os = "linux"))]
        let should_maximize = saved_state.as_ref().is_some_and(|state| state.maximized);
        let should_fullscreen = saved_state.as_ref().is_some_and(|state| state.fullscreen);

        #[cfg(any(windows, target_os = "linux"))]
        if (should_maximize || should_fullscreen)
            && let Some(monitor) = window
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| window.primary_monitor().ok().flatten())
                .or_else(|| {
                    window
                        .available_monitors()
                        .ok()
                        .and_then(|m| m.into_iter().next())
                })
        {
            let monitor_size = monitor.size();
            let monitor_pos = monitor.position();
            let default_width = 1280i32;
            let default_height = 720i32;
            let center_x = monitor_pos.x + (monitor_size.width as i32 - default_width) / 2;
            let center_y = monitor_pos.y + (monitor_size.height as i32 - default_height) / 2;

            let _ = window.set_size(tauri::PhysicalSize::new(
                default_width as u32,
                default_height as u32,
            ));
            let _ = window.set_position(tauri::PhysicalPosition::new(center_x, center_y));
        }

        if let Err(e) = window.show() {
            log::error!("Failed to show window: {}", e);
        }
        if let Err(e) = window.set_focus() {
            log::error!("Failed to focus window: {}", e);
        }
        #[cfg(any(windows, target_os = "linux"))]
        if should_maximize {
            let _ = window.maximize();
        }
        // Quit in full screen, back in full screen; leaving it returns to the saved normal frame.
        if should_fullscreen {
            let _ = window.set_fullscreen(true);
        }
    }

    let open_with_file = state.initial_file_path.lock().unwrap().take();
    let edit_session = state.pending_edit_session.lock().unwrap().take();
    if let Some(path) = &open_with_file {
        log::info!("Frontend is ready, returning initial path: {}", path);
    }
    if let Some(session) = &edit_session {
        log::info!(
            "Frontend is ready, returning external edit session for: {}",
            session.source
        );
    }
    Ok(LaunchPayload {
        open_with_file,
        edit_session,
    })
}

/// ONNX Runtime parses its models' numbers with the C library's numeric
/// locale, so under a decimal-comma locale (e.g. `de_DE.UTF-8`) the AI masks
/// break. Keep the user's locale for everything else: `LC_ALL` would override
/// `LC_NUMERIC`, so its value moves to `LANG`.
#[cfg(target_os = "linux")]
fn force_c_numeric_locale() {
    // SAFETY: runs first in `run()`, before any other thread exists, so no
    // thread can read the environment while it changes.
    unsafe {
        if let Some(all) = std::env::var_os("LC_ALL").filter(|value| !value.is_empty()) {
            std::env::set_var("LANG", all);
            std::env::remove_var("LC_ALL");
        }
        std::env::set_var("LC_NUMERIC", "C");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    remember_start_environment();

    #[cfg(target_os = "linux")]
    force_c_numeric_locale();

    let _ = rayon::ThreadPoolBuilder::new()
        .stack_size(8 * 1024 * 1024)
        .build_global();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let launch_req = resolve_gui_launch_paths(
        parse_launch_args(&args),
        &std::env::current_dir().unwrap_or_default(),
    );
    let is_headless = matches!(launch_req, LaunchRequest::HeadlessExport(_));

    let mut builder = tauri::Builder::default();

    #[cfg(target_os = "linux")]
    {
        if !is_headless {
            builder = builder.plugin(wayland_nvidia_quirk::init());
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if !is_headless {
            builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
                log::info!(
                    "New instance launched with args: {:?}. Focusing main window.",
                    argv
                );
                if let Some(window) = app.get_webview_window("main") {
                    if let Err(e) = window.unminimize() {
                        log::error!("Failed to unminimize window: {}", e);
                    }
                    if let Err(e) = window.set_focus() {
                        log::error!("Failed to set focus on window: {}", e);
                    }
                }

                let forwarded_args = argv.get(1..).unwrap_or(&[]);
                emit_launch_request(
                    app,
                    resolve_gui_launch_paths(
                        parse_launch_args(forwarded_args),
                        std::path::Path::new(&cwd),
                    ),
                );
            }));
        }
    }

    builder
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(PinchZoomDisablePlugin)
        .on_window_event(|window, event| if let tauri::WindowEvent::Resized(size) = event
            && window.label() == MAIN_WINDOW_LABEL
        {
            let state = window.state::<AppState>();
            if let Some(ctx) = state.gpu_context.lock().unwrap().as_ref()
                && let Ok(mut display_lock) = ctx.display.try_lock()
                    && let Some(display) = display_lock.as_mut() {
                        display.config.width = size.width.max(1);
                        display.config.height = size.height.max(1);
                        display.surface.configure(&ctx.device, &display.config);
                        display.render(&ctx.device, &ctx.queue);
                    }
        })
        .setup(move |app| {
            if let Err(error) = identifier_migration::migrate_from_previous_identifier(app.handle()) {
                eprintln!("Application identifier data migration will be retried: {error}");
            }
            // Before the settings and albums are read. A headless export may run beside the app.
            if !is_headless
                && let Err(error) = library::changes::follow_noted(app.handle())
            {
                eprintln!("The library could not follow earlier renames and moves yet: {error}");
            }
            models_location::migrate_legacy_models_dir(app.handle());
            let state = app.state::<AppState>();

            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
            {
                match launch_req.clone() {
                    LaunchRequest::EditSession(session) => {
                        log::info!("Initial launch with external edit session for: {}", session.source);
                        *state.pending_edit_session.lock().unwrap() = Some(session);
                    }
                    LaunchRequest::OpenFile(path) => {
                        log::info!("Initial open: Storing path {} for later.", path);
                        *state.initial_file_path.lock().unwrap() = Some(path);
                    }
                    _ => {}
                }
            }

            let app_handle = app.handle().clone();
            keyword_index::follow_sidecar_writes(&app_handle);
            #[cfg(target_os = "macos")]
            lut_studio::quit::install(&app_handle);

            if let Ok(cache_dir) = app_handle.path().app_cache_dir() {
                crate::ai_denoise::initialize_cache_dir(&cache_dir);
                crate::ai_upscale::initialize_cache_dir(&cache_dir);
            }
            if let Ok(settings) = app_settings::settings_snapshot(&app_handle) {
                app_settings::apply_module_settings(&settings);
            }
            // After the label sets are applied: the repair writes `xmp:Label`.
            sidecar_store::repair_shared_xmps_once(&app_handle);

            {
                let disks_app_handle = app_handle.clone();
                std::thread::spawn(move || {
                    let disks = sysinfo::Disks::new_with_refreshed_list();
                    let state = disks_app_handle.state::<AppState>();
                    *state.disks_cache.lock().unwrap() = Some(disks);
                });
            }

            let config_dir = app_handle.path().app_config_dir().expect("Failed to get config dir");
            let crash_flag_path = config_dir.join(".gpu_init_crash_flag");

            {
                let state = app.state::<AppState>();
                *state.gpu_crash_flag_path.lock().unwrap() = Some(crash_flag_path.clone());
            }

            let mut settings: AppSettings = load_settings(app_handle.clone()).unwrap_or_default();

            {
                let state = app.state::<AppState>();
                let cache_size = settings.image_cache_size.unwrap_or(5) as usize;
                state.decoded_image_cache.lock().unwrap().set_capacity(cache_size);
            }

            if crash_flag_path.exists() {
                log::warn!("GPU Driver crash detected on last run! Falling back to OpenGL backend.");
                settings.processing_backend = Some("gl".to_string());
                let _ = crate::save_settings(settings.clone(), app_handle.clone());
                let _ = std::fs::remove_file(&crash_flag_path);
            }

            lens_correction::init_lensfun_db(&app_handle);

            unsafe {
                if let Some(backend) = &settings.processing_backend
                    && backend != "auto" {
                        std::env::set_var("WGPU_BACKEND", backend);
                    }

                #[cfg(target_os = "linux")]
                {
                    if settings.linux_gpu_optimization.unwrap_or(false) {
                        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
                        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
                        std::env::set_var("NODEVICE_SELECT", "1");
                    }
                }

                #[cfg(not(target_os = "android"))]
                {
                    let resource_path = app_handle
                        .path()
                        .resolve("resources", tauri::path::BaseDirectory::Resource)
                        .expect("failed to resolve resource directory");

                    let ort_library_path = resource_path.join(ORT_LIBRARY_NAME);
                    std::env::set_var("ORT_DYLIB_PATH", &ort_library_path);
                    println!("Set ORT_DYLIB_PATH to: {}", ort_library_path.display());
                }
            }

            setup_logging(&app_handle);

            if let Some(backend) = &settings.processing_backend
                && backend != "auto" {
                    log::info!("Applied processing backend setting: {}", backend);
                }
            #[cfg(target_os = "linux")]
            {
                if settings.linux_gpu_optimization.unwrap_or(false) {
                    log::info!("Applied Linux Compatibility Mode (forced software compositing).");
                }
                log::info!(
                    "Wayland Nvidia quirk status: {:?}",
                    wayland_nvidia_quirk::status()
                );
            }

            if !is_headless {
                editor_round_trip::start_watcher(app_handle.clone());
            }

            if let LaunchRequest::HeadlessExport(session) = launch_req {
                let app_handle_clone = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    match crate::export_processing::run_headless_export(session, app_handle_clone.clone()).await {
                        Ok(_) => {
                            println!("Headless export completed successfully.");
                            app_handle_clone.exit(0);
                        }
                        Err(e) => {
                            eprintln!("Headless export failed: {}", e);
                            set_process_exit_code(1);
                            app_handle_clone.exit(1);
                        }
                    }
                });

                return Ok(());
            }

            start_preview_workers(app_handle.clone());
            image_preload::start_preload_worker(app_handle.clone());
            start_analytics_worker(app_handle.clone());
            start_uncropped_preview_worker(app_handle.clone());
            file_management::start_thumbnail_workers(app_handle.clone());
            file_management::start_metadata_workers(app_handle.clone());
            jxl_oxide::integration::register_image_decoding_hook();

            let window_cfg = app.config().app.windows.first().unwrap().clone();
            let decorations = settings.decorations.unwrap_or(window_cfg.decorations);
            #[cfg(target_os = "android")]
            let _ = decorations;

            let main_window_cfg = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .expect("Main window config not found")
                .clone();

            let mut window_builder =
                tauri::WebviewWindowBuilder::from_config(app.handle(), &main_window_cfg)
                    .unwrap();

            #[cfg(not(target_os = "android"))]
            {
                window_builder = window_builder.decorations(decorations).visible(false);
            }

            let window = window_builder.build().expect("Failed to build window");

            #[cfg(target_os = "android")]
            android_integration::initialize_android(&window);

            #[cfg(not(target_os = "android"))]
            {
                let app_state = app.state::<AppState>();
                if let Err(error) = get_or_init_gpu_context(&app_state, app.handle()) {
                    log::warn!(
                        "GPU pre-initialization failed (editing and thumbnails may be degraded): {}",
                        error
                    );
                }

                let saved_state = read_window_state(app.handle());
                match saved_state {
                    Some(state) => {
                        let monitor_bounds = available_monitor_bounds(&window);
                        if saved_window_state_is_usable(&state, &monitor_bounds) {
                            #[cfg(target_os = "macos")]
                            let state = fit_window_state(state, &monitor_bounds);
                            let _ = window.set_size(tauri::Size::Physical(
                                tauri::PhysicalSize::new(state.width, state.height),
                            ));
                            let _ = window.set_position(tauri::Position::Physical(
                                tauri::PhysicalPosition::new(state.x, state.y),
                            ));
                        } else {
                            log::warn!(
                                "Saved window state was unusable ({}x{} at {},{}), centering instead.",
                                state.width,
                                state.height,
                                state.x,
                                state.y
                            );
                            let _ = window.center();
                        }
                    }
                    None => {
                        let _ = window.center();
                    }
                }

                let window_failsafe = window.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                    if let Ok(false) = window_failsafe.is_visible() {
                        log::warn!(
                            "Frontend failed to report ready within timeout. Forcing window visibility."
                        );
                        let _ = window_failsafe.show();
                        let _ = window_failsafe.set_focus();
                    }
                });

                let pending_window_state = Arc::new(Mutex::new(None::<WindowState>));
                let pending_state_for_saver = pending_window_state.clone();
                let app_handle_for_saver = app.handle().clone();

                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_millis(500)).await;

                        let state_to_save = {
                            let mut lock = pending_state_for_saver.lock().unwrap();
                            lock.take()
                        };

                        if let Some(state) = state_to_save
                            && let Ok(config_dir) =
                                app_handle_for_saver.path().app_config_dir()
                        {
                            let path = config_dir.join("window_state.json");
                            let _ = std::fs::create_dir_all(&config_dir);
                            if let Ok(json) = serde_json::to_string(&state) {
                                let _ = std::fs::write(&path, json);
                            }
                        }
                    }
                });

                lights_out_cover::install(&window);

                let window_for_handler = window.clone();
                let pending_state_for_handler = pending_window_state.clone();
                // The normal frame, kept while the window is maximized or full screen so a
                // relaunch (or leaving full screen) has it; seeded with the frame just restored.
                let mut normal_frame = WindowState {
                    width: 1280,
                    height: 720,
                    x: 0,
                    y: 0,
                    maximized: false,
                    fullscreen: false,
                };
                if let Ok(position) = window.outer_position() {
                    normal_frame.x = position.x;
                    normal_frame.y = position.y;
                }
                if let Ok(size) = window.outer_size()
                    && size.width >= 800
                    && size.height >= 600
                {
                    normal_frame.width = size.width;
                    normal_frame.height = size.height;
                }
                let normal_frame = Mutex::new(normal_frame);

                window.on_window_event(move |event| match event {
                    tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
                        // macOS's green-button zoom is not tracked as maximized.
                        #[cfg(any(windows, target_os = "linux"))]
                        let maximized = window_for_handler.is_maximized().unwrap_or(false);
                        #[cfg(not(any(windows, target_os = "linux")))]
                        let maximized = false;
                        let fullscreen = window_for_handler.is_fullscreen().unwrap_or(false);

                        if window_for_handler.is_minimized().unwrap_or(false) {
                            return;
                        }

                        let mut frame = normal_frame.lock().unwrap();
                        frame.maximized = maximized;
                        frame.fullscreen = fullscreen;
                        if !maximized && !fullscreen {
                            if let Ok(position) = window_for_handler.outer_position() {
                                frame.x = position.x;
                                frame.y = position.y;
                            }
                            if let Ok(size) = window_for_handler.outer_size()
                                && size.width >= 800
                                && size.height >= 600
                            {
                                frame.width = size.width;
                                frame.height = size.height;
                            }
                        }

                        *pending_state_for_handler.lock().unwrap() = Some(frame.clone());
                    }
                    _ => {}
                });
            }

            Ok(())
        })
        .manage(AppState {
            settings: Mutex::new(None),
            file_command_order: TokioMutex::new(()),
            window_setup_complete: AtomicBool::new(false),
            gpu_crash_flag_path: Mutex::new(None),
            original_image: Mutex::new(None),
            cached_preview: Mutex::new(None),
            cached_original_preview: Mutex::new(None),
            gpu_context: Mutex::new(None),
            editor_gpu: Default::default(),
            thumbnail_gpu: Default::default(),
            ai_state: Mutex::new(None),
            ai_init_lock: TokioMutex::new(()),
            export_task_token: Arc::new(Mutex::new(None)),
            preset_batch_task_token: Arc::new(Mutex::new(None)),
            import_task_token: Arc::new(Mutex::new(None)),
            duplicate_task_token: Arc::new(Mutex::new(None)),
            sidecar_scan_token: Arc::new(Mutex::new(None)),
            inpaint_task_token: Mutex::new(None),
            painted_sources: Mutex::new(Vec::new()),
            import_scan_generation: AtomicUsize::new(0),
            merge_session: Arc::new(Mutex::new(None)),
            merge_generation: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            memory_budget: crate::memory_budget::MemoryBudget::from_total_ram(0.6),
            denoise_result: Arc::new(Mutex::new(None)),
            indexing_generation: AtomicUsize::new(0),
            indexing_folder: Mutex::new(None),
            library_scan_generation: AtomicUsize::new(0),
            lut_cache: Mutex::new(HashMap::new()),
            initial_file_path: Mutex::new(None),
            pending_edit_session: Mutex::new(None),
            thumbnail_cancellation_token: Arc::new(AtomicBool::new(false)),
            thumbnail_progress: Mutex::new(ThumbnailProgressTracker { total: 0, completed: 0 }),
            preview_worker_tx: Mutex::new(None),
            original_preview_worker_tx: Mutex::new(None),
            analytics_worker_tx: Mutex::new(None),
            uncropped_preview_worker_tx: Mutex::new(None),
            mask_cache: Mutex::new(Default::default()),
            patch_cache: Mutex::new(HashMap::new()),
            geometry_cache: Mutex::new(HashMap::new()),
            thumbnail_base_cache: Mutex::new(HashMap::new()),
            load_image_generation: Arc::new(AtomicUsize::new(0)),
            full_warped_cache: Mutex::new(None),
            patched_cache: Mutex::new(None),
            upload_cache: Mutex::new(None),
            decoded_image_cache: Mutex::new(DecodedImageCache::new(5)),
            prepared_previews: Default::default(),
            image_preloader: Default::default(),
            thumbnail_manager: ThumbnailManager::new(),
            interactive_work: Default::default(),
            background_activity: Default::default(),
            metadata_manager: MetadataManager::new(),
            disks_cache: Mutex::new(None),
            disks_cache_refreshing: AtomicBool::new(false),
        })
        .manage(lut_studio::LutStudioState::default())
        .invoke_handler(tauri::generate_handler![
            apply_adjustments,
            generate_preview_for_path,
            generate_preset_preview,
            generate_uncropped_preview,
            preview_geometry_transform,
            geometry_analysis::analyze_geometry,
            auto_straighten::calculate_auto_straighten,
            guided_perspective::get_guided_perspective_frame,
            focus_point::get_focus_areas,
            image_processing::warp_photo_points,
            get_log_file_path,
            frontend_log,
            save_collage,
            lut_processing::load_and_parse_lut,
            lut_processing::list_luts,
            lut_processing::import_luts,
            lut_processing::remove_lut,
            lut_processing::move_luts_to_group,
            lut_processing::generate_lut_previews,
            lut_processing::list_lut_fingerprints,
            lut_processing::embedded_lut_fingerprint,
            lut_processing::save_embedded_lut,
            lut_studio::lut_studio_new_project,
            lut_studio::lut_studio_open_project,
            lut_studio::lut_studio_save_project,
            lut_studio::lut_studio_export_lut,
            lut_studio::lut_studio_bake,
            lut_studio::lut_studio_bake_range,
            lut_studio::lut_studio_range_curve,
            lut_studio::lut_studio_curve_samples,
            lut_studio::lut_studio_wheel_ring,
            lut_studio::lut_studio_base_status,
            lut_studio::lut_studio_read_base_cube,
            lut_studio::lut_studio_decompose_base,
            lut_studio::lut_studio_sibling_project,
            lut_studio::lut_studio_layer_defaults,
            lut_studio::lut_studio_render_photo,
            lut_studio::lut_studio_render_reference,
            lut_studio::lut_studio_match_references,
            lut_studio::lut_studio_cancel_match,
            lut_studio::lut_studio_match_strip,
            lut_studio::lut_studio_point_pick,
            lut_studio::lut_studio_point_info,
            lut_studio::lut_studio_bake_area,
            lut_studio::lut_studio_banding_check,
            lut_studio::lut_studio_check_targets,
            lut_studio::lut_studio_colour_names,
            lut_studio::lut_studio_test_chart,
            lut_studio::quit::lut_studio_set_unsaved,
            custom_profile::list_custom_profiles,
            custom_profile::load_custom_profile,
            custom_profile::delete_custom_profile,
            custom_profile::create_custom_profile,
            custom_profile::update_custom_profile,
            custom_profile::rename_custom_profile,
            custom_profile::move_custom_profiles_to_group,
            custom_profile::save_embedded_custom_profile,
            custom_profile::import_custom_profiles,
            custom_profile::export_custom_profile,
            custom_profile::generate_profile_previews,
            custom_profile::save_settings_as_lut,
            fetch_community_presets,
            generate_all_community_previews,
            save_temp_file,
            get_image_dimensions,
            frontend_ready,
            cancel_thumbnail_generation,
            update_wgpu_transform,
            render_original_preview,
            release_original_preview,
            android_integration::resolve_android_content_uri_name,
            cache_utils::clear_image_caches,
            app_settings::load_settings,
            app_settings::save_settings,
            ai_commands::generate_ai_subject_mask,
            ai_commands::precompute_ai_subject_mask,
            ai_commands::generate_ai_foreground_mask,
            ai_commands::generate_ai_sky_mask,
            ai_commands::generate_ai_text_mask,
            ai_commands::generate_ai_depth_mask,
            ai_commands::check_ai_connector_status,
            ai_commands::test_ai_connector_connection,
            ai_commands::generate_full_image_depth_map,
            ai_commands::generate_relight_normal_map,
            ai_commands::get_depth_preview,
            sample_adjustment_probe,
            pick_white_balance,
            estimate_auto_white_balance,
            fit_white_balance,
            upgrade_white_balance,
            generate_zone_tint_overlay,
            ai_denoise::get_ai_denoise_cache_size,
            ai_denoise::clear_ai_denoise_cache,
            ai_denoise::cancel_ai_denoise,
            ai_upscale::get_ai_upscale_cache_size,
            ai_upscale::clear_ai_upscale_cache,
            ai_upscale::cancel_ai_upscale,
            ai_background::cancel_background_ai,
            background_activity::get_background_activity,
            background_activity::cancel_background_task,
            background_activity::restart_background_task,
            inpainting::invoke_generative_replace_with_mask_def,
            inpainting::cancel_generative_replace,
            inpainting::generate_manual_cleanup_patch,
            denoising::apply_denoising,
            denoising::batch_denoise_images,
            denoising::save_denoised_image,
            image_loader::load_image,
            image_loader::is_image_cached,
            image_preload::preload_images,
            merge::start_merge,
            merge::update_merge_preview,
            merge::save_merge,
            merge::discard_merge,
            modifier_keys::is_shift_held,
            export_processing::export_images,
            export_processing::copy_originals,
            export_processing::find_export_conflicts,
            export_processing::cancel_export,
            export_processing::estimate_export_sizes,
            album_publish::get_album_publishing,
            album_publish::set_album_publishing,
            album_publish::plan_album_publish,
            album_publish::mark_album_photos_up_to_date,
            album_publish::list_published_albums,
            album_publish::publish_album,
            album_publish::remove_sftp_server,
            sftp::get_sftp_servers,
            sftp::save_sftp_server,
            sftp::forget_sftp_secret,
            sftp::can_remember_sftp_secrets,
            sftp::trust_sftp_host,
            sftp::forget_sftp_host,
            sftp::test_sftp_server,
            editor_round_trip::start_editor_round_trip,
            editor_round_trip::start_layered_round_trip,
            editor_round_trip::start_editing_original,
            editor_round_trip::detect_external_editors,
            image_processing::calculate_auto_adjustments,
            mask_generation::generate_mask_overlay,
            mask_generation::sample_mask_luminance,
            file_management::update_exif_fields,
            file_management::get_supported_file_types,
            blend_pad::get_blend_pad_parameters,
            blend_pad::export_blend_pad_presets,
            blend_pad::import_blend_pad_presets,
            zone_tint::export_zone_tint_presets,
            zone_tint::import_zone_tint_presets,
            preset_file::export_library_filter_presets,
            preset_file::import_library_filter_presets,
            preset_file::export_metadata_presets,
            preset_file::import_metadata_presets,
            preset_file::export_duplicate_finder_presets,
            preset_file::import_duplicate_finder_presets,
            preset_file::export_export_presets,
            preset_file::import_export_presets,
            preset_file::export_color_label_sets,
            preset_file::import_color_label_sets,
            file_management::read_exif_for_paths,
            file_management::read_xmp_from_folder,
            lightroom_xmp::preview_lightroom_xmp_edits,
            lightroom_xmp::apply_approved_lightroom_xmp_edits,
            file_management::list_images_in_dir,
            file_management::list_images_recursive,
            file_management::apply_preset_batch,
            file_management::cancel_preset_batch,
            library::known::get_libraries,
            library::known::create_library,
            library::known::add_library,
            library::known::switch_library,
            library::known::rename_library,
            library::known::remove_library,
            library::known::get_libraries_sharing_folder,
            library::known::is_network_folder,
            library::known::get_unfinished_job,
            library_catalog::load_catalog_folder,
            library_catalog::load_catalog_folder_trees,
            library_catalog::get_catalog_location,
            library_catalog::move_library_catalog,
            models_location::get_models_location,
            models_location::move_models_folder,
            settings_backup::back_up_settings,
            settings_backup::inspect_settings_backup,
            settings_backup::restore_settings,
            file_management::get_folder_tree,
            file_management::get_folder_children,
            file_management::get_pinned_folder_trees,
            file_management::refresh_folder_photo_counts,
            file_management::update_thumbnail_queue,
            file_management::prepare_folder_thumbnails,
            file_management::refresh_folder_thumbnails,
            file_management::regenerate_thumbnails,
            file_management::create_folder,
            file_management::delete_folder,
            file_management::copy_files,
            file_management::copy_folders,
            file_management::move_files,
            file_management::move_folders,
            file_management::rename_folder,
            naming::export_filename_templates,
            naming::import_filename_templates,
            naming::preview_filename_template,
            rename::preview_rename,
            rename::rename_files,
            file_management::duplicate_file,
            file_management::show_in_finder,
            file_management::delete_files_from_disk,
            file_management::delete_files_with_associated,
            file_management::save_metadata_and_update_thumbnail,
            file_management::apply_adjustments_to_paths,
            file_management::load_metadata,
            file_management::load_merge_sources,
            file_management::load_history_state,
            file_management::clear_history,
            file_management::change_snapshots,
            file_management::load_snapshot_state,
            file_management::load_presets,
            file_management::save_presets,
            file_management::get_or_create_internal_library_root,
            file_management::reset_adjustments_for_paths,
            file_management::apply_auto_lens_correction_to_paths,
            file_management::apply_auto_adjustments_to_paths,
            file_management::apply_auto_straighten_to_paths,
            file_management::handle_import_presets_from_file,
            file_management::handle_import_legacy_presets_from_file,
            file_management::handle_import_presets_from_files,
            file_management::handle_export_presets_to_file,
            file_management::save_community_preset,
            file_management::clear_all_sidecars,
            file_management::import_rapidraw_sidecars,
            file_management::clear_thumbnail_cache,
            file_management::set_color_label_for_paths,
            color_label_check::check_color_labels,
            color_label_check::update_xmp_labels,
            file_management::set_rating_for_paths,
            file_management::sync_image_stacks_to_xmp,
            photo_import::import_files,
            photo_import::cancel_import,
            photo_import::preview_import_folder,
            photo_import::scan_import_source,
            photo_import::list_import_volumes,
            photo_import::generate_import_thumbnail,
            photo_import::export_import_presets,
            photo_import::import_import_presets,
            import_duplicates::find_suspected_duplicates,
            duplicate_finder::find_duplicates,
            duplicate_finder::cancel_find_duplicates,
            duplicate_finder::get_duplicate_result,
            duplicate_finder::marks::get_duplicate_marks,
            duplicate_finder::decide_duplicates,
            duplicate_finder::marks::clear_duplicate_marks,
            sidecar_cleanup::scan_unused_sidecars,
            sidecar_cleanup::cancel_sidecar_scan,
            sidecar_cleanup::clean_up_sidecars,
            previous_import::get_previous_import,
            file_management::create_virtual_copy,
            file_management::get_albums,
            file_management::save_albums,
            file_management::add_to_album,
            file_management::list_images_in_folders,
            file_management::get_album_images,
            tagging::start_background_indexing,
            tagging::clear_ai_tags,
            tagging::clear_all_tags,
            tagging::add_tag_for_paths,
            tagging::remove_tag_for_paths,
            tagging::suggest_ai_keywords,
            keyword_index::refresh_keyword_index,
            keyword_index::get_keyword_index,
            keyword_index::get_keyword_image_paths,
            keyword_index::get_library_index_photos,
            smart_albums::get_smart_albums,
            smart_albums::save_smart_albums,
            tagging::start_keyword_job,
            tagging::cancel_keyword_job,
            tagging::set_flag_for_paths,
            culling::cull_images,
            lens_correction::get_lensfun_makers,
            lens_correction::get_lensfun_lenses_for_maker,
            lens_correction::get_lens_correction_info,
            file_management::upgrade_lens_correction_for_paths,
            file_management::upgrade_white_balance_for_paths,
            file_management::upgrade_dehaze_for_paths,
            negative_conversion::preview_negative_conversion,
            negative_conversion::convert_negatives,
            lights_out_cover::set_lights_out_cover,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(#[allow(unused_variables)] |app_handle, event| {
            match event {
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Opened { urls } => {
                    if let Some(url) = urls.first()
                        && let Ok(path) = url.to_file_path()
                        && let Some(path_str) = path.to_str()
                    {
                        let state = app_handle.state::<AppState>();
                        *state.initial_file_path.lock().unwrap() = Some(path_str.to_string());
                        log::info!("macOS initial open: Stored path {} for later.", path_str);
                    }
                }
                tauri::RunEvent::ExitRequested { api, code, .. } => {
                    api.prevent_exit();
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    let code = if code == Some(tauri::RESTART_EXIT_CODE) {
                        start_again(app_handle);
                        None
                    } else {
                        code
                    };
                    let code = resolve_exit_code(code, process_exit_code());

                    #[cfg(target_os = "macos")]
                    unsafe { libc::_exit(code); }

                    #[cfg(not(target_os = "macos"))]
                    std::process::exit(code);
                }
                tauri::RunEvent::Exit => {
                    let code = process_exit_code();

                    #[cfg(target_os = "macos")]
                    unsafe { libc::_exit(code); }

                    #[cfg(not(target_os = "macos"))]
                    std::process::exit(code);
                }
                _ => {}
            }
        });
}

#[cfg(all(test, target_os = "macos"))]
mod window_state_tests {
    use super::{MonitorBounds, WindowState, fit_window_state};

    /// A 1728×1117 work area below a 38 px menu bar (a 14" MacBook Pro at 1×).
    const WORK_AREA: MonitorBounds = MonitorBounds {
        x: 0,
        y: 38,
        width: 1728,
        height: 1079,
    };

    fn frame(x: i32, y: i32, width: u32, height: u32) -> WindowState {
        WindowState {
            width,
            height,
            x,
            y,
            maximized: false,
            fullscreen: false,
        }
    }

    #[test]
    fn full_screen_frame_fits_below_the_menu_bar() {
        let fitted = fit_window_state(frame(0, 0, 1728, 1117), &[WORK_AREA]);
        assert_eq!(
            (fitted.x, fitted.y, fitted.width, fitted.height),
            (0, 38, 1728, 1079)
        );
    }

    #[test]
    fn frame_inside_the_work_area_is_kept() {
        let fitted = fit_window_state(frame(100, 200, 1280, 720), &[WORK_AREA]);
        assert_eq!(
            (fitted.x, fitted.y, fitted.width, fitted.height),
            (100, 200, 1280, 720)
        );
    }

    #[test]
    fn frame_fits_the_monitor_it_overlaps_most() {
        let second = MonitorBounds {
            x: 1728,
            y: 0,
            width: 2560,
            height: 1415,
        };
        let fitted = fit_window_state(frame(3500, 900, 1280, 720), &[WORK_AREA, second]);
        assert_eq!(
            (fitted.x, fitted.y, fitted.width, fitted.height),
            (3008, 695, 1280, 720)
        );
    }
}
