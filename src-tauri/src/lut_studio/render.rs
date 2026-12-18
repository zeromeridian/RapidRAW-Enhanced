//! Preview photos: a Library photo rendered as export renders it, stopped at the colour the LUT
//! stage reads (`SampleProbe::LutInput`), so LUT Studio previews a look on exactly what
//! ThisIsRAW will apply it to (`LUT_STUDIO_PLAN.md`, "Preview photos: rendered by TIR").
//! Reference stills for matching are rendered the same way but finished, with their whole look
//! ("Reference stills for matching"). The steps after the LUT (Black & White, Zone tints, grain,
//! mask blend modes) run in the preview itself, after the live LUT
//! (`src/utils/lutStudio/afterLut.glsl`); a preview photo carries what they read ([`AfterLut`]).

use crate::AppState;
use crate::edit_history::adjustments_digest;
use crate::export_processing::{
    FullSizeInputs, FullSizeJob, PreparedPhoto, load_sidecar_adjustments, prepare_photo_for_render,
    with_full_size_job,
};
use crate::file_management::parse_virtual_path;
use crate::formats::is_raw_file;
use crate::gpu_processing::{SampleProbe, get_or_init_gpu_context};
use crate::image_processing::{
    AllAdjustments, MAX_MASKS, RenderOutputPrecision, resolve_tonemapper_override_from_handle,
};
use crate::lut_processing::lut_for_adjustments;
use crate::mask_generation::MaskDefinition;
use crate::zone_tint::ZoneTintSettings;
use bytemuck::{Pod, Zeroable};
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage};
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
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

/// A mask with a step after the LUT, as `afterLut.glsl`'s `AfterLutMask`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct AfterLutMask {
    /// Grain amount, size and roughness, as `grain_delta` reads them; w pads.
    grain: [f32; 4],
    /// Black & White (1 or 0) and `blend_colors`' mode (0 is Normal); z and w pad.
    steps: [u32; 4],
}

/// The steps after the LUT as the shader runs them, from the values it reads, laid out as
/// `afterLut.glsl`'s `AfterLut` (the same in std140 and std430: every member is a vec4 or sits
/// in one), so LUT Studio's preview uploads it unchanged as its uniform block.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct AfterLut {
    /// The custom profile's Zone Editor, applied by `profile_amount`; `enabled` 0 when off.
    profile_zone_tint: ZoneTintSettings,
    /// The photo's own Zone Editor; `enabled` 0 when off.
    zone_tint: ZoneTintSettings,
    /// Grain amount, size and roughness; w pads.
    grain: [f32; 4],
    monochrome: u32,
    profile_amount: f32,
    mask_count: u32,
    padding: u32,
    /// The masks with a step after the LUT, in their order in the edit (`mask_count` of them).
    masks: [AfterLutMask; MAX_MASKS],
}

/// What a preview photo carries for the steps after its LUT: the settings, the masks they list
/// (by their place in the edit, which their bitmaps share) and the planes they need.
#[derive(Debug, PartialEq)]
pub struct AfterLutSteps {
    pub(crate) settings: AfterLut,
    pub(crate) masks: Vec<usize>,
    /// The blend backdrop plane follows (a mask has a blend mode).
    pub(crate) has_backdrop: bool,
    /// The Zone smoothing plane follows (a Zone Editor that is on smooths its mask).
    pub(crate) has_smoothing: bool,
}

impl AfterLutSteps {
    pub fn of(adjustments: &AllAdjustments) -> Self {
        let global = &adjustments.global;
        let mut settings = AfterLut {
            profile_zone_tint: if global.has_profile == 1 {
                global.profile_zone_tint
            } else {
                ZoneTintSettings::zeroed()
            },
            zone_tint: global.zone_tint,
            grain: [
                global.grain_amount,
                global.grain_size,
                global.grain_roughness,
                0.0,
            ],
            monochrome: global.monochrome,
            profile_amount: global.profile_amount,
            ..AfterLut::zeroed()
        };
        let mut masks = Vec::new();
        for (index, mask) in adjustments.mask_adjustments
            [..(adjustments.mask_count as usize).min(MAX_MASKS)]
            .iter()
            .enumerate()
            .filter(|(_, mask)| {
                mask.monochrome == 1 || mask.grain_amount > 0.0 || mask.blend_mode != 0
            })
        {
            settings.masks[masks.len()] = AfterLutMask {
                grain: [
                    mask.grain_amount,
                    mask.grain_size,
                    mask.grain_roughness,
                    0.0,
                ],
                steps: [mask.monochrome, mask.blend_mode, 0, 0],
            };
            masks.push(index);
        }
        settings.mask_count = masks.len() as u32;
        let smooths = |tint: &ZoneTintSettings| tint.enabled == 1 && tint.smoothing[0] > 0.0;
        Self {
            has_backdrop: settings.masks[..masks.len()]
                .iter()
                .any(|mask| mask.steps[1] != 0),
            has_smoothing: smooths(&settings.profile_zone_tint) || smooths(&settings.zone_tint),
            settings,
            masks,
        }
    }

