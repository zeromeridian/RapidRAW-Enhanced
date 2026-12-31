//! The known libraries (`libraries.json`, the most recently opened first): New, Open, Rename,
//! Remove from List, and switching. Switching only names the library to open; the frontend then
//! starts the app again. No command here deletes a library's files.

use std::sync::MutexGuard;

use super::*;
use crate::app_state::AppState;
use crate::blocking_command::{run_blocking, run_in_file_order};

/// Held while the list is changed.
static LIST: Mutex<()> = Mutex::new(());

/// A library in the list, as the File menu and Settings show it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownLibrary {
    id: String,
    name: String,
    folder: String,
    is_open: bool,
    /// Lives in the data folder, and so stays in the list.
    is_first: bool,
    /// Its folder can be reached and holds it.
    is_available: bool,
    /// The names of the libraries that hold some of the same folders.
    shares_folders_with: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Libraries {
    libraries: Vec<KnownLibrary>,
    /// Why the library named in the list could not be opened at launch.
    error: Option<String>,
    /// The user wants to choose the library at launch, and this launch is not one the app made
    /// itself or to show a photo.
    choose_at_launch: bool,
}

/// Work that would be lost if the app ended now. The Library's background tasks
/// (`background_activity`) are not: they go on when their folder or library opens again.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UnfinishedJob {
    Import,
    /// An export or a Publish.
    Export,
    PresetBatch,
    BackgroundAi,
    DuplicateSearch,
    KeywordChange,
}

fn lock_list() -> MutexGuard<'static, ()> {
    LIST.lock().unwrap_or_else(|error| error.into_inner())
}

/// Changes the list, unless `change` fails. A damaged list is put aside and starts again with
/// the first library, so the user can always get back into the app.
fn change_list<T>(
    data_dir: &Path,
    change: impl FnOnce(&mut LibraryList) -> Result<T, String>,
) -> Result<T, String> {
    let _guard = lock_list();
    let path = data_dir.join(LIST_FILE);
    let mut list: LibraryList = match read_versioned(&path) {
        Err(ReadError::Damaged(error)) => {
            log::error!("{error}; the list of libraries starts again");
            fs::rename(&path, path.with_extension("json.broken"))
                .map_err(|error| error.to_string())?;
            open_first(data_dir)?;
            read_versioned(&path)?
        }
        read => read?,
    };
    let result = change(&mut list)?;
    write_json_if_changed(&path, &list)?;
    Ok(result)
}

/// The list as it is; with a damaged list only the first library.
fn read_list(data_dir: &Path) -> Vec<LibraryEntry> {
    let _guard = lock_list();
    match read_versioned::<LibraryList>(&data_dir.join(LIST_FILE)) {
        Ok(list) => list.libraries,
        Err(_) => open_folder(data_dir.to_path_buf())
            .map(|library| LibraryEntry {
                name: library.name(),
                id: library.id,
                folder: None,
                needs_rescan: false,
            })
            .into_iter()
            .collect(),
    }
}

fn is_same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The folders `library.json` in `folder` adds to the library; none when it cannot be read.
fn root_folders(folder: &Path) -> Vec<PathBuf> {
    let Ok(file) = read_versioned::<LibraryFile>(&folder.join(LIBRARY_FILE)) else {
        return Vec::new();
    };
    file.settings
        .get("rootFolders")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|root| root.as_str().map(PathBuf::from))
        .collect()
}

/// Whether a photo can be in both: one of the folders is the other or lies in it.
fn overlap(roots: &[PathBuf], others: &[PathBuf]) -> bool {
    roots.iter().any(|root| {
        others
            .iter()
            .any(|other| root.starts_with(other) || other.starts_with(root))
    })
}

fn known_libraries(data_dir: &Path, open_id: Option<&str>) -> Vec<KnownLibrary> {
    let entries = read_list(data_dir);
    let roots: Vec<Vec<PathBuf>> = entries
        .iter()
        .map(|entry| root_folders(&entry.folder(data_dir)))
        .collect();
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| KnownLibrary {
            id: entry.id.clone(),
            name: entry.name.clone(),
            folder: entry.folder(data_dir).to_string_lossy().into_owned(),
            is_open: open_id == Some(entry.id.as_str()),
            is_first: entry.folder.is_none(),
            is_available: entry.open(data_dir).is_ok(),
            shares_folders_with: entries
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index && overlap(&roots[index], &roots[*other]))
                .map(|(_, other)| other.name.clone())
                .collect(),
        })
        .collect()
}

