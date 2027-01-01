use crate::Cursor;
use crate::app_settings::{AppSettings, load_settings};
use crate::app_state::{AppState, LoadedImage};
use crate::cache_utils::{DecodeFingerprint, DecodeNotice, DecodedImage, has_ai_patches};
use crate::capture_sharpening::Capture;
use crate::colour_profile;
use crate::exif_processing;
use crate::file_management::{parse_virtual_path, read_file_mapped};
use crate::formats::{is_heif_file, is_raw_file};
use crate::image_processing::ImageMetadata;
use crate::image_processing::{apply_orientation, apply_srgb_to_linear, reduce_colour_noise};
use crate::mask_generation::{MaskDefinition, SubMask, generate_mask_bitmap};
use crate::retouch::cleanup::{Canvas, LiveRepair, PlacedRepair};
use crate::white_balance::{CameraWhite, TemperatureTint};
use anyhow::{Context, Result, anyhow};
use base64::{Engine as _, engine::general_purpose};
use exif::Tag;
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageReader, imageops};
use rawler::Orientation;
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::panic;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;
use tauri::Manager;

#[derive(serde::Serialize)]
pub struct LoadImageResult {
    pub width: u32,
    pub height: u32,
    pub metadata: ImageMetadata,
    pub exif: HashMap<String, String>,
    pub is_raw: bool,
    pub decode_notice: Option<DecodeNotice>,
    /// The white the camera balanced for, in Kelvin and Tint (`None`: not a RAW with a usable
    /// colour matrix).
    pub as_shot_white: Option<TemperatureTint>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PatchMaskInfo {
    id: String,
    name: String,
    #[serde(default)]
    invert: bool,
    #[serde(default)]
    sub_masks: Vec<SubMask>,
}

fn srgb_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut lut = [0.0f32; 256];
        for (i, v) in lut.iter_mut().enumerate() {
            let x = i as f32 / 255.0;
            *v = if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            };
        }
        lut
    })
}

pub fn load_and_composite(
    base_image: &[u8],
    path: &str,
    adjustments: &Value,
    use_fast_raw_dev: bool,
    settings: &AppSettings,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DynamicImage> {
    let decoded =
        load_base_image_from_bytes(base_image, path, use_fast_raw_dev, settings, cancel_token)?;
    let photo = if use_fast_raw_dev && has_ai_patches(adjustments) {
        DecodedPhoto::fast(&decoded, path, base_image)
    } else {
        DecodedPhoto::full(&decoded)
    };
    prepare_decoded_photo(photo, path, adjustments, BaseSize::Original).map(Cow::into_owned)
}

/// A decoded photo with its size against the full decode, in whose pixels crops and AI patches
/// are stored; a fast RAW decode is smaller.
#[derive(Clone, Copy)]
pub struct DecodedPhoto<'a> {
    pub image: &'a DynamicImage,
    pub scale: f32,
}

impl<'a> DecodedPhoto<'a> {
    pub fn full(image: &'a DynamicImage) -> Self {
        Self { image, scale: 1.0 }
    }

    /// The fast decode of the file `bytes` at `path`.
    pub fn fast(image: &'a DynamicImage, path: &str, bytes: &[u8]) -> Self {
        let (width, height) = image.dimensions();
        let scale = if is_raw_file(path) {
            crate::raw_processing::get_fast_demosaic_scale_factor(bytes, width, height)
        } else {
            1.0
        };
        Self { image, scale }
    }

    pub fn full_size(&self) -> (u32, u32) {
        let (width, height) = self.image.dimensions();
        let full = |side: u32| (side as f32 / self.scale).round() as u32;
        (full(width), full(height))
    }
}

/// Whether a prepared base may be the 2× AI Super Resolution result. Only the
/// editor preview and exports use it; thumbnails and small previews stay at
/// the decoded size, where the upscale would not show.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BaseSize {
    Original,
    Upscaled,
}

/// Applies the non-destructive base-image stages that precede geometry: the
/// cached AI denoise result, the cached Super Resolution result, capture
/// sharpening, then AI patches. With `BaseSize::Upscaled` the result can be
/// `ai_upscale::FACTOR` times the decoded size; crops and masks stay in
/// decoded-size pixels.
pub fn prepare_base_image<'a>(
    base_image: &'a DynamicImage,
    path: &str,
    adjustments: &Value,
    size: BaseSize,
) -> Result<Cow<'a, DynamicImage>> {
    prepare_decoded_photo(DecodedPhoto::full(base_image), path, adjustments, size)
}

/// `prepare_base_image` for a decode that may be smaller than the full one.
pub fn prepare_decoded_photo<'a>(
    photo: DecodedPhoto<'a>,
    path: &str,
    adjustments: &Value,
    size: BaseSize,
) -> Result<Cow<'a, DynamicImage>> {
    let base_image = photo.image;
    let denoised = crate::ai_denoise::apply_ai_denoise(base_image, path, adjustments);
    let prepared = match size {
        BaseSize::Original => denoised,
        BaseSize::Upscaled => {
            crate::ai_upscale::apply_ai_upscale(base_image, denoised, path, adjustments)
        }
    };
    // Sharpens only the decoded size: a Super Resolution result came from a pre-sharpened input.
    let prepared = crate::capture_sharpening::apply(prepared, path);
    if !has_ai_patches(adjustments) {
        return Ok(prepared);
    }
    // Patch masks are mapped back through the geometry, lens profile included.
    Ok(Cow::Owned(composite_patches_on_image(
        &prepared,
        photo.full_size(),
        &crate::lens_correction::with_lens_profile(path, adjustments),
    )?))
}