    /// Whether any step runs after the LUT.
    fn any(&self) -> bool {
        let settings = &self.settings;
        settings.monochrome == 1
            || settings.profile_zone_tint.enabled == 1
            || settings.zone_tint.enabled == 1
            || settings.grain[0] > 0.0
            || !self.masks.is_empty()
    }
}

/// A 16-bit RGBA image as `[width u32 LE][height u32 LE][rgba u16 LE …]`, top row first.
pub fn rgba16_bytes(image: &image::ImageBuffer<image::Rgba<u16>, Vec<u16>>) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + image.as_raw().len() * 2);
    out.extend_from_slice(&image.width().to_le_bytes());
    out.extend_from_slice(&image.height().to_le_bytes());
    push_u16s(&mut out, image.as_raw());
    out
}

fn push_u16s(out: &mut Vec<u8>, values: &[u16]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// A render read back from [`rgba16_bytes`]: its size and its colours, 0–1, top row first.
pub fn rgb_pixels(bytes: &[u8]) -> (u32, u32, Vec<engine::color::Rgb>) {
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (width, height) = (word(0), word(4));
    let pixels = bytes[8..8 + (width * height) as usize * 8]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|p| [0, 2, 4].map(|at| f64::from(u16::from_le_bytes([p[at], p[at + 1]])) / 65535.0))
        .collect();
    (width, height, pixels)
}

/// The image shrunk so its long edge is at most `edge`.
fn fit(image: DynamicImage, edge: u32) -> DynamicImage {
    if image.width().max(image.height()) > edge {
        image.resize(edge, edge, FilterType::Lanczos3)
    } else {
        image
    }
}

/// Flags of a preview photo's steps after the LUT ([`preview_bytes`]).
const ANY_STEP: u32 = 1;
const HAS_BACKDROP: u32 = 2;
const HAS_SMOOTHING: u32 = 4;

/// A preview photo: the photo ([`rgba16_bytes`]), then `[flags u32 LE][mask planes u32 LE]
/// [settings length u32 LE][0 u32]`, the settings ([`AfterLut`]), and the planes the flags name,
/// each the photo's size, top row first: the blend backdrop (RGB u16 LE), the Zone smoothing
/// factors (RG u16 LE, `SampleProbe::ZoneSmoothing`), one influence plane (u8) per listed mask.
fn preview_bytes(job: &FullSizeJob) -> Result<Vec<u8>, String> {
    let steps = AfterLutSteps::of(job.adjustments());
    let stage = |probe: SampleProbe, tag: &str| {
        job.render(Some(probe), tag, RenderOutputPrecision::SixteenBit)
    };
    let photo = fit(
        stage(SampleProbe::LutInput, "lut_studio_input")?,
        PREVIEW_EDGE,
    )
    .to_rgba16();
    let (width, height) = photo.dimensions();
    // Each plane at the photo's size, resampled as the photo was.
    let sized = |image: DynamicImage| {
        if (image.width(), image.height()) == (width, height) {
            image
        } else {
            image.resize_exact(width, height, FilterType::Lanczos3)
        }
    };

    let mut out = rgba16_bytes(&photo);
    let flag = |on: bool, flag: u32| if on { flag } else { 0 };
    let flags = flag(steps.any(), ANY_STEP)
        | flag(steps.has_backdrop, HAS_BACKDROP)
        | flag(steps.has_smoothing, HAS_SMOOTHING);
    let settings = bytemuck::bytes_of(&steps.settings);
    for word in [flags, steps.masks.len() as u32, settings.len() as u32, 0] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(settings);
    if steps.has_backdrop {
        let backdrop = sized(stage(SampleProbe::BlendBackdrop, "lut_studio_backdrop")?);
        push_u16s(&mut out, backdrop.to_rgb16().as_raw());
    }
    if steps.has_smoothing {
        let smoothing = sized(stage(SampleProbe::ZoneSmoothing, "lut_studio_smoothing")?);
        for pixel in smoothing.to_rgba16().pixels() {
            push_u16s(&mut out, &pixel.0[..2]);
        }
    }
    for &index in &steps.masks {
        let bitmap = job
            .mask_bitmaps()
            .get(index)
            .cloned()
            .unwrap_or_else(|| GrayImage::new(width, height));
        out.extend_from_slice(sized(DynamicImage::ImageLuma8(bitmap)).to_luma8().as_raw());
    }
    Ok(out)
}