/// `name` as a folder can be named on every platform, so a library can move between them.
fn check_folder_name(name: &str) -> Result<(), String> {
    let is_allowed = !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c));
    if is_allowed {
        Ok(())
    } else {
        Err(
            r#"A library's name cannot start or end with a dot or contain < > : " / \ | ? *"#
                .into(),
        )
    }
}

/// Makes a library named `name` in a new folder of that name in `location`, with the library
/// part of `settings`. `add` puts it in the list.
pub fn create(name: &str, location: &Path, settings: Value) -> Result<Library, String> {
    let name = name.trim();
    check_folder_name(name)?;
    create_in(&location.join(name), name, settings)
}

/// Puts the library in `folder` in the list and returns its id. A known library found in
/// another place has moved there; when it is still in the old place too, this one is a copy and
/// gets an id of its own.
pub fn add(data_dir: &Path, folder: &Path) -> Result<String, String> {
    if !is_present(&folder.join(LIBRARY_FILE))? {
        return Err(format!(
            "{} is not a ThisIsRAW library (it holds no {LIBRARY_FILE})",
            folder.display()
        ));
    }
    let library = open_folder(folder.to_path_buf())?;
    change_list(data_dir, |list| {
        if let Some(entry) = list
            .libraries
            .iter_mut()
            .find(|entry| is_same_folder(&entry.folder(data_dir), folder))
        {
            entry.id = library.id.clone();
            entry.name = library.name();
            return Ok(library.id);
        }
        let mut id = library.id.clone();
        if let Some(entry) = list.libraries.iter_mut().find(|entry| entry.id == id) {
            if entry.folder.is_some() && entry.open(data_dir).is_err() {
                entry.folder = Some(folder.to_path_buf());
                entry.name = library.name();
                return Ok(id);
            }
            let mut file: LibraryFile = read_versioned(&folder.join(LIBRARY_FILE))?;
            file.id = uuid::Uuid::new_v4().to_string();
            write_library_file(folder, &file)?;
            id = file.id;
        }
        list.libraries.push(LibraryEntry {
            id: id.clone(),
            name: library.name(),
            folder: Some(folder.to_path_buf()),
            needs_rescan: false,
        });
        Ok(id)
    })
}

/// Names the library to open from the next launch on, once it is sure to open.
pub fn switch_to(data_dir: &Path, id: &str) -> Result<(), String> {
    change_list(data_dir, |list| {
        let index = list
            .libraries
            .iter()
            .position(|entry| entry.id == id)
            .ok_or("This library is no longer in the list")?;
        let mut entry = list.libraries.remove(index);
        let library = entry.open(data_dir)?;
        let file: LibraryFile = read_versioned(&library.folder.join(LIBRARY_FILE))?;
        let catalog = file
            .settings
            .get("catalogDirectory")
            .and_then(Value::as_str);
        crate::library_catalog::check_readable(
            catalog
                .map(str::trim)
                .filter(|directory| !directory.is_empty())
                .map_or(library.folder(), Path::new),
        )?;
        entry.needs_rescan |= list.current != id;
        list.current.clone_from(&entry.id);
        list.libraries.insert(0, entry);
        Ok(())
    })
}

/// Renames a library; its folder keeps its name.
fn rename(data_dir: &Path, open: Option<&Library>, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("The library needs a name".to_string());
    }
    change_list(data_dir, |list| {
        let entry = list
            .libraries
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or("This library is no longer in the list")?;
        match open.filter(|library| library.id == id) {
            Some(library) => library.rename(name)?,
            None => entry.open(data_dir)?.rename(name)?,
        }
        entry.name = name.to_string();
        Ok(())
    })
}

/// Takes a library out of the list. Its files stay.
fn remove(data_dir: &Path, id: &str) -> Result<(), String> {
    change_list(data_dir, |list| {
        if list.current == id {
            return Err("The open library cannot be removed from the list".to_string());
        }
        list.libraries
            .retain(|entry| entry.id != id || entry.folder.is_none());
        Ok(())
    })
}

/// The ids of the known libraries.
pub fn ids(data_dir: &Path) -> Vec<String> {
    read_list(data_dir)
        .into_iter()
        .map(|entry| entry.id)
        .collect()
}

