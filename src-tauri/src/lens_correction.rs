use crate::exif_processing::read_exif_without_caching;
use crate::file_management::{parse_virtual_path, read_file_mapped};
use crate::raw_processing::{EmbeddedLens, embedded_lens};
use fuzzy_matcher::FuzzyMatcher;
use glam::{DMat3, DVec3, Mat3, Vec3};
#[cfg(target_os = "android")]
use include_dir::{Dir, include_dir};
use rawler::decoders::Orientation;
use rawler::dng::opcodes::{FixVignetteRadial, GainMap as DngGainMap, Opcode, WarpRectilinear};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use tauri::Manager;
use walkdir::WalkDir;
#[cfg(target_os = "android")]
static LENS_DB_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/lensfun_db");

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct Distortion {
    #[serde(rename = "@model")]
    pub model: String,
    #[serde(rename = "@focal")]
    pub focal: f32,
    #[serde(rename = "@real-focal")]
    pub real_focal: Option<f32>,
    #[serde(rename = "@k1")]
    pub k1: Option<f32>,
    #[serde(rename = "@k2")]
    pub k2: Option<f32>,
    #[serde(rename = "@k3")]
    pub k3: Option<f32>,
    #[serde(rename = "@a")]
    pub a: Option<f32>,
    #[serde(rename = "@b")]
    pub b: Option<f32>,
    #[serde(rename = "@c")]
    pub c: Option<f32>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct Tca {
    #[serde(rename = "@model")]
    pub model: String,
    #[serde(rename = "@focal")]
    pub focal: f32,
    #[serde(rename = "@kr")]
    pub kr: Option<f32>,
    #[serde(rename = "@kb")]
    pub kb: Option<f32>,
    #[serde(rename = "@vr")]
    pub vr: Option<f32>,
    #[serde(rename = "@vb")]
    pub vb: Option<f32>,
    #[serde(rename = "@cr")]
    pub cr: Option<f32>,
    #[serde(rename = "@cb")]
    pub cb: Option<f32>,
    #[serde(rename = "@br")]
    pub br: Option<f32>,
    #[serde(rename = "@bb")]
    pub bb: Option<f32>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct Vignetting {
    #[serde(rename = "@model")]
    pub model: String,
    #[serde(rename = "@focal")]
    pub focal: f32,
    #[serde(rename = "@aperture")]
    pub aperture: f32,
    #[serde(rename = "@distance")]
    pub distance: Option<f32>,
    #[serde(rename = "@k1")]
    pub k1: Option<f32>,
    #[serde(rename = "@k2")]
    pub k2: Option<f32>,
    #[serde(rename = "@k3")]
    pub k3: Option<f32>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum CalibrationElement {
    Distortion(Distortion),
    Tca(Tca),
    Vignetting(Vignetting),
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct Calibration {
    #[serde(rename = "$value", default)]
    pub elements: Vec<CalibrationElement>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct Focal {
    #[serde(rename = "@value")]
    pub value: Option<f32>,
    #[serde(rename = "@min")]
    pub min: Option<f32>,
    #[serde(rename = "@max")]
    pub max: Option<f32>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct Aperture {
    #[serde(rename = "@min")]
    pub min: Option<f32>,
    #[serde(rename = "@max")]
    pub max: Option<f32>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub struct Lens {
    #[serde(default)]
    pub maker: Vec<MultiName>,
    #[serde(default)]
    pub model: Vec<MultiName>,
    #[serde(default)]
    pub mount: Vec<String>,
    pub cropfactor: Option<f32>,
    pub calibration: Option<Calibration>,
    #[serde(rename = "type")]
    pub type_: Option<String>,
    pub focal: Option<Focal>,
    pub aspect_ratio: Option<String>,
    pub center: Option<String>,
    pub compat: Option<String>,
    pub notes: Option<String>,
    pub aperture: Option<Aperture>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub struct Camera {
    pub maker: Vec<MultiName>,
    pub model: Vec<MultiName>,
    pub mount: String,
    pub cropfactor: f32,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct LensDatabase {
    #[serde(rename = "camera", default)]
    pub cameras: Vec<Camera>,
    #[serde(rename = "lens", default)]
    pub lenses: Vec<Lens>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct MultiName {
    #[serde(rename = "@lang")]
    lang: Option<String>,
    #[serde(rename = "$value")]
    value: String,
}

#[derive(Serialize)]
pub struct LensDistortionParams {
    k1: f64,
    k2: f64,
    k3: f64,
    model: u32,
    tca_vr: f64,
    tca_vb: f64,
    vig_k1: f64,
    vig_k2: f64,
    vig_k3: f64,
}

fn strip_maker_prefix(name: &str, maker: &str) -> String {
    if name.to_lowercase().starts_with(&maker.to_lowercase())
        && let Some(rest) = name.get(maker.len()..)
    {
        let trimmed = rest.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    name.to_string()
}

impl Lens {
    pub fn get_full_model_name(&self) -> String {
        self.model
            .iter()
            .find(|m| m.lang.as_deref() == Some("en"))
            .or_else(|| self.model.first())
            .map(|m| m.value.clone())
            .unwrap_or_else(|| "Unknown Model".to_string())
    }

    pub fn get_canonical_model_name(&self) -> String {
        self.model
            .iter()
            .find(|m| m.lang.is_none())
            .or_else(|| self.model.first())
            .map(|m| m.value.clone())
            .unwrap_or_else(|| "Unknown Model".to_string())
    }

    pub fn get_name(&self) -> String {
        let raw_name = self.get_full_model_name();
        let maker = self.get_maker();

        if raw_name.to_lowercase().starts_with(&maker.to_lowercase())
            && let Some(rest) = raw_name.get(maker.len()..)
        {
            let stripped = rest.trim();
            if !stripped.is_empty() {
                return stripped.to_string();
            }
        }

        raw_name
    }

    pub fn get_maker(&self) -> String {
        self.maker
            .iter()
            .find(|m| m.lang.as_deref() == Some("en"))
            .or_else(|| self.maker.first())
            .map(|m| m.value.clone())
            .unwrap_or_else(|| "Misc".to_string())
    }

    pub fn get_display_name(&self, all_maker_lenses: &[&Lens]) -> String {
        let my_short = self.get_name();
        let short_count = all_maker_lenses
            .iter()
            .filter(|l| l.get_name() == my_short)
            .count();

        if short_count <= 1 {
            return my_short;
        }

        let maker = self.get_maker();
        let my_canonical_short = strip_maker_prefix(&self.get_canonical_model_name(), &maker);

        let canonical_short_count = all_maker_lenses
            .iter()
            .filter(|l| {
                strip_maker_prefix(&l.get_canonical_model_name(), &l.get_maker())
                    == my_canonical_short
            })
            .count();

        if canonical_short_count <= 1 {
            return my_canonical_short;
        }

        let my_canonical = self.get_canonical_model_name();
        let canonical_count = all_maker_lenses
            .iter()
            .filter(|l| l.get_canonical_model_name() == my_canonical)
            .count();

        if canonical_count <= 1 {
            return my_canonical;
        }

        if let Some(cf) = self.cropfactor {
            format!("{} (crop {:.1}x)", my_canonical_short, cf)
        } else {
            my_canonical_short
        }
    }

    pub fn get_distortion_params(
        &self,
        focal_length: f32,
        aperture: Option<f32>,
        distance: Option<f32>,
    ) -> Option<LensDistortionParams> {
        let cal = self.calibration.as_ref()?;

        let mut distortions: Vec<&Distortion> = cal
            .elements
            .iter()
            .filter_map(|e| {
                if let CalibrationElement::Distortion(d) = e {
                    Some(d)
                } else {
                    None
                }
            })
            .collect();

        let mut tcas: Vec<&Tca> = cal
            .elements
            .iter()
            .filter_map(|e| {
                if let CalibrationElement::Tca(t) = e {
                    Some(t)
                } else {
                    None
                }
            })
            .collect();

        let mut vignettings: Vec<&Vignetting> = cal
            .elements
            .iter()
            .filter_map(|e| {
                if let CalibrationElement::Vignetting(v) = e {
                    Some(v)
                } else {
                    None
                }
            })
            .collect();

        let (k1, k2, k3, model) = if distortions.is_empty() {
            (0.0, 0.0, 0.0, 0)
        } else {
            distortions.sort_by(|a, b| a.focal.partial_cmp(&b.focal).unwrap_or(Ordering::Equal));

            if let Some(exact) = distortions
                .iter()
                .find(|d| (d.focal - focal_length).abs() < 1e-5)
            {
                extract_dist_params(exact)
            } else if focal_length < distortions[0].focal {
                extract_dist_params(distortions[0])
            } else if focal_length > distortions.last().unwrap().focal {
                extract_dist_params(distortions.last().unwrap())
            } else {
                let mut res = (0.0, 0.0, 0.0, 0);
                for pair in distortions.windows(2) {
                    let (d1, d2) = (&pair[0], &pair[1]);

                    if focal_length >= d1.focal && focal_length <= d2.focal {
                        let p1 = extract_dist_params(d1);
                        let p2 = extract_dist_params(d2);

                        let range = d2.focal - d1.focal;
                        if range.abs() < 1e-5 || p1.3 != p2.3 {
                            res = p1;
                        } else {
                            let t = (focal_length - d1.focal) / range;
                            res = (
                                p1.0 + t as f64 * (p2.0 - p1.0),
                                p1.1 + t as f64 * (p2.1 - p1.1),
                                p1.2 + t as f64 * (p2.2 - p1.2),
                                p1.3,
                            );
                        }
                        break;
                    }
                }
                res
            }
        };

        let (tca_vr, tca_vb) = if tcas.is_empty() {
            (1.0, 1.0)
        } else {
            tcas.sort_by(|a, b| a.focal.partial_cmp(&b.focal).unwrap_or(Ordering::Equal));

            if let Some(exact) = tcas.iter().find(|d| (d.focal - focal_length).abs() < 1e-5) {
                extract_tca_params(exact)
            } else if focal_length < tcas[0].focal {
                extract_tca_params(tcas[0])
            } else if focal_length > tcas.last().unwrap().focal {
                extract_tca_params(tcas.last().unwrap())
            } else {
                let mut res = (1.0, 1.0);
                for pair in tcas.windows(2) {
                    let (d1, d2) = (&pair[0], &pair[1]);
                    if focal_length >= d1.focal && focal_length <= d2.focal {
                        let p1 = extract_tca_params(d1);
                        let p2 = extract_tca_params(d2);

                        let range = d2.focal - d1.focal;
                        if range.abs() < 1e-5 {
                            res = p1;
                        } else {
                            let t = (focal_length - d1.focal) / range;
                            res = (
                                p1.0 + t as f64 * (p2.0 - p1.0),
                                p1.1 + t as f64 * (p2.1 - p1.1),
                            );
                        }
                        break;
                    }
                }
                res
            }
        };

        let (vig_k1, vig_k2, vig_k3) = if vignettings.is_empty() {
            (0.0, 0.0, 0.0)
        } else {
            let target_aperture = aperture.unwrap_or(3.5);
            let target_distance = distance.unwrap_or(1000.0);

            vignettings.sort_by(|a, b| a.focal.partial_cmp(&b.focal).unwrap_or(Ordering::Equal));

            let find_best_vig = |items: &[&Vignetting]| -> (f64, f64, f64) {
                let best_aperture_item = items.iter().min_by(|a, b| {
                    (a.aperture - target_aperture)
                        .abs()
                        .partial_cmp(&(b.aperture - target_aperture).abs())
                        .unwrap_or(Ordering::Equal)
                });
                if let Some(best_ap) = best_aperture_item {
                    let candidates: Vec<&&Vignetting> = items
                        .iter()
                        .filter(|x| (x.aperture - best_ap.aperture).abs() < 0.01)
                        .collect();
                    let best_dist = candidates.into_iter().min_by(|a, b| {
                        let da = a.distance.unwrap_or(1000.0);
                        let db = b.distance.unwrap_or(1000.0);
                        (da - target_distance)
                            .abs()
                            .partial_cmp(&(db - target_distance).abs())
                            .unwrap_or(Ordering::Equal)
                    });
                    extract_vig_params(best_dist.unwrap_or(best_ap))
                } else {
                    (0.0, 0.0, 0.0)
                }
            };

            if focal_length <= vignettings[0].focal + 0.01 {
                let group: Vec<&Vignetting> = vignettings
                    .iter()
                    .filter(|x| (x.focal - vignettings[0].focal).abs() < 0.01)
                    .copied()
                    .collect();
                find_best_vig(&group)
            } else if focal_length >= vignettings.last().unwrap().focal - 0.01 {
                let last_focal = vignettings.last().unwrap().focal;
                let group: Vec<&Vignetting> = vignettings
                    .iter()
                    .filter(|x| (x.focal - last_focal).abs() < 0.01)
                    .copied()
                    .collect();
                find_best_vig(&group)
            } else {
                let mut res = (0.0, 0.0, 0.0);
                let unique_focals: Vec<f32> = {
                    let mut f: Vec<f32> = vignettings.iter().map(|v| v.focal).collect();
                    f.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
                    f.dedup_by(|a, b| (*a - *b).abs() < 0.01);
                    f
                };
                for pair in unique_focals.windows(2) {
                    let (f1, f2) = (pair[0], pair[1]);
                    if focal_length >= f1 && focal_length <= f2 {
                        let group1: Vec<&Vignetting> = vignettings
                            .iter()
                            .filter(|x| (x.focal - f1).abs() < 0.01)
                            .copied()
                            .collect();
                        let group2: Vec<&Vignetting> = vignettings
                            .iter()
                            .filter(|x| (x.focal - f2).abs() < 0.01)
                            .copied()
                            .collect();

                        let p1 = find_best_vig(&group1);
                        let p2 = find_best_vig(&group2);

                        let range = f2 - f1;
                        if range.abs() > 0.01 {
                            let t = (focal_length - f1) / range;
                            res = (
                                p1.0 + t as f64 * (p2.0 - p1.0),
                                p1.1 + t as f64 * (p2.1 - p1.1),
                                p1.2 + t as f64 * (p2.2 - p1.2),
                            );
                        } else {
                            res = p1;
                        }
                        break;
                    }
                }
                res
            }
        };

        Some(LensDistortionParams {
            k1,
            k2,
            k3,
            model,
            tca_vr,
            tca_vb,
            vig_k1,
            vig_k2,
            vig_k3,
        })
    }
}

fn extract_dist_params(dist: &Distortion) -> (f64, f64, f64, u32) {
    match dist.model.as_str() {
        "poly3" | "poly5" => (
            dist.k1.unwrap_or(0.0) as f64,
            dist.k2.unwrap_or(0.0) as f64,
            dist.k3.unwrap_or(0.0) as f64,
            0,
        ),
        "ptlens" => {
            let a = dist.a.unwrap_or(0.0) as f64;
            let b = dist.b.unwrap_or(0.0) as f64;
            let c = dist.c.unwrap_or(0.0) as f64;
            (a, b, c, 1)
        }
        _ => (0.0, 0.0, 0.0, 0),
    }
}

fn extract_tca_params(tca: &Tca) -> (f64, f64) {
    (tca.vr.unwrap_or(1.0) as f64, tca.vb.unwrap_or(1.0) as f64)
}

fn extract_vig_params(vig: &Vignetting) -> (f64, f64, f64) {
    (
        vig.k1.unwrap_or(0.0) as f64,
        vig.k2.unwrap_or(0.0) as f64,
        vig.k3.unwrap_or(0.0) as f64,
    )
}

fn lenses_for_maker<'a>(db: &'a LensDatabase, maker: &str) -> Vec<&'a Lens> {
    db.lenses
        .iter()
        .filter(|l| l.get_maker() == maker)
        .collect()
}

/// The lens a stored `lensMaker` / `lensModel` pair names.
fn lens_by_name<'a>(db: &'a LensDatabase, maker: &str, model: &str) -> Option<&'a Lens> {
    let maker_lenses = lenses_for_maker(db, maker);
    maker_lenses
        .iter()
        .find(|l| l.get_display_name(&maker_lenses) == model)
        .copied()
}

// Version 2 lens correction (upstream `f9d95eaa`, Plan item 19,
// `docs/LENS_CORRECTION_PLAN.md`): Lensfun's model with radius normalization,
// crop factor, full TCA and interpolated vignetting, resolved per image from
// its EXIF. Version 1 edits keep `LensDistortionParams` above.

const DEFAULT_ASPECT_RATIO: f64 = 1.5;
const DEFAULT_DISTANCE: f32 = 1000.0;
/// TCA terms interpolated as `term × focal` (Lensfun): the radius terms, not
/// the scale factors `vr` / `vb`.
const TCA_FOCAL_SCALED: [bool; 6] = [false, false, true, true, true, true];
/// Radii the TCA fit of a DNG's `WarpRectilinear` samples (`plane_tca`).
const TCA_FIT_SAMPLES: usize = 64;
/// Points across and down a DNG's gain maps are resampled to (`embedded_gain_map`).
const GAIN_MAP_POINTS: usize = 65;

/// Which lens correction an edit uses (`lensCorrectionVersion`): `V1`, the
/// stored `lensDistortionParams` and the maths of builds before the rework,
/// also for every edit saved without the key; `V2`, this model with the
/// profile resolved per image. Decisions D1–D5 in `LENS_CORRECTION_PLAN.md`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LensCorrectionVersion {
    #[default]
    V1,
    V2,
}

impl LensCorrectionVersion {
    pub const KEY: &'static str = "lensCorrectionVersion";

    pub fn of(adjustments: &Value) -> Self {
        match adjustments.get(Self::KEY).and_then(Value::as_u64) {
            Some(version) if version >= 2 => Self::V2,
            _ => Self::V1,
        }
    }

    /// Moves an edit to version 2 (decisions D1 and D2): its stored version 1 profile goes, and
    /// each render looks up the photo's own.
    pub fn upgrade(adjustments: &mut Value) {
        if let Some(map) = adjustments.as_object_mut() {
            map.insert(Self::KEY.to_string(), Value::from(2));
            map.remove("lensDistortionParams");
        }
    }
}

/// Whether a version 2 edit's lens correction is an edit: a lens chosen by hand, or a changed
/// amount or switch while a lens is chosen or automatic. The automatic profile at its defaults
/// is not (`1.15.0`), nor is anything without a lens choice, which corrects nothing.
pub fn is_v2_lens_edit(adjustments: &Value) -> bool {
    let Some(selection) = lens_selection(adjustments) else {
        return false;
    };
    let changed_amount = [
        "lensDistortionAmount",
        "lensVignetteAmount",
        "lensTcaAmount",
    ]
    .iter()
    .any(|key| adjustments[*key].as_f64().is_some_and(|v| v != 100.0));
    let switched_off = [
        "lensDistortionEnabled",
        "lensTcaEnabled",
        "lensVignetteEnabled",
    ]
    .iter()
    .any(|key| adjustments[*key].as_bool() == Some(false));
    selection.is_some() || changed_amount || switched_off
}

/// Whether the version 2 lookup finds a lens for a shot with this EXIF whose profile corrects
/// something (the automatic default, `file_management::apply_default_lens_profile`).
pub fn detects_lens(db: &LensDatabase, exif: &HashMap<String, String>) -> bool {
    db.resolve(&Shot::from_exif(exif), &None)
        .is_some_and(|(info, _)| info.distortion || info.tca || info.vignetting)
}

/// A lens's correction at one shot's focal length, aperture and distance.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct LensProfile {
    /// Source radius as a polynomial in the corrected radius: `[c0, …, c6]` for
    /// `c0·r + c1·r² + … + c6·r⁷` (Lensfun's models reach `r⁵`, a DNG's `WarpRectilinear`
    /// `r⁷`).
    pub distortion: Option<[f64; 7]>,
    /// Red and blue scale per radius: `[vr, vb, cr, cb, br, bb]` for
    /// `v + c·r + b·r²`.
    pub tca: Option<[f64; 6]>,
    /// Pablo d'Angelo falloff `1 + k1·r² + k2·r⁴ + k3·r⁶`.
    pub vignetting: Option<[f64; 3]>,
    /// A DNG's own vignetting as a gain map (`gain_map`), in place of `vignetting`.
    pub gain_map: Option<GainMapKey>,
    /// Multiplies the radius normalized to the image's half diagonal for the
    /// distortion and TCA terms (Lensfun normalizes to the short side's half).
    pub distortion_scale: f64,
    /// The same for the vignetting terms (Lensfun: half diagonal).
    pub vignetting_scale: f64,
}

/// For warp tests: the Olympus M.Zuiko 12-40mm f/2.8 Pro at 12 mm and f/4 (PTLens distortion,
/// poly3 TCA, `pa` vignetting, 4:3 calibration), as `resolve` gives it.
#[cfg(test)]
pub(crate) fn olympus_12_40_profile() -> LensProfile {
    let (a, b, c) = (0.03659f32 as f64, -0.11322f32 as f64, 0.0294f32 as f64);
    LensProfile {
        distortion: Some([1.0 - a - b - c, c, b, a, 0.0, 0.0, 0.0]),
        tca: Some([1.0004733f32, 0.9998876, 0.0, 0.0, -0.0001355, 0.0001043].map(f64::from)),
        vignetting: Some([-0.2230f32, -0.1020, -0.1210].map(f64::from)),
        gain_map: None,
        distortion_scale: (4.0f64 / 3.0).hypot(1.0),
        vignetting_scale: 1.0,
    }
}

/// The lens a selection resolves to, and which corrections its profile has.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LensCorrectionInfo {
    maker: String,
    model: String,
    distortion: bool,
    tca: bool,
    vignetting: bool,
}

/// The EXIF values the lens lookup reads.
#[derive(Default)]
struct Shot {
    make: String,
    model: String,
    lens_model: String,
    focal: Option<f32>,
    aperture: Option<f32>,
    distance: Option<f32>,
}

fn clean_exif_text(value: &str) -> &str {
    value.trim().trim_matches('"')
}

fn parse_aspect_ratio(value: &str) -> Option<f64> {
    match value.split_once(':') {
        Some((w, h)) => Some(w.trim().parse::<f64>().ok()? / h.trim().parse::<f64>().ok()?),
        None => value.trim().parse().ok(),
    }
}

/// The leading number of an EXIF value such as `12 mm` or `f/2.8`.
fn exif_number(exif: &HashMap<String, String>, key: &str) -> Option<f32> {
    let text = exif.get(key)?.trim();
    let text = text.strip_prefix("f/").unwrap_or(text);
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    text[..end]
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn hermite(p0: f64, m0: f64, p1: f64, m1: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    (2.0 * t3 - 3.0 * t2 + 1.0) * p0
        + (t3 - 2.0 * t2 + t) * m0
        + (-2.0 * t3 + 3.0 * t2) * p1
        + (t3 - t2) * m1
}

/// Lensfun's focal interpolation: a Hermite spline through the calibrated
/// focal lengths, clamped to the nearest one outside them.
fn interpolate_by_focal<const N: usize>(
    mut samples: Vec<(f32, [f64; N])>,
    focal: f32,
    focal_scaled: [bool; N],
) -> Option<[f64; N]> {
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    if let Some(exact) = samples.iter().find(|s| (s.0 - focal).abs() < 1e-4) {
        return Some(exact.1);
    }
    let upper = samples.partition_point(|s| s.0 < focal);
    if upper == 0 || upper == samples.len() {
        return samples
            .get(upper.min(samples.len().saturating_sub(1)))
            .map(|s| s.1);
    }

    let (lo, hi) = (&samples[upper - 1], &samples[upper]);
    let before = upper.checked_sub(2).map(|i| &samples[i]);
    let after = samples.get(upper + 1);
    let t = ((focal - lo.0) / (hi.0 - lo.0)) as f64;

    Some(std::array::from_fn(|i| {
        let value = |s: &(f32, [f64; N])| {
            if focal_scaled[i] {
                s.1[i] * s.0 as f64
            } else {
                s.1[i]
            }
        };
        let (y_lo, y_hi) = (value(lo), value(hi));
        let tangent_lo = before.map_or(y_hi - y_lo, |s| (y_hi - value(s)) * 0.5);
        let tangent_hi = after.map_or(y_hi - y_lo, |s| (value(s) - y_lo) * 0.5);
        let y = hermite(y_lo, tangent_lo, y_hi, tangent_hi, t);
        if focal_scaled[i] { y / focal as f64 } else { y }
    }))
}

fn distortion_terms(d: &Distortion) -> Option<[f64; 3]> {
    let v = |x: Option<f32>| x.unwrap_or(0.0) as f64;
    match d.model.as_str() {
        "poly3" => Some([v(d.k1), 0.0, 0.0]),
        "poly5" => Some([v(d.k1), v(d.k2), 0.0]),
        "ptlens" => Some([v(d.a), v(d.b), v(d.c)]),
        _ => None,
    }
}

fn distortion_polynomial(model: &str, [t0, t1, t2]: [f64; 3]) -> [f64; 7] {
    match model {
        "poly3" => [1.0 - t0, 0.0, t0, 0.0, 0.0, 0.0, 0.0],
        "poly5" => [1.0, 0.0, t0, 0.0, t1, 0.0, 0.0],
        _ => [1.0 - t0 - t1 - t2, t2, t1, t0, 0.0, 0.0, 0.0],
    }
}

/// `polynomial` when it moves anything: a usable linear term and some other term.
fn significant_distortion(polynomial: [f64; 7]) -> Option<[f64; 7]> {
    (polynomial[0].abs() > 1e-6 && polynomial[1..].iter().any(|c| c.abs() > 1e-9))
        .then_some(polynomial)
}

/// `terms` when they scale red or blue at all.
fn significant_tca(terms: [f64; 6]) -> Option<[f64; 6]> {
    let identity = [1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    terms
        .iter()
        .zip(identity)
        .any(|(t, i)| (t - i).abs() > 1e-9)
        .then_some(terms)
}

fn tca_terms(t: &Tca) -> Option<[f64; 6]> {
    let v = |x: Option<f32>, default: f32| x.unwrap_or(default) as f64;
    match t.model.as_str() {
        "linear" => Some([v(t.kr, 1.0), v(t.kb, 1.0), 0.0, 0.0, 0.0, 0.0]),
        "poly3" => Some([
            v(t.vr, 1.0),
            v(t.vb, 1.0),
            v(t.cr, 0.0),
            v(t.cb, 0.0),
            v(t.br, 0.0),
            v(t.bb, 0.0),
        ]),
        _ => None,
    }
}

fn vignetting_terms(v: &Vignetting) -> [f64; 3] {
    [v.k1, v.k2, v.k3].map(|k| k.unwrap_or(0.0) as f64)
}

/// Lensfun's crop-factor score: a profile calibrated on a smaller sensor than
/// the camera's cannot cover it (`None`); one from a much larger sensor fits
/// less well than a matching one.
fn crop_score(lens_crop: f32, camera_crop: Option<f32>) -> Option<i64> {
    let Some(camera_crop) = camera_crop else {
        return Some(0);
    };
    match camera_crop / lens_crop {
        r if r < 0.96 => None,
        r if r >= 1.41 => Some(2),
        r if r >= 1.31 => Some(4),
        r if r >= 1.21 => Some(6),
        r if r >= 1.11 => Some(8),
        r if r >= 1.01 => Some(10),
        r if r >= 1.0 => Some(5),
        _ => Some(3),
    }
}

impl Shot {
    fn from_exif(exif: &HashMap<String, String>) -> Self {
        let text = |key: &str| exif.get(key).map_or("", |v| clean_exif_text(v)).to_string();
        Self {
            make: text("Make"),
            model: text("Model"),
            lens_model: text("LensModel"),
            focal: exif_number(exif, "FocalLength"),
            // `ApertureValue` holds the APEX value (written `f/…` by `exif_processing`).
            aperture: exif_number(exif, "FNumber")
                .or_else(|| exif_number(exif, "ApertureValue").map(|av| 2f32.powf(av / 2.0))),
            distance: exif_number(exif, "SubjectDistance"),
        }
    }
}

impl Lens {
    fn calibration_crop(&self) -> f32 {
        self.cropfactor.filter(|c| *c > 0.0).unwrap_or(1.0)
    }

    fn aspect_ratio(&self) -> f64 {
        self.aspect_ratio
            .as_deref()
            .and_then(parse_aspect_ratio)
            .filter(|r| *r >= 1.0)
            .unwrap_or(DEFAULT_ASPECT_RATIO)
    }

    fn calibrations(&self) -> impl Iterator<Item = &CalibrationElement> {
        self.calibration.iter().flat_map(|c| &c.elements)
    }

    fn focal_range(&self) -> (f32, f32) {
        let declared = self.focal.as_ref().and_then(|f| {
            let min = f.min.or(f.value)?;
            Some((min, f.max.or(f.value).unwrap_or(min)))
        });
        declared.unwrap_or_else(|| {
            self.calibrations()
                .map(|c| match c {
                    CalibrationElement::Distortion(d) => d.focal,
                    CalibrationElement::Tca(t) => t.focal,
                    CalibrationElement::Vignetting(v) => v.focal,
                })
                .fold((f32::MAX, f32::MIN), |(lo, hi), f| (lo.min(f), hi.max(f)))
        })
    }

    fn distortion_at(&self, focal: f32) -> Option<[f64; 7]> {
        let mut model = None;
        let samples = self
            .calibrations()
            .filter_map(|c| match c {
                CalibrationElement::Distortion(d) => Some(d),
                _ => None,
            })
            .filter_map(|d| {
                let terms = distortion_terms(d)?;
                (*model.get_or_insert(d.model.as_str()) == d.model).then_some((d.focal, terms))
            })
            .collect();
        let terms = interpolate_by_focal(samples, focal, [true; 3])?;
        significant_distortion(distortion_polynomial(model?, terms))
    }

    fn tca_at(&self, focal: f32) -> Option<[f64; 6]> {
        let mut model = None;
        let samples = self
            .calibrations()
            .filter_map(|c| match c {
                CalibrationElement::Tca(t) => Some(t),
                _ => None,
            })
            .filter_map(|t| {
                let terms = tca_terms(t)?;
                (*model.get_or_insert(t.model.as_str()) == t.model).then_some((t.focal, terms))
            })
            .collect();
        significant_tca(interpolate_by_focal(samples, focal, TCA_FOCAL_SCALED)?)
    }

    /// Lensfun's vignetting interpolation: inverse-distance weighting over
    /// normalized focal length, 4 / aperture and 0.1 / distance; nothing when
    /// no calibration lies within distance 1.
    fn vignetting_at(&self, focal: f32, aperture: f32, distance: f32) -> Option<[f64; 3]> {
        let (min_focal, max_focal) = self.focal_range();
        let focal_span = max_focal - min_focal;
        let normalized = |f: f32| {
            let offset = (f - min_focal) as f64;
            if focal_span != 0.0 {
                offset / focal_span as f64
            } else {
                offset
            }
        };

        let mut weighted = [0.0f64; 3];
        let mut total_weight = 0.0f64;
        let mut nearest = f64::MAX;
        for v in self.calibrations().filter_map(|c| match c {
            CalibrationElement::Vignetting(v) if v.model == "pa" => Some(v),
            _ => None,
        }) {
            let calibration_distance = v.distance.unwrap_or(0.0) as f64;
            let separation = ((normalized(v.focal) - normalized(focal)).powi(2)
                + (4.0 / v.aperture as f64 - 4.0 / aperture as f64).powi(2)
                + (0.1 / calibration_distance - 0.1 / distance as f64).powi(2))
            .sqrt();
            if separation < 1e-4 {
                return Some(vignetting_terms(v));
            }
            nearest = nearest.min(separation);
            let weight = 1.0 / separation.powf(3.5);
            if weight.is_finite() && weight > 0.0 {
                for (acc, term) in weighted.iter_mut().zip(vignetting_terms(v)) {
                    *acc += weight * term;
                }
                total_weight += weight;
            }
        }

        (nearest <= 1.0 && total_weight > 0.0)
            .then(|| weighted.map(|t| t / total_weight))
            .filter(|terms| terms.iter().any(|k| k.abs() > 1e-9))
    }

    fn profile(&self, shot: &Shot, camera_crop: Option<f32>) -> LensProfile {
        let focal = shot.focal.unwrap_or_else(|| self.focal_range().0);
        let crop_ratio = camera_crop.map_or(1.0, |crop| (self.calibration_crop() / crop) as f64);
        LensProfile {
            distortion: self.distortion_at(focal),
            tca: self.tca_at(focal),
            vignetting: shot.aperture.and_then(|aperture| {
                self.vignetting_at(focal, aperture, shot.distance.unwrap_or(DEFAULT_DISTANCE))
            }),
            gain_map: None,
            distortion_scale: self.aspect_ratio().hypot(1.0) * crop_ratio,
            vignetting_scale: crop_ratio,
        }
    }
}

impl LensDatabase {
    fn camera_crop(&self, make: &str, model: &str) -> Option<f32> {
        self.cameras
            .iter()
            .find(|c| any_name_matches(&c.maker, make) && any_name_matches(&c.model, model))
            .map(|c| c.cropfactor)
            .filter(|c| *c > 0.01)
    }

    /// Like `find_best_lens_match`, but never picks a profile that cannot
    /// cover the camera's sensor and prefers one calibrated for its size.
    fn detect_lens(&self, shot: &Shot, camera_crop: Option<f32>) -> Option<&Lens> {
        let by_model = names_a_lens(&shot.lens_model).then(|| {
            let maker_lenses = self
                .lenses
                .iter()
                .filter(|lens| lens.get_maker().eq_ignore_ascii_case(&shot.make));
            best_fuzzy_lens(maker_lenses, &shot.lens_model, camera_crop, true).or_else(|| {
                best_fuzzy_lens(self.lenses.iter(), &shot.lens_model, camera_crop, false)
            })
        });
        by_model
            .flatten()
            .or_else(|| find_lens_by_camera_mount(self, &shot.make, &shot.model))
    }

    /// The lens a selection names (`Some`) or the one detected from the shot
    /// (`None`, automatic mode), with its profile for the shot.
    fn resolve(
        &self,
        shot: &Shot,
        selection: &Option<(String, String)>,
    ) -> Option<(LensCorrectionInfo, LensProfile)> {
        let camera_crop = self.camera_crop(&shot.make, &shot.model);
        let lens = match selection {
            Some((maker, model)) => lens_by_name(self, maker, model),
            None => self.detect_lens(shot, camera_crop),
        }?;
        let profile = lens.profile(shot, camera_crop);
        let (maker, model) = lens_result(self, lens);
        let info = LensCorrectionInfo {
            maker,
            model,
            distortion: profile.distortion.is_some(),
            tca: profile.tca.is_some(),
            vignetting: profile.vignetting.is_some(),
        };
        Some((info, profile))
    }
}

/// The lens choice stored in an edit: `Some(None)` in automatic mode,
/// `Some(Some((maker, model)))` for a chosen lens, `None` without one.
fn lens_selection(adjustments: &Value) -> Option<Option<(String, String)>> {
    if adjustments
        .get("lensCorrectionMode")
        .and_then(Value::as_str)
        == Some("auto")
    {
        return Some(None);
    }
    let name = |key: &str| {
        adjustments
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    Some(Some((name("lensMaker")?, name("lensModel")?)))
}

/// The bundled Lensfun database, loaded once at start-up (`init_lensfun_db`).
static DATABASE: OnceLock<LensDatabase> = OnceLock::new();

/// Loads the bundled database; later calls keep the first one.
pub fn init_lensfun_db(app_handle: &tauri::AppHandle) {
    if DATABASE.set(load_lensfun_db(app_handle)).is_err() {
        log::warn!("The Lensfun database was already loaded.");
    }
}

/// The database, once start-up has loaded it.
pub fn database() -> Option<&'static LensDatabase> {
    DATABASE.get()
}

const MAX_CACHED_PROFILES: usize = 1024;

/// A lens choice as `lens_selection` reads it: `None` for automatic.
type Selection = Option<(String, String)>;
type ResolvedLens = Option<(LensCorrectionInfo, LensProfile)>;

fn profile_cache() -> &'static Mutex<HashMap<(String, Selection), ResolvedLens>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, Selection), ResolvedLens>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The source file a photo's (or virtual copy's) path renders.
fn source_key(path: &str) -> String {
    parse_virtual_path(path).0.to_string_lossy().into_owned()
}

/// The lens `selection` resolves to for the photo at `path`, and its profile for the shot
/// (version 2), from the photo's EXIF; cached per source file until `forget_lens_profiles`.
fn resolve_for_path(path: &str, selection: Selection) -> ResolvedLens {
    let key = (source_key(path), selection);
    if let Some(cached) = profile_cache().lock().unwrap().get(&key) {
        return cached.clone();
    }
    // Not cached while the database is still loading.
    let db = database()?;
    let exif = read_exif_without_caching(Path::new(&key.0)).unwrap_or_default();
    let shot = Shot::from_exif(&exif);
    // Automatic mode falls back to a DNG's own corrections when Lensfun has no lens (upstream
    // `17ad87f8`); a chosen lens never does.
    let resolved = db
        .resolve(&shot, &key.1)
        .or_else(|| key.1.is_none().then(|| embedded(&key.0, &shot)).flatten());
    let mut cache = profile_cache().lock().unwrap();
    if cache.len() >= MAX_CACHED_PROFILES {
        cache.clear();
        // The gain maps go with the profiles that name them, but for this one's.
        let kept = resolved.as_ref().and_then(|(_, profile)| profile.gain_map);
        gain_maps()
            .lock()
            .unwrap()
            .retain(|key, _| Some(*key) == kept);
    }
    cache.insert(key, resolved.clone());
    resolved
}

/// Drops the cached profiles of the photo at `path`, whose EXIF changed.
pub fn forget_lens_profiles(path: &str) {
    let source = source_key(path);
    profile_cache()
        .lock()
        .unwrap()
        .retain(|(cached, _), _| *cached != source);
}

/// The version 2 profile a render looked up for its photo: written into the render's own copy
/// of the edit by `insert_lens_profile`, read by `image_processing::get_geometry_params_from_json`
/// (`null` when the photo has none). Never saved: only render copies carry it, so the profile
/// follows the database and pasted edits take each photo's own lens (decision D3).
pub const RESOLVED_LENS_PROFILE_KEY: &str = "resolvedLensProfile";

/// Writes the profile of the photo at `path` into a version 2 edit about to be rendered
/// (`RESOLVED_LENS_PROFILE_KEY`); a version 1 edit is left as it is.
pub fn insert_lens_profile(path: &str, adjustments: &mut Value) {
    if LensCorrectionVersion::of(adjustments) != LensCorrectionVersion::V2 {
        return;
    }
    let profile = lens_selection(adjustments)
        .and_then(|selection| resolve_for_path(path, selection))
        .map(|(_, profile)| profile);
    if let Some(map) = adjustments.as_object_mut() {
        map.insert(
            RESOLVED_LENS_PROFILE_KEY.to_string(),
            serde_json::to_value(profile).unwrap_or(Value::Null),
        );
    }
}

/// `adjustments` with the profile `insert_lens_profile` adds, copied only when a version 2 edit
/// does not carry it yet.
pub fn with_lens_profile<'a>(path: &str, adjustments: &'a Value) -> Cow<'a, Value> {
    if LensCorrectionVersion::of(adjustments) != LensCorrectionVersion::V2
        || adjustments.get(RESOLVED_LENS_PROFILE_KEY).is_some()
    {
        return Cow::Borrowed(adjustments);
    }
    let mut copy = adjustments.clone();
    insert_lens_profile(path, &mut copy);
    Cow::Owned(copy)
}

/// The profile `insert_lens_profile` wrote into a render's edit.
pub fn resolved_lens_profile(adjustments: &Value) -> Option<LensProfile> {
    adjustments
        .get(RESOLVED_LENS_PROFILE_KEY)
        .and_then(|value| LensProfile::deserialize(value).ok())
}

/// A DNG's own vignetting and colour shading as gains over the developed photo (upstream
/// `17ad87f8`): `size` points across and down, red, green and blue gains in camera RGB, which
/// `camera_inverse` and `camera` (column-major, for glam) lead to and from the decode's sRGB.
#[derive(Debug, Clone, PartialEq)]
pub struct GainMap {
    pub size: [usize; 2],
    pub gains: Vec<[f32; 3]>,
    pub camera: [[f32; 3]; 3],
    pub camera_inverse: [[f32; 3]; 3],
}

impl GainMap {
    /// `rgb` at `(u, v)` (0–1 across the photo) corrected by the gains, `amount` of them.
    pub fn apply(&self, rgb: &mut [f32], u: f32, v: f32, amount: f32) {
        let gain = 1.0 + (Vec3::from(self.gain(u, v)) - 1.0) * amount;
        let camera = Mat3::from_cols_array_2d(&self.camera_inverse) * Vec3::from_slice(rgb) * gain;
        rgb[..3].copy_from_slice(&(Mat3::from_cols_array_2d(&self.camera) * camera).to_array());
    }

    /// The gains at `(u, v)`, bilinear between the points (as the shader's `gain_at`).
    fn gain(&self, u: f32, v: f32) -> [f32; 3] {
        let axis = |t: f32, n: usize| {
            let q = (t * (n - 1) as f32).clamp(0.0, (n - 1) as f32);
            let i = q.floor() as usize;
            (i, (i + 1).min(n - 1), q - i as f32)
        };
        let (x0, x1, wx) = axis(u, self.size[0]);
        let (y0, y1, wy) = axis(v, self.size[1]);
        let at = |x: usize, y: usize| self.gains[y * self.size[0] + x];
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * wx;
            let bottom = c[i] + (d[i] - c[i]) * wx;
            top + (bottom - top) * wy
        })
    }
}

/// Names a `GainMap` in `gain_maps`, so a profile stays small and `Copy` (render copies of
/// edits carry it as JSON) though a map holds thousands of values: the hash of the map, so
/// a changed map is a new key for the caches that hash the profile.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GainMapKey(u64);

fn gain_maps() -> &'static Mutex<HashMap<GainMapKey, Arc<GainMap>>> {
    static MAPS: OnceLock<Mutex<HashMap<GainMapKey, Arc<GainMap>>>> = OnceLock::new();
    MAPS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The gain map a profile names; `None` once the caches were cleared since its lookup.
pub fn gain_map(key: GainMapKey) -> Option<Arc<GainMap>> {
    gain_maps().lock().unwrap().get(&key).cloned()
}

fn store_gain_map(map: GainMap) -> GainMapKey {
    let mut hasher = DefaultHasher::new();
    map.size.hash(&mut hasher);
    map.gains
        .iter()
        .flatten()
        .chain(map.camera.iter().flatten())
        .for_each(|value| value.to_bits().hash(&mut hasher));
    let key = GainMapKey(hasher.finish());
    gain_maps().lock().unwrap().insert(key, Arc::new(map));
    key
}

/// Red's or blue's TCA terms `[v, c, b]` (`v + c·r + b·r²`, relative to green) that fit a
/// DNG plane's radial warp `plane` against green's `green`, least squares over the radius;
/// `warped`: green's own warp is applied as distortion, so `r` is green's source radius.
fn plane_tca(plane: [f64; 7], green: [f64; 7], warped: bool) -> [f64; 3] {
    let at = |p: &[f64; 7], u: f64| p.iter().rev().fold(0.0, |sum, c| sum * u + c);
    let (mut normal, mut target) = (DMat3::ZERO, DVec3::ZERO);
    for i in 0..=TCA_FIT_SAMPLES {
        let u = i as f64 / TCA_FIT_SAMPLES as f64;
        let g = at(&green, u);
        let r = if warped { u * g } else { u };
        let basis = DVec3::new(1.0, r, r * r);
        normal += DMat3::from_cols(basis * basis.x, basis * basis.y, basis * basis.z);
        target += basis * (at(&plane, u) / g);
    }
    (normal.inverse() * target).to_array()
}

/// A DNG `WarpRectilinear` as distortion (green's warp) and TCA (red's and blue's against it).
fn warp_terms(warp: &WarpRectilinear) -> (Option<[f64; 7]>, Option<[f64; 6]>) {
    let planes = match warp.coeffs.as_slice() {
        [plane] => [plane; 3],
        [red, green, blue] => [red, green, blue],
        _ => return (None, None),
    };
    let [red, green, blue] = planes.map(|c| [c.k_r0, 0.0, c.k_r1, 0.0, c.k_r2, 0.0, c.k_r3]);
    let distortion = significant_distortion(green);
    let [r, b] = [red, blue].map(|plane| plane_tca(plane, green, distortion.is_some()));
    (
        distortion,
        significant_tca([r[0], b[0], r[1], b[1], r[2], b[2]]),
    )
}

/// A DNG `GainMap`'s red, green and blue gains at `(x, y)` (0–1 across its image), bilinear.
fn map_gain(map: &DngGainMap, x: f64, y: f64) -> [f64; 3] {
    let axis = |t: f64, points: u32, spacing: f64, origin: f64| {
        let last = points as usize - 1;
        if last == 0 {
            return (0, 0, 0.0);
        }
        let index = ((t - origin) / spacing).clamp(0.0, last as f64);
        let i = (index as usize).min(last - 1);
        (i, i + 1, index - i as f64)
    };
    let (v0, v1, fv) = axis(y, map.map_points_v, map.map_spacing_v, map.map_origin_v);
    let (h0, h1, fh) = axis(x, map.map_points_h, map.map_spacing_h, map.map_origin_h);
    let planes = map.area.plane_range(3);
    let map_planes = map.map_planes as usize;
    std::array::from_fn(|c| {
        if !planes.contains(&c) {
            return 1.0;
        }
        let plane = (c - planes.start).min(map_planes - 1);
        let at = |v: usize, h: usize| {
            map.gain_map[(v * map.map_points_h as usize + h) * map_planes + plane] as f64
        };
        let top = at(v0, h0) + (at(v0, h1) - at(v0, h0)) * fh;
        let bottom = at(v1, h0) + (at(v1, h1) - at(v1, h0)) * fh;
        top + (bottom - top) * fv
    })
}

/// A DNG `FixVignetteRadial`'s gain at pixel `(x, y)` of an image `w` × `h`.
fn radial_gain(vignette: &FixVignetteRadial, (w, h): (f64, f64), x: f64, y: f64) -> f64 {
    let (cx, cy) = (vignette.c_x * w, vignette.c_y * h);
    let radius = cx.max(w - cx).hypot(cy.max(h - cy));
    let r2 = ((x - cx).powi(2) + (y - cy).powi(2)) / (radius * radius);
    let [k0, k1, k2, k3, k4] = vignette.k;
    1.0 + r2 * (k0 + r2 * (k1 + r2 * (k2 + r2 * (k3 + r2 * k4))))
}

/// The DNG's whole-image gain maps and radial vignetting, sampled over the developed (cropped,
/// oriented) photo; `None` without either, or when they change nothing.
fn embedded_gain_map(lens: &EmbeddedLens) -> Option<GainMap> {
    let (stage, crop) = (lens.stage, lens.crop);
    let maps: Vec<&DngGainMap> = lens
        .opcodes
        .iter()
        .filter_map(|op| match op {
            Opcode::GainMap(map)
                if map.area.top == 0
                    && map.area.left == 0
                    && map.area.bottom as usize >= stage.h
                    && map.area.right as usize >= stage.w
                    && map.area.row_pitch == 1
                    && map.area.col_pitch == 1 =>
            {
                Some(map)
            }
            _ => None,
        })
        .collect();
    let vignettes: Vec<&FixVignetteRadial> = lens
        .opcodes
        .iter()
        .filter_map(|op| match op {
            Opcode::FixVignetteRadial(vignette) => Some(vignette),
            _ => None,
        })
        .collect();
    if maps.is_empty() && vignettes.is_empty() {
        return None;
    }
    let full = (stage.w as f64, stage.h as f64);
    // The developed photo is oriented; the opcodes work on the stored image.
    let stored = |u: f64, v: f64| match lens.orientation {
        Orientation::Normal => (u, v),
        Orientation::HorizontalFlip => (1.0 - u, v),
        Orientation::Rotate180 => (1.0 - u, 1.0 - v),
        Orientation::VerticalFlip => (u, 1.0 - v),
        Orientation::Transpose => (v, u),
        Orientation::Rotate90 => (v, 1.0 - u),
        Orientation::Transverse => (1.0 - v, 1.0 - u),
        Orientation::Rotate270 => (1.0 - v, u),
    };
    let last = (GAIN_MAP_POINTS - 1) as f64;
    let gains: Vec<[f32; 3]> = (0..GAIN_MAP_POINTS * GAIN_MAP_POINTS)
        .map(|n| {
            let (u, v) = stored(
                (n % GAIN_MAP_POINTS) as f64 / last,
                (n / GAIN_MAP_POINTS) as f64 / last,
            );
            let x = crop.p.x as f64 + u * crop.d.w as f64;
            let y = crop.p.y as f64 + v * crop.d.h as f64;
            let radial: f64 = vignettes
                .iter()
                .map(|vignette| radial_gain(vignette, full, x, y))
                .product();
            let mut gain = [radial; 3];
            for map in &maps {
                let map = map_gain(map, x / full.0, y / full.1);
                gain.iter_mut().zip(map).for_each(|(g, m)| *g *= m);
            }
            gain.map(|g| g as f32)
        })
        .collect();
    if gains.iter().flatten().all(|&g| g == 1.0) {
        return None;
    }
    let camera = Mat3::from_cols_array_2d(&lens.camera).transpose();
    Some(GainMap {
        size: [GAIN_MAP_POINTS; 2],
        gains,
        camera: camera.to_cols_array_2d(),
        camera_inverse: camera.inverse().to_cols_array_2d(),
    })
}

/// The DNG's own corrections as a profile: its first `WarpRectilinear` and its gain maps and
/// radial vignetting; `None` when they correct nothing.
fn embedded_profile(lens: &EmbeddedLens) -> Option<LensProfile> {
    let (distortion, tca) = lens
        .opcodes
        .iter()
        .find_map(|op| match op {
            Opcode::WarpRectilinear(warp) => Some(warp_terms(warp)),
            _ => None,
        })
        .unwrap_or_default();
    let gain_map = embedded_gain_map(lens).map(store_gain_map);
    if distortion.is_none() && tca.is_none() && gain_map.is_none() {
        return None;
    }
    let diagonal = |d: rawler::imgop::Dim2| (d.w as f64).hypot(d.h as f64);
    Some(LensProfile {
        distortion,
        tca,
        vignetting: None,
        gain_map,
        distortion_scale: diagonal(lens.crop.d) / diagonal(lens.stage),
        vignetting_scale: 1.0,
    })
}

/// The DNG at `source`'s own corrections, named after its camera, as `LensDatabase::resolve`
/// gives a Lensfun lens.
fn embedded(source: &str, shot: &Shot) -> ResolvedLens {
    let path = Path::new(source);
    let is_dng = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dng"));
    if !is_dng {
        return None;
    }
    let bytes = read_file_mapped(path).ok()?;
    let profile = embedded_profile(&embedded_lens(&bytes)?)?;
    let info = LensCorrectionInfo {
        maker: shot.make.clone(),
        model: shot.model.clone(),
        distortion: profile.distortion.is_some(),
        tca: profile.tca.is_some(),
        vignetting: profile.gain_map.is_some(),
    };
    Some((info, profile))
}

/// Whether automatic mode corrects the photo at `path`, asked by the automatic default
/// (`file_management::apply_default_lens_profile`) when Lensfun has no lens for it, so only a
/// DNG's own corrections can answer yes; the lookup stays cached for the photo's first render.
pub fn corrects_with_embedded_lens(path: &Path) -> bool {
    resolve_for_path(&path.to_string_lossy(), None)
        .is_some_and(|(info, _)| info.distortion || info.tca || info.vignetting)
}

fn load_lensfun_db(app_handle: &tauri::AppHandle) -> LensDatabase {
    let mut combined_db = LensDatabase {
        cameras: Vec::new(),
        lenses: Vec::new(),
    };

    #[cfg(target_os = "android")]
    {
        log::info!("Loading Lensfun DB from embedded assets (Android path)");

        for file in LENS_DB_DIR.files() {
            let is_xml = file
                .path()
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("xml"))
                .unwrap_or(false);

            if is_xml {
                if let Some(xml_content) = file.contents_utf8() {
                    match quick_xml::de::from_str::<LensDatabase>(xml_content) {
                        Ok(mut db) => {
                            combined_db.cameras.append(&mut db.cameras);
                            combined_db.lenses.append(&mut db.lenses);
                        }
                        Err(e) => {
                            log::error!("Failed to parse embedded XML {:?}: {}", file.path(), e)
                        }
                    }
                }
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let resource_path = app_handle
            .path()
            .resolve("lensfun_db", tauri::path::BaseDirectory::Resource)
            .expect("failed to resolve lensfun_db directory");

        if !resource_path.exists() {
            log::error!("Lensfun DB directory not found at: {:?}", resource_path);
            return combined_db;
        }

        for entry in WalkDir::new(resource_path)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "xml"))
        {
            let path = entry.path();
            log::info!("Processing file: {:?}", path);
            match fs::read_to_string(path) {
                Ok(xml_content) => match quick_xml::de::from_str::<LensDatabase>(&xml_content) {
                    Ok(mut db) => {
                        combined_db.cameras.append(&mut db.cameras);
                        combined_db.lenses.append(&mut db.lenses);
                    }
                    Err(e) => {
                        log::error!("Failed to parse Lensfun XML file {:?}: {}", path, e);
                    }
                },
                Err(e) => log::error!("Failed to read Lensfun XML file {:?}: {}", path, e),
            }
        }
    }

    log::info!(
        "Loaded {} lenses and {} cameras from Lensfun database.",
        combined_db.lenses.len(),
        combined_db.cameras.len()
    );
    combined_db
}

#[tauri::command]
pub fn get_lensfun_makers() -> Result<Vec<String>, String> {
    let db = database().ok_or("Lens database not loaded")?;
    let mut makers: Vec<String> = db.lenses.iter().map(|lens| lens.get_maker()).collect();
    makers.sort_unstable();
    makers.dedup();
    Ok(makers)
}

#[tauri::command]
pub fn get_lensfun_lenses_for_maker(maker: String) -> Result<Vec<String>, String> {
    let db = database().ok_or("Lens database not loaded")?;
    let maker_lenses = lenses_for_maker(db, &maker);
    let mut models: Vec<String> = maker_lenses
        .iter()
        .map(|lens| lens.get_display_name(&maker_lenses))
        .collect();
    models.sort_unstable();
    models.dedup();
    Ok(models)
}

/// A name without spaces, lowercase: Lensfun and the cameras space some names differently
/// (`GFX 100S` and `GFX100S`, some Olympus bodies; upstream `5e4e2502`).
fn compact_name(name: &str) -> impl Iterator<Item = char> + '_ {
    name.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
}

fn any_name_matches(names: &[MultiName], needle: &str) -> bool {
    names
        .iter()
        .any(|n| compact_name(&n.value).eq(compact_name(needle)))
}

/// Whether an EXIF lens model names a lens. Every real one carries a focal length; one without
/// a digit is a placeholder (`----`, `Unknown`, `None`) that would fuzzy-match some unrelated
/// lens (upstream `091b53ee`), so the camera's mount is tried instead.
fn names_a_lens(lens_model: &str) -> bool {
    lens_model.contains(|c: char| c.is_ascii_digit())
}

/// Finds the built-in lens of a fixed-lens camera (Ricoh GR, Fujifilm X100,
/// ...) through its Lensfun mount, which such cameras share with exactly one
/// lens. Gives up when the mount carries more than one lens.
fn find_lens_by_camera_mount<'a>(
    db: &'a LensDatabase,
    camera_maker: &str,
    camera_model: &str,
) -> Option<&'a Lens> {
    let clean_maker = camera_maker.trim().trim_matches('"');
    let clean_model = camera_model.trim().trim_matches('"');

    if clean_maker.is_empty() || clean_model.is_empty() {
        return None;
    }

    let mounts: Vec<&str> = db
        .cameras
        .iter()
        .filter(|c| {
            any_name_matches(&c.maker, clean_maker) && any_name_matches(&c.model, clean_model)
        })
        .map(|c| c.mount.trim())
        .filter(|m| !m.is_empty())
        .collect();

    if mounts.is_empty() {
        return None;
    }

    let mut hits = db.lenses.iter().filter(|lens| {
        lens.mount
            .iter()
            .any(|m| mounts.iter().any(|c| m.trim().eq_ignore_ascii_case(c)))
    });
    let lens = hits.next()?;
    if hits.next().is_some() {
        log::info!(
            "Mount fallback for {} {}: more than one lens on the mount, giving up.",
            clean_maker,
            clean_model
        );
        return None;
    }

    log::info!(
        "Mount fallback for {} {}: using fixed lens {} {}",
        clean_maker,
        clean_model,
        lens.get_maker(),
        lens.get_full_model_name()
    );
    Some(lens)
}

