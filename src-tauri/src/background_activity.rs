//! The Library's background tasks in one ordered list (Plan item 177): what runs, waits or was
//! cancelled, with its progress, and which task's turn it is.
//!
//! The work itself stays with the workers that always did it (the thumbnail and metadata workers,
//! the library index scan, AI tagging). They report here and ask `may_run` before each photo, so
//! one heavy task runs at a time, in the order of `TaskKind`. Thumbnails requested on screen are
//! no task: they always come first. Every change is sent to the app as `background-activity`.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::AppState;

const BACKGROUND_ACTIVITY_EVENT: &str = "background-activity";

/// A task's progress is sent at most this often; a task that starts, ends or changes its status
/// is sent at once.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// The background tasks, the one that comes first at the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskKind {
    /// Ratings, tags and edited marks of a large folder. The Library filters by them, so this
    /// never waits, and as it may itself wait for a cloud download, nothing waits for it.
    PhotoInfo,
    /// Thumbnails rendered again after an edit was written to many photos.
    EditThumbnails,
    /// The open folder's missing thumbnails.
    FolderThumbnails,
    /// Refresh Folders' thumbnails.
    RefreshThumbnails,
    /// The library index scan (keywords and smart albums).
    KeywordScan,
    AiTagging,
}

impl TaskKind {
    const ALL: [Self; 6] = [
        Self::PhotoInfo,
        Self::EditThumbnails,
        Self::FolderThumbnails,
        Self::RefreshThumbnails,
        Self::KeywordScan,
        Self::AiTagging,
    ];

    /// Photo info and thumbnails after edits cannot be cancelled: the Library would stay outdated
    /// (owner 2026-12-30).
    fn can_cancel(self) -> bool {
        !matches!(self, Self::PhotoInfo | Self::EditThumbnails)
    }

    /// Whether this task and the others do their photos in turn.
    fn takes_turns(self) -> bool {
        self != Self::PhotoInfo
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Progress {
    current: usize,
    total: usize,
}

/// A task's active part and the part set aside by Cancel, which Restart takes up again. Both can
/// exist: new work of the same kind starts while an earlier part stays cancelled.
#[derive(Clone, Copy, Default)]
struct Task {
    active: Option<Progress>,
    cancelled: Option<Progress>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum TaskStatus {
    Waiting,
    Running,
    Cancelled,
}

/// A task as the activity list shows it; `total` is 0 until the task knows its photos.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskReport {
    kind: TaskKind,
    status: TaskStatus,
    current: usize,
    total: usize,
    can_cancel: bool,
}

#[derive(Default)]
pub struct Tasks([Task; TaskKind::ALL.len()]);

impl Tasks {
    fn task(&mut self, kind: TaskKind) -> &mut Task {
        &mut self.0[kind as usize]
    }

    /// Adds `count` photos to the task, starting it if needed.
    pub fn start(&mut self, kind: TaskKind, count: usize) {
        self.task(kind).active.get_or_insert_default().total += count;
    }

    pub fn set_progress(&mut self, kind: TaskKind, current: usize, total: usize) {
        self.task(kind).active = Some(Progress { current, total });
    }

    /// Counts a finished photo, also one that was still being done when the task was cancelled.
    pub fn advance(&mut self, kind: TaskKind) {
        let task = self.task(kind);
        if let Some(progress) = task.active.as_mut().or(task.cancelled.as_mut()) {
            progress.current += 1;
        }
    }

    /// Takes `count` photos that will not be done off the task.
    pub fn drop_photos(&mut self, kind: TaskKind, count: usize) {
        if let Some(progress) = &mut self.task(kind).active {
            progress.total = progress.total.saturating_sub(count);
        }
    }

    /// Ends the active part; a cancelled part stays.
    pub fn finish(&mut self, kind: TaskKind) {
        self.task(kind).active = None;
    }

    /// Sets the active part aside.
    pub fn cancel(&mut self, kind: TaskKind) {
        let task = self.task(kind);
        if let Some(active) = task.active.take() {
            let cancelled = task.cancelled.get_or_insert_default();
            cancelled.current += active.current;
            cancelled.total += active.total;
        }
    }

    /// Makes `count` cancelled photos active again.
    pub fn resume(&mut self, kind: TaskKind, count: usize) {
        if let Some(cancelled) = &mut self.task(kind).cancelled {
            cancelled.total = cancelled.total.saturating_sub(count);
        }
        self.start(kind, count);
    }

    /// Drops the cancelled part, once nothing of it is left to restart.
    pub fn forget_cancelled(&mut self, kind: TaskKind) {
        self.task(kind).cancelled = None;
    }

    /// Drops the task altogether.
    pub fn clear(&mut self, kind: TaskKind) {
        *self.task(kind) = Task::default();
    }

    fn is_active(&self, kind: TaskKind) -> bool {
        self.0[kind as usize].active.is_some()
    }

    /// Whether no task that comes before `kind` is active.
    fn may_run(&self, kind: TaskKind) -> bool {
        !kind.takes_turns()
            || !TaskKind::ALL[..kind as usize]
                .iter()
                .any(|&earlier| earlier.takes_turns() && self.is_active(earlier))
    }

    fn reports(&self) -> Vec<TaskReport> {
        TaskKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let task = &self.0[kind as usize];
                let (progress, status) = match (task.active, task.cancelled) {
                    (Some(active), _) if self.may_run(kind) => (active, TaskStatus::Running),
                    (Some(active), _) => (active, TaskStatus::Waiting),
                    (None, Some(cancelled)) => (cancelled, TaskStatus::Cancelled),
                    (None, None) => return None,
                };
                Some(TaskReport {
                    kind,
                    status,
                    current: progress.current.min(progress.total),
                    total: progress.total,
                    can_cancel: kind.can_cancel(),
                })
            })
            .collect()
    }
}

