# LUT Studio: Test Cases

Manual test cases for every LUT Studio feature in ThisIsRAW `2.0.0`.
What each feature should do is described in `LUT_STUDIO_GUIDE.md`; this
document says how to check it. Tick a box when the case passes; note the
case number when one fails.

Each case gives **Steps** and **Expected**. Cases build on the setup
below, not on each other, unless they say "continue from".

## Setup

Have these ready before starting:

- **Photos** in the Library:
  - a colour RAW photo with a normal edit (call it **Colour RAW**)
  - a JPEG (**JPEG**)
  - a virtual copy of any photo (**Virtual copy**)
  - a photo set to Black & White with a Zone Editor tint in the
    highlights (**B&W photo**)
  - a photo with grain, a mask with Black & White and a mask with a
    blend mode such as Soft Light or Color (**Steps photo**)
  - a photo with a custom profile that has its own Zone Editor tint,
    profile amount below 100 % (**Profile photo**)
  - a portrait with skin and a blue or green background (**Portrait**)
  - a photo with a smooth sky (**Sky photo**)
  - five stills with a shared look, for matching (**Reference stills**)
- **Cubes**:
  - a 33³ third-party film cube (**Film cube**)
  - a 17³ cube (**Small cube**)
  - a cube that has a project beside it from an earlier export, and one
    that has none
- An empty folder for saving projects (**Project folder**).
- Settings → Shortcuts at its defaults.

Run the platform-specific cases (marked **macOS**, **Windows**,
**Linux**) on each platform you have.

## 1. Opening, leaving and adding photos

### 1.1 Open the first time
- [ ] **Steps:** Start ThisIsRAW. Select **Colour RAW** in the Library.
  Press Cmd+Opt+3 (Ctrl+Alt+3).
- **Expected:** LUT Studio opens with an empty project "Untitled", "Not
  saved" under the name, no •. The filmstrip shows only the test chart,
  and the preview shows the test chart. The selected photo was **not**
  added.

### 1.2 Every way in
- [ ] **Steps:** Leave LUT Studio, then open it again with the module
  switch, then with Window → LUT Studio.
- **Expected:** Each way opens LUT Studio with the same project; no
  photos are added and no • appears.

### 1.3 Leaving and coming back
- [ ] **Steps:** Add a Grade layer and move one slider. Press G. Then
  open a photo in Develop (Enter), then come back to LUT Studio.
- **Expected:** G shows the Library grid; Enter opens Develop. Back in
  LUT Studio, the project is exactly as left: the layer, the slider value
  and the • (unsaved) are all there. Switching modules never asked
  anything.

### 1.4 Add to LUT Studio from the Library grid
- [ ] **Steps:** In the Library, select **Colour RAW**, **JPEG** and
  **Virtual copy**. Right-click one → **Add to LUT Studio**.
- **Expected:** The item sits right after "Open in". LUT Studio opens;
  the three photos are in the filmstrip before the test chart; the
  project has a •.

### 1.5 Add to LUT Studio from Develop
- [ ] **Steps:** Open **Portrait** in Develop. Right-click the image →
  **Add to LUT Studio**. Go back to Develop, right-click **Sky photo** in
  the filmstrip → **Add to LUT Studio**.
- **Expected:** Both times LUT Studio opens with the photo added. Adding
  a photo that is already there does not add it twice.

### 1.6 Add to LUT Studio during a pick
- [ ] **Steps:** In LUT Studio press **Add Photos…** (the Library shows
  with the pick bar). Right-click a photo → **Add to LUT Studio**.
- **Expected:** The pick bar goes away, LUT Studio opens, and the photo
  is a preview photo (not a reference still).

### 1.7 Add Photos…
- [ ] **Steps:** Press **Add Photos…** above the preview. In the
  Library, open another folder, select two photos, press **Add 2
  Photos**. Repeat and press **Cancel** instead.
- **Expected:** The Library grid shows with a bar "Add N Photos" /
  Cancel, also when you came from Develop. Add returns to LUT Studio
  with both photos added. Cancel returns with nothing added. File → Add
  Photos… does the same as the button.

### 1.8 Remove a preview photo
- [ ] **Steps:** Right-click a photo in the filmstrip → **Remove from
  Preview Photos**. Right-click the test chart tile.
