use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use image::DynamicImage;
use serde::{Deserialize, Serialize};
use sysinfo::Disks;
use tokio::sync::Mutex as TokioMutex;
use wgpu::{Texture, TextureView};

use crate::ai_processing::AiState;
use crate::background_activity::{BackgroundActivity, TaskKind};
use crate::cache_utils::{DecodedImageCache, PreparedPreviews, WarpedImageCache};
use crate::gpu_processing::GpuProcessor;
use crate::image_processing::GpuContext;
use crate::launch_request::ExternalEditSession;
use crate::lut_processing::LutCache;

/// The main window's frame as `window_state.json` keeps it: the normal (windowed) size and
/// position, also while the window is maximized or full screen, plus those two states.
#[derive(Clone, Serialize, Deserialize)]
pub struct WindowState {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub maximized: bool,
    pub fullscreen: bool,
}

#[derive(Clone)]
pub struct LoadedImage {
    pub path: String,
    pub image: Arc<DynamicImage>,
    pub is_raw: bool,
}

/// The editor preview before its GPU stages (`lib::prepare_preview_source`): the patched image
/// shrunk for upload, and the warp, working size, effects and frame the GPU applies to it.
#[derive(Clone)]
pub struct PreviewSource {
    pub image: Arc<DynamicImage>,
    pub id: u64,
    pub warp: Option<crate::image_processing::GeometryParams>,
    pub working_fit: Option<(u32, u32)>,
    pub effects: crate::render_source::Effects,
    pub frame: crate::render_source::Frame,
    /// Preview pixels per photo pixel, for the framed (not fitted) preview.
    pub scale: f32,
    pub unscaled_crop_offset: (f32, f32),
}

impl PreviewSource {
    pub fn render_source(&self) -> crate::render_source::RenderSource<'_> {
        crate::render_source::RenderSource::new(&self.image, self.id, self.frame.clone())
            .with_warp(self.warp)
            .with_working_fit(self.working_fit)
            .with_effects(self.effects.clone())
    }
}

/// A thumbnail's patched photo, shrunk for upload (`file_management::generate_thumbnail_data`);
/// the warp, effects and frame run on it on the GPU.
#[derive(Clone)]
pub struct ThumbnailBase {
    /// `cache_utils::calculate_patch_hash` of the edit it was made for.
    pub hash: u64,
    pub image: DynamicImage,
    /// Its pixels per photo pixel (the crop's units).
    pub scale: f32,
    /// Not shrunk: no larger base exists.
    pub is_full_size: bool,
}

#[derive(Clone)]
pub struct CachedPreview {
    pub preview: PreviewSource,
    pub transform_hash: u64,
    pub preview_dim: u32,
}

pub struct GpuImageCache {
    pub texture: Texture,
    pub texture_view: TextureView,
    pub width: u32,
    pub height: u32,
    /// `RenderSource::key` of the image and stages this texture holds.
    pub source_key: u64,
    /// Unique per upload, so a processor can tell whether its cached blurs are of this
    /// texture (see `gpu_processing::BlurCacheKey`).
    pub generation: u64,
}

pub struct GpuProcessorState {
    pub processor: GpuProcessor,
    pub width: u32,
    pub height: u32,
}

/// The GPU state of one kind of render: a processor (with its cached blurs) and the sources
/// uploaded for it, most recently used first. Thumbnails have their own, so updating one does
/// not evict the editor's source and blurs.
#[derive(Default)]
pub struct GpuLane {
    pub processor: Mutex<Option<GpuProcessorState>>,
    pub sources: Mutex<Vec<GpuImageCache>>,
}

