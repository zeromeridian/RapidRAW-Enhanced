//! Plan item 115 (b): the engine benchmark. Times the reference edits (`reference_edits.rs`) on
//! the owner's photos through the same code the app runs, and prints one table to compare
//! before and after an engine change (owner's rule: more than 5 % slower needs the owner's OK).
//!
//! Run on the Mac, from `src-tauri`:
//! `cargo test engine_benchmark -- --ignored --nocapture`
//! With `THISISRAW_MODELS_DIR` set to the app's AI models folder (Settings), it also times the
//! Foreground and Depth models; without it those columns show `n/a`.

use std::path::PathBuf;
use std::time::Instant;

use image::{DynamicImage, GenericImageView};

use crate::image_processing::{RenderOutputPrecision, downscale_f32_image};
use crate::reference_edits::{Photo, REFERENCE_EDITS, Size};
use crate::reference_renders::{ReferenceRenderer, scene};

/// The folder of the app's AI models; unset, the AI columns are skipped.
const MODELS_VAR: &str = "THISISRAW_MODELS_DIR";
/// Timed runs per measurement; the median is reported.
const RUNS: usize = 3;
/// Re-renders of an unchanged preview, standing for slider changes: the photo stays on the
/// GPU and the shader work does not depend on a slider's value.
const PREVIEW_CHANGES: usize = 5;

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(f64::NAN)
}

/// Seconds `work` takes, and its result.
fn timed<T>(work: impl FnOnce() -> T) -> (T, f64) {
    let started = Instant::now();
    let result = work();
    (result, started.elapsed().as_secs_f64())
}

fn size_of(image: &DynamicImage) -> Size {
    let (width, height) = image.dimensions();
    Size { width, height }
}

/// The process's memory. On macOS the physical footprint and its peak, which on Apple Silicon
/// include the GPU's allocations (unified memory; Activity Monitor's "Memory"); elsewhere the
/// resident size, which leaves out a separate GPU's memory, with the peak of the samples taken.
struct MemoryProbe {
    #[cfg(not(target_os = "macos"))]
    system: sysinfo::System,
    #[cfg(not(target_os = "macos"))]
    peak: u64,
}

impl MemoryProbe {
    fn new() -> Self {
        Self {
            #[cfg(not(target_os = "macos"))]
            system: sysinfo::System::new(),
            #[cfg(not(target_os = "macos"))]
            peak: 0,
        }
    }

    /// What the column is called on this platform.
    fn label() -> &'static str {
        if cfg!(target_os = "macos") {
            "physical footprint (includes GPU memory on Apple Silicon)"
        } else {
            "resident memory (sampled; excludes a separate GPU's memory)"
        }
    }

    /// The current and peak bytes.
    #[cfg(target_os = "macos")]
    fn sample(&mut self) -> (u64, u64) {
        let mut info = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
        // SAFETY: `proc_pid_rusage` fills a `rusage_info_v4` for `RUSAGE_INFO_V4` and returns
        // 0 on success; the buffer is only read after that.
        let status = unsafe {
            libc::proc_pid_rusage(
                std::process::id() as libc::c_int,
                libc::RUSAGE_INFO_V4,
                info.as_mut_ptr().cast(),
            )
        };
        if status != 0 {
            return (0, 0);
        }
        // SAFETY: filled by the successful call above.
        let info = unsafe { info.assume_init() };
        (info.ri_phys_footprint, info.ri_lifetime_max_phys_footprint)
    }

    #[cfg(not(target_os = "macos"))]
    fn sample(&mut self) -> (u64, u64) {
        let Ok(pid) = sysinfo::get_current_pid() else {
            return (0, self.peak);
        };
        self.system
            .refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        let current = self.system.process(pid).map_or(0, |p| p.memory());
        self.peak = self.peak.max(current);
        (current, self.peak)
    }
}

/// The Foreground and Depth models from `THISISRAW_MODELS_DIR`, loaded as the app loads them.
struct AiTimer {
    models: crate::ai_processing::AiModels,
}

