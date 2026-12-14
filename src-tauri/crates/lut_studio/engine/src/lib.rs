//! The look: one function, [`Look::eval`], defines what a project does to a
//! colour. The exporter and the preview bake both call it, so they cannot
//! drift apart.
//!
//! Chain (see the plan, "Colour model and processing chain"):
//! pre-base layers → base cube → post-base layers (each blended by opacity)
//! → global intensity against the original input → clamp to 0–1.
//!
//! Layers: `tirRecipe` ([`tir`]) and `grade` ([`grade`]) since M1; base
//! cubes and pre-base layers since M3; `points` ([`points`]) since M4. Other
//! layer types (`residual`, M6) are rejected with
//! [`EngineError::Unsupported`] until then.
//!
//! The project names its base cube; the caller loads it
//! (`project::Base::load`) and hands it to [`Look::compile_with_base`], so
//! the engine does no file I/O.

pub mod banding;
pub mod color;
pub mod curve;
pub mod grade;
pub mod points;
pub mod swatch;
pub mod tir;

use cube_io::{Cube, validate_cube, write_cube};
use project::layer::{Blend, Layer, LayerKind, Range};
use project::{BaseKind, Project};
use std::sync::Arc;

pub use color::Rgb;

/// Export sizes the app offers (inclusive).
pub const EXPORT_SIZES: std::ops::RangeInclusive<usize> = 17..=65;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EngineError {
    #[error("{0} is not supported yet")]
    Unsupported(String),
    #[error("export size {0} is outside 17–65")]
    BadSize(usize),
    #[error("intensity {0} is not a finite number")]
    BadIntensity(f64),
    #[error("layer {index} ({name:?}): {reason}")]
    BadLayer {
        index: usize,
        name: String,
        reason: String,
    },
    #[error("exported cube failed validation: {0}")]
    Invalid(String),
    #[error("the project's base cube isn't loaded")]
    MissingBase,
    #[error("pre-base layers need a base cube")]
    PreWithoutBase,
}

#[derive(Debug, Clone)]
enum Op {
    Tir(Box<tir::TirRecipe>),
    Grade(Box<grade::Grade>),
    Points(points::Points),
    /// Clamps its input to 0–1 (it stands in for a base cube, whose output
    /// is in range) and adds the lattice sampled at the colour captured in
    /// `slot` (the input of the residual's Grade layer).
    Residual {
        lut: Arc<Cube>,
        slot: usize,
    },
    /// Changes nothing; only there to capture its input for a residual.
    Pass,
}

impl Op {
    fn eval(&self, c: Rgb) -> Rgb {
        match self {
            Op::Tir(t) => t.eval(c),
            Op::Grade(g) => g.eval(c),
            Op::Points(p) => p.eval(c),
            Op::Residual { .. } | Op::Pass => c,
        }
    }
}

/// A project compiled for evaluation.
#[derive(Debug, Clone)]
pub struct Look {
    /// Enabled pre-base layers, in order.
    pre: Vec<Compiled>,
    base: Option<Arc<Cube>>,
    /// Enabled post-base layers, in order.
    layers: Vec<Compiled>,
    intensity: f64,
}

/// One enabled layer: its opacity, blend mode and maths.
#[derive(Debug, Clone)]
struct Compiled {
    opacity: f64,
    blend: Blend,
    range: Option<Range>,
    op: Op,
    /// Keep this layer's input in that slot, for a residual keyed to it.
    capture: Option<usize>,
}

/// Residual layers per list (each keyed to a different layer).
pub const MAX_RESIDUALS: usize = 8;

/// How much of a layer applies at the lightness of its input (FORMAT.md
/// "Tone range"): 1 inside the range, easing (smoothstep, so no kinks) to 0
/// across each soft edge. An edge with no width is a hard step.
pub fn range_weight(r: &Range, input: Rgb) -> f64 {
    range_weight_at(r, color::srgb_to_oklab(input)[0] * 100.0)
}

/// [`range_weight`] at OKLab L × 100 (0–100), for drawing the range.
pub fn range_weight_at(r: &Range, l: f64) -> f64 {
    use color::smoothstep;
    let lo = if r.lo[1] <= 0.0 {
        1.0
    } else if r.lo[1] <= r.lo[0] {
        if l >= r.lo[1] { 1.0 } else { 0.0 }
    } else {
        smoothstep(r.lo[0], r.lo[1], l)
    };
    let hi = if r.hi[0] >= 100.0 {
        1.0
    } else if r.hi[1] <= r.hi[0] {
        if l <= r.hi[0] { 1.0 } else { 0.0 }
    } else {
        1.0 - smoothstep(r.hi[0], r.hi[1], l)
    };
    lo * hi
}

/// Compiles one layer list; `list` names it in errors.
fn compile_layers(values: &[serde_json::Value], list: &str) -> Result<Vec<Compiled>, EngineError> {
    // Residual layers capture the input of the layer they're keyed to, which
    // must come earlier in the same list. Slots are per keyed layer.
    let ids: Vec<Option<&str>> = values
        .iter()
        .map(|v| v.get("id").and_then(serde_json::Value::as_str))
        .collect();
    let mut slot_of: Vec<Option<usize>> = vec![None; values.len()];
    let mut slots = 0;
    for (index, value) in values.iter().enumerate() {
        let is_residual =
            value.get("type").and_then(serde_json::Value::as_str) == Some(project::layer::RESIDUAL);
        let enabled = value
            .get("enabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true);
        if !is_residual || !enabled {
            continue;
        }
        let of = value
            .pointer("/params/of")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let name = value
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned();
        let Some(j) = ids[..index]
            .iter()
            .position(|id| !of.is_empty() && *id == Some(of))
        else {
            return Err(EngineError::BadLayer {
                index,
                name,
                reason: format!(
                    "a leftover layer must come after the layer it belongs to ({of:?})"
                ),
            });
        };
        if slot_of[j].is_none() {
            if slots == MAX_RESIDUALS {
                return Err(EngineError::BadLayer {
                    index,
                    name,
                    reason: format!("more than {MAX_RESIDUALS} leftover layers in one list"),
                });
            }
            slot_of[j] = Some(slots);
            slots += 1;
        }
    }
    let mut layers = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let capture = slot_of[index];
        let bad = |name: &str, reason: String| EngineError::BadLayer {
            index,
            name: name.to_owned(),
            reason: if list.is_empty() {
                reason
            } else {
                format!("{list}: {reason}")
            },
        };
        let layer = Layer::from_value(value).map_err(|e| bad("", e.to_string()))?;
        let pass = Compiled {
            opacity: 0.0,
            blend: Blend::Normal,
            range: None,
            op: Op::Pass,
            capture,
        };
        if !layer.enabled {
            if capture.is_some() {
                layers.push(pass);
            }
            continue;
        }
        let op = match &layer.kind {
            LayerKind::TirRecipe(p) => Op::Tir(Box::new(
                tir::TirRecipe::new(p).map_err(|e| bad(&layer.name, e))?,
            )),
            LayerKind::Grade(p) => Op::Grade(Box::new(
                grade::Grade::new(p).map_err(|e| bad(&layer.name, e))?,
            )),
            LayerKind::Points(p) => {
                let p = points::Points::new(p).map_err(|e| bad(&layer.name, e))?;
                if p.is_identity() {
                    if capture.is_some() {
                        layers.push(pass);
                    }
                    continue;
                }
                Op::Points(p)
            }
            LayerKind::Residual(p) => {
                let lut = project::base::decode_embedded(&p.data)
                    .map_err(|e| bad(&layer.name, format!("leftover data: {e}")))?;
                let j = ids[..index]
                    .iter()
                    .position(|id| *id == Some(p.of.as_str()))
                    .expect("checked above");
                Op::Residual {
                    lut: Arc::new(lut),
                    slot: slot_of[j].expect("assigned above"),
                }
            }
            LayerKind::Other { kind, .. } => {
                return Err(EngineError::Unsupported(format!("layer type {kind:?}")));
            }
        };
        if layer.opacity > 0.0 {
            layers.push(Compiled {
                opacity: layer.opacity,
                blend: layer.blend,
                range: layer.range,
                op,
                capture,
            });
        } else if capture.is_some() {
            layers.push(pass);
        }
    }
    Ok(layers)
}

