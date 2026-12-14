//! The `grade` layer: Huebend's own controls (see `project::layer::
//! GradeParams`). Order and working spaces, as in the plan's colour model:
//!
//! 1. Calibration: 3×3 matrix in linear sRGB that keeps white white.
//! 2. Tone: contrast S-curve and curves on display sRGB, clamped to 0–1.
//! 3. HSL bands, saturation, then the zone wheels, in OKLab / OKLCh.
//!
//! Values outside a control's documented range are clamped to it. Stages
//! left at their defaults are skipped, so a default layer is an exact
//! identity. The output is not clamped (the chain clamps at the end).

use crate::color::{
    LUMA_709, Mat3, Rgb, clamp01, lab_to_lch, lch_to_lab, linear_to_srgb, mul, oklab_to_srgb,
    smoothstep, srgb_to_linear, srgb_to_oklab,
};
use crate::curve::MonotoneCurve;
use project::layer::{GradeParams, HSL_BAND_COLOURS, Primary, Wheel};

/// Calibration hue ±100 moves this much of the neighbouring primary in.
const CAL_HUE: f64 = 0.3;
/// Calibration saturation ±100 scales a primary's distance from grey by 1 ± this.
const CAL_SAT: f64 = 0.5;
/// HSL hue ±100 rotates by this many degrees.
const HSL_HUE_DEG: f64 = 30.0;
/// HSL lightness ±100 moves OKLab L by this much (on saturated colours).
const HSL_LIGHT: f64 = 0.15;
/// Below this OKLCh chroma, HSL lightness fades out (neutrals stay put).
const HSL_CHROMA_FADE: f64 = 0.1;
/// Wheel strength 100 adds this much OKLab chroma.
const WHEEL_CHROMA: f64 = 0.1;
/// Wheel lightness ±100 moves OKLab L by this much.
const WHEEL_LIGHT: f64 = 0.2;
/// Zone edges in OKLab L: shadows fade out over the first pair, highlights
/// fade in over the second; midtones are the rest.
const SHADOW_EDGES: (f64, f64) = (0.15, 0.55);
const HIGHLIGHT_EDGES: (f64, f64) = (0.45, 0.85);
/// Balance ±100 moves every zone edge by this much.
const BALANCE_SHIFT: f64 = 0.15;

#[derive(Debug, Clone)]
pub struct Grade {
    calibration: Option<Mat3>,
    tone: Option<Tone>,
    hsl: Option<HslBands>,
    chroma: f64,
    wheels: Option<Wheels>,
}

#[derive(Debug, Clone)]
struct Tone {
    contrast: f64,
    luma: MonotoneCurve,
    channel: [MonotoneCurve; 3],
}

#[derive(Debug, Clone)]
struct HslBands {
    /// OKLCh hue of each band centre, ascending.
    centres: [f64; 8],
    /// Per band: hue shift (degrees), chroma change (−1..1), lightness (L).
    shift: [[f64; 3]; 8],
}

#[derive(Debug, Clone)]
struct Wheels {
    /// Per zone (shadows, midtones, highlights): OKLab `[ΔL, Δa, Δb]`.
    offset: [Rgb; 3],
    shift: f64,
}

fn r100(v: f64) -> f64 {
    v.clamp(-100.0, 100.0) / 100.0
}

fn calibration_matrix(primaries: [&Primary; 3]) -> Option<Mat3> {
    if primaries
        .iter()
        .all(|p| p.hue == 0.0 && p.saturation == 0.0)
    {
        return None;
    }
    let mut cols = [[0.0; 3]; 3];
    for (i, p) in primaries.iter().enumerate() {
        let mut col = [0.0; 3];
        col[i] = 1.0;
        let h = r100(p.hue);
        // + turns toward the next primary (R→G→B→R), − toward the previous.
        let toward = if h >= 0.0 { (i + 1) % 3 } else { (i + 2) % 3 };
        col[toward] += h.abs() * CAL_HUE;
        let y = (0..3).map(|k| LUMA_709[k] * col[k]).sum::<f64>();
        let f = 1.0 + r100(p.saturation) * CAL_SAT;
        cols[i] = col.map(|v| y + (v - y) * f);
    }
    let mut m = [[0.0; 3]; 3];
    for (row, out) in m.iter_mut().enumerate() {
        for (col, c) in cols.iter().enumerate() {
            out[col] = c[row];
        }
        // Scale each row so (1, 1, 1) maps to itself.
        let sum: f64 = out.iter().sum();
        *out = out.map(|v| v / sum);
    }
    Some(m)
}

