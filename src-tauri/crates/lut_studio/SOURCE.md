# LUT Studio core crates: source

These crates come from Huebend (the standalone LUT Studio app), repository
`LUTStudio`, branch `main`, commit **`f78ad1e`** (version 0.5.5). They are
copied here for ThisIsRAW's LUT Studio module (Plan item 140). The Huebend
repository is read-only for ThisIsRAW: a fix a copied file needs is made
here and listed under "To send back to Huebend".

## Copied paths

Copied unchanged from `crates/` at `f78ad1e`, except for the changes
listed below:

- `cube_io/`
- `project/`
- `engine/`
- `matcher/`
- `decompose/`
- `testkit/`, without:
  - `testkit/photos/`: HEIC fixtures for Huebend's macOS photo decoder,
    which ThisIsRAW does not use.
  - `testkit/tir/recipes/emil.test.lutproj`: not used by any test.

The next copy replaces exactly these paths, then reapplies or drops each
change below.

## To send back to Huebend

1. **Numbers read exactly** (`project/src/lib.rs`, `project/Cargo.toml`).
   ThisIsRAW builds serde_json without `float_roundtrip`, and then
   serde_json reads about one written double in ten one bit off (92,426 of
   1,000,000 random slider values), so a reopened project exported a
   different cube. `Project::from_json` now reads the document through
   `RawValue` (`exact_value`, `exact_number`, `Exact`) and parses every
   number from its own text with `str::parse`; integers, `-0` and numbers
   too small for `f64` read as serde_json reads them. It refuses what
   serde_json refuses, with serde_json's own error and position: numbers
   beyond `f64`, and nesting past 127 levels (`MAX_NESTING`; the raw text
   is not checked for serde_json's recursion limit, so without the count
   a crafted file could overflow the stack). `project` declares
   serde_json's `raw_value` feature. New tests `numbers_read_exactly` and
   `exact_read_refuses_what_serde_json_refuses`. With this, Huebend would
   no longer need `float_roundtrip` either.
2. **`Project::to_json` doc comment** (`project/src/lib.rs`): keys of every
   `Value` (layers, unknown keys) come out in the order `serde_json::Map`
   keeps, which is alphabetical without serde_json's `preserve_order`; the
   comment promised their original order.
3. **Clippy `needless_range_loop`** on ThisIsRAW's pinned toolchain
   (1.96.1), which Huebend's toolchain did not report: three loops over the
   three channels iterate the array instead of an index range, with the same
   arithmetic (`engine/src/points.rs` `Points::eval`; `engine/src/tir.rs`
   lift/gamma/gain and split tone); in `matcher/src/fit.rs` `solve`, the row
   elimination borrows the pivot row and the current row through
   `split_at_mut`, same arithmetic in the same order.

## ThisIsRAW only (not to send back)

- `testkit/golden/exports.sha256`: regenerated in ThisIsRAW. Without
  `preserve_order`, `engine::project_comment` hashes a sorted `Value`, so
  each golden export's first line (`# Huebend project: <name> <hash>`)
  differs from Huebend's. Everything after that line was compared and is
  byte-identical for all nine golden projects.
