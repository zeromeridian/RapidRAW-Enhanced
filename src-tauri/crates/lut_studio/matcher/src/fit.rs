//! The bounded fitter: finds Grade layer settings that, applied to the
//! source pixels, give the reference measurements.
//!
//! Parameter groups are solved in the plan's order, each with the earlier
//! ones held fixed (zone tints → wheels, hue placement → HSL hue, chroma
//! per band → HSL saturation, chroma ceiling → saturation, tone → luma
//! curve), then all together with heavy damping. Each solve is
//! Levenberg–Marquardt with a forward-difference Jacobian, projected onto
//! the parameter bounds (the plan's caps).

use crate::consensus::{Target, consensus_any};
use crate::measure::{Kind, Measures, diff, layout, measure_with};

/// The measurement kinds in fitting order, each with the parameters it fits.
pub const GROUPS: [(Kind, std::ops::Range<usize>); 5] = [
    (Kind::Zone, WHEELS),
    (Kind::Hue, HSL_HUE),
    (Kind::Chroma, HSL_SAT),
    (Kind::Ceiling, SATURATION),
    (Kind::Tone, CURVE),
];
use engine::color::{Rgb, clamp01};
use engine::grade::Grade;
use project::layer::{GradeParams, HSL_BAND_COLOURS};
use rayon::prelude::*;
use serde_json::{Map, Value, json};

/// Wheel strength 100 is this OKLab offset (engine `grade::WHEEL_CHROMA`).
const WHEEL_CHROMA: f64 = 0.1;
/// Luma curve control points (x, 0–255).
pub const CURVE_X: [f64; 5] = [0.0, 64.0, 128.0, 192.0, 255.0];

pub const WHEELS: std::ops::Range<usize> = 0..6;
pub const HSL_HUE: std::ops::Range<usize> = 6..14;
pub const HSL_SAT: std::ops::Range<usize> = 14..22;
pub const SATURATION: std::ops::Range<usize> = 22..23;
pub const CURVE: std::ops::Range<usize> = 23..28;
pub const PARAMS: usize = 28;

/// Lower and upper bound of each parameter: wheel a/b offsets, HSL hue
/// (±100 = ±30°), HSL and global saturation (±50%), curve y values.
pub fn bounds() -> [(f64, f64); PARAMS] {
    let mut b = [(0.0, 0.0); PARAMS];
    for v in &mut b[WHEELS] {
        *v = (-WHEEL_CHROMA, WHEEL_CHROMA);
    }
    for v in &mut b[HSL_HUE] {
        *v = (-100.0, 100.0);
    }
    for v in &mut b[HSL_SAT] {
        *v = (-50.0, 50.0);
    }
    b[SATURATION.start] = (-50.0, 50.0);
    let curve = [
        (0.0, 80.0),
        (20.0, 120.0),
        (70.0, 190.0),
        (130.0, 240.0),
        (170.0, 255.0),
    ];
    b[CURVE].copy_from_slice(&curve);
    b
}

/// The starting point: a Grade that changes nothing.
pub fn identity() -> [f64; PARAMS] {
    let mut p = [0.0; PARAMS];
    p[CURVE].copy_from_slice(&CURVE_X);
    p
}

/// How much each kind of measurement counts, and its unit of error.
fn weight(kind: Kind) -> f64 {
    match kind {
        Kind::Zone => 4.0,
        Kind::Hue => 2.0,
        Kind::Chroma => 2.0,
        Kind::Ceiling => 1.0,
        Kind::Tone => 1.0,
    }
}

fn sigma(kind: Kind) -> f64 {
    match kind {
        Kind::Zone => 0.004,
        Kind::Hue => 3.0,
        Kind::Chroma => 0.01,
        Kind::Ceiling => 0.01,
        Kind::Tone => 0.015,
    }
}

