//! LUT Studio, the module that builds and edits LUTs from `.lutproj` projects (Plan item
//! 140, `docs/LUT_STUDIO_PLAN.md`), on the core crates in `crates/lut_studio/`.
//!
//! Each `#[tauri::command]` is a thin wrapper around a plain function below, which the tests
//! exercise; adapted from Huebend's `src-tauri/src/commands.rs` (`SOURCE.md`). ThisIsRAW asks
//! for file paths in the UI, keeps Open Recent in its UI state and exports into its own LUT
//! folder, so Huebend's dialog, recent-file and other-tool commands are left out here.
//!
//! Errors cross the IPC boundary as strings the UI can show as they are.

mod base;
mod decomposing;
mod matching;
mod points;
mod preview;
pub mod quit;
mod range;
pub(crate) mod render;
#[cfg(test)]
mod reopen;
mod words;

use crate::AppState;
use crate::blocking_command::run_blocking;
use crate::lut_processing::{forget_lut, get_luts_dir, lut_group_dir};
use base::BaseCache;
use project::Project;
use render::{CACHED_REFERENCES, CACHED_RENDERS, RenderCache};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

pub const PROJECT_EXT: &str = "lutproj";
pub const CUBE_EXT: &str = "cube";

/// What LUT Studio keeps between commands: base cubes by hash, recent preview and reference
/// renders, and the running match's stop flag.
#[derive(Default)]
pub struct LutStudioState {
    bases: BaseCache,
    renders: RenderCache<CACHED_RENDERS>,
    references: RenderCache<CACHED_REFERENCES>,
    match_stop: Mutex<Arc<AtomicBool>>,
}

impl LutStudioState {
    /// A new match's stop flag; a match still running is stopped, as its result is not wanted.
    fn start_match(&self) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        let previous = std::mem::replace(&mut *self.match_stop.lock().unwrap(), Arc::clone(&stop));
        previous.store(true, Ordering::Relaxed);
        stop
    }
}

/// A project as opened from disk.
#[derive(Debug, Serialize)]
pub struct Opened {
    pub path: String,
    pub project: Project,
    /// Top-level keys this version does not understand; kept on save.
    pub unknown_keys: Vec<String>,
}

/// Result of exporting into the LUT folder.
#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ExportOutcome {
    /// The cube and its project were written.
    Exported { path: String, warnings: Vec<String> },
    /// A LUT of that name is already in the group; nothing was written.
    Exists { path: String },
}

/// `path` with `ext` added unless it already ends in it (case-insensitive).
pub fn with_extension(path: PathBuf, ext: &str) -> PathBuf {
    let has = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext));
    if has {
        path
    } else {
        let mut s = path.into_os_string();
        s.push(".");
        s.push(ext);
        PathBuf::from(s)
    }
}

/// Opens a project: file paths become absolute, and an embedded base cube moves into the
/// cache (`base::hold_embedded`).
pub fn load(path: &Path, cache: &BaseCache) -> Result<Opened, String> {
    let mut project = Project::load(path).map_err(|e| e.to_string())?;
    preview::absolute_paths(&mut project, path);
    base::hold_embedded(&mut project, cache)?;
    Ok(Opened {
        path: path.display().to_string(),
        unknown_keys: project
            .unknown_keys()
            .iter()
            .map(|k| k.to_string())
            .collect(),
        project,
    })
}

/// Saves with file paths made relative to the project's folder and an embedded base cube's
/// data put back.
pub fn save(path: &Path, project: &Project, cache: &BaseCache) -> Result<(), String> {
    let mut stored = project.clone();
    base::restore_embedded(&mut stored, cache)?;
    preview::relative_paths(&mut stored, path);
    stored.save(path).map_err(|e| e.to_string())
}

/// The project's `.cube` text. A file base is read and its hash checked.
pub fn export_text(project: &Project, cache: &BaseCache) -> Result<String, String> {
    let base = base::for_export(project, cache)?;
    engine::export_cube_with_base(project, base).map_err(|e| e.to_string())
}

/// Exports the project's cube to `path` (atomically) and returns the validator's warnings.
pub fn export_to(path: &Path, project: &Project, cache: &BaseCache) -> Result<Vec<String>, String> {
    let text = export_text(project, cache)?;
    let warnings = cube_io::validate_cube(&text).warnings;
    project::write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(warnings)
}

