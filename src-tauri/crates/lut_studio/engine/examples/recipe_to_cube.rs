//! Converts a TIR recipe JSON to a `.cube` through Huebend's engine, for
//! comparing with `tir_cube_from_recipe.py` in ThisIsRAW:
//!
//!   cargo run -p engine --example recipe_to_cube -- look.json [out folder]
//!
//! Writes `<name> (Huebend).cube` and `<name>.lutproj` (the imported
//! project) into the out folder, or next to the recipe. The recipe's own
//! cube from the Python script keeps its name, so both can sit side by side.

use project::tir_recipe::import_tir_recipe;
use std::path::{Path, PathBuf};

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(recipe) = args.next().map(PathBuf::from) else {
        eprintln!("usage: recipe_to_cube <recipe.json> [out folder]");
        std::process::exit(2);
    };
    let dir = args.next().map(PathBuf::from).unwrap_or_else(|| {
        recipe
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf()
    });
    let text = std::fs::read_to_string(&recipe).unwrap_or_else(|e| fail(&recipe, e));
    let imp = import_tir_recipe(&text).unwrap_or_else(|e| fail(&recipe, e));
    for w in &imp.warnings {
        eprintln!("warning: {w}");
    }
    let cube = engine::export_cube(&imp.project).unwrap_or_else(|e| fail(&recipe, e));

    // File names: the recipe name without characters macOS/Windows reject.
    let stem: String = imp
        .project
        .name
        .chars()
        .filter(|c| !r#"/\:*?"<>|"#.contains(*c))
        .collect();
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| fail(&dir, e));
    let cube_path = dir.join(format!("{stem} (Huebend).cube"));
    let proj_path = dir.join(format!("{stem}.lutproj"));
    project::write_atomic(&cube_path, cube.as_bytes()).unwrap_or_else(|e| fail(&cube_path, e));
    imp.project
        .save(&proj_path)
        .unwrap_or_else(|e| fail(&proj_path, e));
    println!("wrote {}", cube_path.display());
    println!("wrote {}", proj_path.display());
}

fn fail(path: &Path, e: impl std::fmt::Display) -> ! {
    eprintln!("{}: {e}", path.display());
    std::process::exit(1);
}