- **Expected:** The photo leaves the filmstrip (one undo step: Cmd+Z
  brings it back). The test chart cannot be removed.

## 2. Screen layout

### 2.1 Header
- [ ] **Steps:** Look at the top of the left panel with an unsaved,
  then a saved project. Hover over the path.
- **Expected:** The name, a • only while unsaved, the saved path (or
  "Not saved"), the full path in the tooltip. A page icon at the right
  with the tooltip "New Project".

### 2.2 Add buttons under the layers
- [ ] **Steps:** In an empty project, look under "Layers". Add eight or
  more layers until the list is taller than the panel. Import a base
  cube.
- **Expected:** "No layers yet…" shows in the list while it is empty.
  **+ Grade**, **+ ThisIsRAW recipe**, **+ Point edits** and **+ Base
  cube…** are always under the rows, after a line, and stay in view:
  the rows scroll above them. With a base, the last button reads
  **Replace Base Cube…**. The **+** by "Layers" offers the same in a
  menu.

### 2.3 Preview toolbar
- [ ] **Steps:** Look at the bar above the preview.
- **Expected:** Left: Before, Split, After (and the point tools when a
  points layer is selected). Right: **Add Photos…**, **Export LUT…**, a
  divider, Check Accuracy and Match References, a divider, Words and
  Numbers. Button sizes match the rest of ThisIsRAW.

### 2.4 Menus inside LUT Studio
- [ ] **Steps:** Open the File, Edit and View menus while in LUT Studio,
  then while in the Library.
- **Expected:** In LUT Studio, File has New Project, Open Project…,
  Open Recent, Save Project, Save Project As…, Add Photos…, Export
  LUT…; Edit has Undo and Redo for the project; View has Before, Split,
  After. In the Library, the usual menus are back.

## 3. Projects

### 3.1 Save and Save As
- [ ] **Steps:** In a new project, press Cmd/Ctrl+S, save as
  "Test A" in **Project folder**. Change a slider, press Cmd/Ctrl+S.
  Then File → Save Project As… "Test B".
- **Expected:** The first save asks where; the header shows the path
  and the • goes. The second save writes without asking. Save As writes
  `Test B.lutproj` and the header shows it from then on.

### 3.2 Open and Open Recent
- [ ] **Steps:** File → New Project. Cmd/Ctrl+O, open `Test A.lutproj`.
  Then File → Open Recent.
- **Expected:** Test A opens with its layers, preview photos, reference
  groups and export settings. Open Recent lists Test B and Test A,
  newest first.

### 3.3 Open Recent with a missing file
- [ ] **Steps:** Quit ThisIsRAW, move `Test B.lutproj` elsewhere, start
  again, choose it in Open Recent.
- **Expected:** An error says it could not be opened, and it leaves the
  Open Recent list.

### 3.4 New Project
- [ ] **Steps:** With a saved, unchanged project open, press the page
  icon. Then edit a layer and press it again, Cancel; then again,
  confirm.
- **Expected:** First press: an empty "Untitled" at once, no question.
  With a change: a question about losing the unsaved changes; Cancel
  keeps everything, confirming starts an empty project. File → New
  Project behaves the same.

### 3.5 Unsaved changes are asked about
- [ ] **Steps:** Make a change. Try in turn: Open Project…, a project in
  Open Recent, Edit in LUT Studio on a cube, closing the window,
  quitting (Cmd+Q / the app menu).
- **Expected:** Each asks before losing the change; Cancel keeps the
  project open and unchanged. **macOS:** Cmd+Q is guarded too.

### 3.6 Undo and Redo
- [ ] **Steps:** Drag one slider back and forth for a while, then let
  go. Add a layer. Press Cmd/Ctrl+Z twice, then Cmd/Ctrl+Y twice.
- **Expected:** The drag is one undo step. Undo removes the layer, then
  the drag; Redo brings them back. The photos' own history in Develop is
  unchanged.

### 3.7 Delete key
- [ ] **Steps:** Select a layer, press Delete. Select another, press
  Backspace. Click in a text field (the layer name) and press Backspace.
- **Expected:** Each key deletes the selected layer (one undo step each).
  In a text field Backspace edits the text and deletes no layer.

