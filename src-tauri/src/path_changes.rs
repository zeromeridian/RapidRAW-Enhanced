//! What ThisIsRAW renamed, moved or deleted, for everything that names photos by their path: the
//! open library's albums at once (`sync_album_path_changes`), a closed library's when it opens
//! (`library::changes`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// One change of files on disk.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PathChange {
    /// A folder's old and new path; everything in it moved along.
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<(String, String)>,
    /// Photos' old and new paths.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    renames: HashMap<String, String>,
    /// Deleted photos, virtual copies and folders.
    #[serde(skip_serializing_if = "HashSet::is_empty")]
    deletions: HashSet<String>,
}

impl PathChange {
    pub fn renamed(renames: HashMap<String, String>) -> Self {
        Self {
            renames,
            ..Self::default()
        }
    }

    pub fn deleted(deletions: HashSet<String>) -> Self {
        Self {
            deletions,
            ..Self::default()
        }
    }

    pub fn folder_moved(from: &str, to: &str) -> Self {
        Self {
            folder: Some((from.to_owned(), to.to_owned())),
            ..Self::default()
        }
    }

    /// Whether it moved anything; otherwise it only deleted.
    pub fn is_move(&self) -> bool {
        self.folder.is_some() || !self.renames.is_empty()
    }

    /// Where `path` is after the change (a virtual copy follows its original); `None` when it did
    /// not move.
    fn moved(&self, path: &str) -> Option<String> {
        let mut current = Cow::Borrowed(path);
        if let Some((old_folder, new_folder)) = &self.folder
            && let Ok(stripped) = Path::new(path).strip_prefix(old_folder)
        {
            // Joining nothing would end the folder's own path with a separator.
            let moved = if stripped.as_os_str().is_empty() {
                new_folder.clone()
            } else {
                Path::new(new_folder)
                    .join(stripped)
                    .to_string_lossy()
                    .into_owned()
            };
            current = Cow::Owned(moved);
        }
        if let Some(new_path) = self.renames.get(current.as_ref()) {
            current = Cow::Owned(new_path.clone());
        } else if let Some((base_path, vc_id)) = current.rsplit_once("?vc=")
            && let Some(new_base) = self.renames.get(base_path)
        {
            current = Cow::Owned(format!("{new_base}?vc={vc_id}"));
        }
        match current {
            Cow::Owned(moved) => Some(moved),
            Cow::Borrowed(_) => None,
        }
    }

    /// Whether `path` was deleted: by itself, with its folder, or with its original.
    fn deletes(&self, path: &str) -> bool {
        self.deletions.contains(path)
            || self.deletions.iter().any(|deleted_path| {
                Path::new(path).starts_with(deleted_path)
                    || path
                        .rsplit_once("?vc=")
                        .is_some_and(|(base_path, _)| base_path == deleted_path)
            })
    }

    /// Moves the photos of a list along and drops the deleted ones; true when anything changed.
    pub fn follow(&self, photos: &mut Vec<String>) -> bool {
        let mut changed = false;
        photos.retain_mut(|photo| {
            if let Some(moved) = self.moved(photo) {
                *photo = moved;
                changed = true;
            }
            let is_deleted = self.deletes(photo);
            changed |= is_deleted;
            !is_deleted
        });
        changed
    }
}

/// Where `path` is after `changes`, one after the other; `None` when it did not move.
pub fn moved_by(changes: &[PathChange], path: &str) -> Option<String> {
    changes.iter().fold(None, |moved, change| {
        change.moved(moved.as_deref().unwrap_or(path)).or(moved)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `folder` joined with `name` as the platform writes it.
    fn joined(folder: &str, name: &str) -> String {
        Path::new(folder).join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn album_photos_follow_folder_and_file_renames_with_their_virtual_copies() {
        let renamed = joined("/new", "b.arw");
        let change = PathChange {
            folder: Some(("/old".to_owned(), "/new".to_owned())),
            renames: HashMap::from([(joined("/new", "a.arw"), renamed.clone())]),
            ..PathChange::default()
        };
        assert_eq!(change.moved("/old/a.arw"), Some(renamed.clone()));
        assert_eq!(
            change.moved("/old/a.arw?vc=7f"),
            Some(format!("{renamed}?vc=7f"))
        );
        assert_eq!(change.moved("/old/c.arw"), Some(joined("/new", "c.arw")));
        assert_eq!(change.moved("/old"), Some("/new".to_owned()));
        assert_eq!(change.moved("/older/a.arw"), None);
        assert_eq!(change.moved("/other/a.arw"), None);
    }

    #[test]
    fn album_photos_follow_renames_and_leave_with_their_deleted_file_or_folder() {
        let change = PathChange {
            renames: HashMap::from([(joined("/a", "1.arw"), joined("/a", "one.arw"))]),
            deletions: HashSet::from([joined("/a", "2.arw"), "/gone".to_owned()]),
            ..PathChange::default()
        };
        let mut images = vec![
            joined("/a", "1.arw"),
            joined("/a", "2.arw"),
            format!("{}?vc=7f", joined("/a", "2.arw")),
            joined("/gone", "3.arw"),
            joined("/a", "4.arw"),
        ];
        assert!(change.follow(&mut images));
        assert_eq!(images, [joined("/a", "one.arw"), joined("/a", "4.arw")]);
        assert!(!change.follow(&mut images));
    }

    #[test]
    fn a_path_follows_several_changes_in_their_order() {
        let changes = [
            PathChange::renamed(HashMap::from([(
                joined("/a", "1.arw"),
                joined("/a", "2.arw"),
            )])),
            PathChange::deleted(HashSet::from([joined("/a", "9.arw")])),
            PathChange::folder_moved("/a", "/b"),
        ];
        assert_eq!(
            moved_by(&changes, &joined("/a", "1.arw")),
            Some(joined("/b", "2.arw"))
        );
        assert_eq!(moved_by(&changes, "/c/1.arw"), None);
    }
}
