//! Publish albums (Plan item 77, like Lightroom Classic's publish services):
//! an album bound to a destination folder and export settings. One record per
//! album, `albums/publish/<album id>.json`, remembers which file the app wrote
//! for each photo and the fingerprint it was written from, so Publish writes
//! only new and changed photos and removes the files of photos that left the
//! album. The destination is never listed: the record is the only source of
//! truth (owner 2026-12-08), and Republish All writes every photo again.
//!
//! A destination is a folder (phase 1) or an SFTP server's folder (phase 2,
//! `sftp.rs`): an SFTP album renders into a temporary folder and uploads
//! from there; the record works the same for both.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use zeroize::Zeroizing;

use crate::AppState;
use crate::blocking_command::run_blocking;
use crate::exif_processing::load_sidecar;
use crate::export_processing::{
    ExportAdjustmentsMode, ExportDestination, ExportOutcome, ExportSettings, ExportTargets,
    ExportTaskGuard, ensure_destination_folder, export_images_impl, planned_output_paths,
};
use crate::file_management::{
    album_images, albums_dir, metadata_modified_nanos, parse_virtual_path, write_file_atomically,
};
use crate::sftp::{self, SftpConnection, SftpProblem};
use crate::tone_mapping::edit_only;

/// Version 2 marks a record with an SFTP destination, so an older build
/// refuses it instead of writing to its `destination` as a folder. Folder
/// records keep version 1.
const RECORD_VERSION: u32 = 2;
const FOLDER_RECORD_VERSION: u32 = 1;
/// The root an SFTP album's file names are planned against (nothing is
/// written there: planning reads no disk).
const SFTP_PLANNING_ROOT: &str = "sftp";
/// Changes when what a fingerprint covers changes, so every photo is written
/// once more rather than kept from a fingerprint of another meaning.
const FINGERPRINT_VERSION: u8 = 1;
const PUBLISH_FOLDER: &str = "publish";

/// Where and how an album publishes. Publish always renders (owner
/// 2026-12-08): the format Original is a one-off export only.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PublishSettings {
    /// The destination folder; for SFTP `sftp://<server id>/<folder>`,
    /// which names the destination (a new one starts with nothing published).
    pub destination: String,
    pub export_settings: ExportSettings,
    pub output_format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sftp: Option<SftpDestination>,
}

/// A folder on a saved SFTP server (`sftp.rs`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SftpDestination {
    pub server_id: String,
    pub folder: String,
}

impl PublishSettings {
    /// Where the album's file names are planned: the folder itself, or a
    /// stand-in for an SFTP folder.
    fn planning_root(&self) -> &Path {
        match self.sftp {
            Some(_) => Path::new(SFTP_PLANNING_ROOT),
            None => Path::new(&self.destination),
        }
    }
}

/// Why a publish command failed: a message, or an SFTP connection problem
/// the UI resolves with the user (an unknown host, a password).
#[derive(Serialize, Debug)]
#[serde(untagged)]
pub enum PublishError {
    Message(String),
    Sftp(SftpProblem),
}

impl From<String> for PublishError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<SftpProblem> for PublishError {
    fn from(problem: SftpProblem) -> Self {
        Self::Sftp(problem)
    }
}

/// One photo as last published.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct PublishedPhoto {
    /// The written file, relative to the destination, `/`-separated.
    file: String,
    fingerprint: String,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct PublishRecord {
    version: u32,
    settings: PublishSettings,
    /// Keyed by album photo path (virtual copies as `?vc=` paths).
    #[serde(default)]
    photos: BTreeMap<String, PublishedPhoto>,
    /// Files the app published that no photo uses any more and the user has
    /// not let it delete yet: offered for deletion again on every Publish.
    #[serde(default)]
    stale_files: BTreeSet<String>,
    /// The photos a Publish would write (new and changed) when the album was
    /// last compared, kept current for saved edits and added photos, so the
    /// album list shows their count without reading any photo (owner
    /// 2026-12-11). `None` until first compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    waiting: Option<BTreeSet<String>>,
}

impl PublishRecord {
    /// Every file the app published to the destination and has not deleted.
    fn published_files(&self) -> BTreeSet<&str> {
        self.photos
            .values()
            .map(|photo| photo.file.as_str())
            .chain(self.stale_files.iter().map(String::as_str))
            .collect()
    }
}

/// What a Publish would do. Photos are album paths; files are relative to the
/// destination.
#[derive(Serialize, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublishPlan {
    new: Vec<String>,
    changed: Vec<String>,
    unchanged: usize,
    /// Files the app published that no photo needs any more (removed from
    /// the album, or renamed); deleted only after the user confirms.
    to_delete: Vec<String>,
    /// Files in the way of a new or changed photo that the app did not
    /// publish: never replaced without asking.
    conflicts: Vec<String>,
    /// Photos whose original is gone: not written, their files kept.
    missing: Vec<String>,
}

/// A photo of the album as it would be published now.
struct PhotoState {
    path: String,
    file: String,
    /// `None`: the original is missing.
    fingerprint: Option<String>,
}

/// An album compared with its record, ready to publish.
struct Prepared {
    record_path: PathBuf,
    settings: PublishSettings,
    photos: Vec<PhotoState>,
    plan: PublishPlan,
}

/// Sent when a Publish has updated its record, after the export's own events.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AlbumPublished {
    album_id: String,
    written: usize,
    deleted: usize,
    error: Option<String>,
}

/// Serializes every read-modify-write of the publish records.
static RECORDS_LOCK: Mutex<()> = Mutex::new(());

fn lock_records() -> std::sync::MutexGuard<'static, ()> {
    RECORDS_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn record_path(app_handle: &AppHandle, album_id: &str) -> Result<PathBuf, String> {
    let is_safe_id = !album_id.is_empty()
        && album_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !is_safe_id {
        return Err(format!("Not an album id: {album_id}"));
    }
    Ok(albums_dir(app_handle)?
        .join(PUBLISH_FOLDER)
        .join(format!("{album_id}.json")))
}

/// Every album's publish record file.
fn record_files(app_handle: &AppHandle) -> Result<Vec<PathBuf>, String> {
    Ok(record_files_in(&albums_dir(app_handle)?))
}

/// The publish record files of the library whose `albums` folder this is.
fn record_files_in(albums_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(albums_dir.join(PUBLISH_FOLDER)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect()
}

fn read_record(path: &Path) -> Result<Option<PublishRecord>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let record: PublishRecord = serde_json::from_str(&content)
        .map_err(|e| format!("Could not read the album's publish record: {e}"))?;
    if record.version > RECORD_VERSION {
        return Err("This album was published by a newer version of ThisIsRAW".to_string());
    }
    Ok(Some(record))
}

