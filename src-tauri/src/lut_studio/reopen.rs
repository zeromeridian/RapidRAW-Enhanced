//! Saving, reopening and re-exporting LUT Studio projects inside ThisIsRAW, ported from
//! Huebend's app tests (`reopened_projects_export_byte_identical`,
//! `arbitrary_slider_values_survive_reopen`). ThisIsRAW reads JSON without serde_json's
//! `float_roundtrip` (`LUT_STUDIO_PLAN.md` Hazard 3), and every number a project stores must
//! still read back bit for bit, or a reopened project exports a different cube.

use project::Project;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn testkit() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/lut_studio/testkit")
}

/// The project's `.cube` text, with a linked base cube read relative to `base_dir`.
fn export(project: &Project, base_dir: &Path) -> String {
    let base = project
        .base
        .load(Some(base_dir))
        .unwrap()
        .map(|base| Arc::new(base.cube));
    engine::export_cube_with_base(project, base).unwrap()
}

/// Exports `project`, saves it, reopens it and exports again: the two cubes must be
/// byte-identical, and saving the reopened project must write the same file.
fn assert_reopen_identical(folder: &Path, label: &str, project: &Project, base_dir: &Path) {
    let path = folder.join("look.lutproj");
    let before = export(project, base_dir);
    project.save(&path).unwrap();
    let reopened = Project::load(&path).unwrap();
    assert!(
        export(&reopened, base_dir) == before,
        "{label}: reopened project exports differently"
    );
    let first = std::fs::read(&path).unwrap();
    reopened.save(&path).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        first,
        "{label}: resave differs"
    );
}

#[test]
fn reopened_projects_export_byte_identical() {
    let folder = tempfile::tempdir().unwrap();
    let golden = testkit().join("golden");
    let mut seen = 0;
    for entry in std::fs::read_dir(&golden).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "lutproj") {
            let project = Project::load(&path).unwrap();
            let label = path.display().to_string();
            assert_reopen_identical(folder.path(), &label, &project, &golden);
            seen += 1;
        }
    }
    for entry in std::fs::read_dir(testkit().join("tir/recipes")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&path).unwrap();
            let project = project::tir_recipe::import_tir_recipe(&text)
                .unwrap()
                .project;
            let label = path.display().to_string();
            assert_reopen_identical(folder.path(), &label, &project, &golden);
            seen += 1;
        }
    }
    assert!(seen >= 11, "golden projects or recipes missing ({seen})");
}

/// Slider drags give arbitrary doubles; every one must survive a save and reopen bit for bit,
/// or the export's project hash changes.
#[test]
fn arbitrary_slider_values_survive_reopen() {
    let folder = tempfile::tempdir().unwrap();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        // Uniform in -100..100 with all 52 mantissa bits in play.
        (state >> 11) as f64 / (1u64 << 53) as f64 * 200.0 - 100.0
    };
    for round in 0..50 {
        let mut project = Project::new("Floats");
        project.export.size = 17;
        let mut layer = serde_json::json!({
            "type": "grade", "name": "g", "opacity": 1.0, "params": {
                "contrast": 0.0, "saturation": 0.0,
                "wheels": {"shadows": {"hue": 0.0, "strength": 0.0, "lightness": 0.0}},
            }
        });
        layer["opacity"] = (next().abs() / 100.0).into();
        layer["params"]["contrast"] = next().into();
        layer["params"]["saturation"] = next().into();
        layer["params"]["wheels"]["shadows"]["hue"] = (next() + 100.0).into();
        layer["params"]["wheels"]["shadows"]["strength"] = next().abs().into();
        layer["params"]["wheels"]["shadows"]["lightness"] = next().into();
        project.layers.push(layer);
        let path = folder.path().join("f.lutproj");
        project.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), project, "round {round}");
        let label = format!("round {round}");
        assert_reopen_identical(folder.path(), &label, &project, folder.path());
    }
}
