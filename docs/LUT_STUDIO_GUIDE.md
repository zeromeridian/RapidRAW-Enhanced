# LUT Studio: How It Works

This guide explains everything LUT Studio does, in plain words with
worked examples. It describes ThisIsRAW `2.0.0`. LUT Studio is the
third module, after Library and Develop. It began as the standalone
Huebend app and now lives inside ThisIsRAW, so it previews your looks on
your own photos exactly as ThisIsRAW renders them.

## The idea in one paragraph

A LUT (a `.cube` file) is a finished colour look: it takes every colour
that comes in and says which colour goes out. LUT Studio is where you
**make** LUTs. You build a look from layers of sliders (colour wheels,
curves, colour bands, picked colours, a ThisIsRAW recipe), optionally on
top of an existing cube, and watch it on your photos as you go. When it
looks right, **Export LUT** saves it into your LUTs, and from then on you
use it like any other LUT: in Develop, under Looks → LUTs. The look stays
editable: LUT Studio keeps a project file (`.lutproj`) beside the cube,
so you can open it again months later, change a slider and export again.
LUT Studio itself never changes a photo.

## Opening and leaving LUT Studio

- Open it with the module switch (after Library and Develop), the Window
  menu, or **Cmd+Opt+3** (Ctrl+Alt+3 on Windows and Linux).
- Opening it never adds photos: you find the project as you left it (an
  empty one the first time, showing the test chart). The **preview
  photos**, the photos you judge the look on, are added only on purpose:
  - Right-click photos in the Library (or the photo in Develop) →
    **Add to LUT Studio**: they join the open project's preview photos
    and LUT Studio opens.
  - **Add Photos…** above the preview (see "The preview").
- Leave it with the module switch, the Library grid key (G) or the
  Develop key (Enter). You come back to where you were.
- **The project stays open** while you work in the other modules. Come
  back and it is exactly as you left it, unsaved changes included.

## The parts of the screen

| Part | What it is |
|---|---|
| **Header** (top left) | The project's name, a • when it has unsaved changes, and where it is saved ("Not saved" until it is). The page icon at its right starts a **New Project**. |
| **Layers** (left) | The steps of the look, top to bottom = applied first to last. Under the rows, after a line, **+ Grade**, **+ ThisIsRAW recipe**, **+ Point edits** and **+ Base cube…** (**Replace Base Cube…** once there is one) are always in view; with many layers the rows scroll above them. The **+** by the title offers the same in a menu. Each row has an eye (on/off) and shows its type, blend mode and tone range when they are not the default. |
| **Project** (left, under the layers) | Name, Intensity, Export size and the Title written into the `.cube`. |
| **Preview** (centre) | The shown photo with the look, in Before, Split or After. Above it: the compare buttons and the point tools (for a points layer) on the left; on the right **Add Photos…**, **Export LUT…**, then Check Accuracy, Match References and the Words / Numbers switch. |
| **Filmstrip** (bottom) | The preview photos, and the built-in **test chart** as the last tile. |
| **Inspector** (right) | The selected layer's settings: name, Opacity, Blend, Tone range, Move up / Move down / Duplicate / Delete, then its own controls. In Match References it becomes the Match panel. |
| **Menus** | File: New Project, Open Project…, Open Recent, Save Project, Save Project As…, Add Photos…, Export LUT…. Edit: Undo and Redo for the project. View: Before, Split, After. |

## How a look is built

A look is a chain of steps:

```
colour in → layers above the base → base cube → layers → Intensity → colour out
```

- **Layers** apply one after the other, top to bottom. A layer works on
  the colour as the layers above it have left it.
- A **base cube** is optional (see "Base cube"). Without one, there is
  just the list of layers.
- **Intensity** (Project, 0–100 %, default 100) fades the whole look
  towards no change: at 50 % every colour moves half way.
- Colours are display colours (sRGB, 0–1), the same colours ThisIsRAW
  feeds a LUT. Inside the chain a colour may go past black or white and
  come back; only the very end clips it.

**Where the LUT sits in a photo's edit.** ThisIsRAW applies a LUT after
the photo's own edits (exposure, tone, colour, curves, masks) and before
Black & White, the Zone Editor, grain and mask blend modes. The preview
photos are rendered by ThisIsRAW up to exactly that point, so what you
see in LUT Studio is what the LUT will do to that photo in Develop. A
photo that already has a LUT shows LUT Studio's look instead of its own.
The steps after the LUT are shown too: the preview runs them on the
photo after the look, as Develop does, so a Black & White photo stays
Black & White while you build a look for it. Grain is the exception in
one detail: it looks like the photo's grain but is drawn at the
preview's size, so its pattern is not the exported photo's grain
pixel for pixel. Before shows the photo with those steps but without the
look.

