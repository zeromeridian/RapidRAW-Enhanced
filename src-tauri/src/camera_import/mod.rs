//! Import from cameras connected over PTP (Plan item 138, `docs/IMPORT_PLAN.md` "Camera import
//! over PTP").
//!
//! A camera that does not mount as a drive is reached through the operating system's own camera
//! framework: ImageCaptureCore on macOS, as Image Capture does. Linux reaches cameras through the
//! desktop's GVfs folders (`gvfs`), which are ordinary paths and import as cards do
//! (`photo_import`); Windows lists no cameras yet. A camera and its photos are named by `camera://` ids, which pass through the Import
//! dialog like paths but are never paths on disk: `camera://<camera>` for a camera and
//! `camera://<camera>/<folders>/<file>` for a photo on it.

// Its tests also run on macOS; GVfs folder names (`gphoto2:host=…`) cannot exist on Windows.
#[cfg(any(target_os = "linux", all(test, target_os = "macos")))]
mod gvfs;
#[cfg(target_os = "macos")]
mod macos;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use chrono::NaiveDateTime;
use image::DynamicImage;
use tauri::AppHandle;

use crate::photo_import::{ImportCandidate, ImportVolume};

const CAMERA_ID_PREFIX: &str = "camera://";

/// What a camera's listing tells of one of its photos.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ListedPhoto {
    capture_time: NaiveDateTime,
    size: u64,
}

/// The photos last listed, by id, so a preview of a name or a date folder, or a check for
/// suspected duplicates, needs no trip to the camera.
static LISTED: LazyLock<Mutex<HashMap<String, ListedPhoto>>> = LazyLock::new(Mutex::default);

fn listed() -> std::sync::MutexGuard<'static, HashMap<String, ListedPhoto>> {
    LISTED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether `path` names a camera or a photo on one rather than a file.
pub fn is_camera_id(path: &str) -> bool {
    path.starts_with(CAMERA_ID_PREFIX)
}

/// The id of the camera `key` names; `key` keeps only characters that are safe in an id.
#[cfg(any(target_os = "macos", test))]
fn camera_id(key: &str) -> String {
    let key: String = key
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            }
        })
        .collect();
    format!("{CAMERA_ID_PREFIX}{key}")
}

/// The id of the photo at `path` (folders and file name, `/`-separated) on camera `camera_id`.
#[cfg(any(target_os = "macos", test))]
fn photo_id(camera_id: &str, path: &str) -> String {
    format!("{camera_id}/{}", path.trim_start_matches('/'))
}

/// The camera id a photo id (or a camera id) belongs to.
fn camera_of(id: &str) -> Option<&str> {
    let rest = id.strip_prefix(CAMERA_ID_PREFIX)?;
    let end = rest.find('/').unwrap_or(rest.len());
    (end > 0).then(|| &id[..CAMERA_ID_PREFIX.len() + end])
}

/// Remembers `camera`'s listed photos, replacing those listed before for it.
#[cfg(any(target_os = "macos", test))]
fn remember_listing(camera: &str, photos: &[(String, ListedPhoto)]) {
    let mut listed = listed();
    listed.retain(|id, _| camera_of(id) != Some(camera));
    listed.extend(photos.iter().cloned());
}

/// The capture time of the photo `id`, from the camera's last listing.
pub fn capture_time(id: &str) -> Option<NaiveDateTime> {
    listed().get(id).map(|photo| photo.capture_time)
}

/// The file size of the photo `id` in bytes, from the camera's last listing.
pub fn file_size(id: &str) -> Option<u64> {
    listed().get(id).map(|photo| photo.size)
}

/// The cameras connected over PTP, as Import sources: `camera://` ids on macOS, the GVfs camera
/// folders' `DCIM` paths on Linux. Cameras that mount as a drive are left out: Import lists them
/// as drives.
pub fn list_cameras(app_handle: &AppHandle) -> Vec<ImportVolume> {
    #[cfg(target_os = "macos")]
    {
        macos::list_cameras(app_handle).unwrap_or_else(|error| {
            log::warn!("[import] Could not list cameras: {error}");
            Vec::new()
        })
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app_handle;
        gvfs::list_cameras()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = app_handle;
        Vec::new()
    }
}

/// The photos on camera `id` (all its folders), in no particular order. Waits until the camera
/// has listed its contents; stops early, with nothing, once `is_current` turns false.
pub fn list_photos(
    id: &str,
    is_current: &dyn Fn() -> bool,
    app_handle: &AppHandle,
) -> Result<Vec<ImportCandidate>, String> {
    let camera = camera_of(id).ok_or_else(|| format!("Not a camera: {id}"))?;
    #[cfg(target_os = "macos")]
    {
        let photos = macos::list_photos(camera, is_current, app_handle)?;
        remember_listing(camera, &photos);
        Ok(photos
            .into_iter()
            .map(|(path, photo)| ImportCandidate::new(path, photo.capture_time))
            .collect())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (camera, is_current, app_handle);
        Err(UNSUPPORTED.to_string())
    }
}

