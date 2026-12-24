//! Plan item 115: the fixed edits the reference renders use (`reference_renders.rs`). Each is
//! built for the size of its decoded photo, so shapes sit in the same place on any photo, and
//! lists the features it covers; a test checks that every feature is covered.
//!
//! Each edit sets every key of each tool it uses as the app saves it (`INITIAL_ADJUSTMENTS` in
//! `src/utils/adjustments.ts`) and names its tone mapper; keys of tools it does not use change
//! nothing. AI mask bitmaps are drawn here from simple shapes, so no model runs and they never
//! drift (owner 2026-12-03); the models' own output is timed by the engine benchmark instead.
//!
//! Changing an edit changes its references: bump `EDIT_SET_VERSION` and record why in
//! `HANDOFF.md` when the references are made again.

use image::{GrayImage, Luma};
use serde_json::{Value, json};

use crate::custom_profile::{FORMAT_VERSION, ProfileData, Shaper, encode_table};
use crate::dehaze::DehazeVersion;
use crate::lut_processing::{Lut, embed_lut};

/// The edit set's version, recorded with the stored references.
pub(crate) const EDIT_SET_VERSION: u32 = 1;

/// What the reference edits must cover: every fork feature that renders (Plan item 115).
/// Later waves add theirs (item 41's mask Edge, item 105's per-mask Zone and Point Color).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Feature {
    ToneMapperNatural,
    ToneMapperAgx,
    ToneMapperBasic,
    BasicTone,
    Curves,
    ColorGrading,
    Hsl,
    PointColor,
    ZoneColorGrading,
    OrbitBlendPad,
    Monochrome,
    Lut,
    CustomProfile,
    GlowHalationColour,
    Detail,
    Grain,
    Vignette,
    Geometry,
    LensCorrectionV1,
    LensCorrectionV2,
    LightroomPreset,
    MaskRadial,
    MaskLinear,
    MaskBrush,
    MaskFlow,
    MaskColor,
    MaskLuminance,
    MaskAiSubject,
    MaskAiForeground,
    MaskAiSky,
    MaskAiDepth,
    MaskAll,
    MaskSubtract,
    MaskIntersect,
    MaskBlendMode,
}

impl Feature {
    pub const ALL: [Feature; 35] = [
        Feature::ToneMapperNatural,
        Feature::ToneMapperAgx,
        Feature::ToneMapperBasic,
        Feature::BasicTone,
        Feature::Curves,
        Feature::ColorGrading,
        Feature::Hsl,
        Feature::PointColor,
        Feature::ZoneColorGrading,
        Feature::OrbitBlendPad,
        Feature::Monochrome,
        Feature::Lut,
        Feature::CustomProfile,
        Feature::GlowHalationColour,
        Feature::Detail,
        Feature::Grain,
        Feature::Vignette,
        Feature::Geometry,
        Feature::LensCorrectionV1,
        Feature::LensCorrectionV2,
        Feature::LightroomPreset,
        Feature::MaskRadial,
        Feature::MaskLinear,
        Feature::MaskBrush,
        Feature::MaskFlow,
        Feature::MaskColor,
        Feature::MaskLuminance,
        Feature::MaskAiSubject,
        Feature::MaskAiForeground,
        Feature::MaskAiSky,
        Feature::MaskAiDepth,
        Feature::MaskAll,
        Feature::MaskSubtract,
        Feature::MaskIntersect,
        Feature::MaskBlendMode,
    ];
}

/// The photo an edit renders.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Photo {
    /// A file in the owner's reference folder (`images/`, `HANDOFF.md`).
    File(&'static str),
    /// `reference_renders::scene` at this size, which needs no file.
    Scene(u32, u32),
}

/// The size of the decoded photo an edit is built for, in pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    fn x(self, fraction: f64) -> f64 {
        fraction * self.width as f64
    }

    fn y(self, fraction: f64) -> f64 {
        fraction * self.height as f64
    }

    fn short(self, fraction: f64) -> f64 {
        fraction * self.width.min(self.height) as f64
    }
}

pub(crate) struct ReferenceEdit {
    pub name: &'static str,
    pub photo: Photo,
    pub covers: &'static [Feature],
    /// The edit for its photo at `Size`.
    pub adjustments: fn(Size) -> Value,
}

/// The reference edits, one or more per photo.
pub(crate) const REFERENCE_EDITS: [ReferenceEdit; 8] = [
    ReferenceEdit {
        name: "sky-natural",
        photo: Photo::File("sky-highlights-shadows.RAF"),
        covers: &[
            Feature::ToneMapperNatural,
            Feature::BasicTone,
            Feature::MaskAiSky,
            Feature::MaskLinear,
            Feature::MaskLuminance,
        ],
        adjustments: sky_natural,
    },
    ReferenceEdit {
        name: "portrait-local",
        photo: Photo::File("portrait.CR3"),
        covers: &[
            Feature::MaskAiSubject,
            Feature::MaskRadial,
            Feature::MaskBrush,
            Feature::MaskIntersect,
            Feature::PointColor,
            Feature::ColorGrading,
            Feature::GlowHalationColour,
        ],
        adjustments: portrait_local,
    },
    ReferenceEdit {
        name: "high-iso-detail",
        photo: Photo::File("high-iso.CR3"),
        covers: &[
            Feature::ToneMapperAgx,
            Feature::Detail,
            Feature::Grain,
            Feature::Vignette,
        ],
        adjustments: high_iso_detail,
    },
    ReferenceEdit {
        name: "architecture-geometry",
        photo: Photo::File("architecture.CR3"),
        covers: &[
            Feature::LensCorrectionV1,
            Feature::Geometry,
            Feature::MaskColor,
            Feature::MaskFlow,
            Feature::MaskSubtract,
        ],
        adjustments: architecture_geometry,
    },
    ReferenceEdit {
        name: "colourful-looks",
        photo: Photo::File("colourful.CR3"),
        covers: &[
            Feature::Lut,
            Feature::CustomProfile,
            Feature::Hsl,
            Feature::MaskAiForeground,
            Feature::MaskBlendMode,
        ],
        adjustments: colourful_looks,
    },
    ReferenceEdit {
        name: "tiff-lightroom-preset",
        photo: Photo::File("TIFF.tif"),
        covers: &[Feature::ToneMapperBasic, Feature::LightroomPreset],
        adjustments: tiff_lightroom_preset,
    },
    ReferenceEdit {
        name: "50mp-bw-zones",
        photo: Photo::File("50MP.ORF"),
        covers: &[
            Feature::Monochrome,
            Feature::ZoneColorGrading,
            Feature::OrbitBlendPad,
            Feature::LensCorrectionV2,
            Feature::MaskAiDepth,
            Feature::MaskAll,
        ],
        adjustments: bw_zones,
    },
    ReferenceEdit {
        name: "synthetic-curves",
        photo: Photo::Scene(1200, 800),
        covers: &[Feature::Curves],
        adjustments: synthetic_curves,
    },
];

