//! Plan item 115, the render safety net: fixed edits rendered at full size as export renders
//! them, but without the running app, so an engine change can be checked against stored
//! references (and timed) before it lands.

use std::sync::Arc;

use image::DynamicImage;
use serde_json::Value;

use crate::app_settings::AppSettings;
use crate::app_state::GpuLane;
use crate::export_processing::{FullSizeInputs, render_full_size};
use crate::formats::is_raw_file;
use crate::gpu_processing::headless_gpu_context;
use crate::image_loader::{BaseSize, prepare_base_image};
use crate::image_processing::{GpuContext, RenderOutputPrecision, resolve_tonemapper_override};
use crate::lut_processing::{LutCache, lut_for_adjustments_in};
use crate::mask_generation::MaskDefinition;

/// Renders photos with their edits as export does, on its own GPU lane and LUT cache, with the
/// app's default settings.
pub(crate) struct ReferenceRenderer {
    context: GpuContext,
    lane: GpuLane,
    luts: LutCache,
    settings: AppSettings,
}

impl ReferenceRenderer {
    /// `None` on a machine without a usable GPU adapter. Loads the bundled Lensfun database and
    /// demosaics RAW files on its GPU, as start-up does, so version 2 lens corrections find
    /// their profiles and RAW files decode as in the app.
    pub fn new() -> Option<Self> {
        crate::lens_correction::use_bundled_database();
        let context = headless_gpu_context()?;
        crate::demosaic::use_gpu(&context);
        Some(Self {
            context,
            lane: GpuLane::default(),
            luts: LutCache::default(),
            settings: AppSettings::default(),
        })
    }

    /// The app settings it renders with (the defaults).
    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    /// Forgets the photos uploaded to the GPU, so the next render uploads its photo again, as a
    /// render of a photo not yet shown does.
    pub fn forget_sources(&self) {
        self.lane.clear_sources();
    }

    /// The photo at `path`, decoded as export decodes it.
    pub fn load(&self, path: &str) -> Result<DynamicImage, String> {
        crate::export_processing::load_export_source(path, &self.settings)
    }

    /// `decoded`, the photo at `path` (any name for a synthetic image), with `adjustments` as
    /// export renders it at full size, before resizing and watermarks.
    pub fn render(
        &self,
        path: &str,
        decoded: &DynamicImage,
        adjustments: &Value,
        precision: RenderOutputPrecision,
    ) -> Result<DynamicImage, String> {
        let mut adjustments = adjustments.clone();
        crate::lens_correction::insert_lens_profile(path, &mut adjustments);
        let is_raw = is_raw_file(path);
        let base = prepare_base_image(decoded, path, &adjustments, BaseSize::Upscaled)
            .map_err(|e| format!("Failed to prepare base image: {}", e))?;
        let base_scale = crate::ai_upscale::scale_between(decoded, &base);
        render_full_size(
            path,
            &base,
            base_scale,
            &adjustments,
            &self.context,
            FullSizeInputs {
                lane: &self.lane,
                warped_image: |masks: &[MaskDefinition]| {
                    masks
                        .iter()
                        .any(MaskDefinition::requires_warped_image)
                        .then(|| {
                            crate::mask_generation::MaskPhoto::full(Arc::new(
                                crate::full_warped_image(decoded, is_raw, &adjustments),
                            ))
                        })
                },
                lut: lut_for_adjustments_in(&self.luts, &adjustments),
                tonemapper_override: resolve_tonemapper_override(&self.settings, is_raw),
            },
            is_raw,
            "reference_render",
            precision,
        )
    }
}

/// A photo-like synthetic image: colour gradients, hard edges, and a few highlights above 1.
pub(crate) fn scene(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, y| {
        let checker = ((x / 23 + y / 17) % 2) as f32;
        let highlight = x % 97 == 40 && y % 61 == 30;
        let lift = if highlight { 2.5 } else { 0.0 };
        image::Rgb([
            0.15 + 0.6 * x as f32 / width as f32 + lift,
            0.1 + 0.5 * checker + lift,
            0.8 * y as f32 / height as f32 + lift,
        ])
    }))
}

