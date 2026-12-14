//! Writes two cubes for checking Huebend exports in ThisIsRAW by hand:
//!
//!   cargo run -p engine --example test_cubes -- <output folder>
//!
//! - `Huebend identity 33.cube`: an empty project's export. Applied in
//!   TIR it must load without warnings and leave the photo unchanged.
//! - `Huebend orientation check 33.cube`: red kept, green ×0.92, blue
//!   ×0.75, a clear warm tint. If TIR read the lattice in a different order,
//!   colours would swap channels (reds turn blue) instead of warming.

use cube_io::{Cube, validate_cube, write_cube};
use project::Project;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "exports".into()));
    std::fs::create_dir_all(&dir).expect("create output folder");

    let mut identity = Project::new("Huebend identity 33");
    identity.export.size = 33;
    let text = engine::export_cube(&identity).expect("identity export");
    write(&dir, "Huebend identity 33.cube", &text);

    let mut cube = Cube::from_fn(33, |[r, g, b]| [r, g * 0.92, b * 0.75]);
    cube.title = Some("Huebend orientation check".into());
    let text = write_cube(
        &cube,
        &["Huebend test cube: red x1, green x0.92, blue x0.75"],
    );
    write(&dir, "Huebend orientation check 33.cube", &text);
}

fn write(dir: &std::path::Path, name: &str, text: &str) {
    let v = validate_cube(text);
    assert!(v.is_ok() && v.warnings.is_empty(), "{name}: {v:?}");
    let path = dir.join(name);
    std::fs::write(&path, text).expect("write cube");
    println!("wrote {}", path.display());
}
