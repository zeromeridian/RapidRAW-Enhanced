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
4. **`patchAround` takes floats too** (`ui/src/model.ts` →
   `src/utils/lutStudio/model.ts`): its `pixels` parameter is
   `ArrayLike<number>` instead of a byte array, and the doc says "RGB
   values (bytes, or floats)", because ThisIsRAW picks from the 16-bit
   preview (see "Deviations" below). The arithmetic is unchanged.
5. **A match can be stopped** (`matcher/src/fit.rs`, `matcher/src/lib.rs`;
   owner, 2026-12-14: Cancel stops the fit). `fit::lm_until` and
   `fit::fit_until` take a `stop` closure that the Levenberg–Marquardt
   loop checks after each iteration; `fit_until` returns `None` when it
   stopped. `suggest_until` passes it through and returns the new
   `MatchError::Stopped`. `lm`, `fit` and `suggest` keep their signatures
   and results (they never stop). New test `a_stopped_match_gives_up` in
   `lib.rs`.

6. **Only the main button edits a curve** (`ui/src/controls.tsx` →
   `src/components/lutStudio/controls.tsx`, owner report 2026-12-17):
   the curve's `onPointerDown` added a point, and a point's started a
   drag, for any mouse button, so a right- or middle-click added a
   point. Both now return unless `event.button === 0`.

## App files taken from Huebend

From the same commit, outside `crates/`. The copied file is listed first,
then its ThisIsRAW path:

- **Unchanged:**
  - `ui/src/model.ts` → `src/utils/lutStudio/model.ts`, except "To send
    back" item 4. `.prettierignore` excludes it, so it stays otherwise
    byte-identical.
  - `src-tauri/src/base.rs` → `src-tauri/src/lut_studio/base.rs`.
