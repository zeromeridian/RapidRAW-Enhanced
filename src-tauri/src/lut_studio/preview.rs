//! The lattice bake behind the preview, the accuracy check's test colours, and file paths
//! (photos, base cube) relative to the project file. Adapted from Huebend's
//! `src-tauri/src/preview.rs` (`SOURCE.md`): ThisIsRAW renders the preview photos itself
//! (`render.rs`, also the test chart), so Huebend's photo decoder is left out.

use cube_io::Cube;
use engine::Look;
use project::Project;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The project's look (with its loaded base cube, if any) baked to an `n³`
/// lattice: `[n u32 LE][f32 RGB …]`, red fastest.
pub fn bake(project: &Project, base: Option<Arc<Cube>>, n: usize) -> Result<Vec<u8>, String> {
    if !(2..=65).contains(&n) {
        return Err(format!("preview size {n} is outside 2–65"));
    }
    let look = Look::compile_with_base(project, base).map_err(|e| e.to_string())?;
    Ok(lattice_bytes(n, &look.bake_f32(n)))
}

/// `[n u32 LE][f32 RGB …]`, the preview's lattice format.
pub fn lattice_bytes(n: usize, data: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + data.len() * 4);
    out.extend_from_slice(&(n as u32).to_le_bytes());
    for v in data {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Test colours for "Check accuracy": an 8-bit grid (17 levels per channel, so every lattice
/// cell is reached at the export sizes) plus fixed pseudo-random colours, laid out as a
/// [`CHECK_WIDTH`] × [`CHECK_HEIGHT`] image.
pub const CHECK_WIDTH: usize = 128;
pub const CHECK_HEIGHT: usize = 64;

pub fn check_inputs() -> Vec<[u8; 3]> {
    let level = |i: u32| ((i * 255 + 8) / 16) as u8;
    let mut out = Vec::with_capacity(CHECK_WIDTH * CHECK_HEIGHT);
    for b in 0..17 {
        for g in 0..17 {
            for r in 0..17 {
                out.push([level(r), level(g), level(b)]);
            }
        }
    }
    let mut x: u32 = 0x2545_f491;
    while out.len() < CHECK_WIDTH * CHECK_HEIGHT {
        // xorshift32: fixed, so every run checks the same colours.
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        out.push([x as u8, (x >> 8) as u8, (x >> 16) as u8]);
    }
    out
}

/// The check's inputs and what the exported cube gives for them, sampled as ThisIsRAW samples it
/// (`cube_io::Cube::sample`):
/// `[width u32][height u32][cube size u32][rgba u8 …][expected f32 RGB …]`, row by row from the
/// top. The preview must match the expected colours within 1/1023.
pub fn check_targets(project: &Project, base: Option<Arc<Cube>>) -> Result<Vec<u8>, String> {
    let text = engine::export_cube_with_base(project, base).map_err(|e| e.to_string())?;
    let cube = cube_io::parse_cube(&text).map_err(|e| e.to_string())?;
    let inputs = check_inputs();
    let mut out = Vec::with_capacity(12 + inputs.len() * 16);
    out.extend_from_slice(&(CHECK_WIDTH as u32).to_le_bytes());
    out.extend_from_slice(&(CHECK_HEIGHT as u32).to_le_bytes());
    out.extend_from_slice(&(cube.size as u32).to_le_bytes());
    for c in &inputs {
        out.extend_from_slice(&[c[0], c[1], c[2], 255]);
    }
    for c in &inputs {
        for v in cube.sample(c.map(|v| f64::from(v) / 255.0)) {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
    }
    Ok(out)
}

/// Every file path a project stores: preview photos, the base cube, the
/// photos point edits were picked on (`""`, the test chart, is left out)
/// and reference stills.
fn file_paths(project: &mut Project) -> Vec<&mut String> {
    let picked = project
        .pre
        .iter_mut()
        .chain(project.layers.iter_mut())
        .filter(|l| l.get("type").and_then(|t| t.as_str()) == Some(project::layer::POINTS))
        .filter_map(|l| l.get_mut("params")?.get_mut("points")?.as_array_mut())
        .flat_map(|pts| pts.iter_mut())
        .filter_map(|p| match p.get_mut("at")?.get_mut("image")? {
            serde_json::Value::String(s) if !s.is_empty() => Some(s),
            _ => None,
        });
    let references = project
        .references
        .iter_mut()
        .filter_map(|r| match r.get_mut("path")? {
            serde_json::Value::String(s) => Some(s),
            _ => None,
        });
    project
        .preview
        .images
        .iter_mut()
        .chain(&mut project.base.path)
        .chain(picked)
        .chain(references)
        .collect()
}

/// File paths as stored in the project file (preview photos, the base
/// cube, photos points were picked on): relative to the project's folder
/// when they are inside it or near it, else absolute.
pub fn relative_paths(project: &mut Project, project_path: &Path) {
    let Some(dir) = project_path.parent() else {
        return;
    };
    for p in file_paths(project) {
        if let Some(rel) = relative_to(Path::new(p), dir) {
            *p = rel.to_string_lossy().replace('\\', "/");
        }
    }
}

/// The reverse of [`relative_paths`], applied when a project is opened.
pub fn absolute_paths(project: &mut Project, project_path: &Path) {
    let Some(dir) = project_path.parent() else {
        return;
    };
    for p in file_paths(project) {
        let path = Path::new(p.as_str());
        if path.is_relative() {
            *p = dir.join(path).to_string_lossy().into_owned();
        }
    }
}

/// `path` relative to `dir` (both absolute), climbing at most three levels.
fn relative_to(path: &Path, dir: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || !dir.is_absolute() {
        return None;
    }
    let p: Vec<_> = path.components().collect();
    let d: Vec<_> = dir.components().collect();
    let common = p.iter().zip(&d).take_while(|(a, b)| a == b).count();
    let ups = d.len() - common;
    // Sharing only the root (or a drive) is not "near".
    if common <= 1 || ups > 3 {
        return None;
    }
    let mut rel = PathBuf::new();
    for _ in 0..ups {
        rel.push("..");
    }
    for c in &p[common..] {
        rel.push(c);
    }
    Some(rel)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An absolute path on every platform: Windows needs a drive.
    fn abs(path: &str) -> String {
        if cfg!(windows) {
            format!("C:{path}")
        } else {
            path.to_string()
        }
    }

    #[test]
    fn paths_round_trip_relative() {
        let mut p = Project::new("x");
        p.base = project::Base::cube_file(&abs("/Users/a/looks/cubes/base.cube"), "0");
        p.preview.images = vec![
            abs("/Users/a/looks/photos/one.jpg"),
            abs("/Users/a/pics/two.tif"),
            abs("/Volumes/Other/far/away/deep/three.png"),
        ];
        let original = p.clone();
        let proj = abs("/Users/a/looks/warm.lutproj");
        let proj = Path::new(&proj);
        relative_paths(&mut p, proj);
        assert_eq!(p.base.path.as_deref(), Some("cubes/base.cube"));
        assert_eq!(p.preview.images[0], "photos/one.jpg");
        assert_eq!(p.preview.images[1], "../pics/two.tif");
        assert_eq!(p.preview.images[2], original.preview.images[2]);
        absolute_paths(&mut p, proj);
        assert_eq!(p.base, original.base);
        assert_eq!(p.preview.images[0], original.preview.images[0]);
        assert_eq!(
            Path::new(&p.preview.images[1]),
            Path::new(&abs("/Users/a/looks")).join("../pics/two.tif")
        );
    }

    #[test]
    fn picked_photo_paths_round_trip_and_the_chart_stays_empty() {
        let mut p = Project::new("x");
        p.layers = vec![
            serde_json::json!({"type": "points", "id": "p", "params": {"points": [
                {"src": [0.5, 0.5, 0.5], "at": {"image": abs("/Users/a/looks/photos/one.jpg"), "x": 0.1, "y": 0.2}},
                {"src": [0.5, 0.5, 0.5], "at": {"image": "", "x": 0.3, "y": 0.4}},
                {"src": [0.5, 0.5, 0.5]}
            ]}}),
        ];
        let original = p.clone();
        let proj = abs("/Users/a/looks/warm.lutproj");
        let proj = Path::new(&proj);
        relative_paths(&mut p, proj);
        let image =
            |p: &Project, i: usize| p.layers[0]["params"]["points"][i]["at"]["image"].clone();
        assert_eq!(image(&p, 0), "photos/one.jpg");
        assert_eq!(image(&p, 1), "");
        absolute_paths(&mut p, proj);
        assert_eq!(p, original);
    }

    #[test]
    fn bake_has_header_and_size() {
        let bytes = bake(&Project::new("x"), None, 5).unwrap();
        assert_eq!(&bytes[..4], &5u32.to_le_bytes());
        assert_eq!(bytes.len(), 4 + 5 * 5 * 5 * 3 * 4);
        // Identity: the last lattice point is white.
        let last = f32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap());
        assert_eq!(last, 1.0);
        assert!(bake(&Project::new("x"), None, 99).is_err());
    }

    #[test]
    fn check_inputs_cover_the_grid_and_are_fixed() {
        let c = check_inputs();
        assert_eq!(c.len(), CHECK_WIDTH * CHECK_HEIGHT);
        assert_eq!(c[0], [0, 0, 0]);
        assert_eq!(c[17 * 17 * 17 - 1], [255, 255, 255]);
        assert_eq!(c[1], [16, 0, 0]);
        assert_eq!(c, check_inputs());
    }

    #[test]
    fn check_targets_of_identity_are_the_inputs() {
        let bytes = check_targets(&Project::new("x"), None).unwrap();
        let word =
            |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
        let (w, h, size) = (word(0), word(1), word(2));
        assert_eq!(
            (w, h, size),
            (CHECK_WIDTH, CHECK_HEIGHT, project::NEW_PROJECT_SIZE)
        );
        let n = w * h;
        assert_eq!(bytes.len(), 12 + n * 4 + n * 12);
        let rgba = &bytes[12..12 + n * 4];
        let expected: Vec<f32> = bytes[12 + n * 4..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        for (i, (px, e)) in rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.as_chunks::<3>().0)
            .enumerate()
        {
            for (k, (&v, &e)) in px.iter().zip(e).enumerate() {
                // The cube's 6-decimal text limits identity to ~1e-6.
                assert!((e - f32::from(v) / 255.0).abs() < 2e-6, "{i}/{k}");
            }
        }
    }
}