impl GpuLane {
    pub fn clear_sources(&self) {
        self.sources
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

pub struct PreviewJob {
    pub adjustments: serde_json::Value,
    pub is_interactive: bool,
    /// Shrinks an interactive frame further (0–1), e.g. while a mask shape is dragged.
    pub interactive_scale: Option<f32>,
    pub target_resolution: Option<u32>,
    pub roi: Option<(f32, f32, f32, f32)>,
    pub compute_analytics: bool,
    pub compute_waveform: bool,
    pub active_waveform_channel: Option<String>,
    pub responder: tokio::sync::oneshot::Sender<Vec<u8>>,
}

/// Crop's uncropped preview of `loaded_image`, the photo open when it was requested.
pub struct UncroppedPreviewJob {
    pub adjustments: serde_json::Value,
    pub loaded_image: LoadedImage,
    pub context: GpuContext,
}

pub struct AnalyticsJob {
    pub path: String,
    pub image: Arc<DynamicImage>,
    pub compute_waveform: bool,
    pub active_waveform_channel: Option<String>,
    /// The image carries the clipping-warning overlay (see `HistogramData`).
    pub clipping_overlay: bool,
}

pub struct AnalyticsConfig {
    pub path: String,
    pub compute_waveform: bool,
    pub active_waveform_channel: Option<String>,
    pub clipping_overlay: bool,
    pub sender: Sender<AnalyticsJob>,
}

pub struct ThumbnailProgressTracker {
    pub total: usize,
    pub completed: usize,
}

/// One photo of a folder fill: its path, the context generation it was queued for (it publishes
/// only while that folder is open) and the scan that queued it (it counts only toward that
/// scan's progress).
pub struct FolderJob {
    pub path: String,
    pub context_generation: usize,
    pub scan_generation: usize,
}

/// The open folder's missing thumbnails, made in the background behind on-screen requests
/// (Plan item 159), and their progress.
#[derive(Default)]
pub struct FolderFill {
    /// The open folder's photos as last sent, in the order to make them; Restart checks them again.
    pub paths: Arc<[String]>,
    /// The context generation `paths` were sent in.
    pub context_generation: usize,
    /// Cancelled in the activity list: nothing is made until Restart or another folder.
    pub is_cancelled: bool,
    /// In the grid's order (path order on a rotational disk).
    pub queue: VecDeque<FolderJob>,
    /// Workers rendering a folder job now.
    pub busy: usize,
    /// Bumped by every new list and folder change; a running miss scan stops.
    pub scan_generation: usize,
    /// The miss scan is still adding jobs, so the fill is not finished yet.
    pub scanning: bool,
    pub completed: usize,
    pub total: usize,
}

impl FolderFill {
    /// Drops the queued jobs and the progress and stops the running scan; jobs being rendered
    /// finish without counting.
    pub fn stop(&mut self) {
        self.queue.clear();
        self.scan_generation += 1;
        self.scanning = false;
        self.completed = 0;
        self.total = 0;
    }

    /// Stops the fill and forgets its photos: another folder was opened.
    pub fn reset(&mut self) {
        self.stop();
        self.paths = Arc::default();
        self.is_cancelled = false;
    }

    /// Whether every job of the current scan is done and the scan has ended.
    pub fn is_finished(&self) -> bool {
        !self.scanning && self.completed >= self.total
    }
}

/// Refresh Folders' thumbnails, rendered again even when they are up to date.
#[derive(Default)]
pub struct RefreshQueue {
    /// The next one is last.
    pub waiting: VecDeque<String>,
    /// Set aside by Cancel in the activity list, in the same order.
    pub cancelled: Vec<String>,
}

impl RefreshQueue {
    /// Queues the cancelled photos that `is_wanted` again, ahead of the others; returns how many.
    pub fn resume(&mut self, is_wanted: impl Fn(&String) -> bool) -> usize {
        let (wanted, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.cancelled)
            .into_iter()
            .partition(is_wanted);
        self.cancelled = rest;
        let count = wanted.len();
        self.waiting.extend(wanted);
        count
    }
}

/// Thumbnails to render again after an edit was written to many photos.
#[derive(Default)]
pub struct EditRefreshes {
    /// The photos not taken by a thread yet, with their live-update generation; the newest
    /// request is last.
    pub queue: Vec<(String, usize)>,
    /// Photos queued or being rendered.
    pub unfinished: usize,
}

pub struct ThumbnailManager {
    /// Missing thumbnails requested by the currently visible Library/filmstrip.
    pub queue: Mutex<VecDeque<String>>,
    /// The open folder's missing thumbnails (Plan item 159). Locked after `queue` when both are.
    pub folder_fill: Mutex<FolderFill>,
    /// Low-priority work created only by an explicit folder refresh.
    pub refresh_queue: Mutex<RefreshQueue>,
    pub cvar: Condvar,
    pub processing_now: Mutex<HashSet<String>>,
    active_context: Mutex<Option<String>>,
    active_context_generation: AtomicUsize,
    active_paths: Mutex<HashSet<String>>,
    pub rotational_disk: AtomicBool,
    pub io_gate: Mutex<()>,
    live_update_generation: AtomicUsize,
    latest_live_update: Mutex<HashMap<String, usize>>,
    pub edit_refreshes: Mutex<EditRefreshes>,
}

impl ThumbnailManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(VecDeque::new()),
            folder_fill: Mutex::new(FolderFill::default()),
            refresh_queue: Mutex::default(),
            cvar: Condvar::new(),
            processing_now: Mutex::new(HashSet::new()),
            active_context: Mutex::new(None),
            active_context_generation: AtomicUsize::new(0),
            active_paths: Mutex::new(HashSet::new()),
            rotational_disk: AtomicBool::new(false),
            io_gate: Mutex::new(()),
            live_update_generation: AtomicUsize::new(0),
            latest_live_update: Mutex::new(HashMap::new()),
            edit_refreshes: Mutex::default(),
        })
    }

    pub fn begin_live_update(&self, path: &str) -> usize {
        let generation = self
            .live_update_generation
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        self.latest_live_update
            .lock()
            .unwrap()
            .insert(path.to_string(), generation);
        generation
    }

    pub fn activate_context(&self, context_id: String) -> bool {
        let mut active_context = self.active_context.lock().unwrap();
        if active_context.as_deref() == Some(context_id.as_str()) {
            return false;
        }

        *active_context = Some(context_id);
        self.active_context_generation
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let mut queue = self.queue.lock().unwrap();
        queue.clear();
        // The previous folder's fill is dropped (owner decision 4, Plan item 159).
        self.folder_fill.lock().unwrap().reset();
        drop(queue);
        self.active_paths.lock().unwrap().clear();
        true
    }

    pub fn register_active_paths(&self, paths: impl Iterator<Item = String>) {
        self.active_paths.lock().unwrap().extend(paths);
    }

    /// Whether thumbnails requested on screen are still waiting for a worker.
    pub fn has_on_screen_requests(&self) -> bool {
        !self.queue.lock().unwrap().is_empty()
    }

    pub fn is_active_path(&self, path: &str) -> bool {
        self.active_paths.lock().unwrap().contains(path)
    }

    pub fn foreground_generation(&self) -> usize {
        self.active_context_generation
            .load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn is_current_foreground_generation(&self, generation: usize) -> bool {
        self.foreground_generation() == generation
    }

    pub fn is_latest_live_update(&self, path: &str, generation: usize) -> bool {
        self.latest_live_update.lock().unwrap().get(path).copied() == Some(generation)
    }

    pub fn finish_live_update(&self, path: &str, generation: usize) {
        let mut latest = self.latest_live_update.lock().unwrap();
        if latest.get(path).copied() == Some(generation) {
            latest.remove(path);
        }
    }
}