fn wheel_offset(w: &Wheel) -> Rgb {
    let strength = w.strength.clamp(0.0, 100.0) / 100.0 * WHEEL_CHROMA;
    let (s, c) = w.hue.rem_euclid(360.0).to_radians().sin_cos();
    [r100(w.lightness) * WHEEL_LIGHT, strength * c, strength * s]
}

/// Shadow, midtone and highlight weights for OKLab lightness `l`. Each is a
/// smoothstep and the three sum to 1.
pub fn zone_weights(l: f64, balance: f64) -> Rgb {
    let shift = r100(balance) * BALANCE_SHIFT;
    let ws = 1.0 - smoothstep(SHADOW_EDGES.0 + shift, SHADOW_EDGES.1 + shift, l);
    let wh = smoothstep(HIGHLIGHT_EDGES.0 + shift, HIGHLIGHT_EDGES.1 + shift, l);
    [ws, 1.0 - ws - wh, wh]
}

/// OKLCh hue of each HSL band centre, in `Hsl::bands` order (ascending).
pub fn band_centres() -> [f64; 8] {
    HSL_BAND_COLOURS.map(|(_, rgb)| lab_to_lch(srgb_to_oklab(rgb))[2])
}

/// Weights of the eight HSL bands for OKLCh hue `h`: the two neighbouring
/// centres share it by a smoothstep, so the weights sum to 1.
pub fn band_weights(centres: &[f64; 8], h: f64) -> [f64; 8] {
    let mut w = [0.0; 8];
    // Find the pair of centres around h, wrapping past 360.
    let i = (0..8).rev().find(|&i| centres[i] <= h).unwrap_or(7);
    let j = (i + 1) % 8;
    let span = (centres[j] - centres[i]).rem_euclid(360.0);
    let t = (h - centres[i]).rem_euclid(360.0) / span;
    let s = smoothstep(0.0, 1.0, t);
    w[i] = 1.0 - s;
    w[j] += s;
    w
}

fn all_finite(p: &GradeParams) -> bool {
    let cal = &p.calibration;
    let primaries = [&cal.red, &cal.green, &cal.blue];
    let bands = p.hsl.bands();
    let w = &p.wheels;
    let wheels = [&w.shadows, &w.midtones, &w.highlights];
    [p.contrast, p.saturation, w.balance]
        .into_iter()
        .chain(primaries.iter().flat_map(|q| [q.hue, q.saturation]))
        .chain(
            bands
                .iter()
                .flat_map(|b| [b.hue, b.saturation, b.lightness]),
        )
        .chain(wheels.iter().flat_map(|q| [q.hue, q.strength, q.lightness]))
        .all(f64::is_finite)
}

impl Grade {
    pub fn new(p: &GradeParams) -> Result<Self, String> {
        if !all_finite(p) {
            return Err("every grade value must be a finite number".into());
        }
        let cal = &p.calibration;
        let curve = |name: &str, pts: &[[f64; 2]]| {
            MonotoneCurve::new(pts).map_err(|e| format!("curves.{name}: {e}"))
        };
        let luma = curve("luma", &p.curves.luma)?;
        let channel = [
            curve("red", &p.curves.red)?,
            curve("green", &p.curves.green)?,
            curve("blue", &p.curves.blue)?,
        ];
        let tone =
            (p.contrast != 0.0 || !luma.is_identity() || channel.iter().any(|c| !c.is_identity()))
                .then(|| Tone {
                    contrast: r100(p.contrast),
                    luma,
                    channel,
                });

        let bands = p.hsl.bands();
        let hsl = bands
            .iter()
            .any(|b| b.hue != 0.0 || b.saturation != 0.0 || b.lightness != 0.0)
            .then(|| HslBands {
                centres: band_centres(),
                shift: bands.map(|b| {
                    [
                        r100(b.hue) * HSL_HUE_DEG,
                        r100(b.saturation),
                        r100(b.lightness) * HSL_LIGHT,
                    ]
                }),
            });

        let w = &p.wheels;
        let offset = [&w.shadows, &w.midtones, &w.highlights].map(wheel_offset);
        let wheels = (offset.iter().flatten().any(|&v| v != 0.0)).then_some(Wheels {
            offset,
            shift: w.balance,
        });

        Ok(Self {
            calibration: calibration_matrix([&cal.red, &cal.green, &cal.blue]),
            tone,
            hsl,
            chroma: 1.0 + r100(p.saturation),
            wheels,
        })
    }

