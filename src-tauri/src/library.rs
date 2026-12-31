//! The open library (Plan item 171): how photos are organised, in a folder of its own with
//! `library.json`, `albums/` and, unless the user moved it, the catalog. Edits, ratings and
//! keywords stay with the photo; every other setting belongs to the app.
//!
//! `libraries.json` in the data folder names the known libraries and the open one. It is read
//! once: the open library stays the same until the app ends, so a late save cannot reach
//! another library. A library that cannot be read is an error for as long, never an empty one:
//! what a save would then write is not what the user had.
//!
//! `known` keeps the list and switches: it names another library in the list, and the app starts
//! again. `changes` lets a library follow the renames and moves made while it was closed.

pub mod changes;
pub mod known;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, Manager};

use crate::app_settings::{AppSettings, SETTINGS_FILE};
use crate::file_management::{copy_file_atomically, write_file_atomically};

const LIST_FILE: &str = "libraries.json";
const LIBRARY_FILE: &str = "library.json";
/// `settings.json` as it was before the first library, for going back to an older version.
const SETTINGS_BEFORE_LIBRARIES_FILE: &str = "settings.before-libraries.json";
const ALBUMS_FOLDER: &str = "albums";
/// The version of both files.
const FORMAT_VERSION: u32 = 1;
pub const FIRST_LIBRARY_NAME: &str = "My Library";

/// The settings kept in `library.json`; `settings.json` holds all the others.
const LIBRARY_SETTINGS: &[&str] = &[
    "rootFolders",
    "lastRootPath",
    "pinnedFolders",
    "folderIcons",
    "lastFolderState",
    "imageStacks",
    "targetAlbumId",
    "catalogDirectory",
    "sortCriteria",
    "filterCriteria",
    "lastImportSettings",
];

type SettingsMap = Map<String, Value>;

#[derive(Serialize, Deserialize)]
struct LibraryList {
    version: u32,
    /// The id of the open library.
    current: String,
    libraries: Vec<LibraryEntry>,
}

#[derive(Serialize, Deserialize)]
struct LibraryEntry {
    id: String,
    name: String,
    /// `None` for the first library, which lives in the data folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<PathBuf>,
    /// Another library was open since its index was up to date, so the photos both hold may have
    /// other ratings and keywords by now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    needs_rescan: bool,
}

impl LibraryEntry {
    fn folder(&self, data_dir: &Path) -> PathBuf {
        self.folder
            .clone()
            .unwrap_or_else(|| data_dir.to_path_buf())
    }

    /// The library, unless its folder is gone or now holds another one.
    fn open(&self, data_dir: &Path) -> Result<Library, String> {
        let library = open_folder(self.folder(data_dir))?;
        if library.id == self.id {
            Ok(library)
        } else {
            Err(format!(
                "{} now holds another library ({}) in place of {}",
                library.folder.display(),
                library.name(),
                self.name
            ))
        }
    }
}

#[derive(Serialize, Deserialize)]
struct LibraryFile {
    version: u32,
    id: String,
    name: String,
    settings: SettingsMap,
}

#[derive(Debug)]
pub struct Library {
    id: String,
    /// Held while `library.json` is written, so a rename and a save of the settings keep both.
    name: Mutex<String>,
    folder: PathBuf,
}

/// Why a file could not be read. Only a damaged one may be put aside and made anew.
enum ReadError {
    Unreadable(String),
    Newer(String),
    Damaged(String),
}

impl From<ReadError> for String {
    fn from(error: ReadError) -> Self {
        let (ReadError::Unreadable(message)
        | ReadError::Newer(message)
        | ReadError::Damaged(message)) = error;
        message
    }
}

impl Library {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> String {
        self.name.lock().unwrap().clone()
    }

