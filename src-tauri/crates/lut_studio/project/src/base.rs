//! The base cube: an imported `.cube` the look starts from, stored in the
//! project either by path + SHA-256 of the file, or embedded (base64 of
//! little-endian float32 RGB, red fastest). See `docs/FORMAT.md`, "base".
//!
//! Base values are kept as float32, the precision TIR parses cubes at
//! (ASSUMPTIONS V-1), whichever way they are stored. So embedding a base,
//! or going back to its file, never changes the export.

use crate::{Base, BaseKind};
use base64::Engine as _;
use cube_io::{Cube, CubeError, MAX_EMBED_SIZE, MAX_SIZE, MIN_SIZE};
use std::path::{Path, PathBuf};

/// A base cube ready for the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseCube {
    /// Values rounded to float32, domain as written in the file.
    pub cube: Cube,
    /// SHA-256 of the file's bytes (or the stored hash, for an embedded base).
    pub sha256: String,
    /// Things TIR accepts silently that the user should hear about.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BaseError {
    #[error("the base cube has neither a path nor embedded data")]
    NoData,
    #[error("base cube not found: {0}")]
    Missing(String),
    #[error(
        "base cube {path} has changed since it was added to the project \
         (stored SHA-256 {expected}, the file now has {found})"
    )]
    Changed {
        path: String,
        expected: String,
        found: String,
    },
    #[error(
        "base cube {path} has no stored SHA-256, so it can't be checked (the file has {found})"
    )]
    Unverified { path: String, found: String },
    #[error("{path}: {msg}")]
    Read { path: String, msg: String },
    #[error("{path}: {source}")]
    Parse { path: String, source: CubeError },
    #[error("embedded base cube: {0}")]
    Embedded(String),
}

/// Lower-case hex SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Rounds every value to float32, as TIR does when it parses a cube.
pub fn round_to_f32(cube: &mut Cube) {
    for p in &mut cube.data {
        for v in p.iter_mut() {
            *v = *v as f32 as f64;
        }
    }
}

/// Reads, hashes and parses a `.cube` file for use as a base.
pub fn read_cube_file(path: &Path) -> Result<BaseCube, BaseError> {
    let shown = path.display().to_string();
    let bytes = std::fs::read(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            BaseError::Missing(shown.clone())
        } else {
            BaseError::Read {
                path: shown.clone(),
                msg: e.to_string(),
            }
        }
    })?;
    let sha256 = sha256_hex(&bytes);
    let text = String::from_utf8(bytes).map_err(|_| BaseError::Read {
        path: shown.clone(),
        msg: "not a text file (invalid UTF-8)".into(),
    })?;
    let parsed = cube_io::parse_cube_with_warnings(&text).map_err(|source| BaseError::Parse {
        path: shown.clone(),
        source,
    })?;
    let mut cube = parsed.cube;
    round_to_f32(&mut cube);
    let mut warnings = parsed.warnings;
    if cube.size > MAX_EMBED_SIZE {
        warnings.push(format!(
            "size {} is above {MAX_EMBED_SIZE}; TIR does not embed cubes this large in edits",
            cube.size
        ));
    }
    Ok(BaseCube {
        cube,
        sha256,
        warnings,
    })
}