fn read_existing_record(path: &Path) -> Result<PublishRecord, String> {
    read_record(path)?.ok_or_else(|| "This album is not set up to publish".to_string())
}

fn write_record(path: &Path, record: &PublishRecord) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(record).map_err(|e| e.to_string())?;
    write_file_atomically(path, json.as_bytes())
}

/// Digest of everything album-wide that shapes the written files.
fn settings_digest(settings: &PublishSettings) -> Result<blake3::Hash, String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&serde_json::to_vec(&settings.export_settings).map_err(|e| e.to_string())?);
    hasher.update(settings.output_format.as_bytes());
    Ok(hasher.finalize())
}

/// What a photo's published file is made from: the album's settings, the
/// original file (size and modified time, so it is never read) and the edit
/// without library metadata. `None` when the original is missing.
fn photo_fingerprint(path: &str, settings_digest: &blake3::Hash) -> Option<String> {
    let (source, sidecar) = parse_virtual_path(path);
    let metadata = fs::metadata(&source).ok()?;
    let edit = edit_only(load_sidecar(&sidecar).adjustments);
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[FINGERPRINT_VERSION]);
    hasher.update(settings_digest.as_bytes());
    hasher.update(&metadata.len().to_le_bytes());
    hasher.update(&metadata_modified_nanos(&metadata).to_le_bytes());
    hasher.update(edit.to_string().as_bytes());
    Some(hasher.finalize().to_hex().to_string())
}

/// Gives every photo its own file: a name an earlier photo already takes
/// gets `_2`, `_3`, … In album order and without reading the destination, so
/// the same album always gets the same names.
fn unique_files(files: Vec<String>) -> Vec<String> {
    let mut claimed = HashSet::new();
    files
        .into_iter()
        .map(|file| {
            let name_start = file.rfind('/').map_or(0, |slash| slash + 1);
            let (stem, extension) = match file[name_start..].rfind('.') {
                Some(dot) if dot > 0 => file.split_at(name_start + dot),
                _ => (file.as_str(), ""),
            };
            (1_u64..)
                .map(|counter| match counter {
                    1 => file.clone(),
                    _ => format!("{stem}_{counter}{extension}"),
                })
                // Case-insensitive, as on macOS and Windows disks.
                .find(|candidate| claimed.insert(candidate.to_lowercase()))
                .expect("an unbounded counter always finds a free name")
        })
        .collect()
}

