//! The colour label checks of Plan item 155, step 4 (`LABELS_PLAN.md`): what Map Labels…
//! lists, which photos Update XMP labels rewrites, and the label set a folder's photos were
//! labelled with ("other set found").

use std::collections::HashMap;
use std::path::Path;

use rayon::prelude::*;
use serde::Serialize;
use tauri::AppHandle;

use crate::app_settings::{AppSettings, load_settings};
use crate::color_labels::{AmbiguousLabel, ColorLabels, slot_of, stored_label};
use crate::file_management::{
    extract_xmp_label, parse_virtual_path, resolve_xmp_path, xmp_sync_for_path,
};
use crate::sidecar_store::owns_stem_xmp;
use crate::tagging::COLOR_TAG_PREFIX;

/// What the checks read of a photo: its stored label, the `xmp:Label` text last read or
/// written, and its ambiguous-label marker.
pub struct PhotoLabel {
    path: String,
    label: Option<String>,
    xmp_label: Option<String>,
    ambiguous: Option<AmbiguousLabel>,
}

impl PhotoLabel {
    pub fn new(
        path: String,
        tags: &[String],
        xmp_label: Option<String>,
        ambiguous: Option<AmbiguousLabel>,
    ) -> Self {
        Self {
            label: stored_label(Some(tags)).map(str::to_string),
            path,
            xmp_label,
            ambiguous,
        }
    }

    fn read(path: &str) -> Self {
        let metadata = crate::sidecar_store::read(path);
        Self::new(
            path.to_string(),
            metadata.tags.as_deref().unwrap_or_default(),
            metadata.xmp_label,
            metadata.ambiguous_label,
        )
    }

    /// The Custom label's text: a stored label that is no slot.
    fn custom_text(&self) -> Option<&str> {
        self.label
            .as_deref()
            .filter(|label| slot_of(label).is_none())
    }
}

/// The photos with one Custom label text.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomLabelPhotos {
    text: String,
    paths: Vec<String>,
}

/// The photos whose `xmp:Label` text named more than one colour: the slot picked and every
/// colour the text names under the current sets, the pick first.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AmbiguousLabelPhotos {
    text: String,
    slot: String,
    candidates: Vec<&'static str>,
    paths: Vec<String>,
}

/// A label set that names more of the photos' colours as their XMP does than the active set.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedSet {
    id: String,
    count: usize,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColorLabelCheck {
    custom: Vec<CustomLabelPhotos>,
    ambiguous: Vec<AmbiguousLabelPhotos>,
    /// The photos whose XMP holds another label text than the active set would write, and
    /// that write their own XMP (decision 17).
    outdated_xmp: Vec<String>,
    suggested_set: Option<SuggestedSet>,
    is_scanning: bool,
}

/// Checks the labels of `paths`, or of the whole library from its index. First restores the
/// case of Custom labels stored lowercase by versions before item 145 from the photo's
/// `xmp:Label` (decision 16).
#[tauri::command]
pub async fn check_color_labels(
    paths: Option<Vec<String>>,
    app_handle: AppHandle,
) -> Result<ColorLabelCheck, String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        let settings = load_settings(app_handle.clone()).unwrap_or_default();
        let (mut photos, is_scanning) = match paths {
            Some(paths) => (
                paths
                    .par_iter()
                    .map(|path| PhotoLabel::read(path))
                    .collect(),
                false,
            ),
            None => crate::keyword_index::indexed_labels(&app_handle)?,
        };
        restore_custom_label_case(&mut photos, &settings);
        let labels = crate::color_labels::current();
        Ok(ColorLabelCheck {
            custom: custom_labels(&photos),
            ambiguous: ambiguous_labels(&photos, &labels),
            outdated_xmp: outdated_xmp(&photos, &labels, &settings),
            suggested_set: suggested_set(&photos, &labels),
            is_scanning,
        })
    })
    .await
}

/// Rewrites the XMP of `paths` with the active set's label names (Update XMP labels).
#[tauri::command]
pub async fn update_xmp_labels(paths: Vec<String>, app_handle: AppHandle) -> Result<(), String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        let settings = load_settings(app_handle).unwrap_or_default();
        paths.par_iter().for_each(|path| {
            if let Err(error) =
                crate::sidecar_store::update(path, xmp_sync_for_path(&settings, path), |_| Ok(true))
            {
                log::warn!("Could not update the XMP label of {path}: {error}");
            }
        });
        Ok(())
    })
    .await
}