/// Base64 of the cube's values as little-endian float32, red fastest.
pub fn encode_embedded(cube: &Cube) -> String {
    let mut bytes = Vec::with_capacity(cube.data.len() * 12);
    for p in &cube.data {
        for v in p {
            bytes.extend_from_slice(&(*v as f32).to_le_bytes());
        }
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The reverse of [`encode_embedded`]; the size is the cube root of the
/// number of RGB triplets.
pub fn decode_embedded(text: &str) -> Result<Cube, BaseError> {
    let bad = |m: String| BaseError::Embedded(m);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|e| bad(format!("not valid base64 ({e})")))?;
    if bytes.is_empty() || bytes.len() % 12 != 0 {
        return Err(bad(format!(
            "{} bytes is not a whole number of float32 RGB triplets",
            bytes.len()
        )));
    }
    let count = bytes.len() / 12;
    let size = (count as f64).cbrt().round() as usize;
    if size * size * size != count {
        return Err(bad(format!("{count} triplets is not a cube (n³)")));
    }
    if !(MIN_SIZE..=MAX_SIZE).contains(&size) {
        return Err(bad(format!("size {size} is outside {MIN_SIZE}–{MAX_SIZE}")));
    }
    let mut data = Vec::with_capacity(count);
    for chunk in bytes.as_chunks::<12>().0 {
        let mut p = [0.0; 3];
        for (k, v) in p.iter_mut().enumerate() {
            let f = f32::from_le_bytes(chunk[k * 4..k * 4 + 4].try_into().expect("4 bytes"));
            if !f.is_finite() {
                return Err(bad(format!("value {f} is not finite")));
            }
            *v = f as f64;
        }
        data.push(p);
    }
    Ok(Cube {
        title: None,
        size,
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
        data,
    })
}

/// A stored base path resolved against the project's folder.
pub fn resolve_path(stored: &str, project_dir: Option<&Path>) -> PathBuf {
    let p = Path::new(stored);
    match project_dir {
        Some(dir) if p.is_relative() => dir.join(p),
        _ => p.to_path_buf(),
    }
}

impl Base {
    /// A base that refers to a cube file by path and hash.
    pub fn cube_file(path: &str, sha256: &str) -> Self {
        Self {
            kind: BaseKind::Cube,
            path: Some(path.into()),
            sha256: Some(sha256.into()),
            embedded: None,
            extra: Default::default(),
        }
    }

    /// Loads the base cube: embedded data when present, else the file at
    /// `path` (relative paths against `project_dir`), whose SHA-256 must
    /// match the stored one. `None` when the project has no base.
    pub fn load(&self, project_dir: Option<&Path>) -> Result<Option<BaseCube>, BaseError> {
        if self.kind == BaseKind::None {
            return Ok(None);
        }
        if let Some(text) = self.embedded.as_deref() {
            let cube = decode_embedded(text)?;
            let sha256 = match &self.sha256 {
                Some(s) => s.clone(),
                None => sha256_hex(text.trim().as_bytes()),
            };
            return Ok(Some(BaseCube {
                cube,
                sha256,
                warnings: Vec::new(),
            }));
        }
        let stored = self.path.as_deref().ok_or(BaseError::NoData)?;
        let path = resolve_path(stored, project_dir);
        let loaded = read_cube_file(&path)?;
        let shown = path.display().to_string();
        match &self.sha256 {
            None => Err(BaseError::Unverified {
                path: shown,
                found: loaded.sha256,
            }),
            Some(expected) if !expected.eq_ignore_ascii_case(&loaded.sha256) => {
                Err(BaseError::Changed {
                    path: shown,
                    expected: expected.clone(),
                    found: loaded.sha256,
                })
            }
            Some(_) => Ok(Some(loaded)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lutproj-base-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn warm(n: usize) -> Cube {
        Cube::from_fn(n, |[r, g, b]| [r * 0.9 + 0.1, g, b * 0.8])
    }

    #[test]
    fn embedded_round_trips_at_f32() {
        let mut cube = warm(5);
        let back = decode_embedded(&encode_embedded(&cube)).unwrap();
        round_to_f32(&mut cube);
        assert_eq!(back.data, cube.data);
        assert_eq!(back.size, 5);
    }

    #[test]
    fn embedded_rejects_bad_data() {
        for bad in ["not base64!", "", "AAAA", &encode_embedded(&warm(2))[..20]] {
            assert!(
                matches!(decode_embedded(bad), Err(BaseError::Embedded(_))),
                "{bad:?}"
            );
        }
        // 7 triplets is not n³.
        let seven = base64::engine::general_purpose::STANDARD.encode([0u8; 84]);
        assert!(decode_embedded(&seven).is_err());
        let nan = base64::engine::general_purpose::STANDARD.encode(
            std::iter::repeat_n(f32::NAN.to_le_bytes(), 24)
                .flatten()
                .collect::<Vec<u8>>(),
        );
        assert!(decode_embedded(&nan).is_err());
    }

    #[test]
    fn file_base_checks_its_hash() {
        let dir = temp_dir("hash");
        let path = dir.join("look.cube");
        let text = cube_io::write_cube(&warm(3), &[]);
        std::fs::write(&path, &text).unwrap();
        let loaded = read_cube_file(&path).unwrap();
        assert_eq!(loaded.sha256, sha256_hex(text.as_bytes()));

        // Relative to the project folder.
        let base = Base::cube_file("look.cube", &loaded.sha256);
        let got = base.load(Some(&dir)).unwrap().unwrap();
        assert_eq!(got.cube, loaded.cube);

        // The file changes: reported with both hashes.
        std::fs::write(&path, text.replace("0.100000", "0.200000")).unwrap();
        match base.load(Some(&dir)) {
            Err(BaseError::Changed {
                expected, found, ..
            }) => {
                assert_eq!(expected, loaded.sha256);
                assert_ne!(found, expected);
            }
            other => panic!("{other:?}"),
        }
        let mut unhashed = base.clone();
        unhashed.sha256 = None;
        assert!(matches!(
            unhashed.load(Some(&dir)),
            Err(BaseError::Unverified { .. })
        ));

        std::fs::remove_file(&path).unwrap();
        assert!(matches!(base.load(Some(&dir)), Err(BaseError::Missing(_))));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn embedded_wins_over_path_and_none_is_none() {
        let mut base = Base::cube_file("/nonexistent/x.cube", "abc");
        assert!(matches!(base.load(None), Err(BaseError::Missing(_))));
        base.embedded = Some(encode_embedded(&warm(2)));
        let got = base.load(None).unwrap().unwrap();
        assert_eq!(got.sha256, "abc");
        assert_eq!(got.cube.size, 2);
        assert_eq!(Base::default().load(None), Ok(None));
        let empty = Base {
            kind: BaseKind::Cube,
            ..Base::default()
        };
        assert_eq!(empty.load(None), Err(BaseError::NoData));
    }

    #[test]
    fn values_are_rounded_like_tir() {
        let dir = temp_dir("f32");
        let path = dir.join("x.cube");
        let mut text = String::from("LUT_3D_SIZE 2\n");
        for _ in 0..8 {
            text.push_str("0.123456789 1.5 -0.25\n");
        }
        std::fs::write(&path, &text).unwrap();
        let got = read_cube_file(&path).unwrap();
        assert_eq!(
            got.cube.data[0][0],
            "0.123456789".parse::<f32>().unwrap() as f64
        );
        // Out-of-range values are allowed in a base.
        assert_eq!(got.cube.data[0][1], 1.5);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
