//! A library-wide index of user keywords and AI tags, and of what smart albums read of each
//! photo (rating, tags, edit state, EXIF), kept in the library catalog.
//!
//! `.tirdata` sidecars, XMP and the image files remain authoritative; the index is rebuilt
//! incrementally from their modification times and only speeds up the Keyword List, keyword
//! views and smart albums.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread;
use std::time::Duration;

use chrono::NaiveDateTime;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use walkdir::WalkDir;

use crate::AppSettings;
use crate::app_state::AppState;
use crate::background_activity::TaskKind;
use crate::color_label_check::PhotoLabel;
use crate::color_labels::AmbiguousLabel;
use crate::embedded_xmp::can_embed_xmp;
use crate::exif_processing::parse_creation_datetime;
use crate::file_management::{
    is_cloud_placeholder, library_exif, modified_nanos, parse_sidecar_filename, parse_virtual_path,
    read_xmp_on_sight, resolve_xmp_path,
};
use crate::formats::{is_raw_file, is_supported_image_file};
use crate::image_preload::set_current_thread_background;
use crate::image_processing::{is_image_edited, resolve_tonemapper_override};
use crate::library;
use crate::library_catalog::{self, KeywordIndexEntry};
use crate::tagging::{KEYWORD_PATH_SEPARATOR, USER_TAG_PREFIX, is_ai_tag};

const KEYWORD_INDEX_UPDATED_EVENT: &str = "keyword-index-updated";
/// Every batch of edits ThisIsRAW saved: the photos (virtual copies as
/// `path?vc=id`), for views that follow edits, such as a published album's
/// summary. Sent whether or not the photo's index row changed.
const EDITS_SAVED_EVENT: &str = "edits-saved";
const WRITE_BATCH_SIZE: usize = 500;
/// Scan reads are blocking file I/O, often on network volumes. They run on their own small pool
/// so they cannot occupy the global Rayon pool that rendering and other commands share.
const SCAN_THREADS: usize = 4;
/// Sidecars written within this time of each other are indexed together.
const WRITTEN_SIDECAR_DELAY: Duration = Duration::from_millis(300);

/// The EXIF and IPTC fields smart album rules read (`getMetadataValues` in
/// `src/utils/metadataFilter.ts`).
const RULE_EXIF_KEYS: [&str; 18] = [
    "DateTimeOriginal",
    "Make",
    "Model",
    "LensModel",
    "Lens",
    "FocalLength",
    "PhotographicSensitivity",
    "ISOSpeedRatings",
    "ISO",
    "ExposureTime",
    "FNumber",
    "Artist",
    "IptcCountry",
    "IptcState",
    "IptcCity",
    "IptcSublocation",
    "IptcCopyrightStatus",
    "IptcJobId",
];

static SCAN: Mutex<ScanQueue> = Mutex::new(ScanQueue::new());
/// Bumped by every cancel; a scan that started before it stops after the photos it is at.
static SCAN_GENERATION: AtomicUsize = AtomicUsize::new(0);
/// The folders shared with other libraries are queued (`rescan_shared_folders`): once the scan has
/// nothing left, they are up to date.
static SHARED_FOLDERS_QUEUED: AtomicBool = AtomicBool::new(false);
static WRITTEN_SIDECARS: OnceLock<mpsc::Sender<PathBuf>> = OnceLock::new();

/// What smart albums read of a photo, in the shape of the Library's `ImageFile`, and the name it
/// had before its first rename (for an import's suspected duplicates, `import_duplicates`).
#[derive(Serialize, Deserialize)]
struct IndexedPhoto {
    path: String,
    rating: u8,
    /// Every stored tag: colour label, flag, user keywords and AI tags.
    tags: Vec<String>,
    is_edited: bool,
    is_raw: bool,
    is_virtual_copy: bool,
    exif: HashMap<String, String>,
    /// The file name before the photo's first rename (`preserved_file_name`); none if never
    /// renamed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original_name: Option<String>,
    /// The `xmp:Label` text last read or written (`ImageMetadata::xmp_label`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    xmp_label: Option<String>,
    /// The ambiguous-label marker (`ImageMetadata::ambiguous_label`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ambiguous_label: Option<AmbiguousLabel>,
}

/// A Library photo as an import's duplicate check compares it (`indexed_originals`).
pub struct IndexedOriginal {
    pub path: PathBuf,
    /// The name it had before its first rename, else its own.
    pub name: String,
    /// The capture time its EXIF records.
    pub capture_time: NaiveDateTime,
}