/// Each album photo's file, relative to the destination, named as export
/// names it.
fn planned_files(
    photos: &[String],
    settings: &PublishSettings,
    base_origin_folders: &[String],
) -> Result<Vec<String>, String> {
    let destination = settings.planning_root();
    let planned = planned_output_paths(
        photos,
        &ExportDestination {
            output_folder_or_file: destination,
            is_explicit_file_path: false,
            base_origin_folders,
            export_settings: &settings.export_settings,
            output_format: Some(&settings.output_format),
        },
    );
    let files = planned
        .iter()
        .map(|path| {
            let relative = path
                .strip_prefix(destination)
                .map_err(|_| format!("Not inside the destination: {}", path.display()))?;
            Ok(relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(unique_files(files))
}

/// Compares the album as it is now with its record. `republish_all` counts
/// every photo with an original as changed; `is_in_way` says whether a file
/// the app did not publish already exists at the destination.
fn plan(
    photos: &[PhotoState],
    record: &PublishRecord,
    republish_all: bool,
    is_in_way: impl Fn(&str) -> bool,
) -> PublishPlan {
    let ours = record.published_files();
    let mut kept: HashSet<&str> = HashSet::new();
    let mut result = PublishPlan::default();

    for photo in photos {
        let recorded = record.photos.get(&photo.path);
        let Some(fingerprint) = &photo.fingerprint else {
            kept.extend(recorded.map(|recorded| recorded.file.as_str()));
            result.missing.push(photo.path.clone());
            continue;
        };
        kept.insert(&photo.file);
        let list = match recorded {
            None => &mut result.new,
            Some(recorded)
                if republish_all
                    || recorded.file != photo.file
                    || recorded.fingerprint != *fingerprint =>
            {
                &mut result.changed
            }
            Some(_) => {
                result.unchanged += 1;
                continue;
            }
        };
        list.push(photo.path.clone());
        if !ours.contains(photo.file.as_str()) && is_in_way(&photo.file) {
            result.conflicts.push(photo.file.clone());
        }
    }

    result.to_delete = ours
        .into_iter()
        .filter(|file| !kept.contains(file))
        .map(str::to_string)
        .collect();
    result
}

/// The photos a Publish would write now: the plan's new and changed photos.
fn waiting_photos(photos: &[PhotoState], record: &PublishRecord) -> BTreeSet<String> {
    let plan = plan(photos, record, false, |_| false);
    plan.new.into_iter().chain(plan.changed).collect()
}

/// Whether a photo whose edit was saved now waits to be published, as `plan`
/// would say, except that its file name is checked only when the album is
/// compared. `fingerprint`: `None` when the original is missing.
fn edited_photo_waits(recorded: Option<&PublishedPhoto>, fingerprint: Option<&str>) -> bool {
    match (recorded, fingerprint) {
        (_, None) => false,
        (None, Some(_)) => true,
        (Some(recorded), Some(fingerprint)) => recorded.fingerprint != fingerprint,
    }
}

/// Mark as Up-to-Date (LrC): records the current fingerprint of the changed
/// photos among `paths`, so Publish no longer writes them; nothing is
/// written. Only photos already published under the file name they would
/// get now: a new photo was never written, and a renamed photo's file is not
/// where the record would then say. Returns how many were marked.
fn mark_up_to_date(
    record: &mut PublishRecord,
    photos: &[PhotoState],
    paths: &HashSet<&str>,
) -> usize {
    let mut marked = 0;
    for photo in photos
        .iter()
        .filter(|photo| paths.contains(photo.path.as_str()))
    {
        let (Some(fingerprint), Some(recorded)) =
            (&photo.fingerprint, record.photos.get_mut(&photo.path))
        else {
            continue;
        };
        if recorded.file == photo.file && recorded.fingerprint != *fingerprint {
            recorded.fingerprint = fingerprint.clone();
            marked += 1;
        }
    }
    marked
}

/// Moves a record's entries to the photos' new paths. All moved entries are
/// taken out before any is put back, so photos that swap paths keep their
/// own files. Returns whether anything moved.
fn follow_moves(
    photos: &mut BTreeMap<String, PublishedPhoto>,
    moved: impl Fn(&str) -> Option<String>,
) -> bool {
    let moves: Vec<(String, String)> = photos
        .keys()
        .filter_map(|path| moved(path).map(|new_path| (path.clone(), new_path)))
        .collect();
    let taken: Vec<(String, PublishedPhoto)> = moves
        .into_iter()
        .filter_map(|(path, new_path)| photos.remove(&path).map(|photo| (new_path, photo)))
        .collect();
    let any_moved = !taken.is_empty();
    photos.extend(taken);
    any_moved
}

/// Keeps every album's publish record on its photos when they are renamed or
/// moved, as the albums themselves follow them (`sync_album_path_changes`),
/// so a moved photo is not published again unless its file name changes.
pub(crate) fn follow_moved_photos(app_handle: &AppHandle, moved: impl Fn(&str) -> Option<String>) {
    let Ok(record_files) = record_files(app_handle) else {
        return;
    };
    let _guard = lock_records();
    for path in record_files {
        let result = read_record(&path).and_then(|record| {
            let Some(mut record) = record else {
                return Ok(());
            };
            if follow_moves(&mut record.photos, &moved) {
                write_record(&path, &record)
            } else {
                Ok(())
            }
        });
        if let Err(error) = result {
            log::warn!("Could not update {}: {error}", path.display());
        }
    }
}

/// Updates one album's remembered waiting photos (`PublishRecord::waiting`)
/// with `update`, which says whether it changed anything. A record not yet
/// compared is left alone: its count shows once the album is opened.
fn update_waiting(
    path: &Path,
    update: impl FnOnce(&PublishRecord, &mut BTreeSet<String>) -> Result<bool, String>,
) {
    let _guard = lock_records();
    let result = read_record(path).and_then(|record| {
        let Some(mut record) = record else {
            return Ok(());
        };
        let Some(mut waiting) = record.waiting.take() else {
            return Ok(());
        };
        let changed = update(&record, &mut waiting)?;
        record.waiting = Some(waiting);
        if changed {
            write_record(path, &record)
        } else {
            Ok(())
        }
    });
    if let Err(error) = result {
        log::warn!("Could not update {}: {error}", path.display());
    }
}

/// Keeps every published album's remembered waiting photos current after
/// edits were saved, checking only the edited photos (the album file is read
/// before the records are locked, as everywhere).
pub(crate) fn note_edited_photos(app_handle: &AppHandle, edited: &[String]) {
    let Ok(record_files) = record_files(app_handle) else {
        return;
    };
    let edited: HashSet<&str> = edited.iter().map(String::as_str).collect();
    for path in record_files {
        let Some(album_id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let Ok(Some(album)) = album_images(app_handle, album_id) else {
            continue;
        };
        let photos: Vec<String> = album
            .into_iter()
            .filter(|photo| edited.contains(photo.as_str()))
            .collect();
        if photos.is_empty() {
            continue;
        }
        update_waiting(&path, |record, waiting| {
            let digest = settings_digest(&record.settings)?;
            let mut changed = false;
            for photo in photos {
                let fingerprint = photo_fingerprint(&photo, &digest);
                changed |= if edited_photo_waits(record.photos.get(&photo), fingerprint.as_deref())
                {
                    waiting.insert(photo)
                } else {
                    waiting.remove(&photo)
                };
            }
            Ok(changed)
        });
    }
}

/// Counts photos just added to a published album as waiting, unless the
/// album already published them. Nothing is read: a missing original is
/// found when the album is opened.
pub(crate) fn note_added_photos(app_handle: &AppHandle, album_id: &str, added: &[String]) {
    let Ok(path) = record_path(app_handle, album_id) else {
        return;
    };
    update_waiting(&path, |record, waiting| {
        let mut changed = false;
        for photo in added
            .iter()
            .filter(|photo| !record.photos.contains_key(*photo))
        {
            changed |= waiting.insert(photo.clone());
        }
        Ok(changed)
    });
}

/// Remembers a compared album's waiting photos, if its record still has the
/// settings the photos were compared with.
fn remember_waiting(
    record_path: &Path,
    settings: &PublishSettings,
    photos: &[PhotoState],
) -> Result<(), String> {
    let _guard = lock_records();
    let Some(mut record) = read_record(record_path)? else {
        return Ok(());
    };
    if record.settings.destination != settings.destination
        || settings_digest(&record.settings)? != settings_digest(settings)?
    {
        return Ok(());
    }
    let waiting = Some(waiting_photos(photos, &record));
    if record.waiting == waiting {
        return Ok(());
    }
    record.waiting = waiting;
    write_record(record_path, &record)
}

/// The record after a Publish: the photos written take their new files, the
/// photos no longer in the album are forgotten, and every published file no
/// photo uses that was not deleted stays listed for deletion.
fn update_record(
    record: &mut PublishRecord,
    album: &HashSet<&str>,
    written: Vec<(String, PublishedPhoto)>,
    deleted: &HashSet<String>,
) {
    let before: BTreeSet<String> = record
        .published_files()
        .into_iter()
        .map(str::to_string)
        .collect();
    record.photos.extend(written);
    record
        .photos
        .retain(|path, _| album.contains(path.as_str()));
    let used: HashSet<&str> = record
        .photos
        .values()
        .map(|photo| photo.file.as_str())
        .collect();
    record.stale_files = before
        .into_iter()
        .filter(|file| !used.contains(file.as_str()) && !deleted.contains(file))
        .collect();
}

/// Deletes one published file, and then its folders inside the destination
/// that are left empty. A file already gone counts as deleted.
fn delete_published_file(destination: &Path, file: &str) -> Result<(), String> {
    let relative = Path::new(file);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(format!("Not a published file: {file}"));
    }
    let path = destination.join(relative);
    match fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("Could not delete '{}': {e}", path.display()));
        }
        _ => {}
    }
    let mut folder = path.parent();
    while let Some(dir) = folder.filter(|dir| *dir != destination && dir.starts_with(destination)) {
        // Fails, and stops, at the first folder that still holds anything.
        if fs::remove_dir(dir).is_err() {
            break;
        }
        folder = dir.parent();
    }
    Ok(())
}

/// An album with its record and each photo's file and fingerprint, not yet
/// compared with the destination.
struct Loaded {
    record_path: PathBuf,
    record: PublishRecord,
    photos: Vec<PhotoState>,
}

fn load(
    app_handle: &AppHandle,
    album_id: &str,
    base_origin_folders: &[String],
) -> Result<Loaded, String> {
    let record_path = record_path(app_handle, album_id)?;
    let record = {
        let _guard = lock_records();
        read_existing_record(&record_path)?
    };
    let album = album_images(app_handle, album_id)?
        .ok_or_else(|| "The album no longer exists".to_string())?;
    let digest = settings_digest(&record.settings)?;
    let files = planned_files(&album, &record.settings, base_origin_folders)?;
    let photos: Vec<PhotoState> = album
        .into_par_iter()
        .zip(files)
        .map(|(path, file)| PhotoState {
            fingerprint: photo_fingerprint(&path, &digest),
            path,
            file,
        })
        .collect();
    Ok(Loaded {
        record_path,
        record,
        photos,
    })
}

