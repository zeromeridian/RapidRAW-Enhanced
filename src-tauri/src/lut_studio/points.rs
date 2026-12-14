//! Plain functions behind the point-edit commands: picking a colour on a preview photo, what the
//! list shows for each point, the "Show area" lattice, and the banding check for Export. The
//! maths is in `engine`; this module finds the layer and shapes the results for the UI.
//! Adapted from Huebend's `src-tauri/src/points.rs` (`SOURCE.md`): a pick averages ThisIsRAW's
//! 16-bit preview pixels instead of 8-bit ones (owner, 2026-12-14), and the banding check names
//! its colour as codes (`words::ColourName`).

use super::words::{self, ColourName};
use cube_io::Cube;
use engine::{Look, Place, Rgb};
use project::Project;
use project::layer::{Layer, LayerKind, Point};
use serde::Serialize;
use std::sync::Arc;

/// How dark colours the selected point doesn't change are drawn in "Show area" (display sRGB ×
/// this).
pub const AREA_DIM: f64 = 0.3;
/// Weight at which a colour counts as fully in the area.
pub const AREA_FULL: f64 = 0.02;

/// `#rrggbb` for a display sRGB colour (clamped).
pub fn hex(c: Rgb) -> String {
    let [r, g, b] = to8(c);
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn to8(c: Rgb) -> [u8; 3] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn place(project: &Project, layer_id: &str) -> Result<Place, String> {
    Place::of(project, layer_id).ok_or_else(|| format!("no layer with id {layer_id:?}"))
}

/// The layer's points, from a `points` layer.
fn points_of(project: &Project, at: Place) -> Result<Vec<Point>, String> {
    let value = at.layer(project).ok_or("layer not found")?;
    let layer = Layer::from_value(value).map_err(|e| e.to_string())?;
    match layer.kind {
        LayerKind::Points(p) => Ok(p.points),
        other => Err(format!("{} is not a points layer", other.type_name())),
    }
}

/// The mean of RGB triplets (0–1).
fn average(pixels: &[[f32; 3]]) -> Rgb {
    let mut sum = [0f64; 3];
    for p in pixels {
        for (s, &v) in sum.iter_mut().zip(p) {
            *s += f64::from(v);
        }
    }
    sum.map(|s| s / pixels.len() as f64)
}

/// A colour picked on a photo, as the layer sees it.
#[derive(Debug, Serialize, PartialEq)]
pub struct Picked {
    /// Display sRGB 0–1: the point's `src`.
    pub rgb: Rgb,
    pub rgb8: [u8; 3],
}

/// `pixels`: RGB triplets (0–1) of the preview photo around the clicked spot, ThisIsRAW's 16-bit
/// render. Their mean goes through every layer before `layer_id` (and the base cube, for a layer
/// after it).
pub fn pick(
    project: &Project,
    base: Option<Arc<Cube>>,
    layer_id: &str,
    pixels: &[f32],
) -> Result<Picked, String> {
    let at = place(project, layer_id)?;
    let px = pixels.as_chunks::<3>().0;
    if px.is_empty() {
        return Err("no pixels to pick from".into());
    }
    let input = engine::layer_input(project, base, at).map_err(|e| e.to_string())?;
    let rgb = input.eval(average(px));
    Ok(Picked {
        rgb,
        rgb8: to8(rgb),
    })
}

/// What the points list shows for one point.
#[derive(Debug, Serialize, PartialEq)]
pub struct PointView {
    pub src_hex: String,
    pub src8: [u8; 3],
    pub result_hex: String,
    /// Share of the reach limit the move uses; above 1 it is cut short.
    pub used: f64,
    /// The smallest radius that fits the move.
    pub fitting_radius: f64,
}

pub fn describe(project: &Project, layer_id: &str) -> Result<Vec<PointView>, String> {
    let at = place(project, layer_id)?;
    Ok(points_of(project, at)?
        .iter()
        .map(|p| {
            let info = engine::points::describe(p);
            PointView {
                src_hex: hex(p.src),
                src8: to8(p.src),
                result_hex: hex(info.result),
                used: info.used,
                fitting_radius: info.fitting_radius,
            }
        })
        .collect())
}

/// The look with every colour point `index` doesn't change drawn darker, for "Show area": the
/// same lattice format as `preview::bake`.
pub fn bake_area(
    project: &Project,
    base: Option<Arc<Cube>>,
    layer_id: &str,
    index: usize,
    n: usize,
) -> Result<Vec<u8>, String> {
    if !(2..=65).contains(&n) {
        return Err(format!("preview size {n} is outside 2–65"));
    }
    let at = place(project, layer_id)?;
    let point = points_of(project, at)?
        .into_iter()
        .nth(index)
        .ok_or_else(|| format!("no point {index}"))?;
    let look = Look::compile_with_base(project, base.clone()).map_err(|e| e.to_string())?;
    let input = engine::layer_input(project, base, at).map_err(|e| e.to_string())?;
    let data = engine::bake_f32_by(n, |c| {
        let w = engine::points::weight(&point, input.eval(c));
        let k = AREA_DIM + (1.0 - AREA_DIM) * (w / AREA_FULL).min(1.0);
        look.eval(c).map(|v| v * k)
    });
    Ok(super::preview::lattice_bytes(n, &data))
}

/// Which of the banding check's paths (`engine::banding::paths`) a spike is on.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BandingPath {
    GreyRamp,
    HueSaturated,
    HueMuted,
    HueDark,
}

