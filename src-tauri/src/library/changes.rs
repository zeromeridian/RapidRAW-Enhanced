//! Renames, moves and deletions the closed libraries have not seen. The open library's albums
//! follow them at once; for every other known library they are noted in the data folder, so its
//! drive need not be connected, and followed when it opens.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};

use super::*;
use crate::path_changes::{PathChange, moved_by};

const CHANGES_FOLDER: &str = "library-changes";

/// The library's notes: one change per line, the oldest first.
fn notes_path(data_dir: &Path, id: &str) -> Result<PathBuf, String> {
    // The id comes from a file that may be someone else's, and becomes a file name here.
    let id = uuid::Uuid::parse_str(id).map_err(|error| format!("Library id {id}: {error}"))?;
    Ok(data_dir.join(CHANGES_FOLDER).join(format!("{id}.jsonl")))
}

/// Notes `change`, just made on disk, for every known library but the open one.
pub fn note(app_handle: &AppHandle, change: &PathChange) {
    let noted = data_dir(app_handle).and_then(|data_dir| {
        let open = current(app_handle)?;
        note_for_others(&data_dir, open.id(), change)
    });
    if let Err(error) = noted {
        log::warn!("Could not note a change for the other libraries: {error}");
    }
}

fn note_for_others(data_dir: &Path, open_id: &str, change: &PathChange) -> Result<(), String> {
    let others: Vec<String> = known::ids(data_dir)
        .into_iter()
        .filter(|id| id != open_id)
        .collect();
    if others.is_empty() {
        return Ok(());
    }
    let change = serde_json::to_string(change).map_err(|error| error.to_string())?;
    fs::create_dir_all(data_dir.join(CHANGES_FOLDER)).map_err(|error| error.to_string())?;
    // One library's failure does not keep the change from the others.
    others
        .iter()
        .map(|id| append_line(&notes_path(data_dir, id)?, &change))
        .fold(Ok(()), Result::and)
}

/// Begins with a line break, so a line cut off by a crash does not spoil this one.
fn append_line(path: &Path, line: &str) -> Result<(), String> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(format!("\n{line}\n").as_bytes()))
        .map_err(|error| format!("{} cannot be written: {error}", path.display()))
}

fn read_notes(path: &Path) -> Result<Vec<PathChange>, String> {
    let notes = match fs::read_to_string(path) {
        Ok(notes) => notes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(cannot_read(path, &error)),
    };
    Ok(notes
        .lines()
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            serde_json::from_str(line)
                .inspect_err(|error| eprintln!("{} has a damaged line: {error}", path.display()))
                .ok()
        })
        .collect())
}

/// Brings the open library up to date with the changes made while it was closed: its folders,
/// pins and stacks, then its albums and what is kept beside them. Runs at launch, before anything
/// reads them; notes that could not be followed stay for the next launch.
pub fn follow_noted(app_handle: &AppHandle) -> Result<(), String> {
    let library = current(app_handle)?;
    let path = notes_path(&data_dir(app_handle)?, library.id())?;
    let changes = read_notes(&path)?;
    if !changes.is_empty() {
        library.follow_moves(&changes)?;
        crate::file_management::follow_path_changes(app_handle, &changes)?;
    }
    match fs::remove_file(&path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.to_string()),
        _ => Ok(()),
    }
}

impl Library {
    /// Moves every path in `library.json` along with `changes`.
    fn follow_moves(&self, changes: &[PathChange]) -> Result<(), String> {
        let _name = self.name.lock().unwrap();
        let mut file: LibraryFile = read_versioned(&self.folder.join(LIBRARY_FILE))?;
        file.settings = move_keys_and_values(file.settings, changes);
        write_library_file(&self.folder, &file)
    }
}

fn move_keys_and_values(map: SettingsMap, changes: &[PathChange]) -> SettingsMap {
    map.into_iter()
        .map(|(key, value)| {
            let key = moved_by(changes, &key).unwrap_or(key);
            (key, move_paths(value, changes))
        })
        .collect()
}

/// Texts that are no path in a moved folder and name no renamed photo stay as they are.
fn move_paths(value: Value, changes: &[PathChange]) -> Value {
    match value {
        Value::String(text) => Value::String(moved_by(changes, &text).unwrap_or(text)),
        Value::Array(values) => values
            .into_iter()
            .map(|value| move_paths(value, changes))
            .collect(),
        Value::Object(map) => Value::Object(move_keys_and_values(map, changes)),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::{HashMap, HashSet};

    /// A path as the platform joins it.
    fn joined(folder: &str, name: &str) -> String {
        Path::new(folder).join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn a_change_is_noted_for_every_library_but_the_open_one_and_read_in_order() {
        let data = tempfile::tempdir().unwrap();
        let place = tempfile::tempdir().unwrap();
        let first = open(data.path()).unwrap();
        let other = known::create("Weddings", place.path(), json!({})).unwrap();
        let other_id = known::add(data.path(), other.folder()).unwrap();
        // Its drive need not be connected.
        fs::remove_dir_all(other.folder()).unwrap();

        let rename = PathChange::renamed(HashMap::from([("/a/1".into(), "/a/2".into())]));
        note_for_others(data.path(), first.id(), &rename).unwrap();
        let path = notes_path(data.path(), &other_id).unwrap();
        // As a crash leaves it.
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"\n{\"renames\":{\"/a").unwrap();
        note_for_others(
            data.path(),
            first.id(),
            &PathChange::folder_moved("/a", "/b"),
        )
        .unwrap();

        let changes = read_notes(&path).unwrap();
        assert_eq!(changes.len(), 2);
        assert_eq!(moved_by(&changes, "/a/1"), Some(joined("/b", "2")));
        let own = notes_path(data.path(), first.id()).unwrap();
        assert!(read_notes(&own).unwrap().is_empty());
    }

    #[test]
    fn an_id_cannot_name_a_file_elsewhere() {
        assert!(notes_path(Path::new("/data"), "../settings").is_err());
    }

    #[test]
    fn folders_pins_icons_and_stacks_follow_and_other_settings_stay() {
        let data = tempfile::tempdir().unwrap();
        let photo = joined("/photos/2024", "1.raf");
        let library = create_in(
            &data.path().join("library"),
            "Weddings",
            json!({
                "rootFolders": ["/photos/2024", "/other"],
                "pinnedFolders": [joined("/photos/2024", "May")],
                "folderIcons": { "/photos/2024": "camera" },
                "imageStacks": [{ "id": "s", "paths": [photo], "coverPath": photo }],
                "sortCriteria": { "key": "name", "order": "asc" },
            }),
        )
        .unwrap();

        library
            .follow_moves(&[
                PathChange::folder_moved("/photos/2024", "/photos/Weddings"),
                PathChange::renamed(HashMap::from([(
                    joined("/photos/Weddings", "1.raf"),
                    joined("/photos/Weddings", "one.raf"),
                )])),
                PathChange::deleted(HashSet::from(["/other".to_owned()])),
            ])
            .unwrap();

        let photo = joined("/photos/Weddings", "one.raf");
        assert_eq!(
            library.with_library_settings(json!({})).unwrap(),
            json!({
                "rootFolders": ["/photos/Weddings", "/other"],
                "pinnedFolders": [joined("/photos/Weddings", "May")],
                "folderIcons": { "/photos/Weddings": "camera" },
                "imageStacks": [{ "id": "s", "paths": [photo], "coverPath": photo }],
                "sortCriteria": { "key": "name", "order": "asc" },
            })
        );
        assert_eq!(
            open_folder(library.folder.clone()).unwrap().name(),
            "Weddings"
        );
    }
}
