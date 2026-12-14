//! Typed layers. A project keeps its layers as raw JSON, so unknown layer
//! types and keys survive a save; [`Layer::from_value`] gives the typed view
//! the engine compiles.
//!
//! Layer object: `{"type", "id", "name", "enabled", "opacity", "blend",
//! "range", "params"}`. Missing `enabled` means true, missing `opacity`
//! means 1, missing `blend` means normal, missing `range` means every
//! lightness, missing `params` means all defaults. Every parameter's default
//! is "no change".

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Exactly the keys and maths of the owner's `TIR LUT Recipe Template.json`
/// and `tir_cube_from_recipe.py` (docs/ASSUMPTIONS.md, V-7).
pub const TIR_RECIPE: &str = "tirRecipe";
/// Huebend's own controls: calibration, tone, HSL, saturation, wheels.
pub const GRADE: &str = "grade";
/// Point edits: picked colours moved in OKLCh, with a local falloff (M4).
pub const POINTS: &str = "points";
/// What a decomposed cube's Grade layer can't express (M6): a lattice of
/// differences keyed to the colours going into its Grade layer.
pub const RESIDUAL: &str = "residual";

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LayerError {
    #[error("a layer must be a JSON object")]
    NotObject,
    #[error("layer {id:?}: opacity {value} is outside 0–1")]
    BadOpacity { id: String, value: f64 },
    #[error("layer {id:?}: invalid params: {reason}")]
    BadParams { id: String, reason: String },
    #[error("layer {id:?}: unknown blend mode {value:?}")]
    BadBlend { id: String, value: String },
    #[error(
        "layer {id:?}: tone range must be four numbers 0–100, each at least the one before ({value})"
    )]
    BadRange { id: String, value: String },
}

/// The lightness range a layer applies in (FORMAT.md "Tone range"), as
/// OKLab L × 100 of the colour coming into the layer: it fades in from
/// `lo[0]` to `lo[1]`, applies fully up to `hi[0]` and fades out by `hi[1]`.
/// `lo[1] = 0` means no lower limit, `hi[0] = 100` no upper limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub lo: [f64; 2],
    pub hi: [f64; 2],
}

impl Range {
    pub const ALL: Range = Range {
        lo: [0.0, 0.0],
        hi: [100.0, 100.0],
    };

    pub fn from_slice(v: &[f64]) -> Option<Range> {
        let [a, b, c, d] = <[f64; 4]>::try_from(v).ok()?;
        let ok =
            [a, b, c, d].iter().all(|x| (0.0..=100.0).contains(x)) && a <= b && b <= c && c <= d;
        ok.then_some(Range {
            lo: [a, b],
            hi: [c, d],
        })
    }

    pub fn to_array(self) -> [f64; 4] {
        [self.lo[0], self.lo[1], self.hi[0], self.hi[1]]
    }

    pub fn is_all(self) -> bool {
        self.lo[1] <= 0.0 && self.hi[0] >= 100.0
    }
}

/// How a layer's result combines with what it got (before opacity).
/// `Luminosity` keeps only the layer's OKLab lightness change; `Color` keeps
/// only its OKLab a/b (hue and colour) change; `Hue` only its OKLCh hue
/// change; `Saturation` only its OKLCh chroma change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Blend {
    #[default]
    Normal,
    Luminosity,
    Color,
    Hue,
    Saturation,
}

