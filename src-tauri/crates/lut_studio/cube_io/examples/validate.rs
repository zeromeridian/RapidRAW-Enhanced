//! Parses and checks `.cube` files: `cargo run -p cube_io --example validate -- a.cube b.cube`
//!
//! Prints, per file, the import result (with warnings) and whether it would
//! also pass the stricter export check.

fn main() {
    let mut failed = false;
    for path in std::env::args().skip(1) {
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                println!("{path}: cannot read: {e}");
                failed = true;
                continue;
            }
        };
        match cube_io::parse_cube_with_warnings(&text) {
            Ok(p) => {
                let export = cube_io::validate_cube(&text);
                println!(
                    "{path}: imports OK, size {}, export check {}",
                    p.cube.size,
                    if export.is_ok() { "OK" } else { "FAILS" }
                );
                for w in &p.warnings {
                    println!("  warning: {w}");
                }
                for e in &export.errors {
                    println!("  export error: {e}");
                }
            }
            Err(e) => {
                println!("{path}: does not import: {e}");
                failed = true;
            }
        }
    }
    std::process::exit(i32::from(failed));
}
