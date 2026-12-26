//! The duplicate finder's marks (Plan item 151, owner decision 10): the keywords and the album
//! folder a search adds when asked, and the rejects Reject the Others sets. Each is recorded, so
//! clearing the finder's marks undoes only what the finder did: a keyword only where it added
//! it, a reject only where it set it and the photo is still rejected, and its album folders.
//! The record is kept beside `albums.json` until cleared and follows renames, moves and
//! deletions as the result does.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use super::DuplicateGroup;
use crate::file_management::{
    AlbumItem, add_album_item, albums_dir, lock_albums, remove_album_items, write_file_atomically,
};
use crate::tagging::{
    FLAG_TAG_PREFIX, USER_TAG_PREFIX, add_tag_where_missing, remove_tag_where_present,
};

const MARKS_FILE: &str = "duplicate_marks.json";
/// The version the record is written with.
const MARKS_VERSION: u32 = 1;

/// What a search marks (`utils/duplicates.tsx`); none of it on a dry run.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkRequest {
    /// The keyword the photos not kept get.
    duplicate_keyword: Option<String>,
    /// The keyword the photos to keep get.
    keeper_keyword: Option<String>,
    /// The name of the album folder holding an album per group.
    album_folder: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeywordMark {
    /// The keyword as stored (`user:` and the library's spelling).
    tag: String,
    /// The photos the finder gave it.
    paths: Vec<String>,
}

/// What the finder set, still to clear.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marks {
    #[serde(default)]
    rejected: Vec<String>,
    #[serde(default)]
    keywords: Vec<KeywordMark>,
    /// The album folders the finder made.
    #[serde(default)]
    album_folders: Vec<String>,
}

impl Marks {
    fn is_empty(&self) -> bool {
        self.rejected.is_empty() && self.keywords.is_empty() && self.album_folders.is_empty()
    }

    /// Adds `other`'s marks, each path once.
    fn merge(&mut self, other: Marks) {
        extend_unique(&mut self.rejected, other.rejected);
        for mark in other.keywords {
            match self.keywords.iter_mut().find(|own| own.tag == mark.tag) {
                Some(own) => extend_unique(&mut own.paths, mark.paths),
                None => self.keywords.push(mark),
            }
        }
        extend_unique(&mut self.album_folders, other.album_folders);
    }
}

fn extend_unique(list: &mut Vec<String>, more: Vec<String>) {
    let mut seen: HashSet<String> = list.iter().cloned().collect();
    list.extend(more.into_iter().filter(|item| seen.insert(item.clone())));
}

#[derive(Serialize, Deserialize)]
struct MarksFile {
    version: u32,
    marks: Marks,
}

fn marks_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    Ok(albums_dir(app_handle)?.join(MARKS_FILE))
}

fn read_marks(path: &Path) -> Result<Marks, String> {
    if !path.exists() {
        return Ok(Marks::default());
    }
    let content = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let file: MarksFile = serde_json::from_str(&content).map_err(|error| error.to_string())?;
    Ok(file.marks)
}

fn write_marks(path: &Path, marks: Marks) -> Result<(), String> {
    if marks.is_empty() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    }
    let file = MarksFile {
        version: MARKS_VERSION,
        marks,
    };
    let json = serde_json::to_string(&file).map_err(|error| error.to_string())?;
    write_file_atomically(path, json.as_bytes())
}

/// Changes the record under the album lock.
fn update_marks(app_handle: &AppHandle, change: impl FnOnce(&mut Marks)) -> Result<(), String> {
    let path = marks_path(app_handle)?;
    let _guard = lock_albums();
    let mut marks = read_marks(&path)?;
    change(&mut marks);
    write_marks(&path, marks)
}

fn keyword_tag(name: &Option<String>) -> Option<String> {
    name.as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| format!("{USER_TAG_PREFIX}{name}"))
}