/// A layer's result after its blend mode: `normal` is the result itself;
/// `luminosity` takes the result's OKLab L with the input's a/b, `color` the
/// input's L with the result's a/b (FORMAT.md, "Layers").
/// Chroma (OKLab) over which hue counts as defined: below it, `hue` and
/// `saturation` fade to the input, so they stay continuous through grey,
/// where hue has no meaning (no steps for the banding check to find).
pub const BLEND_GREY: f64 = 0.02;

pub fn blend(mode: Blend, input: Rgb, out: Rgb) -> Rgb {
    use color::{oklab_to_srgb, smoothstep, srgb_to_oklab};
    let unit = |a: f64, b: f64| {
        let c = a.hypot(b);
        if c > 1e-12 {
            [a / c, b / c]
        } else {
            [0.0, 0.0]
        }
    };
    match mode {
        Blend::Hue => {
            // Input lightness and chroma, the output's hue direction. Where
            // the output is near grey its hue is unreliable: lean on the
            // input's direction instead.
            let (i, o) = (srgb_to_oklab(input), srgb_to_oklab(out));
            let ci = i[1].hypot(i[2]);
            let w = smoothstep(0.0, BLEND_GREY, o[1].hypot(o[2]));
            let (ui, uo) = (unit(i[1], i[2]), unit(o[1], o[2]));
            let d = unit(w * uo[0] + (1.0 - w) * ui[0], w * uo[1] + (1.0 - w) * ui[1]);
            oklab_to_srgb([i[0], ci * d[0], ci * d[1]])
        }
        Blend::Saturation => {
            // Input lightness and hue, the output's chroma; the change fades
            // in over the first BLEND_GREY of input chroma, so greys stay
            // grey (a cast the layer adds to them is a hue change).
            let (i, o) = (srgb_to_oklab(input), srgb_to_oklab(out));
            let (ci, co) = (i[1].hypot(i[2]), o[1].hypot(o[2]));
            let c = (ci + smoothstep(0.0, BLEND_GREY, ci) * (co - ci)).max(0.0);
            let u = unit(i[1], i[2]);
            oklab_to_srgb([i[0], c * u[0], c * u[1]])
        }
        Blend::Normal => out,
        Blend::Luminosity => {
            let (i, o) = (srgb_to_oklab(input), srgb_to_oklab(out));
            oklab_to_srgb([o[0], i[1], i[2]])
        }
        Blend::Color => {
            let (i, o) = (srgb_to_oklab(input), srgb_to_oklab(out));
            oklab_to_srgb([i[0], o[1], o[2]])
        }
    }
}

fn apply(layers: &[Compiled], mut c: Rgb) -> Rgb {
    let mut slots = [[0.0; 3]; MAX_RESIDUALS];
    for l in layers {
        if let Some(s) = l.capture {
            slots[s] = c;
        }
        if matches!(l.op, Op::Pass) {
            continue;
        }
        let amount = match &l.range {
            Some(r) => l.opacity * range_weight(r, c),
            None => l.opacity,
        };
        if amount <= 0.0 {
            continue;
        }
        let result = match &l.op {
            Op::Residual { lut, slot } => {
                let d = lut.sample(slots[*slot].map(color::clamp01));
                let c = c.map(color::clamp01);
                [c[0] + d[0], c[1] + d[1], c[2] + d[2]]
            }
            op => op.eval(c),
        };
        let out = blend(l.blend, c, result);
        for k in 0..3 {
            c[k] += amount * (out[k] - c[k]);
        }
    }
    c
}

impl Look {
    /// Compiles a project without a base cube.
    pub fn compile(project: &Project) -> Result<Self, EngineError> {
        Self::compile_with_base(project, None)
    }

    /// Compiles a project with its loaded base cube (`project::Base::load`).
    /// `base` is required when the project has one, and ignored otherwise.
    pub fn compile_with_base(
        project: &Project,
        base: Option<Arc<Cube>>,
    ) -> Result<Self, EngineError> {
        let base = match project.base.kind {
            BaseKind::Cube => Some(base.ok_or(EngineError::MissingBase)?),
            BaseKind::None => None,
        };
        if base.is_none() && !project.pre.is_empty() {
            return Err(EngineError::PreWithoutBase);
        }
        if !project.intensity.is_finite() {
            return Err(EngineError::BadIntensity(project.intensity));
        }
        Ok(Self {
            pre: compile_layers(&project.pre, "pre-base layer")?,
            base,
            layers: compile_layers(&project.layers, "")?,
            intensity: project.intensity,
        })
    }

    /// Display sRGB in, display sRGB out, both 0–1.
    pub fn eval(&self, input: Rgb) -> Rgb {
        let mut c = input;
        if let Some(base) = &self.base {
            // TIR's sampling (ASSUMPTIONS V-4): input clamped, tetrahedral.
            c = base.sample(apply(&self.pre, c));
        }
        let c = apply(&self.layers, c);
        let mut res = [0.0; 3];
        for k in 0..3 {
            res[k] = color::clamp01(input[k] + self.intensity * (c[k] - input[k]));
        }
        res
    }

