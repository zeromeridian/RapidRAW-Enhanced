//! The one way ThisIsRAW changes a photo's `.tirdata` sidecar and its XMP (Plan item 141).
//!
//! Every change is a load–change–write cycle under a lock per photo name: a RAW, the photo of
//! the same name beside it (`IMG_1.RAF`, `IMG_1.JPG`) and the virtual copies of both share one
//! lock, because they share the XMP `IMG_1.xmp`. Cycles of one name run one at a time, whichever
//! command starts them, so no change overwrites another; other photos run in parallel.
//!
//! The `.tirdata` is the only source of truth. The XMP is written for other programs, only by
//! the photo that owns it (`owns_stem_xmp`), and read in only on first sight (no `.tirdata`
//! yet), by Read XMP from Folder, and for embedded XMP after the image file changed.
//!
//! Inside a change (`update`'s closure) nothing may decode an image, run GPU or AI work, use
//! rayon, emit events or take another `AppState` lock: a rayon worker waiting there could pick
//! up another change of the same name. Heavy work goes through `update_prepared`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};

use tauri::{AppHandle, Manager};
use walkdir::WalkDir;

use crate::ai_background::AiCheckboxes;
use crate::exif_processing::{SidecarRead, get_primary_sidecar_path, load_sidecar, read_sidecar};
use crate::file_management::{
    APP_XMP_NAMESPACE, is_cloud_placeholder, modified_nanos, parse_virtual_path,
    sync_metadata_from_xmp, sync_metadata_to_xmp, write_metadata_file,
};
use crate::formats::{RAW_EXTENSIONS, is_raw_file, is_supported_image_file};
use crate::image_processing::ImageMetadata;

/// Marks, in the app's data folder, that `repair_shared_xmps_once` has run. A file rather than
/// a setting: the frontend saves the settings it loaded, which would drop a flag set meanwhile.
const REPAIR_MARKER: &str = "shared-xmp-repair.done";

/// What the name of a kept copy of an unreadable `.tirdata` holds before its time
/// (`keep_unreadable_copy`).
pub(crate) const UNREADABLE_COPY_MARK: &str = ".tirdata.unreadable-";

/// The registry drops locks nobody holds once it has this many entries.
const PRUNE_THRESHOLD: usize = 256;

/// How often `update_prepared` prepares a change again when the edit changed meanwhile, before
/// it applies the last one anyway.
const MAX_PREPARE_ATTEMPTS: usize = 8;

static STEM_LOCKS: LazyLock<Mutex<HashMap<PathBuf, Weak<Mutex<()>>>>> =
    LazyLock::new(Default::default);

