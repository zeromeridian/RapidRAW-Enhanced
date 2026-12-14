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
                probe: None,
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
        pad_limit_sweep, tone_sweep,
    };
    use image::codecs::jpeg::JpegEncoder;
    use image::imageops::FilterType;
    use image::{GenericImageView, GrayImage, RgbImage};
    use serde_json::json;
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

    fn luma(pixel: &image::Rgb<u8>) -> f64 {
        let [r, g, b] = pixel.0.map(f64::from);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// How far `edited` moved from `plain` in each of `TONE_BANDS`: the share of pixels in the
    /// band and their mean luma change in levels (`None` for an empty band).
    fn tone_response(plain: &RgbImage, edited: &RgbImage) -> [(f64, Option<f64>); 5] {
        let (mut counts, mut sums) = ([0u64; 5], [0f64; 5]);
        for (before, after) in plain.pixels().zip(edited.pixels()) {
            let level = luma(before);
            let band = TONE_BANDS
                .iter()
                .position(|(_, upper)| level <= f64::from(*upper) + 0.5)
                .unwrap_or(TONE_BANDS.len() - 1);
            counts[band] += 1;
            sums[band] += luma(after) - level;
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

    /// Item 19b's phase (c): compares what each swept slider does in ThisIsRAW
    /// (`images/tone-sweeps/`, from `tone_slider_sweeps`) and in Lightroom Classic
    /// (`images/tone-sweeps-lrc/`, the same file names), each against its own plain picture,
    /// so the apps' different base renderings drop out. Prints a table per photo, skipping
    /// settings with no Lightroom Classic export; needs no GPU.
    /// Run: `cargo test tone_sweep_responses -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the tone sweeps and the Lightroom Classic exports in images/"]
    fn tone_sweep_responses() {
        let path = |folder: &str, stem: &str, label: &str| {
            photos_dir()
                .join(folder)
                .join(format!("{stem}_{label}.jpg"))
        };
        let open = |folder: &str, stem: &str, label: &str| {
            let file = path(folder, stem, label);
            image::open(&file)
                .unwrap_or_else(|error| panic!("{}: {error}", file.display()))
                .to_rgb8()
        };
        let cell = |change: Option<f64>| change.map_or("–".to_string(), |c| format!("{c:+.1}"));
        let bands: Vec<_> = TONE_BANDS.iter().map(|(name, _)| *name).collect();

        for name in TONE_SWEEP_PHOTOS {
            let stem = Path::new(name).file_stem().unwrap().to_string_lossy();
            let plains = [
                ("TIR", open("tone-sweeps", &stem, "plain")),
                ("LrC", open("tone-sweeps-lrc", &stem, "plain")),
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
                if !path("tone-sweeps-lrc", &stem, &label).exists() {
                    continue;
                }
                for ((app, plain), folder) in plains.iter().zip(["tone-sweeps", "tone-sweeps-lrc"])
                {
                    let edited = open(folder, &stem, &label);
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
