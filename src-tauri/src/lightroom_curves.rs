//! Lightroom Classic's tone curves as ThisIsRAW curves (Plan item 161 phase 3).
//!
//! Lightroom draws a point curve with the DNG SDK's spline (`dng_spline_solver`), which
//! ThisIsRAW's curve (the shader's `apply_curve`) does not follow through the same points, and
//! it bends the region curve (Shadows, Darks, Lights, Highlights) beneath the point curve. An
//! imported edit's curves are therefore composed as Lightroom applies them and refitted into
//! ThisIsRAW points. Everything here was measured on a neutral grey ramp exported from
//! Lightroom Classic (`reference_renders` test `lightroom_ramp_curves`, 2026-12-21). Levels
//! are 8-bit, 0–255.

/// The most points a ThisIsRAW curve holds.
pub(crate) const MAX_CURVE_POINTS: usize = 16;

/// How far a refitted curve may stray from the curve it stands for before another point is
/// added, in levels.
const FIT_TOLERANCE: f64 = 0.25;

/// Lightroom's curve through its points, as the DNG SDK's spline solver draws it: a cubic
/// through every point with slopes solved together (matches Lightroom's ramp export within
/// 0.4 levels).
pub(crate) struct LightroomSpline {
    xs: Vec<f64>,
    ys: Vec<f64>,
    slopes: Vec<f64>,
}

impl LightroomSpline {
    /// The spline through `points`, sorted by input and without repeated inputs; `None`
    /// below two points.
    pub(crate) fn new(points: &[(f64, f64)]) -> Option<Self> {
        let count = points.len();
        if count < 2 {
            return None;
        }
        let xs: Vec<f64> = points.iter().map(|(x, _)| *x).collect();
        let ys: Vec<f64> = points.iter().map(|(_, y)| *y).collect();

        // First guess: each inner slope is the weighted mean of its two neighbouring chords.
        let mut slopes = vec![0.0; count];
        let mut width = xs[1] - xs[0];
        let mut chord = (ys[1] - ys[0]) / width;
        slopes[0] = chord;
        for j in 2..count {
            let next_width = xs[j] - xs[j - 1];
            let next_chord = (ys[j] - ys[j - 1]) / next_width;
            slopes[j - 1] = (chord * next_width + next_chord * width) / (width + next_width);
            width = next_width;
            chord = next_chord;
        }
        slopes[count - 1] = 2.0 * chord - slopes[count - 2];
        slopes[0] = 2.0 * slopes[0] - slopes[1];

        // Then the slopes that make the curve smooth through every point (a tridiagonal solve).
        if count > 2 {
            let mut below = vec![0.0; count];
            let mut above = vec![0.0; count];
            let mut right = vec![0.0; count];
            above[0] = 0.5;
            below[count - 1] = 0.5;
            right[0] = 0.75 * (slopes[0] + slopes[1]);
            right[count - 1] = 0.75 * (slopes[count - 2] + slopes[count - 1]);
            for j in 1..count - 1 {
                let span = (xs[j + 1] - xs[j - 1]) * 2.0;
                below[j] = (xs[j + 1] - xs[j]) / span;
                above[j] = (xs[j] - xs[j - 1]) / span;
                right[j] = 1.5 * slopes[j];
            }
            for j in 1..count {
                let pivot = 1.0 - above[j - 1] * below[j];
                if j != count - 1 {
                    above[j] /= pivot;
                }
                right[j] = (right[j] - right[j - 1] * below[j]) / pivot;
            }
            for j in (0..count - 1).rev() {
                right[j] -= above[j] * right[j + 1];
            }
            slopes = right;
        }
        Some(Self { xs, ys, slopes })
    }

    pub(crate) fn value(&self, x: f64) -> f64 {
        let last = self.xs.len() - 1;
        if x <= self.xs[0] {
            return self.ys[0];
        }
        if x >= self.xs[last] {
            return self.ys[last];
        }
        let upper = self.xs.partition_point(|knot| *knot < x).clamp(1, last);
        let lower = upper - 1;
        let width = self.xs[upper] - self.xs[lower];
        let t = (x - self.xs[lower]) / width;
        hermite(
            (self.ys[lower], self.slopes[lower] * width),
            (self.ys[upper], self.slopes[upper] * width),
            t,
        )
    }
}

/// The cubic from `(y0, tangent0)` to `(y1, tangent1)` at `t` (0–1).
fn hermite((y0, tangent0): (f64, f64), (y1, tangent1): (f64, f64), t: f64) -> f64 {
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * y0
        + (t3 - 2.0 * t2 + t) * tangent0
        + (-2.0 * t3 + 3.0 * t2) * y1
        + (t3 - t2) * tangent1
}

