use std::collections::HashMap;
use std::fs;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::XmlVersion;
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::dehaze::DehazeVersion;
use crate::file_management::{parse_virtual_path, resolve_xmp_path};
use crate::formats::is_raw_file;
use crate::image_processing::{EV_SHIFT_SCALE, ImageMetadata, MONOCHROME_MIX_KEY};
use crate::lens_correction::LensCorrectionVersion;
use crate::lightroom_acr::AcrMasks;
use crate::lightroom_curves::{DEFAULT_REGION_SPLITS, LightroomSpline, fit_points, region_curve};
use crate::lightroom_masks::{self, Correction, PhotoFrame};
use crate::monochrome_mix;
use crate::tone_mapping::TONE_MAPPER_NATURAL;
use crate::white_balance;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LightroomAdjustmentChange {
    source: String,
    target: String,
    previous: Value,
    proposed: Value,
    confidence: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LightroomImportPreview {
    path: String,
    xmp_path: Option<String>,
    xmp_digest: Option<String>,
    sidecar_digest: Option<String>,
    process_version: Option<String>,
    changes: Vec<LightroomAdjustmentChange>,
    warnings: Vec<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightroomImportApproval {
    path: String,
    xmp_digest: String,
    sidecar_digest: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LightroomApplyResult {
    applied: usize,
    skipped: usize,
    applied_paths: Vec<String>,
}

#[derive(Default)]
struct XmpProperties {
    scalars: HashMap<String, String>,
    /// Array items of every property written as an element; simple and
    /// structured properties are present with no items.
    lists: HashMap<String, Vec<String>>,
}

impl XmpProperties {
    fn contains(&self, field: &str) -> bool {
        self.scalars.contains_key(field) || self.lists.contains_key(field)
    }
}

/// The user's own settings, kept apart from the applied profile (`crs:Look`).
/// A profile's `crs:Parameters` reuse the same names (tone curves, clarity,
/// grayscale) but Lightroom renders them beneath the user's settings.
#[derive(Default)]
struct ParsedXmp {
    settings: XmpProperties,
    profile: XmpProperties,
    /// The photo's own masks (Plan item 162).
    masks: Vec<Correction>,
}

/// Selects which properties a `rdf:Description` holds from its element path.
/// Other descriptions (camera profiles, masks, history) are not settings.
fn description_properties<'a>(
    parsed: &'a mut ParsedXmp,
    path: &[String],
) -> Option<&'a mut XmpProperties> {
    let path: Vec<&str> = path
        .iter()
        .skip_while(|name| *name != "RDF")
        .skip(1)
        .map(String::as_str)
        .collect();
    match path.as_slice() {
        ["Description"] => Some(&mut parsed.settings),
        ["Description", "Look", "Description"]
        | [
            "Description",
            "Look",
            "Description",
            "Parameters",
            "Description",
        ] => Some(&mut parsed.profile),
        _ => None,
    }
}

fn insert_description_attributes(
    parsed: &mut ParsedXmp,
    path: &[String],
    element: &quick_xml::events::BytesStart<'_>,
    reader: &Reader<&[u8]>,
) -> Result<(), String> {
    let Some(properties) = description_properties(parsed, path) else {
        return Ok(());
    };
    for attribute in element.attributes().flatten() {
        let key = local_name(attribute.key.as_ref());
        let value = attribute
            .decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
            .map_err(|error| format!("Could not decode XMP attribute {key}: {error}"))?;
        properties.scalars.insert(key, value.into_owned());
    }
    Ok(())
}

#[derive(Default)]
struct Translation {
    patch: Value,
    changes: Vec<LightroomAdjustmentChange>,
    warnings: Vec<String>,
}

/// How a Lightroom value becomes ThisIsRAW's.
#[derive(Clone, Copy)]
pub(crate) enum Scale {
    /// Multiplied by this.
    Linear(f64),
    /// Read linearly between measured (Lightroom, ThisIsRAW) points, sorted by Lightroom value
    /// and spanning the slider's range (outside it the end segments continue).
    Measured(&'static [(f64, f64)]),
    /// Only the part above Lightroom's own default, multiplied by `factor`, so Lightroom's
    /// default becomes ThisIsRAW's 0 (below it is negative, for the mapping's minimum to clamp).
    Above { default: f64, factor: f64 },
}

impl Scale {
    pub(crate) const ONE: Self = Self::Linear(1.0);

    pub(crate) fn apply(self, value: f64) -> f64 {
        match self {
            Self::Linear(factor) => value * factor,
            Self::Above { default, factor } => (value - default) * factor,
            Self::Measured(points) => {
                let upper = points
                    .partition_point(|(lightroom, _)| *lightroom < value)
                    .clamp(1, points.len() - 1);
                let ((x0, y0), (x1, y1)) = (points[upper - 1], points[upper]);
                y0 + (y1 - y0) * (value - x0) / (x1 - x0)
            }
        }
    }
}

/// A slider's measured response: ThisIsRAW's values matching Lightroom's −100, −50, −25, +25,
/// +50 and +100, with 0 at 0, for `Scale::Measured`.
const fn sweep_response(values: [f64; 6]) -> [(f64, f64); 7] {
    let [minus_100, minus_50, minus_25, plus_25, plus_50, plus_100] = values;
    [
        (-100.0, minus_100),
        (-50.0, minus_50),
        (-25.0, minus_25),
        (0.0, 0.0),
        (25.0, plus_25),
        (50.0, plus_50),
        (100.0, plus_100),
    ]
}

// Lightroom Classic's sliders in ThisIsRAW's, where they differ: each the best match measured
// with `tone_slider_fit` over the four tone sweep photos, or with `colour_slider_fit` over the
// colour chart, each app against its own plain render (Plan item 161 phase 4, 2026-12-20 and
// 2026-12-22, Process Version 6). Shadows, Contrast and Saturation match one to one; Dehaze
// differs in kind, not strength (owner decision 15: a method review). Vibrance, HSL Hue and
// HSL Saturation stay one to one too: their chart fits brought the corpus photos further from
// Lightroom, since a strength alone cannot follow Lightroom's colour ranges, which sit about
// 10° lower and some wider (owner decision 16, 2026-12-22).

/// Lightroom's Highlights is about 2.5× gentler. The photos disagree (a dark dusk scene wants
/// nearly one to one).
pub(crate) const HIGHLIGHTS_RESPONSE: [(f64, f64); 7] =
    sweep_response([-40.0, -20.0, -10.0, 9.0, 18.0, 32.0]);

/// Lightroom's Whites is gentler, most of all in small brightening steps; at +100 ThisIsRAW
/// still falls short (the dusk scene wants less).
pub(crate) const WHITES_RESPONSE: [(f64, f64); 7] =
    sweep_response([-62.0, -36.0, -18.0, 9.0, 26.0, 88.0]);

/// Lightroom's Blacks is much gentler near 0 and steepens towards −100.
pub(crate) const BLACKS_RESPONSE: [(f64, f64); 7] =
    sweep_response([-73.0, -18.0, -7.0, 7.0, 20.0, 52.0]);

/// Lightroom's Clarity lowers about twice as strongly and raises one to one (fitted on tone,
/// detail and colourfulness together); at −100 ThisIsRAW still falls short.
pub(crate) const CLARITY_RESPONSE: [(f64, f64); 7] =
    sweep_response([-100.0, -93.0, -48.0, 25.0, 53.0, 100.0]);

/// Lightroom's Texture lowers more strongly and raises about half as strongly as ThisIsRAW's
/// Structure (the Fuji photo wants more when raised).
pub(crate) const TEXTURE_RESPONSE: [(f64, f64); 7] =
    sweep_response([-100.0, -76.0, -40.0, 14.0, 26.0, 45.0]);

/// Lightroom's HSL Luminance per colour, in the order of `HSL_COLORS`: Reds about one to one,
/// most others gentler. Greens and Purples +25 measured slightly negative on a flat fit and
/// are 0.
const HSL_LUMINANCE_RESPONSES: [[(f64, f64); 7]; 8] = [
    sweep_response([-90.0, -42.0, -19.0, 28.0, 57.0, 100.0]),
    sweep_response([-70.0, -32.0, -14.0, 8.0, 27.0, 47.0]),
    sweep_response([-77.0, -30.0, -11.0, 3.0, 46.0, 96.0]),
    sweep_response([-74.0, -24.0, -7.0, 0.0, 55.0, 88.0]),
    sweep_response([-57.0, -21.0, -8.0, 4.0, 27.0, 52.0]),
    sweep_response([-62.0, -23.0, -9.0, 36.0, 60.0, 95.0]),
    sweep_response([-84.0, -33.0, -12.0, 0.0, 76.0, 100.0]),
    sweep_response([-67.0, -29.0, -13.0, 8.0, 15.0, 34.0]),
];

/// Lightroom's HSL colours (the end of `crs:HueAdjustmentRed`) and ThisIsRAW's (`hsl.reds`).
pub(crate) const HSL_COLORS: [(&str, &str); 8] = [
    ("Red", "reds"),
    ("Orange", "oranges"),
    ("Yellow", "yellows"),
    ("Green", "greens"),
    ("Aqua", "aquas"),
    ("Blue", "blues"),
    ("Purple", "purples"),
    ("Magenta", "magentas"),
];

/// Lightroom's HSL slider prefixes and ThisIsRAW's component of an `hsl` colour.
pub(crate) const HSL_COMPONENTS: [(&str, &str); 3] = [
    ("HueAdjustment", "hue"),
    ("SaturationAdjustment", "saturation"),
    ("LuminanceAdjustment", "luminance"),
];

/// Lightroom's own Sharpening and Color Noise Reduction for a raw photo (owner 2026-12-19):
/// they become ThisIsRAW's defaults, 0, and only the part above them is translated. JPEG and
/// TIFF files start at 0 in Lightroom too, so theirs translate whole.
const LIGHTROOM_RAW_SHARPENING: f64 = 40.0;
const LIGHTROOM_RAW_COLOR_NOISE_REDUCTION: f64 = 25.0;
/// ThisIsRAW's Sharpening per point of Lightroom's.
pub(crate) const SHARPENING_SCALE: f64 = 2.0 / 3.0;

/// The Lightroom Amount that `source` only shapes: while that Amount is 0 (or not written),
/// `source` changes nothing and is not imported.
fn shaped_by(source: &str) -> Option<&'static str> {
    match source {
        "PostCropVignetteMidpoint" | "PostCropVignetteFeather" | "PostCropVignetteRoundness" => {
            Some("PostCropVignetteAmount")
        }
        "GrainSize" | "GrainFrequency" => Some("GrainAmount"),
        _ => None,
    }
}

struct NumberMapping<'a> {
    source: &'a str,
    target: &'a [&'a str],
    min: f64,
    max: f64,
    scale: Scale,
    confidence: &'static str,
}

pub(crate) fn local_name(name: &[u8]) -> String {
    let local = name.rsplit(|byte| *byte == b':').next().unwrap_or(name);
    String::from_utf8_lossy(local).into_owned()
}

fn parse_xmp(content: &str) -> Result<ParsedXmp, String> {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(true);

    let mut parsed = ParsedXmp::default();
    let mut stack: Vec<String> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                let name = local_name(element.name().as_ref());
                if let Some(properties) = description_properties(&mut parsed, &stack) {
                    properties.lists.entry(name.clone()).or_default();
                }
                stack.push(name);
                if stack.last().is_some_and(|name| name == "Description") {
                    insert_description_attributes(&mut parsed, &stack, &element, &reader)?;
                }
            }
            Ok(Event::Empty(element)) => {
                if local_name(element.name().as_ref()) == "Description" {
                    stack.push("Description".to_string());
                    let inserted =
                        insert_description_attributes(&mut parsed, &stack, &element, &reader);
                    stack.pop();
                    inserted?;
                }
            }
            Ok(Event::Text(text)) => {
                let value = text
                    .decode()
                    .map_err(|error| format!("Could not decode XMP text: {error}"))?
                    .trim()
                    .to_string();
                if value.is_empty() {
                    continue;
                }
                let depth = stack.len();
                if depth >= 3
                    && stack[depth - 1] == "li"
                    && matches!(stack[depth - 2].as_str(), "Seq" | "Bag" | "Alt")
                {
                    let property = stack[depth - 3].clone();
                    if let Some(properties) =
                        description_properties(&mut parsed, &stack[..depth - 3])
                    {
                        properties.lists.entry(property).or_default().push(value);
                    }
                } else if let Some((property, description)) = stack.split_last()
                    && let Some(properties) = description_properties(&mut parsed, description)
                {
                    properties.scalars.insert(property.clone(), value);
                }
            }
            Ok(Event::End(_)) => {
                stack.pop();
            }
            Ok(Event::Eof) => break,
            Err(error) => return Err(format!("Could not parse XMP: {error}")),
            _ => {}
        }
    }

    parsed.masks = lightroom_masks::parse_corrections(content)?;
    Ok(parsed)
}

