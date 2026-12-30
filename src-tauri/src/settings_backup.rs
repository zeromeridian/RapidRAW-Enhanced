//! Back Up / Restore Settings: the app's user files (settings, presets, LUTs, profiles) and the
//! open library's (its settings, albums and, when ticked, the catalog) in one `.zip`. A restore
//! replaces the app's files after saving the current state as a safety backup, but keeps this
//! machine's storage locations and hardware choices (`MACHINE_SETTINGS`). The library's part
//! goes only into the library it came from or an empty one; otherwise it becomes a new library.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::AppHandle;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::app_settings::{AppSettings, SETTINGS_FILE};
use crate::blocking_command::run_blocking;
use crate::library::{self, Library};
use crate::library_catalog::CATALOG_FILE;

const BACKUP_FORMAT: &str = "ThisIsRAW settings backup";
/// The first library's backups. Older versions restore every backup into it, so those of other
/// libraries carry a version they refuse.
const FIRST_LIBRARY_VERSION: u32 = 1;
const BACKUP_VERSION: u32 = 2;
const MANIFEST_FILE: &str = "manifest.json";
/// The data folder's user folders, backed up and restored whole.
const USER_FOLDERS: &[&str] = &["presets", "luts", "profiles"];
/// The library's albums and, beside them, the app's SFTP servers (`sftp::SAVED_FILES`).
const ALBUMS_FOLDER: &str = "albums";
/// Settings that describe this machine rather than the user's work; a restore keeps them.
const MACHINE_SETTINGS: &[&str] = &[
    "catalogDirectory",
    "modelsDirectory",
    "processingBackend",
    "aiProvider",
    "aiGpuAcceleration",
    "linuxGpuOptimization",
];
/// Safety backups written before each restore, in the data folder; the newest are kept.
const SAFETY_FOLDER: &str = "restore-backups";
const SAFETY_BACKUPS_KEPT: usize = 3;
const STAGING_FOLDER: &str = ".restore-staging";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: String,
    version: u32,
    app_version: String,
    created: String,
    includes_catalog: bool,
    /// `None` in a backup from before there were libraries, which is the first library's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    library: Option<BackedUpLibrary>,
    /// Off in a safety backup made while the library could not be read.
    #[serde(default = "yes")]
    includes_library: bool,
}

fn yes() -> bool {
    true
}

/// Where a restore puts the backup's library when it may not replace the open one.
#[derive(Deserialize)]
pub struct NewLibrary {
    name: String,
    /// The folder its own folder is made in.
    location: String,
}

#[derive(Serialize, Deserialize)]
struct BackedUpLibrary {
    id: String,
    name: String,
}

impl Manifest {
    fn library_name(&self) -> &str {
        self.library
            .as_ref()
            .map_or(library::FIRST_LIBRARY_NAME, |library| &library.name)
    }

    /// Whether the backup's library may replace the open one: it is the same one, or the open
    /// one is empty (a new installation, on another computer say).
    fn fits(&self, open_id: &str, is_first: bool, is_empty: bool) -> bool {
        is_empty
            || self
                .library
                .as_ref()
                .map_or(is_first, |library| library.id == open_id)
    }
}

/// What the user is told before a restore.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    library_name: String,
    /// The library's part goes into the open library; otherwise it needs a new one.
    fits_open_library: bool,
}

/// What a backup saves: the app's settings and, unless it cannot be read, the open library.
struct Current {
    settings: Value,
    library: Option<&'static Library>,
}

impl Current {
    fn read(app_handle: &AppHandle) -> Result<Self, String> {
        let settings = crate::app_settings::load_settings(app_handle.clone())?;
        Ok(Self {
            settings: serde_json::to_value(settings).map_err(|error| error.to_string())?,
            library: Some(library::current(app_handle)?),
        })
    }

    /// Without the open library when that cannot be read: a restore is then a way out.
    fn read_what_is_left(app_handle: &AppHandle) -> Result<Self, String> {
        Self::read(app_handle).or_else(|error| {
            log::warn!("Saving the state before a restore without the library: {error}");
            let path = library::data_dir(app_handle)?.join(SETTINGS_FILE);
            Ok(Self {
                settings: fs::read_to_string(path)
                    .ok()
                    .and_then(|text| library::parse_json(&text).ok())
                    .unwrap_or_else(|| Value::Object(Default::default())),
                library: None,
            })
        })
    }
}

