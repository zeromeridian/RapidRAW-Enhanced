//! What the matcher measures on one image (docs/PLAN.md, "Reference
//! matching"), all in OKLab / OKLCh:
//!
//! 1. Zone tints: mean a, b in shadows, midtones and highlights. Zones come
//!    from each pixel's lightness *rank* in its own image, with the grade
//!    wheels' masks, so a dark and a bright frame compare like with like
//!    (the plan's "a/b at matched L quantiles"). Near-neutral pixels count
//!    10× (they show the grade, not the subject; the plan's 3× let the
//!    subject's colours pass for a tint, docs/ASSUMPTIONS.md V-10).
//! 2. Hue placement: chroma-weighted circular mean hue in each HSL band.
//! 3. Chroma per band: 75th-percentile chroma in each band.
//! 4. Chroma ceiling: 99th-percentile chroma over the frame.
//! 5. Tone: lightness at the 1st, 10th … 90th and 99th percentiles.
//!
//! Every weight is a smooth function of the colour (band weights and the
//! neutral weight are smoothsteps), so the measurements move smoothly as
//! the fitter changes a grade.

use engine::color::{Rgb, clamp01, lab_to_lch, smoothstep, srgb_to_oklab};
use engine::grade::{band_centres, band_weights, zone_weights};
use project::layer::HSL_BAND_COLOURS;
use rayon::prelude::*;

/// Pixels with any channel at or below / above these are clipped and left
/// out of the measurements.
pub const CLIP_LO: f64 = 0.005;
pub const CLIP_HI: f64 = 0.995;

/// Lightness percentiles measured for tone.
pub const TONE_Q: [f64; 11] = [0.01, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 0.99];

/// Neutral weighting for zone tints: 1 below the first chroma, falling to
/// `COLOURFUL` above the second.
const NEUTRAL_CHROMA: (f64, f64) = (0.03, 0.09);
const COLOURFUL: f64 = 0.1;
/// Hue placement and band chroma fade in over this chroma range (greys have
/// no reliable hue).
const HUE_CHROMA: (f64, f64) = (0.015, 0.04);
/// A reference band needs this share of the frame's (faded) pixels to be
/// measured. The fitter measures any band the graded source has at all,
/// so its measurements never switch on and off between steps.
pub const MIN_BAND_SHARE: f64 = 0.01;
const BAND_CHROMA_Q: f64 = 0.75;
const CEILING_Q: f64 = 0.99;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zone,
    Hue,
    Chroma,
    Ceiling,
    Tone,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Zone => "zone tint",
            Kind::Hue => "hue placement",
            Kind::Chroma => "chroma per band",
            Kind::Ceiling => "chroma ceiling",
            Kind::Tone => "tone",
        }
    }
}

/// One measured value: its key (stable, for the report) and kind.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: String,
    pub kind: Kind,
}

const ZONES: [&str; 3] = ["shadows", "midtones", "highlights"];
pub const ZONE_ENTRIES: usize = 6;
pub const LEN: usize = ZONE_ENTRIES + 8 + 8 + 1 + TONE_Q.len();

/// The order of the values in [`Measures`].
pub fn layout() -> Vec<Entry> {
    let mut out = Vec::with_capacity(LEN);
    let e = |key: String, kind| Entry { key, kind };
    for z in ZONES {
        out.push(e(format!("{z}.a"), Kind::Zone));
        out.push(e(format!("{z}.b"), Kind::Zone));
    }
    for (name, _) in HSL_BAND_COLOURS {
        out.push(e(format!("{name}.hue"), Kind::Hue));
    }
    for (name, _) in HSL_BAND_COLOURS {
        out.push(e(format!("{name}.chroma"), Kind::Chroma));
    }
    out.push(e("ceiling".into(), Kind::Ceiling));
    for q in TONE_Q {
        out.push(e(format!("L.p{}", (q * 100.0).round()), Kind::Tone));
    }
    out
}

/// Measurements in [`layout`] order; `None` where the image has too little
/// of something (a hue band it barely contains). Hues are degrees, 0..360.
pub type Measures = Vec<Option<f64>>;

/// Whether a pixel is unclipped (every channel strictly inside the limits).
pub fn usable(c: Rgb) -> bool {
    c.iter().all(|&v| v > CLIP_LO && v < CLIP_HI)
}

/// Soft edge of the clip weight, past each limit.
const CLIP_SOFT: f64 = 0.01;

