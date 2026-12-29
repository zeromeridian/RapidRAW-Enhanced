//! Tone-mapper names, their shader modes, the default for unedited images,
//! and the Natural tone curve.
//!
//! Natural renders RAW files the way Lightroom Classic's Adobe Standard
//! profile does at zero settings: one camera-independent curve, fitted to
//! Lightroom Classic exports of Fujifilm, Canon and OM RAWs (Plan item 1),
//! extended over the decoder's highlight headroom
//! so bright skies roll off into white instead of clipping at linear 1.0.
//! Like Adobe's `RGBTone`, the curve is applied to the largest and smallest
//! channel in linear ProPhoto primaries and the middle channel is
//! interpolated between them, which keeps hue. Pixels whose every channel is
//! close to white blend toward neutral white.
//!
//! These constants are the single source of truth: the image shader receives
//! them through [`natural_wgsl_constants`], and the CPU path that renders
//! unedited thumbnails uses [`natural_tone_rgb`].

use std::sync::LazyLock;

use glam::{Mat3, Vec2, Vec3};
use image::DynamicImage;
use rayon::prelude::*;

pub const TONE_MAPPER_BASIC: &str = "basic";
pub const TONE_MAPPER_AGX: &str = "agx";
pub const TONE_MAPPER_NATURAL: &str = "natural";

pub const TONE_MAPPER_MODE_BASIC: u32 = 0;
pub const TONE_MAPPER_MODE_AGX: u32 = 1;
pub const TONE_MAPPER_MODE_NATURAL: u32 = 2;

/// Shader `tonemapper_mode` for a stored `toneMapper` name. Unknown names
/// render as Basic, as they always have.
pub fn tone_mapper_mode(name: &str) -> u32 {
    match name {
        TONE_MAPPER_AGX => TONE_MAPPER_MODE_AGX,
        TONE_MAPPER_NATURAL => TONE_MAPPER_MODE_NATURAL,
        _ => TONE_MAPPER_MODE_BASIC,
    }
}

/// Tone mapper for an image that has no edits yet. Edits saved without a
/// `toneMapper` key keep rendering as Basic; only unedited images use this.
pub fn default_tone_mapper(is_raw: bool) -> &'static str {
    if is_raw {
        TONE_MAPPER_NATURAL
    } else {
        TONE_MAPPER_BASIC
    }
}

/// Adjustment keys that hold library metadata rather than an edit (a rating
/// read from a camera or import XMP, `apply_xmp`).
pub const METADATA_ADJUSTMENT_KEYS: [&str; 1] = ["rating"];

/// Whether adjustments hold no edit: nothing saved (`null`), or only library
/// metadata. Colour labels and flags live in the tags, not here.
pub fn is_unedited(adjustments: &serde_json::Value) -> bool {
    match adjustments {
        serde_json::Value::Null => true,
        serde_json::Value::Object(map) => map
            .keys()
            .all(|key| METADATA_ADJUSTMENT_KEYS.contains(&key.as_str())),
        _ => false,
    }
}

/// The edit alone: the adjustments without library metadata, `null` when
/// they hold no edit, so a rating never reads as a changed edit.
pub fn edit_only(mut adjustments: serde_json::Value) -> serde_json::Value {
    if is_unedited(&adjustments) {
        return serde_json::Value::Null;
    }
    if let Some(map) = adjustments.as_object_mut() {
        map.retain(|key, _| !METADATA_ADJUSTMENT_KEYS.contains(&key.as_str()));
    }
    adjustments
}

/// Tone mapper the adjustments render with: their `toneMapper`, else the
/// default for an unedited image, else Basic (edits saved before the key).
pub fn resolved_tone_mapper(adjustments: &serde_json::Value, is_raw: bool) -> &str {
    adjustments["toneMapper"]
        .as_str()
        .unwrap_or(if is_unedited(adjustments) {
            default_tone_mapper(is_raw)
        } else {
            TONE_MAPPER_BASIC
        })
}

/// Gives adjustments of an unedited image the default tone mapper
/// explicitly, so the editor, presets and sidecars see it. Metadata keys are
/// kept.
pub fn apply_default_tone_mapper(adjustments: &mut serde_json::Value, is_raw: bool) {
    let default = default_tone_mapper(is_raw);
    if !is_unedited(adjustments) || default == TONE_MAPPER_BASIC {
        return;
    }
    if !adjustments.is_object() {
        *adjustments = serde_json::json!({});
    }
    adjustments["toneMapper"] = serde_json::json!(default);
}