/// The photo at `path` (a virtual copy too) through its edit up to the LUT stage, 16-bit, its
/// long edge at most [`PREVIEW_EDGE`], with what the steps after the LUT read:
/// [`preview_bytes`]. `active` is the editor's edit of the photo open in Develop, which may not
/// be saved yet; other photos use their saved edit.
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
        &AtomicBool::new(false),
    )?;
    let is_raw = is_raw_file(&source);
    let bytes = with_full_size_job(
        &source,
        &base_image,
        base_scale,
        &adjustments,
        &context,
        FullSizeInputs {
            lane: &state.editor_gpu,
            warped_image: |_: &[MaskDefinition]| mask_photo,
            // A preview photo stops before the LUT stage, so it needs no LUT.
            lut: match stage {
                Stage::LutInput => None,
                Stage::Finished => lut_for_adjustments(state, &adjustments),
            },
            tonemapper_override: resolve_tonemapper_override_from_handle(app_handle, is_raw),
        },
        is_raw,
        |job| match stage {
            Stage::LutInput => preview_bytes(job),
            Stage::Finished => job
                .render(
                    None,
                    "lut_studio_reference",
                    RenderOutputPrecision::SixteenBit,
                )
                .map(|rendered| rgba16_bytes(&fit(rendered, REFERENCE_EDGE).to_rgba16())),
        },
    )?;
    let bytes = Arc::new(bytes);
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
    rgba16_bytes(&image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba16_bytes_have_a_header_and_little_endian_values() {
        let image =
            image::ImageBuffer::from_fn(2, 1, |x, _| image::Rgba([x as u16, 0x1234, 0, 65535]));
        let mut bytes = rgba16_bytes(&image);
        assert_eq!(&bytes[..8], &[2, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(bytes.len(), 8 + 2 * 4 * 2);
        assert_eq!(&bytes[8..16], &[0, 0, 0x34, 0x12, 0, 0, 0xff, 0xff]);
        // Read back: the size and the colours, alpha dropped, whatever follows the photo.
        bytes.extend_from_slice(&[7; 12]);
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
        assert_eq!(bytes.len(), 8 + (w * h) as usize * 4 * 2);
        // The first patch, as the chart has it.
        let first = testkit::chart::patches()[0]
            .rgb
            .map(|v| (v * 65535.0).round() as u16);
        let red = u16::from_le_bytes([bytes[8], bytes[9]]);
        assert_eq!(red, first[0]);
    }

    #[test]
    fn the_steps_after_the_lut_are_read_from_the_edit() {
        let after = |adjustments: Value| {
            AfterLutSteps::of(&crate::image_processing::get_all_adjustments_from_json(
                &adjustments,
                false,
                None,
            ))
        };
        assert!(!after(serde_json::json!({"exposure": 1.0})).any());

        let global = after(serde_json::json!({"monochrome": true, "grainAmount": 30}));
        assert!(global.any());
        assert_eq!(global.settings.monochrome, 1);
        assert!(global.settings.grain[0] > 0.0);
        assert!(global.masks.is_empty() && !global.has_backdrop && !global.has_smoothing);

        // Only masks with a step after the LUT are listed, by their place in the edit; a blend
        // mode needs the backdrop.
        let mask = |adjustments: Value, blend_mode: &str| {
            serde_json::json!({
                "id": blend_mode,
                "name": blend_mode,
                "visible": true,
                "invert": false,
                "blendMode": blend_mode,
                "adjustments": adjustments,
                "subMasks": [],
            })
        };
        let masked = after(serde_json::json!({"masks": [
            mask(serde_json::json!({"exposure": 1.0}), "normal"),
            mask(serde_json::json!({}), "multiply"),
            mask(serde_json::json!({"monochrome": true}), "normal"),
        ]}));
        assert_eq!(masked.masks, vec![1, 2]);
        assert_eq!(masked.settings.mask_count, 2);
        let steps: Vec<_> = masked.settings.masks[..2].iter().map(|m| m.steps).collect();
        assert_eq!(steps, vec![[0, 2, 0, 0], [1, 0, 0, 0]]);
        assert!(masked.has_backdrop && !masked.has_smoothing);
    }

    #[test]
    fn the_settings_have_the_glsl_layout() {
        // `afterLut.glsl`'s `AfterLut`: two 256-byte Zone tints, a vec4, four words, then the
        // masks at 32 bytes each.
        assert_eq!(std::mem::size_of::<ZoneTintSettings>(), 256);
        assert_eq!(std::mem::size_of::<AfterLutMask>(), 32);
        assert_eq!(std::mem::offset_of!(AfterLut, masks), 544);
        assert_eq!(std::mem::size_of::<AfterLut>(), 544 + 32 * MAX_MASKS);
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