/// What every edit starts from: its tone mapper, and lens correction as new edits save it
/// (version 2, no lens chosen: nothing corrected).
fn base(tone_mapper: &str) -> Value {
    json!({
        "toneMapper": tone_mapper,
        "sectionVisibility": { "zoneTint": true },
        "lensCorrectionVersion": 2,
        "lensCorrectionMode": "manual",
        "showClipping": false,
    })
}

/// [`base`] for the photo `file`: RAW files render with Natural, the default for unedited RAWs
/// and the one matched to Adobe Standard; other files with Basic.
pub(crate) fn base_for(file: &str) -> Value {
    base(if crate::formats::is_raw_file(file) {
        "natural"
    } else {
        "basic"
    })
}

/// The photos of `images/` item 19b's phase (c) compares with Lightroom Classic: one each from
/// Fujifilm, Canon and OM, chosen by the owner for their bright and deep tones, and a dark dusk
/// scene (OM) where an early Blacks fit crushed the middle tones (2026-12-05); then a hazy
/// scene (Canon) with Lightroom exports for Dehaze only (Plan item 161, option C step 3,
/// 2026-12-23).
pub(crate) const TONE_SWEEP_PHOTOS: [&str; 5] = [
    "fuji-original.RAF",
    "canon-original.CR3",
    "om3-original.ORF",
    "om3-dusk-original.ORF",
    "250203-8211-R7-RAW.cr3",
];

/// The photos of `images/` Natural's tone curve is fitted to (Plan item 1, owner 2026-12-06):
/// two per camera, chosen to cover high contrast, middle tones, high key and low key, each with
/// a Lightroom Classic export at Adobe Standard with every slider at 0 (the "TIR plain" preset;
/// 16-bit sRGB TIFF, 2560 px long edge) as `images/tone-sweeps-lrc/<stem>_plain.tif`.
pub(crate) const NATURAL_FIT_PHOTOS: [&str; 6] = [
    "fuji-high-contrast.RAF",
    "fuji-midtones.RAF",
    "canon-midtones.CR3",
    "canon-highkey.CR3",
    "om3-midtones.ORF",
    "om3-dusk-original.ORF",
];

/// A slider swept on the photos and compared with the same Lightroom Classic slider.
pub(crate) struct SweptSlider {
    /// ThisIsRAW's adjustment key, also the start of the sweep's labels (`clarity+25`).
    pub key: &'static str,
    /// Lightroom Classic's setting (`crs:Clarity2012`).
    pub lightroom: &'static str,
    /// Whether it changes local contrast, so its fit also reads detail and colourfulness, not
    /// only tone.
    pub detail: bool,
}

const fn tone_slider(key: &'static str, lightroom: &'static str) -> SweptSlider {
    SweptSlider {
        key,
        lightroom,
        detail: false,
    }
}

const fn detail_slider(key: &'static str, lightroom: &'static str) -> SweptSlider {
    SweptSlider {
        key,
        lightroom,
        detail: true,
    }
}

/// The sliders it compares, one at a time: Whites and Blacks (owner 2026-12-05, the two left
/// open by phase (b)), Highlights, Shadows and Contrast (Plan item 161 phase 4, owner
/// 2026-12-20: the three behind the largest import misses), then Clarity, Texture (ThisIsRAW's
/// Structure) and Dehaze (phase 4's rest, owner 2026-12-21).
pub(crate) const TONE_SWEEP_SLIDERS: [SweptSlider; 8] = [
    tone_slider("whites", "Whites2012"),
    tone_slider("blacks", "Blacks2012"),
    tone_slider("highlights", "Highlights2012"),
    tone_slider("shadows", "Shadows2012"),
    tone_slider("contrast", "Contrast2012"),
    detail_slider("clarity", "Clarity2012"),
    detail_slider("structure", "Texture"),
    detail_slider("dehaze", "Dehaze"),
];

/// The values each swept slider is rendered at: every 10, so the fit to Lightroom Classic can
/// read ThisIsRAW's response between them, plus ±25. The Lightroom Classic exports use ±25, ±50
/// and ±100; the comparison skips values without one. The colour chart's sweep uses them too.
pub(crate) const TONE_SWEEP_VALUES: [i32; 22] = [
    -100, -90, -80, -70, -60, -50, -40, -30, -25, -20, -10, 10, 20, 25, 30, 40, 50, 60, 70, 80, 90,
    100,
];

/// The tone sweep of the photo `file`: its plain render, then each slider of
/// `TONE_SWEEP_SLIDERS` alone at each of `TONE_SWEEP_VALUES`, each with a label for its file
/// name (`plain`, `whites+100`, `shadows-25`), each from [`base_for`] the photo as a new edit,
/// so on the current Dehaze (Plan item 161 decision 18).
pub(crate) fn tone_sweep(file: &str) -> Vec<(String, Value)> {
    let plain = base_for(file);
    let swept = TONE_SWEEP_SLIDERS.iter().flat_map(|slider| {
        TONE_SWEEP_VALUES.iter().map(move |value| {
            (
                format!("{}{value:+}", slider.key),
                with(
                    base_for(file),
                    json!({ slider.key: value, DehazeVersion::KEY: 2 }),
                ),
            )
        })
    });
    std::iter::once(("plain".to_string(), plain))
        .chain(swept)
        .collect()
}

/// The colour chart compared with Lightroom Classic (Plan item 161 phase 4): a synthetic
/// 16-bit sRGB TIFF in `images/`, written by `reference_renders`' `lightroom_sweep_inputs`.
pub(crate) const COLOUR_CHART: &str = "lrc-colour/chart.tif";