fn zip_error(error: zip::result::ZipError) -> String {
    error.to_string()
}

fn io_error(error: io::Error) -> String {
    error.to_string()
}

fn add_file<W: Write + io::Seek>(
    writer: &mut ZipWriter<W>,
    name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file(name, options).map_err(zip_error)?;
    writer.write_all(bytes).map_err(io_error)
}

/// Adds every file below `folder`, named `<prefix>/<relative path>` with `/` separators on
/// every platform.
fn add_folder<W: Write + io::Seek>(
    writer: &mut ZipWriter<W>,
    folder: &Path,
    prefix: &str,
) -> Result<(), String> {
    if !folder.is_dir() {
        return Ok(());
    }
    for entry in walkdir::WalkDir::new(folder).sort_by_file_name() {
        let entry = entry.map_err(|error| error.to_string())?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(folder)
            .map_err(|error| error.to_string())?;
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        let bytes = fs::read(entry.path()).map_err(io_error)?;
        add_file(writer, &format!("{prefix}/{}", parts.join("/")), &bytes)?;
    }
    Ok(())
}

/// Writes the backup to `target`, through a temporary file so a failed backup leaves no
/// partial `.zip`.
fn write_backup(
    app_handle: &AppHandle,
    current: &Current,
    target: &Path,
    include_catalog: bool,
) -> Result<(), String> {
    let data = library::data_dir(app_handle)?;
    let temporary = target.with_extension("zip.part");
    let catalog_copy = data.join(format!(".backup-catalog-{}.sqlite3", std::process::id()));
    let result = (|| {
        let mut writer = ZipWriter::new(fs::File::create(&temporary).map_err(io_error)?);

        let settings_json =
            serde_json::to_vec_pretty(&current.settings).map_err(|e| e.to_string())?;
        add_file(&mut writer, SETTINGS_FILE, &settings_json)?;
        for folder in USER_FOLDERS {
            add_folder(&mut writer, &data.join(folder), folder)?;
        }
        let is_first = current
            .library
            .is_none_or(|library| library.folder() == data);
        if let Some(library) = current.library {
            add_folder(&mut writer, &library.albums_dir(), ALBUMS_FOLDER)?;
        }
        // The first library's `albums` is the folder they are in.
        if !is_first || current.library.is_none() {
            for file in crate::sftp::SAVED_FILES {
                let path = data.join(ALBUMS_FOLDER).join(file);
                if path.is_file() {
                    let bytes = fs::read(path).map_err(io_error)?;
                    add_file(&mut writer, &format!("{ALBUMS_FOLDER}/{file}"), &bytes)?;
                }
            }
        }
        let includes_catalog = include_catalog
            && current.library.is_some()
            && crate::library_catalog::back_up_catalog(app_handle, &catalog_copy)?;
        if includes_catalog {
            add_file(
                &mut writer,
                CATALOG_FILE,
                &fs::read(&catalog_copy).map_err(io_error)?,
            )?;
        }

        let manifest = Manifest {
            format: BACKUP_FORMAT.to_string(),
            version: if is_first {
                FIRST_LIBRARY_VERSION
            } else {
                BACKUP_VERSION
            },
            app_version: app_handle.package_info().version.to_string(),
            created: chrono::Local::now().to_rfc3339(),
            includes_catalog,
            library: current.library.map(|library| BackedUpLibrary {
                id: library.id().to_string(),
                name: library.name(),
            }),
            includes_library: current.library.is_some(),
        };
        let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        add_file(&mut writer, MANIFEST_FILE, &manifest_json)?;
        writer
            .finish()
            .map_err(zip_error)?
            .sync_all()
            .map_err(io_error)?;
        fs::rename(&temporary, target).map_err(io_error)
    })();
    let _ = fs::remove_file(&catalog_copy);
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn read_manifest(archive: &mut ZipArchive<fs::File>) -> Result<Manifest, String> {
    let not_a_backup = || "This file is not a ThisIsRAW settings backup.".to_string();
    let mut text = String::new();
    archive
        .by_name(MANIFEST_FILE)
        .map_err(|_| not_a_backup())?
        .read_to_string(&mut text)
        .map_err(io_error)?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|_| not_a_backup())?;
    if manifest.format != BACKUP_FORMAT {
        return Err(not_a_backup());
    }
    if manifest.version > BACKUP_VERSION {
        return Err(format!(
            "This backup was made by a newer ThisIsRAW ({}). Update ThisIsRAW to restore it.",
            manifest.app_version
        ));
    }
    Ok(manifest)
}

