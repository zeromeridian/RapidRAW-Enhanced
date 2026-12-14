//! Banding check (plan, "Testing and validation"): looks for spikes in the
//! second difference of what the look changes (output − input) along the
//! grey ramp and hue sweeps. (The change, not the output, so the corners of
//! the hue paths themselves don't count.)
//!
//! At a fine step `h`, a smooth mapping gives small second differences that
//! vary slowly from sample to sample; a kink (slope change `s`) gives one
//! sample of about `s h`, and a jump `j` gives `±j` on two samples: spikes
//! that stand out from their neighbours. A sample is a spike when its
//! second difference is above [`FLOOR`] and more than [`RATIO`] times the
//! median of the samples within [`WINDOW`] on either side. So a steep but
//! smooth curve (a strong lift near black, a narrow point edit) passes, and
//! a jump of half an 8-bit step or a kink with a slope change of about 4
//! (2 when it falls on a sample) is flagged.
//! The floor leaves out the small kinks of the recipe layer's internal
//! clamps (measured up to 9e-4 on the test recipes, which look clean in
//! TIR).
//!
//! Samples where the output is clipped (any channel at 0 or 1 in the three
//! samples) are skipped: clipping at the end of the chain is expected.

use crate::color::Rgb;

/// Samples per unit of path length.
pub const STEPS: usize = 1024;
/// Second differences below this never count (rounding, gentle kinks).
pub const FLOOR: f64 = 2e-3;
/// How far a spike must stand above its neighbours' median.
pub const RATIO: f64 = 10.0;
/// Neighbours on each side used for the median.
pub const WINDOW: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct Banding {
    /// Number of spikes over every path and channel.
    pub spikes: usize,
    /// The largest spike's second difference (0 when there is none), its
    /// path and input colour.
    pub worst: f64,
    pub path: &'static str,
    pub at: Rgb,
}

impl Banding {
    pub fn ok(&self) -> bool {
        self.spikes == 0
    }
}

/// The paths checked: the grey ramp and the edges of the sRGB hue hexagon
/// at three saturation and brightness levels.
pub fn paths() -> Vec<(&'static str, Vec<Rgb>)> {
    let grey = (0..=STEPS).map(|i| [i as f64 / STEPS as f64; 3]).collect();
    // Hexagon: red → yellow → green → cyan → blue → magenta → red, one
    // straight path per edge (a path's own corners would read as kinks).
    let corners: [Rgb; 7] = [
        [1., 0., 0.],
        [1., 1., 0.],
        [0., 1., 0.],
        [0., 1., 1.],
        [0., 0., 1.],
        [1., 0., 1.],
        [1., 0., 0.],
    ];
    let mut out = vec![("grey ramp", grey)];
    for (name, lo, hi) in [
        ("hue sweep, saturated", 0.05, 0.95),
        ("hue sweep, muted", 0.3, 0.7),
        ("hue sweep, dark", 0.05, 0.4),
    ] {
        for e in 0..6 {
            let edge = (0..=STEPS)
                .map(|i| {
                    let t = i as f64 / STEPS as f64;
                    [0, 1, 2].map(|k| {
                        let v = corners[e][k] + t * (corners[e + 1][k] - corners[e][k]);
                        lo + (hi - lo) * v
                    })
                })
                .collect();
            out.push((name, edge));
        }
    }
    out
}

/// Runs the check on any mapping (usually `|c| look.eval(c)`).
pub fn check(f: impl Fn(Rgb) -> Rgb) -> Banding {
    let mut res = Banding {
        spikes: 0,
        worst: 0.0,
        path: "grey ramp",
        at: [0.0; 3],
    };
    let clipped = |c: &Rgb| c.iter().any(|&v| v <= 1e-9 || v >= 1.0 - 1e-9);
    for (name, path) in paths() {
        let out: Vec<Rgb> = path.iter().map(|&c| f(c)).collect();
        let n = out.len();
        for k in 0..3 {
            // |second difference| of the change, None where clipped.
            let d2: Vec<Option<f64>> = (0..n)
                .map(|i| {
                    if i == 0 || i == n - 1 {
                        return None;
                    }
                    let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
                    if clipped(&a) || clipped(&b) || clipped(&c) {
                        return None;
                    }
                    let ch = |j: usize| out[j][k] - path[j][k];
                    Some((ch(i - 1) - 2.0 * ch(i) + ch(i + 1)).abs())
                })
                .collect();
            for i in 0..n {
                let Some(v) = d2[i] else { continue };
                if v <= FLOOR {
                    continue;
                }
                let mut near: Vec<f64> = (i.saturating_sub(WINDOW)..(i + WINDOW + 1).min(n))
                    .filter(|&j| j != i)
                    .filter_map(|j| d2[j])
                    .collect();
                if near.len() < WINDOW {
                    continue; // too close to clipping or the ends to judge
                }
                near.sort_by(f64::total_cmp);
                let median = near[near.len() / 2];
                if v > RATIO * median {
                    res.spikes += 1;
                    if v > res.worst {
                        res.worst = v;
                        res.path = name;
                        res.at = path[i];
                    }
                }
            }
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_and_smooth_curves_pass() {
        assert!(check(|c| c).ok());
        assert!(check(|c| c.map(|v| v.powf(0.6))).ok());
        assert!(check(|c| c.map(|v| 0.5 + 0.5 * (6.0 * (v - 0.5)).tanh())).ok());
    }

    #[test]
    fn steps_and_kinks_are_flagged() {
        // Posterised to 64 levels.
        let b = check(|c| c.map(|v| (v * 64.0).round() / 64.0 * 0.9 + 0.05));
        assert!(!b.ok(), "{b:?}");
        // A kink: the slope changes by 4.5 at 0.6.
        let b = check(|c| c.map(|v| 0.05 + 0.1 * v + if v < 0.6 { 0.0 } else { 4.5 * (v - 0.6) }));
        assert!(!b.ok(), "{b:?}");
        assert!(
            b.at.iter().any(|v| (v - 0.6).abs() < 2.0 / STEPS as f64),
            "{b:?}"
        );
    }

    #[test]
    fn clipping_at_the_end_is_not_flagged() {
        assert!(check(|c| c.map(|v| (v * 1.6 - 0.2).clamp(0.0, 1.0))).ok());
    }
}
