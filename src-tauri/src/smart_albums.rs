//! Smart albums (Plan item 78): albums whose photos are found by rules (`utils/libraryRules.ts`)
//! instead of being added. They are saved in their own file beside `albums.json`, so an older
//! build still reads the plain albums and simply shows no smart albums; the settings backup saves
//! the whole albums folder. The frontend checks and cleans the rules; this only stores them.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::AppHandle;

use crate::file_management::{albums_dir, write_file_atomically};

const SMART_ALBUMS_FILE: &str = "smart_albums.json";
/// The version the file is written with; a newer file is still read, field by field.
const SMART_ALBUMS_VERSION: u32 = 1;

/// One smart album. Its group is named by `parent_id`: the plain album tree stays unchanged, and
/// a smart album whose group is gone shows at the top level.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SmartAlbum {
    id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent_id: Option<String>,
    /// The rule tree (`LibraryRuleSet`), kept as written.
    rules: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SmartAlbumsFile {
    version: u32,
    smart_albums: Vec<SmartAlbum>,
}

/// Serializes reads and writes of the file, as `ALBUMS_LOCK` does for `albums.json`.
static SMART_ALBUMS_LOCK: Mutex<()> = Mutex::new(());

fn smart_albums_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    Ok(albums_dir(app_handle)?.join(SMART_ALBUMS_FILE))
}

fn read_smart_albums(path: &Path) -> Result<Vec<SmartAlbum>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let file: SmartAlbumsFile =
        serde_json::from_str(&content).map_err(|error| error.to_string())?;
    Ok(file.smart_albums)
}

fn write_smart_albums(path: &Path, smart_albums: Vec<SmartAlbum>) -> Result<(), String> {
    let file = SmartAlbumsFile {
        version: SMART_ALBUMS_VERSION,
        smart_albums,
    };
    let json = serde_json::to_string_pretty(&file).map_err(|error| error.to_string())?;
    write_file_atomically(path, json.as_bytes())
}

#[tauri::command]
pub fn get_smart_albums(app_handle: AppHandle) -> Result<Vec<SmartAlbum>, String> {
    let path = smart_albums_path(&app_handle)?;
    let _guard = SMART_ALBUMS_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    read_smart_albums(&path)
}

#[tauri::command]
pub fn save_smart_albums(
    smart_albums: Vec<SmartAlbum>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let path = smart_albums_path(&app_handle)?;
    let _guard = SMART_ALBUMS_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    write_smart_albums(&path, smart_albums)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn smart_albums_round_trip_and_a_missing_file_holds_none() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join(SMART_ALBUMS_FILE);
        assert!(read_smart_albums(&path).unwrap().is_empty());

        let smart_albums = vec![
            SmartAlbum {
                id: "s1".to_owned(),
                name: "Five stars".to_owned(),
                icon: None,
                parent_id: Some("group".to_owned()),
                rules: json!({"version": 1, "match": "all", "rules": [
                    {"field": "rating", "operator": "is", "values": ["5"]}
                ]}),
            },
            SmartAlbum {
                id: "s2".to_owned(),
                name: "Everything".to_owned(),
                icon: Some("star".to_owned()),
                parent_id: None,
                rules: json!({"version": 1, "match": "all", "rules": []}),
            },
        ];
        write_smart_albums(&path, smart_albums.clone()).unwrap();
        assert_eq!(read_smart_albums(&path).unwrap(), smart_albums);

        let written: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written["version"], SMART_ALBUMS_VERSION);
        assert_eq!(written["smartAlbums"][0]["parentId"], "group");
        assert!(written["smartAlbums"][1].get("parentId").is_none());
    }

    #[test]
    fn a_newer_file_with_more_fields_is_still_read() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join(SMART_ALBUMS_FILE);
        std::fs::write(
            &path,
            r#"{"version": 2, "futureSetting": true, "smartAlbums": [
                {"id": "s1", "name": "Later", "rules": {}, "sortOrder": "date"}
            ]}"#,
        )
        .unwrap();
        let smart_albums = read_smart_albums(&path).unwrap();
        assert_eq!(smart_albums.len(), 1);
        assert_eq!(smart_albums[0].name, "Later");
    }
}
