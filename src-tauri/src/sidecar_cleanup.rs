//! Clean Up Sidecars (Plan item 180): finds sidecar files no photo uses and moves the ones the
//! user ticks to the Trash or to `CLEANED_UP_DIR`, never deleting any for good.
//!
//! A folder is judged from one listing of it, names compared in lower case as macOS and Windows
//! do. When in doubt a file counts as used: any file with its name or stem keeps it, also of a
//! type ThisIsRAW does not open, and so does a photo that is only in the cloud. Files of other
//! programs are a kind of their own, for the user to decide (owner, 2026-12-31); Lightroom presets
//! are no sidecars and never offered. Before the move every folder is judged again under the
//! photos' sidecar locks.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::{AppState, cancel_task, start_cancellable_task};
use crate::file_management::{
    is_cloud_placeholder, is_skipped_dir, move_to_trash, parse_sidecar_filename, resolve_xmp_path,
};
use crate::formats::is_supported_image_file;
use crate::rename::is_unused_xmp_name;
use crate::sidecar_store::{UNREADABLE_COPY_MARK, XmpOrigin, with_stem_locks, xmp_origin};

/// The folder at the root of a scanned folder that takes the files moved away, in a folder per
/// clean-up (owner, 2026-12-31). The Library does not show it (`is_skipped_dir`).
pub(crate) const CLEANED_UP_DIR: &str = "_Deleted_Sidecars";

const PROGRESS_EVENT: &str = "sidecar-cleanup-progress";
/// The scan reports its progress every this many folders.
const PROGRESS_STEP: usize = 20;
/// The Trash takes this many files at a time.
const TRASH_BATCH: usize = 200;

