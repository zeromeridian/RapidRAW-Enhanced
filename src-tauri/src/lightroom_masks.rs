//! Lightroom Classic's masks (`crs:MaskGroupBasedCorrections`) as ThisIsRAW masks, for Import
//! Lightroom Edits (Plan item 162, `LIGHTROOM_MASKS_PLAN.md`).
//!
//! A Lightroom mask (a "correction") holds its local sliders and a list of components. Each
//! becomes a ThisIsRAW mask with the components ThisIsRAW can draw; a mask with a component it
//! cannot draw is imported hidden, with a warning, so its area is never wrong (owner decision
//! 4). Lightroom places components in fractions of the photo as the sensor holds it, uncropped;
//! ThisIsRAW in pixels of the photo turned upright.

use std::collections::HashMap;

use image::GrayImage;
use quick_xml::Reader;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use rayon::prelude::*;
use serde_json::{Map, Value, json};

use crate::adjustment_utils::SUB_MASK_DATA_KEYS;
use crate::ai_commands::{MASK_GEOMETRY_PARAMETERS, MaskGeometry, encode_to_base64_png};
use crate::image_processing::EV_SHIFT_SCALE;
use crate::lightroom_acr::AcrMasks;
use crate::lightroom_xmp::{
    BLACKS_RESPONSE, CLARITY_RESPONSE, HIGHLIGHTS_RESPONSE, SHARPENING_SCALE, Scale,
    TEXTURE_RESPONSE, WHITES_RESPONSE, curve_points, lightroom_spline, local_name,
};
use crate::mask_generation::bilinear_mask_value;

/// The stored `MaskContainer` field that names the Lightroom mask (`crs:CorrectionSyncID`) a
/// ThisIsRAW mask was imported from, so importing again replaces it and keeps the user's own
/// masks (owner decision 7).
pub(crate) const LIGHTROOM_ID_KEY: &str = "lightroomId";

/// Stops of Lightroom's local Exposure per unit of `crs:LocalExposure2012`: the slider's ±4 EV
/// is written as ±1, as the other local sliders write ±100 (to confirm with the owner's test
/// photo, plan "Owner inputs").
const LOCAL_EXPOSURE_STOPS: f64 = 4.0;

/// The photo a preset's masks are placed on: Lightroom's preset holds fractions, ThisIsRAW's
/// preset pixels with their `imageSize`, fitted to each photo it is applied to (Plan item 91).
const PRESET_FRAME: PhotoFrame = PhotoFrame {
    width: 3000.0,
    height: 2000.0,
    orientation: 1,
};

/// An XML element of the mask block, as written.
#[derive(Debug, Default)]
struct Node {
    name: String,
    attributes: HashMap<String, String>,
    children: Vec<Node>,
    text: String,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    /// The items of the `rdf:Seq` (or `Bag`, `Alt`) this property holds.
    fn items(&self) -> impl Iterator<Item = &Node> {
        self.children
            .iter()
            .filter(|child| matches!(child.name.as_str(), "Seq" | "Bag" | "Alt"))
            .flat_map(|list| list.children.iter().filter(|item| item.name == "li"))
    }

    /// The fields and properties of a structure written as `<rdf:li>` with attributes, as
    /// `<rdf:li rdf:parseType="Resource">` with elements, or as `<rdf:li>` holding an
    /// `<rdf:Description>`: simple values become fields, the rest stay properties.
    fn resource(&self) -> Resource<'_> {
        let node = self.child("Description").unwrap_or(self);
        let mut fields: HashMap<String, String> = node
            .attributes
            .iter()
            .filter(|(key, _)| key.as_str() != "parseType")
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let mut properties = Vec::new();
        for child in &node.children {
            if child.children.is_empty() && child.attributes.is_empty() {
                fields.insert(child.name.clone(), child.text.clone());
            } else {
                properties.push(child);
            }
        }
        Resource { fields, properties }
    }
}

struct Resource<'a> {
    fields: HashMap<String, String>,
    properties: Vec<&'a Node>,
}

impl Resource<'_> {
    fn property(&self, name: &str) -> Option<&Node> {
        self.properties
            .iter()
            .copied()
            .find(|property| property.name == name)
    }
}

/// A Lightroom mask: its local sliders (`crs:Local…`) and other fields, and its components.
#[derive(Debug, Default)]
pub(crate) struct Correction {
    fields: HashMap<String, String>,
    /// Its tone curve's points (`crs:MainCurve`), when it has one.
    curve: Vec<String>,
    /// The names of its other curves (`…Curve` properties), which are not imported yet.
    other_curves: Vec<String>,
    components: Vec<Component>,
}

/// A component of a Lightroom mask (`crs:What`, e.g. `Mask/CircularGradient`).
#[derive(Debug, Default)]
struct Component {
    fields: HashMap<String, String>,
    /// Its range settings (`crs:CorrectionRangeMask`): a range component's tones or colours,
    /// or, written by Lightroom before its masking panel, the range a shape is limited to.
    range: Option<HashMap<String, String>>,
    /// The corners of the box drawn for an AI Object (`crs:Gesture`, a `Mask/Polygon`), in
    /// fractions of the sensor's picture.
    polygon: Vec<(f64, f64)>,
}

fn component(item: &Node) -> Component {
    let resource = item.resource();
    let polygon = resource
        .property("Gesture")
        .into_iter()
        .flat_map(Node::items)
        .flat_map(|gesture| {
            let gesture = gesture.resource();
            if gesture.fields.get("What").map(String::as_str) != Some("Mask/Polygon") {
                return Vec::new();
            }
            let points: Vec<(f64, f64)> = gesture
                .property("Points")
                .into_iter()
                .flat_map(Node::items)
                .filter_map(|point| {
                    let point = point.resource().fields;
                    Some((number(&point, "X")?, number(&point, "Y")?))
                })
                .collect();
            points
        })
        .collect();
    Component {
        range: resource
            .property("CorrectionRangeMask")
            .map(|range| range.resource().fields),
        fields: resource.fields,
        polygon,
    }
}

fn correction(item: &Node) -> Correction {
    let resource = item.resource();
    let list = |name: &str| resource.property(name).into_iter().flat_map(Node::items);
    Correction {
        curve: list("MainCurve").map(|point| point.text.clone()).collect(),
        other_curves: resource
            .properties
            .iter()
            .map(|property| property.name.clone())
            .filter(|name| name.ends_with("Curve") && name != "MainCurve")
            .collect(),
        components: list("CorrectionMasks").map(component).collect(),
        fields: resource.fields,
    }
}

fn start_node(element: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Result<Node, String> {
    let mut node = Node {
        name: local_name(element.name().as_ref()),
        ..Node::default()
    };
    for attribute in element.attributes().flatten() {
        let key = local_name(attribute.key.as_ref());
        let value = attribute
            .decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
            .map_err(|error| format!("Could not decode XMP attribute {key}: {error}"))?;
        node.attributes.insert(key, value.into_owned());
    }
    Ok(node)
}

/// The photo's own Lightroom masks: the `crs:MaskGroupBasedCorrections` of the main
/// `rdf:Description`. Those inside an applied preset or look (`crs:Preset`, `crs:Look`) are
/// the preset as it was saved, and healing spots (`crs:RetouchAreas`) are not masks.
pub(crate) fn parse_corrections(content: &str) -> Result<Vec<Correction>, String> {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(true);
    let mut path: Vec<String> = Vec::new();
    // The mask block's elements being read, innermost last.
    let mut open: Vec<Node> = Vec::new();
    let mut corrections = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                let node = start_node(&element, &reader)?;
                let is_block = open.is_empty()
                    && node.name == "MaskGroupBasedCorrections"
                    && path
                        .iter()
                        .skip_while(|name| *name != "RDF")
                        .skip(1)
                        .eq(["Description"].iter());
                path.push(node.name.clone());
                if is_block || !open.is_empty() {
                    open.push(node);
                }
            }
            Ok(Event::Empty(element)) => {
                if let Some(parent) = open.last_mut() {
                    parent.children.push(start_node(&element, &reader)?);
                }
            }
            Ok(Event::Text(text)) => {
                if let Some(node) = open.last_mut() {
                    node.text = text
                        .decode()
                        .map_err(|error| format!("Could not decode XMP text: {error}"))?
                        .trim()
                        .to_string();
                }
            }
            Ok(Event::End(_)) => {
                path.pop();
                if let Some(node) = open.pop() {
                    match open.last_mut() {
                        Some(parent) => parent.children.push(node),
                        None => corrections.extend(node.items().map(correction)),
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => return Err(format!("Could not parse XMP: {error}")),
            _ => {}
        }
    }
    Ok(corrections)
}

/// The photo the masks are placed on: its size as the sensor holds it (`tiff:ImageWidth`,
/// `tiff:ImageLength`) and its EXIF orientation, which ThisIsRAW applies when it decodes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PhotoFrame {
    width: f64,
    height: f64,
    orientation: u8,
}