/// The folders the open library has in common with others, when another one was open since they
/// were last read (`LibraryEntry::needs_rescan`). A library that cannot be reached is left out.
pub fn folders_to_rescan(app_handle: &AppHandle) -> Result<Vec<PathBuf>, String> {
    Ok(shared_folders_to_rescan(
        &data_dir(app_handle)?,
        current(app_handle)?.id(),
    ))
}

fn shared_folders_to_rescan(data_dir: &Path, open_id: &str) -> Vec<PathBuf> {
    let (open, others): (Vec<_>, Vec<_>) = read_list(data_dir)
        .into_iter()
        .partition(|entry| entry.id == open_id);
    let Some(open) = open.first().filter(|entry| entry.needs_rescan) else {
        return Vec::new();
    };
    let roots = root_folders(&open.folder(data_dir));
    let other_roots: Vec<PathBuf> = others
        .iter()
        .flat_map(|entry| root_folders(&entry.folder(data_dir)))
        .collect();
    let mut shared: Vec<PathBuf> = roots
        .iter()
        .flat_map(|root| {
            // The part both hold is the inner one of the two folders.
            other_roots.iter().filter_map(move |other| {
                if root.starts_with(other) {
                    Some(root.clone())
                } else {
                    other.starts_with(root).then(|| other.clone())
                }
            })
        })
        .collect();
    shared.sort();
    // An outer folder comes before those in it and covers them.
    shared.dedup_by(|inner, outer| inner.starts_with(&*outer));
    shared
}

/// The open library's shared folders were read again.
pub fn note_rescanned(app_handle: &AppHandle) -> Result<(), String> {
    let open = current(app_handle)?;
    set_rescanned(&data_dir(app_handle)?, open.id())
}

fn set_rescanned(data_dir: &Path, id: &str) -> Result<(), String> {
    change_list(data_dir, |list| {
        if let Some(entry) = list.libraries.iter_mut().find(|entry| entry.id == id) {
            entry.needs_rescan = false;
        }
        Ok(())
    })
}

/// Every known library's name and `albums` folder, or `None` for one that cannot be reached.
pub fn albums_dirs(app_handle: &AppHandle) -> Result<Vec<(String, Option<PathBuf>)>, String> {
    let data_dir = data_dir(app_handle)?;
    Ok(read_list(&data_dir)
        .into_iter()
        .map(|entry| {
            let library = entry.open(&data_dir).ok();
            (entry.name, library.map(|library| library.albums_dir()))
        })
        .collect())
}

/// Whether `path`, or its nearest folder that exists, is on a network drive, where the catalog
/// (SQLite with a write-ahead log) is not safe. `false` where that cannot be told.
fn is_on_network_drive(path: &Path) -> bool {
    let Some(existing) = path.ancestors().find(|folder| folder.exists()) else {
        return false;
    };
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::os::unix::ffi::OsStrExt;

        let Ok(existing) = std::ffi::CString::new(existing.as_os_str().as_bytes()) else {
            return false;
        };
        let mut info = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: `existing` ends with a zero byte, and `info` is read only once it was filled in.
        let info = unsafe {
            if libc::statfs(existing.as_ptr(), info.as_mut_ptr()) != 0 {
                return false;
            }
            info.assume_init()
        };
        #[cfg(target_os = "macos")]
        return info.f_flags & libc::MNT_LOCAL as u32 == 0;
        // NFS, SMB, CIFS and SMB 2 (`linux/magic.h`).
        #[cfg(target_os = "linux")]
        return matches!(info.f_type, 0x6969 | 0x517B | 0xFF53_4D42 | 0xFE53_4D42);
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    existing.to_string_lossy().starts_with(r"\\")
}

/// The known libraries and, when it could not be opened, why the current one is not.
#[tauri::command]
pub async fn get_libraries(app_handle: AppHandle) -> Result<Libraries, String> {
    run_blocking(move || {
        let open = current(&app_handle);
        let open_id = open.as_ref().ok().map(|library| library.id());
        let libraries = known_libraries(&data_dir(&app_handle)?, open_id);
        let state = app_handle.state::<AppState>();
        let choose_at_launch = open.is_ok()
            && libraries.len() > 1
            && crate::app_settings::settings_snapshot(&app_handle)?
                .ask_for_library_at_launch
                .unwrap_or(false)
            && !crate::launch_request::was_started_again()
            && state.initial_file_path.lock().unwrap().is_none()
            && state.pending_edit_session.lock().unwrap().is_none();
        Ok(Libraries {
            libraries,
            error: open.err(),
            choose_at_launch,
        })
    })
    .await
}

