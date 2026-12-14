//! Preview photos: a Library photo rendered as export renders it, stopped at the colour the LUT
//! stage reads (`SampleProbe::LutInput`), so LUT Studio previews a look on exactly what
//! ThisIsRAW will apply it to (`LUT_STUDIO_PLAN.md`, "Preview photos: rendered by TIR").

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
use crate::mask_generation::MaskDefinition;
use image::imageops::FilterType;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Longest edge of a preview photo, in pixels.
pub const PREVIEW_EDGE: u32 = 2048;

/// Rendered photos kept: about 22 MB each at 2048 × 1365.
const CACHED_RENDERS: usize = 8;

/// Recent renders by photo and edit (`adjustments_digest`), newest last, so switching between
/// preview photos does not render them again.
#[derive(Default)]
pub struct RenderCache(Mutex<VecDeque<(String, Arc<Vec<u8>>)>>);

impl RenderCache {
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
        if renders.len() == CACHED_RENDERS {
            renders.pop_front();
        }
        renders.push_back((key, bytes));
    }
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

/// The photo at `path` (a virtual copy too) through its edit up to the LUT stage, 16-bit, its
/// long edge at most [`PREVIEW_EDGE`]: [`rgba16_bytes`]. `active` is the editor's edit of the
/// photo open in Develop, which may not be saved yet; other photos use their saved edit.
pub fn render_photo(
    app_handle: &tauri::AppHandle,
    state: &tauri::State<AppState>,
    cache: &RenderCache,
    path: &str,
    active: Option<Value>,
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
    let steps_after_lut = uses_steps_after_lut(&get_all_adjustments_from_json(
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
            // The probe stops before the LUT stage.
            lut: None,
            tonemapper_override,
            probe: Some(SampleProbe::LutInput),
        },
        is_raw,
        "lut_studio_input",
        RenderOutputPrecision::SixteenBit,
    )?;
    let fitted = if rendered.width().max(rendered.height()) > PREVIEW_EDGE {
        rendered.resize(PREVIEW_EDGE, PREVIEW_EDGE, FilterType::Lanczos3)
    } else {
        rendered
    };
    let bytes = Arc::new(rgba16_bytes(&fitted.to_rgba16(), steps_after_lut));
    cache.insert(key, Arc::clone(&bytes));
    Ok(bytes)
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
        let cache = RenderCache::default();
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