/// A Library photo as the duplicate finder weighs it (`indexed_duplicate_candidates`, Plan item
/// 151).
pub struct IndexedCandidate {
    pub path: String,
    pub rating: u8,
    /// Every stored tag: colour label, flag, user keywords and AI tags.
    pub tags: Vec<String>,
    pub is_edited: bool,
    pub is_raw: bool,
    /// The name before the photo's first rename; none if never renamed.
    pub original_name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeywordCount {
    keyword: String,
    count: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeywordIndex {
    /// User keyword paths, without the `user:` prefix.
    keywords: Vec<KeywordCount>,
    ai_tags: Vec<KeywordCount>,
    is_scanning: bool,
}

fn is_keyword_tag(tag: &str) -> bool {
    tag.starts_with(USER_TAG_PREFIX) || is_ai_tag(tag)
}

/// The index key of an image or one of its virtual copies.
fn source_key(source_path: &Path, copy_id: Option<&str>) -> String {
    let source = source_path.to_string_lossy();
    match copy_id {
        Some(id) => format!("{source}?vc={id}"),
        None => source.into_owned(),
    }
}

fn is_xmp_sync_enabled(settings: &AppSettings) -> bool {
    settings.enable_xmp_sync.unwrap_or(false)
}

/// Changes whenever the sidecar, the XMP file or embedded XMP, the image file (its EXIF), or a
/// setting the entry depends on (XMP sync, the tone mapper the edited mark compares with) changes.
fn index_stamp(source_path: &Path, sidecar_path: &Path, settings: &AppSettings) -> String {
    let enable_xmp_sync = is_xmp_sync_enabled(settings);
    // Embedded XMP changes with the image itself.
    let xmp_modified = if enable_xmp_sync {
        let sidecar_xmp = resolve_xmp_path(source_path).map_or(0, |path| modified_nanos(&path));
        let embedded_xmp = if can_embed_xmp(source_path) {
            modified_nanos(source_path)
        } else {
            0
        };
        sidecar_xmp.max(embedded_xmp)
    } else {
        0
    };
    format!(
        "{}:{}:{}:{}:{:?}",
        u8::from(enable_xmp_sync),
        modified_nanos(sidecar_path),
        xmp_modified,
        modified_nanos(source_path),
        resolve_tonemapper_override(settings, is_raw_file(source_path)),
    )
}

fn keyword_tags(tags: Option<Vec<String>>) -> Vec<String> {
    tags.unwrap_or_default()
        .into_iter()
        .filter(|tag| is_keyword_tag(tag))
        .collect()
}

/// Reads an image's metadata as the library listing resolves it (tags, rating, edited mark) and
/// its EXIF as the Library reads it (`library_exif`), without writing anything.
fn read_entry(
    source_path: &Path,
    sidecar_path: &Path,
    key: String,
    is_virtual_copy: bool,
    settings: &AppSettings,
    stamp: String,
) -> KeywordIndexEntry {
    let (mut metadata, first_sight) = crate::exif_processing::load_sidecar_on_sight(sidecar_path);
    if is_xmp_sync_enabled(settings) && !is_virtual_copy {
        read_xmp_on_sight(source_path, first_sight, &mut metadata);
    }

    let image_path = match metadata
        .copy_name_suffix
        .as_deref()
        .filter(|suffix| is_virtual_copy && !suffix.is_empty())
    {
        Some(suffix) => format!("{key}&name={suffix}"),
        None => key.clone(),
    };
    let is_raw = is_raw_file(source_path);
    let mut exif = library_exif(source_path);
    exif.retain(|field, _| RULE_EXIF_KEYS.contains(&field.as_str()));
    let photo = IndexedPhoto {
        path: image_path.clone(),
        rating: metadata.rating,
        tags: metadata.tags.clone().unwrap_or_default(),
        is_edited: is_image_edited(
            &metadata.adjustments,
            is_raw,
            resolve_tonemapper_override(settings, is_raw),
        ),
        is_raw,
        is_virtual_copy,
        exif,
        original_name: metadata.preserved_file_name.clone(),
        xmp_label: metadata.xmp_label.clone(),
        ambiguous_label: metadata.ambiguous_label.clone(),
    };
    KeywordIndexEntry {
        key,
        image_path,
        stamp,
        tags: keyword_tags(metadata.tags),
        photo_json: serde_json::to_string(&photo).unwrap_or_default(),
    }
}

/// A part of the library to bring the index up to date with (Plan item 71): a folder, alone or
/// with every folder below it. A library root's first scan is remembered, so it is not repeated.
#[derive(Clone, Debug, PartialEq)]
struct ScanScope {
    folder: PathBuf,
    recursive: bool,
    is_library_root: bool,
}

impl ScanScope {
    /// Whether the index entry `key` belongs to this scope.
    fn contains(&self, key: &str) -> bool {
        let base = key.split_once("?vc=").map_or(key, |(base, _)| base);
        let path = Path::new(base);
        if self.recursive {
            path.starts_with(&self.folder)
        } else {
            path.parent() == Some(self.folder.as_path())
        }
    }
}

/// The parts of the library waiting for the scan thread, being scanned, and set aside by Cancel
/// in the activity list.
struct ScanQueue {
    waiting: Vec<ScanScope>,
    running: Vec<ScanScope>,
    cancelled: Vec<ScanScope>,
    /// The scan thread is there and takes what is waiting.
    is_scanning: bool,
}

impl ScanQueue {
    const fn new() -> Self {
        Self {
            waiting: Vec::new(),
            running: Vec::new(),
            cancelled: Vec::new(),
            is_scanning: false,
        }
    }

    /// Queues `scopes`; those cancelled earlier start again with it.
    fn add(&mut self, scopes: Vec<ScanScope>) {
        self.cancelled.retain(|scope| !scopes.contains(scope));
        for scope in scopes {
            if !self.waiting.contains(&scope) {
                self.waiting.push(scope);
            }
        }
    }

    /// Sets everything waiting and running aside; returns whether there was anything.
    fn cancel(&mut self) -> bool {
        let stopped: Vec<ScanScope> = self
            .running
            .drain(..)
            .chain(self.waiting.drain(..))
            .collect();
        let is_stopped = !stopped.is_empty();
        for scope in stopped {
            if !self.cancelled.contains(&scope) {
                self.cancelled.push(scope);
            }
        }
        is_stopped
    }

    /// What the scan thread does next: everything waiting; none ends the thread.
    fn take_next(&mut self) -> Vec<ScanScope> {
        self.running = std::mem::take(&mut self.waiting);
        self.is_scanning = !self.running.is_empty();
        self.running.clone()
    }
}

fn is_scanning() -> bool {
    SCAN.lock().unwrap().is_scanning
}

/// Every image and virtual copy in `root` (and below it when `recursive`), with its sidecar.
fn library_entries(root: &Path, recursive: bool) -> Vec<(PathBuf, Option<String>)> {
    let mut images = Vec::new();
    let mut copies = Vec::new();
    let walk = WalkDir::new(root).max_depth(if recursive { usize::MAX } else { 1 });
    for entry in walk.into_iter().filter_map(Result::ok) {
        let path = entry.path();
        if !entry.file_type().is_file() {
            continue;
        }
        let file_name = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some((source_name, Some(copy_id))) = parse_sidecar_filename(&file_name) {
            if let Some(parent) = path.parent() {
                copies.push((parent.join(source_name), Some(copy_id)));
            }
        } else if is_supported_image_file(path) {
            images.push((path.to_path_buf(), None));
        }
    }
    let image_set: HashSet<&PathBuf> = images.iter().map(|(path, _)| path).collect();
    let copies: Vec<_> = copies
        .into_iter()
        .filter(|(source, _)| image_set.contains(source))
        .collect();
    images.extend(copies);
    images
}

/// The index keys in `stored` that belong to `scopes` but whose image is gone (not in `seen`).
/// Entries outside the scanned scopes, or under a folder that is not there right now (an
/// unmounted disk), are kept.
fn removed_keys(
    stored: impl IntoIterator<Item = String>,
    seen: &HashSet<String>,
    scopes: &[ScanScope],
) -> Vec<String> {
    stored
        .into_iter()
        .filter(|key| !seen.contains(key) && scopes.iter().any(|scope| scope.contains(key)))
        .collect()
}

/// Brings the index up to date with `scopes`: reads the sidecars whose stamp changed, saving
/// as it goes so a quit keeps what was read, then removes the entries of images that are gone.
/// Waits before each image for its turn (`wait_for_task_turn`). Once `is_current` is false it
/// stops, keeping what it read.
fn scan_scopes(
    app_handle: &AppHandle,
    scopes: &[ScanScope],
    is_current: impl Fn() -> bool + Sync,
) -> Result<(), String> {
    let state = app_handle.state::<AppState>();
    if !state.wait_for_task_turn(TaskKind::KeywordScan, &is_current) {
        return Ok(());
    }
    let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();
    let enable_xmp_sync = is_xmp_sync_enabled(&settings);
    let stored = library_catalog::load_keyword_index_stamps(app_handle)?;

    let scopes: Vec<ScanScope> = scopes
        .iter()
        .filter(|scope| scope.folder.is_dir())
        .cloned()
        .collect();
    let entries: Vec<(PathBuf, Option<String>)> = scopes
        .iter()
        .flat_map(|scope| library_entries(&scope.folder, scope.recursive))
        .collect();

    let scan_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(SCAN_THREADS)
        .start_handler(|_| set_current_thread_background(true))
        .build()
        .map_err(|error| error.to_string())?;
    // `None` when the index is up to date with the image.
    let read_changed = |source_path: &Path, copy_id: Option<&str>| {
        let key = source_key(source_path, copy_id);
        let (_, sidecar_path) = parse_virtual_path(&key);
        // Reading a cloud placeholder would download it; keep what the index has.
        if is_cloud_placeholder(&sidecar_path)
            || (enable_xmp_sync
                && resolve_xmp_path(source_path).is_some_and(|xmp| is_cloud_placeholder(&xmp)))
        {
            return None;
        }
        let stamp = index_stamp(source_path, &sidecar_path, &settings);
        (stored.get(&key) != Some(&stamp)).then(|| {
            read_entry(
                source_path,
                &sidecar_path,
                key,
                copy_id.is_some(),
                &settings,
                stamp,
            )
        })
    };
    let activity = &state.background_activity;
    activity.update(app_handle, |tasks| {
        if is_current() {
            tasks.set_progress(TaskKind::KeywordScan, 0, entries.len());
        }
    });
    for batch in entries.chunks(WRITE_BATCH_SIZE) {
        let changed: Vec<KeywordIndexEntry> = scan_pool.install(|| {
            batch
                .par_iter()
                .filter_map(|(source_path, copy_id)| {
                    if !state.wait_for_task_turn(TaskKind::KeywordScan, &is_current) {
                        return None;
                    }
                    let entry = read_changed(source_path, copy_id.as_deref());
                    activity.update(app_handle, |tasks| tasks.advance(TaskKind::KeywordScan));
                    entry
                })
                .collect()
        });
        if !changed.is_empty() {
            library_catalog::write_keyword_index(app_handle, &changed, &[])?;
        }
        if !is_current() {
            return Ok(());
        }
    }

    let seen: HashSet<String> = entries
        .iter()
        .map(|(source_path, copy_id)| source_key(source_path, copy_id.as_deref()))
        .collect();
    let removed = removed_keys(stored.into_keys(), &seen, &scopes);
    for batch in removed.chunks(WRITE_BATCH_SIZE) {
        library_catalog::write_keyword_index(app_handle, &[], batch)?;
    }

    let scanned_roots: Vec<String> = scopes
        .iter()
        .filter(|scope| scope.is_library_root)
        .map(|scope| scope.folder.to_string_lossy().into_owned())
        .collect();
    library_catalog::mark_keyword_indexed_roots(app_handle, &scanned_roots)
}

/// Queues `scopes` for the background scan, which works through the queue on one thread.
fn request_scan(app_handle: &AppHandle, scopes: Vec<ScanScope>) {
    if scopes.is_empty() {
        return;
    }
    {
        let mut scan = SCAN.lock().unwrap();
        scan.add(scopes);
        app_handle
            .state::<AppState>()
            .background_activity
            .update(app_handle, |tasks| {
                if scan.cancelled.is_empty() {
                    tasks.forget_cancelled(TaskKind::KeywordScan);
                }
                tasks.start(TaskKind::KeywordScan, 0);
            });
        if std::mem::replace(&mut scan.is_scanning, true) {
            return;
        }
    }
    let _ = app_handle.emit(KEYWORD_INDEX_UPDATED_EVENT, ());
    let app_handle = app_handle.clone();
    thread::spawn(move || {
        set_current_thread_background(true);
        let mut is_complete = true;
        while let Some((scopes, generation)) = take_next_scan(&app_handle) {
            let is_current = || SCAN_GENERATION.load(Ordering::SeqCst) == generation;
            if let Err(error) = scan_scopes(&app_handle, &scopes, is_current) {
                log::warn!("Keyword index scan failed: {error}");
                is_complete = false;
            }
            let _ = app_handle.emit(KEYWORD_INDEX_UPDATED_EVENT, ());
        }
        let _ = app_handle.emit(KEYWORD_INDEX_UPDATED_EVENT, ());
        if is_complete
            && SCAN.lock().unwrap().cancelled.is_empty()
            && SHARED_FOLDERS_QUEUED.swap(false, Ordering::SeqCst)
        {
            note_shared_folders_scanned(&app_handle);
        }
    });
}

/// The scopes to scan next with their scan's generation; `None` ends the scan.
fn take_next_scan(app_handle: &AppHandle) -> Option<(Vec<ScanScope>, usize)> {
    let mut scan = SCAN.lock().unwrap();
    let scopes = scan.take_next();
    if scopes.is_empty() {
        app_handle
            .state::<AppState>()
            .background_activity
            .update(app_handle, |tasks| tasks.finish(TaskKind::KeywordScan));
        return None;
    }
    Some((scopes, SCAN_GENERATION.load(Ordering::SeqCst)))
}

/// Stops the scan after the photos it is at; what it read stays in the index.
pub fn cancel_scan(app_handle: &AppHandle) {
    let mut scan = SCAN.lock().unwrap();
    if !scan.cancel() {
        return;
    }
    SCAN_GENERATION.fetch_add(1, Ordering::SeqCst);
    app_handle
        .state::<AppState>()
        .background_activity
        .update(app_handle, |tasks| tasks.cancel(TaskKind::KeywordScan));
}

/// Scans what was cancelled; photos already read are skipped by their stamp.
pub fn restart_scan(app_handle: &AppHandle) {
    let scopes = SCAN.lock().unwrap().cancelled.clone();
    request_scan(app_handle, scopes);
}

/// The library roots, as the Library shows them (`rootFolders`, else the last root).
pub(crate) fn library_roots(settings: &AppSettings) -> Vec<PathBuf> {
    if settings.root_folders.is_empty() {
        settings.last_root_path.iter().map(PathBuf::from).collect()
    } else {
        settings.root_folders.iter().map(PathBuf::from).collect()
    }
}

/// Scans the library roots that were never scanned (the first time, or a root added since), but
/// not one whose scan was cancelled; `rescan_all` (the Keyword List's Rescan Keywords) scans every
/// root. The index is otherwise kept up to date by opened folders and ThisIsRAW's own edits, so a
/// launch reads nothing.
#[tauri::command]
pub fn refresh_keyword_index(
    root_paths: Vec<String>,
    rescan_all: Option<bool>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let (indexed, cancelled) = if rescan_all.unwrap_or(false) {
        (HashSet::new(), Vec::new())
    } else {
        (
            library_catalog::keyword_indexed_roots(&app_handle)?,
            SCAN.lock().unwrap().cancelled.clone(),
        )
    };
    let scopes = root_paths
        .into_iter()
        .filter(|root| !indexed.contains(&library_catalog::catalog_path_key(Path::new(root))))
        .map(|root| ScanScope {
            folder: PathBuf::from(root),
            recursive: true,
            is_library_root: true,
        })
        .filter(|scope| !cancelled.contains(scope))
        .collect();
    request_scan(&app_handle, scopes);
    Ok(())
}

/// Reads the folders this library has in common with others again, when another one was open in
/// the meantime (Plan item 171): what was rated or tagged there is not in this library's index.
/// Only changed sidecars are read, and only in roots scanned before; the others are read whole
/// once something needs them (`refresh_keyword_index`). Runs off the caller's thread, as another
/// library's drive may answer slowly.
pub fn rescan_shared_folders(app_handle: &AppHandle) {
    let app_handle = app_handle.clone();
    thread::spawn(move || {
        if let Err(error) = queue_shared_folders(&app_handle) {
            log::warn!("Could not read the folders shared with other libraries again: {error}");
        }
    });
}

fn queue_shared_folders(app_handle: &AppHandle) -> Result<(), String> {
    let shared = library::known::folders_to_rescan(app_handle)?;
    if shared.is_empty() {
        return library::known::note_rescanned(app_handle);
    }
    let indexed = library_catalog::keyword_indexed_roots(app_handle)?;
    let settings = crate::app_settings::load_settings(app_handle.clone())?;
    let indexed_roots: Vec<PathBuf> = library_roots(&settings)
        .into_iter()
        .filter(|root| indexed.contains(&library_catalog::catalog_path_key(root)))
        .collect();
    let folders: Vec<PathBuf> = shared
        .into_iter()
        .filter(|folder| indexed_roots.iter().any(|root| folder.starts_with(root)))
        .collect();
    // A folder on a drive that is not connected waits for a later launch.
    let is_all_there = folders.iter().all(|folder| folder.is_dir());
    if folders.is_empty() {
        return library::known::note_rescanned(app_handle);
    }
    let scopes = folders
        .into_iter()
        .map(|folder| ScanScope {
            folder,
            recursive: true,
            is_library_root: false,
        })
        .collect();
    // Set after queueing: a scan that ended in between would count as this one.
    request_scan(app_handle, scopes);
    SHARED_FOLDERS_QUEUED.store(is_all_there, Ordering::SeqCst);
    Ok(())
}

fn note_shared_folders_scanned(app_handle: &AppHandle) {
    if let Err(error) = library::known::note_rescanned(app_handle) {
        log::warn!("The next launch reads the shared folders again: {error}");
    }
}

/// Re-reads the keywords of an opened folder inside the library (with its subfolders when it
/// was listed with them), so changes made by other apps show up. A cancelled scan of the folder
/// starts again.
pub fn refresh_opened_folder(app_handle: &AppHandle, folder: &str, recursive: bool) {
    let folder = PathBuf::from(folder);
    let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();
    if !library_roots(&settings)
        .iter()
        .any(|root| folder.starts_with(root))
    {
        return;
    }
    let mut scopes: Vec<ScanScope> = SCAN
        .lock()
        .unwrap()
        .cancelled
        .iter()
        .filter(|scope| scope.folder == folder)
        .cloned()
        .collect();
    let opened = ScanScope {
        folder,
        recursive,
        is_library_root: false,
    };
    if !scopes.contains(&opened) {
        scopes.push(opened);
    }
    request_scan(app_handle, scopes);
}

/// Starts indexing the sidecars ThisIsRAW writes (`note_sidecar_written`), so a new rating, label,
/// flag, keyword or edit shows in the Keyword List and smart albums without a scan. Sidecars
/// written close together are read as one batch.
pub fn follow_sidecar_writes(app_handle: &AppHandle) {
    WRITTEN_SIDECARS.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<PathBuf>();
        let app_handle = app_handle.clone();
        thread::spawn(move || {
            while let Ok(first) = receiver.recv() {
                let mut sidecars = HashSet::from([first]);
                // Steady writes (an edit in progress) still flush once the batch is full.
                while sidecars.len() < WRITE_BATCH_SIZE
                    && let Ok(sidecar) = receiver.recv_timeout(WRITTEN_SIDECAR_DELAY)
                {
                    sidecars.insert(sidecar);
                }
                let edited = edited_photos(&sidecars);
                // Before the event, so the album list reads the new counts.
                crate::album_publish::note_edited_photos(&app_handle, &edited);
                let _ = app_handle.emit(EDITS_SAVED_EVENT, edited);
                index_written_sidecars(&app_handle, &sidecars);
            }
        });
        sender
    });
}

