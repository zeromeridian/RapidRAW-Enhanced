//! White balance in Kelvin, the DNG way: a white is a colour temperature and a tint
//! (distance from the Planckian locus on Lightroom's scale; positive for a greener light,
//! which the photo then compensates towards magenta), found on Robertson's isotemperature
//! lines. A RAW's camera matrix turns a white into the camera's
//! neutral, so its as-shot white can be read and any other white becomes one 3×3 correction
//! in linear sRGB.

use crate::app_settings::AppSettings;
use crate::file_management::parse_virtual_path;
use crate::formats::is_raw_file;
use crate::image_processing::{AllAdjustments, mat3_to_gpu_mat3, relative_white_balance_scales};
use glam::{DMat3, DVec3, Mat3};
use rawler::imgop::xyz::SRGB_TO_XYZ_D65;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// A white as Lightroom shows it: Temperature in Kelvin and Tint.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct TemperatureTint {
    pub temperature: f64,
    pub tint: f64,
}

/// Robertson's isotemperature lines: reciprocal temperature (mired), the locus point (u, v in
/// CIE 1960) and the line's slope.
const ISOTEMPERATURE_LINES: [(f64, f64, f64, f64); 31] = [
    (0.0, 0.18006, 0.26352, -0.24341),
    (10.0, 0.18066, 0.26589, -0.25479),
    (20.0, 0.18133, 0.26846, -0.26876),
    (30.0, 0.18208, 0.27119, -0.28539),
    (40.0, 0.18293, 0.27407, -0.30470),
    (50.0, 0.18388, 0.27709, -0.32675),
    (60.0, 0.18494, 0.28021, -0.35156),
    (70.0, 0.18611, 0.28342, -0.37915),
    (80.0, 0.18740, 0.28668, -0.40955),
    (90.0, 0.18880, 0.28997, -0.44278),
    (100.0, 0.19032, 0.29326, -0.47888),
    (125.0, 0.19462, 0.30141, -0.58204),
    (150.0, 0.19962, 0.30921, -0.70471),
    (175.0, 0.20525, 0.31647, -0.84901),
    (200.0, 0.21142, 0.32312, -1.0182),
    (225.0, 0.21807, 0.32909, -1.2168),
    (250.0, 0.22511, 0.33439, -1.4512),
    (275.0, 0.23247, 0.33904, -1.7298),
    (300.0, 0.24010, 0.34308, -2.0637),
    (325.0, 0.24702, 0.34655, -2.4681),
    (350.0, 0.25591, 0.34951, -2.9641),
    (375.0, 0.26400, 0.35200, -3.5814),
    (400.0, 0.27218, 0.35407, -4.3633),
    (425.0, 0.28039, 0.35577, -5.3762),
    (450.0, 0.28863, 0.35714, -6.7262),
    (475.0, 0.29685, 0.35823, -8.5955),
    (500.0, 0.30505, 0.35907, -11.324),
    (525.0, 0.31320, 0.35968, -15.628),
    (550.0, 0.32129, 0.36011, -23.325),
    (575.0, 0.32931, 0.36038, -40.770),
    (600.0, 0.33724, 0.36051, -116.45),
];

/// Tint units per unit of distance from the locus in (u, v); negative because the
/// isotemperature lines point below the locus (magenta), while a light above it (green) has
/// a positive tint, as in Lightroom (its Fluorescent preset is +21).
const TINT_SCALE: f64 = -3000.0;

/// The unit vector along the isotemperature line `index`.
fn line_direction(index: usize) -> (f64, f64) {
    let slope = ISOTEMPERATURE_LINES[index].3;
    let length = (1.0 + slope * slope).sqrt();
    (1.0 / length, slope / length)
}

/// The white of chromaticity `xy`; `None` off the range the lines cover meaningfully.
pub fn temperature_tint_from_xy(xy: [f64; 2]) -> Option<TemperatureTint> {
    let [x, y] = xy;
    let denominator = 1.5 - x + 6.0 * y;
    if denominator.abs() < f64::EPSILON {
        return None;
    }
    let u = 2.0 * x / denominator;
    let v = 3.0 * y / denominator;

    let mut last = (0.0, 0.0, 0.0);
    for index in 1..ISOTEMPERATURE_LINES.len() {
        let (du, dv) = line_direction(index);
        let (_, line_u, line_v, _) = ISOTEMPERATURE_LINES[index];
        // Signed distance of (u, v) from this line; it turns negative past the white's line.
        let distance = -(u - line_u) * dv + (v - line_v) * du;
        if distance <= 0.0 || index == ISOTEMPERATURE_LINES.len() - 1 {
            let distance = -distance.min(0.0);
            let (last_distance, last_du, last_dv) = last;
            let f = if index == 1 {
                0.0
            } else {
                distance / (last_distance + distance)
            };
            let (r0, u0, v0, _) = ISOTEMPERATURE_LINES[index - 1];
            let (r1, u1, v1, _) = ISOTEMPERATURE_LINES[index];
            let temperature = 1.0e6 / (r0 * f + r1 * (1.0 - f));
            let off_u = u - (u0 * f + u1 * (1.0 - f));
            let off_v = v - (v0 * f + v1 * (1.0 - f));
            let along_u = du * (1.0 - f) + last_du * f;
            let along_v = dv * (1.0 - f) + last_dv * f;
            let length = (along_u * along_u + along_v * along_v).sqrt();
            let tint = (off_u * along_u + off_v * along_v) / length * TINT_SCALE;
            return temperature
                .is_finite()
                .then_some(TemperatureTint { temperature, tint });
        }
        last = (distance, du, dv);
    }
    None
}

/// The chromaticity of `white`.
pub fn xy_from_temperature_tint(white: TemperatureTint) -> [f64; 2] {
    let mired = 1.0e6 / white.temperature.max(1.0);
    let offset = white.tint / TINT_SCALE;
    let last = ISOTEMPERATURE_LINES.len() - 2;
    let index = (0..last)
        .find(|&i| mired < ISOTEMPERATURE_LINES[i + 1].0)
        .unwrap_or(last);
    let (r0, u0, v0, _) = ISOTEMPERATURE_LINES[index];
    let (r1, u1, v1, _) = ISOTEMPERATURE_LINES[index + 1];
    let f = (r1 - mired) / (r1 - r0);
    let (du0, dv0) = line_direction(index);
    let (du1, dv1) = line_direction(index + 1);
    let along_u = du0 * f + du1 * (1.0 - f);
    let along_v = dv0 * f + dv1 * (1.0 - f);
    let length = (along_u * along_u + along_v * along_v).sqrt();
    let u = u0 * f + u1 * (1.0 - f) + along_u / length * offset;
    let v = v0 * f + v1 * (1.0 - f) + along_v / length * offset;
    let denominator = u - 4.0 * v + 2.0;
    [1.5 * u / denominator, v / denominator]
}

/// XYZ of chromaticity `xy` at Y = 1.
fn xyz_from_xy([x, y]: [f64; 2]) -> DVec3 {
    DVec3::new(x / y, 1.0, (1.0 - x - y) / y)
}

/// How a three-colour RAW's camera sees whites: its XYZ to camera matrix, the camera RGB to
/// linear sRGB matrix the decode applied (rows of camera white → sRGB white) and the as-shot
/// neutral (the camera RGB of a white object under the light the camera balanced for).
#[derive(Clone, Copy, Debug)]
pub struct CameraWhite {
    xyz_to_camera: DMat3,
    camera_to_srgb: DMat3,
    as_shot_neutral: DVec3,
}

