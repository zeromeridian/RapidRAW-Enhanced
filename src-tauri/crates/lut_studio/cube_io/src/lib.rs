//! Reading, writing and validating 3D `.cube` LUTs.
//!
//! The parser mirrors ThisIsRAW's `parse_cube`
//! (`src-tauri/src/lut_processing.rs`, verified 2026-12-06; see
//! `docs/ASSUMPTIONS.md`, V-1). It accepts every cube TIR accepts, with the
//! deliberate exceptions listed there (1D LUTs, sizes outside 2–256,
//! non-finite values), and reports TIR's silent leniencies as warnings.
//!
//! Lattice order everywhere in this crate: red varies fastest, then green,
//! then blue (`index = r + g*N + b*N*N`).

use std::fmt::Write as _;

/// Smallest and largest 3D size the parser accepts.
pub const MIN_SIZE: usize = 2;
pub const MAX_SIZE: usize = 256;
/// Largest size TIR embeds in edits (`custom_profile::MAX_LATTICE_SIZE`);
/// bigger cubes import with a warning.
pub const MAX_EMBED_SIZE: usize = 65;

/// A parsed or generated 3D LUT.
#[derive(Debug, Clone, PartialEq)]
pub struct Cube {
    pub title: Option<String>,
    pub size: usize,
    pub domain_min: [f64; 3],
    pub domain_max: [f64; 3],
    /// `size³` entries, red fastest.
    pub data: Vec<[f64; 3]>,
}

impl Cube {
    /// The identity LUT of the given size.
    pub fn identity(size: usize) -> Self {
        Self::from_fn(size, |rgb| rgb)
    }

