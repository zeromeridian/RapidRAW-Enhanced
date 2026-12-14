//! The `points` layer (M4): point edits with a local falloff in OKLab.
//!
//! Each enabled point turns its OKLCh shift into a fixed OKLab offset: the
//! picked colour, shifted, minus the picked colour. A colour at OKLab
//! distance `d` from the picked one moves by `w(d) × offset`, where `w` is
//! Wendland's C² function with support `2 × radius`:
//!
//! `w = (1 − t)⁴ (4t + 1)`, `t = d / (2 radius)`, and 0 for `t ≥ 1`.
//!
//! So the picked colour lands exactly on its target, the edit has fallen to
//! 0.19 at the radius and is exactly zero from twice the radius on (M4
//! acceptance: nothing moves outside 2× radius). `w` has continuous first
//! and second derivatives, so the field has no kinks (no banding at its
//! edge). Overlapping points add their offsets.
//!
//! The offset is limited to [`MAX_REACH`] × radius (scaled down, keeping its
//! direction). The weight's slope never exceeds 1.055 / radius, so with that
//! limit a single point can't fold colour space over itself: no tone or hue
//! reversal, and no steep stretch that would band. A move further than the
//! limit needs a larger radius; the UI shows where it stops.
//!
//! A fixed offset rather than a rotation around grey keeps the field smooth
//! for colours near neutral, where hue is undefined. A chroma shift on a
//! neutral picked colour pushes it toward OKLCh hue 0 (FORMAT.md, "points").
//!
//! Values outside the documented ranges (`project::layer::Point`) are
//! clamped to them. The output is not clamped (the chain clamps at the end).

use crate::color::{Rgb, lab_to_lch, lch_to_lab, oklab_to_srgb, srgb_to_oklab};
use project::layer::{Point, PointsParams};

/// Point radius limits (OKLab distance).
pub const RADIUS: (f64, f64) = (0.02, 0.5);
/// Shift limits: hue (degrees), chroma, lightness.
pub const SHIFT_H: f64 = 180.0;
pub const SHIFT_C: f64 = 0.2;
pub const SHIFT_L: f64 = 0.3;
/// Longest OKLab offset per unit of radius (see the module docs).
pub const MAX_REACH: f64 = 0.9;

#[derive(Debug, Clone)]
pub struct Points {
    points: Vec<Compiled>,
}

#[derive(Debug, Clone)]
struct Compiled {
    src: Rgb,
    offset: Rgb,
    /// 1 / (2 radius)
    inv_support: f64,
}

/// Wendland C² weight for `t = d / support`, `t ≥ 0`.
pub fn wendland(t: f64) -> f64 {
    if t >= 1.0 {
        0.0
    } else {
        let u = 1.0 - t;
        let u2 = u * u;
        u2 * u2 * (4.0 * t + 1.0)
    }
}

/// One point, worked out: its picked colour in OKLab, its offset before
/// the reach limit, and its radius (both clamped to their ranges).
struct Worked {
    src: Rgb,
    raw: Rgb,
    radius: f64,
}

impl Worked {
    fn new(pt: &Point) -> Self {
        let (h, c, l) = (
            pt.shift.h.clamp(-SHIFT_H, SHIFT_H),
            pt.shift.c.clamp(-SHIFT_C, SHIFT_C),
            pt.shift.l.clamp(-SHIFT_L, SHIFT_L),
        );
        let src = srgb_to_oklab(pt.src.map(|v| v.clamp(0.0, 1.0)));
        let [sl, sc, sh] = lab_to_lch(src);
        let target = lch_to_lab([sl + l, (sc + c).max(0.0), sh + h]);
        Self {
            src,
            raw: [0, 1, 2].map(|k| target[k] - src[k]),
            radius: pt.radius.clamp(RADIUS.0, RADIUS.1),
        }
    }

    fn len(&self) -> f64 {
        self.raw.iter().map(|v| v * v).sum::<f64>().sqrt()
    }

    /// The offset after the reach limit.
    fn offset(&self) -> Rgb {
        let len = self.len();
        if len > MAX_REACH * self.radius {
            self.raw.map(|v| v * MAX_REACH * self.radius / len)
        } else {
            self.raw
        }
    }

    fn weight_lab(&self, lab: Rgb) -> f64 {
        let d = (0..3)
            .map(|k| (lab[k] - self.src[k]).powi(2))
            .sum::<f64>()
            .sqrt();
        wendland(d * 0.5 / self.radius)
    }
}

/// How much one point moves a colour (display sRGB), 0–1, whether the
/// point is enabled or not. For the app's "Show area".
pub fn weight(pt: &Point, c: Rgb) -> f64 {
    Worked::new(pt).weight_lab(srgb_to_oklab(c))
}

/// What the app shows for a point: where its picked colour lands (display
/// sRGB, clamped), how much of the reach limit the move uses (1 = at the
/// limit; above 1 the move is cut short), and the smallest radius in range
/// that fits the move.
#[derive(Debug, Clone, PartialEq)]
pub struct PointInfo {
    pub result: Rgb,
    pub used: f64,
    pub fitting_radius: f64,
}

