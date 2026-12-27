# Orbit Blend Pad: How It Works

This guide explains everything the Orbit Blend Pad does, in plain words
with worked examples. It describes ThisIsRAW `1.56.0`. The pad is on the
**Orbit** tab of the Develop panel, below the Favorites star.

## The idea in one paragraph

You put a few tools on the edge of a shape, for example Contrast at the
top and Saturation at the bottom left, and give each tool a value. Then
you drag one point, the **puck**, around inside the shape. Wherever the
puck is, every tool adds some amount to its own slider at the same time.
Close to a tool's dot you get that tool's full value. At the centre you
get nothing. On the far side of the centre you get the opposite. So one
drag changes several sliders together, and you can look for a mood by
moving a single point instead of setting five sliders.

## The parts of the pad

| Part | What it is |
|---|---|
| **Shape** | The outline: circle, triangle, square, rectangle, pentagon or hexagon. |
| **Tool dot** | A small white dot on the edge, with the tool's name next to it. Each dot is one tool (one slider). |
| **Puck** | The large white dot inside the shape. It is the only thing you drag to blend. |
| **Centre cross** | The small cross in the middle. With the puck there, the pad changes nothing. |
| **Opposite ring** | A small faint ring on the far edge, straight across from each tool dot, through the centre. It marks where the tool gives its full opposite. |
| **Colour glow** | Each tool tints its half of the shape: warm towards the side where it adds, cool towards the side where it takes away. |
| **Label** | Under each tool's name: the value the tool gives *now* (accent colour), then its value *at the dot* (small, grey, after an arrow). |

## How one tool works

Every tool has a **line**: from its dot, through the centre, to its
opposite ring. Only the puck's position *along that line* matters. Moving
the puck sideways, across the line, does not change what that tool does.

The tool's **value at the dot** (the slider in the tool's card) is what it
gives when the puck sits on the dot. Everywhere else it gives a share of
that value:

- **On the dot:** the full value.
- **Halfway between centre and dot:** half of it (with the Linear curve).
- **At the centre:** nothing.
- **Halfway towards the opposite ring:** half of it, reversed.
- **On the opposite ring:** the full value, reversed.

### Example 1: one tool

Contrast sits at the top of a circle, value at the dot +60, Linear curve,
Amount 100.

