//! M4 acceptance (plan, "Milestones"): point edits move only colours within
//! their radius (ΔE < 0.5 outside 2× radius; here exactly zero), and the
//! banding check passes on 20 random point sets.
//!
//! ΔE is in OKLab units × 100 (the usual scale for "ΔE 0.5"), so the bound
//! outside 2× radius is 0.005 in OKLab distance.

use engine::Look;
use engine::color::{Rgb, srgb_to_oklab};
use engine::points::{RADIUS, SHIFT_C, SHIFT_H, SHIFT_L};
use project::Project;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Rng(u64);

impl Rng {
    /// Uniform in 0..1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
    fn rgb(&mut self) -> Rgb {
        [self.next(), self.next(), self.next()]
    }
}

/// 1–6 points anywhere in the cube, with shifts and radii anywhere in their
/// ranges.
fn random_points(rng: &mut Rng) -> Vec<Value> {
    let n = 1 + (rng.next() * 6.0) as usize;
    (0..n)
        .map(|_| {
            json!({
                "src": rng.rgb(),
                "shift": {
                    "h": rng.range(-SHIFT_H, SHIFT_H),
                    "c": rng.range(-SHIFT_C, SHIFT_C),
                    "l": rng.range(-SHIFT_L, SHIFT_L),
                },
                "radius": rng.range(RADIUS.0, RADIUS.1),
            })
        })
        .collect()
}

fn project(points: &[Value], opacity: f64) -> Project {
    let mut p = Project::new("Points");
    p.layers = vec![json!({"type": "points", "id": "p", "opacity": opacity,
        "params": {"points": points}})];
    p
}

fn de(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (srgb_to_oklab(a), srgb_to_oklab(b));
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt() * 100.0
}

#[test]
fn edits_stay_within_twice_the_radius() {
    let mut rng = Rng(0x5eed_0004);
    for set in 0..20 {
        let points = random_points(&mut rng);
        let look = Look::compile(&project(&points, 1.0)).unwrap();
        let reach: Vec<(Rgb, f64)> = points
            .iter()
            .map(|p| {
                let src: Rgb = serde_json::from_value(p["src"].clone()).unwrap();
                (src, 2.0 * p["radius"].as_f64().unwrap() * 100.0)
            })
            .collect();
        let (mut inside, mut outside) = (0, 0);
        for _ in 0..20_000 {
            let c = rng.rgb();
            if reach.iter().all(|&(src, r)| de(c, src) >= r) {
                let moved = de(look.eval(c), c);
                assert!(moved < 0.5, "set {set}: {c:?} moved by ΔE {moved}");
                outside += 1;
            } else {
                inside += 1;
            }
        }
        assert!(outside > 0 || inside > 0);
    }
}

#[test]
fn random_point_sets_pass_the_banding_check() {
    let mut rng = Rng(0xba4d_0020);
    for set in 0..20 {
        let points = random_points(&mut rng);
        let opacity = rng.range(0.3, 1.0);
        let look = Look::compile(&project(&points, opacity)).unwrap();
        let b = engine::banding::check(|c| look.eval(c));
        assert!(b.ok(), "set {set}: {b:?}\n{points:#?}");
    }
}

/// The picked colour reaches its target when the move fits the radius, also
/// when the layer runs after a base cube.
#[test]
fn picked_colour_reaches_its_target_after_a_base() {
    let src = [0.76, 0.56, 0.46];
    let points = vec![json!({"src": src, "shift": {"h": -8, "c": 0.02, "l": 0.03}, "radius": 0.1})];
    let mut p = project(&points, 1.0);
    p.base = project::Base::cube_file("lift.cube", "0");
    let base = Arc::new(cube_io::Cube::from_fn(17, |c| c.map(|v| 0.02 + 0.96 * v)));
    let look = Look::compile_with_base(&p, Some(base.clone())).unwrap();
    // The point sees the base's output, so pick that colour.
    let input = src.map(|v| (v - 0.02) / 0.96);
    let got = engine::color::lab_to_lch(srgb_to_oklab(look.eval(input)));
    let want = engine::color::lab_to_lch(srgb_to_oklab(base.sample(input)));
    assert!((got[0] - want[0] - 0.03).abs() < 1e-6, "{got:?} {want:?}");
    assert!((got[1] - want[1] - 0.02).abs() < 1e-6);
    assert!((got[2] - want[2] + 8.0).abs() < 1e-4);
}

fn testkit() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../testkit")
}

/// Not an acceptance test: reports how the existing looks score, so the
/// banding warning's false-positive rate is known. Run with `--nocapture`.
#[test]
fn banding_on_existing_looks() {
    let golden = testkit().join("golden");
    let mut looks: Vec<(String, Look)> = Vec::new();
    for entry in std::fs::read_dir(&golden).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "lutproj") {
            let p = Project::load(&path).unwrap();
            let base = p
                .base
                .load(Some(&golden))
                .unwrap()
                .map(|b| Arc::new(b.cube));
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            looks.push((name, Look::compile_with_base(&p, base).unwrap()));
        }
    }
    for entry in std::fs::read_dir(testkit().join("tir/recipes")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&path).unwrap();
            let p = project::tir_recipe::import_tir_recipe(&text)
                .unwrap()
                .project;
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            looks.push((name, Look::compile(&p).unwrap()));
        }
    }
    for (name, look) in looks {
        let b = engine::banding::check(|c| look.eval(c));
        eprintln!(
            "{name:28} spikes {:4}  worst {:.2e}  {} {:?}",
            b.spikes, b.worst, b.path, b.at
        );
    }
}
