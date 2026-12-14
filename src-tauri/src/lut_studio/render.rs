//! Preview photos: a Library photo rendered as export renders it, stopped at the colour the LUT
//! stage reads (`SampleProbe::LutInput`), so LUT Studio previews a look on exactly what
//! ThisIsRAW will apply it to (`LUT_STUDIO_PLAN.md`, "Preview photos: rendered by TIR").
//! Reference stills for matching are rendered the same way but finished, with their whole look
//! ("Reference stills for matching").

use crate::AppState;
use crate::edit_history::adjustments_digest;
use crate::export_processing::{
    FullSizeInputs, PreparedPhoto, load_sidecar_adjustments, prepare_photo_for_render,
    render_full_size,
};
use crate::file_management::parse_virtual_path;
use crate::formats::is_raw_file;
use crate::gpu_processing::{SampleProbe, get_or_init_gpu_context};
use crate::image_processing::{
    AllAdjustments, RenderOutputPrecision, get_all_adjustments_from_json,
    resolve_tonemapper_override_from_handle,
};
use crate::lut_processing::lut_for_adjustments;
use crate::mask_generation::MaskDefinition;
use image::imageops::FilterType;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Longest edge of a preview photo, in pixels.
pub const PREVIEW_EDGE: u32 = 2048;
/// Longest edge a reference still is rendered and measured at (the plan's 512 px).
pub const REFERENCE_EDGE: u32 = 512;

/// Preview photos kept: about 22 MB each at 2048 × 1365.
pub const CACHED_RENDERS: usize = 8;
/// Reference stills kept: about 1.4 MB each at 512 × 341.
pub const CACHED_REFERENCES: usize = 64;

/// The `N` most recent renders by photo and edit (`adjustments_digest`), newest last, so switching
/// between photos or matching again does not render them again.
#[derive(Default)]
pub struct RenderCache<const N: usize>(Mutex<VecDeque<(String, Arc<Vec<u8>>)>>);

impl<const N: usize> RenderCache<N> {
    fn get(&self, key: &str) -> Option<Arc<Vec<u8>>> {
        let renders = self.0.lock().unwrap();
        renders
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, bytes)| Arc::clone(bytes))
    }

    fn insert(&self, key: String, bytes: Arc<Vec<u8>>) {
        let mut renders = self.0.lock().unwrap();
        renders.retain(|(k, _)| *k != key);
        if renders.len() == N {
            renders.pop_front();
        }
        renders.push_back((key, bytes));
    }
}

/// Where a render stops.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    /// At the colour the LUT stage reads: a preview photo.
    LutInput,
    /// The finished photo, its own LUT and every step after it included: a reference still.
    Finished,
}

/// Whether the edit uses a step that runs after the LUT and so is missing from the preview
/// (decision 6, until phase 7): Black & White, Zone tints, grain or a mask blend mode.
fn uses_steps_after_lut(adjustments: &AllAdjustments) -> bool {
    let global = &adjustments.global;
    let masks = &adjustments.mask_adjustments[..adjustments.mask_count as usize];
    global.monochrome == 1
        || global.zone_tint.enabled == 1
        || global.grain_amount > 0.0
        || masks
            .iter()
            .any(|mask| mask.monochrome == 1 || mask.grain_amount > 0.0 || mask.blend_mode != 0)
}

/// A 16-bit RGBA image as `[width u32 LE][height u32 LE][flags u32 LE][rgba u16 LE …]`, top
/// row first; flag 1 is [`uses_steps_after_lut`].
pub fn rgba16_bytes(
    image: &image::ImageBuffer<image::Rgba<u16>, Vec<u16>>,
    steps_after_lut: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + image.as_raw().len() * 2);
    out.extend_from_slice(&image.width().to_le_bytes());
    out.extend_from_slice(&image.height().to_le_bytes());
    out.extend_from_slice(&u32::from(steps_after_lut).to_le_bytes());
    for v in image.as_raw() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// A render read back from [`rgba16_bytes`]: its size and its colours, 0–1, top row first.