### 3.8 Relative paths
- [ ] **Steps:** Save a project in a folder that also holds its photos
  and a linked base cube. Move the whole folder, open the project from
  the new place.
- **Expected:** Photos and base cube are found; nothing says "File
  missing".

### 3.9 Unknown settings
- [ ] **Steps:** Open a `.lutproj` saved by a newer Huebend version
  (or one with an extra top-level key added by hand). Save it.
- **Expected:** A note under the name lists the unknown keys. After the
  save, the file still has those keys.

### 3.10 Huebend compatibility
- [ ] **Steps:** Save a project in LUT Studio, open it in the standalone
  Huebend app. Then save one in Huebend and open it in LUT Studio.
- **Expected:** Both open with the same layers and settings, and look
  the same on the test chart.

## 4. Layers

### 4.1 Add each layer type
- [ ] **Steps:** Press **+ Grade**, **+ ThisIsRAW recipe**, **+ Point
  edits**.
- **Expected:** Each adds its layer at the end and selects it; the
  inspector shows its controls. A points layer starts with Pick Color
  on.

### 4.2 Eye, opacity, duplicate, delete
- [ ] **Steps:** On a Grade with a visible change: click its eye; set
  Opacity to 50 %; Duplicate; Delete the copy.
- **Expected:** Eye off: the change disappears and the name greys; on
  again: back. At 50 % the change is half as strong. Duplicate adds an
  identical layer under it. Delete removes it. Each is one undo step.

### 4.3 Reorder
- [ ] **Steps:** With three layers, use Move up / Move down (row arrows
  and inspector). Drag a row by its name to another place; start a drag
  and press Esc.
- **Expected:** Arrows move one place and grey out at the ends. A drag
  shows where the row lands and moves it on release (one undo step). Esc
  cancels the drag.

### 4.4 Row summary
- [ ] **Steps:** Set a layer's Blend to Color and its Tone range to
  Shadows.
- **Expected:** The row's second line shows "Grade · Color · Shadows".
  At Normal and All, only the type shows.

### 4.5 Blend modes
- [ ] **Steps:** On **Colour RAW**, add a Grade with Contrast +50 and a
  strong Midtones tint. Switch Blend through Normal, Luminosity, Color,
  Hue, Saturation.
- **Expected:** Normal: both tone and colour change. Luminosity: only the
  tones. Color: only the colour, lightness as before. Hue: only the hue.
  Saturation: only colour strength; greys stay grey. Multiply, Screen
  and the like are not offered.

### 4.6 Tone range
- [ ] **Steps:** Pick each preset (All, Shadows, Midtones,
  Highlights). Drag a filled handle, then a hollow handle very close to
  it. Double-click the bar.
- **Expected:** Presets set the four handles as in the guide's table.
  Dragging makes it Custom. A fade narrower than 3 warns "A hard edge
  can show as a line across smooth gradients." Double-click returns to
  All.

### 4.7 Show where it applies
- [ ] **Steps:** With a Shadows range, press **Show where it applies**.
  Then press **Done**; start it again and select another layer.
- **Expected:** The preview is white where the layer applies fully,
  black where not at all, without Black & White or tint from the photo.
  Done or selecting another layer ends it.

### 4.8 Tone range follows the layers above
- [ ] **Steps:** Add a Grade with Shadows lightness +60, then under it a
  Grade with a Shadows range. Show where it applies on the second.
- **Expected:** The mask is smaller than without the first layer: the
  range is measured on the colour coming into the layer.

## 5. Grade

### 5.1 Colour wheels
- [ ] **Steps:** Drag the Shadows wheel towards blue, Highlights towards
  orange. Move the three lightness sliders and Balance. Double-click a
  wheel.
- **Expected:** Cool shadows, warm highlights, no change in lightness
  from the tints alone. Lightness sliders brighten or darken their zone;
  Balance moves where the zones meet: to the right the warm highlights
  spread into darker tones, to the left the cool shadows spread into
  brighter ones. Double-click resets the wheel.

### 5.2 Contrast and curve
- [ ] **Steps:** Contrast +40. On the RGB curve, click to add a point,
  drag it, double-click it. Switch to R, G and B and change one.
- **Expected:** Contrast makes an S around middle grey. Points add,
  move and remove as described; the curve never overshoots. The R, G, B
  buttons use Develop's round buttons and colours; a dot marks each
  changed channel; the selected RGB button is clearly shown. Over an
  end point the cursor is an up-and-down arrow, and the end point moves
  only up and down.

