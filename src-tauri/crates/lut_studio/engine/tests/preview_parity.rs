//! Preview parity (M2 acceptance, as decided 2026-12-09; see HANDOFF.md):
//! once a slider is released, the preview shows the photo through a float
//! lattice from `Look::bake_f32` at the project's export size, sampled
//! tetrahedrally as TIR does. At random colours it must stay within 1/1023
//! of what TIR shows with the exported `.cube`, at every export size.
//!
//! A second test holds 65³ (the default export size) close to the exact
//! `Look::eval`: no lattice can match the maths exactly between its points.
//!
//! The shader's own float arithmetic is checked on the GPU by the app's
//! "Check preview accuracy" action.

use cube_io::Cube;
use engine::Look;
use project::Project;
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Base = Option<Arc<Cube>>;

const TOLERANCE: f64 = 1.0 / 1023.0;
/// 65³ against the exact maths, for realistic looks: measured 2026-12-09 at
/// most 4.4/1023 (deep-contrast.json).
const LATTICE_TOLERANCE: f64 = 5.0 / 1023.0;
/// Controls at the ends of their ranges, with near-vertical curves: no
/// lattice follows it closely (~600/1023 at 65³), so it is left out of the
/// lattice test only.
const EXTREME: &str = "range-limits.json";
/// Projects with a base cube (M3) are held to parity only. Their post
/// layers clip at the gamut edge, where no lattice follows the exact maths
/// closely: `base-file.lutproj` measures 9.4/1023 (its shadows wheel alone,
/// without the base, already 9.0/1023). See HANDOFF, M3 notes.
const BASE_PREFIX: &str = "base-";
/// Point edits (M4) are held to parity only too: the golden project's sky
/// point pushes saturated blues past the gamut edge, where they clip, and
/// measures 5.8/1023 against the exact maths (2026-12-09).
const POINTS_PREFIX: &str = "points-";
/// Blend modes too: a luminosity layer brightens saturated colours while
/// keeping their hue and colour, which pushes them past the gamut edge;
/// `blend-modes.lutproj` measures 11.3/1023 there, at a saturated orange
/// (2026-12-10). Banding check clean.
const BLEND_PREFIX: &str = "blend-";
/// Tone range goldens: parity only, like the blend ones. `tone-range.lutproj`
/// measures 7.9/1023 at a dark saturated blue, where its layers clip at the
/// gamut edge; the same layers without ranges measure 20.9/1023, so the
/// range isn't the cause (2026-12-10). Banding check clean.
const RANGE_PREFIX: &str = "tone-range";

fn testkit() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../testkit")
}

fn projects() -> Vec<(String, Project, Base)> {
    let mut out = Vec::new();
    let golden = testkit().join("golden");
    for entry in std::fs::read_dir(&golden).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "lutproj") {
            let p = Project::load(&path).unwrap();
            let base = p
                .base
                .load(Some(&golden))
                .unwrap()
                .map(|b| Arc::new(b.cube));
            out.push((path.display().to_string(), p, base));
        }
    }
    for entry in std::fs::read_dir(testkit().join("tir/recipes")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&path).unwrap();
            let p = project::tir_recipe::import_tir_recipe(&text)
                .unwrap()
                .project;
            out.push((path.display().to_string(), p, None));
        }
    }
    out
}

/// A lattice as a cube: f32 values, as the GPU gets them.
fn preview_cube(look: &Look, n: usize) -> Cube {
    let data = look.bake_f32(n);
    let mut cube = Cube::identity(n);
    for (v, c) in cube.data.iter_mut().zip(data.as_chunks::<3>().0) {
        *v = c.map(f64::from);
    }
    cube
}

/// Largest channel difference between `a` and `b` at random colours, and
/// where.
fn max_error(
    samples: usize,
    a: impl Fn([f64; 3]) -> [f64; 3],
    b: impl Fn([f64; 3]) -> [f64; 3],
) -> (f64, [f64; 3]) {
    let mut s = 0x2545_F491_4F6C_DD1D_u64;
    let mut worst = (0.0, [0.0; 3]);
    for _ in 0..samples {
        let mut p = [0.0; 3];
        for v in &mut p {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            *v = (s >> 11) as f64 / (1u64 << 53) as f64;
        }
        let (x, y) = (a(p), b(p));
        for k in 0..3 {
            let d = (x[k] - y[k]).abs();
            if d > worst.0 {
                worst = (d, p);
            }
        }
    }
    worst
}

#[test]
fn preview_matches_the_exported_cube() {
    let all = projects();
    assert!(all.len() >= 9, "golden projects or recipes missing");
    let mut failures = Vec::new();
    for (name, mut project, base) in all {
        for size in [17, 33, 65] {
            project.export.size = size;
            let look = Look::compile_with_base(&project, base.clone()).unwrap();
            let preview = preview_cube(&look, size);
            let text = engine::export_cube_with_base(&project, base.clone()).unwrap();
            let exported = cube_io::parse_cube(&text).unwrap();
            let (err, at) = max_error(5_000, |p| preview.sample(p), |p| exported.sample(p));
            if err > TOLERANCE {
                failures.push(format!(
                    "{name} at {size}³: {:.3}/1023 at {at:?}",
                    err * 1023.0
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "preview vs export:\n{}",
        failures.join("\n")
    );
}

#[test]
fn lattice_65_stays_close_to_the_exact_look() {
    let mut failures = Vec::new();
    for (name, project, base) in projects() {
        let file = Path::new(&name).file_name().unwrap().to_string_lossy();
        if name.ends_with(EXTREME)
            || file.starts_with(BASE_PREFIX)
            || file.starts_with(POINTS_PREFIX)
            || file.starts_with(BLEND_PREFIX)
            || file.starts_with(RANGE_PREFIX)
        {
            continue;
        }
        let look = Look::compile_with_base(&project, base).unwrap();
        let lattice = preview_cube(&look, 65);
        let (err, at) = max_error(20_000, |p| lattice.sample(p), |p| look.eval(p));
        eprintln!("{:>6.3}/1023  {name}", err * 1023.0);
        if err > LATTICE_TOLERANCE {
            failures.push(format!("{name}: {:.3}/1023 at {at:?}", err * 1023.0));
        }
    }
    assert!(
        failures.is_empty(),
        "65³ vs exact look:\n{}",
        failures.join("\n")
    );
}