    /// Evaluates the look at every lattice point of an `n³` cube.
    pub fn bake(&self, n: usize) -> Cube {
        Cube::from_fn(n, |rgb| self.eval(rgb))
    }

    /// The same lattice as [`Look::bake`], as float32 RGB triplets in .cube
    /// order (red fastest), evaluated in parallel: the live preview's input.
    pub fn bake_f32(&self, n: usize) -> Vec<f32> {
        bake_f32_by(n, |c| self.eval(c))
    }
}

/// Where a layer sits in the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Index in `pre` (before the base cube).
    Pre(usize),
    /// Index in `layers` (after the base cube, or all layers without one).
    Post(usize),
}

impl Place {
    /// The layer with this `id`, if the project has one.
    pub fn of(project: &Project, id: &str) -> Option<Place> {
        let has = |v: &serde_json::Value| v.get("id").and_then(|i| i.as_str()) == Some(id);
        if let Some(i) = project.pre.iter().position(has) {
            return Some(Place::Pre(i));
        }
        project.layers.iter().position(has).map(Place::Post)
    }

    pub fn layer<'a>(&self, project: &'a Project) -> Option<&'a serde_json::Value> {
        match *self {
            Place::Pre(i) => project.pre.get(i),
            Place::Post(i) => project.layers.get(i),
        }
    }
}

/// What reaches the layer at `place`: every layer before it (and the base
/// cube, for a layer after it), at full intensity, clamped to 0–1. Point
/// edits pick their colours from this and measure their area against it.
pub fn layer_input(
    project: &Project,
    base: Option<Arc<Cube>>,
    place: Place,
) -> Result<Look, EngineError> {
    let mut before = project.clone();
    before.intensity = 1.0;
    match place {
        Place::Pre(i) => {
            // Only pre layers come before it, and no base.
            before.layers = project.pre[..i.min(project.pre.len())].to_vec();
            before.pre.clear();
            before.base = project::Base::default();
            Look::compile(&before)
        }
        Place::Post(i) => {
            before.layers.truncate(i);
            Look::compile_with_base(&before, base)
        }
    }
}

/// The mean of 8-bit sRGB pixels, 0–1 (black for none).
pub fn average_rgb8(pixels: &[[u8; 3]]) -> Rgb {
    if pixels.is_empty() {
        return [0.0; 3];
    }
    let mut sum = [0u64; 3];
    for p in pixels {
        for k in 0..3 {
            sum[k] += p[k] as u64;
        }
    }
    sum.map(|v| v as f64 / pixels.len() as f64 / 255.0)
}

/// A lattice of `f` at every point of an `n³` cube, as float32 RGB in .cube
/// order (red fastest), evaluated in parallel.
pub fn bake_f32_by(n: usize, f: impl Fn(Rgb) -> Rgb + Sync) -> Vec<f32> {
    use rayon::prelude::*;
    let step = 1.0 / (n.max(2) - 1) as f64;
    let mut out = vec![0f32; n * n * n * 3];
    // One task per row (not per blue slab), so performance and efficiency
    // cores finish together instead of a few slabs trailing at the end.
    out.par_chunks_mut(n * 3)
        .with_min_len(8)
        .enumerate()
        .for_each(|(row, line)| {
            let (g, b) = (row % n, row / n);
            for r in 0..n {
                let c = f([r as f64 * step, g as f64 * step, b as f64 * step]);
                line[r * 3] = c[0] as f32;
                line[r * 3 + 1] = c[1] as f32;
                line[r * 3 + 2] = c[2] as f32;
            }
        });
    out
}

/// `Huebend project: <name> <sha256 of the look>`, the comment that ties an
/// exported cube back to the look that made it (owner, 2026-12-10: it
/// changes only when the look does).
///
/// The hash covers what shapes the cube: the project's settings and
/// layers, and the base cube's values (as float32, so a linked and an
/// embedded copy of the same cube hash alike). Left out: where things are
/// (photo, reference and base paths, the base's file hash and embedded
/// text), preview photos, references, layer names, where points were
/// picked, and the format name.
pub fn project_comment(project: &Project, base: Option<&Cube>) -> String {
    use sha2::{Digest, Sha256};
    let mut look = serde_json::to_value(project).expect("project serializes");
    if let Some(top) = look.as_object_mut() {
        for key in ["format", "base", "preview", "references"] {
            top.remove(key);
        }
        for list in ["pre", "layers"] {
            for layer in top
                .get_mut(list)
                .and_then(|v| v.as_array_mut())
                .into_iter()
                .flatten()
            {
                if let Some(l) = layer.as_object_mut() {
                    l.remove("name");
                }
                let points = layer
                    .pointer_mut("/params/points")
                    .and_then(|v| v.as_array_mut());
                for pt in points.into_iter().flatten() {
                    if let Some(pt) = pt.as_object_mut() {
                        pt.remove("at");
                    }
                }
            }
        }
    }
    let mut h = Sha256::new();
    h.update(
        serde_json::to_string(&look)
            .expect("look serializes")
            .as_bytes(),
    );
    if let Some(b) = base {
        h.update(b"\nbase cube\n");
        for p in &b.data {
            for v in p {
                h.update((*v as f32).to_le_bytes());
            }
        }
    }
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let name = cube_io::sanitize_title(&project.name);
    format!("Huebend project: {name} {hex}")
}

/// Bakes, writes and validates the `.cube` text of a project without a
/// base cube.
pub fn export_cube(project: &Project) -> Result<String, EngineError> {
    export_cube_with_base(project, None)
}

