//! Which Dehaze an edit uses (Plan item 161, option C; decisions 18–20 in
//! `docs/LIGHTROOM_IMPORT_PLAN.md`). Version 2 acts like Lightroom Classic's Dehaze, also on
//! clear photos (`clear_haze_v2` and `add_mist_v2` in `shader.wgsl`); version 1 is
//! upstream's (`9fc41e4a`),
//! kept for edits that already use it, so they render as before.

use serde_json::Value;

/// The share of Auto Adjust's Dehaze a version 2 edit gets (`DehazeVersion::auto_dehaze`).
const AUTO_SHARE_V2: f64 = 0.5;

/// The edit's `dehazeVersion`: `V1` also for every edit saved without the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DehazeVersion {
    #[default]
    V1,
    V2,
}

impl DehazeVersion {
    pub const KEY: &'static str = "dehazeVersion";

    pub fn of(adjustments: &Value) -> Self {
        Self::from_number(adjustments.get(Self::KEY).and_then(Value::as_u64))
    }

    /// The version a stored `dehazeVersion` number names (none: version 1).
    pub fn from_number(version: Option<u64>) -> Self {
        match version {
            Some(version) if version >= 2 => Self::V2,
            _ => Self::V1,
        }
    }

    /// Auto Adjust's Dehaze `value` for an edit on this version: halved on version 2, which is
    /// stronger per step, so Auto keeps a similar look (decision 20).
    pub fn auto_dehaze(self, value: f64) -> f64 {
        match self {
            Self::V1 => value,
            Self::V2 => value * AUTO_SHARE_V2,
        }
    }

    /// The number the shader reads (`GlobalAdjustments::dehaze_version`).
    pub fn gpu_value(self) -> u32 {
        match self {
            Self::V1 => 1,
            Self::V2 => 2,
        }
    }

    /// Moves an edit to version 2, keeping its Dehaze values (decision 19).
    pub fn upgrade(adjustments: &mut Value) {
        if let Some(map) = adjustments.as_object_mut() {
            map.insert(Self::KEY.to_string(), Value::from(2));
        }
    }

    /// An edit that uses no Dehaze takes version 2 (decision 18), so the next Dehaze set in it
    /// is the new one; one that uses Dehaze keeps its version. Called on an edit before a change
    /// is merged into it.
    pub fn start_unless_used(adjustments: &mut Value) {
        if !uses_dehaze(adjustments) {
            Self::upgrade(adjustments);
        }
    }

    /// After `changes` (a subset of `complete`, the source edit) were merged into `target`: a
    /// change of the photo's Dehaze brings the version it was made with, so a synced Dehaze
    /// looks as it did on its photo.
    pub fn follow_change(target: &mut Value, changes: &Value, complete: &Value) {
        if changes.get("dehaze").is_some()
            && let (Some(version), Some(map)) = (complete.get(Self::KEY), target.as_object_mut())
        {
            map.insert(Self::KEY.to_string(), version.clone());
        }
    }
}

/// Whether Dehaze is set on the photo or on any of its masks.
pub fn uses_dehaze(adjustments: &Value) -> bool {
    let is_set = |adjustments: &Value| {
        adjustments
            .get("dehaze")
            .and_then(Value::as_f64)
            .is_some_and(|dehaze| dehaze != 0.0)
    };
    is_set(adjustments)
        || adjustments
            .get("masks")
            .and_then(Value::as_array)
            .is_some_and(|masks| {
                masks
                    .iter()
                    .any(|mask| mask.get("adjustments").is_some_and(is_set))
            })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_edit_without_a_version_uses_the_previous_dehaze() {
        assert_eq!(DehazeVersion::of(&json!({})), DehazeVersion::V1);
        assert_eq!(
            DehazeVersion::of(&json!({ "dehazeVersion": 1 })),
            DehazeVersion::V1
        );
        assert_eq!(
            DehazeVersion::of(&json!({ "dehazeVersion": 2 })),
            DehazeVersion::V2
        );
        assert_eq!(DehazeVersion::V1.auto_dehaze(30.0), 30.0);
        assert_eq!(DehazeVersion::V2.auto_dehaze(30.0), 15.0);
    }

    #[test]
    fn only_an_edit_without_dehaze_starts_on_version_2() {
        let mut unused = json!({ "dehaze": 0, "masks": [{ "adjustments": { "dehaze": 0 } }] });
        DehazeVersion::start_unless_used(&mut unused);
        assert_eq!(DehazeVersion::of(&unused), DehazeVersion::V2);

        for used in [
            json!({ "dehaze": 20 }),
            json!({ "masks": [{ "adjustments": { "exposure": 1 } }, { "adjustments": { "dehaze": -5 } }] }),
        ] {
            let mut edit = used.clone();
            DehazeVersion::start_unless_used(&mut edit);
            assert_eq!(edit, used);
        }

        let mut used = json!({ "dehaze": 20 });
        DehazeVersion::upgrade(&mut used);
        assert_eq!(used, json!({ "dehaze": 20, "dehazeVersion": 2 }));
    }

    #[test]
    fn a_synced_dehaze_brings_its_version() {
        let source = json!({ "dehaze": 30, "dehazeVersion": 2, "exposure": 1 });
        let mut target = json!({ "dehaze": 30 });
        DehazeVersion::follow_change(&mut target, &json!({ "dehaze": 30 }), &source);
        assert_eq!(DehazeVersion::of(&target), DehazeVersion::V2);

        let mut untouched = json!({ "dehaze": 10, "exposure": 1 });
        DehazeVersion::follow_change(&mut untouched, &json!({ "exposure": 1 }), &source);
        assert_eq!(DehazeVersion::of(&untouched), DehazeVersion::V1);
    }
}
