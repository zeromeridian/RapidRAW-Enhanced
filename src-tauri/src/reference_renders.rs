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
    use crate::reference_edits::{
        EDIT_SET_VERSION, Feature, Photo, REFERENCE_EDITS, Size, TONE_SWEEP_PHOTOS,
        TONE_SWEEP_SLIDERS, TONE_SWEEP_VALUES, pad_limit_sweep, tone_sweep,
    };
    use image::codecs::jpeg::JpegEncoder;
    use image::imageops::FilterType;
    use image::{GenericImageView, GrayImage, Rgb32FImage, RgbImage};
    use serde_json::json;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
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

    /// The long edge of the tone sweep's files, in pixels: the size the matching Lightroom
    /// Classic exports use.
    const SWEEP_LONG_EDGE: u32 = 2560;
    const SWEEP_JPEG_QUALITY: u8 = 95;

    /// Renders `sweep` of each of `TONE_SWEEP_PHOTOS` and saves every render as an sRGB JPEG
    /// to `images/<folder>/<stem>_<label>.jpg` (replacing the previous run); `inspect` also
    /// gets each saved picture, in the sweep's order.
    fn save_sweeps(
        folder: &str,
        sweep: fn(&str) -> Vec<(String, serde_json::Value)>,
        mut inspect: impl FnMut(&str, &str, &RgbImage),
    ) {
        let renderer = ReferenceRenderer::new().expect("the sweeps need a GPU");
        let sweeps = photos_dir().join(folder);
        std::fs::create_dir_all(&sweeps).unwrap();
        let mut failures = Vec::new();

        for name in TONE_SWEEP_PHOTOS {
            let path = photos_dir().join(name).to_string_lossy().into_owned();
            let decoded = match renderer.load(&path) {
                Ok(decoded) => decoded,
                Err(error) => {
                    failures.push(format!("cannot load {name}: {error}"));
                    continue;
                }
            };
            let stem = Path::new(name).file_stem().unwrap().to_string_lossy();
            for (label, adjustments) in sweep(name) {
                let render = match renderer.render(
                    &path,
                    &decoded,
                    &adjustments,
                    RenderOutputPrecision::EightBit,
                ) {
                    Ok(render) => render,
                    Err(error) => {
                        failures.push(format!("{stem} {label}: render failed: {error}"));
                        continue;
                    }
                };
                let small = render
                    .resize(SWEEP_LONG_EDGE, SWEEP_LONG_EDGE, FilterType::Lanczos3)
                    .to_rgb8();
                let file = sweeps.join(format!("{stem}_{label}.jpg"));
                let writer = std::io::BufWriter::new(std::fs::File::create(&file).unwrap());
                JpegEncoder::new_with_quality(writer, SWEEP_JPEG_QUALITY)
                    .encode_image(&small)
                    .unwrap();
                eprintln!("{}", file.display());
                inspect(&stem, &label, &small);
            }
            renderer.forget_sources();
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    /// Item 19b's phase (c): the photos of `TONE_SWEEP_PHOTOS`, plain and with each swept tone
    /// slider alone (`reference_edits::tone_sweep`), saved to `images/tone-sweeps/` to compare
    /// with Lightroom Classic exports of the same settings (presets in `images/lrc-presets/`).
    /// Run on the Mac: `cargo test tone_slider_sweeps -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the owner's photos in images/ and a GPU (HANDOFF.md)"]
    fn tone_slider_sweeps() {
        save_sweeps("tone-sweeps", tone_sweep, |_, _, _| {});
    }

    /// Plan item 104: each Orbit Blend Pad tool at its slider's end and taken by the pad to its
    /// engine limit (`reference_edits::pad_limit_sweep`), saved to `images/pad-limits/` for the
    /// owner to check that every limit renders cleanly. Prints how far each limit moves the
    /// picture from the slider's end (a mean near 0 means the limit adds nothing).
    /// Run on the Mac: `cargo test blend_pad_engine_limits -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the owner's photos in images/ and a GPU (HANDOFF.md)"]
    fn blend_pad_engine_limits() {
        let mut at_end: Option<RgbImage> = None;
        let mut report = Vec::new();
        save_sweeps("pad-limits", pad_limit_sweep, |stem, label, picture| {
            // The sweep pairs each slider end with its limit, the end first.
            match at_end.take() {
                Some(end) => {
                    let change = difference(&end, picture);
                    report.push(format!(
                        "| {stem} | {label} | {:.2} | {} | {:.1} % |",
                        change.mean,
                        change.worst,
                        change.changed * 100.0
                    ));
                }
                None if label != "plain" => at_end = Some(picture.clone()),
                None => {}
            }
        });
        eprintln!("\nChange from the slider's end to the engine limit, in 8-bit levels");
        eprintln!("| Photo | Limit | Mean | Worst | Values changed |\n|---|---|---|---|---|");
        eprintln!("{}", report.join("\n"));
    }

    /// Tone bands by the luma of a pixel in its app's plain picture, in 8-bit sRGB levels
    /// (upper bounds, inclusive).
    const TONE_BANDS: [(&str, u8); 5] = [
        ("deep shadows", 25),
        ("shadows", 76),
        ("midtones", 178),
        ("highlights", 229),
        ("near white", 255),
    ];

    /// The luma of sRGB values given in any scale (8-bit levels here), in the same scale.
    fn luma([r, g, b]: [f64; 3]) -> f64 {
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// How far `edited` moved from `plain` in each of `TONE_BANDS`: the share of pixels in the
    /// band and their mean luma change in levels (`None` for an empty band).
    fn tone_response(plain: &RgbImage, edited: &RgbImage) -> [(f64, Option<f64>); 5] {
        let (mut counts, mut sums) = ([0u64; 5], [0f64; 5]);
        for (before, after) in plain.pixels().zip(edited.pixels()) {
            let level = luma(before.0.map(f64::from));
            let band = TONE_BANDS
                .iter()
                .position(|(_, upper)| level <= f64::from(*upper) + 0.5)
                .unwrap_or(TONE_BANDS.len() - 1);
            counts[band] += 1;
            sums[band] += luma(after.0.map(f64::from)) - level;
        }
        let total = counts.iter().sum::<u64>().max(1) as f64;
        std::array::from_fn(|band| {
            let count = counts[band];
            (
                count as f64 / total,
                (count > 0).then(|| sums[band] / count as f64),
            )
        })
    }

    /// The file stem of the photo `name`.
    fn stem_of(name: &str) -> String {
        Path::new(name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }

    /// The XMP packet `file` (an export) carries, if any.
    fn embedded_xmp(file: &Path) -> Option<String> {
        const END: &str = "</x:xmpmeta>";
        let bytes =
            std::fs::read(file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let text = String::from_utf8_lossy(&bytes);
        let start = text.find("<x:xmpmeta")?;
        let end = text[start..]
            .find(END)
            .map_or(text.len(), |end| start + end + END.len());
        Some(text[start..end].to_string())
    }

    /// The Lightroom Classic develop settings `file` (an export) carries in its XMP, by name;
    /// empty when it carries none.
    fn embedded_settings(file: &Path) -> HashMap<String, String> {
        embedded_xmp(file)
            .and_then(|xmp| crate::lightroom_xmp::imported_edit(&xmp, &json!({}), true).ok())
            .map(|edit| edit.settings)
            .unwrap_or_default()
    }

    /// The Lightroom Classic exports of the tone sweep in `images/tone-sweeps-lrc/` (JPEGs),
    /// by photo stem and sweep label (`plain`, `shadows-25`). The label comes from the develop
    /// settings each export carries, so file names do not matter; the photo is the export's
    /// `RawFileName` when that is one of `TONE_SWEEP_PHOTOS`, else its file name up to the first
    /// `_` (exports of renamed copies, 2026-12-05).
    fn lightroom_sweep_exports() -> HashMap<(String, String), PathBuf> {
        let folder = photos_dir().join("tone-sweeps-lrc");
        let stems: Vec<String> = TONE_SWEEP_PHOTOS.iter().map(|name| stem_of(name)).collect();
        let mut exports = HashMap::new();
        for entry in std::fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        {
            let file = entry.unwrap().path();
            if !file
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("jpg"))
            {
                continue;
            }
            let settings = embedded_settings(&file);
            let by_name = stem_of(&file.to_string_lossy())
                .split('_')
                .next()
                .map(str::to_string);
            let by_raw = settings.get("RawFileName").map(|name| stem_of(name));
            let Some(stem) = [by_raw, by_name]
                .into_iter()
                .flatten()
                .find(|stem| stems.contains(stem))
            else {
                continue;
            };
            let moved: Vec<String> = TONE_SWEEP_SLIDERS
                .iter()
                .filter_map(|slider| {
                    let (first, rest) = slider.split_at(1);
                    let key = format!("{}{rest}2012", first.to_uppercase());
                    let value: i32 = settings.get(&key)?.trim_start_matches('+').parse().ok()?;
                    (value != 0).then(|| format!("{slider}{value:+}"))
                })
                .collect();
            let label = match moved.as_slice() {
                [] => "plain".to_string(),
                [one] => one.clone(),
                _ => panic!("{}: moves more than one slider", file.display()),
            };
            if let Some(other) = exports.insert((stem, label.clone()), file.clone()) {
                panic!(
                    "{} and {} are both {label}",
                    other.display(),
                    file.display()
                );
            }
        }
        exports
    }

    fn open_rgb8(file: &Path) -> RgbImage {
        image::open(file)
            .unwrap_or_else(|error| panic!("{}: {error}", file.display()))
            .to_rgb8()
    }

    /// The ThisIsRAW tone sweep's render of `label` for the photo `stem`.
    fn tir_sweep_file(stem: &str, label: &str) -> PathBuf {
        photos_dir()
            .join("tone-sweeps")
            .join(format!("{stem}_{label}.jpg"))
    }

    /// Item 19b's phase (c): compares what each swept slider does in ThisIsRAW
    /// (`images/tone-sweeps/`, from `tone_slider_sweeps`) and in Lightroom Classic
    /// (`lightroom_sweep_exports`), each against its own plain picture, so the apps' different
    /// base renderings drop out. Prints a table per photo, skipping settings with no Lightroom
    /// Classic export; needs no GPU.
    /// Run: `cargo test tone_sweep_responses -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the tone sweeps and the Lightroom Classic exports in images/"]
    fn tone_sweep_responses() {
        let exports = lightroom_sweep_exports();
        let lightroom =
            |stem: &str, label: &str| exports.get(&(stem.to_string(), label.to_string())).cloned();
        let open = |app: &str, stem: &str, label: &str| match app {
            "TIR" => open_rgb8(&tir_sweep_file(stem, label)),
            _ => open_rgb8(&lightroom(stem, label).expect("a Lightroom Classic export")),
        };
        let cell = |change: Option<f64>| change.map_or("–".to_string(), |c| format!("{c:+.1}"));
        let bands: Vec<_> = TONE_BANDS.iter().map(|(name, _)| *name).collect();

        for name in TONE_SWEEP_PHOTOS {
            let stem = stem_of(name);
            let plains = [
                ("TIR", open("TIR", &stem, "plain")),
                ("LrC", open("LrC", &stem, "plain")),
            ];
            eprintln!("\n{stem}: mean luma change in levels, by tone band of the plain picture");
            eprintln!("| Slider | App | {} |", bands.join(" | "));
            eprintln!("|---|---|{}", "---|".repeat(bands.len()));
            for (app, plain) in &plains {
                let shares = tone_response(plain, plain).map(|(share, _)| share);
                let shares: Vec<_> = shares
                    .iter()
                    .map(|share| format!("{:.0} %", share * 100.0))
                    .collect();
                eprintln!("| share of pixels | {app} | {} |", shares.join(" | "));
            }
            for (label, _) in tone_sweep(name).into_iter().skip(1) {
                if lightroom(&stem, &label).is_none() {
                    continue;
                }
                for (app, plain) in &plains {
                    let edited = open(app, &stem, &label);
                    assert_eq!(
                        plain.dimensions(),
                        edited.dimensions(),
                        "{app} {stem} {label}: size differs from its plain picture"
                    );
                    let changes: Vec<_> = tone_response(plain, &edited)
                        .iter()
                        .map(|(_, change)| cell(*change))
                        .collect();
                    eprintln!("| {label} | {app} | {} |", changes.join(" | "));
                }
            }
        }
    }

    /// Each of `TONE_BANDS`' mean luma change, in levels (0 for an empty band).
    type BandChanges = [f64; 5];

    fn band_changes(response: [(f64, Option<f64>); 5]) -> BandChanges {
        response.map(|(_, change)| change.unwrap_or(0.0))
    }

    /// The response at `value`, read linearly between the swept `points` (value and response,
    /// sorted by value, holding 0 with no change).
    fn response_at(points: &[(f64, BandChanges)], value: f64) -> BandChanges {
        let upper = points
            .partition_point(|(swept, _)| *swept < value)
            .clamp(1, points.len() - 1);
        let ((v0, c0), (v1, c1)) = (points[upper - 1], points[upper]);
        let t = (value - v0) / (v1 - v0);
        std::array::from_fn(|band| c0[band] + (c1[band] - c0[band]) * t)
    }

    /// One photo's part in the fit of one tone slider.
    struct SliderResponses {
        /// ThisIsRAW's response at each swept value, as `response_at` reads it.
        tir: Vec<(f64, BandChanges)>,
        /// Lightroom Classic's response at each exported value.
        lightroom: Vec<(i32, BandChanges)>,
        /// Each band's weight: the smaller of its shares of the two apps' plain pictures, so a
        /// band nearly empty in either says little.
        weights: BandChanges,
    }

    /// How far ThisIsRAW at `value` misses Lightroom Classic at `lightroom_value` over `photos`
    /// (those with that export): the weighted root mean square of the band differences, in
    /// levels.
    fn tone_miss(photos: &[&SliderResponses], value: f64, lightroom_value: i32) -> f64 {
        let (mut sum, mut weight) = (0.0, 0.0);
        for photo in photos {
            let Some((_, target)) = photo
                .lightroom
                .iter()
                .find(|(exported, _)| *exported == lightroom_value)
            else {
                continue;
            };
            let response = response_at(&photo.tir, value);
            for band in 0..TONE_BANDS.len() {
                sum += photo.weights[band] * (response[band] - target[band]).powi(2);
                weight += photo.weights[band];
            }
        }
        (sum / weight.max(f64::EPSILON)).sqrt()
    }

    /// The whole ThisIsRAW slider value from −100 to 100 that misses Lightroom Classic at
    /// `lightroom_value` least over `photos`, and that miss.
    fn best_tone_value(photos: &[&SliderResponses], lightroom_value: i32) -> (i32, f64) {
        (-100..=100)
            .map(|value| (value, tone_miss(photos, f64::from(value), lightroom_value)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap()
    }

    /// Plan item 161 phase 4: for each Lightroom Classic value of each swept tone slider, the
    /// ThisIsRAW value whose response (`tone_response`, each app against its own plain picture)
    /// matches it best over all `TONE_SWEEP_PHOTOS`, read between the swept values; with the
    /// miss there and at the same value (the translation before the fit), and each photo's own
    /// best value, to show how far the photos agree. Needs `tone_slider_sweeps` and the
    /// Lightroom Classic exports (`lightroom_sweep_exports`); no GPU.
    /// Run: `cargo test tone_slider_fit -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the tone sweeps and the Lightroom Classic exports in images/"]
    fn tone_slider_fit() {
        let exports = lightroom_sweep_exports();
        let shares = |plain: &RgbImage| tone_response(plain, plain).map(|(share, _)| share);
        for slider in TONE_SWEEP_SLIDERS {
            let mut photos = Vec::new();
            for name in TONE_SWEEP_PHOTOS {
                let stem = stem_of(name);
                let Some(lightroom_plain) = exports.get(&(stem.clone(), "plain".to_string()))
                else {
                    continue;
                };
                let lightroom_plain = open_rgb8(lightroom_plain);
                let tir_plain = open_rgb8(&tir_sweep_file(&stem, "plain"));
                let mut tir = vec![(0.0, [0.0; 5])];
                for value in TONE_SWEEP_VALUES {
                    let edited = open_rgb8(&tir_sweep_file(&stem, &format!("{slider}{value:+}")));
                    tir.push((
                        f64::from(value),
                        band_changes(tone_response(&tir_plain, &edited)),
                    ));
                }
                tir.sort_by(|(a, _), (b, _)| a.total_cmp(b));
                let lightroom: Vec<_> = TONE_SWEEP_VALUES
                    .iter()
                    .filter_map(|value| {
                        let file = exports.get(&(stem.clone(), format!("{slider}{value:+}")))?;
                        let edited = open_rgb8(file);
                        Some((
                            *value,
                            band_changes(tone_response(&lightroom_plain, &edited)),
                        ))
                    })
                    .collect();
                let (tir_shares, lightroom_shares) = (shares(&tir_plain), shares(&lightroom_plain));
                let weights =
                    std::array::from_fn(|band| tir_shares[band].min(lightroom_shares[band]));
                photos.push((
                    stem,
                    SliderResponses {
                        tir,
                        lightroom,
                        weights,
                    },
                ));
            }
            let mut values: Vec<i32> = photos
                .iter()
                .flat_map(|(_, photo)| photo.lightroom.iter().map(|(value, _)| *value))
                .collect();
            values.sort_unstable();
            values.dedup();
            if values.is_empty() {
                continue;
            }
            let stems: Vec<&str> = photos.iter().map(|(stem, _)| stem.as_str()).collect();
            let all: Vec<&SliderResponses> = photos.iter().map(|(_, photo)| photo).collect();
            eprintln!(
                "\n{slider}: the ThisIsRAW value matching each Lightroom Classic value; misses in levels"
            );
            eprintln!(
                "| LrC | TIR | miss | miss at LrC's value | {} |",
                stems.join(" | ")
            );
            eprintln!("|---|---|---|---|{}", "---|".repeat(stems.len()));
            for value in values {
                let (fit, miss) = best_tone_value(&all, value);
                let same = tone_miss(&all, f64::from(value), value);
                let own: Vec<String> = all
                    .iter()
                    .map(|photo| {
                        if photo
                            .lightroom
                            .iter()
                            .any(|(exported, _)| *exported == value)
                        {
                            best_tone_value(&[photo], value).0.to_string()
                        } else {
                            "–".to_string()
                        }
                    })
                    .collect();
                eprintln!(
                    "| {value:+} | {fit:+} | {miss:.2} | {same:.2} | {} |",
                    own.join(" | ")
                );
            }
        }
    }

    /// The fit reads ThisIsRAW's response between swept values and finds the value that
    /// matches a known Lightroom Classic response.
    #[test]
    fn the_tone_fit_finds_a_known_response() {
        let line = |value: f64| [value * 0.1, value * 0.2, value * 0.3, 0.0, 0.0];
        let photo = SliderResponses {
            tir: [-100.0, -50.0, 0.0, 50.0, 100.0]
                .map(|value| (value, line(value)))
                .to_vec(),
            lightroom: vec![(50, line(30.0)), (-100, line(-75.0))],
            weights: [0.2, 0.3, 0.3, 0.1, 0.1],
        };
        assert_eq!(response_at(&photo.tir, 25.0), line(25.0));
        assert_eq!(best_tone_value(&[&photo], 50), (30, 0.0));
        assert_eq!(best_tone_value(&[&photo], -100).0, -75);
        assert!(tone_miss(&[&photo], 50.0, 50) > 0.0);
    }

    /// Every how many pixels the curve fit reads one: enough for smooth quantiles, quick on
    /// 50 MP photos; a prime, so it does not run along rows.
    const FIT_PIXEL_STEP: usize = 7;
    /// How many quantiles each photo contributes to the curve fit, evenly spaced in rank.
    const FIT_QUANTILES: usize = 200;
    /// Lightroom Classic values at or above this (linear) are clipped and say nothing about
    /// the curve.
    const FIT_LRC_CLIPPED: f32 = 0.995;

    /// Every `FIT_PIXEL_STEP`th pixel of `image` (linear pipeline RGB), times `scale`.
    fn sampled_pixels(image: &image::Rgb32FImage, scale: f32) -> Vec<glam::Vec3> {
        image
            .pixels()
            .step_by(FIT_PIXEL_STEP)
            .map(|pixel| glam::Vec3::from_array(pixel.0) * scale)
            .collect()
    }

    /// Each pixel's largest channel in Natural's tone space (linear ProPhoto), the channel the
    /// curve maps unchanged, sorted.
    fn sorted_largest_tone_channels(pixels: &[glam::Vec3]) -> Vec<f32> {
        let mut values: Vec<f32> = pixels
            .iter()
            .map(|&rgb| crate::tone_mapping::natural_tone_space(rgb).max_element())
            .collect();
        values.sort_by(f32::total_cmp);
        values
    }

    /// Bands of displayed brightness (the largest linear ProPhoto channel, lower bound
    /// inclusive) in which the fit compares how close to neutral pixels are: a midtone band as
    /// the control for the apps' overall colour difference, then the highlights the white
    /// blend acts on.
    const WHITENESS_BANDS: [(f32, f32); 4] = [(0.2, 0.6), (0.6, 0.8), (0.8, 0.95), (0.95, 0.995)];
    /// The white-blend starts the fit tries (1.0: no blend).
    const WHITE_BLEND_STARTS: [f32; 7] = [0.7, 0.75, 0.8, 0.85, 0.9, 0.95, 1.0];

    /// Per band of `WHITENESS_BANDS`, the mean smallest-to-largest channel ratio (1: neutral)
    /// of displayed pixels (linear pipeline RGB) in it, and how many there were.
    fn whiteness(displayed: impl Iterator<Item = glam::Vec3>) -> [(f64, usize); 4] {
        let mut bands = [(0f64, 0usize); 4];
        for rgb in displayed {
            let tone = crate::tone_mapping::natural_tone_space(rgb);
            let max = tone.max_element();
            if let Some(band) = WHITENESS_BANDS
                .iter()
                .position(|&(low, high)| max >= low && max < high)
            {
                bands[band].0 += f64::from(tone.min_element() / max);
                bands[band].1 += 1;
            }
        }
        bands.map(|(sum, count)| (sum / count.max(1) as f64, count))
    }

    /// The value at each of `FIT_QUANTILES` evenly spaced ranks of sorted `values`.
    fn quantiles(values: &[f32]) -> Vec<f32> {
        (0..FIT_QUANTILES)
            .map(|i| {
                let rank = (i as f64 + 0.5) / FIT_QUANTILES as f64;
                values[((rank * values.len() as f64) as usize).min(values.len() - 1)]
            })
            .collect()
    }

    /// A linear value as an 8-bit sRGB level (unrounded).
    fn srgb_level(linear: f32) -> f64 {
        let v = f64::from(linear.clamp(0.0, 1.0));
        let encoded = if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        encoded * 255.0
    }

    /// One photo's curve samples: ThisIsRAW's scene value and Lightroom Classic's displayed
    /// value at the same quantile, without the pairs Lightroom Classic clipped; and the
    /// sampled pixels behind them (linear pipeline RGB), for the white-blend comparison.
    struct FitPhoto {
        stem: String,
        pairs: Vec<(f32, f32)>,
        scene: Vec<glam::Vec3>,
        lrc: Vec<glam::Vec3>,
    }

    impl FitPhoto {
        /// RMS distance in 8-bit sRGB levels between the curve `[B, C, D]` applied to the
        /// scene values times `2^ev` and Lightroom Classic's values.
        fn rms(&self, curve: [f32; 3], ev: f32) -> f64 {
            let scale = ev.exp2();
            let sum: f64 = self
                .pairs
                .iter()
                .map(|&(scene, lrc)| {
                    let toned = crate::tone_mapping::rational_tone_curve(scene * scale, curve);
                    (srgb_level(toned) - srgb_level(lrc)).powi(2)
                })
                .sum();
            (sum / self.pairs.len().max(1) as f64).sqrt()
        }

        /// The exposure (EV) that brings the curve `[B, C, D]` closest to this photo: what
        /// one curve for every camera leaves for this one (golden-section search).
        fn best_ev(&self, curve: [f32; 3]) -> f32 {
            let (mut low, mut high) = (-2.0f32, 2.0f32);
            let ratio = (5.0f32.sqrt() - 1.0) / 2.0;
            for _ in 0..60 {
                let a = high - ratio * (high - low);
                let b = low + ratio * (high - low);
                if self.rms(curve, a) < self.rms(curve, b) {
                    high = b;
                } else {
                    low = a;
                }
            }
            (low + high) / 2.0
        }
    }

    /// Whether the curve `[B, C, D]` rises over the whole range up to the headroom (the
    /// derivative's numerator, `(D − BC)x² + 2x + B`, stays positive there).
    fn rises(curve: [f32; 3]) -> bool {
        let [b, c, d] = curve;
        let headroom = crate::tone_mapping::NATURAL_HEADROOM;
        b > 0.0
            && c > 0.0
            && d > 0.0
            && (d - b * c) * headroom * headroom + 2.0 * headroom + b > 0.0
    }

    /// The minimum of `f` near `start` (Nelder–Mead simplex).
    fn minimise(f: impl Fn([f64; 3]) -> f64, start: [f64; 3]) -> [f64; 3] {
        let mut simplex: Vec<([f64; 3], f64)> = (0..4)
            .map(|vertex| {
                let mut point = start;
                if vertex > 0 {
                    point[vertex - 1] += 0.5;
                }
                (point, f(point))
            })
            .collect();
        for _ in 0..3000 {
            simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
            let centroid: [f64; 3] =
                std::array::from_fn(|k| simplex[..3].iter().map(|(p, _)| p[k]).sum::<f64>() / 3.0);
            let worst = simplex[3].0;
            let along = |t: f64| -> [f64; 3] {
                std::array::from_fn(|k| centroid[k] + t * (worst[k] - centroid[k]))
            };
            let reflected = along(-1.0);
            let reflected_value = f(reflected);
            if reflected_value < simplex[0].1 {
                let expanded = along(-2.0);
                let expanded_value = f(expanded);
                simplex[3] = if expanded_value < reflected_value {
                    (expanded, expanded_value)
                } else {
                    (reflected, reflected_value)
                };
            } else if reflected_value < simplex[2].1 {
                simplex[3] = (reflected, reflected_value);
            } else {
                let contracted = along(0.5);
                let contracted_value = f(contracted);
                if contracted_value < simplex[3].1 {
                    simplex[3] = (contracted, contracted_value);
                } else {
                    let best = simplex[0].0;
                    for vertex in simplex.iter_mut().skip(1) {
                        vertex.0 = std::array::from_fn(|k| best[k] + 0.5 * (vertex.0[k] - best[k]));
                        vertex.1 = f(vertex.0);
                    }
                }
            }
        }
        simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
        simplex[0].0
    }

    /// Plan item 1: how far Natural's tone curve is from Lightroom Classic's Adobe Standard,
    /// and the one curve for every camera that comes closest. Per photo of
    /// `NATURAL_FIT_PHOTOS`, ThisIsRAW's input to the curve (the RAW decoded as export decodes
    /// it, times the file's exposure compensation, as an unedited RAW renders) is paired with
    /// the Lightroom Classic export by quantiles of each pixel's largest ProPhoto channel, the
    /// channel the curve maps unchanged; so the pictures need no alignment. Prints per photo
    /// the error of the current and the fitted curve and the exposure each would still need,
    /// then the fitted constants; then, with the fitted curve, how close to neutral highlights
    /// come out at each white-blend start against Lightroom Classic. Needs no GPU.
    /// Run: `cargo test natural_curve_fit -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the fit photos and their Lightroom Classic exports in images/"]
    fn natural_curve_fit() {
        use crate::reference_edits::NATURAL_FIT_PHOTOS;
        use crate::tone_mapping::{
            NATURAL_CURVE, NATURAL_WHITE_BLEND_START, natural_tone_rgb_with, rational_tone_curve,
        };
        let settings = AppSettings::default();
        let photos: Vec<FitPhoto> = NATURAL_FIT_PHOTOS
            .iter()
            .map(|name| {
                let path = photos_dir().join(name).to_string_lossy().into_owned();
                let stem = Path::new(name)
                    .file_stem()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                let decoded = crate::export_processing::load_export_source(&path, &settings)
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
                let ev = crate::baseline_exposure::natural_exposure_ev(&path);
                let scene = sampled_pixels(&decoded.to_rgb32f(), ev.exp2());
                let export = photos_dir()
                    .join("tone-sweeps-lrc")
                    .join(format!("{stem}_plain.tif"));
                let lrc = image::open(&export)
                    .unwrap_or_else(|error| panic!("{}: {error}", export.display()));
                let lrc = crate::image_processing::apply_srgb_to_linear(DynamicImage::ImageRgb32F(
                    lrc.to_rgb32f(),
                ));
                let lrc = sampled_pixels(&lrc.to_rgb32f(), 1.0);
                let pairs = quantiles(&sorted_largest_tone_channels(&scene))
                    .into_iter()
                    .zip(quantiles(&sorted_largest_tone_channels(&lrc)))
                    .filter(|&(_, lrc)| lrc < FIT_LRC_CLIPPED)
                    .collect();
                eprintln!("{stem}: file exposure compensation {ev:+.2} EV");
                FitPhoto {
                    stem,
                    pairs,
                    scene,
                    lrc,
                }
            })
            .collect();

        let current = NATURAL_CURVE;
        let cost = |curve: [f32; 3]| {
            if !rises(curve) {
                return f64::MAX;
            }
            photos
                .iter()
                .map(|photo| photo.rms(curve, 0.0))
                .sum::<f64>()
                / photos.len() as f64
        };
        let to_curve = |logs: [f64; 3]| logs.map(|log| log.exp() as f32);
        let fitted = to_curve(minimise(
            |logs| cost(to_curve(logs)),
            current.map(|value| f64::from(value).ln()),
        ));

        eprintln!("\n| Photo | Current RMS | Current needs | Fitted RMS | Fitted needs |");
        eprintln!("|---|---|---|---|---|");
        for photo in &photos {
            eprintln!(
                "| {} | {:.1} | {:+.2} EV | {:.1} | {:+.2} EV |",
                photo.stem,
                photo.rms(current, 0.0),
                photo.best_ev(current),
                photo.rms(fitted, 0.0),
                photo.best_ev(fitted),
            );
        }
        eprintln!("| mean | {:.1} | | {:.1} | |", cost(current), cost(fitted));
        for (label, curve) in [("current", current), ("fitted", fitted)] {
            let levels: Vec<String> = [0.01f32, 0.05, 0.18, 0.5, 1.0, 2.0]
                .iter()
                .map(|&x| format!("{x} → {:.0}", srgb_level(rational_tone_curve(x, curve))))
                .collect();
            eprintln!("{label} {curve:?}: {}", levels.join(", "));
        }

        // How close to neutral each band comes out, as ThisIsRAW's ratio minus Lightroom
        // Classic's, less the same difference in the midtone control band.
        let bands: Vec<String> = WHITENESS_BANDS[1..]
            .iter()
            .map(|(low, high)| format!("{low}–{high}"))
            .collect();
        eprintln!(
            "\nWhiteness against LrC, fitted curve (control-corrected; + = whiter than LrC; current start {NATURAL_WHITE_BLEND_START})"
        );
        eprintln!("| Start | {} | Mean square |", bands.join(" | "));
        eprintln!("|---|{}---|", "---|".repeat(bands.len()));
        let lrc_whiteness: Vec<_> = photos
            .iter()
            .map(|photo| whiteness(photo.lrc.iter().copied()))
            .collect();
        for start in WHITE_BLEND_STARTS {
            let (mut sums, mut counts, mut square) = ([0f64; 3], [0usize; 3], 0f64);
            for (photo, lrc) in photos.iter().zip(&lrc_whiteness) {
                let tir = whiteness(
                    photo
                        .scene
                        .iter()
                        .map(|&rgb| natural_tone_rgb_with(rgb, fitted, start)),
                );
                let control = tir[0].0 - lrc[0].0;
                for band in 1..WHITENESS_BANDS.len() {
                    let count = tir[band].1.min(lrc[band].1);
                    let difference = tir[band].0 - lrc[band].0 - control;
                    sums[band - 1] += difference * count as f64;
                    counts[band - 1] += count;
                    square += difference * difference * count as f64;
                }
            }
            let cells: Vec<String> = sums
                .iter()
                .zip(counts)
                .map(|(sum, count)| format!("{:+.3}", sum / count.max(1) as f64))
                .collect();
            let total = counts.iter().sum::<usize>().max(1) as f64;
            eprintln!(
                "| {start} | {} | {:.5} |",
                cells.join(" | "),
                square / total
            );
        }
    }

    #[test]
    fn curve_fit_helpers_find_a_known_curve() {
        let curve = [0.05f32, 5.0, 1.0];
        let photo = FitPhoto {
            stem: "synthetic".into(),
            pairs: (1..100)
                .map(|i| {
                    let scene = i as f32 / 40.0;
                    (
                        scene,
                        crate::tone_mapping::rational_tone_curve(scene * 1.5, curve),
                    )
                })
                .collect(),
            scene: Vec::new(),
            lrc: Vec::new(),
        };
        let grey_and_red = [glam::Vec3::splat(0.5), glam::Vec3::new(1.2, 0.2, 0.2)];
        let bands = whiteness(grey_and_red.into_iter());
        assert_eq!((bands[0].1, bands[1].1), (1, 1));
        assert!((bands[0].0 - 1.0).abs() < 1e-4, "grey is neutral");
        assert!(bands[1].0 < 0.5, "red is far from neutral");
        assert!((photo.best_ev(curve) - 1.5f32.log2()).abs() < 0.01);
        let found = minimise(
            |logs| photo.rms(logs.map(|log| log.exp() as f32), 1.5f32.log2()),
            [0.0, 1.0, 0.5],
        );
        assert!(photo.rms(found.map(|log| log.exp() as f32), 1.5f32.log2()) < 0.1);
        assert!(rises(curve) && !rises([0.05, 5.0, -1.0]));
        assert_eq!(quantiles(&[1.0, 2.0, 3.0, 4.0]).first(), Some(&1.0));
    }

    #[test]
    fn tone_response_measures_each_band_from_the_plain_picture() {
        let mut plain = RgbImage::new(4, 1);
        plain.put_pixel(0, 0, image::Rgb([10, 10, 10]));
        plain.put_pixel(1, 0, image::Rgb([128, 128, 128]));
        plain.put_pixel(2, 0, image::Rgb([128, 128, 128]));
        plain.put_pixel(3, 0, image::Rgb([240, 240, 240]));
        let mut edited = plain.clone();
        edited.put_pixel(1, 0, image::Rgb([138, 138, 138]));
        edited.put_pixel(3, 0, image::Rgb([250, 250, 250]));
        let response = tone_response(&plain, &edited);
        assert_eq!(response[0], (0.25, Some(0.0)));
        assert_eq!(response[1], (0.0, None));
        let (share, change) = response[2];
        assert_eq!(share, 0.5);
        assert!((change.unwrap() - 5.0).abs() < 1e-9);
        assert!((response[4].1.unwrap() - 10.0).abs() < 1e-9);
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

    /// Plan item 161's corpus: photos the owner edited in Lightroom Classic, each as its RAW,
    /// `<stem>.xmp` and Lightroom's export `<stem>.tif` (16-bit sRGB, full size, no output
    /// sharpening).
    fn lightroom_corpus_dir() -> PathBuf {
        photos_dir().join("lrc-corpus")
    }

    /// The corpus's photos with an XMP and an export, by name: the stem and the photo's path.
    fn lightroom_corpus() -> Vec<(String, PathBuf)> {
        let corpus = lightroom_corpus_dir();
        let files: Vec<PathBuf> = std::fs::read_dir(&corpus)
            .unwrap_or_else(|error| panic!("{}: {error}", corpus.display()))
            .map(|entry| entry.unwrap().path())
            .collect();
        let mut photos: Vec<(String, PathBuf)> = files
            .iter()
            .filter(|file| is_raw_file(file))
            .filter_map(|file| {
                let stem = file.file_stem()?.to_string_lossy().into_owned();
                let complete = ["xmp", "tif"]
                    .iter()
                    .all(|extension| file.with_extension(extension).is_file());
                complete.then(|| (stem, file.clone()))
            })
            .collect();
        photos.sort();
        photos
    }

    /// Lightroom's crop in the XMP `settings` (fractions of the photo as the sensor holds it)
    /// in the frame the photo is shown in: left, top, right and bottom fractions.
    fn lightroom_crop(settings: &HashMap<String, String>) -> Option<[f64; 4]> {
        let number =
            |key: &str| -> Option<f64> { settings.get(key)?.trim_start_matches('+').parse().ok() };
        if !settings
            .get("HasCrop")
            .is_some_and(|value| value.eq_ignore_ascii_case("true"))
        {
            return None;
        }
        let [l, t, r, b] = [
            number("CropLeft")?,
            number("CropTop")?,
            number("CropRight")?,
            number("CropBottom")?,
        ];
        // EXIF orientations: 3 turns the picture half round, 6 a quarter clockwise, 8 a
        // quarter anticlockwise.
        Some(match number("Orientation").unwrap_or(1.0) as u8 {
            3 => [1.0 - r, 1.0 - b, 1.0 - l, 1.0 - t],
            6 => [1.0 - b, l, 1.0 - t, r],
            8 => [t, 1.0 - r, b, 1.0 - l],
            _ => [l, t, r, b],
        })
    }

    /// The picture at `file`, past the decoder's default memory limit, which full-size 16-bit
    /// exports of 33 MP and larger exceed.
    fn open_without_limits(file: &Path) -> image::ImageResult<DynamicImage> {
        let mut reader = image::ImageReader::open(file)?.with_guessed_format()?;
        reader.no_limits();
        reader.decode()
    }

    /// The long edge both pictures are reduced to before they are compared, so the test
    /// measures tone and colour, not detail or a pixel's shift.
    const ACCURACY_LONG_EDGE: u32 = 1600;
    /// How far the two pictures' aspect ratios may differ before they are not compared.
    const ACCURACY_MAX_ASPECT_DIFFERENCE: f64 = 0.01;

    /// An sRGB colour (encoded, 0–1) in CIE L*a*b* (D65 white).
    fn srgb_to_lab(rgb: [f32; 3]) -> [f64; 3] {
        let [r, g, b] = rgb.map(|value| {
            let v = f64::from(value.clamp(0.0, 1.0));
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        let xyz = [
            (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / 0.950_47,
            0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b,
            (0.019_333_9 * r + 0.119_192_0 * g + 0.950_304_1 * b) / 1.088_83,
        ];
        let [fx, fy, fz] = xyz.map(|t| {
            let edge = 6.0f64 / 29.0;
            if t > edge.powi(3) {
                t.cbrt()
            } else {
                t / (3.0 * edge * edge) + 4.0 / 29.0
            }
        });
        [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
    }

    /// The CIEDE2000 difference of two L*a*b* colours (Sharma, Wu and Dalal, 2005).
    fn delta_e_2000([l1, a1, b1]: [f64; 3], [l2, a2, b2]: [f64; 3]) -> f64 {
        let pow7 = |c: f64| c.powi(7);
        let c_mean = (a1.hypot(b1) + a2.hypot(b2)) / 2.0;
        let g = 0.5 * (1.0 - (pow7(c_mean) / (pow7(c_mean) + pow7(25.0))).sqrt());
        let (a1, a2) = (a1 * (1.0 + g), a2 * (1.0 + g));
        let (c1, c2) = (a1.hypot(b1), a2.hypot(b2));
        let hue = |b: f64, a: f64| {
            if a == 0.0 && b == 0.0 {
                0.0
            } else {
                b.atan2(a).to_degrees().rem_euclid(360.0)
            }
        };
        let (h1, h2) = (hue(b1, a1), hue(b2, a2));
        let chromatic = c1 * c2 != 0.0;
        let dh = match h2 - h1 {
            _ if !chromatic => 0.0,
            d if d > 180.0 => d - 360.0,
            d if d < -180.0 => d + 360.0,
            d => d,
        };
        let (dl, dc) = (l2 - l1, c2 - c1);
        let dh = 2.0 * (c1 * c2).sqrt() * (dh / 2.0).to_radians().sin();
        let l_mean = (l1 + l2) / 2.0;
        let c_mean = (c1 + c2) / 2.0;
        let h_mean = if !chromatic {
            h1 + h2
        } else if (h1 - h2).abs() <= 180.0 {
            (h1 + h2) / 2.0
        } else if h1 + h2 < 360.0 {
            (h1 + h2 + 360.0) / 2.0
        } else {
            (h1 + h2 - 360.0) / 2.0
        };
        let cos = |degrees: f64| degrees.to_radians().cos();
        let t = 1.0 - 0.17 * cos(h_mean - 30.0)
            + 0.24 * cos(2.0 * h_mean)
            + 0.32 * cos(3.0 * h_mean + 6.0)
            - 0.20 * cos(4.0 * h_mean - 63.0);
        let rotation = 30.0 * (-((h_mean - 275.0) / 25.0).powi(2)).exp();
        let rc = 2.0 * (pow7(c_mean) / (pow7(c_mean) + pow7(25.0))).sqrt();
        let sl = 1.0 + 0.015 * (l_mean - 50.0).powi(2) / (20.0 + (l_mean - 50.0).powi(2)).sqrt();
        let sc = 1.0 + 0.045 * c_mean;
        let sh = 1.0 + 0.015 * c_mean * t;
        let rt = -(2.0 * rotation).to_radians().sin() * rc;
        ((dl / sl).powi(2) + (dc / sc).powi(2) + (dh / sh).powi(2) + rt * (dc / sc) * (dh / sh))
            .sqrt()
    }

    /// How far a render is from Lightroom's export of the same edit.
    struct Accuracy {
        /// Mean CIEDE2000 difference.
        delta_e: f64,
        /// Mean luma difference, render minus Lightroom, in 8-bit levels.
        luma: f64,
        /// The luma difference at the 5, 50 and 95 % quantiles, in 8-bit levels.
        quantiles: [f64; 3],
    }

    /// `render` against `lightroom`, two sRGB pictures of the same size.
    fn accuracy(lightroom: &Rgb32FImage, render: &Rgb32FImage) -> Accuracy {
        let levels = |pixel: &image::Rgb<f32>| pixel.0.map(|value| f64::from(value) * 255.0);
        let (mut delta_e, mut luma_sum) = (0.0, 0.0);
        let (mut lightroom_lumas, mut render_lumas) = (Vec::new(), Vec::new());
        for (expected, actual) in lightroom.pixels().zip(render.pixels()) {
            delta_e += delta_e_2000(srgb_to_lab(expected.0), srgb_to_lab(actual.0));
            let (expected, actual) = (luma(levels(expected)), luma(levels(actual)));
            luma_sum += actual - expected;
            lightroom_lumas.push(expected);
            render_lumas.push(actual);
        }
        lightroom_lumas.sort_by(f64::total_cmp);
        render_lumas.sort_by(f64::total_cmp);
        let count = lightroom_lumas.len().max(1);
        let at = |lumas: &[f64], rank: f64| lumas[((rank * count as f64) as usize).min(count - 1)];
        Accuracy {
            delta_e: delta_e / count as f64,
            luma: luma_sum / count as f64,
            quantiles: [0.05, 0.5, 0.95]
                .map(|rank| at(&render_lumas, rank) - at(&lightroom_lumas, rank)),
        }
    }

    /// The side of the square at the middle of a full-size picture whose crispness is measured.
    const CRISPNESS_SIDE: u32 = 1024;

    /// The mean of `values` (an `n` × `n` grid, row by row) over the square of `radius` around
    /// each value, cut at the grid's edges.
    fn box_mean(values: &[f64], n: usize, radius: usize) -> Vec<f64> {
        let stride = n + 1;
        let mut sums = vec![0.0; stride * stride];
        for y in 0..n {
            for x in 0..n {
                sums[(y + 1) * stride + x + 1] =
                    values[y * n + x] + sums[y * stride + x + 1] + sums[(y + 1) * stride + x]
                        - sums[y * stride + x];
            }
        }
        (0..n * n)
            .map(|index| {
                let (x, y) = (index % n, index / n);
                let (x0, y0) = (x.saturating_sub(radius), y.saturating_sub(radius));
                let (x1, y1) = ((x + radius + 1).min(n), (y + radius + 1).min(n));
                let sum = sums[y1 * stride + x1] - sums[y0 * stride + x1] - sums[y1 * stride + x0]
                    + sums[y0 * stride + x0];
                sum / ((x1 - x0) * (y1 - y0)) as f64
            })
            .collect()
    }

    /// How crisp `image` looks at 100 %: the finest detail of its luma (its difference from a
    /// 3 × 3 mean) against the next coarser detail (that mean's difference from a 9 × 9 one),
    /// over `CRISPNESS_SIDE` at its middle. Sharpening and noise raise it; brightness and
    /// contrast scale both and drop out.
    fn crispness(image: &Rgb32FImage) -> f64 {
        let side = CRISPNESS_SIDE.min(image.width()).min(image.height());
        let (left, top) = ((image.width() - side) / 2, (image.height() - side) / 2);
        let n = side as usize;
        let lumas: Vec<f64> = (0..n * n)
            .map(|index| {
                let pixel = image.get_pixel(left + (index % n) as u32, top + (index / n) as u32);
                luma(pixel.0.map(f64::from))
            })
            .collect();
        let (fine, coarse) = (box_mean(&lumas, n, 1), box_mean(&lumas, n, 4));
        let (mut finest, mut next) = (0.0, 0.0);
        for y in 4..n.saturating_sub(4) {
            for x in 4..n.saturating_sub(4) {
                let index = y * n + x;
                finest += (lumas[index] - fine[index]).abs();
                next += (fine[index] - coarse[index]).abs();
            }
        }
        finest / next.max(f64::EPSILON)
    }

    /// Blurring lowers crispness; brightness and contrast leave it as it is.
    #[test]
    fn crispness_follows_detail_not_tone() {
        let side = 96;
        let texture = |x: u32, y: u32| ((x * 7919 + y * 104_729) % 251) as f32 / 251.0;
        let picture = |value: &dyn Fn(u32, u32) -> f32| {
            Rgb32FImage::from_fn(side, side, |x, y| image::Rgb([value(x, y); 3]))
        };
        let sharp = picture(&texture);
        let blurred = picture(&|x, y| {
            let (x0, y0) = (x.saturating_sub(1), y.saturating_sub(1));
            let (x1, y1) = ((x + 1).min(side - 1), (y + 1).min(side - 1));
            let values: Vec<f32> = (y0..=y1)
                .flat_map(|y| (x0..=x1).map(move |x| texture(x, y)))
                .collect();
            values.iter().sum::<f32>() / values.len() as f32
        });
        let toned = picture(&|x, y| 0.2 + 0.5 * texture(x, y));
        assert!(crispness(&blurred) < 0.8 * crispness(&sharp));
        assert!((crispness(&toned) / crispness(&sharp) - 1.0).abs() < 1e-4);
    }

    /// One import of a corpus photo measured against Lightroom's export.
    struct Measured {
        imported: crate::lightroom_xmp::ImportedEdit,
        result: Accuracy,
        /// Render / Lightroom crispness, when both are about one size.
        crisp: Option<f64>,
        /// The render reduced to `ACCURACY_LONG_EDGE`.
        render: Rgb32FImage,
        notes: Vec<String>,
    }

    /// The corpus photo `file` with `xmp` imported over a new edit, rendered as export renders
    /// it and compared with Lightroom's export, both reduced to `ACCURACY_LONG_EDGE`.
    /// Lightroom's crop is applied to the render while the import leaves it out.
    fn measure_import(
        renderer: &ReferenceRenderer,
        stem: &str,
        file: &Path,
        xmp: &str,
    ) -> Result<Measured, String> {
        let path = file.to_string_lossy().into_owned();
        let imported = crate::lightroom_xmp::imported_edit(
            xmp,
            &crate::reference_edits::base_for(&path),
            is_raw_file(&path),
        )
        .map_err(|error| format!("{stem}: cannot import the XMP: {error}"))?;
        let render = renderer.load(&path).and_then(|decoded| {
            renderer.render(
                &path,
                &decoded,
                &imported.adjustments,
                RenderOutputPrecision::SixteenBit,
            )
        });
        renderer.forget_sources();
        let mut render = render
            .map_err(|error| format!("{stem}: render failed: {error}"))?
            .to_rgb32f();
        let mut notes = Vec::new();
        if imported.adjustments["crop"].is_null()
            && let Some([left, top, right, bottom]) = lightroom_crop(&imported.settings)
        {
            let (width, height) = (f64::from(render.width()), f64::from(render.height()));
            let x = (left * width).round() as u32;
            let y = (top * height).round() as u32;
            let w = ((right - left) * width).round() as u32;
            let h = ((bottom - top) * height).round() as u32;
            render = image::imageops::crop_imm(&render, x, y, w, h).to_image();
            let angle = imported.settings.get("CropAngle").map(String::as_str);
            if angle.and_then(|a| a.parse::<f64>().ok()).unwrap_or(0.0) != 0.0 {
                notes.push(format!("{stem}: Lightroom's crop angle is not applied"));
            }
        }

        let export = file.with_extension("tif");
        let lightroom = open_without_limits(&export)
            .map_err(|error| format!("{}: {error}", export.display()))?
            .to_rgb32f();
        let aspect = |image: &Rgb32FImage| f64::from(image.width()) / f64::from(image.height());
        if (aspect(&render) / aspect(&lightroom) - 1.0).abs() > ACCURACY_MAX_ASPECT_DIFFERENCE {
            return Err(format!(
                "{stem}: render {:?} and export {:?} differ in shape",
                render.dimensions(),
                lightroom.dimensions()
            ));
        }
        if render.dimensions() != lightroom.dimensions() {
            notes.push(format!(
                "{stem}: render {:?}, export {:?} (both reduced to one size)",
                render.dimensions(),
                lightroom.dimensions()
            ));
        }
        // Crispness compares the full-size pictures, so only when both are about one size.
        let width_ratio = f64::from(render.width()) / f64::from(lightroom.width());
        let crisp = ((width_ratio - 1.0).abs() <= ACCURACY_MAX_ASPECT_DIFFERENCE)
            .then(|| crispness(&render) / crispness(&lightroom));
        let scale =
            f64::from(ACCURACY_LONG_EDGE) / f64::from(lightroom.width().max(lightroom.height()));
        let width = (f64::from(lightroom.width()) * scale).round() as u32;
        let height = (f64::from(lightroom.height()) * scale).round() as u32;
        let reduce = |image: &Rgb32FImage| {
            image::imageops::resize(image, width, height, FilterType::Triangle)
        };
        let (lightroom, render) = (reduce(&lightroom), reduce(&render));
        Ok(Measured {
            result: accuracy(&lightroom, &render),
            imported,
            crisp,
            render,
            notes,
        })
    }

    /// `xmp`'s look (`crs:Look`) with `remove` applied to its text alone; `None` without a look.
    fn with_look_changed(xmp: &str, remove: impl Fn(&str) -> String) -> Option<String> {
        const END: &str = "</crs:Look>";
        let start = xmp.find("<crs:Look>")?;
        let end = start + xmp[start..].find(END)? + END.len();
        Some(format!(
            "{}{}{}",
            &xmp[..start],
            remove(&xmp[start..end]),
            &xmp[end..]
        ))
    }

    /// `look` without its tone curves (`crs:ToneCurvePV2012…` elements).
    fn without_look_curves(look: &str) -> String {
        let mut look = look.to_string();
        while let Some(start) = look.find("<crs:ToneCurvePV2012") {
            let Some(close) = look[start..].find("</crs:ToneCurvePV2012") else {
                break;
            };
            let end = start + close + look[start + close..].find('>').unwrap_or(0) + 1;
            look.replace_range(start..end, "");
        }
        look
    }

    /// `look` without the sliders it adds to the user's (`LOOK_SLIDERS` attributes).
    fn without_look_sliders(look: &str) -> String {
        let mut look = look.to_string();
        for slider in crate::lightroom_xmp::LOOK_SLIDERS {
            let attribute = format!("crs:{slider}=\"");
            if let Some(start) = look.find(&attribute) {
                let value_end = start
                    + attribute.len()
                    + look[start + attribute.len()..].find('"').unwrap_or(0)
                    + 1;
                look.replace_range(start..value_end, "");
            }
        }
        look
    }

    #[test]
    fn look_parts_are_removed_from_the_look_alone() {
        let xmp = r#"<a crs:Contrast2012="+5"><crs:ToneCurvePV2012><rdf:li>0, 0</rdf:li></crs:ToneCurvePV2012><crs:Look><b crs:Contrast2012="+57" crs:Clarity2012="+8" crs:Name="x"><crs:ToneCurvePV2012><rdf:li>29, 25</rdf:li></crs:ToneCurvePV2012><crs:ToneCurvePV2012Red><rdf:li>0, 0</rdf:li></crs:ToneCurvePV2012Red></b></crs:Look></a>"#;
        let curveless = with_look_changed(xmp, without_look_curves).unwrap();
        assert!(curveless.contains("<rdf:li>0, 0</rdf:li></crs:ToneCurvePV2012><crs:Look>"));
        assert!(curveless.contains(r#"crs:Name="x"></b></crs:Look>"#));
        let sliderless = with_look_changed(xmp, without_look_sliders).unwrap();
        assert!(sliderless.starts_with(r#"<a crs:Contrast2012="+5">"#));
        assert!(!sliderless.contains("+57") && !sliderless.contains("+8"));
        assert!(sliderless.contains("29, 25"));
        assert!(with_look_changed("<a/>", without_look_curves).is_none());
    }

    /// Plan item 161: how close Import Lightroom Edits comes to Lightroom Classic. Each photo
    /// of the corpus is measured with `measure_import`. Prints a table per photo and the means
    /// with and without the masked photos (item 162's baseline), saves each reduced render to
    /// `images/lrc-corpus/tir/` to look at beside the export, and for each photo with a look
    /// compares it without the look's curve and without the look's sliders (phase 3,
    /// decision 2: a look's part is kept only where it brings the import closer).
    /// Run on the Mac: `cargo test lightroom_import_accuracy -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the Lightroom Classic corpus in images/lrc-corpus/ and a GPU (HANDOFF.md)"]
    fn lightroom_import_accuracy() {
        let renderer = ReferenceRenderer::new().expect("the accuracy test needs a GPU");
        let saved = lightroom_corpus_dir().join("tir");
        std::fs::create_dir_all(&saved).unwrap();
        let photos = lightroom_corpus();
        assert!(!photos.is_empty(), "no photos in the corpus");
        let (mut rows, mut failures, mut notes) = (Vec::new(), Vec::new(), Vec::new());
        let mut look_rows = Vec::new();
        let mut results: Vec<(bool, Accuracy)> = Vec::new();
        let summary = |result: &Accuracy| {
            format!(
                "{:.1} / {:+.1} / {:+.1}",
                result.delta_e, result.luma, result.quantiles[0]
            )
        };

        for (stem, file) in &photos {
            let xmp = std::fs::read_to_string(file.with_extension("xmp")).unwrap();
            let measured = match measure_import(&renderer, stem, file, &xmp) {
                Ok(measured) => measured,
                Err(error) => {
                    failures.push(error);
                    continue;
                }
            };
            let Measured {
                imported,
                result,
                crisp,
                render,
                notes: photo_notes,
            } = measured;
            notes.extend(photo_notes);
            DynamicImage::ImageRgb32F(render)
                .to_rgb8()
                .save(saved.join(format!("{stem}.jpg")))
                .unwrap();
            let [q5, q50, q95] = result.quantiles;
            rows.push(format!(
                "| {stem} | {} | {} | {:.1} | {:+.1} | {q5:+.1} | {q50:+.1} | {q95:+.1} | {} | {} | {} |",
                imported.profile.as_deref().unwrap_or("–"),
                if imported.masked { "yes" } else { "" },
                result.delta_e,
                result.luma,
                imported.settings.get("Sharpness").map_or("–", String::as_str),
                crisp.map_or("–".to_string(), |crisp| format!("{crisp:.2}")),
                imported.warnings.len(),
            ));

            let variant = |remove: fn(&str) -> String| {
                let changed = with_look_changed(&xmp, remove)?;
                Some(match measure_import(&renderer, stem, file, &changed) {
                    Ok(measured) => summary(&measured.result),
                    Err(error) => error,
                })
            };
            if let (Some(curveless), Some(sliderless)) =
                (variant(without_look_curves), variant(without_look_sliders))
            {
                look_rows.push(format!(
                    "| {stem} | {} | {} | {} | {curveless} | {sliderless} |",
                    imported.profile.as_deref().unwrap_or("–"),
                    if imported.masked { "yes" } else { "" },
                    summary(&result),
                ));
            }
            results.push((imported.masked, result));
        }

        eprintln!(
            "\nImport Lightroom Edits against Lightroom Classic (render minus Lightroom; luma in 8-bit levels)"
        );
        eprintln!(
            "| Photo | Profile | Masks | Mean ΔE2000 | Mean luma | 5 % | 50 % | 95 % | LrC Sharpening | Crispness (render / LrC) | Warnings |"
        );
        eprintln!("|---|---|---|---|---|---|---|---|---|---|---|");
        eprintln!("{}", rows.join("\n"));
        eprintln!("\nEach look's parts (ΔE2000 / mean luma / 5 % luma)");
        eprintln!(
            "| Photo | Profile | Masks | As imported | Without the look's curve | Without the look's sliders |"
        );
        eprintln!("|---|---|---|---|---|---|");
        eprintln!("{}", look_rows.join("\n"));
        let mean = |include_masked: bool| {
            let chosen: Vec<&Accuracy> = results
                .iter()
                .filter(|(masked, _)| include_masked || !masked)
                .map(|(_, result)| result)
                .collect();
            let n = chosen.len().max(1) as f64;
            let sum =
                |value: fn(&Accuracy) -> f64| chosen.iter().map(|r| value(r)).sum::<f64>() / n;
            let absolute = |value: fn(&Accuracy) -> f64| {
                chosen.iter().map(|r| value(r).abs()).sum::<f64>() / n
            };
            format!(
                "{} photos: mean ΔE2000 {:.2}, mean |luma| {:.1}, |5 %| {:.1}, |50 %| {:.1}, |95 %| {:.1}",
                chosen.len(),
                sum(|r| r.delta_e),
                absolute(|r| r.luma),
                absolute(|r| r.quantiles[0]),
                absolute(|r| r.quantiles[1]),
                absolute(|r| r.quantiles[2]),
            )
        };
        eprintln!("\nWithout masks (item 161's score): {}", mean(false));
        eprintln!(
            "All (masked photos are item 162's baseline): {}",
            mean(true)
        );
        if !notes.is_empty() {
            eprintln!("\n{}", notes.join("\n"));
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    #[test]
    fn delta_e_2000_matches_the_published_test_pairs() {
        // Sharma, Wu and Dalal's test data, pairs 1, 7 and 17.
        for (first, second, expected) in [
            ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
            ([50.0, 0.0, 0.0], [50.0, -1.0, 2.0], 2.3669),
            ([50.0, 2.5, 0.0], [73.0, 25.0, -18.0], 27.1492),
        ] {
            let found = delta_e_2000(first, second);
            assert!((found - expected).abs() < 1e-4, "{found} ≠ {expected}");
        }
        let white = srgb_to_lab([1.0, 1.0, 1.0]);
        assert!((white[0] - 100.0).abs() < 1e-3 && white[1].abs() < 1e-2 && white[2].abs() < 1e-2);
    }

    /// What a Lightroom develop setting does to tone, in a form two XMPs can be compared by:
    /// the region curve, Contrast, the luma point curve (left out while straight) and the
    /// applied look with its Amount.
    fn tone_fingerprint(xmp: &str) -> String {
        let edit = crate::lightroom_xmp::imported_edit(xmp, &json!({}), false)
            .unwrap_or_else(|error| panic!("{error}"));
        let number = |text: &str| text.trim().trim_start_matches('+').parse::<f64>().ok();
        let setting = |key: &str, default: f64| {
            edit.settings
                .get(key)
                .and_then(|value| number(value))
                .unwrap_or(default)
        };
        let mut parts: Vec<String> = [
            ("ParametricShadows", 0.0),
            ("ParametricDarks", 0.0),
            ("ParametricLights", 0.0),
            ("ParametricHighlights", 0.0),
            ("ParametricShadowSplit", 25.0),
            ("ParametricMidtoneSplit", 50.0),
            ("ParametricHighlightSplit", 75.0),
            ("Contrast2012", 0.0),
        ]
        .iter()
        .map(|(key, default)| format!("{key}={}", setting(key, *default)))
        .collect();
        let points: Vec<(f64, f64)> = edit
            .point_curve
            .iter()
            .filter_map(|point| {
                let (x, y) = point.split_once(',')?;
                Some((number(x)?, number(y)?))
            })
            .collect();
        if points.iter().any(|(x, y)| x != y) {
            parts.push(format!("curve={points:?}"));
        }
        // `profile` falls back to the camera profile ("Embedded" for a TIFF), which is no look.
        if let Some(look) = edit
            .profile
            .as_ref()
            .filter(|profile| edit.settings.get("CameraProfile") != Some(profile))
        {
            let amount = edit.profile_amount.as_deref().and_then(number);
            parts.push(format!("look={look}@{}", amount.unwrap_or(1.0)));
        }
        parts.join(" ")
    }

    /// Plan item 161 phase 3: Lightroom Classic's tone curves measured on a neutral grey ramp
    /// (`images/lrc-ramp/ramp.tif`, 1024 columns from black to white). Each preset of
    /// `images/lrc-ramp/presets/` is applied in Lightroom and exported as a 16-bit sRGB TIFF
    /// into `images/lrc-ramp/exports/`; exports are matched to presets by the settings they
    /// carry, so file names do not matter. Prints each curve at every 16th level and writes
    /// every column to `images/lrc-ramp/curves.csv` (a row per preset, in 8-bit levels, after
    /// a row of the inputs); no GPU.
    /// Run: `cargo test lightroom_ramp_curves -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the Lightroom Classic ramp exports in images/lrc-ramp/"]
    fn lightroom_ramp_curves() {
        let folder = photos_dir().join("lrc-ramp");
        let files = |subfolder: &str, extension: &str| -> Vec<PathBuf> {
            let folder = folder.join(subfolder);
            let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
                .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
                .map(|entry| entry.unwrap().path())
                .filter(|file| {
                    file.extension()
                        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
                })
                .collect();
            files.sort();
            files
        };
        let presets: Vec<(String, String)> = files("presets", "xmp")
            .iter()
            .map(|file| {
                let xmp = std::fs::read_to_string(file)
                    .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
                (stem_of(&file.to_string_lossy()), tone_fingerprint(&xmp))
            })
            .collect();
        for (index, (name, fingerprint)) in presets.iter().enumerate() {
            if let Some((other, _)) = presets[..index]
                .iter()
                .find(|(_, found)| found == fingerprint)
            {
                panic!("{name} and {other} cannot be told apart ({fingerprint})");
            }
        }
        let mut curves: HashMap<String, Vec<f64>> = HashMap::new();
        for file in files("exports", "tif") {
            let fingerprint = embedded_xmp(&file)
                .map(|xmp| tone_fingerprint(&xmp))
                .unwrap_or_default();
            let Some((name, _)) = presets.iter().find(|(_, found)| *found == fingerprint) else {
                eprintln!(
                    "{}: no preset has its settings ({fingerprint})",
                    file.display()
                );
                continue;
            };
            let picture = open_without_limits(&file)
                .unwrap_or_else(|error| panic!("{}: {error}", file.display()))
                .to_rgb32f();
            let (width, height) = picture.dimensions();
            let columns = (0..width)
                .map(|x| {
                    let sum: f64 = (0..height)
                        .flat_map(|y| picture.get_pixel(x, y).0)
                        .map(f64::from)
                        .sum();
                    sum / f64::from(height * 3) * 255.0
                })
                .collect();
            if curves.insert(name.clone(), columns).is_some() {
                eprintln!("{}: a second export of {name}", file.display());
            }
        }
        let levels: Vec<u32> = (0..=256).step_by(16).map(|level| level.min(255)).collect();
        let at = |columns: &[f64], level: u32| {
            let last = columns.len() - 1;
            columns[(f64::from(level) / 255.0 * last as f64).round() as usize]
        };
        eprintln!(
            "\nLightroom Classic's output (8-bit levels) at each input level\n| Preset | {} |\n|---|{}",
            levels
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(" | "),
            "---|".repeat(levels.len())
        );
        let mut csv = Vec::new();
        for (name, _) in &presets {
            let Some(columns) = curves.get(name) else {
                eprintln!("| {name} | no export |");
                continue;
            };
            let outputs: Vec<String> = levels
                .iter()
                .map(|level| format!("{:.1}", at(columns, *level)))
                .collect();
            eprintln!("| {name} | {} |", outputs.join(" | "));
            if csv.is_empty() {
                let last = (columns.len() - 1) as f64;
                let inputs = (0..columns.len()).map(|x| format!("{:.3}", x as f64 / last * 255.0));
                csv.push(
                    std::iter::once("input".to_string())
                        .chain(inputs)
                        .collect::<Vec<_>>()
                        .join(","),
                );
            }
            let outputs = columns.iter().map(|value| format!("{value:.3}"));
            csv.push(
                std::iter::once(name.clone())
                    .chain(outputs)
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        let output = folder.join("curves.csv");
        std::fs::write(&output, csv.join("\n") + "\n")
            .unwrap_or_else(|error| panic!("{}: {error}", output.display()));
        eprintln!("\nEvery column: {}", output.display());
    }

    #[test]
    fn lightroom_crops_turn_with_the_photo() {
        let settings = |orientation: &str| {
            HashMap::from(
                [
                    ("HasCrop", "True"),
                    ("CropLeft", "0.1"),
                    ("CropTop", "0.2"),
                    ("CropRight", "0.7"),
                    ("CropBottom", "0.9"),
                    ("Orientation", orientation),
                ]
                .map(|(key, value)| (key.to_string(), value.to_string())),
            )
        };
        let close = |found: [f64; 4], expected: [f64; 4]| {
            found
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-9)
        };
        assert!(close(
            lightroom_crop(&settings("1")).unwrap(),
            [0.1, 0.2, 0.7, 0.9]
        ));
        assert!(close(
            lightroom_crop(&settings("3")).unwrap(),
            [0.3, 0.1, 0.9, 0.8]
        ));
        assert!(close(
            lightroom_crop(&settings("6")).unwrap(),
            [0.1, 0.1, 0.8, 0.7]
        ));
        assert!(close(
            lightroom_crop(&settings("8")).unwrap(),
            [0.2, 0.3, 0.9, 0.9]
        ));
        let mut uncropped = settings("1");
        uncropped.insert("HasCrop".into(), "False".into());
        assert_eq!(lightroom_crop(&uncropped), None);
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