thread_local! {
    /// The names this thread holds, so a change inside `with_stem_locks` (a rename) does not
    /// wait for its own lock.
    static HELD: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// A change `update` made: the photo's metadata afterwards, and whether it was written.
pub(crate) struct Updated {
    pub metadata: ImageMetadata,
    pub written: bool,
}

/// The lock key of an image (not a virtual path): its folder and its file stem in lower case,
/// as macOS and Windows compare names; on Linux, `IMG_1` and `img_1` share a lock, which only
/// serializes a little more.
fn stem_key(image_path: &Path) -> PathBuf {
    let stem = image_path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    image_path.with_file_name(stem)
}

fn stem_lock(key: &Path) -> Arc<Mutex<()>> {
    let mut locks = STEM_LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(lock) = locks.get(key).and_then(Weak::upgrade) {
        return lock;
    }
    if locks.len() >= PRUNE_THRESHOLD {
        locks.retain(|_, lock| lock.strong_count() > 0);
    }
    let lock = Arc::new(Mutex::new(()));
    locks.insert(key.to_path_buf(), Arc::downgrade(&lock));
    lock
}

/// Takes `HELD` entries back when `with_stem_locks` ends, also on a panic.
struct Release(usize);

impl Drop for Release {
    fn drop(&mut self) {
        HELD.with_borrow_mut(|held| held.truncate(held.len() - self.0));
    }
}

/// Runs `work` holding the locks of every image name in `image_paths`, for work across two
/// names (rename, move). The locks are taken in sorted order, so two callers never wait for
/// each other; names this thread already holds are not taken again. A poisoned lock is taken
/// as it is: the sidecar on disk is whole (atomic writes), whatever the panicking change did.
pub(crate) fn with_stem_locks<T>(image_paths: &[&Path], work: impl FnOnce() -> T) -> T {
    let mut keys: Vec<PathBuf> = image_paths.iter().map(|path| stem_key(path)).collect();
    keys.sort();
    keys.dedup();
    keys.retain(|key| !HELD.with_borrow(|held| held.contains(key)));
    debug_assert!(
        keys.is_empty() || HELD.with_borrow(Vec::is_empty),
        "taking another photo name's lock inside a change could deadlock"
    );
    let locks: Vec<Arc<Mutex<()>>> = keys.iter().map(|key| stem_lock(key)).collect();
    let _guards: Vec<_> = locks
        .iter()
        .map(|lock| lock.lock().unwrap_or_else(PoisonError::into_inner))
        .collect();
    HELD.with_borrow_mut(|held| held.extend(keys.iter().cloned()));
    let _release = Release(keys.len());
    work()
}

/// The photo's metadata as its `.tirdata` holds it (defaults when it has none); writes nothing.
pub(crate) fn read(path: &str) -> ImageMetadata {
    load_sidecar(&parse_virtual_path(path).1)
}

/// Changes the `.tirdata` of `path` (a virtual path) with `change` under the photo name's lock:
/// loads it afresh, lets `change` edit it, and when `change` returns `true` writes the XMP (with
/// `xmp`, `Some(create_if_missing)`, if the photo owns it; never for a virtual copy), then the
/// `.tirdata` with the digests of what the XMP got, so a later XMP read knows they are not newer
/// (`xmp_adjustments_digest`, `xmp_snapshots_digest`).
///
/// A photo without a `.tirdata` first reads its XMP when `xmp` is set (first sight, as a
/// listing would), and that import is written even when `change` returns `false`.
///
/// A `.tirdata` that cannot be read is never lost: one this build cannot read at all is replaced
/// by what the photo's XMP holds, read as on first sight by whichever change comes first (also
/// one without `xmp`, such as cached EXIF; never for a virtual copy), and one read without some
/// fields (`Partial`) keeps its readable fields; before either is written over, a copy is kept
/// beside it (`keep_unreadable_copy`). A file that exists but cannot be opened fails the change.
pub(crate) fn update(
    path: &str,
    xmp: Option<bool>,
    change: impl FnOnce(&mut ImageMetadata) -> Result<bool, String>,
) -> Result<Updated, String> {
    let (source_path, sidecar_path) = parse_virtual_path(path);
    let virtual_copy = path.contains("?vc=");
    let xmp = xmp.filter(|_| !virtual_copy);
    with_stem_locks(&[&source_path], || {
        let read = read_sidecar(&sidecar_path)
            .map_err(|error| format!("Could not read {}: {error}", sidecar_path.display()))?;
        let reads_xmp = match read {
            SidecarRead::Missing => xmp.is_some(),
            SidecarRead::Unparseable => !virtual_copy,
            SidecarRead::Whole(_) | SidecarRead::Partial(..) => false,
        };
        let (mut metadata, unreadable) = match read {
            SidecarRead::Missing => (ImageMetadata::default(), None),
            SidecarRead::Whole(metadata) => (metadata, None),
            SidecarRead::Partial(metadata, fields) => {
                (metadata, Some(format!("fields {}", fields.join(", "))))
            }
            SidecarRead::Unparseable => {
                (ImageMetadata::default(), Some("the whole file".to_string()))
            }
        };
        let imported = reads_xmp && sync_metadata_from_xmp(&source_path, &mut metadata, false);
        let ai_before = AiCheckboxes::of(&metadata.adjustments);
        let written = change(&mut metadata)? || imported;
        if written {
            if let Some(unreadable) = unreadable {
                keep_unreadable_copy(&sidecar_path, &unreadable)?;
            }
            write(&source_path, &sidecar_path, &mut metadata, xmp)?;
            crate::ai_background::cancel_unticked(path, ai_before, &metadata.adjustments);
        }
        Ok(Updated { metadata, written })
    })
}

/// `update` for a change of the edit that needs heavy work (a decode, AI masks, a white balance
/// measurement), which must not run under the lock. `prepare` works from a `read`, outside the
/// lock (`None`: nothing to change), and `apply` writes its result inside it when the photo's
/// edit is still the one `prepare` saw; otherwise both run again on the newer edit. After
/// `MAX_PREPARE_ATTEMPTS` the last result is applied anyway, as before Plan item 141.
pub(crate) fn update_prepared<P>(
    path: &str,
    xmp: Option<bool>,
    prepare: impl Fn(&ImageMetadata) -> Result<Option<P>, String>,
    apply: impl Fn(&mut ImageMetadata, P) -> Result<bool, String>,
) -> Result<Updated, String> {
    let mut attempt = 1;
    loop {
        let seen = read(path);
        let Some(prepared) = prepare(&seen)? else {
            return Ok(Updated {
                metadata: seen,
                written: false,
            });
        };
        let last = attempt == MAX_PREPARE_ATTEMPTS;
        let mut stale = false;
        let updated = update(path, xmp, |metadata| {
            stale = metadata.adjustments != seen.adjustments;
            if stale && !last {
                return Ok(false);
            }
            apply(metadata, prepared)
        })?;
        if !stale || last {
            if stale {
                log::warn!("{path} kept changing; applied the last prepared change");
            }
            return Ok(updated);
        }
        attempt += 1;
    }
}

/// Copies a `.tirdata` that could not be read whole (`unreadable` says what) to
/// `<name>.tirdata.unreadable-<time>` before it is written over, so nothing in it is lost; the
/// copy does not end in `.tirdata`, so no listing takes it for a sidecar. An empty file holds
/// nothing to keep.
fn keep_unreadable_copy(sidecar_path: &Path, unreadable: &str) -> Result<(), String> {
    if fs::metadata(sidecar_path).is_ok_and(|file| file.len() == 0) {
        log::warn!("Replacing the empty {}", sidecar_path.display());
        return Ok(());
    }
    let mut copy = sidecar_path.as_os_str().to_os_string();
    copy.push(format!(
        ".unreadable-{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ));
    let copy = PathBuf::from(copy);
    fs::copy(sidecar_path, &copy).map_err(|error| {
        format!(
            "Could not keep a copy of {} before changing it: {error}",
            sidecar_path.display()
        )
    })?;
    log::error!(
        "Could not read {unreadable} of {}; kept the file as {} before writing it again",
        sidecar_path.display(),
        copy.display()
    );
    Ok(())
}

/// Writes `metadata` as the photo's `.tirdata`, and its XMP first with `xmp` when the photo
/// owns it.
fn write(
    source_path: &Path,
    sidecar_path: &Path,
    metadata: &mut ImageMetadata,
    xmp: Option<bool>,
) -> Result<(), String> {
    crate::color_labels::drop_stale_marker(metadata);
    if let Some(create_if_missing) = xmp
        && owns_stem_xmp(source_path)
        && let Some(digests) = sync_metadata_to_xmp(source_path, metadata, create_if_missing)
    {
        metadata.xmp_adjustments_digest = Some(digests.adjustments);
        metadata.xmp_snapshots_digest = digests.snapshots;
        metadata.xmp_label = digests.label;
    }
    let json = serde_json::to_string_pretty(metadata).map_err(|error| error.to_string())?;
    write_metadata_file(sidecar_path, &json)
}

/// Whether the image owns the XMP of its name (`IMG_1.xmp`): a RAW does, and any other photo
/// unless a RAW of the same name lies beside it, which owns it (owner, 2026-12-15). Such a
/// photo neither writes nor reads `IMG_1.xmp`.
pub(crate) fn owns_stem_xmp(image_path: &Path) -> bool {
    is_raw_file(image_path) || !has_raw_namesake(image_path)
}

/// What an XMP file shows of the programs that wrote it. ThisIsRAW renames an `IMG_1.JPG.xmp` to
/// another form of name, or removes it, only when it holds ThisIsRAW's data: darktable and
/// digiKam name theirs so, and any other program may.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum XmpOrigin {
    /// Created by ThisIsRAW, so the photo's `.tirdata` holds all of it.
    Created,
    /// Another program's file (Lightroom's, say) with ThisIsRAW's data added.
    Written,
    /// Without ThisIsRAW's data, marked as another program's (`OTHER_PROGRAM_MARKS`), or
    /// unreadable.
    Other,
    /// A Lightroom preset, no sidecar at all.
    Preset,
}

/// Text only in the XMPs of darktable and digiKam, which name theirs `IMG_1.JPG.xmp`; it counts
/// even beside ThisIsRAW's data.
const OTHER_PROGRAM_MARKS: [&str; 2] = ["darktable", "digikam.org"];
const PRESET_MARK: &str = "crs:PresetType";

pub(crate) fn xmp_origin(xmp_path: &Path) -> XmpOrigin {
    let Ok(bytes) = fs::read(xmp_path) else {
        return XmpOrigin::Other;
    };
    let text = String::from_utf8_lossy(&bytes);
    if text.contains(PRESET_MARK) {
        XmpOrigin::Preset
    } else if !text.contains(APP_XMP_NAMESPACE)
        || OTHER_PROGRAM_MARKS.iter().any(|mark| text.contains(mark))
    {
        XmpOrigin::Other
    } else if text.contains(r#"x:xmptk="ThisIsRAW""#) {
        XmpOrigin::Created
    } else {
        XmpOrigin::Written
    }
}

/// Whether the XMP is ThisIsRAW's to rename or remove.
pub(crate) fn has_own_xmp_data(xmp_path: &Path) -> bool {
    matches!(
        xmp_origin(xmp_path),
        XmpOrigin::Created | XmpOrigin::Written
    )
}

/// Whether a RAW with the stem of `image_path` lies beside it, its extension in lower or upper
/// case (mixed case counts only where the file system ignores case).
fn has_raw_namesake(image_path: &Path) -> bool {
    let Some(stem) = image_path.file_stem().map(|stem| stem.to_string_lossy()) else {
        return false;
    };
    RAW_EXTENSIONS.iter().any(|(extension, _)| {
        [extension.to_string(), extension.to_uppercase()]
            .iter()
            .any(|extension| {
                image_path
                    .with_file_name(format!("{stem}.{extension}"))
                    .is_file()
            })
    })
}

/// Once, at the first launch with XMP sync on (owner decision 5, 2026-12-15): rewrites the
/// shared XMP of every RAW+JPEG pair in the library (`IMG_1.xmp`, which the JPEG used to write
/// too) from the RAW's `.tirdata`, in the background, without a history step. Until then, and
/// afterwards, the RAW's next change rewrites it anyway.
pub(crate) fn repair_shared_xmps_once(app_handle: &AppHandle) {
    let Ok(marker) = app_handle
        .path()
        .app_data_dir()
        .map(|dir| dir.join(REPAIR_MARKER))
    else {
        return;
    };
    let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();
    if marker.exists() || !settings.enable_xmp_sync.unwrap_or(false) {
        return;
    }
    let roots = crate::keyword_index::library_roots(&settings);
    std::thread::spawn(move || {
        let (repaired, kept) = repair_shared_xmps(&roots);
        log::info!(
            "Rewrote {repaired} shared RAW+JPEG XMPs from the RAW; kept {kept} changed elsewhere"
        );
        if let Err(error) = fs::write(&marker, "") {
            log::warn!("Could not record the shared XMP repair: {error}");
        }
    });
}

/// `repair_shared_xmps_once` for the folders under `roots`; returns how many XMPs it rewrote and
/// how many it kept because they changed after ThisIsRAW last wrote them (newer than every
/// `.tirdata` of their name; e.g. edited in Lightroom). An XMP whose RAW has no `.tirdata`, or
/// a cloud placeholder, is left alone too.
fn repair_shared_xmps(roots: &[PathBuf]) -> (usize, usize) {
    let mut names: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    for entry in roots
        .iter()
        .flat_map(|root| WalkDir::new(root).follow_links(false))
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
    {
        let path = entry.into_path();
        names.entry(stem_key(&path)).or_default().push(path);
    }

    let (mut repaired, mut kept) = (0, 0);
    for files in names.values() {
        let images: Vec<&PathBuf> = files
            .iter()
            .filter(|path| is_supported_image_file(path))
            .collect();
        let Some(raw) = images.iter().find(|path| is_raw_file(path)) else {
            continue;
        };
        let xmp = files.iter().find(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("xmp"))
        });
        let raw_sidecar = get_primary_sidecar_path(raw);
        let Some(xmp) =
            xmp.filter(|_| images.iter().any(|path| !is_raw_file(path)) && raw_sidecar.is_file())
        else {
            continue;
        };
        if is_cloud_placeholder(xmp) || is_cloud_placeholder(&raw_sidecar) {
            continue;
        }
        let last_written = images
            .iter()
            .map(|image| modified_nanos(&get_primary_sidecar_path(image)))
            .max()
            .unwrap_or(0);
        if modified_nanos(xmp) > last_written {
            log::info!("Kept {}: changed after ThisIsRAW wrote it", xmp.display());
            kept += 1;
            continue;
        }
        match update(&raw.to_string_lossy(), Some(false), |_| Ok(true)) {
            Ok(_) => repaired += 1,
            Err(error) => log::warn!("Could not rewrite {}: {error}", xmp.display()),
        }
    }
    (repaired, kept)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn folder_with(names: &[&str]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for name in names {
            fs::write(folder.path().join(name), name).unwrap();
        }
        folder
    }

    #[test]
    fn a_raw_its_namesake_and_their_copies_share_one_key() {
        let folder = Path::new("/photos");
        let key = stem_key(&folder.join("IMG_1.RAF"));
        assert_eq!(key, folder.join("img_1"));
        assert_eq!(stem_key(&folder.join("img_1.jpg")), key);
        let (copy, _) = parse_virtual_path("/photos/IMG_1.JPG?vc=ab12cd&name=bw");
        assert_eq!(stem_key(&copy), key);
        assert_ne!(stem_key(&folder.join("IMG_10.RAF")), key);
        assert_ne!(stem_key(&Path::new("/other").join("IMG_1.RAF")), key);
    }

    #[test]
    fn only_a_raw_owns_the_xmp_of_a_pair() {
        let folder = folder_with(&[
            "IMG_1.RAF",
            "IMG_1.JPG",
            "IMG_2.jpg",
            "IMG_3.DNG",
            "IMG_3.tif",
        ]);
        let path = |name: &str| folder.path().join(name);
        assert!(owns_stem_xmp(&path("IMG_1.RAF")));
        assert!(!owns_stem_xmp(&path("IMG_1.JPG")));
        assert!(owns_stem_xmp(&path("IMG_2.jpg")));
        assert!(!owns_stem_xmp(&path("IMG_3.tif")));
    }

    #[test]
    fn a_change_inside_held_locks_does_not_wait_for_itself() {
        let folder = folder_with(&["IMG_1.RAF"]);
        let image = folder.path().join("IMG_1.RAF");
        let path = image.to_string_lossy().into_owned();
        let updated = with_stem_locks(&[&image], || {
            update(&path, None, |metadata| {
                metadata.rating = 4;
                Ok(true)
            })
        })
        .unwrap();
        assert!(updated.written);
        assert_eq!(read(&path).rating, 4);
    }

    #[test]
    fn concurrent_changes_of_one_name_are_all_kept() {
        let folder = folder_with(&["IMG_1.RAF", "IMG_1.JPG"]);
        let paths: Vec<String> = ["IMG_1.RAF", "IMG_1.JPG", "IMG_1.JPG?vc=ab12cd"]
            .iter()
            .map(|name| folder.path().join(name).to_string_lossy().into_owned())
            .collect();
        let done = Arc::new(AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let paths = &paths;
                let done = done.clone();
                scope.spawn(move || {
                    for step in 0..25 {
                        let path = &paths[(thread + step) % paths.len()];
                        update(path, None, |metadata| {
                            metadata
                                .tags
                                .get_or_insert_with(Vec::new)
                                .push(format!("user:{thread}-{step}"));
                            Ok(true)
                        })
                        .unwrap();
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        let kept: usize = paths
            .iter()
            .map(|path| read(path).tags.unwrap_or_default().len())
            .sum();
        assert_eq!(kept, done.load(Ordering::Relaxed));
    }

    fn xmp_rating(folder: &tempfile::TempDir) -> Option<u8> {
        crate::file_management::extract_xmp_rating(
            &fs::read_to_string(folder.path().join("IMG_1.xmp")).ok()?,
        )
    }

    /// The plan's stress test: many writers at once on a RAW and its JPEG keep every change,
    /// and the shared XMP holds the RAW's values only.
    #[test]
    fn concurrent_writers_on_a_pair_keep_every_change_and_the_xmp_follows_the_raw() {
        const STEPS: usize = 30;
        let folder = folder_with(&["IMG_1.RAF", "IMG_1.JPG"]);
        let raw = folder
            .path()
            .join("IMG_1.RAF")
            .to_string_lossy()
            .into_owned();
        let jpeg = folder
            .path()
            .join("IMG_1.JPG")
            .to_string_lossy()
            .into_owned();
        let pair = [(&raw, 5_u8), (&jpeg, 1_u8)];
        std::thread::scope(|scope| {
            for (path, rating) in pair {
                // Editor save: one adjustment.
                scope.spawn(move || {
                    for step in 0..STEPS {
                        update(path, Some(true), |metadata| {
                            if !metadata.adjustments.is_object() {
                                metadata.adjustments = serde_json::json!({});
                            }
                            metadata.adjustments["contrast"] = serde_json::json!(step);
                            Ok(true)
                        })
                        .unwrap();
                    }
                });
                // Paste or Auto Sync: another adjustment, prepared outside the lock.
                scope.spawn(move || {
                    for step in 0..STEPS {
                        update_prepared(
                            path,
                            Some(true),
                            |_| Ok(Some(step)),
                            |metadata, step| {
                                if !metadata.adjustments.is_object() {
                                    metadata.adjustments = serde_json::json!({});
                                }
                                metadata.adjustments["exposure"] = serde_json::json!(step);
                                Ok(true)
                            },
                        )
                        .unwrap();
                    }
                });
                // Rating, then label and keywords, then the stack and EXIF.
                scope.spawn(move || {
                    for step in 0..STEPS {
                        let last = step + 1 == STEPS;
                        update(path, Some(true), |metadata| {
                            metadata.rating = if last { rating } else { (step % 5) as u8 };
                            Ok(true)
                        })
                        .unwrap();
                    }
                });
                scope.spawn(move || {
                    for step in 0..STEPS {
                        update(path, Some(true), |metadata| {
                            let tags = metadata.tags.get_or_insert_with(Vec::new);
                            tags.retain(|tag| !tag.starts_with("color:"));
                            tags.push(format!("user:{step}"));
                            tags.push("color:red".to_string());
                            Ok(true)
                        })
                        .unwrap();
                    }
                });
                scope.spawn(move || {
                    for step in 0..STEPS {
                        update(path, Some(true), |metadata| {
                            metadata.xmp_stack = Some(crate::image_processing::XmpStackMetadata {
                                id: "stack".to_string(),
                                order: u32::from(rating == 1),
                                is_cover: rating == 5,
                                collapsed: step % 2 == 0,
                            });
                            metadata
                                .exif
                                .get_or_insert_with(HashMap::new)
                                .insert("Artist".to_string(), format!("{step}"));
                            Ok(true)
                        })
                        .unwrap();
                    }
                });
            }
        });

        let last = serde_json::json!(STEPS - 1);
        for (path, rating) in pair {
            let metadata = read(path);
            assert_eq!(metadata.rating, rating, "{path}");
            assert_eq!(metadata.adjustments["contrast"], last, "{path}");
            assert_eq!(metadata.adjustments["exposure"], last, "{path}");
            let tags = metadata.tags.unwrap();
            assert!((0..STEPS).all(|step| tags.contains(&format!("user:{step}"))));
            assert_eq!(metadata.exif.unwrap()["Artist"], format!("{}", STEPS - 1));
            assert_eq!(metadata.xmp_stack.unwrap().is_cover, rating == 5);
        }
        assert_eq!(xmp_rating(&folder), Some(5));
        assert!(!folder.path().join("IMG_1.JPG.xmp").exists());
    }

    #[test]
    fn a_photo_without_a_raw_namesake_writes_its_own_xmp() {
        let folder = folder_with(&["IMG_1.JPG"]);
        let jpeg = folder
            .path()
            .join("IMG_1.JPG")
            .to_string_lossy()
            .into_owned();
        update(&jpeg, Some(true), |metadata| {
            metadata.rating = 3;
            Ok(true)
        })
        .unwrap();
        assert_eq!(xmp_rating(&folder), Some(3));
    }

    #[test]
    fn the_repair_rewrites_a_pairs_xmp_from_the_raw_unless_changed_elsewhere() {
        let folder = folder_with(&["IMG_1.RAF", "IMG_1.JPG", "IMG_2.RAF", "IMG_2.JPG"]);
        let path = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
        for (name, rating) in [
            ("IMG_1.RAF", 5),
            ("IMG_2.RAF", 5),
            ("IMG_1.JPG", 1),
            ("IMG_2.JPG", 1),
        ] {
            update(&path(name), None, |metadata| {
                metadata.rating = rating;
                Ok(true)
            })
            .unwrap();
        }
        // The JPEGs wrote the shared XMPs before Plan item 141; IMG_2's was edited elsewhere
        // afterwards.
        let jpeg_xmp = "<rdf:Description><xmp:Rating>1</xmp:Rating></rdf:Description>";
        let past = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        for (name, modified) in [("IMG_1.xmp", past), ("IMG_2.xmp", future)] {
            let xmp = folder.path().join(name);
            fs::write(&xmp, jpeg_xmp).unwrap();
            fs::File::options()
                .write(true)
                .open(&xmp)
                .unwrap()
                .set_modified(modified)
                .unwrap();
        }

        assert_eq!(repair_shared_xmps(&[folder.path().to_path_buf()]), (1, 1));
        assert_eq!(xmp_rating(&folder), Some(5));
        assert_eq!(
            fs::read_to_string(folder.path().join("IMG_2.xmp")).unwrap(),
            jpeg_xmp
        );
        assert_eq!(read(&path("IMG_1.JPG")).rating, 1);
    }

    #[test]
    fn a_prepared_change_is_prepared_again_when_the_edit_changed_meanwhile() {
        let folder = folder_with(&["IMG_1.RAF"]);
        let path = folder
            .path()
            .join("IMG_1.RAF")
            .to_string_lossy()
            .into_owned();
        let prepared = AtomicUsize::new(0);
        update_prepared(
            &path,
            None,
            |seen| {
                if prepared.fetch_add(1, Ordering::Relaxed) == 0 {
                    // Another command changes the edit while this one prepares.
                    update(&path, None, |metadata| {
                        metadata.adjustments = serde_json::json!({ "exposure": 1.0 });
                        Ok(true)
                    })?;
                }
                Ok(Some(seen.adjustments.get("exposure").cloned()))
            },
            |metadata, exposure| {
                metadata.adjustments["contrast"] = serde_json::json!(exposure);
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(prepared.load(Ordering::Relaxed), 2);
        let adjustments = read(&path).adjustments;
        assert_eq!(adjustments["exposure"], 1.0);
        assert_eq!(adjustments["contrast"], 1.0);
    }

    fn unreadable_copies(folder: &tempfile::TempDir) -> Vec<String> {
        fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tirdata.unreadable-"))
            .collect()
    }

    /// One field of another type (e.g. from a newer build) no longer costs the edit: the
    /// other fields are read, and the file is kept as a copy before the next change writes it.
    #[test]
    fn a_sidecar_with_an_unreadable_field_keeps_the_rest_and_a_copy() {
        let folder = folder_with(&["IMG_1.RAF"]);
        let path = folder.path().join("IMG_1.RAF");
        let sidecar = get_primary_sidecar_path(&path);
        let original = r#"{"version":1,"rating":"five","adjustments":{"exposure":1.5},
            "tags":["user:kept"],"snapshots":[{"unknown":true}]}"#;
        fs::write(&sidecar, original).unwrap();

        let path = path.to_string_lossy().into_owned();
        let seen = read(&path);
        assert_eq!(seen.adjustments["exposure"], 1.5);
        assert_eq!(seen.tags, Some(vec!["user:kept".to_string()]));
        assert_eq!(seen.rating, 0);
        assert!(
            unreadable_copies(&folder).is_empty(),
            "reading writes nothing"
        );

        update(&path, None, |metadata| {
            metadata.rating = 3;
            Ok(true)
        })
        .unwrap();
        let written = read(&path);
        assert_eq!(written.rating, 3);
        assert_eq!(written.adjustments["exposure"], 1.5);
        assert_eq!(written.tags, Some(vec!["user:kept".to_string()]));
        let copies = unreadable_copies(&folder);
        assert_eq!(copies.len(), 1);
        assert_eq!(
            fs::read_to_string(folder.path().join(&copies[0])).unwrap(),
            original
        );

        update(&path, None, |metadata| {
            metadata.rating = 4;
            Ok(true)
        })
        .unwrap();
        assert_eq!(
            unreadable_copies(&folder).len(),
            1,
            "a whole file needs no copy"
        );
    }

    /// A file that is no sidecar at all (cut off, empty) gets the photo's XMP back on the first
    /// change, also one that does not sync the XMP (cached EXIF); a cut-off file is kept as a
    /// copy, an empty one is not.
    #[test]
    fn an_unparseable_sidecar_is_replaced_by_the_xmp_on_the_first_change() {
        let folder = folder_with(&["IMG_1.RAF"]);
        let path = folder.path().join("IMG_1.RAF");
        let sidecar = get_primary_sidecar_path(&path);
        let path = path.to_string_lossy().into_owned();
        update(&path, Some(true), |metadata| {
            metadata.rating = 4;
            Ok(true)
        })
        .unwrap();
        assert_eq!(xmp_rating(&folder), Some(4));

        fs::write(&sidecar, r#"{"version":1,"rat"#).unwrap();
        let updated = update(&path, None, |metadata| {
            metadata.exif = Some(Default::default());
            Ok(true)
        })
        .unwrap();
        assert!(updated.written);
        assert_eq!(read(&path).rating, 4);
        assert_eq!(unreadable_copies(&folder).len(), 1);

        fs::write(&sidecar, "").unwrap();
        update(&path, Some(true), |_| Ok(false)).unwrap();
        assert_eq!(read(&path).rating, 4);
        assert_eq!(
            unreadable_copies(&folder).len(),
            1,
            "an empty file is not kept"
        );
    }

    /// A sidecar that exists but cannot be opened fails the change instead of being replaced.
    #[test]
    fn a_sidecar_that_cannot_be_opened_is_never_written_over() {
        let folder = folder_with(&["IMG_1.RAF"]);
        let path = folder.path().join("IMG_1.RAF");
        fs::create_dir(get_primary_sidecar_path(&path)).unwrap();
        let result = update(&path.to_string_lossy(), None, |metadata| {
            metadata.rating = 5;
            Ok(true)
        });
        assert!(result.is_err());
        assert!(get_primary_sidecar_path(&path).is_dir());
    }
}