/// A colour slider swept on the chart and compared with the same Lightroom Classic slider.
pub(crate) struct ColourSlider {
    /// The start of the sweep's labels (`vibrance+25`, `reds-hue-50`).
    pub label: String,
    /// Lightroom Classic's setting (`crs:HueAdjustmentRed`).
    pub lightroom: String,
    /// Where ThisIsRAW keeps it in an edit (`["hsl", "reds", "hue"]`).
    path: Vec<&'static str>,
}

impl ColourSlider {
    /// The HSL component it moves (`hue`, `saturation`, `luminance`); `None` for Vibrance and
    /// Saturation.
    pub fn hsl_component(&self) -> Option<&'static str> {
        match self.path.as_slice() {
            ["hsl", _, component] => Some(*component),
            _ => None,
        }
    }

    /// `edit` with this slider at `value`.
    fn applied(&self, edit: Value, value: i32) -> Value {
        let (key, inner) = self.path.split_first().expect("a slider has a key");
        let nested = inner
            .iter()
            .rev()
            .fold(json!(value), |inside, key| json!({ *key: inside }));
        with(edit, json!({ *key: nested }))
    }
}

/// The colour sliders the chart compares, one at a time (owner 2026-12-21): Vibrance,
/// Saturation and every HSL slider, each colour's Hue, Saturation and Luminance in turn.
pub(crate) fn colour_sweep_sliders() -> Vec<ColourSlider> {
    let global =
        [("vibrance", "Vibrance"), ("saturation", "Saturation")].map(|(key, name)| ColourSlider {
            label: key.to_string(),
            lightroom: name.to_string(),
            path: vec![key],
        });
    let hsl = crate::lightroom_xmp::HSL_COLORS
        .iter()
        .flat_map(|(lightroom_color, color)| {
            crate::lightroom_xmp::HSL_COMPONENTS
                .iter()
                .map(move |(prefix, component)| ColourSlider {
                    label: format!("{color}-{component}"),
                    lightroom: format!("{prefix}{lightroom_color}"),
                    path: vec!["hsl", color, component],
                })
        });
    global.into_iter().chain(hsl).collect()
}

/// The colour chart's sweep: its plain render, then each of [`colour_sweep_sliders`] alone at
/// each of `TONE_SWEEP_VALUES`, labelled as [`tone_sweep`]'s, each from [`base_for`] the chart.
pub(crate) fn colour_sweep(file: &str) -> Vec<(String, Value)> {
    let mut sweep = vec![("plain".to_string(), base_for(file))];
    for slider in colour_sweep_sliders() {
        for value in TONE_SWEEP_VALUES {
            sweep.push((
                format!("{}{value:+}", slider.label),
                slider.applied(base_for(file), value),
            ));
        }
    }
    sweep
}

/// The neutral grey ramp Lightroom Classic's curves were measured on (Plan item 161 phase 3),
/// also colour grading's target (phase 6): a 16-bit TIFF in `images/`, 1024 columns from black
/// to white.
pub(crate) const GREY_RAMP: &str = "lrc-ramp/ramp.tif";