/// Exports the cube as `<name>.cube` into `group` of the LUT folder (`luts_dir` itself when
/// `group` is empty), with the project saved beside it under the same stem, so the LUT can be
/// opened again for editing. An existing LUT of that name is replaced only with `overwrite`.
pub fn export_lut(
    luts_dir: &Path,
    project: &Project,
    name: &str,
    group: &str,
    overwrite: bool,
    cache: &BaseCache,
) -> Result<ExportOutcome, String> {
    let stem = crate::naming::clean_file_stem(name);
    if stem.is_empty() || stem.starts_with('.') {
        return Err(format!("'{name}' cannot be a LUT name"));
    }
    let dir = lut_group_dir(luts_dir, group)?;
    let cube_path = dir.join(format!("{stem}.{CUBE_EXT}"));
    if cube_path.exists() && !overwrite {
        return Ok(ExportOutcome::Exists {
            path: cube_path.display().to_string(),
        });
    }
    let warnings = export_to(&cube_path, project, cache)?;
    save(&dir.join(format!("{stem}.{PROJECT_EXT}")), project, cache)?;
    Ok(ExportOutcome::Exported {
        path: cube_path.display().to_string(),
        warnings,
    })
}

/// The project saved beside an exported cube (`<stem>.lutproj`, as `export_lut` writes it), if
/// there is one.
pub fn sibling_project(cube_path: &Path) -> Option<PathBuf> {
    let path = cube_path.with_extension(PROJECT_EXT);
    path.is_file().then_some(path)
}

/// Every param's default, per layer type, so the UI can show untouched controls without its
/// own copy of the defaults.
pub fn layer_defaults() -> Value {
    use project::layer::{GradeParams, TirRecipeParams};
    serde_json::json!({
        project::layer::TIR_RECIPE: TirRecipeParams::default(),
        project::layer::GRADE: GradeParams::default(),
    })
}

#[tauri::command]
pub fn lut_studio_new_project(name: String) -> Project {
    Project::new(&name)
}

#[tauri::command]
pub async fn lut_studio_open_project(
    app_handle: AppHandle,
    path: String,
) -> Result<Opened, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        load(Path::new(&path), &state.bases)
    })
    .await
}

/// Saves to `path` (`.lutproj` added when missing) and returns the path saved to.
#[tauri::command]
pub async fn lut_studio_save_project(
    app_handle: AppHandle,
    project: Project,
    path: String,
) -> Result<String, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        let path = with_extension(PathBuf::from(path), PROJECT_EXT);
        save(&path, &project, &state.bases)?;
        Ok(path.display().to_string())
    })
    .await
}

#[tauri::command]
pub async fn lut_studio_export_lut(
    app_handle: AppHandle,
    project: Project,
    name: String,
    group: String,
    overwrite: bool,
) -> Result<ExportOutcome, String> {
    run_blocking(move || {
        let data_dir = app_handle
            .path()
            .app_data_dir()
            .map_err(|e| e.to_string())?;
        let luts_dir = get_luts_dir(&data_dir).map_err(|e| e.to_string())?;
        let state = app_handle.state::<LutStudioState>();
        let outcome = export_lut(&luts_dir, &project, &name, &group, overwrite, &state.bases)?;
        if let ExportOutcome::Exported { path, .. } = &outcome {
            // A replaced LUT must not render from its old contents (previews, applying it again).
            forget_lut(&app_handle.state::<AppState>().lut_cache, Path::new(path));
        }
        Ok(outcome)
    })
    .await
}

/// The look baked to a `size³` lattice for the preview (binary, see `preview::bake`).
#[tauri::command]
pub async fn lut_studio_bake(
    app_handle: AppHandle,
    project: Project,
    size: usize,
) -> Result<Response, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        let base = base::for_preview(&project, &state.bases)?;
        preview::bake(&project, base, size).map(Response::new)
    })
    .await
}

/// "Show where it applies": `layer_id`'s tone range as a `size³` mask lattice (`range::bake_range`).
#[tauri::command]
pub async fn lut_studio_bake_range(
    app_handle: AppHandle,
    project: Project,
    layer_id: String,
    size: usize,
) -> Result<Response, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        let base = base::for_preview(&project, &state.bases)?;
        range::bake_range(&project, base, &layer_id, size).map(Response::new)
    })
    .await
}

/// Pick colour: the colour of `pixels` (RGB triplets, 0–1, around the clicked spot of a preview
/// photo) as layer `layer_id` sees it (`points::pick`).
#[tauri::command]
pub async fn lut_studio_point_pick(
    app_handle: AppHandle,
    project: Project,
    layer_id: String,
    pixels: Vec<f32>,
) -> Result<points::Picked, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        let base = base::for_preview(&project, &state.bases)?;
        points::pick(&project, base, &layer_id, &pixels)
    })
    .await
}

/// Swatches and reach for each point of a points layer.
#[tauri::command]
pub fn lut_studio_point_info(
    project: Project,
    layer_id: String,
) -> Result<Vec<points::PointView>, String> {
    points::describe(&project, &layer_id)
}

