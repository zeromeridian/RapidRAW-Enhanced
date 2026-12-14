//! M3 acceptance: any valid test cube imports as a base and exports a valid
//! cube; at its own size, with no layers, the export is the base itself.
//!
//! The test cubes cover what TIR's parser accepts (ASSUMPTIONS V-1): sizes
//! from 2 to above 65, comments, CRLF, lower-case keywords, extra tokens,
//! values outside 0–1 and a non-default domain.
//!
//! Set `LUTSTUDIO_CUBE_DIR` to a folder of real `.cube` files to import
//! every one of them too (the owner's looks are not in the repo).

use cube_io::{Cube, validate_cube, write_cube};
use project::Project;
use project::base::read_cube_file;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("huebend-cube-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn graded(n: usize) -> Cube {
    Cube::from_fn(n, |[r, g, b]| {
        [
            0.04 + 0.92 * r.powf(1.1),
            0.02 + 0.95 * g,
            0.1 + 0.8 * b.sqrt() - 0.05 * r,
        ]
    })
}

/// `(file name, text)` of every test cube.
fn test_cubes() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for n in [2, 3, 17, 32, 33, 64, 65, 66] {
        out.push((format!("graded-{n}.cube"), write_cube(&graded(n), &[])));
    }
    let mut id = Cube::identity(33);
    id.title = Some("identity".into());
    out.push(("identity-33.cube".into(), write_cube(&id, &["identity"])));
    let orient = Cube::from_fn(17, |[r, g, b]| [r, g * 0.92, b * 0.75]);
    out.push(("orientation-17.cube".into(), write_cube(&orient, &[])));

    let lines = |n: usize, f: &dyn Fn([f64; 3]) -> String| -> String {
        let c = Cube::identity(n);
        c.data.iter().map(|&p| f(p)).collect()
    };
    out.push((
        "crlf-comments.cube".into(),
        format!(
            "# made elsewhere\r\nTITLE \"Some look\"\r\n\r\nDOMAIN_MIN 0 0 0\r\nDOMAIN_MAX 1 1 1\r\nLUT_3D_SIZE 5\r\n{}",
            lines(5, &|[r, g, b]| format!("{r:.4} {g:.4} {b:.4}\r\n"))
        ),
    ));
    out.push((
        "lower-case-extras.cube".into(),
        format!(
            "title \"x\"\nlut_3d_input_range 0 1\nlut_3d_size 4 extra\n{}",
            lines(4, &|[r, g, b]| format!("  {r} {g}\t{b} 1.0  \n# note\n"))
        ),
    ));
    out.push((
        "out-of-range.cube".into(),
        format!(
            "LUT_3D_SIZE 3\n{}",
            lines(3, &|[r, g, b]| format!(
                "{} {} {}\n",
                r * 1.3 - 0.1,
                g,
                b * 0.5
            ))
        ),
    ));
    out.push((
        "domain.cube".into(),
        format!(
            "DOMAIN_MIN 0 0 0\nDOMAIN_MAX 2 2 2\nLUT_3D_SIZE 2\n{}",
            lines(2, &|[r, g, b]| format!("{r} {g} {b}\n"))
        ),
    ));
    out
}

/// Imports `path` as the base of a new project and checks its exports.
fn import_and_export(path: &Path) {
    let name = path.display();
    let loaded = read_cube_file(path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut p = Project::new("Imported");
    p.base = project::Base::cube_file(&path.display().to_string(), &loaded.sha256);
    let base = p
        .base
        .load(None)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .unwrap();
    assert_eq!(base.cube, loaded.cube);
    let base = Arc::new(base.cube);
    // 17³, and the base's own size when Export offers it.
    let mut sizes = vec![17];
    if base.size != 17 && engine::EXPORT_SIZES.contains(&base.size) {
        sizes.push(base.size);
    }
    for size in sizes {
        p.export.size = size;
        let text = engine::export_cube_with_base(&p, Some(base.clone()))
            .unwrap_or_else(|e| panic!("{name} at {size}: {e}"));
        let v = validate_cube(&text);
        assert!(
            v.is_ok() && v.warnings.is_empty(),
            "{name} at {size}: {v:?}"
        );
        if size == base.size {
            let out = cube_io::parse_cube(&text).unwrap();
            for (i, (got, want)) in out.data.iter().zip(&base.data).enumerate() {
                for k in 0..3 {
                    let want = want[k].clamp(0.0, 1.0);
                    assert!(
                        (got[k] - want).abs() <= 5e-7,
                        "{name}: entry {i} {got:?} vs {want}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_valid_test_cube_imports() {
    let dir = temp_dir();
    for (file, text) in test_cubes() {
        let path = dir.join(&file);
        std::fs::write(&path, &text).unwrap();
        import_and_export(&path);
        let warnings = read_cube_file(&path).unwrap().warnings;
        let expect_warning = matches!(
            file.as_str(),
            "graded-66.cube" | "lower-case-extras.cube" | "domain.cube"
        );
        assert_eq!(!warnings.is_empty(), expect_warning, "{file}: {warnings:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cubes_in_lutstudio_cube_dir_import() {
    let Some(dir) = std::env::var_os("LUTSTUDIO_CUBE_DIR") else {
        eprintln!("LUTSTUDIO_CUBE_DIR not set; skipping real cubes");
        return;
    };
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).expect("LUTSTUDIO_CUBE_DIR") {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("cube"))
        {
            import_and_export(&path);
            seen += 1;
        }
    }
    eprintln!("imported {seen} cubes from {}", Path::new(&dir).display());
    assert!(seen > 0, "no .cube files in LUTSTUDIO_CUBE_DIR");
}