/// Makes an empty library in a new folder in `location` and returns its id.
#[tauri::command]
pub async fn create_library(
    name: String,
    location: String,
    app_handle: AppHandle,
) -> Result<String, String> {
    run_blocking(move || {
        let settings =
            serde_json::to_value(AppSettings::default()).map_err(|error| error.to_string())?;
        let library = create(&name, Path::new(&location), settings)?;
        add(&data_dir(&app_handle)?, library.folder())
    })
    .await
}

/// Adds the library in `folder` to the list and returns its id.
#[tauri::command]
pub async fn add_library(folder: String, app_handle: AppHandle) -> Result<String, String> {
    run_blocking(move || add(&data_dir(&app_handle)?, Path::new(&folder))).await
}

/// Makes the library `id` the one the next launch opens; the frontend then starts the app again.
/// Waits for the file commands already running, whose work ends with the app.
#[tauri::command]
pub async fn switch_library(id: String, app_handle: AppHandle) -> Result<(), String> {
    let data_dir = data_dir(&app_handle)?;
    run_in_file_order(&app_handle, move || switch_to(&data_dir, &id)).await
}

#[tauri::command]
pub async fn rename_library(id: String, name: String, app_handle: AppHandle) -> Result<(), String> {
    run_blocking(move || {
        rename(
            &data_dir(&app_handle)?,
            current(&app_handle).ok(),
            &id,
            &name,
        )
    })
    .await
}

#[tauri::command]
pub async fn remove_library(id: String, app_handle: AppHandle) -> Result<(), String> {
    run_blocking(move || remove(&data_dir(&app_handle)?, &id)).await
}