/// "Show area": the look with what point `index` leaves alone dimmed, as a `size³` lattice.
#[tauri::command]
pub async fn lut_studio_bake_area(
    app_handle: AppHandle,
    project: Project,
    layer_id: String,
    index: usize,
    size: usize,
) -> Result<Response, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        let base = base::for_preview(&project, &state.bases)?;
        points::bake_area(&project, base, &layer_id, index, size).map(Response::new)
    })
    .await
}

/// The banding check Export runs before writing the cube; a file base must be there and
/// unchanged.
#[tauri::command]
pub async fn lut_studio_banding_check(
    app_handle: AppHandle,
    project: Project,
) -> Result<points::BandingView, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        let base = base::for_export(&project, &state.bases)?;
        points::banding(&project, base)
    })
    .await
}

/// "Check accuracy": test colours and what the exported cube gives for them (binary, see
/// `preview::check_targets`).
#[tauri::command]
pub async fn lut_studio_check_targets(
    app_handle: AppHandle,
    project: Project,
) -> Result<Response, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        let base = base::for_export(&project, &state.bases)?;
        preview::check_targets(&project, base).map(Response::new)
    })
    .await
}

/// Colour names, as codes the UI words.
#[tauri::command]
pub fn lut_studio_colour_names(colours: Vec<[u8; 3]>) -> Vec<words::ColourName> {
    colours.into_iter().map(words::colour_name8).collect()
}

/// The built-in test chart as a preview photo (binary, see `render::test_chart`).
#[tauri::command]
pub fn lut_studio_test_chart() -> Response {
    Response::new(render::test_chart())
}

/// A tone range's weight at 51 lightness steps, for drawing its curve.
#[tauri::command]
pub fn lut_studio_range_curve(range: [f64; 4]) -> Result<Vec<f64>, String> {
    range::curve(range)
}

/// Samples of a tone curve through `points` (0..255), 0..1 in and out, for drawing it exactly as
/// the engine applies it.
#[tauri::command]
pub fn lut_studio_curve_samples(points: Vec<[f64; 2]>, count: usize) -> Result<Vec<f64>, String> {
    engine::swatch::curve_samples(&points, count.min(1024))
}

/// CSS colours around the Grade wheels' OKLab hue ring, hue 0 first.
#[tauri::command]
pub fn lut_studio_wheel_ring(count: usize) -> Vec<String> {
    engine::swatch::wheel_ring(count.clamp(3, 360))
        .iter()
        .map(|c| {
            let [r, g, b] = c.map(|v| (v * 255.0).round() as u8);
            format!("#{r:02x}{g:02x}{b:02x}")
        })
        .collect()
}

/// Whether the project's base cube is there and unchanged, with its size and title.
#[tauri::command]
pub async fn lut_studio_base_status(
    app_handle: AppHandle,
    project: Project,
) -> Result<base::BaseStatus, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        Ok(base::status(&project, &state.bases))
    })
    .await
}

/// Reads a `.cube` file for use as the base (linked, with its hash), keeping its lattice in the
/// cache.
#[tauri::command]
pub async fn lut_studio_read_base_cube(
    app_handle: AppHandle,
    path: String,
) -> Result<base::ImportedBase, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        base::read_file(Path::new(&path), &state.bases)
    })
    .await
}

/// Edit in LUT Studio: the project beside a LUT in the LUT folder, if it has one.
#[tauri::command]
pub fn lut_studio_sibling_project(cube_path: String) -> Option<String> {
    sibling_project(Path::new(&cube_path)).map(|path| path.display().to_string())
}

/// Turns the base cube into a Grade and its leftover (`decomposing::run`); a file base must be
/// there and unchanged.
#[tauri::command]
pub async fn lut_studio_decompose_base(
    app_handle: AppHandle,
    project: Project,
) -> Result<decomposing::DecomposeView, String> {
    run_blocking(move || {
        let state = app_handle.state::<LutStudioState>();
        let base = base::for_export(&project, &state.bases)?;
        decomposing::run(&project, base)
    })
    .await
}

#[tauri::command]
pub fn lut_studio_layer_defaults() -> Value {
    layer_defaults()
}

/// A preview photo through its edit up to the LUT stage (binary, see `render::render_photo`).
/// `active_adjustments` is Develop's unsaved edit when `path` is the photo open there.
#[tauri::command]
pub async fn lut_studio_render_photo(
    app_handle: AppHandle,
    path: String,
    active_adjustments: Option<Value>,
) -> Result<Response, String> {
    run_blocking(move || {
        let app_state = app_handle.state::<AppState>();
        let state = app_handle.state::<LutStudioState>();
        let bytes = render::render_photo(
            &app_handle,
            &app_state,
            &state.renders,
            &path,
            active_adjustments,
        )?;
        Ok(Response::new(bytes.as_ref().clone()))
    })
    .await
}

