# B&W Mix: How It Works

B&W Mix sets how light each colour turns when a photo is in Black &
White. It works like Lightroom Classic's B&W panel and like a coloured
filter in front of a black-and-white film camera, but with eight separate
controls.

## The idea in one paragraph

A black-and-white photo is made from the colour photo. Without B&W Mix,
ThisIsRAW turns each colour into the grey of its brightness, so a blue
sky and green grass of the same brightness become the same grey. B&W Mix
makes chosen colours lighter or darker before that happens. Lower Blues
and the sky turns a deep grey while white clouds stay white. Raise
Oranges and skin turns lighter. Greys, whites and blacks in the photo
never change, because they have no colour to work on.

## Where to find it

1. Turn on **Black & White** (the switch in Light, or the V key).
2. In **Color → Color Mixer**, the mode switch now reads **B&W Mix |
   Mixer | Point Color**. Choose **B&W Mix**.
3. Eight sliders appear: Reds, Oranges, Yellows, Greens, Aquas, Blues,
   Purples and Magentas. Each runs from −100 (a strong colour turns
   nearly black) to +100 (a strong colour turns 3½ stops lighter); 0
   changes nothing.

B&W Mix shows only while the photo is in Black & White. It is for the
whole photo; masks do not have it (a mask's Color Mixer Luminance can
still lighten or darken colours inside the mask).

## The sliders

- Drag a slider, or type a value, to change one colour.
- **Double-click** a slider to put it back to 0.
- The Color section's reset puts all eight back to 0, together with the
  rest of the section.
- Each track shows the colour it controls, from dark to light.

A slider acts most on its own colour and less on the colours next to it.
A colour between two bands, such as a yellow-orange, takes part of each,
so the change is always smooth across the colours of the photo.

### How strong a slider is

The steps are even: every 10 points change a strong colour by the same
amount, measured in stops (one stop is twice or half as light).

| Slider | Strong colour |
| --- | --- |
| −100 | 6 stops darker: nearly black |
| −50 | 3 stops darker |
| −25 | 1½ stops darker |
| +25 | about ⅞ stop lighter |
| +50 | 1¾ stops lighter |
| +100 | 3½ stops lighter |

Darkening reaches further than lightening on purpose. Taking a colour to
black is a real look (a deep red filter turns a blue sky nearly black),
while a colour lightened much past 3½ stops would only run into white.

Lightening works the same on dark and bright colours: a bright red flower
gets its full lift, just like a dark red one, until it reaches white.
ThisIsRAW keeps the colour's grey rising by the full amount instead of
letting the colour's strongest channel stop at white.

Reds and yellows share their hues with the neighbouring bands (as in the
Mixer), so even a strong red takes about four fifths of the table's
change, and a strong yellow about nine tenths.

### Pale colours

Pale colours take less of the change than strong ones, and how much less
depends on the hue. Pale skin colours (reds, oranges and, a little less,
magentas) are spared more, so pulling Reds down to darken lips or a red
dress does not make skin blotchy. Pale cool colours (aquas, purples,
greens, yellows) still respond well, so a hazy, pale sky darkens too.

How much of the change a half-saturated colour takes:

| Reds | Oranges | Yellows | Greens | Aquas | Blues | Purples | Magentas |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 31 % | 29 % | 47 % | 50 % | 62 % | 41 % | 54 % | 35 % |

Greys never change, and very dark colours take less of the change, so
colour noise in shadows does not turn into blotches.

## The pipette

The pipette in the block's header changes the colours you point at, so
you do not need to know which band a colour belongs to.

1. Click the pipette (it lights up).
2. Press on the photo and drag **up or right** to lighten that colour,
   **down or left** to darken it. Every band under the cursor moves
   together, the strongest one most.
3. **Double-click** on the photo to put the bands under the cursor back
   to 0.
4. Click the pipette again, or press Escape, to stop.

Pointing at a grey area does nothing, as B&W Mix never changes greys.

## Worked examples

The changes below are in stops and come from the strengths and the
pale-colour shares above; the exact grey also depends on your tone
mapper and other settings.

| Colour in the photo | Settings | Change |
| --- | --- | --- |
| Deep blue sky (strong) | Blues −40 | about 2 stops darker |
| Pale sky near the horizon (half-saturated) | Blues −40 | about 1 stop darker |
| Typical skin (a little under half saturated) | Oranges +60 | about ½ stop lighter |
| Strong red | Reds −100 | nearly black |
| Strong red | Reds +100 | 3½ stops lighter |
| Grey | any | unchanged |