/// Decision 16: a Custom label stored lowercase takes the exact text of the photo's
/// `xmp:Label` when that is the same text in another case. Only the `.tirdata` changes; the
/// XMP already holds that text.
fn restore_custom_label_case(photos: &mut [PhotoLabel], settings: &AppSettings) {
    photos.par_iter_mut().for_each(|photo| {
        let Some(text) = photo
            .custom_text()
            .filter(|text| *text == text.to_lowercase() && *text != text.to_uppercase())
            .filter(|_| xmp_sync_for_path(settings, &photo.path).is_some())
            .and_then(|text| xmp_label_in_other_case(&photo.path, text))
        else {
            return;
        };
        let restored = crate::sidecar_store::update(&photo.path, None, |metadata| {
            let mut tags = metadata.tags.take().unwrap_or_default();
            for tag in tags
                .iter_mut()
                .filter(|tag| tag.starts_with(COLOR_TAG_PREFIX))
            {
                *tag = format!("{COLOR_TAG_PREFIX}{text}");
            }
            metadata.tags = Some(tags);
            Ok(true)
        });
        match restored {
            Ok(_) => photo.label = Some(text),
            Err(error) => log::warn!("Could not restore the label of {}: {error}", photo.path),
        }
    });
}

/// The photo's `xmp:Label` text when it is `lowercase` in another case.
fn xmp_label_in_other_case(path: &str, lowercase: &str) -> Option<String> {
    let xmp_path = resolve_xmp_path(&parse_virtual_path(path).0)?;
    let content = std::fs::read_to_string(xmp_path).ok()?;
    let text = extract_xmp_label(&content)?.trim().to_string();
    (text != lowercase && text.to_lowercase() == lowercase).then_some(text)
}

/// The Custom label texts with their photos, by exact text, sorted with case ignored.
fn custom_labels(photos: &[PhotoLabel]) -> Vec<CustomLabelPhotos> {
    let mut by_text: HashMap<&str, Vec<String>> = HashMap::new();
    for photo in photos {
        if let Some(text) = photo.custom_text() {
            by_text.entry(text).or_default().push(photo.path.clone());
        }
    }
    let mut custom: Vec<CustomLabelPhotos> = by_text
        .into_iter()
        .map(|(text, paths)| CustomLabelPhotos {
            text: text.to_string(),
            paths,
        })
        .collect();
    custom.sort_by_cached_key(|label| (label.text.to_lowercase(), label.text.clone()));
    custom
}

/// The ambiguous texts with their photos, by text (case ignored) and slot picked.
fn ambiguous_labels(photos: &[PhotoLabel], labels: &ColorLabels) -> Vec<AmbiguousLabelPhotos> {
    let mut groups: Vec<AmbiguousLabelPhotos> = Vec::new();
    for photo in photos {
        // A marker stands only while the photo keeps its slot (`drop_stale_marker`).
        let Some(marker) = photo
            .ambiguous
            .as_ref()
            .filter(|marker| photo.label.as_deref() == Some(marker.slot.as_str()))
        else {
            continue;
        };
        let same = |group: &&mut AmbiguousLabelPhotos| {
            group.slot == marker.slot && group.text.to_lowercase() == marker.text.to_lowercase()
        };
        match groups.iter_mut().find(same) {
            Some(group) => group.paths.push(photo.path.clone()),
            None => {
                let mut candidates = labels.candidate_slots(&marker.text);
                if let Some(slot) = slot_of(&marker.slot) {
                    candidates.retain(|candidate| *candidate != slot);
                    candidates.insert(0, slot);
                }
                groups.push(AmbiguousLabelPhotos {
                    text: marker.text.clone(),
                    slot: marker.slot.clone(),
                    candidates,
                    paths: vec![photo.path.clone()],
                });
            }
        }
    }
    groups.sort_by_cached_key(|group| group.text.to_lowercase());
    groups
}

/// The labelled photos that write their own XMP (not a virtual copy, not a JPEG beside its
/// RAW; decision 17) and whose XMP holds another label text than the active set gives them.
fn outdated_xmp(
    photos: &[PhotoLabel],
    labels: &ColorLabels,
    settings: &AppSettings,
) -> Vec<String> {
    photos
        .par_iter()
        .filter(|photo| {
            let (Some(label), Some(written)) = (&photo.label, &photo.xmp_label) else {
                return false;
            };
            *written != labels.xmp_text(label)
                && xmp_sync_for_path(settings, &photo.path).is_some()
                && owns_stem_xmp(Path::new(&photo.path))
        })
        .map(|photo| photo.path.clone())
        .collect()
}

