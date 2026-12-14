//! LUT Studio, the module that builds and edits LUTs from `.lutproj` projects (Plan item
//! 140, `docs/LUT_STUDIO_PLAN.md`), on the core crates in `crates/lut_studio/`. Phase 0
//! holds only the checks that those crates behave inside ThisIsRAW as they do in Huebend;
//! the module's commands follow in phase 1.

mod reopen;