/// Scene-linear value that Natural maps to white. It matches the decoder's
/// default highlight headroom (`rawHighlightCompression`, 2.5).
pub const NATURAL_HEADROOM: f32 = 2.5;
/// Rational curve `x(x + B) / (x(Cx + D) + 1)`, normalised so that
/// `NATURAL_HEADROOM` maps to 1. Fitted (Plan item 1, 2026-12-06) to Lightroom
/// Classic's Adobe Standard at zero settings on six RAWs from Fujifilm, Canon
/// and OM: least squares in 8-bit sRGB levels between quantiles of the
/// largest ProPhoto channel (`reference_renders` `natural_curve_fit`). Scene
/// mid-grey 0.18 lands at sRGB 172/255; mean error 6.1 levels (31.9 before);
/// each camera stays within about ±0.3 EV of Lightroom Classic.
pub const NATURAL_CURVE_B: f32 = 0.028_851_127;
pub const NATURAL_CURVE_C: f32 = 22.266_897;
pub const NATURAL_CURVE_D: f32 = 2.043_117;
/// Tone-mapped value of the smallest channel at which a pixel starts to blend
/// toward neutral white; at 1.0 the blend is complete. Checked with the fit:
/// any start from 0.7 to 1.0 matches Lightroom Classic's highlights equally.
pub const NATURAL_WHITE_BLEND_START: f32 = 0.8;

const PRIMARIES_PROPHOTO: [Vec2; 3] = [
    Vec2::new(0.7347, 0.2653),
    Vec2::new(0.1596, 0.8404),
    Vec2::new(0.0366, 0.0001),
];

/// Linear sRGB (the pipeline space) to linear ProPhoto primaries, and back.
/// Both use the D65 white point so neutrals stay neutral.
static PIPE_TONE_MATRICES: LazyLock<(Mat3, Mat3)> = LazyLock::new(|| {
    let pipe_to_xyz = crate::image_processing::pipeline_rgb_to_xyz_matrix();
    let tone_to_xyz = crate::image_processing::primaries_to_xyz_matrix(
        &PRIMARIES_PROPHOTO,
        crate::image_processing::WP_D65,
    );
    let pipe_to_tone = tone_to_xyz.inverse() * pipe_to_xyz;
    (pipe_to_tone, pipe_to_tone.inverse())
});

/// Natural's curve constants `[B, C, D]`, as [`rational_tone_curve`] takes them.
pub(crate) const NATURAL_CURVE: [f32; 3] = [NATURAL_CURVE_B, NATURAL_CURVE_C, NATURAL_CURVE_D];

/// Natural's curve shape with its constants `[B, C, D]` as parameters, so the
/// fit against Lightroom Classic (Plan item 1) can try others: 0 maps to 0,
/// the headroom and everything above it maps to 1.
pub(crate) fn rational_tone_curve(x: f32, [b, c, d]: [f32; 3]) -> f32 {
    let unnormalised = |x: f32| x * (x + b) / (x * (c * x + d) + 1.0);
    unnormalised(x.clamp(0.0, NATURAL_HEADROOM)) / unnormalised(NATURAL_HEADROOM)
}

/// A linear pipeline-RGB pixel in the linear ProPhoto primaries Natural tones
/// in, negative values cut to 0.
pub(crate) fn natural_tone_space(rgb: Vec3) -> Vec3 {
    (PIPE_TONE_MATRICES.0 * rgb.max(Vec3::ZERO)).max(Vec3::ZERO)
}

/// Scene mid-grey (0.18) on which the tone sliders' constants were tuned.
const SCENE_MID_GREY: f32 = 0.18;
/// Where the tone sliders' constants expect scene mid-grey on screen, linear
/// display light (sRGB 130/255): where Natural showed it when Whites and Blacks
/// were tuned against Lightroom Classic (`1.139.0`), before its own fit (Plan
/// item 1); Basic shows it close by (about 125).
const TONE_SLIDER_MID_GREY_DISPLAY: f32 = 0.223_228;
/// Natural's curve constants before Plan item 1, on which the tone sliders
/// were tuned; kept only to check `TONE_SLIDER_MID_GREY_DISPLAY`.
#[cfg(test)]
const NATURAL_CURVE_BEFORE_FIT: [f32; 3] = [0.071_452_37, 6.436_48, 0.906_852_5];