/// ThisIsRAW's curve through `points` (sorted by input) at `x`, as the shader's `apply_curve`
/// evaluates it: a cubic between neighbours, flat at a turn, its slopes held back so it cannot
/// overshoot.
pub(crate) fn this_is_raw_curve(points: &[(f64, f64)], x: f64) -> f64 {
    let count = points.len();
    if count < 2 {
        return x;
    }
    if x <= points[0].0 {
        return points[0].1;
    }
    if x >= points[count - 1].0 {
        return points[count - 1].1;
    }
    let upper = points
        .partition_point(|(knot, _)| *knot < x)
        .clamp(1, count - 1);
    let i = upper - 1;
    let (p1, p2) = (points[i], points[upper]);
    let p0 = points[i.saturating_sub(1)];
    let p3 = points[(i + 2).min(count - 1)];
    let slope = |a: (f64, f64), b: (f64, f64)| (b.1 - a.1) / (b.0 - a.0).max(0.001);
    let (before, current, after) = (slope(p0, p1), slope(p1, p2), slope(p2, p3));
    let mut m1 = if i == 0 {
        current
    } else if before * current <= 0.0 {
        0.0
    } else {
        (before + current) / 2.0
    };
    let mut m2 = if upper == count - 1 {
        current
    } else if current * after <= 0.0 {
        0.0
    } else {
        (current + after) / 2.0
    };
    if current != 0.0 {
        let (alpha, beta) = (m1 / current, m2 / current);
        if alpha * alpha + beta * beta > 9.0 {
            let tau = 3.0 / (alpha * alpha + beta * beta).sqrt();
            m1 *= tau;
            m2 *= tau;
        }
    }
    let width = p2.0 - p1.0;
    let t = (x - p1.0) / width;
    hermite((p1.1, m1 * width), (p2.1, m2 * width), t).clamp(0.0, 255.0)
}

/// The inputs at which Lightroom's region curve was measured: every 16th level and white.
const REGION_LEVELS: [f64; 17] = [
    0.0, 16.0, 32.0, 48.0, 64.0, 80.0, 96.0, 112.0, 128.0, 144.0, 160.0, 176.0, 192.0, 208.0,
    224.0, 240.0, 255.0,
];

/// How one region of Lightroom's region curve moves each of `REGION_LEVELS`, in levels, at the
/// default split points (25, 50, 75): at −50, −100, +50 and +100.
struct RegionResponse {
    minus_50: [f64; 17],
    minus_100: [f64; 17],
    plus_50: [f64; 17],
    plus_100: [f64; 17],
}

/// Shadows, Darks, Lights and Highlights (`ParametricShadows` …), in that order.
const REGION_RESPONSES: [RegionResponse; 4] = [
    RegionResponse {
        minus_50: [
            0.0, -12.9, -16.5, -14.7, -11.5, -7.7, -4.0, -1.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            0.0, 0.0,
        ],
        minus_100: [
            0.0, -15.9, -30.2, -33.4, -27.1, -18.3, -9.3, -2.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            0.0, 0.0,
        ],
        plus_50: [
            0.0, 8.5, 11.7, 12.7, 11.0, 7.6, 3.8, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ],
        plus_100: [
            0.0, 17.3, 25.5, 29.6, 26.7, 18.2, 9.0, 2.4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            0.0,
        ],
    },
    RegionResponse {
        minus_50: [
            0.0, -14.4, -25.1, -28.9, -29.9, -29.2, -27.3, -24.6, -21.4, -18.0, -14.3, -10.7, -7.3,
            -4.4, -2.0, -0.5, 0.0,
        ],
        minus_100: [
            0.0, -15.9, -31.9, -47.3, -59.6, -63.0, -61.2, -56.6, -50.1, -42.3, -33.9, -25.4,
            -17.2, -10.1, -4.5, -1.1, 0.0,
        ],
        plus_50: [
            0.0, 8.9, 13.4, 17.4, 20.6, 22.8, 23.6, 22.9, 20.9, 17.9, 14.3, 10.6, 7.1, 4.2, 1.9,
            0.5, 0.0,
        ],
        plus_100: [
            0.0, 17.4, 26.8, 36.0, 44.5, 51.4, 55.3, 55.2, 51.1, 43.8, 34.8, 25.5, 16.9, 9.7, 4.4,
            1.1, 0.0,
        ],
    },
    RegionResponse {
        minus_50: [
            0.0, -0.2, -0.8, -2.3, -4.6, -7.8, -11.8, -16.0, -20.1, -23.4, -25.8, -26.8, -26.2,
            -23.7, -18.8, -11.0, 0.0,
        ],
        minus_100: [
            0.0, -0.5, -2.0, -5.3, -10.9, -18.8, -28.1, -37.8, -46.3, -52.6, -56.3, -57.2, -55.1,
            -49.6, -39.8, -23.9, 0.0,
        ],
        plus_50: [
            0.0, 0.2, 0.9, 2.3, 4.7, 8.1, 12.4, 17.4, 22.9, 28.2, 32.5, 35.0, 34.8, 31.2, 23.9,
            13.0, 0.0,
        ],
        plus_100: [
            0.0, 0.5, 2.0, 5.3, 11.0, 19.4, 30.6, 43.7, 56.8, 67.1, 71.4, 68.4, 59.2, 46.0, 30.8,
            15.0, 0.0,
        ],
    },
    RegionResponse {
        minus_50: [
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.5, -5.1, -9.5, -13.6, -15.9, -15.1,
            -10.0, 0.0,
        ],
        minus_100: [
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -3.5, -11.7, -22.0, -31.2, -36.2, -34.2,
            -22.7, 0.0,
        ],
        plus_50: [
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.6, 5.4, 10.2, 14.7, 17.5, 16.8, 11.1,
            0.0,
        ],
        plus_100: [
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.8, 13.3, 25.0, 34.0, 35.7, 28.5, 14.8,
            0.0,
        ],
    },
];

