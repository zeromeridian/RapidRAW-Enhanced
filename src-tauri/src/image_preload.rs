//! Prepares the photos around the one open in Develop at lowered priority: decodes them into the
//! decoded-image cache and shrinks their base for the Fit view, so stepping to them only renders.

use crate::ai_denoise;
use crate::ai_upscale;
use crate::app_settings::{AppSettings, load_settings};
use crate::app_state::{AppState, LoadedImage};
use crate::cache_utils::{
    DecodeFingerprint, PreparedPreview, calculate_patch_hash, has_ai_patches,
};
use crate::file_management::{is_cloud_placeholder, parse_virtual_path, saved_adjustments};
use crate::formats::is_raw_file;
use crate::image_loader::decode_pristine;
use crate::image_processing::{downscale_f32_image, get_or_init_gpu_context};
use image::{DynamicImage, GenericImageView};
use std::borrow::Cow;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

/// Two photos in the direction of travel and the one behind.
const MAX_PRELOAD_TARGETS: usize = 3;
/// Lets the open photo's first renders run before preparing others competes with them.
const START_DELAY: Duration = Duration::from_millis(300);

/// The file behind `path`, which can be a virtual copy.
fn source_of(path: &str) -> String {
    parse_virtual_path(path).0.to_string_lossy().into_owned()
}

/// A photo being prepared, and the flag that cancels it.
struct Running {
    path: String,
    cancel: Arc<AtomicUsize>,
}

impl Running {
    fn cancel(&self) {
        self.cancel.store(1, Ordering::SeqCst);
    }
}

/// A photo that is due.
struct Target {
    path: String,
    /// The Fit view's preview size, once the editor knows it; without it photos are only decoded.
    preview_dim: Option<u32>,
    cancel: Arc<AtomicUsize>,
}

#[derive(Default)]
struct PreloadState {
    /// Source path of the photo open in Develop.
    current: Option<String>,
    /// Bumped by every load and every new request, which restarts the start delay.
    ticket: u64,
    /// The start delay has passed for `ticket`.
    is_due: bool,
    /// The open photo first, then its neighbours.
    targets: Vec<String>,
    preview_dim: Option<u32>,
    running: Option<Running>,
}

impl PreloadState {
    fn restart(&mut self) {
        self.ticket += 1;
        self.is_due = false;
    }

    fn take_target(&mut self) -> Option<Target> {
        if self.targets.is_empty() {
            return None;
        }
        let path = self.targets.remove(0);
        let cancel = Arc::new(AtomicUsize::new(0));
        self.running = Some(Running {
            path: path.clone(),
            cancel: Arc::clone(&cancel),
        });
        Some(Target {
            path,
            preview_dim: self.preview_dim,
            cancel,
        })
    }
}

#[derive(Default)]
pub struct ImagePreloader {
    state: Mutex<PreloadState>,
    changed: Condvar,
    pool: OnceLock<Option<rayon::ThreadPool>>,
}

