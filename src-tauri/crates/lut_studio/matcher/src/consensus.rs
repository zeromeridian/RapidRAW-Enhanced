//! Multi-frame consensus: each measurement's median across the frames that
//! have it. A measurement the frames disagree on is "low confidence" and is
//! fitted at half weight; one that fewer than half the frames have is left
//! out.

use crate::measure::{Kind, Measures, diff, layout};

/// Spread (max − min across frames) above which a measurement is low
/// confidence, per kind: OKLab a/b, degrees, chroma, chroma, lightness.
pub fn spread_limit(kind: Kind) -> f64 {
    match kind {
        Kind::Zone => 0.015,
        Kind::Hue => 12.0,
        Kind::Chroma => 0.04,
        Kind::Ceiling => 0.05,
        Kind::Tone => 0.1,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub value: Option<f64>,
    pub low_confidence: bool,
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

pub fn consensus(frames: &[Measures]) -> Vec<Target> {
    consensus_min(frames, true)
}

/// The median over whichever frames have each measurement (the fitter's
/// view of the source: no measurement may switch off between steps).
pub fn consensus_any(frames: &[Measures]) -> Measures {
    consensus_min(frames, false)
        .into_iter()
        .map(|t| t.value)
        .collect()
}

fn consensus_min(frames: &[Measures], need_half: bool) -> Vec<Target> {
    layout()
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let vals: Vec<f64> = frames.iter().filter_map(|m| m[i]).collect();
            if vals.is_empty() || (need_half && vals.len() * 2 < frames.len()) {
                return Target {
                    value: None,
                    low_confidence: false,
                };
            }
            // Hues: work in differences from the first value, so the median
            // and spread don't break at 0/360.
            let base = vals[0];
            let rel: Vec<f64> = vals.iter().map(|&v| diff(e.kind, v, base)).collect();
            let lo = rel.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = rel.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let mut value = base + median(rel);
            if e.kind == Kind::Hue {
                value = value.rem_euclid(360.0);
            }
            Target {
                value: Some(value),
                low_confidence: hi - lo > spread_limit(e.kind),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::LEN;

    fn frame(v: f64) -> Measures {
        vec![Some(v); LEN]
    }

    #[test]
    fn median_of_agreeing_frames() {
        let t = consensus(&[frame(0.010), frame(0.012), frame(0.011)]);
        assert!(
            t.iter()
                .all(|t| (t.value.unwrap() - 0.011).abs() < 1e-12 && !t.low_confidence)
        );
    }

    #[test]
    fn disagreement_is_low_confidence() {
        let t = consensus(&[frame(0.0), frame(0.05), frame(0.01)]);
        assert!(t[0].low_confidence, "zone");
        assert_eq!(t[0].value, Some(0.01));
    }

    #[test]
    fn hue_median_wraps() {
        let hue = layout().iter().position(|e| e.kind == Kind::Hue).unwrap();
        let mut a = frame(0.0);
        let mut b = frame(0.0);
        let mut c = frame(0.0);
        a[hue] = Some(358.0);
        b[hue] = Some(2.0);
        c[hue] = Some(4.0);
        let t = consensus(&[a, b, c]);
        assert_eq!(t[hue].value, Some(2.0));
        assert!(!t[hue].low_confidence);
    }

    #[test]
    fn needs_half_the_frames() {
        let mut a = frame(0.1);
        let mut b = frame(0.1);
        a[0] = None;
        b[0] = None;
        let t = consensus(&[a, b, frame(0.1)]);
        assert_eq!(t[0].value, None);
        assert_eq!(t[1].value, Some(0.1));
    }
}