/// Whether an archive entry is one a restore writes: the settings, the catalog or a file in
/// a user folder. Anything else (and any path leaving the folder) is ignored.
fn is_restorable(relative: &Path) -> bool {
    let mut components = relative.components();
    match components
        .next()
        .and_then(|first| first.as_os_str().to_str())
    {
        Some(SETTINGS_FILE | CATALOG_FILE) => components.next().is_none(),
        Some(folder) => {
            (folder == ALBUMS_FOLDER || USER_FOLDERS.contains(&folder))
                && components.next().is_some()
        }
        None => false,
    }
}

/// Extracts the restorable entries into `staging`.
fn extract(archive: &mut ZipArchive<fs::File>, staging: &Path) -> Result<(), String> {
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(zip_error)?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        if !entry.is_file() || !is_restorable(&relative) {
            continue;
        }
        let target = staging.join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(io_error)?;
        }
        let mut file = fs::File::create(&target).map_err(io_error)?;
        io::copy(&mut entry, &mut file).map_err(io_error)?;
    }
    Ok(())
}

/// The backup's settings with this machine's `MACHINE_SETTINGS` kept.
fn merge_machine_settings(mut restored: Value, current: &Value) -> Value {
    if let (Some(restored), Some(current)) = (restored.as_object_mut(), current.as_object()) {
        for key in MACHINE_SETTINGS {
            match current.get(*key) {
                Some(value) => restored.insert((*key).to_string(), value.clone()),
                None => restored.remove(*key),
            };
        }
    }
    restored
}

/// The safety backup's path, dropping the oldest beyond `SAFETY_BACKUPS_KEPT`.
fn next_safety_backup(data: &Path) -> Result<PathBuf, String> {
    let folder = data.join(SAFETY_FOLDER);
    fs::create_dir_all(&folder).map_err(io_error)?;
    let mut existing: Vec<PathBuf> = fs::read_dir(&folder)
        .map_err(io_error)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "zip"))
        .collect();
    existing.sort();
    let surplus = (existing.len() + 1).saturating_sub(SAFETY_BACKUPS_KEPT);
    for old in existing.into_iter().take(surplus) {
        let _ = fs::remove_file(old);
    }
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
    Ok(folder.join(format!("Before restore {stamp}.zip")))
}

fn open_backup(backup: &Path) -> Result<(ZipArchive<fs::File>, Manifest), String> {
    let mut archive =
        ZipArchive::new(fs::File::open(backup).map_err(io_error)?).map_err(zip_error)?;
    let manifest = read_manifest(&mut archive)?;
    if archive.by_name(SETTINGS_FILE).is_err() {
        return Err("This backup holds no settings.".to_string());
    }
    Ok((archive, manifest))
}

/// Whether a restore needs no new library: the backup's fits the open one, or it holds none.
fn fits_open_library(app_handle: &AppHandle, manifest: &Manifest) -> bool {
    if !manifest.includes_library {
        return true;
    }
    let (Ok(library), Ok(settings), Ok(data)) = (
        library::current(app_handle),
        crate::app_settings::settings_snapshot(app_handle),
        library::data_dir(app_handle),
    ) else {
        return false;
    };
    let is_empty = settings.root_folders.is_empty() && settings.last_root_path.is_none();
    manifest.fits(library.id(), library.folder() == data, is_empty)
}

/// Replaces the albums in `live` with those in `staged`; the SFTP servers beside them are the
/// app's and stay (`sftp::restore_from`).
fn replace_albums(staged: &Path, live: &Path) -> Result<(), String> {
    let entries = |folder: &Path| -> Result<Vec<fs::DirEntry>, String> {
        if !folder.is_dir() {
            return Ok(Vec::new());
        }
        let entries: io::Result<Vec<_>> = fs::read_dir(folder).map_err(io_error)?.collect();
        Ok(entries
            .map_err(io_error)?
            .into_iter()
            .filter(|entry| {
                crate::sftp::SAVED_FILES
                    .iter()
                    .all(|file| entry.file_name() != *file)
            })
            .collect())
    };
    for entry in entries(live)? {
        if entry.path().is_dir() {
            fs::remove_dir_all(entry.path()).map_err(io_error)?;
        } else {
            fs::remove_file(entry.path()).map_err(io_error)?;
        }
    }
    for entry in entries(staged)? {
        fs::create_dir_all(live).map_err(io_error)?;
        let target = live.join(entry.file_name());
        // Copied, as the library may be on another drive.
        if entry.path().is_dir() {
            crate::file_management::copy_folder_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(io_error)?;
        }
    }
    Ok(())
}