impl AiTimer {
    fn from_env(settings: &crate::app_settings::AppSettings) -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os(MODELS_VAR)?);
        // As start-up does (`lib.rs`), unless the caller points elsewhere.
        if std::env::var_os("ORT_DYLIB_PATH").is_none() {
            let library = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join(crate::ORT_LIBRARY_NAME);
            // SAFETY: set once, before any thread of this test reads the environment.
            unsafe { std::env::set_var("ORT_DYLIB_PATH", library) };
        }
        crate::ai_processing::init_onnx_runtime("AI");
        Some(Self {
            models: crate::ai_processing::AiModels::new(dir, settings.ai_gpu_acceleration),
        })
    }

    /// Seconds for a Foreground and a Depth mask of `image`.
    fn time(&self, image: &DynamicImage) -> Result<(f64, f64), String> {
        let foreground = self.models.birefnet().map_err(|e| e.to_string())?;
        let depth = self.models.depth_anything().map_err(|e| e.to_string())?;
        let (result, foreground_s) =
            timed(|| crate::ai_processing::run_birefnet_model(image, &foreground));
        result.map_err(|e| e.to_string())?;
        let (result, depth_s) =
            timed(|| crate::ai_processing::run_depth_anything_model(image, &depth));
        result.map_err(|e| e.to_string())?;
        Ok((foreground_s, depth_s))
    }
}

/// One table row; times in seconds, `None` where not measured.
struct Row {
    name: &'static str,
    megapixels: f64,
    decode: Option<f64>,
    export: f64,
    preview_first: f64,
    preview_change: f64,
    thumbnail: Option<f64>,
    ai: Option<(f64, f64)>,
}

fn seconds(value: Option<f64>) -> String {
    value.map_or("n/a".into(), |s| format!("{s:.3}"))
}

fn millis(value: f64) -> String {
    format!("{:.1}", value * 1000.0)
}

fn print_table(rows: &[Row], peak_bytes: u64, ai_note: &str) {
    println!();
    println!(
        "Engine benchmark (Plan item 115), edit set v{}, median of {RUNS} runs",
        crate::reference_edits::EDIT_SET_VERSION
    );
    println!();
    println!(
        "| Edit | MP | Decode s | Export render s | Preview first s | Per change ms | Thumbnail s | Foreground AI s | Depth AI s |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    for row in rows {
        println!(
            "| {} | {:.1} | {} | {:.3} | {:.3} | {} | {} | {} | {} |",
            row.name,
            row.megapixels,
            seconds(row.decode),
            row.export,
            row.preview_first,
            millis(row.preview_change),
            seconds(row.thumbnail),
            seconds(row.ai.map(|(f, _)| f)),
            seconds(row.ai.map(|(_, d)| d)),
        );
    }
    let total = |pick: fn(&Row) -> f64| rows.iter().map(pick).sum::<f64>();
    println!(
        "| **Total** | | | {:.3} | {:.3} | {} | | | |",
        total(|r| r.export),
        total(|r| r.preview_first),
        millis(total(|r| r.preview_change)),
    );
    println!();
    println!(
        "Peak memory: {:.0} MB, {}.",
        peak_bytes as f64 / 1_048_576.0,
        MemoryProbe::label()
    );
    println!("AI: {ai_note}");
    println!(
        "Decode: export's decode. Export render: full size, the photo uploaded again each run. Preview: \
         the default preview size, first render then unchanged re-renders (slider changes). \
         Thumbnail: fast decode, shrink and render at the default thumbnail size."
    );
}