/// The set that names the most photos' colours as their `xmp:Label` does, when it names more
/// of them than the active set does. A tie goes to the set earlier in decision 11's order.
fn suggested_set(photos: &[PhotoLabel], labels: &ColorLabels) -> Option<SuggestedSet> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for photo in photos {
        let (Some(slot), Some(text)) = (photo.label.as_deref().and_then(slot_of), &photo.xmp_label)
        else {
            continue;
        };
        for id in labels.sets_naming(slot, text) {
            *counts.entry(id).or_default() += 1;
        }
    }
    // The active set comes first in the order, so only a set naming more photos replaces it.
    let mut best: Option<(&str, usize)> = None;
    for id in labels.set_ids() {
        let count = counts.get(id).copied().unwrap_or_default();
        if best.is_none_or(|(_, best_count)| count > best_count) {
            best = Some((id, count));
        }
    }
    best.filter(|(id, _)| *id != labels.active_id())
        .map(|(id, count)| SuggestedSet {
            id: id.to_string(),
            count,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_labels::LabelSet;

    fn photo(path: &str, label: Option<&str>, xmp_label: Option<&str>) -> PhotoLabel {
        let tags: Vec<String> = label
            .map(|label| format!("{COLOR_TAG_PREFIX}{label}"))
            .into_iter()
            .collect();
        PhotoLabel::new(path.to_string(), &tags, xmp_label.map(str::to_string), None)
    }

    fn marked(path: &str, text: &str, slot: &str) -> PhotoLabel {
        let mut photo = photo(path, Some(slot), Some(text));
        photo.ambiguous = Some(AmbiguousLabel {
            text: text.to_string(),
            slot: slot.to_string(),
        });
        photo
    }

    #[test]
    fn custom_labels_are_grouped_by_their_exact_text_and_sorted() {
        let photos = [
            photo("a", Some("To Print"), None),
            photo("b", Some("red"), None),
            photo("c", Some("archive"), None),
            photo("d", Some("To Print"), None),
            photo("e", None, None),
        ];
        assert_eq!(
            custom_labels(&photos),
            [
                CustomLabelPhotos {
                    text: "archive".to_string(),
                    paths: vec!["c".to_string()],
                },
                CustomLabelPhotos {
                    text: "To Print".to_string(),
                    paths: vec!["a".to_string(), "d".to_string()],
                },
            ]
        );
    }

    #[test]
    fn ambiguous_labels_list_the_pick_first_and_skip_stale_markers() {
        let mine = LabelSet {
            id: "mine".to_string(),
            name: "Mine".to_string(),
            names: vec![
                String::new(),
                String::new(),
                String::new(),
                "Select".to_string(),
            ],
        };
        let labels = ColorLabels::new(None, &[mine]);
        let mut stale = marked("c", "Select", "blue");
        stale.label = Some("green".to_string());
        let photos = [
            marked("a", "Select", "blue"),
            marked("b", "select", "blue"),
            stale,
        ];
        assert_eq!(
            ambiguous_labels(&photos, &labels),
            [AmbiguousLabelPhotos {
                text: "Select".to_string(),
                slot: "blue".to_string(),
                candidates: vec!["blue", "red"],
                paths: vec!["a".to_string(), "b".to_string()],
            }]
        );
    }

    #[test]
    fn only_photos_writing_their_own_xmp_under_another_name_are_outdated() {
        let settings = AppSettings {
            enable_xmp_sync: Some(true),
            ..AppSettings::default()
        };
        let labels = ColorLabels::default();
        let photos = [
            photo("/p/a.CR3", Some("red"), Some("Select")),
            photo("/p/b.CR3?vc=1", Some("red"), Some("Select")),
            photo("/p/c.CR3", Some("red"), Some("Red")),
            photo("/p/d.CR3", Some("To Print"), Some("To Print")),
            photo("/p/e.CR3", None, Some("Select")),
            photo("/p/f.CR3", Some("red"), None),
        ];
        assert_eq!(outdated_xmp(&photos, &labels, &settings), ["/p/a.CR3"]);
        let sync_off = AppSettings {
            enable_xmp_sync: Some(false),
            ..AppSettings::default()
        };
        assert!(outdated_xmp(&photos, &labels, &sync_off).is_empty());
    }

    #[test]
    fn a_set_naming_more_colours_than_the_active_set_is_suggested() {
        let labels = ColorLabels::default();
        let photos = [
            photo("a", Some("red"), Some("Select")),
            photo("b", Some("green"), Some("Approved")),
            photo("c", Some("blue"), Some("Blue")),
            photo("d", Some("To Print"), Some("To Print")),
        ];
        assert_eq!(
            suggested_set(&photos, &labels),
            Some(SuggestedSet {
                id: "bridge-default".to_string(),
                count: 2,
            })
        );
        // The active set naming as many is not replaced.
        let labels = ColorLabels::new(Some("bridge-default"), &[]);
        assert_eq!(suggested_set(&photos, &labels), None);
        let photos = [
            photo("a", Some("red"), Some("Red")),
            photo("b", Some("red"), Some("Select")),
        ];
        assert_eq!(suggested_set(&photos, &ColorLabels::default()), None);
    }
}