pub struct PendingMetadata {
    pub virtual_path: String,
    pub image_path: PathBuf,
    pub sidecar_path: PathBuf,
}

pub struct MetadataManager {
    pub queue: Mutex<VecDeque<PendingMetadata>>,
    pub cvar: Condvar,
    pub pending: Mutex<HashSet<PathBuf>>,
}

impl MetadataManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(VecDeque::new()),
            cvar: Condvar::new(),
            pending: Mutex::new(HashSet::new()),
        })
    }
}

pub struct AppState {
    /// The settings as last loaded or saved, or why they could not be loaded; see
    /// `app_settings::settings_snapshot`.
    pub settings: Mutex<Option<Result<Arc<crate::app_settings::AppSettings>, String>>>,
    /// Fair (FIFO) turn for file commands; see `blocking_command::run_in_file_order`.
    pub file_command_order: TokioMutex<()>,
    pub window_setup_complete: AtomicBool,
    pub gpu_crash_flag_path: Mutex<Option<PathBuf>>,
    pub original_image: Mutex<Option<LoadedImage>>,
    pub cached_preview: Mutex<Option<CachedPreview>>,
    /// The Before photo's preview source, while Compare or Show Original shows it.
    pub cached_original_preview: Mutex<Option<CachedPreview>>,
    pub gpu_context: Mutex<Option<GpuContext>>,
    /// The editor's renders and everything else but thumbnails (exports, previews).
    pub editor_gpu: GpuLane,
    /// Library and filmstrip thumbnails (`generate_thumbnail_data`).
    pub thumbnail_gpu: GpuLane,
    pub ai_state: Mutex<Option<AiState>>,
    pub ai_init_lock: TokioMutex<()>,
    pub export_task_token: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    pub preset_batch_task_token: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    /// The running import's cancel flag (`photo_import::import_files`).
    pub import_task_token: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    /// The running duplicate search's cancel flag (`duplicate_finder::find_duplicates`).
    pub duplicate_task_token: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    /// The running sidecar scan's cancel flag (`sidecar_cleanup::scan_unused_sidecars`).
    pub sidecar_scan_token: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    /// The running AI edit's cancel flag (`inpainting::invoke_generative_replace_with_mask_def`).
    pub inpaint_task_token: Mutex<Option<Arc<AtomicBool>>>,
    /// The sources of the Clone and Heal strokes being painted, kept from frame to frame.
    pub painted_sources: Mutex<Vec<crate::inpainting::PaintedSource>>,
    /// Bumped by every Import source listing; older listings stop (`photo_import::scan_import_source`).
    pub import_scan_generation: AtomicUsize,
    /// The open Photo Merge dialog's session (`merge::start_merge`), replaced by the next.
    pub merge_session: Arc<Mutex<Option<Box<dyn crate::merge::MergeSession>>>>,
    /// Bumped by every merge start and discard; a running merge whose number is stale stops.
    pub merge_generation: Arc<AtomicU64>,
    /// Memory that merges reserve per full-size source while decoding.
    pub memory_budget: Arc<crate::memory_budget::MemoryBudget>,
    pub denoise_result: Arc<Mutex<Option<DynamicImage>>>,
    /// Bumped by every AI tagging start and cancel; an older run stops before its next photo.
    pub indexing_generation: AtomicUsize,
    /// The folder AI tagging last started for, which Restart goes on with.
    pub indexing_folder: Mutex<Option<String>>,
    /// Bumped by every folder listing; older listings and their EXIF reads stop.
    pub library_scan_generation: AtomicUsize,
    pub lut_cache: LutCache,
    pub initial_file_path: Mutex<Option<String>>,
    pub pending_edit_session: Mutex<Option<ExternalEditSession>>,
    pub thumbnail_cancellation_token: Arc<AtomicBool>,
    pub thumbnail_progress: Mutex<ThumbnailProgressTracker>,
    pub preview_worker_tx: Mutex<Option<Sender<PreviewJob>>>,
    /// Renders the Before photo (Compare, Show Original); see `start_preview_workers`.
    pub original_preview_worker_tx: Mutex<Option<Sender<PreviewJob>>>,
    pub analytics_worker_tx: Mutex<Option<Sender<AnalyticsJob>>>,
    pub uncropped_preview_worker_tx: Mutex<Option<Sender<UncroppedPreviewJob>>>,
    pub mask_cache: Mutex<crate::mask_generation::MaskCaches>,
    pub patch_cache: Mutex<HashMap<String, serde_json::Value>>,
    pub geometry_cache: Mutex<HashMap<u64, DynamicImage>>,
    pub thumbnail_base_cache: Mutex<HashMap<String, ThumbnailBase>>,
    pub load_image_generation: Arc<AtomicUsize>,
    pub full_warped_cache: Mutex<Option<WarpedImageCache>>,
    /// The editor's patched full-resolution base (`lib::prepare_preview_source`).
    pub patched_cache: Mutex<Option<(u64, Arc<DynamicImage>)>>,
    /// That base shrunk for upload to the GPU (`lib::prepare_preview_source`).
    pub upload_cache: Mutex<Option<(u64, Arc<DynamicImage>)>>,
    pub decoded_image_cache: Mutex<DecodedImageCache>,
    pub prepared_previews: Mutex<PreparedPreviews>,
    pub image_preloader: crate::image_preload::ImagePreloader,
    pub thumbnail_manager: Arc<ThumbnailManager>,
    /// Work the user started and waits for; see `InteractiveWork`.
    pub interactive_work: Arc<InteractiveWork>,
    /// The background tasks and whose turn it is.
    pub background_activity: BackgroundActivity,
    pub metadata_manager: Arc<MetadataManager>,
    pub disks_cache: Mutex<Option<Disks>>,
    pub disks_cache_refreshing: AtomicBool,
}