impl Loaded {
    /// The files of photos that can be written and that the app did not
    /// publish: the only ones that can be in the way.
    fn unowned_files(&self) -> Vec<String> {
        let ours = self.record.published_files();
        self.photos
            .iter()
            .filter(|photo| photo.fingerprint.is_some() && !ours.contains(photo.file.as_str()))
            .map(|photo| photo.file.clone())
            .collect()
    }

    fn compare(self, republish_all: bool, in_way: &HashSet<String>) -> Prepared {
        let plan = plan(&self.photos, &self.record, republish_all, |file| {
            in_way.contains(file)
        });
        Prepared {
            record_path: self.record_path,
            settings: self.record.settings,
            photos: self.photos,
            plan,
        }
    }
}

/// How to reach an SFTP album's server: a password or passphrase the user
/// just typed (remembered with `remember`), or none to use a remembered one.
struct SftpAccess {
    secret: Option<sftp::Secret>,
    remember: bool,
}

/// Loads an album and compares it with its destination. A folder is checked
/// on disk; an SFTP folder only when `sftp_access` is given, over the
/// connection that is returned for the publish itself (without it, nothing
/// counts as in the way: enough for the panel's summary).
async fn prepare(
    app_handle: &AppHandle,
    album_id: &str,
    base_origin_folders: &[String],
    republish_all: bool,
    sftp_access: Option<SftpAccess>,
) -> Result<(Prepared, Option<SftpConnection>), PublishError> {
    let (loaded, mut in_way) = {
        let (app_handle, album_id) = (app_handle.clone(), album_id.to_string());
        let base_origin_folders = base_origin_folders.to_vec();
        run_blocking(move || {
            let loaded = load(&app_handle, &album_id, &base_origin_folders)?;
            let in_way: HashSet<String> = match loaded.record.settings.sftp {
                Some(_) => HashSet::new(),
                None => {
                    let destination = Path::new(&loaded.record.settings.destination);
                    loaded
                        .unowned_files()
                        .into_iter()
                        .filter(|file| destination.join(file).exists())
                        .collect()
                }
            };
            Ok((loaded, in_way))
        })
        .await?
    };
    let connection = match (&loaded.record.settings.sftp, sftp_access) {
        (Some(destination), Some(access)) => {
            let server = {
                let (app_handle, server_id) = (app_handle.clone(), destination.server_id.clone());
                run_blocking(move || sftp::find_server(&app_handle, &server_id)).await?
            };
            let connection = sftp::connect(
                app_handle,
                &server,
                &destination.folder,
                access.secret,
                access.remember,
            )
            .await?;
            for file in loaded.unowned_files() {
                if connection.exists(&file).await? {
                    in_way.insert(file);
                }
            }
            Some(connection)
        }
        _ => None,
    };
    Ok((loaded.compare(republish_all, &in_way), connection))
}

/// Records what a Publish wrote (album photo paths) and deleted (files).
fn finish_publish(
    prepared: &Prepared,
    completed: &HashSet<String>,
    deleted: &HashSet<String>,
) -> Result<(), String> {
    let _guard = lock_records();
    let mut record = read_existing_record(&prepared.record_path)?;
    if record.settings.destination != prepared.settings.destination {
        return Err("The album's destination changed while it was publishing".to_string());
    }
    let written = prepared
        .photos
        .iter()
        .filter(|photo| completed.contains(&photo.path))
        .filter_map(|photo| {
            Some((
                photo.path.clone(),
                PublishedPhoto {
                    file: photo.file.clone(),
                    fingerprint: photo.fingerprint.clone()?,
                },
            ))
        })
        .collect();
    let album: HashSet<&str> = prepared
        .photos
        .iter()
        .map(|photo| photo.path.as_str())
        .collect();
    update_record(&mut record, &album, written, deleted);
    record.waiting = Some(waiting_photos(&prepared.photos, &record));
    write_record(&prepared.record_path, &record)
}

/// What a Publish wrote and deleted, and the first error it met.
#[derive(Default)]
struct Published {
    written: HashSet<String>,
    deleted: HashSet<String>,
    error: Option<String>,
}

/// Deletes the confirmed files from a folder destination: the files deleted
/// and the last error.
fn delete_from_folder(destination: &Path, files: &[String]) -> (HashSet<String>, Option<String>) {
    let mut deleted = HashSet::new();
    let mut error = None;
    for file in files {
        match delete_published_file(destination, file) {
            Ok(()) => {
                deleted.insert(file.clone());
            }
            Err(failure) => error = Some(failure),
        }
    }
    (deleted, error)
}

/// Upload progress of an SFTP Publish, after its photos rendered.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AlbumUploadProgress {
    album_id: String,
    current: usize,
    total: usize,
}

/// Uploads the rendered photos (`rendered`: album photo path → temporary
/// file) and deletes the confirmed files over SFTP. Cancel stops it between
/// files; what was uploaded by then is recorded.
async fn send_over_sftp(
    app_handle: &AppHandle,
    album_id: &str,
    prepared: &Prepared,
    mut connection: SftpConnection,
    rendered: HashMap<String, String>,
    delete_files: &[String],
    published: &mut Published,
) -> bool {
    let state = app_handle.state::<AppState>();
    let task = match ExportTaskGuard::claim(&state.export_task_token) {
        Ok(task) => task,
        Err(error) => {
            published.error = Some(error);
            connection.close().await;
            return false;
        }
    };
    let files: HashMap<&str, &str> = prepared
        .photos
        .iter()
        .map(|photo| (photo.path.as_str(), photo.file.as_str()))
        .collect();
    let total = rendered.len();
    let mut cancelled = false;
    for (index, (path, local)) in rendered.iter().enumerate() {
        if task.is_cancelled() {
            cancelled = true;
            break;
        }
        let _ = app_handle.emit(
            "album-upload-progress",
            AlbumUploadProgress {
                album_id: album_id.to_string(),
                current: index,
                total,
            },
        );
        let Some(file) = files.get(path.as_str()) else {
            continue;
        };
        match connection.upload(Path::new(local), file).await {
            Ok(()) => {
                published.written.insert(path.clone());
            }
            Err(error) => {
                published.error = Some(error);
                break;
            }
        }
    }
    if !cancelled && published.error.is_none() {
        for file in delete_files {
            match connection.delete(file).await {
                Ok(()) => {
                    published.deleted.insert(file.clone());
                }
                Err(error) => published.error = Some(error),
            }
        }
    }
    connection.close().await;
    cancelled || task.is_cancelled()
}