impl CameraWhite {
    /// From the camera's XYZ to camera matrix and the decode's camera to sRGB matrix (both as
    /// rows) and the white balance multipliers it applied. `None` for matrices that cannot be
    /// inverted or multipliers that are not positive.
    pub fn new(
        xyz_to_camera: [[f32; 3]; 3],
        camera_to_srgb: [[f32; 3]; 3],
        multipliers: [f32; 3],
    ) -> Option<Self> {
        let rows = |m: [[f32; 3]; 3]| {
            DMat3::from_cols_array_2d(&m.map(|row| row.map(f64::from))).transpose()
        };
        let xyz_to_camera = rows(xyz_to_camera);
        let camera_to_srgb = rows(camera_to_srgb);
        let invertible = |m: &DMat3| m.determinant().abs() > 1e-12;
        if !invertible(&xyz_to_camera)
            || !invertible(&camera_to_srgb)
            || multipliers.iter().any(|&m| !(m > 0.0 && m.is_finite()))
        {
            return None;
        }
        let multipliers = DVec3::from_array(multipliers.map(f64::from));
        Some(Self {
            xyz_to_camera,
            camera_to_srgb,
            as_shot_neutral: DVec3::ONE / multipliers,
        })
    }

    /// The white the camera balanced for.
    pub fn as_shot(&self) -> Option<TemperatureTint> {
        let xyz = self.xyz_to_camera.inverse() * self.as_shot_neutral;
        let sum = xyz.element_sum();
        (sum > 0.0)
            .then(|| temperature_tint_from_xy([xyz.x / sum, xyz.y / sum]))
            .flatten()
    }

    /// The linear sRGB matrix that renders `target` as white instead of the as-shot white:
    /// camera gains from the as-shot to the target neutral, green kept, so a white balance
    /// change acts as if the camera had balanced for `target`. `None` when the camera sees
    /// `target` with a channel at or below zero.
    pub fn correction(&self, target: TemperatureTint) -> Option<Mat3> {
        let neutral = self.xyz_to_camera * xyz_from_xy(xy_from_temperature_tint(target));
        if neutral.min_element() <= 0.0 {
            return None;
        }
        let gains = self.as_shot_neutral / neutral;
        let gains = gains / gains.y;
        let correction =
            self.camera_to_srgb * DMat3::from_diagonal(gains) * self.camera_to_srgb.inverse();
        Some(correction.as_mat3())
    }

    /// The white that renders `colour` neutral: `colour` is linear sRGB as the decode gave it
    /// (balanced for the as-shot white), so its camera RGB, undone from the as-shot balance, is
    /// the camera's neutral for the light it was lit by. `None` for a colour the camera cannot
    /// have seen (a channel at or below zero).
    pub fn white_of(&self, colour: [f64; 3]) -> Option<TemperatureTint> {
        let balanced = self.camera_to_srgb.inverse() * DVec3::from_array(colour);
        let neutral = balanced * self.as_shot_neutral;
        if neutral.min_element() <= 0.0 {
            return None;
        }
        let xyz = self.xyz_to_camera.inverse() * neutral;
        let sum = xyz.element_sum();
        (sum > 0.0)
            .then(|| temperature_tint_from_xy([xyz.x / sum, xyz.y / sum]))
            .flatten()
    }

    /// A photo already in sRGB (JPEG, TIFF, a RAW without a colour matrix): its "camera" is
    /// linear sRGB, balanced for D65, so `estimate_auto` finds the light it was lit by.
    pub fn srgb() -> Self {
        let srgb_to_xyz =
            DMat3::from_cols_array_2d(&SRGB_TO_XYZ_D65.map(|row| row.map(f64::from))).transpose();
        Self {
            xyz_to_camera: srgb_to_xyz.inverse(),
            camera_to_srgb: DMat3::IDENTITY,
            as_shot_neutral: DVec3::ONE,
        }
    }
}

/// The channel gains the relative Temperature and Tint (slider units) give linear sRGB:
/// `apply_white_balance` in `shader.wgsl`, `(1 + 0.2t)(1 + 0.25n)`, `(1 + 0.05t)(1 − 0.25n)` and
/// `(1 − 0.2t)(1 + 0.25n)` for the sliders over their scales.
fn relative_gains(sliders: TemperatureTint) -> DVec3 {
    let (temperature_scale, tint_scale) = relative_white_balance_scales();
    let (t, n) = (
        sliders.temperature / temperature_scale,
        sliders.tint / tint_scale,
    );
    DVec3::new(1.0 + t * 0.2, 1.0 + t * 0.05, 1.0 - t * 0.2)
        * DVec3::new(1.0 + n * 0.25, 1.0 - n * 0.25, 1.0 + n * 0.25)
}

/// The relative Temperature and Tint (slider units, −100…+100) that render a white lit by
/// `light` neutral in an sRGB photo (`CameraWhite::srgb`): `relative_gains` solved for the
/// inverse of that white's colour. `None` for a light sRGB cannot show.
pub fn relative_sliders(light: TemperatureTint) -> Option<TemperatureTint> {
    let colour = CameraWhite::srgb().xyz_to_camera * xyz_from_xy(xy_from_temperature_tint(light));
    if colour.min_element() <= 0.0 {
        return None;
    }
    let blue_over_red = colour.z / colour.x;
    let t = 5.0 * (blue_over_red - 1.0) / (blue_over_red + 1.0);
    let magenta = colour.y / colour.x * (1.0 + 0.05 * t) / (1.0 + 0.2 * t);
    let n = 4.0 * (magenta - 1.0) / (magenta + 1.0);
    let (temperature_scale, tint_scale) = relative_white_balance_scales();
    let slider = |value: f64| value.clamp(-100.0, 100.0);
    Some(TemperatureTint {
        temperature: slider(t * temperature_scale),
        tint: slider(n * tint_scale),
    })
}

/// The mean colour of a white balance probe (`SampleProbe::WhiteBalance`, RGBA8: channel
/// ratios, alpha 0 for black), `None` when every pixel is black.
pub fn mean_probe_colour(probe: &image::RgbaImage) -> Option<[f64; 3]> {
    let (sum, count) = probe.pixels().filter(|pixel| pixel[3] > 0).fold(
        ([0.0f64; 3], 0usize),
        |(mut sum, count), pixel| {
            for (total, &value) in sum.iter_mut().zip(&pixel.0[..3]) {
                *total += f64::from(value) / 255.0;
            }
            (sum, count + 1)
        },
    );
    (count > 0).then(|| sum.map(|total| total / count as f64))
}

/// Pixels of an Auto estimate: a grid of about this many on each side.
const AUTO_GRID: u32 = 256;
/// Luma range of the pixels Auto reads: above noise, below clipping.
const AUTO_MIN_LUMA: f32 = 0.02;
const AUTO_MAX_CHANNEL: f32 = 0.95;
/// The lights Auto believes a pixel could be grey under: real light sources, from candlelight
/// to open shade, near the daylight and tungsten curve (fluorescent's +21 included).
const AUTO_KELVIN: std::ops::RangeInclusive<f64> = 2000.0..=12000.0;
const AUTO_MAX_TINT: f64 = 40.0;

impl CameraWhite {
    /// Auto's white for `image` (linear sRGB, as the decode gave it): each well-exposed pixel
    /// proposes the light that would make it grey (`white_of`); proposals that are no real
    /// light (strongly coloured surfaces) are dropped, and the median of the rest wins, so
    /// large coloured areas do not pull it. `srgb_encoded`: `image` holds sRGB-encoded values
    /// (a JPEG or TIFF as loaded), linearised first. `None` when no pixel proposes a real light.
    pub fn estimate_auto(
        &self,
        image: &image::DynamicImage,
        srgb_encoded: bool,
    ) -> Option<TemperatureTint> {
        let rgb = image.to_rgb32f();
        let step_x = (rgb.width() / AUTO_GRID).max(1) as usize;
        let step_y = (rgb.height() / AUTO_GRID).max(1) as usize;
        let (mut mireds, mut tints): (Vec<f64>, Vec<f64>) = (0..rgb.height())
            .step_by(step_y)
            .flat_map(|y| (0..rgb.width()).step_by(step_x).map(move |x| (x, y)))
            .map(|(x, y)| rgb.get_pixel(x, y).0)
            .map(|pixel| match srgb_encoded {
                true => pixel.map(crate::zone_tint::srgb_to_linear),
                false => pixel,
            })
            .filter(|&[r, g, b]| {
                0.2126 * r + 0.7152 * g + 0.0722 * b >= AUTO_MIN_LUMA
                    && r.max(g).max(b) <= AUTO_MAX_CHANNEL
            })
            .filter_map(|pixel| self.white_of(pixel.map(f64::from)))
            .filter(|white| {
                AUTO_KELVIN.contains(&white.temperature) && white.tint.abs() <= AUTO_MAX_TINT
            })
            .map(|white| (1.0e6 / white.temperature, white.tint))
            .unzip();
        let median = |values: &mut Vec<f64>| {
            values.sort_by(f64::total_cmp);
            values[values.len() / 2]
        };
        (!mireds.is_empty()).then(|| TemperatureTint {
            temperature: 1.0e6 / median(&mut mireds),
            tint: median(&mut tints),
        })
    }
}