impl AppState {
    /// Blocks a background task's thread until it may do its next photo: after thumbnails
    /// requested on screen, the tasks that come before it and the user's own work. Returns false
    /// once `is_current` says the task was cancelled or replaced.
    pub fn wait_for_task_turn(&self, kind: TaskKind, is_current: impl Fn() -> bool) -> bool {
        while is_current() {
            if !self.thumbnail_manager.has_on_screen_requests()
                && self.background_activity.may_run(kind)
                && self.interactive_work.take_background_turn()
            {
                return true;
            }
            std::thread::sleep(BACKGROUND_RECHECK);
        }
        false
    }
}

/// How long background work keeps waiting after interactive work ended: longer than the gap
/// between two frames of a slider drag, so a drag is not interleaved with it.
const INTERACTIVE_QUIET: Duration = Duration::from_millis(300);

/// How often waiting background work looks again whether it may go on.
pub const BACKGROUND_RECHECK: Duration = Duration::from_millis(50);

/// While interactive work goes on without a break, one background photo still gets a turn this
/// often, so background work is slowed but always finishes (owner 2026-12-30).
const BACKGROUND_MAX_WAIT: Duration = Duration::from_secs(30);

/// Everything the user started that is in progress: Develop renders, photo loads, AI masks,
/// exports, imports and the file commands (`blocking_command::run_in_file_order`: delete, move,
/// copy, rename, sidecar changes). Background work, namely thumbnails nobody is looking at (Plan
/// item 159), AI tagging and the library index scan (item 175, owner 2026-12-29), waits between
/// two photos while any runs and for `INTERACTIVE_QUIET` after, but gets a turn every
/// `BACKGROUND_MAX_WAIT`. Background AI Denoise and Super Resolution do not wait: the user starts
/// them on purpose (owner 2026-12-30).
pub struct InteractiveWork {
    active: AtomicUsize,
    /// When the last one ended, in milliseconds since `started`.
    last_end_ms: AtomicU64,
    /// When the current stretch of interactive work began or, if later, when background work last
    /// got a turn during it; in milliseconds since `started`.
    background_waits_since_ms: AtomicU64,
    started: Instant,
}

