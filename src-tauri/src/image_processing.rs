use crate::dehaze::DehazeVersion;
use crate::gpu_processing::WgpuDisplay;
use crate::guided_perspective::GuidedPerspective;
use crate::lens_correction::{GainMapKey, LensCorrectionVersion, LensProfile};
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec2, Vec3};
use image::{DynamicImage, GenericImageView, Rgb32FImage, Rgba};
use imageproc::geometric_transformations::{Border, Interpolation, rotate_about_center};
use nalgebra::{Matrix3 as NaMatrix3, Vector3 as NaVector3};
use rawler::decoders::Orientation;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::json;
use std::borrow::Cow;
use std::f32::consts::PI;
use std::sync::Arc;

pub use crate::gpu_processing::{
    NoiseReductionFailure, RenderOutputPrecision, RenderRequest, get_or_init_gpu_context,
    process_and_get_dynamic_image, process_and_get_dynamic_image_with_analytics,
    process_and_get_dynamic_image_with_precision,
};
use crate::{AppState, mask_generation::MaskDefinition};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};

pub trait IntoCowImage<'a> {
    fn into_cow(self) -> Cow<'a, DynamicImage>;
}

impl<'a> IntoCowImage<'a> for DynamicImage {
    fn into_cow(self) -> Cow<'a, DynamicImage> {
        Cow::Owned(self)
    }
}

impl<'a> IntoCowImage<'a> for &'a DynamicImage {
    fn into_cow(self) -> Cow<'a, DynamicImage> {
        Cow::Borrowed(self)
    }
}

impl<'a> IntoCowImage<'a> for Cow<'a, DynamicImage> {
    fn into_cow(self) -> Cow<'a, DynamicImage> {
        self
    }
}