/// Makes the backup's library a new one in `new_library`'s place and returns its id.
fn restore_as_new_library(
    data: &Path,
    new_library: &NewLibrary,
    mut settings: Value,
    staging: &Path,
) -> Result<String, String> {
    // Its catalog is in its own folder.
    if let Some(settings) = settings.as_object_mut() {
        settings.remove("catalogDirectory");
    }
    let library = library::known::create(
        &new_library.name,
        Path::new(&new_library.location),
        settings,
    )?;
    replace_albums(&staging.join(ALBUMS_FOLDER), &library.albums_dir())?;
    let catalog = staging.join(CATALOG_FILE);
    if catalog.is_file() {
        fs::copy(catalog, library.folder().join(CATALOG_FILE)).map_err(io_error)?;
    }
    library::known::add(data, library.folder())
}

fn restore(
    app_handle: &AppHandle,
    backup: &Path,
    new_library: Option<&NewLibrary>,
) -> Result<(), String> {
    let (mut archive, manifest) = open_backup(backup)?;
    if new_library.is_none() && !fits_open_library(app_handle, &manifest) {
        return Err(format!(
            "This backup belongs to the library {}, which is not open.",
            manifest.library_name()
        ));
    }

    let data = library::data_dir(app_handle)?;
    let current = Current::read_what_is_left(app_handle)?;
    let safety_backup = next_safety_backup(&data)?;
    write_backup(app_handle, &current, &safety_backup, true)?;

    let staging = data.join(STAGING_FOLDER);
    let _ = fs::remove_dir_all(&staging);
    let result = (|| -> Result<(), String> {
        fs::create_dir_all(&staging).map_err(io_error)?;
        extract(&mut archive, &staging)?;

        let restored: Value =
            serde_json::from_slice(&fs::read(staging.join(SETTINGS_FILE)).map_err(io_error)?)
                .map_err(|error| format!("The backup's settings cannot be read: {error}"))?;
        let settings = merge_machine_settings(restored.clone(), &current.settings);
        serde_json::from_value::<AppSettings>(settings.clone())
            .map_err(|error| format!("The backup's settings cannot be read: {error}"))?;

        // First, as nothing is replaced yet when its place cannot be used.
        let new_id = new_library
            .map(|new_library| restore_as_new_library(&data, new_library, restored, &staging))
            .transpose()?;

        for folder in USER_FOLDERS {
            let live = data.join(folder);
            if live.exists() {
                fs::remove_dir_all(&live).map_err(io_error)?;
            }
            let staged = staging.join(folder);
            if staged.is_dir() {
                fs::rename(&staged, &live).map_err(io_error)?;
            }
        }
        crate::sftp::restore_from(app_handle, &staging.join(ALBUMS_FOLDER))?;

        let open_library = current.library.filter(|_| new_id.is_none());
        let Some(library) = open_library else {
            // The open library keeps its settings, and one that cannot be read is left alone.
            let json = serde_json::to_vec_pretty(&library::without_library_settings(settings))
                .map_err(|error| error.to_string())?;
            crate::file_management::write_file_atomically(&data.join(SETTINGS_FILE), &json)?;
            return new_id.map_or(Ok(()), |id| library::known::switch_to(&data, &id));
        };
        if !manifest.includes_library {
            let settings = library.with_library_settings(settings)?;
            return save_settings(settings, app_handle);
        }
        replace_albums(&staging.join(ALBUMS_FOLDER), &library.albums_dir())?;
        save_settings(settings, app_handle)?;

        // Without a catalog in the backup, this machine's catalog stays.
        let catalog = staging.join(CATALOG_FILE);
        if manifest.includes_catalog && catalog.is_file() {
            crate::library_catalog::restore_catalog(app_handle, &catalog)?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&staging);
    result.map_err(|error| {
        format!(
            "{error}. The state before the restore is saved in {}.",
            safety_backup.display()
        )
    })
}

fn save_settings(settings: Value, app_handle: &AppHandle) -> Result<(), String> {
    let settings = serde_json::from_value(settings).map_err(|error| error.to_string())?;
    crate::app_settings::save_settings(settings, app_handle.clone())
}

/// Writes a settings backup to `path`.
#[tauri::command]
pub async fn back_up_settings(
    path: String,
    include_catalog: bool,
    app_handle: AppHandle,
) -> Result<(), String> {
    run_blocking(move || {
        let current = Current::read(&app_handle)?;
        write_backup(&app_handle, &current, Path::new(&path), include_catalog)
    })
    .await
}

/// Which library the backup at `path` belongs to, asked before `restore_settings`.
#[tauri::command]
pub async fn inspect_settings_backup(
    path: String,
    app_handle: AppHandle,
) -> Result<BackupInfo, String> {
    run_blocking(move || {
        let (_, manifest) = open_backup(Path::new(&path))?;
        Ok(BackupInfo {
            library_name: manifest.library_name().to_string(),
            fits_open_library: fits_open_library(&app_handle, &manifest),
        })
    })
    .await
}

/// Replaces the user files with the backup at `path`, its library's in the open library or, with
/// `new_library`, in a new one that the next launch opens. The app relaunches afterwards so
/// every cache reads the restored files.
#[tauri::command]
pub async fn restore_settings(
    path: String,
    new_library: Option<NewLibrary>,
    app_handle: AppHandle,
) -> Result<(), String> {
    run_blocking(move || restore(&app_handle, Path::new(&path), new_library.as_ref())).await
}

#[cfg(test)]
mod tests {
    use super::{
        ALBUMS_FOLDER, CATALOG_FILE, Manifest, NewLibrary, add_file, add_folder, extract,
        is_restorable, merge_machine_settings, replace_albums, restore_as_new_library,
    };
    use serde_json::json;
    use std::fs;
    use std::path::Path;
    use zip::{ZipArchive, ZipWriter};

    fn manifest(library: serde_json::Value) -> Manifest {
        let mut manifest = json!({
            "format": super::BACKUP_FORMAT,
            "version": 1,
            "appVersion": "2.55.0",
            "created": "2026-12-30",
            "includesCatalog": true,
        });
        if !library.is_null() {
            manifest["library"] = library;
        }
        serde_json::from_value(manifest).unwrap()
    }

    /// Trap 1 of the libraries plan: a backup of one library must not replace another.
    #[test]
    fn a_backup_replaces_only_its_own_library_or_an_empty_one() {
        let weddings = manifest(json!({ "id": "w", "name": "Weddings" }));
        assert!(weddings.fits("w", false, false));
        assert!(!weddings.fits("other", false, false));
        assert!(!weddings.fits("first", true, false));
        assert!(weddings.fits("other", true, true));

        let old = manifest(serde_json::Value::Null);
        assert!(old.includes_library);
        assert_eq!(old.library_name(), "My Library");
        assert!(old.fits("first", true, false));
        assert!(!old.fits("w", false, false));
    }

    #[test]
    fn restored_albums_leave_the_sftp_servers_alone() {
        let folder = tempfile::tempdir().unwrap();
        let (staged, live) = (folder.path().join("staged"), folder.path().join("live"));
        for (path, content) in [
            (live.join("albums.json"), "old"),
            (live.join("publish/old.json"), "old"),
            (live.join("sftp_servers.json"), "mine"),
            (staged.join("albums.json"), "new"),
            (staged.join("publish/new.json"), "new"),
            (staged.join("sftp_servers.json"), "backup"),
        ] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }

        replace_albums(&staged, &live).unwrap();

        let read = |name: &str| fs::read_to_string(live.join(name)).unwrap();
        assert_eq!(read("albums.json"), "new");
        assert_eq!(read("publish/new.json"), "new");
        assert!(!live.join("publish/old.json").exists());
        assert_eq!(read("sftp_servers.json"), "mine");
    }

    #[test]
    fn a_backup_restored_as_a_new_library_has_its_folders_albums_and_catalog() {
        let folder = tempfile::tempdir().unwrap();
        let (data, staging) = (folder.path().join("data"), folder.path().join("staging"));
        fs::create_dir_all(staging.join(ALBUMS_FOLDER)).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(staging.join(ALBUMS_FOLDER).join("albums.json"), "albums").unwrap();
        fs::write(staging.join(CATALOG_FILE), "").unwrap();
        crate::library::open(&data).unwrap();
        let new_library = NewLibrary {
            name: "Weddings".to_string(),
            location: folder.path().to_string_lossy().into_owned(),
        };
        let settings = json!({
            "theme": "dark",
            "rootFolders": ["/weddings"],
            "catalogDirectory": "/elsewhere",
        });

        let id = restore_as_new_library(&data, &new_library, settings, &staging).unwrap();
        crate::library::known::switch_to(&data, &id).unwrap();

        let library = crate::library::open(&data).unwrap();
        assert_eq!(library.folder(), folder.path().join("Weddings"));
        assert_eq!(
            library.with_library_settings(json!({})).unwrap(),
            json!({ "rootFolders": ["/weddings"] })
        );
        assert!(library.albums_dir().join("albums.json").is_file());
        assert!(library.folder().join(CATALOG_FILE).is_file());
        // An existing folder is never written over.
        assert!(restore_as_new_library(&data, &new_library, json!({}), &staging).is_err());
    }

    /// User folders survive a backup and restore with their subfolders, and entries outside
    /// them (or leaving the folder) are not written.
    #[test]
    fn folders_round_trip_through_the_zip() {
        let directory =
            std::env::temp_dir().join(format!("tir-settings-backup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        let luts = directory.join("data").join("luts");
        fs::create_dir_all(luts.join("Film")).unwrap();
        fs::write(luts.join("Film").join("warm.cube"), b"LUT").unwrap();
        let backup = directory.join("backup.zip");

        let mut writer = ZipWriter::new(fs::File::create(&backup).unwrap());
        add_folder(&mut writer, &luts, "luts").unwrap();
        add_file(&mut writer, "settings.json", b"{}").unwrap();
        add_file(&mut writer, "notes.txt", b"ignored").unwrap();
        add_file(&mut writer, "../escape.json", b"ignored").unwrap();
        writer.finish().unwrap();

        let staging = directory.join("staging");
        let mut archive = ZipArchive::new(fs::File::open(&backup).unwrap()).unwrap();
        extract(&mut archive, &staging).unwrap();

        assert_eq!(
            fs::read(staging.join("luts").join("Film").join("warm.cube")).unwrap(),
            b"LUT"
        );
        assert_eq!(fs::read(staging.join("settings.json")).unwrap(), b"{}");
        assert!(!staging.join("notes.txt").exists());
        assert!(!directory.join("escape.json").exists());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn only_user_files_are_restored() {
        assert!(is_restorable(Path::new("settings.json")));
        assert!(is_restorable(Path::new("library-catalog.sqlite3")));
        assert!(is_restorable(Path::new("presets/presets.json")));
        assert!(is_restorable(Path::new("luts/Film/warm.cube")));
        // Albums' publish records (item 77) go with the albums.
        assert!(is_restorable(Path::new("albums/publish/album-id.json")));
        assert!(!is_restorable(Path::new("presets")));
        assert!(!is_restorable(Path::new("settings.json/x")));
        assert!(!is_restorable(Path::new("manifest.json")));
        assert!(!is_restorable(Path::new("models/lama_fp16.onnx")));
        assert!(!is_restorable(Path::new("restore-backups/old.zip")));
    }

    #[test]
    fn a_restore_keeps_this_machines_locations_and_hardware() {
        let restored = json!({
            "theme": "light",
            "catalogDirectory": "/Volumes/Other/catalog",
            "aiProvider": "cuda",
            "modelsDirectory": "/Volumes/Other/models",
        });
        let current = json!({
            "theme": "dark",
            "catalogDirectory": "/Users/me/catalog",
            "aiProvider": "cpu",
            "aiGpuAcceleration": false,
        });

        let merged = merge_machine_settings(restored, &current);

        assert_eq!(merged["theme"], "light");
        assert_eq!(merged["catalogDirectory"], "/Users/me/catalog");
        assert_eq!(merged["aiProvider"], "cpu");
        assert_eq!(merged["aiGpuAcceleration"], false);
        assert!(merged.get("modelsDirectory").is_none());
    }
}