fn round1(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

/// Curve y values made strictly rising (x is fixed).
fn monotone(p: &[f64]) -> [f64; 5] {
    let mut y = [0.0; 5];
    for (i, v) in p.iter().enumerate() {
        y[i] = v.clamp(0.0, 255.0);
        if i > 0 {
            y[i] = y[i].max(y[i - 1] + 0.5).min(255.0);
        }
    }
    y
}

/// The Grade layer's params for a parameter vector, as `.lutproj` JSON:
/// only the parts that change something, rounded to 0.1.
pub fn to_json(p: &[f64; PARAMS]) -> Value {
    let mut out = Map::new();
    let sat = round1(p[SATURATION.start]);
    if sat != 0.0 {
        out.insert("saturation".into(), json!(sat));
    }
    let y = monotone(&p[CURVE]);
    if y.iter().zip(CURVE_X).any(|(y, x)| round1(*y) != x) {
        let pts: Vec<Value> = CURVE_X
            .iter()
            .zip(y)
            .map(|(x, y)| json!([x, round1(y)]))
            .collect();
        out.insert("curves".into(), json!({ "luma": pts }));
    }
    let mut hsl = Map::new();
    for (i, (name, _)) in HSL_BAND_COLOURS.iter().enumerate() {
        let (h, s) = (round1(p[HSL_HUE.start + i]), round1(p[HSL_SAT.start + i]));
        let mut band = Map::new();
        if h != 0.0 {
            band.insert("hue".into(), json!(h));
        }
        if s != 0.0 {
            band.insert("saturation".into(), json!(s));
        }
        if !band.is_empty() {
            hsl.insert((*name).into(), Value::Object(band));
        }
    }
    if !hsl.is_empty() {
        out.insert("hsl".into(), Value::Object(hsl));
    }
    let mut wheels = Map::new();
    for (z, name) in ["shadows", "midtones", "highlights"].iter().enumerate() {
        let (a, b) = (p[2 * z], p[2 * z + 1]);
        let strength = round1((a.hypot(b) / WHEEL_CHROMA * 100.0).min(100.0));
        if strength != 0.0 {
            let hue = round1(b.atan2(a).to_degrees().rem_euclid(360.0)) % 360.0;
            wheels.insert((*name).into(), json!({ "hue": hue, "strength": strength }));
        }
    }
    if !wheels.is_empty() {
        out.insert("wheels".into(), Value::Object(wheels));
    }
    Value::Object(out)
}

/// The Grade for a parameter vector, exactly (no rounding).
pub fn grade(p: &[f64; PARAMS]) -> Grade {
    let mut gp = GradeParams {
        saturation: p[SATURATION.start],
        ..GradeParams::default()
    };
    gp.curves.luma = CURVE_X
        .iter()
        .zip(monotone(&p[CURVE]))
        .map(|(&x, y)| [x, y])
        .collect();
    let bands = [
        &mut gp.hsl.red,
        &mut gp.hsl.orange,
        &mut gp.hsl.yellow,
        &mut gp.hsl.green,
        &mut gp.hsl.aqua,
        &mut gp.hsl.blue,
        &mut gp.hsl.purple,
        &mut gp.hsl.magenta,
    ];
    for (i, band) in bands.into_iter().enumerate() {
        band.hue = p[HSL_HUE.start + i];
        band.saturation = p[HSL_SAT.start + i];
    }
    let w = &mut gp.wheels;
    for (z, wheel) in [&mut w.shadows, &mut w.midtones, &mut w.highlights]
        .into_iter()
        .enumerate()
    {
        let (a, b) = (p[2 * z], p[2 * z + 1]);
        wheel.strength = (a.hypot(b) / WHEEL_CHROMA * 100.0).min(100.0);
        wheel.hue = b.atan2(a).to_degrees().rem_euclid(360.0);
    }
    Grade::new(&gp).expect("fitter params are finite")
}

/// The Grade for `.lutproj` params, as [`to_json`] writes them.
pub fn grade_from_json(params: &Value) -> Grade {
    let gp: GradeParams =
        serde_json::from_value(params.clone()).expect("to_json writes valid params");
    Grade::new(&gp).expect("finite")
}

/// Measurements of the source frames after a grade: each frame on its
/// own, then their consensus, exactly as the references are measured (a
/// pooled measurement wouldn't compare like with like).
pub fn measure_graded(g: &Grade, source: &[Vec<Rgb>]) -> Measures {
    let frames: Vec<Measures> = source
        .iter()
        .map(|f| {
            measure_with(
                &f.par_iter()
                    .map(|&c| g.eval(c).map(clamp01))
                    .collect::<Vec<_>>(),
                0.0,
            )
        })
        .collect();
    consensus_any(&frames)
}

/// Weighted residuals of `achieved` against the targets, for the kinds in
/// `kinds`; a fixed length (0 where either side is missing).
pub fn residuals(targets: &[Target], achieved: &Measures, kinds: &[Kind]) -> Vec<f64> {
    layout()
        .iter()
        .enumerate()
        .map(|(i, e)| match (targets[i].value, achieved[i]) {
            (Some(t), Some(a)) if kinds.contains(&e.kind) => {
                let half = if targets[i].low_confidence { 0.5 } else { 1.0 };
                (weight(e.kind) * half).sqrt() * diff(e.kind, a, t) / sigma(e.kind)
            }
            _ => 0.0,
        })
        .collect()
}

/// Pull towards "no change": a parameter moved across half its range costs
/// as much as this many units of measurement error, so the fit only moves
/// what the measurements clearly ask for (content that differs between
/// references and source otherwise passes for a grade).
pub const PRIOR: f64 = 1.0;

/// Residuals plus the prior on the parameters in `free`.
fn with_prior(mut r: Vec<f64>, p: &[f64; PARAMS], free: &[usize]) -> Vec<f64> {
    let (b, id) = (bounds(), identity());
    for &i in free {
        let half = (b[i].1 - b[i].0) / 2.0;
        r.push(PRIOR.sqrt() * (p[i] - id[i]) / half);
    }
    r
}

fn cost(r: &[f64]) -> f64 {
    r.iter().map(|v| v * v).sum()
}

/// Solves `a x = b` (small, dense) by Gaussian elimination with partial
/// pivoting.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1e-300 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..n {
            let (above, below) = a.split_at_mut(row);
            let (pivot, this) = (&above[col], &mut below[0]);
            let f = this[col] / pivot[col];
            for (v, p) in this[col..n].iter_mut().zip(&pivot[col..n]) {
                *v -= f * p;
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let s: f64 = (row + 1..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - s) / a[row][row];
    }
    Some(x)
}

