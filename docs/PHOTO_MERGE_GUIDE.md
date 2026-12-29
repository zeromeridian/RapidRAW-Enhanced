# Photo Merge: How It Works

Photo Merge makes one new photo out of several. There are five merges:

| Merge | Photos | Use it for |
| --- | --- | --- |
| **HDR** | 2–9 | a scene too contrasty for one exposure |
| **Panorama** | 2–30 | a view too wide for one frame |
| **Focus Stack** | 2–100 | a subject too deep to be sharp in one frame |
| **Burst Denoise** | 2–100 | a dark scene shot at high ISO |
| **Long Exposure** | 2–100 | silky water or light trails without a filter |

Your original photos are never changed. The merge is always a new file.

## Making a merge

1. Select the photos in the grid or the filmstrip.
2. Choose the merge from **Photo → Photo Merge**, from **Photo Merge** in
   the right-click menu, or with the Photo Merge button in the bottom
   toolbar. An entry is grey when the number of photos doesn't fit.
3. The dialog opens and starts merging at once.
4. Change the options on the right if you like. The preview follows.
5. Choose **Save**. The dialog closes and the new photo is selected.

You can give each merge a shortcut in Settings. None has one at first.

Two options appear in several merges:

- **Auto Crop** cuts off edges that not every photo covers. It is on at
  first. Burst Denoise doesn't have it: its result covers the whole of
  its main frame.
- **Create Stack** puts the merge on top of a stack with the photos it was
  made from.

Each merge remembers the options you last saved with. Create Stack is
remembered once for all five.

### Merging without the dialog

Hold **Shift** while you choose a merge in a menu, or add Shift to its
shortcut. The merge runs with the options you last saved for that kind and
saves by itself. A note shows its progress and has a **Cancel** button. You
can keep working meanwhile, and your selection stays as it is.

Only one merge runs at a time. This suits a series of similar brackets once
you have found good options in the dialog.

## What you get

- **RAW photos** become a DNG that you edit like any RAW, with full control
  over white balance, highlights and shadows.
- **JPEG, TIFF and other photos** become a 16-bit TIFF. If even one photo in
  the selection isn't RAW, the result is a TIFF.

The new file is saved in the folder of the first photo and named after it:

| Merge | Name for `IMG_1234` |
| --- | --- |
| HDR | `IMG_1234-HDR` |
| Panorama | `IMG_1234-Pano` |
| Focus Stack | `IMG_1234-FocusStack` |
| Burst Denoise | `IMG_1234-Burst` |
| Long Exposure | `IMG_1234-LongExposure` |

If that name is taken, the new file gets a different one. Nothing is
overwritten.

**Your edits are not part of the merge.** It always starts from the original
files, as in Lightroom. Merge first, then edit the result. To carry a look
over, copy the settings from one of the photos and paste them.

The Metadata panel shows **Merged from** for a merged photo, with the names
of its source photos. Click one to go to it. A grey name means the file can
no longer be found.

## HDR

Photograph the scene at different exposures, for example 2 stops under,
normal and 2 stops over. The merge takes clean shadows from the bright
frames and unclipped highlights from the dark ones.

- A tripod helps but isn't needed: the frames are aligned.
- Change the shutter speed, not the aperture, or the depth of field differs
  between frames.
- The darkest frame should have no clipped highlights that matter to you.
- The exposure steps are measured from the photos, so slightly wrong camera
  data does no harm.

A merged RAW bracket doesn't look like a finished "HDR picture". It opens
like a normal RAW with much more to recover: lower Highlights and raise
Shadows to bring it out. JPEG and TIFF brackets are blended straight into a
balanced picture instead.

### Deghost Amount

People, cars or leaves that move between the frames can show up several
times, half transparent. Deghost Amount removes such ghosts by taking the
moved areas from the middle exposure. It is there for RAW brackets only.

| Amount | When |
| --- | --- |
| **None** | nothing moved; this is the starting choice |
| **Low** | only strong, clear differences are treated |
| **Medium** | a person walked through, branches moved |
| **High** | faint ghosts are left at Medium |

Use the lowest amount that looks clean. Where ghosts are removed, fewer
exposures are used, so those areas can be noisier or clip sooner.

**Show Deghost Overlay** marks the treated areas in red. It is only a
display and is never saved into the photo.

*Example:* a street at dusk, three RAW frames, with a cyclist in each. At
None the cyclist appears as three faint shapes. At Medium only the cyclist
of the middle frame is left. The overlay is red where the other two were,
and the buildings stay clear.