### Example: a look for a Black & White photo

A photo is set to Black & White with a warm Zone Editor tint in the
highlights. In LUT Studio it shows in Black & White with that tint. Add
a Grade and push Contrast: the photo's tones change in black and white,
and the tint stays on the highlights, as it will in Develop once the LUT
is applied there.

### Example 1: a first look

Select three photos in the Library, right-click one → **Add to LUT
Studio**. The layer list
is empty ("No layers yet, so the look changes nothing"). Click
**+ Grade**. In **Color Wheels**, drag the Shadows wheel towards blue and
the Highlights wheel towards orange: the photos get cool shadows and
warm highlights. Set the project's **Name** to "Dusk", then **File →
Export LUT…**: Dusk is now in Looks → LUTs, ready for any photo.

## What every layer shares

| Setting | What it does |
|---|---|
| **Eye** (in the list) | Turns the layer off; an off layer is skipped. |
| **Opacity** (0–100 %) | How much of the layer's change is used. |
| **Blend** | Which part of the layer's change is used (below). |
| **Tone range** | Which tones the layer applies to (below). |

### Blend modes

Measured in OKLab, a colour space where lightness and colour are kept
apart and equal steps look equally large:

| Mode | Uses from the layer | Keeps from what came in |
|---|---|---|
| Normal | everything | nothing |
| Luminosity | the lightness change | hue and colour strength |
| Color | the hue and colour change | lightness |
| Hue | the hue change | lightness and colour strength |
| Saturation | the colour-strength change | hue and lightness; greys stay grey |

Multiply, Screen, Overlay and similar modes are left out on purpose: they
change the image even when the layer itself does nothing.

### Tone range

**Tone range** limits a layer to dark, middle or bright tones. It is
measured on the lightness (0–100) of the colour **coming into** the
layer, so it follows what the layers above it did.

| Preset | Fades in from · applies fully from · up to · faded out by |
|---|---|
| All | 0 · 0 · 100 · 100 |
| Shadows | 0 · 0 · 30 · 55 |
| Midtones | 25 · 45 · 70 · 90 |
| Highlights | 60 · 80 · 100 · 100 |
| Custom | anything else |

- The bar runs from black to white with the layer's weight drawn above
  it. The **filled handles** mark where the layer applies fully; the
  **hollow handles** mark how softly it fades out. Dragging a handle makes
  the preset Custom. Double-click the bar to go back to All.
- The fades are smooth curves, so there is never a kink where the layer
  starts or stops.
- A fade narrower than 3 warns: "A hard edge can show as a line across
  smooth gradients." Pull the hollow handle out a little.
- **Show where it applies** turns the preview into a mask: white where the
  layer applies fully, black where not at all. **Done** (or selecting
  another layer) ends it.

### Example 2: teal only in the shadows

Add a second Grade, set its Tone range to **Shadows** and drag its
Midtones wheel towards teal. Only the dark tones turn teal; skies and
skin stay as they were. Click **Show where it applies** to see the mask:
the dark trees are white, the sky is black. Set **Blend** to **Color**
if the teal also darkened the shadows: now only their colour changes.

## Grade

The Grade is the main layer: everything a colour grade usually needs.
Every slider starts at 0 (the curve as a straight line). Double-click a
slider, or click its name, to reset it; a drag is one undo step. While
a section is changed, a reset arrow shows beside its title: it puts the
whole section back to the start, as one undo step (for Tone that is
Contrast and all four curves).