pub fn rgb_pixels(bytes: &[u8]) -> (u32, u32, Vec<engine::color::Rgb>) {
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (width, height) = (word(0), word(4));
    let pixels = bytes[12..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|p| [0, 2, 4].map(|at| f64::from(u16::from_le_bytes([p[at], p[at + 1]])) / 65535.0))
        .collect();
    (width, height, pixels)
}

/// The photo at `path` (a virtual copy too) through its edit up to the LUT stage, 16-bit, its
/// long edge at most [`PREVIEW_EDGE`]: [`rgba16_bytes`]. `active` is the editor's edit of the
/// photo open in Develop, which may not be saved yet; other photos use their saved edit.
pub fn render_photo(
    app_handle: &tauri::AppHandle,
    state: &tauri::State<AppState>,
    cache: &RenderCache<CACHED_RENDERS>,
    path: &str,
    active: Option<Value>,
) -> Result<Arc<Vec<u8>>, String> {
    render(app_handle, state, cache, path, active, Stage::LutInput)
}

/// A reference still: the photo or image file at `path` finished with its saved edit (a file
/// outside the Library renders with none), 16-bit, its long edge at most [`REFERENCE_EDGE`]:
/// [`rgba16_bytes`].
pub fn render_reference(
    app_handle: &tauri::AppHandle,
    state: &tauri::State<AppState>,
    cache: &RenderCache<CACHED_REFERENCES>,
    path: &str,
) -> Result<Arc<Vec<u8>>, String> {
    render(app_handle, state, cache, path, None, Stage::Finished)
}

fn render<const N: usize>(
    app_handle: &tauri::AppHandle,
    state: &tauri::State<AppState>,
    cache: &RenderCache<N>,
    path: &str,
    active: Option<Value>,
    stage: Stage,
) -> Result<Arc<Vec<u8>>, String> {
    let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();
    let (source_path, sidecar_path) = parse_virtual_path(path);
    let source = source_path.to_string_lossy().into_owned();
    let is_current_edit = active.is_some();
    let mut adjustments =
        active.unwrap_or_else(|| load_sidecar_adjustments(&source_path, &sidecar_path, &settings));
    crate::hydrate_adjustments_for(state, &source, &mut adjustments);

    let key = format!("{path}\n{}", adjustments_digest(&adjustments));
    if let Some(bytes) = cache.get(&key) {
        return Ok(bytes);
    }

    let context = get_or_init_gpu_context(state, app_handle)?;
    let PreparedPhoto {
        base_image,
        base_scale,
        mask_photo,
    } = prepare_photo_for_render(
        app_handle,
        state,
        &source,
        &adjustments,
        is_current_edit,
        &settings,
        &|| Ok(()),
    )?;
    let is_raw = is_raw_file(&source);
    let tonemapper_override = resolve_tonemapper_override_from_handle(app_handle, is_raw);
    // A finished render has every step, so nothing is missing from it.
    let steps_after_lut = stage == Stage::LutInput
        && uses_steps_after_lut(&get_all_adjustments_from_json(
            &adjustments,
            is_raw,
            tonemapper_override,
        ));
    let rendered = render_full_size(
        &source,
        &base_image,
        base_scale,
        &adjustments,
        &context,
        FullSizeInputs {
            lane: &state.editor_gpu,
            warped_image: |_: &[MaskDefinition]| mask_photo,
            // The probe stops before the LUT stage, so a preview photo needs no LUT.
            lut: match stage {
                Stage::LutInput => None,
                Stage::Finished => lut_for_adjustments(state, &adjustments),
            },
            tonemapper_override,
            probe: (stage == Stage::LutInput).then_some(SampleProbe::LutInput),
        },
        is_raw,
        match stage {
            Stage::LutInput => "lut_studio_input",
            Stage::Finished => "lut_studio_reference",
        },
        RenderOutputPrecision::SixteenBit,
    )?;
    let edge = match stage {
        Stage::LutInput => PREVIEW_EDGE,
        Stage::Finished => REFERENCE_EDGE,
    };
    let fitted = if rendered.width().max(rendered.height()) > edge {
        rendered.resize(edge, edge, FilterType::Lanczos3)
    } else {
        rendered
    };
    let bytes = Arc::new(rgba16_bytes(&fitted.to_rgba16(), steps_after_lut));
    cache.insert(key, Arc::clone(&bytes));
    Ok(bytes)
}

