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
        COLOUR_CHART, EDIT_SET_VERSION, Feature, GRAY_MIXER, GREY_RAMP, LightroomStep, Photo,
        REFERENCE_EDITS, Size, TONE_SWEEP_PHOTOS, TONE_SWEEP_SLIDERS, TONE_SWEEP_VALUES,
        black_and_white_mix_steps, black_and_white_mix_sweep, black_and_white_steps,
        black_and_white_sweep, colour_grading_steps, colour_grading_sweep, colour_sweep,
        colour_sweep_sliders, pad_limit_sweep, tone_sweep,
    };
    use image::codecs::jpeg::JpegEncoder;
    use image::imageops::FilterType;
    use image::{GenericImageView, GrayImage, Rgb32FImage, RgbImage};
    use serde_json::json;
    use std::collections::HashMap;
    use std::ops::Range;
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

    /// How a sweep's renders are saved.
    #[derive(Clone, Copy)]
    enum SweepFile {
        /// An sRGB JPEG reduced to `SWEEP_LONG_EDGE`, the size of the photos' Lightroom
        /// Classic exports.
        ReducedJpeg,
        /// A full-size 16-bit sRGB PNG, for the colour chart, whose patches are measured.
        FullPng,
    }

    impl SweepFile {
        fn extension(self) -> &'static str {
            match self {
                Self::ReducedJpeg => "jpg",
                Self::FullPng => "png",
            }
        }
    }

    /// Renders `sweep` of each of `photos` and saves every render as `format` to
    /// `images/<folder>/<stem>_<label>.<extension>` (replacing the previous run); `inspect`
    /// also gets each reduced JPEG, in the sweep's order.
    fn save_sweeps(
        folder: &str,
        photos: &[&str],
        format: SweepFile,
        sweep: fn(&str) -> Vec<(String, serde_json::Value)>,
        mut inspect: impl FnMut(&str, &str, &RgbImage),
    ) {
        let renderer = ReferenceRenderer::new().expect("the sweeps need a GPU");
        let sweeps = photos_dir().join(folder);
        std::fs::create_dir_all(&sweeps).unwrap();
        let mut failures = Vec::new();
        let precision = match format {
            SweepFile::ReducedJpeg => RenderOutputPrecision::EightBit,
            SweepFile::FullPng => RenderOutputPrecision::SixteenBit,
        };

        for name in photos {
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
                let render = match renderer.render(&path, &decoded, &adjustments, precision) {
                    Ok(render) => render,
                    Err(error) => {
                        failures.push(format!("{stem} {label}: render failed: {error}"));
                        continue;
                    }
                };
                let file = sweeps.join(format!("{stem}_{label}.{}", format.extension()));
                match format {
                    SweepFile::ReducedJpeg => {
                        let small = render
                            .resize(SWEEP_LONG_EDGE, SWEEP_LONG_EDGE, FilterType::Lanczos3)
                            .to_rgb8();
                        let writer = std::io::BufWriter::new(std::fs::File::create(&file).unwrap());
                        JpegEncoder::new_with_quality(writer, SWEEP_JPEG_QUALITY)
                            .encode_image(&small)
                            .unwrap();
                        inspect(&stem, &label, &small);
                    }
                    SweepFile::FullPng => {
                        render.to_rgb16().save(&file).unwrap();
                        // The adjustments beside the measured picture, so a fit reads what it
                        // was rendered with, not what the code imports by then.
                        std::fs::write(
                            file.with_extension("json"),
                            serde_json::to_string_pretty(&adjustments).unwrap(),
                        )
                        .unwrap();
                    }
                }
                eprintln!("{}", file.display());
            }
            renderer.forget_sources();
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    /// Item 19b's phase (c): the photos of `TONE_SWEEP_PHOTOS`, plain and with each swept
    /// slider alone (`reference_edits::tone_sweep`), saved to `images/tone-sweeps/` to compare
    /// with Lightroom Classic exports of the same settings (presets in `images/lrc-presets/`).
    /// Run on the Mac: `cargo test tone_slider_sweeps -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the owner's photos in images/ and a GPU (HANDOFF.md)"]
    fn tone_slider_sweeps() {
        save_sweeps(
            "tone-sweeps",
            &TONE_SWEEP_PHOTOS,
            SweepFile::ReducedJpeg,
            tone_sweep,
            |_, _, _| {},
        );
    }

    /// Plan item 161 phase 4: the colour chart (`COLOUR_CHART`), plain and with each colour
    /// slider alone (`reference_edits::colour_sweep`), saved to `images/lrc-colour/tir/` to
    /// compare with Lightroom Classic exports of the same settings (`colour_slider_fit`).
    /// Run on the Mac: `cargo test colour_slider_sweeps -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the colour chart in images/lrc-colour/ and a GPU (HANDOFF.md)"]
    fn colour_slider_sweeps() {
        save_sweeps(
            COLOUR_SWEEP_FOLDER,
            &[COLOUR_CHART],
            SweepFile::FullPng,
            colour_sweep,
            |_, _, _| {},
        );
    }

    /// Plan item 161 phase 6: the grey ramp (`GREY_RAMP`) plain and with each colour grading
    /// step as the import translates it (`reference_edits::colour_grading_sweep`), and the
    /// colour chart plain and in black and white (`black_and_white_sweep`), saved to
    /// `GRADING_SWEEP_FOLDER` to compare with Lightroom Classic (`colour_grading_fit`).
    /// Run on the Mac: `cargo test colour_grading_sweeps -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the grey ramp and colour chart in images/ and a GPU (HANDOFF.md)"]
    fn colour_grading_sweeps() {
        save_sweeps(
            GRADING_SWEEP_FOLDER,
            &[GREY_RAMP],
            SweepFile::FullPng,
            colour_grading_sweep,
            |_, _, _| {},
        );
        save_sweeps(
            GRADING_SWEEP_FOLDER,
            &[COLOUR_CHART],
            SweepFile::FullPng,
            black_and_white_sweep,
            |_, _, _| {},
        );
    }

    /// Plan item 164 phase 0: the colour chart with each B&W Mix step as the import translates
    /// it (`reference_edits::black_and_white_mix_sweep`), saved to `BW_MIX_SWEEP_FOLDER` to
    /// compare with Lightroom Classic (`bw_mix_fit`).
    /// Run on the Mac: `cargo test bw_mix_sweeps -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the colour chart in images/ and a GPU (HANDOFF.md)"]
    fn bw_mix_sweeps() {
        save_sweeps(
            BW_MIX_SWEEP_FOLDER,
            &[COLOUR_CHART],
            SweepFile::FullPng,
            black_and_white_mix_sweep,
            |_, _, _| {},
        );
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
        let report_limit = |stem: &str, label: &str, picture: &RgbImage| {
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
        };
        save_sweeps(
            "pad-limits",
            &TONE_SWEEP_PHOTOS,
            SweepFile::ReducedJpeg,
            pad_limit_sweep,
            report_limit,
        );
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
        let bytes =
            std::fs::read(file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        xmp_packet(&bytes)
    }

    /// The XMP packet in a file's `bytes`, if any.
    fn xmp_packet(bytes: &[u8]) -> Option<String> {
        const END: &str = "</x:xmpmeta>";
        let text = String::from_utf8_lossy(bytes);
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

    /// The sweep label of an export (`file`) by the develop `settings` it carries: `plain`, or
    /// the one of `sliders` (each the label's start and Lightroom's setting) it moves with its
    /// value (`clarity+25`).
    fn sweep_label<'a>(
        file: &Path,
        settings: &HashMap<String, String>,
        sliders: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> String {
        let moved: Vec<String> = sliders
            .filter_map(|(label, lightroom)| {
                let value: i32 = settings
                    .get(lightroom)?
                    .trim_start_matches('+')
                    .parse()
                    .ok()?;
                (value != 0).then(|| format!("{label}{value:+}"))
            })
            .collect();
        match moved.as_slice() {
            [] => "plain".to_string(),
            [one] => one.clone(),
            _ => panic!("{}: moves more than one slider", file.display()),
        }
    }

    /// The Lightroom Classic exports of the tone sweep in `images/tone-sweeps-lrc/` (JPEGs),
    /// by photo stem and sweep label (`plain`, `shadows-25`). The label comes from the develop
    /// settings each export carries, so file names do not matter; the photo is the export's
    /// `RawFileName` when that is one of `TONE_SWEEP_PHOTOS`, else its file name, each read up
    /// to the first `_` (exports of renamed copies, 2026-12-05; RAW copies written by
    /// `lightroom_sweep_inputs`, `fuji-original_clarity+25.RAF`, 2026-12-21).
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
            let photo_of = |name: &str| stem_of(name).split('_').next().map(str::to_string);
            let by_name = photo_of(&file.to_string_lossy());
            let by_raw = settings.get("RawFileName").and_then(|name| photo_of(name));
            let Some(stem) = [by_raw, by_name]
                .into_iter()
                .flatten()
                .find(|stem| stems.contains(stem))
            else {
                continue;
            };
            let sliders = TONE_SWEEP_SLIDERS
                .iter()
                .map(|slider| (slider.key, slider.lightroom));
            let label = sweep_label(&file, &settings, sliders);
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
    /// Classic export, with the `LocalMeasures` changes too for a local-contrast slider (detail
    /// between each pair of `DETAIL_RADII`, colourfulness); needs no GPU.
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
        let mut columns: Vec<String> = TONE_BANDS
            .iter()
            .map(|(name, _)| name.to_string())
            .collect();
        columns.extend(
            DETAIL_RADII
                .windows(2)
                .map(|pair| format!("detail {}–{} px", pair[0], pair[1])),
        );
        columns.push("colourfulness".to_string());

        for name in TONE_SWEEP_PHOTOS {
            let stem = stem_of(name);
            let plains = [
                ("TIR", open("TIR", &stem, "plain")),
                ("LrC", open("LrC", &stem, "plain")),
            ];
            let plain_locals = plains.each_ref().map(|(_, plain)| local_measures(plain));
            eprintln!(
                "\n{stem}: mean luma change in levels, by tone band of the plain picture; for a \
                 local-contrast slider detail and colourfulness change in percent"
            );
            eprintln!("| Slider | App | {} |", columns.join(" | "));
            eprintln!("|---|---|{}", "---|".repeat(columns.len()));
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
                let local = TONE_SWEEP_SLIDERS
                    .iter()
                    .any(|slider| slider.detail && label.starts_with(slider.key));
                for ((app, plain), plain_local) in plains.iter().zip(&plain_locals) {
                    let edited = open(app, &stem, &label);
                    assert_eq!(
                        plain.dimensions(),
                        edited.dimensions(),
                        "{app} {stem} {label}: size differs from its plain picture"
                    );
                    let mut cells: Vec<_> = tone_response(plain, &edited)
                        .iter()
                        .map(|(_, change)| cell(*change))
                        .collect();
                    if local {
                        let response = slider_response(plain, Some(plain_local), &edited);
                        cells.extend(
                            response[DETAIL_MEASURES.start..COLOURFULNESS_MEASURE.end]
                                .iter()
                                .map(|percent| format!("{percent:+.1} %")),
                        );
                    }
                    eprintln!("| {label} | {app} | {} |", cells.join(" | "));
                }
            }
        }
    }

    /// How a swept slider moves each pixel, in each app against its own plain picture: per
    /// eighth of the plain picture's luma, the mean luma change in levels, its spread (the
    /// standard deviation: 0 for a pure tone curve, larger the more the change depends on the
    /// surroundings) and the colourfulness ratio (channel spread after / before). For a
    /// method review (Plan item 161, Dehaze option C); the slider is `SWEEP_SLIDER`
    /// (default `dehaze`), needs no GPU.
    /// Run: `cargo test sweep_pixel_maps -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the tone sweeps and the Lightroom Classic exports in images/"]
    fn sweep_pixel_maps() {
        const BINS: usize = 8;
        let slider = std::env::var("SWEEP_SLIDER").unwrap_or_else(|_| "dehaze".to_string());
        let exports = lightroom_sweep_exports();
        let open = |app: &str, stem: &str, label: &str| match app {
            "TIR" => open_rgb8(&tir_sweep_file(stem, label)),
            _ => open_rgb8(&exports[&(stem.to_string(), label.to_string())]),
        };
        let spread = |p: [f64; 3]| {
            p.iter().cloned().fold(f64::MIN, f64::max) - p.iter().cloned().fold(f64::MAX, f64::min)
        };

        for name in TONE_SWEEP_PHOTOS {
            let stem = stem_of(name);
            for value in ["-100", "-50", "+50", "+100"] {
                let label = format!("{slider}{value}");
                if !exports.contains_key(&(stem.clone(), label.clone())) {
                    continue;
                }
                eprintln!("\n{stem} {label}: luma change / spread / colour ratio by plain luma");
                eprintln!("| Plain luma | LrC | TIR |");
                eprintln!("|---|---|---|");
                let maps = ["LrC", "TIR"].map(|app| {
                    let (plain, edited) = (open(app, &stem, "plain"), open(app, &stem, &label));
                    let mut bins = [(0u64, 0f64, 0f64, 0f64, 0f64); BINS];
                    for (before, after) in plain.pixels().zip(edited.pixels()) {
                        let (before, after) = (before.0.map(f64::from), after.0.map(f64::from));
                        let level = luma(before);
                        let bin = ((level / 256.0 * BINS as f64) as usize).min(BINS - 1);
                        let change = luma(after) - level;
                        let entry = &mut bins[bin];
                        entry.0 += 1;
                        entry.1 += change;
                        entry.2 += change * change;
                        entry.3 += spread(before);
                        entry.4 += spread(after);
                    }
                    bins.map(|(count, sum, squares, colour_before, colour_after)| {
                        if count < 100 {
                            return "–".to_string();
                        }
                        let n = count as f64;
                        let mean = sum / n;
                        let deviation = (squares / n - mean * mean).max(0.0).sqrt();
                        let ratio = if colour_before > 0.0 {
                            colour_after / colour_before
                        } else {
                            1.0
                        };
                        format!("{mean:+.0} / {deviation:.0} / ×{ratio:.2}")
                    })
                });
                for (bin, (first, second)) in maps[0].iter().zip(&maps[1]).enumerate() {
                    let (low, high) = (bin * 256 / BINS, (bin + 1) * 256 / BINS - 1);
                    eprintln!("| {low}–{high} | {first} | {second} |");
                }
            }
        }
    }

    /// Dehaze option C, step 1 (Plan item 161, decision 15): a model of a Dehaze that also acts
    /// on clear photos, as Lightroom Classic's does, applied to a finished picture so it can be
    /// fitted on the CPU before the shader changes. Values in 8-bit levels.
    #[derive(Clone, Copy, Debug)]
    enum DehazeModel {
        /// Positive Dehaze: the dark channel prior without guards. A pixel's haze is the box
        /// mean of its dark channel against the airlight (`DehazeInputs::dark`), its
        /// transmission `1 − strength × haze` (at least `DEHAZE_MODEL_T_MIN`), and the haze
        /// model `A + (I − A) / t` removes it: bright, low-contrast areas count as hazy and
        /// change most, dark areas least.
        DarkChannel { strength: f64 },
        /// Negative Dehaze: each pixel's luma moves by `flatten` (0–1) towards the local luma
        /// (`DehazeInputs::local_luma`), which removes detail but keeps tone, then the result
        /// blends by `amount` towards a flat mist of luma `level` (0–1), tinted by `tint` (0–1)
        /// towards the picture's mean colour.
        Mist {
            level: f64,
            tint: f64,
            flatten: f64,
            amount: f64,
        },
    }

    /// The least transmission `DehazeModel::DarkChannel` uses.
    const DEHAZE_MODEL_T_MIN: f64 = 0.1;

    /// What `apply_dehaze_model` reads of the plain picture, per pixel where a slice.
    struct DehazeInputs<'a> {
        /// The box mean of luma (for `Mist`).
        local_luma: &'a [f64],
        /// The box mean of the dark channel against `airlight`, 0–1 (for `DarkChannel`).
        dark: &'a [f64],
        airlight: [f64; 3],
        /// `DarkChannel` changes only channels below the airlight, as `clear_haze_v2` does.
        below_air_only: bool,
        mean_colour: [f64; 3],
    }

    /// The airlight of `image`: the mean colour of its pixels whose dark channel (smallest
    /// channel) is in the top 0.1 %, as the dark channel prior estimates it.
    fn dehaze_airlight(image: &RgbImage) -> [f64; 3] {
        let mut pixels: Vec<[f64; 3]> = image.pixels().map(|p| p.0.map(f64::from)).collect();
        let darkest = |p: &[f64; 3]| p[0].min(p[1]).min(p[2]);
        pixels.sort_by(|a, b| darkest(b).total_cmp(&darkest(a)));
        let top = &pixels[..(pixels.len() / 1000).max(1)];
        let n = top.len() as f64;
        std::array::from_fn(|c| (top.iter().map(|p| p[c]).sum::<f64>() / n).max(1.0))
    }

    /// Each pixel's dark channel against `airlight` (its smallest channel ratio, 0–1).
    fn dehaze_dark_channel(image: &RgbImage, airlight: [f64; 3]) -> Vec<f64> {
        image
            .pixels()
            .map(|p| {
                (0..3)
                    .map(|c| f64::from(p.0[c]) / airlight[c])
                    .fold(f64::MAX, f64::min)
                    .min(1.0)
            })
            .collect()
    }

    /// The shader's `HZ_GUIDE_GAMMA`, with which `clear_haze_v2` encodes its veil.
    const DEHAZE_SHADER_GAMMA: f64 = 0.4545;
    /// The share of pixels, those with the brightest darkest channel, whose mean colour is
    /// the shader's airlight (`HZ_TOP_SHARE` in `guided.wgsl`).
    const DEHAZE_SHADER_TOP_SHARE: f64 = 0.003;

    /// Dehaze version 2's airlight as the shader measures it on the picture before Dehaze
    /// (`hz_airlight`): the luma of the mean linear colour of the pixels whose darkest
    /// channel is in the top `DEHAZE_SHADER_TOP_SHARE`, and each pixel's dark channel (its
    /// darkest linear channel) against it, 0–1.
    fn dehaze_shader_airlight(image: &RgbImage) -> (f64, Vec<f64>) {
        let linear: Vec<[f64; 3]> = image
            .pixels()
            .map(|p| {
                p.0.map(|c| f64::from(crate::zone_tint::srgb_to_linear(f32::from(c) / 255.0)))
            })
            .collect();
        let darkest = |p: &[f64; 3]| p[0].min(p[1]).min(p[2]);
        let mut sorted = linear.clone();
        sorted.sort_by(|a, b| darkest(b).total_cmp(&darkest(a)));
        let top = &sorted[..((sorted.len() as f64 * DEHAZE_SHADER_TOP_SHARE) as usize).max(1)];
        let mean: [f64; 3] =
            std::array::from_fn(|c| top.iter().map(|p| p[c]).sum::<f64>() / top.len() as f64);
        let air = luma(mean).max(1.0e-6);
        let dark = linear.iter().map(|p| (darkest(p) / air).min(1.0)).collect();
        (air, dark)
    }

    /// Dehaze version 2's veil as the shader makes it (`hz_*` in `guided.wgsl`), from `dark`
    /// (`dehaze_shader_airlight`, linear) of a `width` × `height` picture: the dark channel's
    /// opening (`HZ_PATCH_RADIUS`), blurred twice (`HZ_GF_RADIUS`; box means for the
    /// shader's Gaussian blurs), encoded as `clear_haze_v2` reads it.
    fn dehaze_shader_veil(dark: &[f64], width: usize, height: usize) -> Vec<f64> {
        use crate::guided_filter::{GF_SHORT_EDGE, HZ_GF_RADIUS, HZ_PATCH_RADIUS};
        let scaled = |radius: f32| {
            (f64::from(radius) * width.min(height) as f64 / f64::from(GF_SHORT_EDGE)).round()
                as usize
        };
        let (patch, wide) = (scaled(HZ_PATCH_RADIUS), scaled(HZ_GF_RADIUS));
        // A square minimum (or maximum) filter of `patch`, one direction at a time.
        let morph = |values: &[f64], pick: fn(f64, f64) -> f64| {
            let pass = |values: &[f64], horizontal: bool| -> Vec<f64> {
                let (along, across) = if horizontal {
                    (width, height)
                } else {
                    (height, width)
                };
                let at = |a: usize, c: usize| {
                    if horizontal {
                        c * width + a
                    } else {
                        a * width + c
                    }
                };
                let mut out = vec![0.0; values.len()];
                for c in 0..across {
                    for a in 0..along {
                        let window = a.saturating_sub(patch)..=(a + patch).min(along - 1);
                        out[at(a, c)] = window.map(|w| values[at(w, c)]).reduce(pick).unwrap();
                    }
                }
                out
            };
            pass(&pass(values, true), false)
        };
        let opened = morph(&morph(dark, f64::min), f64::max);
        let blurred = box_mean(&opened, width, height, wide);
        box_mean(&blurred, width, height, wide)
            .iter()
            .map(|d| d.powf(DEHAZE_SHADER_GAMMA))
            .collect()
    }

    /// `plain` with `model` applied.
    fn apply_dehaze_model(plain: &RgbImage, inputs: &DehazeInputs, model: DehazeModel) -> RgbImage {
        let mean_luma = luma(inputs.mean_colour).max(1.0);
        let tinted = |tint: f64| {
            inputs
                .mean_colour
                .map(|c| 1.0 - tint + tint * c / mean_luma)
        };
        let mut out = plain.clone();
        for (index, pixel) in out.pixels_mut().enumerate() {
            let before = pixel.0.map(f64::from);
            let after: [f64; 3] = match model {
                DehazeModel::DarkChannel { strength } => {
                    let t = (1.0 - strength * inputs.dark[index]).max(DEHAZE_MODEL_T_MIN);
                    std::array::from_fn(|c| {
                        let above_air = before[c] - inputs.airlight[c];
                        let moved = if inputs.below_air_only {
                            above_air.min(0.0)
                        } else {
                            above_air
                        };
                        before[c] + (1.0 / t - 1.0) * moved
                    })
                }
                DehazeModel::Mist {
                    level,
                    tint,
                    flatten,
                    amount,
                } => {
                    let shift = flatten * (inputs.local_luma[index] - luma(before));
                    let mist = tinted(tint).map(|c| c * 255.0 * level);
                    std::array::from_fn(|c| {
                        let flat = before[c] + shift;
                        flat + amount * (mist[c] - flat)
                    })
                }
            };
            pixel.0 = after.map(|channel| channel.round().clamp(0.0, 255.0) as u8);
        }
        out
    }

    #[test]
    fn the_dehaze_model_keeps_the_picture_at_rest_and_reaches_its_ends() {
        let plain = RgbImage::from_fn(8, 8, |x, y| {
            image::Rgb([(x * 30) as u8, (y * 30) as u8, 90])
        });
        let local = vec![100.0; 64];
        // The only top-0.1 % pixel: the first whose smallest channel is the largest (90).
        let airlight = dehaze_airlight(&plain);
        assert_eq!(airlight, [90.0; 3]);
        let dark = dehaze_dark_channel(&plain, airlight);
        let mut inputs = DehazeInputs {
            local_luma: &local,
            dark: &dark,
            airlight,
            below_air_only: false,
            mean_colour: [105.0, 105.0, 90.0],
        };
        let applied = |model| apply_dehaze_model(&plain, &inputs, model);
        assert_eq!(applied(DehazeModel::DarkChannel { strength: 0.0 }), plain);
        let mist = |flatten, amount| DehazeModel::Mist {
            level: 1.0,
            tint: 0.0,
            flatten,
            amount,
        };
        assert_eq!(applied(mist(0.0, 0.0)), plain);
        assert!(applied(mist(0.5, 1.0)).pixels().all(|p| p.0 == [255; 3]));
        // Flattening fully moves a pixel's luma to the local luma and keeps its colour
        // differences: [90, 90, 90] becomes [100, 100, 100].
        assert_eq!(applied(mist(1.0, 0.0)).get_pixel(3, 3).0, [100; 3]);
        // Removing haze darkens a hazy pixel below the airlight ([60, 60, 90]: haze 2/3,
        // transmission 0.4, so 90 + (60 − 90) / 0.4 = 15) and leaves one without haze alone.
        let cleared = applied(DehazeModel::DarkChannel { strength: 0.9 });
        assert_eq!(cleared.get_pixel(2, 2).0, [15, 15, 90]);
        assert_eq!(cleared.get_pixel(0, 0).0, plain.get_pixel(0, 0).0);
        // A channel above the airlight brightens ([120, 60, 90]: 90 + 30 / 0.4 = 165), unless
        // only channels below it change, as in the shader.
        assert_eq!(cleared.get_pixel(4, 2).0, [165, 15, 90]);
        inputs.below_air_only = true;
        let shader_cleared =
            apply_dehaze_model(&plain, &inputs, DehazeModel::DarkChannel { strength: 0.9 });
        assert_eq!(shader_cleared.get_pixel(4, 2).0, [120, 15, 90]);
    }

    /// Dehaze option C, step 1: fits `DehazeModel` to Lightroom Classic's Dehaze exports of
    /// the tone sweep photos, applied to ThisIsRAW's plain renders, both at half size for speed,
    /// each against its own app's plain picture, by tone, detail and colourfulness together
    /// (`slider_weights`). For each dark channel radius (positive) and each mist radius,
    /// level, follow and tint (negative) it finds the best strength or amount per Lightroom
    /// value, and prints the best settings with their misses beside ThisIsRAW's own Dehaze at
    /// Lightroom's value, measured the same way. Needs no GPU.
    /// Run: `cargo test --lib dehaze_model_fit -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the tone sweeps and the Lightroom Classic exports in images/"]
    fn dehaze_model_fit() {
        use rayon::prelude::*;

        /// Box mean radii of the fields; `None`: the shader, its veil (`dehaze_shader_veil`)
        /// and airlight (`dehaze_shader_airlight`), positive Dehaze only.
        const RADII: [Option<usize>; 5] = [None, Some(2), Some(8), Some(32), Some(128)];
        const LEVELS: [f64; 2] = [0.9, 1.0];

        /// A `RADII` index, the total miss, and the best model per Lightroom value with its
        /// miss.
        type Fit = (usize, f64, Vec<(DehazeModel, f64)>);
        /// The settings `fit` searched (`radius` and the model's fixed parts) and the
        /// strengths it fitted per value.
        fn described(radius: usize, model: DehazeModel) -> (String, String) {
            match model {
                DehazeModel::DarkChannel { strength } => (
                    match RADII[radius] {
                        Some(radius) => format!("dark channel radius {radius} px"),
                        None => "the shader".to_string(),
                    },
                    format!("{strength:.3}"),
                ),
                DehazeModel::Mist {
                    level,
                    tint,
                    flatten,
                    amount,
                } => (
                    format!(
                        "radius {} px, level {level}, tint {tint}",
                        RADII[radius].unwrap_or_default()
                    ),
                    format!("{flatten:.1} + {amount:.3}"),
                ),
            }
        }

        struct Photo {
            stem: String,
            plain: RgbImage,
            local: LocalMeasures,
            weights: Vec<f64>,
            lightroom: Vec<(i32, Response)>,
            luma: Vec<f64>,
            mean_colour: [f64; 3],
            airlight: [f64; 3],
            /// Each pixel's dark channel against `airlight`, before the box mean.
            dark: Vec<f64>,
            /// The airlight and the dark channel as the shader measures them
            /// (`dehaze_shader_airlight`).
            shader_air: f64,
            shader_dark: Vec<f64>,
            /// ThisIsRAW's own Dehaze at each Lightroom value, at half size.
            own: Vec<(i32, Response)>,
        }

        let exports = lightroom_sweep_exports();
        let half = |image: RgbImage| {
            let (width, height) = (image.width() / 2, image.height() / 2);
            image::imageops::resize(&image, width, height, FilterType::Triangle)
        };
        let values: Vec<i32> = [-100, -50, -25, 25, 50, 100].to_vec();
        let photos: Vec<Photo> = TONE_SWEEP_PHOTOS
            .iter()
            .filter_map(|name| {
                let stem = stem_of(name);
                let lightroom_plain =
                    half(open_rgb8(exports.get(&(stem.clone(), "plain".into()))?));
                let plain = half(open_rgb8(&tir_sweep_file(&stem, "plain")));
                let lightroom_local = local_measures(&lightroom_plain);
                let local = local_measures(&plain);
                let response_of = |base: &RgbImage, base_local: &LocalMeasures, file: &Path| {
                    slider_response(base, Some(base_local), &half(open_rgb8(file)))
                };
                let lightroom = values
                    .iter()
                    .filter_map(|value| {
                        let file = exports.get(&(stem.clone(), format!("dehaze{value:+}")))?;
                        Some((
                            *value,
                            response_of(&lightroom_plain, &lightroom_local, file),
                        ))
                    })
                    .collect();
                let own = values
                    .iter()
                    .map(|value| {
                        let file = tir_sweep_file(&stem, &format!("dehaze{value:+}"));
                        (*value, response_of(&plain, &local, &file))
                    })
                    .collect();
                let pixels = plain.pixels().len().max(1) as f64;
                let mean_colour = plain.pixels().fold([0.0; 3], |sum, p| {
                    std::array::from_fn(|c| sum[c] + f64::from(p.0[c]) / pixels)
                });
                let airlight = dehaze_airlight(&plain);
                let (shader_air, shader_dark) = dehaze_shader_airlight(&plain);
                Some(Photo {
                    stem,
                    weights: slider_weights(&plain, &lightroom_plain, true),
                    luma: plain.pixels().map(|p| luma(p.0.map(f64::from))).collect(),
                    dark: dehaze_dark_channel(&plain, airlight),
                    shader_air,
                    shader_dark,
                    plain,
                    local,
                    lightroom,
                    mean_colour,
                    airlight,
                    own,
                })
            })
            .collect();
        assert!(!photos.is_empty(), "no Lightroom Classic Dehaze exports");

        // The weighted root mean square over the photos with that export, of `response`'s
        // difference from Lightroom's.
        let miss = |value: i32, response: &dyn Fn(usize, &Photo) -> Response| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for (index, photo) in photos.iter().enumerate() {
                let Some((_, target)) = photo.lightroom.iter().find(|(v, _)| *v == value) else {
                    continue;
                };
                let (s, w) = weighted_squares(
                    &response(index, photo),
                    target,
                    &photo.weights,
                    &ALL_MEASURES,
                );
                sum += s;
                weight += w;
            }
            (sum / weight.max(f64::EPSILON)).sqrt()
        };
        let own_miss = |value: i32| {
            miss(value, &|_, photo: &Photo| {
                photo
                    .own
                    .iter()
                    .find(|(v, _)| *v == value)
                    .unwrap()
                    .1
                    .clone()
            })
        };
        // Per `RADII` entry, per photo: the box means of luma and of the dark channel (or
        // the shader's veil).
        let fields: Vec<Vec<(Vec<f64>, Vec<f64>)>> = RADII
            .par_iter()
            .map(|radius| {
                photos
                    .iter()
                    .map(|p| {
                        let (width, height) = (p.plain.width() as usize, p.plain.height() as usize);
                        match radius {
                            Some(radius) => (
                                box_mean(&p.luma, width, height, *radius),
                                box_mean(&p.dark, width, height, *radius),
                            ),
                            // Positive only: `Mist` never reads its luma.
                            None => (
                                p.luma.clone(),
                                dehaze_shader_veil(&p.shader_dark, width, height),
                            ),
                        }
                    })
                    .collect()
            })
            .collect();
        // `model` applied to a photo's plain picture with the fields at `RADII[radius]`.
        let modelled = |index: usize, photo: &Photo, radius: usize, model: DehazeModel| {
            let (local_luma, dark) = &fields[radius][index];
            // The shader's row: its grey airlight, display-encoded, and only below it.
            let shader = RADII[radius].is_none();
            let shader_air = 255.0 * photo.shader_air.powf(DEHAZE_SHADER_GAMMA);
            let inputs = DehazeInputs {
                local_luma,
                dark,
                airlight: if shader {
                    [shader_air; 3]
                } else {
                    photo.airlight
                },
                below_air_only: shader,
                mean_colour: photo.mean_colour,
            };
            let rendered = apply_dehaze_model(&photo.plain, &inputs, model);
            slider_response(&photo.plain, Some(&photo.local), &rendered)
        };
        // The best of `candidates` for one Lightroom value, and its miss.
        let best = |value: i32, radius: usize, candidates: &[DehazeModel]| {
            candidates
                .iter()
                .map(|model| {
                    let response = |index, photo: &Photo| modelled(index, photo, radius, *model);
                    (*model, miss(value, &response))
                })
                .min_by(|(_, a), (_, b)| a.total_cmp(b))
                .unwrap()
        };
        // For each settings (a `RADII` index and the candidates for it), the best candidate
        // per Lightroom value in `values`, sorted by their total miss.
        let fit = |values: &[i32], settings: Vec<(usize, Vec<DehazeModel>)>| {
            let mut fits: Vec<Fit> = settings
                .into_par_iter()
                .map(|(radius, candidates)| {
                    let per_value: Vec<(DehazeModel, f64)> = values
                        .iter()
                        .map(|value| best(*value, radius, &candidates))
                        .collect();
                    let total = per_value.iter().map(|(_, m)| m).sum();
                    (radius, total, per_value)
                })
                .collect();
            fits.sort_by(|(_, a, _), (_, b, _)| a.total_cmp(b));
            fits
        };

        let positive: Vec<i32> = values.iter().copied().filter(|v| *v > 0).collect();
        let negative: Vec<i32> = values.iter().copied().filter(|v| *v < 0).collect();
        let clear = fit(
            &positive,
            (0..RADII.len())
                .map(|radius| {
                    let candidates = (1..=40)
                        .map(|step| DehazeModel::DarkChannel {
                            strength: f64::from(step) * 0.025,
                        })
                        .collect();
                    (radius, candidates)
                })
                .collect(),
        );
        let mist = fit(
            &negative,
            (0..RADII.len())
                .filter(|radius| RADII[*radius].is_some())
                .flat_map(|radius| LEVELS.map(|level| (radius, level)))
                .map(|(radius, level)| {
                    let candidates = (0..=8)
                        .flat_map(|flatten| {
                            (1..=20).map(move |amount| DehazeModel::Mist {
                                level,
                                tint: 0.0,
                                flatten: f64::from(flatten) * 0.1,
                                amount: f64::from(amount) * 0.025,
                            })
                        })
                        .collect();
                    (radius, candidates)
                })
                .collect(),
        );

        let print_fits = |title: &str, values: &[i32], fits: &[Fit]| {
            let own: Vec<String> = values
                .iter()
                .map(|v| format!("{:.1}", own_miss(*v)))
                .collect();
            eprintln!(
                "\n{title}: best model settings (misses in levels and percent, as tone_slider_fit's \"by all\")"
            );
            let header: Vec<String> = values
                .iter()
                .map(|v| format!("LrC {v:+}: fitted / miss"))
                .collect();
            eprintln!("| Settings | Total | {} |", header.join(" | "));
            eprintln!("|---|---|{}", "---|".repeat(values.len()));
            eprintln!(
                "| ThisIsRAW's Dehaze at LrC's value | – | {} |",
                own.join(" | ")
            );
            for (radius, total, per_value) in fits.iter().take(8) {
                let settings = described(*radius, per_value[0].0).0;
                let cells: Vec<String> = per_value
                    .iter()
                    .map(|(model, miss)| format!("{} / {miss:.1}", described(*radius, *model).1))
                    .collect();
                eprintln!("| {settings} | {total:.1} | {} |", cells.join(" | "));
            }
        };
        print_fits("Positive Dehaze (fitted: strength)", &positive, &clear);
        print_fits(
            "Negative Dehaze (fitted: flatten + amount)",
            &negative,
            &mist,
        );

        // Each measure of the best settings beside Lightroom's and ThisIsRAW's own, to show
        // what the model still misses.
        let mut columns: Vec<String> = TONE_BANDS
            .iter()
            .map(|(name, _)| name.to_string())
            .collect();
        columns.extend(
            DETAIL_RADII
                .windows(2)
                .map(|pair| format!("detail {}–{} px", pair[0], pair[1])),
        );
        columns.push("colourfulness".to_string());
        eprintln!(
            "\nThe best settings measure by measure (tone in levels, detail and colourfulness in percent)"
        );
        eprintln!("| Photo | LrC | Source | {} |", columns.join(" | "));
        eprintln!("|---|---|---|{}", "---|".repeat(columns.len()));
        for (index, photo) in photos.iter().enumerate() {
            for (value, target) in &photo.lightroom {
                let (side, (radius, _, per_value)) = if *value > 0 {
                    (&positive, &clear[0])
                } else {
                    (&negative, &mist[0])
                };
                let position = side.iter().position(|v| v == value).unwrap();
                let model_response = modelled(index, photo, *radius, per_value[position].0);
                let own = &photo.own.iter().find(|(v, _)| v == value).unwrap().1;
                for (source, response) in [
                    ("LrC", target),
                    ("model", &model_response),
                    ("TIR now", own),
                ] {
                    let cells: Vec<String> = response.iter().map(|c| format!("{c:+.0}")).collect();
                    eprintln!(
                        "| {} | {value:+} | {source} | {} |",
                        photo.stem,
                        cells.join(" | ")
                    );
                }
            }
        }
    }

    /// What a swept slider does to a picture, against its app's plain picture: each of
    /// `TONE_BANDS`' mean luma change in levels (0 for an empty band), then for a
    /// local-contrast slider each `LocalMeasures` change in percent.
    type Response = Vec<f64>;

    /// Where each kind of measure sits in a `Response`.
    const TONE_MEASURES: Range<usize> = 0..5;
    const DETAIL_MEASURES: Range<usize> = 5..9;
    const COLOURFULNESS_MEASURE: Range<usize> = 9..10;
    const ALL_MEASURES: Range<usize> = 0..10;

    /// The box-mean radii whose neighbouring pairs bound `LocalMeasures`' detail scales, in
    /// pixels of the sweep's 2560 px pictures (0: the pixel itself): finest, fine (Texture),
    /// medium (Clarity) and coarse (Dehaze).
    const DETAIL_RADII: [usize; 5] = [0, 1, 4, 16, 64];

    /// A picture's local contrast and colour, which tone bands do not show.
    #[derive(Debug, Clone, Copy)]
    struct LocalMeasures {
        /// The mean absolute luma difference, in levels, between the box means of each
        /// neighbouring pair of `DETAIL_RADII`.
        detail: [f64; 4],
        /// The mean spread of a pixel's channels (largest minus smallest), in levels.
        colourfulness: f64,
    }

    fn local_measures(image: &RgbImage) -> LocalMeasures {
        let (width, height) = (image.width() as usize, image.height() as usize);
        let lumas: Vec<f64> = image.pixels().map(|p| luma(p.0.map(f64::from))).collect();
        let means: Vec<Vec<f64>> = DETAIL_RADII
            .iter()
            .map(|&radius| match radius {
                0 => lumas.clone(),
                _ => box_mean(&lumas, width, height, radius),
            })
            .collect();
        let count = lumas.len().max(1) as f64;
        let detail = std::array::from_fn(|scale| {
            let (finer, coarser) = (&means[scale], &means[scale + 1]);
            finer
                .iter()
                .zip(coarser)
                .map(|(a, b)| (a - b).abs())
                .sum::<f64>()
                / count
        });
        let colourfulness = image
            .pixels()
            .map(|p| f64::from(p.0.iter().max().unwrap() - p.0.iter().min().unwrap()))
            .sum::<f64>()
            / count;
        LocalMeasures {
            detail,
            colourfulness,
        }
    }

    /// A `LocalMeasures` value at or below this (in levels) is taken as absent: box means of a
    /// flat picture leave rounding residue, not detail.
    const MEASURE_FLOOR: f64 = 1e-6;

    /// `edited`'s `Response` against `plain`; with `plain_local` (the plain picture's
    /// `local_measures`) also its local-contrast part.
    fn slider_response(
        plain: &RgbImage,
        plain_local: Option<&LocalMeasures>,
        edited: &RgbImage,
    ) -> Response {
        let mut response: Response = tone_response(plain, edited)
            .iter()
            .map(|(_, change)| change.unwrap_or(0.0))
            .collect();
        if let Some(before) = plain_local {
            let after = local_measures(edited);
            // A measure the plain picture lacks (a flat or grey picture) says nothing.
            let percent = |after: f64, before: f64| {
                if before > MEASURE_FLOOR {
                    (after / before - 1.0) * 100.0
                } else {
                    0.0
                }
            };
            response.extend(
                after
                    .detail
                    .iter()
                    .zip(before.detail)
                    .map(|(a, b)| percent(*a, b)),
            );
            response.push(percent(after.colourfulness, before.colourfulness));
        }
        response
    }

    /// The response at `value`, read linearly between the swept `points` (value and response,
    /// sorted by value, holding 0 with no change).
    fn response_at(points: &[(f64, Response)], value: f64) -> Response {
        let upper = points
            .partition_point(|(swept, _)| *swept < value)
            .clamp(1, points.len() - 1);
        let ((v0, c0), (v1, c1)) = (&points[upper - 1], &points[upper]);
        let t = (value - v0) / (v1 - v0);
        c0.iter().zip(c1).map(|(a, b)| a + (b - a) * t).collect()
    }

    /// One picture's part in the fit of one slider.
    struct SliderResponses {
        /// ThisIsRAW's response at each swept value, as `response_at` reads it.
        tir: Vec<(f64, Response)>,
        /// Lightroom Classic's response at each exported value.
        lightroom: Vec<(i32, Response)>,
        /// Each measure's weight. A tone band's is the smaller of its shares of the two apps'
        /// plain pictures, so a band nearly empty in either says little; the detail scales
        /// share a weight of 1, as the tone bands do, and colourfulness has 1.
        weights: Vec<f64>,
    }

    /// How far ThisIsRAW at `value` misses Lightroom Classic at `lightroom_value` over
    /// `pictures` (those with that export): the weighted root mean square of the differences
    /// of the `measures` responses.
    fn slider_miss(
        pictures: &[&SliderResponses],
        measures: &Range<usize>,
        value: f64,
        lightroom_value: i32,
    ) -> f64 {
        let (mut sum, mut weight) = (0.0, 0.0);
        for picture in pictures {
            let Some((_, target)) = picture
                .lightroom
                .iter()
                .find(|(exported, _)| *exported == lightroom_value)
            else {
                continue;
            };
            let response = response_at(&picture.tir, value);
            let (picture_sum, picture_weight) =
                weighted_squares(&response, target, &picture.weights, measures);
            sum += picture_sum;
            weight += picture_weight;
        }
        (sum / weight.max(f64::EPSILON)).sqrt()
    }

    /// The `SliderResponses` weights for one photo's plain pictures in the two apps, with the
    /// detail and colourfulness measures' when `local`.
    fn slider_weights(tir_plain: &RgbImage, lightroom_plain: &RgbImage, local: bool) -> Vec<f64> {
        let shares = |plain: &RgbImage| tone_response(plain, plain).map(|(share, _)| share);
        let mut weights: Vec<f64> = shares(tir_plain)
            .iter()
            .zip(shares(lightroom_plain))
            .map(|(a, b)| a.min(b))
            .collect();
        if local {
            let scale_weight = 1.0 / DETAIL_MEASURES.len() as f64;
            weights.extend(DETAIL_MEASURES.map(|_| scale_weight));
            weights.push(1.0);
        }
        weights
    }

    /// The weighted sum of squared differences between `response` and `target` over
    /// `measures` (those `target` has), and the sum of their weights.
    fn weighted_squares(
        response: &[f64],
        target: &[f64],
        weights: &[f64],
        measures: &Range<usize>,
    ) -> (f64, f64) {
        measures.clone().filter(|index| *index < target.len()).fold(
            (0.0, 0.0),
            |(sum, weight), index| {
                (
                    sum + weights[index] * (response[index] - target[index]).powi(2),
                    weight + weights[index],
                )
            },
        )
    }

    /// The whole ThisIsRAW slider value from −100 to 100 that misses Lightroom Classic at
    /// `lightroom_value` least over `pictures` by `measures`, and that miss.
    fn best_slider_value(
        pictures: &[&SliderResponses],
        measures: &Range<usize>,
        lightroom_value: i32,
    ) -> (i32, f64) {
        (-100..=100)
            .map(|value| {
                let miss = slider_miss(pictures, measures, f64::from(value), lightroom_value);
                (value, miss)
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap()
    }

    /// Prints the fit of `slider` by `measures` (`unit` names the misses'): for each exported
    /// Lightroom Classic value, the ThisIsRAW value matching it best over all `pictures`, the
    /// miss there and at the same value (the translation before the fit), and each picture's
    /// own best value, to show how far they agree.
    fn print_slider_fit(
        slider: &str,
        unit: &str,
        pictures: &[(String, SliderResponses)],
        measures: &Range<usize>,
    ) {
        let mut values: Vec<i32> = pictures
            .iter()
            .flat_map(|(_, picture)| picture.lightroom.iter().map(|(value, _)| *value))
            .collect();
        values.sort_unstable();
        values.dedup();
        if values.is_empty() {
            return;
        }
        let names: Vec<&str> = pictures.iter().map(|(name, _)| name.as_str()).collect();
        let all: Vec<&SliderResponses> = pictures.iter().map(|(_, picture)| picture).collect();
        eprintln!(
            "\n{slider}: the ThisIsRAW value matching each Lightroom Classic value; misses in {unit}"
        );
        eprintln!(
            "| LrC | TIR | miss | miss at LrC's value | {} |",
            names.join(" | ")
        );
        eprintln!("|---|---|---|---|{}", "---|".repeat(names.len()));
        for value in values {
            let (fit, miss) = best_slider_value(&all, measures, value);
            let same = slider_miss(&all, measures, f64::from(value), value);
            let own: Vec<String> = all
                .iter()
                .map(|picture| {
                    if picture
                        .lightroom
                        .iter()
                        .any(|(exported, _)| *exported == value)
                    {
                        best_slider_value(&[picture], measures, value).0.to_string()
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

    /// How each tone band (`TONE_BANDS`) moves at each of `slider`'s Lightroom Classic values,
    /// in Lightroom and in ThisIsRAW at the same value, per picture, in levels: shows where in
    /// the tonal range a fit that looks close on average still misses.
    fn print_band_responses(slider: &str, pictures: &[(String, SliderResponses)]) {
        let bands: Vec<&str> = TONE_BANDS.iter().map(|(name, _)| *name).collect();
        eprintln!(
            "\n{slider}: each tone band's change, Lightroom (ThisIsRAW at the same value), in levels"
        );
        eprintln!("| Picture | LrC | {} |", bands.join(" | "));
        eprintln!("|---|---|{}", "---|".repeat(bands.len()));
        for (name, picture) in pictures {
            for (value, lightroom) in &picture.lightroom {
                let Some((_, tir)) = picture
                    .tir
                    .iter()
                    .find(|(swept, _)| *swept == f64::from(*value))
                else {
                    continue;
                };
                let cells: Vec<String> = TONE_MEASURES
                    .map(|band| format!("{:+.1} ({:+.1})", lightroom[band], tir[band]))
                    .collect();
                eprintln!("| {name} | {value:+} | {} |", cells.join(" | "));
            }
        }
    }

    /// Plan item 161 phase 4: for each Lightroom Classic value of each swept slider, the
    /// ThisIsRAW value whose response (`slider_response`, each app against its own plain
    /// picture) matches it best over all `TONE_SWEEP_PHOTOS` (`print_slider_fit`). Tone
    /// sliders are fitted on tone; local-contrast sliders (Clarity, Texture, Dehaze) are fitted
    /// on tone, detail and colourfulness each alone and all together, to choose from. Needs
    /// `tone_slider_sweeps` and the Lightroom Classic exports (`lightroom_sweep_exports`); no
    /// GPU. Run: `cargo test tone_slider_fit -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the tone sweeps and the Lightroom Classic exports in images/"]
    fn tone_slider_fit() {
        let exports = lightroom_sweep_exports();
        for slider in &TONE_SWEEP_SLIDERS {
            let mut photos = Vec::new();
            for name in TONE_SWEEP_PHOTOS {
                let stem = stem_of(name);
                let Some(lightroom_plain) = exports.get(&(stem.clone(), "plain".to_string()))
                else {
                    continue;
                };
                let lightroom_plain = open_rgb8(lightroom_plain);
                let tir_plain = open_rgb8(&tir_sweep_file(&stem, "plain"));
                let local = |plain: &RgbImage| slider.detail.then(|| local_measures(plain));
                let (tir_local, lightroom_local) = (local(&tir_plain), local(&lightroom_plain));
                let measure_count = if slider.detail {
                    ALL_MEASURES.end
                } else {
                    TONE_MEASURES.end
                };
                let mut tir = vec![(0.0, vec![0.0; measure_count])];
                for value in TONE_SWEEP_VALUES {
                    let label = format!("{}{value:+}", slider.key);
                    let edited = open_rgb8(&tir_sweep_file(&stem, &label));
                    tir.push((
                        f64::from(value),
                        slider_response(&tir_plain, tir_local.as_ref(), &edited),
                    ));
                }
                tir.sort_by(|(a, _), (b, _)| a.total_cmp(b));
                let lightroom: Vec<_> = TONE_SWEEP_VALUES
                    .iter()
                    .filter_map(|value| {
                        let label = format!("{}{value:+}", slider.key);
                        let edited = open_rgb8(exports.get(&(stem.clone(), label))?);
                        let response =
                            slider_response(&lightroom_plain, lightroom_local.as_ref(), &edited);
                        Some((*value, response))
                    })
                    .collect();
                photos.push((
                    stem,
                    SliderResponses {
                        tir,
                        lightroom,
                        weights: slider_weights(&tir_plain, &lightroom_plain, slider.detail),
                    },
                ));
            }
            if slider.detail {
                for (group, measures, unit) in [
                    ("tone", TONE_MEASURES, "levels"),
                    ("detail", DETAIL_MEASURES, "percent"),
                    ("colourfulness", COLOURFULNESS_MEASURE, "percent"),
                    ("all", ALL_MEASURES, "levels and percent"),
                ] {
                    let title = format!("{} by {group}", slider.key);
                    print_slider_fit(&title, unit, &photos, &measures);
                }
            } else {
                print_slider_fit(slider.key, "levels", &photos, &TONE_MEASURES);
                print_band_responses(slider.key, &photos);
            }
        }
    }

    /// The fit reads ThisIsRAW's response between swept values and finds the value that
    /// matches a known Lightroom Classic response, by the measures asked for.
    #[test]
    fn the_slider_fit_finds_a_known_response() {
        let line = |value: f64| vec![value * 0.1, value * 0.2, value * 0.3, 0.0, 0.0, -value];
        let photo = SliderResponses {
            tir: [-100.0, -50.0, 0.0, 50.0, 100.0]
                .map(|value| (value, line(value)))
                .to_vec(),
            lightroom: vec![(50, line(30.0)), (-100, line(-75.0))],
            weights: vec![0.2, 0.3, 0.3, 0.1, 0.1, 1.0],
        };
        assert_eq!(response_at(&photo.tir, 25.0), line(25.0));
        assert_eq!(best_slider_value(&[&photo], &TONE_MEASURES, 50), (30, 0.0));
        assert_eq!(best_slider_value(&[&photo], &(5..6), -100).0, -75);
        assert!(slider_miss(&[&photo], &TONE_MEASURES, 50.0, 50) > 0.0);
        // Measures the responses do not hold are left out.
        assert_eq!(best_slider_value(&[&photo], &ALL_MEASURES, 50), (30, 0.0));
    }

    /// Local measures follow detail and colour: blurring lowers the finest detail, a grey
    /// picture has no colourfulness, and a slider's response reads them in percent.
    #[test]
    fn local_measures_follow_detail_and_colour() {
        let side = 160;
        let texture = |x: u32, y: u32| ((x * 7919 + y * 104_729) % 251) as u8;
        let sharp = RgbImage::from_fn(side, side, |x, y| image::Rgb([texture(x, y); 3]));
        let blurred = image::imageops::blur(&sharp, 1.5);
        let (sharp_local, blurred_local) = (local_measures(&sharp), local_measures(&blurred));
        assert!(blurred_local.detail[0] < 0.5 * sharp_local.detail[0]);
        assert_eq!(sharp_local.colourfulness, 0.0);
        let tinted = RgbImage::from_fn(side, side, |x, y| {
            let v = texture(x, y) / 2;
            image::Rgb([v + 20, v, v])
        });
        assert!((local_measures(&tinted).colourfulness - 20.0).abs() < 1e-9);

        let flat = RgbImage::from_pixel(side, side, image::Rgb([100, 90, 80]));
        let response = slider_response(&flat, Some(&local_measures(&flat)), &tinted);
        assert_eq!(response.len(), ALL_MEASURES.end);
        // The flat picture has no detail to compare with; its colourfulness 20 stays 20.
        assert!(
            response[DETAIL_MEASURES]
                .iter()
                .all(|change| *change == 0.0)
        );
        assert!(response[COLOURFULNESS_MEASURE.start].abs() < 1e-9);
        assert_eq!(slider_response(&flat, None, &flat).len(), TONE_MEASURES.end);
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

    /// The mean of `values` (a `width` × `height` grid, row by row) over the square of
    /// `radius` around each value, cut at the grid's edges.
    fn box_mean(values: &[f64], width: usize, height: usize, radius: usize) -> Vec<f64> {
        let stride = width + 1;
        let mut sums = vec![0.0; stride * (height + 1)];
        for y in 0..height {
            for x in 0..width {
                sums[(y + 1) * stride + x + 1] =
                    values[y * width + x] + sums[y * stride + x + 1] + sums[(y + 1) * stride + x]
                        - sums[y * stride + x];
            }
        }
        (0..width * height)
            .map(|index| {
                let (x, y) = (index % width, index / width);
                let (x0, y0) = (x.saturating_sub(radius), y.saturating_sub(radius));
                let (x1, y1) = ((x + radius + 1).min(width), (y + radius + 1).min(height));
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
        let (fine, coarse) = (box_mean(&lumas, n, n, 1), box_mean(&lumas, n, n, 4));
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
        /// Each shown imported mask's area, by the mask's name.
        masks: Vec<(String, MaskAccuracy)>,
        notes: Vec<String>,
    }

    /// How close the import is inside one mask's area (`accuracy_within`).
    struct MaskAccuracy {
        /// The share of the picture the mask covers, its strength counted.
        coverage: f64,
        delta_e: f64,
        /// Render minus Lightroom, in 8-bit levels.
        luma: f64,
    }

    /// A Lightroom slider and where the import puts it in ThisIsRAW's edit.
    #[derive(Clone)]
    struct TranslatedSlider {
        lightroom: String,
        path: Vec<&'static str>,
    }

    /// The sliders phase 4's measured colour and detail tables translate, by group, and all of
    /// them together, so the accuracy test can put each group back to one to one and show what
    /// its table does on real photos.
    fn measured_table_groups() -> Vec<(&'static str, Vec<TranslatedSlider>)> {
        let slider = |lightroom: &str, path: Vec<&'static str>| TranslatedSlider {
            lightroom: lightroom.to_string(),
            path,
        };
        let [_, _, (prefix, component)] = crate::lightroom_xmp::HSL_COMPONENTS;
        let luminance = crate::lightroom_xmp::HSL_COLORS
            .into_iter()
            .map(|(lightroom_color, color)| {
                slider(
                    &format!("{prefix}{lightroom_color}"),
                    vec!["hsl", color, component],
                )
            })
            .collect();
        let mut groups = vec![
            ("Clarity", vec![slider("Clarity2012", vec!["clarity"])]),
            ("Texture", vec![slider("Texture", vec!["structure"])]),
            ("HSL Luminance", luminance),
        ];
        let all = groups
            .iter()
            .flat_map(|(_, sliders)| sliders.iter().cloned())
            .collect();
        groups.push(("All", all));
        groups
    }

    /// `adjustments` with each slider of `sliders` that `xmp` sets at Lightroom's own value,
    /// within ThisIsRAW's ±100.
    fn put_back_one_to_one(adjustments: &mut Value, xmp: &str, sliders: &[TranslatedSlider]) {
        for slider in sliders {
            if let Some(value) = crate::lightroom_xmp::lightroom_slider(xmp, &slider.lightroom) {
                let target = slider
                    .path
                    .iter()
                    .fold(adjustments as &mut Value, |target, key| &mut target[*key]);
                *target = json!(value.clamp(-100.0, 100.0));
            }
        }
    }

    #[test]
    fn measured_tables_can_be_put_back_to_one_to_one() {
        let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Clarity2012="-38" crs:LuminanceAdjustmentBlue="-31"/></rdf:RDF></x:xmpmeta>"#;
        let mut adjustments = crate::lightroom_xmp::imported_edit(xmp, &json!({}), true)
            .unwrap()
            .adjustments;
        assert_ne!(adjustments["clarity"], json!(-38.0));
        let groups = measured_table_groups();
        let group = |name: &str| &groups.iter().find(|(group, _)| *group == name).unwrap().1;
        assert_eq!(groups.last().unwrap().1.len(), 2 + 8);

        put_back_one_to_one(&mut adjustments, xmp, group("HSL Luminance"));
        assert_eq!(adjustments["hsl"]["blues"]["luminance"], json!(-31.0));
        assert_ne!(adjustments["clarity"], json!(-38.0));
        // Sliders the XMP does not set stay as imported.
        let before = adjustments.clone();
        put_back_one_to_one(&mut adjustments, xmp, group("All"));
        assert_eq!(adjustments["clarity"], json!(-38.0));
        assert_eq!(adjustments.get("structure"), before.get("structure"));
        assert_eq!(adjustments["hsl"]["reds"], before["hsl"]["reds"]);
    }

    /// The corpus photo `file` with `xmp` imported over a new edit, rendered as export renders
    /// it and compared with Lightroom's export, both reduced to `ACCURACY_LONG_EDGE`.
    /// Lightroom's crop is applied to the render while the import leaves it out. The sliders in
    /// `one_to_one` take Lightroom's own values instead of their measured responses.
    fn measure_import(
        renderer: &ReferenceRenderer,
        stem: &str,
        file: &Path,
        xmp: &str,
        one_to_one: &[TranslatedSlider],
    ) -> Result<Measured, String> {
        let path = file.to_string_lossy().into_owned();
        let mut imported = crate::lightroom_xmp::imported_edit(
            xmp,
            &crate::reference_edits::base_for(&path),
            is_raw_file(&path),
        )
        .map_err(|error| format!("{stem}: cannot import the XMP: {error}"))?;
        put_back_one_to_one(&mut imported.adjustments, xmp, one_to_one);
        // AI masks take Lightroom's bitmaps as applying the import does; without them (no
        // `.acr`) they stay empty here, since the test runs no AI.
        let unread = crate::lightroom_xmp::add_imported_bitmaps(
            xmp,
            &mut imported.adjustments,
            &file.with_extension("xmp"),
        )
        .map_err(|error| format!("{stem}: cannot read the XMP's masks: {error}"))?;
        imported.warnings.extend(unread);
        let rendered = renderer.load(&path).and_then(|decoded| {
            let render = renderer.render(
                &path,
                &decoded,
                &imported.adjustments,
                RenderOutputPrecision::SixteenBit,
            )?;
            let areas = mask_areas(&decoded, &path, &imported.adjustments, render.dimensions());
            Ok((render, areas))
        });
        renderer.forget_sources();
        let (render, mut areas) =
            rendered.map_err(|error| format!("{stem}: render failed: {error}"))?;
        let mut render = render.to_rgb32f();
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
            for (_, area) in &mut areas {
                *area = image::imageops::crop_imm(area, x, y, w, h).to_image();
            }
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
        let masks = areas
            .iter()
            .filter_map(|(name, area)| {
                let area = image::imageops::resize(area, width, height, FilterType::Triangle);
                accuracy_within(&lightroom, &render, &area).map(|result| (name.clone(), result))
            })
            .collect();
        Ok(Measured {
            result: accuracy(&lightroom, &render),
            imported,
            crisp,
            render,
            masks,
            notes,
        })
    }

    /// The area each shown mask of `adjustments` covers in a render of `size` of `decoded`,
    /// by the mask's name (Plan item 162: how close the import is inside each mask).
    fn mask_areas(
        decoded: &DynamicImage,
        path: &str,
        adjustments: &Value,
        (width, height): (u32, u32),
    ) -> Vec<(String, GrayImage)> {
        let definitions: Vec<MaskDefinition> = adjustments["masks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|mask| serde_json::from_value(mask.clone()).ok())
            .filter(|mask: &MaskDefinition| mask.visible)
            .collect();
        let photo = definitions
            .iter()
            .any(MaskDefinition::requires_warped_image)
            .then(|| {
                crate::mask_generation::MaskPhoto::full(Arc::new(crate::full_warped_image(
                    decoded,
                    is_raw_file(path),
                    adjustments,
                )))
            });
        let scale = width as f32 / decoded.width() as f32;
        definitions
            .iter()
            .filter_map(|mask| {
                crate::mask_generation::generate_mask_bitmap(
                    mask,
                    width,
                    height,
                    scale,
                    (0.0, 0.0),
                    photo.as_ref(),
                )
                .map(|area| (mask.name.clone(), area))
            })
            .collect()
    }

    /// How close a mask's area is: the share of the picture it covers and its CIEDE2000 and
    /// luma differences, each pixel weighted by the mask's strength; `None` for an empty mask.
    fn accuracy_within(
        lightroom: &Rgb32FImage,
        render: &Rgb32FImage,
        area: &GrayImage,
    ) -> Option<MaskAccuracy> {
        let levels = |pixel: &image::Rgb<f32>| pixel.0.map(|value| f64::from(value) * 255.0);
        let (mut weight, mut delta_e, mut luma_sum) = (0.0, 0.0, 0.0);
        for ((expected, actual), strength) in
            lightroom.pixels().zip(render.pixels()).zip(area.pixels())
        {
            let w = f64::from(strength.0[0]) / 255.0;
            if w == 0.0 {
                continue;
            }
            weight += w;
            delta_e += w * delta_e_2000(srgb_to_lab(expected.0), srgb_to_lab(actual.0));
            luma_sum += w * (luma(levels(actual)) - luma(levels(expected)));
        }
        (weight > 0.0).then(|| MaskAccuracy {
            coverage: weight / f64::from(area.width() * area.height()),
            delta_e: delta_e / weight,
            luma: luma_sum / weight,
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
    /// without, with and over all masked photos (item 162's score) and the accuracy inside each
    /// shown imported mask's area, saves each reduced render to
    /// `images/lrc-corpus/tir/` to look at beside the export, and for each photo with a look
    /// compares it without the look's curve and without the look's sliders (phase 3,
    /// decision 2: a look's part is kept only where it brings the import closer), and for each
    /// photo using them with each group of `measured_table_groups` back at one to one.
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
        let mut mask_rows = Vec::new();
        let table_groups = measured_table_groups();
        let mut table_rows = Vec::new();
        let mut results: Vec<(bool, Accuracy)> = Vec::new();
        let summary = |result: &Accuracy| {
            format!(
                "{:.1} / {:+.1} / {:+.1}",
                result.delta_e, result.luma, result.quantiles[0]
            )
        };

        for (stem, file) in &photos {
            let xmp = std::fs::read_to_string(file.with_extension("xmp")).unwrap();
            let measured = match measure_import(&renderer, stem, file, &xmp, &[]) {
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
                masks,
                notes: photo_notes,
            } = measured;
            notes.extend(photo_notes);
            mask_rows.extend(masks.iter().map(|(name, area)| {
                format!(
                    "| {stem} | {name} | {:.1} % | {:.1} | {:+.1} |",
                    area.coverage * 100.0,
                    area.delta_e,
                    area.luma
                )
            }));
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
                Some(match measure_import(&renderer, stem, file, &changed, &[]) {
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

            let cells: Vec<String> = table_groups
                .iter()
                .map(|(_, sliders)| {
                    let used = sliders.iter().any(|slider| {
                        crate::lightroom_xmp::lightroom_slider(&xmp, &slider.lightroom)
                            .is_some_and(|value| value != 0.0)
                    });
                    if !used {
                        return "–".to_string();
                    }
                    match measure_import(&renderer, stem, file, &xmp, sliders) {
                        Ok(measured) => summary(&measured.result),
                        Err(error) => error,
                    }
                })
                .collect();
            if cells.iter().any(|cell| cell != "–") {
                table_rows.push(format!(
                    "| {stem} | {} | {} | {} |",
                    if imported.masked { "yes" } else { "" },
                    summary(&result),
                    cells.join(" | "),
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
        eprintln!(
            "\nEach measured table back at one to one (ΔE2000 / mean luma / 5 % luma; – where the edit does not use it)"
        );
        let names: Vec<String> = table_groups
            .iter()
            .map(|(name, _)| format!("{name} 1:1"))
            .collect();
        eprintln!("| Photo | Masks | As imported | {} |", names.join(" | "));
        eprintln!("|---|---|---|{}", "---|".repeat(names.len()));
        eprintln!("{}", table_rows.join("\n"));
        eprintln!("\nEach shown imported mask's area (ΔE2000 and luma weighted by its strength)");
        eprintln!("| Photo | Mask | Covers | ΔE2000 | Luma |");
        eprintln!("|---|---|---|---|---|");
        eprintln!("{}", mask_rows.join("\n"));
        let mean = |include: fn(bool) -> bool| {
            let chosen: Vec<&Accuracy> = results
                .iter()
                .filter(|(masked, _)| include(*masked))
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
        eprintln!(
            "\nWithout masks (item 161's score): {}",
            mean(|masked| !masked)
        );
        eprintln!("With masks (item 162's score): {}", mean(|masked| masked));
        eprintln!("All: {}", mean(|_| true));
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

    /// Where `colour_slider_sweeps` saves ThisIsRAW's renders of the colour chart, in
    /// `images/`.
    const COLOUR_SWEEP_FOLDER: &str = "lrc-colour/tir";
    /// Lightroom Classic's exports of the colour chart (16-bit sRGB TIFFs, full size, "All
    /// Metadata"), in `images/`.
    const COLOUR_EXPORT_FOLDER: &str = "lrc-colour/exports";
    /// The colour chart's Lightroom presets, in `images/`.
    const COLOUR_PRESET_FOLDER: &str = "lrc-colour/presets";

    /// The colour chart's patches: a column per HSV hue (every 10°) and a row per value and
    /// saturation, so each hue is seen pale and pure, dark and bright.
    const CHART_HUES: u32 = 36;
    const CHART_SATURATIONS: [f64; 4] = [0.25, 0.5, 0.75, 1.0];
    const CHART_VALUES: [f64; 3] = [0.35, 0.65, 0.95];
    /// A patch's side in pixels, and the margin left out when it is measured, where a
    /// neighbouring patch may bleed in.
    const CHART_PATCH: u32 = 32;
    const CHART_MARGIN: u32 = 8;

    /// The chart's rows, top to bottom: saturation and value.
    fn chart_rows() -> Vec<(f64, f64)> {
        CHART_VALUES
            .iter()
            .flat_map(|value| CHART_SATURATIONS.iter().map(move |s| (*s, *value)))
            .collect()
    }

    /// The HSV hue of the chart's column `column`, in degrees.
    fn chart_hue(column: u32) -> f64 {
        f64::from(column) * 360.0 / f64::from(CHART_HUES)
    }

    /// An HSV colour (hue in degrees, saturation and value 0–1) as encoded sRGB, 0–1.
    fn hsv_to_rgb(hue: f64, saturation: f64, value: f64) -> [f64; 3] {
        let chroma = value * saturation;
        let sector = hue.rem_euclid(360.0) / 60.0;
        let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
        let [r, g, b] = match sector as u32 {
            0 => [chroma, second, 0.0],
            1 => [second, chroma, 0.0],
            2 => [0.0, chroma, second],
            3 => [0.0, second, chroma],
            4 => [second, 0.0, chroma],
            _ => [chroma, 0.0, second],
        };
        [r, g, b].map(|channel| channel + value - chroma)
    }

    /// The colour chart (`COLOUR_CHART`) as a 16-bit sRGB picture.
    fn colour_chart() -> image::ImageBuffer<image::Rgb<u16>, Vec<u16>> {
        let rows = chart_rows();
        let height = rows.len() as u32 * CHART_PATCH;
        image::ImageBuffer::from_fn(CHART_HUES * CHART_PATCH, height, |x, y| {
            let (saturation, value) = rows[(y / CHART_PATCH) as usize];
            let rgb = hsv_to_rgb(chart_hue(x / CHART_PATCH), saturation, value);
            image::Rgb(rgb.map(|channel| (channel * 65535.0).round() as u16))
        })
    }

    /// Each patch's mean colour in `picture` (a render or export of the chart at its full
    /// size) in CIE L*a*b*, row by row and hue by hue, without its margin.
    fn chart_patches(picture: &Rgb32FImage) -> Vec<[f64; 3]> {
        let rows = chart_rows().len() as u32;
        assert_eq!(
            picture.dimensions(),
            (CHART_HUES * CHART_PATCH, rows * CHART_PATCH),
            "the colour chart is compared at its full size"
        );
        let inner = CHART_MARGIN..CHART_PATCH - CHART_MARGIN;
        let mut patches = Vec::new();
        for row in 0..rows {
            for column in 0..CHART_HUES {
                let mut sum = [0.0f64; 3];
                for y in inner.clone() {
                    for x in inner.clone() {
                        let pixel =
                            picture.get_pixel(column * CHART_PATCH + x, row * CHART_PATCH + y);
                        for (total, channel) in sum.iter_mut().zip(pixel.0) {
                            *total += f64::from(channel);
                        }
                    }
                }
                let count = f64::from(inner.len() as u32).powi(2);
                patches.push(srgb_to_lab(sum.map(|total| (total / count) as f32)));
            }
        }
        patches
    }

    /// Where each patch's changes sit in a colour `Response`: L*, C*, then the signed hue
    /// difference ΔH*, all in CIE units, so a root mean square over them is a ΔE (1976).
    const LIGHTNESS: usize = 0;
    const CHROMA: usize = 1;
    const HUE: usize = 2;

    /// What a colour slider did to each patch of the chart: its `edited` patches against the
    /// same app's `plain` ones.
    fn colour_response(plain: &[[f64; 3]], edited: &[[f64; 3]]) -> Response {
        plain
            .iter()
            .zip(edited)
            .flat_map(|([l0, a0, b0], [l1, a1, b1])| {
                let (c0, c1) = (a0.hypot(*b0), a1.hypot(*b1));
                let turn = (b1.atan2(*a1) - b0.atan2(*a0) + std::f64::consts::PI)
                    .rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
                let hue = 2.0 * (c0 * c1).sqrt() * (turn / 2.0).sin();
                [l1 - l0, c1 - c0, hue]
            })
            .collect()
    }

    /// How a colour `response` spreads over the chart's hues: for each column, the mean of the
    /// patches' change `component` (`LIGHTNESS`, `CHROMA` or `HUE`) over the rows.
    fn hue_profile(response: &[f64], component: usize) -> Vec<f64> {
        let rows = chart_rows().len();
        (0..CHART_HUES as usize)
            .map(|column| {
                let sum: f64 = (0..rows)
                    .map(|row| response[(row * CHART_HUES as usize + column) * 3 + component])
                    .sum();
                sum / rows as f64
            })
            .collect()
    }

    /// A `hue_profile`'s peak (its column's hue in degrees and the change there) and width:
    /// the degrees of hue where the change is at least half the peak's.
    fn profile_peak(profile: &[f64]) -> (f64, f64, f64) {
        let (column, peak) = profile
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
            .map(|(column, peak)| (column, *peak))
            .unwrap_or((0, 0.0));
        let half = profile
            .iter()
            .filter(|change| peak != 0.0 && change.abs() >= peak.abs() / 2.0)
            .count();
        let step = 360.0 / f64::from(CHART_HUES);
        (chart_hue(column as u32), peak, half as f64 * step)
    }

    /// The Lightroom Classic exports of the colour chart (`COLOUR_EXPORT_FOLDER`), by sweep
    /// label (`plain`, `reds-hue+25`), told apart by the develop settings each carries.
    fn lightroom_colour_exports(
        sliders: &[crate::reference_edits::ColourSlider],
    ) -> HashMap<String, PathBuf> {
        let folder = photos_dir().join(COLOUR_EXPORT_FOLDER);
        let mut exports = HashMap::new();
        for entry in std::fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        {
            let file = entry.unwrap().path();
            if !file
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("tif"))
            {
                continue;
            }
            let settings = embedded_settings(&file);
            let names = sliders
                .iter()
                .map(|slider| (slider.label.as_str(), slider.lightroom.as_str()));
            let label = sweep_label(&file, &settings, names);
            if let Some(other) = exports.insert(label.clone(), file.clone()) {
                panic!(
                    "{} and {} are both {label}",
                    other.display(),
                    file.display()
                );
            }
        }
        exports
    }

    /// Plan item 161 phase 4: for each Lightroom Classic value of each colour slider (Vibrance,
    /// Saturation, HSL), the ThisIsRAW value whose effect on the colour chart's patches
    /// (`colour_response`, each app against its own plain chart) matches it best
    /// (`print_slider_fit`). For the HSL sliders it then compares how each app's change spreads
    /// over the hues at ±100 (`hue_profile`): the peak's hue and size and the width where the
    /// change is at least half the peak's (decision 14: recorded, not changed). Needs
    /// `colour_slider_sweeps` and the Lightroom Classic exports (`COLOUR_EXPORT_FOLDER`); no
    /// GPU. Run: `cargo test colour_slider_fit -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the colour chart sweeps and the Lightroom Classic exports in images/lrc-colour/"]
    fn colour_slider_fit() {
        let sliders = colour_sweep_sliders();
        let exports = lightroom_colour_exports(&sliders);
        let chart = stem_of(COLOUR_CHART);
        let tir_file = |label: &str| {
            photos_dir()
                .join(COLOUR_SWEEP_FOLDER)
                .join(format!("{chart}_{label}.png"))
        };
        let patches = |file: &Path| {
            let picture = open_without_limits(file)
                .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
            chart_patches(&picture.to_rgb32f())
        };
        let lightroom_plain = patches(exports.get("plain").expect("a plain Lightroom export"));
        let tir_plain = patches(&tir_file("plain"));
        let measures = 0..tir_plain.len() * 3;
        let mut spreads = Vec::new();

        for slider in &sliders {
            let mut tir = vec![(0.0, vec![0.0; measures.end])];
            for value in TONE_SWEEP_VALUES {
                let edited = patches(&tir_file(&format!("{}{value:+}", slider.label)));
                tir.push((f64::from(value), colour_response(&tir_plain, &edited)));
            }
            tir.sort_by(|(a, _), (b, _)| a.total_cmp(b));
            let lightroom: Vec<(i32, Response)> = TONE_SWEEP_VALUES
                .iter()
                .filter_map(|value| {
                    let file = exports.get(&format!("{}{value:+}", slider.label))?;
                    Some((*value, colour_response(&lightroom_plain, &patches(file))))
                })
                .collect();
            let responses = SliderResponses {
                tir,
                lightroom,
                weights: vec![1.0; measures.end],
            };
            let component = match slider.hsl_component() {
                Some("hue") => Some(HUE),
                Some("saturation") => Some(CHROMA),
                Some(_) => Some(LIGHTNESS),
                None => None,
            };
            if let Some(component) = component {
                for (value, lightroom) in &responses.lightroom {
                    if value.abs() != 100 {
                        continue;
                    }
                    let (fit, _) = best_slider_value(&[&responses], &measures, *value);
                    let tir = response_at(&responses.tir, f64::from(fit));
                    let cell = |(hue, peak, width): (f64, f64, f64)| {
                        format!("{hue:.0}° | {peak:+.1} | {width:.0}°")
                    };
                    spreads.push(format!(
                        "| {} | {value:+} | {fit:+} | {} | {} |",
                        slider.label,
                        cell(profile_peak(&hue_profile(lightroom, component))),
                        cell(profile_peak(&hue_profile(&tir, component))),
                    ));
                }
            }
            let pictures = [(chart.clone(), responses)];
            print_slider_fit(&slider.label, "ΔE (CIE 1976)", &pictures, &measures);
        }

        eprintln!(
            "\nHow far each HSL slider reaches over the chart's hues at ±100 (the change in hue ΔH*, chroma or lightness; width where it is at least half the peak)"
        );
        eprintln!(
            "| Slider | LrC | TIR | LrC peak hue | LrC peak | LrC width | TIR peak hue | TIR peak | TIR width |"
        );
        eprintln!("|---|---|---|---|---|---|---|---|---|");
        eprintln!("{}", spreads.join("\n"));
    }

    /// The values Lightroom presets of a sweep use (owner 2026-12-21: ±25, ±50, ±100).
    const LIGHTROOM_SWEEP_VALUES: [i32; 6] = [-100, -50, -25, 25, 50, 100];

    /// The Camera Raw version the sweep's XMP says wrote it: the owner's Lightroom Classic's, as
    /// in the corpus sidecars.
    const LIGHTROOM_CAMERA_RAW_VERSION: &str = "19.1";

    /// The settings every sweep preset writes, each at Lightroom's neutral value, so a preset
    /// moves only its own slider whatever the photo had. The process version is the one the
    /// owner's edits and the plain exports use (15.4, Process Version 6): a copy imported with
    /// its own XMP keeps the version written there, so an older one renders every copy with
    /// Lightroom's older engine (2026-12-21, the first copies at 11.0). Colour is stated too:
    /// without it Lightroom imported the Fuji copies in black and white (2026-12-22).
    const NEUTRAL_PRESET_SETTINGS: [(&str, &str); 23] = [
        ("Exposure2012", "0"),
        ("Contrast2012", "0"),
        ("Highlights2012", "0"),
        ("Shadows2012", "0"),
        ("Whites2012", "0"),
        ("Blacks2012", "0"),
        ("Texture", "0"),
        ("Clarity2012", "0"),
        ("Dehaze", "0"),
        ("Vibrance", "0"),
        ("Saturation", "0"),
        ("ParametricShadows", "0"),
        ("ParametricDarks", "0"),
        ("ParametricLights", "0"),
        ("ParametricHighlights", "0"),
        ("ToneCurveName2012", "Linear"),
        ("ConvertToGrayscale", "False"),
        ("Sharpness", "0"),
        ("LuminanceSmoothing", "0"),
        ("ColorNoiseReduction", "0"),
        ("PostCropVignetteAmount", "0"),
        ("GrainAmount", "0"),
        ("ProcessVersion", "15.4"),
    ];

    /// The neutral settings, then `settings` (which replace neutral ones of the same name), as
    /// `crs:` attribute lines of an XMP description.
    fn develop_attributes(settings: &[(&str, String)]) -> String {
        let mut all: Vec<(&str, String)> = NEUTRAL_PRESET_SETTINGS
            .iter()
            .map(|(key, value)| (*key, value.to_string()))
            .collect();
        for (key, value) in settings {
            match all.iter_mut().find(|(existing, _)| *existing == *key) {
                Some(entry) => entry.1 = value.clone(),
                None => all.push((*key, value.clone())),
            }
        }
        all.iter()
            .map(|(key, value)| format!("   crs:{key}=\"{value}\"\n"))
            .collect()
    }

    /// A photo's develop settings as Lightroom Classic reads them from a RAW's sidecar or a
    /// TIFF's embedded XMP on import: [`develop_attributes`] of `settings`, not yet applied to
    /// the pixels (`crs:AlreadyApplied`, as Lightroom writes it itself), so Lightroom renders
    /// them exactly as it renders a preset of the same settings.
    fn lightroom_photo_xmp(settings: &[(&str, String)]) -> String {
        let attributes = develop_attributes(settings);
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Adobe XMP Core 7.0-c000 1.000000, 0000/00/00-00:00:00        ">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:Version="{LIGHTROOM_CAMERA_RAW_VERSION}"
{attributes}   crs:HasSettings="True"
   crs:AlreadyApplied="False"/>
 </rdf:RDF>
</x:xmpmeta>
"#
        )
    }

    /// A Lightroom Classic develop preset named `name` in `group`, with
    /// [`develop_attributes`] of `settings`.
    fn lightroom_preset(
        name: &str,
        group: &str,
        uuid: &str,
        settings: &[(&str, String)],
    ) -> String {
        let attributes = develop_attributes(settings);
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Adobe XMP Core 7.0-c000 1.000000, 0000/00/00-00:00:00        ">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:PresetType="Normal"
   crs:Cluster=""
   crs:UUID="{uuid}"
   crs:SupportsAmount="False"
   crs:SupportsColor="True"
   crs:SupportsMonochrome="True"
   crs:SupportsHighDynamicRange="True"
   crs:SupportsNormalDynamicRange="True"
   crs:SupportsSceneReferred="True"
   crs:SupportsOutputReferred="True"
   crs:CameraModelRestriction=""
   crs:Copyright=""
   crs:ContactInfo=""
   crs:Version="{LIGHTROOM_CAMERA_RAW_VERSION}"
{attributes}   crs:HasSettings="True">
   <crs:Name>
    <rdf:Alt>
     <rdf:li xml:lang="x-default">{name}</rdf:li>
    </rdf:Alt>
   </crs:Name>
   <crs:Group>
    <rdf:Alt>
     <rdf:li xml:lang="x-default">{group}</rdf:li>
    </rdf:Alt>
   </crs:Group>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#
        )
    }

    /// The sweep presets' UUIDs: one shared stem and a number (the earlier sweeps used
    /// `…4D19`–`…4D26` and `…4E00`–`…4E29`).
    fn sweep_preset_uuid(number: u32) -> String {
        format!("7A1C0E5B3D2F4A6B8C9D0E1F2A3B{number:04X}")
    }

    fn write_file(file: &Path, contents: impl AsRef<[u8]>) {
        std::fs::write(file, contents)
            .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    }

    /// The TIFF tag holding a file's XMP packet, where Lightroom Classic reads a TIFF's
    /// develop settings.
    const TIFF_XMP_TAG: u16 = 700;

    /// `picture` as a 16-bit TIFF that carries `xmp`.
    fn tiff_with_xmp(
        picture: &image::ImageBuffer<image::Rgb<u16>, Vec<u16>>,
        xmp: &str,
    ) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut buffer).unwrap();
        let mut image = encoder
            .new_image::<tiff::encoder::colortype::RGB16>(picture.width(), picture.height())
            .unwrap();
        image
            .encoder()
            .write_tag(tiff::tags::Tag::Unknown(TIFF_XMP_TAG), xmp.as_bytes())
            .unwrap();
        image.write_data(picture.as_raw()).unwrap();
        buffer.into_inner()
    }

    /// Copies of the colour chart for Lightroom Classic, one per preset of
    /// `COLOUR_PRESET_FOLDER`, each carrying that preset's settings (`chart_<label>.tif`).
    const COLOUR_IMPORT_FOLDER: &str = "lrc-colour/import";
    /// Copies of the `TONE_SWEEP_PHOTOS`, one per local-contrast preset, each with that
    /// preset's settings in its sidecar (`<stem>_<preset>.<ext>` and `.xmp`).
    const PHOTO_COPY_FOLDER: &str = "lrc-sweep-copies";

    /// Plan item 161 phase 4's inputs for Lightroom Classic: the colour chart (`COLOUR_CHART`),
    /// its presets (`COLOUR_PRESET_FOLDER`, group "ThisIsRAW colour sweep": plain, then each
    /// colour slider at `LIGHTROOM_SWEEP_VALUES`), and the photos' presets for the
    /// local-contrast sliders (`images/lrc-presets/`, group "ThisIsRAW tone sweep", beside the
    /// tone sliders' hand-written ones). So that Lightroom needs one import and one export per
    /// set instead of a preset applied to each photo (owner 2026-12-21), it also writes each
    /// preset's settings onto its own copy: the chart into `COLOUR_IMPORT_FOLDER`, the photos
    /// into `PHOTO_COPY_FOLDER` (on APFS the copies are clones and take no space). Replaces
    /// earlier copies; no GPU. Run: `cargo test lightroom_sweep_inputs -- --ignored --nocapture`.
    #[test]
    #[ignore = "writes the Lightroom sweep inputs into images/"]
    fn lightroom_sweep_inputs() {
        let chart = colour_chart();
        let chart_file = photos_dir().join(COLOUR_CHART);
        let colour_presets = photos_dir().join(COLOUR_PRESET_FOLDER);
        let chart_copies = photos_dir().join(COLOUR_IMPORT_FOLDER);
        for folder in [&colour_presets, &chart_copies] {
            std::fs::create_dir_all(folder).unwrap();
        }
        chart.save(&chart_file).unwrap();
        eprintln!("{}", chart_file.display());

        let chart_stem = stem_of(COLOUR_CHART);
        let group = "ThisIsRAW colour sweep";
        let mut colour_steps = vec![("plain".to_string(), None)];
        for slider in colour_sweep_sliders() {
            for value in LIGHTROOM_SWEEP_VALUES {
                let label = format!("{}{value:+}", slider.label);
                colour_steps.push((label, Some((slider.lightroom.clone(), value))));
            }
        }
        for (number, (label, moved)) in (0x5000..).zip(&colour_steps) {
            let settings: Vec<(&str, String)> = moved
                .iter()
                .map(|(lightroom, value)| (lightroom.as_str(), format!("{value:+}")))
                .collect();
            let name = format!("TIR colour {label}");
            let preset = lightroom_preset(&name, group, &sweep_preset_uuid(number), &settings);
            write_file(&colour_presets.join(format!("{name}.xmp")), preset);
            let copy = chart_copies.join(format!("{chart_stem}_{label}.tif"));
            write_file(
                &copy,
                tiff_with_xmp(&chart, &lightroom_photo_xmp(&settings)),
            );
        }
        eprintln!(
            "{} presets in {}, as many chart copies in {}",
            colour_steps.len(),
            colour_presets.display(),
            chart_copies.display()
        );

        let photo_presets = photos_dir().join("lrc-presets");
        let photo_copies = photos_dir().join(PHOTO_COPY_FOLDER);
        std::fs::create_dir_all(&photo_copies).unwrap();
        let group = "ThisIsRAW tone sweep";
        let mut number = 0x4F00;
        for slider in TONE_SWEEP_SLIDERS.iter().filter(|slider| slider.detail) {
            let shown = slider.lightroom.trim_end_matches("2012").to_lowercase();
            for value in LIGHTROOM_SWEEP_VALUES {
                let step = format!("{shown}{value:+}");
                let settings = [
                    ("CameraProfile", "Adobe Standard".to_string()),
                    ("WhiteBalance", "As Shot".to_string()),
                    ("LensProfileEnable", "0".to_string()),
                    ("AutoLateralCA", "0".to_string()),
                    (slider.lightroom, format!("{value:+}")),
                ];
                let name = format!("TIR {step}");
                let preset = lightroom_preset(&name, group, &sweep_preset_uuid(number), &settings);
                write_file(&photo_presets.join(format!("{name}.xmp")), preset);
                number += 1;
                for photo in TONE_SWEEP_PHOTOS {
                    let source = photos_dir().join(photo);
                    let extension = source.extension().unwrap().to_string_lossy().into_owned();
                    let copy = photo_copies.join(format!("{}_{step}.{extension}", stem_of(photo)));
                    // A copy left by an earlier run keeps its pixels; only its sidecar changes.
                    if !copy.exists() {
                        std::fs::copy(&source, &copy)
                            .unwrap_or_else(|error| panic!("{}: {error}", source.display()));
                    }
                    write_file(&copy.with_extension("xmp"), lightroom_photo_xmp(&settings));
                }
            }
        }
        eprintln!(
            "{} presets in {}, {} photo copies in {}",
            number - 0x4F00,
            photo_presets.display(),
            (number - 0x4F00) as usize * TONE_SWEEP_PHOTOS.len(),
            photo_copies.display()
        );
    }

    /// A chart copy carries its settings where Lightroom reads them and the chart's pixels
    /// unchanged; the import reads the settings back, not yet applied.
    #[test]
    fn chart_copies_carry_their_settings() {
        let chart = colour_chart();
        let settings = [("SaturationAdjustmentBlue", "-50".to_string())];
        let xmp = lightroom_photo_xmp(&settings);
        let bytes = tiff_with_xmp(&chart, &xmp);
        assert_eq!(xmp_packet(&bytes).as_deref(), Some(xmp.trim_end()));
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgb16();
        assert_eq!(decoded.as_raw(), chart.as_raw());
        let read = crate::lightroom_xmp::imported_edit(&xmp, &json!({}), false)
            .unwrap()
            .settings;
        assert_eq!(read["SaturationAdjustmentBlue"], "-50");
        assert_eq!(read["Vibrance"], "0");
        assert_eq!(read["AlreadyApplied"], "False");
        assert_eq!(read["ProcessVersion"], "15.4");
        assert_eq!(read["Version"], LIGHTROOM_CAMERA_RAW_VERSION);
    }

    /// Plan item 161 phase 6's files in `images/`: ThisIsRAW's renders (`colour_grading_sweeps`),
    /// the copies for Lightroom Classic (`lightroom_grading_inputs`) and Lightroom's exports of
    /// them (16-bit sRGB TIFFs, full size, "All Metadata").
    const GRADING_SWEEP_FOLDER: &str = "lrc-grading/tir";
    const GRADING_IMPORT_FOLDER: &str = "lrc-grading/import";
    const GRADING_EXPORT_FOLDER: &str = "lrc-grading/exports";

    /// A picture of `images/` (16-bit) and the Lightroom steps written onto its copies.
    type LightroomSet = (&'static str, Vec<LightroomStep>);

    /// The sweeps of phase 6: the grey ramp with the colour grading steps, the colour chart
    /// with the black-and-white steps, each also plain.
    fn grading_sets() -> [LightroomSet; 2] {
        [
            (GREY_RAMP, colour_grading_steps()),
            (COLOUR_CHART, black_and_white_steps()),
        ]
    }

    /// The B&W mixer plan's phase 0 copies (`BW_MIXER_PLAN.md`), measured in the same Lightroom
    /// session as phase 6 but in their own folder, so phase 6's copies stay as written. The
    /// owner exports them into `lrc-bw-mix/exports`; the fit comes when the mixer item starts.
    const BW_MIX_IMPORT_FOLDER: &str = "lrc-bw-mix/import";
    const BW_MIX_EXPORT_FOLDER: &str = "lrc-bw-mix/exports";
    /// Where `bw_mix_sweeps` saves ThisIsRAW's renders of the B&W Mix steps, in `images/`.
    const BW_MIX_SWEEP_FOLDER: &str = "lrc-bw-mix/tir";

    /// The colour chart with Lightroom's B&W Mix steps, also plain.
    fn bw_mix_sets() -> [LightroomSet; 1] {
        [(COLOUR_CHART, black_and_white_mix_steps())]
    }

    /// Writes a copy of each set's picture per step, plus a plain one, each carrying its
    /// settings (`<picture>_<label>.tif` in `folder`), so Lightroom needs one import and one
    /// export. Replaces earlier copies.
    fn write_lightroom_copies(folder: &str, sets: &[LightroomSet]) {
        let folder = photos_dir().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut written = 0;
        for (file, steps) in sets {
            let source = photos_dir().join(file);
            let picture = open_without_limits(&source)
                .unwrap_or_else(|error| panic!("{}: {error}", source.display()))
                .to_rgb16();
            let stem = stem_of(file);
            let plain = std::iter::once(("plain", &[][..]));
            let moved = steps
                .iter()
                .map(|step| (step.label.as_str(), step.settings.as_slice()));
            for (label, settings) in plain.chain(moved) {
                let copy = folder.join(format!("{stem}_{label}.tif"));
                write_file(
                    &copy,
                    tiff_with_xmp(&picture, &lightroom_photo_xmp(settings)),
                );
                written += 1;
            }
        }
        eprintln!("{written} copies in {}", folder.display());
    }

    /// Plan item 161 phase 6's inputs for Lightroom Classic (`grading_sets`) in
    /// `GRADING_IMPORT_FOLDER`. Replaces earlier copies; no GPU.
    /// Run: `cargo test lightroom_grading_inputs -- --ignored --nocapture`.
    #[test]
    #[ignore = "writes the Lightroom grading inputs into images/"]
    fn lightroom_grading_inputs() {
        write_lightroom_copies(GRADING_IMPORT_FOLDER, &grading_sets());
    }

    /// The B&W mixer's phase 0 inputs for Lightroom Classic (`bw_mix_sets`) in
    /// `BW_MIX_IMPORT_FOLDER`. Replaces earlier copies; no GPU.
    /// Run: `cargo test lightroom_bw_mix_inputs -- --ignored --nocapture`.
    #[test]
    #[ignore = "writes the Lightroom B&W Mix inputs into images/"]
    fn lightroom_bw_mix_inputs() {
        write_lightroom_copies(BW_MIX_IMPORT_FOLDER, &bw_mix_sets());
    }

    /// Lightroom Classic's exports in `folder` of the copies of `sets`, by picture stem and
    /// step label (`("ramp", "shadows-h40-s50")`), read from the copy each was exported from
    /// (`crs:RawFileName`). Fails when an export does not carry its step's settings or the
    /// owner's process version, so a wrongly imported copy is not measured.
    fn lightroom_step_exports(
        folder: &str,
        sets: &[LightroomSet],
    ) -> HashMap<(String, String), PathBuf> {
        let folder = photos_dir().join(folder);
        let mut exports = HashMap::new();
        for entry in std::fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        {
            let file = entry.unwrap().path();
            if !file
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("tif"))
            {
                continue;
            }
            let settings = embedded_settings(&file);
            let copy = settings
                .get("RawFileName")
                .map(|name| stem_of(name))
                .unwrap_or_else(|| panic!("{}: no RawFileName", file.display()));
            let (picture, label) = copy
                .split_once('_')
                .unwrap_or_else(|| panic!("{}: {copy} is no sweep copy", file.display()));
            let number = |text: &str| text.trim_start_matches('+').parse::<f64>().ok();
            assert_eq!(
                settings.get("ProcessVersion").map(String::as_str),
                Some("15.4"),
                "{}",
                file.display()
            );
            let step = sets
                .iter()
                .filter(|(file, _)| stem_of(file) == picture)
                .flat_map(|(_, steps)| steps)
                .find(|step| step.label == label);
            for (key, value) in step.map_or(&[][..], |step| step.settings.as_slice()) {
                let found = settings.get(*key);
                let same = match (found.and_then(|found| number(found)), number(value)) {
                    (Some(found), Some(value)) => found == value,
                    _ => found.is_some_and(|found| found.eq_ignore_ascii_case(value)),
                };
                assert!(
                    same,
                    "{}: {key} is {found:?}, the step sets {value}",
                    file.display()
                );
            }
            let key = (picture.to_string(), label.to_string());
            if let Some(other) = exports.insert(key, file.clone()) {
                panic!("{} and {} are both {copy}", other.display(), file.display());
            }
        }
        exports
    }

    /// The bands the grey ramp is measured in, black to white.
    const RAMP_BANDS: u32 = 16;

    /// The grey ramp's mean colour in each of `RAMP_BANDS` equal bands, in CIE L*a*b*.
    fn ramp_bands(picture: &Rgb32FImage) -> Vec<[f64; 3]> {
        let (width, height) = picture.dimensions();
        (0..RAMP_BANDS)
            .map(|band| {
                let columns = band * width / RAMP_BANDS..(band + 1) * width / RAMP_BANDS;
                let mut sum = [0.0f64; 3];
                for x in columns.clone() {
                    for y in 0..height {
                        for (total, channel) in sum.iter_mut().zip(picture.get_pixel(x, y).0) {
                            *total += f64::from(channel);
                        }
                    }
                }
                let count = f64::from(columns.len() as u32 * height);
                srgb_to_lab(sum.map(|total| (total / count) as f32))
            })
            .collect()
    }

    /// Plan item 161 phase 6 (decisions 30 and 31). For each colour grading step, what it does
    /// to the grey ramp in Lightroom Classic and in ThisIsRAW as imported (each against its own
    /// plain ramp, per band): its size (root mean square ΔE 1976 over the bands), the miss
    /// between the two, the tint's hue and chroma in each app, and ΔL*, Δa*, Δb* in a shadow,
    /// midtone and highlight band. Then black and white on the colour chart: ThisIsRAW's grey
    /// against Lightroom's per row (mean and worst |ΔL*| and the hue of the worst), and
    /// Lightroom with HSL Luminance moved against its plain black and white (near 0: Lightroom
    /// ignores HSL there). Needs `colour_grading_sweeps` and the exports; no GPU.
    /// Run: `cargo test colour_grading_fit -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the phase 6 sweeps and the Lightroom Classic exports in images/lrc-grading/"]
    fn colour_grading_fit() {
        let exports = lightroom_step_exports(GRADING_EXPORT_FOLDER, &grading_sets());
        let open = |file: &Path| {
            open_without_limits(file)
                .unwrap_or_else(|error| panic!("{}: {error}", file.display()))
                .to_rgb32f()
        };
        let export = |picture: &str, label: &str| {
            exports
                .get(&(picture.to_string(), label.to_string()))
                .map(|file| open(file))
        };
        let render = |picture: &str, label: &str| {
            open(
                &photos_dir()
                    .join(GRADING_SWEEP_FOLDER)
                    .join(format!("{picture}_{label}.png")),
            )
        };
        let change = |bands: &[[f64; 3]], plain: &[[f64; 3]]| -> Vec<[f64; 3]> {
            bands
                .iter()
                .zip(plain)
                .map(|(band, plain)| [0, 1, 2].map(|i| band[i] - plain[i]))
                .collect()
        };
        let root_mean_square = |values: &mut dyn Iterator<Item = f64>| {
            let (sum, count) =
                values.fold((0.0, 0.0), |(sum, count), v| (sum + v * v, count + 1.0));
            (sum / count).sqrt()
        };
        let tint = |change: &[[f64; 3]]| {
            let count = change.len() as f64;
            let a = change.iter().map(|c| c[1]).sum::<f64>() / count;
            let b = change.iter().map(|c| c[2]).sum::<f64>() / count;
            (b.atan2(a).to_degrees().rem_euclid(360.0), a.hypot(b))
        };
        let band = |c: [f64; 3]| format!("{:+.1}, {:+.1}, {:+.1}", c[0], c[1], c[2]);
        let (shadow, midtone, highlight) = (3, 8, 13);

        let ramp = stem_of(GREY_RAMP);
        let lightroom_plain = ramp_bands(&export(&ramp, "plain").expect("a plain ramp export"));
        let tir_plain = ramp_bands(&render(&ramp, "plain"));
        eprintln!(
            "\nColour grading on the grey ramp, each app against its own plain ramp (ΔL*, Δa*, Δb* at bands {shadow}, {midtone}, {highlight} of {RAMP_BANDS})"
        );
        eprintln!(
            "| Step | LrC size | Miss | LrC hue | TIR hue | LrC chroma | TIR chroma | Shadows LrC | Shadows TIR | Midtones LrC | Midtones TIR | Highlights LrC | Highlights TIR |"
        );
        eprintln!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        for step in colour_grading_steps() {
            let Some(exported) = export(&ramp, &step.label) else {
                eprintln!("| {} | no export |", step.label);
                continue;
            };
            let lightroom = change(&ramp_bands(&exported), &lightroom_plain);
            let tir = change(&ramp_bands(&render(&ramp, &step.label)), &tir_plain);
            let size =
                root_mean_square(&mut lightroom.iter().map(|c| c[0].hypot(c[1]).hypot(c[2])));
            let miss = root_mean_square(
                &mut lightroom
                    .iter()
                    .zip(&tir)
                    .map(|(l, t)| (l[0] - t[0]).hypot(l[1] - t[1]).hypot(l[2] - t[2])),
            );
            let ((lightroom_hue, lightroom_chroma), (tir_hue, tir_chroma)) =
                (tint(&lightroom), tint(&tir));
            eprintln!(
                "| {} | {size:.2} | {miss:.2} | {lightroom_hue:.0}° | {tir_hue:.0}° | {lightroom_chroma:.2} | {tir_chroma:.2} | {} | {} | {} | {} | {} | {} |",
                step.label,
                band(lightroom[shadow]),
                band(tir[shadow]),
                band(lightroom[midtone]),
                band(tir[midtone]),
                band(lightroom[highlight]),
                band(tir[highlight]),
            );
        }

        let chart = stem_of(COLOUR_CHART);
        let lightroom_bw = chart_patches(&export(&chart, "bw").expect("a black-and-white export"));
        let tir_bw = chart_patches(&render(&chart, "bw"));
        let lightroom_plain =
            chart_patches(&export(&chart, "plain").expect("a plain chart export"));
        let tir_plain = chart_patches(&render(&chart, "plain"));
        let hues = CHART_HUES as usize;
        let rows = chart_rows();
        eprintln!(
            "\nBlack and white on the colour chart: ThisIsRAW's grey L* against Lightroom's (and the plain charts, for the starting point)"
        );
        eprintln!(
            "| Saturation | Value | Mean ΔL* | Worst ΔL* | at hue | Plain mean ΔL* | Plain mean ΔE |"
        );
        eprintln!("|---|---|---|---|---|---|---|");
        for (row, (saturation, value)) in rows.iter().enumerate() {
            let patches = row * hues..(row + 1) * hues;
            let differences: Vec<f64> = patches
                .clone()
                .map(|patch| tir_bw[patch][0] - lightroom_bw[patch][0])
                .collect();
            let (worst, worst_difference) = differences
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
                .map(|(column, difference)| (column, *difference))
                .unwrap();
            let plain: Vec<[f64; 3]> = patches
                .map(|patch| [0, 1, 2].map(|i| tir_plain[patch][i] - lightroom_plain[patch][i]))
                .collect();
            eprintln!(
                "| {saturation} | {value} | {:+.2} | {worst_difference:+.2} | {:.0}° | {:+.2} | {:.2} |",
                differences.iter().sum::<f64>() / hues as f64,
                chart_hue(worst as u32),
                plain.iter().map(|c| c[0]).sum::<f64>() / hues as f64,
                plain
                    .iter()
                    .map(|c| c[0].hypot(c[1]).hypot(c[2]))
                    .sum::<f64>()
                    / hues as f64,
            );
        }
        let with_hsl = chart_patches(
            &export(&chart, "bw-hsl").expect("a black-and-white export with HSL moved"),
        );
        let moved: Vec<f64> = with_hsl
            .iter()
            .zip(&lightroom_bw)
            .map(|(hsl, plain)| (hsl[0] - plain[0]).abs())
            .collect();
        eprintln!(
            "\nLightroom's black and white with HSL Luminance moved (Reds +100, Blues −100) against without: mean |ΔL*| {:.2}, worst {:.2} (near 0: HSL is ignored in black and white)",
            moved.iter().sum::<f64>() / moved.len() as f64,
            moved.iter().copied().fold(0.0, f64::max)
        );
    }

    /// CIE L* as relative luminance Y (0–1), the inverse of `srgb_to_lab`'s lightness.
    fn lightness_to_luminance(lightness: f64) -> f64 {
        let edge = 6.0f64 / 29.0;
        let f = (lightness + 16.0) / 116.0;
        if f > edge {
            f.powi(3)
        } else {
            3.0 * edge * edge * (f - 4.0 / 29.0)
        }
    }

    /// The Color Mixer bands' centre hues, red to magenta, as `HSL_RANGES` in `shader.wgsl`.
    const BW_MIX_BAND_CENTRES: [f64; 8] = [358.0, 25.0, 60.0, 115.0, 180.0, 225.0, 280.0, 330.0];

    /// Patches whose grey is this close to black or white (L*) are left out of `bw_mix_fit`,
    /// where clipping hides how far a slider moves them.
    const BW_MIX_CLIP_LIGHTNESS: f64 = 3.0;

    /// Plan item 164 phase 0 (`BW_MIXER_PLAN.md` step 5). For each B&W Mix step, how many stops
    /// it brightens or darkens each chart patch against the plain black and white, in linear
    /// light (`log2` of the luminance ratio), in Lightroom Classic's exports and, when
    /// `bw_mix_sweeps` has run, in ThisIsRAW as imported. Per step on the pure mid row
    /// (saturation 1, value 0.65): the strongest patch, its hue and the width of hues moved at
    /// least half as far. Then each slider at −100 at its Lightroom peak hue down the chart's
    /// rows (how the effect falls off for pale and dark colours), and how far ThisIsRAW's
    /// imported ±100 moves against Lightroom's (near 1 when the import matches). Last, the
    /// constants `monochrome_mix.rs` and the import's tables are fitted from. Patches near
    /// black or white are skipped. Reads the exports only; the ThisIsRAW columns need the
    /// renders (`bw_mix_sweeps`, which render each step as imported).
    /// Run: `cargo test bw_mix_fit -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the Lightroom Classic exports in images/lrc-bw-mix/exports"]
    fn bw_mix_fit() {
        let exports = lightroom_step_exports(BW_MIX_EXPORT_FOLDER, &bw_mix_sets());
        let chart = stem_of(COLOUR_CHART);
        let patches_of = |file: &Path| {
            chart_patches(
                &open_without_limits(file)
                    .unwrap_or_else(|error| panic!("{}: {error}", file.display()))
                    .to_rgb32f(),
            )
        };
        let lightroom = |label: &str| {
            let file = exports
                .get(&(chart.clone(), label.to_string()))
                .unwrap_or_else(|| panic!("no Lightroom export of {label}"));
            patches_of(file)
        };
        let render_file = |label: &str| {
            photos_dir()
                .join(BW_MIX_SWEEP_FOLDER)
                .join(format!("{chart}_{label}.png"))
        };
        let steps = black_and_white_mix_steps();
        let has_renders = steps.iter().all(|step| render_file(&step.label).exists());
        let tir = |label: &str| has_renders.then(|| patches_of(&render_file(label)));
        // Stops per patch against the plain black and white; `None` near black or white.
        let stops = |moved: &[[f64; 3]], plain: &[[f64; 3]]| -> Vec<Option<f64>> {
            moved
                .iter()
                .zip(plain)
                .map(|(moved, plain)| {
                    let usable = |lightness: f64| {
                        (BW_MIX_CLIP_LIGHTNESS..=100.0 - BW_MIX_CLIP_LIGHTNESS).contains(&lightness)
                    };
                    (usable(moved[0]) && usable(plain[0])).then(|| {
                        (lightness_to_luminance(moved[0]) / lightness_to_luminance(plain[0])).log2()
                    })
                })
                .collect()
        };
        let hues = CHART_HUES as usize;
        let rows = chart_rows();
        let mid_row = rows
            .iter()
            .position(|row| *row == (1.0, 0.65))
            .expect("the chart has a pure mid row");
        // The strongest patch of a row (its column and stops) and how many degrees of hue move
        // at least half as far.
        let peak = |row: &[Option<f64>]| -> Option<(usize, f64, f64)> {
            let (column, strongest) = row
                .iter()
                .enumerate()
                .filter_map(|(column, value)| value.map(|value| (column, value)))
                .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))?;
            let wide = row
                .iter()
                .flatten()
                .filter(|value| value.abs() >= strongest.abs() / 2.0)
                .count();
            Some((column, strongest, wide as f64 * 360.0 / hues as f64))
        };
        let describe = |found: Option<(usize, f64, f64)>| match found {
            Some((column, value, width)) => format!(
                "{value:+.2} | {:.0}° | {width:.0}°",
                chart_hue(column as u32)
            ),
            None => "– | – | –".to_string(),
        };

        let lightroom_plain = lightroom("bw");
        let lightroom_colour = lightroom("plain");
        let tir_plain = tir("bw");
        let mut lightroom_peaks: HashMap<String, usize> = HashMap::new();
        let mut ratios = Vec::new();
        eprintln!(
            "\nB&W Mix on the colour chart's pure mid row (saturation 1, value 0.65): stops against the plain black and white, the hue of the strongest patch and the width moved at least half as far{}",
            if has_renders {
                ""
            } else {
                " (no ThisIsRAW renders: run bw_mix_sweeps on the Mac)"
            }
        );
        eprintln!(
            "| Step | LrC stops | at | width | LrC clipped | TIR stops | at | width | LrC / TIR |"
        );
        eprintln!("|---|---|---|---|---|---|---|---|---|");
        let mut lightroom_stops: HashMap<String, Vec<Option<f64>>> = HashMap::new();
        let mut tir_stops: HashMap<String, Vec<Option<f64>>> = HashMap::new();
        let mut tir_all: HashMap<String, Vec<Option<f64>>> = HashMap::new();
        for step in steps.iter().filter(|step| step.label != "bw") {
            let moved = stops(&lightroom(&step.label), &lightroom_plain);
            let lightroom_peak = peak(&moved[mid_row * hues..(mid_row + 1) * hues]);
            let tir_moved = tir(&step.label)
                .zip(tir_plain.as_ref())
                .map(|(moved, plain)| stops(&moved, plain));
            let tir_peak = tir_moved
                .as_ref()
                .and_then(|moved| peak(&moved[mid_row * hues..(mid_row + 1) * hues]));
            // Compared at Lightroom's peak hue, so a different reach does not hide the strength.
            let ratio =
                lightroom_peak
                    .zip(tir_moved.as_ref())
                    .and_then(|((column, value, _), moved)| {
                        moved[mid_row * hues + column]
                            .filter(|tir| tir.abs() > 0.01)
                            .map(|tir| value / tir)
                    });
            let (slider, amount) = step.label.split_at(
                step.label
                    .find(['+', '-'])
                    .expect("a step label holds its value"),
            );
            if amount.ends_with("100") {
                ratios.extend(ratio);
            }
            // Patches the step took past black or white, so its true peak may be among them.
            let clipped = moved[mid_row * hues..(mid_row + 1) * hues]
                .iter()
                .filter(|value| value.is_none())
                .count();
            eprintln!(
                "| {} | {} | {clipped} | {} | {} |",
                step.label,
                describe(lightroom_peak),
                describe(tir_peak),
                ratio.map_or("–".to_string(), |ratio| format!("{ratio:.2}"))
            );
            if let Some(moved) = &tir_moved {
                tir_all.insert(step.label.clone(), moved.clone());
            }
            if amount == "-100" {
                if let Some((column, _, _)) = lightroom_peak {
                    lightroom_peaks.insert(slider.to_string(), column);
                }
                lightroom_stops.insert(slider.to_string(), moved);
                if let Some(moved) = tir_moved {
                    tir_stops.insert(slider.to_string(), moved);
                }
            }
        }

        eprintln!(
            "\nEach slider at −100, at its Lightroom peak hue, down the chart's rows: stops in Lightroom (ThisIsRAW)"
        );
        let header: Vec<String> = rows
            .iter()
            .map(|(saturation, value)| format!("S{saturation} V{value}"))
            .collect();
        eprintln!("| Slider | {} |", header.join(" | "));
        eprintln!("|---|{}", "---|".repeat(rows.len()));
        for step in steps.iter().filter(|step| step.label.ends_with("-100")) {
            let slider = step.label.trim_end_matches("-100");
            let Some(&column) = lightroom_peaks.get(slider) else {
                continue;
            };
            let cells: Vec<String> = (0..rows.len())
                .map(|row| {
                    let patch = row * hues + column;
                    let value = |stops: Option<&Vec<Option<f64>>>| {
                        stops
                            .and_then(|stops| stops[patch])
                            .map_or("–".to_string(), |value| format!("{value:+.2}"))
                    };
                    match tir_stops.get(slider) {
                        Some(_) => format!(
                            "{} ({})",
                            value(lightroom_stops.get(slider)),
                            value(tir_stops.get(slider))
                        ),
                        None => value(lightroom_stops.get(slider)),
                    }
                })
                .collect();
            eprintln!(
                "| {slider} at {:.0}° | {} |",
                chart_hue(column as u32),
                cells.join(" | ")
            );
            // The same patches' colourfulness in Lightroom's plain colour export (CIE C*ab), to
            // tell whether Lightroom spares pale colours by their chroma or by their hue.
            let chroma: Vec<String> = (0..rows.len())
                .map(|row| {
                    let [_, a, b] = lightroom_colour[row * hues + column];
                    format!("C* {:.0}", a.hypot(b))
                })
                .collect();
            eprintln!("| (chroma) | {} |", chroma.join(" | "));
        }

        // ThisIsRAW's own response as imported: the value each step sets on its band and the
        // stops it gives at ThisIsRAW's peak on the pure rows, dark to bright, against the
        // nominal stops of that value (net of the plain black and white's own value).
        if has_renders {
            let pure_rows: Vec<(f64, usize)> = rows
                .iter()
                .enumerate()
                .filter(|(_, (saturation, _))| *saturation == 1.0)
                .map(|(row, (_, value))| (*value, row))
                .collect();
            // The band's value the render was made with (saved beside it by `save_sweeps`).
            let band_value = |label: &str, band: &str| -> Option<f64> {
                let saved = std::fs::read_to_string(render_file(label).with_extension("json"));
                let adjustments: serde_json::Value = serde_json::from_str(&saved.ok()?).ok()?;
                Some(
                    adjustments[crate::image_processing::MONOCHROME_MIX_KEY][band]
                        .as_f64()
                        .unwrap_or(0.0),
                )
            };
            let nominal = |value: f64| {
                value / 100.0
                    * if value < 0.0 {
                        crate::monochrome_mix::DARKEN_EV
                    } else {
                        crate::monochrome_mix::LIGHTEN_EV
                    }
            };
            eprintln!(
                "\nThisIsRAW as imported: the band's value and its stops at ThisIsRAW's peak (mid row), then on the pure rows by value, against the nominal stops"
            );
            let header: Vec<String> = pure_rows
                .iter()
                .map(|(value, _)| format!("V{value}"))
                .collect();
            eprintln!("| Step | value | nominal | {} |", header.join(" | "));
            eprintln!("|---|---|---|{}", "---|".repeat(pure_rows.len()));
            let mut shares = Vec::new();
            for step in steps.iter().filter(|step| step.label != "bw") {
                let Some(moved) = tir_all.get(&step.label) else {
                    continue;
                };
                let slider = &step.label[..step.label.find(['+', '-']).expect("a value")];
                let band = format!("{slider}s");
                let (Some(value), Some(plain)) =
                    (band_value(&step.label, &band), band_value("bw", &band))
                else {
                    eprintln!(
                        "| {} | renders without their adjustments: run bw_mix_sweeps |",
                        step.label
                    );
                    continue;
                };
                let net = nominal(value) - nominal(plain);
                let Some((column, realised, _)) =
                    peak(&moved[mid_row * hues..(mid_row + 1) * hues])
                else {
                    continue;
                };
                // −50 neither clips nor runs into white, so it shows the band's own share.
                if step.label.ends_with("-50") {
                    shares.push(format!("{:.2}", realised / net));
                }
                let cells: Vec<String> = pure_rows
                    .iter()
                    .map(|(_, row)| {
                        moved[row * hues + column]
                            .map_or("–".to_string(), |stops| format!("{stops:+.2}"))
                    })
                    .collect();
                eprintln!(
                    "| {} at {:.0}° | {value:+.0} | {net:+.2} | {} |",
                    step.label,
                    chart_hue(column as u32),
                    cells.join(" | ")
                );
            }
            eprintln!(
                "BAND_PEAK_SHARES (lightroom_xmp.rs; stops given / nominal at −50) = [{}]",
                shares.join(", ")
            );
        }

        // The constants of `monochrome_mix.rs`, fitted from Lightroom's exports.
        let mid_value_rows: Vec<(f64, usize)> = rows
            .iter()
            .enumerate()
            .filter(|(_, (_, value))| *value == 0.65)
            .map(|(row, (saturation, _))| (*saturation, row))
            .collect();
        let mut exponents = Vec::new();
        let mut responses = Vec::new();
        for (_, slider) in GRAY_MIXER {
            // How fast pale colours fade out: Lightroom's change at each saturation against the
            // pure colour's, at −50 (where the pure colour does not clip), fitted as
            // saturation^k by least squares in logs.
            let moved = stops(&lightroom(&format!("{slider}-50")), &lightroom_plain);
            let (column, _, _) =
                peak(&moved[mid_row * hues..(mid_row + 1) * hues]).expect("a measurable −50 peak");
            let pure = moved[mid_row * hues + column].expect("the pure colour is measurable");
            let (mut numerator, mut denominator) = (0.0, 0.0);
            for (saturation, row) in &mid_value_rows {
                let Some(pale) = moved[row * hues + column] else {
                    continue;
                };
                let share = pale / pure;
                if *saturation < 1.0 && share > 0.003 {
                    numerator += share.ln() * saturation.ln();
                    denominator += saturation.ln().powi(2);
                }
            }
            exponents.push(format!("{:.1}", numerator / denominator));
            // Lightroom's response in stops at its peak on the pure mid row; a clipped −100
            // reads as black, ThisIsRAW's own −100.
            let at = |amount: &str| {
                let label = format!("{slider}{amount}");
                let moved = stops(&lightroom(&label), &lightroom_plain);
                let row = &moved[mid_row * hues..(mid_row + 1) * hues];
                let clipped = row.iter().any(Option::is_none);
                match peak(row) {
                    Some(_) if clipped && amount == "-100" => -crate::monochrome_mix::DARKEN_EV,
                    Some((_, value, _)) => value,
                    None => 0.0,
                }
            };
            responses.push(format!(
                "[{:.2}, {:.2}, {:.2}, {:.2}]",
                at("-100"),
                at("-50"),
                at("+50"),
                at("+100")
            ));
        }
        // The plain black and white's difference at each band's centre on the pure mid row.
        let lifts: Vec<String> = BW_MIX_BAND_CENTRES
            .iter()
            .map(|centre| {
                let column = ((centre / 10.0).round() as usize) % hues;
                let patch = mid_row * hues + column;
                match tir_plain.as_ref() {
                    Some(tir) => format!(
                        "{:.2}",
                        (lightness_to_luminance(lightroom_plain[patch][0])
                            / lightness_to_luminance(tir[patch][0]))
                        .log2()
                    ),
                    None => "–".to_string(),
                }
            })
            .collect();
        eprintln!("\nFitted for monochrome_mix.rs (bands red … magenta):");
        eprintln!("PALE_COLOUR_EXPONENTS = [{}]", exponents.join(", "));
        eprintln!(
            "LIGHTROOM_RESPONSES (stops at −100, −50, +50, +100) = [{}]",
            responses.join(", ")
        );
        eprintln!(
            "PLAIN_BLACK_AND_WHITE_LIFTS (stops LrC over TIR at the band centre; renders made with the import's lifts show what is left) = [{}]",
            lifts.join(", ")
        );

        if !ratios.is_empty() {
            ratios.sort_by(f64::total_cmp);
            let median = ratios[ratios.len() / 2];
            eprintln!(
                "\nLrC / TIR (as imported) at ±100 over {} steps: median {median:.2}, range {:.2}–{:.2} (1 = the import matches Lightroom)",
                ratios.len(),
                ratios[0],
                ratios[ratios.len() - 1],
            );
        }
    }

    /// Phase 6's steps have unique labels within their picture, and each grading step imports
    /// its Lightroom values one to one into ThisIsRAW's Colour Grading.
    #[test]
    fn grading_steps_are_unique_and_import_one_to_one() {
        for (file, steps) in grading_sets().into_iter().chain(bw_mix_sets()) {
            let mut labels: Vec<&str> = steps.iter().map(|step| step.label.as_str()).collect();
            labels.push("plain");
            let count = labels.len();
            labels.sort_unstable();
            labels.dedup();
            assert_eq!(labels.len(), count, "{file}");
        }
        let sweep = colour_grading_sweep(GREY_RAMP);
        assert_eq!(sweep.len(), colour_grading_steps().len() + 1);
        let (label, edit) = &sweep[1];
        assert_eq!(label, "shadows-h40-s50");
        assert_eq!(edit["colorGrading"]["shadows"]["hue"], 40.0);
        assert_eq!(edit["colorGrading"]["shadows"]["saturation"], 50.0);
        let (_, split) = sweep
            .iter()
            .find(|(label, _)| label == "split-balance-50")
            .unwrap();
        assert_eq!(split["colorGrading"]["balance"], -50.0);
        assert_eq!(split["colorGrading"]["highlights"]["hue"], 40.0);
    }

    /// The B&W Mix steps: plain black and white, then each slider alone at ±50 and ±100; a copy
    /// carries its step's settings where Lightroom reads them.
    #[test]
    fn bw_mix_copies_move_one_slider() {
        let steps = black_and_white_mix_steps();
        assert_eq!(steps.len(), 1 + 8 * 4);
        let step = steps
            .iter()
            .find(|step| step.label == "blue-100")
            .expect("a Blues −100 step");
        let xmp = lightroom_photo_xmp(&step.settings);
        let bytes = tiff_with_xmp(&colour_chart(), &xmp);
        assert_eq!(xmp_packet(&bytes).as_deref(), Some(xmp.trim_end()));
        let read = crate::lightroom_xmp::imported_edit(&xmp, &json!({}), false)
            .unwrap()
            .settings;
        assert_eq!(read["ConvertToGrayscale"], "True");
        assert_eq!(read["GrayMixerBlue"], "-100");
        assert_eq!(read["GrayMixerAqua"], "0");
    }

    /// The chart's patches are measured as written; a colour response reads a pure hue turn
    /// as ΔH* alone, and a hue profile finds its peak and width.
    #[test]
    fn the_colour_chart_measures_its_own_patches() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), [1.0, 0.0, 0.0]);
        assert_eq!(hsv_to_rgb(120.0, 1.0, 0.5), [0.0, 0.5, 0.0]);
        assert_eq!(hsv_to_rgb(240.0, 0.5, 1.0), [0.5, 0.5, 1.0]);
        let chart = DynamicImage::ImageRgb16(colour_chart()).to_rgb32f();
        let patches = chart_patches(&chart);
        assert_eq!(patches.len(), (CHART_HUES as usize) * chart_rows().len());
        let red = srgb_to_lab(hsv_to_rgb(0.0, 0.25, 0.35).map(|c| c as f32));
        assert!(
            patches[0]
                .iter()
                .zip(red)
                .all(|(a, b)| (a - b).abs() < 0.01)
        );

        let turned = [[50.0, 0.0, 40.0]];
        let response = colour_response(&[[50.0, 40.0, 0.0]], &turned);
        assert!(response[LIGHTNESS].abs() < 1e-9 && response[CHROMA].abs() < 1e-9);
        // A quarter turn at chroma 40: ΔH* = 2 · 40 · sin 45°.
        assert!((response[HUE] - 80.0 * std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9);

        let mut profile = vec![0.0; CHART_HUES as usize];
        profile[3] = -10.0;
        profile[2] = -6.0;
        profile[4] = -2.0;
        assert_eq!(profile_peak(&profile), (30.0, -10.0, 20.0));
    }

    /// A sweep preset moves only its slider and carries everything Lightroom needs to apply
    /// it; the import reads it back.
    #[test]
    fn sweep_presets_move_one_slider() {
        let xmp = lightroom_preset(
            "TIR colour reds-hue+25",
            "ThisIsRAW colour sweep",
            &sweep_preset_uuid(0x5001),
            &[
                ("HueAdjustmentRed", "+25".to_string()),
                ("Vibrance", "-5".to_string()),
            ],
        );
        assert!(xmp.contains("crs:UUID=\"7A1C0E5B3D2F4A6B8C9D0E1F2A3B5001\""));
        assert!(xmp.contains("<rdf:li xml:lang=\"x-default\">TIR colour reds-hue+25</rdf:li>"));
        let settings = crate::lightroom_xmp::imported_edit(&xmp, &json!({}), false)
            .unwrap()
            .settings;
        assert_eq!(settings["HueAdjustmentRed"], "+25");
        assert_eq!(settings["Vibrance"], "-5");
        assert_eq!(settings["Saturation"], "0");
        let names = colour_sweep_sliders();
        let label = sweep_label(
            Path::new("x.tif"),
            &settings,
            names
                .iter()
                .filter(|slider| slider.label != "vibrance")
                .map(|slider| (slider.label.as_str(), slider.lightroom.as_str())),
        );
        assert_eq!(label, "reds-hue+25");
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
