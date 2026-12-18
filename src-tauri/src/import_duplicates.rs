//! Suspected duplicates at import (Plan item 138, follow-up 2c; `docs/IMPORT_PLAN.md` decision 7),
//! Lightroom Classic's "Don't Import Suspected Duplicates": a photo to import is a suspected
//! duplicate when a Library photo has the same original file name (the name before its first
//! rename, compared without case), the same EXIF capture time and the same file size. Checked only
//! while the Import dialog's switch is on (owner 2026-12-18), against the Library index.
//!
//! Each fact of a photo to import is read only when the ones before it matched, so a source whose
//! names are new to the Library costs no reads. A photo on a camera is compared by what the
//! camera's listing said, without a download.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use rayon::prelude::*;
use serde::Serialize;
use tauri::AppHandle;

use crate::camera_import;
use crate::exif_processing::try_get_exif_creation_date;
use crate::file_management::{original_file_name, without_file_mapping};
use crate::keyword_index::{IndexedOriginal, indexed_originals};
use crate::photo_import::IMPORT_SCAN_THREADS;

/// The Library photos by lowercased original name and capture time.
struct LibraryOriginals {
    names: HashSet<String>,
    by_name_and_time: HashMap<(String, NaiveDateTime), Vec<PathBuf>>,
}

impl LibraryOriginals {
    fn new(originals: Vec<IndexedOriginal>) -> Self {
        let mut library = Self {
            names: HashSet::new(),
            by_name_and_time: HashMap::new(),
        };
        for original in originals {
            let name = original.name.to_lowercase();
            library.names.insert(name.clone());
            library
                .by_name_and_time
                .entry((name, original.capture_time))
                .or_default()
                .push(original.path);
        }
        library
    }

    /// Whether `facts` match a Library photo other than the source itself (a source inside the
    /// Library is not its own duplicate).
    fn holds(&self, source: &str, facts: &dyn PhotoFacts) -> bool {
        let Some(name) = facts.name().map(|name| name.to_lowercase()) else {
            return false;
        };
        if !self.names.contains(&name) {
            return false;
        }
        let Some(paths) = facts
            .capture_time()
            .and_then(|time| self.by_name_and_time.get(&(name, time)))
        else {
            return false;
        };
        let Some(size) = facts.size() else {
            return false;
        };
        paths.iter().any(|path| {
            path != Path::new(source) && fs::metadata(path).is_ok_and(|file| file.len() == size)
        })
    }
}

/// What a photo to import is compared by.
trait PhotoFacts {
    /// Its original file name.
    fn name(&self) -> Option<String>;
    /// The capture time its EXIF records.
    fn capture_time(&self) -> Option<NaiveDateTime>;
    fn size(&self) -> Option<u64>;
}

/// A file on a card or disk: its sidecar's original name, else its own.
struct FileFacts<'a>(&'a Path);

impl PhotoFacts for FileFacts<'_> {
    fn name(&self) -> Option<String> {
        Some(original_file_name(self.0))
    }

    fn capture_time(&self) -> Option<NaiveDateTime> {
        try_get_exif_creation_date(self.0)
    }

    fn size(&self) -> Option<u64> {
        fs::metadata(self.0).ok().map(|file| file.len())
    }
}

/// A photo on a camera connected over PTP, as its camera listed it.
struct CameraFacts<'a>(&'a str);

impl PhotoFacts for CameraFacts<'_> {
    fn name(&self) -> Option<String> {
        Some(
            Path::new(self.0)
                .file_name()?
                .to_string_lossy()
                .into_owned(),
        )
    }

    fn capture_time(&self) -> Option<NaiveDateTime> {
        camera_import::capture_time(self.0)
    }

    fn size(&self) -> Option<u64> {
        camera_import::file_size(self.0)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuspectedDuplicates {
    /// The photos of `paths` that are suspected duplicates.
    paths: Vec<String>,
    /// The Library index is still being built, so some duplicates may not be found yet.
    is_scanning: bool,
}

/// The photos among `paths` (as `scan_import_source` lists them) that the Library already holds.
#[tauri::command]
pub async fn find_suspected_duplicates(
    paths: Vec<String>,
    app_handle: AppHandle,
) -> Result<SuspectedDuplicates, String> {
    crate::blocking_command::run_blocking(move || {
        let (originals, is_scanning) = indexed_originals(&app_handle)?;
        let library = LibraryOriginals::new(originals);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(IMPORT_SCAN_THREADS)
            .build()
            .map_err(|error| error.to_string())?;
        let duplicates = pool.install(|| {
            paths
                .into_par_iter()
                .filter(|source| {
                    if camera_import::is_camera_id(source) {
                        library.holds(source, &CameraFacts(source))
                    } else {
                        // A card can be unplugged while it is read.
                        without_file_mapping(|| {
                            library.holds(source, &FileFacts(Path::new(source)))
                        })
                    }
                })
                .collect()
        });
        Ok(SuspectedDuplicates {
            paths: duplicates,
            is_scanning,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn time(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%F %T").unwrap()
    }

    /// Facts that count which of them were read.
    struct Counted {
        name: &'static str,
        capture_time: NaiveDateTime,
        size: u64,
        reads: Cell<usize>,
    }

    impl Counted {
        fn new(name: &'static str, capture_time: &str, size: u64) -> Self {
            Self {
                name,
                capture_time: time(capture_time),
                size,
                reads: Cell::new(0),
            }
        }
    }

    impl PhotoFacts for Counted {
        fn name(&self) -> Option<String> {
            Some(self.name.to_string())
        }

        fn capture_time(&self) -> Option<NaiveDateTime> {
            self.reads.set(self.reads.get() + 1);
            Some(self.capture_time)
        }

        fn size(&self) -> Option<u64> {
            self.reads.set(self.reads.get() + 1);
            Some(self.size)
        }
    }

    #[test]
    fn a_duplicate_needs_the_same_original_name_capture_time_and_size() {
        let folder = tempfile::tempdir().unwrap();
        // Imported before and renamed: the Library knows its camera name.
        let renamed = folder.path().join("Berlin_0001.RAF");
        fs::write(&renamed, [0_u8; 10]).unwrap();
        let library = LibraryOriginals::new(vec![IndexedOriginal {
            path: renamed.clone(),
            name: "XM5X9234.RAF".to_string(),
            capture_time: time("2026-12-18 14:27:01"),
        }]);
        let source = "/Volumes/CARD/DCIM/101_FUJI/XM5X9234.RAF";

        let same = Counted::new("xm5x9234.raf", "2026-12-18 14:27:01", 10);
        assert!(library.holds(source, &same));
        assert!(!library.holds(
            source,
            &Counted::new("XM5X9234.RAF", "2026-12-18 14:27:02", 10)
        ));
        assert!(!library.holds(
            source,
            &Counted::new("XM5X9234.RAF", "2026-12-18 14:27:01", 11)
        ));
        // The Library photo is not its own duplicate when imported from where it is.
        assert!(!library.holds(&renamed.to_string_lossy(), &same));
    }

    #[test]
    fn a_name_new_to_the_library_reads_nothing_more() {
        let library = LibraryOriginals::new(Vec::new());
        let new = Counted::new("XM5X9300.RAF", "2026-12-18 14:27:01", 10);
        assert!(!library.holds("/Volumes/CARD/XM5X9300.RAF", &new));
        assert_eq!(new.reads.get(), 0);
    }
}