/// The cameras an import is reading from. A camera answers one request at a time, so their
/// previews wait until the import is done (owner 2026-12-18: an import got ≈ 3 MB/s of the
/// camera's ≈ 27 MB/s while previews loaded).
static IMPORTING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

fn importing() -> std::sync::MutexGuard<'static, HashSet<String>> {
    IMPORTING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Marks the cameras among an import's sources as importing until dropped.
pub struct ImportingCameras(HashSet<String>);

impl ImportingCameras {
    pub fn new(sources: &[String]) -> Self {
        let cameras: HashSet<String> = sources
            .iter()
            .filter_map(|source| camera_of(source))
            .map(str::to_string)
            .collect();
        importing().extend(cameras.iter().cloned());
        Self(cameras)
    }
}

impl Drop for ImportingCameras {
    fn drop(&mut self) {
        importing().retain(|camera| !self.0.contains(camera));
    }
}

/// A preview of the photo `id` from the camera, its long side at most `max_size` pixels; refused
/// while an import reads from that camera.
pub fn thumbnail(id: &str, max_size: u32, app_handle: &AppHandle) -> Result<DynamicImage, String> {
    if camera_of(id).is_some_and(|camera| importing().contains(camera)) {
        return Err("The camera is importing; its previews follow once the import is done.".into());
    }
    #[cfg(target_os = "macos")]
    {
        macos::thumbnail(id, max_size, app_handle)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (id, max_size, app_handle);
        Err(UNSUPPORTED.to_string())
    }
}

/// Copies the photo `id` from the camera into the new file `to`, which takes the photo's file
/// date; nothing on the camera is changed. Stops with an error between parts of the photo once
/// `is_cancelled`. A failed or stopped copy can leave part of the photo in `to`.
pub fn download(
    id: &str,
    to: &Path,
    is_cancelled: &dyn Fn() -> bool,
    app_handle: &AppHandle,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::download(id, to, is_cancelled, app_handle)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (id, to, is_cancelled, app_handle);
        Err(UNSUPPORTED.to_string())
    }
}

#[cfg(not(target_os = "macos"))]
const UNSUPPORTED: &str = "Cameras connected over USB are not supported on this platform";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_ids_keep_only_safe_characters() {
        assert_eq!(
            camera_id("0x14200000/04cb:02f1"),
            "camera://0x14200000-04cb-02f1"
        );
        assert!(is_camera_id(&camera_id("X")));
        assert!(!is_camera_id("/Volumes/EOS_DIGITAL/DCIM"));
    }

    #[test]
    fn photo_ids_name_their_camera() {
        let camera = camera_id("abc");
        let photo = photo_id(&camera, "/DCIM/100_FUJI/DSCF0001.RAF");
        assert_eq!(photo, "camera://abc/DCIM/100_FUJI/DSCF0001.RAF");
        assert_eq!(camera_of(&photo), Some(camera.as_str()));
        assert_eq!(camera_of(&camera), Some(camera.as_str()));
        assert_eq!(camera_of("camera://"), None);
        assert_eq!(camera_of("/DCIM/DSCF0001.RAF"), None);
    }

    #[test]
    fn an_import_marks_only_its_cameras_until_it_ends() {
        let camera = camera_id("test-importing");
        let card = "/Volumes/CARD/DCIM/100_FUJI/B.RAF".to_string();
        {
            let _importing =
                ImportingCameras::new(&[photo_id(&camera, "DCIM/A.RAF"), card.clone()]);
            assert!(importing().contains(&camera));
            assert!(!importing().contains(&card));
        }
        assert!(!importing().contains(&camera));
    }

    #[test]
    fn a_new_listing_replaces_only_its_own_camera() {
        let date = |second: u32| {
            NaiveDateTime::parse_from_str(&format!("2026-12-18 10:00:{second:02}"), "%F %T")
                .unwrap()
        };
        let photo = |camera: &str, name: &str, second: u32| {
            let listed = ListedPhoto {
                capture_time: date(second),
                size: u64::from(second) * 1000,
            };
            (photo_id(camera, name), listed)
        };
        let (first, second) = (camera_id("test-first"), camera_id("test-second"));
        remember_listing(
            &first,
            &[photo(&first, "A.RAF", 1), photo(&first, "B.RAF", 2)],
        );
        remember_listing(&second, &[photo(&second, "A.RAF", 3)]);
        remember_listing(&first, &[photo(&first, "C.RAF", 4)]);
        assert_eq!(capture_time(&photo_id(&first, "A.RAF")), None);
        assert_eq!(capture_time(&photo_id(&first, "C.RAF")), Some(date(4)));
        assert_eq!(file_size(&photo_id(&first, "C.RAF")), Some(4000));
        assert_eq!(capture_time(&photo_id(&second, "A.RAF")), Some(date(3)));
    }
}