/// A step that lowers the cost by less than this share ends a solve.
const MIN_GAIN: f64 = 1e-3;

/// Bounded Levenberg–Marquardt over the parameters in `free`.
pub fn lm<F>(f: &F, p: &mut [f64; PARAMS], free: &[usize], iters: usize, lambda0: f64)
where
    F: Fn(&[f64; PARAMS]) -> Vec<f64> + Sync,
{
    lm_until(f, p, free, iters, lambda0, &|| false);
}

/// [`lm`] that also ends, keeping the best `p` so far, once `stop` returns
/// true (checked before every step).
pub fn lm_until<F>(
    f: &F,
    p: &mut [f64; PARAMS],
    free: &[usize],
    iters: usize,
    lambda0: f64,
    stop: &dyn Fn() -> bool,
) where
    F: Fn(&[f64; PARAMS]) -> Vec<f64> + Sync,
{
    let bounds = bounds();
    let mut r = f(p);
    let mut c = cost(&r);
    let mut lambda = lambda0;
    for _ in 0..iters {
        if c < 1e-12 || stop() {
            break;
        }
        // Forward differences, 1% of each range, stepping inward at a bound.
        let cols: Vec<Vec<f64>> = free
            .par_iter()
            .map(|&i| {
                let (lo, hi) = bounds[i];
                let mut h = 0.01 * (hi - lo);
                if p[i] + h > hi {
                    h = -h;
                }
                let mut q = *p;
                q[i] += h;
                f(&q).iter().zip(&r).map(|(a, b)| (a - b) / h).collect()
            })
            .collect();
        let k = free.len();
        let mut a = vec![vec![0.0; k]; k];
        let mut g = vec![0.0; k];
        for i in 0..k {
            for j in i..k {
                let v: f64 = cols[i].iter().zip(&cols[j]).map(|(x, y)| x * y).sum();
                a[i][j] = v;
                a[j][i] = v;
            }
            g[i] = -cols[i].iter().zip(&r).map(|(x, y)| x * y).sum::<f64>();
        }
        let mut improved = false;
        for _ in 0..8 {
            let mut damped = a.clone();
            for (i, row) in damped.iter_mut().enumerate() {
                row[i] += lambda * a[i][i].max(1e-9);
            }
            let Some(step) = solve(damped, g.clone()) else {
                lambda *= 4.0;
                continue;
            };
            let mut q = *p;
            for (&i, s) in free.iter().zip(&step) {
                q[i] = (q[i] + s).clamp(bounds[i].0, bounds[i].1);
            }
            let rq = f(&q);
            let cq = cost(&rq);
            if cq < c {
                let gain = (c - cq) / c;
                *p = q;
                r = rq;
                c = cq;
                lambda = (lambda / 3.0).max(1e-7);
                improved = gain > MIN_GAIN;
                break;
            }
            lambda *= 4.0;
        }
        if !improved {
            break;
        }
    }
}

/// Steps of the final joint refinement (each grades the source once per
/// parameter, so this is most of the fit's time).
const JOINT_STEPS: usize = 6;

/// The fit over the given kinds: each group in turn, then all of them
/// together.
pub fn fit(targets: &[Target], source: &[Vec<Rgb>], kinds: &[Kind]) -> [f64; PARAMS] {
    fit_until(targets, source, kinds, &|| false).expect("never stopped")
}

