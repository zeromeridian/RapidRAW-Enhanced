//! Base cubes in the app: a cache of loaded cubes keyed by SHA-256, and the
//! plain functions behind the base commands.
//!
//! The UI's copy of the project never carries embedded cube data (up to
//! ~4 MB of base64 at 65³) through IPC on every preview bake. When a project
//! with an embedded base is opened, the data goes into the cache and the
//! UI's copy gets [`HELD`] in its place; saving puts the data back. `HELD`
//! never reaches a saved file.

use cube_io::Cube;
use project::base::{BaseCube, BaseError, encode_embedded, read_cube_file};
use project::{Base, BaseKind, Project};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// `base.embedded` in the UI's copy of a project: "embedded, data held in
/// the app's cache under `base.sha256`". Not valid base64 cube data, so it
/// can't be mistaken for real data.
pub const HELD: &str = "";

/// Loaded base cubes by SHA-256. Entries are never evicted: the undo
/// history may still point at any base this session has seen.
#[derive(Default)]
pub struct BaseCache(Mutex<HashMap<String, Arc<Cube>>>);

impl BaseCache {
    pub fn get(&self, sha256: &str) -> Option<Arc<Cube>> {
        self.0.lock().expect("base cache").get(sha256).cloned()
    }

    pub fn insert(&self, sha256: &str, cube: Cube) -> Arc<Cube> {
        let cube = Arc::new(cube);
        self.0
            .lock()
            .expect("base cache")
            .insert(sha256.to_owned(), cube.clone());
        cube
    }
}

fn is_held(base: &Base) -> bool {
    base.embedded.as_deref() == Some(HELD)
}

fn held_cube(base: &Base, cache: &BaseCache) -> Result<Arc<Cube>, String> {
    base.sha256
        .as_deref()
        .and_then(|s| cache.get(s))
        .ok_or_else(|| "the embedded base cube's data isn't loaded; reopen the project".into())
}

/// The base cube for the preview: from the cache when it holds the
/// project's hash, else loaded (and checked) from the base's file.
pub fn for_preview(project: &Project, cache: &BaseCache) -> Result<Option<Arc<Cube>>, String> {
    let base = &project.base;
    if base.kind == BaseKind::None {
        return Ok(None);
    }
    if is_held(base) {
        return held_cube(base, cache).map(Some);
    }
    if let Some(cube) = base.sha256.as_deref().and_then(|s| cache.get(s)) {
        return Ok(Some(cube));
    }
    for_export(project, cache)
}

/// The base cube for an export: a file base is read and its hash checked
/// every time, so an export never uses a file that has changed or gone.
pub fn for_export(project: &Project, cache: &BaseCache) -> Result<Option<Arc<Cube>>, String> {
    let base = &project.base;
    if base.kind == BaseKind::None {
        return Ok(None);
    }
    if is_held(base) {
        return held_cube(base, cache).map(Some);
    }
    match base.load(None).map_err(|e| e.to_string())? {
        Some(BaseCube { cube, sha256, .. }) => Ok(Some(cache.insert(&sha256, cube))),
        None => Ok(None),
    }
}

/// A cube file read for use as the base.
#[derive(Debug, Serialize)]
pub struct ImportedBase {
    /// Path (absolute) and SHA-256; not embedded.
    pub base: Base,
    pub size: usize,
    pub title: Option<String>,
    pub warnings: Vec<String>,
}

pub fn read_file(path: &Path, cache: &BaseCache) -> Result<ImportedBase, String> {
    let loaded = read_cube_file(path).map_err(|e| e.to_string())?;
    let title = loaded.cube.title.clone();
    let size = loaded.cube.size;
    cache.insert(&loaded.sha256, loaded.cube);
    Ok(ImportedBase {
        base: Base::cube_file(&path.display().to_string(), &loaded.sha256),
        size,
        title,
        warnings: loaded.warnings,
    })
}

/// What the UI shows about the base.
#[derive(Debug, Serialize, PartialEq)]
pub struct BaseStatus {
    /// `none`, `ok`, `missing`, `changed` (or no stored hash) or `error`.
    pub state: &'static str,
    /// Empty when `ok` or `none`.
    pub message: String,
    pub size: Option<usize>,
    pub title: Option<String>,
    pub embedded: bool,
    /// The file's hash now, when it differs from the stored one.
    pub found_sha256: Option<String>,
}