/// The names of the other libraries that hold `folder`, a folder in it, or one it lies in.
#[tauri::command]
pub async fn get_libraries_sharing_folder(
    folder: String,
    app_handle: AppHandle,
) -> Result<Vec<String>, String> {
    run_blocking(move || {
        let data_dir = data_dir(&app_handle)?;
        let open = current(&app_handle)?;
        let folder = [PathBuf::from(folder)];
        Ok(read_list(&data_dir)
            .into_iter()
            .filter(|entry| {
                entry.id != open.id && overlap(&folder, &root_folders(&entry.folder(&data_dir)))
            })
            .map(|entry| entry.name)
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn is_network_folder(folder: String) -> Result<bool, String> {
    run_blocking(move || Ok(is_on_network_drive(Path::new(&folder)))).await
}

/// The running job, if any, that ending the app would lose.
#[tauri::command]
pub fn get_unfinished_job(app_handle: AppHandle) -> Option<UnfinishedJob> {
    let state = app_handle.state::<AppState>();
    let tasks = [
        (&state.import_task_token, UnfinishedJob::Import),
        (&state.export_task_token, UnfinishedJob::Export),
        (&state.preset_batch_task_token, UnfinishedJob::PresetBatch),
        (&state.duplicate_task_token, UnfinishedJob::DuplicateSearch),
    ];
    for (task, job) in tasks {
        if task.lock().unwrap().is_some() {
            return Some(job);
        }
    }
    if crate::ai_background::is_running() {
        return Some(UnfinishedJob::BackgroundAi);
    }
    crate::tagging::is_keyword_job_running().then_some(UnfinishedJob::KeywordChange)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    struct Setup {
        data: TempDir,
        place: TempDir,
    }

    impl Setup {
        /// A data folder with its first library, and a place for others.
        fn new() -> Self {
            let data = tempfile::tempdir().unwrap();
            open(data.path()).unwrap();
            Self {
                data,
                place: tempfile::tempdir().unwrap(),
            }
        }

        fn data(&self) -> &Path {
            self.data.path()
        }

        fn make(&self, name: &str, settings: Value) -> (String, PathBuf) {
            let library = create(name, self.place.path(), settings).unwrap();
            let id = add(self.data(), library.folder()).unwrap();
            (id, library.folder)
        }

        fn list(&self) -> LibraryList {
            read_versioned(&self.data().join(LIST_FILE))
                .map_err(String::from)
                .unwrap()
        }
    }

    #[test]
    fn a_new_library_opens_after_switching_and_is_listed_first() {
        let setup = Setup::new();
        let first = open(setup.data()).unwrap().id;
        let (id, folder) = setup.make("Weddings", json!({ "theme": "dark" }));
        assert_eq!(open(setup.data()).unwrap().id, first);

        switch_to(setup.data(), &id).unwrap();

        let library = open(setup.data()).unwrap();
        assert_eq!((library.id(), library.folder()), (id.as_str(), &*folder));
        assert_eq!(setup.list().libraries[0].id, id);
        // App settings stay with the app.
        let settings = library.with_library_settings(json!({})).unwrap();
        assert_eq!(settings, json!({}));

        switch_to(setup.data(), &first).unwrap();
        assert_eq!(open(setup.data()).unwrap().id, first);
    }

    #[test]
    fn the_inner_shared_folders_are_read_again_once_another_library_was_open() {
        let setup = Setup::new();
        let first = open(setup.data()).unwrap().id;
        let (id, _) = setup.make(
            "Weddings",
            json!({ "rootFolders": ["/photos", "/photos/2024/May", "/own"] }),
        );
        setup.make(
            "Travel",
            json!({ "rootFolders": ["/photos/2024", "/photos 2", "/other"] }),
        );
        assert!(shared_folders_to_rescan(setup.data(), &id).is_empty());

        switch_to(setup.data(), &id).unwrap();
        let shared = [PathBuf::from("/photos/2024")];
        assert_eq!(shared_folders_to_rescan(setup.data(), &id), shared);
        // Quit before they were read, and opened again: still to do.
        switch_to(setup.data(), &id).unwrap();
        assert_eq!(shared_folders_to_rescan(setup.data(), &id), shared);

        set_rescanned(setup.data(), &id).unwrap();
        assert!(shared_folders_to_rescan(setup.data(), &id).is_empty());
        switch_to(setup.data(), &id).unwrap();
        assert!(shared_folders_to_rescan(setup.data(), &id).is_empty());

        switch_to(setup.data(), &first).unwrap();
        switch_to(setup.data(), &id).unwrap();
        assert_eq!(shared_folders_to_rescan(setup.data(), &id), shared);
    }

    #[test]
    fn a_library_is_not_made_over_other_files_or_under_a_bad_name() {
        let setup = Setup::new();
        let taken = setup.place.path().join("Taken");
        fs::create_dir(&taken).unwrap();
        fs::write(taken.join("photo.jpg"), "photo").unwrap();

        for name in ["Taken", "", " ", ".hidden", "a/b", "a\\b", "what?"] {
            assert!(
                create(name, setup.place.path(), json!({})).is_err(),
                "{name}"
            );
        }
        assert!(!taken.join(LIBRARY_FILE).exists());
    }

    /// An unplugged drive: the app stays with the library it has and makes nothing.
    #[test]
    fn a_library_that_is_gone_cannot_be_switched_to() {
        let setup = Setup::new();
        let first = open(setup.data()).unwrap().id;
        let (id, folder) = setup.make("Weddings", json!({}));
        fs::remove_dir_all(&folder).unwrap();

        assert!(switch_to(setup.data(), &id).is_err());

        assert!(!folder.exists());
        assert_eq!(open(setup.data()).unwrap().id, first);
        assert!(setup.list().libraries.iter().any(|entry| entry.id == id));
    }

    #[test]
    fn the_open_library_gone_at_launch_is_an_error_until_another_is_chosen() {
        let setup = Setup::new();
        let first = open(setup.data()).unwrap().id;
        let (id, folder) = setup.make("Weddings", json!({}));
        switch_to(setup.data(), &id).unwrap();
        fs::remove_dir_all(&folder).unwrap();

        assert!(open(setup.data()).is_err());
        assert!(!folder.exists());

        switch_to(setup.data(), &first).unwrap();
        assert_eq!(open(setup.data()).unwrap().id, first);
    }

    #[test]
    fn a_library_with_an_unreadable_catalog_cannot_be_switched_to() {
        let setup = Setup::new();
        let (id, folder) = setup.make("Weddings", json!({}));
        let catalog = folder.join(crate::library_catalog::CATALOG_FILE);
        fs::write(&catalog, "not a database, but long enough to look at").unwrap();
        assert!(switch_to(setup.data(), &id).is_err());
        fs::remove_file(catalog).unwrap();
        switch_to(setup.data(), &id).unwrap();
    }

    #[test]
    fn a_moved_library_keeps_its_id_and_a_copy_gets_its_own() {
        let setup = Setup::new();
        let (id, folder) = setup.make("Weddings", json!({}));
        assert_eq!(add(setup.data(), &folder).unwrap(), id);
        assert_eq!(setup.list().libraries.len(), 2);

        let moved = setup.place.path().join("Moved");
        fs::rename(&folder, &moved).unwrap();
        assert_eq!(add(setup.data(), &moved).unwrap(), id);
        assert_eq!(setup.list().libraries.len(), 2);

        fs::create_dir(&folder).unwrap();
        fs::copy(moved.join(LIBRARY_FILE), folder.join(LIBRARY_FILE)).unwrap();
        let copy = add(setup.data(), &folder).unwrap();
        assert_ne!(copy, id);
        assert_eq!(open_folder(folder).unwrap().id, copy);
        assert_eq!(open_folder(moved).unwrap().id, id);
        assert_eq!(setup.list().libraries.len(), 3);
    }

    #[test]
    fn a_folder_without_a_library_is_not_added() {
        let setup = Setup::new();
        assert!(add(setup.data(), setup.place.path()).is_err());
        assert!(!setup.place.path().join(LIBRARY_FILE).exists());
    }

    /// A settings save after a rename must not bring the old name back.
    #[test]
    fn a_renamed_open_library_keeps_its_new_name_when_settings_are_saved() {
        let setup = Setup::new();
        let library = open(setup.data()).unwrap();
        rename(setup.data(), Some(&library), library.id(), " Holidays ").unwrap();

        let settings_path = setup.data().join(SETTINGS_FILE);
        library
            .save_settings(&AppSettings::default(), &settings_path)
            .unwrap();

        assert_eq!(open(setup.data()).unwrap().name(), "Holidays");
        assert_eq!(setup.list().libraries[0].name, "Holidays");
    }

    #[test]
    fn removing_from_the_list_keeps_the_files_the_open_and_the_first_library() {
        let setup = Setup::new();
        let first = open(setup.data()).unwrap().id;
        let (id, folder) = setup.make("Weddings", json!({}));

        remove(setup.data(), &id).unwrap();
        assert!(folder.join(LIBRARY_FILE).exists());
        assert_eq!(setup.list().libraries.len(), 1);

        assert!(remove(setup.data(), &first).is_err());
        let id = add(setup.data(), &folder).unwrap();
        switch_to(setup.data(), &id).unwrap();
        assert!(remove(setup.data(), &id).is_err());
        remove(setup.data(), &first).unwrap();
        assert_eq!(setup.list().libraries.len(), 2);
    }

    #[test]
    fn a_damaged_list_is_kept_aside_and_starts_again_with_the_first_library() {
        let setup = Setup::new();
        let first = open(setup.data()).unwrap().id;
        let path = setup.data().join(LIST_FILE);
        fs::write(&path, "{ \"version\"").unwrap();
        assert!(open(setup.data()).is_err());
        assert_eq!(read_list(setup.data())[0].id, first);

        switch_to(setup.data(), &first).unwrap();

        assert_eq!(open(setup.data()).unwrap().id, first);
        assert!(path.with_extension("json.broken").exists());

        // A newer version's list is not damaged.
        fs::write(&path, r#"{ "version": 2 }"#).unwrap();
        assert!(switch_to(setup.data(), &first).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{ "version": 2 }"#);
    }

    #[test]
    fn libraries_with_the_same_folders_name_each_other() {
        let setup = Setup::new();
        setup.make("All", json!({ "rootFolders": ["/photos"] }));
        setup.make(
            "Trips",
            json!({ "rootFolders": ["/other", "/photos/trips"] }),
        );
        setup.make("Alike", json!({ "rootFolders": ["/photos-old"] }));

        let shared: Vec<(String, Vec<String>)> = known_libraries(setup.data(), None)
            .into_iter()
            .map(|library| (library.name, library.shares_folders_with))
            .collect();

        assert_eq!(
            shared,
            [
                (FIRST_LIBRARY_NAME.to_string(), vec![]),
                ("All".to_string(), vec!["Trips".to_string()]),
                ("Trips".to_string(), vec!["All".to_string()]),
                ("Alike".to_string(), vec![]),
            ]
        );
    }

    #[test]
    fn a_local_folder_is_not_on_a_network_drive() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!is_on_network_drive(&folder.path().join("not/yet/there")));
    }
}