/// The photos the sidecars belong to, as the Library names them.
fn edited_photos(sidecars: &HashSet<PathBuf>) -> Vec<String> {
    sidecars
        .iter()
        .filter_map(|sidecar| {
            let (source_name, copy_id) =
                parse_sidecar_filename(&sidecar.file_name()?.to_string_lossy())?;
            Some(source_key(
                &sidecar.parent()?.join(source_name),
                copy_id.as_deref(),
            ))
        })
        .collect()
}

/// Queues a `.tirdata` sidecar ThisIsRAW just wrote for `follow_sidecar_writes`.
pub fn note_sidecar_written(path: &Path) {
    if let Some(sender) = WRITTEN_SIDECARS.get()
        && path
            .extension()
            .is_some_and(|extension| extension == "tirdata")
    {
        let _ = sender.send(path.to_path_buf());
    }
}

/// Reads the images of written sidecars inside the library into the index.
fn index_written_sidecars(app_handle: &AppHandle, sidecars: &HashSet<PathBuf>) {
    let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();
    let roots = library_roots(&settings);
    let entries: Vec<KeywordIndexEntry> = sidecars
        .iter()
        .filter_map(|sidecar| {
            let (source_name, copy_id) =
                parse_sidecar_filename(&sidecar.file_name()?.to_string_lossy())?;
            let source_path = sidecar.parent()?.join(source_name);
            if !roots.iter().any(|root| source_path.starts_with(root)) {
                return None;
            }
            let key = source_key(&source_path, copy_id.as_deref());
            let stamp = index_stamp(&source_path, sidecar, &settings);
            Some(read_entry(
                &source_path,
                sidecar,
                key,
                copy_id.is_some(),
                &settings,
                stamp,
            ))
        })
        .collect();
    if entries.is_empty() {
        return;
    }
    let keys: Vec<String> = entries.iter().map(|entry| entry.key.clone()).collect();
    // Most writes change only the edit: the Library is told only when a photo's row changed.
    let stored = library_catalog::library_index_photos_of(app_handle, &keys).unwrap_or_default();
    let is_changed = entries
        .iter()
        .any(|entry| stored.get(&entry.key) != Some(&entry.photo_json));
    if let Err(error) = library_catalog::write_keyword_index(app_handle, &entries, &[]) {
        log::warn!("Could not update the library index: {error}");
        return;
    }
    // A scan running now may have read these sidecars before the write: read their folders again.
    if is_scanning() {
        let scopes = crate::file_management::parent_folders(&keys)
            .into_iter()
            .map(|folder| ScanScope {
                folder,
                recursive: false,
                is_library_root: false,
            })
            .collect();
        request_scan(app_handle, scopes);
    }
    if is_changed {
        let _ = app_handle.emit(KEYWORD_INDEX_UPDATED_EVENT, ());
    }
}

