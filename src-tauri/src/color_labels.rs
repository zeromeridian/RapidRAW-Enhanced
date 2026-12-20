//! Colour labels (Plan item 155, `LABELS_PLAN.md`): five fixed slots, label sets that name
//! them, and how an `xmp:Label` text maps onto them.
//!
//! A photo's label is its `color:` tag. Its text is a slot (`color:red`) or, when the label
//! matched no slot, a Custom label kept exactly as read (`color:To Print`; decision 19).
//! Switching or renaming a set changes no photo data: only the names shown and the text the
//! next XMP write gives `xmp:Label`.

use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use serde::{Deserialize, Serialize};

use crate::app_settings::AppSettings;

/// The colour slots, in label order (Shift+1…5).
pub const SLOTS: [&str; 5] = ["red", "yellow", "green", "blue", "purple"];

/// The built-in set every photo falls back to; its names are the slots' English names.
pub const DEFAULT_SET_ID: &str = "default";

/// The read-only sets: ThisIsRAW's default, Lightroom Classic's Review Status and Adobe
/// Bridge's default, each naming the slots in `SLOTS` order.
const BUILT_IN_SETS: [(&str, &str, [&str; 5]); 3] = [
    (
        DEFAULT_SET_ID,
        "Default",
        ["Red", "Yellow", "Green", "Blue", "Purple"],
    ),
    (
        "lightroom-review-status",
        "Review Status",
        [
            "To Delete",
            "Color Correction Needed",
            "Good to Use",
            "Retouching Needed",
            "To Print",
        ],
    ),
    (
        "bridge-default",
        "Bridge Default",
        ["Select", "Second", "Approved", "Review", "To Do"],
    ),
];

/// The colour names other applications write in `xmp:Label` (from upstream `281499a1`), in
/// `SLOTS` order: lowercase, separated by `|`. Matched after every set (decision 11).
const LOCALIZED_NAMES: [&str; 5] = [
    "red|rot|rouge|rojo|rosso|rood|vermelho|röd|rød|punainen|\
     czerwony|červená|kırmızı|красный|レッド|赤|红色|紅色|빨간색|빨강",
    "yellow|gelb|jaune|amarillo|giallo|geel|amarelo|gul|\
     keltainen|żółty|žlutá|sarı|желтый|жёлтый|イエロー|黄|黄色|黃色|노란색|노랑",
    "green|grün|vert|verde|groen|grön|grøn|grønn|vihreä|zielony|\
     zelená|yeşil|зеленый|зелёный|グリーン|緑|绿色|綠色|녹색|초록",
    "blue|blau|bleu|azul|blu|blauw|blå|sininen|niebieski|modrá|\
     mavi|синий|ブルー|青|蓝色|藍色|파란색|파랑",
    "purple|lila|violett|violet|morado|púrpura|viola|paars|roxo|\
     purpur|purpura|violetti|fioletowy|purpurowy|fialová|mor|фиолетовый|\
     пурпурный|パープル|紫|紫色|자주색|보라색|보라",
];

/// A user's label set: a name for each slot in `SLOTS` order. An empty or missing name shows
/// and writes the slot's English name.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LabelSet {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub names: Vec<String>,
}

/// An `xmp:Label` text that named more than one colour, and the slot the fixed order gave the
/// photo (decision 11). It stands only while the photo still has that slot.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AmbiguousLabel {
    pub text: String,
    pub slot: String,
}

/// The stored text of a photo's label: its first `color:` tag without the prefix.
pub fn stored_label(tags: Option<&[String]>) -> Option<&str> {
    tags?
        .iter()
        .find_map(|tag| tag.strip_prefix(crate::tagging::COLOR_TAG_PREFIX))
}

/// Drops the ambiguous-label marker once the photo's label is no longer the slot it marks: a
/// label changed or removed by any means replaces the pick (Map Labels… confirms one).
pub fn drop_stale_marker(metadata: &mut crate::image_processing::ImageMetadata) {
    let stored = stored_label(metadata.tags.as_deref()).map(str::to_string);
    metadata
        .ambiguous_label
        .take_if(|marker| stored.as_deref() != Some(marker.slot.as_str()));
}