### 5.3 Colour bands
- [ ] **Steps:** Select Green; set Hue −30, Saturation +40, Lightness −20.
  Look at the test chart's hue sweep and grey ramp. Select Red, then
  Blue.
- **Expected:** Only greens change, with no seam into yellow or aqua on
  the sweep. Greys stay grey (Lightness leaves them alone). A dot marks
  the changed band. The three sliders show the selected band's colours,
  as Develop's Color Mixer does, and change with the band.

### 5.4 Saturation and Calibration
- [ ] **Steps:** Saturation −50. Unfold Calibration, pick the red
  swatch, move Hue and Saturation; pick green and blue.
- **Expected:** All colours weaker. The red, green and blue swatches
  look like Develop's Color Calibration; the sliders show the picked
  primary's colours (Hue + towards green for red, blue for green, red
  for blue). Calibration turns reds; white on the test chart stays
  white; the section shows "edited".

### 5.5 Reset and undo
- [ ] **Steps:** Double-click several sliders. Drag one slider and let
  go, then Cmd/Ctrl+Z. Change Contrast and two curves, then click the
  reset arrow beside Tone, then Cmd/Ctrl+Z. Right-click the curve
  (one curve changed, then two). Click the reset arrow beside
  Calibration while it is folded.
- **Expected:** Double-click resets to 0. One undo per drag. The reset
  arrow shows only while its section is changed; it resets Contrast and
  all four curves at once, and one undo brings them back. The curve's
  right-click menu offers "Reset … Point Curve" (dimmed while that
  curve is straight) and "Reset All Point Curves" only once another
  curve is changed; right-clicking adds or moves no point. R, G and B
  show Develop's tint behind the graph (red above / cyan below, green /
  magenta, blue / yellow), split exactly on the diagonal; RGB has none. Calibration's
  arrow resets it without unfolding it.
  The ThisIsRAW recipe's sections have the same arrows.

## 6. ThisIsRAW recipe

### 6.1 Sliders match the recipe template
- [ ] **Steps:** Add a ThisIsRAW recipe layer. Set Exposure +1, Contrast
  +20, Saturation +10, a split tone (amounts 30/30), Monochrome On.
  Export at 33³. Build the same recipe with `tir_cube_from_recipe.py`.
- **Expected:** Ranges and defaults match the guide's table. The two
  cubes give the same look on a photo (no visible difference).

### 6.2 Lift, Gamma and Wheel gain
- [ ] **Steps:** Raise Lift R, then Gamma G above 1, then Wheel gain B.
- **Expected:** Lift moves the blacks most and white not at all; Gamma
  above 1 brightens the midtones; Wheel gain shows most in the
  highlights.

## 7. Point edits

### 7.1 Pick a colour
- [ ] **Steps:** On **Portrait**, add a points layer (Pick Color on).
  Move over the cheek, click. Press Esc. Press P, click the background.
- **Expected:** A loupe shows the 5 × 5 pixels under the cursor; the
  point takes their average. Esc stops picking. P starts it again; a
  second point is added with marker 2.

### 7.2 Move a point
- [ ] **Steps:** Select point 1; move Hue, Color and Lightness.
- **Expected:** The skin changes; colours far from skin do not. The
  result swatch beside the picked one shows the new colour.

### 7.3 Radius and Show Area
- [ ] **Steps:** Press A. Change Radius from 10 to 4 and to 30.
- **Expected:** Show Area dims every colour the point leaves alone,
  without the photo's Black & White or tint. A smaller radius dims more,
  a larger one less. The readout says how broadly it reaches (Numbers:
  ΔE).

### 7.4 Move used and Set Radius
- [ ] **Steps:** With Radius 4, push Lightness to +80.
- **Expected:** The bar turns amber, "This move needs a larger radius",
  and **Set Radius to N** sets the smallest radius that fits; the bar
  leaves amber.

### 7.5 Markers
- [ ] **Steps:** Drag a marker sideways, then up and down, then with
  Shift. Hold Alt/Option and scroll over it. Press M twice.
- **Expected:** Sideways: hue; up and down: colour; Shift: lightness.
  Alt + scroll changes the radius. M hides and shows the markers.

