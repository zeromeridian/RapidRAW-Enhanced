//! Import of a TIR recipe JSON (`TIR LUT Recipe Template.json` format,
//! docs/ASSUMPTIONS.md V-7) as a project with one `tirRecipe` layer.
//!
//! Like `tir_cube_from_recipe.py`: keys starting with `_` are ignored at any
//! depth, and missing keys keep their defaults. Unlike the script, unknown
//! keys are kept (and reported) instead of being an error. The recipe's
//! `name` becomes the project, layer and export title, `size` the export
//! size, and `amount` (0..100) the layer opacity.

use crate::Project;
use crate::layer::{Layer, LayerKind, TIR_RECIPE};
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum RecipeError {
    #[error("invalid recipe JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("a recipe must be a JSON object")]
    NotObject,
    #[error("recipe {key:?} must be {expected}")]
    BadValue {
        key: &'static str,
        expected: &'static str,
    },
    #[error("{0}")]
    Layer(#[from] crate::layer::LayerError),
}

#[derive(Debug)]
pub struct RecipeImport {
    pub project: Project,
    /// The recipe's own `size` (the script's cube size); the project
    /// exports at [`crate::NEW_PROJECT_SIZE`] instead.
    pub recipe_size: usize,
    pub warnings: Vec<String>,
}

/// Defaults the script uses for the non-param keys.
const DEFAULT_NAME: &str = "My Look";
const DEFAULT_SIZE: usize = 33;

fn strip_ignored(value: &mut Value) {
    if let Value::Object(map) = value {
        map.retain(|k, _| !k.starts_with('_'));
        map.values_mut().for_each(strip_ignored);
    }
}

pub fn import_tir_recipe(text: &str) -> Result<RecipeImport, RecipeError> {
    let mut value: Value = serde_json::from_str(text)?;
    strip_ignored(&mut value);
    let Value::Object(mut map) = value else {
        return Err(RecipeError::NotObject);
    };
    let mut warnings = Vec::new();

    let name = match map.remove("name") {
        None => DEFAULT_NAME.to_owned(),
        Some(Value::String(s)) => s,
        Some(_) => {
            return Err(RecipeError::BadValue {
                key: "name",
                expected: "a string",
            });
        }
    };
    // The script takes int(size) and needs 2..65.
    let size = match map.remove("size") {
        None => DEFAULT_SIZE,
        Some(v) => match v.as_f64().map(f64::trunc) {
            Some(s) if (2.0..=65.0).contains(&s) => s as usize,
            _ => {
                return Err(RecipeError::BadValue {
                    key: "size",
                    expected: "a number from 2 to 65",
                });
            }
        },
    };
    // Exports start at the quality standard; the recipe's own size is a
    // choice the owner can make again in Export (ASSUMPTIONS, "Deliberate
    // differences").
    let export_size = crate::NEW_PROJECT_SIZE;
    let amount = match map.remove("amount") {
        None => 100.0,
        Some(v) => match v.as_f64() {
            Some(a) if (0.0..=100.0).contains(&a) => a,
            _ => {
                return Err(RecipeError::BadValue {
                    key: "amount",
                    expected: "a number from 0 to 100",
                });
            }
        },
    };

    let layer_value = serde_json::json!({
        "type": TIR_RECIPE,
        "id": "l1",
        "name": name,
        "enabled": true,
        "opacity": amount / 100.0,
        "params": Value::Object(map),
    });
    let layer = Layer::from_value(&layer_value)?;
    for key in layer.unknown_param_keys() {
        warnings.push(format!(
            "unknown recipe key {key:?} is kept but has no effect"
        ));
    }
    debug_assert!(matches!(layer.kind, LayerKind::TirRecipe(_)));

    let mut project = Project::new(&name);
    project.export.size = export_size;
    project.layers.push(layer.to_value());
    Ok(RecipeImport {
        project,
        recipe_size: size,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = include_str!("../../testkit/tir/TIR LUT Recipe Template.json");

    #[test]
    fn template_imports_as_one_default_layer() {
        let imp = import_tir_recipe(TEMPLATE).unwrap();
        assert!(imp.warnings.is_empty(), "{:?}", imp.warnings);
        let p = imp.project;
        assert_eq!(p.name, "My Look");
        assert_eq!(p.export.title, "My Look");
        assert_eq!(p.export.size, 65);
        assert_eq!(imp.recipe_size, 33);
        assert_eq!(p.layers.len(), 1);
        let l = Layer::from_value(&p.layers[0]).unwrap();
        assert_eq!(l.name, "My Look");
        assert_eq!(l.opacity, 1.0);
        assert_eq!(l.kind, LayerKind::TirRecipe(Box::default()));
    }

    #[test]
    fn amount_size_and_unknown_keys() {
        let imp = import_tir_recipe(
            r#"{"name":"Warm","size":9,"amount":40,"exposure":0.5,"mystery":1,
                "splitTone":{"_note":"x","balance":10}}"#,
        )
        .unwrap();
        assert_eq!(imp.project.export.size, 65);
        assert_eq!(imp.recipe_size, 9);
        assert_eq!(imp.warnings.len(), 1, "{:?}", imp.warnings);
        assert!(imp.warnings[0].contains("mystery"));
        let l = Layer::from_value(&imp.project.layers[0]).unwrap();
        assert_eq!(l.opacity, 0.4);
        let LayerKind::TirRecipe(p) = l.kind else {
            panic!()
        };
        assert_eq!(p.exposure, 0.5);
        assert_eq!(p.split_tone.balance, 10.0);
        assert!(p.split_tone.extra.is_empty());
    }

    #[test]
    fn rejects_what_the_script_rejects() {
        for bad in [
            r#"{"size":66}"#,
            r#"{"size":1}"#,
            r#"{"amount":101}"#,
            r#"{"name":3}"#,
            r#"[1]"#,
            r#"{"exposure":"x"}"#,
        ] {
            assert!(import_tir_recipe(bad).is_err(), "{bad}");
        }
    }
}