    /// Bakes `f` at every lattice point `(i, j, k) / (size − 1)`.
    pub fn from_fn(size: usize, mut f: impl FnMut([f64; 3]) -> [f64; 3]) -> Self {
        assert!(size >= MIN_SIZE, "cube size must be at least {MIN_SIZE}");
        let step = 1.0 / (size - 1) as f64;
        let mut data = Vec::with_capacity(size * size * size);
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    data.push(f([r as f64 * step, g as f64 * step, b as f64 * step]));
                }
            }
        }
        Self {
            title: None,
            size,
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            data,
        }
    }

    /// Value at lattice indices `(r, g, b)`.
    pub fn at(&self, r: usize, g: usize, b: usize) -> [f64; 3] {
        self.data[r + g * self.size + b * self.size * self.size]
    }

    /// Applies the cube to `rgb` as TIR does (ASSUMPTIONS V-4): input
    /// clamped to 0–1, tetrahedral interpolation, `DOMAIN_*` ignored. The
    /// preview shader (`ui/src/preview/renderer.ts`) is the same algorithm.
    pub fn sample(&self, rgb: [f64; 3]) -> [f64; 3] {
        let last = self.size - 1;
        let mut i0 = [0usize; 3];
        let mut i1 = [0usize; 3];
        let mut f = [0.0; 3];
        for k in 0..3 {
            let s = rgb[k].clamp(0.0, 1.0) * last as f64;
            let base = s.floor();
            i0[k] = base as usize;
            i1[k] = (i0[k] + 1).min(last);
            f[k] = s - base;
        }
        let c = |r: bool, g: bool, b: bool| {
            let pick = |k: usize, hi: bool| if hi { i1[k] } else { i0[k] };
            self.at(pick(0, r), pick(1, g), pick(2, b))
        };
        let [fr, fg, fb] = f;
        // (weight, corner) for the tetrahedron that contains f.
        let terms = if fr > fg {
            if fg > fb {
                [
                    (1.0 - fr, c(false, false, false)),
                    (fr - fg, c(true, false, false)),
                    (fg - fb, c(true, true, false)),
                    (fb, c(true, true, true)),
                ]
            } else if fr > fb {
                [
                    (1.0 - fr, c(false, false, false)),
                    (fr - fb, c(true, false, false)),
                    (fb - fg, c(true, false, true)),
                    (fg, c(true, true, true)),
                ]
            } else {
                [
                    (1.0 - fb, c(false, false, false)),
                    (fb - fr, c(false, false, true)),
                    (fr - fg, c(true, false, true)),
                    (fg, c(true, true, true)),
                ]
            }
        } else if fb > fg {
            [
                (1.0 - fb, c(false, false, false)),
                (fb - fg, c(false, false, true)),
                (fg - fr, c(false, true, true)),
                (fr, c(true, true, true)),
            ]
        } else if fb > fr {
            [
                (1.0 - fg, c(false, false, false)),
                (fg - fb, c(false, true, false)),
                (fb - fr, c(false, true, true)),
                (fr, c(true, true, true)),
            ]
        } else {
            [
                (1.0 - fg, c(false, false, false)),
                (fg - fr, c(false, true, false)),
                (fr - fb, c(true, true, false)),
                (fb, c(true, true, true)),
            ]
        };
        let mut out = [0.0; 3];
        for (w, v) in terms {
            for k in 0..3 {
                out[k] += w * v[k];
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CubeError {
    #[error("line {line}: {msg}")]
    Syntax { line: usize, msg: String },
    #[error("this is a 1D LUT; only 3D LUTs are supported")]
    OneDimensional,
    #[error("no LUT_3D_SIZE line found")]
    MissingSize,
    #[error("LUT_3D_SIZE {0} is outside the supported range {MIN_SIZE}–{MAX_SIZE}")]
    SizeOutOfRange(usize),
    #[error("expected {expected} data lines for size {size}, found {found}")]
    WrongCount {
        size: usize,
        expected: usize,
        found: usize,
    },
}

fn syntax(line: usize, msg: impl Into<String>) -> CubeError {
    CubeError::Syntax {
        line,
        msg: msg.into(),
    }
}

/// Parses the first three tokens as finite numbers; extra tokens are
/// ignored, as in TIR.
fn parse_triplet(tokens: &[&str], line: usize) -> Result<[f64; 3], CubeError> {
    if tokens.len() < 3 {
        return Err(syntax(
            line,
            format!("expected 3 numbers, found {}", tokens.len()),
        ));
    }
    let mut out = [0.0; 3];
    for (o, s) in out.iter_mut().zip(tokens) {
        *o = s
            .parse::<f64>()
            .map_err(|_| syntax(line, format!("not a number: {s:?}")))?;
        if !o.is_finite() {
            return Err(syntax(line, format!("not a finite number: {s:?}")));
        }
    }
    Ok(out)
}

/// A parsed cube plus what TIR would silently accept but a user should hear about.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub cube: Cube,
    pub warnings: Vec<String>,
}

/// Parses `.cube` text. Line numbers in errors are 1-based.
pub fn parse_cube(text: &str) -> Result<Cube, CubeError> {
    parse_cube_with_warnings(text).map(|p| p.cube)
}

/// Parses `.cube` text following TIR's `parse_cube` line by line:
///
/// - blank lines and lines starting with `#` (after trimming) are skipped;
/// - keywords are case-insensitive;
/// - `TITLE`, `DOMAIN_MIN`, `DOMAIN_MAX` never fail (TIR skips them; we read
///   them when well-formed, and warn because TIR ignores the domain);
/// - `LUT_3D_SIZE` needs at least one argument; a repeat replaces the size;
/// - before `LUT_3D_SIZE`, any other line is ignored (warned);
/// - after it, any other line is a data line: at least 3 numbers, extras ignored;
/// - the data line count must be exactly `size³`.
pub fn parse_cube_with_warnings(text: &str) -> Result<Parsed, CubeError> {
    let mut title = None;
    let mut size: Option<usize> = None;
    let mut domain_min = [0.0; 3];
    let mut domain_max = [1.0; 3];
    let mut data: Vec<[f64; 3]> = Vec::new();
    let mut warnings = Vec::new();

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts[0].to_uppercase().as_str() {
            "TITLE" => {
                if title.is_none() {
                    let rest = line[parts[0].len()..].trim();
                    title = Some(rest.trim_matches('"').to_string());
                }
            }
            key @ ("DOMAIN_MIN" | "DOMAIN_MAX") => match parse_triplet(&parts[1..], line_no) {
                Ok(v) if key == "DOMAIN_MIN" => domain_min = v,
                Ok(v) => domain_max = v,
                Err(e) => warnings.push(format!("{e} (ignored, as TIR does)")),
            },
            "LUT_1D_SIZE" => return Err(CubeError::OneDimensional),
            "LUT_3D_SIZE" => {
                if parts.len() < 2 {
                    return Err(syntax(line_no, "LUT_3D_SIZE needs a number"));
                }
                let n: usize = parts[1]
                    .parse()
                    .map_err(|_| syntax(line_no, format!("bad size {:?}", parts[1])))?;
                if !(MIN_SIZE..=MAX_SIZE).contains(&n) {
                    return Err(CubeError::SizeOutOfRange(n));
                }
                if size.is_some() {
                    warnings.push(format!(
                        "line {line_no}: LUT_3D_SIZE given again; the last one counts"
                    ));
                }
                size = Some(n);
            }
            _ if size.is_none() => {
                warnings.push(format!(
                    "line {line_no}: ignored before LUT_3D_SIZE: {:?}",
                    parts[0]
                ));
            }
            _ => data.push(parse_triplet(&parts, line_no)?),
        }
    }

    let size = size.ok_or(CubeError::MissingSize)?;
    let expected = size * size * size;
    if data.len() != expected {
        return Err(CubeError::WrongCount {
            size,
            expected,
            found: data.len(),
        });
    }
    if domain_min != [0.0; 3] || domain_max != [1.0; 3] {
        warnings.push(format!(
            "domain {domain_min:?}–{domain_max:?} is not 0–1; TIR ignores DOMAIN lines \
             and applies the cube as if it were 0–1"
        ));
    }
    Ok(Parsed {
        cube: Cube {
            title,
            size,
            domain_min,
            domain_max,
            data,
        },
        warnings,
    })
}

/// Makes a title safe for a `TITLE "…"` line: no quotes, no line breaks.
pub fn sanitize_title(title: &str) -> String {
    title
        .chars()
        .map(|c| if c == '"' || c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Writes a 6-decimal value; `-0.000000` is written as `0.000000`.
fn push_value(out: &mut String, v: f64) {
    let s = format!("{v:.6}");
    if s == "-0.000000" {
        out.push_str("0.000000");
    } else {
        out.push_str(&s);
    }
}

/// Writes a cube with `\n` line endings and 6 decimals.
///
/// `comments` are written as `# ` lines before the header. DOMAIN lines are
/// written only when the domain is not the default 0–1.
pub fn write_cube(cube: &Cube, comments: &[&str]) -> String {
    let n = cube.size;
    assert_eq!(cube.data.len(), n * n * n, "cube data length mismatch");
    let mut out = String::with_capacity(n * n * n * 27 + 256);
    for c in comments {
        for line in c.lines() {
            let _ = writeln!(out, "# {line}");
        }
    }
    if let Some(t) = &cube.title {
        let _ = writeln!(out, "TITLE \"{}\"", sanitize_title(t));
    }
    let _ = writeln!(out, "LUT_3D_SIZE {n}");
    if cube.domain_min != [0.0; 3] || cube.domain_max != [1.0; 3] {
        for (key, d) in [
            ("DOMAIN_MIN", cube.domain_min),
            ("DOMAIN_MAX", cube.domain_max),
        ] {
            out.push_str(key);
            for v in d {
                out.push(' ');
                push_value(&mut out, v);
            }
            out.push('\n');
        }
    }
    out.push('\n');
    for p in &cube.data {
        push_value(&mut out, p[0]);
        out.push(' ');
        push_value(&mut out, p[1]);
        out.push(' ');
        push_value(&mut out, p[2]);
        out.push('\n');
    }
    out
}

/// Result of [`validate_cube`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Validation {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl Validation {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Checks text that Huebend is about to export (stricter than import):
/// it must parse, use the 0–1 domain, and hold only values in 0–1. Parser
/// warnings are passed through; an export should have none.
pub fn validate_cube(text: &str) -> Validation {
    let mut v = Validation::default();
    let cube = match parse_cube_with_warnings(text) {
        Ok(p) => {
            v.warnings = p.warnings;
            p.cube
        }
        Err(e) => {
            v.errors.push(e.to_string());
            return v;
        }
    };
    if cube.domain_min != [0.0; 3] || cube.domain_max != [1.0; 3] {
        v.errors.push("domain is not 0–1".into());
    }
    let bad = cube
        .data
        .iter()
        .position(|p| p.iter().any(|x| !(0.0..=1.0).contains(x)));
    if let Some(i) = bad {
        v.errors.push(format!(
            "value outside 0–1 at data entry {} : {:?}",
            i + 1,
            cube.data[i]
        ));
    }
    if cube.size > MAX_EMBED_SIZE {
        v.warnings.push(format!(
            "size {} is above {MAX_EMBED_SIZE}; TIR does not embed cubes this large in edits",
            cube.size
        ));
    }
    if text.contains('\r') {
        v.warnings.push("file uses CR line endings".into());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_hits_lattice_points_and_is_exact_for_affine_maps() {
        // Tetrahedral interpolation reproduces any affine map exactly.
        let f = |[r, g, b]: [f64; 3]| [0.2 + 0.5 * r - 0.1 * b, g * 0.9 + r * 0.05, 1.0 - b];
        let cube = Cube::from_fn(5, f);
        for &(r, g, b) in &[(0, 0, 0), (4, 4, 4), (1, 3, 2), (4, 0, 2)] {
            let p = [r as f64 / 4.0, g as f64 / 4.0, b as f64 / 4.0];
            assert_eq!(cube.sample(p), cube.at(r, g, b));
        }
        let mut s = 7u64;
        for _ in 0..2000 {
            let mut p = [0.0; 3];
            for v in &mut p {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                *v = (s % 10_001) as f64 / 10_000.0;
            }
            let (got, want) = (cube.sample(p), f(p));
            assert!((0..3).all(|k| (got[k] - want[k]).abs() < 1e-12), "{p:?}");
        }
        // Input is clamped to 0–1, as in TIR.
        assert_eq!(cube.sample([-1.0, 2.0, 0.0]), cube.sample([0.0, 1.0, 0.0]));
    }

    #[test]
    fn identity_round_trip() {
        for n in [2, 17, 33] {
            let mut c = Cube::identity(n);
            c.title = Some("Identity".into());
            let text = write_cube(&c, &["made by a test"]);
            let back = parse_cube(&text).unwrap();
            assert_eq!(back.size, n);
            assert_eq!(back.title.as_deref(), Some("Identity"));
            for (a, b) in c.data.iter().zip(&back.data) {
                for k in 0..3 {
                    assert!((a[k] - b[k]).abs() <= 5e-7);
                }
            }
            assert!(validate_cube(&text).is_ok());
        }
    }

    #[test]
    fn red_is_fastest() {
        let c = Cube::identity(3);
        assert_eq!(c.data[1], [0.5, 0.0, 0.0]);
        assert_eq!(c.data[3], [0.0, 0.5, 0.0]);
        assert_eq!(c.data[9], [0.0, 0.0, 0.5]);
        assert_eq!(c.at(2, 1, 0), [1.0, 0.5, 0.0]);
    }

    #[test]
    fn writer_format_is_exact() {
        let text = write_cube(&Cube::identity(2), &[]);
        let expected = "LUT_3D_SIZE 2\n\n\
            0.000000 0.000000 0.000000\n1.000000 0.000000 0.000000\n\
            0.000000 1.000000 0.000000\n1.000000 1.000000 0.000000\n\
            0.000000 0.000000 1.000000\n1.000000 0.000000 1.000000\n\
            0.000000 1.000000 1.000000\n1.000000 1.000000 1.000000\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn negative_zero_is_written_as_zero() {
        let mut c = Cube::identity(2);
        c.data[0] = [-0.0, -1e-9, 0.0];
        assert!(write_cube(&c, &[]).contains("\n0.000000 0.000000 0.000000\n"));
    }

    #[test]
    fn title_is_sanitized() {
        let mut c = Cube::identity(2);
        c.title = Some("a \"quoted\"\nname".into());
        let text = write_cube(&c, &[]);
        assert!(text.contains("TITLE \"a  quoted  name\"\n"));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(
            parse_cube("LUT_1D_SIZE 4\n"),
            Err(CubeError::OneDimensional)
        );
        assert_eq!(
            parse_cube("LUT_3D_SIZE 1\n"),
            Err(CubeError::SizeOutOfRange(1))
        );
        assert_eq!(
            parse_cube("LUT_3D_SIZE 300\n"),
            Err(CubeError::SizeOutOfRange(300))
        );
        assert_eq!(parse_cube("TITLE \"x\"\n"), Err(CubeError::MissingSize));
        // TIR ignores data before LUT_3D_SIZE, so the count comes up short.
        assert!(matches!(
            parse_cube("0 0 0\nLUT_3D_SIZE 2\n"),
            Err(CubeError::WrongCount { found: 0, .. })
        ));
        assert!(matches!(
            parse_cube("LUT_3D_SIZE\n"),
            Err(CubeError::Syntax { line: 1, .. })
        ));
        assert!(matches!(
            parse_cube("LUT_3D_SIZE 2\nnan 0 0\n"),
            Err(CubeError::Syntax { line: 2, .. })
        ));
        assert!(matches!(
            parse_cube("LUT_3D_SIZE 2\n0 0 0\n"),
            Err(CubeError::WrongCount { found: 1, .. })
        ));
        assert!(matches!(
            parse_cube("LUT_3D_SIZE 2\n0 0\n"),
            Err(CubeError::Syntax { line: 2, .. })
        ));
        assert!(matches!(
            parse_cube("LUT_3D_SIZE 2\nFOO 1\n"),
            Err(CubeError::Syntax { line: 2, .. })
        ));
    }

    #[test]
    fn accepts_comments_domain_and_crlf() {
        let mut text = String::from(
            "# comment\r\nTITLE \"t\"\r\nDOMAIN_MIN 0 0 0\r\nDOMAIN_MAX 1 1 1\r\nLUT_3D_SIZE 2\r\n",
        );
        for _ in 0..8 {
            text.push_str("0.5 0.5 0.5\r\n");
        }
        let c = parse_cube(&text).unwrap();
        assert_eq!(c.data.len(), 8);
        let v = validate_cube(&text);
        assert!(v.is_ok());
        assert_eq!(v.warnings.len(), 1);
    }

    fn eight_lines(line: &str) -> String {
        format!("{line}\n").repeat(8)
    }

    /// Cases TIR's parse_cube accepts; we must accept them too.
    #[test]
    fn accepts_what_tir_accepts() {
        // Lower-case keywords.
        let p = parse_cube_with_warnings(&format!(
            "title \"t\"\nlut_3d_size 2\n{}",
            eight_lines("0 0 0")
        ))
        .unwrap();
        assert_eq!(p.cube.title.as_deref(), Some("t"));
        assert!(p.warnings.is_empty());
        // Extra tokens on data and size lines are ignored.
        let p = parse_cube_with_warnings(&format!(
            "LUT_3D_SIZE 2 x\n{}",
            eight_lines("0.1 0.2 0.3 0.4")
        ))
        .unwrap();
        assert_eq!(p.cube.data[7], [0.1, 0.2, 0.3]);
        // Unknown keywords before the size are skipped, with a warning each.
        let p = parse_cube_with_warnings(&format!(
            "LUT_3D_INPUT_RANGE 0 1\nVENDOR_KEY abc\nLUT_3D_SIZE 2\n{}",
            eight_lines("0 0 0")
        ))
        .unwrap();
        assert_eq!(p.warnings.len(), 2);
        // Malformed DOMAIN lines never fail.
        let p = parse_cube_with_warnings(&format!(
            "DOMAIN_MIN x\nLUT_3D_SIZE 2\n{}",
            eight_lines("0 0 0")
        ))
        .unwrap();
        assert_eq!(p.warnings.len(), 1);
        // TITLE and DOMAIN after data are skipped; a repeated size: last wins.
        let p = parse_cube_with_warnings(&format!(
            "LUT_3D_SIZE 3\nLUT_3D_SIZE 2\n{}TITLE \"late\"\nDOMAIN_MAX 1 1 1\n",
            eight_lines("0 0 0")
        ))
        .unwrap();
        assert_eq!(p.cube.size, 2);
        assert_eq!(p.warnings.len(), 1);
        // Values outside 0–1 import fine (only exports must be 0–1).
        assert!(parse_cube(&format!("LUT_3D_SIZE 2\n{}", eight_lines("1.5 -0.1 0"))).is_ok());
    }

    #[test]
    fn non_default_domain_imports_with_warning_but_fails_export_check() {
        let text = format!("DOMAIN_MAX 2 2 2\nLUT_3D_SIZE 2\n{}", eight_lines("0 0 0"));
        let p = parse_cube_with_warnings(&text).unwrap();
        assert_eq!(p.cube.domain_max, [2.0; 3]);
        assert_eq!(p.warnings.len(), 1);
        assert!(!validate_cube(&text).is_ok());
    }

    #[test]
    fn validator_flags_out_of_range_values_and_big_sizes() {
        let mut c = Cube::identity(2);
        c.data[5] = [1.2, 0.0, 0.0];
        let v = validate_cube(&write_cube(&c, &[]));
        assert!(!v.is_ok());
        let v = validate_cube(&write_cube(&Cube::identity(66), &[]));
        assert!(v.is_ok());
        assert_eq!(v.warnings.len(), 1);
    }

    proptest::proptest! {
        #[test]
        fn any_written_cube_validates(
            n in 2usize..9,
            vals in proptest::collection::vec(0.0f64..=1.0, 3 * 8 * 8 * 8)
        ) {
            let c = Cube::from_fn(n, {
                let mut i = 0;
                move |_| { let p = [vals[i], vals[i + 1], vals[i + 2]]; i += 3; p }
            });
            let text = write_cube(&c, &[]);
            proptest::prop_assert!(validate_cube(&text).is_ok());
            let back = parse_cube(&text).unwrap();
            proptest::prop_assert_eq!(back.data.len(), n * n * n);
        }
    }
}
