//! The lattice bake behind the preview, and file paths (photos, base cube) relative to the
//! project file. Adapted from Huebend's `src-tauri/src/preview.rs` (`SOURCE.md`): ThisIsRAW
//! renders the preview photos itself (`render.rs`), so Huebend's photo decoder, test chart and
//! accuracy check are left out.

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
}