| Section | Control | Range | What it does |
|---|---|---|---|
| **Color Wheels** | Shadows, Midtones, Highlights wheels | hue 0–360°, strength 0–100 | Tint each tonal zone: the angle is the colour, the distance from the centre its strength. Double-click a wheel to reset it. |
| | Shadows / Midtones / Highlights lightness | −100 to +100 | Brighten or darken that zone. |
| | Balance | −100 to +100 | Moves the borders between the three zones: right gives the highlights wheel more of the image, left the shadows wheel, as Lightroom's Color Grading Balance does. |
| **Tone** | Contrast | −100 to +100 | An S-curve around middle grey. |
| | Curve (RGB, R, G, B) | points 0–255 | Click to add a point, drag to move it, double-click to remove it. The two end points stay at the left and right edges and move only up and down (their cursor shows it): a LUT is used on many photos, so it should not cut off their shadows or highlights. To cut them on purpose, add a point near the end and pull it down or up. Right-click the curve to reset the shown channel, or all four once another one is changed; a right-click never adds or moves a point. On R, G and B the graph is tinted as in Develop: the channel's colour above the diagonal, its opposite (cyan, magenta, yellow) below. The curve never overshoots between points. A dot marks each changed channel. |
| **Color Bands** | eight bands: Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta | Hue, Saturation, Lightness −100 to +100 | Change the colours of one band. Neighbouring bands share the hues between them, so there are no seams. A dot marks a changed band. Lightness leaves greys alone. The sliders show the band's colours, as Develop's Color Mixer does: Hue from the colour it turns towards on the left to the one on the right. |
| (no heading) | Saturation | −100 to +100 | All colours stronger or weaker. Click its name to reset it. |
| **Calibration** (folded) | Red, Green, Blue swatch, then Hue and Saturation of the chosen primary | −100 to +100 | Turns and strengthens the primaries, as in a camera calibration; white stays white. Pick the primary with its swatch, as in Develop's Color Calibration; the sliders show its colours (Hue + turns red towards green, green towards blue, blue towards red). Marked "edited" when changed. |

The controls apply in this order: Calibration, Contrast, Curve, Color
Bands, Saturation, Color Wheels.

The wheel zones overlap softly: shadows fade out between lightness 15 and
55, highlights fade in between 45 and 85, and the midtones are what is
left. A tint never changes a colour's lightness; only the lightness
sliders do.

## ThisIsRAW recipe

The sliders of ThisIsRAW's LUT recipe template, with the same ranges and
maths as its `tir_cube_from_recipe.py` script, so a recipe you know gives
the same look here. As in the Grade, a reset arrow beside a changed
section's title puts that section back to its defaults, and the curve
resets from its right-click menu.

| Section | Control | Range (default) |
|---|---|---|
| **Monochrome** | Off / On, with R / G / B weight | 0–1 (0.30 / 0.59 / 0.11) |
| **Light** | Exposure | −5 to +5 stops (0) |
| | Contrast | −100 to +100 (0) |
| | Gain (linear) R / G / B | 0–2 (1) |
| | Lift R / G / B | −0.5 to +0.5 (0): moves the blacks most, white not at all |
| | Gamma R / G / B | 0.2–5 (1): above 1 brightens the midtones |
| | Wheel gain R / G / B | 0–2 (1): shows most in the highlights |
| (no heading) | Saturation | −100 to +100 (0) |
| **Split tone** | Shadow hue / Highlight hue | 0–360° (220 / 40) |
| | Shadow amount / Highlight amount | 0–100 (0) |
| | Balance | −100 to +100 (0): where shadows end and highlights begin |
| **Curves** | luma, R, G, B | points 0–255 |

## Point edits

A **Point edits** layer picks colours on a photo and moves them; colours
near each picked colour follow, fading out with distance.

**Picking.** A new points layer starts in **Pick Color** (key P). Click
the photo or the test chart: a loupe shows the 5 × 5 pixels under the
cursor, and the point takes their average, as the colour reaches this
layer (after the layers above it, and after the base cube when the layer
is below it). Esc stops picking. **Pick Again** picks the selected point
anew.

**The sliders** of the selected point:

| Slider | Range (default) | What it does |
|---|---|---|
| Hue | −180° to +180° (0) | Turns the colour |
| Color | −100 to +100 (0) | More or less colour |
| Lightness | −100 to +100 (0) | Lighter or darker |
| Radius | 2–50 (10) | How far the change reaches |