impl PhotoFrame {
    /// The frame the XMP `settings` describe; `None` without the photo's size.
    pub(crate) fn from_settings(settings: &HashMap<String, String>) -> Option<Self> {
        let number = |key: &str| settings.get(key)?.trim().parse::<f64>().ok();
        let (width, height) = (number("ImageWidth")?, number("ImageLength")?);
        (width > 0.0 && height > 0.0).then(|| Self {
            width,
            height,
            orientation: number("Orientation").map_or(1, |value| value as u8),
        })
    }

    pub(crate) const fn preset() -> Self {
        PRESET_FRAME
    }

    fn turns_sideways(self) -> bool {
        matches!(self.orientation, 5..=8)
    }

    /// The upright photo's size in pixels.
    fn upright_size(self) -> (f64, f64) {
        if self.turns_sideways() {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// A vector in the sensor's pixels as it points in the upright photo.
    fn turn(self, (x, y): (f64, f64)) -> (f64, f64) {
        match self.orientation {
            2 => (-x, y),
            3 => (-x, -y),
            4 => (x, -y),
            5 => (y, x),
            6 => (-y, x),
            7 => (-y, -x),
            8 => (y, -x),
            _ => (x, y),
        }
    }

    /// A vector in the upright photo's pixels as it points on the sensor: `turn` undone.
    fn unturn(self, (x, y): (f64, f64)) -> (f64, f64) {
        match self.orientation {
            6 => (y, -x),
            8 => (-y, x),
            // The other turns and mirrors undo themselves.
            _ => self.turn((x, y)),
        }
    }

    /// A point in fractions of the sensor's picture in pixels of the upright photo.
    fn place(self, (x, y): (f64, f64)) -> (f64, f64) {
        let (width, height) = self.upright_size();
        // The vector from the middle turns; the middle stays the middle.
        let (dx, dy) = self.turn(((x - 0.5) * self.width, (y - 0.5) * self.height));
        (width / 2.0 + dx, height / 2.0 + dy)
    }

    /// A point in pixels of the upright photo in fractions of the sensor's picture: `place`
    /// undone.
    fn locate(self, (x, y): (f64, f64)) -> (f64, f64) {
        let (width, height) = self.upright_size();
        let (dx, dy) = self.unturn((x - width / 2.0, y - height / 2.0));
        (dx / self.width + 0.5, dy / self.height + 0.5)
    }

    fn image_size(self) -> Value {
        let (width, height) = self.upright_size();
        json!({ "width": width, "height": height })
    }
}

/// How a component combines with the ones before it (`crs:MaskBlendMode`).
fn combine_mode(fields: &HashMap<String, String>) -> Option<&'static str> {
    match fields.get("MaskBlendMode").map(String::as_str) {
        None | Some("0") => Some("additive"),
        Some("1") => Some("subtractive"),
        _ => None,
    }
}

fn number(fields: &HashMap<String, String>, key: &str) -> Option<f64> {
    fields.get(key)?.trim().trim_start_matches('+').parse().ok()
}

fn is_true(fields: &HashMap<String, String>, key: &str) -> Option<bool> {
    fields
        .get(key)
        .map(|value| value.eq_ignore_ascii_case("true"))
}

/// A Lightroom radial gradient (`Mask/CircularGradient`) as a `radial` component: the ellipse
/// inside the box `Left`–`Right`, `Top`–`Bottom`, turned by `Angle`; its `Feather` (0–100) is
/// the share of the radius over which it fades, as `feather` is.
fn radial_parameters(
    fields: &HashMap<String, String>,
    frame: PhotoFrame,
    warnings: &mut Vec<String>,
    label: &str,
) -> Option<Value> {
    let [left, top, right, bottom] =
        ["Left", "Top", "Right", "Bottom"].map(|key| number(fields, key));
    let (left, top, right, bottom) = (left?, top?, right?, bottom?);
    let (center_x, center_y) = frame.place(((left + right) / 2.0, (top + bottom) / 2.0));
    let angle = number(fields, "Angle").unwrap_or(0.0);
    let (axis_x, axis_y) = frame.turn((angle.to_radians().cos(), angle.to_radians().sin()));
    if number(fields, "Midpoint").is_some_and(|midpoint| midpoint != 50.0)
        || number(fields, "Roundness").is_some_and(|roundness| roundness != 0.0)
    {
        warnings.push(format!(
            "{label}: its Midpoint and Roundness are not imported, so its fade differs."
        ));
    }
    Some(json!({
        "centerX": center_x,
        "centerY": center_y,
        "radiusX": (right - left).abs() / 2.0 * frame.width,
        "radiusY": (bottom - top).abs() / 2.0 * frame.height,
        "rotation": axis_y.atan2(axis_x).to_degrees(),
        "feather": (number(fields, "Feather").unwrap_or(50.0) / 100.0).clamp(0.0, 1.0),
        "falloff": "smooth",
        "imageSize": frame.image_size(),
    }))
}

/// A Lightroom linear gradient (`Mask/Gradient`, fully applied at `Full`, not at all at
/// `Zero`) as a `linear` component: its line crosses the middle of the two points at a right
/// angle, and `range` is half their distance.
fn linear_parameters(fields: &HashMap<String, String>, frame: PhotoFrame) -> Option<Value> {
    let [zero_x, zero_y, full_x, full_y] =
        ["ZeroX", "ZeroY", "FullX", "FullY"].map(|key| number(fields, key));
    let zero = frame.place((zero_x?, zero_y?));
    let full = frame.place((full_x?, full_y?));
    let (dx, dy) = (full.0 - zero.0, full.1 - zero.1);
    let distance = dx.hypot(dy);
    if distance < 1.0 {
        return None;
    }
    // `linear` is full on the side its line's left normal points away from: with the line
    // running along (−dy, dx), that is towards `Full`.
    let (along_x, along_y) = (-dy / distance, dx / distance);
    let (width, height) = frame.upright_size();
    let half_length = width.min(height) / 4.0;
    let (middle_x, middle_y) = ((zero.0 + full.0) / 2.0, (zero.1 + full.1) / 2.0);
    Some(json!({
        "startX": middle_x - along_x * half_length,
        "startY": middle_y - along_y * half_length,
        "endX": middle_x + along_x * half_length,
        "endY": middle_y + along_y * half_length,
        "range": distance / 2.0,
        "falloff": "smooth",
        "imageSize": frame.image_size(),
    }))
}

/// A Lightroom range component's settings as a `luminance` component, or why they cannot be
/// drawn. `LumRange` holds four tones from 0 (black) to 1 (white): where the selection starts
/// to fade in, where it is full from and to, and where it has faded out; ThisIsRAW's range is
/// the full part in percent, with each fade's width.
fn luminance_parameters(
    range: Option<&HashMap<String, String>>,
    frame: PhotoFrame,
) -> Result<Value, String> {
    let range = range.ok_or("its range settings are missing")?;
    match range.get("Type").map(String::as_str) {
        Some("2") => {}
        Some("1") => return Err("colour range parts are not supported".to_string()),
        Some("3") => return Err("depth range parts are not supported".to_string()),
        _ => return Err("its range kind is not supported".to_string()),
    }
    let tones: Vec<f64> = range
        .get("LumRange")
        .map(|value| {
            value
                .split_whitespace()
                .filter_map(|tone| tone.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    let [fade_start, full_from, full_to, fade_end] = tones[..] else {
        return Err("its luminance range could not be read".to_string());
    };
    let (width, height) = frame.upright_size();
    Ok(json!({
        // Where the range was picked matters only without a range (Tolerance masks).
        "targetX": width / 2.0,
        "targetY": height / 2.0,
        "minLuminance": full_from * 100.0,
        "maxLuminance": full_to * 100.0,
        "minFade": (full_from - fade_start).max(0.0) * 100.0,
        "maxFade": (fade_end - full_to).max(0.0) * 100.0,
        "feather": 0.0,
        "imageSize": frame.image_size(),
    }))
}

/// The parameter naming the Lightroom AI mask (`crs:MaskDigest`) a component came from: its
/// bitmap is taken from the photo's `.acr` when the edit is applied (`fill_lightroom_bitmaps`),
/// and a changed Lightroom mask (a new digest) is imported again.
const LIGHTROOM_DIGEST_KEY: &str = "lightroomMaskDigest";

/// A Lightroom AI component (`Mask/Image`) as a ThisIsRAW AI component without its bitmap,
/// which applying the edit adds: Lightroom's own, else one ThisIsRAW makes (owner decision 1).
/// `crs:MaskSubType` 1 is Select Subject (ThisIsRAW's Foreground); 0 is an Object, from the box
/// drawn for it (Subject), or a landscape part (`crs:MaskSubCategoryID`), found again by its
/// name (Text); 2 is Select Sky, by an Adobe community report (no corpus sample yet).
fn ai_parameters(item: &Component, frame: PhotoFrame) -> Result<(&'static str, Value), String> {
    let fields = &item.fields;
    let mut parameters = Map::new();
    let kind = match fields.get("MaskSubType").map(String::as_str) {
        Some("1") => "ai-foreground",
        Some("2") => "ai-sky",
        Some("0") if !item.polygon.is_empty() => {
            let corners: Vec<(f64, f64)> = item
                .polygon
                .iter()
                .map(|&point| frame.place(point))
                .collect();
            let fold = |pick: fn(f64, f64) -> f64, axis: fn(&(f64, f64)) -> f64| {
                corners.iter().map(axis).reduce(pick).unwrap_or_default()
            };
            parameters.insert("startX".to_string(), json!(fold(f64::min, |p| p.0)));
            parameters.insert("startY".to_string(), json!(fold(f64::min, |p| p.1)));
            parameters.insert("endX".to_string(), json!(fold(f64::max, |p| p.0)));
            parameters.insert("endY".to_string(), json!(fold(f64::max, |p| p.1)));
            parameters.insert("imageSize".to_string(), frame.image_size());
            "ai-subject"
        }
        Some("0") if fields.contains_key("MaskSubCategoryID") => {
            let name = fields
                .get("MaskName")
                .filter(|name| !name.trim().is_empty())
                .ok_or("its landscape part has no name to find it by")?;
            parameters.insert("prompt".to_string(), json!(name.trim().to_lowercase()));
            "ai-text"
        }
        other => {
            return Err(format!(
                "AI parts of this kind ({}) are not supported",
                other.unwrap_or("?")
            ));
        }
    };
    if let Some(digest) = fields.get("MaskDigest").filter(|digest| !digest.is_empty()) {
        parameters.insert(LIGHTROOM_DIGEST_KEY.to_string(), json!(digest));
    }
    Ok((kind, Value::Object(parameters)))
}

/// What a component is called in warnings: its Lightroom name, else its kind.
fn component_label(correction_name: &str, fields: &HashMap<String, String>) -> String {
    let kind = fields.get("What").map_or("component", String::as_str);
    match fields.get("MaskName") {
        Some(name) if !name.is_empty() => {
            format!("Lightroom mask \"{correction_name}\", part \"{name}\"")
        }
        _ => format!("Lightroom mask \"{correction_name}\", {kind} part"),
    }
}

/// The ThisIsRAW component for a Lightroom one, or why it cannot be drawn.
fn sub_mask(
    item: &Component,
    id: String,
    frame: PhotoFrame,
    warnings: &mut Vec<String>,
    label: &str,
) -> Result<Value, String> {
    let fields = &item.fields;
    let what = fields.get("What").map_or("", String::as_str);
    let mode = combine_mode(fields).ok_or_else(|| {
        format!(
            "its combine mode {} is not supported yet",
            fields.get("MaskBlendMode").map_or("?", String::as_str)
        )
    })?;
    let range = item.range.as_ref();
    let shape = |parameters: Option<Value>| {
        // Before its masking panel, Lightroom limited a shape to a range by these settings.
        if range.is_some_and(|range| range.get("Type").is_some_and(|kind| kind != "0")) {
            return Err("its range limit (older Lightroom) is not imported yet".to_string());
        }
        parameters.ok_or_else(|| "its position could not be read".to_string())
    };
    let (kind, parameters) = match what {
        "Mask/CircularGradient" => (
            "radial",
            shape(radial_parameters(fields, frame, warnings, label))?,
        ),
        "Mask/Gradient" => ("linear", shape(linear_parameters(fields, frame))?),
        "Mask/RangeMask" => ("luminance", luminance_parameters(range, frame)?),
        "Mask/Aggregate" | "Mask/Paint" => {
            return Err("brush parts are not imported yet".to_string());
        }
        "Mask/Image" => ai_parameters(item, frame)?,
        other => return Err(format!("\"{other}\" parts are not supported")),
    };
    // Inverted: `MaskInverted` since Lightroom's masking panel; older radial filters wrote
    // only `Flipped`, false for an effect outside the ellipse. A range's own `Invert` selects
    // the tones outside it.
    let invert = is_true(fields, "MaskInverted").unwrap_or_else(|| {
        what == "Mask/CircularGradient" && is_true(fields, "Flipped") == Some(false)
    }) != (kind == "luminance"
        && range.is_some_and(|range| is_true(range, "Invert") == Some(true)));
    // A subtracting component writes `MaskValue` 0: it removes at full strength.
    let value = number(fields, "MaskValue").unwrap_or(1.0);
    let opacity = if mode == "subtractive" && value == 0.0 {
        1.0
    } else {
        value
    };
    Ok(json!({
        "id": id,
        "type": kind,
        "name": fields.get("MaskName").cloned().unwrap_or_default(),
        "visible": is_true(fields, "MaskActive").unwrap_or(true),
        "invert": invert,
        "opacity": (opacity * 100.0).clamp(0.0, 100.0),
        "mode": mode,
        "parameters": parameters,
    }))
}

/// A Lightroom local slider, written −1…+1 for its ±100 (`LocalExposure2012` see
/// `LOCAL_EXPOSURE_STOPS`), and ThisIsRAW's mask slider, scaled as item 161 scales the global
/// one (owner decision 3).
struct LocalSlider {
    source: &'static str,
    target: &'static str,
    per_unit: f64,
    scale: Scale,
    min: f64,
    max: f64,
}

const fn local(source: &'static str, target: &'static str, scale: Scale) -> LocalSlider {
    LocalSlider {
        source,
        target,
        per_unit: 100.0,
        scale,
        min: -100.0,
        max: 100.0,
    }
}

const LOCAL_SLIDERS: [LocalSlider; 14] = [
    LocalSlider {
        source: "LocalExposure2012",
        target: "exposure",
        per_unit: LOCAL_EXPOSURE_STOPS,
        scale: Scale::Linear(EV_SHIFT_SCALE),
        min: -5.0,
        max: 5.0,
    },
    local("LocalContrast2012", "contrast", Scale::ONE),
    local(
        "LocalHighlights2012",
        "highlights",
        Scale::Measured(&HIGHLIGHTS_RESPONSE),
    ),
    local("LocalShadows2012", "shadows", Scale::ONE),
    local(
        "LocalWhites2012",
        "whites",
        Scale::Measured(&WHITES_RESPONSE),
    ),
    local(
        "LocalBlacks2012",
        "blacks",
        Scale::Measured(&BLACKS_RESPONSE),
    ),
    local(
        "LocalClarity2012",
        "clarity",
        Scale::Measured(&CLARITY_RESPONSE),
    ),
    local(
        "LocalTexture",
        "structure",
        Scale::Measured(&TEXTURE_RESPONSE),
    ),
    local("LocalDehaze", "dehaze", Scale::ONE),
    local("LocalSaturation", "saturation", Scale::ONE),
    local("LocalTemperature", "temperature", Scale::ONE),
    local("LocalTint", "tint", Scale::ONE),
    local(
        "LocalSharpness",
        "sharpness",
        Scale::Linear(SHARPENING_SCALE),
    ),
    LocalSlider {
        min: 0.0,
        ..local("LocalLuminanceNoise", "lumaNoiseReduction", Scale::ONE)
    },
];

/// Local settings ThisIsRAW does not import yet, warned by their Lightroom names when not 0.
const UNIMPORTED_LOCAL_SETTINGS: [(&str, &str); 9] = [
    ("LocalHue", "Hue"),
    ("LocalMoire", "Moiré"),
    ("LocalDefringe", "Defringe"),
    ("LocalGrain", "Grain"),
    ("LocalCorrectedDepth", "depth correction"),
    ("LocalExposure", "Exposure (process 2010)"),
    ("LocalContrast", "Contrast (process 2010)"),
    ("LocalClarity", "Clarity (process 2010)"),
    ("LocalBrightness", "Brightness (process 2010)"),
];

/// The mask's sliders, tone curve and Color swatch, each as strong as the mask's Amount
/// (`crs:CorrectionAmount`, owner decision 6) makes it: the sliders scaled into ThisIsRAW's,
/// the curve as the global one is (`crs:MainCurve` is written as `crs:ToneCurvePV2012`), the
/// swatch on the mask's Color Grading global wheel, as the global wheel is imported (owner,
/// 2026-12-24; Lightroom's swatch is a tint kept in black and white, as that wheel's is).
fn mask_adjustments(correction: &Correction, warnings: &mut Vec<String>, name: &str) -> Value {
    let fields = &correction.fields;
    let amount = number(fields, "CorrectionAmount").unwrap_or(1.0);
    let mut adjustments = Map::new();
    for slider in &LOCAL_SLIDERS {
        let Some(value) = number(fields, slider.source).filter(|value| *value != 0.0) else {
            continue;
        };
        let translated = slider
            .scale
            .apply(value * amount * slider.per_unit)
            .clamp(slider.min, slider.max);
        adjustments.insert(slider.target.to_string(), json!(translated));
    }
    let unimported: Vec<&str> = UNIMPORTED_LOCAL_SETTINGS
        .iter()
        .filter(|(source, _)| number(fields, source).is_some_and(|value| value != 0.0))
        .map(|(_, label)| *label)
        .collect();
    if !unimported.is_empty() {
        warnings.push(format!(
            "Lightroom mask \"{name}\": {} not imported yet.",
            unimported.join(", ")
        ));
    }
    if let Some(spline) =
        lightroom_spline(&correction.curve).filter(|_| correction.has_local_curve())
    {
        let points = curve_points(|x| x + amount * (spline.value(x) - x));
        adjustments.insert("curves".to_string(), json!({ "luma": points }));
        adjustments.insert("pointCurves".to_string(), json!({ "luma": points }));
        adjustments.insert("curveMode".to_string(), json!("point"));
    }
    for curve in &correction.other_curves {
        warnings.push(format!(
            "Lightroom mask \"{name}\": its curve {curve} is not imported yet."
        ));
    }
    let tint = number(fields, "LocalToningSaturation").unwrap_or(0.0) * amount;
    if tint != 0.0 {
        let hue = number(fields, "LocalToningHue")
            .unwrap_or(0.0)
            .rem_euclid(360.0);
        adjustments.insert(
            "colorGrading".to_string(),
            json!({ "global": {
                "hue": hue,
                "saturation": (tint * 100.0).clamp(0.0, 100.0),
                "luminance": 0.0,
            } }),
        );
        warnings.push(format!(
            "Lightroom mask \"{name}\": its Color swatch is approximated by the mask's Color Grading global wheel, so the tint may differ."
        ));
    }
    Value::Object(adjustments)
}

impl Correction {
    fn name(&self, index: usize) -> String {
        self.fields
            .get("CorrectionName")
            .filter(|name| !name.is_empty())
            .cloned()
            .unwrap_or_else(|| format!("Mask {}", index + 1))
    }

    /// Lightroom's mask id (`crs:CorrectionSyncID`), else its position.
    fn lightroom_id(&self, index: usize) -> String {
        self.fields
            .get("CorrectionSyncID")
            .filter(|id| !id.is_empty())
            .cloned()
            .unwrap_or_else(|| format!("index-{index}"))
    }

    /// Whether its tone curve (`crs:MainCurve`, `"x, y"` points) bends.
    fn has_local_curve(&self) -> bool {
        let straight = |point: &String| {
            let mut values = point.split(',').map(|value| value.trim().parse::<f64>());
            matches!((values.next(), values.next()), (Some(Ok(x)), Some(Ok(y))) if x == y)
        };
        !self.curve.iter().all(straight)
    }
}

/// The id of the ThisIsRAW component made from a Lightroom one. An AI component's id also
/// names its bitmap (`crs:MaskDigest`): ThisIsRAW keeps bitmaps by component id
/// (`hydrate_sub_masks`), and Lightroom gives photos whose settings were synced the same mask
/// ids, so two photos must never share one.
fn component_id(lightroom_id: &str, part: usize, item: &Component) -> String {
    match item
        .fields
        .get("MaskDigest")
        .filter(|digest| !digest.is_empty())
    {
        Some(digest) => format!("lightroom-{lightroom_id}-{part}-{digest}"),
        None => format!("lightroom-{lightroom_id}-{part}"),
    }
}

/// The Lightroom masks as ThisIsRAW masks, with a warning for each part left out.
pub(crate) fn translate_corrections(
    corrections: &[Correction],
    frame: Option<PhotoFrame>,
) -> (Vec<Value>, Vec<String>) {
    let mut masks = Vec::new();
    let mut warnings = Vec::new();
    for (index, correction) in corrections.iter().enumerate() {
        let name = correction.name(index);
        let lightroom_id = correction.lightroom_id(index);
        let adjustments = mask_adjustments(correction, &mut warnings, &name);
        let mut sub_masks = Vec::new();
        let mut complete = true;
        for (part, item) in correction.components.iter().enumerate() {
            let label = component_label(&name, &item.fields);
            let id = component_id(&lightroom_id, part, item);
            let drawn = match frame {
                Some(frame) => sub_mask(item, id, frame, &mut warnings, &label),
                None => Err("the XMP does not give the photo's size".to_string()),
            };
            match drawn {
                Ok(sub_mask) => sub_masks.push(sub_mask),
                Err(reason) => {
                    complete = false;
                    warnings.push(format!("{label} was not imported: {reason}."));
                }
            }
        }
        if !complete {
            warnings.push(format!(
                "Lightroom mask \"{name}\" is imported hidden, since a part of it is missing; draw it again and turn the mask on."
            ));
        }
        let active = is_true(&correction.fields, "CorrectionActive").unwrap_or(true);
        masks.push(json!({
            "id": format!("lightroom-{lightroom_id}"),
            LIGHTROOM_ID_KEY: lightroom_id,
            "name": name,
            "visible": active && complete,
            "invert": false,
            "opacity": 100.0,
            "blendMode": "normal",
            "adjustments": adjustments,
            "subMasks": sub_masks,
        }));
    }
    (masks, warnings)
}

fn lightroom_id(mask: &Value) -> Option<&str> {
    mask.get(LIGHTROOM_ID_KEY)?.as_str()
}

/// `current` masks with `imported` merged in (owner decision 7): a mask imported before from
/// the same Lightroom mask is replaced where it stands, one Lightroom no longer has is removed,
/// new ones follow the rest; the user's own masks stay as they are.
pub(crate) fn merge_masks(current: Option<&Value>, imported: Vec<Value>) -> Vec<Value> {
    let mut imported: Vec<Option<Value>> = imported.into_iter().map(Some).collect();
    let mut take = |id: &str| {
        imported
            .iter_mut()
            .find(|mask| mask.as_ref().and_then(lightroom_id) == Some(id))
            .and_then(Option::take)
    };
    let mut merged: Vec<Value> = current
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|mask| match lightroom_id(mask) {
            Some(id) => take(id),
            None => Some(mask.clone()),
        })
        .collect();
    merged.extend(imported.into_iter().flatten());
    merged
}

/// Whether `current`, a mask in the photo's edit, is `imported` as the import would write it:
/// equal but for the bitmaps applying gave its AI parts, and the orientation they record.
pub(crate) fn same_mask(current: &Value, imported: &Value) -> bool {
    let without_bitmaps = |mask: &Value| {
        let mut mask = mask.clone();
        for sub_mask in mask["subMasks"].as_array_mut().into_iter().flatten() {
            if let Some(parameters) = sub_mask["parameters"].as_object_mut()
                && parameters.contains_key(LIGHTROOM_DIGEST_KEY)
            {
                for key in SUB_MASK_DATA_KEYS.iter().chain(&MASK_GEOMETRY_PARAMETERS) {
                    parameters.remove(*key);
                }
            }
        }
        mask
    };
    without_bitmaps(current) == without_bitmaps(imported)
}

/// The numbers of a field written `"a,b,…"`, each a decimal or a fraction `n/d`.
fn numbers(fields: &HashMap<String, String>, key: &str) -> Option<Vec<f64>> {
    fields
        .get(key)?
        .split(',')
        .map(|value| {
            let value = value.trim();
            match value.split_once('/') {
                Some((numerator, denominator)) => {
                    let denominator: f64 = denominator.trim().parse().ok()?;
                    (denominator != 0.0)
                        .then_some(numerator.trim().parse::<f64>().ok()? / denominator)
                }
                None => value.parse().ok(),
            }
        })
        .collect()
}

/// A Lightroom AI bitmap (`tile`) on the upright photo, at its full size: the bitmap covers
/// the box at `crs:Origin` in `crs:FullMaskSize`, whose `crs:WholeImageArea` (top, left,
/// bottom, right) is the photo; the sensor's picture is turned upright as the photo is.
fn upright_bitmap(
    tile: &GrayImage,
    fields: &HashMap<String, String>,
    frame: PhotoFrame,
) -> Option<GrayImage> {
    let origin = numbers(fields, "Origin").filter(|values| values.len() == 2)?;
    let full = numbers(fields, "FullMaskSize").filter(|values| values.len() == 2)?;
    let [top, left, bottom, right] = numbers(fields, "WholeImageArea")
        .and_then(|area| <[f64; 4]>::try_from(area).ok())
        .unwrap_or([0.0, 0.0, full[1], full[0]]);
    let (width, height) = frame.upright_size();
    let (width, height) = (width.round() as u32, height.round() as u32);
    let (tile_width, tile_height) = (f64::from(tile.width()), f64::from(tile.height()));
    let mut placed = GrayImage::new(width, height);
    placed
        .par_chunks_mut(width as usize)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, pixel) in row.iter_mut().enumerate() {
                let (u, v) = frame.locate((x as f64 + 0.5, y as f64 + 0.5));
                let tile_x = left + u * (right - left) - origin[0];
                let tile_y = top + v * (bottom - top) - origin[1];
                if (0.0..tile_width).contains(&tile_x) && (0.0..tile_height).contains(&tile_y) {
                    *pixel = bilinear_mask_value(tile, tile_x as f32 - 0.5, tile_y as f32 - 0.5);
                }
            }
        });
    Some(placed)
}

