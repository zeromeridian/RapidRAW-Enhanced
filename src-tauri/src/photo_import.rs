//! Import (Plan item 64, `docs/IMPORT_PLAN.md`).
//!
//! Photos are copied, or moved, into a destination folder, optionally into
//! date subfolders, under names from the shared filename template; each is
//! written under a hidden name and named once complete (`IncomingPhoto`). A name
//! that is already taken gets a number or is skipped (the import's choice);
//! a file that fails is reported and the others still import. The import can
//! be cancelled between files (a photo downloading from a camera also between
//! its parts) and ends with a report of what happened. Each imported photo
//! joins Previous Import (`previous_import`), which every import starts anew.
//!
//! Sources are folders, single files, memory cards and cameras mounted as
//! drives (a `DCIM` folder), and cameras connected over PTP (`camera_import`:
//! `camera://` ids on macOS, GVfs camera folders on Linux); the dialog lists
//! their photos by capture time
//! (`scan_import_source`) with small previews (`generate_import_thumbnail`).
//! Everything read from a source goes through `without_file_mapping`: a card
//! or camera unplugged mid-read must fail the read, not end the app.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use chrono::{Datelike, NaiveDateTime};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sysinfo::Disks;
use tauri::{AppHandle, Emitter, Manager, ipc::Response};
use walkdir::WalkDir;

use crate::AppState;
#[cfg(target_os = "android")]
use crate::android_integration::{
    is_android_content_uri, read_android_content_uri, resolve_android_content_uri_name,
};
use crate::app_settings::load_settings;
use crate::app_state::{cancel_task, start_cancellable_task};
use crate::camera_import;
use crate::exif_processing;
use crate::file_management::{
    encode_thumbnail, generate_thumbnail_data, get_cached_thumbnail_image, original_file_name,
    parse_virtual_path, remember_original_file_name, sanitize_filename_suffix,
    update_exif_fields_for_path, without_file_mapping, xmp_sync_mode,
};
use crate::formats::is_supported_image_file;
use crate::gpu_processing::get_or_init_gpu_context;
use crate::naming::{NamingSource, Template, file_stem_from_template};
use crate::rename::existing_xmp;
use crate::tagging::add_tags_to_paths;

/// The highest number tried after a taken name (`IMG_1-9999`).
const MAX_NAME_SUFFIX: usize = 9999;

/// Threads that read capture times while a source is listed or checked for suspected duplicates
/// (a card or disk gains little from more).
pub(crate) const IMPORT_SCAN_THREADS: usize = 4;

/// Files larger than this (e.g. 850 MB scan TIFFs) are decoded for a preview one at a time,
/// so a grid of them never holds several full-size decodes in memory at once.
const LARGE_IMPORT_FILE_BYTES: u64 = 256 * 1024 * 1024;
static LARGE_IMPORT_DECODE: Mutex<()> = Mutex::new(());

/// The long side of a preview in the Import dialog's grid (twice its tile, for sharp screens).
const IMPORT_THUMBNAIL_SIZE: u32 = 400;

/// A photo an import source holds.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportCandidate {
    /// Its path, or its `camera://` id on a camera connected over PTP.
    pub path: String,
    /// The capture time as the camera recorded it (`YYYY-MM-DDTHH:MM:SS`; else the file's time).
    pub capture_time: String,
}

impl ImportCandidate {
    pub fn new(path: String, capture_time: NaiveDateTime) -> Self {
        Self {
            path,
            capture_time: capture_time.format("%Y-%m-%dT%H:%M:%S").to_string(),
        }
    }
}

/// A memory card or camera mounted as a drive, or a camera connected over PTP.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImportVolume {
    /// The drive's name, e.g. `EOS_DIGITAL`, or the camera's, e.g. `X-M5`.
    pub name: String,
    /// Its `DCIM` folder, or the camera's `camera://` id.
    pub path: String,
    /// A camera connected over PTP: nothing on it is changed, so it imports as a Copy.
    pub is_camera: bool,
}

fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().starts_with('.')
}

/// The supported photos in `sources`: folders (and, when `recursive`, their
/// subfolders) and single files, each once, leaving out hidden files and
/// folders. Stops early, with what it has, once `is_current` turns false.
fn find_import_files(
    sources: &[PathBuf],
    recursive: bool,
    is_current: impl Fn() -> bool,
) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for source in sources {
        if source.is_dir() {
            let walker = WalkDir::new(source)
                .max_depth(if recursive { usize::MAX } else { 1 })
                .into_iter()
                .filter_entry(|entry| entry.depth() == 0 || !is_hidden(entry.file_name()));
            for entry in walker.filter_map(Result::ok) {
                if !is_current() {
                    return files;
                }
                if entry.file_type().is_file() && is_supported_image_file(entry.path()) {
                    let path = entry.into_path();
                    if seen.insert(path.clone()) {
                        files.push(path);
                    }
                }
            }
        } else if source.is_file() && is_supported_image_file(source) && seen.insert(source.clone())
        {
            files.push(source.clone());
        }
    }
    files
}

