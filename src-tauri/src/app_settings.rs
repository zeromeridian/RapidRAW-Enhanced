use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::app_state::AppState;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SortCriteria {
    pub key: String,
    pub order: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FilterCriteria {
    pub rating: i8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating_comparison: Option<String>,
    /// The file-type filter before 1.89.0. The frontend reads it once to fill
    /// `file_types`; it is still written ("all" by default) because older builds
    /// require it and would otherwise drop every setting.
    #[serde(default = "default_raw_status")]
    pub raw_status: String,
    /// The file types shown (`raw`, `jpeg`, `heif`, `other`); empty shows all.
    /// Absent in settings saved before 1.89.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_types: Option<Vec<String>>,
    #[serde(default)]
    pub edited_status: Option<String>,
    /// Only photos in a stack. Written only when on; absent before 2.4.0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stacked: bool,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub flags: Vec<String>,
    /// The metadata filter bar's picks: column field → picked values
    /// (`MetadataPicks` in `metadataFilter.ts`). Absent before 1.104.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

impl Default for FilterCriteria {
    fn default() -> Self {
        Self {
            rating: 0,
            rating_comparison: None,
            raw_status: default_raw_status(),
            file_types: None,
            edited_status: Some("all".to_string()),
            stacked: false,
            colors: Vec::new(),
            flags: Vec::new(),
            metadata: None,
        }
    }
}

fn default_raw_status() -> String {
    "all".to_string()
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderTreeSort {
    pub key: String,
    pub order: String,
}

impl Default for FolderTreeSort {
    fn default() -> Self {
        Self {
            key: "name".to_string(),
            order: "asc".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LastFolderState {
    #[serde(default)]
    pub current_folder_path: Option<String>,
    #[serde(default)]
    pub expanded_folders: Vec<String>,
    #[serde(default)]
    pub active_album_id: Option<String>,
    /// The open smart album (Plan item 78).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_smart_album_id: Option<String>,
    /// Settings saved before several keywords: the keyword view's one tag.
    /// Read for them, never written again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_keyword: Option<String>,
    /// The keyword view's tags; empty outside it.
    #[serde(default)]
    pub active_keywords: Vec<String>,
    /// Whether the keyword view lists images with all its tags (AND)
    /// rather than any of them (OR).
    #[serde(default)]
    pub keyword_match_all: bool,
    /// The folders shown together (Plan item 175); empty outside that view.
    #[serde(default)]
    pub active_folder_paths: Vec<String>,
    #[serde(default)]
    pub expanded_album_groups: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MyLens {
    pub maker: String,
    pub model: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CustomAspectRatio {
    pub width: f64,
    pub height: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum PasteMode {
    Merge,
    Replace,
}

pub fn all_available_adjustments() -> HashSet<String> {
    [
        "exposure",
        "brightness",
        "contrast",
        "curves",
        "pointCurves",
        "parametricCurve",
        "curveMode",
        "highlights",
        "shadows",
        "whites",
        "blacks",
        "toneMapper",
        "temperature",
        "tint",
        "whiteBalanceVersion",
        "whiteBalanceMode",
        "whiteBalanceTemperature",
        "whiteBalanceTint",
        "monochrome",
        "saturation",
        "vibrance",
        "hsl",
        "monochromeMix",
        "hue",
        "colorGrading",
        "colorCalibration",
        "clarity",
        "structure",
        "dehaze",
        "dehazeVersion",
        "sharpness",
        "sharpnessThreshold",
        "centré",
        "centréX",
        "centréY",
        "lumaNoiseReduction",
        "colorNoiseReduction",
        "chromaticAberrationRedCyan",
        "chromaticAberrationBlueYellow",
        "vignetteAmount",
        "vignetteFeather",
        "vignetteMidpoint",
        "vignetteRoundness",
        "vignetteCenterX",
        "vignetteCenterY",
        "grainAmount",
        "grainRoughness",
        "grainSize",
        "lutIntensity",
        "lutName",
        "lutPath",
        "lutSize",
        "lutData",
        "profile",
        "profileAmount",
        "glowAmount",
        "glowHue",
        "glowSaturation",
        "halationAmount",
        "halationHue",
        "flareAmount",
        "motionBlurAmount",
        "motionBlurAngle",
        "motionBlurType",
        "motionBlurLayer",
        "motionBlurHighlights",
        "motionBlurDepthEnabled",
        "motionBlurDepth",
        "crop",
        "aspectRatio",
        "rotation",
        "flipHorizontal",
        "flipVertical",
        "orientationSteps",
        "transformAutoMode",
        "transformAutoStrength",
        "guidedPerspective",
        "transformDistortion",
        "transformVertical",
        "transformHorizontal",
        "transformRotate",
        "transformAspect",
        "transformScale",
        "transformXOffset",
        "transformYOffset",
        "transformConstrainCrop",
        "masks",
        "lensCorrectionMode",
        "lensCorrectionVersion",
        "lensMaker",
        "lensModel",
        "lensDistortionAmount",
        "lensVignetteAmount",
        "lensTcaAmount",
        "lensDistortionEnabled",
        "lensTcaEnabled",
        "lensVignetteEnabled",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

pub fn default_included_adjustments() -> HashSet<String> {
    let mut defaults = all_available_adjustments();

    let off_by_default = [
        "crop",
        "aspectRatio",
        "rotation",
        "flipHorizontal",
        "flipVertical",
        "orientationSteps",
        "transformAutoMode",
        "transformAutoStrength",
        "guidedPerspective",
        "transformDistortion",
        "transformVertical",
        "transformHorizontal",
        "transformRotate",
        "transformAspect",
        "transformScale",
        "transformXOffset",
        "transformYOffset",
        "transformConstrainCrop",
        "masks",
        "lensCorrectionMode",
        "lensCorrectionVersion",
        "lensMaker",
        "lensModel",
        "lensDistortionAmount",
        "lensVignetteAmount",
        "lensTcaAmount",
        "lensDistortionEnabled",
        "lensTcaEnabled",
        "lensVignetteEnabled",
    ];

    for item in off_by_default.iter() {
        defaults.remove(*item);
    }

    defaults
}

/// How the Develop adjustment panels are arranged; the frontend reconciles the ids
/// against its known sections and tools, so unknown ids are ignored.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AdjustmentLayout {
    pub section_order: Vec<String>,
    pub tool_order: HashMap<String, Vec<String>>,
    pub open_sections: BTreeMap<String, bool>,
    /// Starred sections, tools and controls in the order of the Favorites panel.
    pub favorites: Vec<String>,
    /// `ADJUSTMENT_LAYOUT_VERSION` once converted; 0 (absent) is the layout of the old sections.
    pub version: u32,
}

/// Version 1 (`1.66.0`): the regrouped sections Light, Curves, Color, Look, Light & Atmosphere,
/// Blur, Detail, Finish, replacing Basic, Curves, Color, Details, Effects. Version 2 (`1.69.0`):
/// Chromatic Aberration left Detail for the Lens & Geometry panel.
const ADJUSTMENT_LAYOUT_VERSION: u32 = 2;

const OLD_SECTION_ORDER: [&str; 5] = ["basic", "curves", "color", "details", "effects"];

/// The old sections' tools in their default order.
const OLD_SECTION_TOOLS: &[(&str, &[&str])] = &[
    (
        "color",
        &[
            "blackAndWhite",
            "whiteBalance",
            "colorPresence",
            "hue",
            "colorGrading",
            "colorMixer",
            "colorCalibration",
        ],
    ),
    (
        "details",
        &[
            "sharpening",
            "presence",
            "noiseReduction",
            "aiDenoise",
            "chromaticAberration",
        ],
    ),
    (
        "effects",
        &[
            "glow",
            "halation",
            "lightFlares",
            "lensBlur",
            "relight",
            "fog",
            "lut",
            "gaussianBlur",
            "motionBlur",
            "vignette",
            "grain",
        ],
    ),
];

/// The new sections whose tools all come from one old section, with that section and their
/// tools; a reordered old section passes its order on. Light and Look gather tools from several
/// sections and start in their default order.
const SINGLE_SOURCE_SECTIONS: &[(&str, &str, &[&str])] = &[
    (
        "color",
        "color",
        &["colorPresence", "hue", "colorMixer", "colorCalibration"],
    ),
    (
        "lightAtmosphere",
        "effects",
        &["relight", "fog", "glow", "halation", "lightFlares"],
    ),
    (
        "blur",
        "effects",
        &["lensBlur", "motionBlur", "gaussianBlur"],
    ),
    (
        "detail",
        "details",
        &[
            "sharpening",
            "noiseReduction",
            "aiDenoise",
            "chromaticAberration",
        ],
    ),
    ("finish", "effects", &["vignette", "grain"]),
];

/// The new sections that take an old section's place (and its open state).
fn regrouped_sections(old: &str) -> &'static [&'static str] {
    match old {
        "basic" => &["light"],
        "curves" => &["curves"],
        "color" => &["color", "look"],
        "details" => &["detail"],
        "effects" => &["lightAtmosphere", "blur", "finish"],
        _ => &[],
    }
}

/// What a starred old section becomes: the new sections in its place, then each tool that moved
/// elsewhere, so every starred tool stays in Favorites.
fn regrouped_favorite(favorite: &str) -> Vec<String> {
    let entries: &[&str] = match favorite {
        "section:basic" => &["section:light"],
        "section:color" => &[
            "section:color",
            "tool:blackAndWhite",
            "tool:whiteBalance",
            "tool:colorGrading",
        ],
        "section:details" => &["section:detail", "tool:presence"],
        "section:effects" => &[
            "section:lightAtmosphere",
            "section:blur",
            "section:finish",
            "tool:lut",
        ],
        _ => return vec![favorite.to_string()],
    };
    entries.iter().map(|entry| entry.to_string()).collect()
}

/// Brings a saved layout up to `ADJUSTMENT_LAYOUT_VERSION`, one version at a time, once; true
/// when it changed.
fn migrate_adjustment_layout(layout: &mut AdjustmentLayout) -> bool {
    if layout.version >= ADJUSTMENT_LAYOUT_VERSION {
        return false;
    }
    if layout.version < 1 {
        regroup_sections(layout);
    }
    if layout.version < 2 {
        move_chromatic_aberration(layout);
    }
    layout.version = ADJUSTMENT_LAYOUT_VERSION;
    true
}

/// Version 2: a starred Detail section keeps its chromatic aberration as a favourite of its own,
/// right after it (unless it is starred already).
fn move_chromatic_aberration(layout: &mut AdjustmentLayout) {
    const TOOL: &str = "tool:chromaticAberration";
    if layout.favorites.iter().any(|favorite| favorite == TOOL) {
        return;
    }
    if let Some(index) = layout
        .favorites
        .iter()
        .position(|favorite| favorite == "section:detail")
    {
        layout.favorites.insert(index + 1, TOOL.to_string());
    }
}

/// Version 1: converts a layout of the old sections to the regrouped ones.
fn regroup_sections(layout: &mut AdjustmentLayout) {
    let is_default_order = layout.section_order.is_empty()
        || layout
            .section_order
            .iter()
            .map(String::as_str)
            .eq(OLD_SECTION_ORDER);
    let mut section_order: Vec<String> = Vec::new();
    if !is_default_order {
        for section in layout
            .section_order
            .iter()
            .flat_map(|old| regrouped_sections(old))
        {
            if !section_order.iter().any(|s| s == section) {
                section_order.push(section.to_string());
            }
        }
    }

    let mut tool_order = HashMap::new();
    for (section, source, tools) in SINGLE_SOURCE_SECTIONS {
        let default = OLD_SECTION_TOOLS
            .iter()
            .find(|(old, _)| old == source)
            .map_or(&[][..], |(_, tools)| tools);
        let Some(saved) = layout
            .tool_order
            .get(*source)
            .filter(|saved| !saved.iter().map(String::as_str).eq(default.iter().copied()))
        else {
            continue;
        };
        let order: Vec<String> = saved
            .iter()
            .filter(|tool| tools.contains(&tool.as_str()))
            .cloned()
            .collect();
        if !order.is_empty() {
            tool_order.insert(section.to_string(), order);
        }
    }

    let mut open_sections = BTreeMap::new();
    for (old, is_open) in &layout.open_sections {
        for section in regrouped_sections(old) {
            open_sections.insert(section.to_string(), *is_open);
        }
    }

    let mut favorites: Vec<String> = Vec::new();
    for favorite in &layout.favorites {
        for (index, entry) in regrouped_favorite(favorite).into_iter().enumerate() {
            // A tool the section adds that was also starred on its own keeps its own place.
            let is_starred_alone = index > 0 && layout.favorites.contains(&entry);
            if !is_starred_alone && !favorites.contains(&entry) {
                favorites.push(entry);
            }
        }
    }

    *layout = AdjustmentLayout {
        section_order,
        tool_order,
        open_sections,
        favorites,
        version: 1,
    };
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CopyPasteSettings {
    pub mode: PasteMode,
    #[serde(default = "default_included_adjustments")]
    pub included_adjustments: HashSet<String>,
    #[serde(default)]
    pub known_adjustments: HashSet<String>,
    #[serde(default)]
    pub auto_sync: bool,
}

impl Default for CopyPasteSettings {
    fn default() -> Self {
        Self {
            mode: PasteMode::Merge,
            included_adjustments: default_included_adjustments(),
            known_adjustments: all_available_adjustments(),
            auto_sync: false,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExportPreset {
    pub id: String,
    pub name: String,
    pub file_format: String,
    pub jpeg_quality: u8,
    #[serde(default)]
    pub tiff_bit_depth: Option<u8>,
    #[serde(default)]
    pub dpi: Option<u16>,
    pub enable_resize: bool,
    pub resize_mode: String,
    pub resize_value: u32,
    pub dont_enlarge: bool,
    pub keep_metadata: bool,
    #[serde(default)]
    pub preserve_timestamps: bool,
    pub strip_gps: bool,
    pub filename_template: String,
    pub enable_watermark: bool,
    pub watermark_path: Option<String>,
    pub watermark_anchor: Option<String>,
    pub watermark_scale: u32,
    pub watermark_spacing: u32,
    pub watermark_opacity: u32,
    #[serde(default)]
    pub export_masks: Option<bool>,
    #[serde(default)]
    pub preserve_folders: Option<bool>,
    #[serde(default)]
    pub export_to_source_folder: Option<bool>,
    #[serde(default)]
    pub subfolder: Option<String>,
    #[serde(default)]
    pub enable_pad: Option<bool>,
    #[serde(default)]
    pub pad_ratio_width: Option<f32>,
    #[serde(default)]
    pub pad_ratio_height: Option<f32>,
    #[serde(default)]
    pub pad_color: Option<String>,
    #[serde(default)]
    pub enable_border: Option<bool>,
    #[serde(default)]
    pub border_basis: Option<String>,
    #[serde(default)]
    pub border_horizontal_percent: Option<f32>,
    #[serde(default)]
    pub border_vertical_percent: Option<f32>,
    #[serde(default)]
    pub border_color: Option<String>,
    #[serde(default)]
    pub last_export_path: Option<String>,
    /// The folder every export of this preset goes to; `None` or empty
    /// chooses the folder at export.
    #[serde(default)]
    pub destination_folder: Option<String>,
}

/// The Custom Texts as saved: a list, or one text from before there were three (or null).
fn text_or_texts<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Texts(Vec<String>),
        Text(String),
    }
    Ok(match Option::<Saved>::deserialize(deserializer)? {
        Some(Saved::Texts(texts)) => texts,
        Some(Saved::Text(text)) => vec![text],
        None => Vec::new(),
    })
}

pub fn default_export_presets() -> Vec<ExportPreset> {
    vec![
        ExportPreset {
            id: "default-hq".to_string(),
            name: "High Quality".to_string(),
            file_format: "jpeg".to_string(),
            jpeg_quality: 95,
            tiff_bit_depth: Some(16),
            dpi: Some(300),
            enable_resize: false,
            resize_mode: "longEdge".to_string(),
            resize_value: 2048,
            dont_enlarge: true,
            keep_metadata: true,
            preserve_timestamps: false,
            strip_gps: false,
            filename_template: "{filename}".to_string(),
            enable_watermark: false,
            watermark_path: None,
            watermark_anchor: Some("bottomRight".to_string()),
            watermark_scale: 10,
            watermark_spacing: 5,
            watermark_opacity: 75,
            export_masks: Some(false),
            preserve_folders: Some(false),
            export_to_source_folder: Some(false),
            subfolder: Some(String::new()),
            enable_pad: Some(false),
            pad_ratio_width: Some(1.0),
            pad_ratio_height: Some(1.0),
            pad_color: Some("#ffffff".to_string()),
            enable_border: Some(false),
            border_basis: Some("longEdge".to_string()),
            border_horizontal_percent: Some(2.0),
            border_vertical_percent: Some(2.0),
            border_color: Some("#ffffff".to_string()),
            last_export_path: None,
            destination_folder: None,
        },
        ExportPreset {
            id: "default-fast".to_string(),
            name: "Fast (Web)".to_string(),
            file_format: "jpeg".to_string(),
            jpeg_quality: 80,
            tiff_bit_depth: Some(16),
            dpi: Some(300),
            enable_resize: true,
            resize_mode: "width".to_string(),
            resize_value: 2048,
            dont_enlarge: true,
            keep_metadata: false,
            preserve_timestamps: false,
            strip_gps: true,
            filename_template: "{filename}_web".to_string(),
            enable_watermark: false,
            watermark_path: None,
            watermark_anchor: Some("bottomRight".to_string()),
            watermark_scale: 10,
            watermark_spacing: 5,
            watermark_opacity: 75,
            export_masks: Some(false),
            preserve_folders: Some(false),
            export_to_source_folder: Some(false),
            subfolder: Some(String::new()),
            enable_pad: Some(false),
            pad_ratio_width: Some(1.0),
            pad_ratio_height: Some(1.0),
            pad_color: Some("#ffffff".to_string()),
            enable_border: Some(false),
            border_basis: Some("longEdge".to_string()),
            border_horizontal_percent: Some(2.0),
            border_vertical_percent: Some(2.0),
            border_color: Some("#ffffff".to_string()),
            last_export_path: None,
            destination_folder: None,
        },
    ]
}

/// Number of keywords in a keyword set, one per Option/Alt+1…9 shortcut.
pub const KEYWORD_SET_SIZE: usize = 9;

/// A named group of nine keyword paths (stored without the `user:` prefix) that the
/// Tagging panel and the Option/Alt+1…9 shortcuts apply; empty slots are empty strings.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeywordSet {
    pub id: String,
    pub name: String,
    pub keywords: Vec<String>,
}

impl KeywordSet {
    fn new(id: &str, name: &str, keywords: &[&str]) -> Self {
        let mut keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
        keywords.resize(KEYWORD_SET_SIZE, String::new());
        Self {
            id: id.to_string(),
            name: name.to_string(),
            keywords,
        }
    }
}

/// The starting keyword sets: the former tagging shortcuts in sets of nine, then examples.
fn default_keyword_sets(tagging_shortcuts: &[String]) -> Vec<KeywordSet> {
    let shortcuts: Vec<&str> = tagging_shortcuts
        .iter()
        .map(|shortcut| shortcut.trim())
        .filter(|shortcut| !shortcut.is_empty())
        .collect();
    let mut sets: Vec<KeywordSet> = shortcuts
        .chunks(KEYWORD_SET_SIZE)
        .enumerate()
        .map(|(index, keywords)| {
            let suffix = if index == 0 {
                String::new()
            } else {
                format!(" {}", index + 1)
            };
            KeywordSet::new(
                &format!("my-keywords{}", suffix.replace(' ', "-")),
                &format!("My Keywords{suffix}"),
                keywords,
            )
        })
        .collect();
    sets.push(KeywordSet::new(
        "outdoor",
        "Outdoor",
        &[
            "landscape",
            "nature",
            "wildlife",
            "mountains",
            "water",
            "sky",
            "sunset",
            "flowers",
            "macro",
        ],
    ));
    sets.push(KeywordSet::new(
        "portrait",
        "Portrait",
        &[
            "portrait", "headshot", "family", "couple", "child", "group", "studio", "outdoor",
            "candid",
        ],
    ));
    sets.push(KeywordSet::new(
        "event",
        "Event",
        &[
            "event",
            "wedding",
            "ceremony",
            "reception",
            "party",
            "concert",
            "speech",
            "guests",
            "details",
        ],
    ));
    sets
}

/// Creates the keyword sets once, from the tagging shortcuts they replace.
fn migrate_keyword_sets(settings: &mut AppSettings) -> bool {
    if settings.keyword_sets.is_some() {
        return false;
    }
    settings.keyword_sets = Some(default_keyword_sets(
        settings.tagging_shortcuts.as_deref().unwrap_or_default(),
    ));
    true
}

pub fn default_tagging_shortcuts_option() -> Option<Vec<String>> {
    Some(vec![
        "portrait".to_string(),
        "landscape".to_string(),
        "architecture".to_string(),
        "travel".to_string(),
        "street".to_string(),
        "family".to_string(),
        "nature".to_string(),
        "food".to_string(),
        "event".to_string(),
    ])
}

pub fn default_adjustment_visibility() -> HashMap<String, bool> {
    let mut map = HashMap::new();
    map.insert("sharpening".to_string(), true);
    map.insert("presence".to_string(), true);
    map.insert("noiseReduction".to_string(), true);
    map.insert("chromaticAberration".to_string(), false);
    map.insert("vignette".to_string(), true);
    map.insert("colorCalibration".to_string(), false);
    map.insert("grain".to_string(), true);
    map
}

pub fn default_open_tree_sections() -> Vec<String> {
    vec!["current".to_string()]
}

const fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub last_root_path: Option<String>,
    #[serde(default)]
    pub root_folders: Vec<String>,
    #[serde(default)]
    pub pinned_folders: Vec<String>,
    pub editor_preview_resolution: Option<u32>,
    #[serde(default)]
    pub thumbnail_resolution: Option<u32>,
    #[serde(default)]
    pub enable_zoom_hifi: Option<bool>,
    #[serde(default)]
    pub use_full_dpi_rendering: Option<bool>,
    #[serde(default)]
    pub high_res_zoom_multiplier: Option<f32>,
    #[serde(default)]
    pub enable_live_previews: Option<bool>,
    #[serde(default)]
    pub live_preview_quality: Option<String>,
    pub sort_criteria: Option<SortCriteria>,
    pub filter_criteria: Option<FilterCriteria>,
    pub theme: Option<String>,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub panel_density: Option<String>,
    pub decorations: Option<bool>,
    #[serde(alias = "comfyuiAddress")]
    pub ai_connector_address: Option<String>,
    pub last_folder_state: Option<LastFolderState>,
    pub ui_visibility: Option<Value>,
    pub enable_ai_tagging: Option<bool>,
    /// Replaced by `keyword_sets`; read only to migrate older settings.
    #[serde(default = "default_tagging_shortcuts_option", skip_serializing)]
    pub tagging_shortcuts: Option<Vec<String>>,
    #[serde(default)]
    pub keyword_sets: Option<Vec<KeywordSet>>,
    #[serde(default)]
    pub active_keyword_set: Option<String>,
    /// The user's colour label sets; the built-in ones are not stored (`color_labels`).
    #[serde(default)]
    pub color_label_sets: Option<Vec<crate::color_labels::LabelSet>>,
    /// The id of the colour label set in use; unset or unknown is the default set.
    #[serde(default)]
    pub active_color_label_set: Option<String>,
    /// The label sets a folder's "other set found" offer no longer suggests (Don't Ask Again).
    #[serde(default)]
    pub ignored_color_label_set_offers: Option<Vec<String>>,
    #[serde(default)]
    pub custom_ai_tags: Option<Vec<String>>,
    #[serde(default)]
    pub ai_tag_count: Option<u32>,
    pub thumbnail_size: Option<String>,
    pub thumbnail_aspect_ratio: Option<String>,
    pub ai_provider: Option<String>,
    /// The way of filling AI edits chosen last (the interface's `InpaintMode`).
    #[serde(default)]
    pub ai_inpaint_mode: Option<String>,
    #[serde(default = "default_true")]
    pub ai_gpu_acceleration: bool,
    #[serde(default = "default_adjustment_visibility")]
    pub adjustment_visibility: HashMap<String, bool>,
    #[serde(default)]
    pub adjustment_layout: AdjustmentLayout,
    #[serde(default = "default_open_tree_sections")]
    pub open_tree_sections: Vec<String>,
    #[serde(default)]
    pub copy_paste_settings: CopyPasteSettings,
    #[serde(default)]
    pub raw_highlight_compression: Option<f32>,
    #[serde(default)]
    pub processing_backend: Option<String>,
    #[serde(default)]
    pub linux_gpu_optimization: Option<bool>,
    #[serde(default)]
    pub linux_gpu_optimization_migrated_v1: Option<bool>,
    #[serde(default)]
    pub library_view_mode: Option<String>,
    /// Whether the Recursive view shows a header per subfolder; absent means on.
    #[serde(default)]
    pub group_recursive_by_folder: Option<bool>,
    /// Starred custom profiles (`custom_profile::ProfileData::id`), listed first in the Profile
    /// browser.
    #[serde(default)]
    pub favorite_profiles: Option<Vec<String>>,
    /// Whether the Profile browser shows a grid of previews (absent: yes) or a list.
    #[serde(default)]
    pub profile_browser_grid: Option<bool>,
    /// Starred presets by id, listed first in Looks → Presets.
    #[serde(default)]
    pub favorite_presets: Option<Vec<String>>,
    /// Whether Looks → Presets shows a grid of previews or a list (absent: list).
    #[serde(default)]
    pub preset_browser_grid: Option<bool>,
    /// Starred LUTs by their path inside `luts/` (`LutEntry::id`), listed first in Looks → LUTs.
    #[serde(default)]
    pub favorite_luts: Option<Vec<String>>,
    /// Whether Looks → LUTs shows a grid of previews (absent: yes) or a list.
    #[serde(default)]
    pub lut_browser_grid: Option<bool>,
    /// The kind Looks shows: `presets`, `profiles` or `luts` (absent: presets).
    #[serde(default)]
    pub looks_kind: Option<String>,
    /// Open state of the Looks browser sections the user has toggled, keyed `kind:section`.
    #[serde(default)]
    pub looks_sections: Option<HashMap<String, bool>>,
    #[serde(default = "default_export_presets")]
    pub export_presets: Vec<ExportPreset>,
    #[serde(default)]
    pub my_lenses: Option<Vec<MyLens>>,
    #[serde(default = "default_true")]
    pub auto_apply_lens_profile: bool,
    #[serde(default)]
    pub enable_folder_image_counts: Option<bool>,
    /// Folder and album photo counts stay shown, not only while the sidebar is hovered.
    #[serde(default)]
    pub always_show_folder_image_counts: Option<bool>,
    /// With several libraries, a launch asks which one to open (`library::known`).
    #[serde(default)]
    pub ask_for_library_at_launch: Option<bool>,
    #[serde(default)]
    pub hide_empty_folders: Option<bool>,
    /// The start screen asks GitHub for the latest release (off: no request is made).
    #[serde(default)]
    pub check_for_updates: Option<bool>,
    #[serde(default)]
    pub display_edit_icon: Option<bool>,
    #[serde(default)]
    pub enable_xmp_sync: Option<bool>,
    #[serde(default)]
    pub create_xmp_if_missing: Option<bool>,
    #[serde(default)]
    pub is_waveform_visible: Option<bool>,
    #[serde(default)]
    pub waveform_height: Option<u32>,
    #[serde(default)]
    pub active_waveform_channel: Option<String>,
    #[serde(default)]
    pub use_wgpu_renderer: Option<bool>,
    #[serde(default)]
    pub canvas_input_mode: Option<String>,
    #[serde(default)]
    pub editor_neutral_grey_bg: Option<bool>,
    #[serde(default)]
    pub zoom_photo_to_pixel_click: Option<bool>,
    #[serde(default)]
    pub zoom_speed_multiplier: Option<f32>,
    #[serde(default)]
    pub keybinds: HashMap<String, Vec<String>>,
    /// Sliders that Speed Edit cycles through; `None` uses the frontend's default list.
    #[serde(default)]
    pub speed_edit_adjustments: Option<Vec<String>>,
    #[serde(default)]
    pub thumbnail_worker_threads: Option<u32>,
    #[serde(default)]
    pub image_cache_size: Option<u32>,
    /// A batch command (Auto Sync, Paste, presets, the AI menu commands) that turns on AI Denoise
    /// or Super Resolution for photos not open in Develop makes their results at once, in the
    /// background (`ai_background`, Plan item 142); off (absent) makes each when it is opened.
    #[serde(default)]
    pub finish_ai_in_background: Option<bool>,
    /// The AI Denoise disk cache's size in GB (absent: `ai_denoise::DEFAULT_CACHE_LIMIT_GB`).
    #[serde(default)]
    pub ai_denoise_cache_gb: Option<u32>,
    /// The Super Resolution disk cache's size in GB (absent: `ai_upscale::DEFAULT_CACHE_LIMIT_GB`).
    #[serde(default)]
    pub ai_upscale_cache_gb: Option<u32>,
    #[serde(default)]
    pub tonemapper_override_enabled: Option<bool>,
    #[serde(default)]
    pub default_raw_tonemapper: Option<String>,
    #[serde(default)]
    pub default_non_raw_tonemapper: Option<String>,
    #[serde(default)]
    pub enable_focus_mode: Option<bool>,
    #[serde(default)]
    pub folder_icons: Option<HashMap<String, String>>,
    #[serde(default)]
    pub raw_preprocessing_color_nr: Option<f32>,
    /// Capture sharpening of RAWs, 0–100 (`capture_sharpening`). It replaced the former
    /// `rawPreprocessingSharpening`, whose value is dropped (owner decision C4, 2026-12-05).
    #[serde(default)]
    pub capture_sharpening: Option<f32>,
    #[serde(default)]
    pub apply_preprocessing_to_non_raws: Option<bool>,
    /// Hot and dead pixel removal while decoding RAWs (`hot_pixels`); read through
    /// `removes_hot_pixels`, on unless turned off (owner, 2026-12-11).
    #[serde(default)]
    pub remove_hot_pixels: Option<bool>,
    #[serde(default)]
    pub exif_overlay: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub folder_tree_sort: Option<FolderTreeSort>,
    #[serde(default)]
    pub library_display_mode: Option<String>,
    /// The metadata filter bar's column fields, left to right; absent gives
    /// the frontend's defaults (Date, Camera, Lens, Focal Length).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_filter_columns: Option<Vec<String>>,
    /// The target album's id (Lightroom Classic's target collection); absent
    /// when none is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_album_id: Option<String>,
    #[serde(default)]
    pub grouping: Option<String>,
    #[serde(default)]
    pub require_matching_exif: Option<bool>,
    #[serde(default)]
    pub group_edited_files: Option<bool>,
    #[serde(default, skip_serializing)] // legacy
    #[allow(dead_code)]
    pub group_associated_files: Option<bool>,
    #[serde(default, skip_serializing)] // legacy
    #[allow(dead_code)]
    pub group_preferred_type: Option<String>,
    #[serde(default)]
    pub always_decode_raw_thumbnails: Option<bool>,
    /// Makes the open folder's missing thumbnails in the background (Plan item 159); on when
    /// unset. The Library sends the folder's photos only while it is on.
    #[serde(default)]
    pub prepare_folder_thumbnails: Option<bool>,
    #[serde(default)]
    pub custom_aspect_ratios: Vec<CustomAspectRatio>,
    #[serde(default)]
    pub bottom_toolbar_visibility: HashMap<String, bool>,
    /// One bottom toolbar layout per view and tool (Plan item 158, `utils/toolbarContexts.ts`).
    #[serde(default)]
    pub context_toolbar: bool,
    /// Each toolbar context's own ticks; a missing tick uses the context's default.
    #[serde(default)]
    pub bottom_toolbar_profiles: HashMap<String, HashMap<String, bool>>,
    /// Toolbar buttons that cannot act on the selection are hidden instead of greyed out.
    #[serde(default)]
    pub toolbar_hides_unavailable: bool,
    #[serde(default)]
    pub image_stacks: Option<Value>,
    #[serde(default = "default_true")]
    pub auto_stack_created_images: bool,
    #[serde(default = "default_true")]
    pub expand_auto_created_stacks: bool,
    /// A pick, reject, rating or label on a collapsed RAW+JPEG/HEIF pair reaches every file of
    /// it (Plan item 157, `utils/pairs.ts`).
    #[serde(default = "default_true")]
    pub pair_acts_on_both: bool,
    /// Which photo tops a stack the stacking dialogs make (`StackTopRule` in the frontend).
    #[serde(default)]
    pub stack_top_rule: Option<String>,
    #[serde(default)]
    pub skip_splash_screen: bool,
    #[serde(default)]
    pub export_file_suffix_enabled: bool,
    #[serde(default)]
    pub export_file_suffix: String,
    #[serde(default)]
    pub copy_name_suffix_enabled: bool,
    #[serde(default)]
    pub copy_name_suffix: String,
    #[serde(default)]
    pub tone_curve_presets: Vec<Value>,
    /// Named Orbit Blend Pad setups (`BlendPadPreset` in `utils/blendPad.ts`), cleaned there.
    #[serde(default)]
    pub blend_pad_presets: Vec<Value>,
    /// Named Zone Color Grading looks (`ZoneTintPreset` in `utils/zoneTint.ts`), cleaned
    /// there. `None` until first changed, so the panel offers its starter presets; an empty
    /// list means every preset was deleted.
    #[serde(default)]
    pub zone_tint_presets: Option<Vec<Value>>,
    /// Named Library filters (`LibraryFilterPreset` in `utils/libraryFilterPresets.ts`), cleaned
    /// there. `None` until first changed, so the Library offers its default presets; an empty
    /// list means every preset was deleted.
    #[serde(default)]
    pub library_filter_presets: Option<Vec<Value>>,
    /// Whether Zone Color Grading shows its Advanced controls (a view switch for every photo).
    #[serde(default)]
    pub zone_tint_advanced: bool,
    /// Named file-name templates shared by rename, export and import (`FilenameTemplate` in
    /// `utils/filenameTemplates.ts`), cleaned there. `None` until first changed, so the
    /// starter templates are offered; an empty list means every template was deleted.
    #[serde(default)]
    pub filename_templates: Option<Vec<Value>>,
    /// The Custom Texts (`{text}`, `{text2}`, `{text3}`) last used in rename, export or
    /// import, offered when no saved template brings its own. Also read from the single
    /// text that `1.76.3` (`renameCustomText`) and `1.77.0` (`filenameCustomText`) kept.
    #[serde(
        default,
        alias = "filenameCustomText",
        alias = "renameCustomText",
        deserialize_with = "text_or_texts"
    )]
    pub filename_custom_texts: Vec<String>,
    /// The Import dialog's last choices (`LastImportSettings` in
    /// `components/modals/ImportSettingsModal.tsx`), cleaned there.
    #[serde(default)]
    pub last_import_settings: Option<Value>,
    /// Photo Merge's last saved options per kind (`MergeSettingsByKind` in
    /// `utils/photoMerge.ts`, Plan item 108) and Create Stack, cleaned there.
    #[serde(default)]
    pub last_merge_settings: Option<Value>,
    /// Named Import Presets (`ImportPreset` in `utils/importPresets.ts`), cleaned there.
    #[serde(default)]
    pub import_presets: Vec<Value>,
    /// Named metadata presets (`MetadataPreset` in `utils/metadataPresets.ts`, Plan item 148),
    /// cleaned there; applied in the Metadata panel and picked in Import.
    #[serde(default)]
    pub metadata_presets: Vec<Value>,
    /// Named Find Duplicates presets (`DuplicateFinderPreset` in `utils/duplicateOptions.ts`,
    /// Plan item 151), cleaned there.
    #[serde(default)]
    pub duplicate_finder_presets: Vec<Value>,
    /// The keywords Find Duplicates may add to the photos not kept and to those kept
    /// (`DUPLICATE_MARK_KEYWORDS` in `utils/duplicateOptions.ts` when absent).
    #[serde(default)]
    pub duplicate_keyword: Option<String>,
    #[serde(default)]
    pub keeper_keyword: Option<String>,
    /// Whether picking an Import Preset clears the dialog's fields the preset leaves empty
    /// (else they keep what the dialog holds); absent means on.
    #[serde(default)]
    pub import_preset_clears_empty: Option<bool>,
    /// Whether connecting a memory card or camera drive opens the Import dialog; absent means on.
    #[serde(default)]
    pub import_on_card_connect: Option<bool>,
    /// Whether the Adjustments panel shows the Favorites instead of every section.
    #[serde(default)]
    pub show_favorite_adjustments: bool,
    /// Remembered layout of this computer's window (panel widths, filmstrip height, …),
    /// owned and cleaned by `utils/uiState.ts`; kept apart from presets and other content.
    #[serde(default)]
    pub ui_state: serde_json::Map<String, Value>,
    /// Read only to move into `ui_state` (`migrate_ui_state`); no longer written.
    #[serde(default, skip_serializing)]
    pub left_panel_width: Option<u32>,
    /// Read only to move into `ui_state` (`migrate_ui_state`); no longer written.
    #[serde(default, skip_serializing)]
    pub right_panel_width: Option<u32>,
    #[serde(default)]
    pub catalog_directory: Option<String>,
    /// The chosen AI models folder (`models_location.rs`); `None` uses the default.
    #[serde(default)]
    pub models_directory: Option<String>,
    /// Whether Back Up Settings includes the library catalog; absent means on.
    #[serde(default)]
    pub backup_include_catalog: Option<bool>,
    #[serde(default)]
    pub lights_out_dim_level: Option<u8>,
    #[serde(default)]
    pub lights_out_screen_color: Option<String>,
    #[serde(default)]
    pub lights_out_border_width: Option<u8>,
    #[serde(default)]
    pub lights_out_border_color: Option<String>,
    /// Whether full Lights Out writes the photo's file name under it in Develop; absent means off.
    #[serde(default)]
    pub lights_out_show_file_name: Option<bool>,
    /// The colour View → Show Focus Point draws the AF area in (`FocusPointColor` in the
    /// frontend); `None` is white.
    #[serde(default)]
    pub focus_point_color: Option<String>,
    #[serde(default)]
    pub external_editors: Vec<ExternalEditor>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalEditor {
    pub id: String,
    pub name: String,
    pub path: String,
    /// The copy to render for this editor; `None` asks each time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<ExternalEditFormat>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExternalEditFormat {
    Tiff,
    Jpeg,
}

/// Productivity tools a new install hides from the bottom toolbar (Plan item 106, owner 2026-12-10);
/// they stay in the menus and in Customize toolbar. Settings saved before keep their own visibility:
/// a file without `bottomToolbarVisibility` reads it as empty (every item shown), not as this default.
const HIDDEN_BY_DEFAULT_TOOLBAR_ITEMS: &[&str] = &[
    "autoStraighten",
    "convertNegative",
    PHOTO_MERGE_TOOLBAR_ITEM,
    "frameImage",
];

/// The toolbar's one Photo Merge button and the Panorama and HDR buttons it replaced (Plan item
/// 108, step 4).
const PHOTO_MERGE_TOOLBAR_ITEM: &str = "photoMerge";
const OLD_MERGE_TOOLBAR_ITEMS: [&str; 2] = ["stitchPanorama", "mergeHdr"];

impl AppSettings {
    /// Whether RAW decoding removes hot and dead pixels (`remove_hot_pixels`, on when unset).
    pub fn removes_hot_pixels(&self) -> bool {
        self.remove_hot_pixels.unwrap_or(true)
    }

    /// The long side of Library thumbnails in pixels (`thumbnail_resolution`, 720 when unset).
    pub fn thumbnail_resolution(&self) -> u32 {
        self.thumbnail_resolution.unwrap_or(720)
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            last_root_path: None,
            root_folders: Vec::new(),
            pinned_folders: Vec::new(),
            thumbnail_resolution: Some(720),
            #[cfg(target_os = "android")]
            editor_preview_resolution: Some(1280),
            #[cfg(not(target_os = "android"))]
            editor_preview_resolution: Some(1920),
            enable_zoom_hifi: Some(true),
            use_full_dpi_rendering: Some(false),
            enable_live_previews: Some(true),
            live_preview_quality: Some("high".to_string()),
            sort_criteria: None,
            filter_criteria: None,
            // New installs only: existing settings keep the theme they saved (Plan item 106).
            theme: Some("graphite".to_string()),
            font_family: None,
            panel_density: None,
            decorations: Some(false),
            ai_connector_address: None,
            last_folder_state: None,
            ui_visibility: None,
            enable_ai_tagging: Some(false),
            tagging_shortcuts: default_tagging_shortcuts_option(),
            keyword_sets: None,
            active_keyword_set: None,
            color_label_sets: None,
            active_color_label_set: None,
            ignored_color_label_set_offers: None,
            custom_ai_tags: Some(Vec::new()),
            ai_tag_count: Some(10),
            #[cfg(target_os = "android")]
            thumbnail_size: Some("small".to_string()),
            #[cfg(not(target_os = "android"))]
            thumbnail_size: Some("medium".to_string()),
            thumbnail_aspect_ratio: Some("cover".to_string()),
            ai_provider: Some("cpu".to_string()),
            ai_inpaint_mode: None,
            ai_gpu_acceleration: true,
            adjustment_visibility: default_adjustment_visibility(),
            adjustment_layout: AdjustmentLayout::default(),
            open_tree_sections: default_open_tree_sections(),
            copy_paste_settings: CopyPasteSettings::default(),
            raw_highlight_compression: Some(2.5),
            processing_backend: Some("auto".to_string()),
            linux_gpu_optimization: Some(false),
            linux_gpu_optimization_migrated_v1: Some(true),
            library_view_mode: Some("flat".to_string()),
            group_recursive_by_folder: Some(true),
            favorite_profiles: None,
            profile_browser_grid: None,
            favorite_presets: None,
            preset_browser_grid: None,
            favorite_luts: None,
            lut_browser_grid: None,
            looks_kind: None,
            looks_sections: None,
            export_presets: default_export_presets(),
            my_lenses: Some(Vec::new()),
            auto_apply_lens_profile: true,
            #[cfg(target_os = "android")]
            high_res_zoom_multiplier: Some(0.75),
            #[cfg(not(target_os = "android"))]
            high_res_zoom_multiplier: Some(1.0),
            enable_folder_image_counts: Some(false),
            always_show_folder_image_counts: Some(false),
            ask_for_library_at_launch: Some(false),
            hide_empty_folders: Some(false),
            check_for_updates: Some(true),
            display_edit_icon: Some(true),
            enable_xmp_sync: Some(true),
            create_xmp_if_missing: Some(false),
            is_waveform_visible: Some(false),
            waveform_height: Some(220),
            active_waveform_channel: Some("luma".to_string()),
            #[cfg(any(target_os = "linux", target_os = "android"))]
            use_wgpu_renderer: Some(false),
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            use_wgpu_renderer: Some(true),
            canvas_input_mode: Some("mouse".to_string()),
            editor_neutral_grey_bg: Some(false),
            zoom_photo_to_pixel_click: Some(false),
            zoom_speed_multiplier: Some(1.0),
            keybinds: HashMap::new(),
            speed_edit_adjustments: None,
            #[cfg(target_os = "android")]
            thumbnail_worker_threads: Some(2),
            #[cfg(not(target_os = "android"))]
            thumbnail_worker_threads: Some(4),
            #[cfg(target_os = "android")]
            image_cache_size: Some(2),
            #[cfg(not(target_os = "android"))]
            image_cache_size: Some(5),
            finish_ai_in_background: Some(false),
            ai_denoise_cache_gb: None,
            ai_upscale_cache_gb: None,
            tonemapper_override_enabled: Some(false),
            default_raw_tonemapper: Some(
                crate::tone_mapping::default_tone_mapper(true).to_string(),
            ),
            default_non_raw_tonemapper: Some(
                crate::tone_mapping::default_tone_mapper(false).to_string(),
            ),
            enable_focus_mode: Some(false),
            folder_icons: Some(HashMap::new()),
            raw_preprocessing_color_nr: Some(0.5),
            capture_sharpening: Some(crate::capture_sharpening::DEFAULT_AMOUNT),
            apply_preprocessing_to_non_raws: Some(false),
            remove_hot_pixels: Some(true),
            exif_overlay: Some("off".to_string()),
            language: Some("en".to_string()),
            folder_tree_sort: Some(FolderTreeSort::default()),
            library_display_mode: Some("grid".to_string()),
            library_filter_columns: None,
            target_album_id: None,
            grouping: Some("off".to_string()),
            require_matching_exif: Some(false),
            group_edited_files: Some(true),
            group_associated_files: Some(false),
            group_preferred_type: Some("raw".to_string()),
            always_decode_raw_thumbnails: Some(false),
            prepare_folder_thumbnails: None,
            custom_aspect_ratios: Vec::new(),
            bottom_toolbar_visibility: HIDDEN_BY_DEFAULT_TOOLBAR_ITEMS
                .iter()
                .map(|id| (id.to_string(), false))
                .collect(),
            context_toolbar: false,
            bottom_toolbar_profiles: HashMap::new(),
            toolbar_hides_unavailable: false,
            image_stacks: None,
            auto_stack_created_images: true,
            expand_auto_created_stacks: true,
            pair_acts_on_both: true,
            stack_top_rule: None,
            skip_splash_screen: false,
            export_file_suffix_enabled: false,
            export_file_suffix: String::new(),
            copy_name_suffix_enabled: false,
            copy_name_suffix: String::new(),
            tone_curve_presets: Vec::new(),
            blend_pad_presets: Vec::new(),
            zone_tint_presets: None,
            library_filter_presets: None,
            zone_tint_advanced: false,
            filename_templates: None,
            filename_custom_texts: Vec::new(),
            last_import_settings: None,
            last_merge_settings: None,
            import_presets: Vec::new(),
            metadata_presets: Vec::new(),
            duplicate_finder_presets: Vec::new(),
            duplicate_keyword: None,
            keeper_keyword: None,
            import_preset_clears_empty: None,
            import_on_card_connect: None,
            show_favorite_adjustments: false,
            ui_state: serde_json::Map::new(),
            left_panel_width: None,
            right_panel_width: None,
            catalog_directory: None,
            models_directory: None,
            backup_include_catalog: None,
            lights_out_dim_level: None,
            lights_out_screen_color: None,
            lights_out_border_width: None,
            lights_out_border_color: None,
            lights_out_show_file_name: None,
            focus_point_color: None,
            external_editors: Vec::new(),
        }
    }
}

/// The app-wide settings, in the data folder; the open library's are in its `library.json`.
pub const SETTINGS_FILE: &str = "settings.json";

pub fn get_settings_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let settings_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?;

    if !settings_dir.exists() {
        fs::create_dir_all(&settings_dir).map_err(|e| e.to_string())?;
    }

    Ok(settings_dir.join(SETTINGS_FILE))
}

/// The current settings, app-wide and the open library's, without copying them. They are read
/// from disk and migrated once, then served from memory; `save_settings` replaces them. A
/// failed read stays failed until the app ends: the frontend then shows stand-in settings,
/// which must not be saved over the real ones.
pub fn settings_snapshot(app_handle: &AppHandle) -> Result<Arc<AppSettings>, String> {
    let Some(state) = app_handle.try_state::<AppState>() else {
        return read_settings_from_disk(app_handle).map(Arc::new);
    };
    // Held while reading, so concurrent first readers do not migrate the file twice.
    let mut cached = state.settings.lock().unwrap();
    cached
        .get_or_insert_with(|| read_settings_from_disk(app_handle).map(Arc::new))
        .clone()
}

#[tauri::command]
pub fn load_settings(app_handle: AppHandle) -> Result<AppSettings, String> {
    settings_snapshot(&app_handle).map(|settings| (*settings).clone())
}

/// Reads saved settings without losing the readable ones: a setting that does not fit its type
/// (one written by another version, say) falls back to its default on its own.
fn settings_from_json(value: Value) -> AppSettings {
    if let Ok(settings) = AppSettings::deserialize(&value) {
        return settings;
    }
    let (Value::Object(saved), Ok(Value::Object(mut merged))) =
        (value, serde_json::to_value(AppSettings::default()))
    else {
        return AppSettings::default();
    };
    for (key, entry) in saved {
        let fallback = merged.insert(key.clone(), entry);
        if AppSettings::deserialize(&Value::Object(merged.clone())).is_err() {
            log::warn!("Ignoring the unreadable setting {key}");
            match fallback {
                Some(fallback) => merged.insert(key, fallback),
                None => merged.remove(&key),
            };
        }
    }
    AppSettings::deserialize(&Value::Object(merged)).unwrap_or_default()
}

fn read_settings_from_disk(app_handle: &AppHandle) -> Result<AppSettings, String> {
    let path = get_settings_path(app_handle)?;
    // First: the first launch with libraries takes the library's settings from the file.
    let library = crate::library::current(app_handle)?;
    let default_settings =
        || serde_json::to_value(AppSettings::default()).map_err(|error| error.to_string());

    let app_settings = if path.exists() {
        let content = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        match crate::library::parse_json(&content) {
            Ok(value @ Value::Object(_)) => value,
            Ok(_) => default_settings()?,
            Err(error) => {
                // Defaults are written over the file below, so keep the unreadable one.
                let broken = path.with_extension("json.broken");
                log::error!(
                    "{} is not valid JSON ({error}); starting with default settings and keeping it as {}",
                    path.display(),
                    broken.display()
                );
                if let Err(error) = fs::copy(&path, &broken) {
                    log::error!("Could not keep {}: {error}", broken.display());
                }
                default_settings()?
            }
        }
    } else {
        default_settings()?
    };

    let mut settings = settings_from_json(library.with_library_settings(app_settings)?);
    if migrate_settings(&mut settings) {
        let _ = library.save_settings(&settings, &path);
    }

    Ok(settings)
}

/// Copy-and-paste keys added to an existing group: `(new key, its group's key)`. A new key is
/// pasted exactly when its group's key already is, so the group keeps pasting as a whole.
const COPY_PASTE_COMPANION_KEYS: &[(&str, &str)] = &[
    ("lensCorrectionVersion", "lensCorrectionMode"),
    ("dehazeVersion", "dehaze"),
    ("whiteBalanceVersion", "temperature"),
    ("whiteBalanceMode", "temperature"),
    ("whiteBalanceTemperature", "temperature"),
    ("whiteBalanceTint", "temperature"),
];

/// Brings settings written by an older version up to date; true when anything changed.
/// Idempotent, so it also normalizes every saved document.
fn migrate_settings(settings: &mut AppSettings) -> bool {
    let all_current_keys = all_available_adjustments();
    let default_included = default_included_adjustments();
    let mut settings_modified = false;

    if settings.root_folders.is_empty()
        && let Some(last) = &settings.last_root_path
    {
        settings.root_folders.push(last.clone());
        settings_modified = true;
    }

    #[cfg(target_os = "linux")]
    if !settings.linux_gpu_optimization_migrated_v1.unwrap_or(false) {
        if settings.linux_gpu_optimization == Some(true) {
            settings.linux_gpu_optimization = Some(false);
        }
        settings.linux_gpu_optimization_migrated_v1 = Some(true);
        settings_modified = true;
    }

    let is_first_migration = settings.copy_paste_settings.known_adjustments.is_empty();

    if is_first_migration {
        settings.copy_paste_settings.included_adjustments = default_included;
        settings.copy_paste_settings.known_adjustments = all_current_keys.clone();
        settings_modified = true;
    } else {
        let new_features: Vec<String> = all_current_keys
            .difference(&settings.copy_paste_settings.known_adjustments)
            .cloned()
            .collect();

        if !new_features.is_empty() {
            for feature in new_features {
                let group_key = COPY_PASTE_COMPANION_KEYS
                    .iter()
                    .find(|(key, _)| *key == feature)
                    .map(|(_, of)| *of);
                let is_included = match group_key {
                    Some(of) => settings
                        .copy_paste_settings
                        .included_adjustments
                        .contains(of),
                    None => default_included.contains(&feature),
                };
                if is_included {
                    settings
                        .copy_paste_settings
                        .included_adjustments
                        .insert(feature.clone());
                }
                settings
                    .copy_paste_settings
                    .known_adjustments
                    .insert(feature);
            }
            settings_modified = true;
        }
    }

    settings_modified |= migrate_keyword_sets(settings);
    settings_modified |= migrate_adjustment_layout(&mut settings.adjustment_layout);
    settings_modified |= migrate_ui_state(settings);
    settings_modified |= migrate_import_metadata(settings);
    settings_modified |= migrate_merge_toolbar_buttons(settings);

    settings_modified
}

/// Carries the ticks of the old Panorama and HDR toolbar buttons over to Photo Merge, in the
/// shared layout and in each context's: it shows where either of them did. A button without a
/// tick of its own followed the shared layout, and there it was shown.
fn migrate_merge_toolbar_buttons(settings: &mut AppSettings) -> bool {
    let shared = settings.bottom_toolbar_visibility.clone();
    let was_shown_in_shared = |id: &str| shared.get(id).copied().unwrap_or(true);
    let mut modified = false;
    for layout in std::iter::once(&mut settings.bottom_toolbar_visibility)
        .chain(settings.bottom_toolbar_profiles.values_mut())
    {
        let ticks = OLD_MERGE_TOOLBAR_ITEMS.map(|id| (id, layout.remove(id)));
        if ticks.iter().all(|(_, tick)| tick.is_none()) {
            continue;
        }
        let is_shown = ticks
            .iter()
            .any(|(id, tick)| tick.unwrap_or_else(|| was_shown_in_shared(id)));
        layout
            .entry(PHOTO_MERGE_TOOLBAR_ITEM.to_string())
            .or_insert(is_shown);
        modified = true;
    }
    modified
}

/// Moves the Import dialog's Author and Copyright, in its last choices and in every Import
/// Preset, into metadata presets (Plan item 148, decision 3): each different pair becomes one
/// preset, which the dialog or the Import Preset then picks.
fn migrate_import_metadata(settings: &mut AppSettings) -> bool {
    let mut modified = false;
    if let Some(Value::Object(last)) = settings.last_import_settings.as_mut() {
        modified |= move_import_author(last, &mut settings.metadata_presets);
    }
    for preset in &mut settings.import_presets {
        if let Value::Object(preset) = preset {
            modified |= move_import_author(preset, &mut settings.metadata_presets);
        }
    }
    modified
}

/// Replaces `creator` and `copyright` in `fields` with the id of the metadata preset holding
/// them (none when both are empty); false when `fields` had neither.
fn move_import_author(
    fields: &mut serde_json::Map<String, Value>,
    metadata_presets: &mut Vec<Value>,
) -> bool {
    if !fields.contains_key("creator") && !fields.contains_key("copyright") {
        return false;
    }
    let mut take = |key: &str| {
        fields
            .remove(key)
            .and_then(|value| value.as_str().map(|text| text.trim().to_string()))
            .unwrap_or_default()
    };
    let creator = take("creator");
    let copyright = take("copyright");
    if !creator.is_empty() || !copyright.is_empty() {
        let id = metadata_preset_for(metadata_presets, &creator, &copyright);
        fields.insert("metadataPresetId".to_string(), Value::from(id));
    }
    true
}

/// The id of the metadata preset holding exactly this creator and copyright, added when none
/// does: named after the creator (else the copyright), with " 2", " 3"… when that name is taken.
fn metadata_preset_for(presets: &mut Vec<Value>, creator: &str, copyright: &str) -> String {
    let mut fields = serde_json::Map::new();
    let mut groups = Vec::new();
    if !creator.is_empty() {
        fields.insert("Artist".to_string(), Value::from(creator));
        groups.push("contact");
    }
    if !copyright.is_empty() {
        fields.insert("Copyright".to_string(), Value::from(copyright));
        groups.push("copyright");
    }
    let fields = Value::Object(fields);
    if let Some(id) = presets
        .iter()
        .find(|preset| preset.get("fields") == Some(&fields))
        .and_then(|preset| preset.get("id"))
        .and_then(Value::as_str)
    {
        return id.to_string();
    }

    let base = if creator.is_empty() {
        copyright
    } else {
        creator
    };
    let is_taken = |name: &str| {
        presets.iter().any(|preset| {
            preset
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|taken| taken.trim().to_lowercase() == name.to_lowercase())
        })
    };
    let mut name = base.to_string();
    for suffix in 2.. {
        if !is_taken(&name) {
            break;
        }
        name = format!("{base} {suffix}");
    }
    let id = uuid::Uuid::new_v4().to_string();
    presets.push(serde_json::json!({
        "id": id,
        "name": name,
        "groups": groups,
        "fields": fields,
    }));
    id
}

/// Moves the panel widths saved before `ui_state` existed into it; a value already in
/// `ui_state` wins.
fn migrate_ui_state(settings: &mut AppSettings) -> bool {
    let mut modified = false;
    for (key, width) in [
        ("leftPanelWidth", settings.left_panel_width.take()),
        ("rightPanelWidth", settings.right_panel_width.take()),
    ] {
        if let Some(width) = width {
            settings
                .ui_state
                .entry(key)
                .or_insert_with(|| Value::from(width));
            modified = true;
        }
    }
    modified
}

/// Gives the modules that keep a setting outside `AppState` their values: the AI Denoise and
/// Super Resolution cache sizes of Settings → Storage and the colour label sets.
pub fn apply_module_settings(settings: &AppSettings) {
    crate::ai_denoise::set_cache_limit_gb(settings.ai_denoise_cache_gb);
    crate::ai_upscale::set_cache_limit_gb(settings.ai_upscale_cache_gb);
    crate::color_labels::apply_settings(settings);
}

#[tauri::command]
pub fn save_settings(mut settings: AppSettings, app_handle: AppHandle) -> Result<(), String> {
    // Settings that could not be read are never written over.
    let previous = settings_snapshot(&app_handle)?;
    // Saved settings used to be migrated by the next read from disk; the cache skips that read.
    migrate_settings(&mut settings);
    crate::library::current(&app_handle)?
        .save_settings(&settings, &get_settings_path(&app_handle)?)?;

    let state = app_handle.state::<AppState>();
    let cache_size = settings.image_cache_size.unwrap_or(5) as usize;
    state
        .decoded_image_cache
        .lock()
        .unwrap()
        .set_capacity(cache_size);

    if previous.ai_gpu_acceleration != settings.ai_gpu_acceleration {
        crate::ai_processing::reset_ai_sessions(&state.ai_state);
    }
    apply_module_settings(&settings);
    let settings = Arc::new(settings);
    *state.settings.lock().unwrap() = Some(Ok(Arc::clone(&settings)));
    // After the new settings are in place, so the thumbnails asked for again use them.
    crate::file_management::invalidate_thumbnails_for_settings(&previous, &settings, &app_handle);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        AppSettings, HIDDEN_BY_DEFAULT_TOOLBAR_ITEMS, KEYWORD_SET_SIZE, migrate_import_metadata,
        migrate_keyword_sets, migrate_settings, settings_from_json,
    };
    use serde_json::json;

    /// Plan item 148: Import's Author and Copyright move into metadata presets once; the same
    /// pair shares one preset, a clashing name gets a number, empty ones just go.
    #[test]
    fn import_author_and_copyright_move_into_metadata_presets() {
        let mut settings = AppSettings {
            last_import_settings: Some(json!({
                "destination": "/photos",
                "creator": " Ann ",
                "copyright": "© Ann",
            })),
            import_presets: vec![
                json!({ "id": "a", "name": "Same", "creator": "Ann", "copyright": "© Ann" }),
                json!({ "id": "b", "name": "Other", "creator": "Ann", "copyright": "" }),
                json!({ "id": "c", "name": "None", "creator": "", "copyright": "" }),
            ],
            ..AppSettings::default()
        };

        assert!(migrate_import_metadata(&mut settings));
        let presets = &settings.metadata_presets;
        assert_eq!(presets.len(), 2);
        assert_eq!(presets[0]["name"], "Ann");
        assert_eq!(presets[0]["groups"], json!(["contact", "copyright"]));
        assert_eq!(
            presets[0]["fields"],
            json!({ "Artist": "Ann", "Copyright": "© Ann" })
        );
        assert_eq!(presets[1]["name"], "Ann 2");
        assert_eq!(presets[1]["fields"], json!({ "Artist": "Ann" }));

        let last = settings.last_import_settings.as_ref().unwrap();
        assert_eq!(last["metadataPresetId"], presets[0]["id"]);
        assert_eq!(last["destination"], "/photos");
        assert!(last.get("creator").is_none());
        assert_eq!(
            settings.import_presets[0]["metadataPresetId"],
            presets[0]["id"]
        );
        assert_eq!(
            settings.import_presets[1]["metadataPresetId"],
            presets[1]["id"]
        );
        assert_eq!(
            settings.import_presets[2],
            json!({ "id": "c", "name": "None" })
        );

        assert!(!migrate_import_metadata(&mut settings));
        assert_eq!(settings.metadata_presets.len(), 2);
    }

    /// One setting of the wrong type falls back to its default; every other setting is kept.
    #[test]
    fn an_unreadable_setting_does_not_reset_the_others() {
        let defaults = AppSettings::default();
        let settings = settings_from_json(json!({
            "rootFolders": ["/photos", "/archive"],
            "theme": 42,
            "skipSplashScreen": true,
            "unknownFutureSetting": { "a": 1 },
        }));

        assert_eq!(settings.root_folders, vec!["/photos", "/archive"]);
        assert!(settings.skip_splash_screen);
        assert_eq!(settings.theme, defaults.theme);
    }

    #[test]
    fn settings_that_are_not_an_object_give_the_defaults() {
        let defaults = AppSettings::default();
        let settings = settings_from_json(json!(["not", "settings"]));
        assert_eq!(settings.theme, defaults.theme);
        assert_eq!(settings.export_presets.len(), defaults.export_presets.len());
        assert!(settings.root_folders.is_empty());
    }

    #[test]
    fn migrated_settings_stay_unchanged_when_migrated_again() {
        let mut settings: AppSettings = serde_json::from_value(json!({
            "lastRootPath": "/photos",
            "taggingShortcuts": ["a", "b"],
        }))
        .unwrap();

        assert!(migrate_settings(&mut settings));
        let migrated = serde_json::to_value(&settings).unwrap();
        assert!(!migrate_settings(&mut settings));
        assert_eq!(serde_json::to_value(&settings).unwrap(), migrated);
        assert_eq!(settings.root_folders, vec!["/photos".to_string()]);
    }

    /// Panel widths saved before `uiState` move into it once, a value already there wins,
    /// and the old fields are no longer written.
    #[test]
    fn old_panel_widths_move_into_the_ui_state() {
        let mut settings: AppSettings = serde_json::from_value(json!({
            "leftPanelWidth": 310,
            "rightPanelWidth": 420,
            "uiState": { "rightPanelWidth": 360, "filmstripHeight": 200 },
        }))
        .unwrap();

        assert!(migrate_settings(&mut settings));
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(
            saved["uiState"],
            json!({ "leftPanelWidth": 310, "rightPanelWidth": 360, "filmstripHeight": 200 })
        );
        assert!(saved.get("leftPanelWidth").is_none());
        assert!(saved.get("rightPanelWidth").is_none());
        assert!(!migrate_settings(&mut settings));
    }

    /// A new install starts with the smaller Productivity set; saved settings without the field
    /// keep every toolbar item shown.
    #[test]
    fn only_new_installs_hide_productivity_tools() {
        let fresh = AppSettings::default();
        for id in HIDDEN_BY_DEFAULT_TOOLBAR_ITEMS {
            assert_eq!(fresh.bottom_toolbar_visibility.get(*id), Some(&false));
        }
        assert_eq!(
            fresh.bottom_toolbar_visibility.len(),
            HIDDEN_BY_DEFAULT_TOOLBAR_ITEMS.len()
        );

        let saved: AppSettings = serde_json::from_value(json!({})).unwrap();
        assert!(saved.bottom_toolbar_visibility.is_empty());
    }

    /// The Photo Merge button shows wherever the Panorama or the HDR button did.
    #[test]
    fn the_photo_merge_button_takes_over_the_old_merge_buttons() {
        let migrated = |shared: serde_json::Value, develop: serde_json::Value| {
            let mut settings: AppSettings = serde_json::from_value(json!({
                "bottomToolbarVisibility": shared,
                "bottomToolbarProfiles": { "develop": develop },
            }))
            .unwrap();
            migrate_settings(&mut settings);
            assert!(!migrate_settings(&mut settings));
            json!([
                settings.bottom_toolbar_visibility,
                settings.bottom_toolbar_profiles["develop"],
            ])
        };

        // Without a tick nothing is written: the button stays shown.
        assert_eq!(migrated(json!({}), json!({})), json!([{}, {}]));
        assert_eq!(
            migrated(
                json!({ "stitchPanorama": false, "mergeHdr": false, "rating": true }),
                json!({ "mergeHdr": true }),
            ),
            json!([{ "photoMerge": false, "rating": true }, { "photoMerge": true }])
        );
        // The other button had no tick, so it was shown, or followed the shared layout.
        assert_eq!(
            migrated(json!({ "mergeHdr": false }), json!({ "mergeHdr": false })),
            json!([{ "photoMerge": true }, { "photoMerge": true }])
        );
        assert_eq!(
            migrated(
                json!({ "stitchPanorama": false, "mergeHdr": true }),
                json!({ "mergeHdr": false }),
            ),
            json!([{ "photoMerge": true }, { "photoMerge": false }])
        );
    }

    /// Settings saved before `lensCorrectionVersion` existed paste it exactly when they paste
    /// the lens mode, so lens corrections keep pasting as a whole.
    #[test]
    fn the_lens_version_pastes_with_the_lens_mode() {
        for pastes_lens in [true, false] {
            let mut settings = AppSettings::default();
            let copy_paste = &mut settings.copy_paste_settings;
            copy_paste.known_adjustments.remove("lensCorrectionVersion");
            copy_paste
                .included_adjustments
                .remove("lensCorrectionVersion");
            if pastes_lens {
                copy_paste
                    .included_adjustments
                    .insert("lensCorrectionMode".to_string());
            }
            migrate_settings(&mut settings);
            let copy_paste = &settings.copy_paste_settings;
            assert!(
                copy_paste
                    .known_adjustments
                    .contains("lensCorrectionVersion")
            );
            assert_eq!(
                copy_paste
                    .included_adjustments
                    .contains("lensCorrectionVersion"),
                pastes_lens
            );
        }
    }

    /// Settings saved before white balance in Kelvin paste its keys exactly when they paste
    /// Temperature, so White Balance stays one tick (Plan item 139 decision 10).
    #[test]
    fn kelvin_white_balance_pastes_with_temperature() {
        let kelvin_keys = [
            "whiteBalanceVersion",
            "whiteBalanceMode",
            "whiteBalanceTemperature",
            "whiteBalanceTint",
        ];
        for pastes_white_balance in [true, false] {
            let mut settings = AppSettings::default();
            let copy_paste = &mut settings.copy_paste_settings;
            for key in kelvin_keys {
                copy_paste.known_adjustments.remove(key);
                copy_paste.included_adjustments.remove(key);
            }
            if !pastes_white_balance {
                copy_paste.included_adjustments.remove("temperature");
            }
            migrate_settings(&mut settings);
            let copy_paste = &settings.copy_paste_settings;
            for key in kelvin_keys {
                assert!(copy_paste.known_adjustments.contains(key));
                assert_eq!(
                    copy_paste.included_adjustments.contains(key),
                    pastes_white_balance,
                    "{key}"
                );
            }
        }
    }

    /// Settings saved before `dehazeVersion` existed paste it exactly when they paste Dehaze, so
    /// a pasted Dehaze looks as it did (Plan item 161 decision 18).
    #[test]
    fn the_dehaze_version_pastes_with_dehaze() {
        for pastes_dehaze in [true, false] {
            let mut settings = AppSettings::default();
            let copy_paste = &mut settings.copy_paste_settings;
            copy_paste.known_adjustments.remove("dehazeVersion");
            copy_paste.included_adjustments.remove("dehazeVersion");
            if !pastes_dehaze {
                copy_paste.included_adjustments.remove("dehaze");
            }
            migrate_settings(&mut settings);
            let copy_paste = &settings.copy_paste_settings;
            assert!(copy_paste.known_adjustments.contains("dehazeVersion"));
            assert_eq!(
                copy_paste.included_adjustments.contains("dehazeVersion"),
                pastes_dehaze
            );
        }
    }

    #[test]
    fn tagging_shortcuts_become_keyword_sets_once() {
        let shortcuts: Vec<String> = (1..=11).map(|n| format!("keyword {n}")).collect();
        let mut settings: AppSettings =
            serde_json::from_value(json!({ "taggingShortcuts": shortcuts })).unwrap();

        assert!(migrate_keyword_sets(&mut settings));
        let sets = settings.keyword_sets.clone().unwrap();
        let names: Vec<&str> = sets.iter().map(|set| set.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "My Keywords",
                "My Keywords 2",
                "Outdoor",
                "Portrait",
                "Event"
            ]
        );
        assert!(
            sets.iter()
                .all(|set| set.keywords.len() == KEYWORD_SET_SIZE)
        );
        assert_eq!(sets[0].keywords[8], "keyword 9");
        assert_eq!(sets[1].id, "my-keywords-2");
        assert_eq!(sets[1].keywords[..3], ["keyword 10", "keyword 11", ""]);
        assert!(!migrate_keyword_sets(&mut settings));

        let serialized = serde_json::to_value(&settings).unwrap();
        assert!(serialized.get("taggingShortcuts").is_none());
        let restored: AppSettings = serde_json::from_value(serialized).unwrap();
        assert_eq!(restored.keyword_sets, settings.keyword_sets);
    }

    #[test]
    fn tone_curve_presets_round_trip_through_settings() {
        let settings = AppSettings {
            tone_curve_presets: vec![json!({
                "id": "curve-1",
                "name": "Portrait",
                "curveMode": "point",
                "pointCurves": {},
                "parametricCurve": {}
            })],
            ..AppSettings::default()
        };

        let serialized = serde_json::to_string(&settings).expect("settings should serialize");
        assert!(serialized.contains("\"toneCurvePresets\""));

        let restored: AppSettings =
            serde_json::from_str(&serialized).expect("settings should deserialize");
        assert_eq!(restored.tone_curve_presets, settings.tone_curve_presets);
    }

    #[test]
    fn blend_pad_presets_round_trip_through_settings() {
        let settings = AppSettings {
            blend_pad_presets: vec![json!({
                "id": "pad-1",
                "name": "Moody",
                "includesPuck": true,
                "pad": { "version": 1, "shape": "triangle", "anchors": [] }
            })],
            ..AppSettings::default()
        };

        let serialized = serde_json::to_string(&settings).expect("settings should serialize");
        assert!(serialized.contains("\"blendPadPresets\""));

        let restored: AppSettings =
            serde_json::from_str(&serialized).expect("settings should deserialize");
        assert_eq!(restored.blend_pad_presets, settings.blend_pad_presets);
        let older: AppSettings = serde_json::from_str("{}").expect("older settings load");
        assert!(older.blend_pad_presets.is_empty());
    }

    #[test]
    fn import_presets_round_trip_through_settings() {
        let settings = AppSettings {
            import_presets: vec![json!({
                "id": "import-1",
                "name": "Wedding",
                "keywords": ["user:Wedding"],
                "creator": "Jane Doe",
                "copyright": "© Jane Doe",
                "template": "{text}-{seq}",
                "texts": ["Wedding", "", ""]
            })],
            ..AppSettings::default()
        };

        let serialized = serde_json::to_string(&settings).expect("settings should serialize");
        assert!(serialized.contains("\"importPresets\""));

        let restored: AppSettings =
            serde_json::from_str(&serialized).expect("settings should deserialize");
        assert_eq!(restored.import_presets, settings.import_presets);
        let older: AppSettings = serde_json::from_str("{}").expect("older settings load");
        assert!(older.import_presets.is_empty());
    }

    #[test]
    fn filename_templates_keep_never_set_apart_from_all_deleted() {
        let older: AppSettings = serde_json::from_str("{}").expect("older settings load");
        assert_eq!(older.filename_templates, None);
        for templates in [
            Some(Vec::new()),
            Some(vec![
                json!({ "id": "t", "name": "Trip", "template": "{date}_{seq}" }),
            ]),
        ] {
            let settings = AppSettings {
                filename_templates: templates.clone(),
                ..AppSettings::default()
            };
            let serialized = serde_json::to_string(&settings).expect("settings should serialize");
            assert!(serialized.contains("\"filenameTemplates\""));
            let restored: AppSettings =
                serde_json::from_str(&serialized).expect("settings should deserialize");
            assert_eq!(restored.filename_templates, templates);
        }

        assert!(older.filename_custom_texts.is_empty());
        let texts = vec!["RAW".to_string(), String::new(), "Rome".to_string()];
        let settings = AppSettings {
            filename_custom_texts: texts.clone(),
            ..AppSettings::default()
        };
        let serialized = serde_json::to_string(&settings).expect("settings should serialize");
        assert!(serialized.contains("\"filenameCustomTexts\":[\"RAW\",\"\",\"Rome\"]"));
        let restored: AppSettings =
            serde_json::from_str(&serialized).expect("settings should deserialize");
        assert_eq!(restored.filename_custom_texts, texts);
        // The single text that 1.76.3 and 1.77.0 kept becomes the first.
        for saved in [
            r#"{"renameCustomText":"JPG"}"#,
            r#"{"filenameCustomText":"JPG"}"#,
        ] {
            let older: AppSettings = serde_json::from_str(saved).expect("older settings load");
            assert_eq!(older.filename_custom_texts, ["JPG"]);
        }
        let unset: AppSettings =
            serde_json::from_str(r#"{"filenameCustomTexts":null}"#).expect("null loads");
        assert!(unset.filename_custom_texts.is_empty());
    }

    #[test]
    fn zone_tint_presets_keep_never_set_apart_from_all_deleted() {
        let older: AppSettings = serde_json::from_str("{}").expect("older settings load");
        assert_eq!(older.zone_tint_presets, None);

        for presets in [
            Some(Vec::new()),
            Some(vec![json!({ "id": "z", "name": "Cool" })]),
        ] {
            let settings = AppSettings {
                zone_tint_presets: presets.clone(),
                ..AppSettings::default()
            };
            let serialized = serde_json::to_string(&settings).expect("settings should serialize");
            let restored: AppSettings =
                serde_json::from_str(&serialized).expect("settings should deserialize");
            assert_eq!(restored.zone_tint_presets, presets);
        }
    }

    #[test]
    fn quick_filter_criteria_round_trip_through_settings() {
        let filter = json!({
            "rating": -1,
            "ratingComparison": "exactly",
            "rawStatus": "rawOnly",
            "editedStatus": "all",
            "colors": ["red"],
            "flags": ["rejected", "unflagged"]
        });
        let settings: AppSettings = serde_json::from_value(json!({ "filterCriteria": filter }))
            .expect("settings with an unrated filter should deserialize");

        let restored = serde_json::to_value(&settings).expect("settings should serialize");
        assert_eq!(restored["filterCriteria"], filter);
    }

    #[test]
    fn stacked_filter_round_trips_and_is_left_out_when_off() {
        let on: AppSettings = serde_json::from_value(json!({
            "filterCriteria": { "rating": 0, "stacked": true }
        }))
        .expect("settings with the stacked filter should deserialize");
        let restored = serde_json::to_value(&on).expect("settings should serialize");
        assert_eq!(restored["filterCriteria"]["stacked"], true);

        let off: AppSettings = serde_json::from_value(json!({ "filterCriteria": { "rating": 0 } }))
            .expect("settings without the stacked filter should deserialize");
        let restored = serde_json::to_value(&off).expect("settings should serialize");
        assert!(restored["filterCriteria"].get("stacked").is_none());
    }

    #[test]
    fn metadata_filter_picks_and_columns_round_trip_through_settings() {
        let picks = json!({ "camera": ["OM-3"], "date": ["2026-11", "2025"] });
        let columns = json!(["date", "camera", "iso"]);
        let settings: AppSettings = serde_json::from_value(json!({
            "filterCriteria": { "rating": 0, "metadata": picks },
            "libraryFilterColumns": columns
        }))
        .expect("settings with metadata picks should deserialize");

        let restored = serde_json::to_value(&settings).expect("settings should serialize");
        assert_eq!(restored["filterCriteria"]["metadata"], picks);
        assert_eq!(restored["libraryFilterColumns"], columns);
    }

    #[test]
    fn file_type_filter_keeps_the_old_raw_status_for_older_builds() {
        let settings: AppSettings = serde_json::from_value(json!({
            "filterCriteria": { "rating": 0, "fileTypes": ["raw", "jpeg"] }
        }))
        .expect("a filter without rawStatus should deserialize");

        let restored = serde_json::to_value(&settings).expect("settings should serialize");
        assert_eq!(
            restored["filterCriteria"]["fileTypes"],
            json!(["raw", "jpeg"])
        );
        assert_eq!(restored["filterCriteria"]["rawStatus"], "all");
    }

    #[test]
    fn speed_edit_adjustments_round_trip_through_settings() {
        let adjustments = json!(["exposure", "rotation"]);
        let settings: AppSettings =
            serde_json::from_value(json!({ "speedEditAdjustments": adjustments.clone() }))
                .expect("settings with Speed Edit adjustments should deserialize");

        let restored = serde_json::to_value(&settings).expect("settings should serialize");
        assert_eq!(restored["speedEditAdjustments"], adjustments);
    }

    #[test]
    fn adjustment_layout_round_trips_and_fills_missing_fields() {
        let layout = json!({
            "sectionOrder": ["color", "light"],
            "toolOrder": { "detail": ["noiseReduction", "sharpening"] },
            "openSections": { "light": true, "color": false },
            "favorites": ["control:clarity", "tool:colorGrading"],
            "version": 1
        });
        let settings: AppSettings =
            serde_json::from_value(json!({ "adjustmentLayout": layout.clone() }))
                .expect("settings with an adjustment layout should deserialize");
        let restored = serde_json::to_value(&settings).expect("settings should serialize");
        assert_eq!(restored["adjustmentLayout"], layout);

        let partial: AppSettings = serde_json::from_value(
            json!({ "adjustmentLayout": { "favorites": ["section:curves"] } }),
        )
        .expect("a partial adjustment layout should deserialize");
        assert!(partial.adjustment_layout.section_order.is_empty());
        assert_eq!(partial.adjustment_layout.favorites, ["section:curves"]);
        assert_eq!(partial.adjustment_layout.version, 0);
    }

    fn migrated_layout(layout: serde_json::Value) -> serde_json::Value {
        let mut settings: AppSettings =
            serde_json::from_value(json!({ "adjustmentLayout": layout }))
                .expect("an old adjustment layout should deserialize");
        migrate_settings(&mut settings);
        serde_json::to_value(&settings.adjustment_layout).expect("the layout should serialize")
    }

    #[test]
    fn an_untouched_old_layout_gets_the_new_default_order() {
        let layout = migrated_layout(json!({
            "sectionOrder": ["basic", "curves", "color", "details", "effects"],
            "toolOrder": {
                "effects": ["glow", "halation", "lightFlares", "lensBlur", "relight", "fog", "lut",
                            "gaussianBlur", "motionBlur", "vignette", "grain"]
            },
            "openSections": { "basic": true, "curves": true, "color": false, "details": false, "effects": true }
        }));
        assert_eq!(layout["sectionOrder"], json!([]));
        assert_eq!(layout["toolOrder"], json!({}));
        assert_eq!(
            layout["openSections"],
            json!({
                "blur": true, "color": false, "curves": true, "detail": false, "finish": true,
                "light": true, "lightAtmosphere": true, "look": false
            })
        );
        assert_eq!(layout["version"], 2);
    }

    #[test]
    fn a_custom_old_layout_keeps_its_order_with_the_new_sections_in_place() {
        let layout = migrated_layout(json!({
            "sectionOrder": ["effects", "color", "basic", "curves", "details"],
            "toolOrder": {
                "color": ["hue", "whiteBalance", "colorMixer", "blackAndWhite", "colorPresence",
                          "colorCalibration", "colorGrading"],
                "details": ["sharpening", "presence", "noiseReduction", "aiDenoise", "chromaticAberration"],
                "effects": ["grain", "fog", "motionBlur", "glow", "vignette", "lut", "relight",
                            "halation", "lensBlur", "lightFlares", "gaussianBlur"]
            }
        }));
        assert_eq!(
            layout["sectionOrder"],
            json!([
                "lightAtmosphere",
                "blur",
                "finish",
                "color",
                "look",
                "light",
                "curves",
                "detail"
            ])
        );
        assert_eq!(
            layout["toolOrder"],
            json!({
                "color": ["hue", "colorMixer", "colorPresence", "colorCalibration"],
                "lightAtmosphere": ["fog", "glow", "relight", "halation", "lightFlares"],
                "blur": ["motionBlur", "lensBlur", "gaussianBlur"],
                "finish": ["grain", "vignette"]
            })
        );
    }

    #[test]
    fn starred_sections_keep_every_tool_they_held() {
        let layout = migrated_layout(json!({
            "favorites": ["control:exposure", "tool:whiteBalance", "section:color", "section:basic",
                          "section:details", "section:effects", "section:curves", "tool:relight"]
        }));
        assert_eq!(
            layout["favorites"],
            json!([
                "control:exposure",
                "tool:whiteBalance",
                "section:color",
                "tool:blackAndWhite",
                "tool:colorGrading",
                "section:light",
                "section:detail",
                "tool:chromaticAberration",
                "tool:presence",
                "section:lightAtmosphere",
                "section:blur",
                "section:finish",
                "tool:lut",
                "section:curves",
                "tool:relight"
            ])
        );
    }

    #[test]
    fn a_converted_layout_is_left_alone() {
        let converted = json!({
            "sectionOrder": ["color", "light"],
            "toolOrder": {},
            "openSections": { "look": true },
            "favorites": ["section:color", "section:detail", "tool:chromaticAberration"],
            "version": 2
        });
        assert_eq!(migrated_layout(converted.clone()), converted);
    }

    #[test]
    fn a_starred_detail_keeps_chromatic_aberration_after_it_moved_to_lens_and_geometry() {
        let layout = migrated_layout(json!({
            "favorites": ["section:detail", "section:light"],
            "version": 1
        }));
        assert_eq!(
            layout["favorites"],
            json!([
                "section:detail",
                "tool:chromaticAberration",
                "section:light"
            ])
        );
        assert_eq!(layout["version"], 2);

        let starred_alone = migrated_layout(json!({
            "favorites": ["tool:chromaticAberration", "section:detail"],
            "version": 1
        }));
        assert_eq!(
            starred_alone["favorites"],
            json!(["tool:chromaticAberration", "section:detail"])
        );
    }
}
