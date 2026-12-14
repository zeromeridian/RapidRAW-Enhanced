//! The `.lutproj` project file: UTF-8 JSON, versioned, the source of truth
//! for a look. See `docs/FORMAT.md`.
//!
//! Layers are kept as raw JSON objects, so unknown types and keys survive a
//! save; [`layer::Layer`] is the typed view (`tirRecipe` and `grade` since
//! M1; `points` in M4, `residual` in M6). [`base`] loads the base cube.

pub mod base;
pub mod layer;
pub mod tir_recipe;

use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::value::RawValue;
use serde_json::{Map, Value};
use std::path::Path;

pub const FORMAT_NAME: &str = "Huebend project";
/// Format names of earlier files (the app was called LUT Studio before
/// 0.6.0): read as the current format; saving writes [`FORMAT_NAME`].
pub const LEGACY_FORMAT_NAMES: [&str; 1] = ["LUT Studio project"];
pub const CURRENT_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("not a Huebend project (format field is {0:?})")]
    WrongFormat(String),
    #[error("project version {0} is newer than this app supports ({CURRENT_VERSION})")]
    TooNew(u32),
    #[error("invalid project JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BaseKind {
    #[default]
    None,
    Cube,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Base {
    pub kind: BaseKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Base64 of little-endian float32 RGB triplets, red fastest.
    #[serde(default)]
    pub embedded: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Interp {
    Trilinear,
    #[default]
    Tetrahedral,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportSettings {
    pub size: usize,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub interp: Interp,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Export size of new projects and imported recipes: the quality standard
/// (owner, 2026-12-09). Smaller sizes are a deliberate choice in Export.
pub const NEW_PROJECT_SIZE: usize = 65;

/// Used only for a file without an `export` block, so old files keep
/// exporting as before.
impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            size: 33,
            title: String::new(),
            interp: Interp::Tetrahedral,
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PreviewSettings {
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_intensity() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub base: Base,
    #[serde(default)]
    pub pre: Vec<Value>,
    #[serde(default)]
    pub layers: Vec<Value>,
    #[serde(default = "default_intensity")]
    pub intensity: f64,
    #[serde(default)]
    pub export: ExportSettings,
    #[serde(default)]
    pub preview: PreviewSettings,
    #[serde(default)]
    pub references: Vec<Value>,
    /// Unknown top-level keys: kept on save and reported on open.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Project {
    /// An empty project: no base, no layers, intensity 1.
    pub fn new(name: &str) -> Self {
        Self {
            format: FORMAT_NAME.into(),
            version: CURRENT_VERSION,
            name: name.into(),
            base: Base::default(),
            pre: Vec::new(),
            layers: Vec::new(),
            intensity: 1.0,
            export: ExportSettings {
                size: NEW_PROJECT_SIZE,
                title: name.into(),
                ..ExportSettings::default()
            },
            preview: PreviewSettings::default(),
            references: Vec::new(),
            extra: Map::new(),
        }
    }

    /// Parses project JSON, migrating older versions to the current one.
    pub fn from_json(text: &str) -> Result<Self, ProjectError> {
        // A file the exact read refuses, serde_json refuses too: report its own error, which
        // gives the position in the whole file.
        let value = exact_value(serde_json::from_str(text)?, 0)
            .map_err(|exact| serde_json::from_str::<Value>(text).err().unwrap_or(exact))?;
        let format = value.get("format").and_then(Value::as_str).unwrap_or("");
        if format != FORMAT_NAME && !LEGACY_FORMAT_NAMES.contains(&format) {
            return Err(ProjectError::WrongFormat(format.into()));
        }
        let version = value.get("version").and_then(Value::as_u64).unwrap_or(0) as u32;
        if version > CURRENT_VERSION {
            return Err(ProjectError::TooNew(version));
        }
        let mut value = migrate(value, version);
        value["format"] = FORMAT_NAME.into();
        Ok(serde_json::from_value(value)?)
    }

    /// Canonical JSON: pretty-printed, 2-space indent, trailing newline,
    /// keys in struct order, then the keys of every `Value` (layers, unknown
    /// keys) in the order `serde_json::Map` keeps: as read with serde_json's
    /// `preserve_order` feature, alphabetical without it.
    pub fn to_json(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).expect("project serializes");
        s.push('\n');
        s
    }

    /// Names of unknown top-level keys, for the "kept but not understood" report.
    pub fn unknown_keys(&self) -> Vec<&str> {
        self.extra.keys().map(String::as_str).collect()
    }

    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        write_atomic(path, self.to_json().as_bytes())?;
        Ok(())
    }
}

/// `raw` as a [`Value`], every number read from its own text with `str::parse`, which is
/// exact. Without serde_json's `float_roundtrip` feature (which ThisIsRAW must build
/// without), serde_json reads about one written double in ten one bit off, and a reopened
/// project would then export a different cube. Integers read as serde_json reads them, and
/// it refuses what serde_json refuses: numbers beyond `f64` and nesting past
/// [`MAX_NESTING`]. `depth` is the number of arrays and objects around `raw`.
fn exact_value(raw: &RawValue, depth: usize) -> Result<Value, serde_json::Error> {
    let text = raw.get();
    match text.as_bytes().first() {
        Some(b'{' | b'[') => {
            if depth == MAX_NESTING {
                return Err(de::Error::custom("recursion limit exceeded"));
            }
            let mut deserializer = serde_json::Deserializer::from_str(text);
            let value =
                de::DeserializeSeed::deserialize(Exact { depth: depth + 1 }, &mut deserializer)?;
            deserializer.end()?;
            Ok(value)
        }
        Some(b'-' | b'0'..=b'9') => {
            exact_number(text).ok_or_else(|| de::Error::custom("number out of range"))
        }
        _ => serde_json::from_str(text),
    }
}

/// The deepest nesting of arrays and objects serde_json reads (its recursion limit refuses
/// the 128th level). The raw text [`exact_value`] works through is not checked for it.
const MAX_NESTING: usize = 127;

/// A JSON number's text (already checked by serde_json) as serde_json's [`Value`] holds it:
/// `u64`, else `i64`, else `f64` (also for `-0`, as serde_json reads it); `None` beyond
/// `f64`, which serde_json refuses as out of range.
fn exact_number(text: &str) -> Option<Value> {
    if text == "-0" {
        return Some(Value::from(-0.0));
    }
    if let Ok(n) = text.parse::<u64>() {
        return Some(n.into());
    }
    if let Ok(n) = text.parse::<i64>() {
        return Some(n.into());
    }
    let n = text.parse::<f64>().ok().filter(|n| n.is_finite())?;
    Some(n.into())
}

/// Reads an object or array at nesting level `depth` through [`exact_value`].
#[derive(Clone, Copy)]
struct Exact {
    depth: usize,
}

impl<'de> de::DeserializeSeed<'de> for Exact {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> de::Visitor<'de> for Exact {
    type Value = Value;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a JSON object or array")
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        let mut map = Map::new();
        while let Some((key, raw)) = access.next_entry::<String, &RawValue>()? {
            map.insert(
                key,
                exact_value(raw, self.depth).map_err(de::Error::custom)?,
            );
        }
        Ok(Value::Object(map))
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        let mut list = Vec::new();
        while let Some(raw) = access.next_element::<&RawValue>()? {
            list.push(exact_value(raw, self.depth).map_err(de::Error::custom)?);
        }
        Ok(Value::Array(list))
    }
}

