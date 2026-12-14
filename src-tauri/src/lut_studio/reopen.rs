//! Opening, saving and exporting LUT Studio projects, ported from Huebend's command tests
//! (`src-tauri/src/commands.rs`). ThisIsRAW reads JSON without serde_json's `float_roundtrip`
//! (`LUT_STUDIO_PLAN.md` Hazard 3), and every number a project stores must still read back
//! bit for bit, or a reopened project exports a different cube.

use super::base::{self, BaseCache};
use super::{
    ExportOutcome, export_lut, export_text, export_to, layer_defaults, load, save, sibling_project,
};
use super::{PROJECT_EXT, with_extension};
use project::Project;
use std::path::{Path, PathBuf};

fn testkit() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/lut_studio/testkit")
}

/// Exports `project`, saves it, reopens it and exports again: the two cubes must be
/// byte-identical, and saving the reopened project must write the same file.
fn assert_reopen_identical(folder: &Path, label: &str, project: &Project, cache: &BaseCache) {
    let path = folder.join("look.lutproj");
    let before = export_text(project, cache).unwrap_or_else(|e| panic!("{label}: {e}"));
    save(&path, project, cache).unwrap();
    let reopened = load(&path, cache).unwrap().project;
    assert!(
        export_text(&reopened, cache).unwrap() == before,
        "{label}: reopened project exports differently"
    );
    let first = std::fs::read(&path).unwrap();
    save(&path, &reopened, cache).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        first,
        "{label}: resave differs"
    );
}

#[test]
fn extensions_are_added_once() {
    assert_eq!(with_extension("a".into(), "cube"), PathBuf::from("a.cube"));
    assert_eq!(
        with_extension("a.CUBE".into(), "cube"),
        PathBuf::from("a.CUBE")
    );
    assert_eq!(
        with_extension("a.b".into(), "cube"),
        PathBuf::from("a.b.cube")
    );
}

#[test]
fn save_open_and_export_round_trip() {
    let cache = BaseCache::default();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("look.lutproj");
    let mut project = Project::new("Round Trip");
    project.export.size = 17;
    save(&path, &project, &cache).unwrap();
    let opened = load(&path, &cache).unwrap();
    assert_eq!(opened.project, project);
    assert!(opened.unknown_keys.is_empty());

    let cube_path = folder.path().join("look.cube");
    let warnings = export_to(&cube_path, &opened.project, &cache).unwrap();
    assert!(warnings.is_empty());
    let first = std::fs::read_to_string(&cube_path).unwrap();
    assert!(cube_io::validate_cube(&first).is_ok());

    // Reopening and re-exporting gives a byte-identical cube.
    export_to(&cube_path, &load(&path, &cache).unwrap().project, &cache).unwrap();
    assert_eq!(std::fs::read_to_string(&cube_path).unwrap(), first);
}

#[test]
fn reopened_projects_export_byte_identical() {
    let cache = BaseCache::default();
    let folder = tempfile::tempdir().unwrap();
    let mut seen = 0;
    for entry in std::fs::read_dir(testkit().join("golden")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "lutproj") {
            // Opened as the module opens it: base paths become absolute.
            let project = load(&path, &cache).unwrap().project;
            let label = path.display().to_string();
            assert_reopen_identical(folder.path(), &label, &project, &cache);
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
            assert_reopen_identical(folder.path(), &label, &project, &cache);
            seen += 1;
        }
    }
    assert!(seen >= 11, "golden projects or recipes missing ({seen})");
}

/// Slider drags give arbitrary doubles; every one must survive a save and reopen bit for bit,
/// or the export's project hash changes.
#[test]
fn arbitrary_slider_values_survive_reopen() {
    let cache = BaseCache::default();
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
        save(&path, &project, &cache).unwrap();
        assert_eq!(
            load(&path, &cache).unwrap().project,
            project,
            "round {round}"
        );
        let label = format!("round {round}");
        assert_reopen_identical(folder.path(), &label, &project, &cache);
    }
}

#[test]
fn opening_reports_unknown_keys() {
    let cache = BaseCache::default();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.lutproj");
    std::fs::write(
        &path,
        r#"{"format":"Huebend project","version":1,"fromTheFuture":1}"#,
    )
    .unwrap();
    assert_eq!(
        load(&path, &cache).unwrap().unknown_keys,
        vec!["fromTheFuture"]
    );
}

#[test]
fn defaults_cover_both_layer_types() {
    let defaults = layer_defaults();
    assert_eq!(defaults["grade"]["contrast"], 0.0);
    assert_eq!(defaults["tirRecipe"]["gamma"][0], 1.0);
}