/// Lightroom's split points between the regions (`ParametricShadowSplit` …), the only ones
/// `REGION_RESPONSES` were measured at.
pub(crate) const DEFAULT_REGION_SPLITS: [f64; 3] = [25.0, 50.0, 75.0];

impl RegionResponse {
    /// How far a region at `value` (−100–100) moves the input `x`: read linearly between the
    /// measured values and levels. Each region's move adds to the others' (two regions moved
    /// together match Lightroom within 2 levels).
    fn offset(&self, value: f64, x: f64) -> f64 {
        let magnitude = value.abs().min(100.0);
        if magnitude == 0.0 {
            return 0.0;
        }
        let (at_50, at_100) = if value < 0.0 {
            (&self.minus_50, &self.minus_100)
        } else {
            (&self.plus_50, &self.plus_100)
        };
        let upper = REGION_LEVELS
            .partition_point(|level| *level < x)
            .clamp(1, REGION_LEVELS.len() - 1);
        let t = ((x - REGION_LEVELS[upper - 1])
            / (REGION_LEVELS[upper] - REGION_LEVELS[upper - 1]))
            .clamp(0.0, 1.0);
        let at = |table: &[f64; 17]| table[upper - 1] + (table[upper] - table[upper - 1]) * t;
        if magnitude <= 50.0 {
            at(at_50) * magnitude / 50.0
        } else {
            let (half, full) = (at(at_50), at(at_100));
            half + (full - half) * (magnitude - 50.0) / 50.0
        }
    }
}

/// Lightroom's region curve with the regions at `values` (Shadows, Darks, Lights, Highlights)
/// at the input `x`, for the default split points.
pub(crate) fn region_curve(values: [f64; 4], x: f64) -> f64 {
    let moved: f64 = REGION_RESPONSES
        .iter()
        .zip(values)
        .map(|(response, value)| response.offset(value, x))
        .sum();
    (x + moved).clamp(0.0, 255.0)
}