impl ImagePreloader {
    fn lock(&self) -> MutexGuard<'_, PreloadState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn pool(&self) -> Option<&rayon::ThreadPool> {
        self.pool
            .get_or_init(|| {
                rayon::ThreadPoolBuilder::new()
                    .stack_size(8 * 1024 * 1024)
                    .thread_name(|index| format!("image-preload-{index}"))
                    .start_handler(|_| set_current_thread_background(true))
                    .build()
                    .ok()
            })
            .as_ref()
    }

    /// Runs `work` and its parallel loops on the preload pool.
    fn in_background<R: Send>(&self, work: impl FnOnce() -> R + Send) -> R {
        match self.pool() {
            Some(pool) => pool.install(work),
            None => work(),
        }
    }

    fn set_background(&self, background: bool) {
        if let Some(pool) = self.pool() {
            pool.spawn_broadcast(move |_| set_current_thread_background(background));
        }
    }

    /// Called when Develop opens a photo. Returns true when this photo is being prepared, which
    /// then continues at normal priority and is awaited with [`Self::wait_until_prepared`].
    /// Another photo's preparation makes way for this one's decode, unless this one is already
    /// decoded: stepping on then loses no work.
    pub fn begin_load(&self, source_path: &str, is_decoded: bool) -> bool {
        let mut state = self.lock();
        state.restart();
        state.current = Some(source_path.to_string());
        state.targets.clear();
        let adopted = match &state.running {
            Some(running) if source_of(&running.path) == source_path => true,
            Some(running) => {
                if !is_decoded {
                    running.cancel();
                }
                false
            }
            None => false,
        };
        if adopted {
            self.set_background(false);
        }
        self.changed.notify_all();
        adopted
    }

    pub fn wait_until_prepared(&self, source_path: &str) {
        let mut state = self.lock();
        while state
            .running
            .as_ref()
            .is_some_and(|running| source_of(&running.path) == source_path)
        {
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Prepares the open photo `anchor` and up to `limit` of `paths`; no `paths` cancels.
    fn request(&self, anchor: &str, paths: Vec<String>, limit: usize, preview_dim: Option<u32>) {
        let mut state = self.lock();
        if state.current.as_deref() != Some(source_of(anchor).as_str()) {
            return;
        }
        let mut targets: Vec<String> = Vec::with_capacity(limit + 1);
        if !paths.is_empty() {
            targets.push(anchor.to_string());
        }
        for path in paths {
            if targets.len() > limit {
                break;
            }
            if !targets.contains(&path) {
                targets.push(path);
            }
        }
        if state.targets == targets && state.preview_dim == preview_dim {
            return;
        }
        if let Some(running) = &state.running
            && !targets.contains(&running.path)
        {
            running.cancel();
        }
        state.restart();
        state.targets = targets;
        state.preview_dim = preview_dim;
        self.changed.notify_all();
    }

    /// Blocks until a target is due: requested, and unchanged for the start delay.
    fn next_target(&self) -> Target {
        let mut state = self.lock();
        loop {
            if state.targets.is_empty() {
                state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
                continue;
            }
            if !state.is_due {
                let ticket = state.ticket;
                state = self
                    .changed
                    .wait_timeout_while(state, START_DELAY, |s| s.ticket == ticket)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
                state.is_due = state.ticket == ticket;
                continue;
            }
            if let Some(target) = state.take_target() {
                return target;
            }
        }
    }

    fn finish(&self) {
        self.lock().running = None;
        self.changed.notify_all();
    }
}

fn prepare(app_handle: &AppHandle, state: &State<AppState>, target: Target) -> Result<(), String> {
    let source = source_of(&target.path);
    let settings = load_settings(app_handle.clone()).unwrap_or_default();
    let Some(decoded) = decode(state, &source, &settings, &target.cancel)? else {
        return Ok(());
    };
    match target.preview_dim {
        Some(preview_dim) if target.cancel.load(Ordering::SeqCst) == 0 => prepare_preview(
            app_handle,
            state,
            &target,
            &decoded,
            is_raw_file(&source),
            &settings,
            preview_dim,
        ),
        _ => Ok(()),
    }
}

/// The photo at `source` from the decoded-image cache, decoded into it when missing; `None` when
/// it cannot be decoded now.
fn decode(
    state: &State<AppState>,
    source: &str,
    settings: &AppSettings,
    cancel: &Arc<AtomicUsize>,
) -> Result<Option<Arc<DynamicImage>>, String> {
    let source_path = Path::new(source);
    // Reading a cloud placeholder would start its download.
    if is_cloud_placeholder(source_path) {
        return Ok(None);
    }
    let Some(fingerprint) = DecodeFingerprint::for_file(source_path, settings) else {
        return Ok(None);
    };
    let cache = || {
        state
            .decoded_image_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    };
    if let Some(cached) = cache().get(source, &fingerprint) {
        return Ok(Some(cached.image));
    }
    let decoded = decode_pristine(source, settings, Some((Arc::clone(cancel), 0)))?;
    let image = Arc::clone(&decoded.image);
    cache().insert(source.to_string(), fingerprint, decoded);
    Ok(Some(image))
}

/// Makes the photo's `PreparedPreview` from its saved edit. For the open photo it also makes the
/// patched full-size base, which a first frame drawn from a prepared preview skipped: zooming in
/// then needs no wait. Edits with AI patches get none (`PreparedPreviews`), and AI results are
/// read only for the open photo, as only one photo's are kept in memory.
fn prepare_preview(
    app_handle: &AppHandle,
    state: &State<AppState>,
    target: &Target,
    decoded: &Arc<DynamicImage>,
    is_raw: bool,
    settings: &AppSettings,
    preview_dim: u32,
) -> Result<(), String> {
    let path = &target.path;
    let is_open = || {
        state
            .original_image
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|open| open.path == *path && Arc::ptr_eq(&open.image, decoded))
    };
    let mut adjustments = saved_adjustments(path, settings);
    crate::lens_correction::insert_lens_profile(path, &mut adjustments);
    let for_open_photo = is_open();
    let uses_ai_base = ai_denoise::is_enabled(&adjustments) || ai_upscale::is_enabled(&adjustments);
    if has_ai_patches(&adjustments) || (uses_ai_base && !for_open_photo) {
        return Ok(());
    }

    let context = get_or_init_gpu_context(state, app_handle)?;
    let patch_hash = calculate_patch_hash(&adjustments);
    let upload_size = |base_size: (u32, u32)| {
        crate::preview_sizes(
            &context,
            &adjustments,
            decoded.width(),
            base_size,
            preview_dim,
        )
        .upload
    };
    let is_prepared = state
        .prepared_previews
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path, decoded, patch_hash)
        .is_some_and(|prepared| upload_size(prepared.base_size) == Some(prepared.upload_size));

    let base = if for_open_photo {
        let key = crate::patched_key(path, patch_hash);
        let cached = {
            let patched = state
                .patched_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            patched
                .as_ref()
                .filter(|(cached_key, _)| *cached_key == key)
                .map(|(_, base)| Arc::clone(base))
        };
        match cached {
            Some(base) => base,
            None => {
                let photo = LoadedImage {
                    path: path.clone(),
                    image: Arc::clone(decoded),
                    is_raw,
                };
                let base = crate::compute_patched(&photo, &adjustments)?;
                // Busy: a render is making the same base itself.
                if let Ok(mut patched) = state.patched_cache.try_lock()
                    && is_open()
                {
                    *patched = Some((key, Arc::clone(&base)));
                }
                base
            }
        }
    } else if is_prepared {
        return Ok(());
    } else {
        // Without AI results and patches, capture sharpening is all the base needs.
        let sharpened =
            crate::capture_sharpening::apply_ahead(Cow::Borrowed(decoded.as_ref()), path);
        crate::into_stage_image(sharpened, decoded)
    };

    let base_size = base.dimensions();
    let Some(upload_size) = upload_size(base_size) else {
        return Ok(());
    };
    if is_prepared || target.cancel.load(Ordering::SeqCst) != 0 {
        return Ok(());
    }
    let preview = PreparedPreview {
        base_size,
        upload_size,
        image: Arc::new(downscale_f32_image(&base, upload_size.0, upload_size.1)),
    };
    let capacity = state
        .decoded_image_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .capacity();
    state
        .prepared_previews
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path, decoded, patch_hash, preview, capacity);
    Ok(())
}

