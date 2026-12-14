//! Each photo's recorded edit history (Plan item 130, `docs/SNAPSHOTS_HISTORY_PLAN.md`).
//!
//! The history lives in the photo's `.tirdata` beside its adjustments: the adjustments where the
//! kept history starts (`base`), then one step per change that stores only the top-level
//! adjustments it changed. Mask images and depth maps (`BITMAP_KEYS`) are stored once in the
//! sidecar's `mask_bitmaps` and referenced by their hash, so 40 steps with one AI mask hold its
//! image once. The live `adjustments` keep their images inline, as before.
//!
//! Steps have ids the editor gives them, so the editor's undo list and the recorded history
//! name the same steps: an editor save says which step it shows and which step that one follows.

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::image_processing::ImageMetadata;

/// The most steps a photo keeps; the oldest is folded into the base first. The editor's undo
/// list keeps as many (`MAX_HISTORY_STEPS` in `useEditorStore.ts`).
pub const MAX_HISTORY_STEPS: usize = 500;

/// The id of a history's first state when it starts with no steps.
const BASE_STEP_ID: &str = "base";

/// The label of the step added for adjustments changed without recording a step (an older
/// ThisIsRAW, another computer's XMP, a hand-edited sidecar); the editor shows its translation.
pub const CHANGED_OUTSIDE_LABEL: &str = "@changedOutside";

/// The adjustment keys whose values are images, stored once by hash: mask components'
/// bitmaps, AI edit patches, and the generated depth and normal maps.
const BITMAP_KEYS: &[&str] = &[
    crate::adjustment_utils::SUB_MASK_DATA_KEYS[0],
    crate::adjustment_utils::SUB_MASK_DATA_KEYS[1],
    "patchData",
    crate::relight::RELIGHT_NORMAL_MAP_KEY,
    crate::fog::FOG_DEPTH_MAP_KEY,
    crate::lens_blur::LENS_BLUR_DEPTH_MAP_KEY,
    crate::motion_blur::MOTION_BLUR_DEPTH_MAP_KEY,
];

/// The key of `{"$bitmap": "<hash>"}`, which stands for an image in `mask_bitmaps`.
const BITMAP_REF_KEY: &str = "$bitmap";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EditHistory {
    /// The id of the state `base` holds: `base` until the oldest step is folded into it, then
    /// that step's id.
    pub base_id: String,
    /// The name of the state `base` holds: empty for a photo's first state, "Created from …" for
    /// a copy, the folded step's label once the oldest step is folded into it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_label: String,
    /// The adjustments where the kept history starts, images by reference.
    pub base: Value,
    #[serde(default)]
    pub steps: Vec<HistoryStep>,
    /// The state the photo shows: 0 is `base`, n is `steps[n - 1]`; later steps are redo.
    #[serde(default)]
    pub position: usize,
    /// Digest of the adjustments when history last recorded them (see `adjustments_digest`);
    /// different adjustments were changed without recording a step.
    pub adjustments_digest: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct HistoryStep {
    pub id: String,
    pub label: String,
    /// When the step was recorded (RFC 3339, local time).
    pub time: String,
    /// The top-level adjustments this step set, images by reference.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub changes: Map<String, Value>,
    /// The top-level adjustments this step removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
}

/// A saved state of the photo's edit (Snapshots), images by reference in `mask_bitmaps`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    /// When the snapshot was made, renamed or updated (RFC 3339); of two with the same id, read
    /// from another computer's XMP, the newer is kept.
    pub time: String,
    pub adjustments: Value,
}

/// What the History tab shows: every kept state, the base first, the one shown now, and the
/// photo's snapshots.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct HistorySummary {
    pub steps: Vec<StepSummary>,
    pub position: usize,
    pub snapshots: Vec<StepSummary>,
}

/// A history step or snapshot as the History tab lists it (a snapshot's `label` is its name).
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct StepSummary {
    pub id: String,
    pub label: String,
}

/// A change to the photo's snapshots, from the History tab.
#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SnapshotChange {
    /// Saves the photo's edit as a new snapshot.
    Create {
        name: String,
    },
    Rename {
        id: String,
        name: String,
    },
    /// Replaces the snapshot's state with the photo's edit.
    Update {
        id: String,
    },
    Delete {
        id: String,
    },
}

/// The XMP's `rr:Snapshots`: the photo's snapshots and the images they refer to.
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct PortableSnapshots {
    snapshots: Vec<Snapshot>,
    #[serde(default)]
    mask_bitmaps: BTreeMap<String, Value>,
}

/// The version `rr:SnapshotsVersion` names: base64 of zstd-compressed `PortableSnapshots` JSON.
pub const SNAPSHOTS_XMP_VERSION: &str = "1";

/// zstd's default level: an XMP is written on every save while XMP sync is on, and the mask
/// images (PNG) gain little from a slower one.
const SNAPSHOTS_ZSTD_LEVEL: i32 = 3;