**How far a point reaches.** The picked colour moves exactly as you set
it. A colour one radius away still moves about a fifth as much; colours
two radii away or further do not move at all. The readout says how
broadly it reaches ("Changes colors close to the picked color, fading
out", or in numbers the ΔE distance).

**Move used.** One point can only move a colour so far for its radius:
otherwise tones could flip over or band. The bar shows how much of the
allowed move you use; at the limit it turns amber and says "This move
needs a larger radius". **Set Radius to N** picks the smallest radius
that fits the move.

**Markers.** Each point has a numbered marker on the photo it was picked
on. Drag a marker sideways for hue, up and down for colour, with Shift
for lightness; Alt (Option) + scroll changes its radius. **Markers** (M)
shows or hides them. Selecting a point picked on another photo switches
the preview to that photo.

**Show Area** (A) dims every colour the selected point leaves alone, so
you see exactly what it reaches.

Each point in the list has its own eye. Overlapping points add up.

### Example 3: warmer skin, nothing else

A portrait where the skin looks a little green. Add **+ Point edits**;
Pick Color is on. Click the cheek. Move **Hue** a little, the way that
takes the green out (the result swatch beside the picked one shows it),
and **Color** to +10: the skin warms. Press **A**: only skin-like tones stay bright, the
blue shirt and the green background are dimmed, so they do not change.
If the hair changes too, lower **Radius** until Show Area leaves it
dimmed.

## Base cube

Any `.cube` can be the starting point of a look: a LUT from another app,
a film emulation, or one you exported earlier.

- **Add one** with the + menu → **Import Base Cube…**, or from Looks →
  LUTs: right-click a `.cube` → **Edit in LUT Studio** (see "Using your
  LUT on photos").
- **Layers above the base** apply before it, layers below after it. Move
  a layer past the base with the arrows or by dragging.
- **Stored in the Project as:**
  - **Linked File**: the project keeps the file's path and fingerprint.
    If the file goes missing or changes, the base row says "File missing"
    or "File changed", and Export waits until you choose **Locate…** or
    **Use the Changed File**. The file is checked when it is added, when
    the window comes back into focus, and before every export and check.
  - **Embedded**: the cube's data is saved inside the project (about 4 MB
    at 65³), so it opens without the file.
- **Replace Base Cube…** and **Remove Base** do what they say; removing
  keeps every layer in its order.
- **Resampling.** If the export size differs from the cube's own size,
  the panel says values between its points can move slightly, and which
  size keeps it exact. A 17³ cube exported at 33³ or 65³, or a 33³ cube at
  65³, stays exact.

## Turn into Sliders

A base cube is a block you can only add to. **Turn into Sliders** (in the
base cube's panel) finds the Grade settings closest to the cube and keeps
whatever they cannot express in a locked **leftover** layer, so the look
stays exactly as it was and you can edit it with sliders.

- It runs in the background for a few seconds; you can keep working, but
  any change to the project drops the result ("Run it again").
- **The report** says how much the sliders explain ("All of it", "Most of
  it", "The broad shape"…), how far the sliders alone are from the cube,
  and how far sliders + leftover are (no visible difference, by design).
  A mostly non-linear cube (typical of film emulations) is flagged:
  editing still works, but big slider moves may look less natural.
- While the report is open, the preview shows **The cube** against
  **Sliders alone**.
- **Replace with Sliders** swaps the base for the Grade and its leftover,
  as one undo step. **Keep the Cube** drops the result.
- A cube the sliders cannot match closely enough, even with the finest
  leftover, is kept as it is, and the panel says so.

**The leftover layer** sits right under its Grade with a lock. It has no
controls; turn its eye off to see the sliders alone. It moves and is
deleted with its Grade. A slider move on the Grade changes the look by
just that move; the leftover keeps everything else.

### Example 4: editing a film cube

You like a third-party film cube but find its greens too yellow. Import
it as the base cube, click **Turn into Sliders**: "Most of it", ΔE well
under the limit with the leftover. **Replace with Sliders**. In the new
Grade, select the **Green** band and move its **Hue** until the greens
lose their yellow. The
rest of the film look is untouched, because the leftover still carries
it.

## Match References

**Match References** (the tile above the preview) suggests a Grade layer
that takes your preview photos, as they look through your current layers,
towards the look of a group of reference stills.

- **References** live in named groups in the Match panel: pick or create
  a group in the dropdown (**New Group…**), then **Add from Library…**
  (a Library photo counts with its full edit, its LUT included) or
  **Add Files…**. Click a still to see it large; ← and → step through the
  group.
- **Lock Tone** matches colour only: black, white and contrast stay as
  they are.
- **Match** measures the stills' tints in shadows, midtones and
  highlights, the hue and colour of each colour band, the colour peak and
  the tones, takes what the stills agree on (where they disagree, a row
  counts for half), and fits a Grade to it. **Cancel** stops a running
  match.
- **The result** shows a difference score before → after ("matches",
  "close", "some way off", "far off") and tables of References, Now and
  After. The preview splits into **Now** and **With Suggestion**.
- **Add as Layer** adds an ordinary Grade layer "Suggested: <group>" at
  the end and closes Match References, with the new layer selected in
  the inspector: edit it, lower its opacity or turn it off to compare.
  **Discard** drops the result and closes Match References too. Nothing
  from matching reaches the LUT except through that layer.
- Without preview photos, only the tints are matched, against neutral
  greys.

### Example 5: matching a reference look

You have five stills from a shoot whose look you want for a new series.
Open **Match References**, create the group "Harbour", **Add from
Library…** the five stills. Your preview photos are three shots from the
new series. Turn **Lock Tone** on (your exposures are already right),
click **Match**: "some way off → close". **Add as Layer**, then lower the
new layer's Opacity to 70 % for a softer version.

## The preview

- **Preview photos** come from the Library: **Add to LUT Studio** in the
  photo's right-click menu (Library or Develop), and **Add Photos…**
  (above the preview, on the right), which shows the Library so you can
  pick from any folder or album (**Add N Photos** confirms). Switching
  to LUT Studio adds none. Right-click a photo in the filmstrip →
  **Remove from Preview Photos**.
- Each photo is rendered by ThisIsRAW with its own edit up to the LUT,
  and the steps after the LUT run on the look in the preview (see "How a
  look is built"); the photo open in Develop shows its current edit.
- **Show where it applies** and **Show area** show the look alone,
  without the steps after the LUT, so the highlighted area is not
  turned Black & White or tinted.
- **The test chart** (last tile) shows hue sweeps, a grey ramp, skin and
  sky patches, primaries, near-black and near-white steps: the places
  where looks usually go wrong.
- **Before / Split / After**: the photo without the look, a split you
  drag across the photo, or with the look.
- **Speed.** While a control moves, the look is baked at 33³ so the
  preview follows at once; when it settles, it is baked at the export
  size. A settled preview is the exported cube, applied as ThisIsRAW
  applies it.
- **Check Accuracy** runs test colours through the preview and compares
  them with the cube you would export. "OK" means within one 10-bit step;
  "off" says where it differs.

## Words or Numbers

Every readout (tone ranges, point moves, the base cube report, matching,
the checks) can show as **Words** ("slightly lighter", "Most of it") or
**Numbers** ("L +12", "ΔE 0.8"). The switch is at the right of the
preview's toolbar; the other form is in the tooltip. The choice is
remembered.

## Projects

- **New Project**, **Open Project…** (Cmd/Ctrl+O), **Open Recent**,
  **Save Project** (Cmd/Ctrl+S) and **Save Project As…** are in the File
  menu. New Project is also the page icon at the top of the left panel.
  A new project is empty.
  Example: project "Teal Night" is open and saved. In Develop you work on
  `DSC_0412.ARW` and switch to LUT Studio to check Teal Night: the photo
  is not added, and nothing is unsaved. Now you want a new look for that
  photo: press New Project (no question, as Teal Night is saved), go back
  to Develop, right-click the photo → **Add to LUT Studio**.
- Unsaved changes are asked about before New, opening another project,
  closing the window and quitting. Switching modules never asks: the
  project stays open.
- **Undo and Redo** (Cmd/Ctrl+Z, Cmd/Ctrl+Y) work on the project
  while you are in LUT Studio; a drag is one step. Delete or Backspace
  deletes the selected layer. The photos' own history is never touched.
- A project holds the layers, the base cube (linked or embedded), the
  preview photos, the reference groups and the export settings. Paths
  near the project are stored relative to it, so a folder of projects
  and photos can move.
- A project with settings this version does not know opens with a note,
  and keeps those settings when you save.

## Export LUT

**File → Export LUT…** (Cmd/Ctrl+Shift+E), or the **Export LUT…** button
above the preview, opens a dialog:

- **Name** and **group**: where the LUT goes in your LUTs. The dialog
  suggests the LUT this project was exported as: the last export in this
  session, else the LUT the project was opened from with Edit in LUT
  Studio (also a cube that had no project), else the cube the project's
  file sits beside. Otherwise it suggests the project's title or name,
  and no group.
- If a LUT of that name is already in the group, it says so and the
  button becomes **Replace**. Nothing is overwritten without that click.
- **The banding check** runs each time the dialog opens. It looks along
  a grey ramp and three hue sweeps for places where the look steps or
  kinks, which smooth gradients (skies, skin) can show as bands. It never
  blocks the export: the button reads **Export Anyway**, and **Show the
  Test Chart** lets you look first.
- **Export** writes `<name>.cube` and saves the project beside it as
  `<name>.lutproj`. The LUT shows in Looks → LUTs at once.

**The cube file.** Its size is the project's **Export size**: 17³, 33³
or 65³ (the default). Bigger follows fine detail (narrow point edits,
hard tone ranges) more closely. Its **TITLE** is the project's Title in
the .cube, else its name. The first line names the project and a
fingerprint of the look, which changes only when the colours change.
The same settings always give the same file, byte for byte.

## Using your LUT on photos

LUT Studio makes the LUT; photos get it in Develop like any other LUT:

1. Select the photo, open **Looks → LUTs** and click the LUT. Its
   **Intensity** there fades it on that photo. Copy & Paste, Sync and
   presets carry it to other photos, as with any LUT.
2. The photo keeps **its own copy** of the LUT's table, in its edit and
   its XMP. It looks the same on another computer, and does not change
   if the LUT file changes or goes away.

**Changing a LUT later (the round trip):**

1. In Looks → LUTs, right-click the LUT → **Edit in LUT Studio**. It
   opens the project saved beside the cube, with its own preview photos.
   (A cube without a project opens as a new project with that cube as
   its base cube and no photos yet.)
2. Change what you like, then **Export LUT…**: the dialog suggests the
   same name and group, so **Replace** updates that LUT. For a cube
   that had no project, the new cube is the old one as base cube plus
   your layers, and from then on a project sits beside it.
3. Photos that already use the LUT **keep the old version**: they carry
   their own copy. In Looks → LUTs such a photo shows its old version at
   the top in italics, as a LUT not in your LUTs, with **Save to my
   LUTs** to keep it as a file of its own (it gets a free name and never
   overwrites the new one).
4. To give a photo the new version, click the LUT in Looks → LUTs once.

Saving the project (Cmd/Ctrl+S) after Edit in LUT Studio updates the
project beside the cube (a cube without one asks where to save) but not
the cube itself: the LUT changes only
when you export.

### Example 6: the round trip

"Dusk" is on twenty photos. You decide its highlights are too orange.
Right-click Dusk in Looks → LUTs → **Edit in LUT Studio**. In its Grade,
turn the Highlights wheel towards yellow. **Export LUT…** shows "Dusk"
in its group; click Export, then **Replace**. Back in Develop, the
twenty photos look as before; Looks → LUTs shows their "Dusk" in italics
at the top. For the photos you want updated, click Dusk in the list:
they take the new highlights.

## Keys

The keys can be changed in Settings → Shortcuts (section LUT Studio).

| Key | Action |
|---|---|
| Cmd/Ctrl+Opt/Alt+3 | Open LUT Studio |
| Cmd/Ctrl+O | Open Project |
| Cmd/Ctrl+S | Save Project |
| Cmd/Ctrl+Shift+E | Export LUT |
| Cmd/Ctrl+Z, Cmd/Ctrl+Y | Undo, Redo (the project) |
| Delete, Backspace | Delete the selected layer |
| P | Pick Color (points layer) |
| A | Show Area (points layer) |
| M | Show or hide the markers (points layer) |
| Esc | Stop picking |
| Alt/Option + scroll | Over a marker: change its radius |
| Shift + drag | On a marker: lightness instead of colour |
| G, Enter | Leave for the Library grid or Develop |

New Project and Save Project As have no key until you set one (Cmd+N is
New Album).

## Quick answers

- **Can LUT Studio put the LUT on my photos?** No, on purpose: it makes
  the LUT, and you apply it in Develop → Looks → LUTs like any other.
- **Does the preview show my Black & White conversion?** Yes. Black &
  White, the Zone Editor (the photo's and a custom profile's), grain and
  mask blend modes come after the LUT in ThisIsRAW, and the preview runs
  them after the look, as Develop does. Grain looks the same but its
  pattern is drawn at the preview's size.
- **Why did my photo not change after I exported a new version?** It
  keeps its own copy of the old version. Click the LUT in Looks → LUTs to
  take the new one.
- **Can I use the LUT in other apps?** Yes. It is a standard 3D `.cube`
  for display colours, made to load in any app that applies a `.cube` to
  the finished image.
- **What size should I export?** 65³ (the default) unless another app
  needs smaller. Narrow point edits and hard tone-range edges need the
  larger lattice most.
- **Can I drop a `.cube` from the Finder?** No: use Import Base Cube… or
  Edit in LUT Studio.