/// Which white balance an edit uses (`whiteBalanceVersion`): `V1`, the relative Temperature and
/// Tint (−100…+100) of builds before Kelvin, also for every edit saved without the key; `V2`,
/// a RAW's white in Kelvin (`whiteBalanceMode`, `whiteBalanceTemperature`, `whiteBalanceTint`),
/// which replaces the photo's relative sliders. Non-RAWs keep the relative sliders in both.
/// Decisions in `KELVIN_WB_PLAN.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WhiteBalanceVersion {
    #[default]
    V1,
    V2,
}

impl WhiteBalanceVersion {
    pub const KEY: &'static str = "whiteBalanceVersion";

    pub fn of(adjustments: &Value) -> Self {
        match adjustments.get(Self::KEY).and_then(Value::as_u64) {
            Some(version) if version >= 2 => Self::V2,
            _ => Self::V1,
        }
    }
}

pub const MODE_KEY: &str = "whiteBalanceMode";
pub const TEMPERATURE_KEY: &str = "whiteBalanceTemperature";
pub const TINT_KEY: &str = "whiteBalanceTint";
/// The relative sliders: JPEG/TIFF files, version 1 RAW edits and masks.
const RELATIVE_KEYS: [&str; 2] = ["temperature", "tint"];
/// The mode that keeps the camera's white (also when the key is missing).
pub const AS_SHOT: &str = "asShot";
/// The mode whose white is estimated from the photo (`CameraWhite::estimate_auto`).
const AUTO: &str = "auto";
/// The mode of a white set by hand.
const CUSTOM: &str = "custom";
/// Lightroom's Temperature range in Kelvin and Tint range (as `utils/whiteBalance.ts`).
const TEMPERATURE_RANGE: std::ops::RangeInclusive<f64> = 2000.0..=50000.0;
const TINT_LIMIT: f64 = 150.0;
/// The adjustment group whose section eye switches white balance off.
const GROUP: &str = "whiteBalance";

/// A version 2 edit's mode and the white it stored, if the mode is not As Shot.
fn chosen_white(adjustments: &Value) -> Option<(&str, TemperatureTint)> {
    let mode = adjustments
        .get(MODE_KEY)
        .and_then(Value::as_str)
        .filter(|mode| *mode != AS_SHOT)?;
    let white = TemperatureTint {
        temperature: adjustments.get(TEMPERATURE_KEY)?.as_f64()?,
        tint: adjustments.get(TINT_KEY)?.as_f64()?,
    };
    Some((mode, white))
}

/// Whether a RAW edit's white counts in Kelvin: version 2, with its section on.
fn is_kelvin_white_on(adjustments: &Value) -> bool {
    WhiteBalanceVersion::of(adjustments) == WhiteBalanceVersion::V2
        && crate::adjustment_utils::is_group_visible(adjustments, GROUP)
}

/// The white a version 2 edit sets, if it sets one other than As Shot and its section is on.
fn edited_white(adjustments: &Value) -> Option<TemperatureTint> {
    is_kelvin_white_on(adjustments)
        .then(|| chosen_white(adjustments))
        .flatten()
        .map(|(_, white)| white)
}

/// How far one step of the Orbit Blend Pad's Temperature and Tint (relative slider units) moves
/// a white in Kelvin: in mireds and Lightroom's Tint, as strongly as the relative sliders move a
/// photo near daylight (decision 5 in `KELVIN_WB_PLAN.md`; as `utils/whiteBalance.ts`).
const PAD_MIREDS_PER_STEP: f64 = 1.55;
const PAD_TINT_PER_STEP: f64 = 0.85;

/// `white` moved by the Orbit Blend Pad's relative Temperature and Tint `offsets`: a warmer
/// offset lowers its mireds (a higher Kelvin), a magenta one raises its Tint, both kept in
/// Lightroom's ranges.
fn shifted_by_pad(white: TemperatureTint, offsets: TemperatureTint) -> TemperatureTint {
    let (warmest, coolest) = (*TEMPERATURE_RANGE.end(), *TEMPERATURE_RANGE.start());
    let mireds = (1e6 / white.temperature - offsets.temperature * PAD_MIREDS_PER_STEP)
        .clamp(1e6 / warmest, 1e6 / coolest);
    TemperatureTint {
        temperature: 1e6 / mireds,
        tint: (white.tint + offsets.tint * PAD_TINT_PER_STEP).clamp(-TINT_LIMIT, TINT_LIMIT),
    }
}

/// The white a version 2 RAW edit renders with `camera`, if not the as-shot one: the edit's
/// white, or As Shot, moved by the Orbit Blend Pad's Temperature and Tint (which move the
/// relative sliders of other edits).
fn rendered_white(adjustments: &Value, camera: &CameraWhite) -> Option<TemperatureTint> {
    if !is_kelvin_white_on(adjustments) {
        return None;
    }
    let white = chosen_white(adjustments).map(|(_, white)| white);
    let pad = crate::blend_pad::Offsets::from_adjustments(adjustments);
    let offsets = TemperatureTint {
        temperature: pad.offset(RELATIVE_KEYS[0]),
        tint: pad.offset(RELATIVE_KEYS[1]),
    };
    if offsets.temperature == 0.0 && offsets.tint == 0.0 {
        return white;
    }
    white
        .or_else(|| camera.as_shot())
        .map(|white| shifted_by_pad(white, offsets))
}

/// Whether a RAW edit changes the white in Kelvin, which the render structs alone cannot show
/// (the correction needs the photo's camera, `is_image_edited`).
pub fn is_kelvin_edit(adjustments: &Value) -> bool {
    edited_white(adjustments).is_some()
}

/// How each decoded RAW's camera sees whites, by source file: set by every decode, so a photo
/// is known here before anything renders it.
static CAMERA_WHITES: LazyLock<Mutex<HashMap<String, CameraWhite>>> =
    LazyLock::new(Default::default);

fn source_key(path: &str) -> String {
    parse_virtual_path(path).0.to_string_lossy().into_owned()
}

/// Records how the camera behind `path` sees whites (`None`: not a RAW with a usable colour
/// matrix, or decoded without one).
pub fn remember(path: &str, white: Option<CameraWhite>) {
    let mut whites = CAMERA_WHITES.lock().unwrap_or_else(|e| e.into_inner());
    match white {
        Some(white) => whites.insert(source_key(path), white),
        None => whites.remove(&source_key(path)),
    };
}

/// How the camera behind `path` (a virtual copy resolves to its source) sees whites, as its
/// last decode recorded.
pub fn camera_white(path: &str) -> Option<CameraWhite> {
    CAMERA_WHITES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&source_key(path))
        .copied()
}

/// Gives a version 2 RAW edit its white: the photo's relative Temperature and Tint stop
/// counting, and a white other than As Shot (`rendered_white`) becomes the render's correction.
/// Version 1 edits, non-RAWs and photos without a usable colour matrix are left as they are.
pub fn apply(adjustments: &mut AllAdjustments, js_adjustments: &Value, path: &str) {
    let global = &mut adjustments.global;
    if global.is_raw_image == 0
        || WhiteBalanceVersion::of(js_adjustments) != WhiteBalanceVersion::V2
    {
        return;
    }
    let Some(camera) = camera_white(path) else {
        return;
    };
    global.temperature = 0.0;
    global.tint = 0.0;
    if let Some(correction) =
        rendered_white(js_adjustments, &camera).and_then(|white| camera.correction(white))
    {
        global.white_balance_matrix = mat3_to_gpu_mat3(correction);
        global.white_balance_on = 1;
    }
}

