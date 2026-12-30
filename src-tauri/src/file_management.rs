use memmap2::{Mmap, MmapMut, MmapOptions};
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::Result;
use base64::{Engine as _, engine::general_purpose};
use chrono::NaiveDateTime;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GenericImageView, ImageBuffer, Luma};
use rayon::prelude::*;
use regex::{NoExpand, Regex};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sysinfo::Disks;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;
use walkdir::WalkDir;

use crate::AppState;
use crate::PendingMetadata;
#[cfg(target_os = "android")]
use crate::android_integration::*;
use crate::app_settings::*;
use crate::app_state::{FolderFill, FolderJob, cancel_task, start_cancellable_task};
use crate::background_activity::TaskKind;
use crate::dehaze::DehazeVersion;
use crate::exif_processing;
use crate::formats::{is_raw_file, is_supported_image_file};
use crate::gpu_processing;
use crate::image_loader;
use crate::image_processing::GpuContext;
use crate::image_processing::{
    Crop, ImageMetadata, MONOCHROME_MIX_KEY, XmpStackMetadata, apply_coarse_rotation,
    auto_results_to_json, get_adjustments_for_file, perform_auto_analysis,
};
use crate::lens_correction::LensCorrectionVersion;
use crate::mask_generation::MaskDefinition;
use crate::naming::{self, NamingSource};
use crate::preset_converter;
use crate::tagging::{
    COLOR_TAG_PREFIX, FLAG_TAG_PREFIX, USER_TAG_PREFIX, XmpKeywordOrigin, XmpKeywords,
    merge_xmp_keyword_tags, tags_from_xmp_keywords,
};

/// Bumped when the engine renders existing edits differently, so cached thumbnails are made
/// again: `v2` for the Furka engine (wave 5: tone sliders, Dehaze, sharpening, demosaic,
/// capture sharpening, Whites/Blacks retune; `1.135.0`–`1.139.0`); `v3` for Natural's curve
/// fitted to Lightroom Classic and Canon Auto Lighting Optimizer no longer compensated (Plan
/// item 1, `1.140.0`); `v4` for the switch to upstream's `dnglab` decoder (thumbnails binned
/// by `Mosaic::bin`, DNG opcodes and linearization tables applied; Plan item 108 step 1); `v5`
/// for DNG transparency masks shown white (Lightroom panoramas' padded corners, `2.46.15`);
/// `v6` for a DNG's own lens corrections in automatic mode (upstream `17ad87f8`, `2.46.16`).
pub const THUMBNAIL_RENDERER_VERSION: &str = "gpu-adjustments-v6";

/// Part of the thumbnail key of non-RAW files only: since Plan item 58 (`1.127.0`) they are
/// read with their embedded colour profile, so their thumbnails are made again while RAW
/// thumbnails keep their key.
const NON_RAW_THUMBNAIL_VERSION: &str = "embedded-colour-profile-v1";

/// Part of the thumbnail key of unedited RAW files only, whose thumbnail is the camera's
/// embedded preview: since Plan item 173 (`2.46.4`) an Adobe RGB preview is converted to sRGB,
/// so those thumbnails are made again while edited ones keep their key.
const RAW_PREVIEW_THUMBNAIL_VERSION: &str = "embedded-preview-srgb-v1";

/// Whether the saved adjustments (`thumbnail_adjustments_bytes`) hold no edit, as
/// `tone_mapping::is_unedited` says, read without building them: none saved, `null`, or an
/// object of library metadata only.
fn thumbnail_adjustments_unedited(adjustments_bytes: &[u8]) -> bool {
    adjustments_bytes.is_empty()
        || serde_json::from_slice::<Option<HashMap<String, serde::de::IgnoredAny>>>(
            adjustments_bytes,
        )
        .is_ok_and(|map| {
            map.is_none_or(|map| {
                map.keys().all(|key| {
                    crate::tone_mapping::METADATA_ADJUSTMENT_KEYS.contains(&key.as_str())
                })
            })
        })
}

fn resolve_thumbnail_cache_dir(app_handle: &AppHandle) -> std::result::Result<PathBuf, String> {
    let cache_dir = app_handle
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?;
    let thumb_cache_dir = cache_dir.join("thumbnails");
    if !thumb_cache_dir.exists() {
        fs::create_dir_all(&thumb_cache_dir).map_err(|e| e.to_string())?;
    }
    Ok(thumb_cache_dir)
}

fn emit_thumbnail_cache_setup_error(app_handle: &AppHandle, path: &str, reason: &str) {
    let _ = app_handle.emit(
        "thumbnail-generation-error",
        serde_json::json!({ "path": path, "reason": reason }),
    );
}

/// The settings a thumbnail's pixels depend on, as part of its cache key.
fn thumbnail_settings_key(settings: &AppSettings, is_raw: bool) -> String {
    format!(
        "{}|{}|{:?}|{:?}|{}|{}",
        crate::cache_utils::raw_decode_settings_key(settings),
        settings.removes_hot_pixels(),
        crate::image_processing::resolve_tonemapper_override(settings, is_raw),
        settings.always_decode_raw_thumbnails,
        settings.auto_apply_lens_profile,
        settings.thumbnail_resolution(),
    )
}

/// Whether going from `previous` to `next` changes the key of any thumbnail, RAW or not.
fn thumbnail_settings_changed(previous: &AppSettings, next: &AppSettings) -> bool {
    [true, false].into_iter().any(|is_raw| {
        thumbnail_settings_key(previous, is_raw) != thumbnail_settings_key(next, is_raw)
    })
}

/// Tells the Library its thumbnails are out of date, so it asks for them again; `cleared`:
/// their cache files are gone, so it stops showing them meanwhile.
fn emit_thumbnails_invalidated(app_handle: &AppHandle, cleared: bool) {
    let _ = app_handle.emit(
        "thumbnails-invalidated",
        serde_json::json!({ "cleared": cleared }),
    );
}

/// After settings were saved: when the change alters thumbnails, drops the decoded thumbnail
/// bases (made with the old decode settings) and has the Library ask again.
pub fn invalidate_thumbnails_for_settings(
    previous: &AppSettings,
    next: &AppSettings,
    app_handle: &AppHandle,
) {
    if !thumbnail_settings_changed(previous, next) {
        return;
    }
    app_handle
        .state::<AppState>()
        .thumbnail_base_cache
        .lock()
        .unwrap()
        .clear();
    emit_thumbnails_invalidated(app_handle, false);
}

fn compute_thumbnail_cache_hash(
    path_str: &str,
    adjustments_bytes: &[u8],
    settings: &AppSettings,
) -> Option<String> {
    let (source_path, _) = parse_virtual_path(path_str);

    let img_mod_time = fs::metadata(&source_path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();

    let mut hasher = blake3::Hasher::new();
    hasher.update(THUMBNAIL_RENDERER_VERSION.as_bytes());
    hasher.update(path_str.as_bytes());
    hasher.update(&img_mod_time.to_le_bytes());
    hasher.update(adjustments_bytes);
    hasher.update(thumbnail_settings_key(settings, is_raw_file(path_str)).as_bytes());
    if !is_raw_file(path_str) {
        hasher.update(NON_RAW_THUMBNAIL_VERSION.as_bytes());
    } else if thumbnail_adjustments_unedited(adjustments_bytes) {
        hasher.update(RAW_PREVIEW_THUMBNAIL_VERSION.as_bytes());
    }
    Some(hasher.finalize().to_hex().to_string())
}

/// What the Library shows about an image's edit: the edited mark, the Super Resolution tag and
/// the finishing LUT (its mark when the LUT is not in this computer's LUT folder, the Info panel).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct EditState {
    is_edited: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_upscaled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lut: Option<crate::lut_processing::LutMark>,
}

impl EditState {
    fn of(adjustments: &Value, is_raw: bool, tonemapper_override: Option<u32>) -> Self {
        Self {
            is_edited: crate::image_processing::is_image_edited(
                adjustments,
                is_raw,
                tonemapper_override,
            ),
            is_upscaled: crate::ai_upscale::is_enabled(adjustments),
            lut: crate::lut_processing::lut_mark(adjustments),
        }
    }
}

struct ImageFileMetadata {
    edit: EditState,
    tags: Option<Vec<String>>,
    rating: u8,
    is_raw: bool,
    copy_name_suffix: Option<String>,
    xmp_stack: Option<XmpStackMetadata>,
    /// Defaults standing in until a metadata worker resolves the image.
    pending: bool,
}

/// Placeholder metadata for an image whose sidecar/XMP was handed to the metadata workers.
fn pending_image_metadata(image_path: &Path) -> ImageFileMetadata {
    ImageFileMetadata {
        edit: EditState::default(),
        tags: None,
        rating: 0,
        is_raw: crate::formats::is_raw_file(image_path),
        copy_name_suffix: None,
        xmp_stack: None,
        pending: true,
    }
}

/// `read_xmp` is false for virtual copies, which never read the image's XMP.
fn resolve_image_metadata(
    image_path: &Path,
    sidecar_path: &Path,
    read_xmp: bool,
    settings: &AppSettings,
) -> ImageFileMetadata {
    let loaded = crate::exif_processing::load_sidecar_on_sight(sidecar_path);
    let metadata = if read_xmp {
        import_xmp_on_sight(image_path, sidecar_path, loaded)
    } else {
        loaded.0
    };

    let is_raw = crate::formats::is_raw_file(image_path);
    let tm_override = crate::image_processing::resolve_tonemapper_override(settings, is_raw);
    ImageFileMetadata {
        edit: EditState::of(&metadata.adjustments, is_raw, tm_override),
        tags: metadata.tags,
        rating: metadata.rating,
        is_raw,
        copy_name_suffix: metadata.copy_name_suffix,
        xmp_stack: metadata.xmp_stack,
        pending: false,
    }
}

fn emit_image_metadata_loaded(
    app_handle: &AppHandle,
    path: &str,
    rating: u8,
    edit: &EditState,
    tags: &Option<Vec<String>>,
    xmp_stack: &Option<XmpStackMetadata>,
) {
    let _ = app_handle.emit(
        "image-metadata-loaded",
        serde_json::json!({
            "path": path,
            "rating": rating,
            "is_edited": edit.is_edited,
            "is_upscaled": edit.is_upscaled,
            "lut": edit.lut,
            "tags": tags,
            "xmpStack": xmp_stack
        }),
    );
}

fn enqueue_metadata(
    app_handle: &AppHandle,
    virtual_path: String,
    image_path: PathBuf,
    sidecar_path: PathBuf,
) {
    let state = app_handle.state::<crate::AppState>();
    let manager = &state.metadata_manager;

    let mut pending = manager.pending.lock().unwrap();
    if !pending.insert(sidecar_path.clone()) {
        return;
    }
    state
        .background_activity
        .update(app_handle, |tasks| tasks.start(TaskKind::PhotoInfo, 1));
    drop(pending);

    manager.queue.lock().unwrap().push_back(PendingMetadata {
        virtual_path,
        image_path,
        sidecar_path,
    });
    manager.cvar.notify_one();
}

fn clear_pending_metadata(app_handle: &AppHandle) {
    let state = app_handle.state::<crate::AppState>();
    let manager = &state.metadata_manager;
    let cancelled_sidecars: Vec<PathBuf> = manager
        .queue
        .lock()
        .unwrap()
        .drain(..)
        .map(|item| item.sidecar_path)
        .collect();
    if cancelled_sidecars.is_empty() {
        return;
    }

    // Keep entries owned by workers in `pending`: they cannot be cancelled and
    // removing them would allow the same sidecar to be scheduled twice by a
    // rapid folder switch. Only queued items are safe to release.
    let mut pending = manager.pending.lock().unwrap();
    for sidecar_path in &cancelled_sidecars {
        pending.remove(sidecar_path);
    }
    state.background_activity.update(app_handle, |tasks| {
        tasks.drop_photos(TaskKind::PhotoInfo, cancelled_sidecars.len());
        if pending.is_empty() {
            tasks.finish(TaskKind::PhotoInfo);
        }
    });
}

// Not compute-heavy — these threads mostly block waiting on iCloud to
// materialize a file, not burning CPU — so a small fixed pool is enough and
// doesn't need a user-facing setting the way thumbnail_worker_threads does.
const METADATA_WORKER_THREADS: usize = 4;
const RECURSIVE_BACKGROUND_METADATA_THRESHOLD: usize = 500;

fn should_defer_metadata(image_count: usize) -> bool {
    image_count >= RECURSIVE_BACKGROUND_METADATA_THRESHOLD
}

pub fn start_metadata_workers(app_handle: tauri::AppHandle) {
    let state = app_handle.state::<crate::AppState>();
    let manager = state.metadata_manager.clone();

    for _ in 0..METADATA_WORKER_THREADS {
        let app_clone = app_handle.clone();
        let manager_clone = manager.clone();

        std::thread::spawn(move || {
            // Low priority, but without waiting for interactive work: the Library shows and
            // filters by what these read (owner 2026-12-30).
            crate::image_preload::set_current_thread_background(true);
            let mut settings = load_settings(app_clone.clone()).unwrap_or_default();
            loop {
                let (item, resumed_from_idle) = {
                    let mut queue = manager_clone.queue.lock().unwrap();
                    let mut resumed_from_idle = false;
                    while queue.is_empty() {
                        resumed_from_idle = true;
                        queue = manager_clone.cvar.wait(queue).unwrap();
                    }
                    (queue.pop_front().unwrap(), resumed_from_idle)
                };

                if resumed_from_idle {
                    settings = load_settings(app_clone.clone()).unwrap_or_default();
                }
                let enable_xmp_sync = settings.enable_xmp_sync.unwrap_or(false);

                let metadata = resolve_image_metadata(
                    &item.image_path,
                    &item.sidecar_path,
                    enable_xmp_sync && !item.virtual_path.contains("?vc="),
                    &settings,
                );

                emit_image_metadata_loaded(
                    &app_clone,
                    &item.virtual_path,
                    metadata.rating,
                    &metadata.edit,
                    &metadata.tags,
                    &metadata.xmp_stack,
                );

                let mut pending = manager_clone.pending.lock().unwrap();
                pending.remove(&item.sidecar_path);
                app_clone
                    .state::<AppState>()
                    .background_activity
                    .update(&app_clone, |tasks| {
                        tasks.advance(TaskKind::PhotoInfo);
                        if pending.is_empty() {
                            tasks.finish(TaskKind::PhotoInfo);
                        }
                    });
            }
        });
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub adjustments: Value,
    #[serde(rename = "includeMasks", skip_serializing_if = "Option::is_none")]
    pub include_masks: Option<bool>,
    #[serde(
        rename = "includeCropTransform",
        skip_serializing_if = "Option::is_none"
    )]
    pub include_crop_transform: Option<bool>,
    #[serde(rename = "presetType", skip_serializing_if = "Option::is_none")]
    pub preset_type: Option<String>,
}

#[derive(Serialize)]
struct ExportPresetFile<'a> {
    creator: &'a str,
    presets: &'a [PresetItem],
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PresetFolder {
    pub id: String,
    pub name: String,
    pub children: Vec<Preset>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub enum PresetItem {
    Preset(Preset),
    Folder(PresetFolder),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PresetFile {
    pub presets: Vec<PresetItem>,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PresetImportFailure {
    pub file_name: String,
    pub error: String,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PresetImportResult {
    pub presets: Vec<PresetItem>,
    pub failures: Vec<PresetImportFailure>,
}

#[derive(Debug)]
pub enum ReadFileError {
    Io(std::io::Error),
    Locked,
    Empty,
    NotFound,
    Invalid,
}

impl fmt::Display for ReadFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadFileError::Io(err) => write!(f, "IO error: {}", err),
            ReadFileError::Locked => write!(f, "File is locked"),
            ReadFileError::Empty => write!(f, "File is empty"),
            ReadFileError::NotFound => write!(f, "File not found"),
            ReadFileError::Invalid => write!(f, "Invalid file"),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ImageFile {
    pub path: String,
    modified: u64,
    /// The source file's size in bytes; missing in catalog snapshots saved before `1.127.1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<u64>,
    #[serde(flatten)]
    edit: EditState,
    rating: u8,
    tags: Option<Vec<String>>,
    exif: Option<HashMap<String, String>>,
    is_virtual_copy: bool,
    is_cloud_placeholder: bool,
    is_raw: bool,
    group_id: Option<String>,
    #[serde(rename = "xmpStack")]
    xmp_stack: Option<XmpStackMetadata>,
    /// Rating, edit state, tags, and stack are placeholders until the metadata
    /// workers emit `image-metadata-loaded` for this image.
    #[serde(
        rename = "metadataPending",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    metadata_pending: bool,
}

/// Starts a folder listing. Older listings and EXIF reads stop at their next image,
/// so a folder the user has left no longer competes with the one being opened.
fn begin_library_scan(app_handle: &AppHandle) -> usize {
    app_handle
        .state::<crate::AppState>()
        .library_scan_generation
        .fetch_add(1, Ordering::AcqRel)
        + 1
}

fn is_library_scan_current(state: &crate::AppState, generation: usize) -> bool {
    state.library_scan_generation.load(Ordering::Acquire) == generation
}

/// Returned by a listing that a newer listing superseded; the frontend ignores it.
const LIBRARY_SCAN_SUPERSEDED: &str = "Folder listing superseded by a newer one";

fn make_group_key(source_path: &Path) -> String {
    let parent = source_path.parent().unwrap_or(Path::new(""));
    let stem = source_path.file_stem().unwrap_or_default();
    format!("{}/{}", parent.to_string_lossy(), stem.to_string_lossy())
}

fn assign_group_ids(files: &mut [ImageFile], settings: &crate::app_settings::AppSettings) {
    let require_matching_exif = settings.require_matching_exif.unwrap_or(false);
    let group_edited_files = settings.group_edited_files.unwrap_or(true);

    #[derive(Clone)]
    struct Candidate {
        index: usize,
        source_path: PathBuf,
        key: String,
    }

    let candidates: Vec<Candidate> = files
        .iter()
        .enumerate()
        .filter(|(_, file)| !file.is_virtual_copy && (group_edited_files || !file.edit.is_edited))
        .map(|(index, file)| {
            let (source_path, _) = parse_virtual_path(&file.path);
            let key = make_group_key(&source_path);
            Candidate {
                index,
                source_path,
                key,
            }
        })
        .collect();

    let mut stem_groups: HashMap<String, Vec<Candidate>> = HashMap::new();
    for candidate in candidates {
        stem_groups
            .entry(candidate.key.clone())
            .or_default()
            .push(candidate);
    }

    if require_matching_exif {
        let groupable_paths: Vec<PathBuf> = stem_groups
            .values()
            .filter(|candidates| candidates.len() >= 2)
            .flat_map(|candidates| candidates.iter().map(|c| c.source_path.clone()))
            .collect();
        let exif_dates: HashMap<PathBuf, Option<NaiveDateTime>> = groupable_paths
            .par_iter()
            .map(|p| {
                (
                    p.clone(),
                    crate::exif_processing::try_get_exif_creation_date(p),
                )
            })
            .collect();

        stem_groups.retain(|_, candidates| {
            if candidates.len() < 2 {
                return false;
            }
            let first = exif_dates
                .get(&candidates[0].source_path)
                .copied()
                .flatten();
            if first.is_none() {
                return false;
            }
            candidates
                .iter()
                .skip(1)
                .all(|c| exif_dates.get(&c.source_path).copied().flatten() == first)
        });
    } else {
        stem_groups.retain(|_, candidates| candidates.len() >= 2);
    }

    for (key, candidates) in stem_groups {
        for candidate in candidates {
            files[candidate.index].group_id = Some(key.clone());
        }
    }
}

pub(crate) fn sanitize_filename_suffix(suffix: &str) -> String {
    suffix
        .trim()
        .chars()
        .filter(|character| {
            !character.is_control()
                && !matches!(
                    character,
                    '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '&' | '%' | '#'
                )
        })
        .collect()
}

pub fn parse_virtual_path(virtual_path: &str) -> (PathBuf, PathBuf) {
    let (source_path_str, copy_id) = if let Some((base, id)) = virtual_path.rsplit_once("?vc=") {
        (
            base.to_string(),
            Some(id.split('&').next().unwrap_or(id).to_string()),
        )
    } else {
        (virtual_path.to_string(), None)
    };

    let source_path = PathBuf::from(source_path_str);

    let sidecar_filename = if let Some(id) = copy_id {
        format!(
            "{}.{}.tirdata",
            source_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
            id
        )
    } else {
        format!(
            "{}.tirdata",
            source_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
        )
    };

    let sidecar_path = source_path.with_file_name(sidecar_filename);
    (source_path, sidecar_path)
}

pub(crate) fn parse_sidecar_filename(file_name: &str) -> Option<(String, Option<String>)> {
    let base = file_name.strip_suffix(".tirdata")?;
    if base.len() >= 7 && base.as_bytes()[base.len() - 7] == b'.' {
        let id = &base[base.len() - 6..];
        if id.chars().all(|character| character.is_ascii_hexdigit()) {
            return Some((base[..base.len() - 7].to_string(), Some(id.to_string())));
        }
    }
    Some((base.to_string(), None))
}

/// `dir/stem.ext`, or `dir/stem_N.ext` with the first free N, for a generated
/// image (HDR, panorama, collage). A name is free only without a file, a
/// `.tirdata` sidecar (also of a virtual copy), or an XMP, so a new result
/// neither replaces an earlier one nor inherits its stale edits.
pub fn unique_output_path(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    unique_output_path_avoiding(dir, stem, extension, |_| false)
}

/// [`unique_output_path`] that also passes over every path `is_claimed`
/// reports, e.g. names an export batch has already given to earlier photos.
pub fn unique_output_path_avoiding(
    dir: &Path,
    stem: &str,
    extension: &str,
    is_claimed: impl Fn(&Path) -> bool,
) -> PathBuf {
    let sidecar_sources: HashSet<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| parse_sidecar_filename(&name.to_lowercase()).map(|(source, _)| source))
        .collect();
    (0_u64..)
        .map(|counter| match counter {
            0 => format!("{stem}.{extension}"),
            _ => format!("{stem}_{counter}.{extension}"),
        })
        .map(|name| (dir.join(&name), name))
        .find(|(path, name)| {
            !path.exists()
                && !is_claimed(path)
                && !sidecar_sources.contains(&name.to_lowercase())
                && !xmp_sidecar_candidates(path)
                    .is_some_and(|candidates| candidates.iter().flatten().any(|xmp| xmp.is_file()))
        })
        .map(|(path, _)| path)
        .expect("an unbounded counter always finds a free name")
}

/// True for `<image_filename>.tirdata` and its virtual-copy sidecars, but not for the sidecar of
/// another image whose name merely starts with `image_filename` (e.g. `IMG.CR2.jpg.tirdata`).
fn is_sidecar_of(sidecar_filename: &str, image_filename: &str) -> bool {
    parse_sidecar_filename(sidecar_filename).is_some_and(|(name, _)| name == image_filename)
}

#[cfg(test)]
mod output_naming_tests {
    use std::collections::HashMap;

    use crate::lens_correction::LensCorrectionVersion;

    use super::{
        DC_CREATOR, DC_RIGHTS, DC_SUBJECT, LOCAL_ONLY_ADJUSTMENT_KEYS, LR_HIERARCHICAL_SUBJECT,
        MONOCHROME_MIX_KEY, MergeSource, XMP_METADATA_FIELDS, XmpFolderRead,
        apply_preset_adjustments_to_path, apply_xmp_label, collect_preset_batch_folder_paths,
        compute_thumbnail_cache_hash, delete_files_from_disk_blocking, deletion_stem_for,
        ensure_transfer_destination_free, extract_app_xmp_value, extract_xmp_array,
        extract_xmp_label, extract_xmp_stack, find_all_associated_files,
        generate_filename_from_template, import_rapidraw_sidecars_blocking, is_sidecar_of,
        merge_sources_of, names_by_folder, parse_sidecar_filename, parse_virtual_path,
        photo_sidecars, read_xmp_from_folder_blocking, read_xmp_metadata_fields,
        record_merge_sources, sanitize_filename_suffix, set_app_xmp_value, set_xmp_metadata_field,
        sync_metadata_from_xmp, sync_metadata_to_xmp, thumbnail_adjustments_unedited,
        thumbnail_settings_changed, update_exif_fields_for_path, walk_folders,
        write_xmp_metadata_fields, xmp_metadata_field,
    };
    use crate::app_settings::AppSettings;
    use crate::image_processing::ImageMetadata;
    use base64::{Engine as _, engine::general_purpose};
    use serde_json::Value;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;

    #[test]
    fn sanitizes_suffix_without_adding_or_removing_valid_separators() {
        assert_eq!(sanitize_filename_suffix("  _web-copy  "), "_web-copy");
        assert_eq!(sanitize_filename_suffix("_bad/name?"), "_badname");
    }

    #[test]
    fn virtual_copy_display_name_does_not_change_its_sidecar_path() {
        let (source, sidecar) = parse_virtual_path("/photos/image.raw?vc=abc123&name=_select");

        assert_eq!(source, PathBuf::from("/photos/image.raw"));
        assert_eq!(sidecar, PathBuf::from("/photos/image.raw.abc123.tirdata"));
    }

    #[test]
    fn tirdata_names_distinguish_primary_and_virtual_copy_sidecars() {
        assert_eq!(
            parse_sidecar_filename("image.jpg.abc123.tirdata"),
            Some(("image.jpg".to_string(), Some("abc123".to_string())))
        );
        assert_eq!(
            parse_sidecar_filename("image.jpg.tirdata"),
            Some(("image.jpg".to_string(), None))
        );
        assert_eq!(parse_sidecar_filename("image.jpg"), None);
    }

    #[test]
    fn thumbnail_cache_hash_changes_with_persisted_adjustments() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, b"image bytes").unwrap();
        let image_path = image.to_string_lossy();

        let settings = AppSettings::default();
        let original = compute_thumbnail_cache_hash(&image_path, b"{}", &settings).unwrap();
        let edited =
            compute_thumbnail_cache_hash(&image_path, br#"{"brightness":0.5}"#, &settings).unwrap();

        assert_ne!(original, edited);
    }

    #[test]
    fn thumbnail_cache_hash_changes_with_resolution_and_hot_pixels() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, b"image bytes").unwrap();
        let image_path = image.to_string_lossy();
        let hash = |settings: &AppSettings| {
            compute_thumbnail_cache_hash(&image_path, b"{}", settings).unwrap()
        };

        let settings = AppSettings::default();
        let larger = AppSettings {
            thumbnail_resolution: Some(1080),
            ..AppSettings::default()
        };
        let hot_pixels_kept = AppSettings {
            remove_hot_pixels: Some(false),
            ..AppSettings::default()
        };

        assert_ne!(hash(&settings), hash(&larger));
        assert_ne!(hash(&settings), hash(&hot_pixels_kept));
        // An unset resolution is the 720 default, not a different key.
        let unset = AppSettings {
            thumbnail_resolution: None,
            ..AppSettings::default()
        };
        assert_eq!(hash(&settings), hash(&unset));
    }

    #[test]
    fn unedited_raw_thumbnails_are_told_apart_by_their_saved_adjustments() {
        for unedited in [&b""[..], b"null", b"{}", br#"{"rating":3}"#] {
            assert!(thumbnail_adjustments_unedited(unedited), "{unedited:?}");
        }
        for edited in [
            &br#"{"exposure":0.5}"#[..],
            br#"{"rating":3,"contrast":10}"#,
            b"[]",
        ] {
            assert!(!thumbnail_adjustments_unedited(edited), "{edited:?}");
        }
    }

    #[test]
    fn thumbnail_settings_change_only_for_settings_in_the_key() {
        let settings = AppSettings::default();
        let other_panel = AppSettings {
            left_panel_width: Some(400),
            ..AppSettings::default()
        };
        let non_raw_tone_mapper = AppSettings {
            tonemapper_override_enabled: Some(true),
            default_non_raw_tonemapper: Some(crate::tone_mapping::TONE_MAPPER_NATURAL.to_string()),
            ..AppSettings::default()
        };

        assert!(!thumbnail_settings_changed(&settings, &other_panel));
        assert!(thumbnail_settings_changed(&settings, &non_raw_tone_mapper));
    }

    #[test]
    fn rapidraw_sidecar_import_is_validated_non_destructive_and_never_overwrites() {
        let folder = tempfile::tempdir().unwrap();
        let rapidraw_sidecar = folder.path().join("image.jpg.rrdata");
        let this_is_raw_sidecar = folder.path().join("image.jpg.tirdata");
        let invalid_sidecar = folder.path().join("broken.jpg.rrdata");
        let rapidraw_exif = folder.path().join("image.jpg.rrexif");
        let initial_metadata = ImageMetadata {
            rating: 4,
            ..ImageMetadata::default()
        };
        let initial_json = serde_json::to_string(&initial_metadata).unwrap();
        fs::write(&rapidraw_sidecar, &initial_json).unwrap();
        fs::write(&invalid_sidecar, "not json").unwrap();
        fs::write(&rapidraw_exif, "legacy").unwrap();

        let first = import_rapidraw_sidecars_blocking(folder.path().to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(first.imported, 1);
        assert_eq!(first.skipped, 0);
        assert_eq!(first.invalid, 1);
        assert_eq!(first.failed, 0);
        assert_eq!(
            fs::read_to_string(&this_is_raw_sidecar).unwrap(),
            initial_json
        );

        let changed_json = serde_json::to_string(&ImageMetadata {
            rating: 1,
            ..ImageMetadata::default()
        })
        .unwrap();
        fs::write(&rapidraw_sidecar, &changed_json).unwrap();
        let second =
            import_rapidraw_sidecars_blocking(folder.path().to_string_lossy().into_owned())
                .unwrap();
        assert_eq!(second.imported, 0);
        assert_eq!(second.skipped, 1);
        assert_eq!(second.invalid, 1);
        assert_eq!(second.failed, 0);
        assert_eq!(
            fs::read_to_string(&this_is_raw_sidecar).unwrap(),
            initial_json
        );
        assert_eq!(fs::read_to_string(&rapidraw_sidecar).unwrap(), changed_json);
        assert_eq!(fs::read_to_string(&rapidraw_exif).unwrap(), "legacy");
    }

    #[test]
    fn preset_batch_folder_discovery_respects_recursion_and_virtual_copies() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, []).unwrap();
        fs::write(folder.path().join("image.jpg.tirdata"), "{}").unwrap();
        fs::write(folder.path().join("image.jpg.abc123.tirdata"), "{}").unwrap();

        let nested = folder.path().join("nested");
        fs::create_dir(&nested).unwrap();
        let nested_image = nested.join("nested.jpg");
        fs::write(&nested_image, []).unwrap();

        let folder_path = folder.path().to_string_lossy().into_owned();
        let cancellation_token = AtomicBool::new(false);
        let (direct, direct_failures) = collect_preset_batch_folder_paths(
            std::slice::from_ref(&folder_path),
            false,
            &cancellation_token,
        );
        assert_eq!(direct_failures, 0);
        assert!(direct.contains(image.to_string_lossy().as_ref()));
        assert!(direct.contains(&format!("{}?vc=abc123", image.to_string_lossy())));
        assert!(!direct.contains(nested_image.to_string_lossy().as_ref()));

        let (recursive, recursive_failures) = collect_preset_batch_folder_paths(
            &[folder_path.clone(), nested.to_string_lossy().into_owned()],
            true,
            &cancellation_token,
        );
        assert_eq!(recursive_failures, 0);
        assert!(recursive.contains(nested_image.to_string_lossy().as_ref()));
        assert_eq!(
            recursive.len(),
            3,
            "overlapping folders must be deduplicated"
        );
    }

    #[test]
    fn several_folders_list_each_photo_once_and_name_a_missing_one() {
        let root = tempfile::tempdir().unwrap();
        let path_of = |name: &str| root.path().join(name).to_string_lossy().into_owned();
        for folder in ["day1", "day1/raw", "day1/.hidden", "day2"] {
            fs::create_dir(root.path().join(folder)).unwrap();
        }
        for photo in [
            "day1/a.jpg",
            "day1/raw/b.jpg",
            "day1/.hidden/x.jpg",
            "day2/c.jpg",
        ] {
            fs::write(root.path().join(photo), []).unwrap();
        }
        let folders = ["day1", "day1/raw", "gone", "day2"].map(path_of);
        let listed = |recursive| {
            let walked = walk_folders(&folders, recursive, || true).unwrap();
            assert_eq!(walked.unavailable, [path_of("gone")]);
            let mut names: Vec<_> = walked.tasks.into_iter().map(|t| t.file_name).collect();
            names.sort();
            names
        };
        assert_eq!(listed(false), ["a.jpg", "b.jpg", "c.jpg"]);
        assert_eq!(listed(true), ["a.jpg", "b.jpg", "c.jpg"]);
        assert!(walk_folders(&folders, true, || false).is_err());
    }

    #[test]
    fn preset_batch_merges_adjustments_and_round_trips_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, []).unwrap();
        let existing = ImageMetadata {
            adjustments: serde_json::json!({ "exposure": 1.0, "contrast": 12.0 }),
            rating: 4,
            tags: Some(vec!["user:keep".to_string()]),
            ..ImageMetadata::default()
        };
        fs::write(
            folder.path().join("image.jpg.tirdata"),
            serde_json::to_string_pretty(&existing).unwrap(),
        )
        .unwrap();
        let settings = AppSettings {
            enable_xmp_sync: Some(true),
            create_xmp_if_missing: Some(true),
            ..AppSettings::default()
        };

        let turns_on_ai_result = apply_preset_adjustments_to_path(
            image.to_string_lossy().as_ref(),
            &serde_json::json!({
                "exposure": 2.5,
                "saturation": 18.0,
                MONOCHROME_MIX_KEY: { "blues": -60.0 },
            }),
            "Preset: Test",
            &settings,
            None,
            &|_| Err("no AI models in tests".to_string()),
        )
        .unwrap();
        assert!(!turns_on_ai_result, "the preset turns on no AI result");

        let merged = crate::exif_processing::load_sidecar(&folder.path().join("image.jpg.tirdata"));
        assert_eq!(merged.adjustments["exposure"], 2.5);
        assert_eq!(merged.adjustments["contrast"], 12.0);
        assert_eq!(merged.adjustments["saturation"], 18.0);
        assert_eq!(merged.rating, 4);
        assert_eq!(merged.tags.as_deref().unwrap(), ["user:keep".to_string()]);

        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut imported, true));
        assert_eq!(imported.adjustments["exposure"], 2.5);
        assert_eq!(imported.adjustments["contrast"], 12.0);
        assert_eq!(imported.adjustments["saturation"], 18.0);
        assert_eq!(imported.adjustments[MONOCHROME_MIX_KEY]["blues"], -60.0);
    }

    #[test]
    fn generated_effect_maps_stay_local_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("portrait.jpg");
        fs::write(&image, []).unwrap();
        let lights = serde_json::json!([{ "id": "light-1", "x": 0.25, "y": 0.75 }]);
        // The Remove Brush's strokes are editable state, synced like the lights (Plan item 169).
        let remove_lines = serde_json::json!([{
            "tool": "brush", "brushSize": 0.1, "feather": 0.5, "flow": 40, "density": 80,
            "points": [{ "x": 0.2, "y": 0.4 }, { "x": 0.3, "y": 0.45 }],
        }]);
        // So are a mask's smart strokes, their Tolerance and how strokes build up (Plan item 176).
        let masks = serde_json::json!([{ "id": "mask-1", "subMasks": [{
            "id": "brush-1", "type": "brush", "parameters": {
                "tolerance": 45, "rotation": 1.5, "flipHorizontal": true,
                "flipVertical": false, "orientationSteps": 1,
                "lines": [{
                    "tool": "brush", "brushSize": 80, "feather": 0.5, "smart": true,
                    "buildUp": true, "points": [{ "x": 20, "y": 40 }],
                }],
            },
        }] }]);
        let local = ImageMetadata {
            adjustments: serde_json::json!({
                "masks": masks,
                "relightEnabled": true,
                "relightLights": lights,
                "relightRemoveLines": remove_lines,
                "relightNormalMap": "data:image/png;space=source;base64,AAAA",
                "fogEnabled": true,
                "fogDepthMap": "data:image/png;space=source;base64,BBBB",
                "lensBlurDepthMap": "data:image/png;space=source;base64,CCCC",
                "motionBlurDepthEnabled": true,
                "motionBlurDepthMap": "data:image/png;space=source;base64,DDDD",
            }),
            ..ImageMetadata::default()
        };

        sync_metadata_to_xmp(&image, &local, true);
        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        let encoded = extract_app_xmp_value(&xmp, "Adjustments").unwrap();
        let portable: Value =
            serde_json::from_slice(&general_purpose::STANDARD.decode(encoded).unwrap()).unwrap();
        for key in LOCAL_ONLY_ADJUSTMENT_KEYS {
            assert!(
                portable.get(key).is_none(),
                "{key} must not be written to XMP"
            );
        }
        assert_eq!(portable["relightLights"], lights);
        assert_eq!(portable["fogEnabled"], true);
        assert_eq!(portable["motionBlurDepthEnabled"], true);

        let mut other_device = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut other_device, true));
        assert!(other_device.adjustments.get("relightNormalMap").is_none());
        assert_eq!(other_device.adjustments["relightLights"], lights);
        assert_eq!(other_device.adjustments["relightRemoveLines"], remove_lines);
        assert_eq!(other_device.adjustments["masks"], masks);

        let mut same_device = local.clone();
        sync_metadata_from_xmp(&image, &mut same_device, true);
        for key in LOCAL_ONLY_ADJUSTMENT_KEYS {
            assert_eq!(same_device.adjustments[key], local.adjustments[key]);
        }
    }

    #[test]
    fn sidecar_matching_ignores_other_images_with_longer_names() {
        assert!(is_sidecar_of("IMG.CR2.tirdata", "IMG.CR2"));
        assert!(is_sidecar_of("IMG.CR2.abc123.tirdata", "IMG.CR2"));
        assert!(!is_sidecar_of("IMG.CR2.jpg.tirdata", "IMG.CR2"));
        assert!(!is_sidecar_of("IMG.CR2.jpg.abc123.tirdata", "IMG.CR2"));
        assert!(!is_sidecar_of("IMG.CR2.xmp", "IMG.CR2"));

        let folder = tempfile::tempdir().unwrap();
        for name in [
            "IMG.CR2",
            "IMG.CR2.tirdata",
            "IMG.CR2.abc123.tirdata",
            "IMG.CR2.jpg",
            "IMG.CR2.jpg.tirdata",
        ] {
            fs::write(folder.path().join(name), []).unwrap();
        }
        let mut associated: Vec<String> = find_all_associated_files(&folder.path().join("IMG.CR2"))
            .unwrap()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        associated.sort();
        assert_eq!(
            associated,
            ["IMG.CR2", "IMG.CR2.abc123.tirdata", "IMG.CR2.tirdata"]
        );
    }

    /// One listing of the folder finds the sidecars of every deleted photo in it, and none of
    /// a photo whose name merely starts with a deleted one's.
    #[test]
    fn deleting_photos_lists_each_folder_once_for_their_sidecars() {
        let folder = tempfile::tempdir().unwrap();
        for name in [
            "IMG_1.CR2",
            "IMG_1.CR2.tirdata",
            "IMG_1.CR2.abc123.tirdata",
            "IMG_2.JPG",
            "IMG_2.JPG.tirdata",
            "IMG_1.CR2.jpg.tirdata",
            "IMG_3.JPG.tirdata",
        ] {
            fs::write(folder.path().join(name), []).unwrap();
        }
        let photos = names_by_folder(
            ["IMG_1.CR2", "IMG_2.JPG"].map(|name| folder.path().join(name)),
            |photo| Some(photo.file_name()?.to_string_lossy().into_owned()),
        );
        assert_eq!(photos.len(), 1);

        let mut sidecars: Vec<String> = photo_sidecars(&photos)
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        sidecars.sort();
        assert_eq!(
            sidecars,
            [
                "IMG_1.CR2.abc123.tirdata",
                "IMG_1.CR2.tirdata",
                "IMG_2.JPG.tirdata"
            ]
        );
    }

    /// A deleted RAW takes the shared XMP when only its JPEG or HEIF stays (Plan item 157,
    /// decision 4); a deleted JPEG leaves it to the RAW, and the last photo of the name takes it.
    #[test]
    fn a_deleted_raw_takes_the_shared_xmp_unless_another_raw_of_its_name_stays() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        let names = "A.RAF A.HIF A.xmp A.HIF.xmp B.RAF B.JPG B.xmp C.RAF C.DNG C.JPG C.xmp D.RAF \
                     D.JPG D.xmp";
        for name in names.split_whitespace() {
            fs::write(path(name), []).unwrap();
        }
        let delete = |names: &[&str]| {
            let paths: Vec<String> = names
                .iter()
                .map(|name| path(name).to_string_lossy().into_owned())
                .collect();
            delete_files_from_disk_blocking(&paths, true);
        };

        delete(&["A.RAF", "B.JPG", "C.RAF", "D.RAF", "D.JPG"]);

        assert!(!path("A.xmp").exists(), "the RAW's XMP goes with it");
        assert!(path("A.HIF.xmp").exists(), "the HEIF's own XMP stays");
        assert!(path("B.xmp").exists(), "the RAW keeps its XMP");
        assert!(path("C.xmp").exists(), "another RAW of the name keeps it");
        assert!(!path("D.xmp").exists(), "the last photo takes it");
    }

    #[test]
    fn deleting_with_associated_files_takes_the_xmps_of_the_name() {
        assert_eq!(deletion_stem_for("IMG_1.CR3.xmp"), Some("IMG_1"));
        assert_eq!(deletion_stem_for("IMG_1.XMP"), Some("IMG_1"));
        assert_eq!(deletion_stem_for("IMG_1.JPG.tirdata"), Some("IMG_1"));
        assert_eq!(deletion_stem_for("notes.txt"), None);
    }

    #[test]
    fn transfer_rejects_destinations_already_planned() {
        let folder = tempfile::tempdir().unwrap();
        let destination = folder.path().join("IMG_1.CR2");
        let planned = vec![(PathBuf::from("/a/IMG_1.CR2"), destination.clone())];

        assert!(ensure_transfer_destination_free(&destination, &[]).is_ok());
        assert!(ensure_transfer_destination_free(&destination, &planned).is_err());
        let other_case = folder.path().join("img_1.cr2");
        let error = ensure_transfer_destination_free(&other_case, &planned).unwrap_err();
        assert!(error.contains("same name as IMG_1.CR2"));

        let existing = folder.path().join("IMG_2.CR2");
        fs::write(&existing, []).unwrap();
        assert!(ensure_transfer_destination_free(&existing, &[]).is_err());
    }

    #[test]
    fn tags_with_xml_and_replacement_characters_round_trip_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, []).unwrap();
        let tags = vec![
            "user:R&D".to_string(),
            "user:<draft>".to_string(),
            "user:cost $5".to_string(),
            "user:$0".to_string(),
        ];
        let metadata = ImageMetadata {
            tags: Some(tags.clone()),
            ..ImageMetadata::default()
        };

        // The second write replaces the existing subject bag, where "$0" used to expand.
        sync_metadata_to_xmp(&image, &metadata, true);
        sync_metadata_to_xmp(&image, &metadata, true);
        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert!(xmp.contains("<rdf:li>R&amp;D</rdf:li>"));
        assert!(xmp.contains("<rdf:li>&lt;draft&gt;</rdf:li>"));
        assert!(!xmp.contains("user:"));
        assert_eq!(xmp.matches("<dc:subject>").count(), 1);
        assert_eq!(xmp.matches("<lr:hierarchicalSubject").count(), 1);

        let mut imported = ImageMetadata::default();
        sync_metadata_from_xmp(&image, &mut imported, true);
        assert_eq!(imported.tags, Some(tags));
    }

    #[test]
    fn keyword_paths_and_ai_keywords_round_trip_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, []).unwrap();
        let tags = vec!["sky".to_string(), "user:places|germany|berlin".to_string()];
        let metadata = ImageMetadata {
            tags: Some(tags.clone()),
            ..ImageMetadata::default()
        };

        sync_metadata_to_xmp(&image, &metadata, true);
        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert_eq!(
            extract_xmp_array(&xmp, DC_SUBJECT),
            ["sky", "places", "germany", "berlin"]
        );
        assert_eq!(
            extract_xmp_array(&xmp, LR_HIERARCHICAL_SUBJECT),
            ["places|germany|berlin"]
        );

        let mut imported = ImageMetadata::default();
        sync_metadata_from_xmp(&image, &mut imported, true);
        let mut imported_tags = imported.tags.unwrap();
        imported_tags.sort();
        assert_eq!(imported_tags, ["sky", "user:places|germany|berlin"]);

        // Removing every keyword removes both keyword bags.
        sync_metadata_to_xmp(&image, &ImageMetadata::default(), true);
        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert!(!xmp.contains("<dc:subject"));
        assert!(!xmp.contains("<lr:hierarchicalSubject"));
    }

    /// Plan item 155: a slot travels as the set's name plus the ThisIsRAW slot, a Custom label
    /// exactly as stored; neither becomes a keyword.
    #[test]
    fn colour_labels_round_trip_with_their_slot_and_custom_labels_exactly() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, []).unwrap();
        let written = |tags: &[&str]| {
            let metadata = ImageMetadata {
                tags: Some(tags.iter().map(|tag| tag.to_string()).collect()),
                ..ImageMetadata::default()
            };
            let digests = sync_metadata_to_xmp(&image, &metadata, true).unwrap();
            let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
            (digests.label, xmp)
        };

        let (label, xmp) = written(&["color:blue"]);
        assert_eq!(label.as_deref(), Some("Blue"));
        assert_eq!(extract_xmp_label(&xmp).as_deref(), Some("Blue"));
        assert_eq!(
            extract_app_xmp_value(&xmp, "Label").as_deref(),
            Some("blue")
        );
        assert!(!xmp.contains("<dc:subject"));

        let (label, xmp) = written(&["color:Client Pick"]);
        assert_eq!(label.as_deref(), Some("Client Pick"));
        assert_eq!(extract_xmp_label(&xmp).as_deref(), Some("Client Pick"));
        assert_eq!(extract_app_xmp_value(&xmp, "Label"), None);
        let mut imported = ImageMetadata::default();
        sync_metadata_from_xmp(&image, &mut imported, true);
        assert_eq!(imported.tags.unwrap(), ["color:Client Pick"]);
        assert_eq!(imported.xmp_label.as_deref(), Some("Client Pick"));

        let (label, xmp) = written(&[]);
        assert_eq!(label, None);
        assert_eq!(extract_xmp_label(&xmp), None);
        assert_eq!(extract_app_xmp_value(&xmp, "Label"), None);
    }

    /// Plan item 155, decision 12: TIR's saved slot wins over a label another app changed.
    #[test]
    fn thisisraws_slot_wins_over_a_label_changed_elsewhere() {
        let labels = crate::color_labels::ColorLabels::default();
        let xmp = r#"<rdf:Description>
 <xmp:Label>Red</xmp:Label>
 <rr:Label xmlns:rr="https://colrbent.com/ns/this-is-raw/1.0/">blue</rr:Label>
</rdf:Description>"#;
        let mut tags = vec!["color:blue".to_string()];
        let mut metadata = ImageMetadata::default();
        assert!(apply_xmp_label(xmp, &mut tags, &mut metadata, &labels));
        assert_eq!(tags, ["color:blue"]);
        assert_eq!(metadata.xmp_label.as_deref(), Some("Red"));

        // Without the slot, the text goes through the sets.
        let xmp = "<rdf:Description><xmp:Label>to print</xmp:Label></rdf:Description>";
        apply_xmp_label(xmp, &mut tags, &mut metadata, &labels);
        assert_eq!(tags, ["color:purple"]);
    }

    /// Plan item 155, decision 11: a text two sets give different colours gets the fixed
    /// order's colour and a marker, which a later different label drops.
    #[test]
    fn an_ambiguous_label_is_marked_until_the_label_changes() {
        let mine = crate::color_labels::LabelSet {
            id: "mine".to_string(),
            name: "Mine".to_string(),
            names: ["", "", "", "Select", ""].map(str::to_string).to_vec(),
        };
        let labels = crate::color_labels::ColorLabels::new(None, &[mine]);
        let xmp = "<rdf:Description><xmp:Label>Select</xmp:Label></rdf:Description>";
        let mut tags = Vec::new();
        let mut metadata = ImageMetadata::default();
        apply_xmp_label(xmp, &mut tags, &mut metadata, &labels);
        assert_eq!(tags, ["color:blue"]);
        let marker = crate::color_labels::AmbiguousLabel {
            text: "Select".to_string(),
            slot: "blue".to_string(),
        };
        assert_eq!(metadata.ambiguous_label.as_ref(), Some(&marker));

        metadata.tags = Some(tags);
        crate::color_labels::drop_stale_marker(&mut metadata);
        assert_eq!(metadata.ambiguous_label.as_ref(), Some(&marker));
        metadata.tags = Some(vec!["color:green".to_string()]);
        crate::color_labels::drop_stale_marker(&mut metadata);
        assert_eq!(metadata.ambiguous_label, None);
    }

    /// Plan item 155, decision 16: a Custom label stored in lowercase before item 145 gets its
    /// exact text back from the XMP; one stored with its case is kept.
    #[test]
    fn an_old_lowercase_custom_label_takes_its_case_from_the_xmp() {
        let labels = crate::color_labels::ColorLabels::default();
        let xmp = "<rdf:Description><xmp:Label>Client Pick</xmp:Label></rdf:Description>";
        for stored in ["color:client pick", "color:Client Pick"] {
            let mut tags = vec!["user:berlin".to_string(), stored.to_string()];
            apply_xmp_label(xmp, &mut tags, &mut ImageMetadata::default(), &labels);
            assert_eq!(tags, ["user:berlin", "color:Client Pick"]);
        }
    }

    #[test]
    fn creator_and_copyright_round_trip_through_xmp_and_clear_only_when_asked() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, []).unwrap();
        let exif: HashMap<String, String> = [
            ("Artist".to_string(), "Ann & Bo".to_string()),
            ("Copyright".to_string(), "© 2026 Ann".to_string()),
            ("Make".to_string(), "Canon".to_string()),
        ]
        .into();
        let metadata = ImageMetadata {
            exif: Some(exif),
            ..ImageMetadata::default()
        };

        sync_metadata_to_xmp(&image, &metadata, true);
        let xmp_path = image.with_extension("xmp");
        let xmp = fs::read_to_string(&xmp_path).unwrap();
        assert!(xmp.contains("<rdf:Seq>"));
        assert!(xmp.contains(r#"<rdf:li xml:lang="x-default">© 2026 Ann</rdf:li>"#));
        assert_eq!(extract_xmp_array(&xmp, DC_CREATOR), ["Ann & Bo"]);
        assert_eq!(extract_xmp_array(&xmp, DC_RIGHTS), ["© 2026 Ann"]);

        // Read back into EXIF already read from the image, never into none.
        let mut with_exif = ImageMetadata {
            exif: Some([("Make".to_string(), "Canon".to_string())].into()),
            ..ImageMetadata::default()
        };
        sync_metadata_from_xmp(&image, &mut with_exif, false);
        let read = with_exif.exif.unwrap();
        assert_eq!(read.get("Artist").map(String::as_str), Some("Ann & Bo"));
        assert_eq!(
            read.get("Copyright").map(String::as_str),
            Some("© 2026 Ann")
        );
        let mut without_exif = ImageMetadata::default();
        sync_metadata_from_xmp(&image, &mut without_exif, false);
        assert!(without_exif.exif.is_none());

        // A sync without them keeps them (Lightroom's stay); clearing them in
        // the Metadata panel removes them.
        sync_metadata_to_xmp(&image, &ImageMetadata::default(), true);
        let xmp = fs::read_to_string(&xmp_path).unwrap();
        assert_eq!(extract_xmp_array(&xmp, DC_CREATOR), ["Ann & Bo"]);
        let sidecar = crate::exif_processing::get_primary_sidecar_path(&image);
        fs::write(&sidecar, serde_json::to_string(&metadata).unwrap()).unwrap();
        let cleared: HashMap<String, String> = [("Artist".to_string(), String::new())].into();
        update_exif_fields_for_path(&image.to_string_lossy(), &cleared, Some(false));
        let xmp = fs::read_to_string(&xmp_path).unwrap();
        assert!(extract_xmp_array(&xmp, DC_CREATOR).is_empty());
        assert_eq!(extract_xmp_array(&xmp, DC_RIGHTS), ["© 2026 Ann"]);
    }

    /// Plan item 148: IPTC Core goes through XMP like creator and copyright, as Lightroom
    /// writes it (simple properties, language alternatives, lists, the contact structure).
    #[test]
    fn iptc_fields_round_trip_through_xmp_and_clear_only_when_asked() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, []).unwrap();
        let fields = [
            ("ImageDescription", "Fox <and> hen"),
            ("IptcHeadline", "Dawn & dusk"),
            ("IptcTitle", "Fields"),
            ("IptcCity", "Zürich"),
            ("IptcSceneCode", "011100;  011200 ;"),
            ("IptcCreatorEmail", "ann@example.com"),
            ("IptcCreatorCity", "Bern"),
            ("IptcCopyrightStatus", "True"),
        ];
        let mut exif: HashMap<String, String> = fields
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        exif.insert("Make".to_string(), "Canon".to_string());
        let metadata = ImageMetadata {
            exif: Some(exif),
            ..ImageMetadata::default()
        };

        sync_metadata_to_xmp(&image, &metadata, true);
        let xmp_path = image.with_extension("xmp");
        let xmp = fs::read_to_string(&xmp_path).unwrap();
        assert_eq!(extract_xmp_array(&xmp, "dc:description"), ["Fox <and> hen"]);
        assert_eq!(
            extract_xmp_array(&xmp, "Iptc4xmpCore:Scene"),
            ["011100", "011200"]
        );
        assert!(xmp.contains("<photoshop:Headline xmlns:photoshop="));
        assert!(xmp.contains(r#"rdf:parseType="Resource""#));

        let mut read = ImageMetadata {
            exif: Some([("Make".to_string(), "Canon".to_string())].into()),
            ..ImageMetadata::default()
        };
        sync_metadata_from_xmp(&image, &mut read, false);
        let read = read.exif.unwrap();
        for (key, value) in fields {
            let expected = if key == "IptcSceneCode" {
                "011100; 011200"
            } else {
                value
            };
            assert_eq!(read.get(key).map(String::as_str), Some(expected), "{key}");
        }

        // Clearing one contact field keeps the structure's others.
        let sidecar = crate::exif_processing::get_primary_sidecar_path(&image);
        fs::write(&sidecar, serde_json::to_string(&metadata).unwrap()).unwrap();
        let cleared: HashMap<String, String> =
            [("IptcCreatorEmail".to_string(), String::new())].into();
        update_exif_fields_for_path(&image.to_string_lossy(), &cleared, Some(false));
        let xmp = fs::read_to_string(&xmp_path).unwrap();
        assert!(!xmp.contains("CiEmailWork"));
        assert!(xmp.contains("<Iptc4xmpCore:CiAdrCity>Bern</Iptc4xmpCore:CiAdrCity>"));
        assert_eq!(xmp.matches("<Iptc4xmpCore:CreatorContactInfo").count(), 1);
    }

    /// A camera's placeholder `ImageDescription` stays out of the caption; a real one goes in.
    #[test]
    fn camera_placeholder_descriptions_are_not_written_as_captions() {
        for (description, written) in [
            ("OLYMPUS DIGITAL CAMERA", false),
            ("  sony dsc ", false),
            ("KODAK Digital Still Camera", false),
            ("Harbour at dawn", true),
        ] {
            let mut xmp = "<rdf:Description></rdf:Description>".to_string();
            let exif: HashMap<String, String> =
                [("ImageDescription".to_string(), description.to_string())].into();
            write_xmp_metadata_fields(&mut xmp, Some(&exif));
            assert_eq!(xmp.contains("dc:description"), written, "{description}");
        }
    }

    /// Lightroom writes simple IPTC properties and the contact structure as attributes: they are
    /// read, and a change replaces them instead of adding a second copy.
    #[test]
    fn iptc_fields_written_as_attributes_are_read_and_replaced() {
        let field = |key: &str| {
            XMP_METADATA_FIELDS
                .iter()
                .find(|field| field.key == key)
                .unwrap()
        };
        let mut xmp = concat!(
            r#"<rdf:Description rdf:about="" photoshop:City="Bern" xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/">"#,
            r#"<Iptc4xmpCore:CreatorContactInfo Iptc4xmpCore:CiAdrCity="Bern" Iptc4xmpCore:CiEmailWork="a@b.ch"/>"#,
            "</rdf:Description>"
        )
        .to_string();
        let mut exif = HashMap::new();
        assert!(read_xmp_metadata_fields(&xmp, &mut exif, false));
        assert_eq!(exif["IptcCity"], "Bern");
        assert_eq!(exif["IptcCreatorEmail"], "a@b.ch");

        set_xmp_metadata_field(&mut xmp, field("IptcCity"), Some("Thun"));
        set_xmp_metadata_field(&mut xmp, field("IptcCreatorCity"), Some("Basel"));
        assert!(!xmp.contains(r#"photoshop:City="Bern""#));
        assert!(xmp.contains(r#"xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/""#));
        assert_eq!(
            xmp_metadata_field(&xmp, field("IptcCity")).as_deref(),
            Some("Thun")
        );
        assert_eq!(
            xmp_metadata_field(&xmp, field("IptcCreatorCity")).as_deref(),
            Some("Basel")
        );
        assert_eq!(
            xmp_metadata_field(&xmp, field("IptcCreatorEmail")).as_deref(),
            Some("a@b.ch")
        );
        assert_eq!(xmp.matches("CreatorContactInfo").count(), 2);

        set_xmp_metadata_field(&mut xmp, field("IptcCreatorCity"), None);
        set_xmp_metadata_field(&mut xmp, field("IptcCreatorEmail"), None);
        assert!(!xmp.contains("CreatorContactInfo"));
    }

    #[test]
    fn embedded_jpeg_keywords_import_once_per_file_change() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        let write_jpeg = |keyword: &str| {
            let packet = format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:lr="http://ns.adobe.com/lightroom/1.0/"><lr:hierarchicalSubject><rdf:Bag><rdf:li>{keyword}</rdf:li></rdf:Bag></lr:hierarchicalSubject></rdf:Description></rdf:RDF></x:xmpmeta>"#
            );
            let payload = [
                b"http://ns.adobe.com/xap/1.0/\0".as_slice(),
                packet.as_bytes(),
            ]
            .concat();
            let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
            jpeg.extend(((payload.len() + 2) as u16).to_be_bytes());
            jpeg.extend(payload);
            jpeg.extend([0xFF, 0xDA, 0x00, 0x02, 0xFF, 0xD9]);
            fs::write(&image, jpeg).unwrap();
        };
        let set_modified = |seconds: u64| {
            fs::File::options()
                .write(true)
                .open(&image)
                .unwrap()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
                .unwrap();
        };

        write_jpeg("Places|Lake");
        set_modified(1_000);
        let mut metadata = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut metadata, false));
        assert_eq!(metadata.tags.clone().unwrap(), ["user:Places|Lake"]);
        assert_eq!(metadata.embedded_xmp_modified, Some(1_000_000_000_000));

        // Removed in ThisIsRAW: the unchanged file does not bring it back.
        metadata.tags = None;
        assert!(!sync_metadata_from_xmp(&image, &mut metadata, false));
        assert_eq!(metadata.tags, None);

        // Lightroom rewrites the file: its keywords are imported again.
        write_jpeg("Places|Forest");
        set_modified(2_000);
        assert!(sync_metadata_from_xmp(&image, &mut metadata, false));
        assert_eq!(metadata.tags.clone().unwrap(), ["user:Places|Forest"]);

        // A sidecar XMP takes precedence over the embedded packet.
        fs::write(
            image.with_extension("xmp"),
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:subject><rdf:Bag><rdf:li>sidecar</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#,
        )
        .unwrap();
        sync_metadata_from_xmp(&image, &mut metadata, true);
        assert_eq!(metadata.tags.clone().unwrap(), ["user:sidecar"]);

        // ... until Lightroom rewrites the image after that sidecar.
        write_jpeg("Places|Meadow");
        set_modified(4_000_000_000);
        assert!(sync_metadata_from_xmp(&image, &mut metadata, false));
        assert_eq!(
            metadata.tags.clone().unwrap(),
            ["user:sidecar", "user:Places|Meadow"]
        );
    }

    #[test]
    fn lightroom_keywords_import_as_user_keyword_paths() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.orf");
        fs::write(&image, []).unwrap();
        fs::write(
            image.with_extension("xmp"),
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Adobe XMP Core 7.0-c000">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmlns:lr="http://ns.adobe.com/lightroom/1.0/">
   <dc:subject>
    <rdf:Bag>
     <rdf:li>Berlin</rdf:li>
     <rdf:li>Germany</rdf:li>
     <rdf:li>Places</rdf:li>
     <rdf:li>sunset</rdf:li>
    </rdf:Bag>
   </dc:subject>
   <lr:hierarchicalSubject>
    <rdf:Bag>
     <rdf:li>Places|Germany|Berlin</rdf:li>
     <rdf:li>sunset</rdf:li>
    </rdf:Bag>
   </lr:hierarchicalSubject>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#,
        )
        .unwrap();

        // An earlier version imported every Lightroom keyword as an AI tag.
        let mut metadata = ImageMetadata {
            tags: Some(vec![
                "Berlin".to_string(),
                "Germany".to_string(),
                "Places".to_string(),
                "sunset".to_string(),
            ]),
            ..ImageMetadata::default()
        };
        assert!(sync_metadata_from_xmp(&image, &mut metadata, false));
        assert_eq!(
            metadata.tags.clone().unwrap(),
            ["user:Places|Germany|Berlin", "user:sunset"]
        );

        sync_metadata_to_xmp(&image, &metadata, false);
        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert_eq!(xmp.matches("<lr:hierarchicalSubject").count(), 1);
        assert_eq!(xmp.matches("<dc:subject>").count(), 1);
        let mut reread = ImageMetadata::default();
        sync_metadata_from_xmp(&image, &mut reread, true);
        assert_eq!(reread.tags, metadata.tags);
    }

    #[test]
    fn app_xmp_fields_round_trip_and_clear() {
        let mut xmp = "<rdf:Description>\n</rdf:Description>".to_string();
        set_app_xmp_value(&mut xmp, "Flag", Some("rejected"));
        set_app_xmp_value(&mut xmp, "StackId", Some("stack-123"));
        set_app_xmp_value(&mut xmp, "StackOrder", Some("2"));
        set_app_xmp_value(&mut xmp, "StackCover", Some("true"));
        set_app_xmp_value(&mut xmp, "StackCollapsed", Some("false"));

        assert_eq!(
            extract_app_xmp_value(&xmp, "Flag").as_deref(),
            Some("rejected")
        );
        let stack = extract_xmp_stack(&xmp).expect("stack metadata should parse");
        assert_eq!(stack.id, "stack-123");
        assert_eq!(stack.order, 2);
        assert!(stack.is_cover);
        assert!(!stack.collapsed);

        set_app_xmp_value(&mut xmp, "Flag", None);
        assert!(extract_app_xmp_value(&xmp, "Flag").is_none());
    }

    #[test]
    fn the_preserved_file_name_travels_through_xmp_and_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("beach.CR3");
        fs::write(&image, []).unwrap();
        let mut metadata = ImageMetadata {
            preserved_file_name: Some("IMG_0042.CR3".to_string()),
            ..ImageMetadata::default()
        };
        sync_metadata_to_xmp(&image, &metadata, true);
        metadata.preserved_file_name = Some("other.CR3".to_string());
        sync_metadata_to_xmp(&image, &metadata, true);

        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert_eq!(xmp.matches("<xmpMM:PreservedFileName").count(), 1, "{xmp}");
        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut imported, false));
        assert_eq!(
            imported.preserved_file_name.as_deref(),
            Some("IMG_0042.CR3")
        );
    }

    #[test]
    fn merge_sources_are_recorded_relative_and_travel_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let merged = folder.path().join("trip").join("IMG_1-Pano.dng");
        fs::create_dir_all(merged.parent().unwrap()).unwrap();
        fs::write(&merged, []).unwrap();
        let sources = [
            folder.path().join("trip").join("IMG_1.CR3"),
            folder.path().join("trip").join("day 2").join("IMG_2.CR3"),
            folder.path().join("other").join("IMG_3.CR3"),
        ]
        .map(|path| path.to_string_lossy().into_owned());

        record_merge_sources(&merged, &sources, Some(true)).unwrap();

        let expected = ["IMG_1.CR3", "day 2/IMG_2.CR3", "../other/IMG_3.CR3"];
        let stored = crate::sidecar_store::read(&merged.to_string_lossy());
        assert_eq!(stored.merge_sources, expected);
        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&merged, &mut imported, false));
        assert_eq!(imported.merge_sources, expected);

        // The Metadata panel gets them back as the library lists them, and which are gone.
        fs::create_dir_all(folder.path().join("other")).unwrap();
        fs::write(&sources[2], []).unwrap();
        let found: Vec<_> = sources
            .iter()
            .map(|path| MergeSource {
                path: path.clone(),
                is_missing: *path != sources[2],
            })
            .collect();
        assert_eq!(merge_sources_of(&merged), found);
        assert!(merge_sources_of(Path::new(&sources[2])).is_empty());
    }

    #[test]
    fn automatic_geometry_round_trips_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("building.raw");
        fs::write(&image, []).unwrap();
        fs::write(
            image.with_extension("xmp"),
            "<rdf:Description>\n</rdf:Description>",
        )
        .unwrap();

        let source = ImageMetadata {
            adjustments: serde_json::json!({
                "transformAutoMode": "auto",
                "transformRotate": -1.25,
                "transformVertical": 18.5,
                "transformHorizontal": -7.75,
                "transformConstrainCrop": true
            }),
            ..ImageMetadata::default()
        };
        sync_metadata_to_xmp(&image, &source, false);

        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert_eq!(
            extract_app_xmp_value(&xmp, "AutoGeometryMode").as_deref(),
            Some("auto")
        );
        assert_eq!(
            extract_app_xmp_value(&xmp, "ConstrainCrop").as_deref(),
            Some("true")
        );

        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut imported, true));
        assert_eq!(imported.adjustments["transformAutoMode"], "auto");
        assert_eq!(imported.adjustments["transformRotate"], -1.25);
        assert_eq!(imported.adjustments["transformVertical"], 18.5);
        assert_eq!(imported.adjustments["transformHorizontal"], -7.75);
        assert_eq!(imported.adjustments["transformConstrainCrop"], true);
    }

    #[test]
    fn zone_tint_round_trips_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("portrait.orf");
        fs::write(&image, []).unwrap();
        fs::write(
            image.with_extension("xmp"),
            "<rdf:Description>\n</rdf:Description>",
        )
        .unwrap();

        let zone_tint = serde_json::json!({
            "version": 1, "softness": 0.05, "protect": 0.1, "amount": 1.5, "maskSmoothing": 2.0,
            "zones": [
                { "hue": 0, "strength": 0, "luminance": 40 },
                { "hue": 30, "strength": 60, "luminance": -25 },
            ],
            // The editable grades (TS only); `zones` above is the sum of the shown ones, which
            // Rust renders. A hidden grade ("c") travels with its flag.
            "grades": [
                { "id": "a", "zones": [{ "hue": 0, "strength": 0, "luminance": 40 }, null] },
                { "id": "b", "zones": [null, { "hue": 30, "strength": 60, "luminance": -25 }] },
                { "id": "c", "zones": [{ "hue": 200, "strength": 30, "luminance": 0 }, null], "visible": false },
            ],
        });
        let source = ImageMetadata {
            adjustments: serde_json::json!({ "monochrome": true, "zoneTint": zone_tint }),
            ..ImageMetadata::default()
        };
        let expected =
            crate::image_processing::get_all_adjustments_from_json(&source.adjustments, true, None)
                .global
                .zone_tint;
        sync_metadata_to_xmp(&image, &source, false);

        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut imported, true));
        assert_eq!(imported.adjustments["zoneTint"], zone_tint);
        let rendered = crate::image_processing::get_all_adjustments_from_json(
            &imported.adjustments,
            true,
            None,
        )
        .global
        .zone_tint;
        assert_eq!(rendered.enabled, 1);
        assert_eq!(rendered, expected);
    }

    #[test]
    fn natural_tone_mapper_round_trips_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("sky.orf");
        fs::write(&image, []).unwrap();
        fs::write(
            image.with_extension("xmp"),
            "<rdf:Description>\n</rdf:Description>",
        )
        .unwrap();

        let source = ImageMetadata {
            adjustments: serde_json::json!({ "toneMapper": "natural", "exposure": 0.4 }),
            ..ImageMetadata::default()
        };
        sync_metadata_to_xmp(&image, &source, false);

        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut imported, true));
        assert_eq!(imported.adjustments["toneMapper"], "natural");
        assert_eq!(imported.adjustments["exposure"], 0.4);
        assert_eq!(
            crate::image_processing::get_all_adjustments_from_json(
                &imported.adjustments,
                true,
                None
            )
            .global
            .tonemapper_mode,
            crate::tone_mapping::TONE_MAPPER_MODE_NATURAL
        );
    }

    #[test]
    fn guided_geometry_lines_and_solution_round_trip_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("guided.raw");
        fs::write(&image, []).unwrap();
        fs::write(
            image.with_extension("xmp"),
            "<rdf:Description>\n</rdf:Description>",
        )
        .unwrap();

        let source = ImageMetadata {
            adjustments: serde_json::json!({
                "transformAutoMode": "guided",
                "transformRotate": -0.75,
                "transformVertical": 21.5,
                "transformHorizontal": -8.25,
                "transformConstrainCrop": true,
                "guidedPerspective": {
                    "enabled": true,
                    "autoCrop": true,
                    "lines": [
                        { "id": "v1", "type": "vertical", "p1": { "x": 0.2, "y": 0.1 }, "p2": { "x": 0.25, "y": 0.9 } },
                        { "id": "v2", "type": "vertical", "p1": { "x": 0.8, "y": 0.1 }, "p2": { "x": 0.75, "y": 0.9 } }
                    ]
                }
            }),
            ..ImageMetadata::default()
        };
        sync_metadata_to_xmp(&image, &source, false);

        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert_eq!(
            extract_app_xmp_value(&xmp, "AutoGeometryMode").as_deref(),
            Some("guided")
        );
        assert_eq!(
            extract_app_xmp_value(&xmp, "TransformHorizontal").as_deref(),
            Some("-8.25")
        );

        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut imported, true));
        assert_eq!(imported.adjustments, source.adjustments);
    }

    #[test]
    fn mask_order_and_blend_modes_round_trip_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("layers.raw");
        fs::write(&image, []).unwrap();
        fs::write(
            image.with_extension("xmp"),
            "<rdf:Description>\n</rdf:Description>",
        )
        .unwrap();

        let source = ImageMetadata {
            adjustments: serde_json::json!({
                "masks": [
                    { "id": "top", "blendMode": "overlay" },
                    { "id": "bottom", "blendMode": "multiply" }
                ]
            }),
            ..ImageMetadata::default()
        };
        sync_metadata_to_xmp(&image, &source, false);

        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut imported, true));
        assert_eq!(imported.adjustments["masks"], source.adjustments["masks"]);
    }

    #[test]
    fn filename_number_token_keeps_trailing_digits() {
        let name = |file: &str| {
            generate_filename_from_template(
                "trip_{original_filename_number}",
                file,
                1,
                1,
                None,
                &[],
            )
        };
        assert_eq!(name("IMG_1234.CR3"), "trip_1234");
        assert_eq!(name("DSC01234.ARW"), "trip_01234");
        assert_eq!(name("holiday.jpg"), "trip_");
    }

    #[test]
    fn seconds_token_uses_the_capture_seconds() {
        let date = chrono::NaiveDate::from_ymd_opt(2026, 11, 11)
            .unwrap()
            .and_hms_opt(10, 20, 37);
        let name = generate_filename_from_template(
            "shot_{ss}_{text}_{text2}",
            "IMG_1.CR3",
            1,
            1,
            date,
            &["RAW".to_string(), "Rome".to_string()],
        );
        assert_eq!(name, "shot_37_RAW_Rome");
    }

    #[test]
    fn capture_dates_name_files_as_the_camera_recorded_them() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("IMG_9.jpg");
        fs::write(&image, []).unwrap();
        let exif = std::collections::HashMap::from([(
            "DateTimeOriginal".to_string(),
            "2026-05-03 00:30:07".to_string(),
        )]);
        let metadata = ImageMetadata {
            exif: Some(exif),
            ..ImageMetadata::default()
        };
        fs::write(
            crate::exif_processing::get_primary_sidecar_path(&image),
            serde_json::to_string(&metadata).unwrap(),
        )
        .unwrap();
        // The same name in every time zone: no shift to the previous day.
        let name = generate_filename_from_template(
            "{YYYY}{MM}{DD}_{hh}{mm}{ss}",
            &image.to_string_lossy(),
            1,
            1,
            None,
            &[],
        );
        assert_eq!(name, "20260503_003007");
    }

    #[test]
    fn ai_text_masks_round_trip_through_xmp() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("lake.raw");
        fs::write(&image, []).unwrap();

        let source = ImageMetadata {
            adjustments: serde_json::json!({
                "masks": [{
                    "id": "container",
                    "subMasks": [{
                        "id": "text",
                        "type": "ai-text",
                        "name": "",
                        "parameters": {
                            "prompt": "boat",
                            "maskDataBase64": "data:image/png;base64,AAAA",
                            "grow": 10,
                            "feather": 20,
                            "rotation": 0.0,
                            "flipHorizontal": false,
                            "flipVertical": false,
                            "orientationSteps": 0
                        }
                    }]
                }]
            }),
            ..ImageMetadata::default()
        };
        sync_metadata_to_xmp(&image, &source, true);

        let mut imported = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut imported, true));
        assert_eq!(imported.adjustments["masks"], source.adjustments["masks"]);
    }

    #[test]
    fn forced_folder_xmp_read_overwrites_metadata_recursively() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        let sidecar = folder.path().join("image.jpg.tirdata");
        fs::write(&image, []).unwrap();
        fs::write(
            image.with_extension("xmp"),
            r#"<rdf:Description>
 <xmp:Rating>5</xmp:Rating>
 <xmp:Label>Blue</xmp:Label>
 <rr:Flag>rejected</rr:Flag>
 <dc:subject><rdf:Bag><rdf:li>user:xmp</rdf:li></rdf:Bag></dc:subject>
</rdf:Description>"#,
        )
        .unwrap();

        let existing = ImageMetadata {
            rating: 2,
            tags: Some(vec![
                "color:green".to_string(),
                "flag:selected".to_string(),
                "user:local".to_string(),
            ]),
            ..ImageMetadata::default()
        };
        fs::write(&sidecar, serde_json::to_string_pretty(&existing).unwrap()).unwrap();

        let nested = folder.path().join("nested");
        fs::create_dir(&nested).unwrap();
        let nested_image = nested.join("nested.jpg");
        fs::write(&nested_image, []).unwrap();
        fs::write(
            nested.join("nested.jpg.xmp"),
            "<rdf:Description><xmp:Rating>4</xmp:Rating></rdf:Description>",
        )
        .unwrap();

        let progress = std::sync::Mutex::new(Vec::new());
        let summary =
            read_xmp_from_folder_blocking(folder.path().to_string_lossy().into_owned(), |c, t| {
                progress.lock().unwrap().push((c, t))
            })
            .unwrap();
        assert_eq!(
            summary,
            XmpFolderRead {
                read: 2,
                kept_edits: 0
            }
        );
        let mut progress = progress.into_inner().unwrap();
        progress.sort_unstable();
        assert_eq!(progress, [(0, 2), (1, 2), (2, 2)]);

        let imported = crate::exif_processing::load_sidecar(&sidecar);
        assert_eq!(imported.rating, 5);
        assert_eq!(
            imported.tags.unwrap(),
            ["user:xmp", "color:blue", "flag:rejected"]
        );
        let nested_metadata =
            crate::exif_processing::load_sidecar(&nested.join("nested.jpg.tirdata"));
        assert_eq!(nested_metadata.rating, 4);
    }

    /// Owner report 2026-11-27 (item 92): Read XMP from Folder replaced an edit with the older
    /// one an XMP kept from before XMP sync was turned off, losing the LUT applied since.
    /// Saves `metadata` as the photo's `.tirdata` through `sidecar_store`, as a command does, and
    /// takes back the digests it recorded.
    fn save(image: &std::path::Path, metadata: &mut ImageMetadata, xmp: Option<bool>) {
        let saved = metadata.clone();
        *metadata = crate::sidecar_store::update(&image.to_string_lossy(), xmp, |stored| {
            *stored = saved;
            Ok(true)
        })
        .unwrap()
        .metadata;
    }

    #[test]
    fn snapshots_travel_through_the_xmp_and_deleted_ones_stay_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        fs::write(&image, []).unwrap();

        let mut here = ImageMetadata {
            adjustments: serde_json::json!({ "exposure": 0.5 }),
            ..ImageMetadata::default()
        };
        crate::edit_history::change_snapshots(
            &mut here,
            crate::edit_history::SnapshotChange::Create {
                name: "Warm".to_string(),
            },
        )
        .unwrap();
        save(&image, &mut here, Some(true));
        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert_eq!(
            extract_app_xmp_value(&xmp, "SnapshotsVersion").as_deref(),
            Some(crate::edit_history::SNAPSHOTS_XMP_VERSION)
        );
        assert!(here.xmp_snapshots_digest.is_some());

        // Another installation reads the XMP: the snapshot arrives with its state.
        let mut elsewhere = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&image, &mut elsewhere, false));
        assert_eq!(elsewhere.snapshots.len(), 1);
        let id = elsewhere.snapshots[0].id.clone();
        assert_eq!(
            crate::edit_history::snapshot_state(&elsewhere, &id),
            Some(serde_json::json!({ "exposure": 0.5 }))
        );

        // Deleted here with XMP sync on: the element goes, and a later read brings nothing back.
        crate::edit_history::change_snapshots(
            &mut here,
            crate::edit_history::SnapshotChange::Delete { id },
        )
        .unwrap();
        save(&image, &mut here, Some(true));
        let xmp = fs::read_to_string(image.with_extension("xmp")).unwrap();
        assert!(extract_app_xmp_value(&xmp, "Snapshots").is_none());
        assert!(here.xmp_snapshots_digest.is_none());
        sync_metadata_from_xmp(&image, &mut here, false);
        assert!(here.snapshots.is_empty());
    }

    #[test]
    fn forced_xmp_read_never_replaces_a_newer_edit() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("image.jpg");
        let sidecar = folder.path().join("image.jpg.tirdata");
        fs::write(&image, []).unwrap();
        let read_folder = || {
            read_xmp_from_folder_blocking(folder.path().to_string_lossy().into_owned(), |_, _| {})
                .unwrap()
        };

        // Saved with XMP sync on: the XMP holds this edit and the `.tirdata` its digest.
        let mut metadata = ImageMetadata {
            adjustments: serde_json::json!({ "exposure": 0.5, "transformConstrainCrop": true }),
            ..ImageMetadata::default()
        };
        save(&image, &mut metadata, Some(true));
        assert!(metadata.xmp_adjustments_digest.is_some());

        // XMP sync off: a LUT is applied, the XMP keeps the old edit.
        metadata.adjustments["lutName"] = serde_json::json!("Film");
        metadata.adjustments["lutData"] = serde_json::json!("cube:AAAA");
        metadata.adjustments["transformConstrainCrop"] = serde_json::json!(false);
        save(&image, &mut metadata, None);

        assert_eq!(
            read_folder(),
            XmpFolderRead {
                read: 1,
                kept_edits: 1
            }
        );
        let after = crate::exif_processing::load_sidecar(&sidecar);
        assert_eq!(after.adjustments, metadata.adjustments);

        // An edit from before the digest existed is kept too, and its XMP then recorded.
        let mut legacy = after.clone();
        legacy.xmp_adjustments_digest = None;
        save(&image, &mut legacy, None);
        assert_eq!(read_folder().kept_edits, 1);
        let after = crate::exif_processing::load_sidecar(&sidecar);
        assert_eq!(after.adjustments, metadata.adjustments);
        assert!(after.xmp_adjustments_digest.is_some());

        // The XMP edited elsewhere (another installation): its edit is taken.
        let mut elsewhere = ImageMetadata {
            adjustments: serde_json::json!({ "exposure": 1.5 }),
            ..ImageMetadata::default()
        };
        sync_metadata_to_xmp(&image, &elsewhere, false).unwrap();
        assert_eq!(read_folder().kept_edits, 0);
        let after = crate::exif_processing::load_sidecar(&sidecar);
        assert_eq!(after.adjustments["exposure"], 1.5);
        assert!(after.adjustments.get("lutData").is_none());

        // Read again unchanged: nothing more to take, and later edits here stay.
        elsewhere.adjustments = serde_json::json!({ "exposure": 2.0 });
        let mut here = after.clone();
        here.adjustments = elsewhere.adjustments.clone();
        save(&image, &mut here, None);
        assert_eq!(read_folder().kept_edits, 1);
        assert_eq!(
            crate::exif_processing::load_sidecar(&sidecar).adjustments["exposure"],
            2.0
        );
    }

    /// Plan item 141: the `.tirdata` is the source of truth; a listing reads the XMP only on
    /// first sight.
    #[test]
    fn a_listing_reads_the_xmp_only_on_first_sight() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("IMG_1.RAF");
        let sidecar = folder.path().join("IMG_1.RAF.tirdata");
        fs::write(&image, []).unwrap();
        fs::write(
            image.with_extension("xmp"),
            "<rdf:Description><xmp:Rating>5</xmp:Rating></rdf:Description>",
        )
        .unwrap();

        let on_sight = || crate::exif_processing::load_sidecar_on_sight(&sidecar);
        let first = super::import_xmp_on_sight(&image, &sidecar, on_sight());
        assert_eq!(first.rating, 5);
        assert_eq!(crate::exif_processing::load_sidecar(&sidecar).rating, 5);

        let mut here = first;
        here.rating = 2;
        save(&image, &mut here, None);
        let written = fs::read_to_string(&sidecar).unwrap();
        let listed = super::import_xmp_on_sight(&image, &sidecar, on_sight());
        assert_eq!(listed.rating, 2);
        assert_eq!(fs::read_to_string(&sidecar).unwrap(), written);

        // A `.tirdata` that cannot be read is first sight again: the listing takes the XMP.
        fs::write(&sidecar, "").unwrap();
        let recovered = super::import_xmp_on_sight(&image, &sidecar, on_sight());
        assert_eq!(recovered.rating, 5);
        assert_eq!(crate::exif_processing::load_sidecar(&sidecar).rating, 5);
    }

    #[test]
    fn read_xmp_from_folder_gives_a_pairs_xmp_to_the_raw_only() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["IMG_1.RAF", "IMG_1.JPG"] {
            fs::write(folder.path().join(name), []).unwrap();
        }
        fs::write(
            folder.path().join("IMG_1.xmp"),
            "<rdf:Description><xmp:Rating>5</xmp:Rating></rdf:Description>",
        )
        .unwrap();

        let summary =
            read_xmp_from_folder_blocking(folder.path().to_string_lossy().into_owned(), |_, _| {})
                .unwrap();
        assert_eq!(summary.read, 1);
        let raw = crate::exif_processing::load_sidecar(&folder.path().join("IMG_1.RAF.tirdata"));
        assert_eq!(raw.rating, 5);
        assert!(!folder.path().join("IMG_1.JPG.tirdata").exists());
    }

    #[test]
    fn large_folders_defer_metadata_loading() {
        assert!(!super::should_defer_metadata(499));
        assert!(super::should_defer_metadata(500));
        assert!(super::should_defer_metadata(30_000));
    }

    #[test]
    fn pending_metadata_flag_is_optional_in_catalog_snapshots() {
        // Snapshots saved before the flag existed still load, and resolved images omit it.
        let stored = r#"{"path":"/a.jpg","modified":1,"is_edited":false,"rating":3,"tags":null,
            "exif":null,"is_virtual_copy":false,"is_cloud_placeholder":false,"is_raw":false,
            "group_id":null,"xmpStack":null}"#;
        let mut image: super::ImageFile = serde_json::from_str(stored).unwrap();
        assert!(!image.metadata_pending);
        assert!(
            !serde_json::to_string(&image)
                .unwrap()
                .contains("metadataPending")
        );

        image.metadata_pending = true;
        assert!(
            serde_json::to_string(&image)
                .unwrap()
                .contains(r#""metadataPending":true"#)
        );

        // The Super Resolution tag is optional the same way.
        assert_eq!(image.edit, super::EditState::default());
        assert!(
            !serde_json::to_string(&image)
                .unwrap()
                .contains("is_upscaled")
        );
        image.edit = super::EditState::of(
            &serde_json::json!({ "aiUpscaleEnabled": true }),
            false,
            None,
        );
        let saved = serde_json::to_string(&image).unwrap();
        assert!(saved.contains(r#""is_edited":true"#) && saved.contains(r#""is_upscaled":true"#));
        let reloaded: super::ImageFile = serde_json::from_str(&saved).unwrap();
        assert_eq!(reloaded.edit, image.edit);
    }

    fn olympus_lens_db() -> crate::lens_correction::LensDatabase {
        quick_xml::de::from_str(include_str!("../lensfun_db/mil-olympus.xml")).unwrap()
    }

    fn olympus_12_40_exif() -> Option<std::collections::HashMap<String, String>> {
        Some(
            [
                ("Make", "Olympus"),
                ("LensModel", "Olympus M.Zuiko Digital ED 12-40mm f/2.8 Pro"),
                ("FocalLength", "12 mm"),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        )
    }

    #[test]
    fn default_lens_profile_links_detected_profile_for_unedited_raw() {
        let db = olympus_lens_db();
        let mut adjustments = serde_json::json!({ "rating": 3 });
        super::link_default_lens_profile(
            &mut adjustments,
            true,
            &AppSettings::default(),
            Some(&db),
            olympus_12_40_exif,
            || panic!("a Lensfun lens needs no DNG corrections"),
        );

        // A new edit: version 2, its profile looked up at each render, none stored (D1, D3).
        assert_eq!(adjustments["lensCorrectionMode"], "auto");
        assert_eq!(adjustments[LensCorrectionVersion::KEY], 2);
        assert!(adjustments.get("lensDistortionParams").is_none());
        assert!(adjustments.get("lensMaker").is_none());
        assert_eq!(adjustments["rating"], 3);

        let mut unadjusted = Value::Null;
        super::link_default_lens_profile(
            &mut unadjusted,
            true,
            &AppSettings::default(),
            Some(&db),
            olympus_12_40_exif,
            || false,
        );
        assert_eq!(unadjusted["lensCorrectionMode"], "auto");
    }

    #[test]
    fn default_lens_profile_stays_manual_without_a_match() {
        let db = olympus_lens_db();
        let mut adjustments = serde_json::json!({ "rating": 3 });
        super::link_default_lens_profile(
            &mut adjustments,
            true,
            &AppSettings::default(),
            Some(&db),
            || None,
            || false,
        );
        assert_eq!(adjustments, serde_json::json!({ "rating": 3 }));
    }

    /// A DNG Lensfun has no lens for, whose own corrections correct it (a DJI drone's), starts
    /// in automatic mode too (owner, 2026-12-28).
    #[test]
    fn default_lens_profile_takes_a_dng_s_own_corrections() {
        let db = olympus_lens_db();
        let mut adjustments = serde_json::json!({ "rating": 3 });
        super::link_default_lens_profile(
            &mut adjustments,
            true,
            &AppSettings::default(),
            Some(&db),
            || None,
            || true,
        );
        assert_eq!(adjustments["lensCorrectionMode"], "auto");
        assert_eq!(adjustments[LensCorrectionVersion::KEY], 2);
    }

    #[test]
    fn default_lens_profile_keeps_existing_choices_and_edits() {
        let db = olympus_lens_db();
        let disabled = AppSettings {
            auto_apply_lens_profile: false,
            ..AppSettings::default()
        };
        let cases = [
            (
                serde_json::json!({ "lensCorrectionMode": "manual" }),
                true,
                AppSettings::default(),
            ),
            (
                serde_json::json!({ "exposure": 1.0 }),
                true,
                AppSettings::default(),
            ),
            (serde_json::json!({}), false, AppSettings::default()),
            (serde_json::json!({}), true, disabled),
        ];
        for (original, is_raw, settings) in cases {
            let mut adjustments = original.clone();
            super::link_default_lens_profile(
                &mut adjustments,
                is_raw,
                &settings,
                Some(&db),
                || panic!("EXIF must not be read for an ineligible image"),
                || panic!("the DNG must not be read for an ineligible image"),
            );
            assert_eq!(adjustments, original);
        }
    }

    #[test]
    fn adjustment_changes_merge_nested_controls_only() {
        let complete = serde_json::json!({
            "hsl": { "reds": { "hue": 0, "saturation": 30 }, "blues": { "hue": 0 } },
            "colorGrading": { "shadows": { "hue": 200, "saturation": 10 } },
            "curves": { "luma": [{ "x": 0, "y": 0 }] },
            "crop": { "x": 5, "y": 6, "width": 50 },
            "contrast": 12,
        });
        let changes = serde_json::json!({
            "hsl": { "reds": { "saturation": 30 } },
            "colorGrading": { "shadows": { "hue": 200 } },
            "curves": { "luma": [{ "x": 0, "y": 0 }] },
            "crop": { "x": 5 },
            "contrast": 12,
        });
        let mut target = serde_json::json!({
            "exposure": 0.5,
            "hsl": { "reds": { "hue": 10, "saturation": 5 }, "blues": { "hue": -20 } },
            "curves": { "luma": [{ "x": 0, "y": 0 }, { "x": 128, "y": 140 }] },
            "crop": null,
        });
        super::merge_adjustment_changes(&mut target, &changes, &complete);
        assert_eq!(
            target,
            serde_json::json!({
                "exposure": 0.5,
                "hsl": { "reds": { "hue": 10, "saturation": 30 }, "blues": { "hue": -20 } },
                "colorGrading": { "shadows": { "hue": 200, "saturation": 10 } },
                "curves": { "luma": [{ "x": 0, "y": 0 }] },
                "crop": { "x": 5, "y": 6, "width": 50 },
                "contrast": 12,
            })
        );

        let mut pasted = serde_json::json!({ "hsl": { "reds": { "hue": 10 } }, "exposure": 1 });
        super::merge_adjustment_changes(&mut pasted, &complete, &complete);
        assert_eq!(pasted["hsl"], complete["hsl"]);
        assert_eq!(pasted["exposure"], 1);
    }

    #[test]
    fn one_synced_monochrome_mix_value_leaves_an_older_edit_s_others_at_zero() {
        let complete = serde_json::json!({ "monochromeMix": { "reds": 30, "blues": -60 } });
        let changes = serde_json::json!({ "monochromeMix": { "blues": -60 } });

        let mut older = serde_json::json!({ "monochrome": true });
        super::merge_adjustment_changes(&mut older, &changes, &complete);
        assert_eq!(older["monochromeMix"], serde_json::json!({ "blues": -60 }));

        let mut pasted = serde_json::json!({ "monochrome": true });
        super::merge_adjustment_changes(&mut pasted, &complete, &complete);
        assert_eq!(pasted["monochromeMix"], complete["monochromeMix"]);
    }

    #[test]
    fn automatic_lens_profile_alone_is_not_an_edit() {
        let db = olympus_lens_db();
        let mut adjustments = serde_json::json!({});
        super::link_default_lens_profile(
            &mut adjustments,
            true,
            &AppSettings::default(),
            Some(&db),
            olympus_12_40_exif,
            || false,
        );
        assert!(!crate::image_processing::is_image_edited(
            &adjustments,
            true,
            None
        ));

        adjustments["lensDistortionAmount"] = serde_json::json!(50);
        assert!(crate::image_processing::is_image_edited(
            &adjustments,
            true,
            None
        ));

        // Manual without a lens corrects nothing, as after a reset.
        adjustments["lensDistortionAmount"] = serde_json::json!(100);
        adjustments["lensCorrectionMode"] = serde_json::json!("manual");
        assert!(!crate::image_processing::is_image_edited(
            &adjustments,
            true,
            None
        ));

        adjustments["lensMaker"] = serde_json::json!("Olympus");
        adjustments["lensModel"] = serde_json::json!("M.Zuiko Digital ED 12-40mm f/2.8 Pro");
        assert!(crate::image_processing::is_image_edited(
            &adjustments,
            true,
            None
        ));
    }

    /// An edit saved before the rework stays on version 1 when loaded, its stored profile and
    /// lens choice untouched; a version 2 edit is left without a stored profile.
    #[test]
    fn version_one_edits_keep_their_stored_profile_and_version_two_edits_store_none() {
        let db = olympus_lens_db();
        let mut v1 = serde_json::json!({ "lensCorrectionMode": "auto" });
        super::resolve_lens_params_in_adjustments(&mut v1, &olympus_12_40_exif(), Some(&db));
        assert_eq!(v1["lensMaker"], "Olympus");
        assert!(v1["lensDistortionParams"].is_object());
        assert_eq!(LensCorrectionVersion::of(&v1), LensCorrectionVersion::V1);

        let mut v2 = serde_json::json!({ "lensCorrectionMode": "auto" });
        LensCorrectionVersion::upgrade(&mut v2);
        let stored = v2.clone();
        super::resolve_lens_params_in_adjustments(&mut v2, &olympus_12_40_exif(), Some(&db));
        assert_eq!(v2, stored);

        // Upgrading drops the version 1 profile and keeps the choice.
        LensCorrectionVersion::upgrade(&mut v1);
        assert_eq!(v1[LensCorrectionVersion::KEY], 2);
        assert!(v1.get("lensDistortionParams").is_none());
        assert_eq!(v1["lensMaker"], "Olympus");
    }

    #[test]
    fn unedited_raws_default_to_natural_and_saved_edits_keep_their_tone_mapper() {
        use crate::image_processing::{get_all_adjustments_from_json, is_image_edited};
        use crate::tone_mapping::{
            TONE_MAPPER_MODE_AGX, TONE_MAPPER_MODE_BASIC, TONE_MAPPER_MODE_NATURAL,
        };
        let mode = |adjustments: serde_json::Value, is_raw: bool| {
            get_all_adjustments_from_json(&adjustments, is_raw, None)
                .global
                .tonemapper_mode
        };

        // No saved edits: RAW renders Natural, other images Basic.
        assert_eq!(
            mode(serde_json::Value::Null, true),
            TONE_MAPPER_MODE_NATURAL
        );
        assert_eq!(mode(serde_json::Value::Null, false), TONE_MAPPER_MODE_BASIC);
        // A rating read from XMP is not an edit.
        assert_eq!(
            mode(serde_json::json!({ "rating": 3 }), true),
            TONE_MAPPER_MODE_NATURAL
        );
        assert!(!is_image_edited(
            &serde_json::json!({ "rating": 3 }),
            true,
            None
        ));
        // Saved edits without a tone mapper keep rendering as Basic.
        assert_eq!(
            mode(serde_json::json!({ "exposure": 0.5 }), true),
            TONE_MAPPER_MODE_BASIC
        );
        assert_eq!(
            mode(serde_json::json!({ "toneMapper": "agx" }), true),
            TONE_MAPPER_MODE_AGX
        );

        // Neither the new default nor the legacy default counts as an edit.
        assert!(!is_image_edited(
            &serde_json::json!({ "toneMapper": "natural" }),
            true,
            None
        ));
        assert!(!is_image_edited(
            &serde_json::json!({ "toneMapper": "basic" }),
            true,
            None
        ));
        assert!(!is_image_edited(&serde_json::json!({}), true, None));
        assert!(is_image_edited(
            &serde_json::json!({ "toneMapper": "agx" }),
            true,
            None
        ));
        assert!(is_image_edited(
            &serde_json::json!({ "toneMapper": "natural", "exposure": 0.5 }),
            true,
            None
        ));
    }

    #[test]
    fn generated_outputs_skip_existing_files_and_stale_sidecars() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        assert_eq!(
            super::unique_output_path(dir, "IMG_1_Hdr", "tiff"),
            dir.join("IMG_1_Hdr.tiff")
        );

        fs::write(dir.join("IMG_1_Hdr.tiff"), []).unwrap();
        // A deleted earlier result whose edits were left behind.
        fs::write(dir.join("IMG_1_Hdr_1.tiff.tirdata"), "{}").unwrap();
        fs::write(dir.join("IMG_1_Hdr_2.tiff.0a1b2c.tirdata"), "{}").unwrap();
        fs::write(dir.join("IMG_1_Hdr_3.xmp"), "").unwrap();
        assert_eq!(
            super::unique_output_path(dir, "IMG_1_Hdr", "tiff"),
            dir.join("IMG_1_Hdr_4.tiff")
        );
    }

    #[test]
    fn embedded_jpeg_beyond_the_exif_prefix_is_sliced_from_the_file() {
        let jpeg_offset = 500_000;
        let jpeg = [0xff, 0xd8, 0xff, 0xd9];
        let mut bytes = crate::exif_processing::test_tiff::little_endian(
            1024 * 1024,
            8,
            &[
                (0x0201, 4, 1, jpeg_offset as u32),
                (0x0202, 4, 1, jpeg.len() as u32),
            ],
        );
        bytes[jpeg_offset..jpeg_offset + jpeg.len()].copy_from_slice(&jpeg);

        let exif = crate::exif_processing::read_exif(&bytes).unwrap();
        assert!(exif.buf().len() < jpeg_offset);
        assert_eq!(
            super::find_embedded_jpeg(&exif, &bytes, exif::In::PRIMARY),
            Some(&jpeg[..])
        );
    }
}

fn exif_read_pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(rayon::current_num_threads())
            .thread_name(|index| format!("exif-read-{index}"))
            .build()
            .ok()
    })
    .as_ref()
}

/// Threads that render thumbnails again after an edit was written to many photos (Auto
/// Sync, Paste Settings, Reset, the lens commands). A pool of their own keeps those full
/// RAW decodes off the global rayon pool, which Develop's renders use.
const EDIT_REFRESH_THREADS: usize = 2;

fn edit_refresh_pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(EDIT_REFRESH_THREADS)
            .start_handler(|_| crate::image_preload::set_current_thread_background(true))
            .thread_name(|index| format!("edit-refresh-{index}"))
            .build()
            .ok()
    })
    .as_ref()
}

/// Counts `count` photos whose thumbnails follow an edit written to many photos; each ends with
/// `finish_edit_thumbnail`.
fn start_edit_thumbnails(state: &AppState, app_handle: &AppHandle, count: usize) {
    if count == 0 {
        return;
    }
    let mut refreshes = state.thumbnail_manager.edit_refreshes.lock().unwrap();
    refreshes.unfinished += count;
    state.background_activity.update(app_handle, |tasks| {
        tasks.start(TaskKind::EditThumbnails, count)
    });
}

fn finish_edit_thumbnail(state: &AppState, app_handle: &AppHandle) {
    let mut refreshes = state.thumbnail_manager.edit_refreshes.lock().unwrap();
    refreshes.unfinished -= 1;
    state.background_activity.update(app_handle, |tasks| {
        tasks.advance(TaskKind::EditThumbnails);
        if refreshes.unfinished == 0 {
            tasks.finish(TaskKind::EditThumbnails);
        }
    });
}

/// Renders the thumbnails of `paths` again after their sidecars changed, in the
/// background on `edit_refresh_pool`, newest request first. A path changed again before
/// its turn is skipped without decoding, so only its latest request renders.
fn refresh_edited_thumbnails(app_handle: &AppHandle, paths: Vec<String>) {
    let state = app_handle.state::<AppState>();
    let manager = &state.thumbnail_manager;
    let requests: Vec<(String, usize)> = paths
        .into_iter()
        .map(|path| {
            let generation = manager.begin_live_update(&path);
            (path, generation)
        })
        .collect();
    let count = requests.len();
    start_edit_thumbnails(&state, app_handle, count);
    manager
        .edit_refreshes
        .lock()
        .unwrap()
        .queue
        .extend(requests);

    for _ in 0..count {
        let app_handle = app_handle.clone();
        let job = move || render_next_edit_refresh(&app_handle);
        match edit_refresh_pool() {
            Some(pool) => pool.spawn(job),
            None => rayon::spawn(job),
        }
    }
}

fn render_next_edit_refresh(app_handle: &AppHandle) {
    let state = app_handle.state::<AppState>();
    let manager = &state.thumbnail_manager;
    // Before taking the photo, so that it is still the newest request.
    state.interactive_work.wait_for_background_turn();
    let Some((path, generation)) = manager.edit_refreshes.lock().unwrap().queue.pop() else {
        return;
    };

    if manager.is_latest_live_update(&path, generation) {
        match resolve_thumbnail_cache_dir(app_handle) {
            Ok(thumb_cache_dir) => {
                let settings =
                    crate::app_settings::settings_snapshot(app_handle).unwrap_or_default();
                if let Some((thumbnail_path, rating, edit)) = generate_single_thumbnail_and_cache(
                    &path,
                    &thumb_cache_dir,
                    None,
                    None,
                    true,
                    app_handle,
                    &settings,
                ) && manager.is_latest_live_update(&path, generation)
                {
                    emit_thumbnail_generated(
                        app_handle,
                        &path,
                        &thumbnail_path,
                        rating,
                        &edit,
                        true,
                    );
                }
            }
            Err(error) => {
                log::warn!("Unable to initialize thumbnail cache directory: {error}");
                emit_thumbnail_cache_setup_error(app_handle, &path, &error);
            }
        }
    }

    manager.finish_live_update(&path, generation);
    finish_edit_thumbnail(&state, app_handle);
}

/// An image's EXIF as the Library shows it: the copy cached in its sidecar, which needs no access
/// to the image file (for a RAW only once it has the pixel dimensions), else read from the file;
/// empty for a cloud placeholder, which reading would download, or an unreadable file.
pub(crate) fn library_exif(source_path: &Path) -> HashMap<String, String> {
    let source_path_str = source_path.to_string_lossy();
    let cached = crate::exif_processing::read_sidecar_exif(source_path).filter(|exif| {
        !is_raw_file(source_path) || crate::exif_processing::has_pixel_dimensions(exif)
    });
    if let Some(exif) = cached {
        exif
    } else if is_cloud_placeholder(source_path) {
        HashMap::new()
    } else if let Ok(mmap) = read_file_mapped(source_path) {
        crate::exif_processing::read_exif_data(&source_path_str, &mmap)
    } else if let Ok(bytes) = fs::read(source_path) {
        crate::exif_processing::read_exif_data(&source_path_str, &bytes)
    } else {
        HashMap::new()
    }
}

#[tauri::command]
pub async fn read_exif_for_paths(
    paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<HashMap<String, HashMap<String, String>>, String> {
    // Belongs to the folder listed last; a newer listing makes the rest pointless.
    let generation = app_handle
        .state::<crate::AppState>()
        .library_scan_generation
        .load(Ordering::Acquire);
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<crate::AppState>();
        let read_all = || {
            paths
                .par_iter()
                .filter_map(|virtual_path| {
                    if !is_library_scan_current(&state, generation) {
                        return None;
                    }
                    let (source_path, _) = parse_virtual_path(virtual_path);
                    let map = library_exif(&source_path);
                    if map.is_empty() {
                        None
                    } else {
                        Some((virtual_path.clone(), map))
                    }
                })
                .collect::<HashMap<String, HashMap<String, String>>>()
        };

        // Not the global pool: reads that block on a network share would stall
        // thumbnails and Develop there.
        let exif_data = match exif_read_pool() {
            Some(pool) => pool.install(read_all),
            None => read_all(),
        };

        Ok(exif_data)
    })
    .await
    .unwrap_or_else(|e| Err(format!("Task failed: {}", e)))
}

#[tauri::command]
pub async fn update_exif_fields(
    paths: Vec<String>,
    updates: HashMap<String, String>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let xmp = xmp_sync_mode(&app_handle);
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .par_iter()
            .for_each(|path| update_exif_fields_for_path(path, &updates, xmp));
        Ok(())
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// With XMP sync on, whether a missing XMP is created (`create_xmp_if_missing`); `None` with it off.
pub(crate) fn xmp_sync_mode(app_handle: &AppHandle) -> Option<bool> {
    xmp_sync_setting(&load_settings(app_handle.clone()).unwrap_or_default())
}

fn xmp_sync_setting(settings: &crate::app_settings::AppSettings) -> Option<bool> {
    settings
        .enable_xmp_sync
        .unwrap_or(false)
        .then(|| settings.create_xmp_if_missing.unwrap_or(false))
}

/// `xmp_sync_setting` for `path`, for `sidecar_store::update`: `None` for a virtual copy, whose XMP
/// belongs to the physical image.
pub(crate) fn xmp_sync_for_path(
    settings: &crate::app_settings::AppSettings,
    path: &str,
) -> Option<bool> {
    xmp_sync_setting(settings).filter(|_| !path.contains("?vc="))
}

/// Sets (or, when empty, clears) EXIF fields such as `Artist` in the image's
/// sidecar, reading the image's EXIF first when the sidecar has none. With
/// `xmp` (`xmp_sync_mode`) the XMP follows: `XMP_METADATA_FIELDS` are written,
/// and one cleared here is removed from it too.
pub(crate) fn update_exif_fields_for_path(
    path: &str,
    updates: &HashMap<String, String>,
    xmp: Option<bool>,
) {
    let original_path = Path::new(path);
    // Read before the lock: parsing the image's EXIF is file work.
    let image_exif = || {
        if let Ok(mmap) = read_file_mapped(original_path) {
            crate::exif_processing::read_exif_data_from_bytes(path, &mmap)
        } else if let Ok(bytes) = fs::read(original_path) {
            crate::exif_processing::read_exif_data_from_bytes(path, &bytes)
        } else {
            HashMap::new()
        }
    };
    let fallback_exif = crate::exif_processing::read_sidecar_exif(original_path)
        .is_none()
        .then(image_exif);

    let (source_path, _) = parse_virtual_path(path);
    let xmp = xmp.filter(|_| !path.contains("?vc="));
    let cleared: Vec<&XmpMetadataField> = XMP_METADATA_FIELDS
        .iter()
        .filter(|field| {
            updates
                .get(field.key)
                .is_some_and(|value| value.trim().is_empty())
        })
        .collect();
    // The fields cleared from the XMP after the update wrote it, under the same lock.
    crate::sidecar_store::with_stem_locks(&[&source_path], || {
        let _ = crate::sidecar_store::update(path, xmp, |metadata| {
            let mut exif_data = metadata.exif.take().or(fallback_exif).unwrap_or_default();
            for (k, v) in updates {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    exif_data.remove(k);
                } else {
                    exif_data.insert(k.clone(), trimmed.to_string());
                }
            }
            metadata.exif = Some(exif_data);
            Ok(true)
        });
        if xmp.is_some()
            && !cleared.is_empty()
            && crate::sidecar_store::owns_stem_xmp(&source_path)
            && let Some(xmp_path) = resolve_xmp_path(&source_path)
            && let Ok(mut content) = fs::read_to_string(&xmp_path)
        {
            for field in &cleared {
                set_xmp_metadata_field(&mut content, field, None);
            }
            let _ = write_metadata_file(&xmp_path, &content);
        }
    });
    // A changed lens, focal length or aperture changes the version 2 profile.
    crate::lens_correction::forget_lens_profiles(path);
}

fn match_disk_kind(disks: &Disks, canonical: &Path) -> Option<bool> {
    let mut best_match: Option<(&Path, bool)> = None;

    for disk in disks.list() {
        let mount_point = disk.mount_point();
        if canonical.starts_with(mount_point) {
            let is_longer_match = best_match
                .map(|(current, _)| mount_point.as_os_str().len() > current.as_os_str().len())
                .unwrap_or(true);
            if is_longer_match {
                best_match = Some((mount_point, disk.kind() == sysinfo::DiskKind::HDD));
            }
        }
    }

    best_match.map(|(_, is_hdd)| is_hdd)
}

fn update_rotational_disk_flag(path: &str, app_handle: &AppHandle) {
    let state = app_handle.state::<crate::AppState>();
    let Ok(canonical) = Path::new(path).canonicalize() else {
        return;
    };

    let cached_match = {
        let cache = state.disks_cache.lock().unwrap();
        cache
            .as_ref()
            .and_then(|disks| match_disk_kind(disks, &canonical))
    };

    match cached_match {
        Some(is_hdd) => {
            state
                .thumbnail_manager
                .rotational_disk
                .store(is_hdd, Ordering::Relaxed);
        }
        None => {
            if !state.disks_cache_refreshing.swap(true, Ordering::Relaxed) {
                let refresh_app_handle = app_handle.clone();
                thread::spawn(move || {
                    let disks = Disks::new_with_refreshed_list();
                    let state = refresh_app_handle.state::<crate::AppState>();
                    *state.disks_cache.lock().unwrap() = Some(disks);
                    state.disks_cache_refreshing.store(false, Ordering::Relaxed);
                });
            }
        }
    }
}

/// One image file found by a folder listing, with the copy IDs of its sidecars
/// (`None` is the physical image's own sidecar).
struct ListingTask {
    path_str: String,
    file_name: String,
    path_buf: PathBuf,
    sidecars: Vec<Option<String>>,
}

/// The modification time in seconds (0 when unknown) and the size of a listed file.
fn listed_file_stamp(path: &Path) -> (u64, Option<u64>) {
    let Ok(metadata) = fs::metadata(path) else {
        return (0, None);
    };
    let modified = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (modified, Some(metadata.len()))
}

/// Lists one image and its virtual copies. Returns nothing once a newer listing started.
fn list_image_entries(
    task: ListingTask,
    defer_physical_metadata: bool,
    enable_xmp_sync: bool,
    settings: &AppSettings,
    app_handle: &AppHandle,
    is_current: &(impl Fn() -> bool + Sync),
) -> Vec<ImageFile> {
    if !is_current() {
        return Vec::new();
    }
    let ListingTask {
        path_str,
        file_name,
        path_buf,
        sidecars,
    } = task;
    let (modified, size) = listed_file_stamp(&path_buf);

    let is_cloud_placeholder = is_cloud_placeholder(&path_buf);

    let mut file_results = Vec::with_capacity(sidecars.len());

    for copy_id_opt in sidecars {
        let (mut virtual_path, is_virtual_copy, sidecar_filename) = match copy_id_opt {
            Some(id) => (
                format!("{}?vc={}", path_str, id),
                true,
                format!("{}.{}.tirdata", file_name, id),
            ),
            None => (path_str.clone(), false, format!("{}.tirdata", file_name)),
        };

        let sidecar_path = path_buf.with_file_name(sidecar_filename);

        let xmp_path = enable_xmp_sync
            .then(|| resolve_xmp_path(&path_buf))
            .flatten();
        let xmp_is_placeholder = xmp_path
            .as_deref()
            .is_some_and(crate::file_management::is_cloud_placeholder);
        let sidecar_is_placeholder = crate::file_management::is_cloud_placeholder(&sidecar_path);

        // A missing primary sidecar already has known default metadata. Do not
        // enqueue tens of thousands of no-op filesystem reads for a new large
        // library; only persisted metadata (or XMP that may be imported) needs
        // to be resolved by the background workers.
        let has_persisted_metadata = sidecar_path.is_file() || xmp_path.is_some();
        let metadata = if (!is_virtual_copy && defer_physical_metadata && has_persisted_metadata)
            || sidecar_is_placeholder
            || xmp_is_placeholder
        {
            enqueue_metadata(
                app_handle,
                virtual_path.clone(),
                path_buf.clone(),
                sidecar_path.clone(),
            );
            pending_image_metadata(&path_buf)
        } else {
            resolve_image_metadata(
                &path_buf,
                &sidecar_path,
                enable_xmp_sync && !is_virtual_copy,
                settings,
            )
        };

        if is_virtual_copy
            && let Some(copy_suffix) = metadata
                .copy_name_suffix
                .as_deref()
                .filter(|suffix| !suffix.is_empty())
        {
            virtual_path.push_str("&name=");
            virtual_path.push_str(copy_suffix);
        }

        file_results.push(ImageFile {
            path: virtual_path,
            modified,
            size,
            edit: metadata.edit,
            tags: metadata.tags,
            exif: None,
            is_virtual_copy,
            is_raw: metadata.is_raw,
            group_id: None,
            rating: metadata.rating,
            is_cloud_placeholder,
            xmp_stack: metadata.xmp_stack,
            metadata_pending: metadata.pending,
        });
    }

    file_results
}

/// Resolves the listed images and groups them, unless a newer listing superseded this one.
fn resolve_listing(
    tasks: Vec<ListingTask>,
    generation: usize,
    settings: &AppSettings,
    app_handle: &AppHandle,
) -> Result<Vec<ImageFile>, String> {
    let enable_xmp_sync = settings.enable_xmp_sync.unwrap_or(false);
    let state = app_handle.state::<crate::AppState>();
    let is_current = || is_library_scan_current(&state, generation);
    let defer_physical_metadata = should_defer_metadata(tasks.len());
    let process_task = |task| {
        list_image_entries(
            task,
            defer_physical_metadata,
            enable_xmp_sync,
            settings,
            app_handle,
            &is_current,
        )
    };

    // Large folders already defer persisted metadata to a bounded worker pool.
    // Reconciliation is dominated by filesystem calls (including macOS
    // placeholder lstat checks), so spreading it over every Rayon thread only
    // saturates the machine and starves the WebKit UI process.
    let mut result_list: Vec<ImageFile> = if defer_physical_metadata {
        tasks.into_iter().flat_map(process_task).collect()
    } else {
        tasks.into_par_iter().flat_map(process_task).collect()
    };
    if !is_current() {
        return Err(LIBRARY_SCAN_SUPERSEDED.to_string());
    }

    assign_group_ids(&mut result_list, settings);
    Ok(result_list)
}

/// Resolves the images listed in one folder and saves its catalog snapshot, unless a newer
/// listing superseded this one (then nothing is saved).
fn finish_listing(
    path: &str,
    recursive: bool,
    tasks: Vec<ListingTask>,
    generation: usize,
    settings: &AppSettings,
    app_handle: &AppHandle,
) -> Result<Vec<ImageFile>, String> {
    let listed = resolve_listing(tasks, generation, settings, app_handle)?;
    if let Err(error) = crate::library_catalog::save_folder_snapshot(
        app_handle,
        path,
        recursive,
        settings.enable_xmp_sync.unwrap_or(false),
        &listed,
    ) {
        eprintln!("Failed to update library catalog for {path}: {error}");
    }
    Ok(listed)
}

/// The images directly in a folder.
fn read_folder(path: &str) -> Result<Vec<ListingTask>, String> {
    let entries = fs::read_dir(path).map_err(|e| e.to_string())?;
    let mut images = Vec::new();
    let mut sidecars_by_filename: HashMap<String, Vec<Option<String>>> = HashMap::new();

    for entry in entries {
        // A failed read must not leave a short listing that looks complete.
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.to_string()),
        };
        let entry_path = entry.path();
        let file_name = entry
            .file_name()
            .into_string()
            .unwrap_or_else(|os| os.to_string_lossy().into_owned());

        if let Some((source_filename, copy_id)) = parse_sidecar_filename(&file_name) {
            sidecars_by_filename
                .entry(source_filename)
                .or_default()
                .push(copy_id);
        } else if is_supported_image_file(&file_name) {
            images.push((file_name, entry_path));
        }
    }

    Ok(images
        .into_iter()
        .map(|(file_name, path_buf)| ListingTask {
            sidecars: sidecars_by_filename
                .remove(&file_name)
                .unwrap_or_else(|| vec![None]),
            path_str: path_buf.to_string_lossy().into_owned(),
            file_name,
            path_buf,
        })
        .collect())
}

fn list_images_in_dir_sync(path: String, app_handle: AppHandle) -> Result<Vec<ImageFile>, String> {
    let generation = begin_library_scan(&app_handle);
    clear_pending_metadata(&app_handle);
    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    update_rotational_disk_flag(&path, &app_handle);

    let tasks = read_folder(&path)?;
    let listed = finish_listing(&path, false, tasks, generation, &settings, &app_handle);
    if listed.is_ok() {
        recount_opened_folder(&path, &app_handle);
        crate::keyword_index::refresh_opened_folder(&app_handle, &path, false);
    }
    listed
}

// Runs off the main thread: a synchronous command would block every other IPC
// call (and the window) until a large or network folder is listed.
#[tauri::command]
pub async fn list_images_in_dir(
    path: String,
    app_handle: AppHandle,
) -> Result<Vec<ImageFile>, String> {
    tauri::async_runtime::spawn_blocking(move || list_images_in_dir_sync(path, app_handle))
        .await
        .map_err(|error| format!("Image scan task failed: {error}"))?
}

/// The images in a folder and every folder below it.
struct FolderWalk {
    tasks: Vec<ListingTask>,
    folder_counts: Vec<(String, usize)>,
    /// The folders below it that could not be read.
    unreadable: Vec<String>,
}

/// Walks a folder and every folder below it the Library shows, while `is_current`.
fn walk_folder(path: &str, is_current: impl Fn() -> bool) -> Result<FolderWalk, String> {
    let root_path = Path::new(path);
    let mut images = Vec::new();

    let mut sidecars_by_path: HashMap<PathBuf, Vec<Option<String>>> = HashMap::new();
    let mut folders = Vec::new();
    let mut unreadable = Vec::new();

    let walk = WalkDir::new(root_path).into_iter().filter_entry(|entry| {
        entry.depth() == 0 || !entry.file_type().is_dir() || !is_skipped_dir(entry.path())
    });
    for entry in walk {
        if !is_current() {
            return Err(LIBRARY_SCAN_SUPERSEDED.to_string());
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                // The folder itself must be readable; a subfolder that is not is skipped and
                // named to the user (owner 2026-12-17), one that vanished during the scan is not.
                if error.depth() == 0 {
                    return Err(error.to_string());
                }
                if error.io_error().map(std::io::Error::kind) != Some(std::io::ErrorKind::NotFound)
                    && let Some(path) = error.path()
                {
                    unreadable.push(path.to_string_lossy().into_owned());
                }
                continue;
            }
        };
        let entry_path = entry.path();
        if entry.file_type().is_dir() {
            folders.push(entry_path.to_path_buf());
            continue;
        }
        if !entry_path.is_file() {
            continue;
        }

        let file_name = entry_path.file_name().unwrap_or_default().to_string_lossy();
        if let Some((source_filename, copy_id)) = parse_sidecar_filename(&file_name) {
            if let Some(parent) = entry_path.parent() {
                sidecars_by_path
                    .entry(parent.join(source_filename))
                    .or_default()
                    .push(copy_id);
            }
        } else if is_supported_image_file(entry_path.to_string_lossy().as_ref()) {
            images.push(entry_path.to_path_buf());
        }
    }

    let folder_counts = folder_counts_from_listing(root_path, folders, &images);
    let tasks = images
        .into_iter()
        .map(|path_buf| ListingTask {
            sidecars: sidecars_by_path
                .remove(&path_buf)
                .unwrap_or_else(|| vec![None]),
            path_str: path_buf.to_string_lossy().into_owned(),
            file_name: path_buf
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path_buf,
        })
        .collect();
    Ok(FolderWalk {
        tasks,
        folder_counts,
        unreadable,
    })
}

/// Names the folders below `path` that a listing could not read to the user.
fn report_unreadable_folders(app_handle: &AppHandle, path: &str, folders: &[String]) {
    if !folders.is_empty() {
        let _ = app_handle.emit(
            "listing-unreadable-folders",
            serde_json::json!({ "path": path, "folders": folders }),
        );
    }
}

fn list_images_recursive_sync(
    path: String,
    app_handle: AppHandle,
) -> Result<Vec<ImageFile>, String> {
    let generation = begin_library_scan(&app_handle);
    clear_pending_metadata(&app_handle);
    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    update_rotational_disk_flag(&path, &app_handle);

    let state = app_handle.state::<crate::AppState>();
    let walk = walk_folder(&path, || is_library_scan_current(&state, generation))?;
    let listed = finish_listing(&path, true, walk.tasks, generation, &settings, &app_handle);
    if listed.is_ok() {
        report_unreadable_folders(&app_handle, &path, &walk.unreadable);
        remember_recursive_listing_counts(&path, walk.folder_counts, &app_handle);
        crate::keyword_index::refresh_opened_folder(&app_handle, &path, true);
    }
    listed
}

#[tauri::command]
pub async fn list_images_recursive(
    path: String,
    app_handle: AppHandle,
) -> Result<Vec<ImageFile>, String> {
    tauri::async_runtime::spawn_blocking(move || list_images_recursive_sync(path, app_handle))
        .await
        .map_err(|error| format!("Recursive image scan task failed: {error}"))?
}

/// The photos of several folders listed together (Plan item 175).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoldersListing {
    images: Vec<ImageFile>,
    /// The folders that could not be read, a deleted one say.
    unavailable: Vec<String>,
}

/// The images of several folders, each image once when one folder holds another.
struct FoldersWalk {
    tasks: Vec<ListingTask>,
    unavailable: Vec<String>,
    unreadable: Vec<String>,
}

/// Reads several folders, with the folders below them when `recursive`, while `is_current`. A folder
/// that cannot be read leaves the others listed.
fn walk_folders(
    paths: &[String],
    recursive: bool,
    is_current: impl Fn() -> bool,
) -> Result<FoldersWalk, String> {
    let mut walked = FoldersWalk {
        tasks: Vec::new(),
        unavailable: Vec::new(),
        unreadable: Vec::new(),
    };
    for path in paths {
        let tasks = if recursive {
            walk_folder(path, &is_current).map(|walk| {
                walked.unreadable.extend(walk.unreadable);
                walk.tasks
            })
        } else {
            read_folder(path)
        };
        if !is_current() {
            return Err(LIBRARY_SCAN_SUPERSEDED.to_string());
        }
        match tasks {
            Ok(tasks) => walked.tasks.extend(tasks),
            Err(error) => {
                log::warn!("Could not list {path}: {error}");
                walked.unavailable.push(path.clone());
            }
        }
    }
    let mut listed = HashSet::new();
    walked
        .tasks
        .retain(|task| listed.insert(task.path_buf.clone()));
    let mut named = HashSet::new();
    walked
        .unreadable
        .retain(|folder| named.insert(folder.clone()));
    Ok(walked)
}

fn list_images_in_folders_sync(
    paths: Vec<String>,
    recursive: bool,
    app_handle: AppHandle,
) -> Result<FoldersListing, String> {
    let generation = begin_library_scan(&app_handle);
    clear_pending_metadata(&app_handle);
    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    if let Some(first) = paths.first() {
        update_rotational_disk_flag(first, &app_handle);
    }

    let state = app_handle.state::<crate::AppState>();
    let walked = walk_folders(&paths, recursive, || {
        is_library_scan_current(&state, generation)
    })?;
    let images = resolve_listing(walked.tasks, generation, &settings, &app_handle)?;
    report_unreadable_folders(&app_handle, &paths.join("\n"), &walked.unreadable);
    for path in paths
        .iter()
        .filter(|path| !walked.unavailable.contains(path))
    {
        crate::keyword_index::refresh_opened_folder(&app_handle, path, recursive);
    }
    Ok(FoldersListing {
        images,
        unavailable: walked.unavailable,
    })
}

#[tauri::command]
pub async fn list_images_in_folders(
    paths: Vec<String>,
    recursive: bool,
    app_handle: AppHandle,
) -> Result<FoldersListing, String> {
    crate::blocking_command::run_blocking(move || {
        list_images_in_folders_sync(paths, recursive, app_handle)
    })
    .await
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AlbumItem {
    Album {
        id: String,
        name: String,
        icon: Option<String>,
        images: Vec<String>,
    },
    Group {
        id: String,
        name: String,
        icon: Option<String>,
        children: Vec<AlbumItem>,
    },
}

/// The open library's folder holding `albums.json` and the albums' publish records;
/// the settings backup saves all of it.
pub(crate) fn albums_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let albums_dir = crate::library::current(app_handle)?.albums_dir();
    if !albums_dir.exists() {
        // Not its parents: a library folder that is gone (an unplugged drive) is an error.
        fs::create_dir(&albums_dir)
            .or_else(|e| if albums_dir.is_dir() { Ok(()) } else { Err(e) })
            .map_err(|e| e.to_string())?;
    }
    Ok(albums_dir)
}

fn get_albums_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    Ok(albums_dir(app_handle)?.join("albums.json"))
}

pub fn sort_album_tree(items: &mut [AlbumItem]) {
    items.sort_by(|a, b| {
        let get_sort_key = |item: &AlbumItem| match item {
            AlbumItem::Group { name, .. } => (0, name.to_lowercase()),
            AlbumItem::Album { name, .. } => (1, name.to_lowercase()),
        };

        let key_a = get_sort_key(a);
        let key_b = get_sort_key(b);

        key_a.cmp(&key_b)
    });

    for item in items.iter_mut() {
        if let AlbumItem::Group { children, .. } = item {
            sort_album_tree(children);
        }
    }
}

/// Serializes every read-modify-write of the album file, so concurrent
/// updates (adding photos, renames, deletions, the panel saving its tree)
/// cannot interleave and lose one another. Only the commands below take it;
/// they share the unlocked `read_albums` and `write_albums`. Previous Import
/// (`previous_import`) takes it too, as it follows the same path changes.
static ALBUMS_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock_albums() -> std::sync::MutexGuard<'static, ()> {
    ALBUMS_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn read_albums(path: &Path) -> Result<Vec<AlbumItem>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut items: Vec<AlbumItem> = serde_json::from_str(&content).map_err(|e| e.to_string())?;
    sort_album_tree(&mut items);
    Ok(items)
}

fn write_albums(path: &Path, mut tree: Vec<AlbumItem>) -> Result<(), String> {
    sort_album_tree(&mut tree);
    let json_string = serde_json::to_string_pretty(&tree).map_err(|e| e.to_string())?;
    write_file_atomically(path, json_string.as_bytes())
}

#[tauri::command]
pub fn get_albums(app_handle: AppHandle) -> Result<Vec<AlbumItem>, String> {
    let path = get_albums_path(&app_handle)?;
    let _guard = lock_albums();
    read_albums(&path)
}

/// The photos of one album, in album order (`None`: no album has the id).
pub(crate) fn album_images(
    app_handle: &AppHandle,
    album_id: &str,
) -> Result<Option<Vec<String>>, String> {
    fn find(items: Vec<AlbumItem>, album_id: &str) -> Option<Vec<String>> {
        items.into_iter().find_map(|item| match item {
            AlbumItem::Album { id, images, .. } if id == album_id => Some(images),
            AlbumItem::Album { .. } => None,
            AlbumItem::Group { children, .. } => find(children, album_id),
        })
    }
    let path = get_albums_path(app_handle)?;
    let _guard = lock_albums();
    Ok(find(read_albums(&path)?, album_id))
}

#[tauri::command]
pub fn save_albums(tree: Vec<AlbumItem>, app_handle: AppHandle) -> Result<(), String> {
    let path = get_albums_path(&app_handle)?;
    let _guard = lock_albums();
    write_albums(&path, tree)
}

/// Adds `item` at the top of the album tree (the duplicate finder's album folder, Plan item 151).
pub(crate) fn add_album_item(app_handle: &AppHandle, item: AlbumItem) -> Result<(), String> {
    let path = get_albums_path(app_handle)?;
    let _guard = lock_albums();
    let mut tree = read_albums(&path)?;
    tree.push(item);
    write_albums(&path, tree)
}

/// Removes the albums and album folders with these ids, wherever they are; false when none was
/// there any more.
pub(crate) fn remove_album_items(
    app_handle: &AppHandle,
    ids: &HashSet<String>,
) -> Result<bool, String> {
    fn remove(items: &mut Vec<AlbumItem>, ids: &HashSet<String>) -> bool {
        let count = items.len();
        items.retain(|item| match item {
            AlbumItem::Album { id, .. } | AlbumItem::Group { id, .. } => !ids.contains(id),
        });
        let mut removed = items.len() != count;
        for item in items.iter_mut() {
            if let AlbumItem::Group { children, .. } = item {
                removed |= remove(children, ids);
            }
        }
        removed
    }
    let path = get_albums_path(app_handle)?;
    let _guard = lock_albums();
    let mut tree = read_albums(&path)?;
    let removed = remove(&mut tree, ids);
    if removed {
        write_albums(&path, tree)?;
    }
    Ok(removed)
}

#[tauri::command]
pub fn add_to_album(
    album_id: String,
    paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let albums_path = get_albums_path(&app_handle)?;
    let guard = lock_albums();
    let mut tree = read_albums(&albums_path)?;

    fn add_recursive(items: &mut [AlbumItem], target_id: &str, paths_to_add: &Vec<String>) -> bool {
        for item in items.iter_mut() {
            #[allow(clippy::collapsible_match)]
            match item {
                AlbumItem::Album { id, images, .. } if id == target_id => {
                    for p in paths_to_add {
                        if !images.contains(p) {
                            images.push(p.clone());
                        }
                    }
                    return true;
                }
                AlbumItem::Group { children, .. } => {
                    if add_recursive(children, target_id, paths_to_add) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    if !add_recursive(&mut tree, &album_id, &paths) {
        return Ok(());
    }
    write_albums(&albums_path, tree)?;
    drop(guard);
    // The publish record counts the new photos, after the album file is free.
    crate::album_publish::note_added_photos(&app_handle, &album_id, &paths);
    Ok(())
}

pub(crate) fn sync_album_path_changes(
    app_handle: &AppHandle,
    renames: Option<&HashMap<String, String>>,
    deletions: Option<&HashSet<String>>,
    folder_rename: Option<(&str, &str)>,
) {
    let Ok(albums_path) = get_albums_path(app_handle) else {
        return;
    };
    let guard = lock_albums();
    if let Ok(mut tree) = read_albums(&albums_path) {
        let mut changed = false;

        fn process_nodes(
            nodes: &mut [AlbumItem],
            renames: Option<&HashMap<String, String>>,
            deletions: Option<&HashSet<String>>,
            folder_rename: Option<(&str, &str)>,
            changed: &mut bool,
        ) {
            for node in nodes.iter_mut() {
                match node {
                    AlbumItem::Album { images, .. } => {
                        *changed |= follow_path_changes(images, renames, deletions, folder_rename);
                    }
                    AlbumItem::Group { children, .. } => {
                        process_nodes(children, renames, deletions, folder_rename, changed);
                    }
                }
            }
        }

        process_nodes(&mut tree, renames, deletions, folder_rename, &mut changed);

        if changed {
            let _ = write_albums(&albums_path, tree);
        }
    }
    crate::previous_import::follow_path_changes(app_handle, |images| {
        follow_path_changes(images, renames, deletions, folder_rename)
    });
    crate::duplicate_finder::follow_path_changes(app_handle, |images| {
        follow_path_changes(images, renames, deletions, folder_rename)
    });
    drop(guard);
    // The publish records follow the same moves, after the album file is free.
    if renames.is_some() || folder_rename.is_some() {
        crate::album_publish::follow_moved_photos(app_handle, |path| {
            moved_album_path(path, renames, folder_rename)
        });
    }
}

/// Moves an album's photos along with renames and drops the deleted ones (a
/// deleted folder takes its photos, a deleted original its virtual copies);
/// true when anything changed.
fn follow_path_changes(
    images: &mut Vec<String>,
    renames: Option<&HashMap<String, String>>,
    deletions: Option<&HashSet<String>>,
    folder_rename: Option<(&str, &str)>,
) -> bool {
    let mut changed = false;
    let is_deleted = |path: &str| {
        deletions.is_some_and(|deleted| {
            deleted.contains(path)
                || deleted.iter().any(|deleted_path| {
                    Path::new(path).starts_with(deleted_path)
                        || path
                            .rsplit_once("?vc=")
                            .is_some_and(|(base_path, _)| base_path == deleted_path)
                })
        })
    };
    let followed = images
        .drain(..)
        .filter_map(|image| {
            let current = match moved_album_path(&image, renames, folder_rename) {
                Some(moved) => {
                    changed = true;
                    moved
                }
                None => image,
            };
            if is_deleted(&current) {
                changed = true;
                None
            } else {
                Some(current)
            }
        })
        .collect();
    *images = followed;
    changed
}

/// Where an album photo is after a folder rename and file renames (a virtual
/// copy follows its original); `None` when it did not move.
fn moved_album_path(
    path: &str,
    renames: Option<&HashMap<String, String>>,
    folder_rename: Option<(&str, &str)>,
) -> Option<String> {
    let mut current = Cow::Borrowed(path);
    if let Some((old_folder, new_folder)) = folder_rename
        && let Ok(stripped) = Path::new(path).strip_prefix(old_folder)
    {
        current = Cow::Owned(
            Path::new(new_folder)
                .join(stripped)
                .to_string_lossy()
                .into_owned(),
        );
    }
    if let Some(renames) = renames {
        if let Some(new_path) = renames.get(current.as_ref()) {
            current = Cow::Owned(new_path.clone());
        } else if let Some((base_path, vc_id)) = current.rsplit_once("?vc=")
            && let Some(new_base) = renames.get(base_path)
        {
            current = Cow::Owned(format!("{new_base}?vc={vc_id}"));
        }
    }
    match current {
        Cow::Owned(moved) => Some(moved),
        Cow::Borrowed(_) => None,
    }
}

#[cfg(test)]
mod moved_album_path_tests {
    use super::*;

    /// `folder` joined with `name` as the platform writes it.
    fn joined(folder: &str, name: &str) -> String {
        Path::new(folder).join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn album_photos_follow_folder_and_file_renames_with_their_virtual_copies() {
        let renamed = joined("/new", "b.arw");
        let renames = HashMap::from([(joined("/new", "a.arw"), renamed.clone())]);
        let folder = Some(("/old", "/new"));
        assert_eq!(
            moved_album_path("/old/a.arw", Some(&renames), folder),
            Some(renamed.clone())
        );
        assert_eq!(
            moved_album_path("/old/a.arw?vc=7f", Some(&renames), folder),
            Some(format!("{renamed}?vc=7f"))
        );
        assert_eq!(
            moved_album_path("/old/c.arw", None, folder),
            Some(joined("/new", "c.arw"))
        );
        assert_eq!(
            moved_album_path("/other/a.arw", Some(&renames), folder),
            None
        );
    }

    #[test]
    fn album_photos_follow_renames_and_leave_with_their_deleted_file_or_folder() {
        let renames = HashMap::from([(joined("/a", "1.arw"), joined("/a", "one.arw"))]);
        let deletions = HashSet::from([joined("/a", "2.arw"), "/gone".to_owned()]);
        let mut images = vec![
            joined("/a", "1.arw"),
            joined("/a", "2.arw"),
            format!("{}?vc=7f", joined("/a", "2.arw")),
            joined("/gone", "3.arw"),
            joined("/a", "4.arw"),
        ];
        assert!(follow_path_changes(
            &mut images,
            Some(&renames),
            Some(&deletions),
            None
        ));
        assert_eq!(images, [joined("/a", "one.arw"), joined("/a", "4.arw")]);
        assert!(!follow_path_changes(
            &mut images,
            Some(&renames),
            Some(&deletions),
            None
        ));
    }
}

// Runs off the main thread, like `list_images_in_dir`: reading every photo's metadata would
// otherwise freeze the window, as it did whenever an open smart album gained or lost a photo.
#[tauri::command]
pub async fn get_album_images(
    paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<Vec<ImageFile>, String> {
    crate::blocking_command::run_blocking(move || get_album_images_sync(paths, app_handle)).await
}

fn get_album_images_sync(
    paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<Vec<ImageFile>, String> {
    let settings = load_settings(app_handle.clone()).unwrap_or_default();
    let enable_xmp_sync = settings.enable_xmp_sync.unwrap_or(false);

    let mut result_list: Vec<ImageFile> = paths
        .into_par_iter()
        .filter_map(|virtual_path| {
            let (source_path, sidecar_path) = parse_virtual_path(&virtual_path);
            if !source_path.exists() {
                return None;
            }

            let (modified, size) = listed_file_stamp(&source_path);

            let is_virtual_copy = virtual_path.contains("?vc=");
            let is_cloud_placeholder = is_cloud_placeholder(&source_path);

            let xmp_is_placeholder = enable_xmp_sync
                && resolve_xmp_path(&source_path)
                    .is_some_and(|p| crate::file_management::is_cloud_placeholder(&p));

            let metadata = if crate::file_management::is_cloud_placeholder(&sidecar_path)
                || xmp_is_placeholder
            {
                enqueue_metadata(
                    &app_handle,
                    virtual_path.clone(),
                    source_path.clone(),
                    sidecar_path.clone(),
                );
                pending_image_metadata(&source_path)
            } else {
                resolve_image_metadata(
                    &source_path,
                    &sidecar_path,
                    enable_xmp_sync && !is_virtual_copy,
                    &settings,
                )
            };

            Some(ImageFile {
                path: virtual_path.clone(),
                modified,
                size,
                edit: metadata.edit,
                tags: metadata.tags,
                exif: None,
                is_virtual_copy,
                is_raw: metadata.is_raw,
                group_id: None,
                rating: metadata.rating,
                is_cloud_placeholder,
                xmp_stack: metadata.xmp_stack,
                metadata_pending: metadata.pending,
            })
        })
        .collect();

    assign_group_ids(&mut result_list, &settings);
    Ok(result_list)
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderNode {
    pub name: String,
    pub path: String,
    pub children: Vec<FolderNode>,
    pub is_dir: bool,
    pub image_count: usize,
    pub contains_images: bool,
    pub has_subdirs: bool,
    pub modified: u64,
    pub created: u64,
}

/// The first line of a `CACHEDIR.TAG` file (<https://bford.info/cachedir/>).
const CACHEDIR_TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// Folders the Library never shows or lists: hidden ones, and caches marked with a
/// `CACHEDIR.TAG` file, such as build output folders.
fn is_skipped_dir(path: &Path) -> bool {
    if path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
    {
        return true;
    }
    let mut signature = [0u8; CACHEDIR_TAG_SIGNATURE.len()];
    fs::File::open(path.join("CACHEDIR.TAG"))
        .and_then(|mut tag| tag.read_exact(&mut signature))
        .is_ok_and(|()| signature == CACHEDIR_TAG_SIGNATURE)
}

fn has_subdirs(path: &Path) -> bool {
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.filter_map(Result::ok) {
            if let Ok(file_type) = entry.file_type()
                && file_type.is_dir()
                && !is_skipped_dir(&entry.path())
            {
                return true;
            }
        }
    }
    false
}

/// The folder tree's photo counts (Plan item 71): photos in a folder and every folder below it,
/// remembered in the catalog, so a launch reads only the folders it shows instead of walking the
/// library roots. A folder without a remembered count is counted from its own files and its
/// subfolders' counts, so only the unknown part of a tree is read.
pub(crate) struct FolderPhotoCounts {
    known: Mutex<HashMap<String, usize>>,
    counted: Mutex<Vec<(String, usize)>>,
}

impl FolderPhotoCounts {
    pub(crate) fn load(app_handle: &AppHandle) -> Self {
        let known =
            crate::library_catalog::load_folder_photo_counts(app_handle).unwrap_or_else(|error| {
                log::warn!("Folder photo counts could not be read: {error}");
                HashMap::new()
            });
        Self::new(known)
    }

    fn new(known: HashMap<String, usize>) -> Self {
        Self {
            known: Mutex::new(known),
            counted: Mutex::new(Vec::new()),
        }
    }

    /// Photos in `folder` and below it.
    pub(crate) fn count(&self, folder: &Path) -> usize {
        let key = crate::library_catalog::catalog_path_key(folder);
        if let Some(&count) = self.known.lock().unwrap().get(&key) {
            return count;
        }
        // An unreadable folder counts as empty, as the walk did, but is not remembered.
        let Ok(entries) = fs::read_dir(folder) else {
            return 0;
        };
        let mut count = 0;
        for entry in entries.filter_map(Result::ok) {
            match entry.file_type() {
                Ok(file_type) if file_type.is_dir() && !is_skipped_dir(&entry.path()) => {
                    count += self.count(&entry.path())
                }
                Ok(file_type) if file_type.is_file() && is_supported_image_file(entry.path()) => {
                    count += 1
                }
                _ => {}
            }
        }
        self.known.lock().unwrap().insert(key.clone(), count);
        self.counted.lock().unwrap().push((key, count));
        count
    }

    /// Stores the counts made since loading.
    pub(crate) fn save(&self, app_handle: &AppHandle) {
        let counted = std::mem::take(&mut *self.counted.lock().unwrap());
        if let Err(error) = crate::library_catalog::save_folder_photo_counts(app_handle, &counted) {
            log::warn!("Folder photo counts could not be saved: {error}");
        }
    }
}

/// Makes the folder tree count `folders` (and the folders above them) again, after ThisIsRAW
/// changed files in them; `include_subfolders` for folders whose contents changed below them.
pub(crate) fn forget_folder_photo_counts<P: AsRef<Path>>(
    app_handle: &AppHandle,
    folders: impl IntoIterator<Item = P>,
    include_subfolders: bool,
) {
    let folders: Vec<PathBuf> = folders
        .into_iter()
        .map(|folder| folder.as_ref().to_path_buf())
        .collect();
    if let Err(error) =
        crate::library_catalog::forget_folder_photo_counts(app_handle, &folders, include_subfolders)
    {
        log::warn!("Folder photo counts could not be updated: {error}");
    }
}

/// Forgets folders' photo counts when dropped: held by a command that changes files, so the tree
/// counts them again after it, however the command ends (also partway through).
pub(crate) struct RecountFoldersOnDrop {
    app_handle: AppHandle,
    folders: Vec<PathBuf>,
    include_subfolders: bool,
}

impl Drop for RecountFoldersOnDrop {
    fn drop(&mut self) {
        forget_folder_photo_counts(
            &self.app_handle,
            std::mem::take(&mut self.folders),
            self.include_subfolders,
        );
    }
}

pub(crate) fn recount_folders_afterwards(
    app_handle: &AppHandle,
    folders: Vec<PathBuf>,
    include_subfolders: bool,
) -> RecountFoldersOnDrop {
    RecountFoldersOnDrop {
        app_handle: app_handle.clone(),
        folders,
        include_subfolders,
    }
}

/// `destination` joined with each source folder's name: where copied or moved folders land.
fn landed_folders(sources: &[PathBuf], destination: &Path) -> Vec<PathBuf> {
    sources
        .iter()
        .filter_map(|source| source.file_name().map(|name| destination.join(name)))
        .collect()
}

/// The folders holding `paths` (image paths, virtual copies included), once each.
pub(crate) fn parent_folders(paths: &[String]) -> Vec<PathBuf> {
    let parents: HashSet<PathBuf> = paths
        .iter()
        .filter_map(|path| {
            let (source_path, _) = parse_virtual_path(path);
            source_path.parent().map(Path::to_path_buf)
        })
        .collect();
    parents.into_iter().collect()
}

/// Counts an opened folder again while its disk is awake, from its own files and its subfolders'
/// remembered counts, so the next launch shows its count without reading it.
fn recount_opened_folder(folder: &str, app_handle: &AppHandle) {
    let folder = PathBuf::from(folder);
    let app_handle = app_handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        forget_folder_photo_counts(&app_handle, [&folder], false);
        let counts = FolderPhotoCounts::load(&app_handle);
        counts.count(&folder);
        counts.save(&app_handle);
    });
}

/// Photos in `root` and in each of `folders` below it, from the images a walk of `root` found.
fn folder_counts_from_listing(
    root: &Path,
    folders: Vec<PathBuf>,
    images: &[PathBuf],
) -> Vec<(String, usize)> {
    let mut counts: HashMap<PathBuf, usize> =
        folders.into_iter().map(|folder| (folder, 0)).collect();
    counts.insert(root.to_path_buf(), 0);
    for image in images {
        for folder in image.ancestors().skip(1) {
            if !folder.starts_with(root) {
                break;
            }
            *counts.entry(folder.to_path_buf()).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .map(|(folder, count)| (crate::library_catalog::catalog_path_key(&folder), count))
        .collect()
}

/// Stores the counts a listing of `root` with its subfolders found, replacing what was remembered
/// for it and below it (the folders above it are counted again by the tree).
fn remember_recursive_listing_counts(
    root: &str,
    counts: Vec<(String, usize)>,
    app_handle: &AppHandle,
) {
    let root = PathBuf::from(root);
    let app_handle = app_handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        forget_folder_photo_counts(&app_handle, [&root], true);
        if let Err(error) = crate::library_catalog::save_folder_photo_counts(&app_handle, &counts) {
            log::warn!("Folder photo counts could not be saved: {error}");
        }
    });
}

fn scan_dir_lazy(
    path: &Path,
    expanded_folders: &HashSet<&str>,
    show_image_counts: bool,
    detect_images: bool,
    prefetch_one_level: bool,
    photo_counts: &FolderPhotoCounts,
) -> Result<(Vec<FolderNode>, usize, bool), std::io::Error> {
    // Hide Empty Folders needs to know whether a folder holds photos: the same count answers it.
    let needs_counts = show_image_counts || detect_images;
    let mut children_folders = Vec::new();
    let mut current_dir_image_count = 0;
    let mut current_dir_contains_images = false;

    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) => {
            log::warn!("Could not scan directory '{}': {}", path.display(), e);
            return Ok((Vec::new(), 0, false));
        }
    };

    for entry in entries.filter_map(Result::ok) {
        let current_path = entry.path();
        let (file_type, modified, created) = match entry.metadata() {
            Ok(meta) => {
                let ft = meta.file_type();
                let mod_time = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                let cre_time = meta.created().unwrap_or(mod_time);

                (
                    ft,
                    mod_time
                        .duration_since(std::time::SystemTime::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                    cre_time
                        .duration_since(std::time::SystemTime::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                )
            }
            Err(_) => continue,
        };

        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();

        let is_skipped = if file_type.is_dir() {
            is_skipped_dir(&current_path)
        } else {
            name_str.starts_with('.')
        };
        if is_skipped {
            continue;
        }

        if file_type.is_dir() {
            let path_str = current_path.to_string_lossy().into_owned();
            let is_expanded = expanded_folders.contains(path_str.as_str());

            let should_scan = is_expanded || prefetch_one_level;
            let next_prefetch = is_expanded;

            let (grand_children, sub_dir_contains_images) = if should_scan {
                let (grand_children, _, own_contains_images) = scan_dir_lazy(
                    &current_path,
                    expanded_folders,
                    show_image_counts,
                    detect_images,
                    next_prefetch,
                    photo_counts,
                )?;
                (grand_children, own_contains_images)
            } else {
                (Vec::new(), false)
            };

            // A scanned folder's subfolders are counted by now, so this reads at most its own files.
            let photo_count = needs_counts.then(|| photo_counts.count(&current_path));

            let has_any_subdirs = if should_scan {
                grand_children.iter().any(|c| c.is_dir)
            } else {
                has_subdirs(&current_path)
            };

            let contains_images = match photo_count {
                Some(count) => count > 0,
                None => {
                    sub_dir_contains_images
                        || grand_children.iter().any(|child| child.contains_images)
                }
            };

            children_folders.push(FolderNode {
                name: name_str.into_owned(),
                path: path_str,
                children: grand_children,
                is_dir: true,
                image_count: photo_count.filter(|_| show_image_counts).unwrap_or(0),
                contains_images,
                has_subdirs: has_any_subdirs,
                modified,
                created,
            });
        } else if file_type.is_file() && crate::formats::is_supported_image_file(&current_path) {
            current_dir_contains_images = true;
            if show_image_counts {
                current_dir_image_count += 1;
            }
        }
    }

    children_folders.sort_by_key(|a| a.name.to_lowercase());

    Ok((
        children_folders,
        current_dir_image_count,
        current_dir_contains_images,
    ))
}

fn get_folder_tree_sync(
    path: String,
    expanded_folders: Vec<String>,
    show_image_counts: bool,
    detect_images: bool,
    photo_counts: &FolderPhotoCounts,
) -> Result<FolderNode, String> {
    let root_path = Path::new(&path);
    if !root_path.is_dir() {
        return Err(format!("Directory does not exist: {}", path));
    }

    let (modified, created) = root_path
        .metadata()
        .map(|m| {
            let mod_time = m.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            let cre_time = m.created().unwrap_or(mod_time);
            (
                mod_time
                    .duration_since(std::time::SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                cre_time
                    .duration_since(std::time::SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            )
        })
        .unwrap_or((0, 0));

    let expanded_set: HashSet<&str> = expanded_folders.iter().map(|s| s.as_str()).collect();

    let (children, own_count, own_contains_images) = scan_dir_lazy(
        root_path,
        &expanded_set,
        show_image_counts,
        detect_images,
        true,
        photo_counts,
    )
    .map_err(|e| e.to_string())?;

    let children_sum: usize = children.iter().map(|c| c.image_count).sum();
    let has_subdirs = children.iter().any(|c| c.is_dir);
    let contains_images = own_contains_images || children.iter().any(|child| child.contains_images);

    let name = match root_path.file_name() {
        Some(n) => n.to_string_lossy().into_owned(),
        None => {
            let trimmed = path.trim_end_matches(&['/', '\\'][..]);
            if trimmed.is_empty() {
                path.clone()
            } else {
                trimmed.to_string()
            }
        }
    };

    Ok(FolderNode {
        name,
        path: path.clone(),
        children,
        is_dir: true,
        image_count: own_count + children_sum,
        contains_images,
        has_subdirs,
        modified,
        created,
    })
}

#[cfg(test)]
mod folder_photo_count_tests {
    use super::*;
    use crate::library_catalog::catalog_path_key;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn counts_photos_below_a_folder_and_remembers_each_folder() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("a");
        touch(&a.join("x.jpg"));
        touch(&a.join("b").join("y.jpg"));
        touch(&a.join("b").join("notes.txt"));
        fs::create_dir_all(a.join("c")).unwrap();

        let counts = FolderPhotoCounts::new(HashMap::new());
        assert_eq!(counts.count(&a), 2);
        let known = counts.known.lock().unwrap();
        assert_eq!(known.get(&catalog_path_key(&a.join("b"))), Some(&1));
        assert_eq!(known.get(&catalog_path_key(&a.join("c"))), Some(&0));
        assert_eq!(counts.counted.lock().unwrap().len(), 3);
    }

    #[test]
    fn a_remembered_count_is_used_without_reading_the_folder() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("a");
        touch(&a.join("x.jpg"));
        touch(&a.join("b").join("y.jpg"));

        let counts = FolderPhotoCounts::new(HashMap::from([(catalog_path_key(&a.join("b")), 7)]));
        assert_eq!(counts.count(&a), 8);
        assert_eq!(counts.counted.lock().unwrap().len(), 1);
    }

    #[test]
    fn hidden_and_tagged_cache_folders_are_not_counted() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("a");
        touch(&a.join("x.jpg"));
        touch(&a.join(".hidden").join("y.jpg"));
        touch(&a.join("cache").join("z.jpg"));
        let mut tag = CACHEDIR_TAG_SIGNATURE.to_vec();
        tag.extend_from_slice(b"\n# made by a test\n");
        fs::write(a.join("cache").join("CACHEDIR.TAG"), tag).unwrap();
        touch(&a.join("untagged").join("w.jpg"));
        fs::write(a.join("untagged").join("CACHEDIR.TAG"), b"not a tag").unwrap();

        assert!(is_skipped_dir(&a.join(".hidden")));
        assert!(is_skipped_dir(&a.join("cache")));
        assert!(!is_skipped_dir(&a.join("untagged")));
        let counts = FolderPhotoCounts::new(HashMap::new());
        assert_eq!(counts.count(&a), 2);
    }

    #[test]
    fn the_tree_takes_collapsed_folders_from_the_remembered_counts() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("sub")).unwrap();
        let remembered = || {
            FolderPhotoCounts::new(HashMap::from([(
                catalog_path_key(&root.path().join("sub")),
                5,
            )]))
        };
        let expanded = HashSet::new();

        let (children, _, _) =
            scan_dir_lazy(root.path(), &expanded, true, false, false, &remembered()).unwrap();
        assert_eq!(children[0].image_count, 5);
        assert!(children[0].contains_images);

        // Hide Empty Folders alone: the count answers "holds photos" but is not shown.
        let (children, _, _) =
            scan_dir_lazy(root.path(), &expanded, false, true, false, &remembered()).unwrap();
        assert_eq!(children[0].image_count, 0);
        assert!(children[0].contains_images);
    }

    #[test]
    fn a_recursive_listing_gives_every_folder_its_count() {
        let root = PathBuf::from("/photos");
        let images = [root.join("a/1.jpg"), root.join("a/b/2.jpg")];
        let folders = vec![
            root.clone(),
            root.join("a"),
            root.join("a/b"),
            root.join("e"),
        ];
        let counts: HashMap<String, usize> = folder_counts_from_listing(&root, folders, &images)
            .into_iter()
            .collect();
        assert_eq!(counts[&catalog_path_key(&root)], 2);
        assert_eq!(counts[&catalog_path_key(&root.join("a"))], 2);
        assert_eq!(counts[&catalog_path_key(&root.join("a/b"))], 1);
        assert_eq!(counts[&catalog_path_key(&root.join("e"))], 0);
        assert_eq!(counts.len(), 4);
    }
}

#[tauri::command]
pub async fn get_folder_children(
    path: String,
    show_image_counts: bool,
    hide_empty_folders: bool,
    app_handle: AppHandle,
) -> Result<Vec<FolderNode>, String> {
    match tauri::async_runtime::spawn_blocking(move || {
        let root_path = Path::new(&path);
        if !root_path.is_dir() {
            return Err(format!("Directory does not exist: {}", path));
        }
        let empty_set = HashSet::new();
        let photo_counts = FolderPhotoCounts::load(&app_handle);
        let (children, _, _) = scan_dir_lazy(
            root_path,
            &empty_set,
            show_image_counts,
            hide_empty_folders,
            false,
            &photo_counts,
        )
        .map_err(|e| e.to_string())?;
        photo_counts.save(&app_handle);

        Ok(children)
    })
    .await
    {
        Ok(Ok(children)) => Ok(children),
        Ok(Err(e)) => Err(e),
        Err(e) => Err(format!("Task failed: {}", e)),
    }
}

#[tauri::command]
pub async fn get_folder_tree(
    path: String,
    expanded_folders: Vec<String>,
    show_image_counts: bool,
    hide_empty_folders: bool,
    app_handle: AppHandle,
) -> Result<FolderNode, String> {
    let task_path = path.clone();
    let task_app_handle = app_handle.clone();
    match tauri::async_runtime::spawn_blocking(move || {
        let photo_counts = FolderPhotoCounts::load(&task_app_handle);
        let tree = get_folder_tree_sync(
            task_path,
            expanded_folders,
            show_image_counts,
            hide_empty_folders,
            &photo_counts,
        );
        photo_counts.save(&task_app_handle);
        tree
    })
    .await
    {
        Ok(Ok(folder_node)) => {
            if let Err(error) = crate::library_catalog::save_folder_tree_snapshots(
                &app_handle,
                std::slice::from_ref(&folder_node),
                show_image_counts,
                hide_empty_folders,
            ) {
                log::warn!("Failed to cache folder tree for {path}: {error}");
            }
            Ok(folder_node)
        }
        Ok(Err(e)) => Err(e),
        Err(e) => Err(format!("Failed to execute folder tree task: {}", e)),
    }
}

/// The folder menu's Refresh: forgets the photo counts of `folder_paths` and every folder below
/// them, so the next folder tree counts them again (Plan item 71).
#[tauri::command]
pub async fn refresh_folder_photo_counts(
    folder_paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        forget_folder_photo_counts(&app_handle, folder_paths, true);
    })
    .await
    .map_err(|error| format!("Folder count refresh failed: {error}"))
}

#[tauri::command]
pub async fn get_pinned_folder_trees(
    paths: Vec<String>,
    expanded_folders: Vec<String>,
    show_image_counts: bool,
    hide_empty_folders: bool,
    app_handle: AppHandle,
) -> Result<Vec<FolderNode>, String> {
    let task_app_handle = app_handle.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let photo_counts = FolderPhotoCounts::load(&task_app_handle);
        let results: Vec<Result<FolderNode, String>> = paths
            .par_iter()
            .map(|path| {
                get_folder_tree_sync(
                    path.clone(),
                    expanded_folders.clone(),
                    show_image_counts,
                    hide_empty_folders,
                    &photo_counts,
                )
            })
            .collect();
        photo_counts.save(&task_app_handle);

        let mut folder_nodes = Vec::new();
        for result in results {
            match result {
                Ok(node) => folder_nodes.push(node),
                Err(e) => log::warn!("Failed to get tree for pinned folder: {}", e),
            }
        }
        folder_nodes
    })
    .await;

    match result {
        Ok(nodes) => {
            if let Err(error) = crate::library_catalog::save_folder_tree_snapshots(
                &app_handle,
                &nodes,
                show_image_counts,
                hide_empty_folders,
            ) {
                log::warn!("Failed to cache folder trees: {error}");
            }
            Ok(nodes)
        }
        Err(e) => Err(format!("Task failed: {}", e)),
    }
}

/// Checks if the given path exists and is an iCloud placeholder file on macOS.
#[cfg(target_os = "macos")]
pub fn is_cloud_placeholder(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    const SF_DATALESS: u32 = 0x4000_0000;

    let c_path = match std::ffi::CString::new(path.as_os_str().as_bytes()) {
        Ok(p) => p,
        Err(_) => return false,
    };
    let mut stat_buf: libc::stat = unsafe { std::mem::zeroed() };
    let ret = unsafe { libc::lstat(c_path.as_ptr(), &mut stat_buf) };
    ret == 0 && (stat_buf.st_flags & SF_DATALESS) != 0
}

#[cfg(not(target_os = "macos"))]
pub fn is_cloud_placeholder(_path: &Path) -> bool {
    false
}

thread_local! {
    static FILE_MAPPING_OFF: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread runs inside `without_file_mapping`.
pub fn is_file_mapping_off() -> bool {
    FILE_MAPPING_OFF.with(Cell::get)
}

/// Runs `read` with this thread's `read_file_mapped` copying files into
/// memory instead of mapping them. A mapped file whose drive goes away (a
/// card or camera unplugged mid-read) ends the whole app with a bus error on
/// the next page it touches; a copy fails with an error instead. Used for
/// import sources, which are often cards and cameras.
pub fn without_file_mapping<T>(read: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            FILE_MAPPING_OFF.with(|off| off.set(self.0));
        }
    }
    let _restore = Restore(FILE_MAPPING_OFF.with(|off| off.replace(true)));
    read()
}

pub fn read_file_mapped(path: &Path) -> Result<Mmap, ReadFileError> {
    if !path.is_file() {
        return Err(ReadFileError::Invalid);
    }
    if !path.exists() {
        return Err(ReadFileError::NotFound);
    }
    if path.metadata().map_err(ReadFileError::Io)?.len() == 0 {
        return Err(ReadFileError::Empty);
    }
    let mut file = fs::File::open(path).map_err(ReadFileError::Io)?;
    // Filesystems that cannot lock, such as network shares or the Flatpak document portal, are mapped unlocked.
    if let Err(fs::TryLockError::WouldBlock) = file.try_lock_shared() {
        return Err(ReadFileError::Locked);
    }
    if is_file_mapping_off() {
        let len = file.metadata().map_err(ReadFileError::Io)?.len() as usize;
        let mut copy = MmapMut::map_anon(len).map_err(ReadFileError::Io)?;
        std::io::Read::read_exact(&mut file, &mut copy).map_err(ReadFileError::Io)?;
        return copy.make_read_only().map_err(ReadFileError::Io);
    }
    let mmap = unsafe {
        MmapOptions::new()
            .len(file.metadata().map_err(ReadFileError::Io)?.len() as usize)
            .map(&file)
            .map_err(ReadFileError::Io)?
    };
    Ok(mmap)
}

fn find_embedded_jpeg<'a>(
    exif: &'a exif::Exif,
    file_bytes: &'a [u8],
    ifd: exif::In,
) -> Option<&'a [u8]> {
    let offset = exif
        .get_field(exif::Tag::JPEGInterchangeFormat, ifd)?
        .value
        .get_uint(0)? as usize;
    let len = exif
        .get_field(exif::Tag::JPEGInterchangeFormatLength, ifd)?
        .value
        .get_uint(0)? as usize;
    // `read_exif` may keep only the start of a TIFF file; its offsets point into the file.
    let tiff = if exif_processing::is_tiff(file_bytes) {
        file_bytes
    } else {
        exif.buf()
    };
    tiff.get(offset..offset.checked_add(len)?)
}

fn apply_exif_orientation(img: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

fn try_load_embedded_raw_preview(source_path: &Path, target_res: u32) -> Option<DynamicImage> {
    let mmap = read_file_mapped(source_path).ok()?;
    let exif = exif_processing::read_exif(&mmap)?;

    let (jpeg_bytes, ifd) = find_embedded_jpeg(&exif, &mmap, exif::In::PRIMARY)
        .map(|b| (b, exif::In::PRIMARY))
        .or_else(|| {
            find_embedded_jpeg(&exif, &mmap, exif::In::THUMBNAIL).map(|b| (b, exif::In::THUMBNAIL))
        })?;

    let img = image::load_from_memory_with_format(jpeg_bytes, image::ImageFormat::Jpeg).ok()?;

    if img.width().max(img.height()) < (target_res as f32 * 0.95) as u32 {
        return None;
    }

    let orientation = exif
        .get_field(exif::Tag::Orientation, ifd)
        .and_then(|f| f.value.get_uint(0))
        .unwrap_or(1);

    let img = crate::colour_profile::embedded_preview_to_srgb(img, &exif, &mmap);
    Some(apply_exif_orientation(img, orientation))
}

pub fn generate_thumbnail_data(
    path_str: &str,
    gpu_context: Option<&GpuContext>,
    preloaded_image: Option<&DynamicImage>,
    app_handle: &AppHandle,
) -> anyhow::Result<DynamicImage> {
    let settings = crate::app_settings::settings_snapshot(app_handle).unwrap_or_default();
    generate_thumbnail_data_with(
        path_str,
        gpu_context,
        preloaded_image,
        app_handle,
        &settings,
        read_thumbnail_metadata(path_str, app_handle),
        || {},
    )
}

/// A photo's sidecar for its thumbnail: `None` when there is none or it does not parse, and
/// for a sidecar still in the cloud, which the metadata workers fetch.
fn read_thumbnail_metadata(path_str: &str, app_handle: &AppHandle) -> Option<ImageMetadata> {
    let (source_path, sidecar_path) = parse_virtual_path(path_str);
    if is_cloud_placeholder(&sidecar_path) {
        enqueue_metadata(app_handle, path_str.to_string(), source_path, sidecar_path);
        return None;
    }
    fs::read_to_string(&sidecar_path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
}

/// As `generate_thumbnail_data`, with the settings and sidecar the caller already has (so
/// the cache key and the render agree), running `before_decode` just before the source file
/// is read for a full decode (not for an embedded RAW preview or a cached base image).
fn generate_thumbnail_data_with(
    path_str: &str,
    gpu_context: Option<&GpuContext>,
    preloaded_image: Option<&DynamicImage>,
    app_handle: &AppHandle,
    settings: &AppSettings,
    mut metadata: Option<ImageMetadata>,
    before_decode: impl FnOnce(),
) -> anyhow::Result<DynamicImage> {
    let (source_path, _) = parse_virtual_path(path_str);
    let source_path_str = source_path.to_string_lossy().to_string();
    let is_raw = is_raw_file(&source_path_str);

    if let Some(meta) = metadata.as_mut() {
        // Metadata alone (a rating read from XMP) is not an edit: render it like a
        // photo without saved adjustments (embedded preview or the default tone mapper).
        if crate::tone_mapping::is_unedited(&meta.adjustments) {
            meta.adjustments = Value::Null;
        }
    }

    if let Some(meta) = metadata.as_mut()
        && !meta.adjustments.is_null()
    {
        apply_default_lens_profile(&mut meta.adjustments, &meta.exif, &source_path, settings);
        // Rendered only, never saved from here.
        crate::lens_correction::insert_lens_profile(&source_path_str, &mut meta.adjustments);
    }

    let adjustments = metadata
        .as_ref()
        .map_or(serde_json::Value::Null, |m| m.adjustments.clone());

    if !adjustments.is_null() && gpu_context.is_none() {
        anyhow::bail!(
            "An adjusted thumbnail requires the shared GPU renderer; refusing to publish an unprocessed fallback"
        );
    }

    let always_decode_raw = settings.always_decode_raw_thumbnails.unwrap_or(false);

    if is_raw
        && adjustments.is_null()
        && preloaded_image.is_none()
        && !always_decode_raw
        && let Some(preview) =
            try_load_embedded_raw_preview(&source_path, settings.thumbnail_resolution())
    {
        return Ok(preview);
    }

    if let (Some(context), Some(meta)) = (gpu_context, metadata)
        && !meta.adjustments.is_null()
    {
        let state = app_handle.state::<AppState>();
        let target_res = settings.thumbnail_resolution();

        let base_cache_hash = crate::cache_utils::calculate_patch_hash(&meta.adjustments);

        let crop_data: Option<Crop> = serde::Deserialize::deserialize(&meta.adjustments["crop"])
            .ok()
            .filter(|c: &Crop| c.width > 0.0 && c.height > 0.0);
        let warp = crate::render_source::warp_of(&meta.adjustments);
        // Like the editor preview: a warp runs at twice the thumbnail's size, then shrinks.
        let supersample = if warp.is_some() {
            crate::GEOMETRY_PREVIEW_SUPERSAMPLE
        } else {
            1.0
        };
        // The long side of what the thumbnail shows (the crop, else all), in `base`'s pixels.
        let shown_long_side = |base: &crate::app_state::ThumbnailBase| -> f64 {
            let (w, h) = base.image.dimensions();
            crop_data.as_ref().map_or(w.max(h) as f64, |c| {
                c.width.max(c.height) * base.scale as f64
            })
        };

        let cached_base = state
            .thumbnail_base_cache
            .lock()
            .unwrap()
            .get(path_str)
            .filter(|base| {
                base.hash == base_cache_hash
                    && (base.is_full_size
                        || shown_long_side(base) >= target_res as f64 * supersample * 0.95)
            })
            .cloned();

        let base = if let Some(hit) = cached_base {
            hit
        } else {
            let mut raw_scale_factor = 1.0f32;

            let composite_image = if let Some(img) = preloaded_image {
                image_loader::prepare_base_image(
                    img,
                    &source_path_str,
                    &adjustments,
                    image_loader::BaseSize::Original,
                )?
                .into_owned()
            } else {
                before_decode();
                let mmap_guard;
                let vec_guard;

                let file_slice: &[u8] = match read_file_mapped(&source_path) {
                    Ok(mmap) => {
                        mmap_guard = Some(mmap);
                        mmap_guard.as_ref().unwrap()
                    }
                    Err(e) => {
                        if preloaded_image.is_none() {
                            log::warn!("Fallback read for {}: {}", source_path_str, e);
                        }
                        let bytes = fs::read(&source_path).map_err(|io_err| {
                            anyhow::anyhow!(
                                "Fallback read failed for {}: {}",
                                source_path_str,
                                io_err
                            )
                        })?;
                        vec_guard = Some(bytes);
                        vec_guard.as_ref().unwrap()
                    }
                };

                let img = image_loader::load_and_composite(
                    file_slice,
                    &source_path_str,
                    &adjustments,
                    true,
                    settings,
                    None,
                )?;

                if is_raw {
                    raw_scale_factor = crate::raw_processing::get_fast_demosaic_scale_factor(
                        file_slice,
                        img.width(),
                        img.height(),
                    );
                }
                img
            };

            let (full_w, full_h) = composite_image.dimensions();
            let full_max_dim = full_w.max(full_h);

            let mut processing_dim = target_res;
            if let Some(c) = &crop_data {
                let crop_max_dim_loaded = c.width.max(c.height) * raw_scale_factor as f64;
                if crop_max_dim_loaded > 0.0 {
                    processing_dim = (target_res as f64 * full_max_dim as f64 / crop_max_dim_loaded)
                        .round() as u32;
                }
            }
            let upload_dim =
                ((processing_dim as f64 * supersample).round() as u32).min(full_max_dim);

            let is_full_size = full_max_dim <= upload_dim;
            let (image, gpu_scale) = if is_full_size {
                (composite_image, 1.0)
            } else {
                let base = crate::image_processing::downscale_f32_image(
                    &composite_image,
                    upload_dim,
                    upload_dim,
                );
                let scale = base.width() as f32 / full_w.max(1) as f32;
                (base, scale)
            };

            let base = crate::app_state::ThumbnailBase {
                hash: base_cache_hash,
                image,
                scale: gpu_scale * raw_scale_factor,
                is_full_size,
            };
            let mut cache = state.thumbnail_base_cache.lock().unwrap();
            if cache.len() > 30 {
                cache.clear();
            }
            cache.insert(path_str.to_string(), base.clone());
            base
        };

        // A supersampled warp shrinks to the thumbnail's size before the effects.
        let shown = shown_long_side(&base);
        let working_fit = (warp.is_some() && shown > target_res as f64).then(|| {
            let shrink = target_res as f64 / shown;
            let (w, h) = base.image.dimensions();
            let fit = |v: u32| ((v as f64 * shrink).round() as u32).max(1);
            (fit(w), fit(h))
        });

        let mut hasher = DefaultHasher::new();
        path_str.hash(&mut hasher);
        meta.adjustments.to_string().hash(&mut hasher);
        let mut source = crate::render_source::RenderSource::plain(&base.image, hasher.finish())
            .with_warp(warp)
            .with_working_fit(working_fit);
        let working_size = source.working_size();
        let working_scale = working_size.0 as f32 / base.image.width().max(1) as f32;
        let total_scale = base.scale * working_scale;
        source.effects = crate::render_source::Effects::prepare(&meta.adjustments, working_size);
        source.frame = crate::render_source::Frame {
            crop: crop_data.map(|c| c.scaled(total_scale as f64)),
            ..crate::render_source::Frame::from_adjustments(&meta.adjustments)
        };
        let motion_extent = crate::motion_blur::render_extent(&base.image, working_scale);
        let (preview_w, preview_h) = source.size();
        let unscaled_crop_offset = crop_data.map_or((0.0, 0.0), |c| (c.x as f32, c.y as f32));

        let mask_definitions: Vec<MaskDefinition> = meta
            .adjustments
            .get("masks")
            .and_then(|m| serde::Deserialize::deserialize(m).ok())
            .unwrap_or_else(Vec::new);

        let mask_photo = crate::mask_generation::MaskPhotoSource::decoded(
            path_str,
            &base.image,
            base.scale,
            is_raw,
        );
        let mask_bitmaps: Vec<ImageBuffer<Luma<u8>, Vec<u8>>> = mask_definitions
            .iter()
            .filter_map(|def| {
                crate::get_cached_or_generate_mask(
                    &state,
                    def,
                    preview_w,
                    preview_h,
                    total_scale,
                    (
                        unscaled_crop_offset.0 * total_scale,
                        unscaled_crop_offset.1 * total_scale,
                    ),
                    &meta.adjustments,
                    &mask_photo,
                )
            })
            .collect();

        let tm_override = crate::image_processing::resolve_tonemapper_override(settings, is_raw);
        let gpu_adjustments =
            get_adjustments_for_file(&meta.adjustments, is_raw, tm_override, path_str);
        let lut = crate::lut_processing::lut_for_adjustments(&state, &meta.adjustments);

        if let Ok(processed_image) = gpu_processing::process_thumbnail_image(
            context,
            &state,
            &source,
            gpu_processing::RenderRequest {
                adjustments: gpu_adjustments,
                mask_bitmaps: &mask_bitmaps,
                lut,
                profile: crate::custom_profile::table_for_adjustments(&meta.adjustments),
                roi: None,
                probe: None,
                on_noise_reduction_failure: gpu_processing::NoiseReductionFailure::Skip,
                motion_blur: crate::motion_blur::MotionBlurs::new(
                    &meta.adjustments,
                    (preview_w, preview_h),
                    (
                        unscaled_crop_offset.0 * total_scale,
                        unscaled_crop_offset.1 * total_scale,
                    ),
                    motion_extent,
                ),
            },
        ) {
            return Ok(processed_image);
        } else {
            return Ok(source.render_on_cpu().into_owned());
        }
    }

    let mut final_image = if let Some(img) = preloaded_image {
        image_loader::prepare_base_image(
            img,
            &source_path_str,
            &adjustments,
            image_loader::BaseSize::Original,
        )?
        .into_owned()
    } else {
        before_decode();
        match read_file_mapped(&source_path) {
            Ok(mmap) => image_loader::load_and_composite(
                &mmap,
                &source_path_str,
                &adjustments,
                true,
                settings,
                None,
            )?,
            Err(e) => {
                log::warn!("Fallback read for {}: {}", source_path_str, e);
                let bytes = fs::read(&source_path)?;
                image_loader::load_and_composite(
                    &bytes,
                    &source_path_str,
                    &adjustments,
                    true,
                    settings,
                    None,
                )?
            }
        }
    };

    if adjustments.is_null() {
        let mode = crate::tone_mapping::default_tone_mapper_mode(is_raw, settings);
        crate::tone_mapping::apply_cpu_default_look(&mut final_image, is_raw, mode, || {
            crate::baseline_exposure::natural_exposure_ev(path_str)
        });
    }

    let fallback_orientation_steps = adjustments["orientationSteps"].as_u64().unwrap_or(0) as u8;
    Ok(apply_coarse_rotation(Cow::Owned(final_image), fallback_orientation_steps).into_owned())
}

pub(crate) fn encode_thumbnail(image: &DynamicImage, target_width: u32) -> Result<Vec<u8>> {
    let thumbnail = crate::image_processing::downscale_f32_image(image, target_width, target_width);
    let mut buf = Cursor::new(Vec::new());
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, 75);
    encoder.encode_image(&thumbnail.to_rgb8())?;
    Ok(buf.into_inner())
}

fn thumbnail_adjustments_bytes(sidecar_path: &Path) -> Vec<u8> {
    fs::read_to_string(sidecar_path)
        .ok()
        .and_then(|content| serde_json::from_str::<ImageMetadata>(&content).ok())
        .and_then(|metadata| serde_json::to_vec(&metadata.adjustments).ok())
        .unwrap_or_default()
}

pub fn get_cached_thumbnail_image(path_str: &str, app_handle: &AppHandle) -> Option<DynamicImage> {
    let (_, sidecar_path) = parse_virtual_path(path_str);
    let settings = load_settings(app_handle.clone()).unwrap_or_default();
    let cache_hash = compute_thumbnail_cache_hash(
        path_str,
        &thumbnail_adjustments_bytes(&sidecar_path),
        &settings,
    )?;
    let cache_path = resolve_thumbnail_cache_dir(app_handle)
        .ok()?
        .join(format!("{cache_hash}.jpg"));
    image::open(cache_path).ok()
}

/// Where a photo's thumbnail is cached for the current settings and sidecar, with what the
/// Library shows about it and the sidecar itself (handed on to the render).
struct ThumbnailCacheEntry {
    metadata: Option<ImageMetadata>,
    rating: u8,
    edit: EditState,
    cache_path: PathBuf,
}

/// `None` when the source file cannot be read (no modification time for the key).
fn thumbnail_cache_entry(
    path_str: &str,
    thumb_cache_dir: &Path,
    settings: &AppSettings,
    app_handle: &AppHandle,
) -> Option<ThumbnailCacheEntry> {
    let metadata = read_thumbnail_metadata(path_str, app_handle);
    let (rating, edit, adjustments_bytes) = match &metadata {
        Some(meta) => {
            let is_raw = crate::formats::is_raw_file(path_str);
            let tm = crate::image_processing::resolve_tonemapper_override(settings, is_raw);
            (
                meta.rating,
                EditState::of(&meta.adjustments, is_raw, tm),
                serde_json::to_vec(&meta.adjustments).unwrap_or_default(),
            )
        }
        None => (0, EditState::default(), Vec::new()),
    };
    let cache_hash = compute_thumbnail_cache_hash(path_str, &adjustments_bytes, settings)?;
    Some(ThumbnailCacheEntry {
        metadata,
        rating,
        edit,
        cache_path: thumb_cache_dir.join(format!("{cache_hash}.jpg")),
    })
}

fn generate_single_thumbnail_and_cache(
    path_str: &str,
    thumb_cache_dir: &Path,
    gpu_context: Option<&GpuContext>,
    preloaded_image: Option<&DynamicImage>,
    force_regenerate: bool,
    app_handle: &AppHandle,
    settings: &AppSettings,
) -> Option<(String, u8, EditState)> {
    generate_single_thumbnail_and_cache_with(
        path_str,
        thumb_cache_dir,
        gpu_context,
        preloaded_image,
        force_regenerate,
        app_handle,
        settings,
        || {},
    )
}

/// As `generate_single_thumbnail_and_cache`, running `before_decode` only when the
/// thumbnail needs a full decode of the source (`generate_thumbnail_data_with`): not on a
/// cache hit, for a cloud placeholder or when the embedded RAW preview is used.
#[allow(clippy::too_many_arguments)]
fn generate_single_thumbnail_and_cache_with(
    path_str: &str,
    thumb_cache_dir: &Path,
    gpu_context: Option<&GpuContext>,
    preloaded_image: Option<&DynamicImage>,
    force_regenerate: bool,
    app_handle: &AppHandle,
    settings: &AppSettings,
    before_decode: impl FnOnce(),
) -> Option<(String, u8, EditState)> {
    let (source_path, _) = parse_virtual_path(path_str);

    let ThumbnailCacheEntry {
        metadata,
        rating,
        edit,
        cache_path,
    } = thumbnail_cache_entry(path_str, thumb_cache_dir, settings, app_handle)?;

    if !force_regenerate && cache_path.exists() {
        return Some((cache_path.to_string_lossy().into_owned(), rating, edit));
    }

    if is_cloud_placeholder(&source_path) {
        return None;
    }

    let target_width = settings.thumbnail_resolution();

    // Every adjusted thumbnail must use the same GPU adjustment pipeline as
    // Develop. Callers may pass a context to reuse it across a batch; otherwise
    // initialize the shared application context here so no regeneration path
    // can silently publish the old incomplete CPU fallback.
    let initialized_gpu_context = if gpu_context.is_none() {
        let state = app_handle.state::<AppState>();
        gpu_processing::get_or_init_gpu_context(&state, app_handle).ok()
    } else {
        None
    };
    let gpu_context = gpu_context.or(initialized_gpu_context.as_ref());

    match generate_thumbnail_data_with(
        path_str,
        gpu_context,
        preloaded_image,
        app_handle,
        settings,
        metadata,
        before_decode,
    ) {
        Ok(thumb_image) => match encode_thumbnail(&thumb_image, target_width) {
            Ok(thumb_data) => {
                if let Err(error) = fs::write(&cache_path, &thumb_data) {
                    log::warn!("Failed to write thumbnail cache for '{path_str}': {error}");
                    return None;
                }
                return Some((cache_path.to_string_lossy().into_owned(), rating, edit));
            }
            Err(error) => log::warn!("Failed to encode thumbnail for '{path_str}': {error}"),
        },
        Err(error) => log::warn!("Failed to render thumbnail for '{path_str}': {error}"),
    }
    None
}

fn prefetch_source_file(path_str: &str) {
    let (source_path, _) = parse_virtual_path(path_str);
    #[cfg(target_os = "linux")]
    if let Ok(file) = fs::File::open(&source_path) {
        use std::os::fd::AsRawFd;
        // Trigger OS readahead without allocating and copying an entire RAW
        // file into a temporary userspace buffer that is immediately dropped.
        unsafe {
            libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_WILLNEED);
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(file) = fs::File::open(&source_path) {
        use std::os::fd::AsRawFd;
        // F_RDAHEAD is the macOS equivalent: it enables kernel readahead
        // without copying the complete file into a discarded Vec.
        unsafe {
            libc::fcntl(file.as_raw_fd(), libc::F_RDAHEAD, 1);
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = source_path;
}

pub fn start_thumbnail_workers(app_handle: tauri::AppHandle) {
    let state = app_handle.state::<crate::AppState>();
    let manager = state.thumbnail_manager.clone();
    let settings = load_settings(app_handle.clone()).unwrap_or_default();
    let thread_count = settings.thumbnail_worker_threads.unwrap_or(4).clamp(1, 16) as usize;
    // One worker always stays free for on-screen requests (Plan item 159).
    let folder_cap = thread_count.saturating_sub(1).max(1);

    for worker_index in 0..thread_count {
        let app_clone = app_handle.clone();
        let manager_clone = manager.clone();

        std::thread::spawn(move || {
            let state = app_clone.state::<crate::AppState>();
            loop {
                let (path_to_process, job) = take_thumbnail_job(&state, worker_index, folder_cap);
                {
                    let mut processing = manager_clone.processing_now.lock().unwrap();
                    if processing.contains(&path_to_process) {
                        drop(processing);
                        finish_thumbnail_job(&state, &app_clone, &job);
                        continue;
                    }
                    processing.insert(path_to_process.clone());
                }

                let folder_job_left = matches!(
                    job,
                    ThumbnailJob::Folder { context_generation, .. }
                        if !manager_clone.is_current_foreground_generation(context_generation)
                );
                if !folder_job_left && let Ok(cache_dir) = get_thumb_cache_dir(&app_clone) {
                    let gpu_context =
                        crate::gpu_processing::get_or_init_gpu_context(&state, &app_clone).ok();
                    // Read per job, so a changed setting takes effect at once and the
                    // cache key and the render use the same settings.
                    let settings =
                        crate::app_settings::settings_snapshot(&app_clone).unwrap_or_default();
                    let shows_camera_preview =
                        matches!(job, ThumbnailJob::OnScreen(_)) && is_raw_file(&path_to_process);
                    // Prefetch only for a full decode: on Linux it reads the whole
                    // source, which neither a cached thumbnail nor the embedded RAW
                    // preview (a small part of the file) needs.
                    let prefetch_before_decode = || {
                        if shows_camera_preview {
                            emit_camera_preview(
                                &app_clone,
                                &path_to_process,
                                settings.thumbnail_resolution(),
                            );
                        }
                        if manager_clone.rotational_disk.load(Ordering::Relaxed) {
                            let _io_permit = manager_clone.io_gate.lock().unwrap();
                            prefetch_source_file(&path_to_process);
                        }
                    };
                    // Refresh thumbnails renders again even when the key still matches.
                    let rerender = matches!(job, ThumbnailJob::Refresh);
                    let is_background_job = !matches!(job, ThumbnailJob::OnScreen(_));
                    // Folder fills and refreshes yield the CPU to the app; on Linux the
                    // thread stays at the lower priority afterwards (`image_preload`).
                    if is_background_job {
                        crate::image_preload::set_current_thread_background(true);
                    }
                    let result = generate_single_thumbnail_and_cache_with(
                        &path_to_process,
                        &cache_dir,
                        gpu_context.as_ref(),
                        None,
                        rerender,
                        &app_clone,
                        &settings,
                        prefetch_before_decode,
                    );
                    if is_background_job {
                        crate::image_preload::set_current_thread_background(false);
                    }

                    let may_publish = match job {
                        ThumbnailJob::OnScreen(generation)
                        | ThumbnailJob::Folder {
                            context_generation: generation,
                            ..
                        } => manager_clone.is_current_foreground_generation(generation),
                        ThumbnailJob::Refresh => manager_clone.is_active_path(&path_to_process),
                    };
                    if may_publish && let Some((thumbnail_path, rating, edit)) = result {
                        emit_thumbnail_generated(
                            &app_clone,
                            &path_to_process,
                            &thumbnail_path,
                            rating,
                            &edit,
                            rerender,
                        );
                    } else if let Some((thumbnail_path, _, _)) = result
                        && let Err(error) = crate::library_catalog::record_thumbnail(
                            &app_clone,
                            &path_to_process,
                            &thumbnail_path,
                        )
                    {
                        log::warn!(
                            "Failed to catalog refreshed thumbnail for '{}': {}",
                            path_to_process,
                            error
                        );
                    }
                }
                finish_thumbnail_job(&state, &app_clone, &job);
                manager_clone
                    .processing_now
                    .lock()
                    .unwrap()
                    .remove(&path_to_process);
            }
        });
    }
}

/// Shows a RAW's embedded camera preview in its cell while the thumbnail is rendered from the
/// full decode (Plan item 159, phase 3). Sent as data, never cached or cataloged: the Library
/// shows it, marked, only in a cell that has no thumbnail yet.
fn emit_camera_preview(app_handle: &AppHandle, path_str: &str, target_res: u32) {
    let (source_path, _) = parse_virtual_path(path_str);
    let Some(preview) = try_load_embedded_raw_preview(&source_path, target_res) else {
        return;
    };
    let Ok(bytes) = encode_thumbnail(&preview, target_res) else {
        return;
    };
    let _ = app_handle.emit(
        "thumbnail-camera-preview",
        serde_json::json!({
            "path": path_str,
            "data": format!("data:image/jpeg;base64,{}", general_purpose::STANDARD.encode(bytes)),
        }),
    );
}

/// Where a worker's job came from, which decides whether it publishes, renders again and
/// which progress it counts toward.
enum ThumbnailJob {
    /// Requested on screen, with the context generation it was taken in.
    OnScreen(usize),
    /// The open folder's fill (`FolderJob`).
    Folder {
        context_generation: usize,
        scan_generation: usize,
    },
    /// Refresh thumbnails.
    Refresh,
}

/// Blocks until this worker has a job: on-screen requests first, then the folder fill (while
/// fewer than `folder_cap` workers render it), then, on worker 0 only, explicit refreshes. The
/// last two wait for their turn among the background tasks (`background_activity`) and for a
/// background turn (`InteractiveWork`).
fn take_thumbnail_job(
    state: &AppState,
    worker_index: usize,
    folder_cap: usize,
) -> (String, ThumbnailJob) {
    let manager = &state.thumbnail_manager;
    let mut queue = manager.queue.lock().unwrap();
    loop {
        if let Some(path) = queue.pop_back() {
            return (
                path,
                ThumbnailJob::OnScreen(manager.foreground_generation()),
            );
        }
        let mut fill = manager.folder_fill.lock().unwrap();
        let folder_waiting = !fill.queue.is_empty();
        if folder_waiting
            && fill.busy < folder_cap
            && state
                .background_activity
                .may_run(TaskKind::FolderThumbnails)
            && state.interactive_work.take_background_turn()
        {
            let job = fill
                .queue
                .pop_front()
                .expect("the folder queue was checked above");
            fill.busy += 1;
            return (
                job.path,
                ThumbnailJob::Folder {
                    context_generation: job.context_generation,
                    scan_generation: job.scan_generation,
                },
            );
        }
        drop(fill);
        // Only one worker services explicit refreshes, leaving the rest immediately
        // available to the active folder.
        let mut refreshes = manager.refresh_queue.lock().unwrap();
        let refresh_waiting = worker_index == 0 && !refreshes.waiting.is_empty();
        if refresh_waiting
            && state
                .background_activity
                .may_run(TaskKind::RefreshThumbnails)
            && state.interactive_work.take_background_turn()
            && let Some(path) = refreshes.waiting.pop_back()
        {
            return (path, ThumbnailJob::Refresh);
        }
        drop(refreshes);
        // Background work waits for its turn, or for the other workers already on it.
        queue = if folder_waiting || refresh_waiting {
            manager
                .cvar
                .wait_timeout(queue, crate::app_state::BACKGROUND_RECHECK)
                .unwrap()
                .0
        } else {
            manager.cvar.wait(queue).unwrap()
        };
    }
}

/// Counts a finished (or skipped) job toward its progress.
fn finish_thumbnail_job(state: &AppState, app_handle: &AppHandle, job: &ThumbnailJob) {
    match job {
        ThumbnailJob::OnScreen(_) => increment_thumbnail_progress(state, app_handle),
        ThumbnailJob::Refresh => {
            let refreshes = state.thumbnail_manager.refresh_queue.lock().unwrap();
            state.background_activity.update(app_handle, |tasks| {
                tasks.advance(TaskKind::RefreshThumbnails);
                // One worker renders the refreshes, so none is left once the queue is empty.
                if refreshes.waiting.is_empty() {
                    tasks.finish(TaskKind::RefreshThumbnails);
                }
            });
        }
        ThumbnailJob::Folder {
            scan_generation, ..
        } => {
            let mut fill = state.thumbnail_manager.folder_fill.lock().unwrap();
            fill.busy = fill.busy.saturating_sub(1);
            // A job of an earlier list or folder no longer counts.
            if fill.scan_generation == *scan_generation {
                fill.completed += 1;
                report_folder_fill(&mut fill, state, app_handle);
            }
        }
    }
}

/// Reports the folder fill's progress; once it is finished, resets it and ends the task.
fn report_folder_fill(fill: &mut FolderFill, state: &AppState, app_handle: &AppHandle) {
    if fill.is_finished() {
        fill.completed = 0;
        fill.total = 0;
        state
            .background_activity
            .update(app_handle, |tasks| tasks.finish(TaskKind::FolderThumbnails));
    } else {
        state.background_activity.update(app_handle, |tasks| {
            tasks.set_progress(TaskKind::FolderThumbnails, fill.completed, fill.total)
        });
    }
}

/// Makes `context_id` the view whose thumbnails are made; the previous one's fill ends, also a
/// cancelled one.
fn activate_thumbnail_context(state: &AppState, app_handle: &AppHandle, context_id: String) {
    if state.thumbnail_manager.activate_context(context_id) {
        state
            .background_activity
            .update(app_handle, |tasks| tasks.clear(TaskKind::FolderThumbnails));
    }
}

/// Queues the open folder's photos whose thumbnails are missing (or out of date) for the
/// workers, in the order given, so they are made in the background (Plan item 159). A later
/// call for the same folder replaces the list (and leaves a cancelled fill cancelled); an empty
/// list stops the fill. The first call for a folder also takes up its cancelled refreshes.
#[tauri::command]
pub fn prepare_folder_thumbnails(
    context_id: String,
    paths: Vec<String>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let state = app_handle.state::<AppState>();
    let manager = &state.thumbnail_manager;
    activate_thumbnail_context(&state, &app_handle, context_id);
    let context_generation = manager.foreground_generation();

    let mut paths = paths;
    if manager.rotational_disk.load(Ordering::Relaxed) {
        paths.sort();
    }
    let paths: Arc<[String]> = paths.into();
    let is_newly_opened = {
        let mut fill = manager.folder_fill.lock().unwrap();
        let is_newly_opened = fill.context_generation != context_generation;
        fill.context_generation = context_generation;
        fill.paths = Arc::clone(&paths);
        if paths.is_empty() {
            fill.reset();
            state
                .background_activity
                .update(&app_handle, |tasks| tasks.clear(TaskKind::FolderThumbnails));
        }
        is_newly_opened
    };
    if is_newly_opened {
        let opened: HashSet<&String> = paths.iter().collect();
        resume_refreshes(&state, &app_handle, |path| opened.contains(path));
    }
    start_folder_fill(&app_handle)
}

/// Looks for missing thumbnails among the open folder's photos and queues them, unless the fill
/// is cancelled.
fn start_folder_fill(app_handle: &AppHandle) -> Result<(), String> {
    let state = app_handle.state::<AppState>();
    let manager = &state.thumbnail_manager;
    let (paths, context_generation, scan_generation) = {
        let mut fill = manager.folder_fill.lock().unwrap();
        if fill.is_cancelled || fill.paths.is_empty() {
            return Ok(());
        }
        fill.stop();
        fill.scanning = true;
        report_folder_fill(&mut fill, &state, app_handle);
        (
            Arc::clone(&fill.paths),
            fill.context_generation,
            fill.scan_generation,
        )
    };

    let scan_handle = app_handle.clone();
    std::thread::Builder::new()
        .name("thumbnail-folder-scan".to_string())
        .spawn(move || {
            crate::image_preload::set_current_thread_background(true);
            scan_folder_thumbnails(&scan_handle, &paths, context_generation, scan_generation)
        })
        .map(|_| ())
        .map_err(|error| {
            finish_folder_scan(&state, app_handle, scan_generation);
            format!("Failed to start the folder thumbnail scan: {error}")
        })
}

/// Ends the miss scan `scan_generation`, unless another list or folder replaced it.
fn finish_folder_scan(state: &AppState, app_handle: &AppHandle, scan_generation: usize) {
    let mut fill = state.thumbnail_manager.folder_fill.lock().unwrap();
    if fill.scan_generation == scan_generation {
        fill.scanning = false;
        report_folder_fill(&mut fill, state, app_handle);
    }
}

/// Stops making the open folder's thumbnails after the ones being rendered.
pub fn cancel_folder_fill(app_handle: &AppHandle) {
    let state = app_handle.state::<AppState>();
    let mut fill = state.thumbnail_manager.folder_fill.lock().unwrap();
    if fill.queue.is_empty() && !fill.scanning {
        return;
    }
    fill.stop();
    fill.is_cancelled = true;
    state
        .background_activity
        .update(app_handle, |tasks| tasks.cancel(TaskKind::FolderThumbnails));
}

/// Makes the thumbnails that a cancelled fill left out.
pub fn restart_folder_fill(app_handle: &AppHandle) -> Result<(), String> {
    let state = app_handle.state::<AppState>();
    {
        let mut fill = state.thumbnail_manager.folder_fill.lock().unwrap();
        if !fill.is_cancelled {
            return Ok(());
        }
        fill.is_cancelled = false;
        state
            .background_activity
            .update(app_handle, |tasks| tasks.clear(TaskKind::FolderThumbnails));
    }
    start_folder_fill(app_handle)
}

/// Stops Refresh Folders after the thumbnail being rendered.
pub fn cancel_refreshes(app_handle: &AppHandle) {
    let state = app_handle.state::<AppState>();
    let mut refreshes = state.thumbnail_manager.refresh_queue.lock().unwrap();
    if refreshes.waiting.is_empty() {
        return;
    }
    let waiting = std::mem::take(&mut refreshes.waiting);
    refreshes.cancelled.extend(waiting);
    state.background_activity.update(app_handle, |tasks| {
        tasks.cancel(TaskKind::RefreshThumbnails)
    });
}

/// Renders the thumbnails that a cancelled Refresh Folders left out.
pub fn restart_refreshes(app_handle: &AppHandle) {
    resume_refreshes(&app_handle.state::<AppState>(), app_handle, |_| true);
}

/// Queues the cancelled refreshes that are wanted again.
fn resume_refreshes(state: &AppState, app_handle: &AppHandle, is_wanted: impl Fn(&String) -> bool) {
    let manager = &state.thumbnail_manager;
    // Queued under `queue`, so a worker checking for work cannot miss the notification.
    let _queue = manager.queue.lock().unwrap();
    let mut refreshes = manager.refresh_queue.lock().unwrap();
    let count = refreshes.resume(is_wanted);
    if count == 0 {
        return;
    }
    state.background_activity.update(app_handle, |tasks| {
        tasks.resume(TaskKind::RefreshThumbnails, count);
        if refreshes.cancelled.is_empty() {
            tasks.forget_cancelled(TaskKind::RefreshThumbnails);
        }
    });
    drop(refreshes);
    manager.cvar.notify_all();
}

/// Queues each photo whose thumbnail file is missing for the current settings and sidecar;
/// stops when another list or folder replaces it.
fn scan_folder_thumbnails(
    app_handle: &AppHandle,
    paths: &[String],
    context_generation: usize,
    scan_generation: usize,
) {
    let state = app_handle.state::<AppState>();
    let manager = &state.thumbnail_manager;
    let Ok(cache_dir) = resolve_thumbnail_cache_dir(app_handle) else {
        finish_folder_scan(&state, app_handle, scan_generation);
        return;
    };
    for path in paths {
        if manager.folder_fill.lock().unwrap().scan_generation != scan_generation {
            return;
        }
        let settings = crate::app_settings::settings_snapshot(app_handle).unwrap_or_default();
        // A cloud placeholder makes no thumbnail until it is downloaded.
        if is_cloud_placeholder(&parse_virtual_path(path).0) {
            continue;
        }
        let is_missing = thumbnail_cache_entry(path, &cache_dir, &settings, app_handle)
            .is_some_and(|entry| !entry.cache_path.exists());
        if !is_missing {
            continue;
        }
        // Pushed under `queue`, so a worker checking for work cannot miss the notification.
        let _queue = manager.queue.lock().unwrap();
        let mut fill = manager.folder_fill.lock().unwrap();
        if fill.scan_generation != scan_generation {
            return;
        }
        fill.queue.push_back(FolderJob {
            path: path.clone(),
            context_generation,
            scan_generation,
        });
        fill.total += 1;
        report_folder_fill(&mut fill, &state, app_handle);
        drop(fill);
        manager.cvar.notify_one();
    }

    finish_folder_scan(&state, app_handle, scan_generation);
}

#[tauri::command]
pub fn update_thumbnail_queue(
    paths: Vec<String>,
    context_id: String,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let state = app_handle.state::<crate::AppState>();

    activate_thumbnail_context(&state, &app_handle, context_id);

    let mut queue = state.thumbnail_manager.queue.lock().unwrap();

    if paths.is_empty() {
        state.thumbnail_manager.cvar.notify_all();
        return Ok(());
    }

    let mut unique_paths = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for path in paths {
        if seen.insert(path.clone()) {
            unique_paths.push(path);
        }
    }

    unique_paths.truncate(500);
    state
        .thumbnail_manager
        .register_active_paths(unique_paths.iter().cloned());

    queue.retain(|p| !seen.contains(p));
    // A path a worker is already rendering publishes when it finishes; queuing it
    // again would only be skipped and counted as extra progress.
    {
        let processing = state.thumbnail_manager.processing_now.lock().unwrap();
        unique_paths.retain(|path| !processing.contains(path));
    }

    while queue.len() + unique_paths.len() > 500 {
        queue.pop_front();
    }

    if state
        .thumbnail_manager
        .rotational_disk
        .load(Ordering::Relaxed)
    {
        unique_paths.sort();
        for path in unique_paths.into_iter().rev() {
            queue.push_back(path);
        }
    } else {
        // Workers pop from the back, so reverse insertion preserves the
        // frontend's visible-first request order.
        for path in unique_paths.into_iter().rev() {
            queue.push_back(path);
        }
    }

    let queue_len = queue.len();
    drop(queue);

    let mut tracker = state.thumbnail_progress.lock().unwrap();
    tracker.total = tracker.completed + queue_len;

    let current = tracker.completed;
    let total = tracker.total;
    drop(tracker);

    let _ = app_handle.emit(
        "thumbnail-progress",
        serde_json::json!({ "current": current, "total": total }),
    );

    state.thumbnail_manager.cvar.notify_all();
    Ok(())
}

#[tauri::command]
pub async fn refresh_folder_thumbnails(
    folder_paths: Vec<String>,
    include_subfolders: bool,
    app_handle: tauri::AppHandle,
) -> Result<usize, String> {
    let (paths, failures) = tauri::async_runtime::spawn_blocking(move || {
        let cancellation_token = AtomicBool::new(false);
        collect_preset_batch_folder_paths(&folder_paths, include_subfolders, &cancellation_token)
    })
    .await
    .map_err(|error| format!("Thumbnail refresh discovery failed: {error}"))?;

    if failures > 0 {
        log::warn!("Thumbnail refresh skipped {failures} inaccessible entries");
    }

    let state = app_handle.state::<crate::AppState>();
    let foreground = state.thumbnail_manager.queue.lock().unwrap();
    let processing = state.thumbnail_manager.processing_now.lock().unwrap();
    let mut refreshes = state.thumbnail_manager.refresh_queue.lock().unwrap();
    let already_queued: HashSet<String> = refreshes.waiting.iter().cloned().collect();
    let mut additions: Vec<String> = paths
        .into_iter()
        .filter(|path| {
            !foreground.contains(path)
                && !processing.contains(path)
                && !already_queued.contains(path)
        })
        .collect();
    additions.sort();
    let added = additions.len();
    if added > 0 {
        // Photos of an earlier, cancelled refresh are queued by this one.
        let requested: HashSet<&String> = additions.iter().collect();
        let cancelled_count = refreshes.cancelled.len();
        refreshes.cancelled.retain(|path| !requested.contains(path));
        let resumed = cancelled_count - refreshes.cancelled.len();
        refreshes.waiting.extend(additions.into_iter().rev());
        state.background_activity.update(&app_handle, |tasks| {
            tasks.resume(TaskKind::RefreshThumbnails, resumed);
            if refreshes.cancelled.is_empty() {
                tasks.forget_cancelled(TaskKind::RefreshThumbnails);
            }
            tasks.start(TaskKind::RefreshThumbnails, added - resumed);
        });
    }
    drop(refreshes);
    drop(processing);
    drop(foreground);

    state.thumbnail_manager.cvar.notify_all();
    Ok(added)
}

pub fn add_to_thumbnail_queue(state: &AppState, count: usize, app_handle: &AppHandle) {
    let mut tracker = state.thumbnail_progress.lock().unwrap();
    tracker.total += count;
    let current = tracker.completed;
    let total = tracker.total;
    drop(tracker);

    let _ = app_handle.emit(
        "thumbnail-progress",
        serde_json::json!({ "current": current, "total": total }),
    );
}

pub fn increment_thumbnail_progress(state: &AppState, app_handle: &AppHandle) {
    let mut tracker = state.thumbnail_progress.lock().unwrap();
    tracker.completed += 1;
    let current = tracker.completed;
    let total = tracker.total;

    if current >= total {
        tracker.total = 0;
        tracker.completed = 0;
        drop(tracker);

        let _ = app_handle.emit(
            "thumbnail-progress",
            serde_json::json!({ "current": 0, "total": 0 }),
        );
        let _ = app_handle.emit("thumbnail-generation-complete", true);
    } else {
        drop(tracker);
        let _ = app_handle.emit(
            "thumbnail-progress",
            serde_json::json!({ "current": current, "total": total }),
        );
    }
}

/// `rerendered`: the thumbnail was rendered on purpose, possibly over a cache file of the same
/// name. Its event then carries a new `version`, which the Library adds to the URL so the
/// webview does not show the old image it holds for that URL.
fn emit_thumbnail_generated(
    app_handle: &AppHandle,
    path: &str,
    thumbnail_path: &str,
    rating: u8,
    edit: &EditState,
    rerendered: bool,
) {
    static THUMBNAIL_VERSION: AtomicU64 = AtomicU64::new(0);
    if let Err(error) = crate::library_catalog::record_thumbnail(app_handle, path, thumbnail_path) {
        eprintln!("Failed to update thumbnail catalog for {path}: {error}");
    }
    let version = rerendered.then(|| THUMBNAIL_VERSION.fetch_add(1, Ordering::Relaxed) + 1);
    let _ = app_handle.emit(
        "thumbnail-generated",
        serde_json::json!({
            "path": path,
            "thumbnailPath": thumbnail_path,
            "version": version,
            "rating": rating,
            "is_edited": edit.is_edited,
            "is_upscaled": edit.is_upscaled,
            "lut": edit.lut,
        }),
    );
}

#[tauri::command]
pub async fn regenerate_thumbnails(
    paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = load_settings(app_handle.clone()).unwrap_or_default();
        let thumb_cache_dir = resolve_thumbnail_cache_dir(&app_handle)?;
        let mut generated = 0;
        let mut seen = HashSet::new();

        for path in paths {
            if !seen.insert(path.clone()) {
                continue;
            }
            if let Some((thumbnail_path, rating, edit)) = generate_single_thumbnail_and_cache(
                &path,
                &thumb_cache_dir,
                None,
                None,
                true,
                &app_handle,
                &settings,
            ) {
                emit_thumbnail_generated(&app_handle, &path, &thumbnail_path, rating, &edit, true);
                generated += 1;
            } else {
                log::warn!("Failed to regenerate thumbnail for '{path}'");
            }
            thread::yield_now();
        }

        Ok(generated)
    })
    .await
    .map_err(|error| format!("Thumbnail regeneration task failed: {error}"))?
}

/// Version 1 edits only: stores the detected lens (automatic mode) and its profile
/// (`lensDistortionParams`) in the edit. Version 2 edits look the profile up at each render
/// (`lens_correction::insert_lens_profile`) and are left as they are.
pub fn resolve_lens_params_in_adjustments(
    adjustments: &mut Value,
    exif_data: &Option<HashMap<String, String>>,
    lens_db: Option<&crate::lens_correction::LensDatabase>,
) {
    if LensCorrectionVersion::of(adjustments) == LensCorrectionVersion::V2 {
        return;
    }
    if let Some(map) = adjustments.as_object_mut() {
        let mode = map
            .get("lensCorrectionMode")
            .and_then(|v| v.as_str())
            .unwrap_or("manual");

        if mode == "auto" {
            if let Some(exif) = exif_data {
                let exif_maker = exif.get("Make").map(|s| s.as_str()).unwrap_or("");
                let exif_model = exif.get("LensModel").map(|s| s.as_str()).unwrap_or("");
                let exif_camera_model = exif.get("Model").map(|s| s.as_str()).unwrap_or("");
                if let Some(db) = lens_db {
                    if let Some((detected_maker, detected_model)) =
                        crate::lens_correction::find_best_lens_match(
                            db,
                            exif_maker,
                            exif_model,
                            exif_camera_model,
                        )
                    {
                        map.insert(
                            "lensMaker".to_string(),
                            serde_json::to_value(&detected_maker).unwrap(),
                        );
                        map.insert(
                            "lensModel".to_string(),
                            serde_json::to_value(&detected_model).unwrap(),
                        );
                    } else {
                        map.remove("lensMaker");
                        map.remove("lensModel");
                    }
                }
            } else {
                map.remove("lensMaker");
                map.remove("lensModel");
            }
        }

        if let Some(db) = lens_db {
            let has_valid_lens = match (
                map.get("lensMaker").and_then(|v| v.as_str()),
                map.get("lensModel").and_then(|v| v.as_str()),
            ) {
                (Some(maker), Some(model)) if !maker.is_empty() && !model.is_empty() => {
                    let mut focal_length = 50.0;
                    let mut aperture = None;
                    let mut distance = None;

                    if let Some(exif) = exif_data {
                        if let Some(fl_str) = exif
                            .get("FocalLength")
                            .or(exif.get("FocalLengthIn35mmFilm"))
                            && let Ok(fl) = fl_str.replace(" mm", "").trim().parse::<f32>()
                        {
                            focal_length = fl;
                        }
                        if let Some(ap_str) = exif.get("ApertureValue").or(exif.get("FNumber"))
                            && let Ok(ap) = ap_str.replace("f/", "").trim().parse::<f32>()
                        {
                            aperture = Some(ap);
                        }
                        if let Some(dist_str) = exif.get("SubjectDistance")
                            && let Ok(dist) = dist_str.replace(" m", "").trim().parse::<f32>()
                        {
                            distance = Some(dist);
                        }
                    }

                    if let Some(params) = crate::lens_correction::resolve_lens_params(
                        db,
                        maker,
                        model,
                        focal_length,
                        aperture,
                        distance,
                    ) {
                        map.insert(
                            "lensDistortionParams".to_string(),
                            serde_json::to_value(params).unwrap(),
                        );
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            };

            if !has_valid_lens {
                map.remove("lensDistortionParams");
            }
        }
    }
}

/// Starts an unedited RAW image in automatic lens correction when
/// `auto_apply_lens_profile` is on. Images that already store a lens-correction
/// choice or any edit are left unchanged, as are images without a matching
/// profile or DNG corrections of their own, which therefore stay in manual mode.
/// Deliberate fork deviation (upstream defaults to manual); see
/// `docs/UPSTREAM_FEATURE_GAP.md`.
pub fn apply_default_lens_profile(
    adjustments: &mut Value,
    sidecar_exif: &Option<HashMap<String, String>>,
    source_path: &Path,
    settings: &AppSettings,
) {
    let lens_db = crate::lens_correction::database();
    link_default_lens_profile(
        adjustments,
        is_raw_file(source_path),
        settings,
        lens_db,
        || exif_processing::exif_for_lens_lookup(sidecar_exif, source_path),
        || crate::lens_correction::corrects_with_embedded_lens(source_path),
    );
}

/// `load_exif` feeds the Lensfun lookup; `embedded` tells whether a photo Lensfun has no lens
/// for corrects through its DNG's own corrections (owner, 2026-12-28).
fn link_default_lens_profile(
    adjustments: &mut Value,
    is_raw: bool,
    settings: &AppSettings,
    lens_db: Option<&crate::lens_correction::LensDatabase>,
    load_exif: impl FnOnce() -> Option<HashMap<String, String>>,
    embedded: impl FnOnce() -> bool,
) {
    if !settings.auto_apply_lens_profile
        || !is_raw
        || adjustments.get("lensCorrectionMode").is_some()
        || crate::image_processing::is_image_edited(
            adjustments,
            is_raw,
            crate::image_processing::resolve_tonemapper_override(settings, is_raw),
        )
    {
        return;
    }

    let detected = lens_db
        .zip(load_exif())
        .is_some_and(|(db, exif)| crate::lens_correction::detects_lens(db, &exif));
    if !detected && !embedded() {
        return;
    }
    // A photo set up now is a new edit, so it takes version 2 (decision D1).
    if !adjustments.is_object() {
        *adjustments = serde_json::json!({});
    }
    adjustments["lensCorrectionMode"] = serde_json::json!("auto");
    LensCorrectionVersion::upgrade(adjustments);
}

#[tauri::command]
pub fn get_supported_file_types() -> Result<serde_json::Value, String> {
    let raw_extensions: Vec<&str> = crate::formats::RAW_EXTENSIONS
        .iter()
        .map(|(ext, _)| *ext)
        .collect();
    let non_raw_extensions: Vec<&str> = crate::formats::non_raw_extensions().collect();

    Ok(serde_json::json!({
        "raw": raw_extensions,
        "nonRaw": non_raw_extensions
    }))
}

#[tauri::command]
pub fn create_folder(path: String) -> Result<(), String> {
    let path_obj = Path::new(&path);
    if let (Some(parent), Some(new_folder_name_os)) = (path_obj.parent(), path_obj.file_name())
        && let Some(new_folder_name) = new_folder_name_os.to_str()
        && parent.exists()
    {
        for entry in fs::read_dir(parent).map_err(|e| e.to_string())? {
            if let Ok(entry) = entry
                && entry.file_name().to_string_lossy().to_lowercase()
                    == new_folder_name.to_lowercase()
            {
                return Err("A folder with that name already exists.".to_string());
            }
        }
    }
    fs::create_dir_all(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn rename_folder(
    path: String,
    new_name: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        rename_folder_blocking(path, new_name, app_handle)
    })
    .await
}

fn rename_folder_blocking(
    path: String,
    new_name: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let p = Path::new(&path);
    if !p.is_dir() {
        return Err("Path is not a directory.".to_string());
    }
    let renamed = p
        .parent()
        .map(|parent| parent.join(&new_name))
        .into_iter()
        .chain([p.to_path_buf()])
        .collect();
    let _recount = recount_folders_afterwards(&app_handle, renamed, true);
    if let Some(parent) = p.parent() {
        for entry in fs::read_dir(parent).map_err(|e| e.to_string())? {
            if let Ok(entry) = entry
                && entry.file_name().to_string_lossy().to_lowercase() == new_name.to_lowercase()
                && entry.path() != p
            {
                return Err("A folder with that name already exists.".to_string());
            }
        }
        let new_path = parent.join(&new_name);
        fs::rename(p, &new_path).map_err(|e| e.to_string())?;

        let new_folder_str = new_path.to_string_lossy().into_owned();
        sync_album_path_changes(&app_handle, None, None, Some((&path, &new_folder_str)));

        Ok(())
    } else {
        Err("Could not determine parent directory.".to_string())
    }
}

fn normalize_folder_sources(source_paths: Vec<String>) -> Result<Vec<PathBuf>, String> {
    let mut sources: Vec<PathBuf> = source_paths
        .into_iter()
        .map(|path| fs::canonicalize(path).map_err(|error| error.to_string()))
        .collect::<Result<_, _>>()?;
    sources.sort_by_key(|path| path.components().count());
    sources.dedup();

    if sources.iter().any(|path| !path.is_dir()) {
        return Err("A source folder no longer exists or is not a directory.".to_string());
    }

    let all_sources = sources.clone();
    Ok(sources
        .into_iter()
        .filter(|source| {
            !all_sources
                .iter()
                .any(|candidate| candidate != source && source.starts_with(candidate))
        })
        .collect())
}

fn validate_folder_destination(sources: &[PathBuf], destination: &Path) -> Result<(), String> {
    if !destination.is_dir() {
        return Err(format!(
            "Destination is not a folder: {}",
            destination.display()
        ));
    }

    for source in sources {
        if source.parent() == Some(destination) {
            return Err("Cannot transfer a folder into the parent it is already in.".to_string());
        }
        if destination.starts_with(source) {
            return Err(
                "Cannot transfer a folder into itself or one of its subfolders.".to_string(),
            );
        }
        let target = destination.join(
            source
                .file_name()
                .ok_or("Could not determine source folder name.")?,
        );
        if target.exists() {
            return Err(format!(
                "Folder already exists at destination: {}",
                target.display()
            ));
        }
    }
    Ok(())
}

pub(crate) fn copy_folder_tree(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir(destination).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let source_path = entry.path();
        let target_path = destination.join(entry.file_name());
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if file_type.is_dir() {
            copy_folder_tree(&source_path, &target_path)?;
        } else if file_type.is_file() {
            fs::copy(&source_path, &target_path).map_err(|error| error.to_string())?;
        } else {
            return Err(format!(
                "Unsupported filesystem entry: {}",
                source_path.display()
            ));
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn copy_folders(
    source_paths: Vec<String>,
    destination_folder: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let sources: Vec<PathBuf> = source_paths.iter().map(PathBuf::from).collect();
    let _recount = recount_folders_afterwards(
        &app_handle,
        landed_folders(&sources, Path::new(&destination_folder)),
        true,
    );
    crate::blocking_command::run_in_file_order(&app_handle, move || {
        copy_folders_blocking(source_paths, destination_folder)
    })
    .await
}

fn copy_folders_blocking(
    source_paths: Vec<String>,
    destination_folder: String,
) -> Result<(), String> {
    let sources = normalize_folder_sources(source_paths)?;
    let destination = fs::canonicalize(destination_folder).map_err(|error| error.to_string())?;
    validate_folder_destination(&sources, &destination)?;
    for source in sources {
        let target = destination.join(
            source
                .file_name()
                .ok_or("Could not determine source folder name.")?,
        );
        copy_folder_tree(&source, &target)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn move_folders(
    source_paths: Vec<String>,
    destination_folder: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let moved: Vec<PathBuf> = source_paths.iter().map(PathBuf::from).collect();
    let landed = landed_folders(&moved, Path::new(&destination_folder));
    let _recount = recount_folders_afterwards(&app_handle, [moved, landed].concat(), true);
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        move_folders_blocking(source_paths, destination_folder, &app_handle)
    })
    .await
}

fn move_folders_blocking(
    source_paths: Vec<String>,
    destination_folder: String,
    app_handle: &AppHandle,
) -> Result<(), String> {
    let sources = normalize_folder_sources(source_paths)?;
    let destination = fs::canonicalize(destination_folder).map_err(|error| error.to_string())?;
    validate_folder_destination(&sources, &destination)?;
    for source in sources {
        let target = destination.join(
            source
                .file_name()
                .ok_or("Could not determine source folder name.")?,
        );
        copy_folder_tree(&source, &target)?;
        fs::remove_dir_all(&source).map_err(|error| error.to_string())?;
        sync_album_path_changes(
            app_handle,
            None,
            None,
            Some((&source.to_string_lossy(), &target.to_string_lossy())),
        );
    }
    Ok(())
}

/// Moves the folder to the Trash, or deletes it for good when `permanently`; false when the
/// Trash did not take it, for the user to decide.
#[tauri::command]
pub async fn delete_folder(
    path: String,
    permanently: bool,
    app_handle: AppHandle,
) -> Result<bool, String> {
    let _recount = recount_folders_afterwards(&app_handle, vec![PathBuf::from(&path)], true);
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        remove_files(&[PathBuf::from(&path)], permanently);
        let kept = sort_out_deletions(
            &app_handle,
            vec![path],
            |path| Path::new(path).exists(),
            permanently,
        )?;
        Ok(kept.is_empty())
    })
    .await
}

/// Copies the photo file with its edit and none of its history (owner 2026-12-12); the copy's
/// history starts with `history_label` ("Created from …").
#[tauri::command]
pub async fn duplicate_file(
    path: String,
    target_album_id: Option<String>,
    copy_name_suffix: Option<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<String, String> {
    let order_handle = app_handle.clone();
    let _recount = recount_folders_afterwards(
        &app_handle,
        parent_folders(std::slice::from_ref(&path)),
        false,
    );
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        duplicate_file_blocking(
            path,
            target_album_id,
            copy_name_suffix,
            history_label,
            app_handle,
        )
    })
    .await
}

fn duplicate_file_blocking(
    path: String,
    target_album_id: Option<String>,
    copy_name_suffix: Option<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<String, String> {
    let (source_path, source_sidecar_path) = parse_virtual_path(&path);
    if !source_path.is_file() {
        return Err("Source path is not a file.".to_string());
    }

    let parent = source_path
        .parent()
        .ok_or("Could not get parent directory")?;
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Could not get file stem")?;
    let extension = source_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let mut counter = 1;
    let mut dest_path;
    let configured_suffix = copy_name_suffix
        .as_deref()
        .map(sanitize_filename_suffix)
        .filter(|suffix| !suffix.is_empty());
    loop {
        let base_stem = if let Some(suffix) = &configured_suffix {
            format!("{}{}", stem, suffix)
        } else {
            format!("{}_copy", stem)
        };
        let new_stem = if counter == 1 {
            base_stem
        } else {
            format!("{}_{}", base_stem, counter - 1)
        };
        dest_path = parent.join(format!("{}.{}", new_stem, extension));
        if !dest_path.exists() {
            break;
        }
        counter += 1;
    }

    fs::copy(&source_path, &dest_path).map_err(|e| e.to_string())?;

    if source_sidecar_path.exists()
        && let Some(dest_str) = dest_path.to_str()
    {
        let mut source = crate::exif_processing::load_sidecar(&source_sidecar_path);
        crate::edit_history::start_fresh(&mut source, history_label);
        crate::sidecar_store::update(dest_str, None, |metadata| {
            *metadata = source;
            Ok(true)
        })?;
    }

    let dest_path_str = dest_path.to_string_lossy().into_owned();

    if let Some(album_id) = target_album_id {
        let _ = add_to_album(album_id, vec![dest_path_str.clone()], app_handle);
    }

    Ok(dest_path_str)
}

fn find_all_associated_files(source_image_path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut associated_files = vec![source_image_path.to_path_buf()];

    let parent_dir = source_image_path
        .parent()
        .ok_or("Could not determine parent directory")?;
    let source_filename = source_image_path
        .file_name()
        .ok_or("Could not get source filename")?
        .to_string_lossy();

    if let Ok(entries) = fs::read_dir(parent_dir) {
        for entry in entries.filter_map(Result::ok) {
            let entry_path = entry.path();
            if !entry_path.is_file() {
                continue;
            }

            let entry_os_filename = entry.file_name();
            let entry_filename = entry_os_filename.to_string_lossy();

            if is_sidecar_of(&entry_filename, &source_filename) {
                associated_files.push(entry_path);
            }
        }
    }

    Ok(associated_files)
}

#[tauri::command]
pub async fn copy_files(
    source_paths: Vec<String>,
    destination_folder: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let _recount =
        recount_folders_afterwards(&app_handle, vec![PathBuf::from(&destination_folder)], false);
    crate::blocking_command::run_in_file_order(&app_handle, move || {
        copy_files_blocking(source_paths, destination_folder)
    })
    .await
}

fn copy_files_blocking(
    source_paths: Vec<String>,
    destination_folder: String,
) -> Result<(), String> {
    let dest_path = Path::new(&destination_folder);
    if !dest_path.is_dir() {
        return Err(format!(
            "Destination is not a folder: {}",
            destination_folder
        ));
    }

    let unique_source_images: HashSet<PathBuf> = source_paths
        .iter()
        .map(|p| parse_virtual_path(p).0)
        .collect();

    let mut operations_to_perform: Vec<(PathBuf, PathBuf)> = Vec::new();

    for source_image_path in unique_source_images {
        let all_files_to_copy = find_all_associated_files(&source_image_path)?;

        let source_parent = source_image_path
            .parent()
            .ok_or("Could not get parent directory")?;
        if source_parent == dest_path {
            let stem = source_image_path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("Could not get file stem")?;
            let extension = source_image_path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("");

            let mut counter = 1;
            let new_base_path = loop {
                let new_stem = format!("{}_copy_{}", stem, counter);
                let temp_path = source_parent.join(format!("{}.{}", new_stem, extension));
                if !temp_path.exists() {
                    break temp_path;
                }
                counter += 1;
            };
            let new_filename = new_base_path.file_name().unwrap().to_string_lossy();

            for original_file in all_files_to_copy {
                let original_full_filename = original_file.file_name().unwrap().to_string_lossy();
                let source_base_filename = source_image_path.file_name().unwrap().to_string_lossy();
                let new_dest_filename =
                    original_full_filename.replacen(&*source_base_filename, &new_filename, 1);
                let final_dest_path = dest_path.join(new_dest_filename);
                operations_to_perform.push((original_file, final_dest_path));
            }
        } else {
            for file_to_copy in all_files_to_copy {
                if let Some(file_name) = file_to_copy.file_name() {
                    let dest_file_path = dest_path.join(file_name);
                    ensure_transfer_destination_free(&dest_file_path, &operations_to_perform)?;
                    operations_to_perform.push((file_to_copy, dest_file_path));
                }
            }
        }
    }

    for (source, dest) in operations_to_perform {
        fs::copy(&source, &dest)
            .map_err(|e| format!("Copy failed for {}: {}", source.display(), e))?;
    }
    Ok(())
}

/// Rejects a destination that exists on disk or that an earlier planned transfer already targets,
/// so same-named files from different folders cannot overwrite each other. Names that differ only
/// in case count as the same: they are one file on case-insensitive volumes (APFS and NTFS by
/// default, exFAT), and the transfer is stopped before any file is touched.
fn ensure_transfer_destination_free(
    dest_file_path: &Path,
    planned: &[(PathBuf, PathBuf)],
) -> Result<(), String> {
    let folded = |path: &Path| path.to_string_lossy().to_lowercase();
    let dest_key = folded(dest_file_path);
    let clash = planned
        .iter()
        .map(|(_, dest)| dest)
        .find(|dest| folded(dest) == dest_key);
    if dest_file_path.exists() || clash.is_some() {
        let case_note = match clash {
            Some(dest) if dest != dest_file_path => format!(
                " (same name as {} apart from upper and lower case)",
                dest.file_name().unwrap_or_default().to_string_lossy()
            ),
            _ => String::new(),
        };
        return Err(format!(
            "File already exists at destination: {}{}",
            dest_file_path.display(),
            case_note
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn move_files(
    source_paths: Vec<String>,
    destination_folder: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let mut touched = parent_folders(&source_paths);
    touched.push(PathBuf::from(&destination_folder));
    let _recount = recount_folders_afterwards(&app_handle, touched, false);
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        move_files_blocking(&source_paths, &destination_folder, &app_handle)
    })
    .await
}

fn move_files_blocking(
    source_paths: &[String],
    destination_folder: &str,
    app_handle: &AppHandle,
) -> Result<(), String> {
    let dest_path = Path::new(destination_folder);
    if !dest_path.is_dir() {
        return Err(format!(
            "Destination is not a folder: {}",
            destination_folder
        ));
    }

    let unique_source_images: HashSet<PathBuf> = source_paths
        .iter()
        .map(|p| parse_virtual_path(p).0)
        .collect();

    // No sidecar of the moved names is written while they move.
    let destinations: Vec<PathBuf> = unique_source_images
        .iter()
        .filter_map(|image| Some(dest_path.join(image.file_name()?)))
        .collect();
    let names: Vec<&Path> = unique_source_images
        .iter()
        .chain(&destinations)
        .map(PathBuf::as_path)
        .collect();
    let renames = crate::sidecar_store::with_stem_locks(&names, || {
        move_images_with_sidecars(&unique_source_images, dest_path)
    })?;
    sync_album_path_changes(app_handle, Some(&renames), None, None);
    Ok(())
}

/// Moves each image and every file that belongs to it into `dest_path`; returns each image's
/// old and new path.
fn move_images_with_sidecars(
    unique_source_images: &HashSet<PathBuf>,
    dest_path: &Path,
) -> Result<HashMap<String, String>, String> {
    let mut operations_to_perform: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut renames = HashMap::new();

    for source_image_path in unique_source_images {
        let source_parent = source_image_path
            .parent()
            .ok_or("Could not get parent directory")?;
        if source_parent == dest_path {
            return Err("Cannot move files into the same folder they are already in.".to_string());
        }

        for file_to_move in find_all_associated_files(source_image_path)? {
            if let Some(file_name) = file_to_move.file_name() {
                let dest_file_path = dest_path.join(file_name);
                ensure_transfer_destination_free(&dest_file_path, &operations_to_perform)?;
                operations_to_perform.push((file_to_move, dest_file_path));
            }
        }

        let dest_image_path = dest_path.join(source_image_path.file_name().unwrap());
        renames.insert(
            source_image_path.to_string_lossy().into_owned(),
            dest_image_path.to_string_lossy().into_owned(),
        );
    }

    for (source, dest) in &operations_to_perform {
        fs::copy(source, dest)
            .map_err(|e| format!("Move failed for {}: {}", source.display(), e))?;
    }

    let all_files_to_trash: Vec<PathBuf> = operations_to_perform
        .into_iter()
        .map(|(source, _)| source)
        .collect();

    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    if !all_files_to_trash.is_empty()
        && let Err(trash_error) = trash::delete_all(&all_files_to_trash)
    {
        log::warn!(
            "Failed to move source files to trash: {}. Falling back to permanent delete.",
            trash_error
        );
        for path in all_files_to_trash {
            if path.is_file() {
                fs::remove_file(&path).map_err(|e| {
                    format!("Failed to delete source file {}: {}", path.display(), e)
                })?;
            }
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    for path in all_files_to_trash {
        if path.is_file() {
            fs::remove_file(&path)
                .map_err(|e| format!("Failed to delete source file {}: {}", path.display(), e))?;
        }
    }

    Ok(renames)
}

/// Saves the editor's adjustments for `path` and records them as the history step
/// `history_step` names (`edit_history::record_editor_save`).
#[tauri::command]
pub async fn save_metadata_and_update_thumbnail(
    path: String,
    adjustments: Value,
    history_step: Option<crate::edit_history::HistoryStepRef>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        let state_handle = app_handle.clone();
        save_metadata_and_update_thumbnail_blocking(
            path,
            adjustments,
            history_step.unwrap_or_default(),
            app_handle,
            state_handle.state(),
        )
    })
    .await
}

fn save_metadata_and_update_thumbnail_blocking(
    path: String,
    adjustments: Value,
    history_step: crate::edit_history::HistoryStepRef,
    app_handle: AppHandle,
    state: tauri::State<AppState>,
) -> Result<(), String> {
    let (source_path, _) = parse_virtual_path(&path);
    let xmp = load_settings(app_handle.clone())
        .ok()
        .and_then(|settings| xmp_sync_for_path(&settings, &path));
    crate::sidecar_store::update(&path, xmp, |metadata| {
        let mut final_adjustments = adjustments;
        resolve_lens_params_in_adjustments(
            &mut final_adjustments,
            &exif_processing::exif_for_lens_lookup(&metadata.exif, &source_path),
            crate::lens_correction::database(),
        );
        crate::edit_history::record_editor_save(metadata, final_adjustments, &history_step);
        Ok(true)
    })?;

    let loaded_image_lock = state.original_image.lock().unwrap();
    let preloaded_image_option = if let Some(loaded_image) = loaded_image_lock.as_ref() {
        if loaded_image.path == path {
            Some(loaded_image.image.clone())
        } else {
            None
        }
    } else {
        None
    };
    drop(loaded_image_lock);

    let gpu_context = gpu_processing::get_or_init_gpu_context(&state, &app_handle).ok();
    let app_handle_clone = app_handle.clone();
    let path_clone = path.clone();
    let live_update_generation = state.thumbnail_manager.begin_live_update(&path);

    add_to_thumbnail_queue(&state, 1, &app_handle);

    thread::spawn(move || {
        let state = app_handle_clone.state::<AppState>();

        // Slider changes can autosave faster than a thumbnail can be rendered.
        // Briefly coalesce them and let only the newest update for this image
        // consume rendering resources or publish a grid thumbnail.
        thread::sleep(std::time::Duration::from_millis(250));
        if !state
            .thumbnail_manager
            .is_latest_live_update(&path_clone, live_update_generation)
        {
            increment_thumbnail_progress(&state, &app_handle_clone);
            return;
        }

        let settings = load_settings(app_handle_clone.clone()).unwrap_or_default();

        let thumb_cache_dir = match resolve_thumbnail_cache_dir(&app_handle_clone) {
            Ok(dir) => dir,
            Err(e) => {
                log::warn!(
                    "Unable to initialize thumbnail cache directory for '{}': {}",
                    path_clone,
                    e
                );
                emit_thumbnail_cache_setup_error(&app_handle_clone, &path_clone, &e);
                state
                    .thumbnail_manager
                    .finish_live_update(&path_clone, live_update_generation);
                increment_thumbnail_progress(&state, &app_handle_clone);
                return;
            }
        };

        let result = generate_single_thumbnail_and_cache(
            &path_clone,
            &thumb_cache_dir,
            gpu_context.as_ref(),
            preloaded_image_option.as_deref(),
            true,
            &app_handle_clone,
            &settings,
        );

        if state
            .thumbnail_manager
            .is_latest_live_update(&path_clone, live_update_generation)
            && let Some((thumbnail_path, rating, edit)) = result
        {
            emit_thumbnail_generated(
                &app_handle_clone,
                &path_clone,
                &thumbnail_path,
                rating,
                &edit,
                true,
            );
        }

        state
            .thumbnail_manager
            .finish_live_update(&path_clone, live_update_generation);

        increment_thumbnail_progress(&state, &app_handle_clone);
    });

    Ok(())
}

/// Sections whose every missing value reads as 0, and which edits from before
/// them lack: B&W Mix (Plan item 164). Syncing one of their values onto such an
/// edit must not bring the source's other values along.
const ZERO_DEFAULT_SECTIONS: &[&str] = &[MONOCHROME_MIX_KEY];

/// Writes the values of `complete` that `changes` selects into `target`.
/// `changes` is a subset of `complete`: where it and both other values are
/// objects, only its keys are visited, so changing one nested control (one
/// HSL channel, one color-grading wheel) keeps the target's other values.
/// Everywhere else the complete value is written, so a section the target
/// lacks or holds as `null` never receives a partial object; only a section in
/// `ZERO_DEFAULT_SECTIONS`, which older edits lack, takes just the changes.
fn merge_adjustment_changes(target: &mut Value, changes: &Value, complete: &Value) {
    match (target, changes, complete) {
        (Value::Object(target_map), Value::Object(changes_map), Value::Object(complete_map)) => {
            for (key, change) in changes_map {
                let complete_value = complete_map.get(key).unwrap_or(change);
                match target_map.get_mut(key) {
                    Some(existing) => merge_adjustment_changes(existing, change, complete_value),
                    None if ZERO_DEFAULT_SECTIONS.contains(&key.as_str()) => {
                        let mut section = Value::Object(serde_json::Map::new());
                        merge_adjustment_changes(&mut section, change, complete_value);
                        target_map.insert(key.clone(), section);
                    }
                    None => {
                        target_map.insert(key.clone(), complete_value.clone());
                    }
                }
            }
        }
        (target, _, complete) => *target = complete.clone(),
    }
}

/// Writes `adjustments` into each image's sidecar and resolves its lens
/// profile. Paste passes complete sections, which replace the target's.
/// Develop Auto Sync also passes `changes`, the controls that changed, which
/// are merged individually (see `merge_adjustment_changes`). Masks are
/// prepared for each photo (`prepare_masks_for_photo`; Auto Sync makes AI
/// parts only) except `editor_path`, the photo open in Develop, whose editor
/// prepares them. Each photo records the change as the history step
/// `history_label`, except `editor_path`, whose editor records it with its
/// next save. Resolves once every sidecar is
/// written; thumbnails regenerate afterwards, skipping images that a newer
/// update superseded. Photos whose AI Denoise or Super Resolution this turned
/// on make their results in the background when the setting asks for it
/// (`ai_background`), together with `sync_source`, the open photo Auto Sync
/// syncs from.
#[tauri::command]
pub async fn apply_adjustments_to_paths(
    paths: Vec<String>,
    adjustments: Value,
    changes: Option<Value>,
    editor_path: Option<String>,
    sync_source: Option<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let write_settings = load_settings(app_handle.clone()).unwrap_or_default();
    let write_paths = paths.clone();
    let task_app_handle = app_handle.clone();
    // Pasted or synced AI masks carry no bitmaps; they are made for each photo (Plan item 90).
    // Pasted shapes are fitted to each photo's size (item 91); Auto Sync (`changes`) keeps the
    // pixels of its matched set, as it keeps painted parts, so a slider move decodes no photo.
    let fits_shapes = changes.is_none();
    let prepares_masks = crate::ai_commands::masks_need_preparing(&adjustments, fits_shapes);

    let (ai_result_paths, sync_source) = tauri::async_runtime::spawn_blocking(move || {
        let lens_db = crate::lens_correction::database();
        let ai_models = crate::ai_commands::blocking_ai_models(&task_app_handle);

        // Outside the photo's lock: fitting the white balance may decode it, and masks run AI.
        let prepare = |path: &String, existing_metadata: &ImageMetadata| {
            let (source_path, _) = parse_virtual_path(path);
            let is_raw = is_raw_file(&source_path);
            let mut new_adjustments = existing_metadata.adjustments.clone();
            // Persist the tone mapper and automatic lens profile an unedited
            // RAW shows in Develop before this change marks the image as edited.
            crate::tone_mapping::apply_default_tone_mapper(&mut new_adjustments, is_raw);
            if !new_adjustments.is_object() {
                new_adjustments = serde_json::json!({});
            }
            link_default_lens_profile(
                &mut new_adjustments,
                is_raw,
                &write_settings,
                lens_db,
                || exif_processing::exif_for_lens_lookup(&existing_metadata.exif, &source_path),
                || crate::lens_correction::corrects_with_embedded_lens(&source_path),
            );
            DehazeVersion::start_unless_used(&mut new_adjustments);
            let previous = (prepares_masks && editor_path.as_ref() != Some(path))
                .then(|| new_adjustments.clone());
            // The editor fitted the white balance to its photo itself (`fit_white_balance`).
            let (complete, changes) = if editor_path.as_ref() == Some(path) {
                (
                    Cow::Borrowed(&adjustments),
                    changes.as_ref().map(Cow::Borrowed),
                )
            } else {
                crate::white_balance::fit_change_to_path(
                    &adjustments,
                    changes.as_ref(),
                    path,
                    &new_adjustments,
                    &write_settings,
                )
            };
            let changes = changes.as_deref().unwrap_or(&complete);
            merge_adjustment_changes(&mut new_adjustments, changes, &complete);
            DehazeVersion::follow_change(&mut new_adjustments, changes, &complete);
            resolve_lens_params_in_adjustments(
                &mut new_adjustments,
                &exif_processing::exif_for_lens_lookup(&existing_metadata.exif, &source_path),
                lens_db,
            );
            if let Some(previous) = &previous {
                crate::ai_commands::prepare_masks_for_photo(
                    &source_path.to_string_lossy(),
                    &mut new_adjustments,
                    previous,
                    fits_shapes,
                    &write_settings,
                    &ai_models,
                );
            }
            new_adjustments
        };
        // Whether the write turned on an AI result the photo then makes (Plan item 142).
        let write = |path: &String| -> bool {
            let turns_on_ai_result = AtomicBool::new(false);
            let _ = crate::sidecar_store::update_prepared(
                path,
                xmp_sync_for_path(&write_settings, path),
                |existing| Ok(Some(prepare(path, existing))),
                |metadata, new_adjustments| {
                    turns_on_ai_result.store(
                        crate::ai_background::turns_on_ai_result(
                            &metadata.adjustments,
                            &new_adjustments,
                        ),
                        Ordering::Relaxed,
                    );
                    crate::edit_history::start_change(metadata);
                    metadata.adjustments = new_adjustments;
                    if editor_path.as_ref() == Some(path) {
                        // The editor records this paste as its own step with its next save.
                        crate::edit_history::adopt_editor_write(metadata);
                    } else {
                        crate::edit_history::record_change(metadata, &history_label);
                    }
                    Ok(true)
                },
            );
            turns_on_ai_result.into_inner()
        };
        // One photo at a time while masks are prepared: each decodes a full-size photo, and the
        // AI models run one at a time anyway.
        let ai_result_paths: Vec<String> = if prepares_masks {
            write_paths
                .iter()
                .filter(|path| write(path))
                .cloned()
                .collect()
        } else {
            write_paths
                .par_iter()
                .filter(|path| write(path))
                .cloned()
                .collect()
        };
        // The change came from the sync source, so it makes the same results. Its editor saves
        // the change a moment later: its edit is the stored one with the change.
        let sync_source = sync_source
            .filter(|_| !ai_result_paths.is_empty())
            .map(|path| {
                let mut edit = crate::sidecar_store::read(&path).adjustments;
                merge_adjustment_changes(
                    &mut edit,
                    changes.as_ref().unwrap_or(&adjustments),
                    &adjustments,
                );
                (path, edit)
            });
        (ai_result_paths, sync_source)
    })
    .await
    .map_err(|e| e.to_string())?;

    refresh_edited_thumbnails(&app_handle, paths);
    crate::ai_background::queue(&app_handle, sync_source, ai_result_paths);
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyPresetBatchRequest {
    paths: Vec<String>,
    folders: Vec<String>,
    include_subfolders: bool,
    adjustments: Value,
    /// The history step each photo records, e.g. "Preset: Warm".
    history_label: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PresetBatchProgress {
    job_id: String,
    stage: &'static str,
    current: usize,
    total: usize,
    failed: usize,
    cancelled: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetBatchResult {
    job_id: String,
    applied: usize,
    failed: usize,
    total: usize,
    cancelled: bool,
}

fn emit_preset_batch_progress(app_handle: &AppHandle, progress: PresetBatchProgress) {
    let _ = app_handle.emit("preset-batch-progress", progress);
}

fn collect_preset_batch_folder_paths(
    folders: &[String],
    include_subfolders: bool,
    cancellation_token: &AtomicBool,
) -> (HashSet<String>, usize) {
    let mut physical_images = HashSet::new();
    let mut sidecars_by_path: HashMap<PathBuf, Vec<Option<String>>> = HashMap::new();
    let mut failed = 0;

    for folder in folders {
        if cancellation_token.load(Ordering::Relaxed) {
            break;
        }
        let folder_path = Path::new(folder);
        if !folder_path.is_dir() {
            failed += 1;
            continue;
        }

        let max_depth = if include_subfolders { usize::MAX } else { 1 };
        for entry in WalkDir::new(folder_path)
            .min_depth(1)
            .max_depth(max_depth)
            .follow_links(false)
        {
            if cancellation_token.load(Ordering::Relaxed) {
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    failed += 1;
                    continue;
                }
            };
            if !entry.file_type().is_file() {
                continue;
            }

            let entry_path = entry.path();
            let file_name = entry.file_name().to_string_lossy();
            if let Some((source_filename, copy_id)) = parse_sidecar_filename(&file_name) {
                if let Some(parent) = entry_path.parent() {
                    sidecars_by_path
                        .entry(parent.join(source_filename))
                        .or_default()
                        .push(copy_id);
                }
            } else if is_supported_image_file(entry_path.to_string_lossy().as_ref()) {
                physical_images.insert(entry_path.to_path_buf());
            }
        }
    }

    let mut paths = HashSet::new();
    for image_path in physical_images {
        let image_path_string = image_path.to_string_lossy().into_owned();
        paths.insert(image_path_string.clone());
        if let Some(sidecars) = sidecars_by_path.remove(&image_path) {
            for copy_id in sidecars.into_iter().flatten() {
                paths.insert(format!("{image_path_string}?vc={copy_id}"));
            }
        }
    }

    (paths, failed)
}

/// Applies a preset to one photo. Returns whether it turned on an AI result
/// (`ai_background::turns_on_ai_result`).
fn apply_preset_adjustments_to_path(
    path: &str,
    adjustments: &Value,
    history_label: &str,
    settings: &AppSettings,
    lens_db: Option<&crate::lens_correction::LensDatabase>,
    ai_models: &crate::ai_commands::AiModelLoader,
) -> Result<bool, String> {
    let (source_path, sidecar_path) = parse_virtual_path(path);
    if !source_path.is_file() || !is_supported_image_file(source_path.to_string_lossy().as_ref()) {
        return Err(format!(
            "Image is unavailable or unsupported: {}",
            source_path.display()
        ));
    }
    // Outside the photo's lock: fitting the white balance may decode it, and masks run AI.
    let prepare = |existing: &ImageMetadata| -> Result<Option<Value>, String> {
        let mut new_adjustments = existing.adjustments.clone();
        // A preset without a tone mapper keeps the one an unedited photo shows.
        crate::tone_mapping::apply_default_tone_mapper(
            &mut new_adjustments,
            is_raw_file(&source_path),
        );
        if new_adjustments.is_null() {
            new_adjustments = serde_json::json!({});
        }
        let (adjustments, _) = crate::white_balance::fit_change_to_path(
            adjustments,
            None,
            path,
            &new_adjustments,
            settings,
        );

        DehazeVersion::start_unless_used(&mut new_adjustments);
        let existing_map = new_adjustments
            .as_object_mut()
            .ok_or_else(|| format!("Invalid adjustments in {}", sidecar_path.display()))?;
        let preset_map = adjustments
            .as_object()
            .ok_or_else(|| "Preset adjustments must be an object".to_string())?;
        for (key, value) in preset_map {
            existing_map.insert(key.clone(), value.clone());
        }

        resolve_lens_params_in_adjustments(
            &mut new_adjustments,
            &exif_processing::exif_for_lens_lookup(&existing.exif, &source_path),
            lens_db,
        );
        // The preset's masks are fitted to this photo and their AI parts made before its edit
        // is written (Plan items 90 and 91).
        if preset_map.contains_key("masks") {
            crate::ai_commands::prepare_masks_for_photo(
                &source_path.to_string_lossy(),
                &mut new_adjustments,
                &Value::Null,
                true,
                settings,
                ai_models,
            );
        }
        Ok(Some(new_adjustments))
    };
    let turns_on_ai_result = AtomicBool::new(false);
    crate::sidecar_store::update_prepared(
        path,
        xmp_sync_for_path(settings, path),
        prepare,
        |metadata, new_adjustments| {
            turns_on_ai_result.store(
                crate::ai_background::turns_on_ai_result(&metadata.adjustments, &new_adjustments),
                Ordering::Relaxed,
            );
            crate::edit_history::start_change(metadata);
            metadata.adjustments = new_adjustments;
            crate::edit_history::record_change(metadata, history_label);
            Ok(true)
        },
    )?;
    Ok(turns_on_ai_result.into_inner())
}

#[tauri::command]
pub async fn apply_preset_batch(
    request: ApplyPresetBatchRequest,
    app_handle: AppHandle,
) -> Result<PresetBatchResult, String> {
    if !request.adjustments.is_object() {
        return Err("Preset adjustments must be an object".to_string());
    }

    let state = app_handle.state::<AppState>();
    let cancellation_token = start_cancellable_task(
        &state.preset_batch_task_token,
        "A preset batch is already running",
    )?;
    let task_token = state.preset_batch_task_token.clone();
    let job_id = Uuid::new_v4().to_string();
    let task_job_id = job_id.clone();
    let task_app_handle = app_handle.clone();

    let task = tauri::async_runtime::spawn_blocking(move || {
        emit_preset_batch_progress(
            &task_app_handle,
            PresetBatchProgress {
                job_id: task_job_id.clone(),
                stage: "discovering",
                current: 0,
                total: 0,
                failed: 0,
                cancelled: false,
            },
        );

        let mut paths: HashSet<String> = request.paths.into_iter().collect();
        let (folder_paths, discovery_failed) = collect_preset_batch_folder_paths(
            &request.folders,
            request.include_subfolders,
            &cancellation_token,
        );
        paths.extend(folder_paths);
        let mut paths: Vec<String> = paths.into_iter().collect();
        paths.sort();
        let total = paths.len();
        let settings = load_settings(task_app_handle.clone()).unwrap_or_default();
        let lens_db = crate::lens_correction::database();
        let thumb_cache_dir = (total > 0)
            .then(|| resolve_thumbnail_cache_dir(&task_app_handle))
            .transpose()?;
        let mut applied = 0;
        let mut process_failed = 0;
        let mut ai_result_paths = Vec::new();
        let ai_models = crate::ai_commands::blocking_ai_models(&task_app_handle);

        for path in paths {
            if cancellation_token.load(Ordering::Relaxed) {
                break;
            }
            match apply_preset_adjustments_to_path(
                &path,
                &request.adjustments,
                &request.history_label,
                &settings,
                lens_db,
                &ai_models,
            ) {
                Ok(turns_on_ai_result) => {
                    applied += 1;
                    if turns_on_ai_result {
                        ai_result_paths.push(path.clone());
                    }
                    let _ = task_app_handle.emit(
                        "preset-batch-image-applied",
                        serde_json::json!({ "path": path }),
                    );
                    if let Some((thumbnail_path, rating, edit)) =
                        generate_single_thumbnail_and_cache(
                            &path,
                            thumb_cache_dir
                                .as_deref()
                                .expect("non-empty batches have a cache directory"),
                            None,
                            None,
                            true,
                            &task_app_handle,
                            &settings,
                        )
                    {
                        emit_thumbnail_generated(
                            &task_app_handle,
                            &path,
                            &thumbnail_path,
                            rating,
                            &edit,
                            true,
                        );
                    }
                }
                Err(error) => {
                    process_failed += 1;
                    log::warn!("Failed to apply preset to '{}': {}", path, error);
                }
            }

            emit_preset_batch_progress(
                &task_app_handle,
                PresetBatchProgress {
                    job_id: task_job_id.clone(),
                    stage: "applying",
                    current: applied + process_failed,
                    total,
                    failed: discovery_failed + process_failed,
                    cancelled: false,
                },
            );
            thread::yield_now();
        }

        let cancelled = cancellation_token.load(Ordering::Relaxed);
        let failed = discovery_failed + process_failed;
        crate::ai_background::queue(&task_app_handle, None, ai_result_paths);
        emit_preset_batch_progress(
            &task_app_handle,
            PresetBatchProgress {
                job_id: task_job_id.clone(),
                stage: "complete",
                current: applied + process_failed,
                total,
                failed,
                cancelled,
            },
        );
        Ok(PresetBatchResult {
            job_id: task_job_id,
            applied,
            failed,
            total,
            cancelled,
        })
    })
    .await;
    *task_token.lock().unwrap() = None;
    task.map_err(|error| format!("Preset batch task failed: {error}"))?
}

#[tauri::command]
pub fn cancel_preset_batch(app_handle: AppHandle) -> bool {
    cancel_task(&app_handle.state::<AppState>().preset_batch_task_token)
}

/// Removes every edit of `paths`, recorded in each photo's history as `history_label`.
/// Resolves once every sidecar is written, so the photo open in Develop reloads the reset edit.
#[tauri::command]
pub async fn reset_adjustments_for_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = load_settings(app_handle.clone()).unwrap_or_default();

        paths.par_iter().for_each(|path| {
            let (source_path, _) = parse_virtual_path(path);
            let xmp = xmp_sync_for_path(&settings, path);
            let _ = crate::sidecar_store::update(path, xmp, |metadata| {
                crate::edit_history::start_change(metadata);
                // Reset unlinks the lens profile; the explicit manual mode keeps
                // `apply_default_lens_profile` from linking it again. The tone
                // mapper goes back to the default for unedited images, and a
                // lens chosen later uses version 2 like any new edit (D1).
                metadata.adjustments = serde_json::json!({
                    "lensCorrectionMode": "manual",
                    (LensCorrectionVersion::KEY): 2,
                    "toneMapper": crate::tone_mapping::default_tone_mapper(is_raw_file(&source_path)),
                });
                crate::edit_history::record_change(metadata, &history_label);
                Ok(true)
            });
        });

        refresh_edited_thumbnails(&app_handle, paths);
    })
    .await
    .map_err(|e| e.to_string())
}

/// Turns on automatic lens correction (profile from EXIF, distortion, TCA and
/// vignetting) for every path, keeping their other adjustments. A changed lens
/// choice uses version 2 (decision D1).
#[tauri::command]
pub async fn apply_auto_lens_correction_to_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    edit_sidecars_for_paths(paths, history_label, app_handle, |metadata| {
        if !metadata.adjustments.is_object() {
            metadata.adjustments = serde_json::json!({});
        }
        if let Some(map) = metadata.adjustments.as_object_mut() {
            map.insert("lensCorrectionMode".to_string(), serde_json::json!("auto"));
            map.insert("lensDistortionEnabled".to_string(), serde_json::json!(true));
            map.insert("lensTcaEnabled".to_string(), serde_json::json!(true));
            map.insert("lensVignetteEnabled".to_string(), serde_json::json!(true));
        }
        LensCorrectionVersion::upgrade(&mut metadata.adjustments);
        true
    })
}

/// Moves every path's version 1 lens correction to version 2 (decision D2), keeping the lens
/// choice and every other adjustment. Photos without an edit or already on version 2 are left
/// as they are.
#[tauri::command]
pub async fn upgrade_lens_correction_for_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    edit_sidecars_for_paths(paths, history_label, app_handle, |metadata| {
        let upgradable = metadata.adjustments.is_object()
            && LensCorrectionVersion::of(&metadata.adjustments) == LensCorrectionVersion::V1;
        if upgradable {
            LensCorrectionVersion::upgrade(&mut metadata.adjustments);
        }
        upgradable
    })
}

/// Moves every path's version 1 Dehaze to version 2 (decision 19 in `LIGHTROOM_IMPORT_PLAN.md`),
/// keeping its values. Photos without Dehaze or already on version 2 are left as they are.
#[tauri::command]
pub async fn upgrade_dehaze_for_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    edit_sidecars_for_paths(paths, history_label, app_handle, |metadata| {
        let upgradable = crate::dehaze::uses_dehaze(&metadata.adjustments)
            && DehazeVersion::of(&metadata.adjustments) == DehazeVersion::V1;
        if upgradable {
            DehazeVersion::upgrade(&mut metadata.adjustments);
        }
        upgradable
    })
}

/// "Upgrade to Kelvin" for every path (decision 6 in `KELVIN_WB_PLAN.md`): a RAW whose edit has
/// a relative white gets the Kelvin white it comes closest to (`white_balance::upgrade_to_kelvin`),
/// its camera read by a fast decode. Other photos are left as they are, without a decode.
#[tauri::command]
pub async fn upgrade_white_balance_for_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let paths = tauri::async_runtime::spawn_blocking(move || {
        paths
            .into_par_iter()
            .filter(|path| {
                let (source_path, sidecar_path) = parse_virtual_path(path);
                is_raw_file(&source_path)
                    && crate::white_balance::has_relative_white(
                        &crate::exif_processing::load_sidecar(&sidecar_path).adjustments,
                    )
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())?;
    edit_decoded_paths(
        paths,
        history_label,
        app_handle,
        "upgrade to Kelvin",
        |decoded, metadata| {
            let source = decoded.source_path.to_string_lossy();
            let keys = crate::white_balance::camera_white(&source).and_then(|camera| {
                crate::white_balance::upgrade_to_kelvin(&metadata.adjustments, &camera)
            });
            match (keys, metadata.adjustments.as_object_mut()) {
                (Some(keys), Some(adjustments)) => {
                    adjustments.extend(keys);
                    true
                }
                _ => false,
            }
        },
    )
}

/// Changes every path's sidecar with `edit` (`false`: nothing to change, nothing written),
/// records the change as the history step `history_label`, syncs its XMP, then renders its
/// thumbnail again, in the background.
fn edit_sidecars_for_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
    edit: impl Fn(&mut ImageMetadata) -> bool + Send + Sync + 'static,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = load_settings(app_handle.clone()).unwrap_or_default();

        let edited_paths: Vec<String> = paths
            .into_par_iter()
            .filter(|path| {
                let mut edited = false;
                let result = crate::sidecar_store::update(
                    path,
                    xmp_sync_for_path(&settings, path),
                    |metadata| {
                        crate::edit_history::start_change(metadata);
                        edited = edit(metadata);
                        if edited {
                            crate::edit_history::record_change(metadata, &history_label);
                        }
                        Ok(edited)
                    },
                );
                if let Err(e) = result {
                    log::error!("Failed to update the sidecar of {}: {}", path, e);
                }
                edited
            })
            .collect();

        refresh_edited_thumbnails(&app_handle, edited_paths);
    });

    Ok(())
}

#[tauri::command]
pub async fn apply_auto_adjustments_to_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    edit_decoded_paths(
        paths,
        history_label,
        app_handle,
        "auto adjustments",
        |decoded, metadata| {
            // Auto Adjust keeps the tone mapper an unedited photo shows.
            crate::tone_mapping::apply_default_tone_mapper(
                &mut metadata.adjustments,
                is_raw_file(decoded.source_path),
            );
            if metadata.adjustments.is_null() {
                metadata.adjustments = serde_json::json!({});
            }
            DehazeVersion::start_unless_used(&mut metadata.adjustments);
            let auto_adjustments_json = auto_results_to_json(
                &perform_auto_analysis(decoded.image),
                DehazeVersion::of(&metadata.adjustments),
            );

            if let (Some(existing_map), Some(auto_map)) = (
                metadata.adjustments.as_object_mut(),
                auto_adjustments_json.as_object(),
            ) {
                for (k, v) in auto_map {
                    if k == "sectionVisibility" {
                        if let Some(existing_vis_val) = existing_map.get_mut(k) {
                            if let (Some(existing_vis), Some(auto_vis)) =
                                (existing_vis_val.as_object_mut(), v.as_object())
                            {
                                for (vis_k, vis_v) in auto_vis {
                                    existing_vis.insert(vis_k.clone(), vis_v.clone());
                                }
                            }
                        } else {
                            existing_map.insert(k.clone(), v.clone());
                        }
                    } else {
                        existing_map.insert(k.clone(), v.clone());
                    }
                }
            }
            true
        },
    )
}

/// Levels every path by its fine crop angle and refits its crop (Productivity →
/// Auto Straighten, Plan item 53). A photo without lines to trust is left as it is.
#[tauri::command]
pub async fn apply_auto_straighten_to_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    edit_decoded_paths(
        paths,
        history_label,
        app_handle,
        "auto straighten",
        |decoded, metadata| {
            let is_raw = is_raw_file(decoded.source_path);
            // The defaults Develop shows an unedited photo with, so it is analysed
            // and saved as it looks there.
            crate::tone_mapping::apply_default_tone_mapper(&mut metadata.adjustments, is_raw);
            apply_default_lens_profile(
                &mut metadata.adjustments,
                &metadata.exif,
                decoded.source_path,
                decoded.settings,
            );

            // The crop is in pixels of the full decode Develop works in; a fast RAW
            // decode is smaller.
            let (width, height) = decoded.image.dimensions();
            let scale = if is_raw {
                crate::raw_processing::get_fast_demosaic_scale_factor(decoded.bytes, width, height)
            } else {
                1.0
            };
            let full_size = (
                (width as f32 / scale).round() as u32,
                (height as f32 / scale).round() as u32,
            );

            let analysis_adjustments = crate::lens_correction::with_lens_profile(
                &decoded.source_path.to_string_lossy(),
                &metadata.adjustments,
            )
            .into_owned();
            crate::auto_straighten::straighten_adjustments(
                decoded.image,
                is_raw,
                full_size,
                &analysis_adjustments,
                &mut metadata.adjustments,
            )
        },
    )
}

/// A photo decoded once for a batch edit.
struct DecodedForEdit<'a> {
    image: &'a DynamicImage,
    bytes: &'a [u8],
    source_path: &'a Path,
    settings: &'a AppSettings,
}

/// Decodes every path (fast RAW development) on the edit refresh pool, off Develop's
/// global pool, lets `edit` change its sidecar (`false`: nothing to change, nothing
/// written), records the change as the history step `history_label`, saves it with its XMP
/// and renders its thumbnail from the same decode, with the thumbnail progress. Runs in the
/// background; `what` names the edit in the log.
fn edit_decoded_paths(
    paths: Vec<String>,
    history_label: String,
    app_handle: AppHandle,
    what: &'static str,
    edit: impl Fn(&DecodedForEdit, &mut ImageMetadata) -> bool + Send + Sync + 'static,
) -> Result<(), String> {
    let state = app_handle.state::<AppState>();
    start_edit_thumbnails(&state, &app_handle, paths.len());

    tauri::async_runtime::spawn_blocking(move || {
        let settings = load_settings(app_handle.clone()).unwrap_or_default();

        let state = app_handle.state::<AppState>();
        let thumb_cache_dir = match resolve_thumbnail_cache_dir(&app_handle) {
            Ok(dir) => dir,
            Err(e) => {
                log::warn!("Unable to initialize thumbnail cache directory: {}", e);
                for path in &paths {
                    emit_thumbnail_cache_setup_error(&app_handle, path, &e);
                }
                for _ in 0..paths.len() {
                    finish_edit_thumbnail(&state, &app_handle);
                }
                return;
            }
        };

        let gpu_context = gpu_processing::get_or_init_gpu_context(&state, &app_handle).ok();

        let edit_all = || {
            paths.par_iter().for_each(|path| {
                // `Ok(None)`: unchanged, so its thumbnail stays.
                let edited = (|| -> Result<Option<DynamicImage>, String> {
                    let (source_path, _) = parse_virtual_path(path);
                    let source_path_str = source_path.to_string_lossy().to_string();

                    let file_bytes = fs::read(&source_path).map_err(|e| e.to_string())?;
                    let image = image_loader::load_base_image_from_bytes(
                        &file_bytes,
                        &source_path_str,
                        true,
                        &settings,
                        None,
                    )
                    .map_err(|e| e.to_string())?;

                    let decoded = DecodedForEdit {
                        image: &image,
                        bytes: &file_bytes,
                        source_path: &source_path,
                        settings: &settings,
                    };
                    // The analysis runs outside the photo's lock, on a copy of its edit.
                    let updated = crate::sidecar_store::update_prepared(
                        path,
                        xmp_sync_for_path(&settings, path),
                        |existing| {
                            let mut edited = existing.clone();
                            Ok(edit(&decoded, &mut edited).then_some(edited.adjustments))
                        },
                        |metadata, adjustments| {
                            crate::edit_history::start_change(metadata);
                            metadata.adjustments = adjustments;
                            crate::edit_history::record_change(metadata, &history_label);
                            Ok(true)
                        },
                    )?;
                    Ok(updated.written.then_some(image))
                })();

                let loaded_image = match edited {
                    Ok(None) => {
                        finish_edit_thumbnail(&state, &app_handle);
                        return;
                    }
                    Ok(Some(image)) => Some(image),
                    Err(e) => {
                        eprintln!("Failed to apply {} to {}: {}", what, path, e);
                        None
                    }
                };

                let result = generate_single_thumbnail_and_cache(
                    path,
                    &thumb_cache_dir,
                    gpu_context.as_ref(),
                    loaded_image.as_ref(),
                    true,
                    &app_handle,
                    &settings,
                );

                if let Some((thumbnail_path, rating, edit)) = result {
                    emit_thumbnail_generated(
                        &app_handle,
                        path,
                        &thumbnail_path,
                        rating,
                        &edit,
                        true,
                    );
                }

                finish_edit_thumbnail(&state, &app_handle);
            })
        };
        match edit_refresh_pool() {
            Some(pool) => pool.install(edit_all),
            None => edit_all(),
        }
    });

    Ok(())
}

#[tauri::command]
pub async fn set_color_label_for_paths(
    paths: Vec<String>,
    color: Option<String>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        set_color_label_for_paths_blocking(paths, color, app_handle)
    })
    .await
}

fn set_color_label_for_paths_blocking(
    paths: Vec<String>,
    color: Option<String>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    paths.par_iter().for_each(|path| {
        let _ =
            crate::sidecar_store::update(path, xmp_sync_for_path(&settings, path), |metadata| {
                let mut tags = metadata.tags.take().unwrap_or_default();
                tags.retain(|tag| !tag.starts_with(COLOR_TAG_PREFIX));
                if let Some(c) = &color
                    && !c.is_empty()
                {
                    tags.push(format!("{}{}", COLOR_TAG_PREFIX, c));
                }
                metadata.tags = (!tags.is_empty()).then_some(tags);
                // A label set by hand is the user's choice, so setting the slot an ambiguous
                // text picked confirms it (Map Labels…).
                metadata.ambiguous_label = None;
                Ok(true)
            });
    });

    Ok(())
}

#[tauri::command]
pub async fn set_rating_for_paths(
    paths: Vec<String>,
    rating: u8,
    app_handle: AppHandle,
) -> Result<(), String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        set_rating_for_paths_blocking(paths, rating, app_handle)
    })
    .await
}

fn set_rating_for_paths_blocking(
    paths: Vec<String>,
    rating: u8,
    app_handle: AppHandle,
) -> Result<(), String> {
    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    paths.par_iter().for_each(|path| {
        let _ =
            crate::sidecar_store::update(path, xmp_sync_for_path(&settings, path), |metadata| {
                metadata.rating = rating;
                Ok(true)
            });
    });

    Ok(())
}

/// A photo's metadata as `load_metadata` returns it: the sidecar without its recorded history,
/// and the summary of that history for the editor's undo list.
#[derive(Serialize)]
pub struct LoadedMetadata {
    #[serde(flatten)]
    metadata: ImageMetadata,
    edit_history: crate::edit_history::HistorySummary,
}

#[tauri::command]
pub async fn load_metadata(path: String, app_handle: AppHandle) -> Result<LoadedMetadata, String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        load_metadata_blocking(path, app_handle)
    })
    .await
}

fn load_metadata_blocking(path: String, app_handle: AppHandle) -> Result<LoadedMetadata, String> {
    let settings = load_settings(app_handle.clone()).unwrap_or_default();
    let enable_xmp_sync = settings.enable_xmp_sync.unwrap_or(false);

    let (source_path, sidecar_path) = parse_virtual_path(&path);
    let loaded = crate::exif_processing::load_sidecar_on_sight(&sidecar_path);
    let mut metadata = if enable_xmp_sync && !path.contains("?vc=") {
        import_xmp_on_sight(&source_path, &sidecar_path, loaded)
    } else {
        loaded.0
    };

    let edit_history = crate::edit_history::summary(&mut metadata);
    let mut metadata = crate::edit_history::without_history(metadata);
    apply_loaded_defaults(
        &mut metadata.adjustments,
        &metadata.exif,
        &source_path,
        &settings,
    );

    Ok(LoadedMetadata {
        metadata,
        edit_history,
    })
}

/// The photo's saved adjustments with the defaults `load_metadata` adds, only read: no XMP is
/// imported.
pub(crate) fn saved_adjustments(path: &str, settings: &AppSettings) -> Value {
    let (source_path, sidecar_path) = parse_virtual_path(path);
    let mut metadata = crate::exif_processing::load_sidecar(&sidecar_path);
    apply_loaded_defaults(
        &mut metadata.adjustments,
        &metadata.exif,
        &source_path,
        settings,
    );
    metadata.adjustments
}

/// Adds what Develop shows for a photo without saving it: the default tone mapper and lens
/// profile.
fn apply_loaded_defaults(
    adjustments: &mut Value,
    sidecar_exif: &Option<HashMap<String, String>>,
    source_path: &Path,
    settings: &AppSettings,
) {
    crate::tone_mapping::apply_default_tone_mapper(adjustments, is_raw_file(source_path));
    apply_default_lens_profile(adjustments, sidecar_exif, source_path, settings);
}

/// The adjustments of the photo's recorded history step `id`, as `load_metadata` returns them,
/// or `None` when the photo no longer keeps that step.
#[tauri::command]
pub async fn load_history_state(
    path: String,
    id: String,
    app_handle: AppHandle,
) -> Result<Option<Value>, String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        let settings = load_settings(app_handle).unwrap_or_default();
        let (source_path, sidecar_path) = parse_virtual_path(&path);
        let mut metadata = crate::exif_processing::load_sidecar(&sidecar_path);
        let Some(mut state) = crate::edit_history::state_of(&mut metadata, &id) else {
            return Ok(None);
        };
        apply_loaded_defaults(&mut state, &metadata.exif, &source_path, &settings);
        Ok(Some(state))
    })
    .await
}

/// Clears the photo's recorded history (Clear History): its saved edit becomes the only state,
/// named `history_label`; its snapshots stay. Returns what the History tab shows.
#[tauri::command]
pub async fn clear_history(
    path: String,
    history_label: String,
    app_handle: AppHandle,
) -> Result<crate::edit_history::HistorySummary, String> {
    crate::blocking_command::run_in_file_order(&app_handle, move || {
        let mut updated = crate::sidecar_store::update(&path, None, |metadata| {
            crate::edit_history::clear_history(metadata, history_label);
            Ok(true)
        })?;
        Ok(crate::edit_history::summary(&mut updated.metadata))
    })
    .await
}

/// Makes, renames, updates or deletes one of the photo's snapshots (`SnapshotChange`); made and
/// updated snapshots take the photo's saved edit. The XMP gets the snapshots too while XMP sync
/// is on. Returns what the History tab shows.
#[tauri::command]
pub async fn change_snapshots(
    path: String,
    change: crate::edit_history::SnapshotChange,
    app_handle: AppHandle,
) -> Result<crate::edit_history::HistorySummary, String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        let settings = load_settings(app_handle).unwrap_or_default();
        let mut updated =
            crate::sidecar_store::update(&path, xmp_sync_for_path(&settings, &path), |metadata| {
                crate::edit_history::change_snapshots(metadata, change)?;
                Ok(true)
            })?;
        Ok(crate::edit_history::summary(&mut updated.metadata))
    })
    .await
}

/// The adjustments of the photo's snapshot `id`, as `load_metadata` returns them, or `None`
/// when the photo no longer has it.
#[tauri::command]
pub async fn load_snapshot_state(
    path: String,
    id: String,
    app_handle: AppHandle,
) -> Result<Option<Value>, String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        let settings = load_settings(app_handle).unwrap_or_default();
        let (source_path, sidecar_path) = parse_virtual_path(&path);
        let metadata = crate::exif_processing::load_sidecar(&sidecar_path);
        let Some(mut state) = crate::edit_history::snapshot_state(&metadata, &id) else {
            return Ok(None);
        };
        apply_loaded_defaults(&mut state, &metadata.exif, &source_path, &settings);
        Ok(Some(state))
    })
    .await
}

fn get_presets_path(app_handle: &AppHandle) -> Result<std::path::PathBuf, String> {
    let presets_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("presets");

    if !presets_dir.exists() {
        fs::create_dir_all(&presets_dir).map_err(|e| e.to_string())?;
    }

    Ok(presets_dir.join("presets.json"))
}

/// The saved preset tree; none when the file does not exist yet.
fn read_preset_tree(path: &Path) -> Result<Vec<PresetItem>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
    };
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Could not read the presets in {}: {error}", path.display()))
}

#[tauri::command]
pub fn load_presets(app_handle: AppHandle) -> Result<Vec<PresetItem>, String> {
    read_preset_tree(&get_presets_path(&app_handle)?)
}

#[tauri::command]
pub fn save_presets(presets: Vec<PresetItem>, app_handle: AppHandle) -> Result<(), String> {
    let path = get_presets_path(&app_handle)?;
    // Never write over presets that could not be read: the app holds none of them.
    read_preset_tree(&path)?;
    let json_string = serde_json::to_string_pretty(&presets).map_err(|e| e.to_string())?;
    write_file_atomically(&path, json_string.as_bytes())
}

#[cfg(test)]
mod preset_tree_tests {
    use super::read_preset_tree;

    #[test]
    fn a_missing_preset_file_reads_as_no_presets() {
        let folder = tempfile::tempdir().unwrap();
        assert!(
            read_preset_tree(&folder.path().join("presets.json"))
                .unwrap()
                .is_empty()
        );
    }

    /// `save_presets` refuses to write when this fails, so unreadable presets are never lost.
    #[test]
    fn an_unreadable_preset_file_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("presets.json");
        std::fs::write(&path, b"[{\"preset\": ").unwrap();
        assert!(read_preset_tree(&path).is_err());
    }
}

fn get_internal_library_root_path(app_handle: &AppHandle) -> Result<std::path::PathBuf, String> {
    #[cfg(not(target_os = "android"))]
    {
        let library_dir = app_handle
            .path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .join("library");

        if !library_dir.exists() {
            fs::create_dir_all(&library_dir).map_err(|e| e.to_string())?;
        }
        Ok(library_dir)
    }
    #[cfg(target_os = "android")]
    {
        crate::android_integration::get_android_internal_library_root()
    }
}

#[tauri::command]
pub fn get_or_create_internal_library_root(app_handle: AppHandle) -> Result<String, String> {
    let library_root = get_internal_library_root_path(&app_handle)?;

    Ok(library_root.to_string_lossy().to_string())
}

fn preset_file_display_name(file_path: &str) -> String {
    Path::new(file_path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| file_path.to_string())
}

fn collect_top_level_preset_names(items: &[PresetItem]) -> HashSet<String> {
    items
        .iter()
        .map(|item| match item {
            PresetItem::Preset(p) => p.name.clone(),
            PresetItem::Folder(f) => f.name.clone(),
        })
        .collect()
}

fn parse_preset_file(file_path: &str) -> Result<Vec<PresetItem>, String> {
    let lower_path = file_path.to_lowercase();
    let is_legacy = lower_path.ends_with(".xmp") || lower_path.ends_with(".lrtemplate");

    if !is_legacy {
        let content = fs::read_to_string(file_path)
            .map_err(|e| format!("Failed to read preset file: {}", e))?;
        let preset_file: PresetFile = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse preset file: {}", e))?;
        return Ok(preset_file.presets);
    }

    let content = fs::read_to_string(file_path)
        .map_err(|e| format!("Failed to read legacy preset file: {}", e))?;

    let xmp_content = if lower_path.ends_with(".lrtemplate") {
        let re = Regex::new(r#"(?s)s.xmp = "(.*)""#)
            .map_err(|e| format!("Regex compilation failed: {}", e))?;
        if let Some(caps) = re.captures(&content) {
            caps.get(1)
                .map(|m| m.as_str().replace(r#"\""#, r#"""#))
                .unwrap_or(content)
        } else {
            content
        }
    } else {
        content
    };

    let converted_preset = preset_converter::convert_xmp_to_preset(&xmp_content)?;
    Ok(vec![PresetItem::Preset(converted_preset)])
}

fn merge_imported_items(
    target: &mut Vec<PresetItem>,
    taken_names: &mut HashSet<String>,
    imported: Vec<PresetItem>,
) {
    for mut imported_item in imported {
        let original_name = match &mut imported_item {
            PresetItem::Preset(p) => {
                p.id = Uuid::new_v4().to_string();
                p.name.clone()
            }
            PresetItem::Folder(f) => {
                f.id = Uuid::new_v4().to_string();
                for child in &mut f.children {
                    child.id = Uuid::new_v4().to_string();
                }
                f.name.clone()
            }
        };

        let mut new_name = original_name.clone();
        let mut counter = 1;
        while taken_names.contains(&new_name) {
            new_name = format!("{} ({})", original_name, counter);
            counter += 1;
        }

        match &mut imported_item {
            PresetItem::Preset(p) => p.name = new_name.clone(),
            PresetItem::Folder(f) => f.name = new_name.clone(),
        }

        taken_names.insert(new_name);
        target.push(imported_item);
    }
}

fn import_preset_file_into_library(
    file_path: &str,
    app_handle: AppHandle,
) -> Result<Vec<PresetItem>, String> {
    let imported = parse_preset_file(file_path)?;

    let mut current_presets = load_presets(app_handle.clone())?;
    let mut taken_names = collect_top_level_preset_names(&current_presets);
    merge_imported_items(&mut current_presets, &mut taken_names, imported);

    save_presets(current_presets.clone(), app_handle)?;
    Ok(current_presets)
}

#[tauri::command]
pub fn handle_import_presets_from_file(
    file_path: String,
    app_handle: AppHandle,
) -> Result<Vec<PresetItem>, String> {
    import_preset_file_into_library(&file_path, app_handle)
}

#[tauri::command]
pub fn handle_import_legacy_presets_from_file(
    file_path: String,
    app_handle: AppHandle,
) -> Result<Vec<PresetItem>, String> {
    import_preset_file_into_library(&file_path, app_handle)
}

#[tauri::command]
pub fn handle_import_presets_from_files(
    file_paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<PresetImportResult, String> {
    let mut current_presets = load_presets(app_handle.clone())?;
    let mut taken_names = collect_top_level_preset_names(&current_presets);

    let mut failures: Vec<PresetImportFailure> = Vec::new();
    let mut library_changed = false;

    for file_path in &file_paths {
        match parse_preset_file(file_path) {
            Ok(imported) => {
                library_changed |= !imported.is_empty();
                merge_imported_items(&mut current_presets, &mut taken_names, imported);
            }
            Err(error) => failures.push(PresetImportFailure {
                file_name: preset_file_display_name(file_path),
                error,
            }),
        }
    }

    if library_changed {
        save_presets(current_presets.clone(), app_handle)?;
    }

    Ok(PresetImportResult {
        presets: current_presets,
        failures,
    })
}

#[tauri::command]
pub fn handle_export_presets_to_file(
    presets_to_export: Vec<PresetItem>,
    file_path: String,
) -> Result<(), String> {
    let preset_file = ExportPresetFile {
        creator: "Anonymous",
        presets: &presets_to_export,
    };

    let json_string = serde_json::to_string_pretty(&preset_file)
        .map_err(|e| format!("Failed to serialize presets: {}", e))?;
    fs::write(file_path, json_string).map_err(|e| format!("Failed to write preset file: {}", e))
}

#[tauri::command]
pub fn save_community_preset(
    name: String,
    adjustments: Value,
    app_handle: AppHandle,
    include_masks: Option<bool>,
    include_crop_transform: Option<bool>,
    preset_type: Option<String>,
) -> Result<(), String> {
    let mut current_presets = load_presets(app_handle.clone())?;

    let community_folder_name = "Community";
    let community_folder_id = match current_presets.iter_mut().find(|item| {
        if let PresetItem::Folder(f) = item {
            f.name == community_folder_name
        } else {
            false
        }
    }) {
        Some(PresetItem::Folder(folder)) => folder.id.clone(),
        _ => {
            let new_folder_id = Uuid::new_v4().to_string();
            let new_folder = PresetItem::Folder(PresetFolder {
                id: new_folder_id.clone(),
                name: community_folder_name.to_string(),
                children: Vec::new(),
            });
            current_presets.insert(0, new_folder);
            new_folder_id
        }
    };

    let new_preset = Preset {
        id: Uuid::new_v4().to_string(),
        name,
        adjustments,
        include_masks,
        include_crop_transform,
        preset_type: preset_type.or(Some("style".to_string())),
    };

    if let Some(PresetItem::Folder(folder)) = current_presets.iter_mut().find(|item| {
        if let PresetItem::Folder(f) = item {
            f.id == community_folder_id
        } else {
            false
        }
    }) {
        folder.children.retain(|p| p.name != new_preset.name);
        folder.children.push(new_preset);
    }

    save_presets(current_presets, app_handle)
}

#[tauri::command]
pub async fn clear_all_sidecars(root_path: String, app_handle: AppHandle) -> Result<usize, String> {
    crate::blocking_command::run_in_file_order(&app_handle, move || {
        clear_all_sidecars_blocking(root_path)
    })
    .await
}

fn clear_all_sidecars_blocking(root_path: String) -> Result<usize, String> {
    if !Path::new(&root_path).exists() {
        return Err(format!("Root path does not exist: {}", root_path));
    }

    let mut deleted_count = 0;
    let walker = WalkDir::new(root_path).into_iter();

    for entry in walker.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_file()
            && let Some(extension) = path.extension()
            && extension == "tirdata"
        {
            if fs::remove_file(path).is_ok() {
                deleted_count += 1;
            } else {
                eprintln!("Failed to delete sidecar file: {:?}", path);
            }
        }
    }

    Ok(deleted_count)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarImportResult {
    imported: usize,
    skipped: usize,
    invalid: usize,
    failed: usize,
}

#[tauri::command]
pub async fn import_rapidraw_sidecars(
    root_path: String,
    app_handle: AppHandle,
) -> Result<SidecarImportResult, String> {
    crate::blocking_command::run_in_file_order(&app_handle, move || {
        import_rapidraw_sidecars_blocking(root_path)
    })
    .await
}

fn import_rapidraw_sidecars_blocking(root_path: String) -> Result<SidecarImportResult, String> {
    let root = Path::new(&root_path);
    if !root.is_dir() {
        return Err(format!("Root path is not a directory: {root_path}"));
    }

    let mut result = SidecarImportResult {
        imported: 0,
        skipped: 0,
        invalid: 0,
        failed: 0,
    };

    for entry in WalkDir::new(root).follow_links(false) {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                result.failed += 1;
                continue;
            }
        };
        let source = entry.path();
        if !entry.file_type().is_file()
            || source.extension().and_then(|extension| extension.to_str()) != Some("rrdata")
        {
            continue;
        }

        let bytes = match fs::read(source) {
            Ok(bytes) => bytes,
            Err(_) => {
                result.failed += 1;
                continue;
            }
        };
        if serde_json::from_slice::<ImageMetadata>(&bytes).is_err() {
            result.invalid += 1;
            continue;
        }

        let destination = source.with_extension("tirdata");
        let mut destination_file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                result.skipped += 1;
                continue;
            }
            Err(_) => {
                result.failed += 1;
                continue;
            }
        };

        if destination_file.write_all(&bytes).is_ok() {
            result.imported += 1;
        } else {
            let _ = fs::remove_file(destination);
            result.failed += 1;
        }
    }

    Ok(result)
}

#[tauri::command]
pub async fn clear_thumbnail_cache(app_handle: AppHandle) -> Result<(), String> {
    crate::blocking_command::run_blocking(move || clear_thumbnail_cache_blocking(app_handle)).await
}

fn clear_thumbnail_cache_blocking(app_handle: AppHandle) -> Result<(), String> {
    let cache_dir = app_handle
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?;
    let thumb_cache_dir = cache_dir.join("thumbnails");

    if thumb_cache_dir.exists() {
        fs::remove_dir_all(&thumb_cache_dir)
            .map_err(|e| format!("Failed to remove thumbnail cache: {}", e))?;
    }

    fs::create_dir_all(&thumb_cache_dir)
        .map_err(|e| format!("Failed to recreate thumbnail cache directory: {}", e))?;

    crate::library_catalog::clear_thumbnail_index(&app_handle)?;
    emit_thumbnails_invalidated(&app_handle, true);

    Ok(())
}

#[tauri::command]
pub fn show_in_finder(path: String) -> Result<(), String> {
    let (source_path, _) = parse_virtual_path(&path);

    #[cfg(target_os = "windows")]
    {
        let source_path_str = source_path.to_string_lossy().to_string();
        Command::new("explorer")
            .args(["/select,", &source_path_str])
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "macos")]
    {
        let source_path_str = source_path.to_string_lossy().to_string();
        Command::new("open")
            .args(["-R", &source_path_str])
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(parent) = source_path.parent() {
            Command::new("xdg-open")
                .arg(parent)
                .spawn()
                .map_err(|e| e.to_string())?;
        } else {
            return Err("Could not get parent directory".into());
        }
    }

    #[cfg(target_os = "android")]
    {
        return Err("Show in File Manager is not natively supported via CLI on Android.".into());
    }

    #[cfg(target_os = "ios")]
    {
        return Err("Show in File Manager is not supported on iOS.".into());
    }

    Ok(())
}

/// Opens a user-configured external editor without using a shell. The editor
/// path is deliberately passed as one argument, so spaces and file names are
/// never interpreted as commands. Returns the started process (on macOS the
/// `open` launcher) so the caller can wait for it and notice an early failure.
pub(crate) fn open_external_editor(
    editor_path: String,
    image_path: String,
) -> Result<std::process::Child, String> {
    let editor = Path::new(&editor_path);
    let image = Path::new(&image_path);
    if !image.is_file() {
        return Err(format!(
            "External-edit image does not exist: {}",
            image.display()
        ));
    }
    if !editor.exists() {
        return Err(format!(
            "External editor does not exist: {}",
            editor.display()
        ));
    }

    #[cfg(target_os = "macos")]
    {
        // macOS file pickers commonly return an Adobe product folder, such as
        // `/Applications/Adobe Photoshop 2026`, rather than its nested app
        // bundle. Accept that normal install layout when it contains exactly
        // one direct `.app` bundle.
        let app_bundle = if editor.extension().and_then(|extension| extension.to_str())
            == Some("app")
        {
            editor.to_path_buf()
        } else if editor.is_dir() {
            let bundles = fs::read_dir(editor)
                .map_err(|error| format!("Failed to inspect external editor folder: {error}"))?
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension().and_then(|extension| extension.to_str()) == Some("app")
                })
                .collect::<Vec<_>>();
            match bundles.as_slice() {
                [bundle] => bundle.clone(),
                [] => {
                    return Err(format!(
                        "Select an application bundle (.app) or a folder containing exactly one .app: {}",
                        editor.display()
                    ));
                }
                _ => {
                    return Err(format!(
                        "The selected folder contains multiple applications; select the intended .app bundle: {}",
                        editor.display()
                    ));
                }
            }
        } else {
            editor.to_path_buf()
        };

        if app_bundle
            .extension()
            .and_then(|extension| extension.to_str())
            == Some("app")
        {
            Command::new("open")
                .arg("-a")
                .arg(&app_bundle)
                .arg(image)
                .spawn()
                .map_err(|error| format!("Failed to open external editor: {error}"))
        } else {
            Command::new(editor)
                .arg(image)
                .spawn()
                .map_err(|error| format!("Failed to start external editor: {error}"))
        }
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        Command::new(editor)
            .arg(image)
            .spawn()
            .map_err(|error| format!("Failed to start external editor: {error}"))
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        Err("External editors are not supported on mobile.".to_string())
    }
}

/// Groups the files of `paths` (virtual copies count as their photo) by folder, as the
/// names `name_of` gives them, for `files_in_folders_matching`.
fn names_by_folder(
    paths: impl IntoIterator<Item = PathBuf>,
    name_of: impl Fn(&Path) -> Option<String>,
) -> HashMap<PathBuf, HashSet<String>> {
    let mut names: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    for path in paths {
        if let (Some(folder), Some(name)) = (path.parent(), name_of(&path)) {
            names.entry(folder.to_path_buf()).or_default().insert(name);
        }
    }
    names
}

/// The files in each folder of `names_by_folder` that `belongs` assigns to one of that
/// folder's names. Each folder is listed once, however many photos of it are deleted.
fn files_in_folders_matching(
    names_by_folder: &HashMap<PathBuf, HashSet<String>>,
    belongs: impl Fn(&str, &HashSet<String>) -> bool,
) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for (folder, names) in names_by_folder {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if belongs(&entry.file_name().to_string_lossy(), names) && path.is_file() {
                files.push(path);
            }
        }
    }
    files
}

/// The `.tirdata` sidecars (virtual copies' included) of the photos `photos_by_folder`
/// names by file name.
fn photo_sidecars(photos_by_folder: &HashMap<PathBuf, HashSet<String>>) -> Vec<PathBuf> {
    files_in_folders_matching(photos_by_folder, |name, photos| {
        parse_sidecar_filename(name).is_some_and(|(image, _)| photos.contains(&image))
    })
}

/// Deletes `files` (files or folders) for good; the ones that cannot be deleted are logged.
fn delete_permanently(files: &[PathBuf]) {
    for path in files {
        let removed = if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
        if let Err(error) = removed {
            log::warn!("Failed to delete {}: {error}", path.display());
        }
    }
}

/// Moves `files` to the system Trash; files it does not take stay where they are.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn move_to_trash(files: &[PathBuf]) {
    if let Err(error) = trash::delete_all(files) {
        log::warn!("Failed to move files to the Trash: {error}");
    }
}

/// Moves `files` to the Recycle Bin; files it cannot take stay where they are.
#[cfg(target_os = "windows")]
fn move_to_trash(files: &[PathBuf]) {
    let recyclable: Vec<&PathBuf> = files.iter().filter(|file| has_recycle_bin(file)).collect();
    if !recyclable.is_empty()
        && let Err(error) = trash::delete_all(recyclable)
    {
        log::warn!("Failed to move files to the Recycle Bin: {error}");
    }
}

/// Without a Trash, deleting is for good.
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn move_to_trash(files: &[PathBuf]) {
    delete_permanently(files);
}

/// Windows deletes files for good, without asking, on drives without a Recycle Bin (network
/// shares, removable drives), so only files on fixed local drives are sent to it.
#[cfg(target_os = "windows")]
fn has_recycle_bin(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows::core::PCWSTR;
    const DRIVE_FIXED: u32 = 3;

    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)) {
        return false;
    }
    let mut root: Vec<u16> = prefix.as_os_str().encode_wide().collect();
    root.extend(['\\' as u16, 0]);
    // SAFETY: `root` is a NUL-terminated wide string that outlives the call.
    unsafe { GetDriveTypeW(PCWSTR::from_raw(root.as_ptr())) == DRIVE_FIXED }
}

/// Moves `files` to the system Trash, or deletes them for good when `permanently`. Files the
/// Trash does not take (on a network drive, say) are left in place: the user is asked first.
fn remove_files(files: &[PathBuf], permanently: bool) {
    if files.is_empty() {
        return;
    }
    if permanently {
        delete_permanently(files);
    } else {
        move_to_trash(files);
    }
}

#[cfg(test)]
mod remove_files_tests {
    use super::remove_files;

    /// Deleting for good takes files and folders; a file already gone is no error.
    #[test]
    fn deleting_for_good_removes_files_and_folders() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("IMG_1.CR3");
        let subfolder = folder.path().join("shoot");
        std::fs::write(&file, b"raw").unwrap();
        std::fs::create_dir(&subfolder).unwrap();
        std::fs::write(subfolder.join("IMG_2.CR3"), b"raw").unwrap();

        let missing = folder.path().join("gone.jpg");
        remove_files(&[file.clone(), subfolder.clone(), missing], true);
        assert!(!file.exists());
        assert!(!subfolder.exists());
    }
}

/// The deleted photos and copies of `paths` (synced to the albums) and the ones still on disk,
/// which the Trash did not take; an error when deleting for good left any behind.
fn sort_out_deletions(
    app_handle: &AppHandle,
    paths: Vec<String>,
    still_on_disk: impl Fn(&str) -> bool,
    permanently: bool,
) -> Result<Vec<String>, String> {
    let (kept, deleted): (Vec<String>, Vec<String>) =
        paths.into_iter().partition(|path| still_on_disk(path));
    if !deleted.is_empty() {
        let deletions: HashSet<String> = deleted.into_iter().collect();
        sync_album_path_changes(app_handle, None, Some(&deletions), None);
    }
    if permanently && !kept.is_empty() {
        return Err(format!("{} could not be deleted", kept.len()));
    }
    Ok(kept)
}

/// Moves the photos (with their sidecars and orphaned XMPs) or virtual copies of `paths` to
/// the Trash, or deletes them for good when `permanently`; returns the ones the Trash did not
/// take, for the user to decide. Runs off the main thread, so the window stays responsive
/// during a large delete.
#[tauri::command]
pub async fn delete_files_from_disk(
    paths: Vec<String>,
    permanently: bool,
    app_handle: AppHandle,
) -> Result<Vec<String>, String> {
    let _recount = recount_folders_afterwards(&app_handle, parent_folders(&paths), false);
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        delete_files_from_disk_blocking(&paths, permanently);
        let still_on_disk = |path: &str| {
            let (source_path, sidecar_path) = parse_virtual_path(path);
            if path.contains("?vc=") {
                sidecar_path.exists()
            } else {
                source_path.exists()
            }
        };
        sort_out_deletions(&app_handle, paths, still_on_disk, permanently)
    })
    .await
}

fn delete_files_from_disk_blocking(paths: &[String], permanently: bool) {
    // No sidecar of these names is written while they go.
    let sources: Vec<PathBuf> = paths
        .iter()
        .map(|path| parse_virtual_path(path).0)
        .collect();
    let sources: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();
    crate::sidecar_store::with_stem_locks(&sources, || {
        delete_files_from_disk_locked(paths, permanently)
    })
}

fn delete_files_from_disk_locked(paths: &[String], permanently: bool) {
    let started = std::time::Instant::now();
    let mut files_to_trash = Vec::new();
    let mut deleted_photos = Vec::new();

    for path_str in paths {
        let (source_path, sidecar_path) = parse_virtual_path(path_str);
        if path_str.contains("?vc=") {
            if sidecar_path.exists() {
                files_to_trash.push(sidecar_path);
            }
        } else if source_path.exists() {
            deleted_photos.push(source_path);
        }
    }

    let photos_by_folder = names_by_folder(deleted_photos.iter().cloned(), |photo| {
        Some(photo.file_name()?.to_string_lossy().into_owned())
    });
    files_to_trash.extend(photo_sidecars(&photos_by_folder));
    files_to_trash.extend(deleted_photos.iter().cloned());
    files_to_trash.sort();
    files_to_trash.dedup();
    let scanned = started.elapsed();
    remove_files(&files_to_trash, permanently);
    let trashed = started.elapsed();

    // After the photos, so a RAW+JPEG pair's shared XMP goes only with the
    // last photo of its name (as an import's Move does). A deleted RAW takes
    // it unless another RAW of its name stays: the RAW owned it, so a JPEG or
    // HEIF kept from the pair must not read the RAW's edit, ratings or stack
    // from it (Plan item 157, decision 4).
    let stems_left: HashMap<&Path, (HashSet<String>, HashSet<String>)> = photos_by_folder
        .keys()
        .map(|folder| {
            (
                folder.as_path(),
                (
                    crate::photo_import::photo_stems_in(folder),
                    crate::photo_import::photo_stems_in_matching(folder, |path| is_raw_file(path)),
                ),
            )
        })
        .collect();
    let mut xmps: Vec<PathBuf> = deleted_photos
        .iter()
        .flat_map(|photo| {
            let stems = photo
                .parent()
                .and_then(|folder| stems_left.get(folder))
                .map(|(photo_stems, raw_stems)| {
                    if is_raw_file(photo) {
                        raw_stems
                    } else {
                        photo_stems
                    }
                });
            crate::photo_import::orphaned_xmp_sidecars(photo, |stem| {
                stems.is_some_and(|stems| stems.contains(stem))
            })
        })
        .collect();
    xmps.sort();
    xmps.dedup();
    remove_files(&xmps, permanently);

    log::info!(
        "Deleted {} photos and copies ({} files, {} XMPs, permanently: {permanently}): listing {:?}, Trash {:?}, total {:?}",
        paths.len(),
        files_to_trash.len(),
        xmps.len(),
        scanned,
        trashed - scanned,
        started.elapsed()
    );
}

fn deletion_stem_for(filename: &str) -> Option<&str> {
    let image_filename = if filename.ends_with(".tirdata") {
        let without_sidecar = filename.trim_end_matches(".tirdata");
        if let Some(dot_pos) = without_sidecar.rfind('.') {
            let suffix = &without_sidecar[dot_pos + 1..];
            if suffix.len() == 6 && suffix.chars().all(|c| c.is_ascii_hexdigit()) {
                &without_sidecar[..dot_pos]
            } else {
                without_sidecar
            }
        } else {
            without_sidecar
        }
    } else if Path::new(filename)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xmp"))
    {
        // `IMG_1.CR3.xmp` and the shared `IMG_1.xmp` both belong to `IMG_1`.
        &filename[..filename.len() - ".xmp".len()]
    } else if is_supported_image_file(filename) {
        filename
    } else {
        return None;
    };
    Path::new(image_filename)
        .file_stem()
        .and_then(|s| s.to_str())
}

/// Moves every file sharing a name stem with a photo of `paths` (RAW+JPEG pairs, XMPs,
/// sidecars) to the Trash, or deletes them for good; returns what `delete_files_from_disk`
/// does, and runs off the main thread as it does.
#[tauri::command]
pub async fn delete_files_with_associated(
    paths: Vec<String>,
    permanently: bool,
    app_handle: AppHandle,
) -> Result<Vec<String>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let _recount = recount_folders_afterwards(&app_handle, parent_folders(&paths), false);
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        let photos: Vec<PathBuf> = paths
            .iter()
            .map(|path| parse_virtual_path(path).0)
            .collect();
        // No sidecar of these names is written while they go.
        let names: Vec<&Path> = photos.iter().map(PathBuf::as_path).collect();
        crate::sidecar_store::with_stem_locks(&names, || {
            let stems_by_folder = names_by_folder(photos.iter().cloned(), |photo| {
                photo.file_stem()?.to_str().map(str::to_string)
            });
            let files_to_trash = files_in_folders_matching(&stems_by_folder, |name, stems| {
                deletion_stem_for(name).is_some_and(|stem| stems.contains(stem))
            });
            remove_files(&files_to_trash, permanently);
        });
        let still_on_disk = |path: &str| parse_virtual_path(path).0.exists();
        sort_out_deletions(&app_handle, paths, still_on_disk, permanently)
    })
    .await
}

pub fn get_thumb_cache_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let cache_dir = app_handle
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?;
    let thumb_cache_dir = cache_dir.join("thumbnails");
    if !thumb_cache_dir.exists() {
        fs::create_dir_all(&thumb_cache_dir).map_err(|e| e.to_string())?;
    }
    Ok(thumb_cache_dir)
}

/// The file stem `template` gives the image at `image_path` (a virtual copy's
/// path is fine), number `sequence` of `total`; see `naming`. `capture_date`
/// overrides the capture time read from the file; `texts` are the Custom Texts.
pub fn generate_filename_from_template(
    template: &str,
    image_path: &str,
    sequence: usize,
    total: usize,
    capture_date: Option<NaiveDateTime>,
    texts: &[String],
) -> String {
    let mut source = NamingSource::new(image_path, sequence, total).with_texts(texts);
    if let Some(date) = capture_date {
        source = source.with_capture_date(date);
    }
    naming::file_stem_from_template(template, &source)
}

/// Makes a virtual copy of `source_virtual_path` with its edit, or with the edit of its snapshot
/// `snapshot_id`, and none of its history or snapshots; the copy's history starts with
/// `history_label` ("Created from …").
#[tauri::command]
pub async fn create_virtual_copy(
    source_virtual_path: String,
    target_album_id: Option<String>,
    copy_name_suffix: Option<String>,
    history_label: String,
    snapshot_id: Option<String>,
    app_handle: AppHandle,
) -> Result<String, String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        create_virtual_copy_blocking(
            source_virtual_path,
            target_album_id,
            copy_name_suffix,
            history_label,
            snapshot_id,
            app_handle,
        )
    })
    .await
}

fn create_virtual_copy_blocking(
    source_virtual_path: String,
    target_album_id: Option<String>,
    copy_name_suffix: Option<String>,
    history_label: String,
    snapshot_id: Option<String>,
    app_handle: AppHandle,
) -> Result<String, String> {
    let (source_path, source_sidecar_path) = parse_virtual_path(&source_virtual_path);

    let new_copy_id = Uuid::new_v4().to_string()[..6].to_string();
    let configured_suffix = copy_name_suffix
        .as_deref()
        .map(sanitize_filename_suffix)
        .filter(|suffix| !suffix.is_empty());
    let mut new_virtual_path = format!("{}?vc={}", source_path.to_string_lossy(), new_copy_id);

    let mut source = crate::exif_processing::load_sidecar(&source_sidecar_path);
    source.copy_name_suffix = configured_suffix.clone();
    if let Some(id) = snapshot_id {
        source.adjustments = crate::edit_history::snapshot_state(&source, &id)
            .ok_or_else(|| format!("The photo has no snapshot {id}"))?;
    }
    crate::edit_history::start_fresh(&mut source, history_label);
    crate::sidecar_store::update(&new_virtual_path, None, |metadata| {
        *metadata = source;
        Ok(true)
    })?;

    if let Some(suffix) = configured_suffix {
        new_virtual_path.push_str("&name=");
        new_virtual_path.push_str(&suffix);
    }

    if let Some(album_id) = target_album_id {
        let _ = add_to_album(album_id, vec![new_virtual_path.clone()], app_handle);
    }

    Ok(new_virtual_path)
}

pub fn extract_xmp_rating(content: &str) -> Option<u8> {
    if let Some(idx) = content.find("xmp:Rating=\"") {
        let start = idx + 12;
        let end = content[start..].find('"').map(|i| start + i)?;
        return content[start..end].parse().ok();
    }
    if let Some(idx) = content.find("<xmp:Rating>") {
        let start = idx + 12;
        let end = content[start..].find('<').map(|i| start + i)?;
        return content[start..end].parse().ok();
    }
    None
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XmpImageStack {
    id: String,
    paths: Vec<String>,
    cover_path: String,
    collapsed: bool,
}

#[tauri::command]
pub async fn sync_image_stacks_to_xmp(
    stacks: Vec<XmpImageStack>,
    affected_paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let settings = load_settings(app_handle).unwrap_or_default();
    if !settings.enable_xmp_sync.unwrap_or(false) {
        return Ok(());
    }
    let create_xmp_if_missing = settings.create_xmp_if_missing.unwrap_or(false);

    tauri::async_runtime::spawn_blocking(move || {
        write_image_stacks_to_xmp(&stacks, &affected_paths, create_xmp_if_missing)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn write_image_stacks_to_xmp(
    stacks: &[XmpImageStack],
    affected_paths: &[String],
    create_xmp_if_missing: bool,
) -> Result<(), String> {
    affected_paths.par_iter().try_for_each(|path| {
        if path.contains("?vc=") {
            return Ok(());
        }

        // The XMP of a RAW+JPEG pair gets the RAW's place only (`sidecar_store::owns_stem_xmp`);
        // each `.tirdata` keeps its own.
        let xmp_stack = stacks.iter().find_map(|stack| {
            let physical_paths: Vec<&String> = stack
                .paths
                .iter()
                .filter(|member| !member.contains("?vc="))
                .collect();
            if physical_paths.len() < 2 {
                return None;
            }
            physical_paths
                .iter()
                .position(|member| *member == path)
                .map(|order| XmpStackMetadata {
                    id: stack.id.clone(),
                    order: order as u32,
                    is_cover: stack.cover_path == *path,
                    collapsed: stack.collapsed,
                })
        });

        crate::sidecar_store::update(path, Some(create_xmp_if_missing), |metadata| {
            metadata.xmp_stack = xmp_stack;
            Ok(true)
        })
        .map(|_| ())
        .map_err(|error| format!("Failed to save stack metadata for {path}: {error}"))
    })
}

pub fn extract_xmp_label(content: &str) -> Option<String> {
    extract_xmp_text(content, "xmp:Label")
}

/// Reads a photo's label from its XMP into `tags` (its `color:` tag) and `metadata` (the
/// ambiguous-label marker and the `xmp:Label` text read); `true` when `metadata` changed.
/// The slot in the ThisIsRAW payload (`rr:Label`) wins, even when another app changed
/// `xmp:Label` later (decision 12); otherwise `xmp:Label` goes through the label sets
/// (`LABELS_PLAN.md`, read rules). An XMP without a label leaves the tags as they are.
fn apply_xmp_label(
    content: &str,
    tags: &mut Vec<String>,
    metadata: &mut ImageMetadata,
    labels: &crate::color_labels::ColorLabels,
) -> bool {
    use crate::color_labels::{AmbiguousLabel, LabelRead, slot_of};

    let xmp_label = extract_xmp_label(content);
    let label = match extract_app_xmp_value(content, "Label")
        .as_deref()
        .and_then(slot_of)
    {
        Some(slot) => Some(LabelRead::Slot {
            slot,
            ambiguous: false,
        }),
        None => xmp_label.as_deref().and_then(|text| labels.read(text)),
    };
    let mut changed = false;
    if let Some(label) = &label {
        let label_tag = format!("{COLOR_TAG_PREFIX}{}", label.stored());
        if !tags.contains(&label_tag) {
            tags.retain(|t| !t.starts_with(COLOR_TAG_PREFIX));
            tags.push(label_tag);
            let ambiguous = match (label, &xmp_label) {
                (
                    LabelRead::Slot {
                        slot,
                        ambiguous: true,
                    },
                    Some(text),
                ) => Some(AmbiguousLabel {
                    text: text.trim().to_string(),
                    slot: slot.to_string(),
                }),
                _ => None,
            };
            if metadata.ambiguous_label != ambiguous {
                metadata.ambiguous_label = ambiguous;
                changed = true;
            }
        }
    }
    if metadata.xmp_label != xmp_label {
        metadata.xmp_label = xmp_label;
        changed = true;
    }
    changed
}

/// A simple XMP property, written as an attribute or an element (`xmp:Label`), the element
/// possibly with attributes of its own (an inline namespace).
fn extract_xmp_text(content: &str, name: &str) -> Option<String> {
    let attribute = format!("{name}=\"");
    if let Some(idx) = content.find(&attribute) {
        let start = idx + attribute.len();
        let end = content[start..].find('"').map(|i| start + i)?;
        return Some(unescape_xmp_text(&content[start..end]));
    }
    let name = regex::escape(name);
    let element = Regex::new(&format!(r"<{name}(?:\s[^>]*)?>([^<]*)</{name}>")).ok()?;
    element
        .captures(content)
        .map(|captures| unescape_xmp_text(&captures[1]))
}

const XMP_MM_NAMESPACE: &str = "http://ns.adobe.com/xap/1.0/mm/";
const PRESERVED_FILE_NAME: &str = "xmpMM:PreservedFileName";

/// The file name an XMP records from before a rename (by ThisIsRAW, Bridge or Lightroom).
pub(crate) fn extract_xmp_preserved_file_name(content: &str) -> Option<String> {
    extract_xmp_text(content, PRESERVED_FILE_NAME).filter(|name| !name.trim().is_empty())
}

/// Adds `xmpMM:PreservedFileName` unless the XMP already records one, which is kept.
fn add_xmp_preserved_file_name(content: &mut String, name: &str) {
    if extract_xmp_text(content, PRESERVED_FILE_NAME).is_some() {
        return;
    }
    if let Some(last_index) = content.rfind("</rdf:Description>") {
        let node = format!(
            " <{PRESERVED_FILE_NAME} xmlns:xmpMM=\"{XMP_MM_NAMESPACE}\">{}</{PRESERVED_FILE_NAME}>\n",
            escape_xmp_text(name)
        );
        content.insert_str(last_index, &node);
    }
}

/// The name `image` had before its first rename, as its `.tirdata` or XMP (ThisIsRAW, Bridge,
/// Lightroom) records it, else its current name.
pub(crate) fn original_file_name(image: &Path) -> String {
    exif_processing::load_sidecar(&exif_processing::get_primary_sidecar_path(image))
        .preserved_file_name
        .or_else(|| {
            let xmp = fs::read_to_string(resolve_xmp_path(image)?).ok()?;
            extract_xmp_preserved_file_name(&xmp)
        })
        .unwrap_or_else(|| {
            image
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
}

/// Records `original` as the name `image` had before it was renamed (by a rename or an import;
/// owner 2026-11-16), so `{original_filename}` keeps the camera's name: in its `.tirdata` and,
/// with XMP sync on, in an existing XMP as `xmpMM:PreservedFileName`. A name already recorded
/// is kept.
pub(crate) fn remember_original_file_name(
    image: &Path,
    original: &str,
    enable_xmp_sync: bool,
) -> Result<(), String> {
    crate::sidecar_store::with_stem_locks(&[image], || {
        let updated = crate::sidecar_store::update(&image.to_string_lossy(), None, |metadata| {
            let record = metadata.preserved_file_name.is_none();
            if record {
                metadata.preserved_file_name = Some(original.to_string());
            }
            Ok(record)
        })?;
        if updated.written
            && enable_xmp_sync
            && crate::sidecar_store::owns_stem_xmp(image)
            && let Some(xmp) = resolve_xmp_path(image)
        {
            add_preserved_file_name_to_xmp_file(&xmp, original);
        }
        Ok(())
    })
}

/// `path` relative to the folder `base`, climbing with `..` where needed and written with `/` on
/// every platform; `path` as it is when they share no root (another drive).
fn relative_to(path: &Path, base: &Path) -> String {
    let path_parts: Vec<_> = path.components().collect();
    let base_parts: Vec<_> = base.components().collect();
    let shared = path_parts
        .iter()
        .zip(&base_parts)
        .take_while(|(a, b)| a == b)
        .count();
    if shared == 0 {
        return path.to_string_lossy().into_owned();
    }
    let climbs = std::iter::repeat_n("..".into(), base_parts.len() - shared);
    let names = path_parts[shared..]
        .iter()
        .map(|part| part.as_os_str().to_string_lossy());
    climbs.chain(names).collect::<Vec<_>>().join("/")
}

/// `path` with its `..` steps taken, by name only, so it reads as the library lists the file.
fn without_parent_steps(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            plain.pop();
        } else {
            plain.push(part);
        }
    }
    plain
}

/// Records the photos a Photo Merge made `merged` from (Plan item 108, decision 5), relative to
/// its folder, in its `.tirdata` and, with `xmp` (`xmp_sync_for_path`), its XMP.
pub(crate) fn record_merge_sources(
    merged: &Path,
    sources: &[String],
    xmp: Option<bool>,
) -> Result<(), String> {
    let folder = merged.parent().unwrap_or(Path::new(""));
    let names: Vec<String> = sources
        .iter()
        .map(|source| relative_to(&parse_virtual_path(source).0, folder))
        .collect();
    crate::sidecar_store::update(&merged.to_string_lossy(), xmp, |metadata| {
        metadata.merge_sources = names;
        Ok(true)
    })
    .map(|_| ())
}

/// A photo a Photo Merge was made from, where it is now looked for.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeSource {
    path: String,
    is_missing: bool,
}

/// The photos Photo Merge made `path` from (`record_merge_sources`), for the Metadata panel; none
/// for any other photo. A virtual copy shows those of its original.
#[tauri::command]
pub async fn load_merge_sources(path: String) -> Result<Vec<MergeSource>, String> {
    crate::blocking_command::run_blocking(move || {
        Ok(merge_sources_of(&parse_virtual_path(&path).0))
    })
    .await
}

fn merge_sources_of(merged: &Path) -> Vec<MergeSource> {
    let folder = merged.parent().unwrap_or(Path::new(""));
    crate::sidecar_store::read(&merged.to_string_lossy())
        .merge_sources
        .iter()
        .map(|source| {
            let path = without_parent_steps(&folder.join(source));
            MergeSource {
                is_missing: !path.is_file(),
                path: path.to_string_lossy().into_owned(),
            }
        })
        .collect()
}

/// Records `name` as the preserved file name in the XMP at `xmp_path`, unless it already has
/// one. Only that property is touched.
fn add_preserved_file_name_to_xmp_file(xmp_path: &Path, name: &str) {
    if let Ok(mut content) = fs::read_to_string(xmp_path) {
        let before = content.len();
        add_xmp_preserved_file_name(&mut content, name);
        if content.len() != before {
            let _ = write_metadata_file(xmp_path, &content);
        }
    }
}

const APP_XMP_NAMESPACE: &str = "https://colrbent.com/ns/this-is-raw/1.0/";
const LIGHTROOM_XMP_NAMESPACE: &str = "http://ns.adobe.com/lightroom/1.0/";
const DC_XMP_NAMESPACE: &str = "http://purl.org/dc/elements/1.1/";
const DC_SUBJECT: &str = "dc:subject";
const DC_CREATOR: &str = "dc:creator";
const DC_RIGHTS: &str = "dc:rights";
const LR_HIERARCHICAL_SUBJECT: &str = "lr:hierarchicalSubject";

/// The kinds of XMP array: unordered (`dc:subject`), ordered (`dc:creator`)
/// and language alternatives (`dc:rights`, one `x-default` item here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XmpArray {
    Bag,
    Seq,
    Alt,
}

impl XmpArray {
    fn element(self) -> &'static str {
        match self {
            Self::Bag => "rdf:Bag",
            Self::Seq => "rdf:Seq",
            Self::Alt => "rdf:Alt",
        }
    }
}

const PHOTOSHOP_XMP_NAMESPACE: &str = "http://ns.adobe.com/photoshop/1.0/";
const IPTC_CORE_XMP_NAMESPACE: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
const XMP_RIGHTS_NAMESPACE: &str = "http://ns.adobe.com/xap/1.0/rights/";
const CREATOR_CONTACT_INFO: &str = "Iptc4xmpCore:CreatorContactInfo";

/// How a metadata field is kept in XMP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XmpFieldKind {
    /// The one item of an array property (`dc:creator`, `dc:rights`).
    Array(XmpArray),
    /// An unordered list (`Iptc4xmpCore:Scene`), held as its items joined by "; ".
    List,
    /// A simple property (`photoshop:City`).
    Text,
    /// A field of the creator's contact structure (`Iptc4xmpCore:CreatorContactInfo`).
    Contact,
}

/// A photo metadata field kept in XMP: its key in the `.tirdata`'s `exif` map, its XMP
/// property with that property's namespace, and how it is kept.
struct XmpMetadataField {
    key: &'static str,
    property: &'static str,
    namespace: &'static str,
    kind: XmpFieldKind,
}

const fn metadata_field(
    key: &'static str,
    property: &'static str,
    namespace: &'static str,
    kind: XmpFieldKind,
) -> XmpMetadataField {
    XmpMetadataField {
        key,
        property,
        namespace,
        kind,
    }
}

/// The metadata fields kept in XMP too: the EXIF fields with an XMP pair (owner 2026-11-19,
/// Plan item 64 decision 11; `ImageDescription` is the caption, as MWG and Lightroom map it)
/// and IPTC Core as Lightroom Classic's IPTC view lists it (Plan item 148). IPTC keys carry an
/// `Iptc` prefix so they never meet a camera's EXIF tag; exports write only the EXIF tags they
/// know, so these stay out of exported files. Mirrored by `src/utils/iptcFields.ts`.
const XMP_METADATA_FIELDS: [XmpMetadataField; 31] = {
    use XmpFieldKind::{Array, Contact, List, Text};
    const DC: &str = DC_XMP_NAMESPACE;
    const PS: &str = PHOTOSHOP_XMP_NAMESPACE;
    const IPTC: &str = IPTC_CORE_XMP_NAMESPACE;
    const RIGHTS: &str = XMP_RIGHTS_NAMESPACE;
    [
        metadata_field("Artist", DC_CREATOR, DC, Array(XmpArray::Seq)),
        metadata_field("Copyright", DC_RIGHTS, DC, Array(XmpArray::Alt)),
        metadata_field(
            "ImageDescription",
            "dc:description",
            DC,
            Array(XmpArray::Alt),
        ),
        metadata_field("IptcHeadline", "photoshop:Headline", PS, Text),
        metadata_field("IptcSubjectCode", "Iptc4xmpCore:SubjectCode", IPTC, List),
        metadata_field("IptcCaptionWriter", "photoshop:CaptionWriter", PS, Text),
        metadata_field("IptcJobTitle", "photoshop:AuthorsPosition", PS, Text),
        metadata_field(
            "IptcCreatorAddress",
            "Iptc4xmpCore:CiAdrExtadr",
            IPTC,
            Contact,
        ),
        metadata_field("IptcCreatorCity", "Iptc4xmpCore:CiAdrCity", IPTC, Contact),
        metadata_field(
            "IptcCreatorRegion",
            "Iptc4xmpCore:CiAdrRegion",
            IPTC,
            Contact,
        ),
        metadata_field(
            "IptcCreatorPostalCode",
            "Iptc4xmpCore:CiAdrPcode",
            IPTC,
            Contact,
        ),
        metadata_field(
            "IptcCreatorCountry",
            "Iptc4xmpCore:CiAdrCtry",
            IPTC,
            Contact,
        ),
        metadata_field("IptcCreatorPhone", "Iptc4xmpCore:CiTelWork", IPTC, Contact),
        metadata_field(
            "IptcCreatorEmail",
            "Iptc4xmpCore:CiEmailWork",
            IPTC,
            Contact,
        ),
        metadata_field(
            "IptcCreatorWebsite",
            "Iptc4xmpCore:CiUrlWork",
            IPTC,
            Contact,
        ),
        metadata_field("IptcDateCreated", "photoshop:DateCreated", PS, Text),
        metadata_field("IptcGenre", "Iptc4xmpCore:IntellectualGenre", IPTC, Text),
        metadata_field("IptcSceneCode", "Iptc4xmpCore:Scene", IPTC, List),
        metadata_field("IptcSublocation", "Iptc4xmpCore:Location", IPTC, Text),
        metadata_field("IptcCity", "photoshop:City", PS, Text),
        metadata_field("IptcState", "photoshop:State", PS, Text),
        metadata_field("IptcCountry", "photoshop:Country", PS, Text),
        metadata_field("IptcCountryCode", "Iptc4xmpCore:CountryCode", IPTC, Text),
        metadata_field("IptcTitle", "dc:title", DC, Array(XmpArray::Alt)),
        metadata_field("IptcJobId", "photoshop:TransmissionReference", PS, Text),
        metadata_field("IptcInstructions", "photoshop:Instructions", PS, Text),
        metadata_field("IptcCreditLine", "photoshop:Credit", PS, Text),
        metadata_field("IptcSource", "photoshop:Source", PS, Text),
        // Empty is Unknown, `True` Copyrighted, `False` Public Domain.
        metadata_field("IptcCopyrightStatus", "xmpRights:Marked", RIGHTS, Text),
        metadata_field(
            "IptcUsageTerms",
            "xmpRights:UsageTerms",
            RIGHTS,
            Array(XmpArray::Alt),
        ),
        metadata_field("IptcCopyrightUrl", "xmpRights:WebStatement", RIGHTS, Text),
    ]
};

/// Reads the items of an XMP array property (`rdf:Bag`, `rdf:Seq` or `rdf:Alt`) such as `dc:subject`.
fn extract_xmp_array(content: &str, property: &str) -> Vec<String> {
    let block = Regex::new(&format!(
        r#"(?s)<{property}(?:\s[^>]*)?>(.*?)</{property}>"#
    ))
    .unwrap();
    let item = Regex::new(r#"(?s)<rdf:li(?:\s[^>]*)?>(.*?)</rdf:li>"#).unwrap();
    block
        .captures(content)
        .and_then(|captures| captures.get(1))
        .map(|bag| {
            item.captures_iter(bag.as_str())
                .filter_map(|captures| captures.get(1))
                .map(|value| unescape_xmp_text(value.as_str()))
                .collect()
        })
        .unwrap_or_default()
}

/// Replaces or adds an XMP array property of kind `array`, or removes it when `items` is empty.
fn set_xmp_array(
    content: &mut String,
    property: &str,
    namespace: Option<&str>,
    array: XmpArray,
    items: &[String],
) {
    let existing = Regex::new(&format!(
        r#"(?s)<{property}(?:\s[^>]*)?>\s*<rdf:(?:Bag|Seq|Alt)(?:\s[^>]*)?>.*?</rdf:(?:Bag|Seq|Alt)>\s*</{property}>"#
    ))
    .unwrap();
    if items.is_empty() {
        *content = existing.replace_all(content, "").to_string();
        return;
    }

    let declaration = namespace
        .and_then(|uri| {
            let prefix = property.split_once(':')?.0;
            Some(format!(" xmlns:{prefix}=\"{uri}\""))
        })
        .unwrap_or_default();
    let element = array.element();
    let item_attributes = if array == XmpArray::Alt {
        r#" xml:lang="x-default""#
    } else {
        ""
    };
    let mut block = format!("<{property}{declaration}>\n    <{element}>\n");
    for item in items {
        block.push_str(&format!(
            "     <rdf:li{item_attributes}>{}</rdf:li>\n",
            escape_xmp_text(item)
        ));
    }
    block.push_str(&format!("    </{element}>\n   </{property}>"));

    if existing.is_match(content) {
        *content = existing.replace(content, NoExpand(&block)).to_string();
    } else if let Some(last_index) = content.rfind("</rdf:Description>") {
        let (start, end) = content.split_at(last_index);
        *content = format!("{} {}\n  {}", start, block, end);
    }
}

/// The non-empty items of an `XmpFieldKind::List` value ("011100; 011200").
fn list_items(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

/// The field's value in `content`, when it has a non-empty one.
fn xmp_metadata_field(content: &str, field: &XmpMetadataField) -> Option<String> {
    // Most photos lack most fields: skip the parsing then.
    if !content.contains(field.property) {
        return None;
    }
    let value = match field.kind {
        XmpFieldKind::Array(_) => extract_xmp_array(content, field.property)
            .into_iter()
            .map(|value| value.trim().to_string())
            .find(|value| !value.is_empty())?,
        XmpFieldKind::List => {
            list_items(&extract_xmp_array(content, field.property).join(";")).join("; ")
        }
        XmpFieldKind::Text | XmpFieldKind::Contact => extract_xmp_text(content, field.property)?
            .trim()
            .to_string(),
    };
    (!value.is_empty()).then_some(value)
}

/// Writes `value` into the field in `content`, or removes the field with `None`.
fn set_xmp_metadata_field(content: &mut String, field: &XmpMetadataField, value: Option<&str>) {
    match field.kind {
        XmpFieldKind::Array(array) => {
            let items: Vec<String> = value.map(str::to_string).into_iter().collect();
            set_xmp_array(
                content,
                field.property,
                Some(field.namespace),
                array,
                &items,
            );
        }
        XmpFieldKind::List => {
            let items = value.map(list_items).unwrap_or_default();
            set_xmp_array(
                content,
                field.property,
                Some(field.namespace),
                XmpArray::Bag,
                &items,
            );
        }
        XmpFieldKind::Text => set_xmp_text(content, field.property, field.namespace, value),
        XmpFieldKind::Contact => set_xmp_contact_field(content, field.property, value),
    }
}

/// Sets (or, with `None`, removes) one field of the creator's contact structure, rebuilt as
/// an element with the fields it already held, whether Lightroom wrote them as attributes or
/// as elements; it is removed once it holds none.
fn set_xmp_contact_field(content: &mut String, property: &str, value: Option<&str>) {
    let fields: Vec<(&str, String)> = XMP_METADATA_FIELDS
        .iter()
        .filter(|field| field.kind == XmpFieldKind::Contact)
        .filter_map(|field| {
            let held = if field.property == property {
                value.map(str::to_string)
            } else {
                extract_xmp_text(content, field.property)
            };
            held.map(|held| held.trim().to_string())
                .filter(|held| !held.is_empty())
                .map(|held| (field.property, held))
        })
        .collect();
    let existing = Regex::new(&format!(
        r#"(?s)\s*<{CREATOR_CONTACT_INFO}(?:\s+[\w:.-]+\s*=\s*"[^"]*")*\s*(?:/>|>.*?</{CREATOR_CONTACT_INFO}>)"#
    ))
    .unwrap();
    *content = existing.replace_all(content, "").to_string();
    if fields.is_empty() {
        return;
    }
    if let Some(last_index) = content.rfind("</rdf:Description>") {
        let mut node = format!(
            " <{CREATOR_CONTACT_INFO} xmlns:Iptc4xmpCore=\"{IPTC_CORE_XMP_NAMESPACE}\" rdf:parseType=\"Resource\">\n"
        );
        for (field, held) in fields {
            node.push_str(&format!(
                "    <{field}>{}</{field}>\n",
                escape_xmp_text(&held)
            ));
        }
        node.push_str(&format!("   </{CREATOR_CONTACT_INFO}>\n"));
        content.insert_str(last_index, &node);
    }
}

/// Whether an EXIF `ImageDescription` is the text a camera puts there for every photo
/// ("OLYMPUS DIGITAL CAMERA", "SONY DSC"), not a caption.
fn is_camera_placeholder_description(description: &str) -> bool {
    let description = description.trim().to_ascii_uppercase();
    description.ends_with("DIGITAL CAMERA")
        || description.ends_with("STILL CAMERA")
        || matches!(description.as_str(), "SONY DSC" | "DCIM" | "DEFAULT")
}

/// Writes the `XMP_METADATA_FIELDS` that `exif` holds (non-empty) into `content`;
/// a field it lacks is left as it is, so a creator only Lightroom wrote stays. A camera's
/// placeholder description never becomes the caption.
fn write_xmp_metadata_fields(content: &mut String, exif: Option<&HashMap<String, String>>) {
    let Some(exif) = exif else {
        return;
    };
    for field in &XMP_METADATA_FIELDS {
        if let Some(value) = exif
            .get(field.key)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .filter(|value| {
                field.key != "ImageDescription" || !is_camera_placeholder_description(value)
            })
        {
            set_xmp_metadata_field(content, field, Some(value));
        }
    }
}

/// Reads the `XMP_METADATA_FIELDS` of `content` into `exif`: each one `exif` lacks,
/// or every one with `force`. Returns whether anything changed.
fn read_xmp_metadata_fields(
    content: &str,
    exif: &mut HashMap<String, String>,
    force: bool,
) -> bool {
    let mut changed = false;
    for field in &XMP_METADATA_FIELDS {
        if let Some(value) = xmp_metadata_field(content, field)
            && (force || !exif.contains_key(field.key))
            && exif.get(field.key) != Some(&value)
        {
            exif.insert(field.key.to_string(), value);
            changed = true;
        }
    }
    changed
}

/// Reads the keywords of an XMP file as stored tags, together with its plain `dc:subject`
/// keywords for `merge_xmp_keyword_tags`.
fn extract_xmp_keyword_tags(content: &str) -> (Vec<String>, Vec<String>) {
    let subject = extract_xmp_array(content, DC_SUBJECT);
    let hierarchical = extract_xmp_array(content, LR_HIERARCHICAL_SUBJECT);
    let origin = if let Some(ai_keywords) = extract_app_xmp_value(content, "AiKeywords") {
        XmpKeywordOrigin::ThisIsRaw {
            ai_keywords: serde_json::from_str(&ai_keywords).unwrap_or_default(),
        }
    } else if content.contains(APP_XMP_NAMESPACE)
        || subject
            .iter()
            .any(|keyword| keyword.starts_with(USER_TAG_PREFIX))
    {
        XmpKeywordOrigin::LegacyThisIsRaw
    } else {
        XmpKeywordOrigin::Other
    };
    let tags = tags_from_xmp_keywords(&subject, &hierarchical, &origin);
    (tags, subject)
}

/// Generated, image-derived data that is regenerated on demand rather than
/// synchronized through XMP.
const LOCAL_ONLY_ADJUSTMENT_KEYS: &[&str] = &[
    crate::relight::RELIGHT_NORMAL_MAP_KEY,
    crate::fog::FOG_DEPTH_MAP_KEY,
    crate::lens_blur::LENS_BLUR_DEPTH_MAP_KEY,
    crate::motion_blur::MOTION_BLUR_DEPTH_MAP_KEY,
];

fn portable_xmp_adjustments(adjustments: &Value) -> Cow<'_, Value> {
    let Some(object) = adjustments.as_object() else {
        return Cow::Borrowed(adjustments);
    };
    if !LOCAL_ONLY_ADJUSTMENT_KEYS
        .iter()
        .any(|key| object.contains_key(*key))
    {
        return Cow::Borrowed(adjustments);
    }

    let mut portable = object.clone();
    for key in LOCAL_ONLY_ADJUSTMENT_KEYS {
        portable.remove(*key);
    }
    Cow::Owned(Value::Object(portable))
}

fn restore_local_only_adjustments(imported: &mut Value, local: &Value) {
    let Some(imported) = imported.as_object_mut() else {
        return;
    };
    for key in LOCAL_ONLY_ADJUSTMENT_KEYS {
        if !imported.contains_key(*key)
            && let Some(value) = local.get(*key)
        {
            imported.insert((*key).to_string(), value.clone());
        }
    }
}

fn extract_app_xmp_value(content: &str, field: &str) -> Option<String> {
    let attribute = Regex::new(&format!(r#"rr:{field}\s*=\s*"([^"]*)""#)).ok()?;
    if let Some(captures) = attribute.captures(content) {
        return captures
            .get(1)
            .map(|value| unescape_xmp_text(value.as_str()));
    }

    let element = Regex::new(&format!(r#"<rr:{field}(?:\s+[^>]*)?>([^<]*)</rr:{field}>"#)).ok()?;
    element
        .captures(content)
        .and_then(|captures| captures.get(1))
        .map(|value| unescape_xmp_text(value.as_str()))
}

fn extract_xmp_stack(content: &str) -> Option<XmpStackMetadata> {
    Some(XmpStackMetadata {
        id: extract_app_xmp_value(content, "StackId")?,
        order: extract_app_xmp_value(content, "StackOrder")?.parse().ok()?,
        is_cover: extract_app_xmp_value(content, "StackCover")? == "true",
        collapsed: extract_app_xmp_value(content, "StackCollapsed")? == "true",
    })
}

fn set_adjustment_value(metadata: &mut ImageMetadata, key: &str, value: Value) -> bool {
    if !metadata.adjustments.is_object() {
        metadata.adjustments = serde_json::json!({});
    }
    let adjustments = metadata.adjustments.as_object_mut().unwrap();
    if adjustments.get(key) == Some(&value) {
        return false;
    }
    adjustments.insert(key.to_string(), value);
    true
}

fn escape_xmp_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Inverse of `escape_xmp_text`; text that is not valid escaped XML is kept as written.
fn unescape_xmp_text(value: &str) -> String {
    quick_xml::escape::unescape(value).map_or_else(|_| value.to_string(), Cow::into_owned)
}

fn set_app_xmp_value(content: &mut String, field: &str, value: Option<&str>) {
    set_xmp_text(content, &format!("rr:{field}"), APP_XMP_NAMESPACE, value);
}

/// Replaces, adds or (with `None`) removes a simple XMP property such as `photoshop:City`,
/// whether it was written as an attribute or an element; a value is written as an element
/// declaring the property's `namespace`.
fn set_xmp_text(content: &mut String, property: &str, namespace: &str, value: Option<&str>) {
    let name = regex::escape(property);
    let attribute = Regex::new(&format!(r#"\s*{name}\s*=\s*"[^"]*""#)).unwrap();
    *content = attribute.replace_all(content, "").to_string();

    let element = Regex::new(&format!(r#"\s*<{name}(?:\s+[^>]*)?>[^<]*</{name}>"#)).unwrap();
    *content = element.replace_all(content, "").to_string();

    if let Some(value) = value
        && let Some(last_index) = content.rfind("</rdf:Description>")
    {
        let prefix = property
            .split_once(':')
            .map_or(property, |(prefix, _)| prefix);
        let node = format!(
            " <{property} xmlns:{prefix}=\"{namespace}\">{}</{property}>\n",
            escape_xmp_text(value)
        );
        content.insert_str(last_index, &node);
    }
}

/// The XMP sidecars an image may have, as they are looked for: the name's (`IMG_1.xmp`, which
/// every photo named `IMG_1` shares), then the image's own (`IMG_1.JPG.xmp`).
fn xmp_sidecar_candidates(image_path: &Path) -> Option<[[PathBuf; 2]; 2]> {
    let filename = image_path.file_name()?.to_string_lossy();
    Some([
        [
            image_path.with_extension("xmp"),
            image_path.with_extension("XMP"),
        ],
        [
            image_path.with_file_name(format!("{filename}.xmp")),
            image_path.with_file_name(format!("{filename}.XMP")),
        ],
    ])
}

/// The image's XMP sidecar. A photo beside a RAW of the same name never gets the RAW's
/// `IMG_1.xmp` (`sidecar_store::owns_stem_xmp`), only its own `IMG_1.JPG.xmp`.
pub fn resolve_xmp_path(image_path: &Path) -> Option<PathBuf> {
    let [stem, own] = xmp_sidecar_candidates(image_path)?;
    let existing = |candidates: [PathBuf; 2]| candidates.into_iter().find(|path| path.is_file());
    existing(stem)
        .filter(|_| crate::sidecar_store::owns_stem_xmp(image_path))
        .or_else(|| existing(own))
}

/// What Read XMP from Folder did: photos read, and how many kept their own edit because the
/// XMP's differing edit was not newer (`apply_xmp_adjustments`).
#[derive(Serialize, Default, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct XmpFolderRead {
    read: usize,
    kept_edits: usize,
}

#[tauri::command]
pub async fn read_xmp_from_folder(
    path: String,
    app_handle: AppHandle,
) -> Result<XmpFolderRead, String> {
    let progress_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&app_handle, move || {
        read_xmp_from_folder_blocking(path, |current, total| {
            let _ = progress_handle.emit(
                "xmp-read-progress",
                serde_json::json!({ "current": current, "total": total }),
            );
        })
    })
    .await
}

fn read_xmp_from_folder_blocking(
    path: String,
    on_progress: impl Fn(usize, usize) + Sync,
) -> Result<XmpFolderRead, String> {
    let folder = Path::new(&path);
    if !folder.is_dir() {
        return Err(format!("Folder does not exist: {}", folder.display()));
    }

    let image_paths: Vec<PathBuf> = WalkDir::new(folder)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file() && is_supported_image_file(entry.path()))
        .map(|entry| entry.into_path())
        .filter(|entry| {
            resolve_xmp_path(entry).is_some() || crate::embedded_xmp::can_embed_xmp(entry)
        })
        .collect();

    let total = image_paths.len();
    let done = AtomicUsize::new(0);
    on_progress(0, total);
    let summary =
        image_paths
            .par_iter()
            .try_fold(XmpFolderRead::default, |mut summary, image_path| {
                let result = read_xmp_into_sidecar(image_path);
                on_progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
                if let Some(edit) = result? {
                    summary.read += 1;
                    summary.kept_edits += usize::from(edit == XmpEdit::Kept { differs: true });
                }
                Ok::<XmpFolderRead, String>(summary)
            });

    summary.try_reduce(XmpFolderRead::default, |left, right| {
        Ok(XmpFolderRead {
            read: left.read + right.read,
            kept_edits: left.kept_edits + right.kept_edits,
        })
    })
}

/// Forced XMP read of one photo into its `.tirdata`; `None` when it has no XMP.
fn read_xmp_into_sidecar(image_path: &Path) -> Result<Option<XmpEdit>, String> {
    let mut edit = None;
    crate::sidecar_store::update(&image_path.to_string_lossy(), None, |metadata| {
        let Some(content) = read_image_xmp(image_path, metadata, true) else {
            return Ok(false);
        };
        edit = Some(apply_xmp(&content, metadata, true).edit);
        Ok(true)
    })?;
    Ok(edit)
}

/// Reads the photo's XMP into its `.tirdata` where a listing or opening the photo may: on first
/// sight (`first_sight`: no readable `.tirdata` yet, `load_sidecar_on_sight`), and its embedded
/// XMP after the image file changed (`embedded_xmp_modified`). Otherwise the `.tirdata` is the
/// source of truth (Plan item 141) and only Read XMP from Folder reads the XMP. Returns the
/// photo's metadata, written when the import changed it. Virtual copies never read the XMP;
/// callers skip them.
fn import_xmp_on_sight(
    image_path: &Path,
    sidecar_path: &Path,
    (metadata, first_sight): (ImageMetadata, bool),
) -> ImageMetadata {
    let due = first_sight
        || embedded_xmp_due(
            image_path,
            resolve_xmp_path(image_path).as_deref(),
            &metadata,
            false,
        )
        .is_some();
    if !due {
        return metadata;
    }
    // `update` itself reads the XMP in for a `.tirdata` it cannot read, so only a missing one
    // is first sight here.
    match crate::sidecar_store::update(&image_path.to_string_lossy(), None, |fresh| {
        Ok(read_xmp_on_sight(image_path, !sidecar_path.exists(), fresh))
    }) {
        Ok(updated) => updated.metadata,
        Err(error) => {
            log::warn!(
                "Could not import the XMP of {}: {error}",
                image_path.display()
            );
            metadata
        }
    }
}

/// What `import_xmp_on_sight` reads, into `metadata` only (nothing is written); returns whether
/// it changed. `first_sight`: the photo has no readable `.tirdata`.
pub(crate) fn read_xmp_on_sight(
    image_path: &Path,
    first_sight: bool,
    metadata: &mut ImageMetadata,
) -> bool {
    if first_sight {
        return sync_metadata_from_xmp(image_path, metadata, false);
    }
    let stamp = metadata.embedded_xmp_modified;
    let sidecar = resolve_xmp_path(image_path);
    let changed = read_embedded_xmp_if_newer(image_path, sidecar.as_deref(), metadata, false)
        .is_some_and(|content| apply_xmp(&content, metadata, false).changed);
    changed || metadata.embedded_xmp_modified != stamp
}

/// Imports an image's XMP into its metadata. The XMP belongs to the physical
/// image, so virtual copies never read it (as in Lightroom Classic); callers
/// skip paths containing `?vc=`.
pub fn sync_metadata_from_xmp(
    source_path: &Path,
    metadata: &mut ImageMetadata,
    force: bool,
) -> bool {
    let previous_stamp = metadata.embedded_xmp_modified;
    let changed = read_image_xmp(source_path, metadata, force)
        .is_some_and(|content| apply_xmp(&content, metadata, force).changed);
    changed || metadata.embedded_xmp_modified != previous_stamp
}

/// An image's XMP: its sidecar, or the packet embedded in a JPEG, TIFF, DNG, or PNG when there is
/// no sidecar or the image changed after it (Lightroom rewrote the file). ThisIsRAW never writes
/// embedded XMP, so unless `force`d it is read only when the image changed since the last read
/// (`embedded_xmp_modified`); otherwise keywords removed here would return on every load.
fn read_image_xmp(source_path: &Path, metadata: &mut ImageMetadata, force: bool) -> Option<String> {
    let sidecar = resolve_xmp_path(source_path);
    read_embedded_xmp_if_newer(source_path, sidecar.as_deref(), metadata, force)
        .or_else(|| fs::read_to_string(sidecar?).ok())
}

/// The image's embedded XMP when it is due (`embedded_xmp_due`); records when it was read.
fn read_embedded_xmp_if_newer(
    source_path: &Path,
    sidecar: Option<&Path>,
    metadata: &mut ImageMetadata,
    force: bool,
) -> Option<String> {
    let modified = embedded_xmp_due(source_path, sidecar, metadata, force)?;
    let content = crate::embedded_xmp::read_embedded_xmp(source_path)?;
    metadata.embedded_xmp_modified = Some(modified);
    Some(content)
}

/// The image's modification time when its embedded XMP is to be read: it can hold one, is no
/// cloud placeholder (reading would download it), is newer than its XMP sidecar `sidecar`, and,
/// unless `force`d, changed since its embedded XMP was last read.
fn embedded_xmp_due(
    source_path: &Path,
    sidecar: Option<&Path>,
    metadata: &ImageMetadata,
    force: bool,
) -> Option<u64> {
    if !crate::embedded_xmp::can_embed_xmp(source_path) || is_cloud_placeholder(source_path) {
        return None;
    }
    let modified = modified_nanos(source_path);
    let stale = sidecar.is_some_and(|path| modified_nanos(path) >= modified)
        || (!force && metadata.embedded_xmp_modified == Some(modified));
    (!stale).then_some(modified)
}

fn apply_xmp(content: &str, metadata: &mut ImageMetadata, force: bool) -> XmpApplied {
    let mut changed = false;
    // Before the rating below is copied into the edit.
    let has_edit = !metadata.adjustments.is_null();

    let xmp_rating = extract_xmp_rating(content).unwrap_or(0);
    if (force || (metadata.rating == 0 && xmp_rating != 0)) && metadata.rating != xmp_rating {
        let rating = xmp_rating;
        metadata.rating = rating;
        if let Some(obj) = metadata.adjustments.as_object_mut() {
            obj.insert("rating".to_string(), serde_json::json!(rating));
        } else {
            metadata.adjustments = serde_json::json!({"rating": rating});
        }
        changed = true;
    }

    let (xmp_tags, xmp_subject) = extract_xmp_keyword_tags(content);
    let xmp_flag = extract_app_xmp_value(content, "Flag");

    let mut current_tags = if force {
        Vec::new()
    } else {
        metadata.tags.clone().unwrap_or_default()
    };
    let original_tags = current_tags.clone();
    let had_no_tags = metadata.tags.is_none();

    merge_xmp_keyword_tags(&mut current_tags, &xmp_subject, &xmp_tags);

    changed |= apply_xmp_label(
        content,
        &mut current_tags,
        metadata,
        &crate::color_labels::current(),
    );

    if let Some(flag) = xmp_flag
        && matches!(
            flag.as_str(),
            "rejected" | "selected" | "deferred" | "unflagged"
        )
    {
        current_tags.retain(|tag| !tag.starts_with(FLAG_TAG_PREFIX));
        if flag != "unflagged" {
            current_tags.push(format!("{FLAG_TAG_PREFIX}{flag}"));
        }
    }

    if current_tags != original_tags
        || (had_no_tags && !current_tags.is_empty())
        || (force && metadata.tags.is_some() && current_tags.is_empty())
    {
        metadata.tags = (!current_tags.is_empty()).then_some(current_tags);
        changed = true;
    }

    let edit = apply_xmp_adjustments(content, metadata, has_edit, force, &mut changed);
    let edit_kept = matches!(edit, XmpEdit::Kept { .. });
    changed |= apply_xmp_snapshots(content, metadata);

    // Only into EXIF already read from the image: a map holding just these would
    // count as read (`has_descriptive_exif`) and hide the camera's EXIF.
    if let Some(exif) = metadata.exif.as_mut() {
        changed |= read_xmp_metadata_fields(content, exif, force);
    }

    if let Some(name) = extract_xmp_preserved_file_name(content)
        && (force || metadata.preserved_file_name.is_none())
        && metadata.preserved_file_name.as_deref() != Some(name.as_str())
    {
        metadata.preserved_file_name = Some(name);
        changed = true;
    }

    // Recorded once at merge time, so the XMP's list only fills a sidecar that has none.
    if metadata.merge_sources.is_empty()
        && let Some(sources) = extract_app_xmp_value(content, "MergeSources")
            .and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok())
            .filter(|sources| !sources.is_empty())
    {
        metadata.merge_sources = sources;
        changed = true;
    }

    let xmp_stack = extract_xmp_stack(content);
    if metadata.xmp_stack != xmp_stack {
        metadata.xmp_stack = xmp_stack;
        changed = true;
    }

    // These mirror the XMP's edit, so a kept edit keeps its own.
    let should_import_auto_geometry = !edit_kept
        && (force
            || metadata
                .adjustments
                .get("transformAutoMode")
                .and_then(Value::as_str)
                .is_none());
    let mut imported_auto_geometry = false;
    let xmp_auto_mode = extract_app_xmp_value(content, "AutoGeometryMode")
        .filter(|mode| matches!(mode.as_str(), "auto" | "level" | "vertical" | "guided"));
    if let Some(mode) = xmp_auto_mode
        && should_import_auto_geometry
    {
        imported_auto_geometry = true;
        changed |= set_adjustment_value(metadata, "transformAutoMode", serde_json::json!(mode));
        let rotate = extract_app_xmp_value(content, "TransformRotate")
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        let vertical = extract_app_xmp_value(content, "TransformVertical")
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        let horizontal = extract_app_xmp_value(content, "TransformHorizontal")
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        changed |= set_adjustment_value(metadata, "transformRotate", serde_json::json!(rotate));
        changed |= set_adjustment_value(metadata, "transformVertical", serde_json::json!(vertical));
        changed |= set_adjustment_value(
            metadata,
            "transformHorizontal",
            serde_json::json!(horizontal),
        );
    } else if force && !edit_kept {
        changed |= set_adjustment_value(metadata, "transformAutoMode", serde_json::Value::Null);
    }

    if let Some(constrain_crop) =
        extract_app_xmp_value(content, "ConstrainCrop").and_then(|value| value.parse::<bool>().ok())
        && !edit_kept
        && (force
            || imported_auto_geometry
            || metadata.adjustments.get("transformConstrainCrop").is_none())
    {
        changed |= set_adjustment_value(
            metadata,
            "transformConstrainCrop",
            serde_json::json!(constrain_crop),
        );
    }

    XmpApplied { changed, edit }
}

/// What `apply_xmp` did.
struct XmpApplied {
    changed: bool,
    edit: XmpEdit,
}

/// What `apply_xmp_adjustments` did with the XMP's ThisIsRAW edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XmpEdit {
    /// The XMP has none, or an unforced read left the photo's own edit alone.
    NotRead,
    Taken,
    /// A forced read kept the photo's own edit; `differs` when the XMP's edit is not the same.
    Kept {
        differs: bool,
    },
}

/// Takes the XMP's ThisIsRAW edit when the photo has none (`has_edit`, as before `apply_xmp`
/// copied the rating into it), or in a forced read when the XMP's
/// edit has changed since ThisIsRAW last wrote or read it (`xmp_adjustments_digest`), so it was
/// edited elsewhere. Otherwise the `.tirdata`'s edit is newer (XMP sync was off when it
/// changed) and is kept; it is kept too when the `.tirdata` records no digest (written before
/// `1.125.4`), since which edit is newer cannot be told. Never loses an edit; a forced read
/// records the digest, so a later change elsewhere is recognised.
fn apply_xmp_adjustments(
    content: &str,
    metadata: &mut ImageMetadata,
    has_edit: bool,
    force: bool,
    changed: &mut bool,
) -> XmpEdit {
    let Some(encoded) = extract_app_xmp_value(content, "Adjustments") else {
        return XmpEdit::NotRead;
    };
    let Some(mut imported) = general_purpose::STANDARD
        .decode(&encoded)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(Value::is_object)
    else {
        return XmpEdit::NotRead;
    };
    let digest = xmp_value_digest(&encoded);
    let known = metadata.xmp_adjustments_digest.as_deref();
    let take = !has_edit || (force && known.is_some_and(|known| known != digest.as_str()));
    if !take && !force {
        return XmpEdit::NotRead;
    }

    let edit = if take {
        restore_local_only_adjustments(&mut imported, &metadata.adjustments);
        if metadata.adjustments != imported {
            metadata.adjustments = imported;
            *changed = true;
        }
        XmpEdit::Taken
    } else {
        XmpEdit::Kept {
            differs: *portable_xmp_adjustments(&metadata.adjustments) != imported,
        }
    };
    if metadata.xmp_adjustments_digest.as_deref() != Some(digest.as_str()) {
        metadata.xmp_adjustments_digest = Some(digest);
        *changed = true;
    }
    edit
}

/// Merges the XMP's snapshots (`rr:Snapshots`) into the photo's when they changed since
/// ThisIsRAW last wrote or read them (`xmp_snapshots_digest`), so snapshots made on another
/// computer appear here and ones deleted here do not come back from an unchanged XMP. Returns
/// whether the metadata changed.
fn apply_xmp_snapshots(content: &str, metadata: &mut ImageMetadata) -> bool {
    let Some(encoded) = extract_app_xmp_value(content, "Snapshots").filter(|_| {
        extract_app_xmp_value(content, "SnapshotsVersion").as_deref()
            == Some(crate::edit_history::SNAPSHOTS_XMP_VERSION)
    }) else {
        return false;
    };
    let digest = xmp_value_digest(&encoded);
    if metadata.xmp_snapshots_digest.as_deref() == Some(digest.as_str()) {
        return false;
    }
    crate::edit_history::merge_snapshots_from_xmp(metadata, &encoded);
    metadata.xmp_snapshots_digest = Some(digest);
    true
}

/// Last modification time in nanoseconds since the epoch, or 0 when unavailable.
pub(crate) fn modified_nanos(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |metadata| metadata_modified_nanos(&metadata))
}

pub(crate) fn metadata_modified_nanos(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos() as u64)
}

/// Replaces `path` with what `fill` writes, through a temporary file in the
/// same folder, so a crash or full disk never leaves a truncated file behind.
/// The result gets the same permissions as a file created with `fs::write`.
pub(crate) fn replace_file_atomically(
    path: &Path,
    fill: impl FnOnce(&mut fs::File) -> std::io::Result<()>,
) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("Could not determine the folder of {}", path.display()))?;
    let builder = tempfile::Builder::new();
    // Temporary files default to owner-only access; the umask still applies.
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::PermissionsExt;
        let mut builder = builder;
        builder.permissions(fs::Permissions::from_mode(0o666));
        builder
    };
    let mut temporary = builder.tempfile_in(parent).map_err(|error| {
        format!(
            "Could not create a temporary file in {}: {error}",
            parent.display()
        )
    })?;
    let file = temporary.as_file_mut();
    fill(file).and_then(|()| file.flush()).map_err(|error| {
        format!(
            "Could not write a temporary file for {}: {error}",
            path.display()
        )
    })?;
    temporary
        .persist(path)
        .map_err(|error| format!("Could not replace {}: {}", path.display(), error.error))?;
    Ok(())
}

pub(crate) fn write_file_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    replace_file_atomically(path, |file| file.write_all(bytes))
}

/// Replaces a `.tirdata` sidecar or an XMP file atomically, so a crash or full disk
/// mid-write cannot truncate it. Failures are logged; callers decide whether to report them.
/// A written sidecar's photo is brought up to date in the library index. Write a photo's
/// sidecar and XMP only under its lock (`sidecar_store`).
pub(crate) fn write_metadata_file(path: &Path, contents: &str) -> Result<(), String> {
    write_file_atomically(path, contents.as_bytes()).inspect_err(|error| log::warn!("{error}"))?;
    crate::keyword_index::note_sidecar_written(path);
    Ok(())
}

pub(crate) fn copy_file_atomically(source: &Path, destination: &Path) -> Result<(), String> {
    replace_file_atomically(destination, |file| {
        std::io::copy(&mut fs::File::open(source)?, file).map(|_| ())
    })
}

/// Digest of a ThisIsRAW value in an XMP (`rr:Adjustments`, `rr:Snapshots`), as written.
fn xmp_value_digest(encoded: &str) -> String {
    blake3::hash(encoded.as_bytes()).to_hex().to_string()
}

/// The digests of the edit and snapshots `sync_metadata_to_xmp` wrote (`xmp_value_digest`);
/// `snapshots` is `None` when the photo has none. `label` is the `xmp:Label` text written,
/// `None` for no label.
pub struct XmpDigests {
    pub adjustments: String,
    pub snapshots: Option<String>,
    pub label: Option<String>,
}

/// Writes an image's metadata to its XMP and returns the digests of the edit and snapshots
/// written, or `None` when no XMP was written. Only through `sidecar_store::update`, which
/// records them in the `.tirdata` and writes only the XMP the photo owns; a virtual copy never
/// writes the physical image's XMP.
pub fn sync_metadata_to_xmp(
    source_path: &Path,
    metadata: &ImageMetadata,
    create_if_missing: bool,
) -> Option<XmpDigests> {
    let xmp_path = source_path.with_extension("xmp");
    let xmp_path_upper = source_path.with_extension("XMP");

    let mut actual_xmp = if xmp_path.exists() {
        Some(xmp_path.clone())
    } else if xmp_path_upper.exists() {
        Some(xmp_path_upper.clone())
    } else {
        None
    };

    if actual_xmp.is_none() {
        if !create_if_missing {
            return None;
        }
        let skeleton = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="ThisIsRAW">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:dc="http://purl.org/dc/elements/1.1/">
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;
        if write_metadata_file(&xmp_path, skeleton).is_err() {
            return None;
        }
        actual_xmp = Some(xmp_path);
    }

    if let Some(xmp_file) = actual_xmp
        && let Ok(mut content) = fs::read_to_string(&xmp_file)
    {
        let rating_str = metadata.rating.to_string();
        let re_rating_attr = Regex::new(r#"xmp:Rating\s*=\s*"[^"]*""#).unwrap();
        let re_rating_tag = Regex::new(r#"<xmp:Rating\s*>[^<]*</xmp:Rating>"#).unwrap();

        if re_rating_attr.is_match(&content) {
            content = re_rating_attr
                .replace(&content, format!("xmp:Rating=\"{}\"", rating_str))
                .to_string();
        } else if re_rating_tag.is_match(&content) {
            content = re_rating_tag
                .replace(&content, format!("<xmp:Rating>{}</xmp:Rating>", rating_str))
                .to_string();
        } else if let Some(last_index) = content.rfind("</rdf:Description>") {
            let (start, end) = content.split_at(last_index);
            content = format!("{} <xmp:Rating>{}</xmp:Rating>\n{}", start, rating_str, end);
        }

        let current_tags = metadata.tags.clone().unwrap_or_default();
        let stored_label = crate::color_labels::stored_label(Some(&current_tags));
        let label = stored_label.map(|stored| crate::color_labels::current().xmp_text(stored));
        // The slot travels in the ThisIsRAW payload, so TIR reads its own label back whatever
        // set named it (decision 1); a Custom label has none.
        set_app_xmp_value(
            &mut content,
            "Label",
            stored_label.and_then(crate::color_labels::slot_of),
        );
        let mut flag = None;
        let mut normal_tags = Vec::new();

        for t in current_tags.iter() {
            if let Some(value) = t.strip_prefix(FLAG_TAG_PREFIX) {
                flag = Some(value.to_string());
            } else if !t.starts_with(COLOR_TAG_PREFIX) {
                normal_tags.push(t.clone());
            }
        }

        if let Some(lbl) = &label {
            let lbl = escape_xmp_text(lbl);
            let re_label_attr = Regex::new(r#"xmp:Label\s*=\s*"[^"]*""#).unwrap();
            let re_label_tag = Regex::new(r#"<xmp:Label\s*>[^<]*</xmp:Label>"#).unwrap();

            if re_label_attr.is_match(&content) {
                content = re_label_attr
                    .replace(&content, NoExpand(&format!("xmp:Label=\"{}\"", lbl)))
                    .to_string();
            } else if re_label_tag.is_match(&content) {
                content = re_label_tag
                    .replace(
                        &content,
                        NoExpand(&format!("<xmp:Label>{}</xmp:Label>", lbl)),
                    )
                    .to_string();
            } else if let Some(last_index) = content.rfind("</rdf:Description>") {
                let (start, end) = content.split_at(last_index);
                content = format!("{} <xmp:Label>{}</xmp:Label>\n{}", start, lbl, end);
            }
        } else {
            let re_label_attr = Regex::new(r#"\s*xmp:Label\s*=\s*"[^"]*""#).unwrap();
            let re_label_tag = Regex::new(r#"\s*<xmp:Label\s*>[^<]*</xmp:Label>"#).unwrap();
            content = re_label_attr.replace_all(&content, "").to_string();
            content = re_label_tag.replace_all(&content, "").to_string();
        }

        let adjustments_json = serde_json::to_vec(&portable_xmp_adjustments(&metadata.adjustments))
            .unwrap_or_default();
        let encoded_adjustments = general_purpose::STANDARD.encode(adjustments_json);
        let digest = xmp_value_digest(&encoded_adjustments);
        set_app_xmp_value(&mut content, "AdjustmentsVersion", Some("1"));
        set_app_xmp_value(&mut content, "Adjustments", Some(&encoded_adjustments));

        let encoded_snapshots =
            crate::edit_history::encode_snapshots_for_xmp(metadata, LOCAL_ONLY_ADJUSTMENT_KEYS);
        let snapshots_digest = encoded_snapshots.as_deref().map(xmp_value_digest);
        set_app_xmp_value(
            &mut content,
            "SnapshotsVersion",
            encoded_snapshots
                .is_some()
                .then_some(crate::edit_history::SNAPSHOTS_XMP_VERSION),
        );
        set_app_xmp_value(&mut content, "Snapshots", encoded_snapshots.as_deref());

        set_app_xmp_value(
            &mut content,
            "Flag",
            Some(flag.as_deref().unwrap_or("unflagged")),
        );

        if let Some(stack) = &metadata.xmp_stack {
            set_app_xmp_value(&mut content, "StackId", Some(&stack.id));
            set_app_xmp_value(&mut content, "StackOrder", Some(&stack.order.to_string()));
            set_app_xmp_value(
                &mut content,
                "StackCover",
                Some(if stack.is_cover { "true" } else { "false" }),
            );
            set_app_xmp_value(
                &mut content,
                "StackCollapsed",
                Some(if stack.collapsed { "true" } else { "false" }),
            );
        } else {
            set_app_xmp_value(&mut content, "StackId", None);
            set_app_xmp_value(&mut content, "StackOrder", None);
            set_app_xmp_value(&mut content, "StackCover", None);
            set_app_xmp_value(&mut content, "StackCollapsed", None);
        }

        let merge_sources = (!metadata.merge_sources.is_empty())
            .then(|| serde_json::to_string(&metadata.merge_sources).unwrap_or_default());
        set_app_xmp_value(&mut content, "MergeSources", merge_sources.as_deref());

        let auto_mode = metadata
            .adjustments
            .get("transformAutoMode")
            .and_then(Value::as_str)
            .filter(|mode| matches!(*mode, "auto" | "level" | "vertical" | "guided"));
        set_app_xmp_value(&mut content, "AutoGeometryMode", auto_mode);
        if auto_mode.is_some() {
            let rotate = metadata
                .adjustments
                .get("transformRotate")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .to_string();
            let vertical = metadata
                .adjustments
                .get("transformVertical")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .to_string();
            let horizontal = metadata
                .adjustments
                .get("transformHorizontal")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .to_string();
            set_app_xmp_value(&mut content, "TransformRotate", Some(&rotate));
            set_app_xmp_value(&mut content, "TransformVertical", Some(&vertical));
            set_app_xmp_value(&mut content, "TransformHorizontal", Some(&horizontal));
        } else {
            set_app_xmp_value(&mut content, "TransformRotate", None);
            set_app_xmp_value(&mut content, "TransformVertical", None);
            set_app_xmp_value(&mut content, "TransformHorizontal", None);
        }

        let constrain_crop = metadata
            .adjustments
            .get("transformConstrainCrop")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            .to_string();
        set_app_xmp_value(&mut content, "ConstrainCrop", Some(&constrain_crop));

        let keywords = XmpKeywords::from_tags(&normal_tags);
        set_xmp_array(
            &mut content,
            DC_SUBJECT,
            None,
            XmpArray::Bag,
            &keywords.subject,
        );
        set_xmp_array(
            &mut content,
            LR_HIERARCHICAL_SUBJECT,
            Some(LIGHTROOM_XMP_NAMESPACE),
            XmpArray::Bag,
            &keywords.hierarchical,
        );
        write_xmp_metadata_fields(&mut content, metadata.exif.as_ref());
        let ai_keywords = serde_json::to_string(&keywords.ai).unwrap_or_default();
        set_app_xmp_value(&mut content, "AiKeywords", Some(&ai_keywords));

        if let Some(name) = &metadata.preserved_file_name {
            add_xmp_preserved_file_name(&mut content, name);
        }

        write_metadata_file(&xmp_file, &content)
            .ok()
            .map(|()| XmpDigests {
                adjustments: digest,
                snapshots: snapshots_digest,
                label,
            })
    } else {
        None
    }
}