pub fn load_base_image_from_bytes(
    bytes: &[u8],
    path_for_ext_check: &str,
    use_fast_raw_dev: bool,
    settings: &AppSettings,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DynamicImage> {
    decode_base_image(
        bytes,
        path_for_ext_check,
        use_fast_raw_dev,
        settings,
        cancel_token,
    )
    .map(|decoded| decoded.image)
}

/// A decoded file and what its decode tells the later steps.
struct DecodedPixels {
    image: DynamicImage,
    /// What the user should be told (a RAW replaced by its embedded preview, an HDR HEIF).
    notice: Option<DecodeNotice>,
    /// How capture sharpening sharpens it (`None`: a non-RAW or an embedded preview).
    capture: Option<Capture>,
    /// How the camera sees whites (`None`: not a RAW with a usable colour matrix).
    white: Option<CameraWhite>,
}

impl DecodedPixels {
    fn without_raw_info(image: DynamicImage, notice: Option<DecodeNotice>) -> Self {
        Self {
            image,
            notice,
            capture: None,
            white: None,
        }
    }

    fn embedded_preview(image: DynamicImage) -> Self {
        Self::without_raw_info(image, Some(DecodeNotice::EmbeddedPreview))
    }
}

/// Like `load_base_image_from_bytes`, with what the decode tells. Every decode tells white
/// balance how the camera sees whites, and a full decode tells capture sharpening how to
/// sharpen it.
fn decode_base_image(
    bytes: &[u8],
    path_for_ext_check: &str,
    use_fast_raw_dev: bool,
    settings: &AppSettings,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DecodedPixels> {
    let decoded = decode_pixels(
        bytes,
        path_for_ext_check,
        use_fast_raw_dev,
        settings,
        cancel_token,
    )?;
    crate::white_balance::remember(path_for_ext_check, decoded.white);
    if !use_fast_raw_dev {
        crate::capture_sharpening::remember(
            path_for_ext_check,
            decoded.image.dimensions(),
            decoded.capture,
            settings,
        );
    }
    Ok(decoded)
}

fn decode_pixels(
    bytes: &[u8],
    path_for_ext_check: &str,
    use_fast_raw_dev: bool,
    settings: &AppSettings,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DecodedPixels> {
    let highlight_compression = settings.raw_highlight_compression.unwrap_or(2.5);
    let color_nr_setting = settings.raw_preprocessing_color_nr.unwrap_or(0.5);
    let color_nr_amount = if color_nr_setting <= 0.0 {
        0.0
    } else {
        let x = color_nr_setting.clamp(0.01, 1.0);
        (12.0 / x - 10.0).max(0.1)
    };
    let apply_to_non_raws = settings.apply_preprocessing_to_non_raws.unwrap_or(false);
    let remove_hot_pixels = settings.removes_hot_pixels();

    crate::exif_processing::persist_exif_if_missing(
        Path::new(path_for_ext_check),
        path_for_ext_check,
        bytes,
    );

    if is_raw_file(path_for_ext_check) {
        match panic::catch_unwind(move || {
            crate::raw_processing::develop_raw_image(
                bytes,
                use_fast_raw_dev,
                highlight_compression,
                remove_hot_pixels,
                cancel_token,
            )
        }) {
            Ok(Ok(mut developed)) => {
                if !use_fast_raw_dev && color_nr_amount > 0.0 {
                    let start = Instant::now();
                    reduce_colour_noise(&mut developed.image, color_nr_amount);
                    let duration = start.elapsed();
                    log::info!(
                        "Raw colour noise reduction for '{}' took {:?}",
                        path_for_ext_check,
                        duration
                    );
                }
                Ok(DecodedPixels {
                    image: developed.image,
                    notice: None,
                    capture: Some(developed.capture),
                    white: developed.white,
                })
            }
            Ok(Err(e)) => {
                let classified = classify_raw_develop_error(path_for_ext_check, e);

                if classified.to_string().contains("Load cancelled") {
                    return Err(classified);
                }

                log::warn!(
                    "Error developing RAW file '{}': {}",
                    path_for_ext_check,
                    classified
                );
                embedded_preview_instead(bytes, path_for_ext_check)
                    .map(DecodedPixels::embedded_preview)
                    .ok_or(classified)
            }
            Err(_) => {
                log::error!("Panic while processing RAW file: {}", path_for_ext_check);
                embedded_preview_instead(bytes, path_for_ext_check)
                    .map(DecodedPixels::embedded_preview)
                    .ok_or_else(|| anyhow!("Failed to process RAW file: {}", path_for_ext_check))
            }
        }
    } else {
        let (mut image, notice) = if is_heif_file(path_for_ext_check) {
            let decoded = crate::heif::decode(bytes)?;
            if is_cancelled(&cancel_token) {
                return Err(anyhow!("Load cancelled"));
            }
            if decoded.is_hdr {
                log::warn!(
                    "'{}' is an HDR HEIF image; its HDR curve is not decoded",
                    path_for_ext_check
                );
            }
            (
                decoded.image,
                decoded.is_hdr.then_some(DecodeNotice::HdrHeif),
            )
        } else {
            (load_image_with_orientation(bytes, cancel_token)?, None)
        };

        if apply_to_non_raws && !use_fast_raw_dev && color_nr_amount > 0.0 {
            let start = Instant::now();
            reduce_colour_noise(&mut image, color_nr_amount);
            let duration = start.elapsed();
            log::info!(
                "Colour noise reduction for non-RAW '{}' took {:?}",
                path_for_ext_check,
                duration
            );
        }

        Ok(DecodedPixels::without_raw_info(image, notice))
    }
}

fn classify_raw_develop_error(path: &str, err: anyhow::Error) -> anyhow::Error {
    let error_text = err.to_string();
    let lowered = error_text.to_ascii_lowercase();
    let unsupported_compression =
        lowered.contains("nef compression") && lowered.contains("not supported");

    if unsupported_compression {
        return anyhow!(
            "Unsupported RAW compression format for '{}'. Original error: {}",
            path,
            error_text
        );
    }

    err
}

fn largest_tiff_jpeg_preview(buf: &[u8]) -> Option<DynamicImage> {
    let le = match buf.get(..4)? {
        [0x49, 0x49, 0x2A, 0x00] => true,
        [0x4D, 0x4D, 0x00, 0x2A] => false,
        _ => return None,
    };
    let rd16 = |o: usize| -> Option<u64> {
        let b: [u8; 2] = buf.get(o..o + 2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        } as u64)
    };
    let rd32 = |o: usize| -> Option<u64> {
        let b: [u8; 4] = buf.get(o..o + 4)?.try_into().ok()?;
        Some(if le {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        } as u64)
    };

    let mut candidates: Vec<(u64, u64)> = Vec::new();
    let mut queue: Vec<u64> = vec![rd32(4)?];
    let mut seen = HashMap::new();

    while let Some(ifd) = queue.pop() {
        if seen.insert(ifd, ()).is_some() || seen.len() > 64 {
            continue;
        }
        let Some(n) = rd16(ifd as usize) else {
            continue;
        };

        let mut compression: u64 = 0;
        let mut strip: Option<(u64, u64)> = None;
        let mut old_jpeg: Option<(u64, u64)> = None;

        for i in 0..n {
            let e = ifd as usize + 2 + (i as usize) * 12;
            let (Some(tag), Some(count), Some(val)) = (rd16(e), rd32(e + 4), rd32(e + 8)) else {
                continue;
            };
            match tag {
                259 => compression = val,
                273 if count == 1 => strip = Some((val, strip.map_or(0, |s| s.1))),
                279 if count == 1 => strip = strip.map(|s| (s.0, val)).or(Some((0, val))),
                513 => old_jpeg = Some((val, old_jpeg.map_or(0, |s| s.1))),
                514 => old_jpeg = old_jpeg.map(|s| (s.0, val)).or(Some((0, val))),
                330 => {
                    if count == 1 {
                        queue.push(val);
                    } else {
                        for j in 0..count.min(8) {
                            if let Some(p) = rd32(val as usize + (j as usize) * 4) {
                                queue.push(p);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if matches!(compression, 6 | 7)
            && let Some(s) = strip
        {
            candidates.push(s);
        }
        if let Some(oj) = old_jpeg {
            candidates.push(oj);
        }
        if let Some(next) = rd32(ifd as usize + 2 + (n as usize) * 12)
            && next != 0
        {
            queue.push(next);
        }
    }

    candidates.sort_by_key(|&(_, len)| std::cmp::Reverse(len));

    for (off, len) in candidates {
        if let Some(bytes) = buf.get(off as usize..(off + len) as usize)
            && let Ok(img) = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
        {
            return Some(img);
        }
    }

    None
}

fn embedded_preview_fallback(bytes: &[u8], path: &str) -> Option<DynamicImage> {
    let img = match largest_tiff_jpeg_preview(bytes) {
        Some(img) => img,
        None => rawler::analyze::extract_preview_pixels(
            path,
            &rawler::decoders::RawDecodeParams::default(),
        )
        .ok()?,
    };

    let exif = exif_processing::read_exif(bytes);
    let img = match &exif {
        Some(exif) => crate::colour_profile::embedded_preview_to_srgb(img, exif, bytes),
        None => img,
    };
    let orientation = exif.and_then(|exif| {
        exif.get_field(Tag::Orientation, exif::In::PRIMARY)?
            .value
            .get_uint(0)
    });

    Some(
        match orientation.and_then(|o| Orientation::from_u16(o as u16)) {
            Some(orientation) => apply_orientation(img, orientation),
            None => img,
        },
    )
}

fn safe_embedded_preview_fallback(bytes: &[u8], path: &str) -> Option<DynamicImage> {
    match panic::catch_unwind(panic::AssertUnwindSafe(|| {
        embedded_preview_fallback(bytes, path)
    })) {
        Ok(preview) => preview,
        Err(_) => {
            log::warn!("Embedded RAW preview extraction panicked for '{}'", path);
            None
        }
    }
}

/// The embedded preview, ready for the pipeline, for a RAW that could not be decoded.
fn embedded_preview_instead(bytes: &[u8], path: &str) -> Option<DynamicImage> {
    let preview = safe_embedded_preview_fallback(bytes, path)?;
    log::warn!(
        "Using embedded preview fallback for '{}' ({}x{})",
        path,
        preview.width(),
        preview.height()
    );
    Some(linearize_embedded_preview(preview))
}

fn linearize_embedded_preview(preview: DynamicImage) -> DynamicImage {
    let preview = DynamicImage::ImageRgb32F(preview.to_rgb32f());
    let mut linear_preview = apply_srgb_to_linear(preview).into_rgb32f();
    for pixel in linear_preview.pixels_mut() {
        pixel[0] *= 0.4;
        pixel[1] *= 0.4;
        pixel[2] *= 0.4;
    }
    DynamicImage::ImageRgb32F(linear_preview)
}

pub fn load_image_with_orientation(
    bytes: &[u8],
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DynamicImage> {
    let check_cancel = || -> Result<()> {
        if is_cancelled(&cancel_token) {
            return Err(anyhow!("Load cancelled"));
        }
        Ok(())
    };

    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .context("Failed to guess image format")?;

    reader.no_limits();

    check_cancel()?;

    let mut decoder = reader.into_decoder().context("Failed to decode image")?;
    let icc = decoder.icc_profile().ok().flatten();
    let image = DynamicImage::from_decoder(decoder).context("Failed to decode image")?;
    check_cancel()?;

    let source_profile = icc.as_deref().and_then(colour_profile::icc_profile);
    let image = if source_profile.is_some() {
        DynamicImage::ImageRgb32F(colour_profile::to_working_space(
            image.into_rgb32f(),
            source_profile.as_ref(),
        ))
    } else {
        image
    };
    check_cancel()?;

    let orientation = exif_processing::read_exif(bytes).and_then(|exif| {
        exif.get_field(Tag::Orientation, exif::In::PRIMARY)?
            .value
            .get_uint(0)
            .and_then(|o| Orientation::from_u16(o as u16))
    });
    let oriented_image = if let Some(orientation) = orientation {
        check_cancel()?;
        apply_orientation(image, orientation)
    } else {
        image
    };

    Ok(DynamicImage::ImageRgb32F(oriented_image.to_rgb32f()))
}

/// Composites the visible AI patches. They are stored for the fully decoded photo
/// (`canon_w` × `canon_h`); on a larger base (Super Resolution) or a smaller one (a fast RAW
/// decode) they are scaled with it.
pub fn composite_patches_on_image(
    base_image: &DynamicImage,
    (canon_w, canon_h): (u32, u32),
    current_adjustments: &Value,
) -> Result<DynamicImage> {
    let patches_val = match current_adjustments.get("aiPatches") {
        Some(val) => val,
        None => return Ok(base_image.clone()),
    };

    let patches_arr = match patches_val.as_array() {
        Some(arr) if !arr.is_empty() => arr,
        _ => return Ok(base_image.clone()),
    };

    let visible_patches: Vec<&Value> = patches_arr
        .par_iter()
        .filter(|patch_obj| {
            let is_visible = patch_obj
                .get("visible")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if !is_visible {
                return false;
            }
            patch_obj.get("patchData").is_some_and(|data| {
                LiveRepair::from_patch_data(data).is_some()
                    || data
                        .get("color")
                        .and_then(|color| color.as_str())
                        .is_some_and(|s| !s.is_empty())
            })
        })
        .collect();

    if visible_patches.is_empty() {
        return Ok(base_image.clone());
    }

    let (base_w, base_h) = base_image.dimensions();
    let scale = base_w as f32 / canon_w.max(1) as f32;
    let scaled = |value: u32| (value as f32 * scale).round() as u32;

    let decoded_patches: Result<Vec<DecodedPatch>> = visible_patches
        .par_iter()
        .map(|patch_obj| {
            let patch_data = patch_obj.get("patchData").context("Missing patchData")?;
            let offset_x = patch_data
                .get("offsetX")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let offset_y = patch_data
                .get("offsetY")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let is_cropped = offset_x.is_some() && offset_y.is_some();

            let is_srgb_encoded = patch_data
                .get("isSrgbEncoded")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let mask_bitmap = if let Some(mask_b64) = patch_data
                .get("mask")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                let mask_bytes = general_purpose::STANDARD.decode(mask_b64)?;
                let mask_img = image::load_from_memory(&mask_bytes)?.to_luma8();
                if !is_cropped && (mask_img.width() != canon_w || mask_img.height() != canon_h) {
                    imageops::resize(&mask_img, canon_w, canon_h, imageops::FilterType::Lanczos3)
                } else {
                    mask_img
                }
            } else {
                let patch_info: PatchMaskInfo = serde::Deserialize::deserialize(*patch_obj)
                    .context("Failed to deserialize patch info for mask generation")?;

                let mask_def = MaskDefinition {
                    id: patch_info.id,
                    name: patch_info.name,
                    visible: true,
                    invert: patch_info.invert,
                    opacity: 100.0,
                    blend_mode: String::new(),
                    adjustments: Value::Null,
                    sub_masks: patch_info.sub_masks,
                };

                let orientation_steps = current_adjustments
                    .get("orientationSteps")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u8;
                let (trans_w, trans_h) = if orientation_steps % 2 == 1 {
                    (canon_h, canon_w)
                } else {
                    (canon_w, canon_h)
                };

                let mut gen_mask =
                    generate_mask_bitmap(&mask_def, trans_w, trans_h, 1.0, (0.0, 0.0), None)
                        .context("Failed to generate mask from sub_masks for compositing")?;

                gen_mask =
                    crate::image_processing::inverse_transform_mask(gen_mask, current_adjustments);

                if let (Some(ox), Some(oy)) = (offset_x, offset_y) {
                    let w = patch_data
                        .get("width")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as u32)
                        .unwrap_or(canon_w);
                    let h = patch_data
                        .get("height")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as u32)
                        .unwrap_or(canon_h);
                    let crop_w = w.min(canon_w.saturating_sub(ox));
                    let crop_h = h.min(canon_h.saturating_sub(oy));
                    gen_mask = imageops::crop_imm(&gen_mask, ox, oy, crop_w, crop_h).to_image();
                }
                gen_mask
            };

            let offset = match (offset_x, offset_y) {
                (Some(x), Some(y)) => (scaled(x), scaled(y)),
                _ => (0, 0),
            };
            let drawn_size = if is_cropped {
                let (w, h) = mask_bitmap.dimensions();
                (scaled(w).max(1), scaled(h).max(1))
            } else {
                (base_w, base_h)
            };
            let mask = if scale == 1.0 {
                mask_bitmap
            } else {
                let (w, h) = drawn_size;
                imageops::resize(&mask_bitmap, w, h, imageops::FilterType::Triangle)
            };
            if let Some(repair) = LiveRepair::from_patch_data(patch_data) {
                return Ok(DecodedPatch {
                    offset,
                    mask,
                    fill: PatchFill::Live(repair.scaled(scale)),
                });
            }

            let color_b64 = patch_data
                .get("color")
                .and_then(|v| v.as_str())
                .context("Missing color data")?;
            let color_bytes = general_purpose::STANDARD.decode(color_b64)?;
            let color_image_u8 = image::load_from_memory(&color_bytes)?.to_rgb8();

            let (patch_w, patch_h) = color_image_u8.dimensions();
            let final_color = if !is_cropped && (canon_w != patch_w || canon_h != patch_h) {
                imageops::resize(
                    &color_image_u8,
                    canon_w,
                    canon_h,
                    imageops::FilterType::Lanczos3,
                )
            } else {
                color_image_u8
            };

            let color = if scale == 1.0 {
                final_color
            } else {
                let (w, h) = drawn_size;
                imageops::resize(&final_color, w, h, imageops::FilterType::CatmullRom)
            };

            Ok(DecodedPatch {
                offset,
                mask,
                fill: PatchFill::Stored {
                    color,
                    is_srgb_encoded,
                },
            })
        })
        .collect();

    let decoded_patches = decoded_patches?;

    Ok(with_patches(base_image, &decoded_patches))
}

/// `photo` with `placed` drawn on it.
pub fn draw_repair(photo: &DynamicImage, placed: PlacedRepair) -> DynamicImage {
    let patch = DecodedPatch {
        offset: placed.offset,
        mask: placed.mask,
        fill: PatchFill::Live(placed.repair),
    };
    with_patches(photo, &[patch])
}

fn with_patches(photo: &DynamicImage, patches: &[DecodedPatch]) -> DynamicImage {
    let size = photo.dimensions();
    match photo {
        DynamicImage::ImageRgb32F(image) => {
            let mut image = image.clone();
            draw_patches(&mut image, 3, size, patches);
            DynamicImage::ImageRgb32F(image)
        }
        _ => {
            let mut image = photo.clone().into_rgba32f();
            draw_patches(&mut image, 4, size, patches);
            DynamicImage::ImageRgba32F(image)
        }
    }
}

/// What a patch shows in its painted area.
enum PatchFill {
    Stored {
        color: image::RgbImage,
        is_srgb_encoded: bool,
    },
    Live(LiveRepair),
}

struct DecodedPatch {
    offset: (u32, u32),
    mask: image::GrayImage,
    fill: PatchFill,
}

/// Draws the patches in the order of the list; a live one copies from the photo with the
/// patches before it.
fn draw_patches(pixels: &mut [f32], channels: usize, size: (u32, u32), patches: &[DecodedPatch]) {
    let lut = srgb_to_linear_lut();
    for patch in patches {
        match &patch.fill {
            PatchFill::Stored {
                color,
                is_srgb_encoded,
            } => blend_patch(pixels, channels, size, patch, |x, y| {
                color.get_pixel(x, y).0.map(|value| match is_srgb_encoded {
                    true => lut[value as usize],
                    false => value as f32 / 255.0,
                })
            }),
            PatchFill::Live(repair) => {
                let canvas = Canvas {
                    pixels,
                    channels,
                    size,
                };
                let repaired = repair.render(canvas, &patch.mask, patch.offset);
                let width = patch.mask.width();
                blend_patch(pixels, channels, size, patch, |x, y| {
                    repaired[y as usize * width as usize + x as usize]
                });
            }
        }
    }
}

/// Mixes `color_at` (in the patch's pixels) into the photo by the patch's mask.
fn blend_patch(
    pixels: &mut [f32],
    channels: usize,
    (width, height): (u32, u32),
    patch: &DecodedPatch,
    color_at: impl Fn(u32, u32) -> [f32; 3] + Sync,
) {
    let (left, top) = patch.offset;
    let columns = patch.mask.width().min(width.saturating_sub(left));
    let rows = patch.mask.height().min(height.saturating_sub(top));
    pixels
        .par_chunks_mut(width as usize * channels)
        .skip(top as usize)
        .take(rows as usize)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..columns {
                let mask_value = patch.mask.get_pixel(x, y as u32)[0];
                if mask_value == 0 {
                    continue;
                }
                let color = color_at(x, y as u32);
                let alpha = mask_value as f32 / 255.0;
                let one_minus_alpha = 1.0 - alpha;
                let start = (left + x) as usize * channels;
                for (base, color) in row[start..start + 3].iter_mut().zip(color) {
                    *base = color * alpha + *base * one_minus_alpha;
                }
            }
        });
}

#[tauri::command]
pub fn is_image_cached(
    path: String,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> bool {
    let (source_path, _) = parse_virtual_path(&path);
    let settings = load_settings(app_handle).unwrap_or_default();
    let Some(fingerprint) = DecodeFingerprint::for_file(&source_path, &settings) else {
        return false;
    };
    state
        .decoded_image_cache
        .lock()
        .unwrap()
        .contains(&source_path.to_string_lossy(), &fingerprint)
}

fn is_cancelled(cancel_token: &Option<(Arc<AtomicUsize>, usize)>) -> bool {
    cancel_token
        .as_ref()
        .is_some_and(|(tracker, generation)| tracker.load(Ordering::SeqCst) != *generation)
}

/// Decodes a source file at full size for Develop, with its EXIF.
pub fn decode_pristine(
    path: &str,
    settings: &AppSettings,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DecodedImage, String> {
    if is_cancelled(&cancel_token) {
        return Err("Load cancelled".to_string());
    }
    let decode = |bytes: &[u8]| {
        if is_cancelled(&cancel_token) {
            return Err("Load cancelled".to_string());
        }
        let decoded = decode_base_image(bytes, path, false, settings, cancel_token.clone())
            .map_err(|e| e.to_string())?;
        Ok(DecodedImage {
            image: Arc::new(decoded.image),
            exif: exif_processing::read_exif_data(path, bytes),
            notice: decoded.notice,
        })
    };
    match read_file_mapped(Path::new(path)) {
        Ok(mmap) => decode(&mmap),
        Err(e) => {
            log::warn!(
                "Failed to memory-map file '{}': {}. Falling back to standard read.",
                path,
                e
            );
            let bytes = fs::read(path)
                .map_err(|io_err| format!("Fallback read failed for {}: {}", path, io_err))?;
            decode(&bytes)
        }
    }
}

#[tauri::command]
pub async fn load_image(
    path: String,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<LoadImageResult, String> {
    let _interactive = state.interactive_work.begin();
    let my_generation = state.load_image_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let cancel_token = Some((state.load_image_generation.clone(), my_generation));

    {
        *state.original_image.lock().unwrap() = None;
        *state.cached_preview.lock().unwrap() = None;
        *state.cached_original_preview.lock().unwrap() = None;
        state.editor_gpu.clear_sources();
        *state.full_warped_cache.lock().unwrap() = None;
        crate::cache_utils::clear_preview_stage_caches(&state);

        state.mask_cache.lock().unwrap().clear();
        state.patch_cache.lock().unwrap().clear();
        state.geometry_cache.lock().unwrap().clear();

        *state.denoise_result.lock().unwrap() = None;
    }

    let (source_path, sidecar_path) = parse_virtual_path(&path);
    let source_path_str = source_path.to_string_lossy().to_string();

    let metadata: ImageMetadata = crate::exif_processing::load_sidecar(&sidecar_path);

    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    let path_clone = source_path_str.clone();

    let is_decoded = DecodeFingerprint::for_file(&source_path, &settings).is_some_and(|fp| {
        state
            .decoded_image_cache
            .lock()
            .unwrap()
            .contains(&source_path_str, &fp)
    });

    // A photo the preloader is preparing is finished there and then read from the cache.
    if state
        .image_preloader
        .begin_load(&source_path_str, is_decoded)
    {
        let preload_handle = app_handle.clone();
        let preload_path = source_path_str.clone();
        tokio::task::spawn_blocking(move || {
            preload_handle
                .state::<AppState>()
                .image_preloader
                .wait_until_prepared(&preload_path);
        })
        .await
        .map_err(|e| e.to_string())?;
        if state.load_image_generation.load(Ordering::SeqCst) != my_generation {
            return Err("Load cancelled".to_string());
        }
    }

    // Taken before decoding so a file rewritten mid-decode is a miss next time.
    let fingerprint = DecodeFingerprint::for_file(&source_path, &settings);
    let cached_data = fingerprint.as_ref().and_then(|fp| {
        state
            .decoded_image_cache
            .lock()
            .unwrap()
            .get(&source_path_str, fp)
    });

    let decoded = if let Some(cached) = cached_data {
        cached
    } else {
        if crate::file_management::is_cloud_placeholder(&source_path) {
            return Err(format!(
                "'{}' is stored in iCloud and hasn't been downloaded yet. Download it in Finder, then try again.",
                source_path_str
            ));
        }

        let decoded = tokio::task::spawn_blocking(move || {
            decode_pristine(&path_clone, &settings, cancel_token)
        })
        .await
        .map_err(|e| e.to_string())??;

        if let Some(fp) = fingerprint {
            state.decoded_image_cache.lock().unwrap().insert(
                source_path_str.clone(),
                fp,
                decoded.clone(),
            );
        }

        decoded
    };

    if state.load_image_generation.load(Ordering::SeqCst) != my_generation {
        return Err("Load cancelled".to_string());
    }

    let is_raw = is_raw_file(&source_path_str);

    if state.load_image_generation.load(Ordering::SeqCst) != my_generation {
        return Err("Load cancelled".to_string());
    }

    let (orig_width, orig_height) = decoded.image.dimensions();

    *state.original_image.lock().unwrap() = Some(LoadedImage {
        path,
        image: decoded.image,
        is_raw,
    });

    Ok(LoadImageResult {
        width: orig_width,
        height: orig_height,
        metadata: crate::edit_history::without_history(metadata),
        exif: decoded.exif,
        is_raw,
        decode_notice: decoded.notice,
        as_shot_white: crate::white_balance::camera_white(&source_path_str)
            .and_then(|white| white.as_shot()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour_profile::tests::{assert_close, p3_to_srgb};
    use crate::export_processing::SRGB_ICC_PROFILE;
    use image::codecs::{jpeg::JpegEncoder, png::PngEncoder, tiff::TiffEncoder, webp::WebPEncoder};
    use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage};
    use moxcms::ColorProfile;

    const PHOTO: (u32, u32) = (120, 80);

    fn encoded(image: impl Into<DynamicImage>) -> String {
        let mut png = Cursor::new(Vec::new());
        image
            .into()
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        general_purpose::STANDARD.encode(png.into_inner())
    }

    /// A photo whose red counts the columns and green the rows.
    fn ramp_photo((width, height): (u32, u32)) -> DynamicImage {
        DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, y| {
            Rgb([x as f32 / width as f32, y as f32 / height as f32, 1.5])
        }))
    }

    /// A 20 × 10 patch at (30, 20).
    fn patch(id: &str, data: Value) -> Value {
        let mask = image::GrayImage::from_fn(20, 10, |x, _| image::Luma([(x * 13) as u8]));
        let mut data = data;
        data["mask"] = encoded(mask).into();
        data["offsetX"] = 30.into();
        data["offsetY"] = 20.into();
        serde_json::json!({ "id": id, "visible": true, "patchData": data })
    }

    fn stored_patch(rgb: [u8; 3]) -> Value {
        let color = encoded(RgbImage::from_pixel(20, 10, Rgb(rgb)));
        patch(
            "stored",
            serde_json::json!({ "color": color, "isSrgbEncoded": true }),
        )
    }

    fn live_patch(kind: &str, dx: i32, dy: i32) -> Value {
        patch(
            "live",
            serde_json::json!({
                "live": kind, "sourceDx": dx, "sourceDy": dy, "isLinear": true
            }),
        )
    }

    fn composite(base: &DynamicImage, patches: Value) -> image::Rgb32FImage {
        let edit = serde_json::json!({ "aiPatches": patches });
        composite_patches_on_image(base, PHOTO, &edit)
            .unwrap()
            .into_rgb32f()
    }

    #[test]
    fn a_stored_patch_is_mixed_in_by_its_mask() {
        let base = ramp_photo(PHOTO);
        let drawn = composite(&base, serde_json::json!([stored_patch([200, 100, 50])]));
        let photo = base.to_rgb32f();
        let lut = srgb_to_linear_lut();
        for (x, y, pixel) in drawn.enumerate_pixels() {
            let before = photo.get_pixel(x, y);
            let inside = (30..50).contains(&x) && (20..30).contains(&y);
            let alpha = if inside {
                (x - 30) as f32 * 13.0 / 255.0
            } else {
                0.0
            };
            for (c, value) in [200usize, 100, 50].into_iter().enumerate() {
                let expected = lut[value] * alpha + before[c] * (1.0 - alpha);
                assert_eq!(pixel[c], expected, "{x},{y}");
            }
        }
        let with_alpha = DynamicImage::ImageRgba32F(base.to_rgba32f());
        let patches = serde_json::json!([stored_patch([200, 100, 50])]);
        assert_eq!(composite(&with_alpha, patches), drawn);
    }

    #[test]
    fn a_live_clone_follows_the_photo_and_the_patches_before_it() {
        let base = ramp_photo(PHOTO);
        // The last column of the mask is almost opaque (247 of 255).
        let mix = |photo: &image::Rgb32FImage, source: (u32, u32)| {
            let alpha = 247.0 / 255.0;
            photo.get_pixel(source.0, source.1)[0] * alpha
                + photo.get_pixel(49, 25)[0] * (1.0 - alpha)
        };
        let clone = live_patch("clone", 40, 30);
        let drawn = composite(&base, serde_json::json!([clone]));
        assert_eq!(drawn.get_pixel(49, 25)[0], mix(&base.to_rgb32f(), (89, 55)));
        assert_eq!(drawn.get_pixel(49, 25)[2], 1.5);

        let onto = {
            let mut first = stored_patch([255, 255, 255]);
            first["patchData"]["offsetX"] = 70.into();
            first["patchData"]["offsetY"] = 50.into();
            first
        };
        let before = composite(&base, serde_json::json!([onto]));
        let drawn = composite(&base, serde_json::json!([onto, clone]));
        assert_eq!(drawn.get_pixel(49, 25)[0], mix(&before, (89, 55)));
        let drawn = composite(&base, serde_json::json!([clone, onto]));
        assert_eq!(drawn.get_pixel(49, 25)[0], mix(&base.to_rgb32f(), (89, 55)));
    }

    /// Thumbnails composite on a smaller decode, Super Resolution on a larger one.
    #[test]
    fn patches_keep_their_place_on_a_smaller_and_a_larger_photo() {
        for (size, scale) in [((60, 40), 0.5), ((40, 26), 1.0 / 3.0), ((240, 160), 2.0)] {
            let base = ramp_photo(size);
            let at = |v: f32| (v * scale) as u32;
            for edit in [stored_patch([255, 0, 0]), live_patch("clone", 40, 30)] {
                let drawn = composite(&base, serde_json::json!([edit]));
                let change = |x: u32, y: u32| {
                    (drawn.get_pixel(x, y)[0] - base.to_rgb32f().get_pixel(x, y)[0]).abs()
                };
                assert!(change(at(47.0), at(25.0)) > 0.2, "{size:?}");
                assert_eq!(change(at(57.0), at(25.0)), 0.0);
                assert_eq!(change(at(47.0), at(34.0)), 0.0);
            }
            let drawn = composite(&base, serde_json::json!([live_patch("clone", 40, 30)]));
            let green = drawn.get_pixel(at(48.0), at(25.0))[1];
            assert!((green - 55.0 / 80.0).abs() < 0.06, "{size:?}: {green}");
        }
    }

    /// Heals a soft round spot on the RAW `THISISRAW_HEAL_PHOTO`, in the full decode and the one
    /// of thumbnails, and writes the surroundings before and after as PNG into
    /// `THISISRAW_HEAL_RESULTS`. `THISISRAW_HEAL_AREA` is `x,y,radius,dx,dy` in pixels; without
    /// `dx,dy` the source is searched for.
    #[test]
    #[ignore = "needs a RAW photo"]
    fn heals_a_raw_photo_alike_at_full_size_and_for_thumbnails() {
        let path = |name: &str| std::path::PathBuf::from(std::env::var_os(name).unwrap());
        let (photo, results) = (path("THISISRAW_HEAL_PHOTO"), path("THISISRAW_HEAL_RESULTS"));
        let area: Vec<i32> = std::env::var("THISISRAW_HEAL_AREA")
            .unwrap()
            .split(',')
            .map(|n| n.parse().unwrap())
            .collect();
        let [x, y, radius, ref source @ ..] = area[..] else {
            panic!("x,y,radius,dx,dy")
        };
        let side = radius as u32 * 2 + 1;
        let mask = image::GrayImage::from_fn(side, side, |px, py| {
            let distance = (px as f32 - radius as f32).hypot(py as f32 - radius as f32);
            let soft = (radius as f32 - distance) / (radius as f32 * 0.2);
            image::Luma([(soft.clamp(0.0, 1.0) * 255.0) as u8])
        });
        let bytes = fs::read(&photo).unwrap();
        let (dx, dy) = if let [dx, dy] = *source {
            (dx, dy)
        } else {
            let settings = AppSettings::default();
            let name = photo.to_string_lossy();
            let image = load_base_image_from_bytes(&bytes, &name, false, &settings, None)
                .unwrap()
                .into_rgb32f();
            let started = std::time::Instant::now();
            let source = crate::retouch::source_search::SourceSearch {
                canvas: Canvas {
                    pixels: image.as_raw(),
                    channels: 3,
                    size: image.dimensions(),
                },
                is_linear: true,
                mask: &mask,
                offset: ((x - radius) as u32, (y - radius) as u32),
                kind: crate::retouch::cleanup::RepairKind::Heal,
            }
            .find(
                crate::retouch::source_search::Area::of_size(image.dimensions()),
                0,
            )
            .unwrap();
            println!("source {source:?} in {:?}", started.elapsed());
            source
        };
        let edit = serde_json::json!({ "aiPatches": [{ "id": "heal", "patchData": {
            "live": "heal", "sourceDx": dx, "sourceDy": dy, "isLinear": true,
            "mask": encoded(mask), "offsetX": x - radius, "offsetY": y - radius,
        } }] });

        let name = photo.file_stem().unwrap().to_string_lossy();
        let mut full_width = 0;
        for (decode, is_fast) in [("full", false), ("thumbnail", true)] {
            for (state, edit) in [("before", &Value::Null), ("after", &edit)] {
                let image = load_and_composite(
                    &bytes,
                    &photo.to_string_lossy(),
                    edit,
                    is_fast,
                    &AppSettings::default(),
                    None,
                )
                .unwrap();
                full_width = full_width.max(image.width());
                let scale = image.width() as f32 / full_width as f32;
                let at = |v: i32| (v as f32 * scale).max(0.0) as u32;
                let side = at(radius * 8);
                let crop = image.crop_imm(at(x - radius * 4), at(y - radius * 4), side, side);
                crate::image_processing::apply_linear_to_srgb(crop)
                    .resize_exact(700, 700, imageops::FilterType::Triangle)
                    .to_rgb8()
                    .save(results.join(format!("{name}-{decode}-{state}.png")))
                    .unwrap();
            }
        }
    }

    const COLOUR: [u8; 3] = [153, 102, 77];
    const FORMATS: [&str; 4] = ["jpeg", "png", "tiff", "webp"];

    fn write<E: ImageEncoder>(mut encoder: E, icc: Option<&[u8]>, image: &RgbImage) {
        if let Some(icc) = icc {
            encoder.set_icc_profile(icc.to_vec()).unwrap();
        }
        encoder
            .write_image(
                image.as_raw(),
                image.width(),
                image.height(),
                ExtendedColorType::Rgb8,
            )
            .unwrap();
    }

    /// Big enough for the TIFF decoder, which caps tag sizes by the image's pixel buffer
    /// (`image`'s `TiffDecoder::set_limits`), to read a whole profile.
    const SIZE: u32 = 128;

    fn encode(format: &str, icc: Option<&[u8]>) -> Vec<u8> {
        let image = RgbImage::from_pixel(SIZE, SIZE, Rgb(COLOUR));
        let mut out = Cursor::new(Vec::new());
        match format {
            "jpeg" => write(JpegEncoder::new_with_quality(&mut out, 100), icc, &image),
            "png" => write(PngEncoder::new(&mut out), icc, &image),
            "tiff" => write(TiffEncoder::new(&mut out), icc, &image),
            "webp" => write(WebPEncoder::new_lossless(&mut out), icc, &image),
            _ => unreachable!(),
        }
        out.into_inner()
    }

    fn centre(bytes: &[u8]) -> [f32; 3] {
        load_image_with_orientation(bytes, None)
            .unwrap()
            .into_rgb32f()
            .get_pixel(SIZE / 2, SIZE / 2)
            .0
    }

    #[test]
    fn display_p3_files_convert_in_every_format() {
        let p3 = ColorProfile::new_display_p3().encode().unwrap();
        let expected = p3_to_srgb(COLOUR.map(|v| v as f32 / 255.0));
        for format in FORMATS {
            let tolerance = if format == "jpeg" { 0.012 } else { 3e-3 };
            assert_close(centre(&encode(format, Some(&p3))), expected, tolerance);
        }
    }

    #[test]
    fn srgb_tagged_files_read_as_untagged_ones() {
        for format in FORMATS {
            assert_eq!(
                centre(&encode(format, Some(SRGB_ICC_PROFILE))),
                centre(&encode(format, None)),
                "{format}"
            );
        }
    }
}