/// Lists the photos in `paths` (folders, with subfolders when `recursive`,
/// or files; a camera's `camera://` id lists all its photos) in capture
/// order, then by path. A newer scan stops this one, which then returns what
/// it found so far (the dialog ignores it). Capture times are read on a pool
/// of the scan's own, so thumbnail or metadata work on the shared rayon pool
/// cannot hold it up.
#[tauri::command]
pub async fn scan_import_source(
    paths: Vec<String>,
    recursive: bool,
    app_handle: AppHandle,
) -> Result<Vec<ImportCandidate>, String> {
    let scan = app_handle
        .state::<AppState>()
        .import_scan_generation
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        let is_current = || state.import_scan_generation.load(Ordering::SeqCst) == scan;
        let started = Instant::now();
        let (cameras, sources): (Vec<&String>, Vec<&String>) = paths
            .iter()
            .partition(|path| camera_import::is_camera_id(path));
        let mut candidates = Vec::new();
        for camera in cameras {
            candidates.extend(camera_import::list_photos(
                camera,
                &is_current,
                &app_handle,
            )?);
        }
        let sources: Vec<PathBuf> = sources.into_iter().map(PathBuf::from).collect();
        let files = find_import_files(&sources, recursive, is_current);
        let listed_ms = started.elapsed().as_millis();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(IMPORT_SCAN_THREADS)
            .build()
            .map_err(|error| error.to_string())?;
        candidates.extend(pool.install(|| {
            files
                .par_iter()
                .filter(|_| is_current())
                .map(|path| {
                    ImportCandidate::new(
                        path.to_string_lossy().into_owned(),
                        without_file_mapping(|| exif_processing::get_creation_date_from_path(path)),
                    )
                })
                .collect::<Vec<_>>()
        }));
        candidates.sort_by(|a, b| {
            a.capture_time
                .cmp(&b.capture_time)
                .then_with(|| a.path.cmp(&b.path))
        });
        log::info!(
            "[import] {} photos in {paths:?} (subfolders: {recursive}): listed in {listed_ms} ms, \
             dated in {} ms{}",
            candidates.len(),
            started.elapsed().as_millis() - listed_ms,
            if is_current() { "" } else { " (superseded)" }
        );
        Ok(candidates)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The mounted drives with a `DCIM` folder (memory cards, and cameras that
/// connect as a drive), then the cameras connected over PTP
/// (`camera_import`).
#[tauri::command]
pub async fn list_import_volumes(app_handle: AppHandle) -> Result<Vec<ImportVolume>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let disks = Disks::new_with_refreshed_list();
        let mut seen = HashSet::new();
        let mut volumes: Vec<ImportVolume> = disks
            .list()
            .iter()
            .filter_map(|disk| {
                let mount = disk.mount_point();
                let dcim = mount.join("DCIM");
                if !dcim.is_dir() || !seen.insert(mount.to_path_buf()) {
                    return None;
                }
                // macOS and Windows name the volume; Linux names the device (`/dev/sdb1`).
                let label = disk.name().to_string_lossy().into_owned();
                let name = if !label.is_empty() && !label.starts_with("/dev/") {
                    label
                } else {
                    mount.file_name().map_or_else(
                        || mount.to_string_lossy().into_owned(),
                        |name| name.to_string_lossy().into_owned(),
                    )
                };
                Some(ImportVolume {
                    name,
                    path: dcim.to_string_lossy().into_owned(),
                    is_camera: false,
                })
            })
            .collect();
        volumes.extend(camera_import::list_cameras(&app_handle));
        volumes
    })
    .await
    .map_err(|error| error.to_string())
}

/// A small JPEG of the photo at `path` for the Import dialog's grid: its
/// Library thumbnail when one is cached (a photo already in the Library),
/// else made like one (the embedded preview of an unedited RAW), not cached.
/// A photo on a camera connected over PTP shows the preview the camera sends.
#[tauri::command]
pub async fn generate_import_thumbnail(
    path: String,
    app_handle: AppHandle,
) -> Result<Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if camera_import::is_camera_id(&path) {
            let image = camera_import::thumbnail(&path, IMPORT_THUMBNAIL_SIZE, &app_handle)?;
            return encode_thumbnail(&image, IMPORT_THUMBNAIL_SIZE)
                .map(Response::new)
                .map_err(|error| error.to_string());
        }
        if let Some(cached) = get_cached_thumbnail_image(&path, &app_handle) {
            return encode_thumbnail(&cached, IMPORT_THUMBNAIL_SIZE)
                .map(Response::new)
                .map_err(|error| error.to_string());
        }
        let is_large =
            fs::metadata(&path).is_ok_and(|metadata| metadata.len() > LARGE_IMPORT_FILE_BYTES);
        let _turn = is_large.then(|| {
            LARGE_IMPORT_DECODE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        });
        let state = app_handle.state::<AppState>();
        let gpu_context = get_or_init_gpu_context(&state, &app_handle).ok();
        let image = without_file_mapping(|| {
            generate_thumbnail_data(&path, gpu_context.as_ref(), None, &app_handle)
        })
        .map_err(|error| error.to_string())?;
        encode_thumbnail(&image, IMPORT_THUMBNAIL_SIZE)
            .map(Response::new)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What happens to a photo whose new name is already taken in the destination.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ImportNameClash {
    /// Import it as `name-1`, `name-2`, …
    #[default]
    AddSuffix,
    /// Leave it out.
    Skip,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImportSettings {
    pub filename_template: String,
    /// The Custom Texts for `{text}`, `{text2}`, `{text3}`.
    #[serde(default)]
    pub filename_texts: Vec<String>,
    pub organize_by_date: bool,
    /// The date subfolders, see `date_subfolder`.
    pub date_folder_format: String,
    /// Move: the sources go to the Trash once copied.
    pub delete_after_import: bool,
    #[serde(default)]
    pub name_clash: ImportNameClash,
    /// January to December in the app's language, for `MMMM`; English when absent.
    #[serde(default)]
    pub month_names: Vec<String>,
    /// Keywords for every imported photo, as stored tags (`user:Places|Berlin`).
    #[serde(default)]
    pub keywords: Vec<String>,
    /// The fields of the metadata preset picked for every imported photo (Plan item 148), keyed
    /// as in the Metadata panel (`Artist`, `IptcCity`…); an empty one keeps the photo's.
    #[serde(default)]
    pub metadata: HashMap<String, String>,
}

/// Gives the imported photos the import's metadata preset and its keywords,
/// through the Metadata panel's and the Tagging panel's own paths (sidecar,
/// then XMP when XMP sync is on).
fn apply_import_metadata(
    paths: &[String],
    settings: &ImportSettings,
    app_handle: &AppHandle,
) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let updates: HashMap<String, String> = settings
        .metadata
        .iter()
        .filter(|(_, value)| !value.trim().is_empty())
        .map(|(key, value)| (key.clone(), value.trim().to_string()))
        .collect();
    if !updates.is_empty() {
        let xmp = xmp_sync_mode(app_handle);
        paths
            .par_iter()
            .for_each(|path| update_exif_fields_for_path(path, &updates, xmp));
    }
    if !settings.keywords.is_empty() {
        add_tags_to_paths(paths, &settings.keywords, app_handle)?;
    }
    Ok(())
}

/// The subfolders `pattern` gives a photo taken at `date`: `YYYY` is the year,
/// `MM` and `DD` the month and day as two digits, `MMMM` the month's name
/// (`month_names`, January first; English when missing). `/` or `\` starts
/// a subfolder; other text is kept as typed, without characters that cannot
/// be in a name on every platform. Empty parts, `.` and `..` are left out.
pub fn date_subfolder(pattern: &str, date: NaiveDateTime, month_names: &[String]) -> PathBuf {
    let month_name = month_names
        .get(date.month0() as usize)
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| date.format("%B").to_string());
    let mut path = PathBuf::new();
    for part in pattern.split(['/', '\\']) {
        let mut name = String::new();
        let mut rest = part;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("YYYY") {
                name.push_str(&format!("{:04}", date.year()));
                rest = after;
            } else if let Some(after) = rest.strip_prefix("MMMM") {
                name.push_str(&month_name);
                rest = after;
            } else if let Some(after) = rest.strip_prefix("MM") {
                name.push_str(&format!("{:02}", date.month()));
                rest = after;
            } else if let Some(after) = rest.strip_prefix("DD") {
                name.push_str(&format!("{:02}", date.day()));
                rest = after;
            } else {
                let character = rest.chars().next().unwrap_or_default();
                name.push(character);
                rest = &rest[character.len_utf8()..];
            }
        }
        let name = sanitize_filename_suffix(&name);
        if !name.is_empty() && name != "." && name != ".." {
            path.push(name);
        }
    }
    path
}

