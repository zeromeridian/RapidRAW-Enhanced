//! Times preview bakes of the busiest golden project:
//!
//!   cargo run -p engine --example bake_timing
//!
//! The plan's target is a 65³ re-bake in under 30 ms.

use project::Project;
use std::time::Instant;

fn main() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../testkit/golden/grade-stack.lutproj"
    );
    let project = Project::load(std::path::Path::new(path)).expect("golden project");
    let look = engine::Look::compile(&project).expect("compiles");
    for n in [33, 65] {
        // Median of 15, so a busy machine doesn't skew the figure much.
        let mut ms: Vec<f64> = (0..15)
            .map(|_| {
                let start = Instant::now();
                std::hint::black_box(look.bake_f32(n));
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        println!("{n}³: {:.1} ms per bake (median)", ms[ms.len() / 2]);
    }
}