/// How much a pixel counts: 0 when clipped, rising smoothly to 1 within
/// [`CLIP_SOFT`] of the limits. References and graded sources are weighted
/// the same way, and smoothly, so a grade that pushes pixels into clipping
/// changes the measurements gradually and exactly as it would a reference.
pub fn clip_weight(c: Rgb) -> f64 {
    c.iter()
        .map(|&v| {
            smoothstep(CLIP_LO, CLIP_LO + CLIP_SOFT, v)
                * (1.0 - smoothstep(CLIP_HI - CLIP_SOFT, CLIP_HI, v))
        })
        .product()
}

/// Weighted quantile of `(value, weight)` pairs sorted by value, all
/// weights > 0; interpolated between neighbours so it moves smoothly.
fn weighted_quantile_sorted(pairs: &[(f64, f64)], q: f64) -> Option<f64> {
    if pairs.is_empty() {
        return None;
    }
    let total: f64 = pairs.iter().map(|p| p.1).sum();
    let target = q * total;
    let mut acc = 0.0;
    for (i, &(v, w)) in pairs.iter().enumerate() {
        // Each value sits at the middle of its weight.
        let mid = acc + w / 2.0;
        if target <= mid {
            if i == 0 {
                return Some(v);
            }
            let (pv, pw) = pairs[i - 1];
            let pmid = acc - pw / 2.0;
            let t = (target - pmid) / (mid - pmid);
            return Some(pv + t * (v - pv));
        }
        acc += w;
    }
    Some(pairs[pairs.len() - 1].0)
}

/// Measures one image's pixels (display sRGB, 0–1; values outside are
/// clamped). Each pixel counts by its [`clip_weight`].
pub fn measure(pixels: &[Rgb]) -> Measures {
    measure_with(pixels, MIN_BAND_SHARE)
}

/// [`measure`] with a band's minimum share given.
pub fn measure_with(pixels: &[Rgb], min_band_share: f64) -> Measures {
    // [L, a, b, C, h, weight], clipped pixels left out.
    let mut px: Vec<[f64; 6]> = pixels
        .par_iter()
        .filter_map(|&c| {
            let c = c.map(clamp01);
            let w = clip_weight(c);
            (w > 0.0).then(|| {
                let lab = srgb_to_oklab(c);
                let lch = lab_to_lch(lab);
                [lab[0], lab[1], lab[2], lch[1], lch[2], w]
            })
        })
        .collect();
    if px.is_empty() {
        return vec![None; LEN];
    }
    // Sorted by lightness (ties by colour, so the order is deterministic).
    px.sort_by(|p, q| {
        p[0].total_cmp(&q[0])
            .then(p[1].total_cmp(&q[1]))
            .then(p[2].total_cmp(&q[2]))
    });
    let total: f64 = px.iter().map(|p| p[5]).sum();

    // Lightness rank of each pixel, 0..1, by weight.
    let mut rank = Vec::with_capacity(px.len());
    let mut acc = 0.0;
    for p in &px {
        rank.push((acc + p[5] / 2.0) / total);
        acc += p[5];
    }
    let mut out: Measures = Vec::with_capacity(LEN);

    // 1. Zone tints.
    let mut zone = [[0.0; 3]; 3]; // per zone: weight, Σa, Σb
    for (p, &r) in px.iter().zip(&rank) {
        let neutral =
            1.0 - (1.0 - COLOURFUL) * smoothstep(NEUTRAL_CHROMA.0, NEUTRAL_CHROMA.1, p[3]);
        let z = zone_weights(r, 0.0);
        for k in 0..3 {
            let w = z[k] * neutral * p[5];
            zone[k][0] += w;
            zone[k][1] += w * p[1];
            zone[k][2] += w * p[2];
        }
    }
    for z in zone {
        let ok = z[0] > 0.0;
        out.push(ok.then(|| z[1] / z[0]));
        out.push(ok.then(|| z[2] / z[0]));
    }

    // 2–3. Per band: hue placement and chroma.
    let centres = band_centres();
    let fade: Vec<f64> = px
        .iter()
        .map(|p| smoothstep(HUE_CHROMA.0, HUE_CHROMA.1, p[3]))
        .collect();
    let weights: Vec<[f64; 8]> = px
        .iter()
        .zip(&fade)
        .map(|(p, &f)| band_weights(&centres, p[4]).map(|w| w * f * p[5]))
        .collect();
    // Pixel indices by chroma, sorted once for every band's quantile.
    let mut by_chroma: Vec<usize> = (0..px.len()).collect();
    by_chroma.sort_by(|&i, &j| px[i][3].total_cmp(&px[j][3]).then(i.cmp(&j)));
    let mut hues = [None; 8];
    let mut chromas = [None; 8];
    for b in 0..8 {
        let share: f64 = weights.iter().map(|w| w[b]).sum::<f64>() / total;
        if share <= 0.0 || share < min_band_share {
            continue;
        }
        let (mut x, mut y) = (0.0, 0.0);
        for (p, w) in px.iter().zip(&weights) {
            let wc = w[b] * p[3];
            x += wc * p[1];
            y += wc * p[2];
        }
        hues[b] = Some(y.atan2(x).to_degrees().rem_euclid(360.0));
        let pairs: Vec<(f64, f64)> = by_chroma
            .iter()
            .filter(|&&i| weights[i][b] > 0.0)
            .map(|&i| (px[i][3], weights[i][b]))
            .collect();
        chromas[b] = weighted_quantile_sorted(&pairs, BAND_CHROMA_Q);
    }
    out.extend(hues);
    out.extend(chromas);

    // 4. Chroma ceiling.
    let c: Vec<(f64, f64)> = by_chroma.iter().map(|&i| (px[i][3], px[i][5])).collect();
    out.push(weighted_quantile_sorted(&c, CEILING_Q));

    // 5. Tone (px is sorted by lightness).
    let l: Vec<(f64, f64)> = px.iter().map(|p| (p[0], p[5])).collect();
    for q in TONE_Q {
        out.push(weighted_quantile_sorted(&l, q));
    }
    debug_assert_eq!(out.len(), LEN);
    out
}