/// How many EV brighter Natural shows a scene than the tone sliders' constants
/// expect: the EV that takes the scene value Natural shows as the sliders'
/// mid-grey up to scene mid-grey. The tone sliders add it (and the file's
/// exposure compensation, which Natural applies after them) to the light they
/// measure, so they act on the same on-screen tones under every tone mapper
/// (shader `tone_reference_ev`). Follows the curve's constants alone.
static NATURAL_TONE_OFFSET_EV: LazyLock<f32> = LazyLock::new(|| {
    let (mut low, mut high) = (1.0e-4f32, NATURAL_HEADROOM);
    for _ in 0..60 {
        let middle = (low * high).sqrt();
        if rational_tone_curve(middle, NATURAL_CURVE) < TONE_SLIDER_MID_GREY_DISPLAY {
            low = middle;
        } else {
            high = middle;
        }
    }
    (SCENE_MID_GREY / low).log2()
});

pub(crate) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Natural tone mapping of one linear pipeline-RGB pixel, returning linear
/// display RGB in `[0, 1]`. Mirrors `natural_tonemap` in `shaders/image/natural_tonemap.wgsl`.
pub fn natural_tone_rgb(rgb: Vec3) -> Vec3 {
    natural_tone_rgb_with(rgb, NATURAL_CURVE, NATURAL_WHITE_BLEND_START)
}

/// [`natural_tone_rgb`] with the curve's `[B, C, D]` and the white-blend start
/// as parameters, for the fit against Lightroom Classic (Plan item 1).
pub(crate) fn natural_tone_rgb_with(rgb: Vec3, curve: [f32; 3], white_blend_start: f32) -> Vec3 {
    let tone = natural_tone_space(rgb);
    let max_c = tone.max_element();
    let min_c = tone.min_element();
    let max_out = rational_tone_curve(max_c, curve);
    let min_out = rational_tone_curve(min_c, curve);
    let position = (tone - Vec3::splat(min_c)) / (max_c - min_c).max(1.0e-6);
    let toned = Vec3::splat(min_out) + (max_out - min_out) * position;
    let white_blend = smoothstep(white_blend_start, 1.0, min_out);
    let toned = toned.lerp(Vec3::splat(max_out), white_blend);
    (PIPE_TONE_MATRICES.1 * toned).clamp(Vec3::ZERO, Vec3::ONE)
}

/// CPU twin of the shader's Natural branch for RAW images, used where an
/// unedited RAW is rendered without the GPU (thumbnails). `exposure_ev` is
/// the file's compensation (`baseline_exposure::natural_exposure_ev`). The
/// result is sRGB-encoded, like the other CPU default renderings.
pub fn apply_cpu_natural_tonemap(image: &mut DynamicImage, exposure_ev: f32) {
    let exposure = exposure_ev.exp2();
    let mut f32_image = image.to_rgb32f();
    f32_image.par_chunks_mut(3).for_each(|pixel| {
        let toned = natural_tone_rgb(Vec3::new(pixel[0], pixel[1], pixel[2]) * exposure);
        pixel.copy_from_slice(&toned.to_array());
    });
    *image = crate::image_processing::apply_linear_to_srgb(DynamicImage::ImageRgb32F(f32_image));
}

/// Tone mapper mode of an unedited image: the override setting's, else the image type's
/// default.
pub fn default_tone_mapper_mode(is_raw: bool, settings: &crate::app_settings::AppSettings) -> u32 {
    crate::image_processing::resolve_tonemapper_override(settings, is_raw)
        .unwrap_or_else(|| tone_mapper_mode(default_tone_mapper(is_raw)))
}

/// The default look of an unedited image rendered on the CPU (thumbnails, Photo Merge's
/// preview) with tone mapper `mode` (`default_tone_mapper_mode`). A RAW arrives linear and
/// leaves sRGB-encoded; `natural_exposure_ev` (asked only for Natural) is its compensation
/// (`baseline_exposure::natural_exposure_ev`).
pub fn apply_cpu_default_look(
    image: &mut DynamicImage,
    is_raw: bool,
    mode: u32,
    natural_exposure_ev: impl FnOnce() -> f32,
) {
    match mode {
        TONE_MAPPER_MODE_AGX => {
            if !is_raw {
                *image = crate::image_processing::apply_srgb_to_linear(std::mem::take(image));
            }
            crate::image_processing::apply_cpu_agx_tonemap(image);
        }
        TONE_MAPPER_MODE_NATURAL if is_raw => {
            apply_cpu_natural_tonemap(image, natural_exposure_ev());
        }
        TONE_MAPPER_MODE_BASIC if is_raw => {
            crate::image_processing::apply_cpu_default_raw_processing(image);
        }
        _ => {}
    }
}

fn wgsl_mat3(m: Mat3) -> String {
    let values: Vec<String> = m.to_cols_array().iter().map(|v| format!("{v:?}")).collect();
    format!("mat3x3<f32>({})", values.join(", "))
}