/// What an `xmp:Label` text reads as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelRead {
    /// A slot; `ambiguous` when the text named more than one colour across the sets and the
    /// fixed order picked this one (decision 11).
    Slot { slot: &'static str, ambiguous: bool },
    /// No set names the text: a Custom label, kept exactly as read.
    Custom(String),
}

impl LabelRead {
    /// The text of the photo's `color:` tag.
    pub fn stored(&self) -> &str {
        match self {
            Self::Slot { slot, .. } => slot,
            Self::Custom(text) => text,
        }
    }
}

/// The user's label sets and the active one, as the XMP read and write use them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ColorLabels {
    active: Option<String>,
    user_sets: Vec<LabelSet>,
}

impl ColorLabels {
    pub fn new(active: Option<&str>, user_sets: &[LabelSet]) -> Self {
        Self {
            active: active.map(str::to_string),
            user_sets: user_sets.to_vec(),
        }
    }

    fn from_settings(settings: &AppSettings) -> Self {
        Self::new(
            settings.active_color_label_set.as_deref(),
            settings.color_label_sets.as_deref().unwrap_or_default(),
        )
    }

    /// The active set's id: a known user or built-in set, otherwise the default set.
    pub fn active_id(&self) -> &str {
        self.active
            .as_deref()
            .filter(|id| {
                self.user_sets.iter().any(|set| set.id == *id)
                    || BUILT_IN_SETS.iter().any(|(built_in, ..)| built_in == id)
            })
            .unwrap_or(DEFAULT_SET_ID)
    }

    /// Every set's id and slot names, in the fixed match order of decision 11: the active set,
    /// the user's sets in list order, then the built-in sets. Empty names are left out.
    fn sets_in_match_order(&self) -> impl Iterator<Item = (&str, [Option<&str>; 5])> {
        let user = self
            .user_sets
            .iter()
            .map(|set| (set.id.as_str(), user_set_names(set)));
        let built_in = BUILT_IN_SETS
            .iter()
            .map(|(id, _, names)| (*id, names.map(Some)));
        let all = || user.clone().chain(built_in.clone());
        let active_id = self.active_id();
        all()
            .filter(move |(id, _)| *id == active_id)
            .take(1)
            .chain(all().filter(move |(id, _)| *id != active_id))
    }

    /// Every set's id in decision 11's order, the active set first.
    pub fn set_ids(&self) -> impl Iterator<Item = &str> {
        self.sets_in_match_order().map(|(id, _)| id)
    }

    /// Every slot `text` names in a set or as a localized colour name, case ignored, each once
    /// in decision 11's order: the first is the slot `read` picks, the rest are the other
    /// candidates Map Labels… offers for an ambiguous text.
    pub fn candidate_slots(&self, text: &str) -> Vec<&'static str> {
        let wanted = text.trim().to_lowercase();
        let wanted = wanted.as_str();
        let mut slots = Vec::new();
        let named = self
            .sets_in_match_order()
            .flat_map(|(_, names)| (0..SLOTS.len()).filter(move |&i| names_text(names[i], wanted)))
            .chain(
                (0..SLOTS.len())
                    .filter(|&i| LOCALIZED_NAMES[i].split('|').any(|name| name == wanted)),
            );
        for index in named {
            if !slots.contains(&SLOTS[index]) {
                slots.push(SLOTS[index]);
            }
        }
        slots
    }

    /// The ids of the sets that call `slot` `text`, case ignored, in decision 11's order.
    pub fn sets_naming(&self, slot: &str, text: &str) -> Vec<&str> {
        let Some(index) = SLOTS.iter().position(|known| *known == slot) else {
            return Vec::new();
        };
        let wanted = text.trim().to_lowercase();
        self.sets_in_match_order()
            .filter(|(_, names)| names_text(names[index], &wanted))
            .map(|(id, _)| id)
            .collect()
    }

    /// The read rules 2–4 of `LABELS_PLAN.md` for an `xmp:Label` without a ThisIsRAW slot:
    /// the active set's names, then the other sets and the localized colour names in a fixed
    /// order, case ignored; any other text is a Custom label. `None` for an empty text.
    pub fn read(&self, text: &str) -> Option<LabelRead> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let wanted = text.to_lowercase();
        let named_slot = |(_, names): (&str, [Option<&str>; 5])| {
            names.iter().position(|name| names_text(*name, &wanted))
        };
        let mut sets = self.sets_in_match_order();
        if let Some(index) = sets.next().and_then(named_slot) {
            return Some(LabelRead::Slot {
                slot: SLOTS[index],
                ambiguous: false,
            });
        }
        let localized = LOCALIZED_NAMES
            .iter()
            .position(|names| names.split('|').any(|name| name == wanted));
        let mut candidates = sets.filter_map(named_slot).chain(localized);
        let Some(index) = candidates.next() else {
            return Some(LabelRead::Custom(text.to_string()));
        };
        Some(LabelRead::Slot {
            slot: SLOTS[index],
            ambiguous: candidates.any(|other| other != index),
        })
    }

    /// The `xmp:Label` text for a stored label: the active set's name for a slot (the English
    /// name when that name is empty), a Custom label exactly as stored.
    pub fn xmp_text(&self, stored: &str) -> String {
        let Some(index) = stored_slot_index(stored) else {
            return stored.to_string();
        };
        self.sets_in_match_order()
            .next()
            .and_then(|(_, names)| names[index])
            .unwrap_or(BUILT_IN_SETS[0].2[index])
            .to_string()
    }
}

