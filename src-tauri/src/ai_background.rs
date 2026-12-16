//! Finishes AI Denoise and Super Resolution in the background for the photos a
//! batch command (Auto Sync, Paste, presets, the AI menu commands) turned them
//! on for, when Settings → AI asks for it (Plan item 142, owner decisions in
//! `BACKGROUND_AI_PLAN.md`). Without it each photo makes its result when
//! Develop opens it, or when it is exported.
//!
//! One photo at a time: the models run one at a time anyway, and no photo
//! starts while the photo open in Develop makes its own result, so that one
//! comes first. Each photo's progress, result and thumbnail are announced as
//! the editor's are (`BaseCache::run_blocking`); the job as a whole reports
//! `ai-background-progress` and, at its end, `ai-background-finished`.

use crate::ai_base_cache::source_string;
use crate::app_state::AppState;
use crate::file_management::parse_virtual_path;
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// How often a waiting job looks whether the open photo's AI work has ended.
const EDITOR_WAIT: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Job {
    queued: VecDeque<String>,
    /// The photo being processed.
    current: Option<String>,
    done: usize,
    total: usize,
    running: bool,
    cancelled: bool,
}

impl Job {
    /// Adds the photos not queued or running yet. Returns whether a worker must start.
    fn add(&mut self, paths: Vec<String>) -> bool {
        for path in paths {
            if self.current.as_ref() != Some(&path) && !self.queued.contains(&path) {
                self.queued.push_back(path);
                self.total += 1;
            }
        }
        let start = !self.running && !self.queued.is_empty();
        self.running |= start;
        start
    }

    /// Drops the queued photos. Returns the running one, which the caller stops.
    fn cancel(&mut self) -> Option<String> {
        if !self.running {
            return None;
        }
        self.cancelled = true;
        self.queued.clear();
        self.current.clone()
    }

    fn progress(&self) -> JobProgress {
        JobProgress {
            done: self.done,
            total: self.total,
            cancelled: self.cancelled,
        }
    }
}

static JOB: Mutex<Job> = Mutex::new(Job {
    queued: VecDeque::new(),
    current: None,
    done: 0,
    total: 0,
    running: false,
    cancelled: false,
});

fn job() -> MutexGuard<'static, Job> {
    JOB.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
struct JobProgress {
    done: usize,
    total: usize,
    cancelled: bool,
}

/// Whether `after` asks for an AI result that `before` did not: a batch
/// command turned it on.
pub fn turns_on_ai_result(before: &Value, after: &Value) -> bool {
    (crate::ai_denoise::is_enabled(after) && !crate::ai_denoise::is_enabled(before))
        || (crate::ai_upscale::is_enabled(after) && !crate::ai_upscale::is_enabled(before))
}

/// Makes the AI results of `paths`, which a batch command turned on
/// (`turns_on_ai_result`), when Settings → AI asks for it.
pub fn queue(app_handle: &AppHandle, paths: Vec<String>) {
    let is_on = crate::app_settings::settings_snapshot(app_handle)
        .ok()
        .and_then(|settings| settings.finish_ai_in_background)
        .unwrap_or(false);
    if !is_on || paths.is_empty() {
        return;
    }
    let (start, progress) = {
        let mut job = job();
        (job.add(paths), job.progress())
    };
    let _ = app_handle.emit("ai-background-progress", progress);
    if start {
        let app_handle = app_handle.clone();
        std::thread::spawn(move || run(&app_handle));
    }
}

/// Stops the job: the queued photos are dropped and the running one stops
/// before its next tile.
#[tauri::command]
pub fn cancel_background_ai() {
    if let Some(path) = job().cancel() {
        crate::ai_denoise::cancel_ai_denoise(path.clone());
        crate::ai_upscale::cancel_ai_upscale(path);
    }
}