#[derive(Default)]
struct Inner {
    tasks: Tasks,
    sent: Vec<TaskReport>,
    sent_at: Option<Instant>,
}

/// The one place that knows the background tasks. Callers may hold their queue's lock, so no
/// queue may be locked inside `update`.
#[derive(Default)]
pub struct BackgroundActivity(Mutex<Inner>);

impl BackgroundActivity {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes the tasks and tells the app.
    pub fn update(&self, app_handle: &AppHandle, change: impl FnOnce(&mut Tasks)) {
        let mut inner = self.inner();
        change(&mut inner.tasks);
        let reports = inner.tasks.reports();
        if is_worth_sending(
            &inner.sent,
            &reports,
            inner.sent_at.map(|sent_at| sent_at.elapsed()),
        ) {
            let _ = app_handle.emit(BACKGROUND_ACTIVITY_EVENT, &reports);
            inner.sent = reports;
            inner.sent_at = Some(Instant::now());
        }
    }

    /// Whether `kind` may do its next photo: no task that comes before it is active.
    pub fn may_run(&self, kind: TaskKind) -> bool {
        self.inner().tasks.may_run(kind)
    }
}

/// Whether the app should hear of `next`, `since_sent` after it was sent `sent`.
fn is_worth_sending(
    sent: &[TaskReport],
    next: &[TaskReport],
    since_sent: Option<Duration>,
) -> bool {
    let is_same_tasks = sent.len() == next.len()
        && sent
            .iter()
            .zip(next)
            .all(|(sent, next)| (sent.kind, sent.status) == (next.kind, next.status));
    if is_same_tasks {
        sent != next && since_sent.is_none_or(|since| since >= PROGRESS_INTERVAL)
    } else {
        true
    }
}

/// The background tasks now, for an app window that has not heard an event yet.
#[tauri::command]
pub fn get_background_activity(app_handle: AppHandle) -> Vec<TaskReport> {
    let state = app_handle.state::<AppState>();
    state.background_activity.inner().tasks.reports()
}

/// Stops a task after the photo it is at. What it finished stays; the rest waits for Restart or
/// until its folder is opened again (owner 2026-12-30).
#[tauri::command]
pub fn cancel_background_task(kind: TaskKind, app_handle: AppHandle) {
    match kind {
        TaskKind::PhotoInfo | TaskKind::EditThumbnails => {}
        TaskKind::FolderThumbnails => crate::file_management::cancel_folder_fill(&app_handle),
        TaskKind::RefreshThumbnails => crate::file_management::cancel_refreshes(&app_handle),
        TaskKind::KeywordScan => crate::keyword_index::cancel_scan(&app_handle),
        TaskKind::AiTagging => crate::tagging::cancel_ai_tagging(&app_handle),
    }
}