/// A white found for a photo: in Kelvin from its camera, or as the relative sliders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FoundWhite {
    Kelvin(TemperatureTint),
    Relative(TemperatureTint),
}

impl FoundWhite {
    /// The white in the units it was found in.
    pub fn value(self) -> TemperatureTint {
        match self {
            Self::Kelvin(white) | Self::Relative(white) => white,
        }
    }
}

/// Finds a white with `find`: in Kelvin from `camera`, or without one as the relative sliders
/// that neutralise the light `find` sees in the photo read as sRGB (`CameraWhite::srgb`).
pub fn find_white(
    camera: Option<CameraWhite>,
    find: impl FnOnce(&CameraWhite) -> Option<TemperatureTint>,
) -> Option<FoundWhite> {
    match camera {
        Some(camera) => find(&camera).map(FoundWhite::Kelvin),
        None => find(&CameraWhite::srgb())
            .and_then(relative_sliders)
            .map(FoundWhite::Relative),
    }
}

/// The Auto white of `image` as decoded (`CameraWhite::estimate_auto`, `find_white`). Only
/// RAWs are decoded to linear light; other photos hold sRGB-encoded values.
pub fn auto_white(
    image: &image::DynamicImage,
    is_raw: bool,
    camera: Option<CameraWhite>,
) -> Option<FoundWhite> {
    find_white(camera, |camera| camera.estimate_auto(image, !is_raw))
}

/// Decodes the photo at `path` (fast RAW development, which records its camera) and finds its
/// Auto white (`auto_white`). `None` when it cannot be read or shows nothing to judge by.
fn measure_auto(path: &str, settings: &AppSettings) -> Option<FoundWhite> {
    let source = parse_virtual_path(path).0.to_string_lossy().into_owned();
    let image = std::fs::read(&source)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            crate::image_loader::load_base_image_from_bytes(&bytes, &source, true, settings, None)
                .map_err(|error| error.to_string())
        })
        .inspect_err(|error| log::warn!("Auto white balance could not read '{source}': {error}"))
        .ok()?;
    let is_raw = is_raw_file(&source);
    auto_white(
        &image,
        is_raw,
        is_raw.then(|| camera_white(&source)).flatten(),
    )
}

/// Every key of white balance, which Copy & Paste and presets carry as one "White Balance"
/// (decision 10 in `KELVIN_WB_PLAN.md`; `WHITE_BALANCE_KEYS` in `utils/adjustments.ts`).
const UNIT_KEYS: [&str; 6] = [
    RELATIVE_KEYS[0],
    RELATIVE_KEYS[1],
    WhiteBalanceVersion::KEY,
    MODE_KEY,
    TEMPERATURE_KEY,
    TINT_KEY,
];

/// Whether `adjustments` hold the relative sliders at zero (missing counts as zero).
fn relative_is_zero(adjustments: &Value) -> bool {
    RELATIVE_KEYS
        .iter()
        .all(|key| adjustments.get(key).and_then(Value::as_f64).unwrap_or(0.0) == 0.0)
}

/// The keys that give a photo of either kind the camera's own white: the relative sliders at
/// zero, and As Shot for a white in Kelvin (other version 2 keys stay, unused).
fn as_shot_keys() -> Map<String, Value> {
    let mut keys: Map<String, Value> = RELATIVE_KEYS
        .iter()
        .map(|key| (key.to_string(), 0.into()))
        .collect();
    keys.insert(MODE_KEY.into(), AS_SHOT.into());
    keys
}

/// The keys that set a RAW's white in Kelvin, in Lightroom's ranges and whole numbers (as
/// `kelvinWhiteChange` in `utils/whiteBalance.ts`).
fn kelvin_keys(mode: &str, white: TemperatureTint) -> Map<String, Value> {
    let range = TEMPERATURE_RANGE;
    [
        (WhiteBalanceVersion::KEY, 2.into()),
        (MODE_KEY, mode.into()),
        (
            TEMPERATURE_KEY,
            white
                .temperature
                .clamp(*range.start(), *range.end())
                .round()
                .into(),
        ),
        (
            TINT_KEY,
            white.tint.clamp(-TINT_LIMIT, TINT_LIMIT).round().into(),
        ),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value))
    .collect()
}

/// Whether an edit holds the relative Temperature and Tint of a version 1 white, which a RAW's
/// "Upgrade to Kelvin" converts (decision 6 in `KELVIN_WB_PLAN.md`).
pub fn has_relative_white(adjustments: &Value) -> bool {
    WhiteBalanceVersion::of(adjustments) == WhiteBalanceVersion::V1
        && !relative_is_zero(adjustments)
}

/// "Upgrade to Kelvin": the keys that give a RAW edit with a relative white
/// (`has_relative_white`) the Kelvin white its sliders come closest to with `camera`, as Custom,
/// the sliders back at 0. That white renders neutral what the sliders rendered neutral: the
/// colour their gains turn grey (`CameraWhite::white_of`). `None` when there is nothing to
/// convert or the camera cannot see that white.
pub fn upgrade_to_kelvin(adjustments: &Value, camera: &CameraWhite) -> Option<Map<String, Value>> {
    if !has_relative_white(adjustments) {
        return None;
    }
    let slider = |key: &str| adjustments.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    let gains = relative_gains(TemperatureTint {
        temperature: slider(RELATIVE_KEYS[0]),
        tint: slider(RELATIVE_KEYS[1]),
    });
    if gains.min_element() <= 0.0 {
        return None;
    }
    let white = camera.white_of((DVec3::ONE / gains).to_array())?;
    let mut keys = kelvin_keys(CUSTOM, white);
    keys.extend(RELATIVE_KEYS.iter().map(|key| (key.to_string(), 0.into())));
    Some(keys)
}

/// The white balance a preset, a paste or an Auto Sync carries (decisions 4, 8 and 9 in
/// `KELVIN_WB_PLAN.md`).
#[derive(Debug, Clone, PartialEq)]
enum Transfer {
    /// The camera's own white, for every photo.
    AsShot,
    /// Each photo's own Auto white, measured for it, for every photo.
    Auto,
    /// A RAW's white in Kelvin (Custom, Daylight …), for photos whose white can be in Kelvin.
    Kelvin {
        mode: String,
        white: TemperatureTint,
    },
    /// The relative sliders as given, for photos whose white is relative.
    Relative(Map<String, Value>),
}

impl Transfer {
    /// Takes the white balance keys out of `payload`; `None` when it holds none.
    fn take(payload: &mut Map<String, Value>) -> Option<Self> {
        let unit: Map<String, Value> = UNIT_KEYS
            .iter()
            .filter_map(|key| Some((key.to_string(), payload.remove(*key)?)))
            .collect();
        if unit.is_empty() {
            return None;
        }
        let unit = Value::Object(unit);
        if unit.get(MODE_KEY).and_then(Value::as_str) == Some(AUTO) {
            return Some(Self::Auto);
        }
        if WhiteBalanceVersion::of(&unit) == WhiteBalanceVersion::V2 {
            return Some(match chosen_white(&unit) {
                Some((mode, white)) => Self::Kelvin {
                    mode: mode.to_string(),
                    white,
                },
                None => Self::AsShot,
            });
        }
        if relative_is_zero(&unit) {
            return Some(Self::AsShot);
        }
        let relative = RELATIVE_KEYS
            .iter()
            .filter_map(|key| Some((key.to_string(), unit.get(*key)?.clone())))
            .collect();
        Some(Self::Relative(relative))
    }