pub fn describe(pt: &Point) -> PointInfo {
    let w = Worked::new(pt);
    let target: Rgb = [0, 1, 2].map(|k| w.src[k] + w.offset()[k]);
    let len = w.len();
    // Rounded up to the slider's step (0.01), so the suggestion fits.
    let fit = ((len / MAX_REACH) * 100.0 - 1e-9).ceil() / 100.0;
    PointInfo {
        result: oklab_to_srgb(target).map(|v| v.clamp(0.0, 1.0)),
        used: len / (MAX_REACH * w.radius),
        fitting_radius: fit.clamp(RADIUS.0, RADIUS.1),
    }
}

impl Points {
    pub fn new(p: &PointsParams) -> Result<Self, String> {
        let mut points = Vec::new();
        for (i, pt) in p.points.iter().enumerate() {
            let finite = pt.src.iter().all(|v| v.is_finite())
                && pt.radius.is_finite()
                && [pt.shift.h, pt.shift.c, pt.shift.l]
                    .iter()
                    .all(|v| v.is_finite());
            if !finite {
                return Err(format!("point {i}: values must be finite numbers"));
            }
            if !pt.enabled || (pt.shift.h == 0.0 && pt.shift.c == 0.0 && pt.shift.l == 0.0) {
                continue;
            }
            let w = Worked::new(pt);
            points.push(Compiled {
                src: w.src,
                offset: w.offset(),
                inv_support: 0.5 / w.radius,
            });
        }
        Ok(Self { points })
    }

    /// True when no point changes anything.
    pub fn is_identity(&self) -> bool {
        self.points.is_empty()
    }