fn lens_result(db: &LensDatabase, lens: &Lens) -> (String, String) {
    let lens_maker = lens.get_maker();
    let maker_lenses = lenses_for_maker(db, &lens_maker);
    (lens_maker, lens.get_display_name(&maker_lenses))
}

/// Matches EXIF lens data to a Lensfun lens: by the lens model first, then,
/// for fixed-lens cameras, through the camera's mount.
pub fn find_best_lens_match(
    db: &LensDatabase,
    maker: &str,
    model: &str,
    camera_model: &str,
) -> Option<(String, String)> {
    let clean_model = model.trim().trim_matches('"');

    if names_a_lens(clean_model)
        && let Some(hit) = find_lens_by_fuzzy_model(db, maker, clean_model)
    {
        return Some(hit);
    }

    find_lens_by_camera_mount(db, maker, camera_model).map(|lens| lens_result(db, lens))
}

/// The lens whose English or canonical name best matches `model`; with
/// `penalize_length`, names much longer than `model` score lower. With a
/// camera crop factor, profiles that cannot cover the sensor are skipped and
/// the score favours a matching sensor size (`crop_score`).
fn best_fuzzy_lens<'a>(
    lenses: impl Iterator<Item = &'a Lens>,
    model: &str,
    camera_crop: Option<f32>,
    penalize_length: bool,
) -> Option<&'a Lens> {
    let matcher = fuzzy_matcher::skim::SkimMatcherV2::default().ignore_case();
    let score = |lens: &Lens| {
        let crop = crop_score(lens.calibration_crop(), camera_crop)?;
        let english_name = lens.get_full_model_name();
        let canonical_name = lens.get_canonical_model_name();
        let score_english = matcher.fuzzy_match(&english_name, model).unwrap_or(0);
        let score_canonical = matcher.fuzzy_match(&canonical_name, model).unwrap_or(0);
        let score = score_english.max(score_canonical);
        if score <= 0 {
            return None;
        }
        let penalty = if penalize_length {
            let best_name = if score_canonical > score_english {
                &canonical_name
            } else {
                &english_name
            };
            (best_name.len() as i64 - model.len() as i64).max(0) / 2
        } else {
            0
        };
        Some(score - penalty + crop)
    };
    lenses
        .filter_map(|lens| Some((score(lens)?, lens)))
        .max_by_key(|(score, _)| *score)
        .map(|(_, lens)| lens)
}