/// The editor's step a save shows (`useEditorStore.ts` `historyStepToSave`). An empty `id`
/// means a state the editor has no recorded id for; it is saved without changing history.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistoryStepRef {
    pub id: String,
    /// The step `id` follows; a new step goes after it, dropping that step's redo steps.
    pub parent_id: Option<String>,
    pub label: String,
}

/// Digest of a photo's adjustments, to see whether they changed without recording a step.
pub fn adjustments_digest(adjustments: &Value) -> String {
    let bytes = serde_json::to_vec(adjustments).unwrap_or_default();
    blake3::hash(&bytes).to_hex().to_string()
}

fn bitmap_hash(value: &Value) -> String {
    let hash = match value {
        Value::String(text) => blake3::hash(text.as_bytes()),
        other => blake3::hash(&serde_json::to_vec(other).unwrap_or_default()),
    };
    hash.to_hex()[..32].to_string()
}

/// `adjustments` with every image replaced by a reference, the images added to `bitmaps`.
fn with_bitmap_refs(adjustments: &Value, bitmaps: &mut BTreeMap<String, Value>) -> Value {
    match adjustments {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| {
                    let stored = if BITMAP_KEYS.contains(&key.as_str()) && !value.is_null() {
                        let hash = bitmap_hash(value);
                        bitmaps.entry(hash.clone()).or_insert_with(|| value.clone());
                        serde_json::json!({ BITMAP_REF_KEY: hash })
                    } else {
                        with_bitmap_refs(value, bitmaps)
                    };
                    (key.clone(), stored)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| with_bitmap_refs(item, bitmaps))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn bitmap_ref(value: &Value) -> Option<&str> {
    let map = value.as_object()?;
    if map.len() != 1 {
        return None;
    }
    map.get(BITMAP_REF_KEY)?.as_str()
}

/// Puts the images `with_bitmap_refs` replaced back; a missing image becomes `null`, which
/// the editor makes again as for a pasted AI mask.
fn restore_bitmaps(value: &mut Value, bitmaps: &BTreeMap<String, Value>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map.iter_mut() {
                if BITMAP_KEYS.contains(&key.as_str())
                    && let Some(hash) = bitmap_ref(item)
                {
                    *item = bitmaps.get(hash).cloned().unwrap_or(Value::Null);
                } else {
                    restore_bitmaps(item, bitmaps);
                }
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| restore_bitmaps(item, bitmaps)),
        _ => {}
    }
}

fn collect_bitmap_refs(value: &Value, refs: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(hash) = bitmap_ref(value) {
                refs.insert(hash.to_string());
                return;
            }
            map.values()
                .for_each(|item| collect_bitmap_refs(item, refs));
        }
        Value::Array(items) => items
            .iter()
            .for_each(|item| collect_bitmap_refs(item, refs)),
        _ => {}
    }
}

impl EditHistory {
    fn starting_at(adjustments: &Value, bitmaps: &mut BTreeMap<String, Value>) -> Self {
        EditHistory {
            base_id: BASE_STEP_ID.to_string(),
            base_label: String::new(),
            base: with_bitmap_refs(adjustments, bitmaps),
            steps: Vec::new(),
            position: 0,
            adjustments_digest: adjustments_digest(adjustments),
        }
    }

    /// The index of the state with `id`: 0 for the base, n for `steps[n - 1]`.
    fn index_of(&self, id: &str) -> Option<usize> {
        if id == self.base_id {
            return Some(0);
        }
        self.steps
            .iter()
            .position(|step| step.id == id)
            .map(|index| index + 1)
    }

    /// The state at `index`, images by reference.
    fn state_at(&self, index: usize) -> Value {
        let mut state = self.base.clone();
        for step in &self.steps[..index.min(self.steps.len())] {
            apply_step(&mut state, step);
        }
        state
    }

    fn step_summaries(&self) -> Vec<StepSummary> {
        std::iter::once(StepSummary {
            id: self.base_id.clone(),
            label: self.base_label.clone(),
        })
        .chain(self.steps.iter().map(|step| StepSummary {
            id: step.id.clone(),
            label: step.label.clone(),
        }))
        .collect()
    }

    /// Adds a step for `state` (images by reference) after the state at `parent`, dropping the
    /// steps after `parent`, and folds the oldest steps into the base past the limit.
    fn push_step(&mut self, parent: usize, id: String, label: String, state: &Value) {
        let previous = self.state_at(parent);
        let (changes, removed) = top_level_changes(&previous, state);
        self.steps.truncate(parent);
        self.steps.push(HistoryStep {
            id,
            label,
            time: chrono::Local::now().to_rfc3339(),
            changes,
            removed,
        });
        self.position = self.steps.len();
        while self.steps.len() > MAX_HISTORY_STEPS {
            let oldest = self.steps.remove(0);
            apply_step(&mut self.base, &oldest);
            self.base_id = oldest.id;
            self.base_label = oldest.label;
            self.position -= 1;
        }
    }
}

fn apply_step(state: &mut Value, step: &HistoryStep) {
    if !state.is_object() {
        *state = Value::Object(Map::new());
    }
    let map = state.as_object_mut().expect("state is an object");
    for key in &step.removed {
        map.remove(key);
    }
    for (key, value) in &step.changes {
        map.insert(key.clone(), value.clone());
    }
}