    pub fn eval(&self, rgb: Rgb) -> Rgb {
        let mut c = rgb;
        if let Some(m) = &self.calibration {
            c = mul(m, c.map(srgb_to_linear)).map(linear_to_srgb);
        }
        if let Some(t) = &self.tone {
            let k = t.contrast;
            c = c.map(|v| {
                let v = clamp01(v);
                let v = clamp01(v + k * (v - 0.5) * (1.0 - (2.0 * v - 1.0).abs()));
                t.luma.eval(v)
            });
            for (v, curve) in c.iter_mut().zip(&t.channel) {
                *v = curve.eval(*v);
            }
        }
        if self.hsl.is_none() && self.chroma == 1.0 && self.wheels.is_none() {
            return c;
        }
        let mut lab = srgb_to_oklab(c);
        if let Some(h) = &self.hsl {
            let [l, ch, hue] = lab_to_lch(lab);
            let w = band_weights(&h.centres, hue);
            let mut d = [0.0; 3];
            for (wi, s) in w.iter().zip(&h.shift) {
                for k in 0..3 {
                    d[k] += wi * s[k];
                }
            }
            let fade = smoothstep(0.0, HSL_CHROMA_FADE, ch);
            lab = lch_to_lab([l + d[2] * fade, ch * (1.0 + d[1]), hue + d[0]]);
        }
        lab[1] *= self.chroma;
        lab[2] *= self.chroma;
        if let Some(wh) = &self.wheels {
            let z = zone_weights(lab[0], wh.shift);
            let mut d = [0.0; 3];
            for (zi, off) in z.iter().zip(&wh.offset) {
                for k in 0..3 {
                    d[k] += zi * off[k];
                }
            }
            for k in 0..3 {
                lab[k] += d[k];
            }
        }
        oklab_to_srgb(lab)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::luma709;
    use project::layer::HslBand;

    fn grade(p: GradeParams) -> Grade {
        Grade::new(&p).unwrap()
    }

    fn grid() -> impl Iterator<Item = Rgb> {
        (0..=8).flat_map(|r| {
            (0..=8).flat_map(move |g| {
                (0..=8).map(move |b| [r as f64 / 8.0, g as f64 / 8.0, b as f64 / 8.0])
            })
        })
    }

    #[test]
    fn default_grade_is_exact_identity() {
        let g = grade(GradeParams::default());
        for c in grid() {
            assert_eq!(g.eval(c), c);
        }
    }

    #[test]
    fn zone_weights_are_smooth_partition_of_unity() {
        for balance in [-100.0, -30.0, 0.0, 50.0, 100.0] {
            for i in 0..=200 {
                let w = zone_weights(i as f64 / 200.0, balance);
                assert!(
                    w.iter().all(|&v| (-1e-12..=1.0 + 1e-12).contains(&v)),
                    "{w:?}"
                );
                assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            }
            let w0 = zone_weights(0.0, balance);
            let w1 = zone_weights(1.0, balance);
            assert!(w0[0] > 0.99 && w1[2] > 0.99, "{balance}: {w0:?} {w1:?}");
        }
    }

    #[test]
    fn band_weights_sum_to_one_and_peak_at_centres() {
        let centres = HSL_BAND_COLOURS.map(|(_, rgb)| lab_to_lch(srgb_to_oklab(rgb))[2]);
        assert!(centres.windows(2).all(|w| w[0] < w[1]), "{centres:?}");
        for i in 0..720 {
            let w = band_weights(&centres, i as f64 / 2.0);
            assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            assert!(w.iter().all(|&v| v >= 0.0));
        }
        for (k, &c) in centres.iter().enumerate() {
            assert!((band_weights(&centres, c)[k] - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn calibration_keeps_neutrals_neutral() {
        let mut p = GradeParams::default();
        p.calibration.red = Primary {
            hue: 60.0,
            saturation: -40.0,
        };
        p.calibration.blue = Primary {
            hue: -100.0,
            saturation: 100.0,
        };
        let g = grade(p);
        for i in 0..=10 {
            let v = i as f64 / 10.0;
            let out = g.eval([v; 3]);
            assert!(out.iter().all(|o| (o - v).abs() < 1e-12), "{v}: {out:?}");
        }
        // Red hue + moves red toward green (more green in pure red).
        assert!(g.eval([1.0, 0.0, 0.0])[1] > 0.0);
    }

    #[test]
    fn saturation_scales_chroma_and_keeps_lightness() {
        let g = grade(GradeParams {
            saturation: -100.0,
            ..Default::default()
        });
        let c = [0.8, 0.4, 0.2];
        let out = g.eval(c);
        let lab_in = srgb_to_oklab(c);
        let lab_out = srgb_to_oklab(out);
        assert!((lab_in[0] - lab_out[0]).abs() < 1e-9);
        assert!(lab_out[1].hypot(lab_out[2]) < 1e-9);
    }

    #[test]
    fn hsl_band_moves_its_hue_and_leaves_neutrals() {
        let mut p = GradeParams::default();
        p.hsl.blue = HslBand {
            hue: 0.0,
            saturation: -100.0,
            lightness: 50.0,
        };
        let g = grade(p);
        let blue = g.eval([0.0, 0.0, 1.0]);
        assert!(lab_to_lch(srgb_to_oklab(blue))[1] < 1e-9, "{blue:?}");
        let red = g.eval([1.0, 0.0, 0.0]);
        assert!(
            red.iter()
                .zip([1.0, 0.0, 0.0])
                .all(|(a, b)| (a - b).abs() < 1e-9)
        );
        for v in [0.1, 0.5, 0.9] {
            let out = g.eval([v; 3]);
            assert!(out.iter().all(|o| (o - v).abs() < 1e-9), "{out:?}");
        }
    }

    #[test]
    fn wheels_tint_their_zone() {
        let mut p = GradeParams::default();
        // Warm (OKLCh ~60°) highlights.
        p.wheels.highlights = Wheel {
            hue: 60.0,
            strength: 50.0,
            lightness: 0.0,
        };
        let g = grade(p);
        let hi = g.eval([0.9; 3]);
        assert!(hi[0] > hi[2] + 0.02, "{hi:?}");
        let lo = g.eval([0.05; 3]);
        assert!((lo[0] - lo[2]).abs() < 1e-4, "{lo:?}");
    }

    #[test]
    fn wheel_lightness_keeps_grey_ramp_monotone() {
        for lightness in [-100.0, 100.0] {
            for zone in 0..3 {
                let mut p = GradeParams::default();
                let w = Wheel {
                    hue: 0.0,
                    strength: 0.0,
                    lightness,
                };
                match zone {
                    0 => p.wheels.shadows = w,
                    1 => p.wheels.midtones = w,
                    _ => p.wheels.highlights = w,
                }
                let g = grade(p);
                let mut prev = f64::NEG_INFINITY;
                for i in 0..=255 {
                    let y = luma709(g.eval([i as f64 / 255.0; 3]));
                    assert!(y >= prev - 1e-12, "zone {zone} {lightness}: dips at {i}");
                    prev = y;
                }
            }
        }
    }

    #[test]
    fn rejects_non_finite() {
        let mut p = GradeParams::default();
        p.wheels.balance = f64::NAN;
        assert!(Grade::new(&p).is_err());
    }
}
