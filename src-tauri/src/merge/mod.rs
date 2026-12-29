//! Photo Merge (Plan item 108): upstream's `merge/` backend (`19c99d4c`), one session per
//! merge kind. Ported a kind per step; `fork_compat` maps what it takes from upstream modules
//! the fork does not have.

pub mod align;
pub mod blending;
pub mod burst;
pub mod dng;
pub mod features;
pub mod flow;
pub mod focus;
pub mod fork_compat;
pub mod fork_preview;
#[cfg(test)]
mod fork_tests;
pub mod hdr;
pub mod homography;
pub mod matching;
pub mod noise;
pub mod output;
pub mod panorama;
pub mod raster;
pub mod source;

use crate::app_settings::{AppSettings, load_settings};
use crate::app_state::AppState;
use crate::gpu_processing::get_or_init_gpu_context;
use crate::image_processing::GpuContext;
use crate::memory_budget::MemoryBudget;
use output::{MergeOutput, MergePreview, save_output};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use source::{SourceLoader, source_paths};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};

/// The preview's long side the dialog may ask for, in device pixels: the fork sizes it to the
/// dialog's preview area (owner 2026-12-28), where upstream fixes it at 1600 px.
const PREVIEW_SIZE_RANGE: (usize, usize) = (1024, 4096);

pub trait MergeSession: Send {
    /// `max_dimension`: the preview's longest side at most, within `PREVIEW_SIZE_RANGE`.
    fn preview(&mut self, settings: &Value, max_dimension: usize) -> Result<MergePreview, String>;
    fn render(&mut self, settings: &Value, context: &MergeContext) -> Result<MergeOutput, String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MergeKind {
    Panorama,
    Hdr,
    FocusStack,
    BurstDenoise,
    LongExposure,
}

pub const CANCELLED: &str = "The merge was cancelled.";

pub struct MergeContext<'a> {
    pub settings: &'a AppSettings,
    pub memory_budget: &'a Arc<MemoryBudget>,
    pub progress: &'a (dyn Fn(String) + Sync),
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
    /// The app's GPU, for optical flow and Smooth Motion; `None` when it failed to start (fork:
    /// upstream fetches a global context).
    pub gpu: Option<&'a GpuContext>,
}

impl MergeContext<'_> {
    pub fn loader(&self, linear_raw: bool) -> SourceLoader<'_> {
        SourceLoader::new(
            self.settings,
            self.memory_budget,
            linear_raw,
            self.cancelled,
        )
    }

    pub fn report(&self, message: impl Into<String>) {
        let message = message.into();
        log::info!("merge: {}", message);
        (self.progress)(message);
    }
}

pub fn parse_settings<T: DeserializeOwned>(settings: &Value) -> Result<T, String> {
    serde_json::from_value(settings.clone()).map_err(|e| format!("Invalid merge settings: {}", e))
}

fn preview_dimension(preview_size: usize) -> usize {
    preview_size.clamp(PREVIEW_SIZE_RANGE.0, PREVIEW_SIZE_RANGE.1)
}

/// `preview_dimension` sizes the previews of kinds that make theirs while building (all but the
/// panorama, which renders each at the size `preview` asks).
fn build_session(
    kind: MergeKind,
    paths: &[String],
    context: &MergeContext,
    preview_dimension: usize,
) -> Result<Box<dyn MergeSession>, String> {
    Ok(match kind {
        MergeKind::Panorama => Box::new(panorama::build_session(paths, context)?),
        MergeKind::Hdr => Box::new(hdr::build_session(paths, context, preview_dimension)?),
        MergeKind::FocusStack => Box::new(focus::build_session(paths, context, preview_dimension)?),
        MergeKind::BurstDenoise => Box::new(burst::build_session(
            burst::Mode::Denoise,
            paths,
            context,
            preview_dimension,
        )?),
        MergeKind::LongExposure => Box::new(burst::build_session(
            burst::Mode::LongExposure,
            paths,
            context,
            preview_dimension,
        )?),
    })
}

/// The app's GPU context, started if it has not been; `None` (logged) when it fails.
fn gpu_context(state: &tauri::State<AppState>, app_handle: &AppHandle) -> Option<GpuContext> {
    get_or_init_gpu_context(state, app_handle)
        .map_err(|e| log::warn!("merge: no GPU: {}", e))
        .ok()
}

