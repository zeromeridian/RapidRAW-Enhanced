//! M6 acceptance (docs/PLAN.md): decomposition of synthetic cubes. A cube a
//! Grade can make is explained by the Grade; a non-linear one keeps its
//! leftovers in the residual and is reported as such; Grade + residual
//! reproduce every cube within ΔE 0.5, or the cube is kept.

use cube_io::Cube;
use decompose::{DecomposeError, MAX_DELTA_E, decompose, delta_e};
use engine::Rgb;
use engine::color::{lab_to_lch, lch_to_lab, oklab_to_srgb, srgb_to_oklab};
use engine::grade::Grade;
use project::layer::GradeParams;
use serde_json::json;
use std::time::Instant;

fn grade_cube(n: usize, params: serde_json::Value) -> Cube {
    let gp: GradeParams = serde_json::from_value(params).unwrap();
    let g = Grade::new(&gp).unwrap();
    let mut c = Cube::from_fn(n, |x| g.eval(x).map(|v| v.clamp(0.0, 1.0)));
    project::base::round_to_f32(&mut c);
    c
}

/// Grade + residual at `x`, as the engine applies them.
fn chain(d: &decompose::Decomposition, x: Rgb) -> Rgb {
    let g = matcher::fit::grade_from_json(&d.grade);
    let (a, r) = (g.eval(x).map(|v| v.clamp(0.0, 1.0)), d.residual.sample(x));
    [a[0] + r[0], a[1] + r[1], a[2] + r[2]]
}

fn check_every_lattice_point(base: &Cube, d: &decompose::Decomposition) {
    let n = base.size;
    let s = (n - 1) as f64;
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let x = [r as f64 / s, g as f64 / s, b as f64 / s];
                let e = delta_e(chain(d, x), base.at(r, g, b));
                assert!(e <= MAX_DELTA_E, "ΔE {e} at {x:?}");
            }
        }
    }
}

#[test]
fn a_grade_made_cube_is_explained_by_the_grade() {
    let base = grade_cube(
        33,
        json!({"saturation": 15, "curves": {"luma": [[0, 12], [128, 136], [255, 240]]},
               "wheels": {"shadows": {"hue": 220, "strength": 30}, "highlights": {"hue": 60, "strength": 25}}}),
    );
    let t = Instant::now();
    let d = decompose(&base).unwrap();
    let secs = t.elapsed().as_secs_f64();
    eprintln!("{:?} in {secs:.2} s; grade {}", d.report, d.grade);
    assert!(d.report.grade_mean < 1.0, "{:?}", d.report);
    assert!(!d.report.nonlinear);
    check_every_lattice_point(&base, &d);
    // The Grade carries the look: it isn't left to the residual.
    assert!(
        d.grade.get("curves").is_some() && d.grade.get("wheels").is_some(),
        "{}",
        d.grade
    );
    // Saturation goes to the global slider, not every band.
    let sat = d.grade["saturation"].as_f64().unwrap_or(0.0);
    assert!((sat - 15.0).abs() < 3.0, "{}", d.grade);
    assert!(secs < 20.0, "took {secs:.1} s");
}

#[test]
fn identity_decomposes_to_nothing() {
    let base = Cube::identity(17);
    let d = decompose(&base).unwrap();
    assert!(d.report.grade_max < 0.2, "{:?}", d.report);
    assert!(
        d.residual
            .data
            .iter()
            .all(|v| v.iter().all(|x| x.abs() < 2e-3))
    );
    check_every_lattice_point(&base, &d);
}

/// A look no Grade can make: hue twisted with lightness and a channel
/// cross-mix, like a film emulation.
fn twisted(x: Rgb) -> Rgb {
    let [l, c, h] = lab_to_lch(srgb_to_oklab(x));
    let lab = lch_to_lab([l, c * (0.7 + 0.6 * l), h + 40.0 * (1.0 - l) * (1.0 - l)]);
    let y = oklab_to_srgb(lab);
    let mixed = [
        0.85 * y[0] + 0.15 * y[1],
        0.9 * y[1] + 0.1 * y[2] * y[0],
        0.8 * y[2] + 0.2 * y[0] * y[1],
    ];
    mixed.map(|v| v.clamp(0.0, 1.0))
}