fn find_lens_by_fuzzy_model(
    db: &LensDatabase,
    maker: &str,
    model: &str,
) -> Option<(String, String)> {
    let clean_maker = maker.trim().trim_matches('"');
    let clean_model = model.trim().trim_matches('"');

    let lenses_from_maker: Vec<&Lens> = db
        .lenses
        .iter()
        .filter(|lens| lens.get_maker().eq_ignore_ascii_case(clean_maker))
        .collect();

    if let Some(best_lens) =
        best_fuzzy_lens(lenses_from_maker.iter().copied(), clean_model, None, true)
    {
        return Some((
            best_lens.get_maker(),
            best_lens.get_display_name(&lenses_from_maker),
        ));
    }

    best_fuzzy_lens(db.lenses.iter(), clean_model, None, false)
        .map(|best_lens| lens_result(db, best_lens))
}

pub fn resolve_lens_params(
    db: &LensDatabase,
    maker: &str,
    model: &str,
    focal_length: f32,
    aperture: Option<f32>,
    distance: Option<f32>,
) -> Option<LensDistortionParams> {
    lens_by_name(db, maker, model)?.get_distortion_params(focal_length, aperture, distance)
}

/// The lens the editor's lens choice resolves to for this image (version 2
/// lookup), and which corrections its profile has; `None` without a choice or
/// a matching profile.
#[tauri::command]
pub fn get_lens_correction_info(
    path: String,
    selection: Value,
) -> Result<Option<LensCorrectionInfo>, String> {
    Ok(lens_selection(&selection)
        .and_then(|selection| resolve_for_path(&path, selection))
        .map(|(info, _)| info))
}

