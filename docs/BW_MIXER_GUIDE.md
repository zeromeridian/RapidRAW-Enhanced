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
   Purples and Magentas. Each runs from −100 (much darker) to +100 (much
   lighter); 0 changes nothing.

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

Pale and very dark colours take less of the change than strong colours.
This keeps colour noise in shadows and almost-grey areas from turning
into blotches.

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

These use a photo with no other edits; your tone mapper and other
settings change the exact levels a little. Levels run from 0 (black) to
255 (white).

| Colour in the photo | Grey today | Settings | Grey with B&W Mix |
| --- | --- | --- | --- |
| Blue sky | 152 | Blues −60, Aquas −30 | 105 (darker) |
| Pale sky near the horizon | 203 | Blues −60, Aquas −30 | 147 (darker) |
| Skin | 170 | Oranges +40 | 211 (lighter) |
| Strong red | 95 | Reds +100 | 156 (lighter) |
| Foliage | 106 | Yellows +50, Greens +30 | 129 (lighter) |
| Grey | 128 | any | 128 (unchanged) |

### Example 1: a dramatic sky

A landscape with a blue sky and white clouds looks flat in Black & White
because the sky turns a light grey, close to the clouds. Set Blues to
−60 and Aquas to −30. The sky darkens by about two thirds of a stop to a
full stop, the clouds stay white, and the contrast between them returns,
as with a red or orange filter on film.

### Example 2: brighter skin

A portrait looks heavy because skin turns a middle grey. Raise Oranges
to +40 (and Reds a little if the skin is ruddy). Skin turns lighter and
smoother, while blue clothing or a green background keeps its grey.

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
reaches pale colours, and can make a colour up to four times as light or
dark.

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
Lightroom's B&W Mix (its B&W panel's eight sliders) into B&W Mix, value
for value:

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
- Importing again sets every band to Lightroom's value, also back to 0.

## Note on strength

The strength of a full slider (two stops) is provisional. It will be
measured against Lightroom Classic so that the same value means the same
in both, and a later update may change how strongly a slider acts.
