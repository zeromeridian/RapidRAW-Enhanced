//! Cube decomposition (M6, docs/PLAN.md "Importing and decomposing"): fits
//! a Grade layer to a base cube with the reference matcher's bounded
//! fitter, keeps what the Grade can't express as a residual lattice keyed
//! to the Grade's input, and checks that Grade + residual reproduce the
//! cube within [`MAX_DELTA_E`] at every lattice point.
//!
//! The residual is `base(x) − grade(x)` (owner, 2026-12-10: "tied to the
//! Grade"), so moving a slider later changes the cube by just that
//! slider's change.

use cube_io::Cube;
use engine::Rgb;
use engine::color::{clamp01, lab_to_lch, srgb_to_oklab};
use matcher::fit::{self, CURVE, HSL_HUE, HSL_SAT, PARAMS, SATURATION, WHEELS};
use project::Project;
use rayon::prelude::*;
use serde_json::{Value, json};

/// Grade + residual must match the cube this closely (OKLab ΔE × 100) at
/// every lattice point.
pub const MAX_DELTA_E: f64 = 0.5;
/// Residual lattice sizes tried in turn (the plan's 17³, then 33³).
pub const RESIDUAL_SIZES: [usize; 2] = [17, 33];
/// Mean ΔE left for the residual above which the cube is "mostly
/// non-linear" and the sliders explain little.
pub const NONLINEAR: f64 = 2.0;
/// Points per axis of the fitting grid (the full lattice is used to check).
const FIT_GRID: usize = 13;
/// A slight pull of the per-band sliders towards 0, so a change every band
/// shares goes to the global slider (tidier to edit) rather than eight.
const BAND_PULL: f64 = 0.2;
/// Weights of the fitting samples: the grey ramp counts most, then skin.
const W_GREY: f64 = 4.0;
const W_SKIN: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DecomposeError {
    #[error(
        "the Grade and a {size}³ leftover differ from the cube by up to ΔE {max:.2} (limit {MAX_DELTA_E}), so the cube was kept as it is"
    )]
    DoesNotFit { size: usize, max: f64 },
}

/// How well the Grade explains the cube, over every lattice point.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// Mean and largest ΔE of the Grade alone against the cube.
    pub grade_mean: f64,
    pub grade_max: f64,
    /// Mean and largest ΔE of Grade + residual against the cube.
    pub chain_mean: f64,
    pub chain_max: f64,
    /// The residual's lattice size.
    pub residual_size: usize,
    /// `grade_mean` over [`NONLINEAR`]: the sliders explain little.
    pub nonlinear: bool,
}

#[derive(Debug, Clone)]
pub struct Decomposition {
    /// The Grade layer's params (`.lutproj` JSON, rounded to 0.1).
    pub grade: Value,
    /// `base(x) − clamp(grade(x))` on the residual lattice (float32 values).
    pub residual: Cube,
    pub report: Report,
}