/// The bundled database in the process-wide handle, as start-up loads it.
#[cfg(test)]
pub(crate) fn use_bundled_database() {
    DATABASE.get_or_init(tests::bundled_lens_db);
}

#[cfg(test)]
mod tests {
    use super::use_bundled_database;
    use super::{
        LensDatabase, Shot, crop_score, find_best_lens_match, interpolate_by_focal, lens_selection,
    };
    use std::collections::HashMap;
    use std::path::Path;

    fn shot(pairs: &[(&str, &str)]) -> Shot {
        let exif: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Shot::from_exif(&exif)
    }

    fn olympus_12_40_shot(focal: &str, aperture: &str) -> Shot {
        shot(&[
            ("Make", "OLYMPUS CORPORATION"),
            ("Model", "E-M1"),
            ("LensModel", "Olympus M.Zuiko Digital ED 12-40mm f/2.8 Pro"),
            ("FocalLength", focal),
            ("FNumber", aperture),
        ])
    }

    fn assert_close<const N: usize>(actual: [f64; N], expected: [f64; N]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 1e-6, "{actual:?} != {expected:?}");
        }
    }

    /// The bundled database, parsed file by file like `load_lensfun_db`;
    /// panics on a file that does not parse.
    pub(super) fn bundled_lens_db() -> LensDatabase {
        let db_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("lensfun_db");
        let mut combined = LensDatabase {
            cameras: Vec::new(),
            lenses: Vec::new(),
        };

        for entry in std::fs::read_dir(&db_dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "xml") {
                continue;
            }
            let xml = std::fs::read_to_string(&path).unwrap();
            let mut db: LensDatabase = quick_xml::de::from_str(&xml)
                .unwrap_or_else(|e| panic!("{} does not parse: {e}", path.display()));
            combined.cameras.append(&mut db.cameras);
            combined.lenses.append(&mut db.lenses);
        }
        combined
    }

    #[test]
    fn bundled_lensfun_db_files_all_parse() {
        let db = bundled_lens_db();
        assert!(!db.lenses.is_empty() && !db.cameras.is_empty());
    }

    #[test]
    fn fixed_lens_cameras_match_through_their_mount() {
        let db = bundled_lens_db();

        let x100v = find_best_lens_match(&db, "FUJIFILM", "", "X100V");
        assert_eq!(x100v.map(|(maker, _)| maker), Some("Fujifilm".to_string()));

        let gr3 = find_best_lens_match(&db, "RICOH IMAGING COMPANY, LTD.", "", "GR III");
        assert_eq!(
            gr3.map(|(maker, _)| maker),
            Some("Ricoh imaging company, ltd.".to_string())
        );
    }

    #[test]
    fn mount_fallback_skips_interchangeable_lens_mounts() {
        let db = bundled_lens_db();
        assert_eq!(find_best_lens_match(&db, "Canon", "", "Canon EOS R5"), None);
    }

    #[test]
    fn camera_names_match_whatever_their_spacing() {
        let db = bundled_lens_db();
        assert_eq!(db.camera_crop("FUJIFILM", "GFX 100S"), Some(0.79));
        assert_eq!(db.camera_crop("Fujifilm", "GFX100S"), Some(0.79));
    }

    #[test]
    fn placeholder_lens_names_match_no_lens() {
        let db = bundled_lens_db();
        for placeholder in ["----", "Unknown", "None"] {
            assert_eq!(
                find_best_lens_match(&db, "Canon", placeholder, "Canon EOS R5"),
                None,
                "{placeholder}"
            );
        }
        // A fixed-lens camera still finds its lens through the mount.
        let x100v = find_best_lens_match(&db, "FUJIFILM", "Unknown", "X100V");
        assert_eq!(x100v.map(|(maker, _)| maker), Some("Fujifilm".to_string()));
    }

    #[test]
    fn lens_model_match_comes_before_the_mount() {
        let db = bundled_lens_db();
        let by_model = find_best_lens_match(&db, "Canon", "RF 50mm F1.4 L VCM", "Canon EOS R5");
        assert_eq!(by_model.map(|(maker, _)| maker), Some("Canon".to_string()));
    }

    #[test]
    fn shot_reads_exif_numbers_and_apex_aperture() {
        let s = shot(&[
            ("Make", " \"Olympus\" "),
            ("FocalLength", "12 mm"),
            ("ApertureValue", "f/4"),
            ("SubjectDistance", "2.5"),
        ]);
        assert_eq!(s.make, "Olympus");
        assert_eq!(s.focal, Some(12.0));
        assert_eq!(s.aperture, Some(4.0), "APEX 4 is f/4");
        assert_eq!(s.distance, Some(2.5));
        assert_eq!(shot(&[("FNumber", "f/2.8")]).aperture, Some(2.8));
    }

    #[test]
    fn focal_interpolation_is_exact_on_samples_and_clamps_outside() {
        let samples = vec![(10.0, [1.0]), (20.0, [2.0])];
        assert_eq!(
            interpolate_by_focal(samples.clone(), 10.0, [false]),
            Some([1.0])
        );
        assert_eq!(
            interpolate_by_focal(samples.clone(), 5.0, [false]),
            Some([1.0])
        );
        assert_eq!(
            interpolate_by_focal(samples.clone(), 30.0, [false]),
            Some([2.0])
        );
        // Two samples: the spline is linear in the interpolated value.
        assert_close(
            interpolate_by_focal(samples.clone(), 15.0, [false]).unwrap(),
            [1.5],
        );
        // Focal-scaled terms interpolate `term × focal`: (10 + 40) / 2 / 15.
        assert_close(
            interpolate_by_focal(samples, 15.0, [true]).unwrap(),
            [25.0 / 15.0],
        );
        assert_eq!(interpolate_by_focal::<1>(Vec::new(), 15.0, [false]), None);
    }

    #[test]
    fn crop_score_rejects_profiles_from_smaller_sensors() {
        assert_eq!(crop_score(1.5, None), Some(0));
        assert_eq!(
            crop_score(1.5, Some(1.0)),
            None,
            "APS-C profile on full frame"
        );
        assert_eq!(crop_score(1.0, Some(1.0)), Some(5));
        assert_eq!(
            crop_score(1.0, Some(1.5)),
            Some(2),
            "full-frame profile on APS-C"
        );
        assert!(crop_score(1.5, Some(1.53)) > crop_score(1.0, Some(1.53)));
    }

    #[test]
    fn lens_selection_reads_the_mode_and_the_chosen_lens() {
        use serde_json::json;
        assert_eq!(
            lens_selection(&json!({ "lensCorrectionMode": "auto" })),
            Some(None)
        );
        assert_eq!(
            lens_selection(&json!({ "lensMaker": "Olympus", "lensModel": "12-40" })),
            Some(Some(("Olympus".to_string(), "12-40".to_string())))
        );
        assert_eq!(
            lens_selection(&json!({ "lensMaker": "Olympus", "lensModel": "" })),
            None
        );
        assert_eq!(lens_selection(&json!({})), None);
    }

    #[test]
    fn v2_profile_follows_the_lensfun_calibration() {
        let db = bundled_lens_db();
        let (info, profile) = db
            .resolve(&olympus_12_40_shot("12", "f/4"), &None)
            .expect("the 12-40mm Pro is in the database");
        assert_eq!(
            profile,
            super::olympus_12_40_profile(),
            "the warp tests' fixture"
        );
        assert_eq!(info.maker, "Olympus");
        assert!(info.distortion && info.tca && info.vignetting);

        // PTLens a = 0.03659, b = -0.11322, c = 0.0294 at 12 mm.
        let (a, b, c) = (0.03659f32 as f64, -0.11322f32 as f64, 0.0294f32 as f64);
        assert_close(
            profile.distortion.unwrap(),
            [1.0 - a - b - c, c, b, a, 0.0, 0.0, 0.0],
        );
        // poly3 TCA at 12 mm: vr, vb, cr, cb, br, bb.
        assert_close(
            profile.tca.unwrap(),
            [1.0004733f32, 0.9998876, 0.0, 0.0, -0.0001355, 0.0001043].map(f64::from),
        );
        // `pa` vignetting at 12 mm, f/4, distance 1000 (the default).
        assert_close(
            profile.vignetting.unwrap(),
            [-0.2230f32, -0.1020, -0.1210].map(f64::from),
        );
        // 4:3 calibration, camera and lens both crop 2.
        assert_close([profile.distortion_scale], [(4.0f64 / 3.0).hypot(1.0)]);
        assert_close([profile.vignetting_scale], [1.0]);
    }

    #[test]
    fn v2_profile_interpolates_between_calibrations() {
        let db = bundled_lens_db();
        let (_, at_15) = db.resolve(&olympus_12_40_shot("15", "f/4"), &None).unwrap();
        let (_, at_12) = db.resolve(&olympus_12_40_shot("12", "f/4"), &None).unwrap();
        let (_, at_19) = db.resolve(&olympus_12_40_shot("19", "f/4"), &None).unwrap();
        let (d15, d12, d19) = (
            at_15.distortion.unwrap(),
            at_12.distortion.unwrap(),
            at_19.distortion.unwrap(),
        );
        for i in 1..4 {
            let (lo, hi) = (d12[i].min(d19[i]), d12[i].max(d19[i]));
            assert!(
                (lo - 1e-3..=hi + 1e-3).contains(&d15[i]),
                "term {i}: {d15:?}"
            );
        }
        // A calibrated focal length, f/4: the exact calibration.
        assert_close(
            at_15.vignetting.unwrap(),
            [-0.1263f32, -0.2009, 0.0074].map(f64::from),
        );
    }

    #[test]
    fn v2_profile_needs_an_aperture_for_vignetting_and_a_lens_for_a_profile() {
        let db = bundled_lens_db();
        let (info, profile) = db.resolve(&olympus_12_40_shot("12", ""), &None).unwrap();
        assert!(!info.vignetting && profile.vignetting.is_none());
        assert!(info.distortion);

        assert!(db.resolve(&shot(&[("Make", "Nobody")]), &None).is_none());
        let unknown = Some(("Olympus".to_string(), "No Such Lens".to_string()));
        assert!(
            db.resolve(&olympus_12_40_shot("12", "f/4"), &unknown)
                .is_none()
        );
    }

    #[test]
    fn v2_chosen_lens_resolves_by_its_display_name() {
        let db = bundled_lens_db();
        let (detected, _) = db.resolve(&olympus_12_40_shot("12", "f/4"), &None).unwrap();
        let chosen = Some((detected.maker.clone(), detected.model.clone()));
        let (info, profile) = db
            .resolve(&shot(&[("FocalLength", "40")]), &chosen)
            .unwrap();
        assert_eq!((info.maker, info.model), (detected.maker, detected.model));
        assert!(profile.distortion.is_some());
    }

    /// A photo in a fresh folder whose sidecar holds the 12-40mm Pro's EXIF at `focal`.
    fn olympus_photo(focal: &str) -> (tempfile::TempDir, String) {
        let folder = tempfile::tempdir().unwrap();
        let photo = folder.path().join("P1.ORF");
        std::fs::write(&photo, b"raw").unwrap();
        write_olympus_exif(&photo.to_string_lossy(), focal);
        let path = photo.to_string_lossy().into_owned();
        (folder, path)
    }

    fn write_olympus_exif(path: &str, focal: &str) {
        let exif = [
            ("Make", "OLYMPUS CORPORATION"),
            ("Model", "E-M1"),
            ("LensModel", "Olympus M.Zuiko Digital ED 12-40mm f/2.8 Pro"),
            ("FocalLength", focal),
            ("FNumber", "f/4"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let metadata = crate::image_processing::ImageMetadata {
            exif: Some(exif),
            ..Default::default()
        };
        let sidecar = crate::exif_processing::get_primary_sidecar_path(Path::new(path));
        std::fs::write(sidecar, serde_json::to_string(&metadata).unwrap()).unwrap();
    }

    /// A render copy of a version 2 edit gets its photo's profile, which the geometry then
    /// reads; a version 1 edit gets nothing; no lens choice gives `null`.
    #[test]
    fn renders_of_version_two_edits_carry_their_photos_profile() {
        use super::{
            RESOLVED_LENS_PROFILE_KEY, insert_lens_profile, olympus_12_40_profile,
            with_lens_profile,
        };
        use serde_json::json;
        use std::borrow::Cow;
        use_bundled_database();
        let (_folder, path) = olympus_photo("12");

        let mut auto = json!({ "lensCorrectionVersion": 2, "lensCorrectionMode": "auto" });
        insert_lens_profile(&path, &mut auto);
        let geometry = crate::image_processing::get_geometry_params_from_json(&auto);
        assert_eq!(geometry.lens, Some(olympus_12_40_profile()));
        assert!(!crate::image_processing::is_geometry_identity(&geometry));

        // A virtual copy renders its source photo's lens.
        let mut copy = json!({ "lensCorrectionVersion": 2, "lensCorrectionMode": "auto" });
        insert_lens_profile(&format!("{path}?vc=2"), &mut copy);
        assert_eq!(copy, auto);

        let mut none = json!({ "lensCorrectionVersion": 2, "lensCorrectionMode": "manual" });
        insert_lens_profile(&path, &mut none);
        assert_eq!(none[RESOLVED_LENS_PROFILE_KEY], serde_json::Value::Null);

        let v1 = json!({ "lensCorrectionMode": "auto", "lensDistortionParams": { "k1": 0.1 } });
        let mut rendered = v1.clone();
        insert_lens_profile(&path, &mut rendered);
        assert_eq!(rendered, v1);
        assert!(matches!(with_lens_profile(&path, &v1), Cow::Borrowed(_)));
        assert!(matches!(with_lens_profile(&path, &auto), Cow::Borrowed(_)));
        let edit = json!({ "lensCorrectionVersion": 2, "lensCorrectionMode": "auto" });
        assert_eq!(with_lens_profile(&path, &edit).as_ref(), &auto);
    }

    /// Pasting one edit onto photos taken at other focal lengths gives each its own profile,
    /// and an edited focal length takes effect once the photo's profiles are forgotten.
    #[test]
    fn each_photo_resolves_its_own_shot_until_its_exif_changes() {
        use super::{forget_lens_profiles, insert_lens_profile, resolved_lens_profile};
        use serde_json::json;
        use_bundled_database();
        let edit = json!({ "lensCorrectionVersion": 2, "lensCorrectionMode": "auto" });
        let profile_of = |path: &str| {
            let mut rendered = edit.clone();
            insert_lens_profile(path, &mut rendered);
            resolved_lens_profile(&rendered)
        };
        let (_wide_folder, wide) = olympus_photo("12");
        let (_long_folder, long) = olympus_photo("40");
        assert_ne!(profile_of(&wide), profile_of(&long));

        write_olympus_exif(&wide, "40");
        assert_ne!(
            profile_of(&wide),
            profile_of(&long),
            "cached until forgotten"
        );
        forget_lens_profiles(&wide);
        assert_eq!(profile_of(&wide), profile_of(&long));
    }

    /// Lightroom's merged DNGs (panorama, HDR) store no lens corrections of their own, so the
    /// automatic fallback to a DNG's corrections leaves them as they were.
    #[test]
    #[ignore = "needs the owner's merged DNGs in images/"]
    fn lightroom_merged_dngs_store_no_lens_corrections() {
        let images = Path::new(env!("CARGO_MANIFEST_DIR")).join("../images");
        for name in [
            "250823-0176-R7-RAW-Pano.dng",
            "260503-2718-XM5-RAW-Pano.dng",
            "261010-8443-XM5-RAW-HDR.dng",
        ] {
            let bytes = std::fs::read(images.join(name)).unwrap();
            let lens = crate::raw_processing::embedded_lens(&bytes);
            assert!(
                lens.as_ref().and_then(super::embedded_profile).is_none(),
                "{name} has its own corrections"
            );
        }
    }
}