/// A user set's slot names, trimmed, an empty or missing one as `None`.
fn user_set_names(set: &LabelSet) -> [Option<&str>; 5] {
    std::array::from_fn(|index| {
        set.names
            .get(index)
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
    })
}

/// Whether a set's slot name is `wanted` (lowercase), its case and surrounding spaces ignored.
fn names_text(name: Option<&str>, wanted: &str) -> bool {
    name.is_some_and(|name| name.trim().to_lowercase() == wanted)
}

/// The slot of a stored label: a slot name, or a localized colour name stored by versions
/// before item 155; `None` for a Custom label.
fn stored_slot_index(stored: &str) -> Option<usize> {
    let stored = stored.trim().to_lowercase();
    SLOTS.iter().position(|slot| *slot == stored).or_else(|| {
        LOCALIZED_NAMES
            .iter()
            .position(|names| names.split('|').any(|name| name == stored))
    })
}

/// The slot a stored label or a ThisIsRAW XMP value stands for, if it is one.
pub fn slot_of(stored: &str) -> Option<&'static str> {
    stored_slot_index(stored).map(|index| SLOTS[index])
}

/// The label sets the XMP read and write use, from the settings last loaded or saved.
static CURRENT: LazyLock<RwLock<Arc<ColorLabels>>> = LazyLock::new(Default::default);

/// The label sets of the current settings.
pub fn current() -> Arc<ColorLabels> {
    Arc::clone(&CURRENT.read().unwrap_or_else(PoisonError::into_inner))
}

/// Makes the label sets of `settings` the ones the XMP read and write use.
pub fn apply_settings(settings: &AppSettings) {
    *CURRENT.write().unwrap_or_else(PoisonError::into_inner) =
        Arc::new(ColorLabels::from_settings(settings));
}

#[cfg(test)]
mod tests {
    use super::{ColorLabels, LabelRead, LabelSet, slot_of};

    fn slot(slot: &'static str) -> Option<LabelRead> {
        Some(LabelRead::Slot {
            slot,
            ambiguous: false,
        })
    }

    fn user_set(id: &str, names: &[&str]) -> LabelSet {
        LabelSet {
            id: id.to_string(),
            name: id.to_string(),
            names: names.iter().map(|name| name.to_string()).collect(),
        }
    }

    #[test]
    fn the_active_set_matches_first_ignoring_case() {
        let labels = ColorLabels::new(Some("lightroom-review-status"), &[]);
        assert_eq!(labels.read("to print"), slot("purple"));
        assert_eq!(labels.read(" Good to Use "), slot("green"));
        // Default's names still match, as another built-in set.
        assert_eq!(labels.read("Red"), slot("red"));
    }