/// One step of a Lightroom Classic sweep that moves several settings together: the label its
/// files carry and the Lightroom settings it sets (`crs:` names, as written in an XMP).
pub(crate) struct LightroomStep {
    pub label: String,
    pub settings: Vec<(&'static str, String)>,
}

impl LightroomStep {
    fn new(label: String, settings: &[(&'static str, &str)]) -> Self {
        Self {
            label,
            settings: settings
                .iter()
                .map(|(key, value)| (*key, value.to_string()))
                .collect(),
        }
    }

    /// The step's settings as an XMP holding just them.
    fn xmp(&self) -> String {
        let attributes: String = self
            .settings
            .iter()
            .map(|(key, value)| format!(" crs:{key}=\"{value}\""))
            .collect();
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"{attributes}/></rdf:RDF></x:xmpmeta>"#
        )
    }

    /// `edit` with the step's settings as the Lightroom import translates them.
    fn imported_into(&self, edit: Value) -> Value {
        let (_, patch) = crate::lightroom_xmp::preset_adjustments(&self.xmp())
            .unwrap_or_else(|error| panic!("{}: {error}", self.label));
        with(edit, patch)
    }
}

/// The colour grading steps measured on the grey ramp (Plan item 161 phase 6, decision 31):
/// each region (and Global) at an orange and a blue hue with saturation 50 and 100, each
/// region's luminance at ±50, and a split tone (blue shadows, orange highlights) at the default
/// Blending and Balance, at Blending 0 and 100, and at Balance ±50.
pub(crate) fn colour_grading_steps() -> Vec<LightroomStep> {
    let mut steps = Vec::new();
    for (region, hue, saturation) in [
        (
            "shadows",
            "SplitToningShadowHue",
            "SplitToningShadowSaturation",
        ),
        ("midtones", "ColorGradeMidtoneHue", "ColorGradeMidtoneSat"),
        (
            "highlights",
            "SplitToningHighlightHue",
            "SplitToningHighlightSaturation",
        ),
        ("global", "ColorGradeGlobalHue", "ColorGradeGlobalSat"),
    ] {
        for hue_value in ["40", "220"] {
            for saturation_value in ["50", "100"] {
                steps.push(LightroomStep::new(
                    format!("{region}-h{hue_value}-s{saturation_value}"),
                    &[(hue, hue_value), (saturation, saturation_value)],
                ));
            }
        }
    }
    for (region, luminance) in [
        ("shadows", "ColorGradeShadowLum"),
        ("midtones", "ColorGradeMidtoneLum"),
        ("highlights", "ColorGradeHighlightLum"),
        ("global", "ColorGradeGlobalLum"),
    ] {
        for value in ["-50", "+50"] {
            steps.push(LightroomStep::new(
                format!("{region}-lum{value}"),
                &[(luminance, value)],
            ));
        }
    }
    let split = [
        ("SplitToningShadowHue", "220"),
        ("SplitToningShadowSaturation", "50"),
        ("SplitToningHighlightHue", "40"),
        ("SplitToningHighlightSaturation", "50"),
    ];
    steps.push(LightroomStep::new("split".to_string(), &split));
    for (label, setting) in [
        ("split-blend0", ("ColorGradeBlending", "0")),
        ("split-blend100", ("ColorGradeBlending", "100")),
        ("split-balance-50", ("SplitToningBalance", "-50")),
        ("split-balance+50", ("SplitToningBalance", "+50")),
    ] {
        let mut settings = split.to_vec();
        settings.push(setting);
        steps.push(LightroomStep::new(label.to_string(), &settings));
    }
    steps
}

/// Lightroom's B&W Mix sliders and the start of their sweep labels.
pub(crate) const GRAY_MIXER: [(&str, &str); 8] = [
    ("GrayMixerRed", "red"),
    ("GrayMixerOrange", "orange"),
    ("GrayMixerYellow", "yellow"),
    ("GrayMixerGreen", "green"),
    ("GrayMixerAqua", "aqua"),
    ("GrayMixerBlue", "blue"),
    ("GrayMixerPurple", "purple"),
    ("GrayMixerMagenta", "magenta"),
];

/// Lightroom's plain black and white: grayscale on, every B&W Mix slider at 0.
fn plain_black_and_white() -> Vec<(&'static str, &'static str)> {
    std::iter::once(("ConvertToGrayscale", "True"))
        .chain(GRAY_MIXER.iter().map(|(key, _)| (*key, "0")))
        .collect()
}

/// The black-and-white steps measured on the colour chart (decision 30): Lightroom's plain
/// black and white (its B&W Mix at 0), and the same with HSL Luminance moved, to see whether
/// Lightroom ignores HSL in black and white.
pub(crate) fn black_and_white_steps() -> Vec<LightroomStep> {
    let plain = plain_black_and_white();
    let mut with_hsl = plain.clone();
    with_hsl.extend([
        ("LuminanceAdjustmentRed", "+100"),
        ("LuminanceAdjustmentBlue", "-100"),
    ]);
    vec![
        LightroomStep::new("bw".to_string(), &plain),
        LightroomStep::new("bw-hsl".to_string(), &with_hsl),
    ]
}

/// The B&W mixer plan's phase 0 steps on the colour chart (`BW_MIXER_PLAN.md`): Lightroom's
/// plain black and white, then each B&W Mix slider alone at −100, −50, +50 and +100 (`bw`,
/// `red-100`, `blue+50`).
pub(crate) fn black_and_white_mix_steps() -> Vec<LightroomStep> {
    let plain = plain_black_and_white();
    let mut steps = vec![LightroomStep::new("bw".to_string(), &plain)];
    for (key, label) in GRAY_MIXER {
        for value in ["-100", "-50", "+50", "+100"] {
            let settings: Vec<(&'static str, &str)> = plain
                .iter()
                .map(|(name, plain_value)| (*name, if *name == key { value } else { plain_value }))
                .collect();
            steps.push(LightroomStep::new(format!("{label}{value}"), &settings));
        }
    }
    steps
}

/// The grey ramp's colour grading sweep: its plain render, then each of
/// [`colour_grading_steps`] as the Lightroom import translates it, each from [`base_for`] the
/// ramp.
pub(crate) fn colour_grading_sweep(file: &str) -> Vec<(String, Value)> {
    std::iter::once(("plain".to_string(), base_for(file)))
        .chain(
            colour_grading_steps()
                .iter()
                .map(|step| (step.label.clone(), step.imported_into(base_for(file)))),
        )
        .collect()
}

/// The colour chart plain and in ThisIsRAW's black and white, for [`black_and_white_steps`]'
/// plain step (the HSL step needs no render: it checks Lightroom against itself).
pub(crate) fn black_and_white_sweep(file: &str) -> Vec<(String, Value)> {
    vec![
        ("plain".to_string(), base_for(file)),
        (
            "bw".to_string(),
            with(base_for(file), json!({ "monochrome": true })),
        ),
    ]
}

/// The colour chart with each of [`black_and_white_mix_steps`] as the Lightroom import
/// translates it (its `bw` step is ThisIsRAW's plain black and white), each from [`base_for`]
/// the chart.
pub(crate) fn black_and_white_mix_sweep(file: &str) -> Vec<(String, Value)> {
    black_and_white_mix_steps()
        .iter()
        .map(|step| (step.label.clone(), step.imported_into(base_for(file))))
        .collect()
}

/// The Orbit Blend Pad's engine limits on the photo `file` (Plan item 104): for each pad tool
/// whose engine limit passes its slider's end, the slider alone at that end (`contrast+100`)
/// and the same with a pad at its anchor taking it to the limit (`contrast+150`), so the owner
/// can see the limit renders cleanly. Each from [`base_for`] the photo.
pub(crate) fn pad_limit_sweep(file: &str) -> Vec<(String, Value)> {
    let mut sweep = vec![("plain".to_string(), base_for(file))];
    for parameter in crate::blend_pad::PARAMETERS.iter().filter(|p| !p.wraps) {
        for (end, limit) in [
            (parameter.min, parameter.engine_min),
            (parameter.max, parameter.engine_max),
        ] {
            if end == limit {
                continue;
            }
            let id = parameter.id;
            let at_end = with(base_for(file), json!({ id: end }));
            let pad = json!({
                "version": 1,
                "enabled": true,
                "shape": "circle",
                "amount": 1,
                "puck": { "x": 0, "y": 1 },
                "anchors": [{ "id": "a", "param": id, "t": 0.25, "target": limit - end }],
            });
            let at_limit = with(at_end.clone(), json!({ "blendPad": pad }));
            sweep.push((format!("{id}{end:+}"), at_end));
            sweep.push((format!("{id}{limit:+}"), at_limit));
        }
    }
    sweep
}

/// `edit` with `changes` on top (top-level keys replaced).
fn with(mut edit: Value, changes: Value) -> Value {
    if let (Some(edit), Value::Object(changes)) = (edit.as_object_mut(), changes) {
        edit.extend(changes);
    }
    edit
}

fn mask(name: &str, adjustments: Value, sub_masks: Vec<Value>) -> Value {
    json!({
        "id": name,
        "name": name,
        "visible": true,
        "invert": false,
        "opacity": 100,
        "blendMode": "normal",
        "adjustments": adjustments,
        "subMasks": sub_masks,
    })
}

fn sub_mask(kind: &str, mode: &str, parameters: Value) -> Value {
    json!({
        "id": format!("{kind}-{mode}"),
        "type": kind,
        "visible": true,
        "invert": false,
        "opacity": 100,
        "mode": mode,
        "parameters": parameters,
    })
}

/// An AI mask's stored bitmap (as `ai_commands` stores one) drawn from `strength` (0–1) at each
/// position as fractions of the photo.
fn ai_bitmap(size: Size, strength: impl Fn(f64, f64) -> f64) -> String {
    let bitmap = GrayImage::from_fn(size.width, size.height, |x, y| {
        let value = strength(
            (x as f64 + 0.5) / size.width as f64,
            (y as f64 + 0.5) / size.height as f64,
        );
        Luma([(value.clamp(0.0, 1.0) * 255.0).round() as u8])
    });
    crate::ai_commands::encode_to_base64_png(&bitmap).unwrap()
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A 3D table (RGB per lattice point, red fastest) of `look` on 0–1 inputs, as LUTs and custom
/// profiles store theirs.
fn lattice(size: u32, look: impl Fn([f32; 3]) -> [f32; 3]) -> Vec<f32> {
    let step = |i: u32| i as f32 / (size - 1) as f32;
    (0..size)
        .flat_map(|b| (0..size).flat_map(move |g| (0..size).map(move |r| [r, g, b])))
        .flat_map(|[r, g, b]| look([step(r), step(g), step(b)]))
        .collect()
}

fn sky_natural(size: Size) -> Value {
    let sky = ai_bitmap(size, |_, y| 1.0 - smoothstep(0.38, 0.48, y));
    with(
        base("natural"),
        json!({
            "exposure": 0.3,
            "contrast": 10,
            "highlights": -60,
            "shadows": 40,
            "whites": 10,
            "blacks": -10,
            "masks": [
                mask(
                    "Sky",
                    json!({ "exposure": -0.4, "temperature": -10, "dehaze": 20 }),
                    vec![sub_mask("ai-sky", "additive", json!({
                        "maskDataBase64": sky, "grow": 0, "feather": 20,
                    }))],
                ),
                mask(
                    "Ground",
                    json!({ "exposure": 0.25, "clarity": 15 }),
                    vec![sub_mask("linear", "additive", json!({
                        "startX": size.x(0.5), "startY": size.y(1.0),
                        "endX": size.x(0.5), "endY": size.y(0.7),
                        "range": size.short(0.1),
                    }))],
                ),
                mask(
                    "Deep shadows",
                    json!({ "shadows": 25, "saturation": -10 }),
                    vec![sub_mask("luminance", "additive", json!({
                        "targetX": size.x(0.5), "targetY": size.y(0.85),
                        "minLuminance": 0, "maxLuminance": 25, "minFade": 0, "maxFade": 10,
                        "feather": 20,
                    }))],
                ),
            ],
        }),
    )
}

fn portrait_local(size: Size) -> Value {
    let subject = ai_bitmap(size, |x, y| {
        let d = ((x - 0.5) / 0.22).powi(2) + ((y - 0.45) / 0.4).powi(2);
        1.0 - smoothstep(0.85, 1.0, d)
    });
    with(
        base("natural"),
        json!({
            "colorGrading": {
                "balance": 10,
                "blending": 50,
                "global": { "hue": 0, "saturation": 0, "luminance": 0 },
                "shadows": { "hue": 210, "saturation": 15, "luminance": -5 },
                "midtones": { "hue": 0, "saturation": 0, "luminance": 0 },
                "highlights": { "hue": 40, "saturation": 20, "luminance": 0 },
            },
            "pointColors": [{
                "id": "skin",
                "hue": 30, "saturation": 40, "luminance": 60,
                "hueShift": -5, "saturationShift": -15, "luminanceShift": 10,
                "variance": 50,
                "hueRange": { "min": -10, "max": 10, "minFade": 15, "maxFade": 15 },
                "saturationRange": { "min": -15, "max": 15, "minFade": 20, "maxFade": 20 },
                "luminanceRange": { "min": -20, "max": 20, "minFade": 25, "maxFade": 25 },
            }],
            "glowAmount": 25,
            "glowHue": 50,
            "glowSaturation": 40,
            "halationAmount": 20,
            "halationHue": 5,
            "masks": [
                mask(
                    "Subject",
                    json!({ "exposure": 0.2, "clarity": -15 }),
                    vec![sub_mask("ai-subject", "additive", json!({
                        "startX": size.x(0.25), "startY": size.y(0.05),
                        "endX": size.x(0.75), "endY": size.y(0.95),
                        "maskDataBase64": subject, "grow": 0, "feather": 0,
                    }))],
                ),
                mask(
                    "Face light",
                    json!({ "exposure": 0.3, "highlights": -20 }),
                    vec![
                        sub_mask("ai-subject", "additive", json!({
                            "startX": size.x(0.25), "startY": size.y(0.05),
                            "endX": size.x(0.75), "endY": size.y(0.95),
                            "maskDataBase64": subject, "grow": 0, "feather": 0,
                        })),
                        sub_mask("radial", "intersect", json!({
                            "centerX": size.x(0.5), "centerY": size.y(0.3),
                            "radiusX": size.short(0.18), "radiusY": size.short(0.22),
                            "rotation": 10, "feather": 0.5,
                        })),
                    ],
                ),
                mask(
                    "Dodge",
                    json!({ "exposure": 0.35 }),
                    vec![sub_mask("brush", "additive", json!({
                        "lines": [{
                            "tool": "brush",
                            "brushSize": size.short(0.05),
                            "feather": 0.5,
                            "points": [
                                { "x": size.x(0.42), "y": size.y(0.25) },
                                { "x": size.x(0.5), "y": size.y(0.22) },
                                { "x": size.x(0.58), "y": size.y(0.25) },
                            ],
                        }],
                    }))],
                ),
            ],
        }),
    )
}

fn high_iso_detail(_size: Size) -> Value {
    with(
        base("agx"),
        json!({
            "exposure": 0.5,
            "sharpness": 40,
            "sharpnessThreshold": 15,
            "lumaNoiseReduction": 30,
            "colorNoiseReduction": 40,
            "clarity": 20,
            "structure": 15,
            "dehaze": 10,
            "grainAmount": 20,
            "grainSize": 25,
            "grainRoughness": 50,
            "vignetteAmount": -20,
            "vignetteCenterX": 0.5,
            "vignetteCenterY": 0.5,
            "vignetteFeather": 50,
            "vignetteMidpoint": 50,
            "vignetteRoundness": 0,
        }),
    )
}

/// Lens correction's amounts and switches as the app saves them, with `changes` on top.
fn lens_correction(changes: Value) -> Value {
    with(
        json!({
            "lensDistortionAmount": 100,
            "lensVignetteAmount": 100,
            "lensTcaAmount": 100,
            "lensDistortionEnabled": true,
            "lensTcaEnabled": true,
            "lensVignetteEnabled": true,
        }),
        changes,
    )
}

fn architecture_geometry(size: Size) -> Value {
    // Its lens records no name, so no Lensfun profile matches: the stored version 1 values.
    let lens = lens_correction(json!({
        "lensCorrectionVersion": 1,
        "lensDistortionParams": {
            "k1": -0.02, "k2": 0.005, "k3": 0.0, "model": 0,
            "tca_vr": 1.0002, "tca_vb": 0.9998,
            "vig_k1": -0.3, "vig_k2": 0.1, "vig_k3": 0.0,
        },
    }));
    with(
        with(base("natural"), lens),
        json!({
            "transformVertical": -15,
            "transformHorizontal": 0,
            "transformRotate": 0,
            "transformDistortion": 0,
            "transformAspect": 0,
            "transformScale": 100,
            "transformXOffset": 0,
            "transformYOffset": 0,
            "rotation": 1.5,
            "crop": {
                "x": size.x(0.05), "y": size.y(0.05),
                "width": size.x(0.9), "height": size.y(0.9),
            },
            "masks": [mask(
                "Facade colour",
                json!({ "saturation": 25, "temperature": 8 }),
                vec![
                    sub_mask("color", "additive", json!({
                        "targetX": size.x(0.5), "targetY": size.y(0.5),
                        "tolerance": 25, "grow": 0, "feather": 35,
                    })),
                    sub_mask("flow", "subtractive", json!({
                        "lines": [{
                            "tool": "brush",
                            "brushSize": size.short(0.08),
                            "feather": 0.5,
                            "flow": 30,
                            "points": [
                                { "x": size.x(0.3), "y": size.y(0.7) },
                                { "x": size.x(0.7), "y": size.y(0.7) },
                            ],
                        }],
                    })),
                ],
            )],
        }),
    )
}

fn colourful_looks(size: Size) -> Value {
    let warm_lut = Lut {
        size: 17,
        data: lattice(17, |[r, g, b]| [(r * 1.05).min(1.0), g, b * 0.9]),
    };
    let profile = ProfileData {
        version: FORMAT_VERSION,
        id: "reference-profile".into(),
        name: "Reference".into(),
        group: String::new(),
        monochrome: false,
        size: 17,
        shaper: Shaper::default(),
        table: encode_table(
            &lattice(17, |[r, g, b]| [r.powf(0.97), g, (b * 0.96).max(0.0)]),
            17,
        )
        .unwrap(),
        curves: None,
        zone_tint: None,
        revision: 0,
        recipe: None,
    };
    let foreground = ai_bitmap(size, |_, y| smoothstep(0.45, 0.6, y));
    with(
        base("natural"),
        json!({
            "vibrance": 15,
            "lutData": embed_lut(&warm_lut).unwrap(),
            "lutSize": warm_lut.size,
            "lutName": "Reference warm",
            "lutIntensity": 80,
            "profile": profile,
            "profileAmount": 120,
            "hsl": {
                "reds": { "hue": 5, "saturation": 10, "luminance": 0 },
                "oranges": { "hue": 0, "saturation": 0, "luminance": 0 },
                "yellows": { "hue": -5, "saturation": 15, "luminance": 5 },
                "greens": { "hue": 10, "saturation": -20, "luminance": 0 },
                "aquas": { "hue": 0, "saturation": 0, "luminance": 0 },
                "blues": { "hue": -5, "saturation": 20, "luminance": -10 },
                "purples": { "hue": 0, "saturation": 0, "luminance": 0 },
                "magentas": { "hue": 0, "saturation": 10, "luminance": 0 },
            },
            "masks": [with(
                mask(
                    "Foreground pop",
                    json!({ "saturation": 20, "contrast": 15 }),
                    vec![sub_mask("ai-foreground", "additive", json!({
                        "maskDataBase64": foreground, "grow": 0, "feather": 0,
                    }))],
                ),
                json!({ "blendMode": "softLight", "opacity": 70 }),
            )],
        }),
    )
}

/// A Lightroom preset as its `.xmp` holds it, read by the app's converter.
const LIGHTROOM_PRESET: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:Exposure2012="+0.25" crs:Contrast2012="+15" crs:Highlights2012="-30"
   crs:Shadows2012="+20" crs:Whites2012="+5" crs:Blacks2012="-10" crs:Clarity2012="+10"
   crs:Vibrance="+12" crs:Saturation="-5" crs:SplitToningShadowHue="220"
   crs:SplitToningShadowSaturation="12" crs:SplitToningHighlightHue="45"
   crs:SplitToningHighlightSaturation="15" crs:SplitToningBalance="+10">
   <crs:ToneCurvePV2012>
    <rdf:Seq>
     <rdf:li>0, 0</rdf:li>
     <rdf:li>64, 56</rdf:li>
     <rdf:li>192, 200</rdf:li>
     <rdf:li>255, 255</rdf:li>
    </rdf:Seq>
   </crs:ToneCurvePV2012>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

fn tiff_lightroom_preset(_size: Size) -> Value {
    let preset = crate::preset_converter::convert_xmp_to_preset(LIGHTROOM_PRESET).unwrap();
    with(base("basic"), preset.adjustments)
}

fn bw_zones(size: Size) -> Value {
    let zone =
        |hue: f64, strength: f64| json!({ "hue": hue, "strength": strength, "luminance": 0 });
    let depth = ai_bitmap(size, |_, y| 1.0 - y);
    // The OM 12-45mm at 12 mm has a Lensfun profile (owner's photo, checked 2026-12-03).
    let lens = lens_correction(json!({ "lensCorrectionMode": "auto" }));
    with(
        with(base("natural"), lens),
        json!({
            "monochrome": true,
            "zoneTint": {
                "version": 1,
                "enabled": true,
                "zones": [
                    zone(220.0, 30.0), zone(220.0, 25.0), zone(215.0, 15.0), zone(0.0, 0.0),
                    zone(0.0, 0.0), zone(0.0, 0.0), zone(0.0, 0.0), zone(40.0, 10.0),
                    zone(42.0, 20.0), zone(45.0, 25.0), zone(0.0, 0.0),
                ],
                "softness": 0.04,
                "protect": 0.08,
                "amount": 1,
                "maskSmoothing": 0,
            },
            "blendPad": {
                "version": 1,
                "enabled": true,
                "shape": "circle",
                "mode": "axis",
                "amount": 1,
                "puck": { "x": 0.35, "y": -0.2 },
                "anchors": [
                    { "id": "a", "param": "exposure", "t": 0.0, "target": 0.5, "curve": "linear", "muted": false },
                    { "id": "b", "param": "contrast", "t": 0.25, "target": 30, "curve": "soft", "muted": false },
                    { "id": "c", "param": "shadows", "t": 0.6, "target": 25, "curve": "easeIn", "muted": false },
                ],
            },
            "masks": [
                mask(
                    "Far",
                    json!({ "exposure": -0.3, "dehaze": 15 }),
                    vec![sub_mask("ai-depth", "additive", json!({
                        "maskDataBase64": depth,
                        "minDepth": 0, "maxDepth": 40, "minFade": 0, "maxFade": 15,
                        "feather": 0, "fullStrength": true,
                    }))],
                ),
                with(
                    mask(
                        "Overall contrast",
                        json!({ "contrast": 20 }),
                        vec![sub_mask("all", "additive", json!({}))],
                    ),
                    json!({ "opacity": 40 }),
                ),
            ],
        }),
    )
}

fn synthetic_curves(_size: Size) -> Value {
    let curve = |points: &[(u32, u32)]| {
        Value::Array(
            points
                .iter()
                .map(|&(x, y)| json!({ "x": x, "y": y }))
                .collect(),
        )
    };
    let identity = curve(&[(0, 0), (255, 255)]);
    with(
        base("basic"),
        json!({
            "curveMode": "point",
            "curves": {
                "luma": curve(&[(0, 0), (64, 50), (128, 128), (192, 206), (255, 255)]),
                "red": curve(&[(0, 0), (128, 136), (255, 255)]),
                "green": identity,
                "blue": curve(&[(0, 10), (128, 120), (255, 245)]),
            },
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask_generation::MaskDefinition;

    fn sizes() -> [Size; 2] {
        [
            Size {
                width: 600,
                height: 400,
            },
            Size {
                width: 400,
                height: 600,
            },
        ]
    }

    /// Every feature item 115 lists is covered by at least one edit.
    #[test]
    fn every_feature_is_covered() {
        let missing: Vec<_> = Feature::ALL
            .iter()
            .filter(|feature| {
                !REFERENCE_EDITS
                    .iter()
                    .any(|edit| edit.covers.contains(feature))
            })
            .collect();
        assert!(missing.is_empty(), "not covered: {missing:?}");
    }

    /// Names are unique (they name the stored references), and every edit is built the same
    /// way twice, so a reference never changes by itself.
    #[test]
    fn edits_are_unique_and_repeatable() {
        for (index, edit) in REFERENCE_EDITS.iter().enumerate() {
            assert!(
                REFERENCE_EDITS[..index]
                    .iter()
                    .all(|other| other.name != edit.name),
                "{} is named twice",
                edit.name
            );
            for size in sizes() {
                assert_eq!(
                    (edit.adjustments)(size),
                    (edit.adjustments)(size),
                    "{}",
                    edit.name
                );
            }
        }
    }

    /// A tone sweep holds the plain render and each slider alone at each value, under unique
    /// labels, with the tone mapper the photo's kind opens with.
    #[test]
    fn tone_sweeps_move_one_slider_at_a_time() {
        let sweep = tone_sweep("photo.CR3");
        assert_eq!(
            sweep.len(),
            1 + TONE_SWEEP_SLIDERS.len() * TONE_SWEEP_VALUES.len()
        );
        assert_eq!(sweep[0], ("plain".to_string(), base("natural")));
        let label_of = |wanted: &str| sweep.iter().find(|(label, _)| label == wanted);
        let (_, whites) = label_of("whites+100").unwrap();
        assert_eq!(whites["whites"], 100);
        assert_eq!(whites["toneMapper"], "natural");
        let (_, shadows) = label_of("shadows-25").unwrap();
        assert_eq!(shadows["shadows"], -25);
        for (index, (label, edit)) in sweep.iter().enumerate() {
            assert!(sweep[..index].iter().all(|(other, _)| other != label));
            let moved = TONE_SWEEP_SLIDERS
                .iter()
                .filter(|slider| edit.get(slider.key).is_some())
                .count();
            assert_eq!(moved, usize::from(index > 0), "{label}");
        }
        assert_eq!(tone_sweep("TIFF.tif")[0].1["toneMapper"], "basic");
    }

    /// The colour sweep moves one slider at a time, HSL sliders inside their colour, and the
    /// renderer reads the HSL value from it.
    #[test]
    fn colour_sweeps_move_one_slider_at_a_time() {
        let sliders = colour_sweep_sliders();
        assert_eq!(sliders.len(), 2 + 8 * 3);
        let sweep = colour_sweep("chart.tif");
        assert_eq!(sweep.len(), 1 + sliders.len() * TONE_SWEEP_VALUES.len());
        assert_eq!(sweep[0], ("plain".to_string(), base("basic")));
        let label_of = |wanted: &str| sweep.iter().find(|(label, _)| label == wanted);
        let (_, vibrance) = label_of("vibrance+25").unwrap();
        assert_eq!(vibrance["vibrance"], 25);
        let (_, aquas) = label_of("aquas-luminance-50").unwrap();
        assert_eq!(aquas["hsl"], json!({ "aquas": { "luminance": -50 } }));
        let aquas_slider = sliders
            .iter()
            .find(|slider| slider.label == "aquas-luminance")
            .unwrap();
        assert_eq!(aquas_slider.lightroom, "LuminanceAdjustmentAqua");
        assert_eq!(aquas_slider.hsl_component(), Some("luminance"));
        assert_eq!(sliders[0].hsl_component(), None);
        for (index, (label, _)) in sweep.iter().enumerate() {
            assert!(sweep[..index].iter().all(|(other, _)| other != label));
        }
    }

    /// The pad sweep pairs each tool's slider end with the pad taking it to the engine limit,
    /// and the renderer reads that limit from it.
    #[test]
    fn pad_limit_sweeps_reach_each_engine_limit() {
        let sweep = pad_limit_sweep("photo.CR3");
        assert_eq!(sweep[0], ("plain".to_string(), base("natural")));
        let labels: Vec<&str> = sweep.iter().map(|(label, _)| label.as_str()).collect();
        for pair in [
            "contrast+100",
            "contrast+150",
            "saturation+150",
            "exposure-8",
        ] {
            assert!(labels.contains(&pair), "{pair} missing from {labels:?}");
        }
        // Saturation's lower end equals its limit, and Blur and Hue have nothing past theirs.
        for absent in ["saturation-100", "gaussianBlurAmount+100", "hue+180"] {
            assert!(!labels.contains(&absent), "{absent}");
        }
        for (label, edit) in &sweep[1..] {
            assert!(sweep.iter().filter(|(other, _)| other == label).count() == 1);
            let id = crate::blend_pad::PARAMETERS
                .iter()
                .map(|parameter| parameter.id)
                .find(|id| label.starts_with(id) && edit.get(*id).is_some())
                .unwrap();
            let expected: f64 = label[id.len()..].parse().unwrap();
            let offsets = crate::blend_pad::Offsets::from_adjustments(edit);
            let total = offsets.apply(id, edit[id].as_f64().unwrap());
            assert!((total - expected).abs() < 1e-9, "{label} renders {total}");
        }
    }

    /// The features an edit claims are really in it, as the renderer reads them.
    #[test]
    fn edits_hold_what_they_cover() {
        for edit in &REFERENCE_EDITS {
            let adjustments = (edit.adjustments)(sizes()[0]);
            let masks: Vec<MaskDefinition> =
                serde_json::from_value(adjustments["masks"].clone()).unwrap_or_default();
            let has_sub_mask = |kind: &str| {
                masks
                    .iter()
                    .flat_map(|mask| &mask.sub_masks)
                    .any(|sub| sub.mask_type == kind)
            };
            let has_mode = |mode: crate::mask_generation::SubMaskMode| {
                masks
                    .iter()
                    .flat_map(|mask| &mask.sub_masks)
                    .any(|sub| sub.mode == mode)
            };
            let is_set = |key: &str| adjustments.get(key).is_some_and(|v| !v.is_null());
            for feature in edit.covers {
                use crate::mask_generation::SubMaskMode;
                let held = match feature {
                    Feature::ToneMapperNatural => adjustments["toneMapper"] == "natural",
                    Feature::ToneMapperAgx => adjustments["toneMapper"] == "agx",
                    Feature::ToneMapperBasic => adjustments["toneMapper"] == "basic",
                    Feature::BasicTone => is_set("highlights") && is_set("shadows"),
                    Feature::Curves | Feature::LightroomPreset => is_set("curves"),
                    Feature::ColorGrading => is_set("colorGrading"),
                    Feature::Hsl => is_set("hsl"),
                    Feature::PointColor => adjustments["pointColors"]
                        .as_array()
                        .is_some_and(|colours| !colours.is_empty()),
                    Feature::ZoneColorGrading => is_set("zoneTint"),
                    Feature::OrbitBlendPad => is_set("blendPad"),
                    Feature::Monochrome => adjustments["monochrome"] == true,
                    Feature::Lut => is_set("lutData"),
                    Feature::CustomProfile => is_set("profile"),
                    Feature::GlowHalationColour => is_set("glowHue") && is_set("halationHue"),
                    Feature::Detail => is_set("sharpness") && is_set("lumaNoiseReduction"),
                    Feature::Grain => is_set("grainAmount"),
                    Feature::Vignette => is_set("vignetteAmount"),
                    Feature::Geometry => is_set("crop") && is_set("transformVertical"),
                    Feature::LensCorrectionV1 => adjustments["lensCorrectionVersion"] == 1,
                    Feature::LensCorrectionV2 => {
                        adjustments["lensCorrectionVersion"] == 2
                            && adjustments["lensCorrectionMode"] == "auto"
                    }
                    Feature::MaskRadial => has_sub_mask("radial"),
                    Feature::MaskLinear => has_sub_mask("linear"),
                    Feature::MaskBrush => has_sub_mask("brush"),
                    Feature::MaskFlow => has_sub_mask("flow"),
                    Feature::MaskColor => has_sub_mask("color"),
                    Feature::MaskLuminance => has_sub_mask("luminance"),
                    Feature::MaskAiSubject => has_sub_mask("ai-subject"),
                    Feature::MaskAiForeground => has_sub_mask("ai-foreground"),
                    Feature::MaskAiSky => has_sub_mask("ai-sky"),
                    Feature::MaskAiDepth => has_sub_mask("ai-depth"),
                    Feature::MaskAll => has_sub_mask("all"),
                    Feature::MaskSubtract => has_mode(SubMaskMode::Subtractive),
                    Feature::MaskIntersect => has_mode(SubMaskMode::Intersect),
                    Feature::MaskBlendMode => masks.iter().any(|mask| mask.blend_mode != "normal"),
                };
                assert!(
                    held,
                    "{} claims {feature:?} but does not hold it",
                    edit.name
                );
            }
        }
    }

    /// Every mask component draws something on its photo: a mistyped key would otherwise leave
    /// a mask empty and its reference would cover nothing.
    #[test]
    fn every_mask_component_draws() {
        let size = sizes()[0];
        let warped = crate::mask_generation::MaskPhoto::full(std::sync::Arc::new(
            crate::reference_renders::scene(size.width, size.height),
        ));
        for edit in &REFERENCE_EDITS {
            let adjustments = (edit.adjustments)(size);
            let masks: Vec<MaskDefinition> =
                serde_json::from_value(adjustments["masks"].clone()).unwrap_or_default();
            for mask in masks {
                for sub in &mask.sub_masks {
                    let alone = MaskDefinition {
                        sub_masks: vec![crate::mask_generation::SubMask {
                            mode: crate::mask_generation::SubMaskMode::Additive,
                            ..sub.clone()
                        }],
                        ..mask.clone()
                    };
                    let bitmap = crate::mask_generation::generate_mask_bitmap(
                        &alone,
                        size.width,
                        size.height,
                        1.0,
                        (0.0, 0.0),
                        Some(&warped),
                    );
                    assert!(
                        bitmap.is_some_and(|b| b.pixels().any(|p| p[0] > 0)),
                        "{}: {} {} draws nothing",
                        edit.name,
                        mask.name,
                        sub.mask_type
                    );
                }
            }
        }
    }
}