/// Does the rest of a cancelled task.
#[tauri::command]
pub async fn restart_background_task(kind: TaskKind, app_handle: AppHandle) -> Result<(), String> {
    match kind {
        TaskKind::PhotoInfo | TaskKind::EditThumbnails => Ok(()),
        TaskKind::FolderThumbnails => crate::file_management::restart_folder_fill(&app_handle),
        TaskKind::RefreshThumbnails => {
            crate::file_management::restart_refreshes(&app_handle);
            Ok(())
        }
        TaskKind::KeywordScan => {
            crate::keyword_index::restart_scan(&app_handle);
            Ok(())
        }
        TaskKind::AiTagging => crate::tagging::restart_ai_tagging(app_handle).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(tasks: &Tasks, kind: TaskKind) -> Option<(TaskStatus, usize, usize)> {
        tasks
            .reports()
            .into_iter()
            .find(|report| report.kind == kind)
            .map(|report| (report.status, report.current, report.total))
    }

    #[test]
    fn kinds_are_listed_in_their_order() {
        for (index, kind) in TaskKind::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, index);
        }
    }

    #[test]
    fn one_heavy_task_runs_at_a_time_in_order() {
        let mut tasks = Tasks::default();
        tasks.start(TaskKind::AiTagging, 3);
        assert!(tasks.may_run(TaskKind::AiTagging));

        tasks.start(TaskKind::FolderThumbnails, 2);
        assert!(!tasks.may_run(TaskKind::AiTagging));
        assert!(!tasks.may_run(TaskKind::KeywordScan));
        assert!(tasks.may_run(TaskKind::FolderThumbnails));
        assert_eq!(
            report(&tasks, TaskKind::AiTagging),
            Some((TaskStatus::Waiting, 0, 3))
        );

        tasks.cancel(TaskKind::FolderThumbnails);
        assert!(
            tasks.may_run(TaskKind::AiTagging),
            "a cancelled task holds nothing up"
        );
        tasks.resume(TaskKind::FolderThumbnails, 2);
        assert!(!tasks.may_run(TaskKind::AiTagging));
        tasks.finish(TaskKind::FolderThumbnails);
        assert!(tasks.may_run(TaskKind::AiTagging));
    }

    #[test]
    fn photo_info_neither_waits_nor_holds_anything_up() {
        let mut tasks = Tasks::default();
        tasks.start(TaskKind::EditThumbnails, 1);
        tasks.start(TaskKind::PhotoInfo, 1);
        assert!(tasks.may_run(TaskKind::PhotoInfo));
        assert!(tasks.may_run(TaskKind::EditThumbnails));
    }

    #[test]
    fn a_cancelled_task_keeps_its_progress_and_restarts_with_the_rest() {
        let kind = TaskKind::RefreshThumbnails;
        let mut tasks = Tasks::default();
        tasks.start(kind, 10);
        tasks.advance(kind);
        tasks.cancel(kind);
        // The photo being rendered at the time still counts.
        tasks.advance(kind);
        assert_eq!(report(&tasks, kind), Some((TaskStatus::Cancelled, 2, 10)));

        // New work of the same kind runs while the cancelled part waits.
        tasks.start(kind, 1);
        assert_eq!(report(&tasks, kind), Some((TaskStatus::Running, 0, 1)));
        tasks.finish(kind);
        assert_eq!(report(&tasks, kind), Some((TaskStatus::Cancelled, 2, 10)));

        tasks.resume(kind, 8);
        tasks.forget_cancelled(kind);
        assert_eq!(report(&tasks, kind), Some((TaskStatus::Running, 0, 8)));
        tasks.finish(kind);
        assert_eq!(report(&tasks, kind), None);
    }

    #[test]
    fn cancelling_a_task_that_does_not_run_lists_nothing() {
        let mut tasks = Tasks::default();
        tasks.cancel(TaskKind::KeywordScan);
        assert!(tasks.reports().is_empty());
    }

    #[test]
    fn progress_is_sent_now_and_then_but_a_new_status_at_once() {
        let mut tasks = Tasks::default();
        tasks.start(TaskKind::KeywordScan, 5);
        let started = tasks.reports();
        assert!(is_worth_sending(&[], &started, Some(Duration::ZERO)));
        assert!(!is_worth_sending(
            &started,
            &started,
            Some(PROGRESS_INTERVAL)
        ));

        tasks.advance(TaskKind::KeywordScan);
        let advanced = tasks.reports();
        assert!(!is_worth_sending(&started, &advanced, Some(Duration::ZERO)));
        assert!(is_worth_sending(
            &started,
            &advanced,
            Some(PROGRESS_INTERVAL)
        ));

        tasks.cancel(TaskKind::KeywordScan);
        assert!(is_worth_sending(
            &advanced,
            &tasks.reports(),
            Some(Duration::ZERO)
        ));
    }
}
