//! "Show where it applies" for a layer's tone range (docs/UI.md "Tone
//! range"): a preview lattice that draws each colour as a grey, white where
//! the layer applies fully and black where it doesn't. The weight comes from
//! `engine::range_weight` on what reaches the layer.

use cube_io::Cube;
use engine::Place;
use project::Project;
use project::layer::Layer;
use std::sync::Arc;

/// The mask lattice (binary, as `bake_preview`). A layer without a range
/// applies everywhere, so its mask is white.
pub fn bake_range(
    project: &Project,
    base: Option<Arc<Cube>>,
    layer_id: &str,
    n: usize,
) -> Result<Vec<u8>, String> {
    if !(2..=65).contains(&n) {
        return Err(format!("preview size {n} is outside 2–65"));
    }
    let at =
        Place::of(project, layer_id).ok_or_else(|| format!("no layer with id {layer_id:?}"))?;
    let value = at.layer(project).ok_or("layer not found")?;
    let range = Layer::from_value(value).map_err(|e| e.to_string())?.range;
    let input = engine::layer_input(project, base, at).map_err(|e| e.to_string())?;
    let data = engine::bake_f32_by(n, |c| {
        let w = range.map_or(1.0, |r| engine::range_weight(&r, input.eval(c)));
        [w; 3]
    });
    Ok(super::preview::lattice_bytes(n, &data))
}

/// The range's weight at OKLab L 0, 2, …, 100 (51 samples), for drawing
/// its curve. An invalid range is an error.
pub fn curve(range: [f64; 4]) -> Result<Vec<f64>, String> {
    let r = project::layer::Range::from_slice(&range)
        .ok_or_else(|| format!("invalid tone range {range:?}"))?;
    Ok((0..=50)
        .map(|i| engine::range_weight_at(&r, f64::from(i) * 2.0))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn floats(bytes: &[u8]) -> Vec<f32> {
        bytes[4..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect()
    }

    #[test]
    fn mask_is_white_where_the_layer_applies() {
        let mut p = Project::new("t");
        p.layers = vec![json!({"type": "grade", "id": "g", "range": [0, 0, 30, 55]})];
        let data = floats(&bake_range(&p, None, "g", 9).unwrap());
        let at = |i: usize| data[i * 3];
        assert_eq!(at(0), 1.0, "black is in the shadows");
        assert_eq!(at(9 * 9 * 9 - 1), 0.0, "white is not");
        // Without a range: white everywhere.
        p.layers = vec![json!({"type": "grade", "id": "g"})];
        assert!(
            floats(&bake_range(&p, None, "g", 5).unwrap())
                .iter()
                .all(|&v| v == 1.0)
        );
        assert!(bake_range(&p, None, "nope", 5).is_err());
        assert!(bake_range(&p, None, "g", 99).is_err());
    }

    #[test]
    fn curve_samples_the_weight() {
        let c = curve([0.0, 0.0, 30.0, 55.0]).unwrap();
        assert_eq!(c.len(), 51);
        assert_eq!(c[0], 1.0);
        assert_eq!(c[15], 1.0);
        assert!(c[20] > 0.0 && c[20] < 1.0);
        assert_eq!(c[50], 0.0);
        assert!(curve([0.0, 50.0, 40.0, 60.0]).is_err());
    }

    #[test]
    fn mask_follows_what_reaches_the_layer() {
        // A first layer that brightens everything pushes black out of the
        // second layer's shadows.
        let mut p = Project::new("t");
        p.layers = vec![
            json!({"type": "tirRecipe", "id": "up", "params": {"exposure": 3}}),
            json!({"type": "grade", "id": "g", "range": [0, 0, 30, 55]}),
        ];
        let data = floats(&bake_range(&p, None, "g", 9).unwrap());
        assert!(
            data[3 * (4 + 4 * 9 + 4 * 81)] < 0.5,
            "mid grey, brightened, leaves the shadows"
        );
    }
}
