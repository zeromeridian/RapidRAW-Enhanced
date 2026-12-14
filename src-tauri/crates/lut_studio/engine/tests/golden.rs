//! Golden exports: every `crates/testkit/golden/*.lutproj` must export a
//! byte-identical `.cube` (`base-*` ones with an embedded base cube or one
//! from a file next to them). The expected SHA-256 of each export is in
//! `crates/testkit/golden/exports.sha256` (hashes instead of 100 KB cubes).
//!
//! After an intended change to the maths, regenerate the hashes with
//! `UPDATE_GOLDEN=1 cargo test -p engine --test golden` and say why in the
//! commit. On a mismatch the actual cube is written next to the test binary's
//! temp folder for inspection.

use project::Project;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../testkit/golden")
}

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn exports() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(golden_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "lutproj") {
            continue;
        }
        let project = Project::load(&path).unwrap();
        // Base cubes: embedded, or files next to the project.
        let base = project
            .base
            .load(Some(&golden_dir()))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .map(|b| Arc::new(b.cube));
        let text = engine::export_cube_with_base(&project, base)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        out.insert(name, text);
    }
    out
}

#[test]
fn golden_projects_export_byte_identical() {
    let list = golden_dir().join("exports.sha256");
    let actual = exports();
    assert!(actual.len() >= 5, "golden projects missing");
    let lines: String = actual
        .iter()
        .map(|(name, text)| format!("{}  {name}\n", sha256(text)))
        .collect();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&list, &lines).unwrap();
        eprintln!("updated {}", list.display());
        return;
    }
    let expected =
        std::fs::read_to_string(&list).expect("exports.sha256 (run with UPDATE_GOLDEN=1)");
    if expected != lines {
        let dump = Path::new(env!("CARGO_TARGET_TMPDIR")).join("golden-actual");
        std::fs::create_dir_all(&dump).unwrap();
        for (name, text) in &actual {
            std::fs::write(dump.join(name).with_extension("cube"), text).unwrap();
        }
        panic!(
            "golden exports changed.\nexpected:\n{expected}\nactual:\n{lines}\nactual cubes: {}",
            dump.display()
        );
    }
}

#[test]
fn golden_exports_are_valid() {
    for (name, text) in exports() {
        let v = cube_io::validate_cube(&text);
        assert!(v.is_ok() && v.warnings.is_empty(), "{name}: {v:?}");
    }
}