impl<'a> IntoCowImage<'a> for &'a std::sync::Arc<DynamicImage> {
    fn into_cow(self) -> Cow<'a, DynamicImage> {
        Cow::Borrowed(self.as_ref())
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct XmpStackMetadata {
    pub id: String,
    pub order: u32,
    pub is_cover: bool,
    pub collapsed: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ImageMetadata {
    pub version: u32,
    pub rating: u8,
    pub adjustments: Value,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exif: Option<std::collections::HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_name_suffix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xmp_stack: Option<XmpStackMetadata>,
    /// Modification time of the image when its embedded XMP was last imported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedded_xmp_modified: Option<u64>,
    /// The image's file name before its first rename (XMP `xmpMM:PreservedFileName`), which
    /// `{original_filename}` uses; set once, then kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preserved_file_name: Option<String>,
    /// Digest of the ThisIsRAW edit (`rr:Adjustments`) in the image's XMP when ThisIsRAW last
    /// wrote or read it. A forced XMP read takes the XMP's edit only when it has changed since
    /// (it was edited elsewhere), so an XMP left behind while XMP sync was off never replaces a
    /// newer edit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xmp_adjustments_digest: Option<String>,
    /// The recorded edit history (`edit_history`, Plan item 130); `None` until it is first
    /// recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<crate::edit_history::EditHistory>,
    /// The photo's saved snapshots of its edit (`edit_history`, Plan item 130).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snapshots: Vec<crate::edit_history::Snapshot>,
    /// Digest of the snapshots (`rr:Snapshots`) in the image's XMP when ThisIsRAW last wrote or
    /// read them, so they are merged in only when they changed elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xmp_snapshots_digest: Option<String>,
    /// The images `history` and `snapshots` refer to by hash, each stored once (`edit_history`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub mask_bitmaps: std::collections::BTreeMap<String, Value>,
    /// The `xmp:Label` text the image's XMP got when ThisIsRAW last wrote or read it, so Update
    /// XMP labels can tell from the library which photos carry another set's name (Plan item
    /// 155, decision 12). Library-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xmp_label: Option<String>,
    /// An `xmp:Label` text that named more than one colour, with the slot the fixed order
    /// picked, until the user confirms it (Plan item 155, decision 11). Library-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambiguous_label: Option<crate::color_labels::AmbiguousLabel>,
    /// The photos Photo Merge made this file from, as paths relative to its folder (Plan item
    /// 108, decision 5); recorded once when it is saved, in XMP as `rr:MergeSources`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merge_sources: Vec<String>,
    /// Top-level fields this version does not know (written by a newer ThisIsRAW), kept as they
    /// are when the sidecar is rewritten.
    #[serde(flatten)]
    pub unknown_fields: serde_json::Map<String, Value>,
}

impl Default for ImageMetadata {
    fn default() -> Self {
        ImageMetadata {
            version: 1,
            rating: 0,
            adjustments: Value::Null,
            tags: None,
            exif: None,
            copy_name_suffix: None,
            xmp_stack: None,
            embedded_xmp_modified: None,
            preserved_file_name: None,
            xmp_adjustments_digest: None,
            history: None,
            snapshots: Vec::new(),
            xmp_snapshots_digest: None,
            mask_bitmaps: std::collections::BTreeMap::new(),
            xmp_label: None,
            ambiguous_label: None,
            merge_sources: Vec::new(),
            unknown_fields: serde_json::Map::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Crop {
    pub fn scaled(self, scale: f64) -> Self {
        Self {
            x: self.x * scale,
            y: self.y * scale,
            width: self.width * scale,
            height: self.height * scale,
        }
    }
}

/// The edit with its crop, stored in pixels of the decoded photo, moved onto
/// a base image `scale` times as large (a downscaled working copy, or the 2×
/// Super Resolution base). Masks then use `scale` and the scaled crop offset.
pub fn with_crop_scaled(adjustments: &Value, scale: f32) -> Cow<'_, Value> {
    if scale == 1.0 {
        return Cow::Borrowed(adjustments);
    }
    let Ok(crop) = serde_json::from_value::<Crop>(adjustments["crop"].clone()) else {
        return Cow::Borrowed(adjustments);
    };
    let mut scaled = adjustments.clone();
    scaled["crop"] = serde_json::to_value(crop.scaled(f64::from(scale))).unwrap_or(Value::Null);
    Cow::Owned(scaled)
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub struct GeometryParams {
    pub distortion: f32,
    pub vertical: f32,
    pub horizontal: f32,
    pub rotate: f32,
    pub aspect: f32,
    pub scale: f32,
    pub x_offset: f32,
    pub y_offset: f32,
    #[serde(default)]
    pub constrain_crop: bool,
    /// Applied first, under every slider (see `guided_perspective`).
    #[serde(default)]
    pub guided_perspective: GuidedPerspective,
    pub lens_distortion_amount: f32,
    pub lens_vignette_amount: f32,
    pub lens_tca_amount: f32,
    pub lens_distortion_enabled: bool,
    pub lens_tca_enabled: bool,
    pub lens_vignette_enabled: bool,
    /// Which lens correction applies: `V1` reads the stored profile below
    /// (`lens_dist_*`, `tca_*`, `vig_*`), `V2` the per-image `lens`.
    #[serde(default)]
    pub lens_version: LensCorrectionVersion,
    /// The version 2 profile for this image (`lens_correction::LensProfile`).
    #[serde(default)]
    pub lens: Option<LensProfile>,
    pub lens_dist_k1: f32,
    pub lens_dist_k2: f32,
    pub lens_dist_k3: f32,
    pub lens_model: u32,
    pub tca_vr: f32,
    pub tca_vb: f32,
    pub vig_k1: f32,
    pub vig_k2: f32,
    pub vig_k3: f32,
}

impl Default for GeometryParams {
    fn default() -> Self {
        Self {
            distortion: 0.0,
            vertical: 0.0,
            horizontal: 0.0,
            rotate: 0.0,
            aspect: 0.0,
            scale: 100.0,
            x_offset: 0.0,
            y_offset: 0.0,
            constrain_crop: false,
            guided_perspective: GuidedPerspective::default(),
            lens_distortion_amount: 1.0,
            lens_vignette_amount: 1.0,
            lens_tca_amount: 1.0,
            lens_distortion_enabled: true,
            lens_tca_enabled: true,
            lens_vignette_enabled: true,
            lens_version: LensCorrectionVersion::V1,
            lens: None,
            lens_dist_k1: 0.0,
            lens_dist_k2: 0.0,
            lens_dist_k3: 0.0,
            lens_model: 0,
            tca_vr: 1.0,
            tca_vb: 1.0,
            vig_k1: 0.0,
            vig_k2: 0.0,
            vig_k3: 0.0,
        }
    }
}

impl GeometryParams {
    /// The version 2 distortion polynomial, when it applies.
    fn lens_distortion(&self) -> Option<&[f64; 7]> {
        self.lens
            .as_ref()
            .and_then(|l| l.distortion.as_ref())
            .filter(|_| self.lens_distortion_enabled && self.lens_distortion_amount != 0.0)
    }

    /// The version 2 TCA terms, when they apply.
    fn lens_tca(&self) -> Option<&[f64; 6]> {
        self.lens
            .as_ref()
            .and_then(|l| l.tca.as_ref())
            .filter(|_| self.lens_tca_enabled && self.lens_tca_amount != 0.0)
    }

    /// The version 2 vignetting terms, when they apply.
    fn lens_vignetting(&self) -> Option<&[f64; 3]> {
        self.lens
            .as_ref()
            .and_then(|l| l.vignetting.as_ref())
            .filter(|_| self.lens_vignette_enabled && self.lens_vignette_amount != 0.0)
    }

    /// The version 2 gain map (a DNG's own vignetting), when it applies: the Vignetting switch
    /// and amount act on it as on `lens_vignetting`.
    fn lens_gain_map(&self) -> Option<GainMapKey> {
        self.lens
            .as_ref()
            .and_then(|l| l.gain_map)
            .filter(|_| self.lens_vignette_enabled && self.lens_vignette_amount != 0.0)
    }

    fn without_lens_profile(self) -> Self {
        let identity = Self::default();
        Self {
            lens: identity.lens,
            lens_dist_k1: identity.lens_dist_k1,
            lens_dist_k2: identity.lens_dist_k2,
            lens_dist_k3: identity.lens_dist_k3,
            lens_model: identity.lens_model,
            tca_vr: identity.tca_vr,
            tca_vb: identity.tca_vb,
            vig_k1: identity.vig_k1,
            vig_k2: identity.vig_k2,
            vig_k3: identity.vig_k3,
            ..self
        }
    }
}

pub fn get_geometry_params_from_json(adjustments: &serde_json::Value) -> GeometryParams {
    let lens_params = adjustments
        .get("lensDistortionParams")
        .and_then(|v| v.as_object());

    GeometryParams {
        distortion: adjustments["transformDistortion"].as_f64().unwrap_or(0.0) as f32,
        vertical: adjustments["transformVertical"].as_f64().unwrap_or(0.0) as f32,
        horizontal: adjustments["transformHorizontal"].as_f64().unwrap_or(0.0) as f32,
        rotate: adjustments["transformRotate"].as_f64().unwrap_or(0.0) as f32,
        aspect: adjustments["transformAspect"].as_f64().unwrap_or(0.0) as f32,
        scale: adjustments["transformScale"].as_f64().unwrap_or(100.0) as f32,
        x_offset: adjustments["transformXOffset"].as_f64().unwrap_or(0.0) as f32,
        y_offset: adjustments["transformYOffset"].as_f64().unwrap_or(0.0) as f32,
        constrain_crop: adjustments["transformConstrainCrop"]
            .as_bool()
            .unwrap_or(false),
        guided_perspective: GuidedPerspective::from_adjustments(adjustments),

        lens_distortion_amount: adjustments["lensDistortionAmount"]
            .as_f64()
            .unwrap_or(100.0) as f32
            / 100.0,
        lens_vignette_amount: adjustments["lensVignetteAmount"].as_f64().unwrap_or(100.0) as f32
            / 100.0,
        lens_tca_amount: adjustments["lensTcaAmount"].as_f64().unwrap_or(100.0) as f32 / 100.0,
        lens_distortion_enabled: adjustments["lensDistortionEnabled"]
            .as_bool()
            .unwrap_or(true),
        lens_tca_enabled: adjustments["lensTcaEnabled"].as_bool().unwrap_or(true),
        lens_vignette_enabled: adjustments["lensVignetteEnabled"].as_bool().unwrap_or(true),
        lens_version: LensCorrectionVersion::of(adjustments),
        lens: match LensCorrectionVersion::of(adjustments) {
            LensCorrectionVersion::V1 => None,
            LensCorrectionVersion::V2 => crate::lens_correction::resolved_lens_profile(adjustments),
        },

        lens_dist_k1: lens_params
            .and_then(|p| p.get("k1").and_then(|k| k.as_f64()))
            .unwrap_or(0.0) as f32,
        lens_dist_k2: lens_params
            .and_then(|p| p.get("k2").and_then(|k| k.as_f64()))
            .unwrap_or(0.0) as f32,
        lens_dist_k3: lens_params
            .and_then(|p| p.get("k3").and_then(|k| k.as_f64()))
            .unwrap_or(0.0) as f32,
        lens_model: lens_params
            .and_then(|p| p.get("model").and_then(|m| m.as_u64()))
            .unwrap_or(0) as u32,
        tca_vr: lens_params
            .and_then(|p| p.get("tca_vr").and_then(|k| k.as_f64()))
            .unwrap_or(1.0) as f32,
        tca_vb: lens_params
            .and_then(|p| p.get("tca_vb").and_then(|k| k.as_f64()))
            .unwrap_or(1.0) as f32,
        vig_k1: lens_params
            .and_then(|p| p.get("vig_k1").and_then(|k| k.as_f64()))
            .unwrap_or(0.0) as f32,
        vig_k2: lens_params
            .and_then(|p| p.get("vig_k2").and_then(|k| k.as_f64()))
            .unwrap_or(0.0) as f32,
        vig_k3: lens_params
            .and_then(|p| p.get("vig_k3").and_then(|k| k.as_f64()))
            .unwrap_or(0.0) as f32,
    }
}

/// The size `downscale_f32_image` shrinks `size` to so it fits inside `target`, keeping the
/// aspect ratio; `None` when it already fits or the target is degenerate (no change).
pub fn fitted_size(
    (width, height): (u32, u32),
    (nwidth, nheight): (u32, u32),
) -> Option<(u32, u32)> {
    if nwidth == 0 || nheight == 0 || (nwidth >= width && nheight >= height) {
        return None;
    }
    let ratio = (nwidth as f32 / width as f32).min(nheight as f32 / height as f32);
    let new_w = (width as f32 * ratio).round() as u32;
    let new_h = (height as f32 * ratio).round() as u32;
    (new_w > 0 && new_h > 0).then_some((new_w, new_h))
}

/// `image` shrunk to fit inside `nwidth`×`nheight`: each output pixel is the area-weighted
/// mean of the input pixels it covers (the standard box downscale, values below black
/// included so noise around black averages to black; `tf_downscale` matches it).
pub fn downscale_f32_image(image: &DynamicImage, nwidth: u32, nheight: u32) -> DynamicImage {
    let start = std::time::Instant::now();

    let (width, height) = image.dimensions();
    let Some((new_w, new_h)) = fitted_size((width, height), (nwidth, nheight)) else {
        return image.clone();
    };

    let tmp_img;
    let img_ref = if let Some(rgb) = image.as_rgb32f() {
        rgb
    } else {
        tmp_img = image.to_rgb32f();
        &tmp_img
    };
    let src: &[f32] = img_ref.as_raw();

    let x_ratio = width as f32 / new_w as f32;
    let y_ratio = height as f32 / new_h as f32;
    let width_usize = width as usize;

    let mut x_bounds = Vec::with_capacity(new_w as usize);
    let mut x_weights = Vec::new();
    for x_out in 0..new_w as usize {
        let x_start = x_out as f32 * x_ratio;
        let x_end = (x_out + 1) as f32 * x_ratio;
        let x_in_start = x_start.floor() as usize;
        let x_in_end = (x_end.ceil() as usize).min(width as usize);

        let weight_start_idx = x_weights.len();
        let mut w_sum = 0.0;
        let mut tmp_w = Vec::with_capacity(x_in_end.saturating_sub(x_in_start));

        let mut actual_start = x_in_end;
        let mut actual_end = x_in_start;

        for x_in in x_in_start..x_in_end {
            let overlap_start = x_start.max(x_in as f32);
            let overlap_end = x_end.min((x_in + 1) as f32);
            let w = (overlap_end - overlap_start).max(0.0);
            if w > 0.0 {
                actual_start = actual_start.min(x_in);
                actual_end = actual_end.max(x_in + 1);
                tmp_w.push(w);
                w_sum += w;
            }
        }

        if w_sum > 0.0 {
            let inv_w = 1.0 / w_sum;
            for w in tmp_w {
                x_weights.push(w * inv_w);
            }
            x_bounds.push((actual_start, actual_end, weight_start_idx));
        } else {
            x_bounds.push((0, 0, weight_start_idx));
        }
    }

    let mut y_bounds = Vec::with_capacity(new_h as usize);
    let mut y_weights = Vec::new();
    for y_out in 0..new_h as usize {
        let y_start = y_out as f32 * y_ratio;
        let y_end = (y_out + 1) as f32 * y_ratio;
        let y_in_start = y_start.floor() as usize;
        let y_in_end = (y_end.ceil() as usize).min(height as usize);

        let weight_start_idx = y_weights.len();
        let mut w_sum = 0.0;
        let mut tmp_w = Vec::with_capacity(y_in_end.saturating_sub(y_in_start));

        let mut actual_start = y_in_end;
        let mut actual_end = y_in_start;

        for y_in in y_in_start..y_in_end {
            let overlap_start = y_start.max(y_in as f32);
            let overlap_end = y_end.min((y_in + 1) as f32);
            let w = (overlap_end - overlap_start).max(0.0);
            if w > 0.0 {
                actual_start = actual_start.min(y_in);
                actual_end = actual_end.max(y_in + 1);
                tmp_w.push(w);
                w_sum += w;
            }
        }

        if w_sum > 0.0 {
            let inv_w = 1.0 / w_sum;
            for w in tmp_w {
                y_weights.push(w * inv_w);
            }
            y_bounds.push((actual_start, actual_end, weight_start_idx));
        } else {
            y_bounds.push((0, 0, weight_start_idx));
        }
    }

    let mut out_buf = vec![0.0f32; (new_w * new_h * 3) as usize];

    out_buf
        .par_chunks_exact_mut(new_w as usize * 3)
        .enumerate()
        .for_each(|(y_out, row)| {
            let (y_in_start, y_in_end, y_wt_offset) = y_bounds[y_out];
            let y_len = y_in_end - y_in_start;
            let y_wts = &y_weights[y_wt_offset..y_wt_offset + y_len];

            for (x_out, &(x_in_start, x_in_end, x_wt_offset)) in x_bounds.iter().enumerate() {
                let mut r_sum = 0.0;
                let mut g_sum = 0.0;
                let mut b_sum = 0.0;

                let x_len = x_in_end - x_in_start;
                let x_wts = &x_weights[x_wt_offset..x_wt_offset + x_len];

                for (dy, &w_y) in y_wts.iter().enumerate() {
                    let y_in = y_in_start + dy;
                    let row_offset = y_in * width_usize * 3;

                    let src_start = row_offset + x_in_start * 3;
                    let src_end = row_offset + x_in_end * 3;
                    let src_slice = &src[src_start..src_end];

                    for (&w_x, chunk) in x_wts.iter().zip(src_slice.chunks_exact(3)) {
                        let w = w_x * w_y;
                        r_sum += chunk[0] * w;
                        g_sum += chunk[1] * w;
                        b_sum += chunk[2] * w;
                    }
                }

                let out_idx = x_out * 3;
                row[out_idx] = r_sum;
                row[out_idx + 1] = g_sum;
                row[out_idx + 2] = b_sum;
            }
        });

    let out = Rgb32FImage::from_raw(new_w, new_h, out_buf).expect("buffer size mismatch");
    let result = DynamicImage::ImageRgb32F(out);

    log::info!("downscale_f32_image took {:.2?}", start.elapsed());

    result
}

/// Output pixels whose source position falls outside the image stay black
/// instead of repeating edge pixels.
#[inline(always)]
fn is_outside_source(x: f32, y: f32, src_width: usize, src_height: usize) -> bool {
    x.is_nan()
        || y.is_nan()
        || x < 0.0
        || y < 0.0
        || x >= (src_width as f32 - 1.0)
        || y >= (src_height as f32 - 1.0)
}

#[inline(always)]
fn interpolate_pixel(
    src_raw: &[f32],
    src_width: usize,
    src_height: usize,
    x: f32,
    y: f32,
    pixel_out: &mut [f32],
) {
    if is_outside_source(x, y, src_width, src_height) {
        return;
    }

    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;

    let wx = x - x0 as f32;
    let wy = y - y0 as f32;
    let one_minus_wx = 1.0 - wx;
    let one_minus_wy = 1.0 - wy;

    let stride = src_width * 3;
    let idx_row0 = y0 * stride;
    let idx_row1 = idx_row0 + stride;
    let idx_p00 = idx_row0 + x0 * 3;

    unsafe {
        let p00 = src_raw.get_unchecked(idx_p00..idx_p00 + 3);
        let p10 = src_raw.get_unchecked(idx_p00 + 3..idx_p00 + 6);
        let p01 = src_raw.get_unchecked(idx_row1 + x0 * 3..idx_row1 + x0 * 3 + 3);
        let p11 = src_raw.get_unchecked(idx_row1 + x0 * 3 + 3..idx_row1 + x0 * 3 + 6);

        let top_r = p00[0] * one_minus_wx + p10[0] * wx;
        let top_g = p00[1] * one_minus_wx + p10[1] * wx;
        let top_b = p00[2] * one_minus_wx + p10[2] * wx;

        let bot_r = p01[0] * one_minus_wx + p11[0] * wx;
        let bot_g = p01[1] * one_minus_wx + p11[1] * wx;
        let bot_b = p01[2] * one_minus_wx + p11[2] * wx;

        pixel_out[0] = top_r * one_minus_wy + bot_r * wy;
        pixel_out[1] = top_g * one_minus_wy + bot_g * wy;
        pixel_out[2] = top_b * one_minus_wy + bot_b * wy;
    }
}

/// The forward (source to output) geometry matrix. `constrain_scale` is
/// Constrain Crop's zoom: it scales the finished result about the centre,
/// after the perspective, so it never changes how strongly the image is
/// straightened.
pub(crate) fn build_transform_matrix(
    params: &GeometryParams,
    width: f32,
    height: f32,
    constrain_scale: f32,
) -> NaMatrix3<f32> {
    let cx = width / 2.0;
    let cy = height / 2.0;
    let ref_dim = 2000.0;

    let p_vert = (params.vertical / 100000.0) * (ref_dim / height);
    let p_horiz = (-params.horizontal / 100000.0) * (ref_dim / width);
    let theta = params.rotate.to_radians();

    let aspect_factor = if params.aspect >= 0.0 {
        1.0 + params.aspect / 100.0
    } else {
        1.0 / (1.0 + params.aspect.abs() / 100.0)
    };

    let scale_factor = params.scale / 100.0;
    let off_x = (params.x_offset / 100.0) * width;
    let off_y = (params.y_offset / 100.0) * height;

    let t_center = NaMatrix3::new(1.0, 0.0, cx, 0.0, 1.0, cy, 0.0, 0.0, 1.0);
    let t_uncenter = NaMatrix3::new(1.0, 0.0, -cx, 0.0, 1.0, -cy, 0.0, 0.0, 1.0);
    let m_perspective = NaMatrix3::new(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, p_horiz, p_vert, 1.0);

    let (sin_t, cos_t) = theta.sin_cos();
    let m_rotate = NaMatrix3::new(cos_t, -sin_t, 0.0, sin_t, cos_t, 0.0, 0.0, 0.0, 1.0);
    let m_scale = NaMatrix3::new(
        scale_factor * aspect_factor,
        0.0,
        0.0,
        0.0,
        scale_factor,
        0.0,
        0.0,
        0.0,
        1.0,
    );
    let m_offset = NaMatrix3::new(1.0, 0.0, off_x, 0.0, 1.0, off_y, 0.0, 0.0, 1.0);
    let m_constrain = NaMatrix3::new(
        constrain_scale,
        0.0,
        0.0,
        0.0,
        constrain_scale,
        0.0,
        0.0,
        0.0,
        1.0,
    );

    // The guided homography works in centered coordinates, like the sliders.
    let m_guided = params
        .guided_perspective
        .homography(width, height)
        .map_or_else(NaMatrix3::identity, |homography| homography.cast::<f32>());

    t_center * m_constrain * m_offset * m_perspective * m_rotate * m_scale * m_guided * t_uncenter
}

fn transform_point(matrix: &NaMatrix3<f32>, x: f32, y: f32) -> Option<(f32, f32)> {
    let point = matrix * NaVector3::new(x, y, 1.0);
    if point.z.abs() < 1e-6 {
        return None;
    }

    let mapped = (point.x / point.z, point.y / point.z);
    (mapped.0.is_finite() && mapped.1.is_finite()).then_some(mapped)
}

/// Where source points (pixels of a `width` × `height` photo) show after the lens
/// corrections and Transform, in the same pixels, as the warp renders them. The coarse
/// rotation, flips, straightening and crop come after this. `None` for a point that shows
/// nowhere: sent off the plane, or past where strong distortion folds back (the lens auto
/// crop cuts that part off), found as a point the warp's own sampling ([`unwarp_point`])
/// does not bring back.
pub fn warp_points(
    params: &GeometryParams,
    width: u32,
    height: u32,
    points: &[(f32, f32)],
) -> Vec<Option<(f32, f32)>> {
    let (forward, ..) = build_transform_matrices(params, width as f32, height as f32);
    let model = WarpModel::new(params, width, height);
    let (w, h) = (f64::from(width), f64::from(height));
    let tolerance = 1e-3 * w.hypot(h);
    points
        .iter()
        .map(|&(x, y)| {
            let (lens_x, lens_y) = model.lens_output_point(x, y);
            let warped = transform_point(&forward, lens_x, lens_y)?;
            let (back_x, back_y) =
                unwarp_point(f64::from(warped.0), f64::from(warped.1), w, h, params);
            let error = (back_x - f64::from(x)).hypot(back_y - f64::from(y));
            (error <= tolerance).then_some(warped)
        })
        .collect()
}

/// [`warp_points`] for the frontend's overlays (Show Focus Point): points as fractions of the
/// photo at `path` in and out, `null` for one that shows nowhere. A version 2 edit gets the
/// photo's lens profile, as its render does.
#[tauri::command]
pub async fn warp_photo_points(
    path: String,
    points: Vec<[f32; 2]>,
    width: u32,
    height: u32,
    js_adjustments: serde_json::Value,
) -> Vec<Option<[f32; 2]>> {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let pixels: Vec<(f32, f32)> = points.iter().map(|[x, y]| (x * w, y * h)).collect();
    let adjustments = crate::lens_correction::with_lens_profile(&path, &js_adjustments);
    warp_points(
        &get_geometry_params_from_json(&adjustments),
        width.max(1),
        height.max(1),
        &pixels,
    )
    .into_iter()
    .map(|point| point.map(|(x, y)| [x / w, y / h]))
    .collect()
}

fn transform_covers_output(matrix: &NaMatrix3<f32>, width: f32, height: f32) -> bool {
    let Some(inverse) = matrix.try_inverse() else {
        return false;
    };
    let max_x = (width - 1.0).max(0.0);
    let max_y = (height - 1.0).max(0.0);

    [(0.0, 0.0), (max_x, 0.0), (max_x, max_y), (0.0, max_y)]
        .into_iter()
        .all(|(x, y)| {
            transform_point(&inverse, x, y).is_some_and(|(source_x, source_y)| {
                source_x >= 0.0 && source_x <= max_x && source_y >= 0.0 && source_y <= max_y
            })
        })
}

pub(crate) fn compute_transform_constrain_scale(
    params: &GeometryParams,
    width: f32,
    height: f32,
) -> f32 {
    let base = build_transform_matrix(params, width, height, 1.0);
    if transform_covers_output(&base, width, height) {
        return 1.0;
    }

    let mut low = 1.0;
    let mut high = 1.25;
    while high < 8.0
        && !transform_covers_output(
            &build_transform_matrix(params, width, height, high),
            width,
            height,
        )
    {
        high *= 1.5;
    }

    if !transform_covers_output(
        &build_transform_matrix(params, width, height, high),
        width,
        height,
    ) {
        return high;
    }

    for _ in 0..24 {
        let mid = (low + high) * 0.5;
        if transform_covers_output(
            &build_transform_matrix(params, width, height, mid),
            width,
            height,
        ) {
            high = mid;
        } else {
            low = mid;
        }
    }

    high * 1.001
}

/// The forward geometry matrix exactly as the warp renders it, with
/// Constrain Crop's zoom when it is on.
pub(crate) fn rendered_transform_matrix(
    params: &GeometryParams,
    width: f32,
    height: f32,
) -> NaMatrix3<f32> {
    let constrain_scale = if params.constrain_crop {
        compute_transform_constrain_scale(params, width, height)
    } else {
        1.0
    };
    build_transform_matrix(params, width, height, constrain_scale)
}

fn build_transform_matrices(
    params: &GeometryParams,
    width: f32,
    height: f32,
) -> (NaMatrix3<f32>, f32, f32, f64) {
    let cx = width / 2.0;
    let cy = height / 2.0;
    let forward = rendered_transform_matrix(params, width, height);
    let half_diagonal =
        ((width as f64 * width as f64 + height as f64 * height as f64).sqrt()) / 2.0;

    (forward, cx, cy, half_diagonal)
}

struct TcaContext<'a> {
    src_raw: &'a [f32],
    src_width: usize,
    src_height: usize,
    cx: f32,
    cy: f32,
}

#[inline(always)]
fn interpolate_pixel_with_tca(
    tca: &TcaContext,
    base_x: f32,
    base_y: f32,
    vr: f32,
    vb: f32,
    pixel_out: &mut [f32],
) {
    let src_raw = tca.src_raw;
    let src_width = tca.src_width;
    let src_height = tca.src_height;
    // The red and blue channels below may still clamp by their sub-pixel
    // TCA shift at the image edge.
    if is_outside_source(base_x, base_y, src_width, src_height) {
        return;
    }
    let cx = tca.cx;
    let cy = tca.cy;
    let gx = base_x;
    let gy = base_y;

    let rx = cx + (base_x - cx) * vr;
    let ry = cy + (base_y - cy) * vr;

    let bx = cx + (base_x - cx) * vb;
    let by = cy + (base_y - cy) * vb;

    let sample_channel = |target_x: f32, target_y: f32, channel_idx: usize| -> f32 {
        if target_x.is_nan() || target_y.is_nan() {
            return 0.0;
        }

        let x_clamped = target_x.clamp(0.0, src_width as f32 - 1.0);
        let y_clamped = target_y.clamp(0.0, src_height as f32 - 1.0);

        let mut x0 = x_clamped.floor() as usize;
        let mut y0 = y_clamped.floor() as usize;

        if x0 >= src_width - 1 {
            x0 = src_width.saturating_sub(2);
        }
        if y0 >= src_height - 1 {
            y0 = src_height.saturating_sub(2);
        }

        let wx = x_clamped - x0 as f32;
        let wy = y_clamped - y0 as f32;
        let one_minus_wx = 1.0 - wx;
        let one_minus_wy = 1.0 - wy;

        let stride = src_width * 3;
        let idx_row0 = y0 * stride;
        let idx_row1 = idx_row0 + stride;

        let idx_p00 = idx_row0 + x0 * 3 + channel_idx;

        unsafe {
            let p00 = *src_raw.get_unchecked(idx_p00);
            let p10 = *src_raw.get_unchecked(idx_p00 + 3);
            let p01 = *src_raw.get_unchecked(idx_row1 + x0 * 3 + channel_idx);
            let p11 = *src_raw.get_unchecked(idx_row1 + x0 * 3 + 3 + channel_idx);

            let top = p00 * one_minus_wx + p10 * wx;
            let bot = p01 * one_minus_wx + p11 * wx;
            top * one_minus_wy + bot * wy
        }
    };

    pixel_out[0] = sample_channel(rx, ry, 0);
    pixel_out[1] = sample_channel(gx, gy, 1);
    pixel_out[2] = sample_channel(bx, by, 2);
}

fn solve_generic_distortion_inv(r_target: f64, k_scaled: f64) -> f64 {
    if k_scaled.abs() < 1e-9 {
        return r_target;
    }

    let mut r = r_target;
    for _ in 0..10 {
        let r2 = r * r;
        let val = k_scaled * r2 * r + r - r_target;
        let slope = 3.0 * k_scaled * r2 + 1.0;

        if slope.abs() < 1e-9 {
            break;
        }
        let delta = val / slope;
        r -= delta;
        if delta.abs() < 1e-6 {
            break;
        }
    }
    r
}

fn compute_lens_auto_crop_scale(params: &GeometryParams, width: f32, height: f32) -> f64 {
    let cx = (width / 2.0) as f64;
    let cy = (height / 2.0) as f64;
    let half_diagonal = (cx * cx + cy * cy).sqrt();
    let max_radius_sq_inv = 1.0 / (cx * cx + cy * cy);

    let lk1 = params.lens_dist_k1 as f64;
    let lk2 = params.lens_dist_k2 as f64;
    let lk3 = params.lens_dist_k3 as f64;
    let lens_dist_amt = (params.lens_distortion_amount as f64) * 2.5;

    let k_distortion = (params.distortion as f64 / 100.0) * 2.5;

    let has_lens_correction = params.lens_distortion_enabled
        && (lk1.abs() > 1e-6 || lk2.abs() > 1e-6 || lk3.abs() > 1e-6);
    let is_ptlens = params.lens_model == 1;

    let sample_points: [(f64, f64); 8] = [
        (cx, 0.0),
        (cx, height as f64),
        (0.0, cy),
        (width as f64, cy),
        (0.0, 0.0),
        (width as f64, 0.0),
        (0.0, height as f64),
        (width as f64, height as f64),
    ];

    let mut max_scale: f64 = 1.0;

    for &(px, py) in &sample_points {
        let dx = px - cx;
        let dy = py - cy;
        let ru = (dx * dx + dy * dy).sqrt();
        if ru < 1e-6 {
            continue;
        }

        let mut mapped_dx = dx;
        let mut mapped_dy = dy;

        if has_lens_correction {
            let ru_norm = ru / half_diagonal;
            let ru_norm2 = ru_norm * ru_norm;

            let rd_norm = if is_ptlens {
                let a = lk1;
                let b = lk2;
                let c = lk3;
                let d = 1.0 - a - b - c;
                ru_norm * (a * ru_norm2 * ru_norm + b * ru_norm2 + c * ru_norm + d)
            } else {
                ru_norm
                    * (1.0
                        + lk1 * ru_norm2
                        + lk2 * (ru_norm2 * ru_norm2)
                        + lk3 * (ru_norm2 * ru_norm2 * ru_norm2))
            };

            let effective_r_norm = ru_norm + (rd_norm - ru_norm) * lens_dist_amt;
            let scale = effective_r_norm / ru_norm;

            mapped_dx *= scale;
            mapped_dy *= scale;
        }

        if k_distortion.abs() > 1e-5 {
            let r2_norm = (mapped_dx * mapped_dx + mapped_dy * mapped_dy) * max_radius_sq_inv;
            let f = 1.0 + k_distortion * r2_norm;
            mapped_dx *= f;
            mapped_dy *= f;
        }

        let mapped_ru = (mapped_dx * mapped_dx + mapped_dy * mapped_dy).sqrt();
        let scale = mapped_ru / ru;

        if scale > max_scale {
            max_scale = scale;
        }
    }

    if max_scale > 1.0 {
        max_scale * 1.002
    } else {
        max_scale
    }
}

/// What the geometry warp of an image of one size computes before its pixels (upstream
/// `15a9ff2e`): the inverse matrix, the lens terms and which corrections apply. The CPU warp
/// (`warp_image_geometry`) and the GPU one (`render_source`'s `tf_warp`) both start from it.
/// A version 1 edit uses the fields below `v2`'s, unchanged since before the lens rework; a
/// version 2 edit `v2` (its `lens_k`, `vr`, `vb`, `vignette_k` and amounts are unused).
#[derive(Clone, Copy)]
pub(crate) struct WarpModel {
    pub inverse: NaMatrix3<f32>,
    pub cx: f32,
    pub cy: f32,
    pub half_diagonal: f64,
    pub max_radius_sq_inv: f64,
    pub k_distortion: f64,
    pub lens_k: [f64; 3],
    pub lens_amount: f64,
    pub has_lens_correction: bool,
    pub is_ptlens: bool,
    pub auto_crop_scale: f32,
    pub vr: f32,
    pub vb: f32,
    pub has_tca: bool,
    pub vignette_k: [f64; 3],
    pub vignette_amount: f64,
    pub has_vignetting: bool,
    pub v2: Option<LensWarp>,
}

/// The version 2 lens terms (upstream `f9d95eaa`): the manual distortion, then the profile,
/// as one radial factor; TCA scaling red and blue per radius; vignetting at the profile's
/// radius scale. Radii are in pixels times the scales.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LensWarp {
    /// The distortion polynomial divided by its linear term (and the amount applied), in the
    /// radius times `lens_scale`.
    pub lens_k: [f64; 6],
    pub lens_scale: f64,
    /// `[v, c, b]` per channel for `v + c·r + b·r²`, amount applied.
    pub tca_red: [f64; 3],
    pub tca_blue: [f64; 3],
    pub tca_scale: f64,
    pub vignette_k: [f64; 3],
    pub vignette_scale: f64,
    /// The amount of the vignetting terms and of the gain map.
    pub vignette_amount: f64,
    /// A DNG's own vignetting, sampled at each pixel's source (`GainMap::apply`).
    pub gain_map: Option<GainMapKey>,
}

impl LensWarp {
    /// Red and blue's source scales about the centre at offset `(dx, dy)` from it.
    fn tca_scales(&self, dx: f64, dy: f64) -> (f32, f32) {
        let r = dx.hypot(dy) * self.tca_scale;
        let scale = |[v, c, b]: [f64; 3]| (v + r * (c + r * b)) as f32;
        (scale(self.tca_red), scale(self.tca_blue))
    }

    /// The vignetting correction's gain at offset `(dx, dy)` from the centre.
    fn vignette_gain(&self, dx: f64, dy: f64) -> f32 {
        let r = dx.hypot(dy) * self.vignette_scale;
        let r2 = r * r;
        let [k1, k2, k3] = self.vignette_k;
        let falloff = 1.0 + r2 * (k1 + r2 * (k2 + r2 * k3));
        if falloff > 1e-6 {
            (1.0 + (1.0 / falloff - 1.0) * self.vignette_amount) as f32
        } else {
            1.0
        }
    }
}

impl WarpModel {
    pub fn new(params: &GeometryParams, width: u32, height: u32) -> Self {
        match params.lens_version {
            LensCorrectionVersion::V1 => Self::v1(params, width, height),
            LensCorrectionVersion::V2 => Self::v2(params, width, height),
        }
    }

    fn v2(params: &GeometryParams, width: u32, height: u32) -> Self {
        let (forward, cx, cy, half_diagonal) =
            build_transform_matrices(params, width as f32, height as f32);
        let inverse = forward.try_inverse().unwrap_or(NaMatrix3::identity());
        let radial_scale = params.lens.map_or(0.0, |l| l.distortion_scale) / half_diagonal;

        // Divided by the linear term, the polynomial maps the centre's neighbourhood 1:1; the
        // uniform scale it leaves out only resizes the corrected image (upstream).
        let amount = params.lens_distortion_amount as f64;
        let (lens_k, lens_scale) = params.lens_distortion().map_or(([0.0; 6], 0.0), |c| {
            (
                std::array::from_fn(|i| c[i + 1] / c[0] * amount),
                radial_scale / c[0],
            )
        });

        let tca_amount = params.lens_tca_amount as f64;
        let tca_channel =
            |v: f64, c: f64, b: f64| [1.0 + (v - 1.0) * tca_amount, c * tca_amount, b * tca_amount];
        let (tca_red, tca_blue) = params
            .lens_tca()
            .map_or(([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]), |t| {
                (tca_channel(t[0], t[2], t[4]), tca_channel(t[1], t[3], t[5]))
            });

        let lens = LensWarp {
            lens_k,
            lens_scale,
            tca_red,
            tca_blue,
            tca_scale: radial_scale,
            vignette_k: params.lens_vignetting().copied().unwrap_or_default(),
            vignette_scale: params.lens.map_or(0.0, |l| l.vignetting_scale) / half_diagonal,
            vignette_amount: params.lens_vignette_amount as f64,
            gain_map: params.lens_gain_map(),
        };
        let mut model = Self {
            inverse,
            cx,
            cy,
            half_diagonal,
            max_radius_sq_inv: 1.0 / (half_diagonal * half_diagonal),
            k_distortion: (params.distortion as f64 / 100.0) * 2.5,
            lens_k: [0.0; 3],
            lens_amount: 0.0,
            has_lens_correction: params.lens_distortion().is_some(),
            is_ptlens: false,
            auto_crop_scale: 1.0,
            vr: 1.0,
            vb: 1.0,
            has_tca: params.lens_tca().is_some(),
            vignette_k: [0.0; 3],
            vignette_amount: 0.0,
            has_vignetting: params.lens_vignetting().is_some(),
            v2: Some(lens),
        };
        model.auto_crop_scale = model.v2_auto_crop_scale(&lens);
        model
    }

    /// Version 2: the source radius over the output radius at `radius` pixels from the centre
    /// (after the auto crop), manual distortion first, then the profile.
    fn v2_radial_factor(&self, lens: &LensWarp, radius: f64) -> f64 {
        let user = 1.0 + self.k_distortion * radius * radius * self.max_radius_sq_inv;
        let r = radius * user * lens.lens_scale;
        let [k1, k2, k3, k4, k5, k6] = lens.lens_k;
        user * (1.0 + r * (k1 + r * (k2 + r * (k3 + r * (k4 + r * (k5 + r * k6))))))
    }

    /// Version 2's exact auto crop: the smallest zoom that keeps every border point's source
    /// inside the image, found from the mapped radius along the half diagonal.
    fn v2_auto_crop_scale(&self, lens: &LensWarp) -> f32 {
        if !self.has_lens_correction && self.k_distortion.abs() <= 1e-5 {
            return 1.0;
        }
        const RADIUS_STEPS: usize = 512;
        const BORDER_SAMPLES: usize = 64;

        let (cx, cy) = (self.cx as f64, self.cy as f64);
        let half_diagonal = cx.hypot(cy);
        let mut furthest = 0.0f64;
        let reach: Vec<(f64, f64)> = (0..=RADIUS_STEPS)
            .map(|i| {
                let radius = half_diagonal * i as f64 / RADIUS_STEPS as f64;
                furthest = furthest.max(radius * self.v2_radial_factor(lens, radius));
                (radius, furthest)
            })
            .collect();

        let shortest = cx.min(cy);
        let scale = (0..=BORDER_SAMPLES)
            .filter_map(|j| {
                let border =
                    shortest + (half_diagonal - shortest) * j as f64 / BORDER_SAMPLES as f64;
                let i = reach.partition_point(|&(_, source)| source < border);
                let ((r0, s0), (r1, s1)) = (*reach.get(i.checked_sub(1)?)?, *reach.get(i)?);
                Some(border / (r0 + (border - s0) / (s1 - s0) * (r1 - r0)))
            })
            .fold(1.0f64, f64::max);

        if scale > 1.0 {
            (scale * 1.002) as f32
        } else {
            1.0
        }
    }

    /// Version 2: the source of the warped point `(x, y)` (before the perspective matrix's
    /// inverse is applied, i.e. in the matrix's output space).
    fn v2_source_point(&self, lens: &LensWarp, x: f64, y: f64) -> (f64, f64) {
        let (cx, cy) = (self.cx as f64, self.cy as f64);
        let crop = self.auto_crop_scale as f64;
        let (dx, dy) = ((x - cx) / crop, (y - cy) / crop);
        let factor = self.v2_radial_factor(lens, dx.hypot(dy));
        (cx + dx * factor, cy + dy * factor)
    }

    /// Version 2: where the source point `(x, y)` lands, the inverse of `v2_source_point`
    /// (Newton's method on the radius).
    fn v2_output_point(&self, lens: &LensWarp, x: f64, y: f64) -> (f64, f64) {
        let (cx, cy) = (self.cx as f64, self.cy as f64);
        let (dx, dy) = (x - cx, y - cy);
        let source_radius = dx.hypot(dy);
        let mapped = |r: f64| r * self.v2_radial_factor(lens, r);
        let mut radius = source_radius;
        for _ in 0..20 {
            let h = (radius.abs() * 1e-4).max(1e-3);
            let slope = (mapped(radius + h) - mapped(radius - h)) / (2.0 * h);
            if slope.abs() < 1e-9 {
                break;
            }
            let step = (mapped(radius) - source_radius) / slope;
            radius -= step;
            if step.abs() < 1e-4 {
                break;
            }
        }
        let scale = if source_radius > 1e-6 {
            radius / source_radius
        } else {
            1.0
        } * self.auto_crop_scale as f64;
        (cx + dx * scale, cy + dy * scale)
    }

    /// Where the source point `(x, y)` lands before the perspective matrix: manual
    /// distortion and the lens profile undone, then the auto crop. The inverse of the warp's
    /// sampling, used per pixel by `unwarp_image_geometry` and for single points by
    /// `warp_points`.
    pub(crate) fn lens_output_point(&self, x: f32, y: f32) -> (f32, f32) {
        if let Some(lens) = &self.v2 {
            let (x, y) = self.v2_output_point(lens, x as f64, y as f64);
            return (x as f32, y as f32);
        }
        let (cx, cy) = (self.cx, self.cy);
        let (mut current_x, mut current_y) = (x, y);

        if self.k_distortion.abs() > 1e-5 {
            let dx = (current_x - cx) as f64;
            let dy = (current_y - cy) as f64;
            let r_distorted = (dx * dx + dy * dy).sqrt();

            if r_distorted > 1e-6 {
                let k_effective = self.k_distortion * self.max_radius_sq_inv;
                let r_straight = solve_generic_distortion_inv(r_distorted, k_effective);

                let scale = r_straight / r_distorted;
                current_x = cx + (dx * scale) as f32;
                current_y = cy + (dy * scale) as f32;
            }
        }

        if self.has_lens_correction {
            let [lk1, lk2, lk3] = self.lens_k;
            let hd = self.half_diagonal;
            let dx = (current_x - cx) as f64;
            let dy = (current_y - cy) as f64;
            let rd = (dx * dx + dy * dy).sqrt();

            if rd > 1e-6 {
                let mut ru = rd;

                for _ in 0..8 {
                    let ru_norm = ru / hd;
                    let ru_norm2 = ru_norm * ru_norm;

                    let (f_val, f_prime) = if self.is_ptlens {
                        let a = lk1;
                        let b = lk2;
                        let c = lk3;
                        let d = 1.0 - a - b - c;
                        let poly = a * ru_norm2 * ru_norm + b * ru_norm2 + c * ru_norm + d;

                        let val = ru * poly;
                        let prime = 4.0 * a * ru_norm2 * ru_norm
                            + 3.0 * b * ru_norm2
                            + 2.0 * c * ru_norm
                            + d;
                        (val, prime)
                    } else {
                        let poly = 1.0
                            + lk1 * ru_norm2
                            + lk2 * (ru_norm2 * ru_norm2)
                            + lk3 * (ru_norm2 * ru_norm2 * ru_norm2);
                        let val = ru * poly;
                        let poly_prime = 2.0 * lk1 * ru_norm
                            + 4.0 * lk2 * ru_norm2 * ru_norm
                            + 6.0 * lk3 * (ru_norm2 * ru_norm2) * ru_norm;
                        let prime = poly + ru_norm * poly_prime;
                        (val, prime)
                    };

                    let g_val = ru + (f_val - ru) * self.lens_amount - rd;
                    let g_prime = 1.0 + (f_prime - 1.0) * self.lens_amount;

                    if g_prime.abs() < 1e-7 {
                        break;
                    }
                    let delta = g_val / g_prime;
                    ru -= delta;
                    if delta.abs() < 1e-4 {
                        break;
                    }
                }

                let scale = ru / rd;
                current_x = cx + (dx * scale) as f32;
                current_y = cy + (dy * scale) as f32;
            }
        }

        if self.auto_crop_scale > 1.0 {
            current_x = cx + (current_x - cx) * self.auto_crop_scale;
            current_y = cy + (current_y - cy) * self.auto_crop_scale;
        }
        (current_x, current_y)
    }

    fn v1(params: &GeometryParams, width: u32, height: u32) -> Self {
        let (forward_transform, cx, cy, half_diagonal) =
            build_transform_matrices(params, width as f32, height as f32);
        let inverse = forward_transform
            .try_inverse()
            .unwrap_or(NaMatrix3::identity());

        let k_distortion = (params.distortion as f64 / 100.0) * 2.5;
        let lens_k = [
            params.lens_dist_k1 as f64,
            params.lens_dist_k2 as f64,
            params.lens_dist_k3 as f64,
        ];
        let has_lens_correction =
            params.lens_distortion_enabled && lens_k.iter().any(|k| k.abs() > 1e-6);

        let auto_crop_scale = if has_lens_correction || k_distortion.abs() > 1e-5 {
            compute_lens_auto_crop_scale(params, width as f32, height as f32) as f32
        } else {
            1.0
        };

        let tca_scale = |v: f32| {
            if (v - 1.0).abs() > 1e-5 {
                v + (1.0 - v) * (1.0 - params.lens_tca_amount)
            } else {
                1.0
            }
        };
        let vr = tca_scale(params.tca_vr);
        let vb = tca_scale(params.tca_vb);

        let vignette_k = [
            params.vig_k1 as f64,
            params.vig_k2 as f64,
            params.vig_k3 as f64,
        ];
        let vignette_amount = (params.lens_vignette_amount as f64) * 0.8;

        Self {
            inverse,
            cx,
            cy,
            half_diagonal,
            max_radius_sq_inv: 1.0 / ((cx * cx + cy * cy) as f64),
            k_distortion,
            lens_k,
            lens_amount: (params.lens_distortion_amount as f64) * 2.5,
            has_lens_correction,
            is_ptlens: params.lens_model == 1,
            auto_crop_scale,
            vr,
            vb,
            has_tca: params.lens_tca_enabled
                && ((vr - 1.0).abs() > 1e-5 || (vb - 1.0).abs() > 1e-5),
            vignette_k,
            vignette_amount,
            has_vignetting: params.lens_vignette_enabled
                && vignette_k.iter().any(|k| k.abs() > 1e-6)
                && vignette_amount > 0.01,
            v2: None,
        }
    }
}

pub fn warp_image_geometry(image: &DynamicImage, params: GeometryParams) -> DynamicImage {
    let src_img = image.to_rgb32f();
    let (width, height) = src_img.dimensions();
    let mut out_buffer = vec![0.0f32; (width * height * 3) as usize];

    let model = WarpModel::new(&params, width, height);
    let WarpModel {
        inverse: inv,
        cx,
        cy,
        half_diagonal: hd,
        max_radius_sq_inv,
        k_distortion,
        lens_k: [lk1, lk2, lk3],
        lens_amount: lens_dist_amt,
        has_lens_correction,
        is_ptlens,
        auto_crop_scale,
        vr,
        vb,
        has_tca,
        vignette_k: [vk1, vk2, vk3],
        vignette_amount: lens_vig_amt,
        has_vignetting,
        v2,
    } = model;

    let step_vec_x = NaVector3::new(inv[(0, 0)], inv[(1, 0)], inv[(2, 0)]);
    let step_vec_y = NaVector3::new(inv[(0, 1)], inv[(1, 1)], inv[(2, 1)]);
    let origin_vec = NaVector3::new(inv[(0, 2)], inv[(1, 2)], inv[(2, 2)]);

    let gain_map = v2
        .and_then(|lens| lens.gain_map)
        .and_then(crate::lens_correction::gain_map);
    let src_raw = src_img.as_raw();
    let width_usize = width as usize;
    let height_usize = height as usize;
    let tca_ctx = TcaContext {
        src_raw,
        src_width: width_usize,
        src_height: height_usize,
        cx,
        cy,
    };

    out_buffer
        .par_chunks_exact_mut(width_usize * 3)
        .enumerate()
        .for_each(|(y, row_pixel_data)| {
            let row_vec = step_vec_y * y as f32 + origin_vec;

            for (x, pixel) in row_pixel_data.chunks_exact_mut(3).enumerate() {
                // Each source evaluated directly, as `tf_warp` does: stepping it along the row
                // in f32 drifted by up to 0.02 px across 640 px (owner's GPU run, 2026-11-17).
                let current_vec = step_vec_x * x as f32 + row_vec;
                if current_vec.z.abs() > 1e-6 {
                    let inv_z = 1.0 / current_vec.z;
                    let mut src_x = current_vec.x * inv_z;
                    let mut src_y = current_vec.y * inv_z;

                    if let Some(lens) = &v2 {
                        let (x, y) = model.v2_source_point(lens, src_x as f64, src_y as f64);
                        let (dx, dy) = (x - cx as f64, y - cy as f64);
                        let (src_x, src_y) = (x as f32, y as f32);
                        if has_tca {
                            let (red, blue) = lens.tca_scales(dx, dy);
                            interpolate_pixel_with_tca(&tca_ctx, src_x, src_y, red, blue, pixel);
                        } else {
                            interpolate_pixel(
                                src_raw,
                                width_usize,
                                height_usize,
                                src_x,
                                src_y,
                                pixel,
                            );
                        }
                        if has_vignetting {
                            let gain = lens.vignette_gain(dx, dy);
                            pixel.iter_mut().for_each(|c| *c *= gain);
                        }
                        if let Some(map) = &gain_map {
                            map.apply(
                                pixel,
                                (src_x + 0.5) / width as f32,
                                (src_y + 0.5) / height as f32,
                                lens.vignette_amount as f32,
                            );
                        }
                        continue;
                    }

                    if auto_crop_scale > 1.0 {
                        src_x = cx + (src_x - cx) / auto_crop_scale;
                        src_y = cy + (src_y - cy) / auto_crop_scale;
                    }

                    if has_lens_correction {
                        let dx = (src_x - cx) as f64;
                        let dy = (src_y - cy) as f64;
                        let ru = (dx * dx + dy * dy).sqrt();

                        if ru > 1e-6 {
                            let ru_norm = ru / hd;
                            let ru_norm2 = ru_norm * ru_norm;

                            let rd_norm = if is_ptlens {
                                let a = lk1;
                                let b = lk2;
                                let c = lk3;
                                let d = 1.0 - a - b - c;
                                ru_norm * (a * ru_norm2 * ru_norm + b * ru_norm2 + c * ru_norm + d)
                            } else {
                                ru_norm
                                    * (1.0
                                        + lk1 * ru_norm2
                                        + lk2 * (ru_norm2 * ru_norm2)
                                        + lk3 * (ru_norm2 * ru_norm2 * ru_norm2))
                            };

                            let effective_r_norm = ru_norm + (rd_norm - ru_norm) * lens_dist_amt;
                            let scale = effective_r_norm / ru_norm;

                            src_x = cx + (dx * scale) as f32;
                            src_y = cy + (dy * scale) as f32;
                        }
                    }

                    if k_distortion.abs() > 1e-5 {
                        let dx = (src_x - cx) as f64;
                        let dy = (src_y - cy) as f64;
                        let r2_norm = (dx * dx + dy * dy) * max_radius_sq_inv;
                        let f = 1.0 + k_distortion * r2_norm;

                        src_x = cx + (dx * f) as f32;
                        src_y = cy + (dy * f) as f32;
                    }

                    if has_tca {
                        interpolate_pixel_with_tca(&tca_ctx, src_x, src_y, vr, vb, pixel);
                    } else {
                        interpolate_pixel(src_raw, width_usize, height_usize, src_x, src_y, pixel);
                    }

                    if has_vignetting {
                        let dx = (src_x - cx) as f64;
                        let dy = (src_y - cy) as f64;
                        let ru = (dx * dx + dy * dy).sqrt();
                        let ru_norm = ru / hd;
                        let ru_norm2 = ru_norm * ru_norm;

                        let v_factor = 1.0
                            + vk1 * ru_norm2
                            + vk2 * (ru_norm2 * ru_norm2)
                            + vk3 * (ru_norm2 * ru_norm2 * ru_norm2);

                        if v_factor > 1e-6 {
                            let correction_gain = 1.0 / v_factor;
                            let final_gain = 1.0 + (correction_gain - 1.0) * lens_vig_amt;

                            pixel[0] *= final_gain as f32;
                            pixel[1] *= final_gain as f32;
                            pixel[2] *= final_gain as f32;
                        }
                    }
                }
            }
        });

    let out_img = Rgb32FImage::from_vec(width, height, out_buffer).unwrap();
    DynamicImage::ImageRgb32F(out_img)
}

pub fn unwarp_image_geometry(warped_image: &DynamicImage, params: GeometryParams) -> DynamicImage {
    let src_img = warped_image.to_rgb32f();
    let (width, height) = src_img.dimensions();
    let mut out_buffer = vec![0.0f32; (width * height * 3) as usize];

    let (forward_transform, ..) = build_transform_matrices(&params, width as f32, height as f32);
    let model = WarpModel::new(&params, width, height);

    let src_raw = src_img.as_raw();
    let width_usize = width as usize;
    let height_usize = height as usize;

    out_buffer
        .par_chunks_exact_mut(width_usize * 3)
        .enumerate()
        .for_each(|(y, row_pixel_data)| {
            let y_f = y as f32;

            for (x, pixel) in row_pixel_data.chunks_exact_mut(3).enumerate() {
                let (current_x, current_y) = model.lens_output_point(x as f32, y_f);
                let target_vec = forward_transform * NaVector3::new(current_x, current_y, 1.0);

                if target_vec.z.abs() > 1e-6 {
                    let inv_z = 1.0 / target_vec.z;

                    let src_x = target_vec.x * inv_z;
                    let src_y = target_vec.y * inv_z;

                    interpolate_pixel(src_raw, width_usize, height_usize, src_x, src_y, pixel);
                }
            }
        });

    let out_img = Rgb32FImage::from_vec(width, height, out_buffer).unwrap();
    DynamicImage::ImageRgb32F(out_img)
}

pub fn inverse_transform_mask(
    mask: image::GrayImage,
    adjustments: &serde_json::Value,
) -> image::GrayImage {
    let rotation_degrees = adjustments
        .get("rotation")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as f32;
    let mask_dyn = image::DynamicImage::ImageLuma8(mask);

    let unrotated_fine = if rotation_degrees.abs() > 1e-5 {
        crate::image_processing::apply_rotation(mask_dyn, -rotation_degrees).into_owned()
    } else {
        mask_dyn
    };

    let flip_h = adjustments
        .get("flipHorizontal")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let flip_v = adjustments
        .get("flipVertical")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let flipped = apply_flip(unrotated_fine, flip_h, flip_v).into_owned();

    let steps = adjustments
        .get("orientationSteps")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u8;
    let inverse_steps = (4 - (steps % 4)) % 4;
    let unrotated_coarse = apply_coarse_rotation(flipped, inverse_steps).into_owned();

    let unwarped = apply_unwarp_geometry(unrotated_coarse, adjustments).into_owned();

    unwarped.into_luma8()
}

pub fn inverse_transform_point(
    mut x: f64,
    mut y: f64,
    mut curr_w: f64,
    mut curr_h: f64,
    adjustments: &serde_json::Value,
) -> (f64, f64) {
    let rotation_degrees = adjustments
        .get("rotation")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if rotation_degrees.abs() > 1e-5 {
        let cx = curr_w / 2.0;
        let cy = curr_h / 2.0;
        let theta_rad = -rotation_degrees * std::f64::consts::PI / 180.0;
        let cos_t = theta_rad.cos();
        let sin_t = theta_rad.sin();

        let dx = x - cx;
        let dy = y - cy;
        x = cx + dx * cos_t - dy * sin_t;
        y = cy + dx * sin_t + dy * cos_t;
    }

    let flip_h = adjustments
        .get("flipHorizontal")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let flip_v = adjustments
        .get("flipVertical")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if flip_h {
        x = curr_w - x;
    }
    if flip_v {
        y = curr_h - y;
    }

    let steps = adjustments
        .get("orientationSteps")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u8;
    let inverse_steps = (4 - (steps % 4)) % 4;
    for _ in 0..inverse_steps {
        let new_x = curr_h - y;
        let new_y = x;
        x = new_x;
        y = new_y;
        std::mem::swap(&mut curr_w, &mut curr_h);
    }

    unwarp_point(
        x,
        y,
        curr_w,
        curr_h,
        &get_geometry_params_from_json(adjustments),
    )
}

/// The source of the warped point `(x, y)` (pixels of a `curr_w` × `curr_h` photo), as the
/// warp samples it: the perspective matrix's inverse, then the auto crop, the lens profile
/// and manual distortion. The inverse of [`warp_points`].
pub fn unwarp_point(
    x: f64,
    y: f64,
    curr_w: f64,
    curr_h: f64,
    params: &GeometryParams,
) -> (f64, f64) {
    let width = curr_w as f32;
    let height = curr_h as f32;

    let (forward_transform, cx_f32, cy_f32, hd) = build_transform_matrices(params, width, height);
    let cx = cx_f32 as f64;
    let cy = cy_f32 as f64;
    let inv = forward_transform
        .try_inverse()
        .unwrap_or(nalgebra::Matrix3::identity());

    let vec = inv * nalgebra::Vector3::new(x as f32, y as f32, 1.0);
    if vec.z.abs() > 1e-6 {
        let inv_z = 1.0 / (vec.z as f64);
        let mut src_x = (vec.x as f64) * inv_z;
        let mut src_y = (vec.y as f64) * inv_z;

        if params.lens_version == LensCorrectionVersion::V2 {
            let model = WarpModel::new(params, curr_w as u32, curr_h as u32);
            if let Some(lens) = &model.v2 {
                return model.v2_source_point(lens, src_x, src_y);
            }
        }

        let k_distortion = (params.distortion as f64 / 100.0) * 2.5;
        let lk1 = params.lens_dist_k1 as f64;
        let lk2 = params.lens_dist_k2 as f64;
        let lk3 = params.lens_dist_k3 as f64;
        let lens_dist_amt = (params.lens_distortion_amount as f64) * 2.5;

        let has_lens_correction = params.lens_distortion_enabled
            && (lk1.abs() > 1e-6 || lk2.abs() > 1e-6 || lk3.abs() > 1e-6);
        let is_ptlens = params.lens_model == 1;

        let auto_crop_scale = if has_lens_correction || k_distortion.abs() > 1e-5 {
            compute_lens_auto_crop_scale(params, width, height)
        } else {
            1.0
        };

        if auto_crop_scale > 1.0 {
            src_x = cx + (src_x - cx) / auto_crop_scale;
            src_y = cy + (src_y - cy) / auto_crop_scale;
        }

        if has_lens_correction {
            let dx = src_x - cx;
            let dy = src_y - cy;
            let ru = (dx * dx + dy * dy).sqrt();

            if ru > 1e-6 {
                let ru_norm = ru / hd;
                let ru_norm2 = ru_norm * ru_norm;

                let rd_norm = if is_ptlens {
                    let a = lk1;
                    let b = lk2;
                    let c = lk3;
                    let d = 1.0 - a - b - c;
                    ru_norm * (a * ru_norm2 * ru_norm + b * ru_norm2 + c * ru_norm + d)
                } else {
                    ru_norm
                        * (1.0
                            + lk1 * ru_norm2
                            + lk2 * (ru_norm2 * ru_norm2)
                            + lk3 * (ru_norm2 * ru_norm2 * ru_norm2))
                };

                let effective_r_norm = ru_norm + (rd_norm - ru_norm) * lens_dist_amt;
                let scale = effective_r_norm / ru_norm;

                src_x = cx + (dx * scale);
                src_y = cy + (dy * scale);
            }
        }

        if k_distortion.abs() > 1e-5 {
            let max_radius_sq_inv = 1.0 / (cx * cx + cy * cy);
            let dx = src_x - cx;
            let dy = src_y - cy;
            let r2_norm = (dx * dx + dy * dy) * max_radius_sq_inv;
            let f = 1.0 + k_distortion * r2_norm;

            src_x = cx + (dx * f);
            src_y = cy + (dy * f);
        }

        return (src_x, src_y);
    }

    (x, y)
}

pub fn apply_cpu_default_raw_processing(image: &mut DynamicImage) {
    *image = cpu_default_raw_processed(image);
}

/// The default RAW curve applied to a new copy, so a shared image need not be cloned first.
fn cpu_default_raw_processed(image: &DynamicImage) -> DynamicImage {
    let mut f32_image = image.to_rgb32f();

    const GAMMA: f32 = 2.38;
    const INV_GAMMA: f32 = 1.0 / GAMMA;
    const CONTRAST: f32 = 1.28;

    f32_image.par_chunks_mut(3).for_each(|pixel_chunk| {
        // Values below black (read noise, upstream `798e846a`) have no gamma.
        let r_gamma = pixel_chunk[0].max(0.0).powf(INV_GAMMA);
        let g_gamma = pixel_chunk[1].max(0.0).powf(INV_GAMMA);
        let b_gamma = pixel_chunk[2].max(0.0).powf(INV_GAMMA);

        let r_contrast = (r_gamma - 0.5) * CONTRAST + 0.5;
        let g_contrast = (g_gamma - 0.5) * CONTRAST + 0.5;
        let b_contrast = (b_gamma - 0.5) * CONTRAST + 0.5;

        pixel_chunk[0] = r_contrast.clamp(0.0, 1.0);
        pixel_chunk[1] = g_contrast.clamp(0.0, 1.0);
        pixel_chunk[2] = b_contrast.clamp(0.0, 1.0);
    });

    DynamicImage::ImageRgb32F(f32_image)
}

pub fn build_full_source_image(base_image: &DynamicImage, is_raw: bool) -> Cow<'_, DynamicImage> {
    if is_raw {
        Cow::Owned(cpu_default_raw_processed(base_image))
    } else {
        Cow::Borrowed(base_image)
    }
}

pub fn apply_srgb_to_linear(mut image: DynamicImage) -> DynamicImage {
    let to_linear = |x: f32| -> f32 {
        let x = x.max(0.0);
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };

    match &mut image {
        DynamicImage::ImageRgb32F(img) => {
            img.as_mut().par_iter_mut().for_each(|c| *c = to_linear(*c));
        }
        DynamicImage::ImageRgba32F(img) => {
            img.par_chunks_mut(4).for_each(|p| {
                p[0] = to_linear(p[0]);
                p[1] = to_linear(p[1]);
                p[2] = to_linear(p[2]);
            });
        }
        _ => {}
    }
    image
}

pub fn apply_linear_to_srgb(mut image: DynamicImage) -> DynamicImage {
    let to_srgb = |x: f32| -> f32 {
        let x = x.max(0.0);
        if x <= 0.0031308 {
            x * 12.92
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };

    match &mut image {
        DynamicImage::ImageRgb32F(img) => {
            img.as_mut().par_iter_mut().for_each(|c| *c = to_srgb(*c));
        }
        DynamicImage::ImageRgba32F(img) => {
            img.par_chunks_mut(4).for_each(|p| {
                p[0] = to_srgb(p[0]);
                p[1] = to_srgb(p[1]);
                p[2] = to_srgb(p[2]);
            });
        }
        _ => {}
    }
    image
}

pub fn apply_orientation(image: DynamicImage, orientation: Orientation) -> DynamicImage {
    match orientation {
        Orientation::Normal => image,
        Orientation::HorizontalFlip => image.fliph(),
        Orientation::Rotate180 => image.rotate180(),
        Orientation::VerticalFlip => image.flipv(),
        Orientation::Transpose => image.rotate90().fliph(),
        Orientation::Rotate90 => image.rotate90(),
        Orientation::Transverse => image.rotate270().fliph(),
        Orientation::Rotate270 => image.rotate270(),
    }
}

pub fn apply_geometry_warp<'a>(
    image: impl IntoCowImage<'a>,
    adjustments: &serde_json::Value,
) -> Cow<'a, DynamicImage> {
    let image = image.into_cow();
    let params = get_geometry_params_from_json(adjustments);
    if !is_geometry_identity(&params) {
        Cow::Owned(warp_image_geometry(image.as_ref(), params))
    } else {
        image
    }
}