impl Blend {
    pub const ALL: [Blend; 5] = [
        Blend::Normal,
        Blend::Luminosity,
        Blend::Color,
        Blend::Hue,
        Blend::Saturation,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Blend::Normal => "normal",
            Blend::Luminosity => "luminosity",
            Blend::Color => "color",
            Blend::Hue => "hue",
            Blend::Saturation => "saturation",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == s)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub opacity: f64,
    pub blend: Blend,
    /// `None` is every lightness.
    pub range: Option<Range>,
    pub kind: LayerKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LayerKind {
    TirRecipe(Box<TirRecipeParams>),
    Grade(Box<GradeParams>),
    Points(Box<PointsParams>),
    Residual(Box<ResidualParams>),
    /// A type this version doesn't know (or a later milestone's), with its
    /// raw params.
    Other {
        kind: String,
        params: Value,
    },
}

impl LayerKind {
    pub fn type_name(&self) -> &str {
        match self {
            LayerKind::TirRecipe(_) => TIR_RECIPE,
            LayerKind::Grade(_) => GRADE,
            LayerKind::Points(_) => POINTS,
            LayerKind::Residual(_) => RESIDUAL,
            LayerKind::Other { kind, .. } => kind,
        }
    }
}

fn str_field(obj: &Map<String, Value>, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

impl Layer {
    pub fn from_value(value: &Value) -> Result<Self, LayerError> {
        let obj = value.as_object().ok_or(LayerError::NotObject)?;
        let id = str_field(obj, "id");
        let kind_name = str_field(obj, "type");
        let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        let opacity = obj.get("opacity").and_then(Value::as_f64).unwrap_or(1.0);
        if !(0.0..=1.0).contains(&opacity) {
            return Err(LayerError::BadOpacity { id, value: opacity });
        }
        let blend = match obj.get("blend") {
            None | Some(Value::Null) => Blend::Normal,
            Some(v) => {
                let name = v.as_str().unwrap_or_default();
                Blend::parse(name).ok_or_else(|| LayerError::BadBlend {
                    id: id.clone(),
                    value: v.to_string().trim_matches('"').to_owned(),
                })?
            }
        };
        let range = match obj.get("range") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let nums: Option<Vec<f64>> = v
                    .as_array()
                    .map(|a| a.iter().map(Value::as_f64).collect())
                    .unwrap_or(None);
                let r = nums.as_deref().and_then(Range::from_slice).ok_or_else(|| {
                    LayerError::BadRange {
                        id: id.clone(),
                        value: v.to_string(),
                    }
                })?;
                (!r.is_all()).then_some(r)
            }
        };
        let params = obj
            .get("params")
            .cloned()
            .unwrap_or_else(|| Value::Object(Map::new()));
        let bad = |e: serde_json::Error| LayerError::BadParams {
            id: id.clone(),
            reason: e.to_string(),
        };
        let kind = match kind_name.as_str() {
            TIR_RECIPE => LayerKind::TirRecipe(serde_json::from_value(params).map_err(bad)?),
            GRADE => LayerKind::Grade(serde_json::from_value(params).map_err(bad)?),
            POINTS => LayerKind::Points(serde_json::from_value(params).map_err(bad)?),
            RESIDUAL => LayerKind::Residual(serde_json::from_value(params).map_err(bad)?),
            _ => LayerKind::Other {
                kind: kind_name,
                params,
            },
        };
        Ok(Self {
            name: str_field(obj, "name"),
            id,
            enabled,
            opacity,
            blend,
            range,
            kind,
        })
    }

    pub fn to_value(&self) -> Value {
        let params = match &self.kind {
            LayerKind::TirRecipe(p) => serde_json::to_value(p),
            LayerKind::Grade(p) => serde_json::to_value(p),
            LayerKind::Points(p) => serde_json::to_value(p),
            LayerKind::Residual(p) => serde_json::to_value(p),
            LayerKind::Other { params, .. } => Ok(params.clone()),
        }
        .expect("layer params serialize");
        let mut v = serde_json::json!({
            "type": self.kind.type_name(),
            "id": self.id,
            "name": self.name,
            "enabled": self.enabled,
            "opacity": self.opacity,
            "params": params,
        });
        // Normal is the default and left out, so older files stay as they were.
        if self.blend != Blend::Normal {
            v["blend"] = Value::from(self.blend.name());
        }
        if let Some(r) = self.range {
            v["range"] = serde_json::json!(r.to_array());
        }
        v
    }

    /// Param keys this version doesn't understand, as dotted paths. They are
    /// kept on save and ignored by the engine.
    pub fn unknown_param_keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        match &self.kind {
            LayerKind::TirRecipe(p) => {
                push_keys(&mut out, "", &p.extra);
                push_keys(&mut out, "splitTone.", &p.split_tone.extra);
                push_keys(&mut out, "monochrome.", &p.monochrome.extra);
                push_keys(&mut out, "curves.", &p.curves.extra);
            }
            LayerKind::Grade(p) => {
                push_keys(&mut out, "", &p.extra);
                push_keys(&mut out, "calibration.", &p.calibration.extra);
                push_keys(&mut out, "curves.", &p.curves.extra);
                push_keys(&mut out, "hsl.", &p.hsl.extra);
                push_keys(&mut out, "wheels.", &p.wheels.extra);
            }
            LayerKind::Points(p) => {
                push_keys(&mut out, "", &p.extra);
                for (i, point) in p.points.iter().enumerate() {
                    push_keys(&mut out, &format!("points.{i}."), &point.extra);
                }
            }
            LayerKind::Residual(p) => push_keys(&mut out, "", &p.extra),
            LayerKind::Other { .. } => {}
        }
        out
    }
}