/// An album per group, numbered in result order and named after its keeper.
fn group_albums(groups: &[DuplicateGroup]) -> Vec<AlbumItem> {
    let digits = groups.len().to_string().len().max(2);
    groups
        .iter()
        .enumerate()
        .map(|(index, group)| {
            let first = group.keeper.as_ref().unwrap_or(&group.paths[0]);
            let name = Path::new(first.split("?vc=").next().unwrap_or(first))
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            AlbumItem::Album {
                id: uuid::Uuid::new_v4().to_string(),
                name: format!("{:0digits$} {name}", index + 1),
                icon: None,
                images: group.paths.clone(),
            }
        })
        .collect()
}

/// Marks `groups` as `request` asks and records what it set; returns that.
pub(super) fn mark(
    app_handle: &AppHandle,
    groups: &[DuplicateGroup],
    request: &MarkRequest,
) -> Result<Marks, String> {
    let mut marks = Marks::default();
    if groups.is_empty() {
        return Ok(marks);
    }
    let keepers: Vec<String> = groups.iter().filter_map(|g| g.keeper.clone()).collect();
    let others: Vec<String> = groups
        .iter()
        .flat_map(|group| {
            group
                .paths
                .iter()
                .filter(|path| Some(*path) != group.keeper.as_ref())
                .cloned()
        })
        .collect();
    for (name, paths) in [
        (&request.duplicate_keyword, &others),
        (&request.keeper_keyword, &keepers),
    ] {
        if let Some(tag) = keyword_tag(name) {
            let (tag, gained) = add_tag_where_missing(paths, &tag, app_handle)?;
            if !gained.is_empty() {
                marks.keywords.push(KeywordMark { tag, paths: gained });
            }
        }
    }
    if let Some(folder) = request
        .album_folder
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        let id = uuid::Uuid::new_v4().to_string();
        add_album_item(
            app_handle,
            AlbumItem::Group {
                id: id.clone(),
                name: folder.to_owned(),
                icon: None,
                children: group_albums(groups),
            },
        )?;
        marks.album_folders.push(id);
    }
    let recorded = marks.clone();
    update_marks(app_handle, |own| own.merge(recorded))?;
    Ok(marks)
}

/// Keeps the record in step with renames, moves and deletions (called under the album lock).
pub(super) fn follow_marks(
    app_handle: &AppHandle,
    mut follow: impl FnMut(&mut Vec<String>) -> bool,
) {
    let Ok(path) = marks_path(app_handle) else {
        return;
    };
    let Ok(mut marks) = read_marks(&path) else {
        return;
    };
    let mut changed = follow(&mut marks.rejected);
    for mark in &mut marks.keywords {
        changed |= follow(&mut mark.paths);
    }
    if changed {
        marks.keywords.retain(|mark| !mark.paths.is_empty());
        if let Err(error) = write_marks(&path, marks) {
            log::warn!("Could not update the duplicate finder's marks: {error}");
        }
    }
}

/// The finder's marks still to clear.
#[tauri::command]
pub fn get_duplicate_marks(app_handle: AppHandle) -> Result<Marks, String> {
    let path = marks_path(&app_handle)?;
    let _guard = lock_albums();
    read_marks(&path)
}

/// Records the photos Reject the Others rejected, or forgets them again on Undo.
#[tauri::command]
pub fn record_duplicate_rejects(
    paths: Vec<String>,
    rejected: bool,
    app_handle: AppHandle,
) -> Result<(), String> {
    update_marks(&app_handle, |marks| {
        if rejected {
            extend_unique(&mut marks.rejected, paths);
        } else {
            let forgotten: HashSet<&String> = paths.iter().collect();
            marks.rejected.retain(|path| !forgotten.contains(path));
        }
    })
}