fn get_nested<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter()
        .try_fold(value, |current, key| current.get(*key))
}

fn insert_nested(value: &mut Value, path: &[&str], proposed: Value) {
    if path.is_empty() {
        *value = proposed;
        return;
    }
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    let object = value.as_object_mut().expect("object initialized above");
    if path.len() == 1 {
        object.insert(path[0].to_string(), proposed);
    } else {
        let child = object
            .entry(path[0].to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        insert_nested(child, &path[1..], proposed);
    }
}

fn merge_patch(target: &mut Value, patch: &Value) {
    let Some(patch_object) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let target_object = target.as_object_mut().expect("object initialized above");
    for (key, patch_value) in patch_object {
        let target_value = target_object.entry(key.clone()).or_insert(Value::Null);
        if patch_value.is_object() {
            merge_patch(target_value, patch_value);
        } else {
            *target_value = patch_value.clone();
        }
    }
}

fn add_change(
    translation: &mut Translation,
    current: &Value,
    source: &str,
    target: &[&str],
    proposed: Value,
    confidence: &'static str,
) {
    let previous = get_nested(current, target).cloned().unwrap_or(Value::Null);
    if previous == proposed {
        return;
    }
    insert_nested(&mut translation.patch, target, proposed.clone());
    translation.changes.push(LightroomAdjustmentChange {
        source: source.to_string(),
        target: target.join("."),
        previous,
        proposed,
        confidence,
    });
}

fn number_in(properties: &XmpProperties, field: &str) -> Option<f64> {
    properties
        .scalars
        .get(field)?
        .trim_start_matches('+')
        .parse()
        .ok()
}

fn parse_number(parsed: &ParsedXmp, field: &str) -> Option<f64> {
    number_in(&parsed.settings, field)
}

/// The sliders a look (`crs:Look`) also sets in its `crs:Parameters`: Lightroom adds the look's
/// value, times its Amount, to the user's (Plan item 161 phase 3; measured for Contrast on the
/// grey ramp, 2026-12-21: B&W 03's Contrast +57 renders as the user's +57, and at Amount 1.74
/// about as +100).
pub(crate) const LOOK_SLIDERS: [&str; 11] = [
    "Exposure2012",
    "Contrast2012",
    "Highlights2012",
    "Shadows2012",
    "Whites2012",
    "Blacks2012",
    "Texture",
    "Clarity2012",
    "Dehaze",
    "Vibrance",
    "Saturation",
];

/// The applied look's Amount (1 when not written).
fn look_amount(parsed: &ParsedXmp) -> f64 {
    number_in(&parsed.profile, "Amount").unwrap_or(1.0)
}

/// The value Lightroom renders a slider at: the user's, plus the look's share for
/// `LOOK_SLIDERS`.
fn slider_value(parsed: &ParsedXmp, field: &str) -> Option<f64> {
    let own = parse_number(parsed, field);
    let look = LOOK_SLIDERS
        .contains(&field)
        .then(|| number_in(&parsed.profile, field))
        .flatten()
        .map(|value| value * look_amount(parsed));
    match (own, look) {
        (None, None) => None,
        (own, look) => Some(own.unwrap_or(0.0) + look.unwrap_or(0.0)),
    }
}

/// Lightroom's value of the slider `field` in `xmp`, the look's share added as the import adds
/// it, for the accuracy test to compare a measured response with one to one.
#[cfg(test)]
pub(crate) fn lightroom_slider(xmp: &str, field: &str) -> Option<f64> {
    slider_value(&parse_xmp(xmp).ok()?, field)
}

fn add_number(
    translation: &mut Translation,
    parsed: &ParsedXmp,
    current: &Value,
    mapping: NumberMapping<'_>,
) {
    if shaped_by(mapping.source)
        .is_some_and(|amount| parse_number(parsed, amount).unwrap_or(0.0) == 0.0)
    {
        return;
    }
    if let Some(value) = slider_value(parsed, mapping.source) {
        add_change(
            translation,
            current,
            mapping.source,
            mapping.target,
            json!(mapping.scale.apply(value).clamp(mapping.min, mapping.max)),
            mapping.confidence,
        );
    }
}

/// Lightroom's curve written as `points` (`"x, y"` items), sorted and without repeated inputs;
/// `None` below two points.
pub(crate) fn lightroom_spline(points: &[String]) -> Option<LightroomSpline> {
    let mut parsed_points: Vec<(f64, f64)> = points
        .iter()
        .filter_map(|point| {
            let (x, y) = point.split_once(',')?;
            let x = x.trim().parse::<f64>().ok()?.clamp(0.0, 255.0);
            let y = y.trim().parse::<f64>().ok()?.clamp(0.0, 255.0);
            Some((x, y))
        })
        .collect();
    parsed_points.sort_by(|a, b| a.0.total_cmp(&b.0));
    parsed_points.dedup_by(|next, previous| next.0 == previous.0);
    LightroomSpline::new(&parsed_points)
}

/// Lightroom's region curve (Shadows, Darks, Lights, Highlights) when any region is moved,
/// with a warning when its split points are not the default ones it was measured at.
fn region_values(parsed: &ParsedXmp, warnings: &mut Vec<String>) -> Option<[f64; 4]> {
    let values = [
        "ParametricShadows",
        "ParametricDarks",
        "ParametricLights",
        "ParametricHighlights",
    ]
    .map(|field| parse_number(parsed, field).unwrap_or(0.0));
    if values.iter().all(|value| *value == 0.0) {
        return None;
    }
    let splits = [
        "ParametricShadowSplit",
        "ParametricMidtoneSplit",
        "ParametricHighlightSplit",
    ]
    .iter()
    .zip(DEFAULT_REGION_SPLITS)
    .map(|(field, default)| parse_number(parsed, field).unwrap_or(default));
    if splits
        .zip(DEFAULT_REGION_SPLITS)
        .any(|(split, default)| split != default)
    {
        warnings.push(
            "The Lightroom region curve's split points were moved; ThisIsRAW draws it with the default ones (25, 50, 75), so it differs.".to_string(),
        );
    }
    Some(values)
}

/// The tone curves as Lightroom renders them, refitted into ThisIsRAW points (Plan item 161
/// phase 3; order measured on the grey ramp, 2026-12-21): the look's curve (weakened below
/// Amount 1, no stronger above it), then the region curve (luma only), then the user's point
/// curve. A channel is written when the XMP holds its curve or something bends it; a curve
/// mode change is written once.
fn add_tone_curves(translation: &mut Translation, parsed: &ParsedXmp, current: &Value) {
    let regions = region_values(parsed, &mut translation.warnings);
    let look_strength = look_amount(parsed).clamp(0.0, 1.0);
    let mut written = false;
    for (source, channel) in [
        ("ToneCurvePV2012", "luma"),
        ("ToneCurvePV2012Red", "red"),
        ("ToneCurvePV2012Green", "green"),
        ("ToneCurvePV2012Blue", "blue"),
    ] {
        let user = parsed.settings.lists.get(source);
        let look = parsed
            .profile
            .lists
            .get(source)
            .and_then(|points| lightroom_spline(points));
        let regions = regions.filter(|_| channel == "luma");
        if user.is_none() && look.is_none() && regions.is_none() {
            continue;
        }
        let user = user.and_then(|points| lightroom_spline(points));
        let curve = |x: f64| {
            let mut y = x;
            if let Some(look) = &look {
                y += look_strength * (look.value(y) - y);
            }
            if let Some(regions) = regions {
                y = region_curve(regions, y);
            }
            user.as_ref().map_or(y, |user| user.value(y))
        };
        let points = curve_points(curve);
        let sources: Vec<&str> = [
            look.as_ref().map(|_| "Look"),
            regions.map(|_| "Parametric"),
            user.as_ref().map(|_| source),
        ]
        .into_iter()
        .flatten()
        .collect();
        let source = sources.join(" + ");
        for target in ["curves", "pointCurves"] {
            add_change(
                translation,
                current,
                &source,
                &[target, channel],
                points.clone(),
                "close",
            );
        }
        written = true;
    }
    if written {
        add_change(
            translation,
            current,
            "ToneCurvePV2012",
            &["curveMode"],
            json!("point"),
            "close",
        );
    }
}

/// The stored ThisIsRAW points of a curve that follows `curve` (Lightroom's levels, 0–255).
pub(crate) fn curve_points(curve: impl Fn(f64) -> f64) -> Value {
    fit_points(curve)
        .into_iter()
        .map(|(x, y)| json!({ "x": x, "y": (y * 100.0).round() / 100.0 }))
        .collect()
}

/// Whether the Lightroom profile `name` renders black and white, for a profile whose parameters
/// are not in the XMP (a preset's stub): Adobe Monochrome, Adobe's B&W 01–17, and the camera
/// matching monochrome profiles (Camera Monochrome, Fujifilm's ACROS, OM System's Monotone).
fn is_monochrome_profile(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with("b&w ")
        || ["monochrome", "acros", "monotone"]
            .iter()
            .any(|word| name.contains(word))
}

/// A Lightroom B&W Mix slider's measured response: the stops it gives a fully saturated colour
/// at −100, −50, +50 and +100, with 0 at 0, for `Scale::Measured`.
const fn gray_mixer_response(values: [f64; 4]) -> [(f64, f64); 5] {
    let [minus_100, minus_50, plus_50, plus_100] = values;
    [
        (-100.0, minus_100),
        (-50.0, minus_50),
        (0.0, 0.0),
        (50.0, plus_50),
        (100.0, plus_100),
    ]
}

/// Lightroom's black, where its −100 took the pure colour past what the chart can measure:
/// ThisIsRAW's own −100.
const GRAY_MIXER_BLACK: f64 = -monochrome_mix::DARKEN_EV;

/// Lightroom's B&W Mix in stops on a fully saturated colour, per band in `HSL_COLORS`' order,
/// measured on the colour chart (`reference_renders` `bw_mix_fit`, owner's exports
/// 2026-12-23). Lightroom's steps are uneven (its −50 nearly as strong as its −100); ThisIsRAW's
/// are even, so the import converts through these.
const GRAY_MIXER_RESPONSES: [[(f64, f64); 5]; 8] = [
    gray_mixer_response([GRAY_MIXER_BLACK, -3.43, 1.57, 2.55]),
    gray_mixer_response([GRAY_MIXER_BLACK, -3.31, 1.24, 1.94]),
    gray_mixer_response([GRAY_MIXER_BLACK, -3.69, 0.91, 1.35]),
    gray_mixer_response([GRAY_MIXER_BLACK, -2.82, 0.83, 1.27]),
    gray_mixer_response([-2.55, -1.07, 0.55, 0.95]),
    gray_mixer_response([GRAY_MIXER_BLACK, -2.33, 2.14, 3.28]),
    gray_mixer_response([GRAY_MIXER_BLACK, -2.23, 1.95, 2.92]),
    gray_mixer_response([GRAY_MIXER_BLACK, -1.92, 1.41, 2.37]),
];

/// How much lighter (in stops) Lightroom's plain black and white renders each band's pure
/// colour than ThisIsRAW's (`bw_mix_fit`, at the band's centre): ThisIsRAW keeps its own
/// conversion (owner 2026-12-23) and an imported black-and-white edit adds these to its mix,
/// so it looks as in Lightroom. Differences under a tenth of a stop are left at 0.
const PLAIN_BLACK_AND_WHITE_LIFTS: [f64; 8] = [-0.15, 0.0, 0.0, 0.0, -0.13, 0.49, 0.0, 0.0];

/// The share of a value's stops ThisIsRAW gives each band's pure colour at its own peak, per band
/// in `HSL_COLORS`' order (`bw_mix_fit`, owner's renders 2026-12-24): neighbouring bands share a
/// hue, as in the colour mixer, so reds and yellows take less than their slider's full stops.
/// The same in both directions and at every brightness, so the import divides by it.
const BAND_PEAK_SHARES: [f64; 8] = [0.79, 0.96, 0.88, 1.0, 0.93, 0.97, 0.99, 0.95];

/// Whether the Lightroom edit renders black and white. Black-and-white profiles such as Adobe
/// Monochrome may set grayscale only in their own parameters, or, stubbed in a preset, only by
/// their name; the user's setting wins when present.
fn turns_grayscale(parsed: &ParsedXmp) -> bool {
    match parsed
        .settings
        .scalars
        .get("ConvertToGrayscale")
        .or_else(|| parsed.profile.scalars.get("ConvertToGrayscale"))
    {
        Some(value) => value.eq_ignore_ascii_case("true"),
        None => parsed
            .profile
            .scalars
            .get("Name")
            .is_some_and(|name| is_monochrome_profile(name)),
    }
}

/// Lightroom's B&W Mix (`crs:GrayMixerRed` …) into ThisIsRAW's (Plan item 164): each value
/// becomes the ThisIsRAW value giving the same stops (`GRAY_MIXER_RESPONSES`, through the band's
/// `BAND_PEAK_SHARES`), and a black-and-white edit adds the plain conversion's difference
/// (`PLAIN_BLACK_AND_WHITE_LIFTS`).
/// Imported for colour edits too (owner 2026-12-23): Lightroom keeps the mix for when the photo
/// turns black and white, and in ThisIsRAW it acts only then. The user's value wins over the
/// profile's. A photo's 0 where its edit has no mix yet is no change, as a missing mix reads
/// as 0.
fn add_monochrome_mix(
    translation: &mut Translation,
    parsed: &ParsedXmp,
    current: &Value,
    target: ImportTarget,
    grayscale: bool,
) {
    for ((((lightroom_color, this_is_raw_color), response), lift), share) in HSL_COLORS
        .into_iter()
        .zip(&GRAY_MIXER_RESPONSES)
        .zip(PLAIN_BLACK_AND_WHITE_LIFTS)
        .zip(BAND_PEAK_SHARES)
    {
        let source = format!("GrayMixer{lightroom_color}");
        let value = parse_number(parsed, &source).or_else(|| number_in(&parsed.profile, &source));
        let lift = if grayscale { lift } else { 0.0 };
        if value.is_none() && lift == 0.0 {
            continue;
        }
        let stops = Scale::Measured(response).apply(value.unwrap_or(0.0).clamp(-100.0, 100.0));
        let proposed = monochrome_mix::value_for_stops((stops + lift) / share).round();
        let target_path = [MONOCHROME_MIX_KEY, this_is_raw_color];
        if proposed == 0.0
            && matches!(target, ImportTarget::Photo { .. })
            && get_nested(current, &target_path).is_none()
        {
            continue;
        }
        let source = match (value, lift != 0.0) {
            (Some(_), true) => format!("{source} + black and white conversion"),
            (Some(_), false) => source,
            (None, _) => "Black and white conversion".to_string(),
        };
        add_change(
            translation,
            current,
            &source,
            &target_path,
            json!(proposed),
            "approximate",
        );
    }
}

/// Whether the Lightroom switch `field` is on (`"1"` or `"True"`).
fn is_on(parsed: &ParsedXmp, field: &str) -> bool {
    parsed
        .settings
        .scalars
        .get(field)
        .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

/// Lightroom's lens corrections (Plan item 161 phase 5, decisions 25–27): an enabled lens
/// profile becomes ThisIsRAW's automatic Lensfun profile (version 2) with Lightroom's Distortion
/// and Vignetting Amounts, which share its 0–200 scale, and Remove Chromatic Aberration turns on
/// TCA. A profile left off changes nothing, so ThisIsRAW's automatic default stays.
fn add_lens_correction(translation: &mut Translation, parsed: &ParsedXmp, current: &Value) {
    let profile = is_on(parsed, "LensProfileEnable");
    let chromatic_aberration = is_on(parsed, "AutoLateralCA");
    if !profile && !chromatic_aberration {
        return;
    }
    let source = if profile {
        "LensProfileEnable"
    } else {
        "AutoLateralCA"
    };
    for (target, value) in [
        ("lensCorrectionMode", json!("auto")),
        ("lensDistortionEnabled", json!(profile)),
        ("lensVignetteEnabled", json!(profile)),
        ("lensTcaEnabled", json!(chromatic_aberration)),
    ] {
        add_change(
            translation,
            current,
            source,
            &[target],
            value,
            "approximate",
        );
    }
    if profile {
        for (source, target) in [
            ("LensProfileDistortionScale", "lensDistortionAmount"),
            ("LensProfileVignettingScale", "lensVignetteAmount"),
        ] {
            add_number(
                translation,
                parsed,
                current,
                NumberMapping {
                    source,
                    target: &[target],
                    min: 0.0,
                    max: 200.0,
                    scale: Scale::ONE,
                    confidence: "approximate",
                },
            );
        }
    }
    LensCorrectionVersion::upgrade(&mut translation.patch);
}

/// Whether the Lightroom edit crops, straightens or transforms the photo, which the import
/// leaves out (decision 24). Lightroom writes `HasCrop` and the Transform sliders at their
/// defaults on every edit.
fn has_geometry(parsed: &ParsedXmp) -> bool {
    let moved = |field: &str, default: f64| {
        parse_number(parsed, field).is_some_and(|value| value != default)
    };
    is_on(parsed, "HasCrop")
        || moved("CropAngle", 0.0)
        || moved("PerspectiveUpright", 0.0)
        || moved("PerspectiveScale", 100.0)
        || [
            "PerspectiveVertical",
            "PerspectiveHorizontal",
            "PerspectiveRotate",
            "PerspectiveAspect",
            "PerspectiveX",
            "PerspectiveY",
        ]
        .iter()
        .any(|field| moved(field, 0.0))
}

/// What a Lightroom edit is translated into: the one mapping serves Import Lightroom Edits and
/// Lightroom preset import (Plan item 161).
#[derive(Clone, Copy)]
enum ImportTarget {
    Photo {
        is_raw: bool,
    },
    /// A preset, applied later to any photo: it leaves the tone mapper to the photo's edit, and
    /// keeps a white in Kelvin when Lightroom saved one (applied to RAW files only).
    Preset,
}

/// Lightroom's `crs:ProcessVersion` of Process Version 2012, the first whose Basic sliders
/// (`Exposure2012` …) the import reads, and of Process Version 2010.
const PROCESS_VERSION_2012: f64 = 6.7;
const PROCESS_VERSION_2010: f64 = 5.7;

/// The Basic settings of Lightroom's Process Versions 2003 and 2010 (their XMP names and
/// Lightroom's labels), replaced from Process Version 2012 on; the import does not translate
/// them (Plan item 161 phase 7, warning only).
const OLD_PROCESS_SETTINGS: [(&str, &str); 8] = [
    ("Exposure", "Exposure"),
    ("Contrast", "Contrast"),
    ("Brightness", "Brightness"),
    ("Shadows", "Blacks"),
    ("HighlightRecovery", "Recovery"),
    ("FillLight", "Fill Light"),
    ("Clarity", "Clarity"),
    ("ToneCurve", "Tone Curve"),
];

/// A warning for an edit made in Lightroom's Process Version 2010 or 2003, naming its old
/// settings that are moved from zero (or, for the tone curve, from a straight line).
fn old_process_warning(parsed: &ParsedXmp) -> Option<String> {
    let version = parse_number(parsed, "ProcessVersion")?;
    if version >= PROCESS_VERSION_2012 {
        return None;
    }
    let year = if version < PROCESS_VERSION_2010 {
        2003
    } else {
        2010
    };
    let moved: Vec<&str> = OLD_PROCESS_SETTINGS
        .iter()
        .filter(|(field, _)| match parsed.settings.lists.get(*field) {
            Some(points) => lightroom_spline(points).is_some_and(|curve| {
                (0..=255).any(|level| {
                    let level = f64::from(level);
                    (curve.value(level) - level).abs() >= 0.5
                })
            }),
            None => parse_number(parsed, field).is_some_and(|value| value != 0.0),
        })
        .map(|(_, label)| *label)
        .collect();
    let not_imported = match moved.as_slice() {
        [] => "only its other settings were imported".to_string(),
        [only] => format!("its {only} was not imported"),
        [first @ .., last] => format!("its {} and {last} were not imported", first.join(", ")),
    };
    Some(format!(
        "This edit uses Lightroom's Process Version {year}: {not_imported}. For a closer result, update the photo to the current process version in Lightroom and import again."
    ))
}

/// The Lightroom masks merged into the edit's masks (Plan item 162): a review line per mask
/// added, replaced or removed, the masks themselves in the patch. Returns whether a mask uses
/// Dehaze.
fn add_masks(
    translation: &mut Translation,
    parsed: &ParsedXmp,
    current: &Value,
    target: ImportTarget,
) -> bool {
    let frame = match target {
        ImportTarget::Photo { .. } => PhotoFrame::from_settings(&parsed.settings.scalars),
        ImportTarget::Preset => Some(PhotoFrame::preset()),
    };
    let (imported, warnings) = lightroom_masks::translate_corrections(&parsed.masks, frame);
    translation.warnings.extend(warnings);
    let uses_dehaze = lightroom_masks::uses_dehaze(&imported);

    let existing = current.get("masks");
    let before: Vec<&Value> = existing
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let lightroom_mask = |masks: &[&Value], id: &Value| {
        masks
            .iter()
            .copied()
            .find(|mask| mask.get(lightroom_masks::LIGHTROOM_ID_KEY) == Some(id))
            .cloned()
    };
    let mut lines = Vec::new();
    for mask in &imported {
        let id = &mask[lightroom_masks::LIGHTROOM_ID_KEY];
        let previous = lightroom_mask(&before, id);
        if !previous
            .as_ref()
            .is_some_and(|previous| lightroom_masks::same_mask(previous, mask))
        {
            lines.push((
                mask["name"].as_str().unwrap_or_default().to_string(),
                previous.map(|previous| json!(lightroom_masks::describe(&previous))),
                json!(lightroom_masks::describe(mask)),
            ));
        }
    }
    let imported_refs: Vec<&Value> = imported.iter().collect();
    for mask in &before {
        if let Some(id) = mask.get(lightroom_masks::LIGHTROOM_ID_KEY)
            && lightroom_mask(&imported_refs, id).is_none()
        {
            lines.push((
                mask["name"].as_str().unwrap_or_default().to_string(),
                Some(json!(lightroom_masks::describe(mask))),
                Value::Null,
            ));
        }
    }
    if lines.is_empty() {
        return uses_dehaze;
    }

    insert_nested(
        &mut translation.patch,
        &["masks"],
        Value::Array(lightroom_masks::merge_masks(existing, imported)),
    );
    for (name, previous, proposed) in lines {
        translation.changes.push(LightroomAdjustmentChange {
            source: format!("Mask \"{name}\""),
            target: "masks".to_string(),
            previous: previous.unwrap_or(Value::Null),
            proposed,
            confidence: "approximate",
        });
    }
    uses_dehaze
}

fn translate(parsed: &ParsedXmp, current: &Value, target: ImportTarget) -> Translation {
    let mut translation = Translation {
        patch: json!({}),
        ..Translation::default()
    };

    // Lightroom's settings are made on top of a profile's rendering; on RAW
    // files Natural is the tone mapper that approximates Adobe Standard.
    // Non-RAW images render the same in Natural and Basic, so they keep theirs.
    let renders_natural = matches!(target, ImportTarget::Photo { is_raw: true })
        && parsed.settings.scalars.contains_key("ProcessVersion");
    if renders_natural {
        add_change(
            &mut translation,
            current,
            "ProcessVersion",
            &["toneMapper"],
            json!(TONE_MAPPER_NATURAL),
            "approximate",
        );
    }

    // Settings made for a raw photo; a preset is taken as one, since Lightroom presets are
    // made for raw photos and keep a raw's Kelvin white.
    let raw_settings = !matches!(target, ImportTarget::Photo { is_raw: false });
    let above_raw_default = |default: f64, factor: f64| {
        if raw_settings {
            Scale::Above { default, factor }
        } else {
            Scale::Linear(factor)
        }
    };

    for (source, target, min, max, scale, confidence) in [
        // Lightroom's Exposure is in stops; EV Shift is scaled.
        (
            "Exposure2012",
            "exposure",
            -5.0,
            5.0,
            Scale::Linear(EV_SHIFT_SCALE),
            "approximate",
        ),
        (
            "Contrast2012",
            "contrast",
            -100.0,
            100.0,
            Scale::ONE,
            "close",
        ),
        (
            "Highlights2012",
            "highlights",
            -100.0,
            100.0,
            Scale::Measured(&HIGHLIGHTS_RESPONSE),
            "close",
        ),
        ("Shadows2012", "shadows", -100.0, 100.0, Scale::ONE, "close"),
        (
            "Whites2012",
            "whites",
            -100.0,
            100.0,
            Scale::Measured(&WHITES_RESPONSE),
            "close",
        ),
        (
            "Blacks2012",
            "blacks",
            -100.0,
            100.0,
            Scale::Measured(&BLACKS_RESPONSE),
            "close",
        ),
        (
            "Saturation",
            "saturation",
            -100.0,
            100.0,
            Scale::ONE,
            "close",
        ),
        ("Vibrance", "vibrance", -100.0, 100.0, Scale::ONE, "close"),
        (
            "Clarity2012",
            "clarity",
            -100.0,
            100.0,
            Scale::Measured(&CLARITY_RESPONSE),
            "approximate",
        ),
        ("Dehaze", "dehaze", -100.0, 100.0, Scale::ONE, "approximate"),
        (
            "Texture",
            "structure",
            -100.0,
            100.0,
            Scale::Measured(&TEXTURE_RESPONSE),
            "approximate",
        ),
        (
            "Sharpness",
            "sharpness",
            0.0,
            100.0,
            above_raw_default(LIGHTROOM_RAW_SHARPENING, SHARPENING_SCALE),
            "approximate",
        ),
        (
            "LuminanceSmoothing",
            "lumaNoiseReduction",
            0.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "ColorNoiseReduction",
            "colorNoiseReduction",
            0.0,
            100.0,
            above_raw_default(LIGHTROOM_RAW_COLOR_NOISE_REDUCTION, 1.0),
            "approximate",
        ),
        (
            "PostCropVignetteAmount",
            "vignetteAmount",
            -100.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "PostCropVignetteMidpoint",
            "vignetteMidpoint",
            0.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "PostCropVignetteFeather",
            "vignetteFeather",
            0.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "PostCropVignetteRoundness",
            "vignetteRoundness",
            -100.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "GrainAmount",
            "grainAmount",
            0.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "GrainSize",
            "grainSize",
            0.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "GrainFrequency",
            "grainRoughness",
            0.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "ChromaticAberrationRedCyan",
            "chromaticAberrationRedCyan",
            -100.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
        (
            "ChromaticAberrationBlueYellow",
            "chromaticAberrationBlueYellow",
            -100.0,
            100.0,
            Scale::ONE,
            "approximate",
        ),
    ] {
        let target_path = [target];
        add_number(
            &mut translation,
            parsed,
            current,
            NumberMapping {
                source,
                target: &target_path,
                min,
                max,
                scale,
                confidence,
            },
        );
    }

    // A RAW's white is in Kelvin, one to one (close, not identical: one colour matrix per
    // camera); JPEG and TIFF files carry Lightroom's relative sliders.
    let kelvin_white = raw_settings
        .then(|| {
            white_balance::from_lightroom(
                parsed
                    .settings
                    .scalars
                    .get("WhiteBalance")
                    .map(String::as_str),
                parse_number(parsed, "Temperature"),
                parse_number(parsed, "Tint"),
            )
        })
        .flatten();
    match kelvin_white {
        Some(keys) => {
            for (key, value) in keys {
                let source = match key.as_str() {
                    white_balance::TEMPERATURE_KEY | "temperature" => "Temperature",
                    white_balance::TINT_KEY | "tint" => "Tint",
                    _ => "WhiteBalance",
                };
                add_change(&mut translation, current, source, &[&key], value, "close");
            }
        }
        None => {
            for (source, target) in [
                ("IncrementalTemperature", "temperature"),
                ("IncrementalTint", "tint"),
            ] {
                let target_path = [target];
                add_number(
                    &mut translation,
                    parsed,
                    current,
                    NumberMapping {
                        source,
                        target: &target_path,
                        min: -100.0,
                        max: 100.0,
                        scale: Scale::ONE,
                        confidence: "approximate",
                    },
                );
            }
        }
    }

    // Lightroom ignores the colour mixer in black and white (Plan item 161 decision 30, measured
    // on the colour chart), while ThisIsRAW applies it before the grey, so it is left out.
    let grayscale = turns_grayscale(parsed);
    let moved_hsl = HSL_COLORS.iter().any(|(lightroom_color, _)| {
        HSL_COMPONENTS.iter().any(|(prefix, _)| {
            parse_number(parsed, &format!("{prefix}{lightroom_color}"))
                .is_some_and(|value| value != 0.0)
        })
    });
    if grayscale && moved_hsl {
        translation.warnings.push(
            "Lightroom ignores the Color Mixer in black and white, so its HSL settings were not imported.".to_string(),
        );
    }
    for ((lightroom_color, this_is_raw_color), luminance) in HSL_COLORS
        .into_iter()
        .zip(&HSL_LUMINANCE_RESPONSES)
        .filter(|_| !grayscale)
    {
        for (prefix, component) in HSL_COMPONENTS {
            let source = format!("{prefix}{lightroom_color}");
            let target_path = ["hsl", this_is_raw_color, component];
            let scale = if component == "luminance" {
                Scale::Measured(luminance)
            } else {
                Scale::ONE
            };
            add_number(
                &mut translation,
                parsed,
                current,
                NumberMapping {
                    source: &source,
                    target: &target_path,
                    min: -100.0,
                    max: 100.0,
                    scale,
                    confidence: "close",
                },
            );
        }
    }

    add_monochrome_mix(&mut translation, parsed, current, target, grayscale);

    for (source, target) in [
        ("ShadowTint", "shadowsTint"),
        ("RedHue", "redHue"),
        ("RedSaturation", "redSaturation"),
        ("GreenHue", "greenHue"),
        ("GreenSaturation", "greenSaturation"),
        ("BlueHue", "blueHue"),
        ("BlueSaturation", "blueSaturation"),
    ] {
        let target_path = ["colorCalibration", target];
        add_number(
            &mut translation,
            parsed,
            current,
            NumberMapping {
                source,
                target: &target_path,
                min: -100.0,
                max: 100.0,
                scale: Scale::ONE,
                confidence: "close",
            },
        );
    }

    // Colour Grading has Lightroom's model, so its values carry over one to one; the
    // shadow and highlight hue and saturation keep their Split Toning names.
    for (source, target, min, max) in [
        ("SplitToningShadowHue", ["shadows", "hue"], 0.0, 360.0),
        (
            "SplitToningShadowSaturation",
            ["shadows", "saturation"],
            0.0,
            100.0,
        ),
        (
            "ColorGradeShadowLum",
            ["shadows", "luminance"],
            -100.0,
            100.0,
        ),
        ("ColorGradeMidtoneHue", ["midtones", "hue"], 0.0, 360.0),
        (
            "ColorGradeMidtoneSat",
            ["midtones", "saturation"],
            0.0,
            100.0,
        ),
        (
            "ColorGradeMidtoneLum",
            ["midtones", "luminance"],
            -100.0,
            100.0,
        ),
        ("SplitToningHighlightHue", ["highlights", "hue"], 0.0, 360.0),
        (
            "SplitToningHighlightSaturation",
            ["highlights", "saturation"],
            0.0,
            100.0,
        ),
        (
            "ColorGradeHighlightLum",
            ["highlights", "luminance"],
            -100.0,
            100.0,
        ),
        ("ColorGradeGlobalHue", ["global", "hue"], 0.0, 360.0),
        ("ColorGradeGlobalSat", ["global", "saturation"], 0.0, 100.0),
        (
            "ColorGradeGlobalLum",
            ["global", "luminance"],
            -100.0,
            100.0,
        ),
    ] {
        let target_path = ["colorGrading", target[0], target[1]];
        add_number(
            &mut translation,
            parsed,
            current,
            NumberMapping {
                source,
                target: &target_path,
                min,
                max,
                scale: Scale::ONE,
                confidence: "close",
            },
        );
    }
    for (source, target, min) in [
        ("ColorGradeBlending", "blending", 0.0),
        ("SplitToningBalance", "balance", -100.0),
    ] {
        let target_path = ["colorGrading", target];
        add_number(
            &mut translation,
            parsed,
            current,
            NumberMapping {
                source,
                target: &target_path,
                min,
                max: 100.0,
                scale: Scale::ONE,
                confidence: "close",
            },
        );
    }

    add_tone_curves(&mut translation, parsed, current);

    // A preset leaves the photo's lens to its own edit (decision 23).
    if matches!(target, ImportTarget::Photo { .. }) {
        add_lens_correction(&mut translation, parsed, current);
    }

    let masks_use_dehaze = add_masks(&mut translation, parsed, current, target);

    if grayscale {
        add_change(
            &mut translation,
            current,
            "ConvertToGrayscale",
            &["monochrome"],
            json!(true),
            "close",
        );
    }

    for (field, warning) in [
        (
            "CameraProfile",
            if renders_natural {
                "The Lightroom camera profile cannot be reproduced exactly; the Natural tone mapper approximates Adobe Standard."
            } else {
                "The Lightroom camera profile cannot be reproduced exactly."
            },
        ),
        (
            "RetouchAreas",
            "Lightroom healing and retouch operations were not imported.",
        ),
    ] {
        if parsed.settings.contains(field) {
            translation.warnings.push(warning.to_string());
        }
    }
    if has_geometry(parsed) {
        translation
            .warnings
            .push("Lightroom crop, straightening and Transform were not imported.".to_string());
    }
    translation.warnings.extend(old_process_warning(parsed));
    if let Some(name) = parsed.profile.scalars.get("Name") {
        // A preset may hold the profile as a stub, its name only; Lightroom looks up the rest.
        translation.warnings.push(if parsed.profile.contains("Parameters") {
            format!(
                "The Lightroom profile \"{name}\" was imported as its tone curve and settings; its colors cannot be reproduced."
            )
        } else {
            format!(
                "The Lightroom profile \"{name}\" is only named here, so its tone curve and settings were not imported; its colors cannot be reproduced."
            )
        });
    }
    // Lightroom's Dehaze is matched by version 2 (Plan item 161 decision 18).
    if parsed.settings.contains("Dehaze")
        || translation.patch.get("dehaze").is_some()
        || masks_use_dehaze
    {
        DehazeVersion::upgrade(&mut translation.patch);
    }

    translation
}

/// The adjustments of the Lightroom preset `xmp` (a preset `.xmp`, or the XMP of an
/// `.lrtemplate`), translated as Import Lightroom Edits translates an edit, and the preset's
/// name if it has one.
pub(crate) fn preset_adjustments(xmp: &str) -> Result<(Option<String>, Value), String> {
    let parsed = parse_xmp(xmp)?;
    let translation = translate(&parsed, &Value::Null, ImportTarget::Preset);
    let name = parsed
        .settings
        .lists
        .get("Name")
        .and_then(|names| names.first())
        .or_else(|| parsed.settings.scalars.get("Name"))
        .cloned();
    Ok((name, translation.patch))
}

/// A Lightroom edit as Import Lightroom Edits saves it, with what the accuracy test needs to
/// compare it with Lightroom's export (Plan item 161).
#[cfg(test)]
pub(crate) struct ImportedEdit {
    pub adjustments: Value,
    pub warnings: Vec<String>,
    /// The XMP's own settings by name (`CropLeft`, `Orientation`, …), as written.
    pub settings: HashMap<String, String>,
    /// The profile's name: the applied look, else the camera profile.
    pub profile: Option<String>,
    /// The applied look's Amount, as written.
    pub profile_amount: Option<String>,
    /// The XMP's own luma point curve (`ToneCurvePV2012`), its points as written.
    pub point_curve: Vec<String>,
    pub masked: bool,
}

/// `current` with the Lightroom edit of `xmp` merged over it, as approving its import does.
#[cfg(test)]
pub(crate) fn imported_edit(
    xmp: &str,
    current: &Value,
    is_raw: bool,
) -> Result<ImportedEdit, String> {
    let parsed = parse_xmp(xmp)?;
    let translation = translate(&parsed, current, ImportTarget::Photo { is_raw });
    let mut adjustments = current.clone();
    merge_patch(&mut adjustments, &translation.patch);
    let profile = parsed
        .profile
        .scalars
        .get("Name")
        .or_else(|| parsed.settings.scalars.get("CameraProfile"))
        .cloned();
    let point_curve = parsed
        .settings
        .lists
        .get("ToneCurvePV2012")
        .cloned()
        .unwrap_or_default();
    Ok(ImportedEdit {
        adjustments,
        warnings: translation.warnings,
        masked: parsed.settings.contains("MaskGroupBasedCorrections"),
        profile_amount: parsed.profile.scalars.get("Amount").cloned(),
        settings: parsed.settings.scalars,
        profile,
        point_curve,
    })
}

fn read_metadata_without_writing(path: &Path) -> Result<(ImageMetadata, String), String> {
    if !path.exists() {
        return Ok((ImageMetadata::default(), "missing".to_string()));
    }
    let bytes = fs::read(path).map_err(|error| {
        format!(
            "Could not read existing sidecar {}: {error}",
            path.display()
        )
    })?;
    let digest = blake3::hash(&bytes).to_hex().to_string();
    let metadata = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Existing sidecar {} is invalid: {error}", path.display()))?;
    Ok((metadata, digest))
}

fn build_preview(path: String) -> LightroomImportPreview {
    let (source_path, sidecar_path) = parse_virtual_path(&path);
    if path.contains("?vc=") {
        return LightroomImportPreview {
            path,
            xmp_path: None,
            xmp_digest: None,
            sidecar_digest: None,
            process_version: None,
            changes: Vec::new(),
            warnings: Vec::new(),
            error: Some("Lightroom XMP import is available only for physical images.".to_string()),
        };
    }

    let Some(xmp_path) = resolve_xmp_path(&source_path) else {
        return LightroomImportPreview {
            path,
            xmp_path: None,
            xmp_digest: None,
            sidecar_digest: None,
            process_version: None,
            changes: Vec::new(),
            warnings: Vec::new(),
            error: Some("No matching XMP sidecar was found.".to_string()),
        };
    };
    let content = match fs::read_to_string(&xmp_path) {
        Ok(content) => content,
        Err(error) => {
            return LightroomImportPreview {
                path,
                xmp_path: Some(xmp_path.to_string_lossy().into_owned()),
                xmp_digest: None,
                sidecar_digest: None,
                process_version: None,
                changes: Vec::new(),
                warnings: Vec::new(),
                error: Some(format!("Could not read XMP sidecar: {error}")),
            };
        }
    };
    let parsed = match parse_xmp(&content) {
        Ok(parsed) => parsed,
        Err(error) => {
            return LightroomImportPreview {
                path,
                xmp_path: Some(xmp_path.to_string_lossy().into_owned()),
                xmp_digest: None,
                sidecar_digest: None,
                process_version: None,
                changes: Vec::new(),
                warnings: Vec::new(),
                error: Some(error),
            };
        }
    };
    let (metadata, sidecar_digest) = match read_metadata_without_writing(&sidecar_path) {
        Ok(result) => result,
        Err(error) => {
            return LightroomImportPreview {
                path,
                xmp_path: Some(xmp_path.to_string_lossy().into_owned()),
                xmp_digest: Some(blake3::hash(content.as_bytes()).to_hex().to_string()),
                sidecar_digest: None,
                process_version: parsed.settings.scalars.get("ProcessVersion").cloned(),
                changes: Vec::new(),
                warnings: Vec::new(),
                error: Some(error),
            };
        }
    };
    let target = ImportTarget::Photo {
        is_raw: is_raw_file(&source_path),
    };
    let mut translation = translate(&parsed, &metadata.adjustments, target);
    if translation.patch.get("masks").is_some() {
        let acr = AcrMasks::read(&acr_path(&xmp_path)).ok().flatten();
        translation
            .warnings
            .extend(lightroom_masks::missing_bitmaps(
                &parsed.masks,
                acr.as_ref(),
            ));
    }
    let process_version = parsed.settings.scalars.get("ProcessVersion").cloned();
    let error = if translation.changes.is_empty() {
        Some(
            "No supported Lightroom adjustments differ from the current ThisIsRAW edits."
                .to_string(),
        )
    } else {
        None
    };

    LightroomImportPreview {
        path,
        xmp_path: Some(xmp_path.to_string_lossy().into_owned()),
        xmp_digest: Some(blake3::hash(content.as_bytes()).to_hex().to_string()),
        sidecar_digest: Some(sidecar_digest),
        process_version,
        changes: translation.changes,
        warnings: translation.warnings,
        error,
    }
}

#[tauri::command]
pub fn preview_lightroom_xmp_edits(paths: Vec<String>) -> Vec<LightroomImportPreview> {
    paths.into_iter().map(build_preview).collect()
}

/// Writes the approved Lightroom edits into the sidecars, each recorded in the photo's history
/// as the step `history_label`. Imported AI masks get their bitmaps first: Lightroom's own from
/// the photo's `.acr`, else ThisIsRAW's AI makes them (Plan item 162, owner decision 1).
#[tauri::command]
pub async fn apply_approved_lightroom_xmp_edits(
    approvals: Vec<LightroomImportApproval>,
    history_label: String,
    app_handle: tauri::AppHandle,
) -> Result<LightroomApplyResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();
        let models = crate::ai_commands::blocking_ai_models(&app_handle);
        apply_approved(approvals, &history_label, |path, adjustments, previous| {
            crate::ai_commands::prepare_masks_for_photo(
                path,
                adjustments,
                previous,
                false,
                &settings,
                &models,
            );
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The photo's `.acr` sidecar beside its XMP, where Lightroom keeps its AI mask bitmaps.
fn acr_path(xmp_path: &Path) -> std::path::PathBuf {
    xmp_path.with_extension("acr")
}

/// Gives the imported AI masks in `adjustments` Lightroom's own bitmaps from the `.acr` beside
/// the XMP at `xmp_path` (`lightroom_masks::fill_lightroom_bitmaps`). Returns what could not
/// be read; ThisIsRAW makes those parts itself.
fn add_lightroom_bitmaps(
    parsed: &ParsedXmp,
    adjustments: &mut Value,
    xmp_path: &Path,
) -> Vec<String> {
    let Some(frame) = PhotoFrame::from_settings(&parsed.settings.scalars) else {
        return Vec::new();
    };
    match AcrMasks::read(&acr_path(xmp_path)) {
        Ok(Some(acr)) => {
            lightroom_masks::fill_lightroom_bitmaps(adjustments, &parsed.masks, frame, &acr)
        }
        Ok(None) => Vec::new(),
        Err(error) => vec![error.to_string()],
    }
}

/// `adjustments`, an edit `imported_edit` made from the XMP `xmp` at `xmp_path`, with its AI
/// masks' bitmaps from Lightroom's `.acr`, as applying the import adds them.
#[cfg(test)]
pub(crate) fn add_imported_bitmaps(
    xmp: &str,
    adjustments: &mut Value,
    xmp_path: &Path,
) -> Result<Vec<String>, String> {
    Ok(add_lightroom_bitmaps(
        &parse_xmp(xmp)?,
        adjustments,
        xmp_path,
    ))
}

/// `apply_approved_lightroom_xmp_edits` with `prepare_masks`, which makes the AI bitmaps an
/// edit (its first argument the photo's file) still lacks, given the photo's edit before.
fn apply_approved(
    approvals: Vec<LightroomImportApproval>,
    history_label: &str,
    mut prepare_masks: impl FnMut(&str, &mut Value, &Value),
) -> Result<LightroomApplyResult, String> {
    let mut applied = 0;
    let mut skipped = 0;
    let mut applied_paths = Vec::new();

    for approval in approvals {
        let (source_path, sidecar_path) = parse_virtual_path(&approval.path);
        if approval.path.contains("?vc=") {
            skipped += 1;
            continue;
        }
        let xmp_path = resolve_xmp_path(&source_path).ok_or_else(|| {
            format!(
                "The XMP sidecar for {} is no longer available.",
                approval.path
            )
        })?;
        let content = fs::read_to_string(&xmp_path)
            .map_err(|error| format!("Could not reread {}: {error}", xmp_path.display()))?;
        let digest = blake3::hash(content.as_bytes()).to_hex().to_string();
        if digest != approval.xmp_digest {
            return Err(format!(
                "The XMP sidecar for {} changed after preview. Review it again before applying.",
                approval.path
            ));
        }
        let parsed = parse_xmp(&content)?;
        let changed_after_preview = || {
            format!(
                "The ThisIsRAW sidecar for {} changed after preview. Review it again before applying.",
                approval.path
            )
        };
        // The edit is made outside the photo's lock, since AI masks may take a while; the
        // write checks under the lock that the sidecar is still the one reviewed.
        let (metadata, sidecar_digest) = read_metadata_without_writing(&sidecar_path)?;
        if sidecar_digest != approval.sidecar_digest {
            return Err(changed_after_preview());
        }
        let target = ImportTarget::Photo {
            is_raw: is_raw_file(&source_path),
        };
        let translation = translate(&parsed, &metadata.adjustments, target);
        let changed = !translation.changes.is_empty() && {
            let mut adjustments = metadata.adjustments.clone();
            merge_patch(&mut adjustments, &translation.patch);
            if translation.patch.get("masks").is_some() {
                for warning in add_lightroom_bitmaps(&parsed, &mut adjustments, &xmp_path) {
                    log::warn!("{}: {warning}", approval.path);
                }
                prepare_masks(
                    &source_path.to_string_lossy(),
                    &mut adjustments,
                    &metadata.adjustments,
                );
            }
            crate::sidecar_store::with_stem_locks(&[&source_path], || {
                let (mut metadata, sidecar_digest) = read_metadata_without_writing(&sidecar_path)?;
                if sidecar_digest != approval.sidecar_digest {
                    return Err(changed_after_preview());
                }
                crate::edit_history::start_change(&mut metadata);
                metadata.adjustments = adjustments;
                crate::edit_history::record_change(&mut metadata, history_label);
                crate::sidecar_store::update(&approval.path, None, |stored| {
                    *stored = metadata;
                    Ok(true)
                })?;
                Ok(true)
            })?
        };
        if changed {
            applied += 1;
            applied_paths.push(approval.path);
        } else {
            skipped += 1;
        }
    }

    Ok(LightroomApplyResult {
        applied,
        skipped,
        applied_paths,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        BLACKS_RESPONSE, CLARITY_RESPONSE, DehazeVersion, HIGHLIGHTS_RESPONSE,
        HSL_LUMINANCE_RESPONSES, ImportTarget, LightroomImportApproval, MONOCHROME_MIX_KEY,
        TEXTURE_RESPONSE, Translation, WHITES_RESPONSE, apply_approved, merge_patch, parse_xmp,
        preset_adjustments, preview_lightroom_xmp_edits, translate,
    };
    use crate::image_processing::ImageMetadata;
    use crate::lightroom_curves::{LightroomSpline, region_curve, this_is_raw_curve};
    use serde_json::{Value, json};
    use std::fs;

    const RAW: ImportTarget = ImportTarget::Photo { is_raw: true };
    const JPEG: ImportTarget = ImportTarget::Photo { is_raw: false };

    const SAMPLE_XMP: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
    crs:ProcessVersion="15.4" crs:Exposure2012="+1.25" crs:Contrast2012="12"
    crs:HueAdjustmentRed="-8" crs:Temperature="5350">
   <crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>128, 140</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

    #[test]
    fn parses_attributes_and_curve_sequences() {
        let parsed = parse_xmp(SAMPLE_XMP).unwrap();
        assert_eq!(
            parsed.settings.scalars.get("Exposure2012").unwrap(),
            "+1.25"
        );
        assert_eq!(parsed.settings.lists["ToneCurvePV2012"].len(), 3);
    }

    #[test]
    fn translation_is_partial_and_preserves_unrelated_adjustments() {
        let parsed = parse_xmp(SAMPLE_XMP).unwrap();
        let current = json!({
            "exposure": 0.0,
            "masks": [{"id": "keep-me"}],
            "hsl": {"reds": {"hue": 0, "saturation": 7, "luminance": 0}}
        });
        let translation = translate(&parsed, &current, JPEG);
        let mut merged = current.clone();
        merge_patch(&mut merged, &translation.patch);

        // +1.25 stops in Lightroom is EV Shift 1.0 (1.25 stops).
        assert_eq!(merged["exposure"], json!(1.0));
        assert_eq!(merged["contrast"], json!(12.0));
        assert_eq!(merged["hsl"]["reds"]["hue"], json!(-8.0));
        assert_eq!(merged["hsl"]["reds"]["saturation"], json!(7));
        assert_eq!(merged["masks"][0]["id"], json!("keep-me"));
        // A JPEG takes no Kelvin white.
        assert!(
            !translation
                .changes
                .iter()
                .any(|change| change.source == "Temperature")
        );
    }

    #[test]
    fn a_raw_white_imports_in_kelvin_one_to_one() {
        let parsed = parse_xmp(SAMPLE_XMP).unwrap();
        let translation = translate(&parsed, &json!({ "temperature": 20 }), RAW);
        assert_eq!(translation.patch["whiteBalanceVersion"], json!(2));
        assert_eq!(translation.patch["whiteBalanceMode"], json!("custom"));
        assert_eq!(translation.patch["whiteBalanceTemperature"], json!(5350.0));
        assert_eq!(translation.patch["whiteBalanceTint"], json!(0.0));
        assert!(translation.patch.get("temperature").is_none());
        assert!(translation.warnings.iter().all(|w| !w.contains("5500 K")));

        let as_shot = parse_xmp(&SAMPLE_XMP.replace(
            "crs:Temperature=\"5350\"",
            "crs:WhiteBalance=\"As Shot\" crs:Temperature=\"5350\" crs:Tint=\"+4\"",
        ))
        .unwrap();
        let translation = translate(&as_shot, &json!({ "temperature": 20 }), RAW);
        assert_eq!(translation.patch["whiteBalanceMode"], json!("asShot"));
        assert_eq!(translation.patch["temperature"], json!(0));
        assert!(translation.patch.get("whiteBalanceTemperature").is_none());
    }

    #[test]
    fn a_jpeg_white_imports_as_relative_sliders() {
        let parsed = parse_xmp(&SAMPLE_XMP.replace(
            "crs:Temperature=\"5350\"",
            "crs:IncrementalTemperature=\"+12\" crs:IncrementalTint=\"-3\"",
        ))
        .unwrap();
        let translation = translate(&parsed, &json!({}), JPEG);
        assert_eq!(translation.patch["temperature"], json!(12.0));
        assert_eq!(translation.patch["tint"], json!(-3.0));
        assert!(translation.patch.get("whiteBalanceVersion").is_none());
    }

    /// Lightroom's Dehaze imports onto version 2, also over a version 1 Dehaze with the same
    /// value; an edit without Dehaze keeps its version (decision 18).
    #[test]
    fn lightroom_dehaze_imports_onto_version_2() {
        let parsed = parse_xmp(&SAMPLE_XMP.replace(
            "crs:Temperature=\"5350\"",
            "crs:Temperature=\"5350\" crs:Dehaze=\"+20\"",
        ))
        .unwrap();
        for current in [json!({}), json!({ "dehaze": 20.0 })] {
            let translation = translate(&parsed, &current, RAW);
            assert_eq!(translation.patch[DehazeVersion::KEY], json!(2));
        }
        let without = translate(&parse_xmp(SAMPLE_XMP).unwrap(), &json!({}), RAW);
        assert!(without.patch.get(DehazeVersion::KEY).is_none());
    }

    /// Lightroom Classic layout for an image using the Adobe Monochrome
    /// profile: the profile repeats tone-curve and clarity settings inside
    /// `crs:Look`, and only it sets grayscale.
    const PROFILE_XMP: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
    xmlns:stCamera="http://ns.adobe.com/photoshop/1.0/camera-profile"
    crs:ProcessVersion="15.4" crs:Clarity2012="-34">
   <crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>253, 245</rdf:li></rdf:Seq></crs:ToneCurvePV2012>
   <crs:ToneCurvePV2012Red><rdf:Seq><rdf:li>255, 255</rdf:li><rdf:li>0, 0</rdf:li><rdf:li>0, 10</rdf:li></rdf:Seq></crs:ToneCurvePV2012Red>
   <crs:CameraProfiles><rdf:Seq><rdf:li><rdf:Description stCamera:Model="OM-3" crs:Exposure2012="+3"/></rdf:li></rdf:Seq></crs:CameraProfiles>
   <crs:Look>
    <rdf:Description crs:Name="Adobe Monochrome" crs:Amount="1">
    <crs:Parameters>
     <rdf:Description crs:ProcessVersion="11.0" crs:Clarity2012="+8" crs:ConvertToGrayscale="True">
     <crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>64, 56</rdf:li><rdf:li>128, 128</rdf:li><rdf:li>192, 197</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012>
     </rdf:Description>
    </crs:Parameters>
    </rdf:Description>
   </crs:Look>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

    /// The points of a curve as the edit stores them.
    fn stored_points(curve: &Value) -> Vec<(f64, f64)> {
        curve
            .as_array()
            .unwrap()
            .iter()
            .map(|point| (point["x"].as_f64().unwrap(), point["y"].as_f64().unwrap()))
            .collect()
    }

    /// A look's sliders add to the user's and its curve bends beneath the user's, as Lightroom
    /// renders them; the user's own settings stay.
    #[test]
    fn a_look_joins_the_users_settings() {
        let parsed = parse_xmp(PROFILE_XMP).unwrap();
        let translation = translate(&parsed, &json!({}), JPEG);
        let mut merged = json!({});
        merge_patch(&mut merged, &translation.patch);

        // The user's Clarity −34 plus the look's +8, added in Lightroom's terms and then read
        // through Clarity's measured response.
        assert_eq!(merged["clarity"], json!(-49.8));
        assert_eq!(merged["pointCurves"]["luma"], merged["curves"]["luma"]);
        let points = stored_points(&merged["curves"]["luma"]);
        let user = LightroomSpline::new(&[(0.0, 0.0), (253.0, 245.0)]).unwrap();
        let look = LightroomSpline::new(&[
            (0.0, 0.0),
            (64.0, 56.0),
            (128.0, 128.0),
            (192.0, 197.0),
            (255.0, 255.0),
        ])
        .unwrap();
        for x in [16.0, 64.0, 128.0, 192.0, 240.0] {
            let found = this_is_raw_curve(&points, x);
            let wanted = user.value(look.value(x));
            assert!((found - wanted).abs() < 1.0, "{x}: {found} ≠ {wanted}");
        }
        assert_eq!(merged["monochrome"], json!(true));
        assert!(merged.get("exposure").is_none());
        assert_eq!(parsed.settings.scalars["ProcessVersion"], "15.4");
        assert!(
            translation
                .warnings
                .iter()
                .any(|warning| warning.contains("\"Adobe Monochrome\""))
        );
    }

    /// A look's sliders scale with its Amount, its curve weakens below Amount 1 but grows no
    /// stronger above it, and a region curve bends the luma curve with no point curve written.
    #[test]
    fn look_amount_and_region_curve() {
        let xmp = |amount: &str, splits: &str| {
            format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Contrast2012="+10" crs:ParametricDarks="+50" {splits}>
   <crs:Look><rdf:Description crs:Name="Look" crs:Amount="{amount}"><crs:Parameters>
    <rdf:Description crs:Contrast2012="+40">
     <crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>64, 32</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012>
    </rdf:Description>
   </crs:Parameters></rdf:Description></crs:Look>
  </rdf:Description>
 </rdf:RDF></x:xmpmeta>"#
            )
        };
        let translate_with = |amount: &str, splits: &str| {
            translate(&parse_xmp(&xmp(amount, splits)).unwrap(), &json!({}), JPEG)
        };
        let half = translate_with("0.5", "");
        assert_eq!(half.patch["contrast"], json!(30.0));
        let full = translate_with("1", "");
        let strong = translate_with("1.74", "");
        assert!((strong.patch["contrast"].as_f64().unwrap() - 79.6).abs() < 1e-9);
        let luma = |translation: &Translation, x: f64| {
            let points = stored_points(&translation.patch["curves"]["luma"]);
            this_is_raw_curve(&points, x)
        };
        let darks_only = region_curve([0.0, 50.0, 0.0, 0.0], 64.0);
        assert!(luma(&half, 64.0) < darks_only && luma(&full, 64.0) < luma(&half, 64.0));
        assert!((luma(&strong, 64.0) - luma(&full, 64.0)).abs() < 0.5);
        assert!(full.patch["pointCurves"]["red"].is_null());
        assert_eq!(full.patch["curveMode"], json!("point"));
        assert!(
            full.warnings
                .iter()
                .all(|warning| !warning.contains("split points"))
        );

        let moved = translate_with("1", r#"crs:ParametricShadowSplit="30""#);
        assert!(
            moved
                .warnings
                .iter()
                .any(|warning| warning.contains("split points"))
        );
    }

    #[test]
    fn raw_imports_switch_to_natural_and_non_raw_keep_their_tone_mapper() {
        let parsed = parse_xmp(SAMPLE_XMP).unwrap();

        let unedited_raw = translate(&parsed, &Value::Null, RAW);
        assert_eq!(unedited_raw.patch["toneMapper"], json!("natural"));

        let agx_raw = translate(&parsed, &json!({"toneMapper": "agx"}), RAW);
        let change = agx_raw
            .changes
            .iter()
            .find(|change| change.target == "toneMapper")
            .unwrap();
        assert_eq!(change.previous, json!("agx"));
        assert_eq!(change.proposed, json!("natural"));

        let natural_raw = translate(&parsed, &json!({"toneMapper": "natural"}), RAW);
        assert!(natural_raw.patch.get("toneMapper").is_none());

        let jpeg = translate(&parsed, &Value::Null, JPEG);
        assert!(jpeg.patch.get("toneMapper").is_none());
    }

    /// A Lightroom preset with a name, colour grading and a look, as Lightroom Classic saves
    /// it; the look's own name must not become the preset's.
    const PRESET_XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:ProcessVersion="15.4" crs:Exposure2012="+1.25" crs:Shadows2012="+20"
   crs:HueAdjustmentBlue="-20" crs:WhiteBalance="Custom" crs:Temperature="6000" crs:Tint="+5"
   crs:SplitToningShadowHue="220" crs:SplitToningShadowSaturation="12"
   crs:ColorGradeMidtoneLum="-8" crs:ColorGradeBlending="40" crs:SplitToningBalance="+10"
   crs:SharpenRadius="+1.0">
   <crs:Name><rdf:Alt><rdf:li xml:lang="x-default">Warm Matte</rdf:li></rdf:Alt></crs:Name>
   <crs:Look>
    <rdf:Description crs:Name="Adobe Color" crs:Amount="1"/>
   </crs:Look>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

    #[test]
    fn presets_translate_as_edits_do() {
        let (name, preset) = preset_adjustments(PRESET_XMP).unwrap();
        assert_eq!(name.as_deref(), Some("Warm Matte"));

        let parsed = parse_xmp(PRESET_XMP).unwrap();
        let edit = translate(&parsed, &Value::Null, RAW).patch;
        for key in [
            "exposure",
            "shadows",
            "hsl",
            "colorGrading",
            "whiteBalanceTemperature",
        ] {
            assert_eq!(preset[key], edit[key], "{key}");
        }
        assert_eq!(preset["exposure"], json!(1.0));
        assert_eq!(preset["shadows"], json!(20.0));
        assert_eq!(preset["hsl"]["blues"]["hue"], json!(-20.0));
        assert_eq!(
            preset["colorGrading"],
            json!({
                "shadows": { "hue": 220.0, "saturation": 12.0 },
                "midtones": { "luminance": -8.0 },
                "blending": 40.0,
                "balance": 10.0,
            })
        );
        // The photo's tone mapper is its own; settings ThisIsRAW has no control for are left out.
        assert!(preset.get("toneMapper").is_none());
        assert!(preset.get("sharpenRadius").is_none());
    }

    #[test]
    fn a_preset_keeps_its_kelvin_white_and_falls_back_to_relative_sliders() {
        let (_, kelvin) = preset_adjustments(PRESET_XMP).unwrap();
        assert_eq!(kelvin["whiteBalanceTemperature"], json!(6000.0));
        assert!(kelvin.get("temperature").is_none());

        let relative = PRESET_XMP.replace(
            r#"crs:WhiteBalance="Custom" crs:Temperature="6000" crs:Tint="+5""#,
            r#"crs:IncrementalTemperature="+12""#,
        );
        let (_, relative) = preset_adjustments(&relative).unwrap();
        assert_eq!(relative["temperature"], json!(12.0));
        assert!(relative.get("whiteBalanceTemperature").is_none());
    }

    #[test]
    fn text_without_xmp_is_an_empty_preset() {
        let (name, preset) = preset_adjustments("s = { title = \"Old\" }").unwrap();
        assert_eq!(name, None);
        assert_eq!(preset, json!({}));
    }

    /// Lightroom's Highlights, Whites and Blacks are read through their measured responses,
    /// between the measured points too; Shadows stays one to one.
    #[test]
    fn tone_sliders_follow_their_measured_responses() {
        let xmp = |value: &str| {
            settings_xmp(&format!(
                r#"crs:Highlights2012="{value}" crs:Whites2012="{value}" crs:Blacks2012="{value}" crs:Shadows2012="+40""#
            ))
        };
        for (lightroom, highlights, whites, blacks) in [
            ("-100", -40.0, -62.0, -73.0),
            ("-75", -30.0, -49.0, -45.5),
            ("+25", 9.0, 9.0, 7.0),
            ("+75", 25.0, 57.0, 36.0),
        ] {
            let (_, preset) = preset_adjustments(&xmp(lightroom)).unwrap();
            assert_eq!(preset["highlights"], highlights, "Highlights {lightroom}");
            assert_eq!(preset["whites"], whites, "Whites {lightroom}");
            assert_eq!(preset["blacks"], blacks, "Blacks {lightroom}");
            assert_eq!(preset["shadows"], 40.0);
        }
    }

    /// Clarity, Texture and HSL Luminance are read through their measured responses, between
    /// the measured points too; Vibrance, Saturation and HSL Saturation stay one to one.
    #[test]
    fn detail_and_colour_sliders_follow_their_measured_responses() {
        let xmp = settings_xmp(
            r#"crs:Clarity2012="-50" crs:Texture="+75" crs:Vibrance="+25" crs:Saturation="+30" crs:SaturationAdjustmentBlue="+100" crs:LuminanceAdjustmentGreen="-25""#,
        );
        let (_, preset) = preset_adjustments(&xmp).unwrap();
        assert_eq!(preset["clarity"], json!(-93.0));
        // Halfway between +50 (+26) and +100 (+45).
        assert_eq!(preset["structure"], json!(35.5));
        assert_eq!(preset["hsl"]["greens"]["luminance"], json!(-7.0));
        assert_eq!(preset["vibrance"], json!(25.0));
        assert_eq!(preset["saturation"], json!(30.0));
        assert_eq!(preset["hsl"]["blues"]["saturation"], json!(100.0));
    }

    /// Every measured response keeps 0 at 0, rises with Lightroom's value and stays within
    /// ThisIsRAW's range, so no Lightroom value turns the other way or past a slider's end.
    #[test]
    fn measured_responses_rise_from_zero_within_range() {
        let tables = [
            HIGHLIGHTS_RESPONSE,
            WHITES_RESPONSE,
            BLACKS_RESPONSE,
            CLARITY_RESPONSE,
            TEXTURE_RESPONSE,
        ]
        .into_iter()
        .chain(HSL_LUMINANCE_RESPONSES);
        for table in tables {
            assert!(table.contains(&(0.0, 0.0)), "{table:?}");
            assert!(
                table
                    .windows(2)
                    .all(|pair| pair[0].0 < pair[1].0 && pair[0].1 <= pair[1].1),
                "{table:?}"
            );
            assert!(
                table
                    .iter()
                    .all(|(_, value)| (-100.0..=100.0).contains(value)),
                "{table:?}"
            );
        }
    }

    /// An XMP holding just `settings` (`crs:` attributes).
    fn settings_xmp(settings: &str) -> String {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {settings}/></rdf:RDF></x:xmpmeta>"#
        )
    }

    /// On a raw photo and in a preset, Lightroom's own Sharpening 40 and Color Noise Reduction
    /// 25 become ThisIsRAW's 0 and only the part above them is translated; a JPEG's start at 0
    /// in Lightroom too and translate whole.
    #[test]
    fn lightroom_capture_defaults_become_this_is_raws() {
        let patch = |settings: &str, target| {
            translate(
                &parse_xmp(&settings_xmp(settings)).unwrap(),
                &json!({}),
                target,
            )
            .patch
        };
        let defaults = r#"crs:Sharpness="40" crs:ColorNoiseReduction="25""#;
        let raised = r#"crs:Sharpness="100" crs:ColorNoiseReduction="45""#;
        for target in [RAW, ImportTarget::Preset] {
            let at_defaults = patch(defaults, target);
            assert_eq!(at_defaults["sharpness"], 0.0);
            assert_eq!(at_defaults["colorNoiseReduction"], 0.0);
            let above = patch(raised, target);
            assert_eq!(above["sharpness"], 40.0);
            assert_eq!(above["colorNoiseReduction"], 20.0);
            assert_eq!(patch(r#"crs:Sharpness="10""#, target)["sharpness"], 0.0);
        }
        let jpeg = patch(defaults, JPEG);
        assert!((jpeg["sharpness"].as_f64().unwrap() - 80.0 / 3.0).abs() < 1e-9);
        assert_eq!(jpeg["colorNoiseReduction"], 25.0);
    }

    /// Vignette and grain shape sliders are left out while their Amount is 0 or not written.
    #[test]
    fn shape_sliders_need_their_amount() {
        let patch = |settings: &str| {
            translate(
                &parse_xmp(&settings_xmp(settings)).unwrap(),
                &json!({}),
                RAW,
            )
            .patch
        };
        let shapes = r#"crs:PostCropVignetteMidpoint="20" crs:PostCropVignetteFeather="70" crs:PostCropVignetteRoundness="10" crs:GrainSize="40" crs:GrainFrequency="60""#;
        for amounts in [r#"crs:PostCropVignetteAmount="0" crs:GrainAmount="0""#, ""] {
            let without = patch(&format!("{amounts} {shapes}"));
            for key in [
                "vignetteMidpoint",
                "vignetteFeather",
                "vignetteRoundness",
                "grainSize",
                "grainRoughness",
            ] {
                assert!(without.get(key).is_none(), "{key} with {amounts:?}");
            }
        }
        let with = patch(&format!(
            r#"crs:PostCropVignetteAmount="-30" crs:GrainAmount="25" {shapes}"#
        ));
        assert_eq!(with["vignetteAmount"], -30.0);
        assert_eq!(with["vignetteMidpoint"], 20.0);
        assert_eq!(with["vignetteRoundness"], 10.0);
        assert_eq!(with["grainSize"], 40.0);
        assert_eq!(with["grainRoughness"], 60.0);
    }

    /// An enabled lens profile becomes the automatic Lensfun profile (version 2) with
    /// Lightroom's Amounts, and Remove Chromatic Aberration turns on TCA; a profile left off
    /// changes nothing, and a preset takes no lens settings.
    #[test]
    fn lens_profile_imports_as_the_automatic_profile() {
        let translated = |settings: &str, target| {
            translate(
                &parse_xmp(&settings_xmp(settings)).unwrap(),
                &json!({ "lensCorrectionMode": "manual" }),
                target,
            )
        };
        let on = r#"crs:LensProfileEnable="1" crs:LensProfileDistortionScale="80" crs:LensProfileVignettingScale="120" crs:AutoLateralCA="1""#;
        let patch = translated(on, RAW).patch;
        assert_eq!(patch["lensCorrectionMode"], "auto");
        assert_eq!(patch["lensCorrectionVersion"], 2);
        assert_eq!(patch["lensDistortionEnabled"], true);
        assert_eq!(patch["lensVignetteEnabled"], true);
        assert_eq!(patch["lensTcaEnabled"], true);
        assert_eq!(patch["lensDistortionAmount"], 80.0);
        assert_eq!(patch["lensVignetteAmount"], 120.0);

        let chromatic_aberration = translated(r#"crs:AutoLateralCA="1""#, RAW).patch;
        assert_eq!(chromatic_aberration["lensCorrectionMode"], "auto");
        assert_eq!(chromatic_aberration["lensDistortionEnabled"], false);
        assert_eq!(chromatic_aberration["lensVignetteEnabled"], false);
        assert_eq!(chromatic_aberration["lensTcaEnabled"], true);

        let off = r#"crs:LensProfileEnable="0" crs:LensProfileDistortionScale="80" crs:AutoLateralCA="0""#;
        assert_eq!(translated(off, RAW).patch, json!({}));
        assert_eq!(translated(on, ImportTarget::Preset).patch, json!({}));
    }

    /// Lightroom's B&W Mix imports as the ThisIsRAW values giving the same stops
    /// (`GRAY_MIXER_RESPONSES` over `BAND_PEAK_SHARES`), for black-and-white and colour edits alike; a black-and-white
    /// edit adds the plain conversion's lifts. A photo's 0 where its edit has no mix is no
    /// change, a preset keeps it.
    #[test]
    fn black_and_white_mix_imports_through_measured_responses() {
        let mix = r#"crs:GrayMixerRed="+30" crs:GrayMixerBlue="-60" crs:GrayMixerGreen="0" crs:GrayMixerOrange="-150""#;
        let translated = |settings: &str, current: Value, target| {
            translate(
                &parse_xmp(&settings_xmp(settings)).unwrap(),
                &current,
                target,
            )
            .patch
        };

        let black_and_white = translated(
            &format!(r#"crs:ConvertToGrayscale="True" {mix}"#),
            json!({}),
            RAW,
        );
        assert_eq!(black_and_white["monochrome"], true);
        // Red +30: 0.94 stops (3/5 of +50's 1.57), less the red lift 0.15, over red's peak
        // share 0.79, is 1.0 of +3.5 stops: 29. Blue −60: −3.06 stops (a fifth of the way from
        // −50's −2.33 to −100's black), plus the blue lift 0.49, over 0.97, is −2.65 of −6: −44.
        // Orange's −150 clamps to −100, black. Aqua has no slider but a lift of −0.13 stops: −2.
        assert_eq!(
            black_and_white[MONOCHROME_MIX_KEY],
            json!({ "reds": 29.0, "blues": -44.0, "oranges": -100.0, "aquas": -2.0 })
        );

        // A colour edit takes no lifts.
        let colour = translated(mix, json!({}), RAW);
        assert!(colour.get("monochrome").is_none());
        assert_eq!(
            colour[MONOCHROME_MIX_KEY],
            json!({ "reds": 34.0, "blues": -53.0, "oranges": -100.0 })
        );

        // Re-importing sets a band back to Lightroom's 0.
        let reimported = translated(mix, json!({ MONOCHROME_MIX_KEY: { "greens": 40 } }), RAW);
        assert_eq!(reimported[MONOCHROME_MIX_KEY]["greens"], 0.0);
        let preset = translated(mix, Value::Null, ImportTarget::Preset);
        assert_eq!(preset[MONOCHROME_MIX_KEY]["greens"], 0.0);
    }

    /// A preset saved by Lightroom Classic 15 with Treatment & Profile (Adobe Monochrome) and
    /// B&W Mix (owner, 2026-12-23): no `ConvertToGrayscale` anywhere, the profile a stub.
    const STUBBED_MONOCHROME_PRESET: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:PresetType="Normal" crs:SupportsAmount2="True" crs:SupportsAmount="True"
   crs:SupportsMonochrome="True" crs:Version="19.1" crs:ProcessVersion="15.4"
   crs:GrayMixerRed="-4" crs:GrayMixerOrange="0" crs:GrayMixerYellow="+34"
   crs:GrayMixerGreen="+42" crs:GrayMixerAqua="0" crs:GrayMixerBlue="-50"
   crs:GrayMixerPurple="0" crs:GrayMixerMagenta="0" crs:HasSettings="True">
   <crs:Name><rdf:Alt><rdf:li xml:lang="x-default">bt tir test</rdf:li></rdf:Alt></crs:Name>
   <crs:Look>
    <rdf:Description crs:Name="Adobe Monochrome" crs:Amount="1"
     crs:SupportsAmount="false" crs:SupportsMonochrome="false" crs:Stubbed="true">
    <crs:Group><rdf:Alt><rdf:li xml:lang="x-default">Profiles</rdf:li></rdf:Alt></crs:Group>
    </rdf:Description>
   </crs:Look>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

    /// A stubbed black-and-white profile turns the preset black and white by its name, and
    /// the warning says its curve and settings were not imported.
    #[test]
    fn a_stubbed_monochrome_profile_turns_a_preset_black_and_white() {
        let (name, preset) = preset_adjustments(STUBBED_MONOCHROME_PRESET).unwrap();
        assert_eq!(name.as_deref(), Some("bt tir test"));
        assert_eq!(preset["monochrome"], true);
        // Blue −50: −2.33 stops plus the lift 0.49, over blue's share 0.97, is −1.90 of −6;
        // Green +42: 0.70 of +3.5 (green's share is 1).
        assert_eq!(preset[MONOCHROME_MIX_KEY]["blues"], -32.0);
        assert_eq!(preset[MONOCHROME_MIX_KEY]["greens"], 20.0);

        let parsed = parse_xmp(STUBBED_MONOCHROME_PRESET).unwrap();
        let warnings = translate(&parsed, &Value::Null, ImportTarget::Preset).warnings;
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("only named here"))
        );

        // A colour profile's stub, or the user's own "False", leaves the preset in colour.
        let colour = STUBBED_MONOCHROME_PRESET.replace("Adobe Monochrome", "Adobe Landscape");
        assert!(
            preset_adjustments(&colour)
                .unwrap()
                .1
                .get("monochrome")
                .is_none()
        );
        let switched_off = STUBBED_MONOCHROME_PRESET.replace(
            r#"crs:HasSettings="True""#,
            r#"crs:HasSettings="True" crs:ConvertToGrayscale="False""#,
        );
        assert!(
            preset_adjustments(&switched_off)
                .unwrap()
                .1
                .get("monochrome")
                .is_none()
        );
    }

    #[test]
    fn monochrome_profiles_are_known_by_name() {
        for name in [
            "Adobe Monochrome",
            "B&W 03",
            "Camera Monochrome",
            "Camera ACROS+R Filter",
            "Camera Monotone",
        ] {
            assert!(super::is_monochrome_profile(name), "{name}");
        }
        for name in [
            "Adobe Standard",
            "Adobe Color",
            "Vintage 02",
            "Camera Classic Chrome",
        ] {
            assert!(!super::is_monochrome_profile(name), "{name}");
        }
    }

    /// A black-and-white profile's own mix counts where the user wrote none.
    #[test]
    fn the_users_black_and_white_mix_wins_over_the_profiles() {
        let xmp = PROFILE_XMP
            .replace(
                r#"crs:ConvertToGrayscale="True">"#,
                r#"crs:ConvertToGrayscale="True" crs:GrayMixerRed="+20" crs:GrayMixerBlue="+10">"#,
            )
            .replace(
                r#"crs:Clarity2012="-34">"#,
                r#"crs:Clarity2012="-34" crs:GrayMixerBlue="-40">"#,
            );
        let patch = translate(&parse_xmp(&xmp).unwrap(), &json!({}), RAW).patch;
        // The profile's Red +20 (0.63 stops less the lift 0.15, over 0.79: 17) and the user's
        // Blue −40 (−1.86 stops plus the lift 0.49, over 0.97: −24); aqua takes its lift alone.
        assert_eq!(
            patch[MONOCHROME_MIX_KEY],
            json!({ "reds": 17.0, "blues": -24.0, "aquas": -2.0 })
        );
    }

    /// Lightroom ignores the Color Mixer in black and white, so a black-and-white import leaves
    /// its HSL out, with a note when any was moved; a colour import keeps it.
    #[test]
    fn black_and_white_imports_leave_hsl_out() {
        let hsl = r#"crs:SaturationAdjustmentBlue="+40" crs:LuminanceAdjustmentRed="-20""#;
        let translated = |settings: &str| {
            translate(
                &parse_xmp(&settings_xmp(settings)).unwrap(),
                &json!({}),
                RAW,
            )
        };
        let note = |translation: &Translation| {
            translation
                .warnings
                .iter()
                .any(|warning| warning.contains("ignores the Color Mixer"))
        };

        let black_and_white = translated(&format!(r#"crs:ConvertToGrayscale="True" {hsl}"#));
        assert!(black_and_white.patch.get("hsl").is_none());
        assert!(note(&black_and_white));

        let plain = translated(r#"crs:ConvertToGrayscale="True" crs:SaturationAdjustmentBlue="0""#);
        assert!(!note(&plain));

        let colour = translated(hsl);
        assert_eq!(colour.patch["hsl"]["blues"]["saturation"], 40.0);
        assert!(!note(&colour));
    }

    /// Lightroom's masks join the edit with a review line each (Plan item 162); importing the
    /// same edit again proposes nothing, and the user's own masks stay.
    #[test]
    fn masks_import_once_beside_the_users_own() {
        let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
 crs:ProcessVersion="15.4" tiff:ImageWidth="6000" tiff:ImageLength="4000" tiff:Orientation="1">
<crs:MaskGroupBasedCorrections><rdf:Seq><rdf:li><rdf:Description crs:What="Correction" crs:CorrectionName="Sky" crs:CorrectionSyncID="S1" crs:LocalDehaze="0.2">
<crs:CorrectionMasks><rdf:Seq><rdf:li crs:What="Mask/Gradient" crs:MaskBlendMode="0" crs:MaskValue="1" crs:ZeroX="0.5" crs:ZeroY="0.6" crs:FullX="0.5" crs:FullY="0.2"/></rdf:Seq></crs:CorrectionMasks>
</rdf:Description></rdf:li></rdf:Seq></crs:MaskGroupBasedCorrections></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let parsed = parse_xmp(xmp).unwrap();
        let current = json!({ "masks": [{ "id": "mine", "name": "My mask" }] });
        let translation = translate(&parsed, &current, RAW);
        assert!(
            !translation.warnings.iter().any(|w| w.contains("mask")),
            "{:?}",
            translation.warnings
        );
        let masks = translation.patch["masks"].as_array().unwrap();
        assert_eq!(masks.len(), 2);
        assert_eq!(masks[0]["id"], json!("mine"));
        assert_eq!(masks[1]["subMasks"][0]["type"], json!("linear"));
        let line = translation
            .changes
            .iter()
            .find(|change| change.target == "masks")
            .unwrap();
        assert_eq!(line.source, "Mask \"Sky\"");
        assert_eq!(line.proposed, json!("linear"));
        assert_eq!(translation.patch[DehazeVersion::KEY], json!(2));

        let mut imported = current.clone();
        merge_patch(&mut imported, &translation.patch);
        let again = translate(&parsed, &imported, RAW);
        assert!(again.patch.get("masks").is_none());
        assert!(!again.changes.iter().any(|change| change.target == "masks"));
    }

    /// Crop and Transform are not imported: the warning names them only when the edit moves
    /// them, since Lightroom writes their defaults on every edit.
    #[test]
    fn geometry_is_warned_only_when_used() {
        let warned = |settings: &str| {
            translate(
                &parse_xmp(&settings_xmp(settings)).unwrap(),
                &json!({}),
                RAW,
            )
            .warnings
            .iter()
            .any(|warning| warning.contains("crop"))
        };
        let defaults = r#"crs:HasCrop="False" crs:CropAngle="0" crs:PerspectiveUpright="0" crs:PerspectiveVertical="0" crs:PerspectiveScale="100""#;
        assert!(!warned(defaults));
        for used in [
            r#"crs:HasCrop="True""#,
            r#"crs:CropAngle="1.5""#,
            r#"crs:PerspectiveUpright="2""#,
            r#"crs:PerspectiveVertical="-12""#,
            r#"crs:PerspectiveScale="95""#,
        ] {
            assert!(warned(used), "{used}");
        }
    }

    /// An edit made before Process Version 2012 is warned about, naming the old settings it
    /// moves; edits from Process Version 2012 on are not.
    #[test]
    fn old_process_versions_are_warned_with_their_moved_settings() {
        let old_process = |xmp: &str| {
            translate(&parse_xmp(xmp).unwrap(), &json!({}), RAW)
                .warnings
                .into_iter()
                .find(|warning| warning.contains("Process Version"))
        };
        let with_curve = |settings: &str, points: &str| {
            format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {settings}><crs:ToneCurve><rdf:Seq>{points}</rdf:Seq></crs:ToneCurve></rdf:Description></rdf:RDF></x:xmpmeta>"#
            )
        };
        let straight = "<rdf:li>0, 0</rdf:li><rdf:li>255, 255</rdf:li>";
        let bent = "<rdf:li>0, 0</rdf:li><rdf:li>128, 150</rdf:li><rdf:li>255, 255</rdf:li>";

        let settings = r#"crs:ProcessVersion="5.7" crs:Exposure="+0.50" crs:Contrast="0" crs:Shadows="5" crs:FillLight="20" crs:Clarity="0""#;
        assert_eq!(
            old_process(&with_curve(settings, bent)).unwrap(),
            "This edit uses Lightroom's Process Version 2010: its Exposure, Blacks, Fill Light and Tone Curve were not imported. For a closer result, update the photo to the current process version in Lightroom and import again."
        );
        assert!(
            old_process(&with_curve(settings, straight))
                .unwrap()
                .contains("its Exposure, Blacks and Fill Light were not imported")
        );
        assert!(
            old_process(&settings_xmp(
                r#"crs:ProcessVersion="5.0" crs:Brightness="+50""#
            ))
            .unwrap()
            .contains("Process Version 2003: its Brightness was not imported")
        );
        assert!(
            old_process(&settings_xmp(
                r#"crs:ProcessVersion="5.7" crs:Exposure="0""#
            ))
            .unwrap()
            .contains("only its other settings were imported")
        );
        for current in [
            r#"crs:ProcessVersion="6.7""#,
            r#"crs:ProcessVersion="15.4""#,
            "",
        ] {
            let xmp = settings_xmp(&format!(r#"{current} crs:Exposure="+1""#));
            assert_eq!(old_process(&xmp), None, "{current}");
        }
    }

    #[test]
    fn curve_points_are_sorted_and_unique() {
        let parsed = parse_xmp(PROFILE_XMP).unwrap();
        let translation = translate(&parsed, &json!({}), JPEG);

        assert_eq!(
            translation.patch["curves"]["red"],
            json!([{"x": 0.0, "y": 0.0}, {"x": 255.0, "y": 255.0}])
        );
    }

    #[test]
    fn preview_is_read_only_and_approval_merges_existing_sidecar() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("photo.dng");
        let xmp = folder.path().join("photo.xmp");
        let sidecar = folder.path().join("photo.dng.tirdata");
        fs::write(&image, []).unwrap();
        fs::write(&xmp, SAMPLE_XMP).unwrap();
        let metadata = ImageMetadata {
            adjustments: json!({"exposure": 0.0, "masks": [{"id": "preserved"}]}),
            ..ImageMetadata::default()
        };
        fs::write(&sidecar, serde_json::to_vec_pretty(&metadata).unwrap()).unwrap();
        let original_sidecar = fs::read(&sidecar).unwrap();
        let original_xmp = fs::read(&xmp).unwrap();

        let mut previews = preview_lightroom_xmp_edits(vec![image.to_string_lossy().into_owned()]);
        let preview = previews.pop().unwrap();
        assert!(preview.error.is_none());
        assert!(!preview.changes.is_empty());
        assert_eq!(fs::read(&sidecar).unwrap(), original_sidecar);
        assert_eq!(fs::read(&xmp).unwrap(), original_xmp);

        let result = apply_approved(
            vec![LightroomImportApproval {
                path: image.to_string_lossy().into_owned(),
                xmp_digest: preview.xmp_digest.unwrap(),
                sidecar_digest: preview.sidecar_digest.unwrap(),
            }],
            "Lightroom import",
            |_, _, _| panic!("no masks to prepare"),
        )
        .unwrap();
        assert_eq!(result.applied, 1);
        assert_eq!(result.applied_paths, vec![image.to_string_lossy()]);

        let mut updated: ImageMetadata =
            serde_json::from_slice(&fs::read(&sidecar).unwrap()).unwrap();
        assert_eq!(updated.adjustments["exposure"], json!(1.0));
        assert_eq!(updated.adjustments["masks"][0]["id"], json!("preserved"));
        assert_eq!(updated.adjustments["toneMapper"], json!("natural"));
        let history = crate::edit_history::summary(&mut updated);
        assert_eq!(history.steps.len(), 2);
        assert_eq!(history.steps[1].label, "Lightroom import");
        assert_eq!(history.position, 1);
        assert_eq!(fs::read(&xmp).unwrap(), original_xmp);
    }

    /// An AI mask without Lightroom's bitmap beside the photo is warned in the review, made by
    /// ThisIsRAW when applied, and not proposed again once its bitmap is stored.
    #[test]
    fn ai_masks_get_a_bitmap_when_applied() {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("photo.dng");
        let xmp = folder.path().join("photo.xmp");
        fs::write(&image, []).unwrap();
        fs::write(
            &xmp,
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
 crs:ProcessVersion="15.4" tiff:ImageWidth="6000" tiff:ImageLength="4000" tiff:Orientation="1">
<crs:MaskGroupBasedCorrections><rdf:Seq><rdf:li><rdf:Description crs:What="Correction" crs:CorrectionName="Subject" crs:CorrectionSyncID="S1" crs:LocalExposure2012="0.25">
<crs:CorrectionMasks><rdf:Seq><rdf:li crs:What="Mask/Image" crs:MaskName="Subject 1" crs:MaskSubType="1" crs:MaskValue="1" crs:MaskDigest="AB12"/></rdf:Seq></crs:CorrectionMasks>
</rdf:Description></rdf:li></rdf:Seq></crs:MaskGroupBasedCorrections></rdf:Description></rdf:RDF></x:xmpmeta>"#,
        )
        .unwrap();
        let path = image.to_string_lossy().into_owned();
        let preview = preview_lightroom_xmp_edits(vec![path.clone()])
            .pop()
            .unwrap();
        assert!(
            preview
                .warnings
                .iter()
                .any(|warning| warning.contains("ThisIsRAW's AI makes it")),
            "{:?}",
            preview.warnings
        );
        let mut prepared = 0;
        let result = apply_approved(
            vec![LightroomImportApproval {
                path: path.clone(),
                xmp_digest: preview.xmp_digest.unwrap(),
                sidecar_digest: preview.sidecar_digest.unwrap(),
            }],
            "Lightroom import",
            |photo, adjustments, _| {
                prepared += 1;
                assert_eq!(photo, path);
                let part = &mut adjustments["masks"][0]["subMasks"][0]["parameters"];
                part["maskDataBase64"] = json!("data:made");
            },
        )
        .unwrap();
        assert_eq!((result.applied, prepared), (1, 1));
        let sidecar = folder.path().join("photo.dng.tirdata");
        let stored: ImageMetadata = serde_json::from_slice(&fs::read(&sidecar).unwrap()).unwrap();
        let part = &stored.adjustments["masks"][0]["subMasks"][0];
        assert_eq!(part["type"], json!("ai-foreground"));
        assert_eq!(part["parameters"]["maskDataBase64"], json!("data:made"));

        let again = preview_lightroom_xmp_edits(vec![path]).pop().unwrap();
        assert!(
            !again.changes.iter().any(|change| change.target == "masks"),
            "{:?}",
            again.changes
        );
    }
}
