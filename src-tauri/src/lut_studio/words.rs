//! Colour names for readouts in words ("near a dark muted orange", "clear orange", "reddish
//! orange"). Naming a colour is colour maths, so it stays in the core. Adapted from Huebend's
//! `src-tauri/src/words.rs` (`SOURCE.md`): `colour_name`, `tint` and `band`, returning codes the UI
//! words in its own language (`lutStudio.colour.*`, `lutStudio.match.*`), with Huebend's
//! cut-offs. Huebend's other readouts are worded in the UI.

use engine::Rgb;
use engine::color::{lab_to_lch, srgb_to_oklab};
use project::layer::HSL_BAND_COLOURS;
use serde::Serialize;

/// A grey's lightness.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GreyTone {
    NearBlack,
    DarkGrey,
    MidGrey,
    LightGrey,
    NearWhite,
}

/// A coloured colour's lightness.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Lightness {
    Dark,
    Mid,
    Light,
}

/// A colour named: a grey by its lightness, else its HSL band's hue (`red` … `magenta`), how
/// light it is and whether it is muted.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ColourName {
    Grey {
        tone: GreyTone,
    },
    Hue {
        hue: &'static str,
        lightness: Lightness,
        muted: bool,
    },
}

/// The first value of `scale` whose limit `v` is below, else `last`.
fn grade<T: Copy>(v: f64, scale: &[(f64, T)], last: T) -> T {
    scale
        .iter()
        .find(|(limit, _)| v < *limit)
        .map_or(last, |&(_, w)| w)
}

fn hue_diff(a: f64, b: f64) -> f64 {
    (a - b + 540.0).rem_euclid(360.0) - 180.0
}

/// The HSL band nearest an OKLCh hue (degrees).
fn nearest_band(h: f64) -> usize {
    let centres = engine::grade::band_centres();
    (0..HSL_BAND_COLOURS.len())
        .min_by(|&a, &b| {
            hue_diff(h, centres[a])
                .abs()
                .total_cmp(&hue_diff(h, centres[b]).abs())
        })
        .unwrap_or(0)
}

/// An sRGB colour (0–1) named.
pub fn colour_name(rgb: Rgb) -> ColourName {
    let [l, c, h] = lab_to_lch(srgb_to_oklab(rgb));
    if c < 0.03 {
        let tone = grade(
            l,
            &[
                (0.25, GreyTone::NearBlack),
                (0.45, GreyTone::DarkGrey),
                (0.70, GreyTone::MidGrey),
                (0.90, GreyTone::LightGrey),
            ],
            GreyTone::NearWhite,
        );
        return ColourName::Grey { tone };
    }
    ColourName::Hue {
        hue: HSL_BAND_COLOURS[nearest_band(h)].0,
        lightness: grade(
            l,
            &[(0.40, Lightness::Dark), (0.80, Lightness::Mid)],
            Lightness::Light,
        ),
        muted: c < 0.07,
    }
}

pub fn colour_name8(rgb: [u8; 3]) -> ColourName {
    colour_name(rgb.map(|v| f64::from(v) / 255.0))
}

/// A zone tint as a wheel would set it: its strength (0–100, 100 = 0.1 OKLab chroma, rounded;
/// below 1 it is neutral) and the HSL band of its hue.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Tint {
    pub strength: f64,
    pub hue: &'static str,
}

/// A zone tint from its OKLab a, b; `None` when either is missing.
pub fn tint(a: Option<f64>, b: Option<f64>) -> Option<Tint> {
    let (a, b) = (a?, b?);
    // Wheel strength 100 is 0.1 OKLab chroma (engine grade::WHEEL_CHROMA).
    Some(Tint {
        strength: (a.hypot(b) / 0.1 * 100.0).round(),
        hue: HSL_BAND_COLOURS[nearest_band(b.atan2(a).to_degrees().rem_euclid(360.0))].0,
    })
}

/// A band's typical colour: its OKLCh hue (degrees, rounded), its colour (p75 chroma × 100,
/// rounded), and the band it leans towards, or `None` when it sits within a fifth of the way to
/// its neighbour ("true orange").
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BandColour {
    pub hue: f64,
    pub colour: f64,
    pub leaning: Option<&'static str>,
}

/// Band `index`'s hue and chroma; `None` when either is missing.
pub fn band(index: usize, hue: Option<f64>, chroma: Option<f64>) -> Option<BandColour> {
    let (h, c) = (hue?, chroma?);
    let centres = engine::grade::band_centres();
    let off = hue_diff(h, centres[index]);
    let next = (index + if off >= 0.0 { 1 } else { 7 }) % 8;
    let gap = hue_diff(centres[next], centres[index]).abs().max(1.0);
    Some(BandColour {
        hue: h.round().rem_euclid(360.0),
        colour: (c * 100.0).round(),
        leaning: (off.abs() >= 0.2 * gap).then_some(HSL_BAND_COLOURS[next].0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hue(hue: &'static str, lightness: Lightness, muted: bool) -> ColourName {
        ColourName::Hue {
            hue,
            lightness,
            muted,
        }
    }

    /// Huebend's `colour_names` test, as codes.
    #[test]
    fn colour_names() {
        let grey = |tone| ColourName::Grey { tone };
        assert_eq!(colour_name8([0, 0, 0]), grey(GreyTone::NearBlack));
        assert_eq!(colour_name8([128, 128, 128]), grey(GreyTone::MidGrey));
        assert_eq!(colour_name8([255, 255, 255]), grey(GreyTone::NearWhite));
        assert_eq!(
            colour_name8([220, 30, 30]),
            hue("red", Lightness::Mid, false)
        );
        assert_eq!(
            colour_name8([60, 10, 10]),
            hue("red", Lightness::Dark, false)
        );
        assert_eq!(
            colour_name8([40, 90, 220]),
            hue("blue", Lightness::Mid, false)
        );
        assert_eq!(
            colour_name8([150, 120, 100]),
            hue("orange", Lightness::Mid, true)
        );
    }

    #[test]
    fn tints_and_bands() {
        assert_eq!(tint(None, Some(0.0)), None);
        let centres = engine::grade::band_centres();
        // A tint of 0.018 OKLab chroma at the orange band's hue: strength 18, orange.
        let at = centres[1].to_radians();
        let warm = tint(Some(0.018 * at.cos()), Some(0.018 * at.sin())).unwrap();
        assert_eq!(warm.strength, 18.0);
        assert_eq!(warm.hue, "orange");
        assert_eq!(tint(Some(0.0004), Some(0.0)).unwrap().strength, 0.0);
        // At its centre a band is true; well past it, it leans towards its neighbour.
        let true_orange = band(1, Some(centres[1]), Some(0.04)).unwrap();
        assert_eq!(true_orange.leaning, None);
        assert_eq!(true_orange.colour, 4.0);
        let towards_red = band(1, Some((centres[1] + centres[0]) / 2.0), Some(0.04)).unwrap();
        assert_eq!(towards_red.leaning, Some("red"));
        assert_eq!(band(1, None, Some(0.04)), None);
    }

    #[test]
    fn serialises_as_tagged_codes() {
        assert_eq!(
            serde_json::to_value(colour_name8([150, 120, 100])).unwrap(),
            serde_json::json!({"kind": "hue", "hue": "orange", "lightness": "mid", "muted": true})
        );
        assert_eq!(
            serde_json::to_value(colour_name8([0, 0, 0])).unwrap(),
            serde_json::json!({"kind": "grey", "tone": "nearBlack"})
        );
    }
}