/// The top-level values `next` sets differently from `previous`, and the keys it removes.
fn top_level_changes(previous: &Value, next: &Value) -> (Map<String, Value>, Vec<String>) {
    let empty = Map::new();
    let previous = previous.as_object().unwrap_or(&empty);
    let next = next.as_object().unwrap_or(&empty);
    let changes = next
        .iter()
        .filter(|(key, value)| previous.get(*key) != Some(*value))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let removed = previous
        .keys()
        .filter(|key| !next.contains_key(*key))
        .cloned()
        .collect();
    (changes, removed)
}

/// Starts the photo's history at its adjustments if it has none, and adds a step when they
/// were changed without recording one, so history never shows a state that is not the edit.
fn reconcile(metadata: &mut ImageMetadata) -> &mut EditHistory {
    let digest = adjustments_digest(&metadata.adjustments);
    let bitmaps = &mut metadata.mask_bitmaps;
    let history = metadata
        .history
        .get_or_insert_with(|| EditHistory::starting_at(&metadata.adjustments, bitmaps));
    if history.adjustments_digest != digest {
        let state = with_bitmap_refs(&metadata.adjustments, bitmaps);
        // The id comes from the adjustments, so the step the editor was shown and the one a
        // later save records are the same step.
        let id = format!("outside-{}", &digest[..16]);
        if history.index_of(&id).is_none() {
            history.push_step(
                history.position,
                id,
                CHANGED_OUTSIDE_LABEL.to_string(),
                &state,
            );
        }
        history.adjustments_digest = digest;
    }
    history
}

/// Removes images no step or snapshot refers to any more.
fn drop_unused_bitmaps(metadata: &mut ImageMetadata) {
    let mut refs = BTreeSet::new();
    if let Some(history) = &metadata.history {
        collect_bitmap_refs(&history.base, &mut refs);
        for step in &history.steps {
            collect_bitmap_refs(&Value::Object(step.changes.clone()), &mut refs);
        }
    }
    for snapshot in &metadata.snapshots {
        collect_bitmap_refs(&snapshot.adjustments, &mut refs);
    }
    metadata.mask_bitmaps.retain(|hash, _| refs.contains(hash));
}

/// What the History tab shows for the photo, with a step for adjustments changed without one.
/// Nothing is written: the next save records the same step.
pub fn summary(metadata: &mut ImageMetadata) -> HistorySummary {
    let steps = reconcile(metadata).step_summaries();
    let position = metadata
        .history
        .as_ref()
        .map_or(0, |history| history.position);
    HistorySummary {
        steps,
        position,
        snapshots: metadata
            .snapshots
            .iter()
            .map(|snapshot| StepSummary {
                id: snapshot.id.clone(),
                label: snapshot.name.clone(),
            })
            .collect(),
    }
}

/// A stored state (images by reference) as Develop opens it: with its images, and a photo never
/// edited (no adjustments) as an empty edit, which Develop opens with its defaults.
fn with_images(mut state: Value, bitmaps: &BTreeMap<String, Value>) -> Value {
    if state.is_null() {
        state = Value::Object(Map::new());
    }
    restore_bitmaps(&mut state, bitmaps);
    state
}

/// The adjustments of the state with `id`, with their images, or `None` when the photo no
/// longer keeps it.
pub fn state_of(metadata: &mut ImageMetadata, id: &str) -> Option<Value> {
    let history = reconcile(metadata);
    let index = history.index_of(id)?;
    let state = history.state_at(index);
    Some(with_images(state, &metadata.mask_bitmaps))
}

/// The adjustments of the snapshot with `id`, with their images, or `None` when the photo has
/// no such snapshot.
pub fn snapshot_state(metadata: &ImageMetadata, id: &str) -> Option<Value> {
    let snapshot = metadata
        .snapshots
        .iter()
        .find(|snapshot| snapshot.id == id)?;
    Some(with_images(
        snapshot.adjustments.clone(),
        &metadata.mask_bitmaps,
    ))
}

/// Applies `change` to the photo's snapshots; a snapshot made or updated takes the photo's
/// saved edit. Returns an error for a snapshot the photo no longer has.
pub fn change_snapshots(
    metadata: &mut ImageMetadata,
    change: SnapshotChange,
) -> Result<(), String> {
    let now = chrono::Local::now().to_rfc3339();
    match change {
        SnapshotChange::Create { name } => {
            let adjustments = with_bitmap_refs(&metadata.adjustments, &mut metadata.mask_bitmaps);
            metadata.snapshots.push(Snapshot {
                id: uuid::Uuid::new_v4().to_string(),
                name,
                time: now,
                adjustments,
            });
        }
        SnapshotChange::Rename { id, name } => {
            let snapshot = find_snapshot(&mut metadata.snapshots, &id)?;
            snapshot.name = name;
            snapshot.time = now;
        }
        SnapshotChange::Update { id } => {
            let adjustments = with_bitmap_refs(&metadata.adjustments, &mut metadata.mask_bitmaps);
            let snapshot = find_snapshot(&mut metadata.snapshots, &id)?;
            snapshot.adjustments = adjustments;
            snapshot.time = now;
        }
        SnapshotChange::Delete { id } => {
            find_snapshot(&mut metadata.snapshots, &id)?;
            metadata.snapshots.retain(|snapshot| snapshot.id != id);
        }
    }
    drop_unused_bitmaps(metadata);
    Ok(())
}