/// ThisIsRAW points (at most `MAX_CURVE_POINTS`) whose curve follows `curve` over every level:
/// starting from black and white, the level the points miss most is added until every level
/// is within `FIT_TOLERANCE` or the points run out.
pub(crate) fn fit_points(curve: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
    let target: Vec<f64> = (0..=255)
        .map(|level| curve(f64::from(level)).clamp(0.0, 255.0))
        .collect();
    let point = |level: usize| (level as f64, target[level]);
    let mut points = vec![point(0), point(255)];
    while points.len() < MAX_CURVE_POINTS {
        let (level, miss) = target
            .iter()
            .enumerate()
            .map(|(level, wanted)| {
                let found = this_is_raw_curve(&points, level as f64);
                (level, (found - wanted).abs())
            })
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap_or_default();
        if miss <= FIT_TOLERANCE {
            break;
        }
        let at = points.partition_point(|(x, _)| *x < level as f64);
        points.insert(at, point(level));
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The largest difference over every level between ThisIsRAW's curve through `points` and
    /// `curve`.
    fn worst_miss(points: &[(f64, f64)], curve: impl Fn(f64) -> f64) -> f64 {
        (0..=255)
            .map(|level| {
                let x = f64::from(level);
                (this_is_raw_curve(points, x) - curve(x)).abs()
            })
            .fold(0.0, f64::max)
    }

    /// Lightroom's ramp exports of two point curves (2026-12-21), every 16th level from 16.
    #[test]
    fn the_spline_draws_lightroom_point_curves() {
        for (points, measured) in [
            (
                [
                    (0.0, 0.0),
                    (64.0, 40.0),
                    (128.0, 128.0),
                    (192.0, 215.0),
                    (255.0, 255.0),
                ],
                [
                    7.1, 15.4, 26.1, 40.1, 58.1, 79.6, 103.2, 128.2, 152.7, 176.0, 197.1,
                ],
            ),
            (
                [
                    (0.0, 0.0),
                    (30.0, 60.0),
                    (60.0, 70.0),
                    (200.0, 180.0),
                    (255.0, 255.0),
                ],
                [
                    36.7, 61.9, 69.6, 70.3, 73.5, 80.0, 89.3, 101.5, 115.8, 132.2, 150.2,
                ],
            ),
        ] {
            let spline = LightroomSpline::new(&points).unwrap();
            for (index, expected) in measured.iter().enumerate() {
                let x = 16.0 * (index + 1) as f64;
                let found = spline.value(x);
                assert!((found - expected).abs() < 0.5, "{x}: {found} ≠ {expected}");
            }
        }
        let straight = LightroomSpline::new(&[(0.0, 0.0), (255.0, 255.0)]).unwrap();
        assert!((straight.value(100.0) - 100.0).abs() < 1e-9);
        assert!(LightroomSpline::new(&[(0.0, 0.0)]).is_none());
    }

    /// Lightroom's export of Darks −10 with Lights +20 (2026-12-21), every 16th level from 16.
    #[test]
    fn regions_read_between_the_measured_values_and_add_up() {
        let measured = [
            12.7, 27.5, 43.4, 59.9, 77.2, 95.3, 114.1, 133.4, 152.5, 171.3, 189.3, 206.1, 221.4,
            234.9, 246.3,
        ];
        for (index, expected) in measured.iter().enumerate() {
            let x = 16.0 * (index + 1) as f64;
            let found = region_curve([0.0, -10.0, 20.0, 0.0], x);
            assert!((found - expected).abs() < 2.0, "{x}: {found} ≠ {expected}");
        }
        assert_eq!(region_curve([0.0; 4], 77.0), 77.0);
        assert_eq!(region_curve([0.0, 100.0, 0.0, 0.0], 128.0), 128.0 + 51.1);
        assert_eq!(region_curve([0.0, 0.0, 0.0, 200.0], 255.0), 255.0);
    }

    #[test]
    fn refitted_points_follow_lightroom_curves() {
        let uneven = LightroomSpline::new(&[
            (0.0, 0.0),
            (30.0, 60.0),
            (60.0, 70.0),
            (200.0, 180.0),
            (255.0, 255.0),
        ])
        .unwrap();
        let curve = |x: f64| uneven.value(region_curve([40.0, 0.0, -30.0, 0.0], x));
        let points = fit_points(curve);
        assert!(points.len() <= MAX_CURVE_POINTS);
        assert!(worst_miss(&points, curve) < 1.0);
        // The same points through ThisIsRAW's own curve miss by far more.
        let same = [
            (0.0, 0.0),
            (30.0, 60.0),
            (60.0, 70.0),
            (200.0, 180.0),
            (255.0, 255.0),
        ];
        assert!(worst_miss(&same, |x| uneven.value(x)) > 10.0);
        assert_eq!(fit_points(|x| x), vec![(0.0, 0.0), (255.0, 255.0)]);
    }

    #[test]
    fn this_is_raw_curves_hold_their_points_and_ends() {
        let points = [(10.0, 20.0), (128.0, 140.0), (240.0, 230.0)];
        assert_eq!(this_is_raw_curve(&points, 0.0), 20.0);
        assert_eq!(this_is_raw_curve(&points, 128.0), 140.0);
        assert_eq!(this_is_raw_curve(&points, 255.0), 230.0);
        assert_eq!(this_is_raw_curve(&[], 77.0), 77.0);
    }
}