/// Moves the entries of renamed images and their virtual copies to the new
/// paths (`renames`: physical old → new paths), without waiting for a scan.
pub fn follow_renames(app_handle: &AppHandle, renames: &HashMap<String, String>) {
    let stored = match library_catalog::load_keyword_index_stamps(app_handle) {
        Ok(stored) => stored,
        Err(error) => {
            log::warn!("Could not update the keyword index after a rename: {error}");
            return;
        }
    };
    let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();

    let mut removed = Vec::new();
    let mut entries = Vec::new();
    for key in stored.into_keys() {
        let base = key
            .split_once("?vc=")
            .map_or(key.as_str(), |(base, _)| base);
        let Some(new_base) = renames.get(base) else {
            continue;
        };
        let new_key = format!("{new_base}{}", &key[base.len()..]);
        let (source_path, sidecar_path) = parse_virtual_path(&new_key);
        let stamp = index_stamp(&source_path, &sidecar_path, &settings);
        let is_virtual_copy = new_key.len() > new_base.len();
        entries.push(read_entry(
            &source_path,
            &sidecar_path,
            new_key,
            is_virtual_copy,
            &settings,
            stamp,
        ));
        removed.push(key);
    }
    if entries.is_empty() {
        return;
    }
    if let Err(error) = library_catalog::write_keyword_index(app_handle, &entries, &removed) {
        log::warn!("Could not update the keyword index after a rename: {error}");
        return;
    }
    let _ = app_handle.emit(KEYWORD_INDEX_UPDATED_EVENT, ());
}