    /// The library's folder, which holds the catalog unless the user moved it.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn albums_dir(&self) -> PathBuf {
        self.folder.join(ALBUMS_FOLDER)
    }

    /// The app's settings with this library's. Library settings among `app_settings` (saved by
    /// an older version) are dropped, also where `library.json` leaves out an empty one.
    pub fn with_library_settings(&self, app_settings: Value) -> Result<Value, String> {
        let file: LibraryFile = read_versioned(&self.folder.join(LIBRARY_FILE))?;
        let (mut merged, _) = split_settings(app_settings);
        merged.extend(file.settings);
        Ok(Value::Object(merged))
    }

    /// Writes this library's part of `settings` to `library.json` and the rest to
    /// `settings_path`, each only when it changed.
    pub fn save_settings(
        &self,
        settings: &AppSettings,
        settings_path: &Path,
    ) -> Result<(), String> {
        let settings = serde_json::to_value(settings).map_err(|error| error.to_string())?;
        let (app_settings, library_settings) = split_settings(settings);
        let name = self.name.lock().unwrap();
        write_library_file(
            &self.folder,
            &LibraryFile {
                version: FORMAT_VERSION,
                id: self.id.clone(),
                name: name.clone(),
                settings: library_settings,
            },
        )?;
        write_json_if_changed(settings_path, &app_settings)
    }

    fn rename(&self, new_name: &str) -> Result<(), String> {
        let mut name = self.name.lock().unwrap();
        let mut file: LibraryFile = read_versioned(&self.folder.join(LIBRARY_FILE))?;
        file.name = new_name.to_string();
        write_library_file(&self.folder, &file)?;
        *name = file.name;
        Ok(())
    }
}

/// Makes a library in `folder`, which is new or empty, with the library part of `settings`.
pub fn create_in(folder: &Path, name: &str, settings: Value) -> Result<Library, String> {
    if fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(format!("{} already exists", folder.display()));
    }
    fs::create_dir_all(folder)
        .map_err(|error| format!("{} cannot be made: {error}", folder.display()))?;
    write_new_library(folder, name, split_settings(settings).1)?;
    open_folder(folder.to_path_buf())
}

fn write_new_library(folder: &Path, name: &str, settings: SettingsMap) -> Result<(), String> {
    write_library_file(
        folder,
        &LibraryFile {
            version: FORMAT_VERSION,
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            settings,
        },
    )
}

/// The app's settings in `settings`, without any library's.
pub fn without_library_settings(settings: Value) -> Value {
    Value::Object(split_settings(settings).0)
}

/// The open library, or why it cannot be opened: the same answer until the app ends.
pub fn current(app_handle: &AppHandle) -> Result<&'static Library, String> {
    static OPEN: OnceLock<Result<Library, String>> = OnceLock::new();
    OPEN.get_or_init(|| {
        let data_dir = data_dir(app_handle)?;
        fs::create_dir_all(&data_dir).map_err(|error| error.to_string())?;
        open(&data_dir)
    })
    .as_ref()
    .map_err(Clone::clone)
}

pub fn data_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    app_handle
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())
}

/// Opens the library the list in `data_dir` names; without a list, makes the first one.
pub fn open(data_dir: &Path) -> Result<Library, String> {
    let list_path = data_dir.join(LIST_FILE);
    if !is_present(&list_path)? {
        return open_first(data_dir);
    }
    let list: LibraryList = read_versioned(&list_path)?;
    list.libraries
        .iter()
        .find(|entry| entry.id == list.current)
        .ok_or_else(|| format!("{} does not list the open library", list_path.display()))?
        .open(data_dir)
}

fn open_folder(folder: PathBuf) -> Result<Library, String> {
    let file: LibraryFile = read_versioned(&folder.join(LIBRARY_FILE))?;
    Ok(Library {
        id: file.id,
        name: Mutex::new(file.name),
        folder,
    })
}

/// Makes the data folder the first library, with the library settings `settings.json` held.
/// The list is written last, so an interrupted first launch starts over and keeps a
/// `library.json` already written.
fn open_first(data_dir: &Path) -> Result<Library, String> {
    if !is_present(&data_dir.join(LIBRARY_FILE))? {
        let (_, settings) = split_settings(settings_before_libraries(data_dir)?);
        write_new_library(data_dir, FIRST_LIBRARY_NAME, settings)?;
    }
    let library = open_folder(data_dir.to_path_buf())?;
    write_json_if_changed(
        &data_dir.join(LIST_FILE),
        &LibraryList {
            version: FORMAT_VERSION,
            current: library.id.clone(),
            libraries: vec![LibraryEntry {
                id: library.id.clone(),
                name: library.name(),
                folder: None,
                needs_rescan: false,
            }],
        },
    )?;
    Ok(library)
}