/// Pixels per patch of the test chart, and patches per row (Huebend's layout).
const CHART_CELL: u32 = 24;
const CHART_COLUMNS: usize = 33;

/// The generated test chart (`testkit::chart`): hue sweeps, a grey ramp, skin and sky patches,
/// primaries, near-black and near-white steps, where looks usually go wrong. Its values are
/// already display sRGB, the colour the LUT reads, so it needs no render: [`rgba16_bytes`].
/// From Huebend's `preview::test_chart` (`SOURCE.md`).
pub fn test_chart() -> Vec<u8> {
    let chart = testkit::chart::render(CHART_CELL as usize, CHART_COLUMNS);
    let image = image::ImageBuffer::from_fn(chart.width as u32, chart.height as u32, |x, y| {
        let [r, g, b] = chart.pixels[y as usize * chart.width + x as usize]
            .map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16);
        image::Rgba([r, g, b, u16::MAX])
    });
    rgba16_bytes(&image, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba16_bytes_have_a_header_and_little_endian_values() {
        let image =
            image::ImageBuffer::from_fn(2, 1, |x, _| image::Rgba([x as u16, 0x1234, 0, 65535]));
        let bytes = rgba16_bytes(&image, true);
        assert_eq!(&bytes[..12], &[2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(bytes.len(), 12 + 2 * 4 * 2);
        assert_eq!(&bytes[12..20], &[0, 0, 0x34, 0x12, 0, 0, 0xff, 0xff]);
        assert_eq!(&rgba16_bytes(&image, false)[8..12], &[0, 0, 0, 0]);
        // Read back: the size and the colours, alpha dropped.
        let (w, h, pixels) = rgb_pixels(&bytes);
        assert_eq!((w, h), (2, 1));
        assert_eq!(
            pixels,
            vec![
                [0.0, 0x1234 as f64 / 65535.0, 0.0],
                [1.0 / 65535.0, 0x1234 as f64 / 65535.0, 0.0]
            ]
        );
    }

    #[test]
    fn test_chart_is_the_chart_at_sixteen_bits() {
        let bytes = test_chart();
        let word = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
        let (w, h) = (word(0), word(1));
        assert_eq!(w, CHART_CELL * CHART_COLUMNS as u32);
        assert_eq!(word(2), 0);
        assert_eq!(bytes.len(), 12 + (w * h) as usize * 4 * 2);
        // The first patch, as the chart has it.
        let first = testkit::chart::patches()[0]
            .rgb
            .map(|v| (v * 65535.0).round() as u16);
        let red = u16::from_le_bytes([bytes[12], bytes[13]]);
        assert_eq!(red, first[0]);
    }

    #[test]
    fn steps_after_the_lut_are_noticed() {
        let uses = |adjustments: Value| {
            uses_steps_after_lut(&get_all_adjustments_from_json(&adjustments, false, None))
        };
        assert!(!uses(serde_json::json!({"exposure": 1.0})));
        assert!(uses(serde_json::json!({"monochrome": true})));
        assert!(uses(serde_json::json!({"grainAmount": 30})));
    }

    #[test]
    fn the_cache_keeps_the_newest_renders() {
        let cache = RenderCache::<CACHED_RENDERS>::default();
        for i in 0..=CACHED_RENDERS {
            cache.insert(i.to_string(), Arc::new(vec![i as u8]));
        }
        assert!(cache.get("0").is_none());
        assert_eq!(cache.get("1").as_deref(), Some(&vec![1]));
        // Inserting a key again replaces it instead of keeping two.
        cache.insert("1".into(), Arc::new(vec![9]));
        assert_eq!(cache.get("1").as_deref(), Some(&vec![9]));
        assert_eq!(cache.0.lock().unwrap().len(), CACHED_RENDERS);
    }
}