#[tauri::command]
pub fn get_keyword_index(app_handle: AppHandle) -> Result<KeywordIndex, String> {
    let mut keywords = Vec::new();
    let mut ai_tags = Vec::new();
    for (tag, count) in library_catalog::keyword_tag_counts(&app_handle)? {
        match tag.strip_prefix(USER_TAG_PREFIX) {
            Some(keyword) => keywords.push(KeywordCount {
                keyword: keyword.to_string(),
                count,
            }),
            None => ai_tags.push(KeywordCount {
                keyword: tag,
                count,
            }),
        }
    }
    Ok(KeywordIndex {
        keywords,
        ai_tags,
        is_scanning: is_scanning(),
    })
}

/// Every indexed photo of the library, for smart albums (Plan item 78), as JSON objects in the
/// shape of the Library's `ImageFile`; `is_scanning` says the list may still grow. It is read
/// again after every edit, so it runs off the main thread to keep the window responsive.
#[tauri::command]
pub async fn get_library_index_photos(app_handle: AppHandle) -> Result<LibraryIndexPhotos, String> {
    crate::blocking_command::run_blocking(move || library_index_photos(&app_handle)).await
}

fn library_index_photos(app_handle: &AppHandle) -> Result<LibraryIndexPhotos, String> {
    let photos = library_catalog::library_index_photos(app_handle)?
        .iter()
        .filter_map(|photo| serde_json::from_str(photo).ok())
        .collect();
    Ok(LibraryIndexPhotos {
        photos,
        is_scanning: is_scanning(),
    })
}