/// The settings saved before there were libraries, after keeping a copy of the file; the
/// defaults when there are none or they are damaged (`app_settings` then keeps the file too).
fn settings_before_libraries(data_dir: &Path) -> Result<Value, String> {
    let path = data_dir.join(SETTINGS_FILE);
    if is_present(&path)? {
        let kept = data_dir.join(SETTINGS_BEFORE_LIBRARIES_FILE);
        if !is_present(&kept)? {
            copy_file_atomically(&path, &kept)?;
        }
        if let Ok(settings @ Value::Object(_)) = parse_json(&read_text(&path)?) {
            return Ok(settings);
        }
    }
    serde_json::to_value(AppSettings::default()).map_err(|error| error.to_string())
}

/// The app's settings and the library's.
fn split_settings(settings: Value) -> (SettingsMap, SettingsMap) {
    let Value::Object(settings) = settings else {
        return Default::default();
    };
    settings
        .into_iter()
        .partition(|(key, _)| !LIBRARY_SETTINGS.contains(&key.as_str()))
}

fn write_library_file(folder: &Path, file: &LibraryFile) -> Result<(), String> {
    write_json_if_changed(&folder.join(LIBRARY_FILE), file)
}

fn write_json_if_changed(path: &Path, content: &impl Serialize) -> Result<(), String> {
    let json = serde_json::to_string_pretty(content).map_err(|error| error.to_string())?;
    if fs::read_to_string(path).is_ok_and(|current| current == json) {
        return Ok(());
    }
    write_file_atomically(path, json.as_bytes())
}

/// Reads JSON a text editor may have saved with a byte order mark.
pub fn parse_json(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
}

fn read_versioned<T: DeserializeOwned>(path: &Path) -> Result<T, ReadError> {
    let damaged = |error: serde_json::Error| {
        ReadError::Damaged(format!("{} is damaged: {error}", path.display()))
    };
    let text = read_text(path).map_err(ReadError::Unreadable)?;
    let content = parse_json(&text).map_err(damaged)?;
    let version = content.get("version").and_then(Value::as_u64);
    if version.is_some_and(|version| version > u64::from(FORMAT_VERSION)) {
        return Err(ReadError::Newer(format!(
            "{} was saved by a newer version of ThisIsRAW",
            path.display()
        )));
    }
    serde_json::from_value(content).map_err(damaged)
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| cannot_read(path, &error))
}

/// Whether `path` exists; an error when that cannot be told, as a file taken for missing would
/// be written anew.
fn is_present(path: &Path) -> Result<bool, String> {
    path.try_exists().map_err(|error| cannot_read(path, &error))
}