pub fn apply_unwarp_geometry<'a>(
    image: impl IntoCowImage<'a>,
    adjustments: &serde_json::Value,
) -> Cow<'a, DynamicImage> {
    let image = image.into_cow();
    let params = get_geometry_params_from_json(adjustments);
    if !is_geometry_identity(&params) {
        Cow::Owned(unwarp_image_geometry(image.as_ref(), params))
    } else {
        image
    }
}

pub fn apply_coarse_rotation<'a>(
    image: impl IntoCowImage<'a>,
    orientation_steps: u8,
) -> Cow<'a, DynamicImage> {
    let image = image.into_cow();
    match orientation_steps {
        1 => Cow::Owned(image.rotate90()),
        2 => Cow::Owned(image.rotate180()),
        3 => Cow::Owned(image.rotate270()),
        _ => image,
    }
}

pub fn apply_rotation<'a>(
    image: impl IntoCowImage<'a>,
    rotation_degrees: f32,
) -> Cow<'a, DynamicImage> {
    let image = image.into_cow();
    if rotation_degrees % 360.0 == 0.0 {
        return image;
    }

    let rgba_image = image.to_rgba32f();
    let rotated = rotate_about_center(
        &rgba_image,
        rotation_degrees * PI / 180.0,
        Interpolation::Bilinear,
        Border::Constant(Rgba([0.0f32, 0.0, 0.0, 0.0])),
    );

    Cow::Owned(DynamicImage::ImageRgba32F(rotated))
}

/// The pixel rectangle `(x, y, width, height)` `crop` keeps of an image of `(img_w, img_h)`:
/// rounded to whole pixels and clipped to the image; `None` when it keeps nothing.
pub fn crop_rect(crop: &Crop, (img_w, img_h): (u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let x = crop.x.round() as u32;
    let y = crop.y.round() as u32;
    let width = crop.width.round() as u32;
    let height = crop.height.round() as u32;
    if width == 0 || height == 0 || x >= img_w || y >= img_h {
        return None;
    }
    Some((x, y, (img_w - x).min(width), (img_h - y).min(height)))
}

pub fn apply_flip<'a>(
    image: impl IntoCowImage<'a>,
    horizontal: bool,
    vertical: bool,
) -> Cow<'a, DynamicImage> {
    let image = image.into_cow();
    if !horizontal && !vertical {
        return image;
    }

    let mut img = image.into_owned();
    if horizontal {
        img = img.fliph();
    }
    if vertical {
        img = img.flipv();
    }
    Cow::Owned(img)
}

pub fn is_geometry_identity(params: &GeometryParams) -> bool {
    let lens_identity = match params.lens_version {
        LensCorrectionVersion::V1 => is_v1_lens_identity(params),
        LensCorrectionVersion::V2 => {
            params.lens_distortion().is_none()
                && params.lens_tca().is_none()
                && params.lens_vignetting().is_none()
                && params.lens_gain_map().is_none()
        }
    };

    params.distortion == 0.0
        && params.vertical == 0.0
        && params.horizontal == 0.0
        && params.rotate == 0.0
        && params.aspect == 0.0
        && params.scale == 100.0
        && params.x_offset == 0.0
        && params.y_offset == 0.0
        && !params.guided_perspective.is_active()
        && lens_identity
}