pub fn start_preload_worker(app_handle: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("image-preloader".to_string())
        .spawn(move || {
            let app_state = app_handle.state::<AppState>();
            let preloader = &app_state.image_preloader;
            loop {
                let target = preloader.next_target();
                let path = target.path.clone();
                preloader.set_background(true);
                match preloader.in_background(|| prepare(&app_handle, &app_state, target)) {
                    Err(e) if !e.contains("cancelled") => {
                        log::debug!("Preparing '{}' failed: {}", path, e)
                    }
                    _ => {}
                }
                preloader.finish();
            }
        });
    if let Err(e) = spawned {
        log::error!("Failed to start image preload worker: {}", e);
    }
}

/// Prepares `anchor`, the photo open in Develop, and its neighbours `paths` for a Fit view
/// rendered at `preview_dim`; an empty list cancels.
#[tauri::command]
pub fn preload_images(
    anchor: String,
    paths: Vec<String>,
    preview_dim: Option<u32>,
    state: State<'_, AppState>,
) {
    let capacity = state
        .decoded_image_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .capacity();
    // The open photo keeps its cache slot, so preloading decodes no more photos than the cache holds.
    let limit = MAX_PRELOAD_TARGETS.min(capacity.saturating_sub(1));
    state
        .image_preloader
        .request(&anchor, paths, limit, preview_dim);
}

#[cfg(target_os = "windows")]
pub(crate) fn set_current_thread_background(background: bool) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, SetThreadPriorityBoost, THREAD_PRIORITY_LOWEST,
        THREAD_PRIORITY_NORMAL,
    };
    let priority = if background {
        THREAD_PRIORITY_LOWEST
    } else {
        THREAD_PRIORITY_NORMAL
    };
    unsafe {
        let thread = GetCurrentThread();
        let _ = SetThreadPriority(thread, priority);
        let _ = SetThreadPriorityBoost(thread, background);
    }
}