/// A reference still finished with its whole look (binary, see `render::render_reference`): the
/// tile shows exactly what a match measures.
#[tauri::command]
pub async fn lut_studio_render_reference(
    app_handle: AppHandle,
    path: String,
) -> Result<Response, String> {
    run_blocking(move || {
        let app_state = app_handle.state::<AppState>();
        let state = app_handle.state::<LutStudioState>();
        let bytes = render::render_reference(&app_handle, &app_state, &state.references, &path)?;
        Ok(Response::new(bytes.as_ref().clone()))
    })
    .await
}

/// The project's preview photos as the LUT reads them (`(width, height, colours)`), each through
/// its saved edit, or `active_adjustments` for `active_path` (the photo open in Develop). Photos
/// that fail to render are left out; `None` once `stop` is set.
fn preview_photos(
    app_handle: &AppHandle,
    project: &Project,
    active_path: Option<&str>,
    active_adjustments: Option<&Value>,
    stop: &AtomicBool,
) -> Option<Vec<(u32, u32, Vec<engine::Rgb>)>> {
    let app_state = app_handle.state::<AppState>();
    let state = app_handle.state::<LutStudioState>();
    let mut photos = Vec::new();
    for path in &project.preview.images {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let active = active_adjustments.filter(|_| active_path == Some(path.as_str()));
        match render::render_photo(
            app_handle,
            &app_state,
            &state.renders,
            path,
            active.cloned(),
        ) {
            Ok(bytes) => photos.push(render::rgb_pixels(&bytes)),
            Err(err) => log::warn!("LUT Studio match: {path} left out: {err}"),
        }
    }
    Some(photos)
}

/// Matches a reference group (`matching::match_group`): its stills finished with their looks,
/// the preview photos through the current layers. Starting a match stops one still running.
#[tauri::command]
pub async fn lut_studio_match_references(
    app_handle: AppHandle,
    project: Project,
    group: String,
    lock_tone: bool,
    active_path: Option<String>,
    active_adjustments: Option<Value>,
) -> Result<matching::MatchOutcome, String> {
    let stop = app_handle.state::<LutStudioState>().start_match();
    run_blocking(move || {
        let app_state = app_handle.state::<AppState>();
        let state = app_handle.state::<LutStudioState>();
        let mut stills = Vec::new();
        for path in matching::paths_in(&project, &group) {
            if stop.load(Ordering::Relaxed) {
                return Ok(matching::MatchOutcome::Stopped);
            }
            let rendered =
                render::render_reference(&app_handle, &app_state, &state.references, &path);
            stills.push(matching::Still {
                name: Path::new(&path)
                    .file_name()
                    .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned()),
                pixels: rendered
                    .inspect_err(|err| log::warn!("LUT Studio match: {path} skipped: {err}"))
                    .ok()
                    .map(|bytes| render::rgb_pixels(&bytes).2),
            });
        }
        let Some(photos) = preview_photos(
            &app_handle,
            &project,
            active_path.as_deref(),
            active_adjustments.as_ref(),
            &stop,
        ) else {
            return Ok(matching::MatchOutcome::Stopped);
        };
        let base = base::for_preview(&project, &state.bases)?;
        let photos: Vec<_> = photos.into_iter().map(|(_, _, pixels)| pixels).collect();
        matching::match_group(&project, base, &group, lock_tone, stills, &photos, &|| {
            stop.load(Ordering::Relaxed)
        })
    })
    .await
}

/// Stops the running match, if any; it ends as `Stopped`.
#[tauri::command]
pub fn lut_studio_cancel_match(app_handle: AppHandle) {
    let state = app_handle.state::<LutStudioState>();
    state
        .match_stop
        .lock()
        .unwrap()
        .store(true, Ordering::Relaxed);
}

/// The before/after strip for a suggestion (binary, see `matching::strip`).
#[tauri::command]
pub async fn lut_studio_match_strip(
    app_handle: AppHandle,
    project: Project,
    params: Value,
    active_path: Option<String>,
    active_adjustments: Option<Value>,
) -> Result<Response, String> {
    run_blocking(move || {
        let photos = preview_photos(
            &app_handle,
            &project,
            active_path.as_deref(),
            active_adjustments.as_ref(),
            &AtomicBool::new(false),
        )
        .unwrap_or_default();
        let state = app_handle.state::<LutStudioState>();
        let base = base::for_preview(&project, &state.bases)?;
        matching::strip(&project, base, &params, &photos).map(Response::new)
    })
    .await
}