/// Bakes, writes and validates the project's `.cube` text, with its loaded
/// base cube when it has one (see [`Look::compile_with_base`]).
pub fn export_cube_with_base(
    project: &Project,
    base: Option<Arc<Cube>>,
) -> Result<String, EngineError> {
    let size = project.export.size;
    if !EXPORT_SIZES.contains(&size) {
        return Err(EngineError::BadSize(size));
    }
    let look = Look::compile_with_base(project, base)?;
    let comment = project_comment(project, look.base.as_deref());
    let mut cube = look.bake(size);
    let title = if project.export.title.is_empty() {
        &project.name
    } else {
        &project.export.title
    };
    cube.title = (!title.is_empty()).then(|| title.clone());
    // TIR skips '#' lines (docs/ASSUMPTIONS.md, V-1), so the comment is safe.
    let text = write_cube(&cube, &[&comment]);
    let v = validate_cube(&text);
    if !v.is_ok() {
        return Err(EngineError::Invalid(v.errors.join("; ")));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cube_io::parse_cube;
    use serde_json::json;

    #[test]
    fn empty_project_exports_identity_at_17_33_65() {
        for n in [17, 33, 65] {
            let mut p = Project::new("Identity");
            p.export.size = n;
            let text = export_cube(&p).unwrap();
            let v = validate_cube(&text);
            assert!(v.is_ok() && v.warnings.is_empty(), "{v:?}");
            let cube = parse_cube(&text).unwrap();
            assert_eq!(cube.size, n);
            assert_eq!(cube.title.as_deref(), Some("Identity"));
            let id = Cube::identity(n);
            for (a, b) in cube.data.iter().zip(&id.data) {
                for c in 0..3 {
                    assert!((a[c] - b[c]).abs() <= 5e-7);
                }
            }
        }
    }

    #[test]
    fn export_carries_project_hash_comment() {
        let p = Project::new("Hash\nTest");
        let text = export_cube(&p).unwrap();
        let first = text.lines().next().unwrap();
        assert!(
            first.starts_with("# Huebend project: Hash Test "),
            "{first}"
        );
        let hex = first.rsplit(' ').next().unwrap();
        assert_eq!(hex.len(), 64);
        assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
        let mut other = p.clone();
        other.intensity = 0.5;
        assert_ne!(project_comment(&p, None), project_comment(&other, None));
    }

    #[test]
    fn comment_changes_only_with_the_look() {
        let mut p = Project::new("Look");
        p.layers.push(json!({"type": "points", "id": "l1", "name": "Skin", "params": {"points": [
            {"src": [0.7, 0.5, 0.4], "shift": {"h": 5}, "at": {"image": "/a/b.jpg", "x": 0.1, "y": 0.2}}]}}));
        let before = project_comment(&p, None);
        // Where things are, and names, don't shape the cube.
        let mut moved = p.clone();
        moved.preview.images.push("/elsewhere/photo.jpg".into());
        moved.references.push(json!({"path": "/refs/x.jpg"}));
        moved.layers[0]["name"] = json!("Renamed");
        moved.layers[0]["params"]["points"][0]["at"] = json!({"image": "", "x": 0.5, "y": 0.5});
        moved.format = "LUT Studio project".into();
        assert_eq!(project_comment(&moved, None), before);
        // A setting does.
        let mut edited = p.clone();
        edited.layers[0]["params"]["points"][0]["shift"]["h"] = json!(6);
        assert_ne!(project_comment(&edited, None), before);
        // So do the base cube's values, but not how it is stored.
        let a = Cube::from_fn(3, |[r, g, b]| [r, g * 0.9, b]);
        let b = Cube::from_fn(3, |[r, g, b]| [r, g * 0.8, b]);
        let mut linked = p.clone();
        linked.base.kind = project::BaseKind::Cube;
        linked.base.path = Some("/cubes/a.cube".into());
        let mut embedded = linked.clone();
        embedded.base.path = None;
        embedded.base.embedded = Some("…".into());
        assert_eq!(
            project_comment(&linked, Some(&a)),
            project_comment(&embedded, Some(&a))
        );
        assert_ne!(
            project_comment(&linked, Some(&a)),
            project_comment(&linked, Some(&b))
        );
        assert_ne!(project_comment(&linked, Some(&a)), before);
    }

    #[test]
    fn export_is_deterministic() {
        let p = Project::new("Same");
        assert_eq!(export_cube(&p).unwrap(), export_cube(&p).unwrap());
    }

    #[test]
    fn rejects_sizes_outside_range() {
        for n in [16, 66] {
            let mut p = Project::new("x");
            p.export.size = n;
            assert_eq!(export_cube(&p), Err(EngineError::BadSize(n)));
        }
    }

    #[test]
    fn base_must_be_loaded_and_pre_needs_a_base() {
        let mut p = Project::new("x");
        p.base.kind = BaseKind::Cube;
        assert!(matches!(Look::compile(&p), Err(EngineError::MissingBase)));
        let mut p = Project::new("x");
        p.pre.push(warm());
        assert!(matches!(
            Look::compile(&p),
            Err(EngineError::PreWithoutBase)
        ));
        // A cube handed in for a project without a base is ignored.
        let look = Look::compile_with_base(&Project::new("x"), Some(Arc::new(teal(5)))).unwrap();
        assert_eq!(look.eval([0.3, 0.4, 0.5]), [0.3, 0.4, 0.5]);
    }

    /// A non-linear test base: cooler, with a lifted toe.
    fn teal(n: usize) -> Cube {
        let mut c = Cube::from_fn(n, |[r, g, b]| {
            [0.05 + 0.85 * r * r, 0.03 + 0.9 * g, 0.08 + 0.9 * b.sqrt()]
        });
        project::base::round_to_f32(&mut c);
        c
    }

    fn with_base(n: usize) -> (Project, Arc<Cube>) {
        let mut p = Project::new("Base");
        p.base = project::Base::cube_file("teal.cube", "0");
        (p, Arc::new(teal(n)))
    }

    #[test]
    fn base_alone_reproduces_its_lattice() {
        for n in [2, 17, 33] {
            let (p, base) = with_base(n);
            let look = Look::compile_with_base(&p, Some(base.clone())).unwrap();
            for (i, want) in base.data.iter().enumerate() {
                let (r, g, b) = (i % n, (i / n) % n, i / (n * n));
                let s = 1.0 / (n - 1) as f64;
                assert_eq!(look.eval([r as f64 * s, g as f64 * s, b as f64 * s]), *want);
            }
        }
    }

    /// M3 acceptance: identity layers before and after the base leave it
    /// unchanged.
    #[test]
    fn identity_layers_leave_the_base_unchanged() {
        let identities = || {
            vec![
                json!({"type": "grade", "id": "g"}),
                json!({"type": "tirRecipe", "id": "t"}),
                json!({"type": "grade", "id": "h", "opacity": 0.4,
                    "params": {"wheels": {"midtones": {"hue": 120, "strength": 0}}}}),
            ]
        };
        for n in [17, 33] {
            let (mut plain, base) = with_base(n);
            plain.export.size = n;
            let mut layered = plain.clone();
            layered.pre = identities();
            layered.layers = identities();
            let a = Look::compile_with_base(&plain, Some(base.clone())).unwrap();
            let b = Look::compile_with_base(&layered, Some(base.clone())).unwrap();
            let mut s = 11u64;
            for _ in 0..5000 {
                let mut c = [0.0; 3];
                for v in &mut c {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    *v = (s % 100_001) as f64 / 100_000.0;
                }
                let (x, y) = (a.eval(c), b.eval(c));
                assert!(
                    (0..3).all(|k| (x[k] - y[k]).abs() < 1e-6),
                    "{c:?}: {x:?} vs {y:?}"
                );
            }
            // And the exported cube is the base, to the file's 6 decimals.
            let text = export_cube_with_base(&layered, Some(base.clone())).unwrap();
            let cube = parse_cube(&text).unwrap();
            for (got, want) in cube.data.iter().zip(&base.data) {
                assert!((0..3).all(|k| (got[k] - want[k]).abs() <= 5e-7 + 1e-6));
            }
        }
    }

    /// 17³ and 33³ lattices nest in 65³ (64 is a multiple of 16 and 32), and
    /// so do their tetrahedra: a 65³ export of such a base, applied as TIR
    /// applies it, is the base itself everywhere, not only at its points.
    /// Other sizes (32³, 64³) are resampled and differ between points.
    #[test]
    fn bases_of_17_and_33_export_at_65_without_loss() {
        let worst = |n: usize| {
            let (mut p, base) = with_base(n);
            p.export.size = 65;
            let text = export_cube_with_base(&p, Some(base.clone())).unwrap();
            let out = parse_cube(&text).unwrap();
            let mut s = 5u64;
            let mut worst: f64 = 0.0;
            for _ in 0..20_000 {
                let mut c = [0.0; 3];
                for v in &mut c {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    *v = (s >> 11) as f64 / (1u64 << 53) as f64;
                }
                let (a, b) = (out.sample(c), base.sample(c));
                for k in 0..3 {
                    worst = worst.max((a[k] - b[k].clamp(0.0, 1.0)).abs());
                }
            }
            worst
        };
        for n in [17, 33] {
            assert!(worst(n) <= 1e-6, "{n}: {}", worst(n));
        }
        assert!(worst(32) > 1e-5, "32³ should resample");
    }

    #[test]
    fn chain_order_is_pre_base_post_then_intensity() {
        let (mut p, base) = with_base(17);
        let darken = json!({"type": "tirRecipe", "params": {"exposure": -1}});
        p.pre = vec![darken.clone()];
        p.layers = vec![warm()];
        p.intensity = 0.5;
        let look = Look::compile_with_base(&p, Some(base.clone())).unwrap();
        let pre_only = {
            let mut q = Project::new("q");
            q.layers = vec![darken];
            Look::compile(&q).unwrap()
        };
        let post_only = Look::compile(&with_layers(vec![warm()])).unwrap();
        let c = [0.6, 0.5, 0.4];
        let chained = post_only.eval(base.sample(pre_only.eval(c)));
        let got = look.eval(c);
        for k in 0..3 {
            let want = (c[k] + 0.5 * (chained[k] - c[k])).clamp(0.0, 1.0);
            assert!((got[k] - want).abs() < 1e-12, "{got:?} vs {want}");
        }
        // Disabled pre layers are skipped.
        p.pre[0]["enabled"] = json!(false);
        p.intensity = 1.0;
        let look = Look::compile_with_base(&p, Some(base.clone())).unwrap();
        let want = post_only.eval(base.sample(c));
        assert_eq!(look.eval(c), want.map(color::clamp01));
    }

    #[test]
    fn out_of_range_base_values_are_clamped_at_the_end() {
        let mut p = Project::new("x");
        p.base = project::Base::cube_file("hot.cube", "0");
        let hot = Arc::new(Cube::from_fn(2, |[r, g, b]| [r * 1.5, g - 0.2, b]));
        p.export.size = 17;
        let text = export_cube_with_base(&p, Some(hot)).unwrap();
        assert!(validate_cube(&text).is_ok());
    }

    #[test]
    fn pre_layer_errors_name_the_list() {
        let (mut p, base) = with_base(5);
        p.pre = vec![json!({"type": "grade", "opacity": 3})];
        let err = Look::compile_with_base(&p, Some(base)).unwrap_err();
        assert!(err.to_string().contains("pre-base"), "{err}");
    }

    fn with_layers(layers: Vec<serde_json::Value>) -> Project {
        let mut p = Project::new("x");
        p.layers = layers;
        p
    }

    fn warm() -> serde_json::Value {
        json!({"type": "tirRecipe", "id": "a", "params": {"gain": [1.2, 1.0, 0.8]}})
    }

    #[test]
    fn opacity_blends_each_layer() {
        let full = Look::compile(&with_layers(vec![warm()])).unwrap();
        let mut half = warm();
        half["opacity"] = json!(0.5);
        let half = Look::compile(&with_layers(vec![half])).unwrap();
        let c = [0.4, 0.5, 0.6];
        let (f, h) = (full.eval(c), half.eval(c));
        for k in 0..3 {
            assert!((h[k] - (c[k] + 0.5 * (f[k] - c[k]))).abs() < 1e-12);
        }
        assert!(f[0] > c[0] && f[2] < c[2]);
    }

    /// An sRGB grey with OKLab L = `l` (0–100).
    fn grey_at(l: f64) -> Rgb {
        color::oklab_to_srgb([l / 100.0, 0.0, 0.0])
    }

    #[test]
    fn range_weight_fades_in_and_out() {
        let r = Range {
            lo: [20.0, 40.0],
            hi: [60.0, 80.0],
        };
        let w = |l: f64| range_weight(&r, grey_at(l));
        assert!(w(10.0) < 1e-9 && w(90.0) < 1e-9);
        assert!((w(50.0) - 1.0).abs() < 1e-9);
        assert!((w(30.0) - 0.5).abs() < 1e-6 && (w(70.0) - 0.5).abs() < 1e-6);
        // No lower / upper limit.
        let shadows = Range {
            lo: [0.0, 0.0],
            hi: [30.0, 55.0],
        };
        assert_eq!(range_weight(&shadows, [0.0; 3]), 1.0);
        assert!(range_weight(&shadows, [1.0; 3]) < 1e-9);
        let highs = Range {
            lo: [60.0, 80.0],
            hi: [100.0, 100.0],
        };
        assert!((range_weight(&highs, [1.0; 3]) - 1.0).abs() < 1e-9);
        assert_eq!(range_weight(&highs, [0.0; 3]), 0.0);
        // A hard edge steps.
        let hard = Range {
            lo: [50.0, 50.0],
            hi: [100.0, 100.0],
        };
        assert_eq!(range_weight(&hard, grey_at(49.0)), 0.0);
        assert_eq!(range_weight(&hard, grey_at(51.0)), 1.0);
    }

    #[test]
    fn range_limits_a_layer_to_its_tones() {
        let mut w = warm();
        w["range"] = json!([0, 0, 30, 55]);
        let look = Look::compile(&with_layers(vec![w])).unwrap();
        let full = Look::compile(&with_layers(vec![warm()])).unwrap();
        // Outside the range the colour is untouched, inside it's the layer.
        let bright = grey_at(80.0);
        assert_eq!(look.eval(bright), bright);
        let dark = grey_at(20.0);
        let (a, b) = (look.eval(dark), full.eval(dark));
        for k in 0..3 {
            assert!((a[k] - b[k]).abs() < 1e-12);
        }
        // Opacity multiplies the range weight.
        let mut half = warm();
        half["range"] = json!([0, 0, 30, 55]);
        half["opacity"] = json!(0.5);
        let h = Look::compile(&with_layers(vec![half])).unwrap().eval(dark);
        for k in 0..3 {
            assert!((h[k] - (dark[k] + 0.5 * (b[k] - dark[k]))).abs() < 1e-12);
        }
    }

    #[test]
    fn soft_ranges_pass_the_banding_check() {
        for range in [
            [0, 0, 30, 55],
            [25, 45, 70, 90],
            [60, 80, 100, 100],
            [10, 20, 30, 40],
        ] {
            let mut w = warm();
            w["range"] = json!(range);
            let look = Look::compile(&with_layers(vec![w])).unwrap();
            let b = banding::check(|c| look.eval(c));
            assert_eq!(b.spikes, 0, "{range:?}: {b:?}");
        }
    }

    /// A residual layer keyed to `of`, adding `f(x)` at that layer's input.
    fn residual(of: &str, n: usize, f: impl Fn(Rgb) -> Rgb) -> serde_json::Value {
        let cube = Cube::from_fn(n, f);
        json!({"type": "residual", "id": "res", "name": "Leftover",
               "params": {"of": of, "data": project::base::encode_embedded(&cube)}})
    }

    #[test]
    fn residual_adds_at_its_layers_input() {
        let shift = |c: Rgb| [0.05 * c[0], -0.02, 0.0];
        let p = with_layers(vec![warm(), residual("a", 17, shift)]);
        let look = Look::compile(&p).unwrap();
        let only = Look::compile(&with_layers(vec![warm()])).unwrap();
        // At lattice points the residual is exact, keyed to the input x.
        let x = [0.5, 0.25, 0.75];
        let (got, w) = (look.eval(x), only.eval(x));
        let d = shift(x);
        for k in 0..3 {
            assert!(
                (got[k] - (w[k] + d[k]).clamp(0.0, 1.0)).abs() < 1e-6,
                "{got:?}"
            );
        }
        // Turning the Grade off keeps the residual keyed to the same input.
        let mut off = warm();
        off["enabled"] = json!(false);
        let look = Look::compile(&with_layers(vec![off, residual("a", 17, shift)])).unwrap();
        let got = look.eval(x);
        for k in 0..3 {
            assert!((got[k] - (x[k] + d[k])).abs() < 1e-6);
        }
    }

    #[test]
    fn residual_needs_its_layer_above_it() {
        let shift = |_: Rgb| [0.01, 0.0, 0.0];
        for layers in [
            vec![residual("a", 3, shift), warm()],
            vec![warm(), residual("zz", 3, shift)],
            vec![warm(), residual("", 3, shift)],
        ] {
            assert!(matches!(
                Look::compile(&with_layers(layers)),
                Err(EngineError::BadLayer { .. })
            ));
        }
        // A disabled residual doesn't need it.
        let mut r = residual("zz", 3, shift);
        r["enabled"] = json!(false);
        assert!(Look::compile(&with_layers(vec![warm(), r])).is_ok());
        // Bad data is an error.
        let mut r = residual("a", 3, shift);
        r["params"]["data"] = json!("AAAA");
        assert!(Look::compile(&with_layers(vec![warm(), r])).is_err());
    }

    #[test]
    fn intensity_blends_against_original_input() {
        let mut p = with_layers(vec![warm()]);
        let full = Look::compile(&p).unwrap().eval([0.5; 3]);
        p.intensity = 0.25;
        let quarter = Look::compile(&p).unwrap().eval([0.5; 3]);
        for k in 0..3 {
            assert!((quarter[k] - (0.5 + 0.25 * (full[k] - 0.5))).abs() < 1e-12);
        }
    }

    #[test]
    fn hue_and_saturation_keep_their_part() {
        use color::{lab_to_lch, srgb_to_oklab};
        let lch = |c: Rgb| lab_to_lch(srgb_to_oklab(c));
        let hue_diff = |a: f64, b: f64| (a - b + 540.0).rem_euclid(360.0) - 180.0;
        // Clearly coloured input and output (chroma well above BLEND_GREY).
        for (c, out) in [
            ([0.7, 0.4, 0.3], [0.5, 0.6, 0.2]),
            ([0.2, 0.4, 0.7], [0.6, 0.3, 0.8]),
            ([0.3, 0.6, 0.3], [0.2, 0.3, 0.1]),
        ] {
            let (i, o) = (lch(c), lch(out));
            let h = lch(blend(Blend::Hue, c, out));
            assert!(
                (h[0] - i[0]).abs() < 1e-9 && (h[1] - i[1]).abs() < 1e-9,
                "{c:?}"
            );
            assert!(hue_diff(h[2], o[2]).abs() < 1e-6, "{c:?} {h:?} {o:?}");
            let s = lch(blend(Blend::Saturation, c, out));
            assert!(
                (s[0] - i[0]).abs() < 1e-9 && (s[1] - o[1]).abs() < 1e-9,
                "{c:?}"
            );
            assert!(hue_diff(s[2], i[2]).abs() < 1e-6, "{c:?}");
        }
        // A grey stays grey, whatever the layer does to it (to the OKLab
        // matrices' rounding: an sRGB grey has chroma ~2e-8).
        for mode in [Blend::Hue, Blend::Saturation] {
            let g = srgb_to_oklab(blend(mode, [0.5; 3], [0.7, 0.5, 0.3]));
            assert!(g[1].hypot(g[2]) < 1e-7, "{mode:?} {g:?}");
        }
        // Output gone grey: hue keeps the input's colour.
        let c = [0.7, 0.4, 0.3];
        let h = lch(blend(Blend::Hue, c, [0.45; 3]));
        assert!((h[1] - lch(c)[1]).abs() < 1e-9 && hue_diff(h[2], lch(c)[2]).abs() < 1e-6);
    }

    #[test]
    fn hue_and_saturation_have_no_steps_through_grey() {
        // A warming, saturating grade, then each mode, along fine paths
        // that cross grey: neighbouring samples stay close.
        let grade = json!({"type": "grade", "params": {"saturation": 60,
            "wheels": {"midtones": {"hue": 40, "strength": 60}}}});
        let look = Look::compile(&with_layers(vec![grade])).unwrap();
        let op = |c: Rgb| look.layers[0].op.eval(c);
        // Fully desaturating layer: the output is grey everywhere.
        let grey = |c: Rgb| [color::luma709(c); 3];
        let steps = 4000;
        for mode in [Blend::Hue, Blend::Saturation] {
            for (from, to) in [
                ([0.55, 0.45, 0.45], [0.45, 0.55, 0.55]),
                ([0.5, 0.5, 0.42], [0.5, 0.5, 0.58]),
            ] {
                for layer in [&op as &dyn Fn(Rgb) -> Rgb, &grey] {
                    let at = |t: f64| -> Rgb {
                        let c = std::array::from_fn(|k| from[k] + t * (to[k] - from[k]));
                        blend(mode, c, layer(c))
                    };
                    let mut prev = at(0.0);
                    for n in 1..=steps {
                        let cur = at(n as f64 / steps as f64);
                        let jump = (0..3).map(|k| (cur[k] - prev[k]).abs()).fold(0.0, f64::max);
                        assert!(jump < 2e-3, "{mode:?} step {n}: {jump}");
                        prev = cur;
                    }
                }
            }
        }
    }

    #[test]
    fn luminosity_keeps_colour_and_color_keeps_lightness() {
        use color::srgb_to_oklab;
        let grade = |blend: &str| {
            json!({"type": "grade", "blend": blend, "params": {"contrast": 40, "saturation": 60,
                "wheels": {"midtones": {"hue": 40, "strength": 50}}}})
        };
        // On the layer's own (unclamped) result; the chain clamps later.
        let normal = Look::compile(&with_layers(vec![grade("normal")])).unwrap();
        let lum = Look::compile(&with_layers(vec![grade("luminosity")])).unwrap();
        assert_eq!(lum.layers[0].blend, Blend::Luminosity);
        for c in [
            [0.6, 0.45, 0.35],
            [0.3, 0.4, 0.5],
            [0.5, 0.5, 0.5],
            [0.2, 0.5, 0.25],
        ] {
            let out = normal.layers[0].op.eval(c);
            let i = srgb_to_oklab(c);
            let n = srgb_to_oklab(out);
            let l = srgb_to_oklab(blend(Blend::Luminosity, c, out));
            let k = srgb_to_oklab(blend(Blend::Color, c, out));
            // Luminosity: the grade's lightness, the input's a/b.
            assert!(
                (l[0] - n[0]).abs() < 1e-9
                    && (l[1] - i[1]).abs() < 1e-9
                    && (l[2] - i[2]).abs() < 1e-9,
                "{c:?}"
            );
            // Color: the input's lightness, the grade's a/b.
            assert!(
                (k[0] - i[0]).abs() < 1e-9
                    && (k[1] - n[1]).abs() < 1e-9
                    && (k[2] - n[2]).abs() < 1e-9,
                "{c:?}"
            );
            assert_eq!(blend(Blend::Normal, c, out), out);
        }
        // In the chain, a grey stays grey under a luminosity contrast grade
        // (to the OKLab matrices' rounding, ~1e-9).
        let g = lum.eval([0.4; 3]);
        assert!(
            (g[0] - g[1]).abs() < 1e-7 && (g[1] - g[2]).abs() < 1e-7,
            "{g:?}"
        );
        // Opacity still blends the blended result against the input.
        let mut half = grade("luminosity");
        half["opacity"] = json!(0.5);
        let half = Look::compile(&with_layers(vec![half])).unwrap();
        let c = [0.6, 0.45, 0.35];
        let (h, f) = (half.eval(c), lum.eval(c));
        assert!((0..3).all(|k| (h[k] - (c[k] + 0.5 * (f[k] - c[k]))).abs() < 1e-12));
    }

    #[test]
    fn layers_apply_in_order() {
        let desat = json!({"type": "grade", "params": {"saturation": -100}});
        let a = Look::compile(&with_layers(vec![warm(), desat.clone()])).unwrap();
        let b = Look::compile(&with_layers(vec![desat, warm()])).unwrap();
        let c = [0.5; 3];
        let (oa, ob) = (a.eval(c), b.eval(c));
        // Warm then desaturate ends near grey; the other way round stays warm.
        assert!((oa[0] - oa[2]).abs() < 1e-6, "{oa:?}");
        assert!(ob[0] - ob[2] > 0.05, "{ob:?}");
    }

    #[test]
    fn disabled_and_zero_opacity_layers_do_nothing() {
        let mut off = warm();
        off["enabled"] = json!(false);
        let mut zero = warm();
        zero["opacity"] = json!(0.0);
        let future = json!({"type": "hologram", "enabled": false});
        let look = Look::compile(&with_layers(vec![off, zero, future])).unwrap();
        assert!(look.layers.is_empty());
        let p = with_layers(vec![json!({"type": "grade", "blend": "screen"})]);
        assert!(matches!(
            Look::compile(&p),
            Err(EngineError::BadLayer { .. })
        ));
    }

    #[test]
    fn rejects_unknown_enabled_types_and_bad_layers() {
        let p = with_layers(vec![json!({"type": "hologram"})]);
        assert!(matches!(
            Look::compile(&p),
            Err(EngineError::Unsupported(_))
        ));
        let p = with_layers(vec![json!({"type": "grade", "name": "G",
            "params": {"curves": {"red": [[0, 0]]}}})]);
        let err = Look::compile(&p).unwrap_err();
        assert!(err.to_string().contains("curves.red"), "{err}");
        let p = with_layers(vec![json!({"type": "grade", "opacity": 2})]);
        assert!(matches!(
            Look::compile(&p),
            Err(EngineError::BadLayer { .. })
        ));
    }

    #[test]
    fn layered_project_exports_valid_cube() {
        let grade = json!({"type": "grade", "params": {"contrast": 30,
            "wheels": {"shadows": {"hue": 220, "strength": 40}}}});
        let mut p = with_layers(vec![warm(), grade]);
        p.export.size = 17;
        let text = export_cube(&p).unwrap();
        let v = validate_cube(&text);
        assert!(v.is_ok() && v.warnings.is_empty(), "{v:?}");
        assert_eq!(text, export_cube(&p).unwrap());
    }

    /// 62 values in −1..1, mapped onto every control's documented range.
    fn random_layers(v: &[f64]) -> Vec<serde_json::Value> {
        let s = |i: usize| v[i] * 100.0; // −100..100
        let p = |i: usize| (v[i] + 1.0) * 50.0; // 0..100
        let h = |i: usize| (v[i] + 1.0) * 180.0; // 0..360
        let rgb = |i: usize, lo: f64, hi: f64| {
            json!([0, 1, 2].map(|k| lo + (v[i + k] + 1.0) / 2.0 * (hi - lo)))
        };
        let pts = |i: usize| {
            json!([
                [0, p(i) * 0.6],
                [128, 128.0 + v[i + 1] * 100.0],
                [255, 255.0 - p(i + 2) * 0.6]
            ])
        };
        let band = |i: usize| json!({"hue": s(i), "saturation": s(i + 1), "lightness": s(i + 2)});
        let wheel = |i: usize| json!({"hue": h(i), "strength": p(i + 1), "lightness": s(i + 2)});
        let recipe = json!({"type": "tirRecipe", "opacity": (v[0] + 1.0) / 2.0, "params": {
            "gain": rgb(1, 0.0, 2.0), "exposure": v[4] * 5.0, "contrast": s(5),
            "lift": rgb(6, -0.5, 0.5), "gamma": rgb(9, 0.2, 5.0), "wheelGain": rgb(12, 0.0, 2.0),
            "saturation": s(15),
            "splitTone": {"shadowHue": h(16), "shadowStrength": p(17), "highlightHue": h(18),
                "highlightStrength": p(19), "balance": s(20)},
            "monochrome": {"enabled": v[21] > 0.5, "mix": rgb(22, 0.0, 1.0)},
            "curves": {"luma": pts(25), "red": pts(28)}}});
        let grade = json!({"type": "grade", "opacity": (v[31] + 1.0) / 2.0, "params": {
            "calibration": {"red": {"hue": s(32), "saturation": s(33)},
                "green": {"hue": s(34), "saturation": s(35)},
                "blue": {"hue": s(36), "saturation": s(37)}},
            "contrast": s(38), "curves": {"blue": pts(39)},
            "hsl": {"red": band(42), "aqua": band(45), "blue": band(48)},
            "saturation": s(51),
            "wheels": {"shadows": wheel(52), "midtones": wheel(55), "highlights": wheel(58),
                "balance": s(61)}}});
        vec![recipe, grade]
    }

    proptest::proptest! {
        #[test]
        fn random_layers_stay_finite_and_in_range(
            v in proptest::collection::vec(-1.0f64..1.0, 62),
            r in 0.0f64..=1.0, g in 0.0f64..=1.0, b in 0.0f64..=1.0,
        ) {
            let look = Look::compile(&with_layers(random_layers(&v))).unwrap();
            for l in &look.layers {
                let raw = l.op.eval([r, g, b]);
                proptest::prop_assert!(raw.iter().all(|x| x.is_finite()), "{raw:?}");
            }
            let out = look.eval([r, g, b]);
            for x in out {
                proptest::prop_assert!(x.is_finite() && (0.0..=1.0).contains(&x));
            }
        }
    }

    #[test]
    fn layer_input_is_everything_before_the_layer() {
        let (mut p, base) = with_base(17);
        let darken = json!({"type": "tirRecipe", "id": "d", "params": {"exposure": -1}});
        let target = json!({"type": "grade", "id": "t", "params": {"saturation": 50}});
        p.pre = vec![darken.clone(), json!({"type": "grade", "id": "u"})];
        p.layers = vec![warm(), target];
        p.intensity = 0.3;
        assert_eq!(Place::of(&p, "u"), Some(Place::Pre(1)));
        assert_eq!(Place::of(&p, "t"), Some(Place::Post(1)));
        assert_eq!(Place::of(&p, "nope"), None);
        let c = [0.6, 0.5, 0.4];
        // Before the second pre layer: only the first one.
        let only_darken = Look::compile(&with_layers(vec![darken])).unwrap();
        let got = layer_input(&p, Some(base.clone()), Place::Pre(1))
            .unwrap()
            .eval(c);
        assert_eq!(got, only_darken.eval(c));
        // Before the post layer "t": pre layers, base, then "warm", at full
        // intensity.
        let mut chain = p.clone();
        chain.layers.truncate(1);
        chain.intensity = 1.0;
        let want = Look::compile_with_base(&chain, Some(base.clone()))
            .unwrap()
            .eval(c);
        let got = layer_input(&p, Some(base.clone()), Place::Post(1))
            .unwrap()
            .eval(c);
        assert_eq!(got, want);
        // The first layer of all sees the photo itself.
        let got = layer_input(&p, Some(base), Place::Pre(0)).unwrap().eval(c);
        assert_eq!(got, c);
    }

    #[test]
    fn average_of_8_bit_pixels() {
        assert_eq!(average_rgb8(&[]), [0.0; 3]);
        assert_eq!(average_rgb8(&[[255, 0, 51], [255, 0, 0]]), [1.0, 0.0, 0.1]);
    }

    #[test]
    fn bake_f32_matches_bake() {
        let grade = json!({"type": "grade", "params": {"contrast": 30, "saturation": 20}});
        let look = Look::compile(&with_layers(vec![warm(), grade])).unwrap();
        let cube = look.bake(9);
        let flat = look.bake_f32(9);
        assert_eq!(flat.len(), 9 * 9 * 9 * 3);
        for (i, c) in cube.data.iter().enumerate() {
            for k in 0..3 {
                assert!((flat[i * 3 + k] as f64 - c[k]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn identity_on_test_chart() {
        let look = Look::compile(&Project::new("x")).unwrap();
        for patch in testkit::chart::patches() {
            assert_eq!(look.eval(patch.rgb), patch.rgb, "{}", patch.name);
        }
    }

    proptest::proptest! {
        #[test]
        fn output_is_finite_and_in_range(
            r in -1.0f64..2.0, g in -1.0f64..2.0, b in -1.0f64..2.0,
            intensity in -2.0f64..3.0
        ) {
            let mut p = Project::new("x");
            p.intensity = intensity;
            let out = Look::compile(&p).unwrap().eval([r, g, b]);
            for v in out {
                proptest::prop_assert!(v.is_finite() && (0.0..=1.0).contains(&v));
            }
        }
    }
}