/// An album's publish settings (`None`: the album does not publish).
#[tauri::command]
pub fn get_album_publishing(
    album_id: String,
    app_handle: AppHandle,
) -> Result<Option<PublishSettings>, String> {
    let path = record_path(&app_handle, &album_id)?;
    let _guard = lock_records();
    Ok(read_record(&path)?.map(|record| record.settings))
}

/// Sets up an album to publish, changes its settings, or (`None`) stops it
/// publishing. A new destination starts with nothing published there; files
/// already published stay where they are.
#[tauri::command]
pub fn set_album_publishing(
    album_id: String,
    settings: Option<PublishSettings>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let path = record_path(&app_handle, &album_id)?;
    // Read before the records are locked, as everywhere.
    let album = album_images(&app_handle, &album_id)?;
    let _guard = lock_records();
    let Some(mut settings) = settings else {
        return match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    };
    match settings.sftp.take() {
        Some(SftpDestination { server_id, folder }) => {
            sftp::find_server(&app_handle, &server_id)?;
            let folder = sftp::remote_folder(&folder)?;
            settings.destination = format!("sftp://{server_id}/{folder}");
            settings.sftp = Some(SftpDestination { server_id, folder });
        }
        None if settings.destination.is_empty() => {
            return Err("Choose a destination folder to publish to".to_string());
        }
        None => {}
    }
    // A published album writes only its photos' files, into its destination:
    // mask files would not be tracked.
    settings.export_settings.export_to_source_folder = false;
    settings.export_settings.export_masks = false;
    let previous =
        read_record(&path)?.filter(|record| record.settings.destination == settings.destination);
    let same_files = match &previous {
        Some(record) => settings_digest(&record.settings)? == settings_digest(&settings)?,
        None => false,
    };
    let (photos, stale_files, waiting) = previous
        .map(|record| (record.photos, record.stale_files, record.waiting))
        .unwrap_or_default();
    // New settings or a new destination: every photo waits to be written.
    let waiting = if same_files {
        waiting
    } else {
        album.map(|photos| photos.into_iter().collect())
    };
    write_record(
        &path,
        &PublishRecord {
            version: match settings.sftp {
                Some(_) => RECORD_VERSION,
                None => FOLDER_RECORD_VERSION,
            },
            settings,
            photos,
            stale_files,
            waiting,
        },
    )
}

/// Removes a saved SFTP server and its remembered secret; refused while an
/// album of any library publishes to it, or a library cannot be asked.
#[tauri::command]
pub async fn remove_sftp_server(server_id: String, app_handle: AppHandle) -> Result<(), String> {
    {
        let (app_handle, server_id) = (app_handle.clone(), server_id.clone());
        run_blocking(move || {
            check_server_unused(
                &crate::library::known::albums_dirs(&app_handle)?,
                &server_id,
            )
        })
        .await?;
    }
    sftp::remove_server(&app_handle, &server_id).await
}

/// An error when an album in one of `libraries` (their names and `albums` folders, `None` when
/// out of reach) publishes to the server or may do so.
fn check_server_unused(
    libraries: &[(String, Option<PathBuf>)],
    server_id: &str,
) -> Result<(), String> {
    for (library, albums_dir) in libraries {
        let Some(albums_dir) = albums_dir else {
            return Err(format!(
                "The library {library} cannot be reached, so its albums may still publish to this \
                 server. Connect its drive, or remove it from the list in Settings → Library."
            ));
        };
        let users = albums_publishing_to(albums_dir, server_id);
        if users > 0 {
            return Err(format!(
                "{users} album(s) in the library {library} publish to this server; stop their \
                 publishing first"
            ));
        }
    }
    Ok(())
}

/// How many albums of the library with this `albums` folder publish to the server.
fn albums_publishing_to(albums_dir: &Path, server_id: &str) -> usize {
    let _guard = lock_records();
    record_files_in(albums_dir)
        .into_iter()
        .filter_map(|path| read_record(&path).ok().flatten())
        .filter(|record| {
            record
                .settings
                .sftp
                .as_ref()
                .is_some_and(|destination| destination.server_id == server_id)
        })
        .count()
}

/// What Publish (or, with `republish_all`, Republish All) would write and
/// delete. Reads each photo's edit and the original's size, never the
/// destination's listing. An SFTP album is checked for files in the way
/// only with `check_destination` (it connects, with `secret` or a
/// remembered one); without it the plan serves the panel's summary.
#[tauri::command]
pub async fn plan_album_publish(
    album_id: String,
    base_origin_folders: Vec<String>,
    republish_all: bool,
    check_destination: bool,
    secret: Option<String>,
    remember_secret: bool,
    app_handle: AppHandle,
) -> Result<PublishPlan, PublishError> {
    let access = check_destination.then(|| SftpAccess {
        secret: secret.map(Zeroizing::new),
        remember: remember_secret,
    });
    let (prepared, connection) = prepare(
        &app_handle,
        &album_id,
        &base_origin_folders,
        republish_all,
        access,
    )
    .await?;
    if let Some(connection) = connection {
        connection.close().await;
    }
    let Prepared {
        record_path,
        settings,
        photos,
        plan,
    } = prepared;
    // Only the album list's count depends on it: a failure leaves it as it was.
    let remembered = run_blocking(move || remember_waiting(&record_path, &settings, &photos)).await;
    if let Err(error) = remembered {
        log::warn!("Could not remember album {album_id}'s waiting photos: {error}");
    }
    Ok(plan)
}

/// A published album as the album list shows it, from its record alone.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedAlbum {
    album_id: String,
    is_sftp: bool,
    /// The remembered waiting photos (`None`: not compared yet).
    waiting: Option<usize>,
}

/// Every published album, with its remembered count of waiting photos. Reads
/// only the publish records, never a photo.
#[tauri::command]
pub async fn list_published_albums(app_handle: AppHandle) -> Result<Vec<PublishedAlbum>, String> {
    run_blocking(move || {
        let record_files = record_files(&app_handle)?;
        let _guard = lock_records();
        Ok(record_files
            .into_iter()
            .filter_map(|path| {
                let album_id = path.file_stem()?.to_str()?.to_string();
                let record = read_record(&path).ok().flatten()?;
                Some(PublishedAlbum {
                    album_id,
                    is_sftp: record.settings.sftp.is_some(),
                    waiting: record.waiting.as_ref().map(BTreeSet::len),
                })
            })
            .collect())
    })
    .await
}