### 7.6 Points on other photos
- [ ] **Steps:** Pick a point on the test chart, then select it while
  **Portrait** is shown.
- **Expected:** The preview switches to the test chart.

### 7.7 Pick Again, eye per point, overlap
- [ ] **Steps:** Press **Pick Again** and click elsewhere. Turn one
  point's eye off. Put two points on similar colours with moves in the
  same direction.
- **Expected:** Pick Again replaces the point's colour. An off point
  does nothing. Overlapping points add up.

### 7.8 Pick under a base cube
- [ ] **Steps:** With a base cube, put the points layer below it and pick
  a colour; then move the layer above the base and pick the same spot.
- **Expected:** The picked colours differ: the point takes the colour as
  it reaches the layer (after the base when below it).

### 7.9 Keys can be changed
- [ ] **Steps:** In Settings → Shortcuts, LUT Studio section, change
  Pick Color to another key and try it.
- **Expected:** The new key works; P no longer does.

## 8. Base cube

### 8.1 Import, linked
- [ ] **Steps:** + Base cube… → **Film cube**.
- **Expected:** A base row appears with "33³ · <file name>". The look
  changes to the film look. Stored as Linked File.

### 8.2 Layers above and below the base
- [ ] **Steps:** Add a Grade under the base, then move it above the base
  (arrow and drag).
- **Expected:** It moves past the base; the look changes, as the Grade
  now applies before the cube.

### 8.3 File missing and changed
- [ ] **Steps:** Rename the cube file in the Finder/Explorer and switch
  back to ThisIsRAW. Press **Locate…** and choose it. Then change the
  file's content (save another cube over it) and switch back.
- **Expected:** On focus the row says "File missing" and Export waits.
  Locate… fixes it. A changed file shows "File changed" with **Use the
  Changed File**; Export waits until you choose.

### 8.4 Embedded
- [ ] **Steps:** Switch the base to Embedded, save, move the cube file
  away, open the project.
- **Expected:** The project opens with the base and no warning; the file
  is about 4 MB bigger at 65³.

### 8.5 Replace and Remove
- [ ] **Steps:** Replace Base Cube… with **Small cube**; then Remove
  Base.
- **Expected:** Replace swaps the cube. Remove drops it and keeps every
  layer in order.

### 8.6 Resampling note
- [ ] **Steps:** With **Small cube** as base, set Export size to 33³, 65³;
  with **Film cube**, set 17³.
- **Expected:** 17³ to 33³ or 65³ and 33³ to 65³ say nothing (exact).
  Film cube at 17³ says values can move slightly and which size keeps it
  exact.

## 9. Turn into Sliders

### 9.1 Run and report
- [ ] **Steps:** With **Film cube** as base, press **Turn into Sliders**.
- **Expected:** It runs in the background; you can keep working. The
  report says how much the sliders explain, how far the sliders alone
  are, and that sliders + leftover show no visible difference. A
  strongly non-linear cube is flagged. The preview shows **The cube**
  against **Sliders alone**.

### 9.2 Replace with Sliders
- [ ] **Steps:** Press **Replace with Sliders**. Undo, then redo.
- **Expected:** The base is replaced by a Grade and a locked leftover
  right under it; the look is unchanged. One undo step.

### 9.3 Leftover behaviour
- [ ] **Steps:** Turn the leftover's eye off and on. Move the Grade.
  Delete the Grade. Change a Grade slider.
- **Expected:** Eye off shows the sliders alone. The leftover moves and
  is deleted with its Grade and has no controls of its own. A slider
  move changes the look by just that move.

### 9.4 A change drops the result
- [ ] **Steps:** Run Turn into Sliders, change any layer before
  applying.
- **Expected:** The result is dropped with "Run it again". **Keep the
  Cube** also drops it without changes.

### 9.5 A cube that cannot be matched
- [ ] **Steps:** Run it on a cube with extreme, noisy changes.
- **Expected:** The cube is kept, and the panel says it could not be
  matched closely enough.

## 10. Match References

### 10.1 Groups and stills
- [ ] **Steps:** Open **Match References**. In the dropdown choose **New
  Group…**, name it "Harbour". **Add from Library…** three of the
  **Reference stills**; **Add Files…** two more. Click a still, use ←
  and →.
