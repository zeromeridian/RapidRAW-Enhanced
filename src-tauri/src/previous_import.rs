//! Previous Import (Plan item 138, follow-up 2d): the photos of the last import, as in Lightroom
//! Classic. An import empties the list when it starts and adds each photo once it is imported, so
//! a cancelled import keeps what it did. The list is kept beside `albums.json` (the settings
//! backup saves the whole albums folder) and follows renames, moves and deletions as albums do,
//! under the same lock.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::file_management::{albums_dir, lock_albums, write_file_atomically};

const PREVIOUS_IMPORT_FILE: &str = "previous_import.json";
/// The version the file is written with.
const PREVIOUS_IMPORT_VERSION: u32 = 1;
/// Sent with a photo's path each time an import adds it.
const PHOTO_ADDED_EVENT: &str = "previous-import-added";

#[derive(Serialize, Deserialize)]
struct PreviousImportFile {
    version: u32,
    photos: Vec<String>,
}

fn file_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    Ok(albums_dir(app_handle)?.join(PREVIOUS_IMPORT_FILE))
}

/// The photos of the last import; `None` before the first import.
fn read(path: &Path) -> Result<Option<Vec<String>>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let file: PreviousImportFile =
        serde_json::from_str(&content).map_err(|error| error.to_string())?;
    Ok(Some(file.photos))
}

fn write(path: &Path, photos: Vec<String>) -> Result<(), String> {
    let file = PreviousImportFile {
        version: PREVIOUS_IMPORT_VERSION,
        photos,
    };
    let json = serde_json::to_string_pretty(&file).map_err(|error| error.to_string())?;
    write_file_atomically(path, json.as_bytes())
}

/// Empties the list for an import that starts.
pub(crate) fn start(app_handle: &AppHandle) -> Result<(), String> {
    let path = file_path(app_handle)?;
    let _guard = lock_albums();
    write(&path, Vec::new())
}

/// Adds a photo the running import made, then tells the frontend.
pub(crate) fn add(app_handle: &AppHandle, photo: &str) -> Result<(), String> {
    let path = file_path(app_handle)?;
    {
        let _guard = lock_albums();
        let mut photos = read(&path)?.unwrap_or_default();
        photos.push(photo.to_owned());
        write(&path, photos)?;
    }
    let _ = app_handle.emit(PHOTO_ADDED_EVENT, photo);
    Ok(())
}

/// Lets `follow` move and drop the list's photos (`sync_album_path_changes`, which holds the
/// album lock); written only when it changed something.
pub(crate) fn follow_path_changes(
    app_handle: &AppHandle,
    follow: impl FnOnce(&mut Vec<String>) -> bool,
) {
    let Ok(path) = file_path(app_handle) else {
        return;
    };
    if let Ok(Some(mut photos)) = read(&path)
        && follow(&mut photos)
        && let Err(error) = write(&path, photos)
    {
        log::warn!("Could not update Previous Import: {error}");
    }
}

/// The photos of the last import, in import order; `None` before the first import.
#[tauri::command]
pub fn get_previous_import(app_handle: AppHandle) -> Result<Option<Vec<String>>, String> {
    let path = file_path(&app_handle)?;
    let _guard = lock_albums();
    read(&path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_missing_before_the_first_import_and_keeps_its_order() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join(PREVIOUS_IMPORT_FILE);
        assert_eq!(read(&path).unwrap(), None);

        write(&path, Vec::new()).unwrap();
        assert_eq!(read(&path).unwrap(), Some(Vec::new()));

        let photos = vec!["/photos/b.raf".to_owned(), "/photos/a.raf".to_owned()];
        write(&path, photos.clone()).unwrap();
        assert_eq!(read(&path).unwrap(), Some(photos));
    }
}