#[test]
fn saved_photo_paths_are_relative() {
    let cache = BaseCache::default();
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path();
    let path = dir.join("look.lutproj");
    let mut project = Project::new("Photos");
    project.preview.images = vec![dir.join("shots/a.jpg").display().to_string()];
    project.references = vec![
        serde_json::json!({"path": dir.join("refs/r.png").display().to_string(), "group": "Dusk"}),
    ];
    save(&path, &project, &cache).unwrap();
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(raw.contains("\"shots/a.jpg\""), "{raw}");
    assert!(raw.contains("\"refs/r.png\""), "{raw}");
    assert_eq!(load(&path, &cache).unwrap().project, project);
}

#[test]
fn export_errors_are_messages() {
    let mut project = Project::new("x");
    project.export.size = 5;
    let err = export_to(
        Path::new("/nonexistent/x.cube"),
        &project,
        &BaseCache::default(),
    )
    .unwrap_err();
    assert!(err.contains("17–65"), "{err}");
}

#[test]
fn base_cube_import_save_reopen_and_change() {
    let cache = BaseCache::default();
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path();
    let cube_path = dir.join("cubes/teal.cube");
    std::fs::create_dir_all(cube_path.parent().unwrap()).unwrap();
    let cube = cube_io::Cube::from_fn(9, |[r, g, b]| [r * 0.9, g, 0.1 + b * 0.8]);
    std::fs::write(&cube_path, cube_io::write_cube(&cube, &[])).unwrap();

    let loaded = project::base::read_cube_file(&cube_path).unwrap();
    let mut project = Project::new("Base");
    project.export.size = 17;
    project.base = project::Base::cube_file(&cube_path.display().to_string(), &loaded.sha256);
    project
        .pre
        .push(serde_json::json!({"type": "grade", "id": "p1", "params": {"saturation": 10}}));
    let path = dir.join("look.lutproj");
    assert_reopen_identical(dir, "file base", &project, &cache);
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(raw.contains("\"cubes/teal.cube\""), "{raw}");

    // Embedded: the saved file carries the data, the UI's copy doesn't.
    let mut embedded = project.clone();
    embedded.base.embedded = Some(base::HELD.into());
    assert_reopen_identical(dir, "embedded base", &embedded, &cache);
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(raw.len() > 9 * 9 * 9 * 12, "embedded data missing");
    // Same cube either way, so the same export, comment line included (it hashes the look,
    // not how the base is stored).
    assert_eq!(
        export_text(&project, &cache).unwrap(),
        export_text(&embedded, &cache).unwrap()
    );
    // It opens without the file, even in a new session.
    std::fs::remove_file(&cube_path).unwrap();
    let fresh = BaseCache::default();
    let opened = load(&path, &fresh).unwrap().project;
    assert_eq!(opened.base.embedded.as_deref(), Some(base::HELD));
    assert!(export_text(&opened, &fresh).is_ok());

    // The file base, now missing: reported, and export refuses.
    assert_eq!(base::status(&project, &fresh).state, "missing");
    assert!(
        export_text(&project, &fresh)
            .unwrap_err()
            .contains("not found")
    );
}

/// Export writes the cube and its project into the group, asks before replacing, and the
/// project beside the cube opens to the same look.
#[test]
fn exports_into_a_lut_group_with_the_project_beside_it() {
    let cache = BaseCache::default();
    let folder = tempfile::tempdir().unwrap();
    let luts = folder.path();
    let golden = testkit().join("golden");
    let source = std::fs::read_dir(&golden)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|e| e == PROJECT_EXT))
        .unwrap();
    let project = load(&source, &cache).unwrap().project;

    let ExportOutcome::Exported { path, .. } =
        export_lut(luts, &project, "Warm: Dusk", "Film", false, &cache).unwrap()
    else {
        panic!("first export found an existing LUT");
    };
    let cube_path = luts.join("Film").join("Warm_ Dusk.cube");
    assert_eq!(Path::new(&path), cube_path);
    let cube = std::fs::read_to_string(&cube_path).unwrap();
    assert_eq!(cube, export_text(&project, &cache).unwrap());
    let beside_path = sibling_project(&cube_path).unwrap();
    assert_eq!(beside_path, cube_path.with_extension(PROJECT_EXT));
    assert_eq!(sibling_project(&luts.join("Film").join("Other.cube")), None);
    let beside = load(&beside_path, &cache).unwrap().project;
    assert_eq!(export_text(&beside, &cache).unwrap(), cube);

    assert!(matches!(
        export_lut(luts, &project, "Warm: Dusk", "Film", false, &cache).unwrap(),
        ExportOutcome::Exists { .. }
    ));
    assert!(matches!(
        export_lut(luts, &project, "Warm: Dusk", "Film", true, &cache).unwrap(),
        ExportOutcome::Exported { .. }
    ));
    assert!(export_lut(luts, &project, "..", "", false, &cache).is_err());
}