fn find_snapshot<'a>(snapshots: &'a mut [Snapshot], id: &str) -> Result<&'a mut Snapshot, String> {
    snapshots
        .iter_mut()
        .find(|snapshot| snapshot.id == id)
        .ok_or_else(|| format!("The photo has no snapshot {id}"))
}

/// The photo's snapshots as the XMP's `rr:Snapshots` holds them (`SNAPSHOTS_XMP_VERSION`), or
/// `None` without snapshots. Images generated from the photo (`local_only_keys`, such as depth
/// maps) are left out, as from `rr:Adjustments`; they are made again where needed.
pub fn encode_snapshots_for_xmp(
    metadata: &ImageMetadata,
    local_only_keys: &[&str],
) -> Option<String> {
    if metadata.snapshots.is_empty() {
        return None;
    }
    let snapshots: Vec<Snapshot> = metadata
        .snapshots
        .iter()
        .map(|snapshot| {
            let mut snapshot = snapshot.clone();
            if let Some(adjustments) = snapshot.adjustments.as_object_mut() {
                for key in local_only_keys {
                    adjustments.remove(*key);
                }
            }
            snapshot
        })
        .collect();
    let mut refs = BTreeSet::new();
    for snapshot in &snapshots {
        collect_bitmap_refs(&snapshot.adjustments, &mut refs);
    }
    let portable = PortableSnapshots {
        mask_bitmaps: metadata
            .mask_bitmaps
            .iter()
            .filter(|(hash, _)| refs.contains(*hash))
            .map(|(hash, image)| (hash.clone(), image.clone()))
            .collect(),
        snapshots,
    };
    let json = serde_json::to_vec(&portable).ok()?;
    let compressed = zstd::encode_all(json.as_slice(), SNAPSHOTS_ZSTD_LEVEL).ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(compressed))
}

/// Adds the snapshots of an XMP's `rr:Snapshots` (`encode_snapshots_for_xmp`) the photo does
/// not have, by id; of two with the same id the newer is kept. Snapshots are never removed
/// here. Returns whether the photo's snapshots changed; an unreadable value changes nothing.
pub fn merge_snapshots_from_xmp(metadata: &mut ImageMetadata, encoded: &str) -> bool {
    let Some(portable) = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()
        .and_then(|compressed| zstd::decode_all(compressed.as_slice()).ok())
        .and_then(|json| serde_json::from_slice::<PortableSnapshots>(&json).ok())
    else {
        return false;
    };
    let is_newer = |incoming: &str, local: &str| match (
        chrono::DateTime::parse_from_rfc3339(incoming),
        chrono::DateTime::parse_from_rfc3339(local),
    ) {
        (Ok(incoming), Ok(local)) => incoming > local,
        _ => false,
    };
    let mut changed = false;
    for incoming in portable.snapshots {
        match metadata
            .snapshots
            .iter_mut()
            .find(|snapshot| snapshot.id == incoming.id)
        {
            Some(local) if local == &incoming || !is_newer(&incoming.time, &local.time) => {}
            Some(local) => {
                *local = incoming;
                changed = true;
            }
            None => {
                metadata.snapshots.push(incoming);
                changed = true;
            }
        }
    }
    if changed {
        for (hash, image) in portable.mask_bitmaps {
            metadata.mask_bitmaps.entry(hash).or_insert(image);
        }
        drop_unused_bitmaps(metadata);
    }
    changed
}

/// Sets the photo's adjustments to the editor's `adjustments` (already resolved) and records
/// them as the step `step` names: a step it already has is shown again (the last one is
/// updated, as while a slider moves), a new one follows its parent. A save without a step id
/// leaves history as it is, so the next load adds the edit as changed outside history.
pub fn record_editor_save(metadata: &mut ImageMetadata, adjustments: Value, step: &HistoryStepRef) {
    reconcile(metadata);
    metadata.adjustments = adjustments;
    if step.id.is_empty() {
        return;
    }
    let history = metadata.history.as_mut().expect("reconciled");
    let state = with_bitmap_refs(&metadata.adjustments, &mut metadata.mask_bitmaps);
    match history.index_of(&step.id) {
        Some(index) if index > 0 && index == history.steps.len() => {
            history.push_step(index - 1, step.id.clone(), step.label.clone(), &state);
        }
        Some(index) => history.position = index,
        None => {
            let parent = step
                .parent_id
                .as_deref()
                .and_then(|id| history.index_of(id))
                .unwrap_or(history.position);
            history.push_step(parent, step.id.clone(), step.label.clone(), &state);
        }
    }
    history.adjustments_digest = adjustments_digest(&metadata.adjustments);
    drop_unused_bitmaps(metadata);
}