### Example 1: a dramatic sky

A landscape with a blue sky and white clouds looks flat in Black & White
because the sky turns a light grey, close to the clouds. Set Blues to
−40 (and Aquas to −20 if the sky turns cyan near the horizon). The deep
blue overhead darkens by about 2 stops, the paler sky lower down by
about a stop, the clouds stay white, and the contrast between them
returns, as with an orange or red filter on film. Blues −100 gives the
near-black sky of a deep red filter.

### Example 2: brighter skin

A portrait looks heavy because skin turns a middle grey. Raise Oranges
to +60 (and Reds a little if the skin is ruddy). Skin turns about half a
stop lighter and smoother, while blue clothing or a green background
keeps its grey. Skin moves less than strong colours by design, so it
stays clean.

### Example 3: using the pipette on foliage

Not sure whether the leaves count as Yellows or Greens? Pick the
pipette, press on the leaves and drag up. Both bands move, in the
proportion the leaves contain them.

## Black & White off and on

Turning Black & White off (its switch, V, or undo) leaves B&W Mix mode,
stops its pipette and hides the sliders. **Your values are kept**:
turning Black & White back on brings the same mix back. While the photo
is in colour, B&W Mix has no effect at all.

## B&W Mix and the Mixer

The Mixer's sliders (Hue, Saturation, Luminance) keep working on a Black
& White photo too, as they always have: its Luminance sliders also make
colours lighter or darker. In Black & White, Mixer mode shows a short
note about this. B&W Mix is the better tool for it: it works in stops,
reaches pale colours, and can take a strong colour from nearly black
(6 stops darker) to 3½ stops lighter.

B&W Mix acts first, then the Mixer, then Point Color and the rest of the
colour tools; the conversion to grey comes at the very end, after the
tone curve and any LUT.

## Saving and sharing

- B&W Mix is saved with the edit and in XMP, like every other setting.
- **Presets, Copy & Paste and Sync** list it as its own entry, **B&W
  Mix**, next to Color Mixer. It does not turn Black & White on by
  itself; that is the Black & White entry.
- **Auto Sync** of one slider changes only that slider on the other
  photos, also on photos edited before B&W Mix existed.
- **Custom profiles and saved LUTs** can hold the mix (tick B&W Mix when
  creating one). It is baked only if the photo is in Black & White when
  the profile is made, as that is when the mix shows.
- Edits made before B&W Mix existed open with all sliders at 0 and look
  exactly as before. An older ThisIsRAW opens an edit with a mix but
  shows the photo without it.

## From Lightroom

**Import Lightroom Edits** and Lightroom preset import bring in
Lightroom's B&W Mix (its B&W panel's eight sliders) into B&W Mix. The
values are converted, not copied: Lightroom's steps are uneven and its
strength differs per colour, so each band goes through a table measured
from Lightroom exports, and the imported photo comes out about as light
or dark as in Lightroom. A Lightroom −60 may become a ThisIsRAW −50, for
example.

- Lightroom's plain black-and-white conversion turns blues lighter than
  ThisIsRAW's, so a black-and-white import adds a small Blues lift (and a
  very small Reds and Aquas pull) on top of the converted sliders. A
  Lightroom edit with every B&W slider at 0 can therefore import with a
  few bands moved.
- Lightroom ignores its Color Mixer (HSL) in black and white, so a
  black-and-white import leaves the Mixer's sliders out and says so in
  its notes.

- A black-and-white Lightroom edit opens in Black & White with its mix.
- A colour Lightroom edit brings no mix: Lightroom keeps the mix of a
  colour photo in its catalog but does not write it into the XMP file.
  To bring it over, turn the photo to Black & White in Lightroom, save
  its metadata to the file (Metadata → Save Metadata to File), then
  import.
- A Lightroom preset saved with Treatment & Profile and a black-and-white
  profile (Adobe Monochrome, B&W 01–17, a camera's Monochrome, ACROS or
  Monotone profile) turns the photo Black & White, with its mix.
- A Lightroom preset that holds only a B&W Mix sets just the mix, for
  photos you have already turned to Black & White. A mix in a colour
  photo does nothing until you turn on Black & White.
- If a black-and-white profile (such as one of Adobe's B&W profiles)
  carries a mix of its own, your own values in the edit win.
- Importing again sets every band to its converted Lightroom value, also
  back to 0.