fn is_v1_lens_identity(params: &GeometryParams) -> bool {
    let dist_identity = !params.lens_distortion_enabled
        || ((params.lens_distortion_amount - 1.0).abs() < 1e-4
            && params.lens_dist_k1.abs() < 1e-6
            && params.lens_dist_k2.abs() < 1e-6
            && params.lens_dist_k3.abs() < 1e-6);

    let tca_identity = !params.lens_tca_enabled
        || ((params.lens_tca_amount - 1.0).abs() < 1e-4
            && (params.tca_vr - 1.0).abs() < 1e-6
            && (params.tca_vb - 1.0).abs() < 1e-6);

    let vig_identity = !params.lens_vignette_enabled
        || ((params.lens_vignette_amount - 1.0).abs() < 1e-4
            && params.vig_k1.abs() < 1e-6
            && params.vig_k2.abs() < 1e-6
            && params.vig_k3.abs() < 1e-6);

    dist_identity && tca_identity && vig_identity
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AutoAdjustmentResults {
    pub exposure: f64,
    pub brightness: f64,
    pub contrast: f64,
    pub highlights: f64,
    pub shadows: f64,
    pub vibrancy: f64,
    pub vignette_amount: f64,
    pub temperature: f64,
    pub tint: f64,
    pub dehaze: f64,
    pub clarity: f64,
    pub centre: f64,
    pub blacks: f64,
    pub whites: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct Point {
    x: f32,
    y: f32,
    _pad1: f32,
    _pad2: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct HslColor {
    hue: f32,
    saturation: f32,
    luminance: f32,
    /// The B&W Mix of this colour band, −1 to 1 (`monochromeMix`, Plan item 164): the photo's
    /// only, and 0 unless Black & White is on; mask bands keep 0.
    gray_mix: f32,
}

/// Point Colors per photo, as in Lightroom Classic (`MAX_POINT_COLORS` in `utils/adjustments.ts`).
pub const MAX_POINT_COLORS: usize = 8;

/// One Point Color as the shader applies it: the target colour in perceptual HSV hue (degrees),
/// saturation and luma (0–1), its shifts, and the ranges around it already widened by Variance.
/// Each range is `[min, max, min_fade, max_fade]` relative to the target (hue in degrees).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct PointColorSettings {
    hue: f32,
    saturation: f32,
    luminance: f32,
    hue_shift: f32,
    saturation_shift: f32,
    luminance_shift: f32,
    _pad1: f32,
    _pad2: f32,
    hue_range: [f32; 4],
    saturation_range: [f32; 4],
    luminance_range: [f32; 4],
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct ColorGradeSettings {
    pub hue: f32,
    pub saturation: f32,
    pub luminance: f32,
    _pad: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct ColorCalibrationSettings {
    pub shadows_tint: f32,
    pub red_hue: f32,
    pub red_saturation: f32,
    pub green_hue: f32,
    pub green_saturation: f32,
    pub blue_hue: f32,
    pub blue_saturation: f32,
    _pad1: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct GpuMat3 {
    col0: [f32; 4],
    col1: [f32; 4],
    col2: [f32; 4],
}

impl Default for GpuMat3 {
    fn default() -> Self {
        Self {
            col0: [1.0, 0.0, 0.0, 0.0],
            col1: [0.0, 1.0, 0.0, 0.0],
            col2: [0.0, 0.0, 1.0, 0.0],
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GlobalAdjustments {
    pub exposure: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub tint: f32,
    pub vibrance: f32,
    pub hue: f32,
    pub monochrome: u32,
    /// Centré's centre in the cropped frame (0–1, middle 0.5), as upstream.
    pub centre_x: f32,
    pub centre_y: f32,

    pub sharpness: f32,
    pub luma_noise_reduction: f32,
    pub color_noise_reduction: f32,
    pub clarity: f32,
    pub dehaze: f32,
    pub structure: f32,
    pub centré: f32,
    pub vignette_amount: f32,
    pub vignette_midpoint: f32,
    pub vignette_roundness: f32,
    pub vignette_feather: f32,
    pub grain_amount: f32,
    pub grain_size: f32,
    pub grain_roughness: f32,

    pub chromatic_aberration_red_cyan: f32,
    pub chromatic_aberration_blue_yellow: f32,
    pub show_clipping: u32,
    pub is_raw_image: u32,
    /// Degrees the halation colour is rotated from its built-in red-orange.
    pub halation_hue_shift: f32,

    pub has_lut: u32,
    pub lut_intensity: f32,
    pub tonemapper_mode: u32,
    /// Per-file exposure compensation (EV) of Natural RAW renders; set by
    /// `baseline_exposure::apply_natural_exposure`, 0 otherwise.
    pub natural_exposure_ev: f32,
    /// The post-crop vignette's centre in the cropped frame (0–1, middle 0.5), as upstream.
    pub vignette_center_x: f32,
    pub vignette_center_y: f32,
    /// A custom profile (`custom_profile.rs`) is on; `gpu_processing` clears it when the render
    /// has no profile table.
    pub has_profile: u32,

    /// The profile's Amount, 0–2.
    pub profile_amount: f32,
    pub profile_stops_below: f32,
    pub profile_stops_above: f32,
    pub agx_pipe_to_rendering_matrix: GpuMat3,
    pub agx_rendering_to_pipe_matrix: GpuMat3,
    /// A version 2 RAW edit's white in Kelvin as a linear sRGB correction
    /// (`white_balance::apply`), used while `white_balance_on` is 1.
    pub white_balance_matrix: GpuMat3,

    pub white_balance_on: u32,
    /// The edit's Dehaze (`dehaze::DehazeVersion::gpu_value`), for the photo and its masks.
    pub dehaze_version: u32,
    _pad_cg3: f32,
    /// `RenderSource::texel_scale`, set per render: Sharpening's micro band shrinks with it.
    pub texel_scale: f32,
    pub color_grading_shadows: ColorGradeSettings,
    pub color_grading_midtones: ColorGradeSettings,
    pub color_grading_highlights: ColorGradeSettings,
    pub color_grading_global: ColorGradeSettings,
    pub color_grading_blending: f32,
    pub color_grading_balance: f32,
    _pad2: f32,
    _pad3: f32,

    pub color_calibration: ColorCalibrationSettings,

    pub hsl: [HslColor; 8],
    pub luma_curve: [Point; 16],
    pub red_curve: [Point; 16],
    pub green_curve: [Point; 16],
    pub blue_curve: [Point; 16],
    pub luma_curve_count: u32,
    pub red_curve_count: u32,
    pub green_curve_count: u32,
    pub blue_curve_count: u32,
    _pad_end1: f32,
    _pad_end2: f32,
    _pad_end3: f32,
    _pad_end4: f32,

    pub glow_amount: f32,
    pub halation_amount: f32,
    pub flare_amount: f32,
    pub sharpness_threshold: f32,

    /// The whole photo's Gaussian Blur (0–1), a mix toward the structure blur as in masks.
    /// Takes the slot of TIR's former in-shader motion blur (now `motion_blur.rs`).
    pub gaussian_blur_amount: f32,
    _pad_motion_blur2: f32,
    /// Glow colour hue in degrees and how far the glow moves toward it (0–1).
    pub glow_hue: f32,
    pub glow_saturation: f32,

    pub point_colors: [PointColorSettings; MAX_POINT_COLORS],
    pub point_color_count: u32,
    /// 1 + the index of the Point Color whose range the preview shows (Visualize Range), 0 off.
    pub point_color_visualize: u32,
    /// The Alt/Option slider preview the Develop preview shows (`SliderPreview` + 1), 0 off.
    pub slider_preview: u32,
    _pad_point_color2: f32,

    pub zone_tint: crate::zone_tint::ZoneTintSettings,

    /// The custom profile's own tone curve (shader `CURVE_OWNER_PROFILE`), before the photo's.
    pub profile_luma_curve: [Point; 16],
    pub profile_red_curve: [Point; 16],
    pub profile_green_curve: [Point; 16],
    pub profile_blue_curve: [Point; 16],
    pub profile_luma_curve_count: u32,
    pub profile_red_curve_count: u32,
    pub profile_green_curve_count: u32,
    pub profile_blue_curve_count: u32,
    /// The custom profile's own Zone Editor, applied before the photo's.
    pub profile_zone_tint: crate::zone_tint::ZoneTintSettings,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct MaskAdjustments {
    pub exposure: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub tint: f32,
    pub vibrance: f32,
    pub monochrome: u32,
    pub blend_mode: u32,
    _pad_color2: f32,
    _pad_color3: f32,

    pub sharpness: f32,
    pub luma_noise_reduction: f32,
    pub color_noise_reduction: f32,
    pub clarity: f32,
    pub dehaze: f32,
    pub structure: f32,

    pub glow_amount: f32,
    pub halation_amount: f32,
    pub flare_amount: f32,
    pub sharpness_threshold: f32,
    pub vignette_amount: f32,
    pub vignette_midpoint: f32,
    pub vignette_roundness: f32,
    pub vignette_feather: f32,
    pub grain_amount: f32,
    pub grain_size: f32,
    pub grain_roughness: f32,
    pub gaussian_blur_amount: f32,
    /// The mask's glow colour, as the global `glow_hue`/`glow_saturation`; the global values
    /// when the mask has none of its own.
    pub glow_hue: f32,
    pub glow_saturation: f32,

    pub hue: f32,
    pub color_grading_shadows: ColorGradeSettings,
    pub color_grading_midtones: ColorGradeSettings,
    pub color_grading_highlights: ColorGradeSettings,
    pub color_grading_global: ColorGradeSettings,
    pub color_grading_blending: f32,
    pub color_grading_balance: f32,
    _pad5: f32,
    _pad6: f32,

    pub color_calibration: ColorCalibrationSettings,

    pub hsl: [HslColor; 8],
    pub luma_curve: [Point; 16],
    pub red_curve: [Point; 16],
    pub green_curve: [Point; 16],
    pub blue_curve: [Point; 16],
    pub luma_curve_count: u32,
    pub red_curve_count: u32,
    pub green_curve_count: u32,
    pub blue_curve_count: u32,
    /// The mask's halation colour, as the global `halation_hue_shift`; the global value when
    /// the mask has none of its own.
    pub halation_hue_shift: f32,
    _pad_end5: f32,
    _pad_end6: f32,
    _pad_end7: f32,
}

pub const MAX_MASKS: usize = 32;

/// What the Develop preview shows while a slider is dragged with Alt/Option held, instead of
/// the photo (`shaders/image/slider_preview.wgsl`, `SLIDER_PREVIEW_*`). Sent by the preview
/// only (`sliderPreview`), never saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SliderPreview {
    /// Black, with each channel clipped at the top lit (Whites, Exposure, Highlights).
    HighlightClipping,
    /// White, with each channel crushed at the bottom taken out (Blacks, Shadows).
    ShadowClipping,
    /// The photo in grey (Sharpening Amount).
    Grey,
    /// White where sharpening passes its Threshold, black where it is held back.
    SharpeningMap,
}

impl GlobalAdjustments {
    /// Turns off what only the Develop preview shows (the clipping warning, Visualize Range,
    /// slider previews), so an export renders the photo itself.
    pub fn clear_preview_views(&mut self) {
        self.show_clipping = 0;
        self.point_color_visualize = 0;
        self.slider_preview = 0;
    }
}

impl SliderPreview {
    /// The shader's `slider_preview`: 0 for none or an unknown value.
    fn from_json(value: &serde_json::Value) -> u32 {
        serde_json::from_value::<SliderPreview>(value.clone())
            .map_or(0, |preview| preview as u32 + 1)
    }
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct AllAdjustments {
    pub global: GlobalAdjustments,
    pub mask_adjustments: [MaskAdjustments; MAX_MASKS],
    pub mask_count: u32,
    pub tile_offset_x: u32,
    pub tile_offset_y: u32,
    pub mask_atlas_cols: u32,
}

struct AdjustmentScales {
    exposure: f32,
    brightness: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
    saturation: f32,
    temperature: f32,
    tint: f32,
    vibrance: f32,

    sharpness: f32,
    sharpness_threshold: f32,
    luma_noise_reduction: f32,
    color_noise_reduction: f32,
    clarity: f32,
    dehaze: f32,
    structure: f32,
    centré: f32,

    vignette_amount: f32,
    vignette_midpoint: f32,
    vignette_roundness: f32,
    vignette_feather: f32,
    grain_amount: f32,
    grain_size: f32,
    grain_roughness: f32,

    chromatic_aberration: f32,

    hsl_hue_multiplier: f32,
    hsl_saturation: f32,
    hsl_luminance: f32,

    color_grading_saturation: f32,
    color_grading_luminance: f32,
    color_grading_blending: f32,
    color_grading_balance: f32,

    color_calibration_hue: f32,
    color_calibration_saturation: f32,

    glow: f32,
    halation: f32,
    flares: f32,
}

/// Built-in halation colour (red-orange, degrees). `halationHue` rotates the
/// halation tint away from it; the frontend's default mirrors it.
pub const DEFAULT_HALATION_HUE: f64 = 10.0;
/// Hue the Glow colour starts at (warm gold); it has no effect until
/// `glowSaturation` is raised. The frontend's default mirrors it.
pub const DEFAULT_GLOW_HUE: f64 = 35.0;

/// Stored `exposure` (EV Shift) value per stop: the shader applies
/// `2^(exposure / EV_SHIFT_SCALE)`, so a stored 1.0 is 1.25 stops.
pub const EV_SHIFT_SCALE: f64 = 0.8;

const SCALES: AdjustmentScales = AdjustmentScales {
    exposure: EV_SHIFT_SCALE as f32,
    brightness: 0.8,
    contrast: 100.0,
    highlights: 120.0,
    shadows: 120.0,
    whites: 30.0,
    blacks: 40.0,
    saturation: 100.0,
    temperature: 25.0,
    tint: 100.0,
    vibrance: 100.0,

    sharpness: 50.0,
    sharpness_threshold: 100.0,
    luma_noise_reduction: 100.0,
    color_noise_reduction: 100.0,
    clarity: 125.0,
    dehaze: 750.0,
    structure: 125.0,
    centré: 250.0,

    vignette_amount: 100.0,
    vignette_midpoint: 100.0,
    vignette_roundness: 100.0,
    vignette_feather: 100.0,
    grain_amount: 200.0,
    grain_size: 50.0,
    grain_roughness: 100.0,

    chromatic_aberration: 10000.0,

    hsl_hue_multiplier: 0.3,
    hsl_saturation: 100.0,
    hsl_luminance: 100.0,

    color_grading_saturation: 500.0,
    color_grading_luminance: 500.0,
    color_grading_blending: 100.0,
    color_grading_balance: 200.0,

    color_calibration_hue: 400.0,
    color_calibration_saturation: 120.0,

    glow: 100.0,
    halation: 100.0,
    flares: 100.0,
};

/// What the relative Temperature and Tint sliders are divided by before `apply_white_balance`
/// (`shader.wgsl`) uses them.
pub(crate) fn relative_white_balance_scales() -> (f64, f64) {
    (f64::from(SCALES.temperature), f64::from(SCALES.tint))
}

/// A Point Color range as stored: offsets from the picked value (hue in degrees, saturation and
/// luminance in percent) and the fades beyond them.
#[derive(Deserialize, Debug, Clone, Copy, Default)]
#[serde(rename_all = "camelCase", default)]
struct PointColorRange {
    min: f32,
    max: f32,
    min_fade: f32,
    max_fade: f32,
}

impl PointColorRange {
    fn scaled(self, factor: f32) -> [f32; 4] {
        [
            self.min * factor,
            self.max * factor,
            self.min_fade * factor,
            self.max_fade * factor,
        ]
    }
}

/// A Point Color as stored in the adjustments (`PointColor` in `utils/adjustments.ts`).
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(rename_all = "camelCase")]
struct PointColor {
    hue: f32,
    saturation: f32,
    luminance: f32,
    #[serde(default)]
    hue_shift: f32,
    #[serde(default)]
    saturation_shift: f32,
    #[serde(default)]
    luminance_shift: f32,
    #[serde(default = "default_point_color_variance")]
    variance: f32,
    #[serde(default)]
    hue_range: PointColorRange,
    #[serde(default)]
    saturation_range: PointColorRange,
    #[serde(default)]
    luminance_range: PointColorRange,
}

fn default_point_color_variance() -> f32 {
    50.0
}

impl PointColor {
    /// The shader's settings. Shifts use the colour mixer's scales, so ±100 moves as far as
    /// the mixer's sliders; Variance 0–100 narrows or widens every range by up to 2×.
    fn settings(&self) -> PointColorSettings {
        let variance = 2f32.powf((self.variance.clamp(0.0, 100.0) - 50.0) / 50.0);
        PointColorSettings {
            hue: self.hue.rem_euclid(360.0),
            saturation: self.saturation / 100.0,
            luminance: self.luminance / 100.0,
            hue_shift: self.hue_shift * SCALES.hsl_hue_multiplier * 2.0,
            saturation_shift: self.saturation_shift / SCALES.hsl_saturation,
            luminance_shift: self.luminance_shift / SCALES.hsl_luminance,
            _pad1: 0.0,
            _pad2: 0.0,
            hue_range: self.hue_range.scaled(variance),
            saturation_range: self.saturation_range.scaled(variance / 100.0),
            luminance_range: self.luminance_range.scaled(variance / 100.0),
        }
    }
}

fn parse_point_colors(
    js_points: Option<&serde_json::Value>,
) -> ([PointColorSettings; MAX_POINT_COLORS], u32) {
    let mut settings = [PointColorSettings::default(); MAX_POINT_COLORS];
    let points = js_points
        .and_then(|v| Vec::<serde_json::Value>::deserialize(v).ok())
        .unwrap_or_default();
    let mut count = 0;
    for point in points
        .iter()
        .filter_map(|p| PointColor::deserialize(p).ok())
        .take(MAX_POINT_COLORS)
    {
        settings[count] = point.settings();
        count += 1;
    }
    (settings, count as u32)
}

/// The Color Mixer's eight bands in the shader's order (`HSL_RANGES`), by their key in `hsl`
/// and `monochromeMix`.
const HSL_BANDS: [&str; 8] = [
    "reds", "oranges", "yellows", "greens", "aquas", "blues", "purples", "magentas",
];

fn parse_hsl_adjustments(js_hsl: &serde_json::Value) -> [HslColor; 8] {
    let mut hsl_array = [HslColor::default(); 8];
    if let Some(hsl_map) = js_hsl.as_object() {
        for (band, name) in hsl_array.iter_mut().zip(HSL_BANDS) {
            if let Some(color_data) = hsl_map.get(name) {
                *band = HslColor {
                    hue: color_data["hue"].as_f64().unwrap_or(0.0) as f32
                        * SCALES.hsl_hue_multiplier,
                    saturation: color_data["saturation"].as_f64().unwrap_or(0.0) as f32
                        / SCALES.hsl_saturation,
                    luminance: color_data["luminance"].as_f64().unwrap_or(0.0) as f32
                        / SCALES.hsl_luminance,
                    gray_mix: 0.0,
                };
            }
        }
    }
    hsl_array
}

/// The edit's B&W Mix (Plan item 164): −100 to 100 per band of `HSL_BANDS`; a missing band or
/// mix reads as 0.
pub(crate) const MONOCHROME_MIX_KEY: &str = "monochromeMix";

/// Writes the photo's B&W Mix (`MONOCHROME_MIX_KEY`) into `hsl`'s bands as −1 to 1.
fn insert_monochrome_mix(hsl: &mut [HslColor; 8], js_mix: &serde_json::Value) {
    for (band, name) in hsl.iter_mut().zip(HSL_BANDS) {
        band.gray_mix = (js_mix[name].as_f64().unwrap_or(0.0) as f32 / 100.0).clamp(-1.0, 1.0);
    }
}

fn parse_color_grade_settings(js_cg: &serde_json::Value) -> ColorGradeSettings {
    if js_cg.is_null() {
        return ColorGradeSettings::default();
    }
    ColorGradeSettings {
        hue: js_cg["hue"].as_f64().unwrap_or(0.0) as f32,
        saturation: js_cg["saturation"].as_f64().unwrap_or(0.0) as f32
            / SCALES.color_grading_saturation,
        luminance: js_cg["luminance"].as_f64().unwrap_or(0.0) as f32
            / SCALES.color_grading_luminance,
        _pad: 0.0,
    }
}

fn convert_points_to_aligned(frontend_points: Vec<serde_json::Value>) -> [Point; 16] {
    let mut aligned_points = [Point::default(); 16];
    for (i, point) in frontend_points.iter().enumerate().take(16) {
        if let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) {
            aligned_points[i] = Point {
                x: x as f32,
                y: y as f32,
                _pad1: 0.0,
                _pad2: 0.0,
            };
        }
    }
    aligned_points
}

pub(crate) const WP_D65: Vec2 = Vec2::new(0.3127, 0.3290);
const PRIMARIES_SRGB: [Vec2; 3] = [
    Vec2::new(0.64, 0.33),
    Vec2::new(0.30, 0.60),
    Vec2::new(0.15, 0.06),
];
const PRIMARIES_REC2020: [Vec2; 3] = [
    Vec2::new(0.708, 0.292),
    Vec2::new(0.170, 0.797),
    Vec2::new(0.131, 0.046),
];

fn xy_to_xyz(xy: Vec2) -> Vec3 {
    if xy.y < 1e-6 {
        Vec3::ZERO
    } else {
        Vec3::new(xy.x / xy.y, 1.0, (1.0 - xy.x - xy.y) / xy.y)
    }
}

pub(crate) fn primaries_to_xyz_matrix(primaries: &[Vec2; 3], white_point: Vec2) -> Mat3 {
    let r_xyz = xy_to_xyz(primaries[0]);
    let g_xyz = xy_to_xyz(primaries[1]);
    let b_xyz = xy_to_xyz(primaries[2]);
    let primaries_matrix = Mat3::from_cols(r_xyz, g_xyz, b_xyz);
    let white_point_xyz = xy_to_xyz(white_point);
    let s = primaries_matrix.inverse() * white_point_xyz;
    Mat3::from_cols(r_xyz * s.x, g_xyz * s.y, b_xyz * s.z)
}

fn rotate_and_scale_primary(primary: Vec2, white_point: Vec2, scale: f32, rotation: f32) -> Vec2 {
    let p_rel = primary - white_point;
    let p_scaled = p_rel * scale;
    let (sin_r, cos_r) = rotation.sin_cos();
    let p_rotated = Vec2::new(
        p_scaled.x * cos_r - p_scaled.y * sin_r,
        p_scaled.x * sin_r + p_scaled.y * cos_r,
    );
    white_point + p_rotated
}

pub(crate) fn mat3_to_gpu_mat3(m: Mat3) -> GpuMat3 {
    GpuMat3 {
        col0: [m.x_axis.x, m.x_axis.y, m.x_axis.z, 0.0],
        col1: [m.y_axis.x, m.y_axis.y, m.y_axis.z, 0.0],
        col2: [m.z_axis.x, m.z_axis.y, m.z_axis.z, 0.0],
    }
}

/// Linear pipeline RGB (sRGB primaries, D65) to XYZ.
pub(crate) fn pipeline_rgb_to_xyz_matrix() -> Mat3 {
    primaries_to_xyz_matrix(&PRIMARIES_SRGB, WP_D65)
}

fn xyz_to_rec2020_matrix() -> Mat3 {
    primaries_to_xyz_matrix(&PRIMARIES_REC2020, WP_D65).inverse()
}

/// Linear pipeline RGB (sRGB primaries, D65) to linear Rec. 2020 (D65).
pub(crate) fn pipeline_rgb_to_rec2020_matrix() -> Mat3 {
    xyz_to_rec2020_matrix() * pipeline_rgb_to_xyz_matrix()
}

fn calculate_agx_matrices_glam() -> (Mat3, Mat3) {
    let xyz_to_base_profile = xyz_to_rec2020_matrix();
    let pipe_to_base = pipeline_rgb_to_rec2020_matrix();

    let inset = [0.294_624_5, 0.25861925, 0.14641371];
    let rotation = [0.03540329, -0.02108586, -0.06305724];
    let outset = [0.290_776_4, 0.263_155_4, 0.045_810_72];
    let unrotation = [0.03540329, -0.02108586, -0.06305724];
    let master_outset_ratio = 1.0;
    let master_unrotation_ratio = 0.0;

    let mut inset_and_rotated_primaries = [Vec2::ZERO; 3];
    for i in 0..3 {
        inset_and_rotated_primaries[i] =
            rotate_and_scale_primary(PRIMARIES_REC2020[i], WP_D65, 1.0 - inset[i], rotation[i]);
    }
    let rendering_to_xyz = primaries_to_xyz_matrix(&inset_and_rotated_primaries, WP_D65);
    let base_to_rendering = xyz_to_base_profile * rendering_to_xyz;

    let mut outset_and_unrotated_primaries = [Vec2::ZERO; 3];
    for i in 0..3 {
        outset_and_unrotated_primaries[i] = rotate_and_scale_primary(
            PRIMARIES_REC2020[i],
            WP_D65,
            1.0 - master_outset_ratio * outset[i],
            master_unrotation_ratio * unrotation[i],
        );
    }
    let outset_to_xyz = primaries_to_xyz_matrix(&outset_and_unrotated_primaries, WP_D65);
    let temp_matrix = xyz_to_base_profile * outset_to_xyz;
    let rendering_to_base = temp_matrix.inverse();

    let pipe_to_rendering = base_to_rendering * pipe_to_base;
    let rendering_to_pipe = pipe_to_base.inverse() * rendering_to_base;

    (pipe_to_rendering, rendering_to_pipe)
}

fn calculate_agx_matrices() -> (GpuMat3, GpuMat3) {
    let (pipe_to_rendering, rendering_to_pipe) = calculate_agx_matrices_glam();
    (
        mat3_to_gpu_mat3(pipe_to_rendering),
        mat3_to_gpu_mat3(rendering_to_pipe),
    )
}

pub fn resolve_tonemapper_override(settings: &crate::AppSettings, is_raw: bool) -> Option<u32> {
    if !settings.tonemapper_override_enabled.unwrap_or(false) {
        return None;
    }
    let tm = if is_raw {
        settings.default_raw_tonemapper.as_deref()
    } else {
        settings.default_non_raw_tonemapper.as_deref()
    }
    .unwrap_or(crate::tone_mapping::default_tone_mapper(is_raw));
    Some(crate::tone_mapping::tone_mapper_mode(tm))
}

pub fn resolve_tonemapper_override_from_handle(
    app_handle: &tauri::AppHandle,
    is_raw: bool,
) -> Option<u32> {
    let settings = crate::app_settings::settings_snapshot(app_handle).unwrap_or_default();
    resolve_tonemapper_override(&settings, is_raw)
}

pub fn apply_cpu_agx_tonemap(image: &mut DynamicImage) {
    const AGX_EPSILON: f32 = 1.0e-6;
    const AGX_MIN_EV: f32 = -15.2;
    const AGX_MAX_EV: f32 = 5.0;
    const AGX_RANGE_EV: f32 = AGX_MAX_EV - AGX_MIN_EV;
    const AGX_GAMMA: f32 = 2.4;
    const AGX_SLOPE: f32 = 2.3843;
    const AGX_TOE_POWER: f32 = 1.5;
    const AGX_SHOULDER_POWER: f32 = 1.5;
    const AGX_TOE_TRANSITION_X: f32 = 0.6060606;
    const AGX_TOE_TRANSITION_Y: f32 = 0.43446;
    const AGX_SHOULDER_TRANSITION_X: f32 = 0.6060606;
    const AGX_SHOULDER_TRANSITION_Y: f32 = 0.43446;
    const AGX_INTERCEPT: f32 = -1.0112;
    const AGX_TOE_SCALE: f32 = -1.0359;
    const AGX_SHOULDER_SCALE: f32 = 1.3475;

    fn agx_sigmoid(x: f32, power: f32) -> f32 {
        x / (1.0 + x.powf(power)).powf(1.0 / power)
    }

    fn agx_scaled_sigmoid(x: f32, scale: f32, slope: f32, power: f32, tx: f32, ty: f32) -> f32 {
        scale * agx_sigmoid(slope * (x - tx) / scale, power) + ty
    }

    fn agx_curve_channel(x: f32) -> f32 {
        let result = if x < AGX_TOE_TRANSITION_X {
            agx_scaled_sigmoid(
                x,
                AGX_TOE_SCALE,
                AGX_SLOPE,
                AGX_TOE_POWER,
                AGX_TOE_TRANSITION_X,
                AGX_TOE_TRANSITION_Y,
            )
        } else if x <= AGX_SHOULDER_TRANSITION_X {
            AGX_SLOPE * x + AGX_INTERCEPT
        } else {
            agx_scaled_sigmoid(
                x,
                AGX_SHOULDER_SCALE,
                AGX_SLOPE,
                AGX_SHOULDER_POWER,
                AGX_SHOULDER_TRANSITION_X,
                AGX_SHOULDER_TRANSITION_Y,
            )
        };
        result.clamp(0.0, 1.0)
    }

    const LUT_SIZE: usize = 4096;
    let mut curve_lut = [0.0f32; LUT_SIZE];
    for (i, slot) in curve_lut.iter_mut().enumerate() {
        let x = i as f32 / (LUT_SIZE - 1) as f32;
        *slot = agx_curve_channel(x).max(0.0).powf(AGX_GAMMA);
    }

    let (pipe_to_rendering, rendering_to_pipe) = calculate_agx_matrices_glam();

    let mut f32_image = image.to_rgb32f();

    f32_image.par_chunks_mut(3).for_each(|pixel_chunk| {
        let r = pixel_chunk[0];
        let g = pixel_chunk[1];
        let b = pixel_chunk[2];

        let min_c = r.min(g).min(b);
        let (r, g, b) = if min_c < 0.0 {
            (r - min_c, g - min_c, b - min_c)
        } else {
            (r, g, b)
        };

        let in_rendering = pipe_to_rendering * Vec3::new(r, g, b);

        let x = Vec3::new(
            (in_rendering.x / 0.18).max(AGX_EPSILON),
            (in_rendering.y / 0.18).max(AGX_EPSILON),
            (in_rendering.z / 0.18).max(AGX_EPSILON),
        );
        let log_encoded = Vec3::new(
            (x.x.log2() - AGX_MIN_EV) / AGX_RANGE_EV,
            (x.y.log2() - AGX_MIN_EV) / AGX_RANGE_EV,
            (x.z.log2() - AGX_MIN_EV) / AGX_RANGE_EV,
        );
        let mapped = Vec3::new(
            log_encoded.x.clamp(0.0, 1.0),
            log_encoded.y.clamp(0.0, 1.0),
            log_encoded.z.clamp(0.0, 1.0),
        );

        let lut_lookup = |v: f32| -> f32 {
            let idx = (v * (LUT_SIZE - 1) as f32) as usize;
            curve_lut[idx.min(LUT_SIZE - 1)]
        };
        let curved = Vec3::new(
            lut_lookup(mapped.x),
            lut_lookup(mapped.y),
            lut_lookup(mapped.z),
        );

        let final_color = rendering_to_pipe * curved;

        pixel_chunk[0] = final_color.x.clamp(0.0, 1.0);
        pixel_chunk[1] = final_color.y.clamp(0.0, 1.0);
        pixel_chunk[2] = final_color.z.clamp(0.0, 1.0);
    });

    *image = DynamicImage::ImageRgb32F(f32_image);
}

pub fn is_image_edited(
    adj: &serde_json::Value,
    is_raw: bool,
    tonemapper_override: Option<u32>,
) -> bool {
    if adj.is_null() || adj.as_object().is_none() {
        return false;
    }

    if let Some(patches) = adj.get("aiPatches").and_then(|v| v.as_array())
        && !patches.is_empty()
    {
        return true;
    }
    if let Some(masks) = adj.get("masks").and_then(|v| v.as_array())
        && !masks.is_empty()
    {
        return true;
    }
    // Motion blur and the AI base stages run before the main shader, so the uniform comparison
    // below cannot see them.
    if crate::motion_blur::is_active(adj)
        || crate::ai_denoise::is_enabled(adj)
        || crate::ai_upscale::is_enabled(adj)
    {
        return true;
    }

    if let Some(crop_val) = adj.get("crop")
        && !crop_val.is_null()
        && let Ok(crop) = serde_json::from_value::<Crop>(crop_val.clone())
        && (crop.x.abs() > 0.1 || crop.y.abs() > 0.1)
    {
        return true;
    }

    if adj
        .get("orientationSteps")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        != 0
    {
        return true;
    }
    if adj
        .get("rotation")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
        .abs()
        > 0.001
    {
        return true;
    }
    if adj
        .get("flipHorizontal")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return true;
    }
    if adj
        .get("flipVertical")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return true;
    }

    // A saved version 2 edit holds no profile (it is looked up at each render), so its lens
    // correction is judged by the choice itself.
    if LensCorrectionVersion::of(adj) == LensCorrectionVersion::V2
        && crate::lens_correction::is_v2_lens_edit(adj)
    {
        return true;
    }
    let mut geo = get_geometry_params_from_json(adj);
    if adj.get("lensCorrectionMode").and_then(|v| v.as_str()) == Some("auto") {
        // An automatically linked lens profile at its default strength is not an edit.
        geo = geo.without_lens_profile();
    }
    if !is_geometry_identity(&geo) {
        return true;
    }
    if is_raw && crate::white_balance::is_kelvin_edit(adj) {
        return true;
    }

    // Both the unedited default tone mapper and the legacy default (Basic,
    // also implied by an edit without a `toneMapper` key) count as unedited.
    let reference_tone_mapper = match crate::tone_mapping::resolved_tone_mapper(adj, is_raw) {
        crate::tone_mapping::TONE_MAPPER_BASIC => crate::tone_mapping::TONE_MAPPER_BASIC,
        _ => crate::tone_mapping::default_tone_mapper(is_raw),
    };
    let mut unedited = serde_json::json!({ "toneMapper": reference_tone_mapper });
    // The Dehaze version alone is no edit.
    if let Some(version) = adj.get(DehazeVersion::KEY) {
        unedited[DehazeVersion::KEY] = version.clone();
    }
    let current_adj = get_all_adjustments_from_json(adj, is_raw, tonemapper_override);
    let default_adj = get_all_adjustments_from_json(&unedited, is_raw, tonemapper_override);

    bytemuck::bytes_of(&current_adj) != bytemuck::bytes_of(&default_adj)
}

fn get_global_adjustments_from_json(
    js_adjustments: &serde_json::Value,
    is_raw: bool,
    tonemapper_override: Option<u32>,
) -> GlobalAdjustments {
    let is_visible = |group: &str| crate::adjustment_utils::is_group_visible(js_adjustments, group);

    let blend_pad = crate::blend_pad::Offsets::from_adjustments(js_adjustments);
    let get_val = |group: &str, key: &str, scale: f32, default: Option<f64>| -> f32 {
        if is_visible(group) {
            let value = js_adjustments[key]
                .as_f64()
                .unwrap_or(default.unwrap_or(0.0));
            blend_pad.apply(key, value) as f32 / scale
        } else {
            if let Some(d) = default {
                d as f32 / scale
            } else {
                0.0
            }
        }
    };

    let default_curve = serde_json::json!([{"x": 0.0, "y": 0.0}, {"x": 255.0, "y": 255.0}]);
    let curves_obj = js_adjustments.get("curves").cloned().unwrap_or_default();

    let luma_points: Vec<serde_json::Value> = if is_visible("curves") {
        curves_obj
            .get("luma")
            .unwrap_or(&default_curve)
            .as_array()
            .cloned()
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let red_points: Vec<serde_json::Value> = if is_visible("curves") {
        curves_obj
            .get("red")
            .unwrap_or(&default_curve)
            .as_array()
            .cloned()
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let green_points: Vec<serde_json::Value> = if is_visible("curves") {
        curves_obj
            .get("green")
            .unwrap_or(&default_curve)
            .as_array()
            .cloned()
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let blue_points: Vec<serde_json::Value> = if is_visible("curves") {
        curves_obj
            .get("blue")
            .unwrap_or(&default_curve)
            .as_array()
            .cloned()
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let cg_obj = js_adjustments
        .get("colorGrading")
        .cloned()
        .unwrap_or_default();

    let cal_obj = js_adjustments
        .get("colorCalibration")
        .cloned()
        .unwrap_or_default();

    let color_cal_settings = if is_visible("colorCalibration") {
        ColorCalibrationSettings {
            shadows_tint: cal_obj["shadowsTint"].as_f64().unwrap_or(0.0) as f32
                / SCALES.color_calibration_hue,
            red_hue: cal_obj["redHue"].as_f64().unwrap_or(0.0) as f32
                / SCALES.color_calibration_hue,
            red_saturation: cal_obj["redSaturation"].as_f64().unwrap_or(0.0) as f32
                / SCALES.color_calibration_saturation,
            green_hue: cal_obj["greenHue"].as_f64().unwrap_or(0.0) as f32
                / SCALES.color_calibration_hue,
            green_saturation: cal_obj["greenSaturation"].as_f64().unwrap_or(0.0) as f32
                / SCALES.color_calibration_saturation,
            blue_hue: cal_obj["blueHue"].as_f64().unwrap_or(0.0) as f32
                / SCALES.color_calibration_hue,
            blue_saturation: cal_obj["blueSaturation"].as_f64().unwrap_or(0.0) as f32
                / SCALES.color_calibration_saturation,
            _pad1: 0.0,
        }
    } else {
        ColorCalibrationSettings::default()
    };

    let tone_mapper = crate::tone_mapping::resolved_tone_mapper(js_adjustments, is_raw);
    let (pipe_to_rendering, rendering_to_pipe) = calculate_agx_matrices();

    let (has_lut, lut_intensity) = if is_visible("lut") {
        (
            if js_adjustments["lutPath"].is_string() || js_adjustments["lutData"].is_string() {
                1
            } else {
                0
            },
            js_adjustments["lutIntensity"].as_f64().unwrap_or(100.0) as f32 / 100.0,
        )
    } else {
        (0, 1.0)
    };

    let profile = crate::custom_profile::RenderSettings::from_adjustments(js_adjustments);
    let [profile_luma, profile_red, profile_green, profile_blue] =
        ["luma", "red", "green", "blue"].map(|channel| profile.curve(channel));

    let (point_colors, point_color_count) = if is_visible("colorMixer") {
        parse_point_colors(js_adjustments.get("pointColors"))
    } else {
        ([PointColorSettings::default(); MAX_POINT_COLORS], 0)
    };
    let monochrome =
        is_visible("blackAndWhite") && js_adjustments["monochrome"].as_bool().unwrap_or(false);
    // A centre (0–1 in the cropped frame) counts only while its effect is on, so a centre moved
    // with the amount at 0 renders nothing and leaves the photo unedited (`is_image_edited`).
    let centre_of = |group: &str, amount: f32, key_x: &str, key_y: &str| -> (f32, f32) {
        if amount == 0.0 {
            (0.5, 0.5)
        } else {
            (
                get_val(group, key_x, 1.0, Some(0.5)),
                get_val(group, key_y, 1.0, Some(0.5)),
            )
        }
    };
    let centré = get_val("presence", "centré", SCALES.centré, None);
    let (centre_x, centre_y) = centre_of("presence", centré, "centréX", "centréY");
    let vignette_amount = get_val("vignette", "vignetteAmount", SCALES.vignette_amount, None);
    let (vignette_center_x, vignette_center_y) = centre_of(
        "vignette",
        vignette_amount,
        "vignetteCenterX",
        "vignetteCenterY",
    );

    GlobalAdjustments {
        exposure: get_val("tone", "exposure", SCALES.exposure, None),
        brightness: get_val("tone", "brightness", SCALES.brightness, None),
        contrast: get_val("tone", "contrast", SCALES.contrast, None),
        highlights: get_val("tone", "highlights", SCALES.highlights, None),
        shadows: get_val("tone", "shadows", SCALES.shadows, None),
        whites: get_val("tone", "whites", SCALES.whites, None),
        blacks: get_val("tone", "blacks", SCALES.blacks, None),

        saturation: get_val("colorPresence", "saturation", SCALES.saturation, None),
        temperature: get_val("whiteBalance", "temperature", SCALES.temperature, None),
        tint: get_val("whiteBalance", "tint", SCALES.tint, None),
        vibrance: get_val("colorPresence", "vibrance", SCALES.vibrance, None),
        hue: get_val("hue", "hue", 1.0, None),
        monochrome: u32::from(monochrome),
        centre_x,
        centre_y,

        sharpness: get_val("sharpening", "sharpness", SCALES.sharpness, None),
        luma_noise_reduction: get_val(
            "noiseReduction",
            "lumaNoiseReduction",
            SCALES.luma_noise_reduction,
            None,
        ),
        color_noise_reduction: get_val(
            "noiseReduction",
            "colorNoiseReduction",
            SCALES.color_noise_reduction,
            None,
        ),

        clarity: get_val("presence", "clarity", SCALES.clarity, None),
        dehaze: get_val("presence", "dehaze", SCALES.dehaze, None),
        structure: get_val("presence", "structure", SCALES.structure, None),
        centré,
        vignette_amount,
        vignette_midpoint: get_val(
            "vignette",
            "vignetteMidpoint",
            SCALES.vignette_midpoint,
            Some(50.0),
        ),
        vignette_roundness: get_val(
            "vignette",
            "vignetteRoundness",
            SCALES.vignette_roundness,
            Some(0.0),
        ),
        vignette_feather: get_val(
            "vignette",
            "vignetteFeather",
            SCALES.vignette_feather,
            Some(50.0),
        ),
        grain_amount: get_val("grain", "grainAmount", SCALES.grain_amount, None),
        grain_size: get_val("grain", "grainSize", SCALES.grain_size, Some(25.0)),
        grain_roughness: get_val(
            "grain",
            "grainRoughness",
            SCALES.grain_roughness,
            Some(50.0),
        ),

        chromatic_aberration_red_cyan: get_val(
            "chromaticAberration",
            "chromaticAberrationRedCyan",
            SCALES.chromatic_aberration,
            None,
        ),
        chromatic_aberration_blue_yellow: get_val(
            "chromaticAberration",
            "chromaticAberrationBlueYellow",
            SCALES.chromatic_aberration,
            None,
        ),
        show_clipping: if js_adjustments["showClipping"].as_bool().unwrap_or(false) {
            1
        } else {
            0
        },
        is_raw_image: if is_raw { 1 } else { 0 },
        halation_hue_shift: get_val("halation", "halationHue", 1.0, Some(DEFAULT_HALATION_HUE))
            - DEFAULT_HALATION_HUE as f32,

        has_lut,
        lut_intensity,

        tonemapper_mode: tonemapper_override
            .unwrap_or_else(|| crate::tone_mapping::tone_mapper_mode(tone_mapper)),
        natural_exposure_ev: 0.0,
        vignette_center_x,
        vignette_center_y,
        has_profile: u32::from(profile.amount > 0.0),

        profile_amount: profile.amount,
        profile_stops_below: profile.shaper.stops_below,
        profile_stops_above: profile.shaper.stops_above,
        agx_pipe_to_rendering_matrix: pipe_to_rendering,
        agx_rendering_to_pipe_matrix: rendering_to_pipe,
        white_balance_matrix: GpuMat3::default(),

        white_balance_on: 0,
        dehaze_version: DehazeVersion::of(js_adjustments).gpu_value(),
        _pad_cg3: 0.0,
        texel_scale: 1.0,
        color_grading_shadows: if is_visible("colorGrading") {
            parse_color_grade_settings(&cg_obj["shadows"])
        } else {
            ColorGradeSettings::default()
        },
        color_grading_midtones: if is_visible("colorGrading") {
            parse_color_grade_settings(&cg_obj["midtones"])
        } else {
            ColorGradeSettings::default()
        },
        color_grading_highlights: if is_visible("colorGrading") {
            parse_color_grade_settings(&cg_obj["highlights"])
        } else {
            ColorGradeSettings::default()
        },
        color_grading_global: if is_visible("colorGrading") {
            parse_color_grade_settings(&cg_obj["global"])
        } else {
            ColorGradeSettings::default()
        },
        color_grading_blending: if is_visible("colorGrading") {
            cg_obj["blending"].as_f64().unwrap_or(50.0) as f32 / SCALES.color_grading_blending
        } else {
            0.5
        },
        color_grading_balance: if is_visible("colorGrading") {
            cg_obj["balance"].as_f64().unwrap_or(0.0) as f32 / SCALES.color_grading_balance
        } else {
            0.0
        },
        _pad2: 0.0,
        _pad3: 0.0,

        color_calibration: color_cal_settings,

        // The B&W Mix acts only on a Black & White photo, and hides with the Color Mixer's eye.
        hsl: if is_visible("colorMixer") {
            let mut hsl =
                parse_hsl_adjustments(&js_adjustments.get("hsl").cloned().unwrap_or_default());
            if monochrome {
                insert_monochrome_mix(&mut hsl, &js_adjustments[MONOCHROME_MIX_KEY]);
            }
            hsl
        } else {
            [HslColor::default(); 8]
        },
        luma_curve: convert_points_to_aligned(luma_points.clone()),
        red_curve: convert_points_to_aligned(red_points.clone()),
        green_curve: convert_points_to_aligned(green_points.clone()),
        blue_curve: convert_points_to_aligned(blue_points.clone()),
        luma_curve_count: luma_points.len() as u32,
        red_curve_count: red_points.len() as u32,
        green_curve_count: green_points.len() as u32,
        blue_curve_count: blue_points.len() as u32,
        _pad_end1: 0.0,
        _pad_end2: 0.0,
        _pad_end3: 0.0,
        _pad_end4: 0.0,

        glow_amount: get_val("glow", "glowAmount", SCALES.glow, None),
        halation_amount: get_val("halation", "halationAmount", SCALES.halation, None),
        flare_amount: get_val("lightFlares", "flareAmount", SCALES.flares, None),
        sharpness_threshold: get_val(
            "sharpening",
            "sharpnessThreshold",
            SCALES.sharpness_threshold,
            Some(15.0),
        ),

        gaussian_blur_amount: get_val("gaussianBlur", "gaussianBlurAmount", 100.0, None),
        _pad_motion_blur2: 0.0,
        glow_hue: get_val("glow", "glowHue", 1.0, Some(DEFAULT_GLOW_HUE)),
        glow_saturation: get_val("glow", "glowSaturation", 100.0, None),

        point_colors,
        point_color_count,
        point_color_visualize: js_adjustments["pointColorVisualize"]
            .as_u64()
            .filter(|&index| (index as u32) < point_color_count)
            .map_or(0, |index| index as u32 + 1),
        slider_preview: SliderPreview::from_json(&js_adjustments["sliderPreview"]),
        _pad_point_color2: 0.0,

        zone_tint: crate::zone_tint::ZoneTintSettings::from_json(
            js_adjustments.get("zoneTint"),
            is_visible("zoneTint"),
        ),

        profile_luma_curve_count: profile_luma.len() as u32,
        profile_red_curve_count: profile_red.len() as u32,
        profile_green_curve_count: profile_green.len() as u32,
        profile_blue_curve_count: profile_blue.len() as u32,
        profile_luma_curve: convert_points_to_aligned(profile_luma),
        profile_red_curve: convert_points_to_aligned(profile_red),
        profile_green_curve: convert_points_to_aligned(profile_green),
        profile_blue_curve: convert_points_to_aligned(profile_blue),
        profile_zone_tint: profile.zone_tint(),
    }
}

/// A mask's adjustments for the shader. Its glow and halation colours fall back to `global`'s
/// for each key the mask does not set, so a mask without colours of its own follows the photo.
fn get_mask_adjustments_from_json(
    adj: &serde_json::Value,
    global: &GlobalAdjustments,
) -> MaskAdjustments {
    if adj.is_null() {
        return MaskAdjustments::default();
    }

    let is_visible = |group: &str| crate::adjustment_utils::is_group_visible(adj, group);

    let get_val = |group: &str, key: &str, scale: f32| -> f32 {
        if is_visible(group) {
            adj[key].as_f64().unwrap_or(0.0) as f32 / scale
        } else {
            0.0
        }
    };
    let own_or_global =
        |group: &str, key: &str, scale: f32, offset: f32, global_value: f32| -> f32 {
            adj[key]
                .as_f64()
                .filter(|_| is_visible(group))
                .map_or(global_value, |value| value as f32 / scale - offset)
        };

    let curves_obj = adj.get("curves").cloned().unwrap_or_default();
    let luma_points: Vec<serde_json::Value> = if is_visible("curves") {
        curves_obj["luma"].as_array().cloned().unwrap_or_default()
    } else {
        Vec::new()
    };
    let red_points: Vec<serde_json::Value> = if is_visible("curves") {
        curves_obj["red"].as_array().cloned().unwrap_or_default()
    } else {
        Vec::new()
    };
    let green_points: Vec<serde_json::Value> = if is_visible("curves") {
        curves_obj["green"].as_array().cloned().unwrap_or_default()
    } else {
        Vec::new()
    };
    let blue_points: Vec<serde_json::Value> = if is_visible("curves") {
        curves_obj["blue"].as_array().cloned().unwrap_or_default()
    } else {
        Vec::new()
    };
    let cg_obj = adj.get("colorGrading").cloned().unwrap_or_default();

    MaskAdjustments {
        exposure: get_val("tone", "exposure", SCALES.exposure),
        brightness: get_val("tone", "brightness", SCALES.brightness),
        contrast: get_val("tone", "contrast", SCALES.contrast),
        highlights: get_val("tone", "highlights", SCALES.highlights),
        shadows: get_val("tone", "shadows", SCALES.shadows),
        whites: get_val("tone", "whites", SCALES.whites),
        blacks: get_val("tone", "blacks", SCALES.blacks),

        saturation: get_val("colorPresence", "saturation", SCALES.saturation),
        temperature: get_val("whiteBalance", "temperature", SCALES.temperature),
        tint: get_val("whiteBalance", "tint", SCALES.tint),
        vibrance: get_val("colorPresence", "vibrance", SCALES.vibrance),
        monochrome: if is_visible("blackAndWhite") && adj["monochrome"].as_bool().unwrap_or(false) {
            1
        } else {
            0
        },
        blend_mode: 0,
        _pad_color2: 0.0,
        _pad_color3: 0.0,

        sharpness: get_val("sharpening", "sharpness", SCALES.sharpness),
        luma_noise_reduction: get_val(
            "noiseReduction",
            "lumaNoiseReduction",
            SCALES.luma_noise_reduction,
        ),
        color_noise_reduction: get_val(
            "noiseReduction",
            "colorNoiseReduction",
            SCALES.color_noise_reduction,
        ),

        clarity: get_val("presence", "clarity", SCALES.clarity),
        dehaze: get_val("presence", "dehaze", SCALES.dehaze),
        structure: get_val("presence", "structure", SCALES.structure),

        glow_amount: get_val("glow", "glowAmount", SCALES.glow),
        halation_amount: get_val("halation", "halationAmount", SCALES.halation),
        flare_amount: get_val("lightFlares", "flareAmount", SCALES.flares),
        sharpness_threshold: get_val(
            "sharpening",
            "sharpnessThreshold",
            SCALES.sharpness_threshold,
        ),
        vignette_amount: get_val("vignette", "vignetteAmount", SCALES.vignette_amount),
        vignette_midpoint: get_val("vignette", "vignetteMidpoint", SCALES.vignette_midpoint),
        vignette_roundness: get_val("vignette", "vignetteRoundness", SCALES.vignette_roundness),
        vignette_feather: get_val("vignette", "vignetteFeather", SCALES.vignette_feather),
        grain_amount: get_val("grain", "grainAmount", SCALES.grain_amount),
        grain_size: adj["grainSize"].as_f64().unwrap_or(25.0) as f32 / SCALES.grain_size,
        grain_roughness: adj["grainRoughness"].as_f64().unwrap_or(50.0) as f32
            / SCALES.grain_roughness,
        gaussian_blur_amount: get_val("gaussianBlur", "gaussianBlurAmount", 100.0),
        glow_hue: own_or_global("glow", "glowHue", 1.0, 0.0, global.glow_hue),
        glow_saturation: own_or_global(
            "glow",
            "glowSaturation",
            100.0,
            0.0,
            global.glow_saturation,
        ),

        hue: get_val("hue", "hue", 1.0),
        color_grading_shadows: if is_visible("colorGrading") {
            parse_color_grade_settings(&cg_obj["shadows"])
        } else {
            ColorGradeSettings::default()
        },
        color_grading_midtones: if is_visible("colorGrading") {
            parse_color_grade_settings(&cg_obj["midtones"])
        } else {
            ColorGradeSettings::default()
        },
        color_grading_highlights: if is_visible("colorGrading") {
            parse_color_grade_settings(&cg_obj["highlights"])
        } else {
            ColorGradeSettings::default()
        },
        color_grading_global: if is_visible("colorGrading") {
            parse_color_grade_settings(&cg_obj["global"])
        } else {
            ColorGradeSettings::default()
        },
        color_grading_blending: if is_visible("colorGrading") {
            cg_obj["blending"].as_f64().unwrap_or(50.0) as f32 / SCALES.color_grading_blending
        } else {
            0.5
        },
        color_grading_balance: if is_visible("colorGrading") {
            cg_obj["balance"].as_f64().unwrap_or(0.0) as f32 / SCALES.color_grading_balance
        } else {
            0.0
        },
        _pad5: 0.0,
        _pad6: 0.0,

        color_calibration: if is_visible("colorCalibration") {
            let calibration = adj.get("colorCalibration").cloned().unwrap_or_default();
            ColorCalibrationSettings {
                shadows_tint: calibration["shadowsTint"].as_f64().unwrap_or(0.0) as f32
                    / SCALES.color_calibration_hue,
                red_hue: calibration["redHue"].as_f64().unwrap_or(0.0) as f32
                    / SCALES.color_calibration_hue,
                red_saturation: calibration["redSaturation"].as_f64().unwrap_or(0.0) as f32
                    / SCALES.color_calibration_saturation,
                green_hue: calibration["greenHue"].as_f64().unwrap_or(0.0) as f32
                    / SCALES.color_calibration_hue,
                green_saturation: calibration["greenSaturation"].as_f64().unwrap_or(0.0) as f32
                    / SCALES.color_calibration_saturation,
                blue_hue: calibration["blueHue"].as_f64().unwrap_or(0.0) as f32
                    / SCALES.color_calibration_hue,
                blue_saturation: calibration["blueSaturation"].as_f64().unwrap_or(0.0) as f32
                    / SCALES.color_calibration_saturation,
                _pad1: 0.0,
            }
        } else {
            ColorCalibrationSettings::default()
        },

        hsl: if is_visible("colorMixer") {
            parse_hsl_adjustments(&adj.get("hsl").cloned().unwrap_or_default())
        } else {
            [HslColor::default(); 8]
        },
        luma_curve: convert_points_to_aligned(luma_points.clone()),
        red_curve: convert_points_to_aligned(red_points.clone()),
        green_curve: convert_points_to_aligned(green_points.clone()),
        blue_curve: convert_points_to_aligned(blue_points.clone()),
        luma_curve_count: luma_points.len() as u32,
        red_curve_count: red_points.len() as u32,
        green_curve_count: green_points.len() as u32,
        blue_curve_count: blue_points.len() as u32,
        halation_hue_shift: own_or_global(
            "halation",
            "halationHue",
            1.0,
            DEFAULT_HALATION_HUE as f32,
            global.halation_hue_shift,
        ),
        _pad_end5: 0.0,
        _pad_end6: 0.0,
        _pad_end7: 0.0,
    }
}

pub fn get_all_adjustments_from_json(
    js_adjustments: &serde_json::Value,
    is_raw: bool,
    tonemapper_override: Option<u32>,
) -> AllAdjustments {
    let global = get_global_adjustments_from_json(js_adjustments, is_raw, tonemapper_override);
    let mut mask_adjustments = [MaskAdjustments::default(); MAX_MASKS];
    let mut mask_count = 0;

    let mask_definitions: Vec<MaskDefinition> = js_adjustments
        .get("masks")
        .and_then(|m| serde::Deserialize::deserialize(m).ok())
        .unwrap_or_default();

    for (i, mask_def) in mask_definitions
        .iter()
        .filter(|m| m.visible)
        .enumerate()
        .take(MAX_MASKS)
    {
        mask_adjustments[i] = get_mask_adjustments_from_json(&mask_def.adjustments, &global);
        mask_adjustments[i].blend_mode = match mask_def.blend_mode.as_str() {
            "darken" => 1,
            "multiply" => 2,
            "colorBurn" => 3,
            "linearBurn" => 4,
            "lighten" => 5,
            "screen" => 6,
            "colorDodge" => 7,
            "linearDodge" => 8,
            "overlay" => 9,
            "softLight" => 10,
            "hardLight" => 11,
            "vividLight" => 12,
            "linearLight" => 13,
            "pinLight" => 14,
            "hardMix" => 15,
            "hue" => 16,
            "saturation" => 17,
            "color" => 18,
            "luminosity" => 19,
            _ => 0,
        };
        mask_count += 1;
    }

    AllAdjustments {
        global,
        mask_adjustments,
        mask_count,
        tile_offset_x: 0,
        tile_offset_y: 0,
        mask_atlas_cols: 1,
    }
}

/// `get_all_adjustments_from_json` for rendering the photo at `path`, with what depends on the
/// file itself: Natural's exposure compensation and the white in Kelvin.
pub fn get_adjustments_for_file(
    js_adjustments: &serde_json::Value,
    is_raw: bool,
    tonemapper_override: Option<u32>,
    path: &str,
) -> AllAdjustments {
    let mut adjustments =
        get_all_adjustments_from_json(js_adjustments, is_raw, tonemapper_override);
    crate::baseline_exposure::apply_natural_exposure(&mut adjustments, path);
    crate::white_balance::apply(&mut adjustments, js_adjustments, path);
    adjustments
}

#[derive(Clone)]
pub struct GpuContext {
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
    pub limits: wgpu::Limits,
    /// Whether the graphics card calculates with 16-bit floats (AI Object Removal needs them).
    pub has_half_precision: bool,
    pub display: Arc<std::sync::Mutex<Option<WgpuDisplay>>>,
    /// Built on first use and shared by every `GpuProcessor` of this context.
    pub pipelines: Arc<std::sync::OnceLock<Arc<crate::gpu_processing::GpuPipelines>>>,
    /// The compute stages of `gpu_compute`, built on first use (or by the warm-up thread).
    pub compute: Arc<std::sync::OnceLock<crate::gpu_compute::ComputePipelines>>,
}

impl GpuContext {
    pub fn pipelines(&self) -> Arc<crate::gpu_processing::GpuPipelines> {
        self.pipelines
            .get_or_init(|| Arc::new(crate::gpu_processing::GpuPipelines::new(&self.device)))
            .clone()
    }

    pub fn compute(&self) -> &crate::gpu_compute::ComputePipelines {
        self.compute
            .get_or_init(|| crate::gpu_compute::ComputePipelines::new(&self.device))
    }
}

#[inline(always)]
fn rgb_to_yc_only(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let y = 0.299 * r + 0.587 * g + 0.114 * b;
    let cb = -0.168736 * r - 0.331264 * g + 0.5 * b;
    let cr = 0.5 * r - 0.418688 * g - 0.081312 * b;
    (y, cb, cr)
}

#[inline(always)]
fn yc_to_rgb(y: f32, cb: f32, cr: f32) -> (f32, f32, f32) {
    let r = y + 1.402 * cr;
    let g = y - 0.344136 * cb - 0.714136 * cr;
    let b = y + 1.772 * cb;
    (r, g, b)
}

/// The former RAW pre-sharpening's default amount, kept for Super Resolution's input.
const UPSCALE_PRESHARPEN: f32 = 0.35;

/// Base colour noise reduction (the preprocessing setting): a cross-bilateral filter on the
/// chroma, guided by luma. `color_nr_inv_sigma` is the inverse edge sigma (> 0).
pub fn reduce_colour_noise(image: &mut DynamicImage, color_nr_inv_sigma: f32) {
    let mut buffer = image.to_rgb32f();
    let w = buffer.width() as usize;
    let h = buffer.height() as usize;

    let mut ycbcr_buffer = vec![0.0f32; w * h * 3];

    let src = buffer.as_raw();

    ycbcr_buffer
        .par_chunks_mut(3)
        .zip(src.par_chunks(3))
        .for_each(|(dest, pixel)| {
            let (y, cb, cr) = rgb_to_yc_only(pixel[0], pixel[1], pixel[2]);
            dest[0] = y;
            dest[1] = cb;
            dest[2] = cr;
        });

    if color_nr_inv_sigma > 0.0 {
        let base_inv_sigma = color_nr_inv_sigma;
        const OFFSETS: [isize; 3] = [-5, -1, 3];
        const OFFSET_SQUARES: [f32; 3] = [25.0, 1.0, 9.0];

        buffer
            .par_chunks_mut(w * 3)
            .enumerate()
            .for_each(|(y, row)| {
                let row_offset = y * w;
                let h_isize = h as isize;
                let w_isize = w as isize;
                let y_isize = y as isize;

                for x in 0..w {
                    let center_idx = (row_offset + x) * 3;

                    let cy = ycbcr_buffer[center_idx];
                    let ccb = ycbcr_buffer[center_idx + 1];
                    let ccr = ycbcr_buffer[center_idx + 2];

                    let mut cb_sum = 0.0;
                    let mut cr_sum = 0.0;
                    let mut w_sum = 0.0;

                    for (ki, &ky) in OFFSETS.iter().enumerate() {
                        let sy = y_isize + ky;
                        if sy < 0 || sy >= h_isize {
                            continue;
                        }

                        let neighbor_row_idx = (sy as usize) * w;
                        let ky_sq_div_50 = OFFSET_SQUARES[ki] * 0.02;

                        for (kj, &kx) in OFFSETS.iter().enumerate() {
                            let sx = (x as isize) + kx;
                            if sx < 0 || sx >= w_isize {
                                continue;
                            }

                            let neighbor_idx = (neighbor_row_idx + sx as usize) * 3;

                            let neighbor_y = ycbcr_buffer[neighbor_idx];
                            let y_diff = (cy - neighbor_y).abs();

                            let val = y_diff * base_inv_sigma;
                            let spatial_penalty = OFFSET_SQUARES[kj] * 0.02 + ky_sq_div_50;

                            let weight = 1.0 / (1.0 + val * val + spatial_penalty);

                            cb_sum += ycbcr_buffer[neighbor_idx + 1] * weight;
                            cr_sum += ycbcr_buffer[neighbor_idx + 2] * weight;
                            w_sum += weight;
                        }
                    }

                    let (out_cb, out_cr) = if w_sum > 1e-4 {
                        let inv_w_sum = 1.0 / w_sum;
                        let filtered_cb = cb_sum * inv_w_sum;
                        let filtered_cr = cr_sum * inv_w_sum;

                        let orig_mag_sq = ccb * ccb + ccr * ccr;
                        let filt_mag_sq = filtered_cb * filtered_cb + filtered_cr * filtered_cr;

                        if filt_mag_sq > orig_mag_sq && orig_mag_sq > 1e-12 {
                            let scale = (orig_mag_sq / filt_mag_sq).sqrt();
                            (filtered_cb * scale, filtered_cr * scale)
                        } else {
                            (filtered_cb, filtered_cr)
                        }
                    } else {
                        (ccb, ccr)
                    };

                    let (r, g, b) = yc_to_rgb(cy, out_cb, out_cr);

                    let o = x * 3;
                    row[o] = r.clamp(0.0, 1.0);
                    row[o + 1] = g.clamp(0.0, 1.0);
                    row[o + 2] = b.clamp(0.0, 1.0);
                }
            });
    }

    *image = DynamicImage::ImageRgb32F(buffer);
}

/// The fork's former RAW pre-sharpening at its default amount. Capture sharpening replaced it,
/// but Super Resolution's model was trained on pre-sharpened photos, so its RAW input still
/// gets it (owner decision C3, 2026-12-05).
pub fn presharpen_for_upscale(buffer: &mut image::Rgb32FImage) {
    let luma: Vec<f32> = buffer
        .as_raw()
        .par_chunks_exact(3)
        .map(|p| rgb_to_yc_only(p[0], p[1], p[2]).0)
        .collect();
    apply_gentle_detail_enhance(buffer, &luma, UPSCALE_PRESHARPEN);
}

fn apply_gentle_detail_enhance(
    buffer: &mut image::ImageBuffer<image::Rgb<f32>, Vec<f32>>,
    luma: &[f32],
    amount: f32,
) {
    let w = buffer.width() as usize;
    let h = buffer.height() as usize;

    let mut temp_blur = vec![0.0; w * h];
    let radius = 2i32;

    temp_blur
        .par_chunks_mut(w)
        .enumerate()
        .for_each(|(y, row)| {
            let row_offset = y * w;
            for (x, row_val) in row.iter_mut().enumerate() {
                let mut sum = 0.0;
                let mut count = 0;
                for kx in -radius..=radius {
                    let sx = (x as i32 + kx).clamp(0, (w as i32) - 1) as usize;
                    sum += luma[row_offset + sx];
                    count += 1;
                }
                *row_val = sum / count as f32;
            }
        });

    let output = buffer.as_mut();

    output
        .par_chunks_mut(w * 3)
        .enumerate()
        .for_each(|(y, rgb_row)| {
            for x in 0..w {
                let mut blur_sum = 0.0;
                let mut count = 0;
                for ky in -radius..=radius {
                    let sy = (y as i32 + ky).clamp(0, (h as i32) - 1) as usize;
                    blur_sum += temp_blur[sy * w + x];
                    count += 1;
                }
                let blurred_val = blur_sum / count as f32;

                let original_luma = luma[y * w + x];

                let detail = original_luma - blurred_val;

                let edge_strength = detail.abs();
                let adaptive_amount = if edge_strength > 0.1 {
                    amount * 0.3
                } else {
                    amount
                };
                let boost = detail * adaptive_amount;

                let r_idx = x * 3;
                let g_idx = r_idx + 1;
                let b_idx = r_idx + 2;

                let r = rgb_row[r_idx];
                let g = rgb_row[g_idx];
                let b = rgb_row[b_idx];

                let new_r = r + boost;
                let new_g = g + boost;
                let new_b = b + boost;

                let max_val = new_r.max(new_g).max(new_b);
                let min_val = new_r.min(new_g).min(new_b);

                let scale = if max_val > 1.0 || min_val < 0.0 {
                    if max_val > 1.0 && min_val < 0.0 {
                        0.0
                    } else if max_val > 1.0 {
                        (1.0 - r.max(g).max(b)) / boost.max(0.001)
                    } else {
                        r.min(g).min(b) / (-boost).max(0.001)
                    }
                } else {
                    1.0
                };

                let safe_boost = boost * scale.clamp(0.0, 1.0);

                rgb_row[r_idx] = (r + safe_boost).clamp(0.0, 1.0);
                rgb_row[g_idx] = (g + safe_boost).clamp(0.0, 1.0);
                rgb_row[b_idx] = (b + safe_boost).clamp(0.0, 1.0);
            }
        });
}

#[derive(Serialize, Clone)]
pub struct HistogramData {
    red: Vec<f32>,
    green: Vec<f32>,
    blue: Vec<f32>,
    luma: Vec<f32>,
    /// Red, green, blue: whether any pixel is clipped to black (0) or white (255),
    /// for the histogram's clipping indicators. Read from the counts before
    /// smoothing, so a single clipped pixel counts.
    #[serde(rename = "shadowClipping")]
    shadow_clipping: [bool; 3],
    #[serde(rename = "highlightClipping")]
    highlight_clipping: [bool; 3],
}

/// Colours the shader paints over clipped pixels when the clipping warning is on.
const HIGHLIGHT_WARNING_RGB: [usize; 3] = [255, 0, 0];
const SHADOW_WARNING_RGB: [usize; 3] = [0, 0, 255];

#[derive(Clone, Copy)]
struct HistogramCounts {
    /// Red, green, blue, luma.
    bins: [[u32; 256]; 4],
    highlight_warnings: u32,
    shadow_warnings: u32,
}

impl HistogramCounts {
    fn new() -> Self {
        Self {
            bins: [[0; 256]; 4],
            highlight_warnings: 0,
            shadow_warnings: 0,
        }
    }

    /// Adds one 8-bit pixel. With the clipping warning on, a warning-coloured
    /// pixel stands for a clipped pixel whose real colour is unknown: it is
    /// counted as clipped in every channel and left out of the histogram.
    fn add(&mut self, rgb: [usize; 3], clipping_overlay: bool) {
        if clipping_overlay && rgb == HIGHLIGHT_WARNING_RGB {
            self.highlight_warnings += 1;
            return;
        }
        if clipping_overlay && rgb == SHADOW_WARNING_RGB {
            self.shadow_warnings += 1;
            return;
        }
        let [r, g, b] = rgb;
        self.bins[0][r] += 1;
        self.bins[1][g] += 1;
        self.bins[2][b] += 1;
        let luma = (r * 218 + g * 732 + b * 74) >> 10;
        self.bins[3][luma.min(255)] += 1;
    }

    fn merge(mut self, other: Self) -> Self {
        for (bins, other_bins) in self.bins.iter_mut().zip(other.bins.iter()) {
            for (count, other_count) in bins.iter_mut().zip(other_bins.iter()) {
                *count += other_count;
            }
        }
        self.highlight_warnings += other.highlight_warnings;
        self.shadow_warnings += other.shadow_warnings;
        self
    }

    fn clipping(&self) -> ([bool; 3], [bool; 3]) {
        let channel_clipped =
            |bin: usize, warnings: u32| [0, 1, 2].map(|c| warnings > 0 || self.bins[c][bin] > 0);
        (
            channel_clipped(0, self.shadow_warnings),
            channel_clipped(255, self.highlight_warnings),
        )
    }
}

pub fn calculate_histogram_from_image(
    image: &DynamicImage,
    clipping_overlay: bool,
) -> Result<HistogramData, String> {
    let counts = match image {
        DynamicImage::ImageRgb32F(f32_img) => f32_img
            .as_raw()
            .par_chunks(30_000)
            .fold(HistogramCounts::new, |mut acc, chunk| {
                for pixel in chunk.chunks_exact(3).step_by(2) {
                    // Rounded like the 8-bit output, so level 0 and 255 mean clipped there too.
                    let rgb =
                        [0, 1, 2].map(|c| (pixel[c].clamp(0.0, 1.0) * 255.0).round() as usize);
                    acc.add(rgb, clipping_overlay);
                }
                acc
            })
            .reduce(HistogramCounts::new, HistogramCounts::merge),
        _ => image
            .to_rgb8()
            .as_raw()
            .par_chunks(30_000)
            .fold(HistogramCounts::new, |mut acc, chunk| {
                for pixel in chunk.chunks_exact(3).step_by(2) {
                    acc.add(
                        [pixel[0] as usize, pixel[1] as usize, pixel[2] as usize],
                        clipping_overlay,
                    );
                }
                acc
            })
            .reduce(HistogramCounts::new, HistogramCounts::merge),
    };

    let (shadow_clipping, highlight_clipping) = counts.clipping();
    let [mut red, mut green, mut blue, mut luma] = counts
        .bins
        .map(|bins| bins.into_iter().map(|c| c as f32).collect::<Vec<f32>>());

    let smoothing_sigma = 2.0;
    apply_gaussian_smoothing(&mut red, smoothing_sigma);
    apply_gaussian_smoothing(&mut green, smoothing_sigma);
    apply_gaussian_smoothing(&mut blue, smoothing_sigma);
    apply_gaussian_smoothing(&mut luma, smoothing_sigma);

    normalize_histogram_range(&mut red, 0.99);
    normalize_histogram_range(&mut green, 0.99);
    normalize_histogram_range(&mut blue, 0.99);
    normalize_histogram_range(&mut luma, 0.99);

    Ok(HistogramData {
        red,
        green,
        blue,
        luma,
        shadow_clipping,
        highlight_clipping,
    })
}

fn apply_gaussian_smoothing(histogram: &mut [f32], sigma: f32) {
    if sigma <= 0.0 {
        return;
    }

    let kernel_radius = (sigma * 3.0).ceil() as usize;
    if kernel_radius == 0 || kernel_radius >= histogram.len() {
        return;
    }

    let kernel_size = 2 * kernel_radius + 1;
    let mut kernel = vec![0.0; kernel_size];
    let mut kernel_sum = 0.0;

    let two_sigma_sq = 2.0 * sigma * sigma;
    for (i, kernel_val) in kernel.iter_mut().enumerate() {
        let x = (i as i32 - kernel_radius as i32) as f32;
        let val = (-x * x / two_sigma_sq).exp();
        *kernel_val = val;
        kernel_sum += val;
    }

    if kernel_sum > 0.0 {
        for val in &mut kernel {
            *val /= kernel_sum;
        }
    }

    let original = histogram.to_owned();
    let len = histogram.len();

    for (i, hist_val) in histogram.iter_mut().enumerate() {
        let mut smoothed_val = 0.0;
        for (k, &kernel_val) in kernel.iter().enumerate() {
            let offset = k as i32 - kernel_radius as i32;
            let sample_index = i as i32 + offset;
            let clamped_index = sample_index.clamp(0, len as i32 - 1) as usize;
            smoothed_val += original[clamped_index] * kernel_val;
        }
        *hist_val = smoothed_val;
    }
}

fn normalize_histogram_range(histogram: &mut [f32], percentile_clip: f32) {
    if histogram.is_empty() {
        return;
    }

    let mut sorted_data = histogram.to_owned();
    sorted_data.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let clip_index = ((sorted_data.len() - 1) as f32 * percentile_clip).round() as usize;
    let max_val = sorted_data[clip_index.min(sorted_data.len() - 1)];

    if max_val > 1e-6 {
        let scale_factor = 1.0 / max_val;
        for value in histogram.iter_mut() {
            *value = (*value * scale_factor).min(1.0);
        }
    } else {
        for value in histogram.iter_mut() {
            *value = 0.0;
        }
    }
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WaveformData {
    pub rgb: String,
    pub luma: String,
    pub parade: String,
    pub vectorscope: String,
    pub width: u32,
    pub height: u32,
}

pub fn calculate_waveform_from_image(
    image: &DynamicImage,
    active_channel: Option<&str>,
) -> Result<WaveformData, String> {
    const W: usize = 256;
    const H: usize = 256;

    let (orig_w, orig_h) = image.dimensions();
    if orig_w == 0 || orig_h == 0 {
        return Err("Image has zero dimensions.".to_string());
    }

    let do_rgb = active_channel.is_none() || active_channel == Some("rgb");
    let do_luma =
        active_channel.is_none() || active_channel == Some("luma") || active_channel == Some("rgb");
    let do_parade = active_channel.is_none() || active_channel == Some("parade");
    let do_vectorscope = active_channel.is_none() || active_channel == Some("vectorscope");

    let mut red_bins = if do_rgb { vec![0u32; W * H] } else { vec![] };
    let mut green_bins = if do_rgb { vec![0u32; W * H] } else { vec![] };
    let mut blue_bins = if do_rgb { vec![0u32; W * H] } else { vec![] };
    let mut luma_bins = if do_luma { vec![0u32; W * H] } else { vec![] };
    let mut parade_bins = if do_parade { vec![0u32; W * H] } else { vec![] };
    let mut vector_bins = if do_vectorscope {
        vec![0u32; W * H]
    } else {
        vec![]
    };

    let x_scale = W as f32 / orig_w as f32;
    let mut x_buckets = vec![0usize; orig_w as usize];

    let mut x_buckets_parade_r = vec![0usize; orig_w as usize];
    let mut x_buckets_parade_g = vec![0usize; orig_w as usize];
    let mut x_buckets_parade_b = vec![0usize; orig_w as usize];

    for x in 0..(orig_w as usize) {
        x_buckets[x] = ((x as f32 * x_scale) as usize).min(W - 1);
        if do_parade {
            let relative_x = x as f32 / orig_w as f32;
            x_buckets_parade_r[x] = (relative_x * 82.0) as usize % 82;
            x_buckets_parade_g[x] = 87 + (relative_x * 82.0) as usize % 82;
            x_buckets_parade_b[x] = 174 + (relative_x * 82.0) as usize % 82;
        }
    }

    let mut process_pixel = |r: u8, g: u8, b: u8, out_x: usize, orig_x: usize| {
        if do_rgb {
            red_bins[(255 - r as usize) * W + out_x] += 1;
            green_bins[(255 - g as usize) * W + out_x] += 1;
            blue_bins[(255 - b as usize) * W + out_x] += 1;
        }
        if do_luma {
            let l = ((r as u32 * 218 + g as u32 * 732 + b as u32 * 74) >> 10).min(255) as usize;
            luma_bins[(255 - l) * W + out_x] += 1;
        }
        if do_parade {
            parade_bins[(255 - r as usize) * W + x_buckets_parade_r[orig_x]] += 1;
            parade_bins[(255 - g as usize) * W + x_buckets_parade_g[orig_x]] += 1;
            parade_bins[(255 - b as usize) * W + x_buckets_parade_b[orig_x]] += 1;
        }
        if do_vectorscope {
            let r_f = r as f32;
            let g_f = g as f32;
            let b_f = b as f32;

            let mut cb = (-0.1146 * r_f - 0.3854 * g_f + 0.5 * b_f) * 0.836;
            let mut cr = (0.5 * r_f - 0.4542 * g_f - 0.0458 * b_f) * 0.836;

            let dist_sq = cb * cb + cr * cr;
            if dist_sq > 16129.0 {
                let scale = 127.0 / dist_sq.sqrt();
                cb *= scale;
                cr *= scale;
            }

            let vx = (cb + 128.0).clamp(0.0, 255.0) as usize;
            let vy = (128.0 - cr).clamp(0.0, 255.0) as usize;
            vector_bins[vy * W + vx] += 1;
        }
    };

    match image {
        DynamicImage::ImageRgb32F(f32_img) => {
            let raw = f32_img.as_raw();
            let stride = orig_w as usize * 3;
            for y in 0..(orig_h as usize) {
                let row = y * stride;
                for (x, &x_bucket) in x_buckets.iter().enumerate() {
                    let i = row + x * 3;
                    process_pixel(
                        (raw[i].clamp(0.0, 1.0) * 255.0) as u8,
                        (raw[i + 1].clamp(0.0, 1.0) * 255.0) as u8,
                        (raw[i + 2].clamp(0.0, 1.0) * 255.0) as u8,
                        x_bucket,
                        x,
                    );
                }
            }
        }
        _ => {
            let rgb = image.to_rgb8();
            let raw = rgb.as_raw();
            let stride = orig_w as usize * 3;
            for y in 0..(orig_h as usize) {
                let row = y * stride;
                for (x, &x_bucket) in x_buckets.iter().enumerate() {
                    let i = row + x * 3;
                    process_pixel(raw[i], raw[i + 1], raw[i + 2], x_bucket, x);
                }
            }
        }
    }

    let build_lut = |bins: &[u32], do_calc: bool| -> (Vec<u8>, u32) {
        if !do_calc {
            return (vec![0; 1], 0);
        }
        let max_val = *bins.iter().max().unwrap_or(&0);
        if max_val == 0 {
            return (vec![0; 1], 0);
        }
        let scale = 255.0 / (1.0 + max_val as f32).ln();
        let lut = (0..=max_val)
            .map(|v| {
                if v == 0 {
                    0
                } else {
                    ((1.0 + v as f32).ln() * scale) as u8
                }
            })
            .collect();
        (lut, max_val)
    };

    let (lut_r, max_r) = build_lut(&red_bins, do_rgb);
    let (lut_g, max_g) = build_lut(&green_bins, do_rgb);
    let (lut_b, max_b) = build_lut(&blue_bins, do_rgb);
    let (lut_l, max_l) = build_lut(&luma_bins, do_luma);
    let (lut_p, max_p) = build_lut(&parade_bins, do_parade);
    let (lut_v, max_v) = build_lut(&vector_bins, do_vectorscope);

    let pixel_count = W * H;
    let byte_count = pixel_count * 4;

    let mut rgba_rgb = if do_rgb {
        vec![0u8; byte_count]
    } else {
        vec![]
    };
    let mut rgba_luma = if do_luma {
        vec![0u8; byte_count]
    } else {
        vec![]
    };
    let mut rgba_parade = if do_parade {
        vec![0u8; byte_count]
    } else {
        vec![]
    };
    let mut rgba_vector = if do_vectorscope {
        vec![0u8; byte_count]
    } else {
        vec![]
    };

    for i in 0..pixel_count {
        let x = i % W;
        let y = i / W;
        let off = i * 4;

        if do_rgb {
            let r = if red_bins[i] <= max_r {
                lut_r[red_bins[i] as usize]
            } else {
                0
            };
            let g = if green_bins[i] <= max_g {
                lut_g[green_bins[i] as usize]
            } else {
                0
            };
            let b = if blue_bins[i] <= max_b {
                lut_b[blue_bins[i] as usize]
            } else {
                0
            };
            if r > 0 || g > 0 || b > 0 {
                rgba_rgb[off] = r;
                rgba_rgb[off + 1] = g;
                rgba_rgb[off + 2] = b;
                rgba_rgb[off + 3] = r.max(g).max(b);
            }
        }

        if do_luma && luma_bins[i] > 0 && luma_bins[i] <= max_l {
            let l = lut_l[luma_bins[i] as usize];
            rgba_luma[off] = 255;
            rgba_luma[off + 1] = 255;
            rgba_luma[off + 2] = 255;
            rgba_luma[off + 3] = l;
        }

        if do_parade && parade_bins[i] > 0 && parade_bins[i] <= max_p {
            let bright = lut_p[parade_bins[i] as usize];
            if x < 82 {
                rgba_parade[off] = 255;
                rgba_parade[off + 3] = bright;
            } else if (87..169).contains(&x) {
                rgba_parade[off + 1] = 255;
                rgba_parade[off + 3] = bright;
            } else if x >= 174 {
                rgba_parade[off + 2] = 255;
                rgba_parade[off + 3] = bright;
            }
        }

        if do_vectorscope {
            let val = vector_bins[i];

            let dx = x as f32 - 128.0;
            let dy = 128.0 - y as f32;
            let min_d = dx.abs().min(dy.abs());
            let dist = (dx * dx + dy * dy).sqrt();

            if val > 0 && val <= max_v {
                let bright = lut_v[val as usize];

                let y_mid = 128.0;
                rgba_vector[off] = (y_mid + 1.402 * (dy / 0.836)).clamp(0.0, 255.0) as u8;
                rgba_vector[off + 1] = (y_mid - 0.344136 * (dx / 0.836) - 0.714136 * (dy / 0.836))
                    .clamp(0.0, 255.0) as u8;
                rgba_vector[off + 2] = (y_mid + 1.772 * (dx / 0.836)).clamp(0.0, 255.0) as u8;
                rgba_vector[off + 3] = bright;
            } else if min_d <= 1.0 {
                let alpha = (40.0 - min_d * 30.0).clamp(0.0, 255.0) as u8;
                rgba_vector[off] = 255;
                rgba_vector[off + 1] = 255;
                rgba_vector[off + 2] = 255;
                rgba_vector[off + 3] = alpha;
            } else if (dist - 127.0).abs() < 0.8 || (dist - 64.0).abs() < 0.8 {
                rgba_vector[off] = 255;
                rgba_vector[off + 1] = 255;
                rgba_vector[off + 2] = 255;
                rgba_vector[off + 3] = 15;
            } else if dx < 0.0 && dy > 0.0 && (dy + 1.53 * dx).abs() < 1.0 {
                rgba_vector[off] = 255;
                rgba_vector[off + 1] = 200;
                rgba_vector[off + 2] = 150;
                rgba_vector[off + 3] = 120;
            }
        }
    }

    Ok(WaveformData {
        rgb: if do_rgb {
            BASE64.encode(&rgba_rgb)
        } else {
            String::new()
        },
        luma: if do_luma {
            BASE64.encode(&rgba_luma)
        } else {
            String::new()
        },
        parade: if do_parade {
            BASE64.encode(&rgba_parade)
        } else {
            String::new()
        },
        vectorscope: if do_vectorscope {
            BASE64.encode(&rgba_vector)
        } else {
            String::new()
        },
        width: W as u32,
        height: H as u32,
    })
}

pub fn perform_auto_analysis(image: &DynamicImage) -> AutoAdjustmentResults {
    const ANALYSIS_MAX_DIM: u32 = 1024;

    const LUMA_R: f32 = 0.2126;
    const LUMA_G: f32 = 0.7152;
    const LUMA_B: f32 = 0.0722;

    const EXPOSURE_MIDPOINT: f64 = 128.0;
    const EXPOSURE_SCALE: f64 = 0.125;
    const WHITE_POINT_HARD_LIMIT: usize = 245;
    const HIGHLIGHT_LUMA_THRESHOLD: usize = 240;
    const CLIPPED_LUMA_THRESHOLD: usize = 250;
    const HIGHLIGHT_PERCENT_THRESHOLD: f64 = 0.02;
    const CLIPPED_PERCENT_THRESHOLD: f64 = 0.005;
    const EXPOSURE_CEILING: f64 = 250.0;

    const TARGET_RANGE: f64 = 220.0;
    const CONTRAST_SCALE: f64 = 10.0;
    const HIGHLIGHT_CONTRAST_REDUCE: f64 = 0.5;

    const SHADOW_LUMA_MAX: usize = 32;
    const SHADOW_PERCENT_THRESHOLD: f64 = 0.05;
    const SHADOW_BOOST_SCALE: f64 = 35.0;
    const SHADOW_MAX: f64 = 44.0;
    const HIGHLIGHT_BOOST_SCALE: f64 = 92.0;
    const HIGHLIGHT_MAX: f64 = 50.0;

    const VIBRANCY_SAT_THRESHOLD: f32 = 0.2;
    const VIBRANCY_SCALE: f64 = 120.0;

    const DEHAZE_RANGE_THRESHOLD: f64 = 120.0;
    const DEHAZE_SAT_THRESHOLD: f32 = 0.15;
    const DEHAZE_SCALE: f64 = 35.0;
    const CLARITY_RANGE_THRESHOLD: f64 = 180.0;
    const CLARITY_SCALE: f64 = 50.0;

    const VIGNETTE_CENTER_LOW: f32 = 0.25;
    const VIGNETTE_CENTER_HIGH: f32 = 0.75;

    const VIGNETTE_SCALE: f64 = 100.0;
    const VIGNETTE_CENTRE_DIFF_THRESHOLD: f32 = 0.05;
    const CENTRE_SCALE: f64 = 100.0;
    const CENTRE_MAX: f64 = 60.0;

    const MID_GRAY: f64 = 128.0;
    const BLACKS_SCALE: f64 = 0.29;
    const WHITES_SCALE: f64 = 0.05;
    const EXPOSURE_OUTPUT_SCALE: f64 = 20.0;
    const BRIGHTNESS_SCALE: f64 = 0.007;

    let analysis_preview = downscale_f32_image(image, ANALYSIS_MAX_DIM, ANALYSIS_MAX_DIM);
    let rgb_image = analysis_preview.to_rgb8();
    let total_pixels = (rgb_image.width() * rgb_image.height()) as f64;

    let (width, height) = rgb_image.dimensions();
    let cx0 = (width as f32 * VIGNETTE_CENTER_LOW) as u32;
    let cx1 = (width as f32 * VIGNETTE_CENTER_HIGH) as u32;
    let cy0 = (height as f32 * VIGNETTE_CENTER_LOW) as u32;
    let cy1 = (height as f32 * VIGNETTE_CENTER_HIGH) as u32;

    let mut luma_hist = vec![0u32; 256];
    let mut mean_saturation = 0.0f32;
    let mut center_sum = 0.0f32;
    let mut edge_sum = 0.0f32;
    let mut center_n = 0u32;
    let mut edge_n = 0u32;

    for (x, y, pixel) in rgb_image.enumerate_pixels() {
        let r = pixel[0] as f32;
        let g = pixel[1] as f32;
        let b = pixel[2] as f32;

        let luma_f = LUMA_R * r + LUMA_G * g + LUMA_B * b;
        luma_hist[(luma_f.round() as usize).min(255)] += 1;

        let r_n = r / 255.0;
        let g_n = g / 255.0;
        let b_n = b / 255.0;
        let max_c = r_n.max(g_n).max(b_n);
        let min_c = r_n.min(g_n).min(b_n);
        if max_c > 0.0 {
            let s = (max_c - min_c) / max_c;
            mean_saturation += s;
        }

        let luma_norm = luma_f / 255.0;
        if x >= cx0 && x < cx1 && y >= cy0 && y < cy1 {
            center_sum += luma_norm;
            center_n += 1;
        } else {
            edge_sum += luma_norm;
            edge_n += 1;
        }
    }

    mean_saturation /= total_pixels as f32;

    let percentile = |hist: &Vec<u32>, p: f64| -> usize {
        let target = (total_pixels * p) as u32;
        let mut cumulative = 0u32;
        for (i, &v) in hist.iter().enumerate() {
            cumulative += v;
            if cumulative >= target {
                return i;
            }
        }
        255
    };

    let p1 = percentile(&luma_hist, 0.01);
    let p50 = percentile(&luma_hist, 0.50);
    let p99 = percentile(&luma_hist, 0.99);

    let black_point = p1;
    let white_point = p99;
    let range = (white_point as f64 - black_point as f64).max(1.0);

    let highlight_percent =
        luma_hist[HIGHLIGHT_LUMA_THRESHOLD..256].iter().sum::<u32>() as f64 / total_pixels;
    let clipped_percent =
        luma_hist[CLIPPED_LUMA_THRESHOLD..256].iter().sum::<u32>() as f64 / total_pixels;

    let mut exposure = (EXPOSURE_MIDPOINT - p50 as f64) * EXPOSURE_SCALE;

    if white_point > WHITE_POINT_HARD_LIMIT
        || highlight_percent > HIGHLIGHT_PERCENT_THRESHOLD
        || clipped_percent > CLIPPED_PERCENT_THRESHOLD
    {
        exposure = exposure.min(0.0);
    }

    if white_point as f64 + exposure > EXPOSURE_CEILING {
        exposure = EXPOSURE_CEILING - white_point as f64;
    }

    let mut contrast = 0.0f64;
    if range < TARGET_RANGE {
        contrast = ((TARGET_RANGE / range) - 1.0) * CONTRAST_SCALE;
    }
    if highlight_percent > HIGHLIGHT_PERCENT_THRESHOLD {
        contrast *= HIGHLIGHT_CONTRAST_REDUCE;
    }

    let shadow_percent = luma_hist[0..SHADOW_LUMA_MAX].iter().sum::<u32>() as f64 / total_pixels;

    let mut shadows = 0.0f64;
    if shadow_percent > SHADOW_PERCENT_THRESHOLD {
        shadows = (shadow_percent * SHADOW_BOOST_SCALE).min(SHADOW_MAX);
    }

    let mut highlights = 0.0f64;
    if highlight_percent > HIGHLIGHT_PERCENT_THRESHOLD {
        highlights = -(highlight_percent * HIGHLIGHT_BOOST_SCALE).min(HIGHLIGHT_MAX);
    }

    let mut vibrancy = 0.0f64;
    if mean_saturation < VIBRANCY_SAT_THRESHOLD {
        vibrancy = (VIBRANCY_SAT_THRESHOLD - mean_saturation) as f64 * VIBRANCY_SCALE;
    }

    let mut dehaze = 0.0f64;
    if range < DEHAZE_RANGE_THRESHOLD && mean_saturation < DEHAZE_SAT_THRESHOLD {
        dehaze = (1.0 - range / DEHAZE_RANGE_THRESHOLD) * DEHAZE_SCALE;
    }

    let mut clarity = 0.0f64;
    if range < CLARITY_RANGE_THRESHOLD {
        clarity = (1.0 - range / CLARITY_RANGE_THRESHOLD) * CLARITY_SCALE;
    }

    let mut vignette_amount = 0.0f64;
    let mut centre = 0.0f64;

    if center_n > 0 && edge_n > 0 {
        let c_avg = center_sum / center_n as f32;
        let e_avg = edge_sum / edge_n as f32;

        if e_avg < c_avg {
            let diff = c_avg - e_avg;
            vignette_amount = -(diff as f64 * VIGNETTE_SCALE);

            if diff > VIGNETTE_CENTRE_DIFF_THRESHOLD {
                centre = (diff as f64 * CENTRE_SCALE).min(CENTRE_MAX);
            }
        }
    }

    let mut adjusted_luma_hist = vec![0u32; 256];
    for pixel in rgb_image.pixels() {
        let r = pixel[0] as f64;
        let g = pixel[1] as f64;
        let b = pixel[2] as f64;
        let mut luma = LUMA_R as f64 * r + LUMA_G as f64 * g + LUMA_B as f64 * b;
        luma += exposure;
        luma = (luma - MID_GRAY) * (1.0 + contrast / 100.0) + MID_GRAY;
        adjusted_luma_hist[luma.clamp(0.0, 255.0).round() as usize] += 1;
    }

    let adj_p1 = percentile(&adjusted_luma_hist, 0.01);
    let adj_p50 = percentile(&adjusted_luma_hist, 0.50);
    let adj_p99 = percentile(&adjusted_luma_hist, 0.99);
    let blacks: f64 = -(adj_p1 as f64 * BLACKS_SCALE);
    let whites: f64 = (adj_p99 as f64 - 255.0) * WHITES_SCALE;
    let brightness: f64 = (MID_GRAY - adj_p50 as f64) * BRIGHTNESS_SCALE;

    AutoAdjustmentResults {
        exposure: (exposure / EXPOSURE_OUTPUT_SCALE).clamp(-5.0, 5.0),
        brightness: brightness.clamp(-5.0, 5.0),
        contrast: contrast.clamp(-100.0, 100.0),
        highlights: highlights.clamp(-100.0, 100.0),
        shadows: shadows.clamp(-100.0, 100.0),
        vibrancy: vibrancy.clamp(-100.0, 100.0),
        vignette_amount: vignette_amount.clamp(-100.0, 100.0),
        temperature: 0.0,
        tint: 0.0,
        dehaze: dehaze.clamp(-100.0, 100.0),
        clarity: clarity.clamp(-100.0, 100.0),
        centre: centre.clamp(-100.0, 100.0),
        whites: whites.clamp(-100.0, 100.0),
        blacks: blacks.clamp(-100.0, 100.0),
    }
}

/// Auto Adjust's settings for an edit whose Dehaze is `dehaze_version`.
pub fn auto_results_to_json(
    results: &AutoAdjustmentResults,
    dehaze_version: DehazeVersion,
) -> serde_json::Value {
    // Auto Adjust turns on the tools of the former Basic, Color and Effects sections, as it did
    // before section eyes became one per tool group.
    let section_visibility: serde_json::Map<String, serde_json::Value> =
        crate::adjustment_utils::LEGACY_VISIBILITY_GROUPS
            .iter()
            .filter(|(legacy, _)| matches!(*legacy, "basic" | "color" | "effects"))
            .flat_map(|(_, groups)| groups.iter())
            .map(|group| (group.to_string(), json!(true)))
            .collect();
    json!({
        "exposure": results.exposure,
        "brightness": results.brightness,
        "contrast": results.contrast,
        "highlights": results.highlights,
        "shadows": results.shadows,
        "vibrance": results.vibrancy,
        "vignetteAmount": results.vignette_amount,
        "clarity": results.clarity,
        "centré": results.centre,

        "dehaze": dehaze_version.auto_dehaze(results.dehaze),
        "sectionVisibility": section_visibility,
        "whites": results.whites,
        "blacks": results.blacks
    })
}

/// Auto Adjust for the photo open in Develop, whose edit's Dehaze is `dehaze_version`.
#[tauri::command]
pub async fn calculate_auto_adjustments(
    dehaze_version: Option<u64>,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let original_image = state
        .original_image
        .lock()
        .unwrap()
        .as_ref()
        .ok_or("No image loaded for auto adjustments")?
        .image
        .clone();

    crate::blocking_command::run_blocking(move || {
        Ok(auto_results_to_json(
            &perform_auto_analysis(&original_image),
            DehazeVersion::from_number(dehaze_version),
        ))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::{
        AllAdjustments, DEFAULT_GLOW_HUE, GeometryParams, GlobalAdjustments, MAX_POINT_COLORS,
        MaskAdjustments, build_transform_matrix, calculate_histogram_from_image,
        compute_transform_constrain_scale, get_geometry_params_from_json,
        get_global_adjustments_from_json, get_mask_adjustments_from_json, inverse_transform_point,
        is_geometry_identity, is_image_edited, transform_covers_output, transform_point,
        unwarp_image_geometry, warp_image_geometry, with_crop_scaled,
    };
    use crate::lens_correction::{LensCorrectionVersion, LensProfile, olympus_12_40_profile};
    use image::{DynamicImage, Rgb, Rgb32FImage};
    use serde_json::json;
    use std::borrow::Cow;
    use std::mem::size_of;

    #[test]
    fn sidecar_fields_from_a_newer_version_survive_a_rewrite() {
        let sidecar = json!({
            "version": 1,
            "rating": 3,
            "adjustments": { "exposure": 0.5 },
            "futureFeature": { "enabled": true },
        });
        let mut metadata: super::ImageMetadata = serde_json::from_value(sidecar).unwrap();
        assert_eq!(metadata.unknown_fields.len(), 1);
        metadata.rating = 4;
        let rewritten = serde_json::to_value(&metadata).unwrap();
        assert_eq!(rewritten["futureFeature"], json!({ "enabled": true }));
        assert_eq!(rewritten["rating"], 4);
        assert!(
            serde_json::to_value(super::ImageMetadata::default()).unwrap()["futureFeature"]
                .is_null()
        );
    }

    #[test]
    fn crops_move_onto_a_larger_base_and_nothing_else_changes() {
        let edit = json!({
            "crop": { "x": 10.0, "y": 20.0, "width": 300.0, "height": 200.0 },
            "exposure": 0.5,
        });
        assert!(matches!(with_crop_scaled(&edit, 1.0), Cow::Borrowed(_)));
        let scaled = with_crop_scaled(&edit, 2.0);
        assert_eq!(
            scaled["crop"],
            json!({ "x": 20.0, "y": 40.0, "width": 600.0, "height": 400.0 })
        );
        assert_eq!(scaled["exposure"], 0.5);
        let uncropped = json!({ "crop": null });
        assert!(matches!(
            with_crop_scaled(&uncropped, 2.0),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn ai_base_stages_count_as_edits() {
        assert!(is_image_edited(
            &json!({ "aiUpscaleEnabled": true }),
            false,
            None
        ));
        assert!(is_image_edited(
            &json!({ "aiDenoiseEnabled": true }),
            false,
            None
        ));
    }

    #[test]
    fn the_dehaze_version_alone_is_no_edit() {
        assert!(!is_image_edited(&json!({ "dehazeVersion": 2 }), true, None));
        assert!(is_image_edited(
            &json!({ "dehazeVersion": 2, "dehaze": 10 }),
            true,
            None
        ));
        let version = |edit| get_global_adjustments_from_json(&edit, true, None).dehaze_version;
        assert_eq!(version(json!({})), 1);
        assert_eq!(version(json!({ "dehazeVersion": 2 })), 2);
    }

    #[test]
    fn monochrome_defaults_to_disabled() {
        let adjustments = get_global_adjustments_from_json(&json!({}), false, None);
        assert_eq!(adjustments.monochrome, 0);
    }

    #[test]
    fn constrain_crop_is_identity_without_a_transform() {
        let params = GeometryParams::default();
        let scale = compute_transform_constrain_scale(&params, 1600.0, 1000.0);
        assert!((scale - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn constrain_crop_fills_rotated_output() {
        let params = GeometryParams {
            rotate: 18.0,
            ..GeometryParams::default()
        };
        let scale = compute_transform_constrain_scale(&params, 1600.0, 1000.0);
        assert!(scale > 1.0);
        let constrained = build_transform_matrix(&params, 1600.0, 1000.0, scale);
        assert!(transform_covers_output(&constrained, 1600.0, 1000.0));
    }

    #[test]
    fn constrain_crop_zooms_after_the_perspective() {
        let (width, height) = (1600.0, 1000.0);
        let params = GeometryParams {
            vertical: 40.0,
            horizontal: -15.0,
            rotate: 3.0,
            x_offset: 4.0,
            constrain_crop: true,
            ..GeometryParams::default()
        };
        let scale = compute_transform_constrain_scale(&params, width, height);
        assert!(scale > 1.0);
        let free = build_transform_matrix(&params, width, height, 1.0);
        let constrained = build_transform_matrix(&params, width, height, scale);
        // Every source point lands where the unzoomed correction puts it,
        // scaled about the output centre: the straightening is unchanged.
        for (x, y) in [(0.0, 0.0), (1600.0, 0.0), (400.0, 900.0), (1200.0, 300.0)] {
            let (fx, fy) = transform_point(&free, x, y).unwrap();
            let (cx, cy) = transform_point(&constrained, x, y).unwrap();
            let expected = (
                width / 2.0 + (fx - width / 2.0) * scale,
                height / 2.0 + (fy - height / 2.0) * scale,
            );
            assert!((cx - expected.0).abs() < 1e-2, "{cx} vs {}", expected.0);
            assert!((cy - expected.1).abs() < 1e-2, "{cy} vs {}", expected.1);
        }
    }

    /// Every source position is exact to well under a pixel, also at the far end of a wide row
    /// (stepping it along the row in f32 drifted, `GPU_COMPUTE_PLAN.md` step 5). The image's
    /// values are their own coordinates, which bilinear sampling reproduces exactly, so each
    /// warped value is the source position the warp used.
    #[test]
    fn warp_sources_stay_exact_across_wide_rows() {
        let (width, height) = (3000u32, 40u32);
        let source = DynamicImage::ImageRgb32F(Rgb32FImage::from_fn(width, height, |x, y| {
            Rgb([x as f32, y as f32, 1.0])
        }));
        let params = GeometryParams {
            horizontal: -25.0,
            rotate: 0.3,
            ..GeometryParams::default()
        };
        let inverse = super::WarpModel::new(&params, width, height)
            .inverse
            .cast::<f64>();
        let warped = warp_image_geometry(&source, params).into_rgb32f();
        let mut worst = 0.0f64;
        for (x, y, pixel) in warped.enumerate_pixels() {
            let h = inverse * nalgebra::Vector3::new(x as f64, y as f64, 1.0);
            let (sx, sy) = (h.x / h.z, h.y / h.z);
            if pixel.0[2] == 0.0 || sx < 0.0 || sy < 0.0 {
                continue; // Black outside the source.
            }
            worst = worst
                .max((pixel.0[0] as f64 - sx).abs())
                .max((pixel.0[1] as f64 - sy).abs());
        }
        assert!(worst < 2e-3, "worst source error {worst} px");
    }

    /// A version 2 edit with `lens` and nothing else.
    fn v2_params(lens: Option<LensProfile>) -> GeometryParams {
        GeometryParams {
            lens_version: LensCorrectionVersion::V2,
            lens,
            ..GeometryParams::default()
        }
    }

    /// The Olympus profile's distortion alone.
    fn v2_distortion(distortion: [f64; 7]) -> GeometryParams {
        v2_params(Some(LensProfile {
            distortion: Some(distortion),
            tca: None,
            vignetting: None,
            ..olympus_12_40_profile()
        }))
    }

    /// Each pixel's value is its own position (blue 1), which bilinear sampling reproduces
    /// exactly, so a warped value is the source position the warp used, and blue 0 means
    /// black (no source).
    fn coordinates(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb32F(Rgb32FImage::from_fn(width, height, |x, y| {
            Rgb([x as f32, y as f32, 1.0])
        }))
    }

    /// Version 2 samples each output pixel at `v2_source_point` of its perspective source,
    /// and the exact auto crop leaves no pixel without a source while, when it zooms, a
    /// border pixel's source lies at the image edge.
    #[test]
    fn v2_warp_samples_the_profile_source_and_the_auto_crop_is_exact() {
        let (width, height) = (300u32, 200u32);
        let source = coordinates(width, height);
        let barrel = v2_distortion(olympus_12_40_profile().distortion.unwrap());
        let pincushion = v2_distortion([0.95, 0.0, 0.05, 0.0, 0.0, 0.0, 0.0]);
        let cases = [
            (barrel, false),
            (pincushion, true),
            (
                GeometryParams {
                    distortion: 30.0,
                    vertical: 12.0,
                    lens_distortion_amount: 0.6,
                    ..barrel
                },
                true,
            ),
            (
                GeometryParams {
                    distortion: -40.0,
                    ..v2_params(None)
                },
                false,
            ),
        ];
        for (params, zooms) in cases {
            let model = super::WarpModel::new(&params, width, height);
            let lens = model.v2.expect("a version 2 model");
            assert_eq!(model.auto_crop_scale > 1.0, zooms, "{params:?}");
            let inverse = model.inverse.cast::<f64>();
            let warped = warp_image_geometry(&source, params).into_rgb32f();
            let (mut worst, mut nearest_edge) = (0.0f64, f64::MAX);
            for (x, y, pixel) in warped.enumerate_pixels() {
                let h = inverse * nalgebra::Vector3::new(x as f64, y as f64, 1.0);
                let (sx, sy) = model.v2_source_point(&lens, h.x / h.z, h.y / h.z);
                if params.vertical == 0.0 {
                    assert_eq!(pixel.0[2], 1.0, "({x}, {y}) has no source: {params:?}");
                }
                if pixel.0[2] == 0.0 {
                    continue;
                }
                worst = worst
                    .max((pixel.0[0] as f64 - sx).abs())
                    .max((pixel.0[1] as f64 - sy).abs());
                if x == 0 || y == 0 || x == width - 1 || y == height - 1 {
                    let edge = sx.min(sy).min(width as f64 - 1.0 - sx);
                    nearest_edge = nearest_edge.min(edge.min(height as f64 - 1.0 - sy));
                }
            }
            assert!(worst < 2e-3, "worst source error {worst} px: {params:?}");
            if zooms && params.vertical == 0.0 {
                assert!(
                    nearest_edge < 1.5,
                    "zoomed too far: {nearest_edge} px to spare"
                );
            }
        }
    }

    /// `v2_output_point` undoes `v2_source_point`; unwarping a version 2 warp gives the
    /// image back; and the point mapping lands where the warp sampled.
    #[test]
    fn v2_point_mapping_and_unwarp_invert_the_warp() {
        let (width, height) = (300u32, 200u32);
        // Manual distortion −10: stronger barrel settings fold the corners back inside
        // (the source radius stops growing), where no inverse is unique.
        let lens = GeometryParams {
            distortion: -10.0,
            ..v2_distortion(olympus_12_40_profile().distortion.unwrap())
        };
        let pincushion = v2_distortion([0.95, 0.0, 0.05, 0.0, 0.0, 0.0, 0.0]);
        for params in [lens, pincushion] {
            let model = super::WarpModel::new(&params, width, height);
            let warp = model.v2.unwrap();
            for (x, y) in [(0.0, 0.0), (150.0, 100.0), (299.0, 10.0), (40.0, 190.0)] {
                let (sx, sy) = model.v2_source_point(&warp, x, y);
                let (bx, by) = model.v2_output_point(&warp, sx, sy);
                assert!((bx - x).abs() < 1e-2 && (by - y).abs() < 1e-2, "({x}, {y})");
            }
            let source = coordinates(width, height);
            let warped = warp_image_geometry(&source, params);
            let unwarped = unwarp_image_geometry(&warped, params).into_rgb32f();
            // Only sources the warped image shows: the barrel profile's output corners reach
            // ≈ 127 px from the centre, and outside that (as in version 1 and upstream) the
            // inverse finds no radius and returns an unrelated point, not black.
            for (x, y, pixel) in unwarped.enumerate_pixels() {
                let visible = (x as f32 - 150.0).hypot(y as f32 - 100.0) < 110.0;
                if visible && pixel.0[2] > 0.999 {
                    assert!(
                        (pixel.0[0] - x as f32).abs() < 2e-2
                            && (pixel.0[1] - y as f32).abs() < 2e-2,
                        "({x}, {y}) came back as {:?}",
                        pixel.0
                    );
                }
            }
        }

        // Through the edit: manual distortion only, so the per-image profile is not needed.
        let adjustments = json!({
            "lensCorrectionVersion": 2,
            "transformDistortion": 30,
            "transformVertical": 10,
        });
        let params = get_geometry_params_from_json(&adjustments);
        assert_eq!(params.lens_version, LensCorrectionVersion::V2);
        let warped = warp_image_geometry(&coordinates(width, height), params).into_rgb32f();
        for (x, y) in [(150u32, 100u32), (30, 20), (270, 170)] {
            let (sx, sy) = inverse_transform_point(x as f64, y as f64, 300.0, 200.0, &adjustments);
            let pixel = warped.get_pixel(x, y).0;
            assert!(
                (pixel[0] as f64 - sx).abs() < 2e-3 && (pixel[1] as f64 - sy).abs() < 2e-3,
                "({x}, {y}): warp {pixel:?}, point ({sx}, {sy})"
            );
        }
    }

    /// Without distortion, version 2's TCA with only the `v` terms is version 1's.
    #[test]
    fn v2_linear_tca_matches_version_one() {
        let (width, height) = (120u32, 80u32);
        let source = DynamicImage::ImageRgb32F(Rgb32FImage::from_fn(width, height, |x, y| {
            Rgb([
                (x as f32 * 0.37).sin().abs(),
                y as f32 / height as f32,
                (x as f32 * 0.11 + y as f32 * 0.23).cos().abs(),
            ])
        }));
        let v1 = GeometryParams {
            tca_vr: 1.004,
            tca_vb: 0.997,
            lens_tca_amount: 0.6,
            ..GeometryParams::default()
        };
        let v2 = GeometryParams {
            lens_tca_amount: 0.6,
            ..v2_params(Some(LensProfile {
                distortion: None,
                tca: Some([1.004, 0.997, 0.0, 0.0, 0.0, 0.0]),
                vignetting: None,
                ..olympus_12_40_profile()
            }))
        };
        let a = warp_image_geometry(&source, v1).into_rgb32f();
        let b = warp_image_geometry(&source, v2).into_rgb32f();
        let worst = a
            .iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-5, "worst difference {worst}");
    }

    /// Version 2 vignetting brightens by the inverse falloff at its radius scale, scaled by
    /// the amount; the centre is unchanged.
    #[test]
    fn v2_vignetting_lifts_the_corners_by_the_inverse_falloff() {
        let (width, height) = (120u32, 90u32);
        let flat = DynamicImage::ImageRgb32F(Rgb32FImage::from_pixel(width, height, Rgb([0.5; 3])));
        let profile = LensProfile {
            distortion: None,
            tca: None,
            ..olympus_12_40_profile()
        };
        let [k1, k2, k3] = profile.vignetting.unwrap();
        for amount in [1.0f32, 0.5] {
            let params = GeometryParams {
                lens_vignette_amount: amount,
                ..v2_params(Some(profile))
            };
            let warped = warp_image_geometry(&flat, params).into_rgb32f();
            assert!((warped.get_pixel(60, 45).0[0] - 0.5).abs() < 1e-6);
            // The corner pixel (0, 0) is half a diagonal minus a hair from the centre.
            let r = (60.0f64).hypot(45.0) / (60.0f64).hypot(45.0);
            let r2 = r * r;
            let falloff = 1.0 + k1 * r2 + k2 * r2 * r2 + k3 * r2 * r2 * r2;
            let gain = 1.0 + (1.0 / falloff - 1.0) * amount as f64;
            let corner = warped.get_pixel(0, 0).0[1] as f64;
            assert!(
                (corner - 0.5 * gain).abs() < 1e-5,
                "{corner} vs {}",
                0.5 * gain
            );
        }
    }

    /// A version 2 edit changes the geometry only through its own profile and the sliders;
    /// a stale version 1 profile left in the edit is ignored.
    #[test]
    fn v2_geometry_identity_follows_its_profile_and_switches() {
        let profile = olympus_12_40_profile();
        assert!(is_geometry_identity(&v2_params(None)));
        assert!(!is_geometry_identity(&v2_params(Some(profile))));
        let off = GeometryParams {
            lens_distortion_amount: 0.0,
            lens_tca_enabled: false,
            lens_vignette_amount: 0.0,
            ..v2_params(Some(profile))
        };
        assert!(is_geometry_identity(&off));
        let stale = GeometryParams {
            lens_dist_k1: 0.1,
            tca_vr: 1.01,
            vig_k1: -0.3,
            ..v2_params(None)
        };
        assert!(is_geometry_identity(&stale));
        assert!(!is_geometry_identity(&GeometryParams {
            lens_version: LensCorrectionVersion::V1,
            ..stale
        }));

        assert_eq!(
            LensCorrectionVersion::of(&json!({ "lensCorrectionVersion": 2 })),
            LensCorrectionVersion::V2
        );
        for v1 in [json!({}), json!({ "lensCorrectionVersion": 1 })] {
            assert_eq!(LensCorrectionVersion::of(&v1), LensCorrectionVersion::V1);
        }
    }

    #[test]
    fn tca_warp_leaves_pixels_outside_the_source_black() {
        let source = DynamicImage::ImageRgb32F(Rgb32FImage::from_pixel(64, 48, Rgb([1.0; 3])));
        let params = GeometryParams {
            x_offset: 50.0,
            tca_vr: 1.002,
            tca_vb: 0.998,
            ..GeometryParams::default()
        };
        let warped = warp_image_geometry(&source, params).into_rgb32f();
        // The offset shifts the source right by half the width, so the left
        // half of the output has no source pixels.
        assert_eq!(warped.get_pixel(4, 24).0, [0.0; 3]);
        assert!(
            warped
                .get_pixel(48, 24)
                .0
                .iter()
                .all(|value| (value - 1.0).abs() < 1e-4)
        );
    }

    #[test]
    fn monochrome_respects_value_and_color_section_visibility() {
        let enabled = get_global_adjustments_from_json(&json!({ "monochrome": true }), false, None);
        assert_eq!(enabled.monochrome, 1);

        let hidden = get_global_adjustments_from_json(
            &json!({
                "monochrome": true,
                "sectionVisibility": { "color": false }
            }),
            false,
            None,
        );
        assert_eq!(hidden.monochrome, 0);
    }

    #[test]
    fn phase_one_mask_adjustments_parse_with_expected_scales() {
        let adjustments = get_mask_adjustments_from_json(
            &json!({
            "monochrome": true,
            "colorCalibration": {
                "shadowsTint": 40,
                "redHue": -20,
                "redSaturation": 60,
                "greenHue": 0,
                "greenSaturation": -30,
                "blueHue": 10,
                "blueSaturation": 15
            },
            "flareAmount": 50,
            "vignetteAmount": -50,
            "vignetteMidpoint": 40,
            "vignetteRoundness": 25,
            "vignetteFeather": 60,
            "grainAmount": 80,
            "grainSize": 25,
            "grainRoughness": 50,
            "gaussianBlurAmount": 65
            }),
            &GlobalAdjustments::default(),
        );

        assert_eq!(adjustments.monochrome, 1);
        assert!((adjustments.color_calibration.shadows_tint - 0.1).abs() < f32::EPSILON);
        assert!((adjustments.color_calibration.red_hue + 0.05).abs() < f32::EPSILON);
        assert!((adjustments.color_calibration.red_saturation - 0.5).abs() < f32::EPSILON);
        assert!((adjustments.flare_amount - 0.5).abs() < f32::EPSILON);
        assert!((adjustments.vignette_amount + 0.5).abs() < f32::EPSILON);
        assert!((adjustments.vignette_midpoint - 0.4).abs() < f32::EPSILON);
        assert!((adjustments.vignette_roundness - 0.25).abs() < f32::EPSILON);
        assert!((adjustments.vignette_feather - 0.6).abs() < f32::EPSILON);
        assert!((adjustments.grain_amount - 0.4).abs() < f32::EPSILON);
        assert!((adjustments.grain_size - 0.5).abs() < f32::EPSILON);
        assert!((adjustments.grain_roughness - 0.5).abs() < f32::EPSILON);
        assert!((adjustments.gaussian_blur_amount - 0.65).abs() < f32::EPSILON);
        assert_eq!(size_of::<MaskAdjustments>() % 16, 0);
    }

    #[test]
    fn hidden_mask_sections_disable_phase_one_adjustments() {
        let adjustments = get_mask_adjustments_from_json(
            &json!({
            "monochrome": true,
            "colorCalibration": { "redHue": 100 },
            "flareAmount": 100,
            "vignetteAmount": -100,
            "grainAmount": 100,
            "gaussianBlurAmount": 100,
            "motionBlurAmount": 100,
            "motionBlurAngle": 45,
            "sectionVisibility": {
                "color": false,
                "effects": false
            }
            }),
            &GlobalAdjustments::default(),
        );

        assert_eq!(adjustments.monochrome, 0);
        assert_eq!(adjustments.color_calibration.red_hue, 0.0);
        assert_eq!(adjustments.flare_amount, 0.0);
        assert_eq!(adjustments.vignette_amount, 0.0);
        assert_eq!(adjustments.grain_amount, 0.0);
        assert_eq!(adjustments.gaussian_blur_amount, 0.0);
    }

    #[test]
    fn histogram_reports_clipped_channels() {
        let mut image = Rgb32FImage::new(4, 1);
        image.put_pixel(0, 0, Rgb([1.0, 0.5, 0.5]));
        image.put_pixel(2, 0, Rgb([0.5, 0.5, 0.0]));
        let histogram =
            calculate_histogram_from_image(&DynamicImage::ImageRgb32F(image), false).unwrap();
        assert_eq!(histogram.highlight_clipping, [true, false, false]);
        assert_eq!(histogram.shadow_clipping, [false, false, true]);
    }

    #[test]
    fn histogram_clipping_follows_the_8_bit_rounding() {
        // Clipped means rounding to level 0 or 255, as the shader's clipping warning tests.
        let mut image = Rgb32FImage::from_pixel(2, 1, Rgb([0.5, 0.5, 0.5]));
        image.put_pixel(0, 0, Rgb([0.9 / 255.0, 0.4 / 255.0, 254.6 / 255.0]));
        let histogram =
            calculate_histogram_from_image(&DynamicImage::ImageRgb32F(image), false).unwrap();
        assert_eq!(histogram.shadow_clipping, [false, true, false]);
        assert_eq!(histogram.highlight_clipping, [false, false, true]);

        let source = crate::gpu_processing::image_shader_source();
        assert!(source.contains("const HIGHLIGHT_CLIP_THRESHOLD: f32 = 254.5 / 255.0;"));
        assert!(source.contains("const SHADOW_CLIP_THRESHOLD: f32 = 0.5 / 255.0;"));
    }

    #[test]
    fn histogram_treats_clipping_warning_pixels_as_clipped() {
        let mut image = Rgb32FImage::from_pixel(4, 1, Rgb([0.5, 0.5, 0.5]));
        image.put_pixel(0, 0, Rgb([1.0, 0.0, 0.0]));
        let image = DynamicImage::ImageRgb32F(image);

        let with_warning = calculate_histogram_from_image(&image, true).unwrap();
        assert_eq!(with_warning.highlight_clipping, [true; 3]);
        assert_eq!(with_warning.shadow_clipping, [false; 3]);

        let without_warning = calculate_histogram_from_image(&image, false).unwrap();
        assert_eq!(without_warning.highlight_clipping, [true, false, false]);
        assert_eq!(without_warning.shadow_clipping, [false, true, true]);
    }

    #[test]
    fn glow_and_halation_colours_default_to_the_built_in_look() {
        let legacy = get_global_adjustments_from_json(&json!({ "glowAmount": 40 }), true, None);
        assert_eq!(legacy.halation_hue_shift, 0.0);
        assert_eq!(legacy.glow_saturation, 0.0);
        assert_eq!(legacy.glow_hue, DEFAULT_GLOW_HUE as f32);

        let coloured = get_global_adjustments_from_json(
            &json!({ "glowHue": 200, "glowSaturation": 60, "halationHue": 130 }),
            true,
            None,
        );
        assert_eq!(coloured.glow_hue, 200.0);
        assert!((coloured.glow_saturation - 0.6).abs() < 1e-6);
        assert_eq!(coloured.halation_hue_shift, 120.0);
    }

    #[test]
    fn mask_glow_and_halation_colours_follow_the_photo_unless_set() {
        let global = get_global_adjustments_from_json(
            &json!({ "glowHue": 200, "glowSaturation": 60, "halationHue": 130 }),
            true,
            None,
        );

        let following = get_mask_adjustments_from_json(&json!({ "glowAmount": 50 }), &global);
        assert_eq!(following.glow_hue, global.glow_hue);
        assert_eq!(following.glow_saturation, global.glow_saturation);
        assert_eq!(following.halation_hue_shift, global.halation_hue_shift);

        let own =
            get_mask_adjustments_from_json(&json!({ "glowHue": 90, "halationHue": 40 }), &global);
        assert_eq!(own.glow_hue, 90.0);
        assert_eq!(own.glow_saturation, global.glow_saturation);
        assert_eq!(own.halation_hue_shift, 30.0);

        let hidden = get_mask_adjustments_from_json(
            &json!({ "glowHue": 90, "glowSaturation": 10, "sectionVisibility": { "effects": false } }),
            &global,
        );
        assert_eq!(hidden.glow_hue, global.glow_hue);
        assert_eq!(hidden.glow_saturation, global.glow_saturation);
    }

    #[test]
    fn point_colors_reach_the_shader_with_variance_applied() {
        let point = json!({
            "id": "a", "hue": 370, "saturation": 60, "luminance": 40,
            "hueShift": 50, "saturationShift": -20, "luminanceShift": 10, "variance": 100,
            "hueRange": { "min": -10, "max": 10, "minFade": 15, "maxFade": 15 },
            "saturationRange": { "min": -15, "max": 15, "minFade": 20, "maxFade": 20 },
            "luminanceRange": { "min": -20, "max": 20, "minFade": 25, "maxFade": 25 },
        });
        let global = get_global_adjustments_from_json(
            &json!({ "pointColors": [point], "pointColorVisualize": 0 }),
            true,
            None,
        );
        assert_eq!(global.point_color_count, 1);
        assert_eq!(global.point_color_visualize, 1);
        let settings = global.point_colors[0];
        assert_eq!(settings.hue, 10.0);
        assert!((settings.saturation - 0.6).abs() < 1e-6);
        // ±100 turns the hue ±60°, as the colour mixer's sliders do.
        assert!((settings.hue_shift - 30.0).abs() < 1e-5);
        assert!((settings.saturation_shift + 0.2).abs() < 1e-6);
        // Variance 100 doubles every range; saturation and luminance ranges are in 0–1.
        assert_eq!(settings.hue_range, [-20.0, 20.0, 30.0, 30.0]);
        assert!((settings.luminance_range[1] - 0.4).abs() < 1e-6);

        let hidden = get_global_adjustments_from_json(
            &json!({ "pointColors": [point], "sectionVisibility": { "color": false } }),
            true,
            None,
        );
        assert_eq!(hidden.point_color_count, 0);

        let many = get_global_adjustments_from_json(
            &json!({ "pointColors": vec![point; MAX_POINT_COLORS + 2], "pointColorVisualize": 9 }),
            true,
            None,
        );
        assert_eq!(many.point_color_count as usize, MAX_POINT_COLORS);
        assert_eq!(many.point_color_visualize, 0);
    }

    #[test]
    fn slider_previews_match_the_shader_constants() {
        let source = crate::gpu_processing::image_shader_source();
        for (name, constant) in [
            ("highlightClipping", "SLIDER_PREVIEW_HIGHLIGHT_CLIPPING"),
            ("shadowClipping", "SLIDER_PREVIEW_SHADOW_CLIPPING"),
            ("grey", "SLIDER_PREVIEW_GREY"),
            ("sharpeningMap", "SLIDER_PREVIEW_SHARPENING_MAP"),
        ] {
            let global =
                get_global_adjustments_from_json(&json!({ "sliderPreview": name }), true, None);
            let declaration = format!("const {constant}: u32 = {}u;", global.slider_preview);
            assert!(source.contains(&declaration), "missing `{declaration}`");
        }
        for value in [json!(null), json!("other"), json!(3)] {
            let global =
                get_global_adjustments_from_json(&json!({ "sliderPreview": value }), true, None);
            assert_eq!(global.slider_preview, 0);
        }
    }

    #[test]
    fn zone_tint_reaches_the_shader_while_its_panel_is_visible() {
        let zone_tint = json!({ "zones": [{ "hue": 30, "strength": 40 }] });
        let tinted = |extra: serde_json::Value| {
            let mut adjustments = json!({ "monochrome": true, "zoneTint": zone_tint });
            if let (Some(target), Some(extra)) = (adjustments.as_object_mut(), extra.as_object()) {
                target.extend(extra.clone());
            }
            get_global_adjustments_from_json(&adjustments, true, None).zone_tint
        };
        assert_eq!(tinted(json!({})).enabled, 1);
        // Colour photos are tinted too, and the Color section's eye does not hide the tint.
        assert_eq!(tinted(json!({ "monochrome": false })).enabled, 1);
        assert_eq!(
            tinted(json!({ "sectionVisibility": { "color": false } })).enabled,
            1
        );
        assert_eq!(
            tinted(json!({ "sectionVisibility": { "zoneTint": false } })).enabled,
            0
        );
        assert_eq!(
            get_global_adjustments_from_json(&json!({ "monochrome": true }), true, None)
                .zone_tint
                .enabled,
            0
        );
    }

    #[test]
    fn a_zone_tint_counts_as_an_edit_on_colour_and_black_and_white_photos() {
        let zone_tint = json!({ "zones": [{ "hue": 30, "strength": 40 }] });
        assert!(is_image_edited(
            &json!({ "monochrome": true, "zoneTint": zone_tint }),
            true,
            None
        ));
        let colour = json!({ "zoneTint": zone_tint, "toneMapper": "natural" });
        assert!(is_image_edited(&colour, true, None));
        let neutral = json!({ "zoneTint": { "zones": [{ "hue": 30, "strength": 0 }] }, "toneMapper": "natural" });
        assert!(!is_image_edited(&neutral, true, None));
    }

    #[test]
    fn the_monochrome_mix_reaches_the_shader_only_in_black_and_white() {
        let mix = json!({ "blues": -60, "reds": 150 });
        let gray_mix = |edit: &serde_json::Value| -> Vec<f32> {
            crate::image_processing::get_all_adjustments_from_json(edit, true, None)
                .global
                .hsl
                .iter()
                .map(|band| band.gray_mix)
                .collect()
        };
        let black_and_white = json!({ "monochrome": true, "monochromeMix": mix });
        assert_eq!(
            gray_mix(&black_and_white),
            [1.0, 0.0, 0.0, 0.0, 0.0, -0.6, 0.0, 0.0]
        );

        let colour = json!({ "monochromeMix": mix, "toneMapper": "natural" });
        assert_eq!(gray_mix(&colour), [0.0; 8]);
        assert!(!is_image_edited(&colour, true, None));
        let mixer_hidden = json!({
            "monochrome": true,
            "monochromeMix": mix,
            "sectionVisibility": { "colorMixer": false },
        });
        assert_eq!(gray_mix(&mixer_hidden), [0.0; 8]);
    }

    #[test]
    fn a_point_color_shift_counts_as_an_edit() {
        let point = |shift: i32| json!({ "pointColors": [{ "id": "a", "hue": 30, "saturation": 50, "luminance": 50, "hueShift": shift }] });
        assert!(is_image_edited(&point(40), true, None));
        // A point is still an edit with no shift, as a mask without adjustments is.
        assert!(is_image_edited(&point(0), true, None));
        assert!(!is_image_edited(&json!({ "pointColors": [] }), true, None));
    }

    #[test]
    fn a_moved_centre_counts_only_while_its_effect_is_on() {
        let natural = |extra: serde_json::Value| {
            let mut adjustments = json!({ "toneMapper": "natural" });
            adjustments
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            adjustments
        };
        let moved =
            natural(json!({ "vignetteCenterX": 0.2, "vignetteCenterY": 0.7, "centréX": 0.3 }));
        assert!(!is_image_edited(&moved, true, None));
        let global = get_global_adjustments_from_json(&moved, true, None);
        assert_eq!(
            (global.vignette_center_x, global.vignette_center_y),
            (0.5, 0.5)
        );
        assert_eq!((global.centre_x, global.centre_y), (0.5, 0.5));

        let on = natural(json!({
            "vignetteAmount": -30, "vignetteCenterX": 0.2, "vignetteCenterY": 0.7,
            "centré": 20, "centréX": 0.3
        }));
        let global = get_global_adjustments_from_json(&on, true, None);
        assert_eq!(
            (global.vignette_center_x, global.vignette_center_y),
            (0.2, 0.7)
        );
        assert_eq!((global.centre_x, global.centre_y), (0.3, 0.5));
    }

    fn blend_pad_at(puck_y: f64, extra: serde_json::Value) -> serde_json::Value {
        let mut adjustments = json!({
            "contrast": 20,
            "blendPad": {
                "version": 1, "enabled": true, "shape": "circle", "amount": 1,
                "puck": { "x": 0, "y": puck_y },
                "anchors": [{ "id": "a", "param": "contrast", "t": 0.25, "target": 60 }],
            },
        });
        if let (Some(target), Some(extra)) = (adjustments.as_object_mut(), extra.as_object()) {
            target.extend(extra.clone());
        }
        adjustments
    }

    #[test]
    fn the_blend_pad_adds_to_the_sliders_it_drives() {
        let resolved = get_global_adjustments_from_json(&blend_pad_at(1.0, json!({})), true, None);
        let expected = get_global_adjustments_from_json(&json!({ "contrast": 80 }), true, None);
        assert_eq!(resolved.contrast, expected.contrast);

        let centred = get_global_adjustments_from_json(&blend_pad_at(0.0, json!({})), true, None);
        let sliders = get_global_adjustments_from_json(&json!({ "contrast": 20 }), true, None);
        assert_eq!(centred.contrast, sliders.contrast);

        let hidden = get_global_adjustments_from_json(
            &blend_pad_at(1.0, json!({ "sectionVisibility": { "basic": false } })),
            true,
            None,
        );
        assert_eq!(hidden.contrast, 0.0);
    }

    #[test]
    fn the_photo_has_its_own_gaussian_blur() {
        let blurred =
            get_global_adjustments_from_json(&json!({ "gaussianBlurAmount": 40 }), true, None);
        assert!((blurred.gaussian_blur_amount - 0.4).abs() < f32::EPSILON);
        assert!(is_image_edited(
            &json!({ "gaussianBlurAmount": 40 }),
            true,
            None
        ));
        let hidden = get_global_adjustments_from_json(
            &json!({ "gaussianBlurAmount": 40, "sectionVisibility": { "effects": false } }),
            true,
            None,
        );
        assert_eq!(hidden.gaussian_blur_amount, 0.0);
        assert_eq!(
            get_global_adjustments_from_json(&json!({}), true, None).gaussian_blur_amount,
            0.0
        );
    }

    #[test]
    fn a_moved_blend_pad_counts_as_an_edit() {
        let only_pad = |puck_y: f64| blend_pad_at(puck_y, json!({ "contrast": 0 }));
        assert!(is_image_edited(&only_pad(0.5), true, None));
        assert!(!is_image_edited(&only_pad(0.0), true, None));
    }

    #[test]
    fn image_processing_shader_parses_and_validates() {
        let shader = crate::gpu_processing::image_shader_source();
        let module = wgpu::naga::front::wgsl::parse_str(&shader)
            .expect("image-processing WGSL should parse");
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .expect("image-processing WGSL should validate");
    }

    #[test]
    fn shader_adjustment_structs_match_rust_layout() {
        let module =
            wgpu::naga::front::wgsl::parse_str(&crate::gpu_processing::image_shader_source())
                .expect("image-processing WGSL should parse");
        let shader_size = |name: &str| {
            module
                .types
                .iter()
                .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
                    (Some(ty_name), wgpu::naga::TypeInner::Struct { span, .. })
                        if ty_name == name =>
                    {
                        Some(*span as usize)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("shader struct {name} should exist"))
        };

        assert_eq!(
            shader_size("GlobalAdjustments"),
            size_of::<GlobalAdjustments>()
        );
        assert_eq!(shader_size("MaskAdjustments"), size_of::<MaskAdjustments>());
        assert_eq!(shader_size("AllAdjustments"), size_of::<AllAdjustments>());
    }
}

/// Version 1 lens correction renders exactly as before the rework (Plan item 19,
/// `LENS_CORRECTION_PLAN.md`): a checksum of the CPU warp, unwarp and point mapping of
/// version 1 edits, taken on `b77d5ac9`, the last commit before the version 2 warp.
#[cfg(test)]
mod lens_v1_golden {
    use super::{
        get_geometry_params_from_json, inverse_transform_point, unwarp_image_geometry,
        warp_image_geometry,
    };
    use image::{DynamicImage, Rgb, Rgb32FImage};
    use serde_json::json;

    /// FNV-1a over the values' bits, stable across Rust releases.
    struct Checksum(u64);

    impl Checksum {
        fn add(&mut self, value: f64) {
            for byte in value.to_bits().to_le_bytes() {
                self.0 = (self.0 ^ byte as u64).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }

    #[test]
    fn v1_lens_correction_renders_as_before_the_rework() {
        let (width, height) = (96u32, 64u32);
        let image = DynamicImage::ImageRgb32F(Rgb32FImage::from_fn(width, height, |x, y| {
            Rgb([
                x as f32 / width as f32,
                y as f32 / height as f32,
                ((x * 7 + y * 13) % 17) as f32 / 17.0,
            ])
        }));
        let cases = [
            json!({ "lensDistortionParams": { "k1": -0.08, "k2": 0.02, "k3": 0.004 } }),
            json!({ "lensCorrectionVersion": 1,
                    "lensDistortionParams": { "k1": -0.08, "k2": 0.02, "k3": 0.004 } }),
            json!({ "lensDistortionAmount": 70,
                    "lensDistortionParams": { "model": 1, "k1": 0.01, "k2": -0.04, "k3": 0.02 } }),
            json!({ "transformScale": 92, "lensTcaAmount": 60,
                    "lensDistortionParams": { "tca_vr": 1.002, "tca_vb": 0.998 } }),
            json!({ "lensVignetteAmount": 80,
                    "lensDistortionParams": { "vig_k1": -0.3, "vig_k2": 0.05, "vig_k3": 0.01 } }),
            json!({ "transformDistortion": 35, "lensDistortionParams": { "k1": 0.05 } }),
            json!({ "transformDistortion": -30 }),
            json!({
                "transformVertical": 15,
                "transformRotate": -2.0,
                "transformDistortion": -20,
                "lensDistortionParams": {
                    "k1": -0.06, "tca_vr": 1.0015, "tca_vb": 0.999, "vig_k1": -0.25,
                },
            }),
        ];
        let mut checksum = Checksum(0xcbf2_9ce4_8422_2325);
        for adjustments in &cases {
            let params = get_geometry_params_from_json(adjustments);
            let warped = warp_image_geometry(&image, params);
            let unwarped = unwarp_image_geometry(&warped, params);
            for value in warped.to_rgb32f().iter().chain(unwarped.to_rgb32f().iter()) {
                checksum.add(*value as f64);
            }
            for (x, y) in [
                (0.0, 0.0),
                (10.0, 5.0),
                (48.0, 32.0),
                (95.0, 63.0),
                (70.0, 12.0),
            ] {
                let (sx, sy) = inverse_transform_point(x, y, 96.0, 64.0, adjustments);
                checksum.add(sx);
                checksum.add(sy);
            }
        }
        assert_eq!(
            checksum.0, 863_762_071_807_900_332,
            "checksum of the version 1 renders"
        );
    }
}

#[cfg(test)]
mod warp_points_tests {
    use super::{get_geometry_params_from_json, inverse_transform_point, warp_points};
    use serde_json::json;

    /// A source point through `warp_points` and back through `inverse_transform_point` (which
    /// the app uses for clicks on the photo) lands where it started.
    #[test]
    fn warp_points_inverts_inverse_transform_point() {
        let (width, height) = (1200u32, 800u32);
        for adjustments in [
            json!({}),
            json!({ "transformVertical": 25.0, "transformRotate": 4.0, "transformScale": 110.0 }),
            json!({ "transformDistortion": -12.0, "transformHorizontal": -15.0 }),
            json!({
                "lensDistortionParams": { "k1": -0.08, "k2": 0.02, "k3": 0.0, "model": 0 },
                "transformXOffset": 5.0,
            }),
        ] {
            let params = get_geometry_params_from_json(&adjustments);
            let points = [(600.0, 400.0), (420.0, 290.0), (850.0, 520.0)];
            for (source, warped) in points
                .iter()
                .zip(warp_points(&params, width, height, &points))
            {
                let (x, y) = warped.expect("point stays on the plane");
                let (back_x, back_y) = inverse_transform_point(
                    f64::from(x),
                    f64::from(y),
                    f64::from(width),
                    f64::from(height),
                    &adjustments,
                );
                assert!(
                    (back_x - f64::from(source.0)).abs() < 0.05
                        && (back_y - f64::from(source.1)).abs() < 0.05,
                    "{source:?} -> ({x}, {y}) -> ({back_x}, {back_y}) for {adjustments}"
                );
            }
        }
    }

    /// Strong manual distortion folds back near the corners: no output pixel shows those
    /// sources (the lens auto crop cuts them off), so they give no point.
    #[test]
    fn warp_points_drops_sources_past_the_fold() {
        let params = get_geometry_params_from_json(&json!({ "transformDistortion": -12.0 }));
        let warped = warp_points(&params, 1200, 800, &[(600.0, 400.0), (150.0, 120.0)]);
        assert!(warped[0].is_some());
        assert!(warped[1].is_none());
    }
}