- **Expected:** The Match panel replaces the inspector; the filmstrip
  keeps the preview photos. The group shows its stills in a grid. A
  still opens large; the arrows step through the group.

### 10.2 Match
- [ ] **Steps:** With three preview photos, press **Match**; start
  another and press **Cancel**.
- **Expected:** The result shows a score before → after ("some way off →
  close" or similar) and tables of References, Now and After. The split
  shows **Now** and **With Suggestion**. Cancel stops and leaves nothing.

### 10.3 Lock Tone
- [ ] **Steps:** Turn Lock Tone on, Match again.
- **Expected:** Only colour is matched: black, white and contrast stay.

### 10.4 Add as Layer and Discard
- [ ] **Steps:** Press **Add as Layer**; open Match References again,
  run it and press **Discard**.
- **Expected:** A Grade "Suggested: Harbour" is added at the end,
  selected, and edits like any Grade. Discard drops the result and adds
  nothing. Both close Match References: the inspector and filmstrip
  come back.

### 10.5 No preview photos
- [ ] **Steps:** In a project with no preview photos, Match.
- **Expected:** Only the tints are matched, against neutral greys.

### 10.6 Reference groups are saved
- [ ] **Steps:** Save, reopen the project.
- **Expected:** The groups and stills are back.

## 11. The preview

### 11.1 Before, Split, After
- [ ] **Steps:** Use the three buttons and View → Before / Split /
  After. Drag the split line.
- **Expected:** Before is the photo without the look, After with it;
  Split shows both halves lined up, with the line where you drag it.

### 11.2 Photos as ThisIsRAW renders them
- [ ] **Steps:** Show **Colour RAW**, **JPEG** and **Virtual copy**.
  Then change **Portrait**'s exposure in Develop and come back.
- **Expected:** Each looks as in Develop up to the LUT (its own edit).
  The photo open in Develop shows its current edit.

### 11.3 A photo with its own LUT
- [ ] **Steps:** Show a photo that already has a LUT in Develop.
- **Expected:** LUT Studio's look replaces the photo's own LUT.

### 11.4 Steps after the LUT
- [ ] **Steps:** Show **B&W photo**, **Steps photo** and **Profile
  photo** with a Grade (Contrast +40, a tint). Compare each with Develop
  after exporting the LUT and applying it there.
- **Expected:** The preview matches Develop: Black & White stays Black &
  White, the Zone Editor tints (the profile's first, then the photo's)
  and their smoothing match, mask Black & White and blend modes match.
  Grain looks the same in size and strength but not grain for grain.
  Before also shows these steps, without the look.

### 11.5 Speed
- [ ] **Steps:** On a large photo with Black & White, tints and grain,
  drag sliders, wheels and markers. Switch photos in the filmstrip.
- **Expected:** The preview follows the drag at once and settles to the
  export size after. No flash of the look alone when switching.

### 11.6 Test chart
- [ ] **Steps:** Click the last filmstrip tile.
- **Expected:** Hue sweeps, a grey ramp, skin and sky patches,
  primaries, near-black and near-white steps.

### 11.7 Check Accuracy
- [ ] **Steps:** Press **Check Accuracy** with a simple look, then with
  narrow point edits at Export size 17³.
- **Expected:** The simple look is "OK" (within one 10-bit step). The
  narrow one at 17³ says where it is "off".

## 12. Words or Numbers

### 12.1 Switch and tooltip
- [ ] **Steps:** Switch between Words and Numbers; hover over readouts
  (tone range, point move, base report, match result, accuracy).
- **Expected:** Every readout follows the switch; the tooltip shows the
  other form.

### 12.2 Remembered
- [ ] **Steps:** Set Numbers, quit and restart, open LUT Studio.
- **Expected:** Numbers is still set.

## 13. Project settings

### 13.1 Name, Intensity, Export size, Title
- [ ] **Steps:** Rename the project. Set Intensity to 50 %. Click 17³,
  33³, 65³. Leave Title empty, then type one.
- **Expected:** The header shows the new name. At 50 % every colour moves
  half way. The size buttons span the panel. An empty Title shows the
  name as its placeholder.

## 14. Export LUT

### 14.1 Open the dialog
- [ ] **Steps:** Open Export LUT with File → Export LUT…, Cmd/Ctrl+Shift+E
  and the **Export LUT…** button.
- **Expected:** All three open the same dialog.

### 14.2 Suggested name and group
- [ ] **Steps:** In a never-exported project, open the dialog. Export
  into group "Test" as "Dusk". Open the dialog again.
- **Expected:** First: the Title (or name), no group. After the export:
  "Dusk" in "Test".

### 14.3 Replace only on purpose
- [ ] **Steps:** Export again as "Dusk" in "Test".
- **Expected:** The dialog says a LUT of that name exists and the button
  reads **Replace**; nothing is overwritten before that click.

### 14.4 Banding check
- [ ] **Steps:** Make a look with a hard tone-range edge; open the
  dialog. Press **Show the Test Chart**.
- **Expected:** The check names where the banding is; the button reads
  **Export Anyway** and is never blocked. Show the Test Chart shows the
  chart in the preview.

### 14.5 The written files
- [ ] **Steps:** Export "Dusk" at 33³. Look in the LUT folder; open the
  `.cube` in a text editor. Export again with no change.
- **Expected:** `Dusk.cube` and `Dusk.lutproj` side by side. The cube is
  33³, its TITLE is the Title (else the name), the first line names the
  project and a fingerprint. Exporting again without changes gives a
  byte-identical file. Dusk shows in Looks → LUTs at once.

### 14.6 Base file problems block export
- [ ] **Steps:** With a linked base marked "File missing", open Export.
- **Expected:** Export waits until the base is located.

## 15. Using the LUT and the round trip

### 15.1 Apply in Develop
- [ ] **Steps:** In Develop, Looks → LUTs, click Dusk on a photo; change
  its Intensity. Copy & Paste the edit to another photo; Sync; save as a
  preset and apply.
- **Expected:** The look matches LUT Studio's preview of that photo.
  Every way carries the LUT.

### 15.2 The photo keeps its own copy
- [ ] **Steps:** Move `Dusk.cube` out of the LUT folder. Look at the
  photo; open it on another computer through its XMP.
- **Expected:** The photo still looks the same in both places.

### 15.3 Edit in LUT Studio with a project
- [ ] **Steps:** Put Dusk back. With photos selected, right-click Dusk in
  Looks → LUTs → **Edit in LUT Studio**.
- **Expected:** The project beside the cube opens with its own preview
  photos; the selected photos are **not** added.

### 15.4 Edit in LUT Studio without a project
- [ ] **Steps:** Edit in LUT Studio on a cube with no project.
- **Expected:** A new project with that cube as base cube and no photos.
  Export suggests the cube's name and group (Replace). After export, a
  project sits beside the cube. Saving first asks where.

### 15.5 Old version kept on photos
- [ ] **Steps:** Change Dusk, export with Replace. Look at a photo that
  used it, then open Looks → LUTs for it. Press **Save to my LUTs**.
  Then click Dusk.
- **Expected:** The photo looks as before; its old Dusk shows at the top
  in italics. Save to my LUTs keeps it under a free name without
  overwriting Dusk. Clicking Dusk gives the photo the new version.

### 15.6 Save does not change the cube
- [ ] **Steps:** After Edit in LUT Studio, change a slider and press
  Cmd/Ctrl+S, not Export.
- **Expected:** The project beside the cube is updated; the `.cube` file
  is unchanged.

## 16. Keys and platforms

### 16.1 Default keys
- [ ] **Steps:** Try every key in the guide's "Keys" table.
- **Expected:** Each does what the table says, only while LUT Studio
  is shown (except the open key). New Project and Save Project As have
  no key until set (Cmd+N stays New Album).

### 16.2 Platforms
- [ ] **macOS** / **Windows** / **Linux:** run 1.1, 3.5, 11.4, 11.5 and
  14.5 on each platform you have.
- **Expected:** Same results on each. Export the same project on two
  platforms: the fingerprint on the cube's first line should match;
  note it if it does not.

## 17. Not covered on purpose

- Dropping a `.cube` from the Finder/Explorer (left out, owner
  2026-12-14).
- Applying the LUT to photos from LUT Studio (done in Develop → Looks →
  LUTs, owner decision).
- The Match strip's small "now / with suggestion" photos show the look
  alone (known gap).