mod tests {
    use super::*;
    use crate::reference_edits::{EDIT_SET_VERSION, Feature, Photo, REFERENCE_EDITS, Size};
    use image::{GenericImageView, GrayImage, RgbImage};
    use serde_json::json;
    use std::path::PathBuf;
    use std::time::Instant;

    /// Set (to anything) to record every reference again, replacing the stored ones: only on
    /// purpose, with the reason recorded in `HANDOFF.md`. Missing references are always recorded.
    const RECORD_VAR: &str = "REFERENCE_RENDERS_RECORD";

    /// How far a render may move from its reference, in 8-bit levels: one level anywhere (GPU
    /// rounding), a mean far below a level, and at most 0.1 % of values changed at all.
    const MAX_WORST: u8 = 1;
    const MAX_MEAN: f64 = 0.01;
    const MAX_CHANGED: f64 = 0.001;

    /// The owner's reference photos (`HANDOFF.md`), beside `src-tauri`.
    fn photos_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../images")
    }

    /// The stored references of this edit set's version.
    fn references_dir() -> PathBuf {
        photos_dir()
            .join("references")
            .join(format!("edit-set-v{EDIT_SET_VERSION}"))
    }

    struct Difference {
        worst: u8,
        /// Mean absolute difference per value, in levels.
        mean: f64,
        /// Share of values that differ at all.
        changed: f64,
    }

    fn difference(reference: &RgbImage, render: &RgbImage) -> Difference {
        let pairs = reference.as_raw().iter().zip(render.as_raw());
        let (mut worst, mut sum, mut changed) = (0u8, 0u64, 0u64);
        for (a, b) in pairs {
            let d = a.abs_diff(*b);
            worst = worst.max(d);
            sum += u64::from(d);
            changed += u64::from(d > 0);
        }
        let count = reference.as_raw().len().max(1) as f64;
        Difference {
            worst,
            mean: sum as f64 / count,
            changed: changed as f64 / count,
        }
    }

    /// Where a render differs, as a grey image (16× the largest channel difference) to look at.
    fn difference_image(reference: &RgbImage, render: &RgbImage) -> GrayImage {
        GrayImage::from_fn(reference.width(), reference.height(), |x, y| {
            let (a, b) = (reference.get_pixel(x, y).0, render.get_pixel(x, y).0);
            let d = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0);
            image::Luma([d.saturating_mul(16)])
        })
    }

    /// The reference edits on the owner's photos render as their stored references (Plan
    /// item 115). Missing references are recorded; `REFERENCE_RENDERS_RECORD` records all.
    /// Run on the Mac: `cargo test reference_renders_match -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the owner's photos in images/ and a GPU (HANDOFF.md)"]
    fn reference_renders_match() {
        let renderer = ReferenceRenderer::new().expect("the reference renders need a GPU");
        let record_all = std::env::var_os(RECORD_VAR).is_some();
        let references = references_dir();
        std::fs::create_dir_all(&references).unwrap();
        let mut failures = Vec::new();

        for edit in &REFERENCE_EDITS {
            let (path, decoded) = match edit.photo {
                Photo::File(name) => {
                    let path = photos_dir().join(name).to_string_lossy().into_owned();
                    match renderer.load(&path) {
                        Ok(decoded) => (path, decoded),
                        Err(error) => {
                            failures.push(format!("{}: cannot load {name}: {error}", edit.name));
                            continue;
                        }
                    }
                }
                Photo::Scene(width, height) => ("synthetic-scene.tif".into(), scene(width, height)),
            };
            let size = Size {
                width: decoded.width(),
                height: decoded.height(),
            };
            let adjustments = (edit.adjustments)(size);

            if edit.covers.contains(&Feature::LensCorrectionV2) {
                let mut resolved = adjustments.clone();
                crate::lens_correction::insert_lens_profile(&path, &mut resolved);
                if !resolved[crate::lens_correction::RESOLVED_LENS_PROFILE_KEY].is_object() {
                    failures.push(format!(
                        "{}: no Lensfun profile for this photo's lens, so lens correction v2 is not covered",
                        edit.name
                    ));
                }
            }

            let started = Instant::now();
            let render = match renderer.render(
                &path,
                &decoded,
                &adjustments,
                RenderOutputPrecision::EightBit,
            ) {
                Ok(render) => render.to_rgb8(),
                Err(error) => {
                    failures.push(format!("{}: render failed: {error}", edit.name));
                    continue;
                }
            };
            let seconds = started.elapsed().as_secs_f64();

            let reference_path = references.join(format!("{}.png", edit.name));
            if record_all || !reference_path.exists() {
                render.save(&reference_path).unwrap();
                eprintln!(
                    "{}: recorded {} ({seconds:.2} s)",
                    edit.name,
                    reference_path.display()
                );
                continue;
            }
            let reference = image::open(&reference_path).unwrap().to_rgb8();
            if reference.dimensions() != render.dimensions() {
                failures.push(format!(
                    "{}: size {:?}, reference {:?}",
                    edit.name,
                    render.dimensions(),
                    reference.dimensions()
                ));
                continue;
            }
            let Difference {
                worst,
                mean,
                changed,
            } = difference(&reference, &render);
            eprintln!(
                "{}: worst {worst}, mean {mean:.4}, changed {:.4} % ({seconds:.2} s)",
                edit.name,
                changed * 100.0
            );
            if worst > MAX_WORST || mean > MAX_MEAN || changed > MAX_CHANGED {
                let stem = references.join(edit.name);
                render.save(stem.with_extension("new.png")).unwrap();
                difference_image(&reference, &render)
                    .save(stem.with_extension("diff.png"))
                    .unwrap();
                failures.push(format!(
                    "{}: worst {worst}, mean {mean:.4}, changed {:.4} % (new render and difference saved beside the reference)",
                    edit.name,
                    changed * 100.0
                ));
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    #[test]
    fn differences_are_measured_per_value() {
        let reference = RgbImage::from_pixel(10, 10, image::Rgb([100, 100, 100]));
        let mut render = reference.clone();
        render.put_pixel(3, 3, image::Rgb([102, 100, 99]));
        let Difference {
            worst,
            mean,
            changed,
        } = difference(&reference, &render);
        assert_eq!(worst, 2);
        assert!((mean - 3.0 / 300.0).abs() < 1e-12);
        assert!((changed - 2.0 / 300.0).abs() < 1e-12);
        assert_eq!(difference_image(&reference, &render).get_pixel(3, 3)[0], 32);
    }

    fn mean_luma(image: &DynamicImage) -> f64 {
        let rgb = image.to_rgb8();
        let sum: u64 = rgb.pixels().flat_map(|p| p.0).map(u64::from).sum();
        sum as f64 / (rgb.width() * rgb.height() * 3) as f64
    }

    /// The headless render runs the export path: full size, repeatable, and an edit shows.
    #[test]
    fn a_reference_render_is_full_size_repeatable_and_edited() {
        let Some(renderer) = ReferenceRenderer::new() else {
            eprintln!("No GPU adapter; skipping the reference render check.");
            return;
        };
        let image = scene(301, 197);
        let render = |adjustments: Value| {
            renderer
                .render(
                    "synthetic-scene.tif",
                    &image,
                    &adjustments,
                    RenderOutputPrecision::EightBit,
                )
                .unwrap()
        };

        let plain = render(json!({}));
        assert_eq!(plain.dimensions(), (301, 197));
        assert_eq!(plain.to_rgb8(), render(json!({})).to_rgb8());

        let brighter = render(json!({ "exposure": 1.0 }));
        assert!(mean_luma(&brighter) > mean_luma(&plain) + 10.0);
    }
}