/// [`fit`] that gives up, with `None`, once `stop` returns true (checked
/// before every solver step).
pub fn fit_until(
    targets: &[Target],
    source: &[Vec<Rgb>],
    kinds: &[Kind],
    stop: &dyn Fn() -> bool,
) -> Option<[f64; PARAMS]> {
    let mut p = identity();
    let mut all_free = Vec::new();
    let mut all_kinds = Vec::new();
    for (kind, range) in GROUPS {
        if !kinds.contains(&kind) {
            continue;
        }
        let free: Vec<usize> = range.collect();
        let f = |q: &[f64; PARAMS]| {
            with_prior(
                residuals(targets, &measure_graded(&grade(q), source), &[kind]),
                q,
                &free,
            )
        };
        lm_until(&f, &mut p, &free, 25, 1e-2, stop);
        all_free.extend(free);
        all_kinds.push(kind);
    }
    let f = |q: &[f64; PARAMS]| {
        with_prior(
            residuals(targets, &measure_graded(&grade(q), source), &all_kinds),
            q,
            &all_free,
        )
    };
    lm_until(&f, &mut p, &all_free, JOINT_STEPS, 0.1, stop);
    (!stop()).then_some(p)
}

/// Weighted RMS error of measurements against targets (the report's score;
/// 1 is about one "unit of error" per measurement).
pub fn score(targets: &[Target], achieved: &Measures, kinds: &[Kind]) -> f64 {
    let r = residuals(targets, achieved, kinds);
    let n = layout()
        .iter()
        .enumerate()
        .filter(|(i, e)| {
            kinds.contains(&e.kind) && targets[*i].value.is_some() && achieved[*i].is_some()
        })
        .count()
        .max(1);
    (cost(&r) / n as f64).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_params_are_empty_and_change_nothing() {
        let p = identity();
        assert_eq!(to_json(&p), json!({}));
        let g = grade(&p);
        for c in [[0.2, 0.4, 0.6], [0.9, 0.1, 0.3]] {
            let o = g.eval(c);
            assert!((0..3).all(|k| (o[k] - c[k]).abs() < 1e-12), "{o:?}");
        }
        assert_eq!(crate::measure::LEN, layout().len());
    }

    #[test]
    fn json_matches_the_exact_grade_to_rounding() {
        let mut p = identity();
        p[0] = 0.03;
        p[1] = -0.02;
        p[HSL_HUE.start + 3] = 40.0;
        p[HSL_SAT.start + 1] = -20.0;
        p[SATURATION.start] = 12.34;
        p[CURVE.start + 2] = 140.0;
        let v = to_json(&p);
        assert_eq!(v["saturation"], json!(12.3));
        assert_eq!(v["hsl"]["green"]["hue"], json!(40.0));
        let (a, b) = (grade(&p), grade_from_json(&v));
        for c in [[0.2, 0.4, 0.6], [0.9, 0.5, 0.3], [0.5, 0.5, 0.5]] {
            let (x, y) = (a.eval(c), b.eval(c));
            assert!((0..3).all(|k| (x[k] - y[k]).abs() < 2e-3), "{x:?} {y:?}");
        }
    }

    #[test]
    fn written_params_match_the_fitted_grade() {
        // Any point the fitter can reach, written out and read back, is
        // the same grade to the 0.1 rounding.
        let b = bounds();
        let mut seed = 0x1234_5678_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut worst: f64 = 0.0;
        for _ in 0..50 {
            let mut p = [0.0; PARAMS];
            for (i, v) in p.iter_mut().enumerate() {
                *v = b[i].0 + next() * (b[i].1 - b[i].0);
            }
            let (x, y) = (grade(&p), grade_from_json(&to_json(&p)));
            for c in [
                [0.2, 0.4, 0.6],
                [0.9, 0.5, 0.3],
                [0.5, 0.5, 0.5],
                [0.1, 0.8, 0.2],
            ] {
                let (u, v) = (x.eval(c), y.eval(c));
                for k in 0..3 {
                    worst = worst.max((u[k] - v[k]).abs());
                }
            }
        }
        assert!(worst < 2e-3, "worst {worst}");
    }

    #[test]
    fn curve_stays_monotone() {
        let y = monotone(&[30.0, 20.0, 200.0, 150.0, 255.0]);
        assert!(y.windows(2).all(|w| w[1] > w[0]), "{y:?}");
    }

    #[test]
    fn solve_small_system() {
        let x = solve(vec![vec![2.0, 1.0], vec![1.0, 3.0]], vec![3.0, 5.0]).unwrap();
        assert!((x[0] - 0.8).abs() < 1e-12 && (x[1] - 1.4).abs() < 1e-12);
    }
}