/// Why a file is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanupKind {
    /// Created by ThisIsRAW: its photo is there and reads another XMP, or a rename set it aside.
    Redundant,
    /// Like `Redundant`, but created by another program, which may still read it.
    OtherProgram,
    /// No file has its name; it may hold the only copy of the photo's edits.
    PhotoGone,
    /// A copy ThisIsRAW kept of a `.tirdata` it could not read.
    KeptCopy,
    /// RapidRAW's sidecar of a photo that has a `.tirdata`.
    RapidRaw,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupFile {
    path: String,
    kind: CleanupKind,
    size: u64,
    /// Milliseconds since 1970.
    modified: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupScan {
    /// `None` when cancelled.
    files: Option<Vec<CleanupFile>>,
    /// Folders skipped because they could not be listed completely.
    unreadable: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct CleanupChoice {
    path: String,
    kind: CleanupKind,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupOutcome {
    moved: Vec<String>,
    /// Files left where they were: in use by now, or impossible to move.
    stayed: Vec<String>,
}

/// The files of one folder.
#[derive(Default)]
struct Folder {
    /// Every file that is no sidecar, by its name in lower case.
    files: HashMap<String, PathBuf>,
    /// The stems of `files`.
    stems: HashSet<String>,
    /// The sidecars, with their names in lower case.
    sidecars: Vec<(PathBuf, String)>,
    subfolders: Vec<PathBuf>,
}

impl Folder {
    fn read(dir: &Path) -> io::Result<Self> {
        let mut folder = Self::default();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                if !is_skipped_dir(&path) {
                    folder.subfolders.push(path);
                }
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if let Some(hidden) = name.strip_prefix('.') {
                // The stand-in iCloud leaves for a file that is only in the cloud.
                if let Some(evicted) = hidden.strip_suffix(".icloud") {
                    folder.add_file(evicted.to_string(), path.with_file_name(evicted));
                }
            } else if is_sidecar_name(&name) {
                folder.sidecars.push((path, name));
            } else {
                folder.add_file(name, path);
            }
        }
        Ok(folder)
    }

    fn add_file(&mut self, name: String, path: PathBuf) {
        let stem = name
            .rsplit_once('.')
            .map_or(name.as_str(), |(stem, _)| stem);
        self.stems.insert(stem.to_string());
        self.files.insert(name, path);
    }

    /// The sidecars no photo uses.
    fn unused(&self) -> Vec<(&Path, CleanupKind)> {
        let names: HashSet<&str> = self
            .sidecars
            .iter()
            .map(|(_, name)| name.as_str())
            .collect();
        self.sidecars
            .iter()
            // Judging a file that is only in the cloud could download it.
            .filter(|(path, _)| !is_cloud_placeholder(path))
            .filter_map(|(path, name)| Some((path.as_path(), self.judge(path, name, &names)?)))
            .collect()
    }

    /// Why the sidecar `name` is unused, or `None` when it is used.
    fn judge(&self, path: &Path, name: &str, sidecars: &HashSet<&str>) -> Option<CleanupKind> {
        if name.contains(UNREADABLE_COPY_MARK) {
            return Some(CleanupKind::KeptCopy);
        }
        let (base, extension) = name.rsplit_once('.')?;
        match extension {
            "tirdata" => (!self.has_photo_of(base)).then_some(CleanupKind::PhotoGone),
            "rrdata" if !self.has_photo_of(base) => Some(CleanupKind::PhotoGone),
            "rrdata" => sidecars
                .contains(format!("{base}.tirdata").as_str())
                .then_some(CleanupKind::RapidRaw),
            "acr" => (!self.stems.contains(base)).then_some(CleanupKind::PhotoGone),
            _ => self.judge_xmp(path, name, base),
        }
    }

    fn judge_xmp(&self, path: &Path, name: &str, base: &str) -> Option<CleanupKind> {
        let is_unread = is_unused_xmp_name(name)
            || (!self.stems.contains(base)
                && self
                    .files
                    .get(base)
                    .is_some_and(|photo| reads_another_xmp(photo, path)));
        let is_gone = !self.stems.contains(base) && !self.files.contains_key(base);
        if !is_unread && !is_gone {
            return None;
        }
        match xmp_origin(path) {
            XmpOrigin::Preset => None,
            _ if !is_unread => Some(CleanupKind::PhotoGone),
            XmpOrigin::Created => Some(CleanupKind::Redundant),
            XmpOrigin::Written | XmpOrigin::Other => Some(CleanupKind::OtherProgram),
        }
    }

    /// Whether the photo of the `.tirdata` or `.rrdata` named `base` without its extension
    /// (`img_1.jpg`, or `img_1.jpg.a1b2c3` for a virtual copy) is there.
    fn has_photo_of(&self, base: &str) -> bool {
        self.files.contains_key(base)
            || parse_sidecar_filename(&format!("{base}.tirdata"))
                .is_some_and(|(photo, _)| self.files.contains_key(&photo))
    }
}

/// Whether `photo` reads its stem XMP rather than `own`, its `IMG_1.JPG.xmp`.
fn reads_another_xmp(photo: &Path, own: &Path) -> bool {
    is_supported_image_file(photo)
        && resolve_xmp_path(photo).is_some_and(|read| lower_stem(&read) != lower_stem(own))
}

fn is_sidecar_name(name: &str) -> bool {
    [".tirdata", ".xmp", ".rrdata", ".acr"]
        .iter()
        .any(|extension| name.ends_with(extension))
        || name.contains(UNREADABLE_COPY_MARK)
}

fn lower_stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

fn cleanup_file(path: &Path, kind: CleanupKind) -> Option<CleanupFile> {
    let metadata = fs::symlink_metadata(path).ok()?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_millis() as u64);
    Some(CleanupFile {
        path: path.to_string_lossy().into_owned(),
        kind,
        size: metadata.len(),
        modified,
    })
}

/// Judges `folders` and every folder below them the Library shows. `on_progress` gets the
/// number of folders done.
fn scan(folders: &[PathBuf], cancelled: &AtomicBool, on_progress: impl Fn(usize)) -> CleanupScan {
    let mut found = Vec::new();
    let mut unreadable = Vec::new();
    let mut seen = HashSet::new();
    let mut open: Vec<PathBuf> = folders.iter().rev().cloned().collect();
    while let Some(dir) = open.pop() {
        if cancelled.load(Ordering::SeqCst) {
            return CleanupScan {
                files: None,
                unreadable,
            };
        }
        if !seen.insert(dir.clone()) {
            continue;
        }
        match Folder::read(&dir) {
            Ok(folder) => {
                found.extend(
                    folder
                        .unused()
                        .into_iter()
                        .filter_map(|(path, kind)| cleanup_file(path, kind)),
                );
                open.extend(folder.subfolders);
            }
            Err(error) => {
                log::warn!("Sidecar clean-up skipped {}: {error}", dir.display());
                unreadable.push(dir.to_string_lossy().into_owned());
            }
        }
        if seen.len().is_multiple_of(PROGRESS_STEP) {
            on_progress(seen.len());
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    CleanupScan {
        files: Some(found),
        unreadable,
    }
}

/// The photo names whose sidecar locks cover the sidecar at `path`: `IMG_1.JPG.xmp` belongs to
/// `IMG_1`, or to a photo with the stem `IMG_1.JPG`.
fn lock_names(path: &Path) -> [PathBuf; 2] {
    let base = path.with_extension("");
    let photo =
        match parse_sidecar_filename(&path.file_name().unwrap_or_default().to_string_lossy()) {
            Some((photo, _)) => path.with_file_name(photo),
            None => base,
        };
    [photo, path.to_path_buf()]
}

/// The files of `choices` still unused for the reason they were offered, and the others.
fn still_unused(choices: &[CleanupChoice]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut judged: HashMap<PathBuf, HashMap<PathBuf, CleanupKind>> = HashMap::new();
    choices
        .iter()
        .map(|choice| (PathBuf::from(&choice.path), choice.kind))
        .fold(
            (Vec::new(), Vec::new()),
            |(mut unused, mut used), (path, kind)| {
                let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
                let kinds = judged.entry(dir).or_insert_with_key(|dir| {
                    Folder::read(dir).map_or_else(
                        |_| HashMap::new(),
                        |folder| {
                            folder
                                .unused()
                                .into_iter()
                                .map(|(path, kind)| (path.to_path_buf(), kind))
                                .collect()
                        },
                    )
                });
                if kinds.get(&path) == Some(&kind) {
                    unused.push(path);
                } else {
                    used.push(path);
                }
                (unused, used)
            },
        )
}

/// Moves `source` to `target`, which must be free; to another drive it is copied, compared and
/// only then removed.
fn move_without_loss(source: &Path, target: &Path) -> io::Result<()> {
    if target.exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(source, target).is_ok() {
        return Ok(());
    }
    let copied = fs::copy(source, target)
        .and_then(|_| Ok(fs::read(source)? == fs::read(target)?))
        .and_then(|is_same| {
            if is_same {
                fs::remove_file(source)
            } else {
                Err(io::Error::other("the copy differs"))
            }
        });
    if copied.is_err() && source.exists() {
        let _ = fs::remove_file(target);
    }
    copied
}

/// Where `path` goes: into the folder `time` of the `CLEANED_UP_DIR` of the scanned folder that
/// holds it, with its subfolders.
fn cleaned_up_path(folders: &[PathBuf], path: &Path, time: &str) -> Option<PathBuf> {
    let folder = folders
        .iter()
        .filter(|folder| path.starts_with(folder))
        .min_by_key(|folder| folder.components().count())?;
    let below = path.strip_prefix(folder).ok()?;
    Some(folder.join(CLEANED_UP_DIR).join(time).join(below))
}

/// Moves the files of `choices` that are still unused to the Trash (`time` `None`) or to their
/// `cleaned_up_path`.
fn clean_up(choices: &[CleanupChoice], folders: &[PathBuf], time: Option<&str>) -> CleanupOutcome {
    let names: Vec<PathBuf> = choices
        .iter()
        .flat_map(|choice| lock_names(Path::new(&choice.path)))
        .collect();
    let names: Vec<&Path> = names.iter().map(PathBuf::as_path).collect();
    with_stem_locks(&names, || {
        let (unused, mut stayed) = still_unused(choices);
        let mut moved = Vec::new();
        match time {
            Some(time) => {
                for path in unused {
                    let result = cleaned_up_path(folders, &path, time)
                        .ok_or_else(|| io::Error::other("not in a scanned folder"))
                        .and_then(|target| move_without_loss(&path, &target));
                    match result {
                        Ok(()) => moved.push(path),
                        Err(error) => {
                            log::warn!("Could not move {}: {error}", path.display());
                            stayed.push(path);
                        }
                    }
                }
            }
            None => {
                for batch in unused.chunks(TRASH_BATCH) {
                    move_to_trash(batch);
                }
                let (left, trashed): (Vec<_>, Vec<_>) =
                    unused.into_iter().partition(|path| path.exists());
                moved = trashed;
                stayed.extend(left);
            }
        }
        let texts = |paths: Vec<PathBuf>| {
            paths
                .into_iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect()
        };
        CleanupOutcome {
            moved: texts(moved),
            stayed: texts(stayed),
        }
    })
}

/// Finds the sidecars no photo uses in `folders` and below, reporting the folders done.
#[tauri::command]
pub async fn scan_unused_sidecars(
    folders: Vec<String>,
    app_handle: AppHandle,
) -> Result<CleanupScan, String> {
    let state = app_handle.state::<AppState>();
    let token = start_cancellable_task(
        &state.sidecar_scan_token,
        "A sidecar scan is already running.",
    )?;
    let task_slot = state.sidecar_scan_token.clone();
    let progress_handle = app_handle.clone();
    let task = tauri::async_runtime::spawn_blocking(move || {
        let folders: Vec<PathBuf> = folders.into_iter().map(PathBuf::from).collect();
        scan(&folders, &token, |done| {
            let _ = progress_handle.emit(PROGRESS_EVENT, done);
        })
    })
    .await;
    *task_slot.lock().unwrap() = None;
    task.map_err(|error| error.to_string())
}

/// Stops the running scan after its current folder; false when none runs.
#[tauri::command]
pub fn cancel_sidecar_scan(app_handle: AppHandle) -> bool {
    cancel_task(&app_handle.state::<AppState>().sidecar_scan_token)
}

/// Moves `files` of a scan of `folders` to the Trash, or, `to_folder`, to the `CLEANED_UP_DIR` of
/// the scanned folder that holds them.
#[tauri::command]
pub async fn clean_up_sidecars(
    files: Vec<CleanupChoice>,
    folders: Vec<String>,
    to_folder: bool,
    app_handle: AppHandle,
) -> Result<CleanupOutcome, String> {
    if cfg!(target_os = "android") && !to_folder {
        return Err("This device has no Trash.".to_string());
    }
    crate::blocking_command::run_in_file_order(&app_handle, move || {
        let folders: Vec<PathBuf> = folders.into_iter().map(PathBuf::from).collect();
        let time = to_folder.then(|| chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string());
        Ok(clean_up(&files, &folders, time.as_deref()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_management::APP_XMP_NAMESPACE;
    use tempfile::TempDir;

    /// A folder of files that hold their names and what marks an XMP as created by ThisIsRAW.
    fn folder_with(names: &[&str]) -> TempDir {
        let folder = tempfile::tempdir().unwrap();
        for name in names {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, own_text(name)).unwrap();
        }
        folder
    }

    fn own_text(name: &str) -> String {
        format!("{name} x:xmptk=\"ThisIsRAW\" {APP_XMP_NAMESPACE}")
    }

    fn found(folder: &TempDir) -> Vec<(String, CleanupKind)> {
        scan(
            &[folder.path().to_path_buf()],
            &AtomicBool::new(false),
            |_| {},
        )
        .files
        .unwrap()
        .into_iter()
        .map(|file| {
            let path = Path::new(&file.path).strip_prefix(folder.path()).unwrap();
            (path.to_string_lossy().replace('\\', "/"), file.kind)
        })
        .collect()
    }

    fn found_in(names: &[&str]) -> Vec<(String, CleanupKind)> {
        found(&folder_with(names))
    }

    fn expect(names: &[&str], unused: &[(&str, CleanupKind)]) {
        let unused: Vec<_> = unused
            .iter()
            .map(|&(name, kind)| (name.to_string(), kind))
            .collect();
        assert_eq!(found_in(names), unused, "{names:?}");
    }

    fn choices(folder: &TempDir, files: &[(&str, CleanupKind)]) -> Vec<CleanupChoice> {
        files
            .iter()
            .map(|&(name, kind)| CleanupChoice {
                path: folder.path().join(name).to_string_lossy().into_owned(),
                kind,
            })
            .collect()
    }

    use CleanupKind::{KeptCopy, OtherProgram, PhotoGone, RapidRaw, Redundant};

    #[test]
    fn sidecars_in_use_are_never_found() {
        expect(
            &[
                "IMG_1.CR3",
                "IMG_1.CR3.tirdata",
                "IMG_1.CR3.a1b2c3.tirdata",
                "IMG_1.JPG",
                "IMG_1.JPG.tirdata",
                "IMG_1.JPG.xmp",
                "IMG_1.acr",
                "IMG_1.xmp",
                // Only its own XMP; names in another case.
                "IMG_2.HIF",
                "img_2.hif.XMP",
                "img_2.hif.tirdata",
                // Not yet imported from RapidRAW.
                "IMG_3.JPG",
                "IMG_3.JPG.rrdata",
                // A type ThisIsRAW does not open.
                "IMG_4.MOV",
                "IMG_4.xmp",
                "IMG_5.MOV",
                "IMG_5.MOV.xmp",
                // The stem XMP of a photo with a dot in its name.
                "IMG_6.JPG",
                "IMG_6.JPG.TIF",
                "IMG_6.JPG.xmp",
                "IMG_6.xmp",
                // A photo that is only in iCloud.
                ".IMG_7.CR3.icloud",
                "IMG_7.CR3.tirdata",
                "IMG_7.xmp",
                "._IMG_9.xmp",
            ],
            &[],
        );
    }

    #[test]
    fn the_xmp_a_photo_does_not_read_is_redundant() {
        expect(
            &["a.JPG", "a.JPG.tirdata", "a.JPG.xmp", "a.xmp"],
            &[("a.JPG.xmp", Redundant)],
        );
        expect(
            &["a.CR3", "a.CR3.xmp", "a.xmp"],
            &[("a.CR3.xmp", Redundant)],
        );
        expect(
            &["a.JPG", "a.JPG.unused-20261231-120000.xmp"],
            &[("a.JPG.unused-20261231-120000.xmp", Redundant)],
        );
    }

    #[test]
    fn sidecars_without_their_photo_are_found_in_subfolders_too() {
        expect(
            &[
                "sub/a.CR3.tirdata",
                "sub/a.CR3.a1b2c3.tirdata",
                "sub/a.acr",
                "sub/a.xmp",
                "sub/b.JPG.rrdata",
                "sub/b.JPG.xmp",
                ".hidden/c.xmp",
                "_Deleted_Sidecars/2026-12-31 120000/d.xmp",
            ],
            &[
                ("sub/a.CR3.a1b2c3.tirdata", PhotoGone),
                ("sub/a.CR3.tirdata", PhotoGone),
                ("sub/a.acr", PhotoGone),
                ("sub/a.xmp", PhotoGone),
                ("sub/b.JPG.rrdata", PhotoGone),
                ("sub/b.JPG.xmp", PhotoGone),
            ],
        );
    }

    #[test]
    fn kept_copies_and_imported_rapidraw_sidecars_are_found() {
        expect(
            &[
                "a.JPG",
                "a.JPG.rrdata",
                "a.JPG.tirdata",
                "a.JPG.tirdata.unreadable-20261231-120000",
            ],
            &[
                ("a.JPG.rrdata", RapidRaw),
                ("a.JPG.tirdata.unreadable-20261231-120000", KeptCopy),
            ],
        );
    }

    #[test]
    fn xmps_of_other_programs_are_a_kind_of_their_own_and_presets_are_left_alone() {
        let folder = folder_with(&[
            "a.JPG", "a.xmp", "b.CR3", "b.xmp", "c.JPG", "d.JPG", "d.xmp",
        ]);
        for (name, text) in [
            // darktable's counts as its own even with ThisIsRAW's data.
            (
                "a.JPG.xmp",
                own_text("xmlns:darktable=\"http://darktable.sf.net/\""),
            ),
            // A program ThisIsRAW does not know.
            ("b.CR3.xmp", "other".to_string()),
            // The only XMP of its photo, which reads it.
            ("c.JPG.xmp", "other".to_string()),
            // Lightroom's, with ThisIsRAW's data added.
            (
                "d.JPG.xmp",
                format!("x:xmptk=\"Adobe XMP Core\" {APP_XMP_NAMESPACE}"),
            ),
            ("gone.JPG.xmp", "other".to_string()),
            ("My Preset.xmp", "crs:PresetType=\"Normal\"".to_string()),
        ] {
            fs::write(folder.path().join(name), text).unwrap();
        }
        let expected = [
            ("a.JPG.xmp", OtherProgram),
            ("b.CR3.xmp", OtherProgram),
            ("d.JPG.xmp", OtherProgram),
            ("gone.JPG.xmp", PhotoGone),
        ];
        assert_eq!(
            found(&folder),
            expected.map(|(name, kind)| (name.to_string(), kind))
        );
    }

    #[test]
    fn a_cancelled_scan_returns_nothing_and_a_missing_folder_is_reported() {
        let folder = folder_with(&["a.xmp"]);
        let folders = [folder.path().to_path_buf(), folder.path().join("missing")];
        assert!(
            scan(&folders, &AtomicBool::new(true), |_| {})
                .files
                .is_none()
        );
        let scanned = scan(&folders, &AtomicBool::new(false), |_| {});
        assert_eq!(scanned.files.unwrap().len(), 1);
        assert_eq!(scanned.unreadable, [folders[1].to_string_lossy()]);
    }

    #[test]
    fn chosen_files_move_with_their_subfolders_and_the_photo_reads_the_same_xmp() {
        let folder = folder_with(&["sub/a.JPG", "sub/a.JPG.xmp", "sub/a.xmp", "gone.xmp"]);
        let photo = folder.path().join("sub/a.JPG");
        let read_before = resolve_xmp_path(&photo);
        // The outermost scanned folder takes them.
        let outcome = clean_up(
            &choices(&folder, &[("sub/a.JPG.xmp", Redundant)]),
            &[folder.path().join("sub"), folder.path().to_path_buf()],
            Some("time"),
        );
        assert_eq!(outcome.moved.len(), 1);
        assert!(outcome.stayed.is_empty());
        let moved = folder
            .path()
            .join(CLEANED_UP_DIR)
            .join("time/sub/a.JPG.xmp");
        assert_eq!(
            fs::read_to_string(moved).unwrap(),
            own_text("sub/a.JPG.xmp")
        );
        assert_eq!(resolve_xmp_path(&photo), read_before);
        // The files moved away are not found again.
        assert_eq!(found(&folder), [("gone.xmp".to_string(), PhotoGone)]);
    }

    #[test]
    fn a_file_in_use_by_now_or_never_offered_stays() {
        let folder = folder_with(&["a.xmp", "b.JPG", "b.xmp"]);
        fs::write(folder.path().join("a.CR3"), "").unwrap();
        let outcome = clean_up(
            &choices(&folder, &[("a.xmp", PhotoGone), ("b.xmp", Redundant)]),
            &[folder.path().to_path_buf()],
            Some("time"),
        );
        assert!(outcome.moved.is_empty());
        assert_eq!(outcome.stayed.len(), 2);
        assert!(folder.path().join("a.xmp").exists());
        assert!(folder.path().join("b.xmp").exists());
    }

    #[test]
    fn a_move_never_overwrites() {
        let folder = folder_with(&["a.xmp", "taken.xmp"]);
        let (source, target) = (folder.path().join("a.xmp"), folder.path().join("taken.xmp"));
        assert!(move_without_loss(&source, &target).is_err());
        assert_eq!(fs::read_to_string(source).unwrap(), own_text("a.xmp"));
        assert_eq!(fs::read_to_string(target).unwrap(), own_text("taken.xmp"));
    }
}