#[test]
fn a_non_linear_cube_keeps_its_leftovers_and_says_so() {
    let mut base = Cube::from_fn(33, twisted);
    project::base::round_to_f32(&mut base);
    let d = decompose(&base).unwrap();
    eprintln!("{:?}", d.report);
    assert!(d.report.grade_mean > 0.5, "{:?}", d.report);
    assert!(d.report.chain_max <= MAX_DELTA_E);
    check_every_lattice_point(&base, &d);
}

#[test]
fn a_cube_too_rough_for_a_33_residual_is_kept() {
    // Fine ripples on a 65³ cube: a 33³ residual can't follow them.
    let mut base = Cube::from_fn(65, |x| {
        // Period 4 lattice steps: peaks on odd points, between a 33³ lattice.
        let w = 0.08 * (x[0] * 32.0 * std::f64::consts::PI).sin();
        [x[0] + w, x[1], x[2] - w].map(|v| v.clamp(0.0, 1.0))
    });
    project::base::round_to_f32(&mut base);
    match decompose(&base) {
        Err(DecomposeError::DoesNotFit { size, max }) => {
            assert_eq!(size, 33);
            assert!(max > MAX_DELTA_E);
        }
        Ok(d) => panic!("should not fit: {:?}", d.report),
    }
}

#[test]
fn decomposition_is_deterministic() {
    let base = grade_cube(17, json!({"saturation": -20, "hsl": {"blue": {"hue": 30}}}));
    let (a, b) = (decompose(&base).unwrap(), decompose(&base).unwrap());
    assert_eq!(a.grade, b.grade);
    assert_eq!(a.residual.data, b.residual.data);
}

#[test]
fn the_new_project_exports_the_same_cube() {
    use engine::Look;
    use std::sync::Arc;
    let base = Arc::new(Cube::from_fn(17, twisted));
    let mut p = project::Project::new("t");
    p.base = project::Base::cube_file("look.cube", "00");
    p.pre = vec![json!({"type": "grade", "id": "l1", "params": {"contrast": 10}})];
    p.layers = vec![json!({"type": "grade", "id": "l2", "params": {"saturation": -10}})];
    let before = Look::compile_with_base(&p, Some(base.clone())).unwrap();
    let d = decompose(&base).unwrap();
    let (q, gid, rid) = decompose::replace_base(&p, &d);
    assert_eq!((gid.as_str(), rid.as_str()), ("l3", "l4"));
    assert!(q.pre.is_empty());
    let ids: Vec<&str> = q.layers.iter().map(|l| l["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["l1", "l3", "l4", "l2"]);
    assert_eq!(q.base.kind, project::BaseKind::None);
    let after = Look::compile(&q).unwrap();
    // Every lattice point of the base, through the whole chain.
    let mut worst: f64 = 0.0;
    for i in 0..17 * 17 * 17 {
        let x = [
            (i % 17) as f64 / 16.0,
            (i / 17 % 17) as f64 / 16.0,
            (i / 289) as f64 / 16.0,
        ];
        worst = worst.max(delta_e(before.eval(x), after.eval(x)));
    }
    // The pre layer's contrast moves colours off the lattice, so this is
    // looser than at the lattice points themselves.
    assert!(worst < 1.0, "worst ΔE {worst}");
    // And it survives a save: the JSON round trip exports identically.
    let text = serde_json::to_string(&q).unwrap();
    let back: project::Project = serde_json::from_str(&text).unwrap();
    assert_eq!(
        engine::export_cube(&back).unwrap(),
        engine::export_cube(&q).unwrap()
    );
}