fn push_keys(out: &mut Vec<String>, prefix: &str, extra: &Map<String, Value>) {
    out.extend(extra.keys().map(|k| format!("{prefix}{k}")));
}

// ---------------------------------------------------------------- curves

/// Tone curves as `[[x, y], …]` points in 0–255, Fritsch–Carlson monotone
/// cubic, each needing points at x = 0 and x = 255. `luma` is the master
/// curve: it is applied to each channel, before the channel's own curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Curves {
    pub luma: Vec<[f64; 2]>,
    pub red: Vec<[f64; 2]>,
    pub green: Vec<[f64; 2]>,
    pub blue: Vec<[f64; 2]>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub fn identity_curve() -> Vec<[f64; 2]> {
    vec![[0.0, 0.0], [255.0, 255.0]]
}

impl Default for Curves {
    fn default() -> Self {
        Self {
            luma: identity_curve(),
            red: identity_curve(),
            green: identity_curve(),
            blue: identity_curve(),
            extra: Map::new(),
        }
    }
}

// ---------------------------------------------------------------- tirRecipe

/// The recipe's slider keys. `name`, `size` and `amount` are not params:
/// on import they become the layer name, the export size and the opacity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TirRecipeParams {
    /// Linear multipliers per channel.
    pub gain: [f64; 3],
    /// Stops, −5..5, in linear light.
    pub exposure: f64,
    /// −100..100, S-curve around 0.5 (display).
    pub contrast: f64,
    /// −0.5..0.5 per channel.
    pub lift: [f64; 3],
    /// 0.2..5 per channel.
    pub gamma: [f64; 3],
    /// 0..2 per channel.
    pub wheel_gain: [f64; 3],
    /// −100..100 around Rec.709 luma.
    pub saturation: f64,
    pub split_tone: SplitTone,
    pub monochrome: Monochrome,
    pub curves: Curves,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for TirRecipeParams {
    fn default() -> Self {
        Self {
            gain: [1.0; 3],
            exposure: 0.0,
            contrast: 0.0,
            lift: [0.0; 3],
            gamma: [1.0; 3],
            wheel_gain: [1.0; 3],
            saturation: 0.0,
            split_tone: SplitTone::default(),
            monochrome: Monochrome::default(),
            curves: Curves::default(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SplitTone {
    /// Hues 0..360, strengths 0..100, balance −100..100.
    pub shadow_hue: f64,
    pub shadow_strength: f64,
    pub highlight_hue: f64,
    pub highlight_strength: f64,
    pub balance: f64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for SplitTone {
    fn default() -> Self {
        Self {
            shadow_hue: 220.0,
            shadow_strength: 0.0,
            highlight_hue: 40.0,
            highlight_strength: 0.0,
            balance: 0.0,
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Monochrome {
    pub enabled: bool,
    /// Channel weights, normalised to sum 1 (a zero sum counts as 1).
    pub mix: [f64; 3],
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Monochrome {
    fn default() -> Self {
        Self {
            enabled: false,
            mix: [0.30, 0.59, 0.11],
            extra: Map::new(),
        }
    }
}

// ---------------------------------------------------------------- grade

/// Huebend's own grading controls. Applied in this order: calibration
/// (linear sRGB), contrast and curves (display sRGB, 0–1), then HSL bands,
/// saturation and the zone wheels (OKLab / OKLCh).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GradeParams {
    pub calibration: Calibration,
    /// −100..100, the same S-curve as the recipe's contrast.
    pub contrast: f64,
    pub curves: Curves,
    pub hsl: Hsl,
    /// −100..100: OKLCh chroma × (1 + saturation / 100).
    pub saturation: f64,
    pub wheels: Wheels,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Camera-calibration style primaries, as a 3×3 matrix in linear sRGB that
/// keeps white white.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Calibration {
    pub red: Primary,
    pub green: Primary,
    pub blue: Primary,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// −100..100 each. Hue + turns red toward green, green toward blue and blue
/// toward red; − the other way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Primary {
    pub hue: f64,
    pub saturation: f64,
}

/// Eight hue bands, centred on the OKLCh hue of the named sRGB colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Hsl {
    pub red: HslBand,
    pub orange: HslBand,
    pub yellow: HslBand,
    pub green: HslBand,
    pub aqua: HslBand,
    pub blue: HslBand,
    pub purple: HslBand,
    pub magenta: HslBand,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Hsl {
    /// Bands in hue order, matching `HSL_BAND_COLOURS`.
    pub fn bands(&self) -> [&HslBand; 8] {
        [
            &self.red,
            &self.orange,
            &self.yellow,
            &self.green,
            &self.aqua,
            &self.blue,
            &self.purple,
            &self.magenta,
        ]
    }
}

/// The sRGB colour each HSL band is centred on, in `Hsl::bands` order.
pub const HSL_BAND_COLOURS: [(&str, [f64; 3]); 8] = [
    ("red", [1.0, 0.0, 0.0]),
    ("orange", [1.0, 0.5, 0.0]),
    ("yellow", [1.0, 1.0, 0.0]),
    ("green", [0.0, 1.0, 0.0]),
    ("aqua", [0.0, 1.0, 1.0]),
    ("blue", [0.0, 0.0, 1.0]),
    ("purple", [0.5, 0.0, 1.0]),
    ("magenta", [1.0, 0.0, 1.0]),
];

/// −100..100 each: hue shift (±30° at 100), chroma, lightness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HslBand {
    pub hue: f64,
    pub saturation: f64,
    pub lightness: f64,
}

/// Shadow, midtone and highlight wheels. Zones come from OKLab L with
/// smoothstep masks that always sum to 1; `balance` (−100..100) moves the
/// zone edges up (+) or down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Wheels {
    pub shadows: Wheel,
    pub midtones: Wheel,
    pub highlights: Wheel,
    pub balance: f64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `hue` 0..360 (OKLCh degrees), `strength` 0..100, `lightness` −100..100.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Wheel {
    pub hue: f64,
    pub strength: f64,
    pub lightness: f64,
}

// ---------------------------------------------------------------- points

/// Point edits (M4). Each point picks a source colour and moves it by an
/// OKLCh shift; colours around it follow with a smooth falloff that reaches
/// zero at twice the radius (OKLab distance), so colours further away are
/// untouched. Overlapping points add up.
/// A residual layer's params (FORMAT.md "residual"): `of` names the layer
/// whose input it is keyed to (the decomposed Grade, above it in the same
/// list); `data` is base64 of the differences as little-endian float32 RGB
/// triplets, red fastest, on an n³ lattice (n = cube root of the count).
/// The layer adds `data` sampled at that input (clamped to 0–1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResidualParams {
    pub of: String,
    pub data: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PointsParams {
    pub points: Vec<Point>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    /// The picked colour, display sRGB 0–1 (the layer's input, not the
    /// graded result).
    pub src: [f64; 3],
    pub shift: PointShift,
    /// OKLab distance at which the edit has fallen to about a fifth; it ends
    /// at twice this. 0.02..0.5.
    pub radius: f64,
    /// Disabled points are kept but do nothing.
    pub enabled: bool,
    /// Where the colour was picked, for the app's markers. No effect on the
    /// look.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<PickedAt>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Point {
    fn default() -> Self {
        Self {
            src: [0.5; 3],
            shift: PointShift::default(),
            radius: 0.1,
            enabled: true,
            at: None,
            extra: Map::new(),
        }
    }
}

/// A position on a preview photo: `image` is its path (relative to the
/// project file when saved, like `preview.images`), or `""` for the built-in
/// test chart; `x`, `y` are 0–1 from the top left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PickedAt {
    pub image: String,
    pub x: f64,
    pub y: f64,
}

/// `h` OKLCh hue in degrees (−180..180), `c` OKLCh chroma (−0.2..0.2), `l`
/// OKLab L (−0.3..0.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PointShift {
    pub h: f64,
    pub c: f64,
    pub l: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_fill_missing_fields() {
        let l = Layer::from_value(&json!({"type": "tirRecipe", "id": "l1"})).unwrap();
        assert!(l.enabled);
        assert_eq!(l.opacity, 1.0);
        assert_eq!(l.kind, LayerKind::TirRecipe(Box::default()));
        let l = Layer::from_value(&json!({"type": "grade", "params": {"contrast": 10}})).unwrap();
        let LayerKind::Grade(p) = l.kind else {
            panic!()
        };
        assert_eq!(p.contrast, 10.0);
        assert_eq!(p.wheels, Wheels::default());
    }

    #[test]
    fn nested_partial_params_merge_with_defaults() {
        let l = Layer::from_value(&json!({"type": "tirRecipe",
            "params": {"splitTone": {"shadowStrength": 30}, "curves": {"red": [[0,10],[255,255]]}}}))
        .unwrap();
        let LayerKind::TirRecipe(p) = l.kind else {
            panic!()
        };
        assert_eq!(p.split_tone.shadow_hue, 220.0);
        assert_eq!(p.split_tone.shadow_strength, 30.0);
        assert_eq!(p.curves.red, vec![[0.0, 10.0], [255.0, 255.0]]);
        assert_eq!(p.curves.luma, identity_curve());
    }

    #[test]
    fn unknown_keys_are_kept_and_reported() {
        let v = json!({"type": "grade", "id": "g", "params":
            {"later": 1, "wheels": {"future": true}}});
        let l = Layer::from_value(&v).unwrap();
        assert_eq!(l.unknown_param_keys(), vec!["later", "wheels.future"]);
        let back = Layer::from_value(&l.to_value()).unwrap();
        assert_eq!(back, l);
    }

    #[test]
    fn other_types_are_kept_raw() {
        let v = json!({"type": "hologram", "id": "r", "params": {"x": [1, 2]}});
        let l = Layer::from_value(&v).unwrap();
        assert_eq!(l.kind.type_name(), "hologram");
        assert_eq!(l.to_value()["params"], json!({"x": [1, 2]}));
    }

    #[test]
    fn points_parse_with_defaults_and_keep_unknown_keys() {
        let v = json!({"type": "points", "id": "p", "params": {"points": [
            {"src": [0.8, 0.55, 0.45], "shift": {"h": -4}, "radius": 0.08, "note": "skin",
                "at": {"image": "photos/a.jpg", "x": 0.25, "y": 0.5}},
            {}
        ]}});
        let l = Layer::from_value(&v).unwrap();
        let LayerKind::Points(p) = &l.kind else {
            panic!()
        };
        assert_eq!(p.points.len(), 2);
        assert_eq!(
            p.points[0].shift,
            PointShift {
                h: -4.0,
                c: 0.0,
                l: 0.0
            }
        );
        assert!(p.points[0].enabled);
        assert_eq!(
            p.points[0].at.as_ref().map(|a| a.image.as_str()),
            Some("photos/a.jpg")
        );
        assert_eq!(p.points[1], Point::default());
        assert_eq!(l.unknown_param_keys(), vec!["points.0.note"]);
        assert_eq!(Layer::from_value(&l.to_value()).unwrap(), l);
        // No params: no points.
        let l = Layer::from_value(&json!({"type": "points"})).unwrap();
        assert_eq!(l.kind, LayerKind::Points(Box::default()));
    }

    #[test]
    fn blend_defaults_to_normal_and_round_trips() {
        let l = Layer::from_value(&json!({"type": "grade"})).unwrap();
        assert_eq!(l.blend, Blend::Normal);
        assert!(l.to_value().get("blend").is_none());
        let l = Layer::from_value(&json!({"type": "grade", "blend": "luminosity"})).unwrap();
        assert_eq!(l.blend, Blend::Luminosity);
        assert_eq!(l.to_value()["blend"], "luminosity");
        assert_eq!(Layer::from_value(&l.to_value()).unwrap(), l);
        assert!(matches!(
            Layer::from_value(&json!({"type": "grade", "blend": "overlay"})),
            Err(LayerError::BadBlend { .. })
        ));
    }

    #[test]
    fn range_defaults_to_all_and_round_trips() {
        let l = Layer::from_value(&json!({"type": "grade"})).unwrap();
        assert_eq!(l.range, None);
        assert!(l.to_value().get("range").is_none());
        let l = Layer::from_value(&json!({"type": "grade", "range": [0, 0, 30, 55]})).unwrap();
        assert_eq!(
            l.range,
            Some(Range {
                lo: [0.0, 0.0],
                hi: [30.0, 55.0]
            })
        );
        assert_eq!(l.to_value()["range"], json!([0.0, 0.0, 30.0, 55.0]));
        assert_eq!(Layer::from_value(&l.to_value()).unwrap(), l);
        // The full range is the same as none.
        let all = Layer::from_value(&json!({"type": "grade", "range": [0, 0, 100, 100]})).unwrap();
        assert_eq!(all.range, None);
        for bad in [
            json!([0, 0, 30]),
            json!([0, 40, 30, 50]),
            json!([0, 0, 30, 101]),
            json!("shadows"),
            json!([0, 0, "a", 50]),
        ] {
            assert!(
                matches!(
                    Layer::from_value(&json!({"type": "grade", "range": bad})),
                    Err(LayerError::BadRange { .. })
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn rejects_bad_opacity_and_params() {
        assert!(matches!(
            Layer::from_value(&json!({"type": "grade", "opacity": 1.5})),
            Err(LayerError::BadOpacity { .. })
        ));
        assert!(matches!(
            Layer::from_value(&json!({"type": "grade", "params": {"contrast": "x"}})),
            Err(LayerError::BadParams { .. })
        ));
        assert_eq!(Layer::from_value(&json!(3)), Err(LayerError::NotObject));
    }
}