    #[test]
    fn colour_names_in_any_language_map_to_their_slot() {
        let labels = ColorLabels::default();
        assert_eq!(labels.read("red"), slot("red"));
        assert_eq!(labels.read("Rot"), slot("red"));
        assert_eq!(labels.read(" Lila "), slot("purple"));
        assert_eq!(labels.read("赤"), slot("red"));
    }

    #[test]
    fn text_no_set_names_is_a_custom_label_with_its_case_kept() {
        let labels = ColorLabels::default();
        assert_eq!(
            labels.read(" Client Pick "),
            Some(LabelRead::Custom("Client Pick".to_string()))
        );
        assert_eq!(labels.read("  "), None);
    }

    #[test]
    fn the_same_name_in_two_sets_resolves_by_the_fixed_order_and_is_marked_ambiguous() {
        // Bridge's default names red "Select"; the user's set names blue "Select".
        let mine = user_set("mine", &["", "", "", "Select", ""]);
        let labels = ColorLabels::new(None, std::slice::from_ref(&mine));
        assert_eq!(
            labels.read("select"),
            Some(LabelRead::Slot {
                slot: "blue",
                ambiguous: true
            })
        );
        // Only one colour named it: not ambiguous.
        assert_eq!(labels.read("Approved"), slot("green"));
        // The active set wins outright, without a marker.
        let labels = ColorLabels::new(Some("bridge-default"), &[mine]);
        assert_eq!(labels.read("Select"), slot("red"));
    }

    #[test]
    fn the_same_name_on_the_same_colour_in_two_sets_is_not_ambiguous() {
        let mine = user_set("mine", &["To Delete"]);
        let labels = ColorLabels::new(None, &[mine]);
        assert_eq!(labels.read("To Delete"), slot("red"));
    }

    #[test]
    fn the_candidates_of_a_text_list_each_colour_once_in_match_order() {
        let mine = user_set("mine", &["", "", "", "Select", "Red"]);
        let labels = ColorLabels::new(None, &[mine]);
        // The pick first (the user's set), then Bridge's red.
        assert_eq!(labels.candidate_slots(" select "), ["blue", "red"]);
        // Default's red, the user's purple; the localized "red" adds nothing new.
        assert_eq!(labels.candidate_slots("RED"), ["red", "purple"]);
        assert!(labels.candidate_slots("Client Pick").is_empty());
    }

    #[test]
    fn the_sets_naming_a_colour_are_listed_in_match_order() {
        let mine = user_set("mine", &["Select"]);
        let labels = ColorLabels::new(Some("bridge-default"), &[mine]);
        assert_eq!(
            labels.sets_naming("red", "SELECT"),
            ["bridge-default", "mine"]
        );
        assert_eq!(labels.sets_naming("red", "Red"), ["default"]);
        assert!(labels.sets_naming("blue", "Select").is_empty());
        assert!(labels.sets_naming("To Print", "To Print").is_empty());
    }

    #[test]
    fn an_unknown_active_set_falls_back_to_the_default_set() {
        let labels = ColorLabels::new(Some("deleted-set"), &[]);
        assert_eq!(labels.xmp_text("red"), "Red");
    }

    #[test]
    fn the_xmp_text_is_the_active_sets_name_or_a_custom_label_as_stored() {
        let mine = user_set("mine", &["Reject", " ", "Keep"]);
        let labels = ColorLabels::new(Some("mine"), &[mine]);
        assert_eq!(labels.xmp_text("red"), "Reject");
        // An empty or missing name writes the English name.
        assert_eq!(labels.xmp_text("yellow"), "Yellow");
        assert_eq!(labels.xmp_text("purple"), "Purple");
        assert_eq!(labels.xmp_text("To Print"), "To Print");
        assert_eq!(labels.xmp_text("to print"), "to print");

        let labels = ColorLabels::default();
        assert_eq!(labels.xmp_text("red"), "Red");
        // A localized name stored by earlier versions is its slot.
        assert_eq!(labels.xmp_text("rot"), "Red");
    }

    #[test]
    fn only_slots_and_colour_names_are_slots() {
        assert_eq!(slot_of("blue"), Some("blue"));
        assert_eq!(slot_of("Blau"), Some("blue"));
        assert_eq!(slot_of("To Print"), None);
    }
}