    /// The keys that set this white on `photo`; `None` when it does not apply to it.
    fn keys_for(
        self,
        photo: &FitTarget,
        auto: impl FnOnce() -> Option<FoundWhite>,
    ) -> Option<Map<String, Value>> {
        match self {
            Self::AsShot => Some(as_shot_keys()),
            Self::Auto => Some(match auto()? {
                FoundWhite::Kelvin(white) => kelvin_keys(AUTO, white),
                FoundWhite::Relative(sliders) => {
                    let mut keys: Map<String, Value> = [
                        (RELATIVE_KEYS[0], sliders.temperature),
                        (RELATIVE_KEYS[1], sliders.tint),
                    ]
                    .into_iter()
                    .map(|(key, value)| (key.to_string(), value.round().into()))
                    .collect();
                    keys.insert(MODE_KEY.into(), AUTO.into());
                    keys
                }
            }),
            Self::Kelvin { mode, white } => photo.kelvin.then(|| kelvin_keys(&mode, white)),
            Self::Relative(mut keys) => (!photo.is_in_kelvin()).then(|| {
                keys.insert(MODE_KEY.into(), CUSTOM.into());
                keys
            }),
        }
    }
}

/// A photo a preset's, a paste's or an Auto Sync's white balance is fitted to.
pub struct FitTarget<'a> {
    /// Its edit before the change.
    pub edit: &'a Value,
    /// Whether its white can be set in Kelvin: a RAW with a usable colour matrix.
    pub kelvin: bool,
}

impl FitTarget<'_> {
    /// Whether its white is in Kelvin now: a version 2 edit, or relative sliders still at zero
    /// (as `usesKelvinWhiteBalance` in `utils/whiteBalance.ts`).
    fn is_in_kelvin(&self) -> bool {
        self.kelvin
            && (WhiteBalanceVersion::of(self.edit) == WhiteBalanceVersion::V2
                || relative_is_zero(self.edit))
    }
}

/// Fits the white balance in `payload` (the keys a preset, a paste or an Auto Sync sets) to
/// `photo`: As Shot and Auto (`auto` measures it) apply to every photo, a white in Kelvin only
/// to one whose white can be in Kelvin, relative sliders only to one whose white is relative.
/// A white that does not apply is taken out, so the photo keeps its own.
pub fn fit_to_photo(
    payload: &mut Map<String, Value>,
    photo: FitTarget,
    auto: impl FnOnce() -> Option<FoundWhite>,
) {
    if let Some(keys) = Transfer::take(payload).and_then(|transfer| transfer.keys_for(&photo, auto))
    {
        payload.extend(keys);
    }
}

/// `complete` and Auto Sync's `changes` (as `merge_adjustment_changes` takes them) with their
/// white balance fitted to the photo at `path`, whose edit is `edit` (`fit_to_photo`); Auto
/// decodes the photo to measure it. Borrowed as they are when they carry no white balance.
/// Whether a RAW's white can be in Kelvin is not known before it is decoded, so every RAW
/// counts as one with a colour matrix.
pub fn fit_change_to_path<'a>(
    complete: &'a Value,
    changes: Option<&'a Value>,
    path: &str,
    edit: &Value,
    settings: &AppSettings,
) -> (Cow<'a, Value>, Option<Cow<'a, Value>>) {
    let carries = |payload: &Value| UNIT_KEYS.iter().any(|key| payload.get(key).is_some());
    let Some(mut fitted) = complete.as_object().filter(|_| carries(complete)).cloned() else {
        return (Cow::Borrowed(complete), changes.map(Cow::Borrowed));
    };
    let photo = FitTarget {
        edit,
        kelvin: is_raw_file(parse_virtual_path(path).0),
    };
    fit_to_photo(&mut fitted, photo, || measure_auto(path, settings));
    // White balance values are plain numbers and names, so a changed one is complete.
    let changes = changes.map(|changes| {
        let mut changes = changes.clone();
        if let Some(map) = changes.as_object_mut() {
            map.retain(|key, _| !UNIT_KEYS.contains(&key.as_str()));
            map.extend(
                UNIT_KEYS
                    .iter()
                    .filter_map(|key| Some((key.to_string(), fitted.get(*key)?.clone()))),
            );
        }
        Cow::Owned(changes)
    });
    (Cow::Owned(Value::Object(fitted)), changes)
}

/// Lightroom's `crs:WhiteBalance` names and the white balance dropdown's modes
/// (`WhiteBalanceMode` in `utils/whiteBalance.ts`).
const LIGHTROOM_MODES: [(&str, &str); 9] = [
    ("As Shot", AS_SHOT),
    ("Auto", AUTO),
    ("Daylight", "daylight"),
    ("Cloudy", "cloudy"),
    ("Shade", "shade"),
    ("Tungsten", "tungsten"),
    ("Fluorescent", "fluorescent"),
    ("Flash", "flash"),
    ("Custom", CUSTOM),
];