/// Clears the finder's marks: its keywords where the photos still hold them, its rejects where
/// the photos are still rejected, and its album folders. Returns what changed, for the frontend
/// to show.
#[tauri::command]
pub async fn clear_duplicate_marks(app_handle: AppHandle) -> Result<Marks, String> {
    crate::blocking_command::run_blocking(move || {
        let path = marks_path(&app_handle)?;
        let marks = {
            let _guard = lock_albums();
            read_marks(&path)?
        };
        let rejected_tag = format!("{FLAG_TAG_PREFIX}rejected");
        let mut cleared = Marks {
            rejected: remove_tag_where_present(&marks.rejected, &rejected_tag, &app_handle)?,
            ..Marks::default()
        };
        for mark in &marks.keywords {
            let paths = remove_tag_where_present(&mark.paths, &mark.tag, &app_handle)?;
            cleared.keywords.push(KeywordMark {
                tag: mark.tag.clone(),
                paths,
            });
        }
        let folders: HashSet<String> = marks.album_folders.iter().cloned().collect();
        if remove_album_items(&app_handle, &folders)? {
            cleared.album_folders = marks.album_folders.clone();
        }
        // Forgets what was read; marks a search added meanwhile stay.
        update_marks(&app_handle, |own| {
            own.rejected.retain(|path| !marks.rejected.contains(path));
            for mark in &marks.keywords {
                if let Some(kept) = own.keywords.iter_mut().find(|own| own.tag == mark.tag) {
                    kept.paths.retain(|path| !mark.paths.contains(path));
                }
            }
            own.keywords.retain(|mark| !mark.paths.is_empty());
            own.album_folders.retain(|id| !folders.contains(id));
        })?;
        Ok(cleared)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(paths: &[&str], keeper: &str) -> DuplicateGroup {
        DuplicateGroup {
            reason: super::super::DuplicateReason::SameData,
            confidence: None,
            paths: paths.iter().map(|path| path.to_string()).collect(),
            keeper: Some(keeper.to_owned()),
            keeper_rule: None,
        }
    }

    #[test]
    fn marks_merge_without_repeating_paths() {
        let mut marks = Marks {
            rejected: vec!["/a.jpg".to_owned()],
            keywords: vec![KeywordMark {
                tag: "user:Duplicate".to_owned(),
                paths: vec!["/b.jpg".to_owned()],
            }],
            album_folders: vec!["one".to_owned()],
        };
        marks.merge(Marks {
            rejected: vec!["/a.jpg".to_owned(), "/c.jpg".to_owned()],
            keywords: vec![
                KeywordMark {
                    tag: "user:Duplicate".to_owned(),
                    paths: vec!["/b.jpg".to_owned(), "/d.jpg".to_owned()],
                },
                KeywordMark {
                    tag: "user:Keeper".to_owned(),
                    paths: vec!["/e.jpg".to_owned()],
                },
            ],
            album_folders: vec!["two".to_owned()],
        });
        assert_eq!(marks.rejected, ["/a.jpg", "/c.jpg"]);
        assert_eq!(marks.keywords[0].paths, ["/b.jpg", "/d.jpg"]);
        assert_eq!(marks.keywords[1].tag, "user:Keeper");
        assert_eq!(marks.album_folders, ["one", "two"]);
    }

    #[test]
    fn an_empty_record_is_removed_and_a_full_one_kept() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join(MARKS_FILE);
        let marks = Marks {
            rejected: vec!["/a.jpg".to_owned()],
            ..Marks::default()
        };
        write_marks(&path, marks.clone()).unwrap();
        assert_eq!(read_marks(&path).unwrap(), marks);
        write_marks(&path, Marks::default()).unwrap();
        assert!(!path.exists());
        assert_eq!(read_marks(&path).unwrap(), Marks::default());
    }

    #[test]
    fn each_group_gets_a_numbered_album_named_after_its_keeper() {
        let albums = group_albums(&[
            group(&["/a/IMG_1.jpg", "/b/IMG_1.jpg"], "/b/IMG_1.jpg"),
            group(&["/a/IMG_2.jpg?vc=1", "/a/IMG_2.jpg"], "/a/IMG_2.jpg?vc=1"),
        ]);
        let names: Vec<&str> = albums
            .iter()
            .map(|album| match album {
                AlbumItem::Album { name, .. } | AlbumItem::Group { name, .. } => name.as_str(),
            })
            .collect();
        assert_eq!(names, ["01 IMG_1", "02 IMG_2"]);
    }

    #[test]
    fn keyword_names_get_the_user_prefix_and_blank_ones_none() {
        assert_eq!(
            keyword_tag(&Some(" Duplicate ".to_owned())).as_deref(),
            Some("user:Duplicate")
        );
        assert_eq!(keyword_tag(&Some("  ".to_owned())), None);
        assert_eq!(keyword_tag(&None), None);
    }
}
