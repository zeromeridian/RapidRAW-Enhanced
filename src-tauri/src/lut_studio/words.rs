//! Colour names for readouts in words ("near a dark muted orange"). Naming a colour is colour
//! maths, so it stays in the core. Adapted from Huebend's `src-tauri/src/words.rs` (`SOURCE.md`):
//! only `colour_name`, and it returns codes the UI words in its own language
//! (`lutStudio.colour.*`), with Huebend's cut-offs. Huebend's other readouts are worded in the UI.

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
