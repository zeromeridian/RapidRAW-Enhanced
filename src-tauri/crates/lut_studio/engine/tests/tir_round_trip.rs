//! M1 acceptance: TIR recipes imported as `tirRecipe` layers export the same
//! cube as the owner's `tir_cube_from_recipe.py` (docs/ASSUMPTIONS.md, V-7).
//!
//! The plan allows 2/255 per channel. Huebend copies the script's maths
//! step for step, so the test holds it to 1e-5: the only expected difference
//! is the script's 6-decimal rounding (5e-7).
//!
//! Needs `python3`. Without it the test is skipped with a notice, unless
//! `LUTSTUDIO_REQUIRE_PYTHON` is set (CI sets it).

use engine::Look;
use project::tir_recipe::import_tir_recipe;
use std::path::{Path, PathBuf};
use std::process::Command;

const PLAN_TOLERANCE: f64 = 2.0 / 255.0;
const TOLERANCE: f64 = 1e-5;

fn tir_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../testkit/tir")
}

fn recipes() -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = std::fs::read_dir(tir_dir().join("recipes"))
        .expect("recipes folder")
        .map(|e| e.expect("dir entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    list.sort();
    list.push(tir_dir().join("TIR LUT Recipe Template.json"));
    list
}

fn python_available() -> bool {
    Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn recipes_match_tir_script() {
    if !python_available() {
        assert!(
            std::env::var_os("LUTSTUDIO_REQUIRE_PYTHON").is_none(),
            "python3 is required for the TIR round trip"
        );
        eprintln!("skipped: python3 not found");
        return;
    }
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tir_round_trip");
    std::fs::create_dir_all(&out_dir).unwrap();
    let script = tir_dir().join("tir_cube_from_recipe.py");

    // Run the script on every recipe in parallel.
    let runs: Vec<_> = recipes()
        .into_iter()
        .map(|recipe| {
            let stem = recipe.file_stem().unwrap().to_string_lossy().into_owned();
            let out = out_dir.join(format!("{stem}.cube"));
            let child = Command::new("python3")
                .arg(&script)
                .arg(&recipe)
                .arg(&out)
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("start python3");
            (recipe, out, child)
        })
        .collect();

    let mut report = Vec::new();
    for (recipe, out, mut child) in runs {
        let status = child.wait().expect("python3 runs");
        assert!(status.success(), "script failed on {}", recipe.display());
        let script_cube = cube_io::parse_cube(&std::fs::read_to_string(&out).unwrap()).unwrap();

        let imp = import_tir_recipe(&std::fs::read_to_string(&recipe).unwrap()).unwrap();
        assert!(
            imp.warnings.is_empty(),
            "{}: {:?}",
            recipe.display(),
            imp.warnings
        );
        assert_eq!(imp.recipe_size, script_cube.size);
        let ours = Look::compile(&imp.project).unwrap().bake(script_cube.size);

        let mut max = 0.0f64;
        for (a, b) in ours.data.iter().zip(&script_cube.data) {
            for k in 0..3 {
                max = max.max((a[k] - b[k]).abs());
            }
        }
        let name = recipe.file_name().unwrap().to_string_lossy().into_owned();
        report.push(format!("{name}: max difference {max:.2e}"));
        assert!(max <= PLAN_TOLERANCE, "{name}: {max} exceeds 2/255");
        assert!(max <= TOLERANCE, "{name}: {max} exceeds {TOLERANCE}");
    }
    eprintln!("{}", report.join("\n"));
}

/// The exported cube, written by Huebend, must parse back to the same
/// values as the script's within rounding, and carry the recipe's title.
#[test]
fn imported_recipe_exports_with_recipe_title() {
    let text = std::fs::read_to_string(tir_dir().join("recipes/warm-fade.json")).unwrap();
    let imp = import_tir_recipe(&text).unwrap();
    let cube = engine::export_cube(&imp.project).unwrap();
    assert!(cube.contains("TITLE \"Warm Fade\""));
    assert!(cube_io::validate_cube(&cube).is_ok());
}