/// Linux refuses lowering nice again without privileges, so an awaited preload
/// stays at nice 10; that only matters while other work contends for the CPU.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn set_current_thread_background(background: bool) {
    unsafe {
        let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, if background { 10 } else { 0 });
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn set_current_thread_background(background: bool) {
    let class = if background {
        libc::qos_class_t::QOS_CLASS_UTILITY
    } else {
        libc::qos_class_t::QOS_CLASS_USER_INITIATED
    };
    unsafe {
        libc::pthread_set_qos_class_self_np(class, 0);
    }
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
)))]
pub(crate) fn set_current_thread_background(_background: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    const DIM: Option<u32> = Some(2560);

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    fn opened(path: &str) -> ImagePreloader {
        let preloader = ImagePreloader::default();
        assert!(!preloader.begin_load(path, false));
        preloader
    }

    /// Takes targets until `path`'s, which is left running.
    fn take(preloader: &ImagePreloader, path: &str) -> Target {
        loop {
            let target = preloader.lock().take_target().unwrap();
            if target.path == path {
                return target;
            }
        }
    }

    fn is_cancelled(target: &Target) -> bool {
        target.cancel.load(Ordering::SeqCst) != 0
    }

    #[test]
    fn requests_keep_the_open_photo_and_its_distinct_neighbours() {
        let preloader = opened("b");
        preloader.request("a", paths(&["c"]), 2, DIM);
        assert!(preloader.lock().targets.is_empty());

        preloader.request("b", paths(&["c", "b", "c", "a", "d"]), 2, DIM);
        assert_eq!(preloader.lock().targets, paths(&["b", "c", "a"]));

        let opened_small_cache = opened("b");
        opened_small_cache.request("b", paths(&["c", "a"]), 0, DIM);
        assert_eq!(opened_small_cache.lock().targets, paths(&["b"]));

        let opened_copy = opened("b");
        opened_copy.request("b?vc=1", paths(&["b", "c"]), 2, DIM);
        assert_eq!(opened_copy.lock().targets, paths(&["b?vc=1", "b", "c"]));
    }

    #[test]
    fn opening_the_photo_being_prepared_keeps_it_and_an_undecoded_one_cancels_it() {
        let preloader = opened("b");
        preloader.request("b", paths(&["c", "a"]), 2, DIM);
        let c = take(&preloader, "c");

        assert!(preloader.begin_load("c", false));
        assert!(!is_cancelled(&c));
        assert!(preloader.lock().targets.is_empty());

        preloader.finish();
        preloader.request("c", paths(&["d", "b"]), 2, DIM);
        let d = take(&preloader, "d");
        assert!(!preloader.begin_load("a", false));
        assert!(is_cancelled(&d));
    }

    #[test]
    fn stepping_to_a_decoded_photo_keeps_the_next_ones_preparation() {
        let preloader = opened("b");
        preloader.request("b", paths(&["c", "d", "a"]), 3, DIM);
        let d = take(&preloader, "d");

        assert!(!preloader.begin_load("c", true));
        preloader.request("c", paths(&["d", "e", "b"]), 3, DIM);
        assert!(!is_cancelled(&d));
    }

    #[test]
    fn a_new_request_cancels_only_unwanted_work() {
        let preloader = opened("b");
        preloader.request("b", paths(&["c", "a"]), 2, DIM);
        let c = take(&preloader, "c");

        preloader.request("b", paths(&["c", "z"]), 2, DIM);
        assert!(!is_cancelled(&c));
        preloader.request("b", Vec::new(), 2, DIM);
        assert!(is_cancelled(&c));
        assert!(preloader.lock().targets.is_empty());
    }

    #[test]
    fn a_new_preview_size_prepares_the_same_photos_again() {
        let preloader = opened("b");
        preloader.request("b", paths(&["c"]), 2, None);
        let ticket = preloader.lock().ticket;
        preloader.request("b", paths(&["c"]), 2, None);
        assert_eq!(preloader.lock().ticket, ticket);

        preloader.request("b", paths(&["c"]), 2, DIM);
        assert_eq!(preloader.lock().ticket, ticket + 1);
        assert_eq!(take(&preloader, "c").preview_dim, DIM);
    }

    #[test]
    fn the_start_delay_runs_once_per_request() {
        let preloader = opened("b");
        preloader.request("b", paths(&["c"]), 2, DIM);
        assert_eq!(preloader.next_target().path, "b");
        assert!(preloader.lock().is_due);
        assert_eq!(preloader.next_target().path, "c");

        preloader.request("b", paths(&["d"]), 2, DIM);
        assert!(!preloader.lock().is_due);
    }

    #[test]
    fn waiting_for_a_photo_ends_when_its_preparation_finishes() {
        let preloader = Arc::new(opened("b"));
        preloader.request("b", paths(&["c"]), 2, DIM);
        take(&preloader, "c");
        assert!(preloader.begin_load("c", false));

        let waiter = {
            let preloader = Arc::clone(&preloader);
            std::thread::spawn(move || preloader.wait_until_prepared("c"))
        };
        std::thread::sleep(Duration::from_millis(20));
        assert!(!waiter.is_finished());
        preloader.finish();
        waiter.join().unwrap();
    }
}