/// Checks the base as an export would: a file base is read and hashed.
pub fn status(project: &Project, cache: &BaseCache) -> BaseStatus {
    let base = &project.base;
    let mut s = BaseStatus {
        state: "ok",
        message: String::new(),
        size: None,
        title: None,
        embedded: base.embedded.is_some(),
        found_sha256: None,
    };
    if base.kind == BaseKind::None {
        s.state = "none";
        return s;
    }
    if is_held(base) {
        match held_cube(base, cache) {
            Ok(c) => s.size = Some(c.size),
            Err(e) => (s.state, s.message) = ("error", e),
        }
        return s;
    }
    match base.load(None) {
        Ok(Some(b)) => {
            s.size = Some(b.cube.size);
            s.title = b.cube.title.clone();
            cache.insert(&b.sha256, b.cube);
        }
        Ok(None) => s.state = "none",
        Err(e) => {
            s.message = e.to_string();
            s.state = match e {
                BaseError::Missing(_) => "missing",
                BaseError::Changed { found, .. } | BaseError::Unverified { found, .. } => {
                    s.found_sha256 = Some(found);
                    "changed"
                }
                _ => "error",
            };
        }
    }
    s
}

/// After opening: an embedded base's data moves into the cache and the
/// UI's copy gets [`HELD`]; a project without a stored hash gets the hash
/// of its embedded data.
pub fn hold_embedded(project: &mut Project, cache: &BaseCache) -> Result<(), String> {
    let base = &mut project.base;
    if base.kind == BaseKind::None || base.embedded.is_none() {
        return Ok(());
    }
    let loaded = base
        .load(None)
        .map_err(|e| e.to_string())?
        .expect("embedded base");
    cache.insert(&loaded.sha256, loaded.cube);
    base.sha256 = Some(loaded.sha256);
    base.embedded = Some(HELD.into());
    Ok(())
}

/// Before saving: [`HELD`] is replaced by the cube's data.
pub fn restore_embedded(project: &mut Project, cache: &BaseCache) -> Result<(), String> {
    if project.base.kind == BaseKind::Cube && is_held(&project.base) {
        let cube = held_cube(&project.base, cache)?;
        project.base.embedded = Some(encode_embedded(&cube));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("huebend-base-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_cube(path: &Path, scale: f64) {
        let c = Cube::from_fn(5, |[r, g, b]| [r * scale, g, b]);
        std::fs::write(path, cube_io::write_cube(&c, &[])).unwrap();
    }

    #[test]
    fn status_reports_missing_and_changed_files() {
        let dir = temp_dir("status");
        let cube = dir.join("a.cube");
        write_cube(&cube, 0.9);
        let cache = BaseCache::default();
        let imp = read_file(&cube, &cache).unwrap();
        assert_eq!(imp.size, 5);
        let mut p = Project::new("x");
        p.base = imp.base;
        let ok = status(&p, &cache);
        assert_eq!((ok.state, ok.size), ("ok", Some(5)));

        write_cube(&cube, 0.8);
        let changed = status(&p, &cache);
        assert_eq!(changed.state, "changed");
        assert!(changed.message.contains("changed"), "{}", changed.message);
        assert!(changed.found_sha256.is_some());
        // The preview keeps the cube the project names (cached by hash);
        // an export refuses the changed file.
        assert!(for_preview(&p, &cache).unwrap().is_some());
        assert!(for_export(&p, &cache).unwrap_err().contains("changed"));

        std::fs::remove_file(&cube).unwrap();
        assert_eq!(status(&p, &cache).state, "missing");
        assert_eq!(status(&Project::new("y"), &cache).state, "none");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn embedded_data_is_held_in_the_cache() {
        let cache = BaseCache::default();
        let mut p = Project::new("x");
        let cube = Cube::from_fn(3, |[r, g, b]| [r, g * 0.5, b]);
        p.base = Base {
            kind: BaseKind::Cube,
            embedded: Some(encode_embedded(&cube)),
            ..Base::default()
        };
        let stored = p.clone();
        hold_embedded(&mut p, &cache).unwrap();
        assert_eq!(p.base.embedded.as_deref(), Some(HELD));
        let sha = p.base.sha256.clone().unwrap();
        assert_eq!(for_preview(&p, &cache).unwrap().unwrap().data, cube.data);
        assert_eq!(status(&p, &cache).state, "ok");
        assert!(status(&p, &cache).embedded);

        let mut saved = p.clone();
        restore_embedded(&mut saved, &cache).unwrap();
        assert_eq!(saved.base.embedded, stored.base.embedded);
        assert_eq!(saved.base.sha256.as_deref(), Some(sha.as_str()));

        // A fresh app session has nothing cached under that hash.
        let empty = BaseCache::default();
        assert!(for_preview(&p, &empty).is_err());
        assert!(restore_embedded(&mut p.clone(), &empty).is_err());
        assert_eq!(status(&p, &empty).state, "error");
    }
}
