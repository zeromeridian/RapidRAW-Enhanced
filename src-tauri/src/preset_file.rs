//! Files of named tool presets (the Orbit Blend Pad's, Zone Color Grading's, file-name
//! templates, Library filter presets, export presets, colour label sets, metadata presets,
//! Find Duplicates presets). The frontend builds and cleans the presets (`utils/blendPad.ts`,
//! `utils/zoneTint.ts`, `utils/filenameTemplates.ts`, `utils/libraryFilterPresets.ts`,
//! `store/useExportStore.ts`, `utils/colorLabels.ts`, `utils/metadataPresets.ts`,
//! `utils/duplicateOptions.ts`); this only wraps them with a file's
//! format and version, and reads them back.

use serde_json::Value;

use crate::app_settings::ExportPreset;

/// The version every preset file is written with.
pub const VERSION: u32 = 1;

const LIBRARY_FILTER_PRESET_FORMAT: &str = "ThisIsRAW Library filter presets";
const EXPORT_PRESET_FORMAT: &str = "ThisIsRAW export presets";
const COLOR_LABEL_SET_FORMAT: &str = "ThisIsRAW colour label sets";
const METADATA_PRESET_FORMAT: &str = "ThisIsRAW metadata presets";
const DUPLICATE_FINDER_PRESET_FORMAT: &str = "ThisIsRAW duplicate finder presets";

/// Writes Find Duplicates presets (Plan item 151) to a JSON file.
#[tauri::command]
pub fn export_duplicate_finder_presets(
    presets: Vec<Value>,
    file_path: String,
) -> Result<(), String> {
    write(DUPLICATE_FINDER_PRESET_FORMAT, presets, &file_path)
}

/// Reads the presets of a Find Duplicates preset file; the dialog cleans every one.
#[tauri::command]
pub fn import_duplicate_finder_presets(file_path: String) -> Result<Vec<Value>, String> {
    read(&file_path)
}

/// Writes metadata presets (Plan item 148) to a JSON file.
#[tauri::command]
pub fn export_metadata_presets(presets: Vec<Value>, file_path: String) -> Result<(), String> {
    write(METADATA_PRESET_FORMAT, presets, &file_path)
}

/// Reads the presets of a metadata preset file; the Metadata panel cleans every one.
#[tauri::command]
pub fn import_metadata_presets(file_path: String) -> Result<Vec<Value>, String> {
    read(&file_path)
}

/// Writes Library filter presets (Plan item 70) to a JSON file.
#[tauri::command]
pub fn export_library_filter_presets(presets: Vec<Value>, file_path: String) -> Result<(), String> {
    write(LIBRARY_FILTER_PRESET_FORMAT, presets, &file_path)
}

/// Reads the presets of a Library filter preset file; the Library cleans every one.
#[tauri::command]
pub fn import_library_filter_presets(file_path: String) -> Result<Vec<Value>, String> {
    read(&file_path)
}

/// Writes colour label sets (Plan item 155) to a JSON file.
#[tauri::command]
pub fn export_color_label_sets(presets: Vec<Value>, file_path: String) -> Result<(), String> {
    write(COLOR_LABEL_SET_FORMAT, presets, &file_path)
}

/// Reads the sets of a colour label set file; the Label Sets dialog cleans every one.
#[tauri::command]
pub fn import_color_label_sets(file_path: String) -> Result<Vec<Value>, String> {
    read(&file_path)
}

/// Writes export presets to a JSON file.
#[tauri::command]
pub fn export_export_presets(presets: Vec<Value>, file_path: String) -> Result<(), String> {
    write(EXPORT_PRESET_FORMAT, presets, &file_path)
}

/// Reads the export presets of a file, keeping only those the app settings can hold, without
/// the last export folder (it belongs to the machine that wrote them).
#[tauri::command]
pub fn import_export_presets(file_path: String) -> Result<Vec<Value>, String> {
    Ok(valid_export_presets(read(&file_path)?))
}

fn valid_export_presets(values: Vec<Value>) -> Vec<Value> {
    values
        .into_iter()
        .filter_map(|value| serde_json::from_value::<ExportPreset>(value).ok())
        .filter_map(|preset| {
            serde_json::to_value(ExportPreset {
                last_export_path: None,
                ..preset
            })
            .ok()
        })
        .collect()
}

/// Writes `presets` to a JSON file marked with `format`.
pub fn write(format: &str, presets: Vec<Value>, file_path: &str) -> Result<(), String> {
    let file = serde_json::json!({
        "format": format,
        "version": VERSION,
        "presets": presets,
    });
    let text = serde_json::to_string_pretty(&file)
        .map_err(|e| format!("Failed to write the presets: {e}"))?;
    std::fs::write(file_path, text).map_err(|e| format!("Failed to save {file_path}: {e}"))
}

/// The presets of a preset file: an exported file, a bare list, or a single preset. The
/// panel cleans every preset before it keeps any.
pub fn read(file_path: &str) -> Result<Vec<Value>, String> {
    let text = std::fs::read_to_string(file_path)
        .map_err(|e| format!("Failed to open {file_path}: {e}"))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("{file_path} is not valid JSON: {e}"))?;
    Ok(presets_in_file(value))
}

fn presets_in_file(value: Value) -> Vec<Value> {
    match value {
        Value::Array(presets) => presets,
        Value::Object(mut file) => match file.remove("presets") {
            Some(Value::Array(presets)) => presets,
            _ => vec![Value::Object(file)],
        },
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preset_files_round_trip_and_accept_lists_and_single_presets() {
        let preset = json!({ "id": "a", "name": "Moody" });
        let path = std::env::temp_dir().join(format!("tir-presets-{}.json", std::process::id()));
        let path_text = path.to_string_lossy().to_string();
        write("ThisIsRAW test presets", vec![preset.clone()], &path_text).unwrap();
        let written: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written["format"], "ThisIsRAW test presets");
        assert_eq!(written["version"], VERSION);
        assert_eq!(read(&path_text).unwrap(), vec![preset.clone()]);
        std::fs::remove_file(&path).unwrap();

        assert_eq!(
            presets_in_file(json!([preset.clone()])),
            vec![preset.clone()]
        );
        assert_eq!(presets_in_file(preset.clone()), vec![preset]);
        assert!(presets_in_file(json!(3)).is_empty());
        assert!(read(&path_text).is_err());
    }

    #[test]
    fn imported_export_presets_must_be_complete_and_lose_the_last_export_folder() {
        let mut preset =
            serde_json::to_value(&crate::app_settings::default_export_presets()[0]).unwrap();
        preset["lastExportPath"] = json!("/Users/someone/Pictures");
        let incomplete = json!({ "id": "b", "name": "Half", "fileFormat": "jpeg" });

        let kept = valid_export_presets(vec![preset.clone(), incomplete, json!("text")]);

        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0]["name"], preset["name"]);
        assert_eq!(kept[0]["jpegQuality"], preset["jpegQuality"]);
        assert_eq!(kept[0]["lastExportPath"], Value::Null);
    }
}