/// Gives each imported AI component in `adjustments` that has no bitmap Lightroom's own from
/// the photo's `.acr` (owner decision 1), drawn in the photo's present orientation. Returns
/// a warning for each that could not be read; those and the ones the sidecar lacks are left
/// for ThisIsRAW to make (`prepare_masks_for_photo`).
pub(crate) fn fill_lightroom_bitmaps(
    adjustments: &mut Value,
    corrections: &[Correction],
    frame: PhotoFrame,
    acr: &AcrMasks,
) -> Vec<String> {
    let geometry = MaskGeometry::of(adjustments);
    let parts: HashMap<String, &Component> = corrections
        .iter()
        .enumerate()
        .flat_map(|(index, correction)| {
            let lightroom_id = correction.lightroom_id(index);
            correction
                .components
                .iter()
                .enumerate()
                .map(move |(part, item)| (component_id(&lightroom_id, part, item), item))
        })
        .collect();
    let mut warnings = Vec::new();
    let sub_masks = adjustments["masks"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter_map(|mask| mask["subMasks"].as_array_mut())
        .flatten();
    for sub_mask in sub_masks {
        let Some(item) = sub_mask["id"].as_str().and_then(|id| parts.get(id)) else {
            continue;
        };
        let Some(parameters) = sub_mask["parameters"].as_object_mut() else {
            continue;
        };
        let has_bitmap = SUB_MASK_DATA_KEYS
            .iter()
            .any(|key| parameters.get(*key).is_some_and(|data| !data.is_null()));
        let Some(digest) = parameters
            .get(LIGHTROOM_DIGEST_KEY)
            .and_then(Value::as_str)
            .filter(|_| !has_bitmap)
            .map(str::to_owned)
        else {
            continue;
        };
        let made = acr
            .mask(&digest)
            .map_err(|error| error.to_string())
            .and_then(|tile| {
                let Some(tile) = tile else {
                    return Ok(None);
                };
                let placed = upright_bitmap(&tile, &item.fields, frame)
                    .ok_or("its place in the photo could not be read")?;
                encode_to_base64_png(&placed).map(Some)
            });
        match made {
            Ok(Some(data)) => geometry.store_mask_data(parameters, data),
            Ok(None) => {}
            Err(error) => warnings.push(format!(
                "Lightroom's bitmap for the AI part \"{}\" could not be read ({error}); ThisIsRAW makes it again.",
                item.fields.get("MaskName").map_or("", String::as_str)
            )),
        }
    }
    warnings
}

/// A warning for each Lightroom AI part whose bitmap the photo's `.acr` (`acr`, `None` without
/// one) does not hold, so ThisIsRAW's AI makes it when the edit is applied.
pub(crate) fn missing_bitmaps(corrections: &[Correction], acr: Option<&AcrMasks>) -> Vec<String> {
    corrections
        .iter()
        .enumerate()
        .flat_map(|(index, correction)| {
            let name = correction.name(index);
            correction
                .components
                .iter()
                .filter(|item| item.fields.get("What").map(String::as_str) == Some("Mask/Image"))
                .filter(|item| {
                    !item
                        .fields
                        .get("MaskDigest")
                        .is_some_and(|digest| acr.is_some_and(|acr| acr.has(digest)))
                })
                .map(move |item| {
                    format!(
                        "{}: Lightroom's AI bitmap is not beside the photo (.acr), so ThisIsRAW's AI makes it; its area may differ.",
                        component_label(&name, &item.fields)
                    )
                })
        })
        .collect()
}

/// One line for the import review: the mask's kinds of part, and whether it is hidden.
pub(crate) fn describe(mask: &Value) -> String {
    let kinds: Vec<&str> = mask["subMasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|sub_mask| sub_mask["type"].as_str())
        .collect();
    let parts = if kinds.is_empty() {
        "no parts".to_string()
    } else {
        kinds.join(" + ")
    };
    if mask["visible"].as_bool() == Some(false) {
        format!("{parts} (hidden)")
    } else {
        parts
    }
}

/// Whether a mask uses Dehaze, so the edit takes Lightroom's Dehaze (version 2).
pub(crate) fn uses_dehaze(masks: &[Value]) -> bool {
    masks.iter().any(|mask| {
        mask["adjustments"]["dehaze"]
            .as_f64()
            .is_some_and(|value| value != 0.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xmp(orientation: u8, corrections: &str) -> String {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
 tiff:Orientation="{orientation}" tiff:ImageWidth="6000" tiff:ImageLength="4000">
<crs:MaskGroupBasedCorrections><rdf:Seq>{corrections}</rdf:Seq></crs:MaskGroupBasedCorrections>
</rdf:Description></rdf:RDF></x:xmpmeta>"#
        )
    }

    fn correction_xml(attributes: &str, components: &str) -> String {
        format!(
            r#"<rdf:li><rdf:Description crs:What="Correction" crs:CorrectionName="Mask 1" crs:CorrectionSyncID="C1" {attributes}>
<crs:CorrectionMasks><rdf:Seq>{components}</rdf:Seq></crs:CorrectionMasks></rdf:Description></rdf:li>"#
        )
    }

    const RADIAL: &str = r#"<rdf:li crs:What="Mask/CircularGradient" crs:MaskName="Radial Gradient 1" crs:MaskBlendMode="0" crs:MaskInverted="false" crs:MaskValue="1" crs:Top="0.25" crs:Left="0.1" crs:Bottom="0.75" crs:Right="0.5" crs:Angle="0" crs:Midpoint="50" crs:Roundness="0" crs:Feather="60" crs:Flipped="true" crs:Version="2"/>"#;

    fn translated(xml: &str) -> (Vec<Value>, Vec<String>) {
        let corrections = parse_corrections(xml).unwrap();
        let frame = PhotoFrame::from_settings(&HashMap::from([
            ("ImageWidth".to_string(), "6000".to_string()),
            ("ImageLength".to_string(), "4000".to_string()),
            (
                "Orientation".to_string(),
                xml.split("tiff:Orientation=\"").nth(1).unwrap()[..1].to_string(),
            ),
        ]));
        translate_corrections(&corrections, frame)
    }

    fn close(value: &Value, expected: f64) -> bool {
        (value.as_f64().unwrap() - expected).abs() < 1e-6
    }

    #[test]
    fn a_radial_gradient_becomes_a_radial_component_in_the_photos_pixels() {
        let (masks, warnings) = translated(&xmp(
            1,
            &correction_xml(
                r#"crs:LocalExposure2012="0.25" crs:LocalContrast2012="0.5""#,
                RADIAL,
            ),
        ));
        assert!(warnings.is_empty(), "{warnings:?}");
        let mask = &masks[0];
        assert_eq!(mask["name"], json!("Mask 1"));
        assert_eq!(mask[LIGHTROOM_ID_KEY], json!("C1"));
        assert_eq!(mask["visible"], json!(true));
        assert!(close(&mask["adjustments"]["exposure"], EV_SHIFT_SCALE));
        assert!(close(&mask["adjustments"]["contrast"], 50.0));
        let radial = &mask["subMasks"][0];
        assert_eq!(radial["type"], json!("radial"));
        assert_eq!(radial["mode"], json!("additive"));
        assert_eq!(radial["invert"], json!(false));
        let parameters = &radial["parameters"];
        assert!(close(&parameters["centerX"], 1800.0));
        assert!(close(&parameters["centerY"], 2000.0));
        assert!(close(&parameters["radiusX"], 1200.0));
        assert!(close(&parameters["radiusY"], 1000.0));
        assert!(close(&parameters["rotation"], 0.0));
        assert!(close(&parameters["feather"], 0.6));
        assert_eq!(
            parameters["imageSize"],
            json!({ "width": 6000.0, "height": 4000.0 })
        );
    }

    #[test]
    fn a_portrait_photo_turns_its_masks_upright() {
        // Orientation 8: the sensor's picture is turned a quarter anticlockwise to stand up.
        let (masks, _) = translated(&xmp(8, &correction_xml("", RADIAL)));
        let parameters = &masks[0]["subMasks"][0]["parameters"];
        assert_eq!(
            parameters["imageSize"],
            json!({ "width": 4000.0, "height": 6000.0 })
        );
        // The sensor's point (1800, 2000) lands at (y, width − x) = (2000, 4200).
        assert!(close(&parameters["centerX"], 2000.0));
        assert!(close(&parameters["centerY"], 4200.0));
        // The ellipse's long axis now stands upright.
        assert!(close(&parameters["rotation"], -90.0));
        assert!(close(&parameters["radiusX"], 1200.0));

        let (masks, _) = translated(&xmp(6, &correction_xml("", RADIAL)));
        let parameters = &masks[0]["subMasks"][0]["parameters"];
        // Orientation 6, a quarter clockwise: (height − y, x) = (2000, 1800).
        assert!(close(&parameters["centerX"], 2000.0));
        assert!(close(&parameters["centerY"], 1800.0));
        assert!(close(&parameters["rotation"], 90.0));

        let (masks, _) = translated(&xmp(3, &correction_xml("", RADIAL)));
        let parameters = &masks[0]["subMasks"][0]["parameters"];
        assert!(close(&parameters["centerX"], 4200.0));
        assert!(close(&parameters["centerY"], 2000.0));
    }

    #[test]
    fn a_linear_gradient_is_full_towards_its_full_point() {
        let gradient = r#"<rdf:li crs:What="Mask/Gradient" crs:MaskName="Linear Gradient 1" crs:MaskBlendMode="0" crs:MaskInverted="false" crs:MaskValue="1" crs:ZeroX="0.5" crs:ZeroY="0.5" crs:FullX="0.3" crs:FullY="0.5"/>"#;
        let (masks, warnings) = translated(&xmp(1, &correction_xml("", gradient)));
        assert!(warnings.is_empty(), "{warnings:?}");
        let parameters = &masks[0]["subMasks"][0]["parameters"];
        assert!(close(&parameters["range"], 600.0));
        let point = |key: &str| parameters[key].as_f64().unwrap();
        let (start, end) = (
            (point("startX"), point("startY")),
            (point("endX"), point("endY")),
        );
        // The line crosses the middle (2400, 2000) upright.
        assert!(((start.0 + end.0) / 2.0 - 2400.0).abs() < 1e-6 && start.0 == end.0);
        // As `generate_linear_bitmap` measures: full (intensity 1) at the Full point.
        let (lx, ly) = (end.0 - start.0, end.1 - start.1);
        let length = lx.hypot(ly);
        let (px, py) = (-ly / length, lx / length);
        let intensity =
            |(x, y): (f64, f64)| 0.5 - ((x - start.0) * px + (y - start.1) * py) / 600.0 * 0.5;
        assert!((intensity((1800.0, 2000.0)) - 1.0).abs() < 1e-9);
        assert!(intensity((3000.0, 2000.0)).abs() < 1e-9);
    }

    #[test]
    fn subtracting_and_inverted_parts_keep_their_mode() {
        let inverted = RADIAL
            .replace(r#"crs:MaskInverted="false""#, r#"crs:MaskInverted="true""#)
            .replace(r#"crs:Flipped="true""#, r#"crs:Flipped="false""#);
        let subtracting = RADIAL
            .replace(r#"crs:MaskBlendMode="0""#, r#"crs:MaskBlendMode="1""#)
            .replace(r#"crs:MaskValue="1""#, r#"crs:MaskValue="0""#);
        let faint = RADIAL.replace(r#"crs:MaskValue="1""#, r#"crs:MaskValue="0.4""#);
        let legacy_outside = RADIAL
            .replace(r#" crs:MaskInverted="false""#, "")
            .replace(r#"crs:Flipped="true""#, r#"crs:Flipped="false""#);
        let (masks, _) = translated(&xmp(
            1,
            &correction_xml(
                "",
                &format!("{inverted}{subtracting}{faint}{legacy_outside}"),
            ),
        ));
        let parts = &masks[0]["subMasks"];
        assert_eq!(parts[0]["invert"], json!(true));
        assert_eq!(parts[1]["mode"], json!("subtractive"));
        assert!(close(&parts[1]["opacity"], 100.0));
        assert!(close(&parts[2]["opacity"], 40.0));
        assert_eq!(parts[3]["invert"], json!(true));
    }

    fn range_xml(blend: &str, value: &str, kind: &str, invert: &str, tones: &str) -> String {
        format!(
            r#"<rdf:li><rdf:Description crs:What="Mask/RangeMask" crs:MaskName="Range" crs:MaskBlendMode="{blend}" crs:MaskInverted="false" crs:MaskValue="{value}">
<crs:CorrectionRangeMask crs:Version="3" crs:Type="{kind}" crs:Invert="{invert}" crs:SampleType="0" crs:LumRange="{tones}" crs:LuminanceDepthSampleInfo="0 0.5 0.5"/>
</rdf:Description></rdf:li>"#
        )
    }

    #[test]
    fn a_luminance_range_becomes_a_luminance_component() {
        // As `250921`'s "Dark+Mids": full from black to 0.74, fading out to white.
        let dark = range_xml(
            "0",
            "1",
            "2",
            "false",
            "0.000000 0.000000 0.738859 1.000000",
        );
        // As `260131`'s subtracting range, inverted by its own `Invert`.
        let removed = range_xml("1", "0", "2", "true", "0.1 0.2 0.327214 0.683051");
        let (masks, warnings) =
            translated(&xmp(1, &correction_xml("", &format!("{dark}{removed}"))));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(masks[0]["visible"], json!(true));
        let parts = &masks[0]["subMasks"];
        assert_eq!(parts[0]["type"], json!("luminance"));
        assert_eq!(parts[0]["invert"], json!(false));
        let parameters = &parts[0]["parameters"];
        assert!(close(&parameters["minLuminance"], 0.0));
        assert!(close(&parameters["maxLuminance"], 73.8859));
        assert!(close(&parameters["minFade"], 0.0));
        assert!(close(&parameters["maxFade"], 26.1141));
        assert!(close(&parameters["feather"], 0.0));
        assert!(close(&parameters["targetX"], 3000.0));
        let parameters = &parts[1]["parameters"];
        assert_eq!(parts[1]["mode"], json!("subtractive"));
        assert!(close(&parts[1]["opacity"], 100.0));
        assert_eq!(parts[1]["invert"], json!(true));
        assert!(close(&parameters["minLuminance"], 20.0));
        assert!(close(&parameters["minFade"], 10.0));
        assert!(close(&parameters["maxFade"], 35.5837));
    }

    #[test]
    fn colour_and_depth_ranges_and_older_range_limits_hide_the_mask() {
        for (kind, reason) in [("1", "colour range"), ("3", "depth range")] {
            let range = range_xml("0", "1", kind, "false", "0 0 1 1");
            let (masks, warnings) = translated(&xmp(1, &correction_xml("", &range)));
            assert_eq!(masks[0]["visible"], json!(false));
            assert!(warnings.iter().any(|w| w.contains(reason)), "{warnings:?}");
        }
        let limited = RADIAL.replace(
            "/>",
            r#"><crs:CorrectionRangeMask crs:Type="2" crs:LumRange="0 0.2 0.8 1"/></rdf:li>"#,
        );
        let (masks, warnings) = translated(&xmp(1, &correction_xml("", &limited)));
        assert_eq!(masks[0]["visible"], json!(false));
        assert!(
            warnings.iter().any(|w| w.contains("range limit")),
            "{warnings:?}"
        );
        // A shape's empty range settings (`Type` 0) limit nothing.
        let unlimited =
            RADIAL.replace("/>", r#"><crs:CorrectionRangeMask crs:Type="0"/></rdf:li>"#);
        let (masks, warnings) = translated(&xmp(1, &correction_xml("", &unlimited)));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(masks[0]["visible"], json!(true));
    }

    #[test]
    fn a_mask_with_a_part_left_out_is_hidden_and_warned() {
        let brush = r#"<rdf:li><rdf:Description crs:What="Mask/Aggregate" crs:MaskName="Brush 1" crs:MaskBlendMode="1" crs:MaskValue="0">
<crs:Masks><rdf:Seq><rdf:li><rdf:Description crs:What="Mask/Paint" crs:MaskValue="1" crs:Radius="0.1">
<crs:Dabs><rdf:Seq><rdf:li>d 0.5 0.5</rdf:li></rdf:Seq></crs:Dabs></rdf:Description></rdf:li></rdf:Seq></crs:Masks>
</rdf:Description></rdf:li>"#;
        let (masks, warnings) = translated(&xmp(
            1,
            &correction_xml(r#"crs:LocalMoire="0.3""#, &format!("{RADIAL}{brush}")),
        ));
        assert_eq!(masks[0]["visible"], json!(false));
        assert_eq!(masks[0]["subMasks"].as_array().unwrap().len(), 1);
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("\"Brush 1\" was not imported: brush parts"))
        );
        assert!(warnings.iter().any(|w| w.contains("is imported hidden")));
        assert!(warnings.iter().any(|w| w.contains("Moiré not imported")));
    }

    #[test]
    fn only_the_photos_own_masks_are_read() {
        let content = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
<crs:RetouchAreas><rdf:Seq><rdf:li><rdf:Description crs:SpotType="heal"><crs:Masks><rdf:Seq>{RADIAL}</rdf:Seq></crs:Masks></rdf:Description></rdf:li></rdf:Seq></crs:RetouchAreas>
<crs:MaskGroupBasedCorrections><rdf:Seq>{}</rdf:Seq></crs:MaskGroupBasedCorrections>
<crs:Preset><rdf:Description crs:Name="A preset"><crs:Parameters><rdf:Description>
<crs:MaskGroupBasedCorrections><rdf:Seq>{}{}</rdf:Seq></crs:MaskGroupBasedCorrections>
</rdf:Description></crs:Parameters></rdf:Description></crs:Preset>
</rdf:Description></rdf:RDF></x:xmpmeta>"#,
            correction_xml("", RADIAL),
            correction_xml("", RADIAL),
            correction_xml("", RADIAL),
        );
        let corrections = parse_corrections(&content).unwrap();
        assert_eq!(corrections.len(), 1);
        assert_eq!(corrections[0].components.len(), 1);
    }

    #[test]
    fn local_sliders_follow_item_161s_responses_and_the_amount() {
        let (masks, _) = translated(&xmp(
            1,
            &correction_xml(
                r#"crs:CorrectionAmount="0.5" crs:LocalHighlights2012="-1" crs:LocalWhites2012="1" crs:LocalTexture="0" crs:LocalLuminanceNoise="-0.2""#,
                RADIAL,
            ),
        ));
        let adjustments = &masks[0]["adjustments"];
        // −100 × 0.5 = −50, which Highlights' response reads as −20.
        assert!(close(&adjustments["highlights"], -20.0));
        assert!(close(&adjustments["whites"], 26.0));
        assert!(adjustments.get("structure").is_none());
        assert!(close(&adjustments["lumaNoiseReduction"], 0.0));
    }

    #[test]
    fn the_tone_curve_and_color_swatch_follow_the_amount() {
        let curves = |main: &str| {
            format!(
                "<crs:MainCurve><rdf:Seq>{main}</rdf:Seq></crs:MainCurve>\
                 <crs:RedCurve><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>255, 200</rdf:li></rdf:Seq></crs:RedCurve>\
                 <crs:CorrectionMasks>"
            )
        };
        let mask = |attributes: &str, main: &str| {
            correction_xml(attributes, RADIAL).replace("<crs:CorrectionMasks>", &curves(main))
        };
        let (masks, warnings) = translated(&xmp(
            1,
            &mask(
                r#"crs:CorrectionAmount="0.5" crs:LocalToningHue="400" crs:LocalToningSaturation="0.6""#,
                "<rdf:li>0,0</rdf:li><rdf:li>255,243</rdf:li>",
            ),
        ));
        let adjustments = &masks[0]["adjustments"];
        // Half of Lightroom's 255 → 243 lowers white to 249, a straight line.
        assert_eq!(
            adjustments["curves"]["luma"],
            json!([{ "x": 0.0, "y": 0.0 }, { "x": 255.0, "y": 249.0 }])
        );
        assert_eq!(adjustments["pointCurves"], adjustments["curves"]);
        assert_eq!(adjustments["curveMode"], "point");
        let wheel = &adjustments["colorGrading"]["global"];
        assert!(close(&wheel["hue"], 40.0));
        assert!(close(&wheel["saturation"], 30.0));
        assert!(warnings.iter().any(|w| w.contains("curve RedCurve")));
        assert!(warnings.iter().any(|w| w.contains("Color swatch")));

        let (masks, warnings) = translated(&xmp(
            1,
            &mask(
                r#"crs:LocalToningHue="75" crs:LocalToningSaturation="0""#,
                "<rdf:li>0,0</rdf:li><rdf:li>255,255</rdf:li>",
            ),
        ));
        let adjustments = &masks[0]["adjustments"];
        assert!(adjustments.get("curves").is_none());
        assert!(adjustments.get("colorGrading").is_none());
        assert!(!warnings.iter().any(|w| w.contains("Color swatch")));
    }

    fn ai_xml(attributes: &str, gesture: &str) -> String {
        format!(
            r#"<rdf:li><rdf:Description crs:What="Mask/Image" crs:MaskName="Part" crs:MaskBlendMode="0" crs:MaskInverted="false" crs:MaskValue="1" crs:MaskDigest="D06304E6C37CFC8993D060F45FBC78E0" crs:Origin="613,274" crs:FullMaskSize="2880,1922" {attributes}>{gesture}</rdf:Description></rdf:li>"#
        )
    }

    /// `260131`'s Object: a box drawn tall on the sensor, on a photo turned upright by
    /// orientation 8.
    const OBJECT_GESTURE: &str = r#"<crs:Gesture><rdf:Seq><rdf:li><rdf:Description crs:What="Mask/Polygon" crs:MaskValue="1">
<crs:Points><rdf:Seq><rdf:li crs:X="0.5" crs:Y="0.125"/><rdf:li crs:X="0.5" crs:Y="0.875"/><rdf:li crs:X="0.25" crs:Y="0.125"/><rdf:li crs:X="0.25" crs:Y="0.875"/></rdf:Seq></crs:Points>
</rdf:Description></rdf:li></rdf:Seq></crs:Gesture>"#;

    #[test]
    fn ai_parts_become_ai_components_named_by_their_bitmap() {
        let object = ai_xml(r#"crs:MaskSubType="0""#, OBJECT_GESTURE);
        let (masks, warnings) = translated(&xmp(8, &correction_xml("", &object)));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(masks[0]["visible"], json!(true));
        let part = &masks[0]["subMasks"][0];
        assert_eq!(part["type"], json!("ai-subject"));
        assert_eq!(
            part["id"],
            json!("lightroom-C1-0-D06304E6C37CFC8993D060F45FBC78E0")
        );
        let parameters = &part["parameters"];
        assert_eq!(
            parameters[LIGHTROOM_DIGEST_KEY],
            json!("D06304E6C37CFC8993D060F45FBC78E0")
        );
        // Sensor (x, y) lands upright at (y × 4000, (1 − x) × 6000): x 0.25–0.5, y 0.125–0.875.
        assert!(close(&parameters["startX"], 500.0));
        assert!(close(&parameters["endX"], 3500.0));
        assert!(close(&parameters["startY"], 3000.0));
        assert!(close(&parameters["endY"], 4500.0));
        assert!(parameters.get("maskDataBase64").is_none());

        for (attributes, kind) in [
            (r#"crs:MaskSubType="1""#, "ai-foreground"),
            (r#"crs:MaskSubType="2""#, "ai-sky"),
            (
                r#"crs:MaskSubType="0" crs:MaskSubCategoryID="50008""#,
                "ai-text",
            ),
        ] {
            let (masks, warnings) =
                translated(&xmp(1, &correction_xml("", &ai_xml(attributes, ""))));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(masks[0]["subMasks"][0]["type"], json!(kind));
        }
        let (masks, _) = translated(&xmp(
            1,
            &correction_xml(
                "",
                &ai_xml(r#"crs:MaskSubType="0" crs:MaskSubCategoryID="50008""#, "")
                    .replace(r#"crs:MaskName="Part""#, r#"crs:MaskName=" Snow ""#),
            ),
        ));
        assert_eq!(
            masks[0]["subMasks"][0]["parameters"]["prompt"],
            json!("snow")
        );

        // People, and an Object without its box, come in hidden (owner decisions 4 and 9).
        for attributes in [r#"crs:MaskSubType="3""#, r#"crs:MaskSubType="0""#] {
            let (masks, warnings) =
                translated(&xmp(1, &correction_xml("", &ai_xml(attributes, ""))));
            assert_eq!(masks[0]["visible"], json!(false));
            assert!(
                warnings.iter().any(|w| w.contains("not supported")),
                "{warnings:?}"
            );
        }
    }

    #[test]
    fn a_lightroom_bitmap_lands_on_the_upright_photo() {
        // A 4 × 2 bitmap in a 40 × 20 mask frame, white only in its right half, at (8, 4).
        let tile = GrayImage::from_fn(4, 2, |x, _| image::Luma([if x >= 2 { 255 } else { 0 }]));
        let fields = HashMap::from([
            ("Origin".to_string(), "8,4".to_string()),
            ("FullMaskSize".to_string(), "40,20".to_string()),
        ]);
        let frame = |orientation| PhotoFrame {
            width: 400.0,
            height: 200.0,
            orientation,
        };
        let placed = upright_bitmap(&tile, &fields, frame(1)).unwrap();
        assert_eq!(placed.dimensions(), (400, 200));
        // The bitmap covers sensor pixels x 80–120, y 40–60; white from x 100.
        assert_eq!(placed.get_pixel(115, 50)[0], 255);
        assert_eq!(placed.get_pixel(85, 50)[0], 0);
        assert_eq!(placed.get_pixel(150, 50)[0], 0);
        assert_eq!(placed.get_pixel(115, 70)[0], 0);

        // Orientation 8: sensor (x, y) shows upright at (y, 400 − x).
        let placed = upright_bitmap(&tile, &fields, frame(8)).unwrap();
        assert_eq!(placed.dimensions(), (200, 400));
        assert_eq!(placed.get_pixel(50, 400 - 115)[0], 255);
        assert_eq!(placed.get_pixel(50, 400 - 85)[0], 0);

        // `WholeImageArea` (top, left, bottom, right) puts the photo inside the mask frame.
        let mut inset = fields.clone();
        inset.insert(
            "WholeImageArea".to_string(),
            "2/1,4/1,18/1,36/1".to_string(),
        );
        let placed = upright_bitmap(&tile, &inset, frame(1)).unwrap();
        // Mask frame x 10 (bitmap x 2, white) is sensor x (10 − 4) / 32 × 400 = 75; one mask
        // pixel is 12.5 photo pixels, over which sampling blends the edge.
        assert_eq!(placed.get_pixel(90, 30)[0], 255);
        assert_eq!(placed.get_pixel(60, 30)[0], 0);
    }

    #[test]
    fn a_stored_bitmap_does_not_count_as_a_change() {
        let imported = json!({ "subMasks": [{ "id": "s", "type": "ai-sky",
            "parameters": { LIGHTROOM_DIGEST_KEY: "D1" } }] });
        let mut stored = imported.clone();
        let parameters = stored["subMasks"][0]["parameters"].as_object_mut().unwrap();
        MaskGeometry::of(&json!({ "rotation": 2.0 })).store_mask_data(parameters, "data:x".into());
        assert!(same_mask(&stored, &imported));
        let mut changed = imported.clone();
        changed["subMasks"][0]["parameters"][LIGHTROOM_DIGEST_KEY] = json!("D2");
        assert!(!same_mask(&stored, &changed));
        // A shape keeps every parameter in the comparison.
        let shape = json!({ "subMasks": [{ "parameters": { "rotation": 1.0 } }] });
        let turned = json!({ "subMasks": [{ "parameters": { "rotation": 2.0 } }] });
        assert!(!same_mask(&shape, &turned));
    }

    #[test]
    fn a_missing_bitmap_is_warned_in_the_review() {
        let object = ai_xml(r#"crs:MaskSubType="0""#, OBJECT_GESTURE);
        let corrections = parse_corrections(&xmp(8, &correction_xml("", &object))).unwrap();
        let warnings = missing_bitmaps(&corrections, None);
        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0].contains("ThisIsRAW's AI makes it"),
            "{warnings:?}"
        );
    }

    /// `260131`'s Objects from the corpus `.acr`: the board they select sits in the lower half
    /// of the upright photo, across most of its width.
    #[test]
    #[ignore = "needs the Lightroom Classic corpus in images/lrc-corpus/"]
    fn corpus_bitmaps_land_on_the_board() {
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../images/lrc-corpus");
        let content = std::fs::read_to_string(corpus.join("260131-1065-R7-RAW.xmp")).unwrap();
        let corrections = parse_corrections(&content).unwrap();
        let frame = PhotoFrame {
            width: 6960.0,
            height: 4640.0,
            orientation: 8,
        };
        let (masks, _) = translate_corrections(&corrections, Some(frame));
        let mut adjustments = json!({ "masks": masks });
        let acr = AcrMasks::read(&corpus.join("260131-1065-R7-RAW.acr"))
            .unwrap()
            .unwrap();
        let warnings = fill_lightroom_bitmaps(&mut adjustments, &corrections, frame, &acr);
        assert!(warnings.is_empty(), "{warnings:?}");
        let object = adjustments["masks"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|mask| mask["subMasks"].as_array().unwrap())
            .find(|part| part["type"] == json!("ai-subject"))
            .expect("an Object");
        let data = object["parameters"]["maskDataBase64"].as_str().unwrap();
        let bitmap = image::load_from_memory(
            &base64::Engine::decode(
                &base64::engine::general_purpose::STANDARD,
                data.split_once(',').unwrap().1,
            )
            .unwrap(),
        )
        .unwrap()
        .to_luma8();
        assert_eq!(bitmap.dimensions(), (4640, 6960));
        let at = |x: f64, y: f64| bitmap.get_pixel((x * 4640.0) as u32, (y * 6960.0) as u32)[0];
        // In the export the board spans x 0.15–0.91 and y 0.47–0.78.
        assert!(at(0.5, 0.6) > 250, "{}", at(0.5, 0.6));
        assert!(at(0.5, 0.3) < 5 && at(0.5, 0.9) < 5 && at(0.05, 0.6) < 5);
    }

    #[test]
    fn importing_again_replaces_only_lightrooms_masks() {
        let own = json!({ "id": "mine", "name": "My mask" });
        let current = json!([
            { "id": "lightroom-A", LIGHTROOM_ID_KEY: "A", "name": "old A" },
            own,
            { "id": "lightroom-B", LIGHTROOM_ID_KEY: "B", "name": "gone in Lightroom" },
        ]);
        let imported = vec![
            json!({ LIGHTROOM_ID_KEY: "C", "name": "new C" }),
            json!({ LIGHTROOM_ID_KEY: "A", "name": "new A" }),
        ];
        let merged = merge_masks(Some(&current), imported);
        let names: Vec<&str> = merged
            .iter()
            .map(|mask| mask["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["new A", "My mask", "new C"]);
    }

    /// The masked corpus photos (Plan item 162): each RAW decodes upright to the size its XMP
    /// gives, so masks placed in that size's pixels land where Lightroom drew them; prints each
    /// photo's imported masks and warnings.
    /// Run: `cargo test --lib lightroom_masks::tests::corpus -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the Lightroom Classic corpus in images/lrc-corpus/"]
    fn corpus_photos_decode_to_their_xmp_size() {
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../images/lrc-corpus");
        let mut checked = 0;
        for entry in std::fs::read_dir(&corpus).unwrap().flatten() {
            let xmp_path = entry.path();
            if xmp_path
                .extension()
                .is_none_or(|extension| extension != "xmp")
            {
                continue;
            }
            let content = std::fs::read_to_string(&xmp_path).unwrap();
            let corrections = parse_corrections(&content).unwrap();
            if corrections.is_empty() {
                continue;
            }
            let settings: HashMap<String, String> = ["ImageWidth", "ImageLength", "Orientation"]
                .iter()
                .filter_map(|key| {
                    let start = content.find(&format!("tiff:{key}=\""))? + key.len() + 7;
                    let length = content[start..].find('"')?;
                    Some((key.to_string(), content[start..start + length].to_string()))
                })
                .collect();
            let frame = PhotoFrame::from_settings(&settings).expect("the XMP gives the size");
            let raw = std::fs::read_dir(&corpus)
                .unwrap()
                .flatten()
                .map(|entry| entry.path())
                .find(|path| {
                    path.file_stem() == xmp_path.file_stem() && crate::formats::is_raw_file(path)
                })
                .expect("the XMP's RAW");
            let developed = crate::raw_processing::develop_raw_image(
                &std::fs::read(&raw).unwrap(),
                false,
                2.5,
                String::new(),
                false,
                None,
            )
            .unwrap();
            let (masks, warnings) = translate_corrections(&corrections, Some(frame));
            eprintln!("\n{}:", raw.display());
            for mask in &masks {
                eprintln!("  {}: {}", mask["name"], describe(mask));
            }
            for warning in &warnings {
                eprintln!("  ! {warning}");
            }
            let (width, height) = frame.upright_size();
            assert_eq!(
                (developed.image.width(), developed.image.height()),
                (width as u32, height as u32),
                "{}",
                raw.display()
            );
            checked += 1;
        }
        assert!(checked > 0, "no masked photos in {}", corpus.display());
    }

    #[test]
    fn a_missing_photo_size_hides_shaped_masks() {
        let corrections = parse_corrections(&xmp(1, &correction_xml("", RADIAL))).unwrap();
        let (masks, warnings) = translate_corrections(&corrections, None);
        assert_eq!(masks[0]["visible"], json!(false));
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("does not give the photo's size"))
        );
    }
}