/// Prepares a change made by a command other than the editor's save (a preset batch, Reset,
/// Auto): call it right after loading the sidecar, before the adjustments change, so the step
/// [`record_change`] adds starts from the edit the photo had.
pub fn start_change(metadata: &mut ImageMetadata) {
    reconcile(metadata);
}

/// Records the adjustments changed since [`start_change`] as one step named `label`; nothing
/// when they did not change.
pub fn record_change(metadata: &mut ImageMetadata, label: &str) {
    let digest = adjustments_digest(&metadata.adjustments);
    let Some(history) = metadata.history.as_mut() else {
        return;
    };
    if history.adjustments_digest == digest {
        return;
    }
    let state = with_bitmap_refs(&metadata.adjustments, &mut metadata.mask_bitmaps);
    history.push_step(
        history.position,
        uuid::Uuid::new_v4().to_string(),
        label.to_string(),
        &state,
    );
    history.adjustments_digest = digest;
    drop_unused_bitmaps(metadata);
}

/// Clear History: the photo's adjustments become its only state, named `label`; its snapshots
/// stay.
pub fn clear_history(metadata: &mut ImageMetadata, label: String) {
    metadata.history = None;
    reconcile(metadata).base_label = label;
    drop_unused_bitmaps(metadata);
}

/// Starts a new history at the photo's adjustments, its first state named `label`: a virtual
/// copy or a duplicate keeps the edit it was made from but none of its history or snapshots.
pub fn start_fresh(metadata: &mut ImageMetadata, label: String) {
    metadata.snapshots.clear();
    clear_history(metadata, label);
}

/// `metadata` without its recorded history, snapshots and images, as the frontend receives a
/// sidecar.
pub fn without_history(mut metadata: ImageMetadata) -> ImageMetadata {
    metadata.history = None;
    metadata.snapshots.clear();
    metadata.mask_bitmaps.clear();
    metadata
}