impl BandingPath {
    fn of(name: &str) -> Result<Self, String> {
        match name {
            "grey ramp" => Ok(Self::GreyRamp),
            "hue sweep, saturated" => Ok(Self::HueSaturated),
            "hue sweep, muted" => Ok(Self::HueMuted),
            "hue sweep, dark" => Ok(Self::HueDark),
            other => Err(format!("unknown banding path {other:?}")),
        }
    }
}

/// The banding check's result for Export.
#[derive(Debug, Serialize, PartialEq)]
pub struct BandingView {
    pub spikes: usize,
    pub path: BandingPath,
    /// The input colour of the strongest spike, 8-bit.
    pub at8: [u8; 3],
    /// The same colour named.
    pub at_name: ColourName,
}

pub fn banding(project: &Project, base: Option<Arc<Cube>>) -> Result<BandingView, String> {
    let look = Look::compile_with_base(project, base).map_err(|e| e.to_string())?;
    let b = engine::banding::check(|c| look.eval(c));
    Ok(BandingView {
        spikes: b.spikes,
        path: BandingPath::of(b.path)?,
        at8: to8(b.at),
        at_name: words::colour_name(b.at),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn project() -> Project {
        let mut p = Project::new("x");
        p.layers = vec![
            json!({"type": "tirRecipe", "id": "warm", "params": {"gain": [1.2, 1.0, 0.8]}}),
            json!({"type": "points", "id": "pts", "params": {"points": [
                {"src": [0.5, 0.5, 0.5], "shift": {"l": 0.05}, "radius": 0.1},
                {"src": [0.8, 0.3, 0.2], "shift": {"l": 0.3}, "radius": 0.05}
            ]}}),
        ];
        p
    }

    #[test]
    fn picks_the_colour_the_layer_sees() {
        let p = project();
        let grey = [0.5f32; 3].repeat(25);
        let picked = pick(&p, None, "pts", &grey).unwrap();
        // The warm layer comes first, so the grey arrives warm.
        assert!(picked.rgb[0] > picked.rgb[2], "{picked:?}");
        let warm = Look::compile(&{
            let mut q = p.clone();
            q.layers.truncate(1);
            q
        })
        .unwrap();
        assert_eq!(picked.rgb, warm.eval([0.5; 3]));
        // The first layer sees the photo itself.
        assert_eq!(pick(&p, None, "warm", &grey).unwrap().rgb, [0.5; 3]);
        assert!(pick(&p, None, "nope", &grey).is_err());
        assert!(pick(&p, None, "pts", &[]).is_err());
    }

    /// The 16-bit pick keeps what 8 bits would round away: a patch between two 8-bit steps.
    #[test]
    fn picks_finer_than_eight_bits() {
        let p = project();
        let v = 32768.0f32 / 65535.0;
        let picked = pick(&p, None, "warm", &[v; 3].repeat(25)).unwrap();
        assert!((picked.rgb[0] - f64::from(v)).abs() < 1e-9, "{picked:?}");
        assert_eq!(picked.rgb8, [128, 128, 128]);
    }

    #[test]
    fn describes_each_point() {
        let v = describe(&project(), "pts").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].src_hex, "#808080");
        assert!(v[0].used < 1.0 && v[1].used > 1.0, "{v:?}");
        assert!(v[1].fitting_radius > 0.3);
        assert!(describe(&project(), "warm").is_err());
    }

    #[test]
    fn area_dims_what_the_point_does_not_reach() {
        let p = project();
        let look = Look::compile(&p).unwrap();
        let bytes = bake_area(&p, None, "pts", 0, 9).unwrap();
        let data: Vec<f32> = bytes[4..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        // Black (index 0) is far from mid-grey: dimmed. The lattice point at 0.5 grey
        // (4, 4, 4) is warmed first, but still close: full.
        let at = |i: usize| [data[i * 3], data[i * 3 + 1], data[i * 3 + 2]];
        let mid = 4 + 4 * 9 + 4 * 81;
        let want_mid = look.eval([0.5; 3]);
        assert!((0..3).all(|k| (f64::from(at(mid)[k]) - want_mid[k]).abs() < 1e-6));
        let white = 9 * 9 * 9 - 1;
        let want_white = look.eval([1.0; 3]);
        assert!((0..3).all(|k| (f64::from(at(white)[k]) - AREA_DIM * want_white[k]).abs() < 1e-6));
        assert!(bake_area(&p, None, "pts", 5, 9).is_err());
    }

    #[test]
    fn banding_of_a_clean_look() {
        let b = banding(&project(), None).unwrap();
        assert_eq!(b.spikes, 0, "{b:?}");
    }

    /// A hard step in a tone curve is a spike on the grey ramp.
    #[test]
    fn banding_finds_a_step_and_names_its_path() {
        let mut p = Project::new("x");
        p.layers = vec![json!({"type": "grade", "id": "g", "params": {
            "curves": {"luma": [[0, 0], [127, 100], [128, 160], [255, 255]]}
        }})];
        let b = banding(&p, None).unwrap();
        assert!(b.spikes > 0, "{b:?}");
        assert_eq!(b.path, BandingPath::GreyRamp);
    }

    #[test]
    fn every_banding_path_has_a_code() {
        for (name, _) in engine::banding::paths() {
            assert!(BandingPath::of(name).is_ok(), "{name}");
        }
    }
}