/// Marks album photos as up to date (`mark_up_to_date`) in the album's
/// record; resolves to how many were marked. The destination is not touched.
#[tauri::command]
pub async fn mark_album_photos_up_to_date(
    album_id: String,
    paths: Vec<String>,
    base_origin_folders: Vec<String>,
    app_handle: AppHandle,
) -> Result<usize, String> {
    run_blocking(move || {
        let loaded = load(&app_handle, &album_id, &base_origin_folders)?;
        let _guard = lock_records();
        let mut record = read_existing_record(&loaded.record_path)?;
        // The fingerprints were taken with the settings loaded; a change since
        // would record fingerprints of other settings.
        if settings_digest(&record.settings)? != settings_digest(&loaded.record.settings)? {
            return Err("The album's publish settings changed; try again".to_string());
        }
        let paths: HashSet<&str> = paths.iter().map(String::as_str).collect();
        let marked = mark_up_to_date(&mut record, &loaded.photos, &paths);
        let waiting = Some(waiting_photos(&loaded.photos, &record));
        if marked > 0 || record.waiting != waiting {
            record.waiting = waiting;
            write_record(&loaded.record_path, &record)?;
        }
        Ok(marked)
    })
    .await
}

/// Publishes an album: renders its new and changed photos through export
/// (its progress, cancel and completion events), writes them to the folder
/// or uploads them over SFTP (`album-upload-progress`), deletes
/// `delete_files`, the files the user confirmed from the plan, and records
/// it all. Files in the way are replaced only with `replace_conflicts`.
/// Ends with `album-published`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn publish_album(
    album_id: String,
    base_origin_folders: Vec<String>,
    republish_all: bool,
    replace_conflicts: bool,
    delete_files: Vec<String>,
    secret: Option<String>,
    remember_secret: bool,
    state: tauri::State<'_, AppState>,
    app_handle: AppHandle,
) -> Result<(), PublishError> {
    let access = SftpAccess {
        secret: secret.map(Zeroizing::new),
        remember: remember_secret,
    };
    let (prepared, connection) = prepare(
        &app_handle,
        &album_id,
        &base_origin_folders,
        republish_all,
        Some(access),
    )
    .await?;
    let settings = &prepared.settings;
    // An SFTP album renders into a temporary folder, removed when dropped.
    let rendering = match connection {
        Some(_) => Some(
            tempfile::Builder::new()
                .prefix("thisisraw-publish-")
                .tempdir()
                .map_err(|e| format!("Could not make a temporary folder: {e}"))?,
        ),
        None => {
            ensure_destination_folder(&settings.destination, false, &settings.export_settings)?;
            None
        }
    };
    let root = rendering.as_ref().map_or_else(
        || PathBuf::from(&settings.destination),
        |dir| dir.path().to_path_buf(),
    );

    let to_write: HashSet<&str> = prepared
        .plan
        .new
        .iter()
        .chain(&prepared.plan.changed)
        .map(String::as_str)
        .collect();
    let in_way: HashSet<&str> = if replace_conflicts {
        HashSet::new()
    } else {
        prepared.plan.conflicts.iter().map(String::as_str).collect()
    };
    let (paths, targets): (Vec<String>, Vec<PathBuf>) = prepared
        .photos
        .iter()
        .filter(|photo| to_write.contains(photo.path.as_str()))
        .filter(|photo| !in_way.contains(photo.file.as_str()))
        .map(|photo| (photo.path.clone(), root.join(&photo.file)))
        .unzip();
    let export_settings = settings.export_settings.clone();
    let output_format = settings.output_format.clone();
    let delete_files: Vec<String> = prepared
        .plan
        .to_delete
        .iter()
        .filter(|file| delete_files.contains(*file))
        .cloned()
        .collect();

    let completion_rx = if paths.is_empty() {
        None
    } else {
        let (completion_tx, completion_rx) = tokio::sync::oneshot::channel();
        export_images_impl(
            paths,
            ExportTargets::Fixed(targets),
            export_settings,
            output_format,
            // The saved edits, which the fingerprints describe.
            ExportAdjustmentsMode::UseSidecars {
                active_path: None,
                active_adjustments: None,
            },
            state,
            app_handle.clone(),
            false,
            Some(completion_tx),
        )
        .await?;
        Some(completion_rx)
    };
    tokio::spawn(async move {
        let outcome = match completion_rx {
            // A task stopped before it rendered anything sends no outcome.
            Some(completion_rx) => completion_rx.await.unwrap_or(ExportOutcome {
                completed: Vec::new(),
                failed: 0,
                cancelled: true,
            }),
            None => ExportOutcome {
                completed: Vec::new(),
                failed: 0,
                cancelled: false,
            },
        };
        let rendered: HashMap<String, String> = outcome
            .completed
            .into_iter()
            .map(|export| (export.source_path, export.output_path))
            .collect();
        let mut published = Published::default();
        match connection {
            Some(connection) if !outcome.cancelled => {
                let cancelled = send_over_sftp(
                    &app_handle,
                    &album_id,
                    &prepared,
                    connection,
                    rendered,
                    &delete_files,
                    &mut published,
                )
                .await;
                if cancelled {
                    let _ = app_handle.emit("export-cancelled", ());
                }
            }
            Some(connection) => connection.close().await,
            None => {
                published.written = rendered.into_keys().collect();
                if !outcome.cancelled {
                    let destination = PathBuf::from(&prepared.settings.destination);
                    let deleted =
                        run_blocking(move || Ok(delete_from_folder(&destination, &delete_files)))
                            .await;
                    match deleted {
                        Ok((deleted, error)) => {
                            published.deleted = deleted;
                            published.error = error;
                        }
                        Err(error) => published.error = Some(error),
                    }
                }
            }
        }
        drop(rendering);
        let (written, deleted) = (published.written.len(), published.deleted.len());
        let recorded = run_blocking(move || {
            finish_publish(&prepared, &published.written, &published.deleted)?;
            published.error.map_or(Ok(()), Err)
        })
        .await;
        if let Err(error) = &recorded {
            log::error!("Publishing album {album_id}: {error}");
        }
        let _ = app_handle.emit(
            "album-published",
            AlbumPublished {
                album_id,
                written,
                deleted,
                error: recorded.err(),
            },
        );
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(path: &str, file: &str, fingerprint: Option<&str>) -> PhotoState {
        PhotoState {
            path: path.to_string(),
            file: file.to_string(),
            fingerprint: fingerprint.map(str::to_string),
        }
    }

    fn photo(file: &str, fingerprint: &str) -> PublishedPhoto {
        PublishedPhoto {
            file: file.to_string(),
            fingerprint: fingerprint.to_string(),
        }
    }

    fn record(entries: &[(&str, &str, &str)], stale_files: &[&str]) -> PublishRecord {
        PublishRecord {
            version: RECORD_VERSION,
            settings: settings(90),
            photos: entries
                .iter()
                .map(|(path, file, fingerprint)| (path.to_string(), photo(file, fingerprint)))
                .collect(),
            stale_files: stale_files.iter().map(|file| file.to_string()).collect(),
            waiting: None,
        }
    }

    fn settings(quality: u8) -> PublishSettings {
        PublishSettings {
            destination: String::new(),
            export_settings: serde_json::from_value(serde_json::json!({
                "jpegQuality": quality,
                "resize": null,
                "keepMetadata": true,
                "stripGps": false,
                "filenameTemplate": null,
                "watermark": null,
            }))
            .unwrap(),
            output_format: "jpeg".to_string(),
            sftp: None,
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    /// A server used only by a library that is not open must not disappear under it.
    #[test]
    fn a_server_is_unused_only_when_every_library_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let mut published = record(&[], &[]);
        published.settings.sftp = Some(SftpDestination {
            server_id: "nas".to_string(),
            folder: "web".to_string(),
        });
        let albums = folder.path().join("albums");
        write_record(&albums.join(PUBLISH_FOLDER).join("a.json"), &published).unwrap();
        let open = ("Open".to_string(), Some(folder.path().join("none")));
        let closed = ("Closed".to_string(), Some(albums));
        let gone = ("Gone".to_string(), None);

        assert!(check_server_unused(std::slice::from_ref(&open), "nas").is_ok());
        assert!(check_server_unused(&[open.clone(), closed.clone()], "other").is_ok());
        let error = check_server_unused(&[open.clone(), closed], "nas").unwrap_err();
        assert!(error.contains("Closed"), "{error}");
        let error = check_server_unused(&[open, gone], "nas").unwrap_err();
        assert!(error.contains("Gone"), "{error}");
    }

    #[test]
    fn sorts_photos_into_new_changed_and_unchanged() {
        let record = record(&[("/a.arw", "a.jpg", "1"), ("/b.arw", "b.jpg", "1")], &[]);
        let photos = [
            state("/a.arw", "a.jpg", Some("1")),
            state("/b.arw", "b.jpg", Some("2")),
            state("/c.arw", "c.jpg", Some("1")),
        ];
        let result = plan(&photos, &record, false, |_| false);
        assert_eq!(result.new, strings(&["/c.arw"]));
        assert_eq!(result.changed, strings(&["/b.arw"]));
        assert_eq!(result.unchanged, 1);
        assert!(result.to_delete.is_empty());
    }

    #[test]
    fn marks_only_changed_photos_published_under_the_same_file_as_up_to_date() {
        let mut record = record(
            &[
                ("/changed.arw", "changed.jpg", "1"),
                ("/renamed.arw", "old.jpg", "1"),
                ("/missing.arw", "missing.jpg", "1"),
                ("/other.arw", "other.jpg", "1"),
            ],
            &[],
        );
        let photos = [
            state("/changed.arw", "changed.jpg", Some("2")),
            state("/renamed.arw", "new.jpg", Some("2")),
            state("/missing.arw", "missing.jpg", None),
            state("/new.arw", "new-photo.jpg", Some("1")),
            state("/other.arw", "other.jpg", Some("2")),
        ];
        let paths: HashSet<&str> = ["/changed.arw", "/renamed.arw", "/missing.arw", "/new.arw"]
            .into_iter()
            .collect();
        assert_eq!(mark_up_to_date(&mut record, &photos, &paths), 1);
        let result = plan(&photos, &record, false, |_| false);
        assert_eq!(result.unchanged, 1);
        // The renamed photo, the unselected one and the new one still wait.
        assert_eq!(result.changed, strings(&["/renamed.arw", "/other.arw"]));
        assert_eq!(result.new, strings(&["/new.arw"]));
        assert_eq!(record.photos["/renamed.arw"].file, "old.jpg");
    }

    #[test]
    fn remembers_new_and_changed_photos_as_waiting() {
        let record = record(
            &[
                ("/same.arw", "same.jpg", "1"),
                ("/edited.arw", "edited.jpg", "1"),
                ("/renamed.arw", "old.jpg", "1"),
                ("/missing.arw", "missing.jpg", "1"),
            ],
            &[],
        );
        let photos = [
            state("/same.arw", "same.jpg", Some("1")),
            state("/edited.arw", "edited.jpg", Some("2")),
            state("/renamed.arw", "new.jpg", Some("1")),
            state("/missing.arw", "missing.jpg", None),
            state("/new.arw", "new-photo.jpg", Some("1")),
        ];
        let waiting: Vec<String> = waiting_photos(&photos, &record).into_iter().collect();
        assert_eq!(
            waiting,
            strings(&["/edited.arw", "/new.arw", "/renamed.arw"])
        );
    }

    #[test]
    fn an_edited_photo_waits_when_new_or_changed_and_its_original_is_there() {
        let published = photo("a.jpg", "1");
        assert!(edited_photo_waits(None, Some("1")));
        assert!(edited_photo_waits(Some(&published), Some("2")));
        assert!(!edited_photo_waits(Some(&published), Some("1")));
        assert!(!edited_photo_waits(Some(&published), None));
        assert!(!edited_photo_waits(None, None));
    }

    #[test]
    fn republish_all_changes_every_photo_with_an_original() {
        let record = record(&[("/a.arw", "a.jpg", "1")], &[]);
        let photos = [
            state("/a.arw", "a.jpg", Some("1")),
            state("/b.arw", "b.jpg", None),
        ];
        let result = plan(&photos, &record, true, |_| false);
        assert_eq!(result.changed, strings(&["/a.arw"]));
        assert_eq!(result.unchanged, 0);
        assert_eq!(result.missing, strings(&["/b.arw"]));
    }

    #[test]
    fn deletes_only_files_no_photo_needs() {
        let record = record(
            &[
                ("/gone.arw", "gone.jpg", "1"),
                ("/renamed.arw", "old.jpg", "1"),
                ("/missing.arw", "missing.jpg", "1"),
                ("/moved.arw", "shared.jpg", "1"),
            ],
            &["declined.jpg", "reused.jpg"],
        );
        let photos = [
            state("/renamed.arw", "new.jpg", Some("1")),
            state("/missing.arw", "missing2.jpg", None),
            // Other photos now take names the app published before.
            state("/other.arw", "shared.jpg", Some("1")),
            state("/again.arw", "reused.jpg", Some("1")),
        ];
        let result = plan(&photos, &record, false, |_| true);
        assert_eq!(result.changed, strings(&["/renamed.arw"]));
        assert_eq!(
            result.to_delete,
            strings(&["declined.jpg", "gone.jpg", "old.jpg"])
        );
        assert_eq!(result.missing, strings(&["/missing.arw"]));
        // Files the app published are never in the way.
        assert_eq!(result.conflicts, strings(&["new.jpg"]));
    }

    #[test]
    fn reports_files_in_the_way_that_the_app_did_not_publish() {
        let record = record(&[("/gone.arw", "ours.jpg", "1")], &[]);
        let photos = [
            state("/a.arw", "foreign.jpg", Some("1")),
            state("/b.arw", "ours.jpg", Some("1")),
            state("/c.arw", "free.jpg", Some("1")),
        ];
        let result = plan(&photos, &record, false, |file| file != "free.jpg");
        assert_eq!(result.conflicts, strings(&["foreign.jpg"]));
        assert!(result.to_delete.is_empty());
    }

    #[test]
    fn a_declined_or_failed_delete_is_offered_again() {
        let mut record = record(
            &[
                ("/kept.arw", "kept.jpg", "1"),
                ("/renamed.arw", "old.jpg", "1"),
                ("/removed.arw", "removed.jpg", "1"),
                ("/deleted.arw", "deleted.jpg", "1"),
            ],
            &["stale.jpg"],
        );
        let album = HashSet::from(["/kept.arw", "/renamed.arw", "/new.arw"]);
        let written = vec![
            ("/renamed.arw".to_string(), photo("renamed.jpg", "2")),
            ("/new.arw".to_string(), photo("new.jpg", "1")),
        ];
        let deleted = HashSet::from(["deleted.jpg".to_string()]);
        update_record(&mut record, &album, written, &deleted);
        assert_eq!(
            record.photos.keys().collect::<Vec<_>>(),
            ["/kept.arw", "/new.arw", "/renamed.arw"]
        );
        assert_eq!(record.photos["/renamed.arw"], photo("renamed.jpg", "2"));
        assert_eq!(
            record.stale_files.into_iter().collect::<Vec<_>>(),
            strings(&["old.jpg", "removed.jpg", "stale.jpg"])
        );
    }

    #[test]
    fn records_follow_moved_and_swapped_photos() {
        let mut photos = record(
            &[
                ("/a.arw", "a.jpg", "1"),
                ("/b.arw", "b.jpg", "2"),
                ("/a.arw?vc=7f", "a_VC01.jpg", "3"),
                ("/kept.arw", "kept.jpg", "4"),
            ],
            &[],
        )
        .photos;
        let moves = HashMap::from([("/a.arw", "/b.arw"), ("/b.arw", "/a.arw")]);
        let moved = |path: &str| {
            let (base, copy) = path
                .split_once("?vc=")
                .map_or((path, None), |(base, id)| (base, Some(id)));
            moves.get(base).map(|new_base| match copy {
                Some(id) => format!("{new_base}?vc={id}"),
                None => new_base.to_string(),
            })
        };
        assert!(follow_moves(&mut photos, moved));
        assert_eq!(photos["/b.arw"], photo("a.jpg", "1"));
        assert_eq!(photos["/a.arw"], photo("b.jpg", "2"));
        assert_eq!(photos["/b.arw?vc=7f"], photo("a_VC01.jpg", "3"));
        assert_eq!(photos["/kept.arw"], photo("kept.jpg", "4"));
        assert_eq!(photos.len(), 4);
        assert!(!follow_moves(&mut photos, |_| None));
    }

    #[test]
    fn a_virtual_copy_edit_changes_only_that_copy() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("photo.jpg");
        fs::write(&original, b"pixels").unwrap();
        let original = original.to_string_lossy().into_owned();
        let copy = format!("{original}?vc=7f");
        let digest = settings_digest(&settings(90)).unwrap();
        let before = (
            photo_fingerprint(&original, &digest).unwrap(),
            photo_fingerprint(&copy, &digest).unwrap(),
        );

        let (_, copy_sidecar) = parse_virtual_path(&copy);
        fs::write(
            &copy_sidecar,
            r#"{"version":1,"rating":0,"adjustments":{"exposure":1}}"#,
        )
        .unwrap();
        assert_eq!(photo_fingerprint(&original, &digest).unwrap(), before.0);
        assert_ne!(photo_fingerprint(&copy, &digest).unwrap(), before.1);
    }

    #[test]
    fn deleting_a_file_removes_its_empty_folders_inside_the_destination() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("published");
        fs::create_dir_all(destination.join("a").join("b")).unwrap();
        fs::write(destination.join("a").join("b").join("one.jpg"), b"1").unwrap();
        fs::write(destination.join("a").join("two.jpg"), b"2").unwrap();

        delete_published_file(&destination, "a/b/one.jpg").unwrap();
        assert!(!destination.join("a").join("b").exists());
        assert!(destination.join("a").join("two.jpg").exists());

        delete_published_file(&destination, "a/two.jpg").unwrap();
        assert!(!destination.join("a").exists());
        assert!(destination.exists());

        // Already gone counts as deleted; nothing outside the destination.
        delete_published_file(&destination, "a/two.jpg").unwrap();
        assert!(delete_published_file(&destination, "../outside.jpg").is_err());
    }

    #[test]
    fn names_clashing_photos_apart_in_album_order() {
        assert_eq!(
            unique_files(strings(&[
                "a.jpg",
                "A.jpg",
                "a.jpg",
                "sub/a.jpg",
                "v1.2/noext",
                "v1.2/noext",
            ])),
            strings(&[
                "a.jpg",
                "A_2.jpg",
                "a_3.jpg",
                "sub/a.jpg",
                "v1.2/noext",
                "v1.2/noext_2",
            ])
        );
    }

    #[test]
    fn a_rating_is_not_an_edit_but_the_settings_are() {
        let directory = tempfile::tempdir().unwrap();
        let photo = directory.path().join("photo.jpg");
        fs::write(&photo, b"pixels").unwrap();
        let path = photo.to_string_lossy().into_owned();
        let digest = settings_digest(&settings(90)).unwrap();
        let unedited = photo_fingerprint(&path, &digest).unwrap();

        let (_, sidecar) = parse_virtual_path(&path);
        fs::write(
            &sidecar,
            r#"{"version":1,"rating":4,"adjustments":{"rating":4}}"#,
        )
        .unwrap();
        assert_eq!(photo_fingerprint(&path, &digest).unwrap(), unedited);

        let other_settings = settings_digest(&settings(80)).unwrap();
        assert_ne!(photo_fingerprint(&path, &other_settings).unwrap(), unedited);

        fs::write(
            &sidecar,
            r#"{"version":1,"rating":4,"adjustments":{"exposure":1}}"#,
        )
        .unwrap();
        assert_ne!(photo_fingerprint(&path, &digest).unwrap(), unedited);

        fs::remove_file(&photo).unwrap();
        assert!(photo_fingerprint(&path, &digest).is_none());
    }
}