fn run(app_handle: &AppHandle) {
    loop {
        let path = {
            let mut job = job();
            let Some(path) = job.queued.pop_front() else {
                let progress = job.progress();
                *job = Job::default();
                drop(job);
                let _ = app_handle.emit("ai-background-finished", progress);
                return;
            };
            job.current = Some(path.clone());
            path
        };
        wait_for_editor();
        if !job().cancelled
            && let Err(error) = finish_photo(app_handle, &path)
        {
            log::warn!("Background AI results failed for {}: {}", path, error);
        }
        let progress = {
            let mut job = job();
            job.current = None;
            job.done += 1;
            job.progress()
        };
        let _ = app_handle.emit("ai-background-progress", progress);
    }
}

/// Waits while the photo open in Develop makes its own AI result, so it comes
/// first. The job's own results are all made before it gets here.
fn wait_for_editor() {
    while (crate::ai_denoise::is_generating() || crate::ai_upscale::is_generating())
        && !job().cancelled
    {
        std::thread::sleep(EDITOR_WAIT);
    }
}

/// Makes the results `path`'s edit asks for, unless Develop has it open
/// (the editor makes them) or the edit no longer asks for any.
fn finish_photo(app_handle: &AppHandle, path: &str) -> Result<(), String> {
    let source = source_string(path);
    let open_source = app_handle
        .state::<AppState>()
        .original_image
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|image| source_string(&image.path));
    if open_source.as_deref() == Some(source.as_str()) {
        return Ok(());
    }
    let adjustments = crate::sidecar_store::read(path).adjustments;
    let denoise = crate::ai_denoise::is_enabled(&adjustments);
    let upscale = crate::ai_upscale::is_enabled(&adjustments);
    if !denoise && !upscale {
        return Ok(());
    }
    let settings = crate::app_settings::settings_snapshot(app_handle)?;
    let (source_path, _) = parse_virtual_path(path);
    let base = crate::export_processing::load_export_source(
        source_path.to_string_lossy().as_ref(),
        &settings,
    )?;
    if job().cancelled
        || (denoise && !crate::ai_denoise::generate_in_background(app_handle, &base, path))
    {
        return Ok(());
    }
    if upscale {
        crate::ai_upscale::generate_in_background(app_handle, &base, path, &adjustments);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Job, turns_on_ai_result};
    use serde_json::json;

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn only_a_result_turned_on_queues_the_photo() {
        let off = json!({});
        let denoise = json!({ "aiDenoiseEnabled": true });
        let upscale = json!({ "aiUpscaleEnabled": true });
        assert!(turns_on_ai_result(&off, &denoise));
        assert!(turns_on_ai_result(&off, &upscale));
        assert!(turns_on_ai_result(
            &denoise,
            &json!({ "aiDenoiseEnabled": true, "aiUpscaleEnabled": true })
        ));
        assert!(!turns_on_ai_result(&denoise, &denoise));
        assert!(!turns_on_ai_result(&denoise, &off));
        assert!(!turns_on_ai_result(&off, &off));
    }

    #[test]
    fn a_photo_is_queued_once_and_one_worker_starts() {
        let mut job = Job::default();
        assert!(job.add(paths(&["a", "b", "a"])));
        assert_eq!((job.queued.len(), job.total), (2, 2));

        job.current = job.queued.pop_front();
        assert!(
            !job.add(paths(&["a", "b", "c"])),
            "the running worker takes them"
        );
        assert_eq!(job.queued, paths(&["b", "c"]));
        assert_eq!(job.total, 3);
        assert!(
            !Job::default().add(Vec::new()),
            "nothing to do starts no worker"
        );
    }

    #[test]
    fn cancelling_drops_the_queue_and_names_the_running_photo() {
        let mut job = Job::default();
        assert_eq!(job.cancel(), None, "no job, nothing to cancel");
        assert!(!job.cancelled);

        job.add(paths(&["a", "b", "c"]));
        job.current = job.queued.pop_front();
        assert_eq!(job.cancel().as_deref(), Some("a"));
        assert!(job.cancelled && job.queued.is_empty());
    }
}