fn cannot_read(path: &Path, error: &std::io::Error) -> String {
    format!("{} cannot be read: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn data_dir_with(settings: &Value) -> TempDir {
        let data = tempfile::tempdir().unwrap();
        fs::write(data.path().join(SETTINGS_FILE), settings.to_string()).unwrap();
        data
    }

    fn read_value(path: PathBuf) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    /// A renamed setting would otherwise move back to `settings.json` unnoticed.
    #[test]
    fn every_library_setting_is_a_setting() {
        let settings = serde_json::to_value(AppSettings {
            // Left out of the file when there is none.
            target_album_id: Some("album".to_string()),
            ..AppSettings::default()
        })
        .unwrap();
        for key in LIBRARY_SETTINGS {
            assert!(settings.get(key).is_some(), "{key} is not a setting");
        }
    }

    #[test]
    fn the_first_launch_keeps_the_library_and_the_old_file() {
        let saved = json!({
            "rootFolders": ["/photos"],
            "pinnedFolders": ["/photos/best"],
            "imageStacks": [{ "id": "a" }],
            "catalogDirectory": "/fast/catalog",
            "theme": "dark",
        });
        let data = data_dir_with(&saved);

        let library = open(data.path()).unwrap();

        assert_eq!(library.folder(), data.path());
        assert_eq!(library.name(), FIRST_LIBRARY_NAME);
        let file = read_value(data.path().join(LIBRARY_FILE));
        assert_eq!(
            file["settings"],
            json!({
                "rootFolders": ["/photos"],
                "pinnedFolders": ["/photos/best"],
                "imageStacks": [{ "id": "a" }],
                "catalogDirectory": "/fast/catalog",
            })
        );
        assert_eq!(
            read_value(data.path().join(SETTINGS_BEFORE_LIBRARIES_FILE)),
            saved
        );
        assert_eq!(open(data.path()).unwrap().id, library.id);
    }

    #[test]
    fn a_fresh_install_starts_with_the_default_settings() {
        let data = tempfile::tempdir().unwrap();
        let library = open(data.path()).unwrap();
        let defaults = serde_json::to_value(AppSettings::default()).unwrap();

        assert_eq!(
            library.with_library_settings(defaults.clone()).unwrap(),
            defaults
        );
        assert!(!data.path().join(SETTINGS_BEFORE_LIBRARIES_FILE).exists());
    }

    /// The first launch ended after `library.json` was written, before the list was.
    #[test]
    fn an_interrupted_first_launch_keeps_the_library_already_written() {
        let data = data_dir_with(&json!({ "rootFolders": ["/photos"] }));
        let library = open(data.path()).unwrap();
        fs::remove_file(data.path().join(LIST_FILE)).unwrap();
        fs::write(data.path().join(SETTINGS_FILE), "{}").unwrap();

        assert_eq!(open(data.path()).unwrap().id, library.id);
        let settings = library.with_library_settings(json!({})).unwrap();
        assert_eq!(settings["rootFolders"], json!(["/photos"]));
    }

    #[test]
    fn saved_settings_are_split_and_read_back_whole() {
        let data = tempfile::tempdir().unwrap();
        let library = open(data.path()).unwrap();
        let settings_path = data.path().join(SETTINGS_FILE);
        let settings = AppSettings {
            root_folders: vec!["/photos".to_string()],
            target_album_id: Some("album".to_string()),
            theme: Some("light".to_string()),
            ..AppSettings::default()
        };

        library.save_settings(&settings, &settings_path).unwrap();

        let app_settings = read_value(settings_path);
        for key in LIBRARY_SETTINGS {
            assert!(app_settings.get(key).is_none(), "{key} is still app-wide");
        }
        assert_eq!(
            library.with_library_settings(app_settings).unwrap(),
            serde_json::to_value(&settings).unwrap()
        );
    }

    /// An older version writes the library settings into `settings.json` again.
    #[test]
    fn the_library_wins_over_settings_an_older_version_saved() {
        let data = data_dir_with(&json!({ "rootFolders": ["/photos"] }));
        let library = open(data.path()).unwrap();
        let settings = library
            .with_library_settings(json!({
                "rootFolders": [],
                "targetAlbumId": "old",
                "theme": "dark",
            }))
            .unwrap();
        assert_eq!(
            settings,
            json!({ "rootFolders": ["/photos"], "theme": "dark" })
        );
    }

    #[test]
    fn a_damaged_missing_or_newer_library_is_an_error_and_stays_as_it_is() {
        let data = data_dir_with(&json!({ "rootFolders": ["/photos"] }));
        open(data.path()).unwrap();
        let path = data.path().join(LIBRARY_FILE);

        for content in [
            "{ \"version\": 1, \"id\"",
            "",
            r#"{ "version": 2, "id": "a", "name": "A", "settings": {} }"#,
        ] {
            fs::write(&path, content).unwrap();
            assert!(open(data.path()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), content);
        }

        fs::remove_file(&path).unwrap();
        assert!(open(data.path()).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_library_in_its_own_folder_opens_from_there() {
        let data = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        open(other.path()).unwrap();
        let id = read_value(other.path().join(LIBRARY_FILE))["id"].clone();
        let list = json!({
            "version": 1,
            "current": id,
            "libraries": [{ "id": id, "name": "Weddings", "folder": other.path() }],
        });
        fs::write(data.path().join(LIST_FILE), list.to_string()).unwrap();

        let library = open(data.path()).unwrap();
        assert_eq!(library.folder(), other.path());
        assert_eq!(library.albums_dir(), other.path().join(ALBUMS_FOLDER));
    }
}