/// Times every reference edit (Plan item 115 (b)); prints a table for `HANDOFF.md`.
#[test]
#[ignore = "needs the owner's photos in images/ and a GPU (HANDOFF.md)"]
fn engine_benchmark() {
    let renderer = ReferenceRenderer::new().expect("the benchmark needs a GPU");
    let settings = renderer.settings().clone();
    let preview_dim = settings.editor_preview_resolution.unwrap_or(1920);
    let thumbnail_dim = settings.thumbnail_resolution.unwrap_or(720);
    let photos_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../images");
    let mut memory = MemoryProbe::new();

    // Warm up once: shader compilation and the first model sessions are not part of any row.
    let warm = scene(640, 427);
    let (ai, ai_note) = match AiTimer::from_env(&settings) {
        None => (
            None,
            format!("not timed (set {MODELS_VAR} to the app's AI models folder)"),
        ),
        Some(ai) => match ai.time(&warm) {
            Ok(_) => {
                // As the app does: ONNX Runtime must not abort the process at exit. Registered
                // after the first run, which is when it registers its own clean-up, so this
                // one (exit handlers run newest first) marks the shutdown before it aborts.
                crate::register_exit_handler();
                (
                    Some(ai),
                    format!("models from {MODELS_VAR}, first use of each model excluded"),
                )
            }
            Err(error) => (None, format!("not timed: {error}")),
        },
    };
    let warm_edit = (REFERENCE_EDITS[0].adjustments)(size_of(&warm));
    renderer
        .render(
            "warm-up.tif",
            &warm,
            &warm_edit,
            RenderOutputPrecision::EightBit,
        )
        .unwrap();

    // Each stage builds its edit for its own image size, so shapes and masks fit.
    let mut rows = Vec::new();
    for edit in &REFERENCE_EDITS {
        let (path, decoded, decode) = match edit.photo {
            Photo::File(name) => {
                let path = photos_dir.join(name).to_string_lossy().into_owned();
                // One decoded copy alive at a time, as in the app, so the peak memory is the
                // engine's and not this loop's.
                let mut times: Vec<f64> = (1..RUNS)
                    .map(|_| timed(|| drop(renderer.load(&path).unwrap())).1)
                    .collect();
                let (decoded, last) = timed(|| renderer.load(&path).unwrap());
                times.push(last);
                (path, decoded, Some(median(times)))
            }
            Photo::Scene(width, height) => (
                "synthetic-scene.tif".to_string(),
                scene(width, height),
                None,
            ),
        };
        let render_edit = |image: &DynamicImage| {
            let adjustments = (edit.adjustments)(size_of(image));
            renderer
                .render(&path, image, &adjustments, RenderOutputPrecision::EightBit)
                .unwrap()
        };
        memory.sample();

        let export = median(
            (0..RUNS)
                .map(|_| {
                    renderer.forget_sources();
                    timed(|| render_edit(&decoded)).1
                })
                .collect(),
        );
        memory.sample();

        let preview = downscale_f32_image(&decoded, preview_dim, preview_dim);
        renderer.forget_sources();
        let preview_first = timed(|| render_edit(&preview)).1;
        let preview_change = median(
            (0..PREVIEW_CHANGES)
                .map(|_| timed(|| render_edit(&preview)).1)
                .collect(),
        );
        memory.sample();

        let thumbnail = match edit.photo {
            Photo::File(_) => {
                let bytes = std::fs::read(&path).unwrap();
                let empty_edit = serde_json::Value::Null;
                Some(median(
                    (0..RUNS)
                        .map(|_| {
                            renderer.forget_sources();
                            timed(|| {
                                let fast = crate::image_loader::load_and_composite(
                                    &bytes,
                                    &path,
                                    &empty_edit,
                                    true,
                                    &settings,
                                    None,
                                )
                                .unwrap();
                                let small =
                                    downscale_f32_image(&fast, thumbnail_dim, thumbnail_dim);
                                render_edit(&small)
                            })
                            .1
                        })
                        .collect(),
                ))
            }
            Photo::Scene(..) => None,
        };
        memory.sample();

        let ai_times = ai.as_ref().and_then(|ai| {
            ai.time(&decoded)
                .inspect_err(|error| eprintln!("{}: AI not timed: {error}", edit.name))
                .ok()
        });
        memory.sample();

        let (width, height) = decoded.dimensions();
        rows.push(Row {
            name: edit.name,
            megapixels: width as f64 * height as f64 / 1e6,
            decode,
            export,
            preview_first,
            preview_change,
            thumbnail,
            ai: ai_times,
        });
    }

    let (_, peak) = memory.sample();
    print_table(&rows, peak, &ai_note);
}