/// The indexed Library photos (not virtual copies) whose EXIF records a capture time, with the
/// name each had before its first rename; `is_scanning` says the list may still grow.
pub fn indexed_originals(app_handle: &AppHandle) -> Result<(Vec<IndexedOriginal>, bool), String> {
    let originals = library_catalog::library_index_photos(app_handle)?
        .iter()
        .filter_map(|json| indexed_original(serde_json::from_str(json).ok()?))
        .collect();
    Ok((originals, is_scanning()))
}

/// The labels of the indexed Library photos and virtual copies; `is_scanning` says the list may
/// still grow.
pub fn indexed_labels(app_handle: &AppHandle) -> Result<(Vec<PhotoLabel>, bool), String> {
    let labels = library_catalog::library_index_photos(app_handle)?
        .iter()
        .filter_map(|json| serde_json::from_str::<IndexedPhoto>(json).ok())
        .map(|photo| {
            PhotoLabel::new(
                photo.path,
                &photo.tags,
                photo.xmp_label,
                photo.ambiguous_label,
            )
        })
        .collect();
    Ok((labels, is_scanning()))
}

/// The indexed Library photos, without virtual copies (they share their master's file), for the
/// duplicate finder; `is_scanning` says the list may still grow.
pub fn indexed_duplicate_candidates(
    app_handle: &AppHandle,
) -> Result<(Vec<IndexedCandidate>, bool), String> {
    let candidates = library_catalog::library_index_photos(app_handle)?
        .iter()
        .filter_map(|json| serde_json::from_str::<IndexedPhoto>(json).ok())
        .filter(|photo| !photo.is_virtual_copy)
        .map(|photo| IndexedCandidate {
            path: photo.path,
            rating: photo.rating,
            tags: photo.tags,
            is_edited: photo.is_edited,
            is_raw: photo.is_raw,
            original_name: photo.original_name,
        })
        .collect();
    Ok((candidates, is_scanning()))
}