/// The edit keys for the RAW white Lightroom wrote (`crs:WhiteBalance`, `crs:Temperature` and
/// `crs:Tint`), one to one (decision 3): As Shot as the camera's own white; any other white
/// with its numbers, its mode kept (a name this build does not know is Custom). Auto without
/// numbers (a preset's) keeps only its mode, measured when it is applied. `None` when it
/// names no white.
pub fn from_lightroom(
    white_balance: Option<&str>,
    temperature: Option<f64>,
    tint: Option<f64>,
) -> Option<Map<String, Value>> {
    let mode = match white_balance {
        Some(name) => LIGHTROOM_MODES
            .iter()
            .find(|(lightroom, _)| *lightroom == name)
            .map_or(CUSTOM, |(_, mode)| *mode),
        None if temperature.is_some() => CUSTOM,
        None => return None,
    };
    if mode == AS_SHOT {
        return Some(as_shot_keys());
    }
    Some(match temperature {
        Some(temperature) => kelvin_keys(
            mode,
            TemperatureTint {
                temperature,
                tint: tint.unwrap_or(0.0),
            },
        ),
        None if mode == AUTO => [
            (WhiteBalanceVersion::KEY.to_string(), 2.into()),
            (MODE_KEY.to_string(), AUTO.into()),
        ]
        .into_iter()
        .collect(),
        None => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Adobe's D65 colour matrix for the Canon EOS 5D Mark III (XYZ to camera, rows).
    const XYZ_TO_CAMERA: [[f32; 3]; 3] = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    const D65: [f64; 2] = [0.31271, 0.32902];

    /// The camera to sRGB matrix the decode builds from `XYZ_TO_CAMERA` (rawler's way).
    fn camera_to_srgb() -> [[f32; 3]; 3] {
        let srgb_to_xyz = DMat3::from_cols_array(&[
            0.4124564, 0.2126729, 0.0193339, 0.3575761, 0.7151522, 0.1191920, 0.1804375, 0.0721750,
            0.9503041,
        ]);
        let xyz_to_camera =
            DMat3::from_cols_array_2d(&XYZ_TO_CAMERA.map(|r| r.map(f64::from))).transpose();
        let srgb_to_camera = xyz_to_camera * srgb_to_xyz;
        let row_sums = srgb_to_camera * DVec3::ONE;
        let normalized = DMat3::from_diagonal(DVec3::ONE / row_sums) * srgb_to_camera;
        let m = normalized.inverse().transpose().to_cols_array_2d();
        m.map(|row| row.map(|v| v as f32))
    }

    /// Multipliers that balance the camera for `white`.
    fn multipliers_for(white: [f64; 2]) -> [f32; 3] {
        let xyz_to_camera =
            DMat3::from_cols_array_2d(&XYZ_TO_CAMERA.map(|r| r.map(f64::from))).transpose();
        let neutral = xyz_to_camera * xyz_from_xy(white);
        (neutral.y / neutral).as_vec3().to_array()
    }

    fn camera(white: [f64; 2]) -> CameraWhite {
        CameraWhite::new(XYZ_TO_CAMERA, camera_to_srgb(), multipliers_for(white)).unwrap()
    }

    #[test]
    fn standard_illuminants_read_their_known_temperatures() {
        for (xy, kelvin) in [
            (D65, 6504.0),
            ([0.34567, 0.35850], 5003.0),
            ([0.44757, 0.40745], 2856.0),
        ] {
            let white = temperature_tint_from_xy(xy).unwrap();
            assert!(
                (white.temperature - kelvin).abs() < 15.0,
                "{xy:?}: {white:?}, expected about {kelvin} K"
            );
            assert!(white.tint.abs() < 15.0, "{xy:?}: {white:?}");
        }
    }

    #[test]
    fn whites_round_trip_through_chromaticity() {
        for temperature in [2000.0, 2850.0, 4000.0, 5500.0, 6500.0, 10000.0, 30000.0] {
            for tint in [-150.0, -40.0, 0.0, 40.0, 150.0] {
                let white = TemperatureTint { temperature, tint };
                let back = temperature_tint_from_xy(xy_from_temperature_tint(white)).unwrap();
                assert!(
                    (back.temperature - temperature).abs() / temperature < 1e-4,
                    "{white:?} came back as {back:?}"
                );
                assert!(
                    (back.tint - tint).abs() < 0.01,
                    "{white:?} came back as {back:?}"
                );
            }
        }
    }

    #[test]
    fn green_lights_have_positive_tint() {
        let white = TemperatureTint {
            temperature: 5000.0,
            tint: 0.0,
        };
        let [x, y] = xy_from_temperature_tint(white);
        let greener = temperature_tint_from_xy([x, y + 0.01]).unwrap();
        assert!(greener.tint > 0.0, "{greener:?}");
    }

    #[test]
    fn as_shot_reads_the_white_the_camera_balanced_for() {
        let white = camera(D65).as_shot().unwrap();
        assert!((white.temperature - 6504.0).abs() < 15.0, "{white:?}");
        assert!(white.tint.abs() < 15.0, "{white:?}");
    }

    #[test]
    fn the_as_shot_white_needs_no_correction() {
        let camera = camera([0.44757, 0.40745]);
        let correction = camera.correction(camera.as_shot().unwrap()).unwrap();
        assert!(
            correction.abs_diff_eq(Mat3::IDENTITY, 1e-4),
            "{correction:?}"
        );
    }

    #[test]
    fn a_white_lit_by_the_target_renders_neutral() {
        // Balanced for daylight, the photo is corrected to tungsten: a grey card lit by
        // tungsten, which renders orange today, must come out neutral.
        let camera = camera(D65);
        let tungsten = TemperatureTint {
            temperature: 2850.0,
            tint: 0.0,
        };
        let card = camera.xyz_to_camera * xyz_from_xy(xy_from_temperature_tint(tungsten));
        let rendered = camera.camera_to_srgb * (card / camera.as_shot_neutral);
        assert!(
            rendered.x > rendered.z * 1.5,
            "not orange today: {rendered:?}"
        );
        let corrected = camera.correction(tungsten).unwrap() * rendered.as_vec3();
        assert!(
            (corrected.x - corrected.y).abs() < 1e-3 && (corrected.z - corrected.y).abs() < 1e-3,
            "{corrected:?}"
        );
    }

    #[test]
    fn rejects_unusable_input() {
        assert!(CameraWhite::new(XYZ_TO_CAMERA, camera_to_srgb(), [2.0, 1.0, f32::NAN]).is_none());
        assert!(CameraWhite::new([[0.0; 3]; 3], camera_to_srgb(), [2.0, 1.0, 1.5]).is_none());
    }

    const TUNGSTEN: TemperatureTint = TemperatureTint {
        temperature: 2850.0,
        tint: 0.0,
    };

    /// The render structs of `edit` for the photo at `path` (its camera remembered first; each
    /// test uses its own path, as the record is shared).
    fn rendered(edit: Value, is_raw: bool, path: &str) -> AllAdjustments {
        remember(path, Some(camera(D65)));
        crate::image_processing::get_adjustments_for_file(&edit, is_raw, None, path)
    }

    fn kelvin_edit(mode: &str) -> Value {
        serde_json::json!({
            WhiteBalanceVersion::KEY: 2,
            MODE_KEY: mode,
            TEMPERATURE_KEY: TUNGSTEN.temperature,
            TINT_KEY: TUNGSTEN.tint,
            "temperature": 30,
            "tint": -10,
        })
    }

    #[test]
    fn version_1_edits_keep_the_relative_sliders() {
        let edit = serde_json::json!({ "temperature": 30, "tint": -10 });
        let global = rendered(edit, true, "/photos/v1.cr3").global;
        assert!(global.temperature > 0.0 && global.tint < 0.0, "{global:?}");
        assert_eq!(global.white_balance_on, 0);
    }

    #[test]
    fn a_kelvin_white_replaces_the_relative_sliders() {
        let global = rendered(kelvin_edit("custom"), true, "/photos/custom.cr3").global;
        assert_eq!((global.temperature, global.tint), (0.0, 0.0));
        assert_eq!(global.white_balance_on, 1);
        let expected = mat3_to_gpu_mat3(camera(D65).correction(TUNGSTEN).unwrap());
        assert_eq!(
            bytemuck::bytes_of(&global.white_balance_matrix),
            bytemuck::bytes_of(&expected)
        );
    }

    #[test]
    fn as_shot_renders_the_camera_white() {
        let global = rendered(kelvin_edit(AS_SHOT), true, "/photos/as-shot.cr3").global;
        assert_eq!((global.temperature, global.tint), (0.0, 0.0));
        assert_eq!(global.white_balance_on, 0);
    }

    #[test]
    fn virtual_copies_use_their_source_camera() {
        remember("/photos/copy.cr3", Some(camera(D65)));
        let edit = kelvin_edit("custom");
        let global = crate::image_processing::get_adjustments_for_file(
            &edit,
            true,
            None,
            "/photos/copy.cr3?vc=1a2b",
        )
        .global;
        assert_eq!(global.white_balance_on, 1);
    }

    #[test]
    fn non_raws_keep_the_relative_sliders() {
        let global = rendered(kelvin_edit("custom"), false, "/photos/still.jpg").global;
        assert!(global.temperature > 0.0, "{global:?}");
        assert_eq!(global.white_balance_on, 0);
    }

    #[test]
    fn the_section_eye_switches_the_kelvin_white_off() {
        let mut edit = kelvin_edit("custom");
        edit["sectionVisibility"] = serde_json::json!({ GROUP: false });
        assert!(!is_kelvin_edit(&edit));
        let global = rendered(edit, true, "/photos/eye.cr3").global;
        assert_eq!(global.white_balance_on, 0);
    }

    /// `edit` with an Orbit Blend Pad whose only tool drives `param`, the puck off centre.
    fn with_pad(mut edit: Value, param: &str) -> Value {
        edit["blendPad"] = serde_json::json!({
            "version": 1,
            "enabled": true,
            "shape": "circle",
            "amount": 1,
            "puck": { "x": 0.3, "y": -0.4 },
            "anchors": [{ "id": param, "param": param, "t": 0.25, "target": 40 }],
        });
        edit
    }

    #[test]
    fn the_pad_shifts_a_kelvin_white_from_as_shot() {
        let edit = with_pad(kelvin_edit(AS_SHOT), "temperature");
        let offset = crate::blend_pad::Offsets::from_adjustments(&edit).offset("temperature");
        assert_ne!(offset, 0.0);
        let global = rendered(edit, true, "/photos/pad.cr3").global;
        assert_eq!((global.temperature, global.tint), (0.0, 0.0));
        assert_eq!(global.white_balance_on, 1);
        let camera = camera(D65);
        let white = shifted_by_pad(
            camera.as_shot().unwrap(),
            TemperatureTint {
                temperature: offset,
                tint: 0.0,
            },
        );
        let expected = mat3_to_gpu_mat3(camera.correction(white).unwrap());
        assert_eq!(
            bytemuck::bytes_of(&global.white_balance_matrix),
            bytemuck::bytes_of(&expected)
        );
    }

    #[test]
    fn the_pad_moves_a_kelvin_white_as_strongly_as_the_relative_sliders() {
        let camera = CameraWhite::srgb();
        let daylight = temperature_tint_from_xy(D65).unwrap();
        for (temperature, tint) in [(20.0, 0.0), (-20.0, 0.0), (0.0, 30.0), (0.0, -30.0)] {
            let offsets = TemperatureTint { temperature, tint };
            // Each slider's strength along its own axis: red against blue for Temperature,
            // magenta against green for Tint.
            let strength = |gains: DVec3| {
                if temperature != 0.0 {
                    (gains.x / gains.z).ln()
                } else {
                    ((gains.x * gains.z).sqrt() / gains.y).ln()
                }
            };
            let kelvin = camera
                .correction(shifted_by_pad(daylight, offsets))
                .unwrap()
                .as_dmat3()
                * DVec3::ONE;
            let relative = apply_relative(DVec3::ONE, offsets);
            let ratio = strength(kelvin) / strength(relative);
            assert!(
                (ratio - 1.0).abs() < 0.05,
                "{offsets:?}: {kelvin:?} against {relative:?}"
            );
        }
    }

    #[test]
    fn upgrading_finds_the_white_the_relative_sliders_balanced_for() {
        let camera = camera(D65);
        let old = serde_json::json!({ "temperature": 30, "tint": -10, "exposure": 0.5 });
        let keys = upgrade_to_kelvin(&old, &camera).unwrap();
        assert_eq!(keys[WhiteBalanceVersion::KEY], 2);
        assert_eq!(keys[MODE_KEY], CUSTOM);
        assert_eq!(
            (keys["temperature"].clone(), keys["tint"].clone()),
            (0.into(), 0.into())
        );
        // The colour the sliders turned grey comes out grey with the new white.
        let white = TemperatureTint {
            temperature: keys[TEMPERATURE_KEY].as_f64().unwrap(),
            tint: keys[TINT_KEY].as_f64().unwrap(),
        };
        let gains = relative_gains(TemperatureTint {
            temperature: 30.0,
            tint: -10.0,
        });
        let grey = camera.correction(white).unwrap().as_dmat3() * (DVec3::ONE / gains);
        let spread = grey.max_element() / grey.min_element() - 1.0;
        assert!(spread < 0.01, "{white:?} renders {grey:?}");
        // Warmer sliders than the camera's daylight mean a white above it.
        assert!(
            white.temperature > camera.as_shot().unwrap().temperature,
            "{white:?}"
        );
    }

    #[test]
    fn only_relative_whites_upgrade() {
        let camera = camera(D65);
        assert!(upgrade_to_kelvin(&serde_json::json!({ "exposure": 1 }), &camera).is_none());
        assert!(upgrade_to_kelvin(&kelvin_edit("custom"), &camera).is_none());
        assert!(has_relative_white(&serde_json::json!({ "tint": 5 })));
    }

    #[test]
    fn a_hidden_section_ignores_the_pad() {
        let mut edit = with_pad(kelvin_edit(AS_SHOT), "tint");
        edit["sectionVisibility"] = serde_json::json!({ GROUP: false });
        let global = rendered(edit, true, "/photos/pad-eye.cr3").global;
        assert_eq!(global.white_balance_on, 0);
    }

    #[test]
    fn a_photo_decoded_without_a_matrix_keeps_its_sliders() {
        let path = "/photos/no-matrix.cr3";
        remember(path, Some(camera(D65)));
        remember(path, None);
        let edit = kelvin_edit("custom");
        let global =
            crate::image_processing::get_adjustments_for_file(&edit, true, None, path).global;
        assert!(global.temperature > 0.0, "{global:?}");
        assert_eq!(global.white_balance_on, 0);
    }

    /// A photo to fit a white balance to: its edit, and whether its white can be in Kelvin.
    type Photo = (Value, bool);

    fn new_raw() -> Photo {
        (serde_json::json!({}), true)
    }

    fn old_raw() -> Photo {
        (serde_json::json!({ "temperature": 20 }), true)
    }

    fn jpeg() -> Photo {
        (serde_json::json!({ "temperature": 15 }), false)
    }

    /// `payload` fitted to `photo`, Auto measuring `auto`.
    fn fitted(payload: Value, (edit, kelvin): Photo, auto: Option<FoundWhite>) -> Value {
        let Value::Object(mut payload) = payload else {
            panic!("payload must be an object")
        };
        fit_to_photo(
            &mut payload,
            FitTarget {
                edit: &edit,
                kelvin,
            },
            || auto,
        );
        Value::Object(payload)
    }

    #[test]
    fn a_kelvin_white_applies_to_raws_only() {
        let payload = kelvin_edit("daylight");
        let raw = fitted(payload.clone(), new_raw(), None);
        assert_eq!(raw[MODE_KEY], "daylight");
        assert_eq!(raw[TEMPERATURE_KEY], TUNGSTEN.temperature);
        assert_eq!(raw[WhiteBalanceVersion::KEY], 2);
        // An old relative RAW edit takes it too, and switches to Kelvin.
        let old = fitted(payload.clone(), old_raw(), None);
        assert_eq!(old[WhiteBalanceVersion::KEY], 2);
        assert_eq!(fitted(payload, jpeg(), None), serde_json::json!({}));
    }

    #[test]
    fn relative_sliders_apply_to_relative_photos_only() {
        let payload = serde_json::json!({ "temperature": 30, "tint": -10, "exposure": 1 });
        assert_eq!(
            fitted(payload.clone(), jpeg(), None),
            serde_json::json!({ "temperature": 30, "tint": -10, MODE_KEY: CUSTOM, "exposure": 1 })
        );
        assert_eq!(fitted(payload.clone(), old_raw(), None)["temperature"], 30);
        // A RAW in Kelvin keeps its white; the rest of the payload stays.
        let kept = serde_json::json!({ "exposure": 1 });
        assert_eq!(fitted(payload.clone(), new_raw(), None), kept);
        let kelvin_raw = (kelvin_edit("custom"), true);
        assert_eq!(fitted(payload, kelvin_raw, None), kept);
    }

    #[test]
    fn as_shot_applies_to_every_photo() {
        let expected = serde_json::json!({ "temperature": 0, "tint": 0, MODE_KEY: AS_SHOT });
        for payload in [
            kelvin_edit(AS_SHOT),
            serde_json::json!({ "temperature": 0, "tint": 0 }),
        ] {
            for photo in [new_raw(), old_raw(), jpeg()] {
                assert_eq!(fitted(payload.clone(), photo, None), expected);
            }
        }
    }

    #[test]
    fn auto_is_measured_for_each_photo() {
        let measured = TemperatureTint {
            temperature: 4321.4,
            tint: 7.6,
        };
        let raw = fitted(
            kelvin_edit(AUTO),
            new_raw(),
            Some(FoundWhite::Kelvin(measured)),
        );
        assert_eq!(raw[MODE_KEY], AUTO);
        assert_eq!(raw[TEMPERATURE_KEY], 4321.0);
        assert_eq!(raw[TINT_KEY], 8.0);
        // A JPEG's Auto from a RAW's preset: its own, in relative sliders.
        let sliders = TemperatureTint {
            temperature: -12.3,
            tint: 4.0,
        };
        assert_eq!(
            fitted(
                kelvin_edit(AUTO),
                jpeg(),
                Some(FoundWhite::Relative(sliders))
            ),
            serde_json::json!({ "temperature": -12.0, "tint": 4.0, MODE_KEY: AUTO })
        );
        // Nothing to judge by: the photo keeps its white.
        assert_eq!(
            fitted(kelvin_edit(AUTO), jpeg(), None),
            serde_json::json!({})
        );
    }

    #[test]
    fn a_sync_change_is_fitted_with_its_complete_values() {
        let complete = kelvin_edit("custom");
        let changes = serde_json::json!({ TEMPERATURE_KEY: TUNGSTEN.temperature, "exposure": 1 });
        let settings = AppSettings::default();
        let (fitted, fitted_changes) = fit_change_to_path(
            &complete,
            Some(&changes),
            "/photos/still.jpg",
            &serde_json::json!({}),
            &settings,
        );
        assert_eq!(*fitted, serde_json::json!({}));
        assert_eq!(
            *fitted_changes.unwrap(),
            serde_json::json!({ "exposure": 1 })
        );

        let unrelated = serde_json::json!({ "exposure": 1 });
        let (borrowed, _) =
            fit_change_to_path(&unrelated, None, "/photos/a.cr3", &unrelated, &settings);
        assert!(matches!(borrowed, Cow::Borrowed(_)));
    }

    #[test]
    fn lightroom_whites_import_one_to_one() {
        let custom = from_lightroom(Some("Custom"), Some(5350.0), Some(-4.0)).unwrap();
        assert_eq!(
            Value::Object(custom),
            serde_json::json!({
                WhiteBalanceVersion::KEY: 2,
                MODE_KEY: CUSTOM,
                TEMPERATURE_KEY: 5350.0,
                TINT_KEY: -4.0,
            })
        );
        let shade = from_lightroom(Some("Shade"), Some(7500.0), Some(10.0)).unwrap();
        assert_eq!(shade[MODE_KEY], "shade");
        let unknown = from_lightroom(Some("Underwater"), Some(9000.0), None).unwrap();
        assert_eq!(unknown[MODE_KEY], CUSTOM);
        assert_eq!(
            from_lightroom(Some("As Shot"), Some(5200.0), Some(3.0)),
            Some(as_shot_keys())
        );
        let preset_auto = from_lightroom(Some("Auto"), None, None).unwrap();
        assert_eq!(preset_auto[MODE_KEY], AUTO);
        assert!(preset_auto.get(TEMPERATURE_KEY).is_none());
        assert_eq!(from_lightroom(None, None, Some(5.0)), None);
        // Out of Lightroom's ranges: clamped.
        let hot = from_lightroom(None, Some(80000.0), Some(300.0)).unwrap();
        assert_eq!(
            (hot[TEMPERATURE_KEY].as_f64(), hot[TINT_KEY].as_f64()),
            (Some(50000.0), Some(150.0))
        );
    }

    #[test]
    fn only_a_white_other_than_as_shot_is_an_edit() {
        use crate::image_processing::is_image_edited;
        let edited = |edit: Value| is_image_edited(&edit, true, None);
        assert!(edited(serde_json::json!({
            WhiteBalanceVersion::KEY: 2,
            MODE_KEY: "custom",
            TEMPERATURE_KEY: 2850.0,
            TINT_KEY: 0.0,
        })));
        assert!(!edited(serde_json::json!({
            WhiteBalanceVersion::KEY: 2,
            MODE_KEY: AS_SHOT,
            TEMPERATURE_KEY: 5200.0,
            TINT_KEY: 4.0,
        })));
        assert!(!edited(serde_json::json!({ WhiteBalanceVersion::KEY: 2 })));
    }

    /// How a grey card lit by `white` renders today (balanced for the camera's as-shot white).
    fn rendered_grey(camera: &CameraWhite, white: TemperatureTint) -> DVec3 {
        let card = camera.xyz_to_camera * xyz_from_xy(xy_from_temperature_tint(white));
        camera.camera_to_srgb * (card / camera.as_shot_neutral)
    }

    fn assert_close_white(
        found: TemperatureTint,
        expected: TemperatureTint,
        kelvin: f64,
        tint: f64,
    ) {
        assert!(
            (found.temperature - expected.temperature).abs() < kelvin
                && (found.tint - expected.tint).abs() < tint,
            "{found:?}, expected about {expected:?}"
        );
    }

    #[test]
    fn the_eyedropper_finds_the_light_of_a_grey_card() {
        let camera = camera(D65);
        let grey = rendered_grey(&camera, TUNGSTEN);
        let found = camera.white_of((grey * 0.3).to_array()).unwrap();
        assert_close_white(found, TUNGSTEN, 1.0, 0.1);
    }

    #[test]
    fn probe_colours_average_their_ratios_and_skip_black() {
        let probe = image::RgbaImage::from_fn(2, 2, |x, _| match x {
            0 => image::Rgba([255, 128, 64, 255]),
            _ => image::Rgba([0, 0, 0, 0]),
        });
        let [r, g, b] = mean_probe_colour(&probe).unwrap();
        assert!(
            (r - 1.0).abs() < 1e-9
                && (g - 128.0 / 255.0).abs() < 1e-9
                && (b - 64.0 / 255.0).abs() < 1e-9
        );
        assert!(mean_probe_colour(&image::RgbaImage::new(2, 2)).is_none());
    }

    #[test]
    fn auto_finds_the_light_despite_a_large_coloured_area() {
        // Under tungsten, balanced for daylight: greys of several tones, and a red wall over
        // two fifths of the frame that would pull a plain grey world.
        let camera = camera(D65);
        let grey = rendered_grey(&camera, TUNGSTEN);
        let grey = grey / grey.max_element() * 0.6;
        let red = grey * DVec3::new(1.0, 0.35, 0.25);
        let image =
            image::DynamicImage::ImageRgb32F(image::Rgb32FImage::from_fn(100, 100, |x, y| {
                let colour = if x < 40 {
                    red
                } else {
                    grey * (0.2 + 0.8 * f64::from(y) / 100.0)
                };
                image::Rgb(colour.as_vec3().to_array())
            }));
        let found = camera.estimate_auto(&image, false).unwrap();
        assert_close_white(found, TUNGSTEN, 30.0, 2.0);
    }

    #[test]
    fn auto_needs_well_exposed_pixels() {
        let black = image::DynamicImage::ImageRgb32F(image::Rgb32FImage::new(8, 8));
        assert!(camera(D65).estimate_auto(&black, false).is_none());
    }

    #[test]
    fn auto_reads_srgb_encoded_photos() {
        let camera = CameraWhite::srgb();
        let grey = rendered_grey(&camera, TUNGSTEN);
        let grey = grey / grey.max_element() * 0.6;
        let encode = |linear: f64| {
            let linear = linear as f32;
            match linear <= 0.003_130_8 {
                true => linear * 12.92,
                false => 1.055 * linear.powf(1.0 / 2.4) - 0.055,
            }
        };
        let image =
            image::DynamicImage::ImageRgb32F(image::Rgb32FImage::from_fn(16, 16, |_, y| {
                image::Rgb((grey * (0.3 + 0.04 * f64::from(y))).to_array().map(encode))
            }));
        assert_close_white(
            camera.estimate_auto(&image, true).unwrap(),
            TUNGSTEN,
            30.0,
            2.0,
        );
    }

    /// `apply_white_balance` in `shader.wgsl` with the sliders' values.
    fn apply_relative(colour: DVec3, sliders: TemperatureTint) -> DVec3 {
        colour * relative_gains(sliders)
    }

    #[test]
    fn relative_sliders_neutralise_the_light() {
        let light = TemperatureTint {
            temperature: 3800.0,
            tint: 15.0,
        };
        let grey = rendered_grey(&CameraWhite::srgb(), light);
        let sliders = relative_sliders(light).unwrap();
        assert!(
            sliders.temperature < 0.0 && sliders.temperature > -100.0,
            "{sliders:?}"
        );
        let corrected = apply_relative(grey, sliders);
        assert!(
            (corrected.x - corrected.y).abs() < 1e-9 && (corrected.z - corrected.y).abs() < 1e-9,
            "{corrected:?}"
        );
    }

    #[test]
    fn a_daylight_jpeg_needs_no_relative_change() {
        let d65 = temperature_tint_from_xy(D65).unwrap();
        let sliders = relative_sliders(d65).unwrap();
        assert!(
            sliders.temperature.abs() < 0.5 && sliders.tint.abs() < 0.5,
            "{sliders:?}"
        );
    }
}