/// Signed difference `a − b`, with hues wrapped to −180..180.
pub fn diff(kind: Kind, a: f64, b: f64) -> f64 {
    match kind {
        Kind::Hue => (a - b + 540.0).rem_euclid(360.0) - 180.0,
        _ => a - b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grey_ramp(n: usize) -> Vec<Rgb> {
        (0..n)
            .map(|i| [0.05 + 0.9 * i as f64 / (n - 1) as f64; 3])
            .collect()
    }

    #[test]
    fn layout_matches_measures() {
        assert_eq!(layout().len(), LEN);
        assert_eq!(measure(&grey_ramp(100)).len(), LEN);
    }

    #[test]
    fn greys_have_no_tint_and_no_bands() {
        let m = measure(&grey_ramp(500));
        for v in &m[..ZONE_ENTRIES] {
            assert!(v.unwrap().abs() < 1e-6, "{v:?}");
        }
        assert!(
            m[ZONE_ENTRIES..ZONE_ENTRIES + 16]
                .iter()
                .all(Option::is_none)
        );
        // Tone: the ramp's lightness, rising.
        let tone: Vec<f64> = m[LEN - TONE_Q.len()..].iter().map(|v| v.unwrap()).collect();
        assert!(tone.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn a_warm_cast_shows_in_every_zone() {
        let px: Vec<Rgb> = grey_ramp(500)
            .iter()
            .map(|c| [c[0] * 1.06, c[1], c[2] * 0.92])
            .collect();
        let m = measure(&px);
        for z in 0..3 {
            assert!(
                m[2 * z].unwrap() > 0.002 && m[2 * z + 1].unwrap() > 0.004,
                "{m:?}"
            );
        }
    }

    #[test]
    fn band_hue_and_chroma_follow_the_pixels() {
        // Pure-ish oranges at one hue and chroma.
        let px = vec![[0.85, 0.5, 0.25]; 200];
        let m = measure(&px);
        let lch = lab_to_lch(srgb_to_oklab(px[0]));
        let layout = layout();
        let orange = layout.iter().position(|e| e.key == "orange.hue").unwrap();
        assert!(diff(Kind::Hue, m[orange].unwrap(), lch[2]).abs() < 1e-9);
        let chroma = layout
            .iter()
            .position(|e| e.key == "orange.chroma")
            .unwrap();
        assert!((m[chroma].unwrap() - lch[1]).abs() < 1e-9);
        assert!((m[ZONE_ENTRIES + 16].unwrap() - lch[1]).abs() < 1e-9);
    }

    #[test]
    fn quantiles_interpolate() {
        let w = weighted_quantile_sorted(&[(0.0, 1.0), (1.0, 1.0)], 0.5).unwrap();
        assert!((w - 0.5).abs() < 1e-12);
        assert_eq!(weighted_quantile_sorted(&[], 0.5), None);
    }

    #[test]
    fn clipped_pixels_are_not_usable() {
        assert!(usable([0.5, 0.2, 0.9]));
        assert!(!usable([0.5, 0.004, 0.9]));
        assert!(!usable([1.0, 0.5, 0.5]));
        assert_eq!(clip_weight([1.0, 0.5, 0.5]), 0.0);
        assert_eq!(clip_weight([0.5, 0.2, 0.9]), 1.0);
        let edge = clip_weight([0.01, 0.5, 0.5]);
        assert!(edge > 0.0 && edge < 1.0);
    }
}