/// The folder (inside the destination) a photo taken at `date` goes to.
fn destination_folder(
    destination: &Path,
    settings: &ImportSettings,
    date: NaiveDateTime,
) -> PathBuf {
    if settings.organize_by_date {
        destination.join(date_subfolder(
            &settings.date_folder_format,
            date,
            &settings.month_names,
        ))
    } else {
        destination.to_path_buf()
    }
}

/// The files of one shot that import together, such as `IMG_1.CR3` and
/// `IMG_1.JPG`: the source folder and stem, lowercased.
fn partner_key(source: &Path) -> String {
    let folder = source.parent().unwrap_or_else(|| Path::new(""));
    let stem = source.file_stem().unwrap_or_default();
    format!("{}/{}", folder.to_string_lossy(), stem.to_string_lossy()).to_lowercase()
}

fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|extension| extension.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn file_name(stem: &str, suffix: usize, extension: &str) -> String {
    let stem = if suffix == 0 {
        stem.to_string()
    } else {
        format!("{stem}-{suffix}")
    };
    if extension.is_empty() {
        stem
    } else {
        format!("{stem}.{extension}")
    }
}

/// A destination path, lowercased: macOS and Windows compare names
/// case-insensitively, and Linux is treated the same so every platform names
/// the same import alike.
fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Gives every imported photo a free name in its folder. With Add suffix, the
/// files of one shot take the same number, so `IMG_1.CR3` and `IMG_1.JPG`
/// become `IMG_1-1.CR3` and `IMG_1-1.JPG` even if only one of the names was
/// taken. Names handed out in this import count as taken.
struct ImportNamePlanner {
    clash: ImportNameClash,
    /// The extensions of every shot (`partner_key`) in the import.
    shot_extensions: HashMap<String, Vec<String>>,
    /// Every name handed out, and the shot it went to.
    claimed: HashMap<String, String>,
    /// The number a shot took, per destination folder and stem.
    shot_suffixes: HashMap<(String, PathBuf, String), usize>,
}

/// The extension of the XMP that all photos of one name share (`IMG_1.xmp`).
const SHARED_XMP_EXTENSION: &str = "xmp";

/// The names a shot takes at the destination, as extensions of its stem: each
/// photo's own (`CR3`), its own XMP (`CR3.xmp`) and the shared stem XMP
/// (`xmp`). All must be free, so an imported photo never takes over an XMP
/// already there (as in Rename).
fn reserved_extensions<'a>(photo_extensions: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut reserved = vec![SHARED_XMP_EXTENSION.to_string()];
    for extension in photo_extensions {
        for name in [extension.clone(), format!("{extension}.xmp")] {
            if !reserved
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&name))
            {
                reserved.push(name);
            }
        }
    }
    reserved
}