    pub fn eval(&self, c: Rgb) -> Rgb {
        if self.points.is_empty() {
            return c;
        }
        let lab = srgb_to_oklab(c);
        let mut out = lab;
        let mut moved = false;
        for p in &self.points {
            let d2: f64 = (0..3).map(|k| (lab[k] - p.src[k]).powi(2)).sum();
            let t2 = d2 * p.inv_support * p.inv_support;
            if t2 >= 1.0 {
                continue;
            }
            let w = wendland(t2.sqrt());
            for (o, offset) in out.iter_mut().zip(p.offset) {
                *o += w * offset;
            }
            moved = true;
        }
        if moved { oklab_to_srgb(out) } else { c }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use project::layer::{Point, PointShift};

    fn params(points: Vec<Point>) -> PointsParams {
        PointsParams {
            points,
            ..Default::default()
        }
    }

    fn point(src: Rgb, h: f64, c: f64, l: f64, radius: f64) -> Point {
        Point {
            src,
            shift: PointShift { h, c, l },
            radius,
            ..Default::default()
        }
    }

    fn de(a: Rgb, b: Rgb) -> f64 {
        let (a, b) = (srgb_to_oklab(a), srgb_to_oklab(b));
        (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
    }

    #[test]
    fn wendland_shape() {
        assert_eq!(wendland(0.0), 1.0);
        assert!((wendland(0.5) - 0.1875).abs() < 1e-15);
        assert_eq!(wendland(1.0), 0.0);
        assert_eq!(wendland(3.0), 0.0);
        // Flat at both ends: first derivative 0 at t = 0 and t = 1.
        let h = 1e-6;
        assert!((wendland(h) - 1.0).abs() < 1e-10);
        assert!(wendland(1.0 - h) < 1e-20);
    }

    #[test]
    fn no_points_zero_shifts_and_disabled_points_are_identity() {
        let mut off = point([0.8, 0.5, 0.4], 20.0, 0.05, 0.1, 0.1);
        off.enabled = false;
        for p in [
            params(vec![]),
            params(vec![point([0.8, 0.5, 0.4], 0.0, 0.0, 0.0, 0.1)]),
            params(vec![off]),
        ] {
            let pts = Points::new(&p).unwrap();
            assert!(pts.is_identity());
            assert_eq!(pts.eval([0.81, 0.5, 0.4]), [0.81, 0.5, 0.4]);
        }
    }

    #[test]
    fn picked_colour_lands_on_its_target() {
        let src = [0.78, 0.55, 0.45];
        let pts = Points::new(&params(vec![point(src, -10.0, 0.03, 0.05, 0.08)])).unwrap();
        let got = lab_to_lch(srgb_to_oklab(pts.eval(src)));
        let want = lab_to_lch(srgb_to_oklab(src));
        assert!((got[0] - (want[0] + 0.05)).abs() < 1e-12);
        assert!((got[1] - (want[1] + 0.03)).abs() < 1e-12);
        assert!((got[2] - (want[2] - 10.0)).abs() < 1e-9);
    }

    #[test]
    fn nothing_moves_from_twice_the_radius_on() {
        let src = [0.7, 0.4, 0.3];
        let r = 0.1;
        let pts = Points::new(&params(vec![point(src, 40.0, 0.1, 0.2, r)])).unwrap();
        let mut s = 3u64;
        let (mut inside, mut outside) = (0, 0);
        for _ in 0..20_000 {
            let mut c = [0.0; 3];
            for v in &mut c {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                *v = (s % 10_001) as f64 / 10_000.0;
            }
            if de(c, src) >= 2.0 * r {
                assert_eq!(pts.eval(c), c);
                outside += 1;
            } else {
                inside += 1;
            }
        }
        assert!(inside > 100 && outside > 100, "{inside} {outside}");
    }

    #[test]
    fn long_moves_stop_at_the_reach_limit() {
        let src = [0.5, 0.5, 0.5];
        let pts = Points::new(&params(vec![point(src, 0.0, 0.0, 0.3, 0.1)])).unwrap();
        let moved = srgb_to_oklab(pts.eval(src))[0] - srgb_to_oklab(src)[0];
        assert!((moved - MAX_REACH * 0.1).abs() < 1e-12, "{moved}");
    }

    /// The reach limit keeps a single point's map from folding: along any
    /// line through the picked colour, OKLab L keeps its order.
    #[test]
    fn a_single_point_never_reverses_tones() {
        for (l, r) in [(0.3, 0.02), (-0.3, 0.05), (0.3, 0.3)] {
            let pts = Points::new(&params(vec![point([0.5; 3], 0.0, 0.0, l, r)])).unwrap();
            let mut last = f64::NEG_INFINITY;
            for i in 0..=4000 {
                let v = i as f64 / 4000.0;
                let out = srgb_to_oklab(pts.eval([v; 3]))[0];
                assert!(out > last, "l {l} r {r} at {v}");
                last = out;
            }
        }
    }

    #[test]
    fn describe_reports_result_use_and_fitting_radius() {
        let src = [0.5, 0.5, 0.5];
        // Within reach: lands on the target, uses a part of the limit.
        let p = point(src, 0.0, 0.0, 0.05, 0.1);
        let info = describe(&p);
        let pts = Points::new(&params(vec![p])).unwrap();
        assert!((0..3).all(|k| (info.result[k] - pts.eval(src)[k]).abs() < 1e-12));
        assert!((info.used - 0.05 / 0.09).abs() < 1e-9, "{info:?}");
        // Past the limit: used > 1, and the fitting radius fits.
        let p = point(src, 0.0, 0.0, 0.3, 0.1);
        let info = describe(&p);
        assert!(info.used > 3.0);
        assert!((info.fitting_radius - 0.34).abs() < 1e-12, "{info:?}");
        let fitted = describe(&Point {
            radius: info.fitting_radius,
            ..p
        });
        assert!(fitted.used <= 1.0);
        // A shift of zero needs nothing.
        assert_eq!(
            describe(&point(src, 0.0, 0.0, 0.0, 0.1)).fitting_radius,
            RADIUS.0
        );
    }

    #[test]
    fn weight_is_one_at_the_picked_colour_and_zero_from_twice_the_radius() {
        let p = point([0.6, 0.4, 0.3], 10.0, 0.0, 0.0, 0.1);
        assert!((weight(&p, [0.6, 0.4, 0.3]) - 1.0).abs() < 1e-12);
        assert_eq!(weight(&p, [0.0, 0.9, 0.9]), 0.0);
        let off = Point {
            enabled: false,
            ..p.clone()
        };
        assert_eq!(weight(&off, [0.6, 0.4, 0.3]), weight(&p, [0.6, 0.4, 0.3]));
    }

    #[test]
    fn overlapping_points_add_up() {
        let a = point([0.6, 0.5, 0.4], 0.0, 0.0, 0.05, 0.2);
        let b = point([0.62, 0.5, 0.4], 0.0, 0.0, 0.05, 0.2);
        let one = Points::new(&params(vec![a.clone()])).unwrap();
        let two = Points::new(&params(vec![a, b])).unwrap();
        let c = [0.61, 0.5, 0.4];
        let base = srgb_to_oklab(c)[0];
        let (d1, d2) = (
            srgb_to_oklab(one.eval(c))[0] - base,
            srgb_to_oklab(two.eval(c))[0] - base,
        );
        assert!(d1 > 0.04 && d2 > 1.9 * d1, "{d1} {d2}");
    }

    #[test]
    fn out_of_range_values_are_clamped_and_non_finite_rejected() {
        let wild = Points::new(&params(vec![point([1.5, 0.5, -1.0], 999.0, 9.0, 9.0, 0.0)]));
        let tame = Points::new(&params(vec![point(
            [1.0, 0.5, 0.0],
            SHIFT_H,
            SHIFT_C,
            SHIFT_L,
            RADIUS.0,
        )]));
        let c = [0.99, 0.5, 0.01];
        assert_eq!(wild.unwrap().eval(c), tame.unwrap().eval(c));
        assert!(Points::new(&params(vec![point([0.5; 3], f64::NAN, 0.0, 0.0, 0.1)])).is_err());
    }
}