## Panorama

Turn the camera from frame to frame and let neighbouring frames overlap by
about a third. Several rows work too. Lock exposure, white balance and focus
if you can.

- **Projection** is how the wide view is flattened. **Auto** chooses for you
  and tells you which one it used.
  - **Perspective** keeps straight lines straight. It suits architecture and
    narrower views, and it stretches the edges as the view gets wider.
  - **Cylindrical** suits wide single rows such as landscapes.
  - **Spherical** suits very wide views and several rows.
  - If your choice can't show the whole view, another is used and the dialog
    says so.
- **Boundary Warp** (0–100) bends the uneven edges outwards to fill the
  frame, so less is cropped away. High values can bend straight lines near
  the edges.
- **Exposure Compensation** evens out differences in brightness, white
  balance and vignetting between the frames. It is on at first.
- With **Auto Crop** off, the empty corners stay in the picture: white in a
  DNG, black in a TIFF.

Photos that match none of the others are left out, and the dialog says how
many. Results larger than about 200 megapixels are reduced to that size.

*Example:* five upright frames of a mountain range. Auto picks Cylindrical.
Auto Crop would cut into a summit, so raise Boundary Warp until the summit
has room again.

*HDR panorama:* merge each bracket to HDR first, then merge the HDR files as
a panorama. RAW brackets keep their full range all the way.

## Focus Stack

Photograph a still subject several times while the focus moves from front to
back. Make sure the sharp zones overlap. The merge takes each area from the
frame where it is sharpest.

- **Method → Detail** keeps the finest structures, such as hairs and
  bristles.
- **Method → Smooth** gives softer transitions and less noise.
- **Depth Map**, under the preview, shows which frame each area came from.
  Smooth steps are a good sign. Speckled patches show areas where no frame
  was clearly sharp.

A frame that can't be aligned is left out, and the dialog says so. In a
steady series of at least five aligned frames, such as from a tripod or a
focus rail, its position can be worked out from the others. The frame then
stays in, and the dialog says it couldn't be aligned. That way the very
blurred frames at the ends of a series aren't lost.

*Example:* 20 frames of an insect. Start with Detail. If the background
around the hairs looks grainy, try Smooth and compare.

## Burst Denoise

Photograph the same scene several times in quick succession with the same
settings, handheld or not. Noise is different in every frame, so combining
them removes much of it while real detail stays.

- The more frames, the cleaner the result, with less gain from each extra
  frame: four frames roughly halve the noise, sixteen roughly quarter it.
- The sharpest frame becomes the main frame. Whatever moved is taken from
  it, so there are no ghosts, but moving things stay about as noisy as in a
  single photo.
- There is nothing to set except Create Stack.

*Example:* a dim church at ISO 6400 without a tripod. Eight frames in a
burst give a much cleaner picture at a shutter speed you can hold.

## Long Exposure

Photograph a burst of something that moves. The merge blends all frames, so
water, clouds and traffic blur while everything that stands still stays
sharp, also when shot handheld.

- The result looks like one exposure as long as the whole burst: 60 frames
  of 1/2 second resemble half a minute.
- **Smooth Motion** fills the time between frames, so moving things leave
  even trails instead of a row of separate copies. It is on at first and
  needs a graphics card (GPU). Without one, the frames are simply blended.
- Turn Smooth Motion off if trails look wrong, for example where things
  cross or move very far between two frames.
- Frames that can't be aligned are left out, and the dialog says how many.

*Example:* a waterfall in daylight without a grey filter. Shoot 30 frames in
a burst, handheld. The rocks stay sharp and the water turns to silk.

## If something goes wrong

| What you see | What it means |
| --- | --- |
| The menu entry is grey | Too few or too many photos are selected (see the table at the top). |
| "All images must have the same size and orientation" | HDR, Focus Stack, Burst Denoise and Long Exposure need frames of equal size. Take out the photo the message names. |
| "The images could not be aligned with each other" | The frames differ too much. Check that they all show the same scene. |
| "No suitable matches found between any pair of images" | The panorama frames overlap too little, or show too little detail, such as plain sky. |
| "… couldn't be aligned" in the dialog | In HDR, Burst Denoise and Focus Stack that frame is still used. Zoom in on the saved photo and look for double edges. If you see any, merge again without the frame. |
| "Another merge is still running" | Wait for the merge you started with Shift, or cancel it in its note. |

Large merges take time and memory. Closing the dialog before you save, or
Cancel in the note of a Shift merge, stops the work and saves nothing.