/// Keeps history in step with adjustments the editor's own command wrote (a paste into the open
/// photo), whose step the editor's next save records.
pub fn adopt_editor_write(metadata: &mut ImageMetadata) {
    if let Some(history) = metadata.history.as_mut() {
        history.adjustments_digest = adjustments_digest(&metadata.adjustments);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn metadata_with(adjustments: Value) -> ImageMetadata {
        ImageMetadata {
            adjustments,
            ..ImageMetadata::default()
        }
    }

    fn step(id: &str, parent: Option<&str>, label: &str) -> HistoryStepRef {
        HistoryStepRef {
            id: id.to_string(),
            parent_id: parent.map(str::to_string),
            label: label.to_string(),
        }
    }

    fn ids(metadata: &mut ImageMetadata) -> Vec<String> {
        summary(metadata)
            .steps
            .into_iter()
            .map(|step| step.id)
            .collect()
    }

    #[test]
    fn steps_rebuild_every_state_and_store_only_what_changed() {
        let mut metadata = metadata_with(json!({ "exposure": 0.0, "contrast": 10 }));
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 1.0, "contrast": 10 }),
            &step("a", Some("base"), "Exposure"),
        );
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 1.0 }),
            &step("b", Some("a"), "Contrast"),
        );

        let history = metadata.history.as_ref().unwrap();
        assert_eq!(
            history.steps[0].changes,
            *json!({ "exposure": 1.0 }).as_object().unwrap()
        );
        assert_eq!(history.steps[1].removed, vec!["contrast".to_string()]);
        assert_eq!(summary(&mut metadata).position, 2);
        assert_eq!(
            state_of(&mut metadata, "base"),
            Some(json!({ "exposure": 0.0, "contrast": 10 }))
        );
        assert_eq!(
            state_of(&mut metadata, "a"),
            Some(json!({ "exposure": 1.0, "contrast": 10 }))
        );
        assert_eq!(
            state_of(&mut metadata, "b"),
            Some(json!({ "exposure": 1.0 }))
        );
    }

    #[test]
    fn saving_the_last_step_again_updates_it_and_going_back_keeps_redo() {
        let mut metadata = metadata_with(json!({ "exposure": 0.0 }));
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 0.5 }),
            &step("a", Some("base"), "Exposure"),
        );
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 0.8 }),
            &step("a", Some("base"), "Exposure"),
        );
        assert_eq!(ids(&mut metadata), vec!["base", "a"]);
        assert_eq!(
            state_of(&mut metadata, "a"),
            Some(json!({ "exposure": 0.8 }))
        );

        record_editor_save(
            &mut metadata,
            json!({ "exposure": 0.0 }),
            &step("base", None, ""),
        );
        assert_eq!(summary(&mut metadata).position, 0);
        assert_eq!(ids(&mut metadata), vec!["base", "a"]);

        // A new step after undo drops the redo step.
        record_editor_save(
            &mut metadata,
            json!({ "exposure": -1.0 }),
            &step("c", Some("base"), "Exposure"),
        );
        assert_eq!(ids(&mut metadata), vec!["base", "c"]);
    }

    #[test]
    fn a_step_whose_parent_was_never_saved_follows_the_shown_state() {
        let mut metadata = metadata_with(json!({ "exposure": 0.0 }));
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 1.0 }),
            &step("b", Some("never-saved"), "Preset"),
        );
        assert_eq!(ids(&mut metadata), vec!["base", "b"]);
    }

    #[test]
    fn an_untracked_save_changes_the_edit_and_loads_as_changed_outside() {
        let mut metadata = metadata_with(json!({ "exposure": 0.0 }));
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 2.0 }),
            &step("", None, ""),
        );
        assert!(metadata.history.as_ref().unwrap().steps.is_empty());
        assert_eq!(metadata.adjustments, json!({ "exposure": 2.0 }));
        let shown = summary(&mut metadata);
        assert_eq!(shown.steps[1].label, CHANGED_OUTSIDE_LABEL);
        assert_eq!(shown.position, 1);
    }

    #[test]
    fn a_never_edited_photo_starts_from_empty_adjustments() {
        let mut metadata = metadata_with(Value::Null);
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 1.0 }),
            &step("a", Some("base"), "Exposure"),
        );
        assert_eq!(state_of(&mut metadata, "base"), Some(json!({})));
    }

    #[test]
    fn the_oldest_steps_fold_into_the_base_past_the_limit() {
        let mut metadata = metadata_with(json!({ "exposure": 0 }));
        let mut parent = "base".to_string();
        for n in 1..=MAX_HISTORY_STEPS + 2 {
            let id = format!("s{n}");
            record_editor_save(
                &mut metadata,
                json!({ "exposure": n }),
                &step(&id, Some(&parent), "Exposure"),
            );
            parent = id;
        }
        let summary = summary(&mut metadata);
        assert_eq!(summary.steps.len(), MAX_HISTORY_STEPS + 1);
        assert_eq!(summary.steps[0].id, "s2");
        assert_eq!(summary.position, MAX_HISTORY_STEPS);
        assert_eq!(
            state_of(&mut metadata, "s2"),
            Some(json!({ "exposure": 2 }))
        );
        assert_eq!(state_of(&mut metadata, "s1"), None);
    }

    #[test]
    fn a_mask_image_is_stored_once_and_dropped_when_unused() {
        let image = "A".repeat(4096);
        let with_mask = |amount: f64, data: &str| {
            json!({ "masks": [{ "id": "m", "amount": amount,
                "subMasks": [{ "id": "s", "parameters": { "maskDataBase64": data } }] }] })
        };
        let mut metadata = metadata_with(json!({}));
        record_editor_save(
            &mut metadata,
            with_mask(0.1, &image),
            &step("a", Some("base"), "Mask"),
        );
        record_editor_save(
            &mut metadata,
            with_mask(0.2, &image),
            &step("b", Some("a"), "Mask"),
        );
        record_editor_save(
            &mut metadata,
            with_mask(0.3, &image),
            &step("c", Some("b"), "Mask"),
        );
        assert_eq!(metadata.mask_bitmaps.len(), 1);
        assert!(
            !serde_json::to_string(&metadata.history)
                .unwrap()
                .contains(&image)
        );
        assert_eq!(state_of(&mut metadata, "b"), Some(with_mask(0.2, &image)));

        // A regenerated mask keeps the old image while a step refers to it.
        let regenerated = "B".repeat(4096);
        record_editor_save(
            &mut metadata,
            with_mask(0.3, &regenerated),
            &step("d", Some("c"), "Mask"),
        );
        assert_eq!(metadata.mask_bitmaps.len(), 2);
        assert_eq!(state_of(&mut metadata, "c"), Some(with_mask(0.3, &image)));

        // Going back and branching drops the steps that held the new image.
        record_editor_save(
            &mut metadata,
            with_mask(0.3, &image),
            &step("c", Some("b"), "Mask"),
        );
        record_editor_save(
            &mut metadata,
            json!({}),
            &step("e", Some("c"), "Delete mask"),
        );
        assert_eq!(metadata.mask_bitmaps.len(), 1);
    }

    #[test]
    fn adjustments_changed_outside_history_become_one_step() {
        let mut metadata = metadata_with(json!({ "exposure": 0.0 }));
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 1.0 }),
            &step("a", Some("base"), "Exposure"),
        );
        metadata.adjustments = json!({ "exposure": 3.0 });
        let written = metadata.clone();

        let shown = summary(&mut metadata);
        assert_eq!(shown.steps.len(), 3);
        assert_eq!(shown.steps[2].label, CHANGED_OUTSIDE_LABEL);
        let outside_id = shown.steps[2].id.clone();
        assert_eq!(
            state_of(&mut metadata, &outside_id),
            Some(json!({ "exposure": 3.0 }))
        );

        // The summary wrote nothing; the editor's next save records the same step first.
        let mut saved = written;
        record_editor_save(
            &mut saved,
            json!({ "exposure": 4.0 }),
            &step("b", Some(&outside_id), "Exposure"),
        );
        assert_eq!(
            ids(&mut saved),
            vec!["base".to_string(), "a".into(), outside_id, "b".into()]
        );
    }

    #[test]
    fn an_editor_write_is_not_taken_for_an_outside_change() {
        let mut metadata = metadata_with(json!({ "exposure": 0.0 }));
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 0.0 }),
            &step("base", None, ""),
        );
        metadata.adjustments = json!({ "exposure": 5.0 });
        adopt_editor_write(&mut metadata);
        assert_eq!(ids(&mut metadata), vec!["base"]);
    }

    #[test]
    fn a_sidecar_without_history_round_trips() {
        let json = r#"{"version":1,"rating":0,"adjustments":{"exposure":1.0},"tags":null}"#;
        let mut metadata: ImageMetadata = serde_json::from_str(json).unwrap();
        assert!(metadata.history.is_none());
        let written = serde_json::to_string(&metadata).unwrap();
        assert!(!written.contains("history") && !written.contains("mask_bitmaps"));
        assert_eq!(ids(&mut metadata), vec!["base"]);
    }

    #[test]
    fn a_command_records_its_change_as_one_named_step() {
        let mut metadata = metadata_with(Value::Null);
        start_change(&mut metadata);
        metadata.adjustments = json!({ "exposure": 0.7 });
        record_change(&mut metadata, "Auto Adjust Image");

        let shown = summary(&mut metadata);
        assert_eq!(shown.steps.len(), 2);
        assert_eq!(shown.steps[1].label, "Auto Adjust Image");
        assert_eq!(shown.position, 1);
        assert_eq!(state_of(&mut metadata, "base"), Some(json!({})));

        // An unchanged edit (nothing to do for this photo) records nothing.
        start_change(&mut metadata);
        record_change(&mut metadata, "Auto Adjust Image");
        assert_eq!(summary(&mut metadata).steps.len(), 2);
    }

    #[test]
    fn a_command_step_drops_the_redo_steps_after_the_shown_one() {
        let mut metadata = metadata_with(json!({ "exposure": 0.0 }));
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 1.0 }),
            &step("a", Some("base"), "Exposure"),
        );
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 0.0 }),
            &step("base", None, ""),
        );

        start_change(&mut metadata);
        metadata.adjustments = json!({});
        record_change(&mut metadata, "Reset Adjustments");
        let labels: Vec<String> = summary(&mut metadata)
            .steps
            .into_iter()
            .map(|step| step.label)
            .collect();
        assert_eq!(labels, vec!["", "Reset Adjustments"]);
    }

    #[test]
    fn a_copy_keeps_the_edit_and_starts_a_history_of_its_own() {
        let image = "C".repeat(4096);
        let mut metadata = metadata_with(json!({}));
        let masked =
            json!({ "masks": [{ "subMasks": [{ "parameters": { "maskDataBase64": image } }] }] });
        record_editor_save(
            &mut metadata,
            masked.clone(),
            &step("a", Some("base"), "Mask"),
        );

        start_fresh(&mut metadata, "Created from IMG_1.ORF".to_string());
        assert_eq!(metadata.adjustments, masked);
        let shown = summary(&mut metadata);
        assert_eq!(shown.steps.len(), 1);
        assert_eq!(shown.steps[0].label, "Created from IMG_1.ORF");
        assert_eq!(state_of(&mut metadata, &shown.steps[0].id), Some(masked));
        assert_eq!(metadata.mask_bitmaps.len(), 1);
    }

    #[test]
    fn clearing_after_undo_keeps_the_shown_edit_and_drops_the_images_of_the_rest() {
        let mut metadata = metadata_with(json!({ "exposure": 0 }));
        let masked = json!({ "exposure": 1, "masks": [{ "subMasks": [{ "parameters": { "maskDataBase64": "D".repeat(4096) } }] }] });
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 1 }),
            &step("a", Some("base"), "Exposure"),
        );
        record_editor_save(&mut metadata, masked, &step("b", Some("a"), "Mask"));
        // Undo to the exposure step, which the editor saves under its known id.
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 1 }),
            &step("a", Some("base"), "Exposure"),
        );

        start_fresh(&mut metadata, "History cleared".to_string());
        let shown = summary(&mut metadata);
        assert_eq!(shown.position, 0);
        assert_eq!(shown.steps.len(), 1);
        assert_eq!(shown.steps[0].label, "History cleared");
        assert_eq!(
            state_of(&mut metadata, &shown.steps[0].id),
            Some(json!({ "exposure": 1 }))
        );
        assert!(metadata.mask_bitmaps.is_empty());
    }

    #[test]
    fn the_base_takes_the_name_of_the_step_folded_into_it() {
        let mut metadata = metadata_with(json!({ "exposure": 0 }));
        let mut parent = "base".to_string();
        for n in 1..=MAX_HISTORY_STEPS + 1 {
            let id = format!("s{n}");
            let label = format!("Step {n}");
            record_editor_save(
                &mut metadata,
                json!({ "exposure": n }),
                &step(&id, Some(&parent), &label),
            );
            parent = id;
        }
        assert_eq!(summary(&mut metadata).steps[0].label, "Step 1");
    }

    fn masked(image: &str, exposure: i32) -> Value {
        json!({ "exposure": exposure, "masks": [{ "subMasks": [{ "parameters": { "maskDataBase64": image } }] }] })
    }

    fn create(metadata: &mut ImageMetadata, name: &str) -> String {
        change_snapshots(
            metadata,
            SnapshotChange::Create {
                name: name.to_string(),
            },
        )
        .unwrap();
        metadata.snapshots.last().unwrap().id.clone()
    }

    #[test]
    fn snapshots_keep_their_state_and_images_until_deleted() {
        let image = "E".repeat(4096);
        let mut metadata = metadata_with(masked(&image, 1));
        let id = create(&mut metadata, "Warm");
        assert_eq!(summary(&mut metadata).snapshots[0].label, "Warm");

        // The edit moves on without the mask; the snapshot keeps it and its image.
        record_editor_save(
            &mut metadata,
            json!({ "exposure": 2 }),
            &step("a", Some("base"), "Exposure"),
        );
        clear_history(&mut metadata, "History cleared".to_string());
        assert_eq!(snapshot_state(&metadata, &id), Some(masked(&image, 1)));
        assert_eq!(metadata.mask_bitmaps.len(), 1);

        change_snapshots(
            &mut metadata,
            SnapshotChange::Rename {
                id: id.clone(),
                name: "Cool".to_string(),
            },
        )
        .unwrap();
        change_snapshots(&mut metadata, SnapshotChange::Update { id: id.clone() }).unwrap();
        assert_eq!(metadata.snapshots[0].name, "Cool");
        assert_eq!(
            snapshot_state(&metadata, &id),
            Some(json!({ "exposure": 2 }))
        );
        assert!(metadata.mask_bitmaps.is_empty());

        change_snapshots(&mut metadata, SnapshotChange::Delete { id: id.clone() }).unwrap();
        assert!(metadata.snapshots.is_empty());
        assert!(change_snapshots(&mut metadata, SnapshotChange::Delete { id }).is_err());
    }

    #[test]
    fn a_copy_starts_without_the_snapshots_and_the_frontend_never_gets_them() {
        let mut metadata = metadata_with(json!({ "exposure": 1 }));
        create(&mut metadata, "Warm");
        assert!(without_history(metadata.clone()).snapshots.is_empty());
        start_fresh(&mut metadata, "Created from IMG_1.ORF".to_string());
        assert!(metadata.snapshots.is_empty());
    }

    #[test]
    fn xmp_snapshots_add_new_ones_and_take_the_newer_of_the_same_id() {
        let image = "F".repeat(4096);
        let mut here = metadata_with(masked(&image, 1));
        let warm = create(&mut here, "Warm");
        let mut elsewhere = here.clone();

        // Elsewhere: Warm renamed later, a new snapshot with a depth map, which stays local.
        elsewhere.snapshots[0].name = "Warm 2".to_string();
        elsewhere.snapshots[0].time = "2099-01-01T00:00:00+00:00".to_string();
        elsewhere.adjustments = json!({ "exposure": 3, "fogDepthMap": "G".repeat(64) });
        let bright = create(&mut elsewhere, "Bright");
        let encoded =
            encode_snapshots_for_xmp(&elsewhere, &[crate::fog::FOG_DEPTH_MAP_KEY]).unwrap();

        assert!(merge_snapshots_from_xmp(&mut here, &encoded));
        let names: Vec<_> = here.snapshots.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["Warm 2", "Bright"]);
        assert_eq!(snapshot_state(&here, &warm), Some(masked(&image, 1)));
        assert_eq!(
            snapshot_state(&here, &bright),
            Some(json!({ "exposure": 3 }))
        );
        // Read again: nothing new.
        assert!(!merge_snapshots_from_xmp(&mut here, &encoded));
        assert!(!merge_snapshots_from_xmp(&mut here, "not base64"));
    }

    /// The digest of saved edits must not move when a dependency switches on serde_json
    /// features (`preserve_order` reorders object keys; `float_roundtrip` changes how
    /// numbers are read). The fixture is read from text with keys out of alphabetical order
    /// and floats with 17 significant digits, so either feature changes the pinned hash.
    #[test]
    fn adjustments_digest_is_pinned() {
        let adjustments: Value = serde_json::from_str(
            r#"{
                "exposure": 0.33333333333333331,
                "contrast": -12,
                "masks": [{ "visible": true, "name": "Sky", "adjustments": { "saturation": 9.8765432109876543 } }],
                "curves": { "red": [{ "y": 0.12345678901234567, "x": 0 }], "luma": [] },
                "blacks": 1.0000000000000002e-7
            }"#,
        )
        .unwrap();
        assert_eq!(
            adjustments_digest(&adjustments),
            "bcc02c6a4775e97deb34238f16ac6d3a25fe9b81310cd9908d9878e7ec378f22"
        );
    }
}