/// Applies `migrate_vN_to_vN+1` steps until the value is current. Version 1
/// is the first format, so there are no steps yet.
fn migrate(value: Value, from: u32) -> Value {
    let _ = from;
    value
}

/// Writes `bytes` to a temp file next to `path`, syncs it, then renames it
/// over `path`, so a crash never leaves a half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty());
    let dir = dir.unwrap_or(Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("project");
    let tmp = dir.join(format!(".{file_name}.tmp-{}", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_project_round_trips() {
        let p = Project::new("Empty");
        let back = Project::from_json(&p.to_json()).unwrap();
        assert_eq!(p, back);
        assert_eq!(back.to_json(), p.to_json());
    }

    #[test]
    fn missing_keys_take_defaults() {
        let p = Project::from_json(r#"{"format":"Huebend project","version":1}"#).unwrap();
        assert_eq!(p.intensity, 1.0);
        // Old files without an export block keep exporting at 33³.
        assert_eq!(p.export.size, 33);
        assert_eq!(p.base.kind, BaseKind::None);
        assert_eq!(Project::new("New").export.size, NEW_PROJECT_SIZE);
    }

    #[test]
    fn unknown_keys_are_kept() {
        let text = r#"{"format":"Huebend project","version":1,"future":{"x":1},
            "export":{"size":17,"later":true}}"#;
        let p = Project::from_json(text).unwrap();
        assert_eq!(p.unknown_keys(), vec!["future"]);
        let again = p.to_json();
        assert!(again.contains("\"future\""));
        assert!(again.contains("\"later\": true"));
    }

    /// Decimals read exactly (serde_json reads both of these one bit off without
    /// `float_roundtrip`); integers, `-0` and other values read as serde_json reads them.
    #[test]
    fn numbers_read_exactly() {
        let decimals = ["0.12345678901234567", "-1.5e-300"];
        let others = r#"[-0, 0, -5, 18446744073709551615, -9223372036854775808,
            18446744073709551616, 1e2, 1e-400, -1e-400, "x", null, true]"#;
        let text = format!(
            r#"{{"format":"Huebend project","version":1,"intensity":{},
            "layers":[{{"type":"grade","decimals":[{}],"others":{others}}}]}}"#,
            decimals[0],
            decimals.join(",")
        );
        let p = Project::from_json(&text).unwrap();
        let exact = |s: &str| s.parse::<f64>().unwrap().to_bits();
        assert_eq!(p.intensity.to_bits(), exact(decimals[0]));
        let read = p.layers[0]["decimals"].as_array().unwrap();
        for (value, text) in read.iter().zip(decimals) {
            assert_eq!(value.as_f64().unwrap().to_bits(), exact(text), "{text}");
        }
        let rest = &p.layers[0]["others"];
        let serde = serde_json::from_str::<Value>(others).unwrap();
        assert_eq!(*rest, serde);
        // `==` takes -0.0 for 0.0: compare the bits, so the zeros keep serde_json's signs.
        let bits = |v: &Value| v.as_f64().map(f64::to_bits);
        for (value, expected) in rest
            .as_array()
            .unwrap()
            .iter()
            .zip(serde.as_array().unwrap())
        {
            assert_eq!(bits(value), bits(expected), "{expected}");
        }
        assert!(rest[0].as_f64().unwrap().is_sign_negative());
    }

    /// The exact read refuses what serde_json refuses, with serde_json's own error.
    #[test]
    fn exact_read_refuses_what_serde_json_refuses() {
        let project = |inner: &str| {
            format!(r#"{{"format":"Huebend project","version":1,"layers":[{{"v":{inner}}}]}}"#)
        };
        // The project wraps `inner` in three levels: the file, `layers` and the layer.
        let nested = |levels: usize| format!("{}0{}", "[".repeat(levels), "]".repeat(levels));
        for inner in ["1e400", "-1e400", "[1, 1e400]", &nested(MAX_NESTING - 2)] {
            let text = project(inner);
            let serde = serde_json::from_str::<Value>(&text)
                .unwrap_err()
                .to_string();
            match Project::from_json(&text) {
                Err(ProjectError::Json(error)) => assert_eq!(error.to_string(), serde),
                other => panic!("{inner}: {other:?}"),
            }
        }
        assert!(Project::from_json(&project(&nested(MAX_NESTING - 3))).is_ok());

        // At serde_json's own limit, on an eighth of the 2 MiB stack Rust and tokio give the
        // threads they start.
        let deepest = nested(MAX_NESTING);
        let deeper = nested(MAX_NESTING + 1);
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let raw = |text| serde_json::from_str::<&RawValue>(text).unwrap();
                assert!(exact_value(raw(&deepest), 0).is_ok());
                assert!(exact_value(raw(&deeper), 0).is_err());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn reads_files_from_before_the_rename_as_the_current_format() {
        let p = Project::from_json(r#"{"format":"LUT Studio project","version":1}"#).unwrap();
        assert_eq!(p.format, FORMAT_NAME);
        assert!(p.to_json().contains(r#""format": "Huebend project""#));
    }

    #[test]
    fn rejects_other_formats_and_newer_versions() {
        assert!(matches!(
            Project::from_json(r#"{"format":"x","version":1}"#),
            Err(ProjectError::WrongFormat(_))
        ));
        assert!(matches!(
            Project::from_json(r#"{"format":"Huebend project","version":99}"#),
            Err(ProjectError::TooNew(99))
        ));
    }

    #[test]
    fn atomic_save_and_load() {
        let dir = std::env::temp_dir().join(format!("lutproj-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.lutproj");
        let p = Project::new("Saved");
        p.save(&path).unwrap();
        p.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), p);
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