/// WGSL declarations of the Natural constants, prepended to the image shader
/// (`gpu_processing::image_shader_source`).
pub fn natural_wgsl_constants() -> String {
    let (pipe_to_tone, tone_to_pipe) = *PIPE_TONE_MATRICES;
    format!(
        "const TONE_MAPPER_MODE_AGX: u32 = {TONE_MAPPER_MODE_AGX}u;\n\
         const TONE_MAPPER_MODE_NATURAL: u32 = {TONE_MAPPER_MODE_NATURAL}u;\n\
         const NATURAL_HEADROOM: f32 = {NATURAL_HEADROOM:?};\n\
         const NATURAL_CURVE_B: f32 = {NATURAL_CURVE_B:?};\n\
         const NATURAL_CURVE_C: f32 = {NATURAL_CURVE_C:?};\n\
         const NATURAL_CURVE_D: f32 = {NATURAL_CURVE_D:?};\n\
         const NATURAL_WHITE_BLEND_START: f32 = {NATURAL_WHITE_BLEND_START:?};\n\
         const NATURAL_TONE_OFFSET: f32 = {:?};\n\
         const NATURAL_PIPE_TO_TONE: mat3x3<f32> = {};\n\
         const NATURAL_TONE_TO_PIPE: mat3x3<f32> = {};\n",
        *NATURAL_TONE_OFFSET_EV,
        wgsl_mat3(pipe_to_tone),
        wgsl_mat3(tone_to_pipe),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn natural_curve(x: f32) -> f32 {
        rational_tone_curve(x, NATURAL_CURVE)
    }

    fn srgb_8bit(linear: f32) -> f32 {
        let encoded = if linear <= 0.003_130_8 {
            linear * 12.92
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        encoded * 255.0
    }

    #[test]
    fn tone_mapper_names_resolve_to_shader_modes() {
        assert_eq!(tone_mapper_mode(TONE_MAPPER_BASIC), TONE_MAPPER_MODE_BASIC);
        assert_eq!(tone_mapper_mode(TONE_MAPPER_AGX), TONE_MAPPER_MODE_AGX);
        assert_eq!(
            tone_mapper_mode(TONE_MAPPER_NATURAL),
            TONE_MAPPER_MODE_NATURAL
        );
        assert_eq!(tone_mapper_mode("unknown"), TONE_MAPPER_MODE_BASIC);
        assert_eq!(default_tone_mapper(true), TONE_MAPPER_NATURAL);
        assert_eq!(default_tone_mapper(false), TONE_MAPPER_BASIC);
    }

    #[test]
    fn default_tone_mapper_fills_only_unedited_raw_adjustments() {
        let mut unedited_raw = serde_json::Value::Null;
        apply_default_tone_mapper(&mut unedited_raw, true);
        assert_eq!(
            unedited_raw,
            serde_json::json!({ "toneMapper": TONE_MAPPER_NATURAL })
        );

        let mut unedited_jpeg = serde_json::Value::Null;
        apply_default_tone_mapper(&mut unedited_jpeg, false);
        assert!(unedited_jpeg.is_null());

        let mut legacy_edit = serde_json::json!({ "exposure": 0.5 });
        apply_default_tone_mapper(&mut legacy_edit, true);
        assert_eq!(legacy_edit, serde_json::json!({ "exposure": 0.5 }));

        // A rating read from XMP is metadata, not an edit.
        let mut rated_raw = serde_json::json!({ "rating": 3 });
        apply_default_tone_mapper(&mut rated_raw, true);
        assert_eq!(
            rated_raw,
            serde_json::json!({ "rating": 3, "toneMapper": TONE_MAPPER_NATURAL })
        );

        let mut rated_jpeg = serde_json::json!({ "rating": 3 });
        apply_default_tone_mapper(&mut rated_jpeg, false);
        assert_eq!(rated_jpeg, serde_json::json!({ "rating": 3 }));
    }

    #[test]
    fn edit_only_drops_library_metadata() {
        use serde_json::json;
        assert!(edit_only(json!({ "rating": 3 })).is_null());
        assert!(edit_only(serde_json::Value::Null).is_null());
        assert_eq!(
            edit_only(json!({ "rating": 3, "exposure": 0.5 })),
            json!({ "exposure": 0.5 })
        );
    }

    #[test]
    fn resolved_tone_mapper_defaults_only_unedited_images() {
        use serde_json::json;
        assert_eq!(
            resolved_tone_mapper(&json!(null), true),
            TONE_MAPPER_NATURAL
        );
        assert_eq!(resolved_tone_mapper(&json!({}), true), TONE_MAPPER_NATURAL);
        assert_eq!(
            resolved_tone_mapper(&json!({ "rating": 5 }), true),
            TONE_MAPPER_NATURAL
        );
        assert_eq!(
            resolved_tone_mapper(&json!({ "rating": 5 }), false),
            TONE_MAPPER_BASIC
        );
        assert_eq!(
            resolved_tone_mapper(&json!({ "rating": 5, "exposure": 0.0 }), true),
            TONE_MAPPER_BASIC
        );
        assert_eq!(
            resolved_tone_mapper(&json!({ "toneMapper": "agx", "rating": 1 }), true),
            TONE_MAPPER_AGX
        );
        assert!(!is_unedited(&json!({ "lensCorrectionMode": "auto" })));
    }

    #[test]
    fn natural_curve_maps_black_and_headroom_to_the_ends() {
        assert_eq!(natural_curve(0.0), 0.0);
        assert_eq!(natural_curve(-1.0), 0.0);
        assert!((natural_curve(NATURAL_HEADROOM) - 1.0).abs() < 1.0e-6);
        assert_eq!(
            natural_curve(NATURAL_HEADROOM * 4.0),
            natural_curve(NATURAL_HEADROOM)
        );
    }

    #[test]
    fn natural_curve_is_monotonic_and_continuous() {
        let steps = 100_000;
        let step = (NATURAL_HEADROOM * 1.2) / steps as f32;
        let mut previous = natural_curve(0.0);
        for i in 1..=steps {
            let value = natural_curve(i as f32 * step);
            assert!(value >= previous, "curve falls at x = {}", i as f32 * step);
            assert!(
                value - previous < 0.001,
                "curve jumps at x = {}",
                i as f32 * step
            );
            previous = value;
        }
    }

    #[test]
    fn natural_curve_places_mid_grey_and_keeps_highlight_room() {
        assert!((srgb_8bit(natural_curve(0.18)) - 172.0).abs() < 1.0);
        // Scene white (1.0) stays below display white, so highlights do not clip.
        assert!(srgb_8bit(natural_curve(1.0)) < 250.0);
        // The shadow slope stays open instead of crushing toward black.
        assert!(natural_curve(0.01) > 0.005);
    }

    #[test]
    fn the_tone_sliders_mid_grey_is_where_natural_showed_it_when_they_were_tuned() {
        let before = rational_tone_curve(SCENE_MID_GREY, NATURAL_CURVE_BEFORE_FIT);
        assert!((srgb_8bit(before) - srgb_8bit(TONE_SLIDER_MID_GREY_DISPLAY)).abs() < 0.5);
        assert!((srgb_8bit(TONE_SLIDER_MID_GREY_DISPLAY) - 130.0).abs() < 0.01);
    }

    #[test]
    fn natural_tone_offset_brings_natural_back_to_the_sliders_mid_grey() {
        let offset = *NATURAL_TONE_OFFSET_EV;
        let shown = natural_curve(SCENE_MID_GREY * (-offset).exp2());
        assert!((shown - TONE_SLIDER_MID_GREY_DISPLAY).abs() < 1.0e-5);
        // The fitted curve shows mid-grey brighter than the sliders' reference.
        assert!(offset > 0.5 && offset < 1.0, "offset {offset}");
        assert!(
            natural_wgsl_constants()
                .contains(&format!("const NATURAL_TONE_OFFSET: f32 = {offset:?};"))
        );
    }

    #[test]
    fn natural_tone_keeps_neutrals_neutral_and_hue_order() {
        for grey in [0.01, 0.18, 0.7, 2.0] {
            let toned = natural_tone_rgb(Vec3::splat(grey));
            assert!((toned.x - toned.y).abs() < 1.0e-4 && (toned.y - toned.z).abs() < 1.0e-4);
            assert!((toned.x - natural_curve(grey)).abs() < 1.0e-4);
        }
        let sky = natural_tone_rgb(Vec3::new(0.2, 0.35, 0.8));
        assert!(sky.z > sky.y && sky.y > sky.x);
    }

    #[test]
    fn natural_tone_blends_clipped_highlights_to_white() {
        let clipped = natural_tone_rgb(Vec3::new(2.4, 2.0, 2.2));
        assert!(clipped.min_element() > 0.98);
    }

    #[test]
    fn wgsl_constants_carry_the_rust_values() {
        let wgsl = natural_wgsl_constants();
        assert!(wgsl.contains(&format!(
            "const NATURAL_CURVE_C: f32 = {NATURAL_CURVE_C:?};"
        )));
        assert!(wgsl.contains("const NATURAL_PIPE_TO_TONE: mat3x3<f32> = mat3x3<f32>("));
    }
}