| Where the puck is | Contrast added |
|---|---|
| On the Contrast dot (top) | +60 |
| Halfway up | +30 |
| Centre | 0 |
| Halfway down | −30 |
| Bottom edge (Contrast's opposite ring) | −60 |
| Halfway up but far to the right | +30 (only the height along Contrast's line counts) |

### Example 2: several tools at once

Take a pad with three tools, evenly spaced: Contrast +60 at the top,
Temperature +50 at the bottom right, Saturation −60 at the bottom left.
Drag the puck all the way to the top:

| Tool | Where the puck is on that tool's line | Added |
|---|---|---|
| Contrast | on the dot | +60 |
| Temperature | halfway towards its opposite ring | −25 (half of +50, reversed) |
| Saturation | halfway towards its opposite ring | +30 (half of −60, reversed) |

Moving towards one tool always moves the others too, along their own
lines. That is intended: the pad blends.

**A new pad** starts with three tools, evenly spaced: **Exposure +0.50**
at the top, **Whites +25** at the bottom right and **Blacks −25** at the
bottom left. Towards Exposure the photo gets brighter, towards Whites the
highlights open up, towards Blacks the shadows deepen; the far sides do
the opposite.

### Example 3: why "Whites −80" can brighten the photo

Whites sits at the bottom left with the value −80 at its dot. The puck is
at the top right, close to Whites' opposite ring. There the tool gives the
**reverse** of −80, so it *adds* Whites (about +75 with the Soft curve) and
the photo gets brighter. Set the value at the dot to +86 instead and the
same puck position gives about −81, so the photo gets darker.

The label shows this directly: "now +75 → −80" means the tool gives +75
right now, and would give −80 with the puck on its dot. If you never want a
tool to do the reverse, switch its **Reverse** off (see below).

## Tool settings (one card per tool)

Below the pad, every tool has a line: a coloured dot (warm when its value at
the dot is positive, cool when negative, like its glow on the pad), its name,
its value at the dot, the eye and the bin. Only the **selected** tool opens
into a full card with the settings below; selecting another tool (its line
or its dot on the pad) closes the first. With nothing selected, all tools are
single lines. The eye and the bin work on a closed line without opening it.
Adding a tool selects it, so its card opens.

| Setting | What it does |
|---|---|
| **Tool** | Which slider the tool moves. Each tool card **remembers the value at the dot for every tool it has had**: switching back restores it (see Example 4). A tool the card never had starts with the same *share* of the slider's range: Contrast +60 (60 % of 100) becomes Exposure +3.00 (60 % of 5 EV). |
| **At the dot** | The value at the tool's dot. It can be negative (take away) or positive (add), up to the slider's full range either way. Double-click resets it to 40 % of the range. "now …" next to it shows what the tool gives right now. |
| **Curve** | How fast the value grows along the line. The same on both sides of the centre. |
| **Reverse on the opposite side** | On (default): the far side gives the opposite. Off: the tool fades to 0 at the centre and does nothing on the far side. |
| **Eye (mute)** | Switches the tool off without removing it. Its dot and label turn faint. |
| **Bin (remove)** | Removes the tool. A pad always keeps at least one tool. |

### Example 4: switching a tool and back

One tool card, Contrast +60.

| You do | The card shows |
|---|---|
| Switch the tool to Exposure | Exposure **+3.00** (a tool the card never had: 60 % of the range, like Contrast +60) |
| Set Exposure to +1.25 | Exposure +1.25 |
| Switch back to Contrast | Contrast **+60** (remembered) |
| Switch to Exposure again | Exposure **+1.25** (remembered) |

The remembered values belong to that one card. A new tool card, or a new
pad, starts fresh. Remembering is invisible otherwise: it never changes
the photo and never marks a pad preset as modified.

### Example 5: the three curves

One tool, value at the dot +60. "Share of the way" means how far the puck
is from the centre towards the dot (or towards the opposite ring, with the
value reversed).

| Share of the way | Linear | Soft | Ease in |
|---|---|---|---|
| 25 % | +15 | +9 | +4 |
| 50 % | +30 | +30 | +15 |
| 75 % | +45 | +51 | +34 |
| 100 % (on the dot) | +60 | +60 | +60 |

- **Linear:** steady.
- **Soft:** gentle near the centre and near the edge, quickest in the
  middle. Good for small, careful changes around the centre.
- **Ease in:** very gentle at first, strong near the edge.

### Example 6: Reverse off

Whites at the top, value −80, Linear, Reverse **off**.

| Where the puck is | Whites added |
|---|---|
| On the dot | −80 |
| Halfway up | −40 |
| Centre | 0 |
| Halfway down | 0 (no reverse) |
| Bottom edge | 0 (no reverse) |

With Reverse on, the last two rows would be +40 and +80.

## Blend modes

"Mode" (under Shape) decides how the puck's position turns into each
tool's share. Everything above describes **Axis**, the default. Hover the
Mode picker for a short reminder. Values at the dot, curves, Amount,
muting, the sliders, Bake and presets work the same in every mode.

| Mode | In one sentence | Centre | On a tool's dot |
|---|---|---|---|
| **Axis** | Each tool along its own line: full at its dot, nothing at the centre, its reverse on the far side. | nothing | that tool in full, the others partly (and possibly reversed) |
| **Normalized** | The tools share the effect by closeness, always adding up to the whole: a crossfade between tools. | every tool a share | that tool in full, the others nothing |
| **Polar** | The direction picks a mix of the two neighbouring tools; the distance from the centre sets the strength. | nothing | that tool in full, the others nothing |

Only **Axis** has a far side. In the other two modes nothing is ever
reversed, so the opposite rings, the selected tool's dashed line and the
**Reverse** switch are hidden, and each tool's glow fades towards the
centre instead.

### Normalized: a crossfade

Each tool's share is worked out from how close the puck is to its dot:
closer means a much bigger share (1 ÷ distance²). The shares always add
up to 100 %, then each tool's curve shapes its share.

- It is **never neutral**: even at the centre every tool gives
  something. Use Amount or the on/off switch to get back to the plain
  sliders.
- A **muted** tool takes no share; the others split it.

### Example 9: Normalized

Contrast +60 at the top, Temperature +50 at the bottom right, Saturation
−60 at the bottom left, Linear, on a circle.

| Where the puck is | Contrast | Temperature | Saturation |
|---|---|---|---|
| Centre (all three equally close: a third each) | +20 | +17 | −20 |
| On the Contrast dot | +60 | 0 | 0 |
| Centre, Saturation muted (half each) | +30 | +25 | 0 |

### Polar: direction and distance

Look from the centre towards the puck. The two tools on either side of
that direction (going round the edge) are mixed: pointing straight at a
tool gives only that tool; pointing halfway between two tools gives half
of each. How far the puck is from the centre sets the strength: 0 at the
centre, full on the edge, shaped by each tool's curve.

- The **centre is neutral**.
- With **one tool**, only the distance matters.
- The mix wraps round past the right-hand side, so the last and the first
  tool around the edge are neighbours too.

### Example 10: Polar

The same three tools: Contrast at the top, Temperature at the bottom
right, Saturation at the bottom left (Linear).

| Where the puck is | Contrast | Temperature | Saturation |
|---|---|---|---|
| Centre | 0 | 0 | 0 |
| Straight up, halfway to the edge | +30 | 0 | 0 |
| On the edge, halfway between Contrast and Saturation | +30 | 0 | −30 |
| To the right, 80 % out (a quarter of the way from Temperature towards Contrast) | +12 | +30 | 0 |

## Amount and the on/off switch

- **Amount** (0–100) scales every tool at once. At 50, everything the pad
  gives is halved: +60 becomes +30.
- **Blend Pad on/off** switches the whole pad off. The photo then looks as
  the sliders alone set it. The pad keeps all its settings.
- **The dot on the tool bar:** the Orbit Blend Pad button in Develop's
  tool bar shows a small accent dot while the pad changes the photo:
  it is on and moves at least one slider. A pad that is switched off,
  at Amount 0, or whose puck sits where every tool gives 0 shows no
  dot.

## How the pad and the sliders work together

The pad **adds to the sliders**. It never moves a slider itself.

- **They add up.** Contrast slider +20, pad +40: the photo uses +60.
- **They can cancel.** Exposure slider +1.00, pad −1.00: the photo uses 0.
- **The total can go past the slider's range**, up to the tool's
  **limit**: as far as the photo still renders cleanly. Contrast slider
  +50, pad +70: the photo uses +120, although the slider itself stops at
  +100. Contrast slider +100, pad +70: the photo uses +150, Contrast's
  limit. Past the limit, moving the puck further changes nothing for that
  tool. The limits are in the table below.
- **Tools from 0 to 100 stop at 0.** Glow, Light Flare, Grain and Gaussian
  Blur cannot go below 0, but the pad can still lower them. See Example 7.
- **Hue wraps around** instead of stopping: Hue slider +170 with pad +30
  gives −160 (the same colour turn).
- **Two tools on the same slider add up.** Contrast +40 at the top and
  Contrast −30 at the bottom, puck at the top: +40 from the first tool,
  plus +30 from the second (its reverse), so +70 in total.
- **Every value is rounded to the slider's step**: whole numbers for most
  tools, two decimals for Exposure and Brightness.

### Example 7: a 0–100 tool

Glow slider at 50; a Glow tool with +40 at its dot.

| Where the puck is | Glow the photo uses |
|---|---|
| On the dot | 90 |
| Centre | 50 |
| Opposite ring | 10 |
| Opposite ring, Glow slider at 30 instead | 0 (cannot go below 0) |
| On the dot, Glow slider at 90 instead | 130 (past the slider's 100; Glow's limit is 200) |

### How far each tool can go

The slider keeps its own range; slider plus pad together may go as far as
the tool's limit. Each limit is where the picture would stop looking
clean (colours inverting, a colour channel running out) or where the tool
stops doing more.

| Tool | Slider | Slider plus pad |
|---|---|---|
| Exposure, Brightness | −5.00 to +5.00 | −8.00 to +8.00 |
| Contrast, Clarity, Structure, Centré, Vignette | −100 to +100 | −150 to +150 |
| Highlights, Shadows, Whites, Blacks, Temperature | −100 to +100 | −110 to +110 |
| Tint, Dehaze | −100 to +100 | −200 to +200 |
| Vibrance, Saturation | −100 to +100 | −100 to +150 (below −100 colours would invert) |
| Hue | −180 to +180 | wraps around, as before |
| Gaussian Blur | 0 to 100 | 0 to 100 (100 is already fully blurred) |
| Glow, Light Flare, Grain | 0 to 100 | 0 to 200 |

**Edits made before this change:** a pad whose total was cut off at the
slider's end now goes further, up to the limit, so such a photo looks
stronger than before. Every other pad looks exactly as before.

### Temperature and Tint on RAW photos in Kelvin

A RAW photo whose white balance is in Kelvin has Temperature in Kelvin
(2000 to 50000 K) and Tint from −150 to +150, not the −100 to +100
sliders. The pad's Temperature and Tint tools keep their usual values
(−110 to +110 and −200 to +200), and on such a photo they **move its
white** instead:

- **Temperature:** each step makes the photo as much warmer or cooler as
  one step of the old relative slider does around daylight. In Kelvin
  that is a shift of about 1.55 mireds (a mired is 1,000,000 ÷ Kelvin),
  so the same pad value moves the Kelvin number more on a cool, blue
  white than on a warm one, just as the Temperature slider's track does.
- **Tint:** each step adds about 0.85 to the photo's Tint.
- The result stays inside 2000–50000 K and −150 to +150.
- With White Balance switched off by its section eye, the pad's
  Temperature and Tint do nothing, as for every other photo.

**Example:** a RAW at As Shot, 5200 K. A Temperature tool with +20, puck
on its dot: 1,000,000 ÷ 5200 = 192.3 mireds, minus 20 × 1.55 = 31,
leaves 161.3 mireds, which is **6199 K**. The Temperature slider's
bracket shows "[6199] 5200"; Bake sets White Balance to Custom at 6199 K.

JPEG and TIFF photos, RAWs without a colour matrix and RAW edits still on
the earlier relative sliders keep the old behaviour: the pad adds to the
relative Temperature and Tint sliders.

### Seeing the combined value on the sliders

- A slider the pad is moving shows the photo's real value **in brackets
  before its own value**, in the accent colour, e.g. "**[60]** 20". Hover
  the bracket: "With the Blend Pad".
- The slider's track shows a small accent **tick** at the same place.
  When the total is past the slider's end, the tick sits at the end and
  the bracket shows the real value, e.g. "**[7.00]** 4.00".
- With the puck at the centre (or the pad off), neither appears.

### Bake into sliders

The stamp button in the pad's header **writes the pad's values into the
sliders** and puts the puck back in the centre. The photo looks exactly
the same afterwards, but the values now live in the normal sliders.
Example: Contrast slider +20, pad +40. After Bake: Contrast slider +60,
pad adds 0. Bake is one undo step.

**Bake is greyed out while a total is past its slider's range**, because
the slider could not hold it and the photo would change. Hover the stamp
to see which tools: e.g. Exposure slider +4.00, pad +3.00 (total +7.00).
Move the puck or lower the slider until every total fits its slider, and
Bake is available again.

## Moving the puck and the tools

| You do | What happens |
|---|---|
| Press on the puck and drag | Every tool updates live. Only a press on the puck moves it; a press on empty space does nothing. |
| Hold **Shift** while dragging | The puck moves 4× slower, for fine changes. |
| Click the pad, then press the **arrow keys** | The puck moves a small step (Shift: a smaller one). |
| **Double-click** the puck, or click the **crosshair** in the header | The puck returns to the centre. |
| Press on a tool's **dot** and drag | The tool moves along the edge, round corners too. |
| Click a tool's dot or its line in the list | The tool is selected: its dot gets a ring, its line opens into a card with a border (any other open card closes), and its line on the pad is drawn dashed from the dot to its opposite ring, with the value at the far end (its reverse, or 0 when Reverse is off). |

A whole drag is **one undo step**, like dragging a slider.

## Adding and arranging tools

- **Add tool** (below the cards): pick a slider. The new tool goes into the
  **largest free space** on the edge, with **40 % of the slider's range**
  at its dot (Contrast +40, Exposure +2.00, Hue +72).
- A pad holds **up to 8 tools**. At 8, Add tool is greyed out.
- Tools can sit anywhere on the edge; nothing stops two tools from being
  close together.

### The 21 tools the pad can drive

Exposure, Brightness, Contrast, Highlights, Shadows, Whites, Blacks,
Temperature, Tint, Vibrance, Saturation, Hue, Clarity, Dehaze, Structure,
Centré, Vignette Amount, Gaussian Blur, Glow, Light Flare, Grain.

If you hide a section with its eye in Adjustments (for example Basic), the
pad's tools for that section do nothing either, just like the sliders.

## Shapes

Pick a shape under "Shape". Each tool keeps its place along the edge (the
same share of the way round), so a layout survives a shape change. The puck
is pulled inside the new outline if needed.

On every shape, each tool still gives its **full value at its dot** and its
**full reverse at its opposite ring**, even when the two are at different
distances from the centre. Each side of the centre is measured on its own.

### Example 8: a triangle

Contrast sits on the triangle's top corner with +60 at the dot. The top
corner is twice as far from the centre as the bottom edge.

| Where the puck is | Contrast added |
|---|---|
| Top corner | +60 |
| Halfway up to the corner | +30 |
| Centre | 0 |
| Halfway down to the bottom edge | −30 |
| On the bottom edge (opposite ring) | −60 |

The same distance from the centre gives more on the short side: just a
little below the centre already gives a strong reverse.

Shape details: all shapes fit inside the same circle, so the square looks
a little smaller than the circle. The triangle, pentagon and hexagon have
a corner at the top; the square and the rectangle sit flat. The rectangle
is 3:2, landscape. A puck dragged outside is pulled back towards the
centre until it is on the edge.

## Pad presets

The bar at the top of the pad saves pad setups under a name. Pad presets
hold **only the pad**: shape, mode, tools and their settings, Amount, on/off
and, optionally, the puck. Regular presets (the Presets panel) are
separate and still include the pad as part of a whole look.

- **Save** (disk button): name the preset. **Include the puck position**:
  - **On:** loading the preset gives exactly this look, puck included.
  - **Off:** it loads the tools only, with the puck at the centre, ready
    to explore.
- **Load:** pick a preset from the list. It replaces the photo's pad (one
  undo step).
- **The picker remembers.** The pad notes which preset it came from (or
  was saved as), so the picker keeps showing that name when you switch to
  another panel and back, reopen the photo, or restart. Copying the pad to
  another photo carries the name along. If the preset is deleted, the
  picker goes back to "Pad preset"; the pad itself stays as it is.
- **Changed since loading:** the list shows a red "*" and the Save button
  becomes **Update**, which overwrites the preset. A preset without the
  puck ignores where the puck is.
- **"…" menu:** Save as new preset, Rename, Delete (asks first), Export
  preset, Export all presets, Import presets.
- **Names** must be unique (capitals and outer spaces ignored).
- Pad presets are stored with ThisIsRAW's settings and survive restarts.

### Import and export

Exported files are JSON. Importing **checks everything** before keeping
it:

- A tool the pad does not know is dropped.
- Values out of range are pulled into range; a broken value falls back to
  a safe default.
- More than 8 tools: the extra ones are dropped.
- A preset with no usable tool, no name, or from a newer pad version is
  skipped.
- A name you already have gets a number: "Moody" becomes "Moody 2".
- A file with nothing usable shows a message and adds nothing.

## Saving, sharing and exporting

- The pad is saved **with the edit** (in the sidecar) and travels with
  **XMP sync**, so another ThisIsRAW installation sees the same pad.
- **Copy and paste settings** have their own "Blend Pad" group.
- **Exports, thumbnails and batch processing** apply the pad exactly like
  the preview.
- A photo whose pad changes its look counts as **edited**. A pad with the
  puck at the centre does not.
- The pad works on the **whole photo**. A pad per mask is planned.
- The same pad, puck position and sliders always give exactly the same
  result, whatever path the drag took.

## Quick answers

**The photo goes the "wrong" way.** The puck is on the tool's far side,
where it gives the reverse. Check the label ("now …"), or switch Reverse
off for that tool.

**A tool seems to do nothing.** The puck may be at the centre or on the
line's middle, the tool may be muted, the pad may be off, Amount may be 0,
slider plus pad may already be at the tool's limit, or the tool's section may be
hidden in Adjustments. In Polar mode, a tool far from the puck's direction
gets nothing; in Normalized mode, a far tool gets only a small share.

**The photo changes even with the puck in the centre.** The pad is in
Normalized mode, which is never neutral. Switch to Axis or Polar, or turn
the pad off.

**I want to keep the result and stop using the pad.** Use Bake.

**Bake is greyed out.** Either the puck is at the centre (nothing to
bake), or a tool's total is past its slider's range; the stamp's tooltip
names the tool.

**I want the same setup on other photos.** Save a pad preset, or copy and
paste with "Blend Pad" ticked.
