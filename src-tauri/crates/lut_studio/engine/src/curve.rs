//! Fritsch–Carlson monotone cubic through `[x, y]` points in 0–255, the
//! same algorithm, step for step, as `monotone()` in the owner's
//! `tir_cube_from_recipe.py` (docs/ASSUMPTIONS.md, V-7).

use crate::color::clamp01;

#[derive(Debug, Clone)]
pub struct MonotoneCurve {
    xs: Vec<f64>,
    ys: Vec<f64>,
    m: Vec<f64>,
    identity: bool,
}

impl MonotoneCurve {
    pub fn new(points: &[[f64; 2]]) -> Result<Self, String> {
        if points.iter().flatten().any(|v| !v.is_finite()) {
            return Err("curve points must be finite numbers".into());
        }
        let mut pts: Vec<(f64, f64)> = points.iter().map(|[x, y]| (x / 255.0, y / 255.0)).collect();
        pts.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
        if pts.len() < 2 || pts[0].0 != 0.0 || pts[pts.len() - 1].0 != 1.0 {
            return Err("a curve needs points at x=0 and x=255".into());
        }
        if pts.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err("a curve can't have two points with the same x".into());
        }
        let xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
        let ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
        let n = xs.len();
        let d: Vec<f64> = (0..n - 1)
            .map(|i| (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i]))
            .collect();
        let mut m = Vec::with_capacity(n);
        m.push(d[0]);
        for i in 1..n - 1 {
            m.push(if d[i - 1] * d[i] <= 0.0 {
                0.0
            } else {
                (d[i - 1] + d[i]) / 2.0
            });
        }
        m.push(d[n - 2]);
        for i in 0..n - 1 {
            if d[i] == 0.0 {
                m[i] = 0.0;
                m[i + 1] = 0.0;
            } else {
                let a = m[i] / d[i];
                let b = m[i + 1] / d[i];
                let s = a * a + b * b;
                if s > 9.0 {
                    let t = 3.0 / s.sqrt();
                    m[i] = t * a * d[i];
                    m[i + 1] = t * b * d[i];
                }
            }
        }
        let identity = n == 2 && ys == [0.0, 1.0];
        Ok(Self {
            xs,
            ys,
            m,
            identity,
        })
    }

    /// True for the straight line from (0, 0) to (255, 255).
    pub fn is_identity(&self) -> bool {
        self.identity
    }

    /// 0–1 in, 0–1 out; the input is clamped first, as in the script.
    pub fn eval(&self, x: f64) -> f64 {
        let x = clamp01(x);
        let (xs, ys, m) = (&self.xs, &self.ys, &self.m);
        let n = xs.len();
        let i = (0..n - 1).find(|&j| x <= xs[j + 1]).unwrap_or(n - 2);
        let h = xs[i + 1] - xs[i];
        let t = (x - xs[i]) / h;
        let (t2, t3) = (t * t, t * t * t);
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        clamp01(h00 * ys[i] + h10 * h * m[i] + h01 * ys[i + 1] + h11 * h * m[i + 1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_curve_is_identity() {
        let c = MonotoneCurve::new(&[[0.0, 0.0], [255.0, 255.0]]).unwrap();
        assert!(c.is_identity());
        for i in 0..=100 {
            let x = i as f64 / 100.0;
            assert!((c.eval(x) - x).abs() < 1e-12);
        }
    }

    #[test]
    fn passes_through_points_and_stays_monotone() {
        let pts = [
            [0.0, 10.0],
            [64.0, 40.0],
            [128.0, 150.0],
            [200.0, 160.0],
            [255.0, 250.0],
        ];
        let c = MonotoneCurve::new(&pts).unwrap();
        for [x, y] in pts {
            assert!((c.eval(x / 255.0) - y / 255.0).abs() < 1e-12);
        }
        let mut prev = -1.0;
        for i in 0..=1000 {
            let v = c.eval(i as f64 / 1000.0);
            assert!(v >= prev - 1e-15, "not monotone at {i}");
            prev = v;
        }
    }

    #[test]
    fn unsorted_points_are_sorted() {
        let a = MonotoneCurve::new(&[[255.0, 255.0], [0.0, 0.0], [100.0, 120.0]]).unwrap();
        let b = MonotoneCurve::new(&[[0.0, 0.0], [100.0, 120.0], [255.0, 255.0]]).unwrap();
        assert_eq!(a.eval(0.3), b.eval(0.3));
    }

    #[test]
    fn rejects_bad_points() {
        for pts in [
            vec![[0.0, 0.0]],
            vec![[1.0, 0.0], [255.0, 255.0]],
            vec![[0.0, 0.0], [254.0, 255.0]],
            vec![[0.0, 0.0], [100.0, 1.0], [100.0, 2.0], [255.0, 255.0]],
            vec![[0.0, f64::NAN], [255.0, 255.0]],
        ] {
            assert!(MonotoneCurve::new(&pts).is_err(), "{pts:?}");
        }
    }
}
