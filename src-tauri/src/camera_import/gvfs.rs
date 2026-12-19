//! Linux: cameras connected over PTP, as the desktop's GVfs serves them (Plan item 138, phase 3;
//! GNOME, Cinnamon and Xfce; KDE does not use GVfs). GVfs claims a camera when it is connected and
//! shows it as a folder under `$XDG_RUNTIME_DIR/gvfs/gphoto2:host=…`, so its `DCIM` folder is an
//! ordinary path and imports as a card does (`photo_import`), only always as a Copy.

use std::fs;
use std::path::{Path, PathBuf};

use crate::photo_import::ImportVolume;

/// The folder name GVfs gives a camera it reaches through libgphoto2; the rest names the camera.
const GPHOTO2_PREFIX: &str = "gphoto2:host=";

/// The cameras GVfs serves now; none when it does not run.
#[cfg(target_os = "linux")]
pub(super) fn list_cameras() -> Vec<ImportVolume> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|runtime| cameras_in(&Path::new(&runtime).join("gvfs")))
        .unwrap_or_default()
}

/// The cameras in the GVfs folder `gvfs`, one source for each `DCIM` folder. iPhones and iPads
/// are left out, as on macOS (owner: Import is for cameras).
fn cameras_in(gvfs: &Path) -> Vec<ImportVolume> {
    let Ok(entries) = fs::read_dir(gvfs) else {
        return Vec::new();
    };
    let mut mounts: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    mounts.sort();
    let mut volumes = Vec::new();
    for mount in mounts {
        let Some(host) = mount
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(GPHOTO2_PREFIX))
        else {
            continue;
        };
        let name = camera_name(host);
        if name.starts_with("Apple") {
            continue;
        }
        let folders = dcim_folders(&mount);
        let is_one = folders.len() == 1;
        volumes.extend(folders.into_iter().map(|(storage, dcim)| ImportVolume {
            name: match storage {
                Some(storage) if !is_one => format!("{name} ({storage})"),
                _ => name.clone(),
            },
            path: dcim.to_string_lossy().into_owned(),
            is_camera: true,
        }));
    }
    volumes
}

/// The camera's `DCIM` folders: at its top, or else one in each of its storages (a camera with
/// two card slots), named by the storage's folder.
fn dcim_folders(mount: &Path) -> Vec<(Option<String>, PathBuf)> {
    let dcim = mount.join("DCIM");
    if dcim.is_dir() {
        return vec![(None, dcim)];
    }
    let Ok(entries) = fs::read_dir(mount) else {
        return Vec::new();
    };
    let mut folders: Vec<(Option<String>, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let dcim = entry.path().join("DCIM");
            dcim.is_dir()
                .then(|| (Some(entry.file_name().to_string_lossy().into_owned()), dcim))
        })
        .collect();
    folders.sort();
    folders
}

/// A readable name from GVfs's host part: `Fuji_Photo_Film_Co.__Ltd._X-M5_5A12345678` reads
/// `Fuji Photo Film Co. Ltd. X-M5`, without the serial number; an older GVfs names only the
/// USB port (`%5Busb%3A002%2C007%5D`), which reads `Camera [usb:002,007]`.
fn camera_name(host: &str) -> String {
    let decoded = percent_decoded(host);
    if decoded.starts_with('[') {
        return format!("Camera {decoded}");
    }
    let mut words: Vec<&str> = decoded
        .split(['_', ' '])
        .filter(|word| !word.is_empty())
        .collect();
    let is_serial = |word: &&str| {
        word.len() >= 8
            && word
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
            && word.chars().any(|character| character.is_ascii_digit())
    };
    if words.len() > 1 && words.last().is_some_and(is_serial) {
        words.pop();
    }
    words.join(" ")
}

/// `text` with its `%XX` escapes decoded.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%')
            .then(|| text.get(index + 1..index + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_is_named_without_its_serial_number_or_by_its_port() {
        assert_eq!(
            camera_name("Fuji_Photo_Film_Co.__Ltd._X-M5_5A12345678"),
            "Fuji Photo Film Co. Ltd. X-M5"
        );
        assert_eq!(
            camera_name("Canon_Inc._Canon_Digital_Camera"),
            "Canon Inc. Canon Digital Camera"
        );
        assert_eq!(camera_name("%5Busb%3A002%2C007%5D"), "Camera [usb:002,007]");
        assert_eq!(percent_decoded("100%"), "100%");
    }

    #[test]
    fn each_dcim_folder_of_a_gvfs_camera_is_a_source_and_other_mounts_are_not() {
        let gvfs = tempfile::tempdir().unwrap();
        let root = gvfs.path();
        fs::create_dir_all(root.join("gphoto2:host=Nikon_Corp._Z_6_3001234567/DCIM")).unwrap();
        fs::create_dir_all(root.join("gphoto2:host=Sony_ILCE-7M4/store_00010001/DCIM")).unwrap();
        fs::create_dir_all(root.join("gphoto2:host=Sony_ILCE-7M4/store_00020001/DCIM")).unwrap();
        fs::create_dir_all(root.join("gphoto2:host=Apple_Inc._iPhone_00008110/DCIM")).unwrap();
        fs::create_dir_all(root.join("mtp:host=Google_Pixel_8/Internal storage/DCIM")).unwrap();
        fs::create_dir_all(root.join("smb-share:server=nas,share=photos/DCIM")).unwrap();

        let volumes: Vec<(String, PathBuf, bool)> = cameras_in(root)
            .into_iter()
            .map(|volume| (volume.name, PathBuf::from(volume.path), volume.is_camera))
            .collect();
        assert_eq!(
            volumes,
            [
                (
                    "Nikon Corp. Z 6".to_owned(),
                    root.join("gphoto2:host=Nikon_Corp._Z_6_3001234567/DCIM"),
                    true
                ),
                (
                    "Sony ILCE-7M4 (store_00010001)".to_owned(),
                    root.join("gphoto2:host=Sony_ILCE-7M4/store_00010001/DCIM"),
                    true
                ),
                (
                    "Sony ILCE-7M4 (store_00020001)".to_owned(),
                    root.join("gphoto2:host=Sony_ILCE-7M4/store_00020001/DCIM"),
                    true
                ),
            ]
        );
        assert!(cameras_in(&root.join("missing")).is_empty());
    }
}