#[tauri::command]
pub async fn start_merge(
    kind: MergeKind,
    paths: Vec<String>,
    settings: Value,
    preview_size: usize,
    app_handle: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<MergePreview, String> {
    if paths.len() < 2 {
        return Err("Please select at least two images.".to_string());
    }
    let generation = state.merge_generation.fetch_add(1, Ordering::SeqCst) + 1;
    *state.merge_session.lock().unwrap() = None;
    let slot = state.merge_session.clone();
    let current_generation = state.merge_generation.clone();
    let memory_budget = state.memory_budget.clone();
    let gpu = gpu_context(&state, &app_handle);
    let paths = source_paths(&paths);

    tokio::task::spawn_blocking(move || {
        let app_settings = load_settings(app_handle.clone()).unwrap_or_default();
        let progress = |message: String| {
            let _ = app_handle.emit("merge-progress", message);
        };
        let cancelled = || current_generation.load(Ordering::SeqCst) != generation;
        let context = MergeContext {
            settings: &app_settings,
            memory_budget: &memory_budget,
            progress: &progress,
            cancelled: &cancelled,
            gpu: gpu.as_ref(),
        };
        let start = std::time::Instant::now();
        let dimension = preview_dimension(preview_size);
        let mut session = build_session(kind, &paths, &context, dimension)?;
        context.report("Creating preview...");
        let preview = session.preview(&settings, dimension)?;
        log::info!(
            "{:?} merge of {} images took {:.2?}",
            kind,
            paths.len(),
            start.elapsed()
        );
        let mut guard = slot.lock().unwrap();
        if cancelled() {
            return Err(CANCELLED.to_string());
        }
        *guard = Some(session);
        Ok(preview)
    })
    .await
    .map_err(|e| format!("Merge task failed: {}", e))?
}

#[tauri::command]
pub async fn update_merge_preview(
    settings: Value,
    preview_size: usize,
    state: tauri::State<'_, AppState>,
) -> Result<MergePreview, String> {
    let slot = state.merge_session.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = slot.lock().unwrap();
        let session = guard
            .as_mut()
            .ok_or("The merge is no longer available. Please run it again.")?;
        session.preview(&settings, preview_dimension(preview_size))
    })
    .await
    .map_err(|e| format!("Merge preview task failed: {}", e))?
}

#[tauri::command]
pub async fn save_merge(
    settings: Value,
    app_handle: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let slot = state.merge_session.clone();
    let current_generation = state.merge_generation.clone();
    let generation = current_generation.load(Ordering::SeqCst);
    let memory_budget = state.memory_budget.clone();
    let mut session = slot.lock().unwrap().take().ok_or_else(|| {
        "No merged image found in memory to save. It might have already been saved.".to_string()
    })?;
    let gpu = gpu_context(&state, &app_handle);

    tokio::task::spawn_blocking(move || {
        let app_settings = load_settings(app_handle.clone()).unwrap_or_default();
        let progress = |message: String| {
            let _ = app_handle.emit("merge-progress", message);
        };
        let cancelled = || current_generation.load(Ordering::SeqCst) != generation;
        let context = MergeContext {
            settings: &app_settings,
            memory_budget: &memory_budget,
            progress: &progress,
            cancelled: &cancelled,
            gpu: gpu.as_ref(),
        };
        let start = std::time::Instant::now();
        match session.render(&settings, &context) {
            Ok(output) => {
                drop(session);
                context.report("Saving...");
                let path = save_output(output, &app_settings);
                log::info!("Full resolution merge saved in {:.2?}", start.elapsed());
                path
            }
            Err(e) => {
                if !cancelled() {
                    *slot.lock().unwrap() = Some(session);
                }
                Err(e)
            }
        }
    })
    .await
    .map_err(|e| format!("Merge save task failed: {}", e))?
}

#[tauri::command]
pub async fn discard_merge(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.merge_generation.fetch_add(1, Ordering::SeqCst);
    let session = state.merge_session.lock().unwrap().take();
    drop(session);
    Ok(())
}