fn indexed_original(photo: IndexedPhoto) -> Option<IndexedOriginal> {
    if photo.is_virtual_copy {
        return None;
    }
    let capture_time = parse_creation_datetime(photo.exif.get("DateTimeOriginal")?)?;
    let path = PathBuf::from(photo.path);
    let name = photo
        .original_name
        .or_else(|| Some(path.file_name()?.to_string_lossy().into_owned()))?;
    Some(IndexedOriginal {
        path,
        name,
        capture_time,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryIndexPhotos {
    photos: Vec<serde_json::Value>,
    is_scanning: bool,
}

/// `tag` spelled as the library already spells it. A user keyword takes, for its longest leading
/// path that matches an indexed keyword path apart from case, that keyword's spelling; its other
/// levels stay as typed. Other tags are returned unchanged.
pub fn existing_keyword_spelling(app_handle: &AppHandle, tag: &str) -> String {
    if !tag.starts_with(USER_TAG_PREFIX) {
        return tag.to_string();
    }
    match library_catalog::keyword_tag_counts(app_handle) {
        Ok(counts) => spell_like_indexed(tag, &counts),
        Err(error) => {
            log::warn!("Could not read the keyword index to match a keyword's case: {error}");
            tag.to_string()
        }
    }
}

/// `existing_keyword_spelling` over indexed `(tag, image count)` pairs. When an indexed path
/// has several spellings, the one on the most images wins (then the first in code-point order),
/// so a library-wide spelling beats a stray variant.
fn spell_like_indexed(tag: &str, counts: &[(String, usize)]) -> String {
    let Some(typed) = tag.strip_prefix(USER_TAG_PREFIX) else {
        return tag.to_string();
    };
    let mut indexed: Vec<(&str, usize)> = counts
        .iter()
        .filter_map(|(tag, count)| Some((tag.strip_prefix(USER_TAG_PREFIX)?, *count)))
        .collect();
    indexed.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));

    // Every indexed keyword path and parent path, lowercased → its preferred spelling.
    let mut spellings: HashMap<String, &str> = HashMap::new();
    for (path, _) in indexed {
        let ends = path
            .match_indices(KEYWORD_PATH_SEPARATOR)
            .map(|(index, _)| index)
            .chain([path.len()]);
        for end in ends {
            spellings
                .entry(path[..end].to_lowercase())
                .or_insert(&path[..end]);
        }
    }

    let ends = typed
        .match_indices(KEYWORD_PATH_SEPARATOR)
        .map(|(index, _)| index)
        .chain([typed.len()]);
    let matched = ends
        .rev()
        .find_map(|end| Some((end, *spellings.get(&typed[..end].to_lowercase())?)));
    match matched {
        Some((end, spelling)) => format!("{USER_TAG_PREFIX}{spelling}{}", &typed[end..]),
        None => tag.to_string(),
    }
}

/// The library images carrying a stored tag; a user keyword also matches its child keywords.
#[tauri::command]
pub fn get_keyword_image_paths(tag: String, app_handle: AppHandle) -> Result<Vec<String>, String> {
    let descendant_prefix = tag
        .starts_with(USER_TAG_PREFIX)
        .then(|| format!("{tag}{KEYWORD_PATH_SEPARATOR}"));
    library_catalog::keyword_image_paths(&app_handle, &tag, descendant_prefix.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn typed_keywords_take_the_spelling_the_library_already_uses() {
        let counts = [
            ("user:places|germany|Berlin", 3),
            ("user:Places|Germany", 1),
            ("user:Family", 5),
            ("user:family", 2),
            ("sky", 9),
        ]
        .map(|(tag, count)| (tag.to_string(), count));
        let spell = |tag: &str| spell_like_indexed(tag, &counts);

        // The most used spelling wins, for the keyword and for each of its parents.
        assert_eq!(spell("user:FAMILY"), "user:Family");
        assert_eq!(
            spell("user:Places|Germany|berlin"),
            "user:places|germany|Berlin"
        );
        // Unknown levels keep the case they were typed in, below a known parent.
        assert_eq!(
            spell("user:PLACES|Germany|Mitte"),
            "user:places|germany|Mitte"
        );
        assert_eq!(spell("user:Holidays|Spain"), "user:Holidays|Spain");
        // Only user keywords change; a parent name alone is not a whole-path match.
        assert_eq!(spell("Sky"), "Sky");
        assert_eq!(spell("user:Place"), "user:Place");
    }

    #[test]
    fn a_cancelled_scan_waits_for_its_restart_or_its_folder() {
        let scope = |folder: &str| ScanScope {
            folder: PathBuf::from(folder),
            recursive: true,
            is_library_root: true,
        };
        let mut scan = ScanQueue::new();
        assert!(!scan.cancel(), "nothing to cancel");

        scan.add(vec![scope("/a"), scope("/b"), scope("/a")]);
        assert_eq!(scan.take_next(), [scope("/a"), scope("/b")]);
        scan.add(vec![scope("/c")]);
        assert!(scan.cancel());
        assert_eq!(scan.cancelled, [scope("/a"), scope("/b"), scope("/c")]);

        // Another folder is scanned meanwhile; opening a cancelled one takes it up again.
        scan.add(vec![scope("/d"), scope("/b")]);
        assert_eq!(scan.cancelled, [scope("/a"), scope("/c")]);
        assert_eq!(scan.take_next(), [scope("/d"), scope("/b")]);
        assert!(scan.is_scanning);
        assert!(scan.take_next().is_empty());
        assert!(!scan.is_scanning);
    }

    #[test]
    fn only_keyword_tags_are_indexed() {
        let tags = ["sky", "user:places|berlin", "color:red", "flag:selected"]
            .map(String::from)
            .to_vec();
        assert_eq!(keyword_tags(Some(tags)), ["sky", "user:places|berlin"]);
    }

    fn scope(folder: &str, recursive: bool) -> ScanScope {
        ScanScope {
            folder: PathBuf::from(folder),
            recursive,
            is_library_root: false,
        }
    }

    #[test]
    fn a_scan_removes_only_gone_images_inside_what_it_scanned() {
        let stored = || {
            vec![
                "/a/x.jpg".to_string(),
                "/a/sub/y.jpg".to_string(),
                "/b/z.jpg".to_string(),
            ]
        };
        let seen = HashSet::new();

        // No scopes (no roots yet, or every root unmounted): nothing is removed.
        assert!(removed_keys(stored(), &seen, &[]).is_empty());

        let mut removed = removed_keys(stored(), &seen, &[scope("/a", true)]);
        removed.sort();
        assert_eq!(removed, ["/a/sub/y.jpg", "/a/x.jpg"]);

        // One folder alone leaves its subfolders and other folders alone.
        assert_eq!(
            removed_keys(stored(), &seen, &[scope("/a", false)]),
            ["/a/x.jpg"]
        );
    }

    #[test]
    fn a_folder_scope_holds_its_images_and_their_virtual_copies() {
        let folder = scope("/a", false);
        assert!(folder.contains("/a/x.jpg"));
        assert!(folder.contains("/a/x.jpg?vc=abc123"));
        assert!(!folder.contains("/a/sub/y.jpg"));
        assert!(!folder.contains("/ab/x.jpg"));
        assert!(scope("/a", true).contains("/a/sub/y.jpg"));
    }

    #[test]
    fn a_folder_alone_lists_only_its_own_images() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        fs::write(root.join("a.jpg"), b"").unwrap();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub").join("b.jpg"), b"").unwrap();

        assert_eq!(library_entries(root, false), [(root.join("a.jpg"), None)]);
        assert_eq!(library_entries(root, true).len(), 2);
    }

    #[test]
    fn library_entries_include_virtual_copies_of_existing_images() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        fs::write(root.join("a.jpg"), b"").unwrap();
        fs::write(root.join("a.jpg.tirdata"), b"{}").unwrap();
        fs::write(root.join("a.jpg.abc123.tirdata"), b"{}").unwrap();
        fs::write(root.join("gone.jpg.def456.tirdata"), b"{}").unwrap();

        let mut entries = library_entries(root, true);
        entries.sort();
        assert_eq!(
            entries,
            [
                (root.join("a.jpg"), None),
                (root.join("a.jpg"), Some("abc123".to_string())),
            ]
        );
    }

    #[test]
    fn an_entry_holds_what_smart_albums_read_of_the_photo() {
        let temporary = tempfile::tempdir().unwrap();
        let image = temporary.path().join("a.jpg");
        fs::write(&image, b"").unwrap();
        let sidecar = temporary.path().join("a.jpg.tirdata");
        fs::write(
            &sidecar,
            r#"{"version":1,"rating":4,"adjustments":{"exposure":1.0},
                "tags":["color:red","flag:selected","user:Places|Berlin","dog"],
                "exif":{"Make":"Canon","Model":"EOS R5","FNumber":"2.8","Artist":"Someone",
                    "IptcCity":"Bern","IptcHeadline":"Lake"}}"#,
        )
        .unwrap();

        let entry = read_entry(
            &image,
            &sidecar,
            image.to_string_lossy().into_owned(),
            false,
            &AppSettings::default(),
            "stamp".to_owned(),
        );
        assert_eq!(entry.tags, ["user:Places|Berlin", "dog"]);
        let photo: serde_json::Value = serde_json::from_str(&entry.photo_json).unwrap();
        assert_eq!(photo["path"], image.to_string_lossy().as_ref());
        assert_eq!(photo["rating"], 4);
        assert_eq!(photo["tags"].as_array().unwrap().len(), 4);
        assert_eq!(photo["is_edited"], true);
        assert_eq!(photo["is_raw"], false);
        assert_eq!(photo["is_virtual_copy"], false);
        // Only the fields rules read are kept, IPTC filter fields among them.
        assert_eq!(
            photo["exif"],
            serde_json::json!({
                "Make": "Canon",
                "Model": "EOS R5",
                "FNumber": "2.8",
                "Artist": "Someone",
                "IptcCity": "Bern"
            })
        );
    }

    #[test]
    fn an_original_carries_the_name_before_the_first_rename_and_the_capture_time() {
        let temporary = tempfile::tempdir().unwrap();
        let entry = |name: &str, sidecar_json: &str, is_virtual_copy: bool| {
            let image = temporary.path().join(name);
            fs::write(&image, b"").unwrap();
            let sidecar = temporary.path().join(format!("{name}.tirdata"));
            fs::write(&sidecar, sidecar_json).unwrap();
            let entry = read_entry(
                &image,
                &sidecar,
                image.to_string_lossy().into_owned(),
                is_virtual_copy,
                &AppSettings::default(),
                "stamp".to_owned(),
            );
            indexed_original(serde_json::from_str(&entry.photo_json).unwrap())
        };
        let dated = r#"{"version":1,"rating":0,"adjustments":{},
            "exif":{"DateTimeOriginal":"2026-12-18 14:27:01"}}"#;
        let renamed = r#"{"version":1,"rating":0,"adjustments":{},
            "preserved_file_name":"XM5X9234.JPG",
            "exif":{"DateTimeOriginal":"2026:12:18 14:27:01"}}"#;
        let capture_time = NaiveDateTime::parse_from_str("2026-12-18 14:27:01", "%F %T").unwrap();

        // JPEGs: a RAW's cached EXIF counts only with its pixel size (`library_exif`).
        let own = entry("XM5X9235.JPG", dated, false).unwrap();
        assert_eq!(
            (own.name.as_str(), own.capture_time),
            ("XM5X9235.JPG", capture_time)
        );
        let original = entry("Berlin_0001.JPG", renamed, false).unwrap();
        assert_eq!(original.name, "XM5X9234.JPG");
        assert_eq!(original.capture_time, capture_time);
        let undated = r#"{"version":1,"rating":0,"adjustments":{},"exif":{"Make":"FUJIFILM"}}"#;
        assert!(entry("undated.jpg", undated, false).is_none());
        assert!(entry("copy.JPG", dated, true).is_none());
    }
}