- **Adapted:**
  - `src-tauri/src/decomposing.rs` →
    `src-tauri/src/lut_studio/decomposing.rs`. The report carries
    numbers and word codes (`Difference`, `Explained`, the thresholds of
    `words.rs`'s `difference` and `explained`) for the UI to word, in a
    tagged `DecomposeView` (fits, or does not fit), not English text.
  - `ui/src/decompose.tsx` → `src/components/lutStudio/Decompose.tsx`,
    with i18next strings. The leftover's name, opacity and delete are in
    the inspector's head, like every layer's.
  - `src-tauri/src/preview.rs` → `src-tauri/src/lut_studio/preview.rs`.
  - `src-tauri/src/commands.rs` → `src-tauri/src/lut_studio/mod.rs`
    (open, save, export, reading a base cube, decomposing) and
    `reopen.rs` (its tests). Export writes into a ThisIsRAW LUT group,
    with the `.lutproj` beside the cube, which `sibling_project` finds
    again for Edit in LUT Studio. The file dialog is the UI's.
  - `ui/src/api.ts` → `src/utils/lutStudio/api.ts`. It calls ThisIsRAW's
    commands, and preview photos come from ThisIsRAW's renderer.
  - `ui/src/preview/renderer.ts` → `src/utils/lutStudio/renderer.ts`.
    Photos upload as 16-bit floats. The photo is graded at its own size
    first (look, then ThisIsRAW's steps after the LUT from
    `src/utils/lutStudio/afterLut.glsl`, a TIR-only file), then drawn
    scaled; `measure` runs that grading pass with the steps off.
  - `ui/src/preview/check.ts` → `src/utils/lutStudio/check.ts`, without
    `formatCheck` (the result is worded in `words.ts`).
  - `ui/src/preview/Preview.tsx` →
    `src/components/lutStudio/LutPreview.tsx`, restyled with ThisIsRAW's
    Tailwind classes; the split's corner labels are a prop, point markers
    and the pick surface come in as an `overlay`, `measureRef` lends
    the renderer to the accuracy check, and `showsStepsAfterLut` turns
    ThisIsRAW's steps after the LUT off while it shows where a layer or
    point applies.
  - `src-tauri/src/points.rs` → `src-tauri/src/lut_studio/points.rs`:
    pick, point info, area bake and the banding check. Results carry
    numbers and codes (`BandingPath`, `ColourName`), not English text.
  - `src-tauri/src/words.rs` → `src-tauri/src/lut_studio/words.rs`:
    `colour_name`, returning a tagged `ColourName` code, and the match
    report's `tint` and `band`, returning numbers and hue codes (`Tint`,
    `BandColour`), not English text.
  - `src-tauri/src/matching.rs` → `src-tauri/src/lut_studio/matching.rs`:
    groups, the match and the strip. The report is a tagged `MatchOutcome`
    of numbers and label codes for the UI to word; stills come from
    ThisIsRAW's renderer (`render.rs` `render_reference`, the finished
    render at 512 px) and preview photos through `base::for_preview`; the
    fit stops when the match is cancelled or replaced (item 5 above).
    Commands → `src-tauri/src/lut_studio/mod.rs`.
  - `ui/src/matching.tsx` → `src/components/lutStudio/MatchPanel.tsx`
    (group, Lock Tone, Match and Cancel, report, score, strip, Add as
    Layer) and `ReferenceStills.tsx` (group dropdown, name, stills grid
    and add buttons at the top of the Match panel, on TIR's `Button` and
    `Dropdown`, and the large viewer), with i18next strings; its
    state and handlers → `src/store/useLutStudioStore.ts`. The preview's
    split shows "Now" against "With Suggestion" (`LutStudioView.tsx`).
  - `Thumb` from `ui/src/preview/Preview.tsx` →
    `src/components/lutStudio/PhotoThumb.tsx`.
  - The match report's words (tints, band colours, tone scales, score,
    time) from `ui/src/words.ts` → `src/utils/lutStudio/words.ts`.
  - The check targets of `src-tauri/src/preview.rs` (`check_inputs`,
    `check_targets`) → `src-tauri/src/lut_studio/preview.rs`.
  - `ui/src/points.tsx` → `src/components/lutStudio/PointsPanel.tsx`
    (swatches, list, selected point), `PointOverlay.tsx` (pick surface,
    loupe, markers) and `PointTools.tsx` (Pick Color, Show Area,
    Markers), on ThisIsRAW's sliders and keybinds, with i18next strings.
  - The point, colour, banding and accuracy parts of `ui/src/words.ts` →
    `src/utils/lutStudio/words.ts`, with i18next strings.
  - From `ui/src/App.tsx`: the banding warning on export →
    `ExportLutModal.tsx`; Check accuracy → `LutStudioView.tsx`.
  - The test chart: Huebend draws `testkit::chart`; ThisIsRAW renders it
    once in Rust at 16 bits (`render.rs` `test_chart`) and shows it as
    the filmstrip's last tile (`TestChartTile.tsx`).
  - `src-tauri/src/range.rs` → `src-tauri/src/lut_studio/range.rs`,
    copied, then one path changed (`crate::preview` → `super::preview`).
  - `ui/src/controls.tsx` → `src/components/lutStudio/controls.tsx`: the
    colour wheel and curve editor only, restyled; the curve's colour is
    set as a style, so it can be a theme variable. The Grade's curve
    channels use TIR's `ui/CurveChannelPicker` and Develop's channel
    colours (`LayerPanels.tsx`), not Huebend's segmented RGB/R/G/B. Huebend's slider and
    segmented buttons are replaced by ThisIsRAW's `Slider` and
    `SegmentedSwitch`.
  - `ui/src/panels.tsx` → `src/components/lutStudio/LayerPanels.tsx`
    (Grade and TIR recipe), on ThisIsRAW's sliders, with i18next strings.
    Added in ThisIsRAW (owner, 2026-12-17): a reset button per changed
    section and the curve's right-click reset; the Color Bands and
    Calibration sliders on Develop's coloured tracks, Calibration's
    primary picked with Develop's swatches; the curve's end points show
    an up-and-down cursor (they stay at 0 and 255, Huebend's rule kept).
  - `ui/src/range.tsx` and the range part of `ui/src/words.ts` →
    `src/components/lutStudio/ToneRange.tsx`, with i18next strings.
  - From `ui/src/App.tsx`: the layer list (drag to reorder, row actions),
    the inspector head, the project box and the preview's bake queue
    (33³ while dragging, the export size once settled), split over
    `LayerList.tsx`, `LayerInspector.tsx`, `ProjectSettings.tsx` and
    `LutStudioView.tsx`; the base cube panel → `BasePanel.tsx`; the base
    and decomposition handlers (import, Locate, Use the changed file,
    focus checks, a result dropped when the project changes) →
    `src/store/useLutStudioStore.ts`.

## Deviations (owner decisions)

- **Picking reads the 16-bit preview** (owner, 2026-12-14): the pick
  averages a 5×5 patch of the preview's float pixels, not 8-bit screen
  bytes, so a point can sit between two 8-bit values. The readout still
  shows 8-bit R·G·B.
- **Add as Layer and Discard close Match References** (owner,
  2026-12-24, `2.35.0`): both leave matching (`closeLutMatching` in
  `useLutStudioStore.ts`), the added layer selected in the inspector, so
  the panel has no "Added as a Layer" state any more (`MatchPanel.tsx`).
- **Monochrome first in the TIR recipe layer** (owner, 2026-12-25,
  `2.36.1`): its section sits at the top of `RecipePanel`
  (`LayerPanels.tsx`), above Light; only the panel order changes, not
  the recipe's maths or processing order.
- **Colour Wheels Balance slider inverted** (owner, 2026-12-25,
  `2.36.2`): the Grade layer's Balance slider shows and sets the stored
  `wheels.balance` negated (`inverted` in `LayerPanels.tsx`), so right
  gives the highlights more of the image, as Lightroom's Color Grading
  does. The engine (`zone_weights` in `grade.rs`: + moves the zone
  borders up, toward the shadows) and the `.lutproj` value are
  unchanged, so projects open the same in Huebend. Suggested for
  Huebend's own slider. The TIR recipe's split-tone Balance is left as
  `tir_cube_from_recipe.py` defines it.

## ThisIsRAW only (not to send back)

- `testkit/golden/exports.sha256`: regenerated in ThisIsRAW. Without
  `preserve_order`, `engine::project_comment` hashes a sorted `Value`, so
  each golden export's first line (`# Huebend project: <name> <hash>`)
  differs from Huebend's. Everything after that line was compared and is
  byte-identical for all nine golden projects.
- `CurveEditor`'s `tint` (`src/components/lutStudio/controls.tsx`,
  2026-12-17, `2.4.2`): Develop's red/cyan, green/magenta, blue/yellow
  background on the R, G and B curves, from ThisIsRAW's shared
  `curveTint` (`CurveChannelPicker.tsx`). A ThisIsRAW look, not core.