/// OKLab ΔE × 100 between two display sRGB colours, both clamped to 0–1
/// (the chain clamps at its end).
pub fn delta_e(a: Rgb, b: Rgb) -> f64 {
    let (p, q) = (srgb_to_oklab(a.map(clamp01)), srgb_to_oklab(b.map(clamp01)));
    100.0 * ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

/// Fitting samples: a grid over the cube, the grey ramp (weighted most) and
/// skin-like colours (weighted next).
fn samples(base: &Cube) -> Vec<(Rgb, [f64; 3], f64)> {
    let mut out = Vec::new();
    let s = (FIT_GRID - 1) as f64;
    for b in 0..FIT_GRID {
        for g in 0..FIT_GRID {
            for r in 0..FIT_GRID {
                let x = [r as f64 / s, g as f64 / s, b as f64 / s];
                let [l, c, h] = lab_to_lch(srgb_to_oklab(x));
                let skin = (25.0..=90.0).contains(&h)
                    && (0.02..=0.16).contains(&c)
                    && (0.35..=0.9).contains(&l);
                out.push((
                    x,
                    srgb_to_oklab(base.sample(x).map(clamp01)),
                    if skin { W_SKIN } else { 1.0 },
                ));
            }
        }
    }
    for i in 0..=64 {
        let v = i as f64 / 64.0;
        let x = [v; 3];
        out.push((x, srgb_to_oklab(base.sample(x).map(clamp01)), W_GREY));
    }
    out
}

/// The Grade's parameters closest to the cube: tone first, then tints,
/// overall saturation, hue and colour per band, then all together.
fn fit_grade(base: &Cube) -> [f64; PARAMS] {
    let set = samples(base);
    let f = |q: &[f64; PARAMS]| -> Vec<f64> {
        let g = fit::grade(q);
        let mut r: Vec<f64> = set
            .par_iter()
            .flat_map_iter(|(x, want, w)| {
                let got = srgb_to_oklab(g.eval(*x).map(clamp01));
                let k = 100.0 * w.sqrt();
                (0..3).map(move |i| k * (got[i] - want[i]))
            })
            .collect();
        r.extend(HSL_HUE.chain(HSL_SAT).map(|i| BAND_PULL * q[i]));
        r
    };
    let mut p = fit::identity();
    let groups = [CURVE, WHEELS, SATURATION, HSL_HUE, HSL_SAT];
    let mut all = Vec::new();
    for range in groups {
        let free: Vec<usize> = range.collect();
        fit::lm(&f, &mut p, &free, 25, 1e-2);
        all.extend(free);
    }
    fit::lm(&f, &mut p, &all, 12, 0.1);
    p
}

/// Fits the Grade, builds the residual and checks the result. Errors when
/// even a 33³ residual can't reproduce the cube (the cube is then kept).
pub fn decompose(base: &Cube) -> Result<Decomposition, DecomposeError> {
    let params = fit_grade(base);
    // The saved Grade is rounded; the residual is made against it.
    let grade = fit::to_json(&params);
    let g = fit::grade_from_json(&grade);
    let n = base.size;
    let points: Vec<Rgb> = (0..n * n * n)
        .map(|i| {
            let s = (n - 1) as f64;
            [
                (i % n) as f64 / s,
                (i / n % n) as f64 / s,
                (i / (n * n)) as f64 / s,
            ]
        })
        .collect();
    let want: Vec<Rgb> = points.iter().map(|&x| base.sample(x)).collect();
    let alone: Vec<f64> = points
        .par_iter()
        .zip(&want)
        .map(|(&x, &w)| delta_e(g.eval(x), w))
        .collect();
    let grade_mean = alone.iter().sum::<f64>() / alone.len() as f64;
    let grade_max = alone.iter().cloned().fold(0.0, f64::max);
    let mut worst = (0, 0.0);
    for size in RESIDUAL_SIZES {
        let mut residual = Cube::from_fn(size, |x| {
            // The residual layer clamps what reaches it (engine `Op::Residual`).
            let (b, a) = (base.sample(x), g.eval(x).map(clamp01));
            [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
        });
        // Stored as float32 (FORMAT.md "residual"): check what will be saved.
        project::base::round_to_f32(&mut residual);
        let chain: Vec<f64> = points
            .par_iter()
            .zip(&want)
            .map(|(&x, &w)| {
                let (a, d) = (g.eval(x).map(clamp01), residual.sample(x));
                delta_e([a[0] + d[0], a[1] + d[1], a[2] + d[2]], w)
            })
            .collect();
        let chain_max = chain.iter().cloned().fold(0.0, f64::max);
        if chain_max <= MAX_DELTA_E {
            return Ok(Decomposition {
                grade,
                residual,
                report: Report {
                    grade_mean,
                    grade_max,
                    chain_mean: chain.iter().sum::<f64>() / chain.len() as f64,
                    chain_max,
                    residual_size: size,
                    nonlinear: grade_mean > NONLINEAR,
                },
            });
        }
        worst = (size, chain_max);
    }
    Err(DecomposeError::DoesNotFit {
        size: worst.0,
        max: worst.1,
    })
}

/// Names of the two layers a decomposition adds.
pub const GRADE_NAME: &str = "Decomposed cube";
pub const RESIDUAL_NAME: &str = "Leftover";

/// The project with its base cube replaced by the decomposition: the pre
/// layers, then the Grade and its residual, then the other layers, so the
/// order of every step is kept. Returns the new layers' ids (Grade,
/// residual).
pub fn replace_base(project: &Project, d: &Decomposition) -> (Project, String, String) {
    let mut next = project
        .pre
        .iter()
        .chain(&project.layers)
        .filter_map(|l| {
            l.get("id")?
                .as_str()?
                .strip_prefix('l')?
                .parse::<u64>()
                .ok()
        })
        .max()
        .unwrap_or(0);
    let mut id = || {
        next += 1;
        format!("l{next}")
    };
    let (gid, rid) = (id(), id());
    let grade = json!({"type": project::layer::GRADE, "id": gid, "name": GRADE_NAME,
                       "enabled": true, "opacity": 1.0, "params": d.grade});
    let residual = json!({"type": project::layer::RESIDUAL, "id": rid, "name": RESIDUAL_NAME,
                          "enabled": true, "opacity": 1.0,
                          "params": {"of": gid, "data": project::base::encode_embedded(&d.residual)}});
    let mut p = project.clone();
    let mut layers = std::mem::take(&mut p.pre);
    layers.push(grade);
    layers.push(residual);
    layers.extend(std::mem::take(&mut p.layers));
    p.layers = layers;
    p.base = project::Base::default();
    (p, gid, rid)
}