impl ImportNamePlanner {
    fn new<P: AsRef<Path>>(clash: ImportNameClash, sources: impl IntoIterator<Item = P>) -> Self {
        let mut shot_extensions: HashMap<String, Vec<String>> = HashMap::new();
        for source in sources {
            let source = source.as_ref();
            let extensions = shot_extensions.entry(partner_key(source)).or_default();
            let extension = extension_of(source);
            if !extensions
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&extension))
            {
                extensions.push(extension);
            }
        }
        Self {
            clash,
            shot_extensions,
            claimed: HashMap::new(),
            shot_suffixes: HashMap::new(),
        }
    }

    /// Whether `path` (a name with `extension`) is free for `shot`. A name
    /// this import gave out stays its shot's even once it is on disk, so a
    /// RAW+JPEG pair keeps one name; the shared stem XMP is shared by every
    /// shot of that name (a pair whose files sit in different source
    /// folders). Any other name is free when it is not on disk.
    fn is_free(
        &self,
        shot: &str,
        path: &Path,
        extension: &str,
        exists: impl Fn(&Path) -> bool,
    ) -> bool {
        match self.claimed.get(&path_key(path)) {
            Some(owner) => owner == shot || extension == SHARED_XMP_EXTENSION,
            None => !exists(path),
        }
    }

    /// The path for a file of `shot` named `stem` + `extension` in `folder`,
    /// and whether it got a number; `None` when it is skipped or no number up
    /// to `MAX_NAME_SUFFIX` is free. `exists` tells whether a path is taken
    /// on disk.
    fn plan(
        &mut self,
        shot: &str,
        folder: &Path,
        stem: &str,
        extension: &str,
        exists: impl Fn(&Path) -> bool,
    ) -> Option<(PathBuf, bool)> {
        let path_for =
            |suffix: usize, extension: &str| folder.join(file_name(stem, suffix, extension));
        let is_free = |suffix: usize, extension: &str| {
            self.is_free(shot, &path_for(suffix, extension), extension, &exists)
        };

        let own = [extension.to_string()];
        if self.clash == ImportNameClash::Skip {
            let names = reserved_extensions(&own);
            if !names.iter().all(|name| is_free(0, name)) {
                return None;
            }
            for name in &names {
                self.claimed
                    .insert(path_key(&path_for(0, name)), shot.to_string());
            }
            return Some((path_for(0, extension), false));
        }

        let photo_extensions = self.shot_extensions.get(shot).into_iter().flatten();
        let extensions = reserved_extensions(photo_extensions.chain(&own));
        let key = (shot.to_string(), folder.to_path_buf(), stem.to_string());
        let first = self.shot_suffixes.get(&key).copied().unwrap_or(0);
        let suffix = (first..=MAX_NAME_SUFFIX).find(|&suffix| {
            extensions
                .iter()
                .all(|extension| is_free(suffix, extension))
        })?;
        for extension in &extensions {
            self.claimed
                .insert(path_key(&path_for(suffix, extension)), shot.to_string());
        }
        self.shot_suffixes.insert(key, suffix);
        Some((path_for(suffix, extension), suffix > 0))
    }
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImportedFile {
    pub source: String,
    pub destination: String,
    /// The template's name was taken, so a number was added.
    pub suffixed: bool,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ImportIssueKind {
    /// Skipped: its name is taken (Skip), or no number was free.
    NameTaken,
    /// Not imported.
    Failed,
    /// Imported, but the source could not be removed (Move).
    SourceKept,
    /// Imported, but the keywords, creator or copyright could not be written
    /// (one issue for the whole import; `source` is the destination).
    MetadataNotApplied,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImportIssue {
    pub source: String,
    pub kind: ImportIssueKind,
    /// The error, for `Failed` and `SourceKept`.
    pub message: Option<String>,
}

/// What an import did, sent with `import-complete`.
#[derive(Serialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    /// The destination root, as chosen.
    pub destination: String,
    pub total: usize,
    pub imported: Vec<ImportedFile>,
    pub issues: Vec<ImportIssue>,
    /// Files left out because the import was cancelled.
    pub not_started: usize,
    pub cancelled: bool,
    pub moved: bool,
    /// The keywords given to the imported photos (stored tags).
    pub keywords: Vec<String>,
    /// The folders photos were imported into.
    pub folders: Vec<String>,
    pub elapsed_ms: u64,
}

/// A photo to import, read far enough to name it.
struct ImportSource {
    /// The name the template and the extension come from.
    name: String,
    date: NaiveDateTime,
    kind: ImportSourceKind,
}

enum ImportSourceKind {
    File {
        path: PathBuf,
        sidecar: PathBuf,
    },
    /// A photo on a camera connected over PTP, named by its `camera://` id (`camera_import`).
    Camera,
    #[cfg(target_os = "android")]
    Bytes(Vec<u8>),
}

fn read_source(source: &str) -> Result<ImportSource, String> {
    #[cfg(target_os = "android")]
    if is_android_content_uri(source) {
        let name = resolve_android_content_uri_name(source)?;
        let bytes = read_android_content_uri(source)?;
        let date = exif_processing::get_creation_date_from_bytes(&name, &bytes);
        return Ok(ImportSource {
            name,
            date,
            kind: ImportSourceKind::Bytes(bytes),
        });
    }
    // The capture time the dialog showed, so the date folder and name match its examples.
    if camera_import::is_camera_id(source) {
        let date = camera_import::capture_time(source)
            .ok_or_else(|| "The photo is no longer on the camera's list.".to_string())?;
        return Ok(ImportSource {
            name: source.to_string(),
            date,
            kind: ImportSourceKind::Camera,
        });
    }
    let (path, sidecar) = parse_virtual_path(source);
    if !path.exists() {
        return Err(format!("Source file not found: {source}"));
    }
    Ok(ImportSource {
        name: source.to_string(),
        date: exif_processing::get_creation_date_from_path(&path),
        kind: ImportSourceKind::File { path, sidecar },
    })
}

/// Puts a file in the Trash, or deletes it where there is no Trash or
/// trashing fails (an import's Move).
pub(crate) fn trash_or_delete_file(path: &Path) -> Result<(), String> {
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    if let Err(trash_error) = trash::delete(path) {
        log::warn!(
            "Failed to trash file {}: {}. Deleting permanently.",
            path.display(),
            trash_error
        );
    } else {
        return Ok(());
    }
    fs::remove_file(path).map_err(|error| error.to_string())
}

/// The photo's own XMP (`IMG_1.CR3.xmp`) and the shared stem XMP (`IMG_1.xmp`)
/// beside `source`, each with the name it takes beside `target`.
fn xmp_sidecars(source: &Path, target: &Path) -> Vec<(PathBuf, PathBuf)> {
    let (source_dir, target_dir) = (
        source.parent().unwrap_or(Path::new("")),
        target.parent().unwrap_or(Path::new("")),
    );
    let names = |path: &Path| {
        [path.file_name(), path.file_stem()]
            .map(|name| name.unwrap_or_default().to_string_lossy().into_owned())
    };
    names(source)
        .into_iter()
        .zip(names(target))
        .filter_map(|(source_name, target_name)| {
            let xmp = existing_xmp(source_dir, &source_name)?;
            let extension = xmp.extension().unwrap_or_default().to_string_lossy();
            let to = target_dir.join(format!("{target_name}.{extension}"));
            Some((xmp, to))
        })
        .collect()
}

/// Copies the XMP sidecars of `source` to beside `target` (decision 16). The
/// planner kept their names free, so one already there is the shared XMP a
/// partner of the same shot brought.
fn copy_xmp_sidecars(source: &Path, target: &Path) -> Result<(), String> {
    for (xmp, to) in xmp_sidecars(source, target) {
        if !to.exists() {
            fs::copy(&xmp, &to).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

/// The stem of the photo at `path`, lowercased, or None when it is no photo:
/// photos sharing one compare equal, as they share the stem XMP.
fn photo_stem_key(path: &Path) -> Option<String> {
    is_supported_image_file(path)
        .then(|| path.file_stem())
        .flatten()
        .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
}

/// The stems (as `photo_stem_key` gives them) of the photos in `dir`, from
/// one listing of it.
pub(crate) fn photo_stems_in(dir: &Path) -> HashSet<String> {
    photo_stems_in_matching(dir, |_| true)
}

/// The stems of the photos in `dir` that `keep` accepts, as `photo_stems_in`.
pub(crate) fn photo_stems_in_matching(dir: &Path, keep: impl Fn(&Path) -> bool) -> HashSet<String> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| keep(path))
        .filter_map(|path| photo_stem_key(&path))
        .collect()
}

/// The XMP sidecars to remove once the photo `source` is gone: its own XMP,
/// and the shared stem XMP unless `stem_still_used` (asked only then, with
/// the stem lowercased) finds a photo with that stem left beside it.
pub(crate) fn orphaned_xmp_sidecars(
    source: &Path,
    stem_still_used: impl Fn(&str) -> bool,
) -> Vec<PathBuf> {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    xmp_sidecars(source, source)
        .into_iter()
        .map(|(xmp, _)| xmp)
        .filter(|xmp| {
            let is_shared =
                xmp.file_stem().map(|name| name.to_string_lossy()) == Some(stem.clone());
            !(is_shared && stem_still_used(&stem.to_ascii_lowercase()))
        })
        .collect()
}

/// After a Move (the photo is gone): removes (`remove`, the Trash) its
/// `orphaned_xmp_sidecars`.
pub(crate) fn remove_xmp_sidecars(
    source: &Path,
    remove: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let dir = source.parent().unwrap_or(Path::new(""));
    for xmp in orphaned_xmp_sidecars(source, |stem| photo_stems_in(dir).contains(stem)) {
        remove(&xmp)?;
    }
    Ok(())
}

/// The start of the hidden name a photo is copied under until complete (`IncomingPhoto`).
const INCOMING_PHOTO_PREFIX: &str = ".thisisraw-import-";

/// A photo being imported, written under a hidden name in its destination folder that keeps
/// the photo's name and extension (so its EXIF can be read). Removed when dropped unless
/// `finish` gave it its name, so a failed, cancelled or skipped copy (a card or camera unplugged
/// mid-copy) leaves nothing behind.
struct IncomingPhoto {
    path: Option<PathBuf>,
}

impl IncomingPhoto {
    /// Starts an incoming photo named after `source` in `folder`, written by `write`.
    fn write(
        source: &Path,
        folder: &Path,
        write: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<Self, String> {
        let name = source.file_name().unwrap_or_default();
        let path = folder.join(format!("{INCOMING_PHOTO_PREFIX}{}", name.to_string_lossy()));
        let incoming = Self {
            path: Some(path.clone()),
        };
        fs::create_dir_all(folder)
            .map_err(|error| format!("Failed to create destination folder: {error}"))?;
        write(&path)?;
        Ok(incoming)
    }

    /// Downloads the photo `source` from its camera.
    fn download(
        source: &str,
        folder: &Path,
        is_cancelled: &dyn Fn() -> bool,
        app_handle: &AppHandle,
    ) -> Result<Self, String> {
        Self::write(Path::new(source), folder, |path| {
            camera_import::download(source, path, is_cancelled, app_handle)
        })
    }

    /// Copies the file `source`.
    fn copy(source: &Path, folder: &Path) -> Result<Self, String> {
        Self::write(source, folder, |path| {
            fs::copy(source, path)
                .map(|_| ())
                .map_err(|error| error.to_string())
        })
    }

    fn path(&self) -> &Path {
        self.path.as_deref().unwrap_or(Path::new(""))
    }

    /// Gives the complete photo its name in the destination.
    fn finish(mut self, target: &Path) -> Result<(), String> {
        let path = self.path.take().unwrap_or_default();
        fs::rename(&path, target).map_err(|error| {
            let _ = fs::remove_file(&path);
            error.to_string()
        })
    }
}

impl Drop for IncomingPhoto {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

/// One import's fixed inputs and the names it has handed out.
struct ImportRun<'a> {
    destination: &'a Path,
    settings: &'a ImportSettings,
    total: usize,
    enable_xmp_sync: bool,
    /// The filename template reads the photo's file (`Template::reads_photo_file`), so a photo
    /// from a camera is downloaded before it is named.
    name_reads_file: bool,
    planner: ImportNamePlanner,
    /// Set by Cancel; a photo downloading from a camera stops between its parts.
    cancelled: &'a AtomicBool,
    app_handle: &'a AppHandle,
}

impl ImportRun<'_> {
    /// Downloads the photo `source` from its camera into `folder` (`IncomingPhoto`).
    fn download(&self, source: &str, folder: &Path) -> Result<IncomingPhoto, String> {
        let is_cancelled = || self.cancelled.load(Ordering::SeqCst);
        IncomingPhoto::download(source, folder, &is_cancelled, self.app_handle)
    }

    /// A copy imported under a new name remembers the camera's (owner 2026-11-16).
    fn remember_original_name(
        &self,
        target: &Path,
        source: &Path,
        original: impl FnOnce() -> String,
    ) {
        if target.file_stem() == source.file_stem() {
            return;
        }
        if let Err(error) = remember_original_file_name(target, &original(), self.enable_xmp_sync) {
            log::warn!(
                "Could not record the original name of {}: {error}",
                target.display()
            );
        }
    }

    /// Imports photo number `index`; `Ok(None)` when its name is taken and it
    /// is skipped. A Move whose source stays behind adds a `SourceKept` issue.
    fn import_one(
        &mut self,
        source: &str,
        index: usize,
        issues: &mut Vec<ImportIssue>,
    ) -> Result<Option<ImportedFile>, String> {
        let settings = self.settings;
        let ImportSource { name, date, kind } = read_source(source)?;
        let folder = destination_folder(self.destination, settings, date);
        // Otherwise a photo from a camera is downloaded only once its name is free.
        let downloaded = match kind {
            ImportSourceKind::Camera if self.name_reads_file => {
                Some(self.download(source, &folder)?)
            }
            _ => None,
        };
        let mut naming = NamingSource::new(&name, index + 1, self.total)
            .with_texts(&settings.filename_texts)
            .with_capture_date(date);
        if let Some(download) = &downloaded {
            naming = naming.reading_file(download.path());
        }
        let stem = file_stem_from_template(&settings.filename_template, &naming);
        let (shot, extension) = match &kind {
            ImportSourceKind::File { path, .. } => (partner_key(path), extension_of(path)),
            ImportSourceKind::Camera => {
                let path = Path::new(source);
                (partner_key(path), extension_of(path))
            }
            #[cfg(target_os = "android")]
            ImportSourceKind::Bytes(_) => (source.to_string(), extension_of(Path::new(&name))),
        };
        let Some((target, suffixed)) =
            self.planner
                .plan(&shot, &folder, &stem, &extension, Path::exists)
        else {
            return Ok(None);
        };

        fs::create_dir_all(&folder)
            .map_err(|error| format!("Failed to create destination folder: {error}"))?;
        match kind {
            ImportSourceKind::File { path, sidecar } => {
                IncomingPhoto::copy(&path, &folder)?.finish(&target)?;
                if sidecar.exists() {
                    let (_, target_sidecar) = parse_virtual_path(&target.to_string_lossy());
                    fs::copy(&sidecar, &target_sidecar).map_err(|error| error.to_string())?;
                }
                copy_xmp_sidecars(&path, &target)?;
                // After the XMP copy, which would otherwise replace what this writes into it.
                self.remember_original_name(&target, &path, || original_file_name(&path));
                if settings.delete_after_import {
                    let removed = trash_or_delete_file(&path)
                        .and_then(|()| {
                            if sidecar.exists() {
                                trash_or_delete_file(&sidecar)
                            } else {
                                Ok(())
                            }
                        })
                        .and_then(|()| remove_xmp_sidecars(&path, trash_or_delete_file));
                    if let Err(error) = removed {
                        issues.push(ImportIssue {
                            source: source.to_string(),
                            kind: ImportIssueKind::SourceKept,
                            message: Some(error),
                        });
                    }
                }
            }
            // Always a Copy: nothing on a camera is changed (Plan item 138, decision 2).
            ImportSourceKind::Camera => {
                let download = match downloaded {
                    Some(download) => download,
                    None => self.download(source, &folder)?,
                };
                download.finish(&target)?;
                let camera_path = Path::new(source);
                self.remember_original_name(&target, camera_path, || {
                    camera_path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
            }
            #[cfg(target_os = "android")]
            ImportSourceKind::Bytes(bytes) => {
                fs::write(&target, bytes).map_err(|error| error.to_string())?;
                if settings.delete_after_import {
                    log::info!(
                        "Skipping delete_after_import for Android content URI source: {source}"
                    );
                }
            }
        }
        Ok(Some(ImportedFile {
            source: source.to_string(),
            destination: target.to_string_lossy().into_owned(),
            suffixed,
        }))
    }
}

/// Imports `source_paths` into `destination_folder`, reporting
/// `import-start`, `import-progress` per file and `import-complete` with the
/// `ImportReport` (`import-error` if the task itself dies). Fails at once
/// while another import runs.
#[tauri::command]
pub async fn import_files(
    source_paths: Vec<String>,
    destination_folder: String,
    settings: ImportSettings,
    app_handle: AppHandle,
) -> Result<(), String> {
    let state = app_handle.state::<AppState>();
    let cancellation_token = start_cancellable_task(
        &state.import_task_token,
        "An import is already in progress.",
    )?;
    let task_slot = state.import_task_token.clone();
    let total = source_paths.len();
    // Before `import-start`, on which the Library opens Previous Import.
    if let Err(error) = crate::previous_import::start(&app_handle) {
        log::warn!("Could not empty Previous Import: {error}");
    }
    let _ = app_handle.emit("import-start", serde_json::json!({ "total": total }));
    let enable_xmp_sync = load_settings(app_handle.clone())
        .map(|settings| settings.enable_xmp_sync.unwrap_or(false))
        .unwrap_or(false);
    let task_app_handle = app_handle.clone();
    let interactive = state.interactive_work.begin();

    let task = tauri::async_runtime::spawn_blocking(move || {
        let _interactive = interactive;
        let app_handle = task_app_handle;
        let started = Instant::now();
        let destination = PathBuf::from(&destination_folder);
        let mut run = ImportRun {
            destination: &destination,
            settings: &settings,
            total,
            enable_xmp_sync,
            name_reads_file: Template::parse(&settings.filename_template)
                .template
                .reads_photo_file(),
            planner: ImportNamePlanner::new(
                settings.name_clash,
                source_paths
                    .iter()
                    .map(|source| parse_virtual_path(source).0),
            ),
            cancelled: &cancellation_token,
            app_handle: &app_handle,
        };
        let _importing = camera_import::ImportingCameras::new(&source_paths);
        let mut report = ImportReport {
            destination: destination_folder.clone(),
            total,
            moved: settings.delete_after_import,
            keywords: settings.keywords.clone(),
            ..ImportReport::default()
        };
        let mut folders = BTreeSet::new();

        for (index, source) in source_paths.iter().enumerate() {
            if cancellation_token.load(Ordering::SeqCst) {
                report.cancelled = true;
                report.not_started = total - index;
                break;
            }
            let _ = app_handle.emit(
                "import-progress",
                serde_json::json!({ "current": index, "total": total, "path": source }),
            );
            match without_file_mapping(|| run.import_one(source, index, &mut report.issues)) {
                Ok(Some(imported)) => {
                    if let Some(folder) = Path::new(&imported.destination).parent() {
                        folders.insert(folder.to_string_lossy().into_owned());
                    }
                    if let Err(error) =
                        crate::previous_import::add(&app_handle, &imported.destination)
                    {
                        log::warn!(
                            "Could not add {} to Previous Import: {error}",
                            imported.destination
                        );
                    }
                    report.imported.push(imported);
                }
                Ok(None) => report.issues.push(ImportIssue {
                    source: source.clone(),
                    kind: ImportIssueKind::NameTaken,
                    message: None,
                }),
                // A photo from a camera stops mid-download on Cancel: it was not imported.
                Err(_) if cancellation_token.load(Ordering::SeqCst) => {
                    report.cancelled = true;
                    report.not_started = total - index;
                    break;
                }
                Err(error) => {
                    log::warn!("Failed to import {source}: {error}");
                    report.issues.push(ImportIssue {
                        source: source.clone(),
                        kind: ImportIssueKind::Failed,
                        message: Some(error),
                    });
                }
            }
        }

        let imported_paths: Vec<String> = report
            .imported
            .iter()
            .map(|file| file.destination.clone())
            .collect();
        if let Err(error) = apply_import_metadata(&imported_paths, &settings, &app_handle) {
            log::warn!("Could not add the import's keywords or metadata: {error}");
            report.issues.push(ImportIssue {
                source: destination_folder.clone(),
                kind: ImportIssueKind::MetadataNotApplied,
                message: Some(error),
            });
        }
        let mut changed_folders: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
        if settings.delete_after_import {
            changed_folders.extend(crate::file_management::parent_folders(&source_paths));
        }
        crate::file_management::forget_folder_photo_counts(&app_handle, changed_folders, false);
        report.folders = folders.into_iter().collect();
        report.elapsed_ms = started.elapsed().as_millis() as u64;
        report
    })
    .await;
    *task_slot.lock().unwrap() = None;
    match task {
        Ok(report) => {
            let _ = app_handle.emit(
                "import-progress",
                serde_json::json!({ "current": total, "total": total, "path": "" }),
            );
            let _ = app_handle.emit("import-complete", report);
            Ok(())
        }
        Err(error) => {
            let message = format!("Import task failed: {error}");
            let _ = app_handle.emit("import-error", &message);
            Err(message)
        }
    }
}

/// Stops the running import after the file it is copying; false when none runs.
#[tauri::command]
pub fn cancel_import(app_handle: AppHandle) -> bool {
    cancel_task(&app_handle.state::<AppState>().import_task_token)
}

/// The folder (relative to the destination) the first photo would go to, for
/// the dialog's example; empty without date subfolders or a photo.
#[tauri::command]
pub async fn preview_import_folder(
    path: Option<String>,
    pattern: String,
    month_names: Vec<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = path else {
            return String::new();
        };
        let date = camera_import::capture_time(&path).unwrap_or_else(|| {
            let (path, _) = parse_virtual_path(&path);
            without_file_mapping(|| exif_processing::get_creation_date_from_path(&path))
        });
        date_subfolder(&pattern, date, &month_names)
            .to_string_lossy()
            .into_owned()
    })
    .await
    .map_err(|error| error.to_string())
}

const IMPORT_PRESET_FILE_FORMAT: &str = "ThisIsRAW import presets";

/// Writes Import Presets to a file (`preset_file`); the dialog builds and cleans them.
#[tauri::command]
pub fn export_import_presets(
    presets: Vec<serde_json::Value>,
    file_path: String,
) -> Result<(), String> {
    crate::preset_file::write(IMPORT_PRESET_FILE_FORMAT, presets, &file_path)
}

/// Reads the presets of an Import Preset file (`preset_file`); the dialog cleans every one.
#[tauri::command]
pub fn import_import_presets(file_path: String) -> Result<Vec<serde_json::Value>, String> {
    crate::preset_file::read(&file_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::collections::HashSet;

    fn date() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 3, 7)
            .unwrap()
            .and_hms_opt(9, 30, 0)
            .unwrap()
    }

    #[test]
    fn date_subfolder_fills_the_tokens() {
        let none: Vec<String> = Vec::new();
        assert_eq!(
            date_subfolder("YYYY/YYYY-MM/YYYY-MM-DD", date(), &none),
            PathBuf::from("2026").join("2026-03").join("2026-03-07")
        );
        assert_eq!(
            date_subfolder("YYYY/MM-DD", date(), &none),
            PathBuf::from("2026").join("03-07")
        );
        assert_eq!(
            date_subfolder("YYYY\\MMMM\\DD", date(), &none),
            PathBuf::from("2026").join("March").join("07")
        );
        let german: Vec<String> = [
            "Januar",
            "Februar",
            "März",
            "April",
            "Mai",
            "Juni",
            "Juli",
            "August",
            "September",
            "Oktober",
            "November",
            "Dezember",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            date_subfolder("YYYY/MMMM", date(), &german),
            PathBuf::from("2026").join("März")
        );
    }

    #[test]
    fn date_subfolder_keeps_text_and_drops_unsafe_parts() {
        let none: Vec<String> = Vec::new();
        assert_eq!(
            date_subfolder("Shoots YYYY/../DD: day//", date(), &none),
            PathBuf::from("Shoots 2026").join("07 day")
        );
        assert_eq!(date_subfolder("", date(), &none), PathBuf::new());
        assert_eq!(date_subfolder("100%", date(), &none), PathBuf::from("100"));
    }

    #[test]
    fn a_scan_finds_supported_photos_once_and_skips_hidden_ones() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        for name in [
            "IMG_1.CR3",
            "IMG_1.JPG",
            "notes.txt",
            "._IMG_1.JPG",
            ".hidden.jpg",
            "100CANON/IMG_2.CR3",
            ".Trashes/IMG_3.JPG",
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
        let names = |files: Vec<PathBuf>| -> Vec<String> {
            let mut names: Vec<String> = files
                .iter()
                .map(|file| {
                    file.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/")
                })
                .collect();
            names.sort();
            names
        };
        assert_eq!(
            names(find_import_files(&[root.to_path_buf()], false, || true)),
            ["IMG_1.CR3", "IMG_1.JPG"]
        );
        let single = root.join("IMG_1.JPG");
        assert_eq!(
            names(find_import_files(
                &[root.to_path_buf(), single],
                true,
                || true
            )),
            ["100CANON/IMG_2.CR3", "IMG_1.CR3", "IMG_1.JPG"]
        );
        assert!(find_import_files(&[root.to_path_buf()], true, || false).is_empty());
    }

    #[test]
    fn an_xmp_already_at_the_destination_keeps_its_name() {
        let folder = Path::new("/dest");
        let taken: HashSet<PathBuf> = [folder.join("IMG_1.xmp")].into();
        let exists = |path: &Path| taken.contains(path);
        let shot = partner_key(Path::new("/card/IMG_1.CR3"));
        let mut adding = planner(ImportNameClash::AddSuffix, &["/card/IMG_1.CR3"]);
        assert_eq!(
            adding.plan(&shot, folder, "IMG_1", "CR3", exists),
            Some((folder.join("IMG_1-1.CR3"), true))
        );
        let mut skipping = planner(ImportNameClash::Skip, &["/card/IMG_1.CR3"]);
        assert_eq!(skipping.plan(&shot, folder, "IMG_1", "CR3", exists), None);
    }

    #[test]
    fn xmp_sidecars_travel_with_their_photo_and_leave_with_the_last_partner() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        for name in ["IMG_1.CR3", "IMG_1.JPG", "IMG_1.CR3.xmp", "IMG_1.xmp"] {
            fs::write(source.path().join(name), name).unwrap();
        }
        let raw = source.path().join("IMG_1.CR3");
        let jpeg = source.path().join("IMG_1.JPG");
        copy_xmp_sidecars(&raw, &target.path().join("beach.CR3")).unwrap();
        copy_xmp_sidecars(&jpeg, &target.path().join("beach.JPG")).unwrap();
        let mut copied: Vec<String> = fs::read_dir(target.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        copied.sort();
        assert_eq!(copied, ["beach.CR3.xmp", "beach.xmp"]);
        assert_eq!(
            fs::read_to_string(target.path().join("beach.xmp")).unwrap(),
            "IMG_1.xmp"
        );

        // Moving the RAW takes its own XMP; the shared one stays for the JPEG.
        let remove = |path: &Path| fs::remove_file(path).map_err(|error| error.to_string());
        fs::remove_file(&raw).unwrap();
        remove_xmp_sidecars(&raw, remove).unwrap();
        assert!(!source.path().join("IMG_1.CR3.xmp").exists());
        assert!(source.path().join("IMG_1.xmp").exists());
        fs::remove_file(&jpeg).unwrap();
        remove_xmp_sidecars(&jpeg, remove).unwrap();
        assert!(!source.path().join("IMG_1.xmp").exists());
    }

    /// A deleted photo's shared XMP stays while a partner of its stem (any case) is left.
    #[test]
    fn a_shared_xmp_is_orphaned_only_when_no_photo_of_its_stem_is_left() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["IMG_1.CR3.xmp", "IMG_1.xmp", "img_1.JPG", "notes.txt"] {
            fs::write(folder.path().join(name), name).unwrap();
        }
        let raw = folder.path().join("IMG_1.CR3");
        let orphaned = || {
            let stems = photo_stems_in(folder.path());
            let mut names: Vec<String> = orphaned_xmp_sidecars(&raw, |stem| stems.contains(stem))
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        assert_eq!(orphaned(), ["IMG_1.CR3.xmp"]);
        fs::remove_file(folder.path().join("img_1.JPG")).unwrap();
        assert_eq!(orphaned(), ["IMG_1.CR3.xmp", "IMG_1.xmp"]);
    }

    fn planner(clash: ImportNameClash, sources: &[&str]) -> ImportNamePlanner {
        ImportNamePlanner::new(clash, sources.iter().map(|source| Path::new(*source)))
    }

    #[test]
    fn a_shot_takes_one_number_for_all_its_files() {
        let folder = Path::new("/dest");
        let taken: HashSet<PathBuf> = [folder.join("IMG_1.JPG")].into();
        let exists = |path: &Path| taken.contains(path);
        let mut planner = planner(
            ImportNameClash::AddSuffix,
            &["/card/IMG_1.CR3", "/card/IMG_1.JPG", "/card/IMG_2.CR3"],
        );
        let shot = partner_key(Path::new("/card/IMG_1.CR3"));
        assert_eq!(
            planner.plan(&shot, folder, "IMG_1", "CR3", exists),
            Some((folder.join("IMG_1-1.CR3"), true))
        );
        assert_eq!(
            planner.plan(&shot, folder, "IMG_1", "JPG", exists),
            Some((folder.join("IMG_1-1.JPG"), true))
        );
        let other = partner_key(Path::new("/card/IMG_2.CR3"));
        assert_eq!(
            planner.plan(&other, folder, "IMG_2", "CR3", exists),
            Some((folder.join("IMG_2.CR3"), false))
        );
    }

    #[test]
    fn a_pair_keeps_one_name_after_its_first_file_is_copied() {
        let folder = Path::new("/dest");
        for clash in [ImportNameClash::AddSuffix, ImportNameClash::Skip] {
            let mut planner = planner(clash, &["/card/IMG_1.CR3", "/card/IMG_1.JPG"]);
            let shot = partner_key(Path::new("/card/IMG_1.CR3"));
            assert_eq!(
                planner.plan(&shot, folder, "IMG_1", "CR3", |_| false),
                Some((folder.join("IMG_1.CR3"), false))
            );
            // The RAW and the shared XMP are now on disk.
            let copied: HashSet<PathBuf> =
                [folder.join("IMG_1.CR3"), folder.join("IMG_1.xmp")].into();
            assert_eq!(
                planner.plan(&shot, folder, "IMG_1", "JPG", |path| copied.contains(path)),
                Some((folder.join("IMG_1.JPG"), false))
            );
        }
    }

    #[test]
    fn a_pair_from_two_source_folders_shares_one_name() {
        let folder = Path::new("/dest");
        for clash in [ImportNameClash::AddSuffix, ImportNameClash::Skip] {
            let mut planner = planner(clash, &["/card/JPG/IMG_1.JPG", "/card/RAW/IMG_1.CR3"]);
            let jpeg = partner_key(Path::new("/card/JPG/IMG_1.JPG"));
            let raw = partner_key(Path::new("/card/RAW/IMG_1.CR3"));
            assert_eq!(
                planner.plan(&jpeg, folder, "IMG_1", "JPG", |_| false),
                Some((folder.join("IMG_1.JPG"), false))
            );
            // The JPEG and the XMP it brought are now on disk.
            let copied: HashSet<PathBuf> =
                [folder.join("IMG_1.JPG"), folder.join("IMG_1.xmp")].into();
            assert_eq!(
                planner.plan(&raw, folder, "IMG_1", "CR3", |path| copied.contains(path)),
                Some((folder.join("IMG_1.CR3"), false))
            );
            // Another photo of the same type and name still gets a number.
            let other = partner_key(Path::new("/card/RAW/IMG_1.JPG"));
            assert_ne!(
                planner.plan(&other, folder, "IMG_1", "JPG", |path| copied.contains(path)),
                Some((folder.join("IMG_1.JPG"), false))
            );
        }
    }

    #[test]
    fn names_given_out_count_as_taken_case_insensitively() {
        let folder = Path::new("/dest");
        let exists = |_: &Path| false;
        let mut planner = planner(
            ImportNameClash::AddSuffix,
            &["/a/one.jpg", "/b/two.JPG", "/b/three.jpg"],
        );
        let first = partner_key(Path::new("/a/one.jpg"));
        let second = partner_key(Path::new("/b/two.JPG"));
        assert_eq!(
            planner.plan(&first, folder, "shoot", "jpg", exists),
            Some((folder.join("shoot.jpg"), false))
        );
        assert_eq!(
            planner.plan(&second, folder, "Shoot", "JPG", exists),
            Some((folder.join("Shoot-1.JPG"), true))
        );
    }

    #[test]
    fn skip_leaves_out_taken_names() {
        let folder = Path::new("/dest");
        let taken: HashSet<PathBuf> = [folder.join("IMG_1.CR3")].into();
        let exists = |path: &Path| taken.contains(path);
        let mut planner = planner(
            ImportNameClash::Skip,
            &["/card/IMG_1.CR3", "/card/IMG_1.JPG"],
        );
        let shot = partner_key(Path::new("/card/IMG_1.CR3"));
        assert_eq!(planner.plan(&shot, folder, "IMG_1", "CR3", exists), None);
        assert_eq!(
            planner.plan(&shot, folder, "IMG_1", "JPG", exists),
            Some((folder.join("IMG_1.JPG"), false))
        );
        let other = partner_key(Path::new("/card/other.JPG"));
        assert_eq!(planner.plan(&other, folder, "IMG_1", "JPG", exists), None);
    }

    #[test]
    fn an_incoming_photo_gets_its_name_only_when_complete_and_leaves_nothing_otherwise() {
        let temporary = tempfile::tempdir().unwrap();
        let source = temporary.path().join("DSCF0001.RAF");
        fs::write(&source, b"raw").unwrap();
        let folder = temporary.path().join("2026/12");
        let entries = || fs::read_dir(&folder).unwrap().count();

        let incoming = IncomingPhoto::copy(&source, &folder).unwrap();
        assert_eq!(
            incoming.path(),
            folder.join(".thisisraw-import-DSCF0001.RAF")
        );
        incoming.finish(&folder.join("Berlin_0001.RAF")).unwrap();
        assert_eq!(fs::read(folder.join("Berlin_0001.RAF")).unwrap(), b"raw");
        assert_eq!(entries(), 1);

        drop(IncomingPhoto::copy(&source, &folder).unwrap());
        assert_eq!(entries(), 1);
        assert!(IncomingPhoto::copy(&temporary.path().join("gone.RAF"), &folder).is_err());
        assert_eq!(entries(), 1);
    }
}