impl Default for InteractiveWork {
    fn default() -> Self {
        Self {
            active: AtomicUsize::new(0),
            last_end_ms: AtomicU64::new(0),
            background_waits_since_ms: AtomicU64::new(0),
            started: Instant::now(),
        }
    }
}

impl InteractiveWork {
    /// Marks interactive work as running until the guard is dropped.
    pub fn begin(self: &Arc<Self>) -> InteractiveWorkGuard {
        if self.is_quiet_for(INTERACTIVE_QUIET) {
            self.background_waits_since_ms
                .store(self.elapsed_ms(), Ordering::Release);
        }
        self.active.fetch_add(1, Ordering::AcqRel);
        InteractiveWorkGuard(Arc::clone(self))
    }

    /// Whether background work may do its next photo now. During interactive work a `true` uses up
    /// the turn, so ask only with a photo ready to be done.
    pub fn take_background_turn(&self) -> bool {
        self.take_background_turn_after(INTERACTIVE_QUIET, BACKGROUND_MAX_WAIT)
    }

    /// Blocks a background thread until it may do its next photo.
    pub fn wait_for_background_turn(&self) {
        while !self.take_background_turn() {
            std::thread::sleep(BACKGROUND_RECHECK);
        }
    }

    fn take_background_turn_after(&self, quiet: Duration, max_wait: Duration) -> bool {
        if self.is_quiet_for(quiet) {
            return true;
        }
        let since = self.background_waits_since_ms.load(Ordering::Acquire);
        let now = self.elapsed_ms();
        now.saturating_sub(since) >= max_wait.as_millis() as u64
            && self
                .background_waits_since_ms
                .compare_exchange(since, now, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }

    fn is_quiet_for(&self, quiet: Duration) -> bool {
        self.active.load(Ordering::Acquire) == 0
            && self.elapsed_ms()
                >= self
                    .last_end_ms
                    .load(Ordering::Acquire)
                    .saturating_add(quiet.as_millis() as u64)
    }

    fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}

pub struct InteractiveWorkGuard(Arc<InteractiveWork>);

impl Drop for InteractiveWorkGuard {
    fn drop(&mut self) {
        self.0
            .last_end_ms
            .store(self.0.elapsed_ms(), Ordering::Release);
        self.0.active.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Marks a cancellable task (`AppState`'s preset batch or import) as running
/// and returns the flag that cancels it, or fails with `busy` while one runs.
/// The task empties `slot` when it ends.
pub fn start_cancellable_task(
    slot: &Mutex<Option<Arc<AtomicBool>>>,
    busy: &str,
) -> Result<Arc<AtomicBool>, String> {
    let mut active = slot.lock().unwrap();
    if active.is_some() {
        return Err(busy.to_string());
    }
    let token = Arc::new(AtomicBool::new(false));
    *active = Some(token.clone());
    Ok(token)
}

/// Asks the task running in `slot` to stop; false when none runs or it was asked already.
pub fn cancel_task(slot: &Mutex<Option<Arc<AtomicBool>>>) -> bool {
    slot.lock()
        .unwrap()
        .as_ref()
        .is_some_and(|token| !token.swap(true, Ordering::SeqCst))
}

/// A task of `start_cancellable_task` that empties its slot when dropped.
pub struct CancellableTask<'a> {
    slot: &'a Mutex<Option<Arc<AtomicBool>>>,
    pub token: Arc<AtomicBool>,
}

impl<'a> CancellableTask<'a> {
    pub fn start(slot: &'a Mutex<Option<Arc<AtomicBool>>>, busy: &str) -> Result<Self, String> {
        let token = start_cancellable_task(slot, busy)?;
        Ok(Self { slot, token })
    }

    /// Resolves once `cancel_task` asked the task to stop.
    pub async fn cancelled(&self) {
        while !self.token.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

impl Drop for CancellableTask<'_> {
    fn drop(&mut self) {
        *self.slot.lock().unwrap() = None;
    }
}

#[cfg(test)]
mod cancellable_task_tests {
    use super::*;

    #[test]
    fn a_task_slot_takes_one_task_and_one_cancel() {
        let slot = Mutex::new(None);
        let token = start_cancellable_task(&slot, "busy").unwrap();
        assert_eq!(start_cancellable_task(&slot, "busy").unwrap_err(), "busy");
        assert!(cancel_task(&slot));
        assert!(!cancel_task(&slot));
        assert!(token.load(Ordering::SeqCst));
        *slot.lock().unwrap() = None;
        assert!(!cancel_task(&slot));
        assert!(start_cancellable_task(&slot, "busy").is_ok());
    }
}

#[cfg(test)]
mod thumbnail_manager_tests {
    use super::ThumbnailManager;

    #[test]
    fn only_the_latest_live_thumbnail_update_can_publish() {
        let manager = ThumbnailManager::new();
        let first = manager.begin_live_update("image.raw");
        let second = manager.begin_live_update("image.raw");

        assert!(!manager.is_latest_live_update("image.raw", first));
        assert!(manager.is_latest_live_update("image.raw", second));

        manager.finish_live_update("image.raw", first);
        assert!(manager.is_latest_live_update("image.raw", second));

        manager.finish_live_update("image.raw", second);
        assert!(!manager.is_latest_live_update("image.raw", second));
    }

    #[test]
    fn changing_context_discards_only_old_foreground_work() {
        let manager = ThumbnailManager::new();
        assert!(manager.activate_context("folder-a".to_string()));
        manager
            .queue
            .lock()
            .unwrap()
            .push_back("old.jpg".to_string());
        manager.register_active_paths(std::iter::once("old.jpg".to_string()));
        manager
            .refresh_queue
            .lock()
            .unwrap()
            .waiting
            .push_back("explicit.jpg".to_string());
        let old_generation = manager.foreground_generation();

        assert!(!manager.activate_context("folder-a".to_string()));
        assert_eq!(manager.queue.lock().unwrap().len(), 1);

        assert!(manager.activate_context("folder-b".to_string()));
        assert!(manager.queue.lock().unwrap().is_empty());
        assert!(!manager.is_active_path("old.jpg"));
        assert_eq!(manager.refresh_queue.lock().unwrap().waiting.len(), 1);
        assert!(!manager.is_current_foreground_generation(old_generation));
    }

    #[test]
    fn changing_context_drops_the_folder_fill() {
        let manager = ThumbnailManager::new();
        manager.activate_context("folder-a".to_string());
        let scan_generation = {
            let mut fill = manager.folder_fill.lock().unwrap();
            let scan_generation = fill.scan_generation;
            fill.queue.push_back(super::FolderJob {
                path: "a.jpg".to_string(),
                context_generation: manager.foreground_generation(),
                scan_generation,
            });
            fill.total = 1;
            fill.busy = 1;
            fill.paths = vec!["a.jpg".to_string()].into();
            fill.is_cancelled = true;
            fill.scan_generation
        };

        assert!(!manager.activate_context("folder-a".to_string()));
        assert_eq!(manager.folder_fill.lock().unwrap().queue.len(), 1);

        assert!(manager.activate_context("folder-b".to_string()));
        let fill = manager.folder_fill.lock().unwrap();
        assert!(fill.queue.is_empty());
        assert_eq!((fill.completed, fill.total), (0, 0));
        assert_ne!(fill.scan_generation, scan_generation);
        assert!(fill.paths.is_empty() && !fill.is_cancelled);
        // The job being rendered still finishes and gives its worker back.
        assert_eq!(fill.busy, 1);
    }
}

#[cfg(test)]
mod refresh_queue_tests {
    use super::RefreshQueue;

    #[test]
    fn only_the_wanted_cancelled_photos_are_queued_again() {
        let mut refreshes = RefreshQueue {
            waiting: ["new.jpg".to_string()].into(),
            cancelled: ["c.jpg", "b.jpg", "a.jpg"].map(String::from).to_vec(),
        };
        assert_eq!(refreshes.resume(|path| path != "b.jpg"), 2);
        assert_eq!(refreshes.waiting, ["new.jpg", "c.jpg", "a.jpg"]);
        assert_eq!(refreshes.cancelled, ["b.jpg"]);
        assert_eq!(refreshes.resume(|_| true), 1);
        assert!(refreshes.cancelled.is_empty());
    }
}

#[cfg(test)]
mod folder_fill_tests {
    use super::FolderFill;

    #[test]
    fn a_fill_is_finished_only_after_its_scan_and_all_jobs() {
        let mut fill = FolderFill {
            scanning: true,
            total: 2,
            completed: 2,
            ..FolderFill::default()
        };
        // Workers caught up while the scan still adds jobs.
        assert!(!fill.is_finished());
        fill.scanning = false;
        assert!(fill.is_finished());
        fill.total = 3;
        assert!(!fill.is_finished());
    }
}

#[cfg(test)]
mod interactive_work_tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::InteractiveWork;

    #[test]
    fn background_work_waits_while_interactive_work_runs() {
        let work = Arc::new(InteractiveWork::default());
        assert!(work.is_quiet_for(Duration::ZERO));

        let first = work.begin();
        let second = work.begin();
        assert!(!work.is_quiet_for(Duration::ZERO));
        drop(first);
        assert!(!work.is_quiet_for(Duration::ZERO));
        drop(second);
        assert!(work.is_quiet_for(Duration::ZERO));
        // Right after it ends, a quiet period still holds background work back.
        assert!(!work.is_quiet_for(Duration::from_secs(60)));
    }

    #[test]
    fn a_waiting_background_thread_goes_on_once_the_work_ends() {
        let work = Arc::new(InteractiveWork::default());
        let guard = work.begin();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let background = Arc::clone(&work);
        std::thread::spawn(move || {
            background.wait_for_background_turn();
            done_tx.send(()).unwrap();
        });
        assert!(done_rx.recv_timeout(Duration::from_millis(400)).is_err());
        drop(guard);
        assert!(done_rx.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn background_work_gets_one_turn_per_wait_during_endless_interactive_work() {
        let work = Arc::new(InteractiveWork::default());
        let _guard = work.begin();
        let max_wait = Duration::from_millis(200);
        let take = || work.take_background_turn_after(Duration::ZERO, max_wait);
        assert!(!take(), "the wait starts with the interactive work");
        std::thread::sleep(max_wait * 2);
        assert!(take());
        assert!(!take(), "one turn, then it waits again");
    }
}
