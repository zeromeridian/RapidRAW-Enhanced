//! The `tirRecipe` layer: `look()` from the owner's `tir_cube_from_recipe.py`
//! (docs/ASSUMPTIONS.md, V-7), step for step, without the final `amount` mix
//! (that is the layer's opacity). Every step clamps to 0–1, as the script
//! does, so the output is always in range.

use crate::color::{Rgb, clamp01, luma709};
use crate::curve::MonotoneCurve;
use project::layer::TirRecipeParams;

#[derive(Debug, Clone)]
pub struct TirRecipe {
    gain: Rgb,
    ev: f64,
    contrast: f64,
    lift: Rgb,
    inv_gamma: Rgb,
    wheel_gain: Rgb,
    sat: f64,
    split: Option<Split>,
    mono: Option<Rgb>,
    luma: MonotoneCurve,
    channel: [MonotoneCurve; 3],
}

#[derive(Debug, Clone)]
struct Split {
    shadow: Rgb,
    highlight: Rgb,
    pivot: f64,
}

/// The script's `to_lin`: no special case for negatives.
fn to_lin(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// The script's `to_srgb`: negatives become 0.
fn to_srgb(v: f64) -> f64 {
    let v = v.max(0.0);
    if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// Python's `colorsys.hsv_to_rgb(h, 1, 1)`.
fn hue_to_rgb(h: f64) -> Rgb {
    let i = (h * 6.0).trunc();
    let f = h * 6.0 - i;
    let (q, t) = (1.0 - f, f);
    match (i as i64).rem_euclid(6) {
        0 => [1.0, t, 0.0],
        1 => [q, 1.0, 0.0],
        2 => [0.0, 1.0, t],
        3 => [0.0, q, 1.0],
        4 => [t, 0.0, 1.0],
        _ => [1.0, 0.0, q],
    }
}

/// The script's `tint()`: zero-mean-ish RGB offsets for a split-tone hue.
fn tint(hue: f64, strength: f64) -> Rgb {
    let s = strength / 100.0 * 0.25;
    hue_to_rgb(hue.rem_euclid(360.0) / 360.0).map(|c| (c - 0.5) * 2.0 * s)
}

fn finite(p: &TirRecipeParams) -> bool {
    let st = &p.split_tone;
    let scalars = [
        p.exposure,
        p.contrast,
        p.saturation,
        st.shadow_hue,
        st.shadow_strength,
        st.highlight_hue,
        st.highlight_strength,
        st.balance,
    ];
    let triples = [p.gain, p.lift, p.gamma, p.wheel_gain, p.monochrome.mix];
    scalars
        .iter()
        .chain(triples.iter().flatten())
        .all(|v| v.is_finite())
}

impl TirRecipe {
    pub fn new(p: &TirRecipeParams) -> Result<Self, String> {
        if !finite(p) {
            return Err("every recipe value must be a finite number".into());
        }
        let curve = |name: &str, pts: &[[f64; 2]]| {
            MonotoneCurve::new(pts).map_err(|e| format!("curves.{name}: {e}"))
        };
        let st = &p.split_tone;
        let split = (st.shadow_strength != 0.0 || st.highlight_strength != 0.0).then(|| Split {
            shadow: tint(st.shadow_hue, st.shadow_strength),
            highlight: tint(st.highlight_hue, st.highlight_strength),
            pivot: 0.5 + st.balance / 200.0,
        });
        let mono = p.monochrome.enabled.then(|| {
            let mix = p.monochrome.mix;
            let total = mix.iter().sum::<f64>();
            let total = if total == 0.0 { 1.0 } else { total };
            mix.map(|w| w / total)
        });
        Ok(Self {
            gain: p.gain,
            ev: 2f64.powf(p.exposure),
            contrast: p.contrast / 100.0,
            lift: p.lift,
            inv_gamma: p.gamma.map(|g| 1.0 / g.max(0.01)),
            wheel_gain: p.wheel_gain,
            sat: 1.0 + p.saturation / 100.0,
            split,
            mono,
            luma: curve("luma", &p.curves.luma)?,
            channel: [
                curve("red", &p.curves.red)?,
                curve("green", &p.curves.green)?,
                curve("blue", &p.curves.blue)?,
            ],
        })
    }

    pub fn eval(&self, rgb: Rgb) -> Rgb {
        // 1–2. Gain and exposure in linear light.
        let mut c = [0.0; 3];
        for i in 0..3 {
            // At unit gain the script's linear round trip is skipped: it
            // changes values by at most 3e-8 (ASSUMPTIONS, "Deliberate
            // differences") and costs a third of a preview bake.
            let f = self.gain[i] * self.ev;
            c[i] = if f == 1.0 {
                clamp01(rgb[i])
            } else {
                clamp01(to_srgb(to_lin(rgb[i]) * f))
            };
        }
        // 3. Contrast S-curve around 0.5.
        let k = self.contrast;
        if k != 0.0 {
            c = c.map(|v| clamp01(v + k * (v - 0.5) * (1.0 - (2.0 * v - 1.0).abs())));
        }
        // 4. Lift / gamma / gain wheels.
        for (i, v) in c.iter_mut().enumerate() {
            let lifted = clamp01(*v + self.lift[i] * (1.0 - *v));
            // pow(x, 1) is x exactly; skipping it keeps exports unchanged.
            let g = self.inv_gamma[i];
            let curved = if g == 1.0 { lifted } else { lifted.powf(g) };
            *v = clamp01(self.wheel_gain[i] * curved);
        }
        // 5. Saturation around Rec.709 luma.
        let y = luma709(c);
        c = c.map(|v| clamp01(y + (v - y) * self.sat));
        // 6. Split tone, weighted by the luma from before saturation.
        if let Some(s) = &self.split {
            let ws = clamp01((s.pivot - y) / s.pivot.max(1e-6));
            let wh = clamp01((y - s.pivot) / (1.0 - s.pivot).max(1e-6));
            for (i, v) in c.iter_mut().enumerate() {
                *v = clamp01(*v + ws * s.shadow[i] + wh * s.highlight[i]);
            }
        }
        // 7. Monochrome mix.
        if let Some(w) = self.mono {
            let g = clamp01(c[0] * w[0] + c[1] * w[1] + c[2] * w[2]);
            c = [g; 3];
        }
        // 8. Curves: luma (applied per channel), then each channel's own.
        c = c.map(|v| self.luma.eval(v));
        for (v, curve) in c.iter_mut().zip(&self.channel) {
            *v = curve.eval(*v);
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_recipe_is_identity() {
        let t = TirRecipe::new(&TirRecipeParams::default()).unwrap();
        for i in 0..=16 {
            for j in 0..=16 {
                let c = [i as f64 / 16.0, j as f64 / 16.0, 0.3];
                let out = t.eval(c);
                for k in 0..3 {
                    assert!((out[k] - c[k]).abs() < 1e-12, "{c:?} -> {out:?}");
                }
            }
        }
    }

    #[test]
    fn hue_to_rgb_matches_colorsys() {
        // colorsys.hsv_to_rgb(h, 1, 1) for a few hues.
        let cases = [
            (0.0, [1.0, 0.0, 0.0]),
            (40.0 / 360.0, [1.0, 2.0 / 3.0, 0.0]),
            (220.0 / 360.0, [0.0, 1.0 / 3.0, 1.0]),
            (300.0 / 360.0, [1.0, 0.0, 1.0]),
        ];
        for (h, want) in cases {
            let got = hue_to_rgb(h);
            for k in 0..3 {
                assert!((got[k] - want[k]).abs() < 1e-12, "{h}: {got:?}");
            }
        }
    }

    #[test]
    fn rejects_non_finite_and_bad_curves() {
        let p = TirRecipeParams {
            exposure: f64::INFINITY,
            ..Default::default()
        };
        assert!(TirRecipe::new(&p).is_err());
        let mut p = TirRecipeParams::default();
        p.curves.red = vec![[0.0, 0.0]];
        assert!(TirRecipe::new(&p).unwrap_err().contains("curves.red"));
    }
}
