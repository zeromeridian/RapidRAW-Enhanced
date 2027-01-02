# ThisIsRAW Release Notes

This is the continuous release history for production builds of ThisIsRAW.
The newest release appears first. Entries contain only concise, user-facing
changes so each version can be copied directly into a GitHub Release
description.

## 2.63.3-dev-grid-cells — 2027-01-01

### Library

- In the grid, the file name and EXIF keep a clear gap to the photo, also when
  the photo is in portrait orientation.

## 2.63.2-dev-grid-cells — 2027-01-01

### Library and filmstrip

- The thin line after a stack's last photo has a shade of its own, so you can
  see where a stack ends, also when another stack follows.

## 2.63.1-dev-grid-cells — 2027-01-01

### Library

- View Options → Show EXIF (Off, On Hover, Always; before: Show Metadata)
  hides or shows only the EXIF lines in the grid. The file type now stays
  visible too, like the file name, rating, photo number and stack marks. The
  T key and Library → Show EXIF on Thumbnails switch it as before.

## 2.63.0-dev-grid-cells — 2027-01-01

### Library and filmstrip

- Calmer cells in the style of Lightroom Classic: they touch, parted only by a
  thin line, with no second background colour between them. The filmstrip no
  longer shows a blurred copy behind each photo.
- In the grid, the file name, file type and EXIF stand above the photo instead
  of over it. With EXIF set to show on hover, its lines keep their place, so
  nothing moves or covers the photo.
- A colour label colours the whole cell. On an active or selected photo, the
  label's colour frames the photo instead.
- Ratings are shown as stars under the photo.
- Stacked photos have clearly darker cells, whether the stack is open or
  closed, with grip bars where it starts and ends. They are no longer drawn
  smaller or framed.
- Rejecting a photo dims the photo only; its name and rating stay readable.

### Fixes

- Photo Merge with Create Stack (HDR, Panorama, Focus Stack, Burst Denoise and
  Long Exposure) reliably stacks the merged photo with its sources.
- New physical and virtual copies reliably stay in their original's stack.

## 2.62.2-dev-menu-button — 2027-01-01

### Interface

- On Linux and Windows the menus (File, Edit, Library and so on) open from one
  ☰ button at the left of the top bar, which leaves more room for the filters
  and panel switches.
- A submenu taller than the window scrolls instead of being cut off.

## 2.62.1-fix-library-header-path — 2026-12-31

### Library

- The Library header shows the open folder from its library folder on
  (`1.IMPORT/2026/2026-04`) instead of the full path, also when several
  folders are shown together. Hover over it to see the full path.
- A tooltip wider than the window wraps instead of being cut off.

## 2.62.0-dev-retouch — 2026-12-31

### Develop

- Clone and Heal find their source by themselves: paint over a spot, and the
  best matching place nearby is used, so an edge or a texture goes on through
  the repair. You no longer pick a source first.
- Every stroke is a spot of its own with its own source. Hold Shift to add to
  the selected spot (Shift-click draws a straight line); the eraser trims it.
- Drag the source marker to copy from somewhere else, with the repair shown
  live. Command/Ctrl-click still picks a source.
- New Source, in the edit's properties, tries the next best place.
- Adding to or erasing from a repair no longer shifts what is already
  repaired.
- A Clone edit with "heal" in its name clones again instead of healing.

## 2.61.2-dev-retouch — 2026-12-31

### Develop

- Clone and Heal show the repair under the brush while you paint, as smoothly
  as the Brush in Masks shows its adjustments, closed loops included. When
  you let go, the repair is made at full quality.
- A straight line made with Shift-click in Clone or Heal is repaired at once.

## 2.61.1-dev-retouch — 2026-12-31

### Develop

- Painting with Clone and Heal no longer lags: the stroke and the outline of
  its source follow the pointer, and the repair is made when you let go.

## 2.61.0-dev-retouch — 2026-12-31

### Develop

- Clone and Heal are live: they copy from the photo as it is now, so a repair
  follows AI Denoise, Super Resolution and the edits before it in the list,
  and keeps the full highlight detail of RAW files.
- Heal blends large areas evenly and picks up less noise from around the
  edge.
- Clone and Heal edits you already have keep their look until you paint on
  them or pick a new source. An older version of ThisIsRAW doesn't show the
  new ones.
- A new AI fill starts from the photo with the edits before it in the list,
  no longer with the ones after it.

### Library

- Thumbnails of RAW files show Clone, Heal and AI edits in the right place.
- Auto Straighten on several Fujifilm X-Trans RAW files sets the right crop.
- Thumbnails of cropped Fujifilm X-Trans RAW files show the right part of the
  photo, and so do those of cropped RAW files right after an automatic
  adjustment of several photos.

## 2.60.0-dev-retouch — 2026-12-31

### Develop

- In AI edits, Clone and Heal, circle something with the brush and its inside
  is painted too. You don't have to meet the start exactly: ending within a
  brush width of it is enough. A loop painted with the eraser clears its
  inside. The Brush in Masks still paints rings as rings, and strokes you
  painted before look the same.

## 2.59.1-dev-retouch — 2026-12-31

### Develop

- New Remove Object tile in Inpainting, also in the Add New Edit menu. Paint
  over a person or thing, then click Remove Object.
- Fixed: with GPU Acceleration turned off, an AI edit set to Object ran a
  Fast fill without saying so. It now keeps Object selected and tells you to
  turn on GPU Acceleration. Quick Eraser does the same.

## 2.59.0-dev-retouch — 2026-12-31

### Develop

- New AI Object Removal: paint over a person or thing and it is removed with
  its shadow and reflection. It runs on your own graphics card, on Apple
  Silicon Macs and on Linux. The model (2.7 GB) is downloaded the first time
  you use it, and 8 GB or more of graphics memory is recommended.
- AI edits now have a choice of three ways to fill an area: Fast, Object and
  Generative. The last choice is remembered, and Quick Eraser uses it too
  (Fast or Object).
- Run Object again on the same edit for a different result.
- A running AI edit, or the download of its model, can be cancelled.
- Fast keeps the photo's own texture when it fills a large area, instead of
  a soft patch. It now fills slightly past the painted edge, so less of the
  object's outline stays behind.

### System

- AI model downloads show their progress in percent.
- Moving the AI models folder also moves models kept in subfolders.

## 2.58.3-dev-retouch — 2026-12-31

### System

- ThisIsRAW now needs macOS 14 (Sonoma) or later.
- The library that runs the AI tools (masks, depth, AI Denoise, Super
  Resolution, tagging, object removal) was updated. Results should look
  the same as before.

## 2.58.2-dev-sidecar-cleanup — 2026-12-31

### Library

- In Clean Up Sidecars, click a group's heading to collapse or expand it.
  The box beside the heading still ticks the whole group.
- Sidecars whose photo is gone are now the first group.

## 2.58.1-dev-sidecar-cleanup — 2026-12-31

### Library

- Clean Up Sidecars now lists unused XMP files of other programs, such as
  darktable and Lightroom, in a group of their own. They are never ticked
  from the start: you decide whether they go.
- Moving files no longer asks for a folder. They go to "_Deleted_Sidecars"
  at the top of the scanned folder, sorted by date and with their
  subfolders kept. The Library doesn't show that folder.
- Renaming a RAW and a JPEG or HEIF together or apart no longer changes or
  removes XMP files that belong to another program, such as darktable. If
  two XMP files would need the same name and neither can be given up, the
  Rename dialog says so and changes nothing.

## 2.58.0-dev-sidecar-cleanup — 2026-12-31

### Library

- Library → Clean Up Sidecars… finds sidecar files no photo uses, in the
  open folder with its subfolders or in the whole Library, and lists them
  before anything happens. The files you tick go to the Trash, or to a
  folder you choose with their subfolders kept; nothing is deleted for
  good.
- Only XMP files that a photo certainly doesn't read are ticked from the
  start. Sidecars whose photo is gone, backup copies of damaged sidecars
  and RapidRAW's files are listed separately and left unticked, because
  they may still hold edits.
- XMP files of darktable and digiKam and Lightroom presets are never
  listed.

## 2.57.4-fix-rename-pairs — 2026-12-31

### Library

- A RAW and a JPEG or HEIF that were a pair before, were renamed apart and
  are renamed back to one name are no longer refused because the JPEG has
  two XMP files. The XMP ThisIsRAW reads is kept; the unused one goes to
  the Trash.
- Renaming a pair apart now gives the JPEG or HEIF a normal XMP file again
  (`IMG_1.xmp` instead of `IMG_1.JPG.xmp`), so no second one is made later.

## 2.57.3-fix-rename-pairs — 2026-12-31

### Library

- A RAW and a JPEG or HEIF with different names can now be renamed to the
  same name, one after the other or together. Before, the second one was
  refused when both had an XMP file. The RAW's XMP takes the shared name
  (`IMG_1.xmp`) and the other photo's is kept beside it as its own
  (`IMG_1.JPG.xmp`).

## 2.57.2-dev-tauri-update — 2026-12-31

### General

- The tools that build ThisIsRAW's interface were updated, including
  their security fixes. Nothing should look or work differently.

## 2.57.1-dev-tauri-update — 2026-12-31

### General

- ThisIsRAW now runs on Tauri 2.13, the current version of the framework
  it is built on, and its other libraries were updated too, including
  those for secure connections. Nothing should look or work differently.

## 2.57.0-dev-libraries — 2026-12-30

### Library

- Photos and folders you rename, move or delete in one library are now
  followed by your other libraries: their folders, pinned folders, albums,
  stacks and publish records are brought up to date when you open them,
  also when their drive was not connected at the time.
- When you open another library, the folders it shares with your other
  libraries are read again in the background, so ratings and keywords
  changed there show in its smart albums and Keyword List.
- Settings → Library → Ask which library to open at launch. Without it,
  ThisIsRAW opens the library you used last, as before.

## 2.56.0-dev-libraries — 2026-12-30

### Library

- Several libraries, one open at a time, like Lightroom Classic's
  catalogs. Each has its own folders, pinned folders, albums, stacks,
  sorting, filter, last view and catalog. Edits, ratings and keywords
  stay with the photo and are the same in every library.
- File → New Library…, Open Library… and Open Recent Library. ThisIsRAW
  restarts to open another library. It first saves everything still
  waiting to be saved and asks about unsaved LUT Studio changes. While an
  import, export, Publish or similar job runs, it says so and stays.
- Settings → Library lists your libraries, with Open, Rename, Show in File
  Explorer and Remove from List, which keeps the library's files.
- The open library's name shows in the top bar once you have more than one.
- When a library cannot be opened at launch, for example because its drive
  is not connected, you can try again, open another one or restore a
  backup. An empty library never takes its place.
- Adding a folder that another library already has shows a note.

### Settings

- A backup now holds the open library. It is restored only into that
  library or an empty one; otherwise it becomes a new library, and the
  open one stays as it is.
- Restoring a backup keeps SFTP servers that are not in the backup.
- Restore Settings and Save & Relaunch start ThisIsRAW again. Before, it
  only closed.
- An SFTP server cannot be removed while an album in any library publishes
  to it.

## 2.55.1-dev-libraries — 2026-12-30

### Library

- Groundwork for several libraries: your folders, pinned folders, stacks,
  sorting, filter, last view and last import choices are now saved in a
  `library.json` of their own, apart from the app's settings. Your library
  stays where it is and nothing changes on screen. The settings file from
  before the update is kept as `settings.before-libraries.json`.
- If the settings or the library cannot be read at launch, ThisIsRAW says
  so and leaves the files as they are. Before, empty settings could be
  saved over them.

## 2.55.0-dev-photo-switching — 2026-12-30

### Develop

- Stepping from photo to photo is faster, in Lights Out too. The next two
  photos in the direction you are moving and the one behind are prepared
  in advance, capture sharpening included.
- The next photo replaces the old one directly, without a fade.
- When you step faster than photos can be prepared, the next photo's
  thumbnail shows at once and turns sharp when the photo is ready. Before,
  the old photo stayed on screen.
- Going back to a photo you just had open is faster.

## 2.54.0-dev-background-activity — 2026-12-30

### Library

- New Background Activity list: it shows folder thumbnails, Refresh
  Folders, the keyword scan, AI tagging, photo info, thumbnails after
  edits and background AI Denoise and Super Resolution, each with its
  progress. Open it with the icon that appears in the top bar while
  something runs, or by clicking the progress note at the bottom right.
- Folder thumbnails, Refresh Folders, the keyword scan and AI tagging can
  be cancelled and restarted. A cancelled task keeps what it finished; the
  rest is done after Restart or when you open the folder again.
- Background tasks take turns instead of all running at once: thumbnails
  after edits, folder thumbnails, Refresh Folders, keyword scan, then AI
  tagging. Thumbnails you are looking at always come first.

## 2.53.7-fix-background-priority — 2026-12-30

### Library

- AI tagging needs far less processing power per photo and uses at most
  one processor core. The tags stay the same.
- AI tagging starts once the folder's thumbnails are ready, so a
  thumbnail is no longer rendered twice.
- Refresh Folders, thumbnails after editing several photos, the keyword
  scan and loading ratings in large folders run at low priority. Refreshed
  thumbnails also wait while you edit, export or move files.
- Background tasks no longer stop completely during long work such as a
  large export: they continue with one photo every 30 seconds.

## 2.53.6-dev-gui-labels — 2026-12-29

### Develop

- Presets, profiles and LUTs preview on the photo once the pointer has
  rested on them for half a second. Moving the pointer across the list no
  longer starts previews.

## 2.53.5-dev-gui-labels — 2026-12-29

### Interface

- Dark and Graphite: panel titles now sit on the panel itself, and each
  panel's content is a lighter box below its title, as in Lightroom
  Classic. Light and Grey keep their colours.
- Comfortable layout: panel titles are smaller, and tool names such as
  Sharpening are smaller and in capitals, as in Compact.
- A little more space between a panel's title and its first control.

## 2.53.4-dev-gui-labels — 2026-12-29

### Develop

- Names that appeared twice now appear once, so the panels are shorter.
  Relight, Fog, Lens Blur, AI Denoise and AI Super Resolution have their
  switch in the heading. Light Flares, Gaussian Blur and Hue are a single
  slider with the tool's name, and one Favorites star.
- Favorites saved for these tools are kept.
- The Crop and AI buttons show a red dot while they change the photo, as
  Masks does: Crop for a crop, rotation, turn or flip, AI for an edit that
  is switched on and has a result.
- Lens Profile no longer repeats Auto and Manual as headings, and
  Distortion in Manual Transform is one slider.

### Other panels

- Export: Watermark has its switch in the heading, and File Naming no
  longer repeats its name above the field. Import does the same.
- LUT Studio: Saturation is one slider without a heading of its own.
- Repeated names are also gone from Tagging, Copy & Paste Settings and
  Find Duplicates.

## 2.53.3-dev-smart-brush — 2026-12-29

### Masks

- Going back over an area without letting go of the brush now builds the
  mask up, as separate strokes do, up to Density. A large soft brush no
  longer leaves pale bands between its passes.
- One pass through an area still covers as much as Flow says. At a high
  Flow a soft brush covers more around its middle than before.
- This applies to every brush in Masks and AI, with the eraser, and to
  Smart Brush. Strokes painted before keep their look. Older versions of
  ThisIsRAW show new strokes a little thinner.

## 2.53.2-dev-smart-brush — 2026-12-29

### Masks

- Painting a mask follows the pointer more closely, and so does the brush
  circle. While you paint, the photo and the red overlay are drawn a
  little softer, as when you drag a mask's shape; they are sharp again
  when you let go.

## 2.53.1-dev-smart-brush — 2026-12-29

### Masks

- Painting is smoother with every brush, most of all with Smart Brush:
  long strokes and masks with many strokes no longer slow it down.

## 2.53.0-dev-smart-brush — 2026-12-29

### Masks

- The mask Brush has a Smart Brush switch. While it is on, a stroke paints
  only areas that look like the photo under the middle of the brush, by
  colour, tone and texture, and stops at their edges. With the eraser it
  removes only such areas.
- You can mix smart and normal strokes in one Brush.
- Tolerance sets how much may differ from the area under the brush. It
  changes all smart strokes of the Brush, also after painting.
- The switch and the last Tolerance are remembered.
- Brushes painted before look the same. Older versions of ThisIsRAW show
  smart strokes as normal ones.

## 2.52.0-dev-library-batch — 2026-12-29

### Library

- Select several folders to see their photos together: Cmd-click (Ctrl on
  Windows and Linux) adds or removes a folder, Shift-click selects a
  range. Back, Forward and the next start return to the same folders.
- Show in Library Folder (before: Go to Folder) in the right-click menu
  opens the photo's own folder with the photo selected. It is now offered
  wherever that folder is not the open one, not only in albums.
- Deleting, moving, copying, renaming and importing photos now go first:
  AI tagging, reading keywords and preparing thumbnails wait and carry on
  by themselves afterwards. They also wait while Develop, an AI mask or an
  export is working.
- Fixed: deleting a photo while it was being indexed could leave a new
  edit file behind for the deleted photo.
- Moving photos or folders and deleting folders no longer freeze the
  window.
- The search field stays usable while photos are indexed. Progress shows
  only in the note at the bottom right, which is now as wide as its text.
- The stacking buttons in the bottom toolbar are one button with a menu,
  like Photo Merge.
- Import: each day can be collapsed. Its ticks stay as they are.

### Duplicates

- Each photo in the Duplicates view has a Keep / Cull button, starting
  from the suggestion. You can keep several photos of a group. Cull marks
  a photo as rejected, Keep clears that; nothing is deleted.
- If Find Duplicates adds keywords for kept or duplicate photos, they
  follow what you choose.

### Masks and retouching

- Every brush shows its size with a clear outline, light and dark, on any
  photo. Clone and Heal show it before a source is picked too.

### Appearance

- The Dark theme separates panels, boxes and controls more clearly, about
  halfway to Graphite.

## 2.51.0-dev-photo-merge — 2026-12-29

### Photo Merge

- Merge to HDR has a Deghost Amount for RAW brackets: None, Low, Medium
  or High, as in Lightroom Classic. It removes the ghosts of people or
  things that moved between the photos.
- Changed: Deghost Amount starts at None, where HDR merges removed ghosts
  every time before. Medium does what earlier versions did. The last
  choice you saved with is remembered.
- Show Deghost Overlay marks in red where ghosts were removed.
- Hold Shift while choosing a merge in a menu, or while pressing its
  shortcut, to merge without the dialog. It uses the options of your last
  saved merge of that kind and shows its progress in a note with a Cancel
  button, so you can keep working.
- A saved HDR no longer depends on the size of the window it was merged
  in.

## 2.50.1-dev-photo-merge — 2026-12-29

### Photo Merge

- Long Exposure leaves out photos it can't align with the others, so they
  no longer blur what stands still. The dialog says how many were left
  out.
- Focus Stack leaves out photos it can't align when their position can't
  be estimated reliably from the others, as in most handheld stacks. In
  steady stacks from a tripod or focus rail they stay in, so no zone of
  sharpness is lost.
- If none of the photos can be aligned with each other, both merges say
  so instead of saving a doubled image.

## 2.50.0-dev-photo-merge — 2026-12-29

### Photo Merge

- New Burst Denoise. Merges 2 to 100 photos shot in a burst into one
  photo with less noise. Handheld frames are aligned, and people or
  things that moved are taken from one frame, without ghosts.
- New Long Exposure. Blends 2 to 100 photos of a burst into one long
  exposure: water, clouds and traffic blur while everything that stands
  still stays sharp, also when shot handheld.
- Smooth Motion, a switch in Long Exposure, fills the time between
  frames so moving things leave continuous trails instead of steps.
- Merges of RAW photos are saved as a DNG that edits like any RAW, and
  merges of JPEG or TIFF photos as a 16-bit TIFF. The files are named
  after the first photo with "-Burst" or "-LongExposure" and placed
  beside it.
- Both are in the Photo Merge entry of the menu bar and the right-click
  menus and behind the Photo Merge button of the bottom toolbar, and can
  be given a shortcut in Settings.

## 2.49.0-dev-photo-merge — 2026-12-29

### Photo Merge

- New Focus Stack. Merges 2 to 100 photos of the same subject, focused
  at different distances, into one photo that is sharp throughout.
  Handheld frames are aligned, and brightness differences between them
  are evened out.
- Method chooses between Detail, which keeps the finest structures, and
  Smooth, which gives softer transitions and less noise. Auto Crop and
  Create Stack work as in the other merges.
- The preview can switch between the result and a depth map, which shows
  which photo each area was taken from.
- Focus stacks of RAW photos are saved as a DNG that edits like any RAW,
  and stacks of JPEG or TIFF photos as a 16-bit TIFF. The file is named
  after the first photo with "-FocusStack" and placed beside it.
- The right-click menus have a Photo Merge entry that holds HDR,
  Panorama and Focus Stack.
- One Photo Merge button in the bottom toolbar replaces the HDR and
  Panorama buttons. It shows if either of them was shown before.
- The Metadata panel lists the photos a merged photo was made from.
  Click a name to go to that photo; names of missing files are grey.

## 2.48.0-dev-photo-merge — 2026-12-28

### Photo Merge

- New HDR merge. Merge to HDR now opens the same dialog as panoramas:
  it starts merging at once, shows a large preview, and offers Auto
  Crop and Create Stack.
- HDR merges of RAW photos are saved as a DNG that edits like any RAW,
  with the full range of the bracket, so highlights and shadows can be
  recovered as from a single RAW. Brackets of JPEG or TIFF photos are
  blended into a 16-bit TIFF. The file is named after the first photo
  with "-HDR" and placed beside it.
- The exposure difference between frames is measured from the photos,
  so brackets with inaccurate EXIF still merge evenly.
- Handheld brackets are aligned, and people or things that moved
  between frames are taken from the middle exposure, without ghosts.
  With a GPU, small movements such as leaves are lined up instead of
  dropped.
- The HDR merge records which photos it was made from, in its sidecar
  and its XMP.

## 2.47.2-dev-photo-merge — 2026-12-28

### Photo Merge

- The panorama preview fills the preview area and is made at your
  screen's resolution, so it stays sharp on large and high-resolution
  screens.
- New "Create Stack" option stacks the panorama on top of the photos it
  was made from. It is remembered for the next merge and starts as
  "Auto-stack created images" is set.
- Saving closes the dialog and selects the new panorama in the grid.

## 2.47.1-dev-photo-merge — 2026-12-28

### Photo Merge

- The panorama dialog fills almost the whole window, like Lightroom
  Classic's Merge Preview: a large preview on the left and the options
  in a column on the right, with the size and any left-out photos
  under the preview.
- Stitching starts as soon as the dialog opens, with the options last
  used; there is no Start step any more.

## 2.47.0-dev-photo-merge — 2026-12-28

### Photo Merge

- New panorama engine. Stitch Panorama now opens a dialog with a live
  preview and the options Projection (Auto, Spherical, Cylindrical,
  Perspective), Boundary Warp, Auto Crop and Exposure Compensation;
  the preview updates as they change, and the options are kept for the
  next panorama.
- Panoramas of RAW photos are saved as a DNG that edits like any RAW,
  with the full range of the originals; panoramas of JPEG or TIFF
  photos are saved as a 16-bit TIFF. The file is named after the first
  photo with "-Pano" and placed beside it.
- With Auto Crop off, the empty corners of a RAW panorama show white,
  as in Lightroom.
- The panorama records which photos it was made from, in its sidecar
  and its XMP.
- Photos that cannot be matched are left out, and the dialog says how
  many.

### RAW decoding

- Floating-point DNGs (such as HDR merges) keep highlights brighter
  than white instead of clipping them; Lightroom's merged DNGs look as
  before.

## 2.46.16-dev-photo-merge — 2026-12-28

### Develop

- Automatic lens correction uses the corrections a DNG stores itself
  (distortion, colour fringing and vignetting, as written by DJI drones
  and many phones) when the lens database has no profile for the
  lens. The Lens panel names the camera as the profile, and the amount
  sliders and switches apply to these corrections too.
- Such DNGs start in automatic lens correction when "Apply Lens
  Profile Automatically" is on, as photos with a known lens do.
  Earlier edits and a lens chosen by hand are unchanged. Thumbnails
  are rebuilt once after the update.

## 2.46.15-dev-photo-merge — 2026-12-28

### RAW decoding

- Lightroom panoramas no longer show smeared streaks in their empty
  corners: the parts Lightroom marks as outside the panorama show
  white, as in Lightroom. Thumbnails are rebuilt once after the update.

## 2.46.14-dev-photo-merge — 2026-12-27

### RAW decoding

- RAW files are read by the newest DngLab decoder, the same one
  RapidRAW uses, which supports more cameras and reads DNG files more
  completely.
- GoPro RAW (`.gpr`) photos open.
- Canon CR3 photos use the white level each file records instead of a
  fixed value, so they render slightly darker (about 0.1 EV) than
  before.
- Library thumbnails and fast previews match the finished render more
  closely; thumbnails are rebuilt once after the update.
- The Linear RAW Processing setting is gone: linear DNGs (such as
  Lightroom HDR and Panorama merges) are always read correctly.

## 2.46.13-fix-sidecar-upstream-small — 2026-12-27

### Develop

- Zooming out of a photo stays clean: the preview averages the pixels
  it shrinks instead of skipping them, so fine detail no longer
  shimmers or looks jagged.
- With Super Resolution on, zooming in now shows the full enlarged
  detail instead of stopping at the photo's original size.
- A new Colour or Luminance mask pick reads the average of a small
  area around the click instead of one pixel, so picks on noisy
  high-ISO photos select what you see. Masks picked before keep
  their selection.
- AI Erase leaves no coloured speckle in the filled area.
- New Radial masks in the AI panel start with a hard edge, so the
  overlay shows exactly the area that gets filled.
- An AI task whose GPU returns broken values now stops with an error
  instead of leaving black holes in the photo, and later AI tasks
  run on the CPU.

### Library

- The Metadata panel remembers which cards (IPTC groups, Rating &
  Labels) you left open.

## 2.46.12-fix-sidecar-upstream-small — 2026-12-27

### Develop

- Automatic lens correction recognises cameras whose name Lensfun
  spaces differently, such as the Fujifilm GFX 100S, GFX 100RF and
  some Olympus bodies, so their lenses are corrected for the right
  sensor size.
- A photo whose camera writes a placeholder instead of a lens name
  (such as "----" or "Unknown") no longer gets an unrelated lens's
  correction; a fixed-lens camera still finds its own lens.

## 2.46.11-fix-sidecar-upstream-small — 2026-12-27

### General

- Typing to filter an open dropdown list now works on macOS too.
- Once a dropdown list is closed (by picking an option, clicking its
  button or elsewhere, or Escape), the next key goes to the app again,
  so shortcuts such as ratings work straight away.

## 2.46.10-fix-sidecar-upstream-small — 2026-12-27

### Develop

- When a mask shape, a Clone or Heal marker, a Relight light or the
  centre marker disappears under the pointer (deleted, deselected or
  its panel closed), the move cursor no longer stays and the photo can
  be dragged again at once.

## 2.46.9-fix-sidecar-upstream-small — 2026-12-27

### Develop

- Delete (Backspace on macOS) no longer removes a mask or an AI edit
  that was selected earlier while another panel is open; it acts on
  masks only in the Masks panel and on AI edits only in the AI panel.
  Escape no longer spends a press clearing such a hidden selection.

## 2.46.8-fix-sidecar-upstream-small — 2026-12-27

### Library

- A damaged RAW file whose metadata cannot be read no longer stops a
  folder's listing or thumbnails; it shows without that metadata.

## 2.46.7-fix-sidecar-upstream-small — 2026-12-27

### Export

- Exports of photos shot above ISO 65535 keep their real ISO instead
  of a wrong, much lower value, written the way EXIF holds such high
  values. The sensitivity type and recommended exposure index are
  kept too.

## 2.46.6-fix-sidecar-upstream-small — 2026-12-26

### Export

- Exporting a large or layered TIFF with all metadata kept no longer
  gives a broken JPEG. Exports keep the photo's metadata but leave out
  data that belongs to the source file (Photoshop layers, its colour
  profile, the camera's maker notes and its old thumbnail), and the
  copied metadata stays within what a JPEG can hold.

## 2.46.5-fix-sidecar-upstream-small — 2026-12-26

### Develop

- The dot on the Masks, Orbit Blend Pad and Zone Editor buttons is now
  red, so a photo these tools change is easier to spot.

## 2.46.4-fix-sidecar-upstream-small — 2026-12-26

### Library

- RAW photos shot in Adobe RGB no longer look washed out in the
  Library before they are edited: the camera's embedded preview is
  converted to sRGB (also for Nikon, which records Adobe RGB only in
  its maker notes). Their thumbnails are made again once.

### Develop

- The Orbit Blend Pad and Zone Editor buttons show a dot when the
  tool changes the photo, like the Masks button.

## 2.46.3-fix-sidecar-upstream-small — 2026-12-26

### Library

- A `.tirdata` file that cannot be read at all now gets the photo's
  edit back from its XMP as soon as the folder is shown, also after a
  restart, not only on the next change you make.
- No copy is kept of an empty `.tirdata` file; it holds nothing to
  keep.

## 2.46.2-fix-sidecar-upstream-small — 2026-12-26

### Library

- A photo's edit is no longer lost when its `.tirdata` file cannot be
  fully read (for example one value written by a newer version, or an
  empty or cut-off file). Everything readable is kept; a file that
  cannot be read at all is treated as missing, so the photo's XMP
  brings its edit back. Before such a file is saved again, a copy is
  kept beside it as `.tirdata.unreadable-<date>`.
- A `.tirdata` file that cannot be opened (no permission, a cloud file
  that is not available) is no longer replaced; the change fails
  instead.

## 2.46.1-dev-brush-presets-relight — 2026-12-26

### Develop

- The Remove Brush overlay can be hidden to see the effect: use the eye
  button beside Remove Brush or press O (Toggle Mask Overlay). It is
  the same switch as the Masks panel's mask overlay.

## 2.46.0-dev-brush-presets-relight — 2026-12-26

### Develop

- Relight has a Remove Brush: paint on the photo to take the relight
  away there, and switch to Restore (or hold Alt/Option) to paint it
  back. It has Size, Feather, Flow and Density like every brush, shows
  a red overlay of what you painted while it is on, and Clear Remove
  Brush removes all its strokes. The strokes follow the photo through
  crop, rotation and flips, and sync through XMP.

## 2.45.0-dev-brush-presets-relight — 2026-12-26

### Develop

- The Masks button in Develop's tool bar shows a small dot when the
  photo has a mask that is switched on, so you can tell at a glance
  that masks change it.

## 2.44.1-dev-brush-presets-relight — 2026-12-26

### Import

- An Import preset keeps the Rename preset shown with it, also when
  the file name only matched a saved Rename preset (such as the last
  one used) and was not picked again.
- Picking a different Rename preset marks the Import preset as
  changed ("*"), so you can update it, even when both Rename presets
  give the same file name.

## 2.44.0-dev-brush-presets-relight — 2026-12-26

### Masks and brushes

- Every brush has Flow and Density, as in Lightroom Classic: the mask
  Brush and the AI panel's Brush, Clone and Heal. Flow sets how much
  each stroke adds, so painting over an area builds it up; Density
  sets the most the strokes build up to (and how much the eraser takes
  away). Both start at 100, which paints as before.
- The Flow mask is gone: a Brush with a low Flow does the same. Flow
  parts in your edits become Brush parts and look exactly as before.

### Library

- Find Duplicates: a preset you change now shows its "*" mark and can
  be updated, also when the dialog opened with that preset's options.

## 2.43.0-dev-top-bar-status — 2026-12-26

### Library

- The Library search is a magnifier until you use it: click it or
  press Ctrl/Cmd+F (Find) to open the field. It stays open while it
  holds a search and closes again when left empty.
- The Library's background work now reports in one bottom-right
  progress pop-up, like every other progress: importing (with Cancel),
  AI model downloads, opening a slow folder, indexing, reading the
  library for a smart album and preparing thumbnails. It appears only
  after about a second, follows the work step by step and closes
  quietly when done; clicked away, it stays away until the work ends.
- A failed import shows its error in a pop-up.
- The Library header no longer shows these status lines, the import
  progress or the thumbnail counter.

## 2.42.1-dev-duplicate-finder — 2026-12-26

### Library

- Find Duplicates always shows the finder's earlier marks, or that
  there are none, with Clear the Finder's Marks (available once there
  is something to clear).
- "Clear them before searching" is remembered, so a search can always
  start from a clean slate.

## 2.42.0-dev-duplicate-finder — 2026-12-26

### Library

- Find Duplicates can mark its result: a keyword on the photos not kept,
  a keyword on the photos to keep (both named in Settings → Tagging,
  "Duplicate" and "Keeper" by default, synced through XMP), and an
  album folder "Duplicates" with the date and time holding an album per
  group. A dry run marks nothing and only shows the result.
- The finder remembers the keywords, albums and rejects it set (Reject
  the Others included). Find Duplicates shows them and clears them on
  request, now or before the next search: only where the finder set
  them, so your own keywords and rejects stay.
- The Find Duplicates dialog is wider, in two columns, so it stays
  shorter; Advanced opens across its full width.

## 2.41.0-dev-duplicate-finder — 2026-12-26

### Library

- Find Duplicates can also find likely duplicates: photos whose
  metadata agrees closely, such as exports, edited copies and resized
  versions. Each such group shows its confidence ("Likely, 78 %"),
  after the groups with the same image data or the same shot.
- Under Advanced, choose the criteria (names, capture time, file size,
  pixel size, location, camera, lens, exposure and more), how much each
  counts (Required, Strong, Medium, Weak), the lowest confidence and
  the tolerances for capture time, location and file size. Name, time,
  size, pixel size or location must match: camera and lens alone never
  make a duplicate.
- A photo joins a likely group only when it matches every photo in it,
  the RAW and JPEG/HEIF of one shot never match each other, and photos
  already in an exact group are not listed again.
- Find Duplicates presets: Likely: Conservative, Balanced and
  Aggressive come built in, and you can save, update, rename, delete,
  export and import your own. A preset keeps every choice but the
  search scope.

## 2.40.1-dev-duplicate-finder — 2026-12-25

### Library

- Find Duplicates' Current Source now compares only the photos of the
  folder or album shown (with Show Subfolders on, its subfolders' too),
  and Selection only the selected photos, so neither reads the whole
  Library any more. Library still compares every photo.

## 2.40.0-dev-duplicate-finder — 2026-12-25

### Library

- Library → Find Duplicates… finds photos with the same image data,
  whatever their metadata, and the same shot saved more than once as
  different files. Search the whole Library, the folder or album shown,
  or the selection.
- Copies in the same stack, and photos with keywords you name, can be
  left out. Virtual copies never count, and the RAW and JPEG/HEIF of
  one shot are never duplicates of each other.
- The result opens as a Duplicates view beside Previous Import: one
  header per group with its reason and the photo it suggests keeping,
  and why. All Library tools work there. It is kept until the next
  search and follows renames, moves and deletions.
- The photo to keep is chosen by rules you order and switch on or off:
  edited, not rejected, RAW, TIFF or PNG over JPEG, resolution, rating,
  color label, file and capture dates, file size, camera RAW or DNG.
- Reject the Others (per group) and Library → Reject Suggested
  Duplicates reject every photo but the one to keep, with Undo.
  Nothing is deleted.
- A search shows its progress and can be cancelled; later searches only
  read new or changed files.

## 2.39.0-dev-iptc-editor — 2026-12-25

### Library

- The metadata filter bar offers Lightroom Classic's IPTC columns:
  Creator, Country, State / Province, City, Location, Copyright Status
  and Job. Names that differ only in capitals or spacing count as one.
- Smart albums can use the same seven fields as rules: is, is not,
  contains or is empty for the text fields (with suggestions from your
  library), is or is not for Copyright Status.

## 2.38.1-dev-iptc-editor — 2026-12-25

### Library

- The Metadata panel's preset menu keeps showing the applied preset
  after switching to another photo and back, and shows a preset on any
  photo that holds all of its fields.

## 2.38.0-dev-iptc-editor — 2026-12-25

### Library

- Metadata presets, as in Lightroom Classic: at the top of the Metadata
  panel's IPTC section, save the shown photo's fields as a preset,
  choosing which groups it keeps (Contact and Copyright at first).
  Picking a preset writes its fields to the photo, or to every selected
  photo in the Library; fields the preset leaves empty keep each
  photo's own. Presets can be updated, renamed, deleted, exported and
  imported like other presets.

### Import

- The Import dialog picks a metadata preset in place of the Author and
  Copyright fields, and Import Presets keep that choice. Author and
  Copyright you had set before become a metadata preset named after
  the author, already picked where you used them.

## 2.37.0-dev-iptc-editor — 2026-12-25

### Library

- The Metadata panel has a new IPTC section with the IPTC Core fields
  Lightroom Classic shows, in five groups: Content (headline, caption,
  subject code, description writer), Contact (creator, job title,
  address, city, state/province, postal code, country, phone, e-mail,
  website), Image (date created, genre, scene code, sublocation, city,
  state/province, country, ISO country code), Status (title, job
  identifier, instructions, credit line, source) and Copyright (status,
  notice, rights usage terms, info URL). It replaces the Author &
  Copyright section.
- The former "Title" field is now **Caption**, where Lightroom and other
  programs read it; **Title** is a separate field.
- With XMP sync on, every field is kept in the photo's XMP, and IPTC
  that Lightroom wrote is read in. A camera's placeholder description
  (such as "OLYMPUS DIGITAL CAMERA") is not written as the caption.
- Caption, address, instructions and usage terms take several lines:
  Shift+Enter starts a new line, Enter saves.

## 2.36.2-fix-library-tweaks — 2026-12-25

### LUT Studio

- The Colour Wheels Balance slider now works as in Lightroom: moving it
  right gives the highlights wheel more of the image, moving it left the
  shadows wheel. Saved projects keep their look; their Balance just
  shows with the opposite sign.

## 2.36.1-fix-library-tweaks — 2026-12-25

### LUT Studio

- In a ThisIsRAW Recipe layer, the Monochrome switch is now at the top
  of the panel.

## 2.36.0-fix-library-tweaks — 2026-12-25

### Library

- Move to Top of Stack works on every selected photo at once: each one
  goes to the top of its own stack. If several selected photos share a
  stack, the active one goes on top.
- Stack by Name and Auto-Stack by Capture Time reopen with the choices
  you last stacked with (top photo, name root, characters, separator,
  time between stacks), also after a restart. Settings → Library → Top
  of New Stacks applies until a dialog has been used.

### Develop

- Opening a photo in Develop shows it centred in the filmstrip. Before,
  it often ended up at the edge or out of view while the thumbnails
  loaded.
- In compact mode, section titles such as Glow and Halation and panel
  titles such as Effects and Curves are 2 px larger, and the grey bars
  behind section titles have a little more room above and below the
  text.
- A preset or copied settings now keep a mask that has nothing painted
  yet, such as a new Brush mask, together with its adjustments.
  Painted strokes are still left out, as before.

### Import

- An Import Preset remembers which saved file name template it uses,
  and loading it shows that template by name. The dialog shows it again
  when you next open it.

## 2.35.4-dev-compact-sliders — 2026-12-25

### Develop

- In compact mode, each slider's name and value now sit on one line
  above the slider, so the slider runs the full width of the panel.

## 2.35.3-dev-develop-left-panel — 2026-12-24

### Develop

- In compact mode, panel titles such as Curves and Color, and section
  titles such as Tone and Presence, are slightly larger, so panels,
  sections and sliders read as a clear hierarchy.

## 2.35.2-dev-develop-left-panel — 2026-12-24

### Develop

- In compact mode, slider rows have a little more space between them.

## 2.35.1-dev-develop-left-panel — 2026-12-24

### Develop

- The Develop switch at the top left now stays highlighted in Develop
  while the right panel is closed.

## 2.35.0-dev-develop-left-panel — 2026-12-24

### Develop

- Snapshots and History are now sections of Develop's left panel, below
  the looks, so the right panel keeps your tool open. The tool bar no
  longer has a History button. H opens or closes the History section.
- History lists the newest step first, as in Lightroom Classic, both in
  the left panel and in the Undo/Redo list. Editing no longer scrolls
  the left panel to the new step.

### LUT Studio

- Add as Layer and Discard now close Match References, so the layers
  and filmstrip come back. The added layer is selected, ready to edit.

## 2.34.0-dev-develop-left-panel — 2026-12-24

### Develop

- Presets, Profiles and LUTs now sit in a panel on the left of the
  photo, as in Lightroom Classic, so you can use them while Adjust,
  Crop or Masks stays open on the right. Each is its own section that
  opens and closes, and you can drag the sections into any order.
  Right-click a section for Focus Mode and Reset Section Order.
- The panel has its own width. F7 and Window → Left Panel show or
  hide it in Develop.
- P opens or closes the Presets section. The Tools menu has Presets,
  Profiles and LUTs; Profiles and LUTs can get their own keys in
  Settings → Keyboard Shortcuts. Clicking the profile name in Basic
  opens Profiles at the current profile.
- The folder tree, pinned folders and albums now show only in the
  Library. Coming back from Develop, the tree keeps its search and
  scroll position.
- While Crop is open, hovering a look no longer previews it. A preset
  that holds a crop or transform closes Crop first, keeping its crop.
- In a narrow portrait window, Looks stays a tab of the right panel.

## 2.33.1-dev-develop-left-panel — 2026-12-24

### Looks

- Clicking the applied preset again now puts back only the settings
  that preset changed. Edits you made after applying it, such as a
  crop, a mask or Exposure (when the preset holds no Exposure), stay.
- A preset stops showing as applied, with its Amount slider, once one
  of its own settings is changed elsewhere, for example with a slider,
  Undo or a history step. Changing other settings keeps it applied.
- Preset, profile and LUT previews now render one at a time, in the
  background, only for open groups and only once the photo is shown.
  A large LUT folder no longer holds up the window, and moving to the
  next photo is no longer slowed by previews.
- Profile previews catch up with your edit when you move the pointer
  back over the profiles.
- Dragging a slider or a mask handle across Looks no longer shows the
  preset, profile or LUT under the pointer on the photo.

## 2.33.0-dev-lightroom-masks — 2026-12-24

### Lightroom

- A Lightroom mask's tone curve now imports as the mask's point curve.
- A mask's Color swatch now imports as the mask's Color Grading global
  wheel. The review marks it as approximate, since the tint may differ
  a little from Lightroom's.
- A mask's Amount also scales its curve and its Color swatch.

## 2.32.0-dev-lightroom-masks — 2026-12-24

### Lightroom

- Lightroom's AI masks now import: Select Subject as a Foreground mask,
  Objects as Subject masks with the box you drew, landscape parts (such
  as Snow) as Text masks named after the part, and Select Sky as a Sky
  mask.
- When Lightroom's own mask is saved beside the photo (its `.acr`
  file), ThisIsRAW uses exactly that area. Otherwise ThisIsRAW's AI
  makes the mask while importing, and the review says so, since its
  area may differ a little from Lightroom's.
- Imported AI masks are ordinary ThisIsRAW AI masks: an Object keeps
  its box and a landscape part its words, as if you had made them.
- Masks with People parts still come in hidden with a warning.

## 2.31.0-dev-lightroom-masks — 2026-12-24

### Lightroom

- Lightroom's Luminance Range masks now import as Luminance masks, with
  their range, both fades, inversion, and add or subtract.
- Masks with a Color Range or Depth Range part, or with a range limit
  saved by Lightroom versions before its Masking panel, come in hidden
  with a warning.

## 2.30.0-dev-lightroom-masks — 2026-12-24

### Lightroom

- Import Lightroom Edits now brings Lightroom's masks. Radial and linear
  gradients come in as ThisIsRAW masks, with their add and subtract
  parts, inversion and opacity. Each mask's local sliders (Exposure,
  Contrast, Highlights, Shadows, Whites, Blacks, Texture, Clarity,
  Dehaze, Temperature, Tint, Saturation, Sharpness, Noise) are
  converted and scaled by the mask's Amount.
- Masks that use a part ThisIsRAW cannot import yet (brush strokes,
  range masks, AI masks) come in hidden, with a warning that names the
  missing part, so they don't change the photo until you check them.
- Importing a photo's Lightroom edit again replaces only the masks that
  came from Lightroom. Masks you made yourself stay, and an unchanged
  edit proposes no mask changes.
- Each imported, replaced or removed mask is listed in the review.

## 2.29.1-dev-lightroom-import — 2026-12-24

### Develop

- B&W Mix now lightens bright colours as much as dark ones. Before, a
  lift on a bright, strongly coloured area (a red flower, a purple
  dress) stopped well short of its setting because the colour ran into
  white; Reds +100 on a bright red gave about half a stop instead of
  3½. Darkening and photos with all sliders at 0 look exactly as before.
- The B&W Mix pipette now weighs pale colours the way the sliders treat
  them, so dragging on pale skin or a pale sky moves the bands that
  actually change there.

### Lightroom

- Imported Lightroom B&W Mix values now allow for how much of a slider
  ThisIsRAW's reds, yellows and other colours take at their own hue, so
  imported reds and yellows come out as light or dark as in Lightroom.

## 2.29.0-dev-lightroom-import — 2026-12-23

### Develop

- B&W Mix now has its full strength, set from measurements against
  Lightroom Classic. The steps are even: −100 takes a strong colour
  6 stops darker, nearly black (the look of a deep red filter on a blue
  sky), and +100 makes it 3½ stops lighter. Before, a full slider moved
  a colour only 2 stops either way, so a mix made in 2.28 now looks
  stronger.
- Pale colours now take less of the change by hue: pale skin tones are
  spared most, so darkening Reds or Oranges no longer makes skin blotchy,
  while a pale, hazy sky still responds to Blues and Aquas.

### Lightroom

- Lightroom's B&W Mix is now converted rather than copied value for
  value, so an imported black-and-white photo comes out about as light
  or dark as in Lightroom for each colour.
- Black-and-white imports also match Lightroom's plain conversion, which
  renders blues lighter, by adding a small Blues lift to B&W Mix.
- Black-and-white imports no longer bring in the Color Mixer's HSL
  settings, which Lightroom ignores in black and white; the import notes
  say so when the edit has any.

## 2.28.2-dev-lightroom-import — 2026-12-23

### Lightroom

- Import Lightroom Edits now warns when a Lightroom edit was made in
  Process Version 2010 or 2003. The warning lists the settings from
  that older process that the edit uses and that were not imported,
  such as Exposure, Blacks, Fill Light, Recovery or Tone Curve, and
  suggests updating the photo to the current process version in
  Lightroom and importing again. Before, those settings were skipped
  without a note.

## 2.28.1-dev-lightroom-import — 2026-12-23

### Lightroom

- Lightroom presets saved with a black-and-white profile such as Adobe
  Monochrome or B&W 01–17 now turn the photo Black & White. Lightroom
  saves such a preset with only the profile's name, so the photo used to
  stay in colour.
- For such presets, the import note now says that the profile's tone
  curve and settings were not imported, since the preset holds only its
  name.

## 2.28.0-dev-lightroom-import — 2026-12-23

### Lightroom

- Import Lightroom Edits and Lightroom presets now bring Lightroom's
  B&W Mix into ThisIsRAW's B&W Mix, so a black-and-white Lightroom edit
  opens in Black & White with its mix. A preset that holds only a B&W
  Mix sets just the mix. When a black-and-white profile has its own
  mix, your own values win. Lightroom does not save the mix of a colour
  photo in its XMP file, so colour edits bring none.

## 2.27.0-dev-lightroom-import — 2026-12-23

### Develop

- New B&W Mix: while a photo is in Black & White, the Color Mixer gets a
  third mode, B&W Mix, with eight sliders that set how light each color
  turns, as Lightroom's B&W panel does. Lower Blues to darken a sky
  while the clouds stay white, or raise Oranges to brighten skin. Grey
  areas never change, and its pipette lets you drag on the photo to
  lighten or darken the colors under the cursor.
- B&W Mix is kept when Black & White is turned off and on again, and it
  goes with presets, copy and paste, sync and custom profiles. Existing
  Black & White edits look exactly as before.
- The strength of B&W Mix is provisional: it will be matched to
  Lightroom Classic in a later update, which may change how strongly a
  slider acts.

## 2.26.0-dev-lightroom-import — 2026-12-23

### Lightroom

- Import Lightroom Edits now brings in lens corrections: when the
  Lightroom edit uses its lens profile, ThisIsRAW's automatic lens
  profile is turned on with Lightroom's Distortion and Vignetting
  amounts, and Remove Chromatic Aberration turns on ThisIsRAW's color
  fringe correction. A lens profile left off in Lightroom leaves
  ThisIsRAW's lens settings as they are. Lightroom presets still take no
  lens settings.
- The note that crop and Transform were not imported now appears only
  when the Lightroom edit actually crops, straightens or transforms the
  photo.

## 2.25.2-dev-lightroom-import — 2026-12-23

### Develop

- Raising the new Dehaze now judges the haze on the picture as you see
  it, after Exposure, the tone sliders and the tone mapper. Bright,
  hazy areas clear as strongly as in Lightroom Classic, and edits with
  strong Exposure or Highlights no longer turn far too dark.

## 2.25.1-dev-lightroom-import — 2026-12-23

### Develop

- Raising the new Dehaze now keeps fine texture and darkens midtones
  much less, closer to Lightroom Classic: it now acts on the finished
  picture.

## 2.25.0-dev-lightroom-import — 2026-12-22

### Develop

- A new Dehaze that acts like Lightroom Classic's, also on clear photos:
  raising it removes the haze veil, darkening bright, flat areas most
  and adding detail and color; lowering it softens detail and adds a
  light mist. New edits use it, and so does every edit without Dehaze
  the first time you move the slider. Edits that already use Dehaze
  keep the previous one and look as before; the Dehaze tool marks them,
  and **Use Updated Dehaze** (there, in the thumbnail menu and in the
  menu bar) moves them to the new one.
- Auto Adjust sets half its earlier Dehaze on edits with the new
  Dehaze, which is stronger per step.

### Lightroom

- Dehaze from Lightroom edits and presets now uses the new Dehaze, so
  it looks much closer to Lightroom.

## 2.24.0-dev-lightroom-import — 2026-12-22

### Lightroom

- Clarity, Texture and HSL Luminance from Lightroom edits and presets
  now import at strengths measured against Lightroom Classic, so they
  look closer to Lightroom. Before, they were copied one to one.
  Lowering Clarity is about twice as strong in Lightroom, raising
  Texture about half as strong, and most colors' Luminance is gentler.
  Vibrance, Saturation and HSL Hue and Saturation stay one to one,
  which matched Lightroom best on real photos.

## 2.23.0-dev-lightroom-import — 2026-12-21

### Lightroom

- Lightroom edits and presets that use a profile such as Adobe Color,
  Adobe Landscape, Adobe Vivid, Adobe Monochrome or B&W 03 now bring in
  the profile's tone curve and its own settings (for example B&W 03's
  extra Contrast and Clarity), added to yours as Lightroom does. The
  profile's colors still cannot be copied.
- Tone curves from Lightroom now have the same shape as in Lightroom.
  Before, ThisIsRAW drew its own curve through Lightroom's points,
  which could differ by more than 10 levels on uneven curves; curves
  with more than 16 points now import too.
- The region curve from Lightroom (Shadows, Darks, Lights, Highlights)
  is now imported, combined into the tone curve.

## 2.22.1-dev-lightroom-import — 2026-12-21

### Lightroom

- Sharpening and Color Noise Reduction from Lightroom raw edits and
  presets now count from Lightroom's own defaults (Sharpening 40, Color
  Noise Reduction 25). An untouched raw edit no longer brings extra
  sharpening and noise reduction into ThisIsRAW, and a raised value
  adds only what you added in Lightroom. JPEG and TIFF edits are
  unchanged, since Lightroom starts them at 0.
- Vignette Midpoint, Feather and Roundness and grain Size and Roughness
  are no longer imported when the vignette or grain Amount is 0.

## 2.22.0-dev-lightroom-import — 2026-12-20

### Lightroom

- Highlights, Whites and Blacks from Lightroom edits and presets now
  import at strengths measured against Lightroom Classic, so they look
  much closer to Lightroom. Before, they were copied one to one, which
  made them stronger than in Lightroom: Highlights −100, for example,
  now becomes −40. Shadows and Contrast already matched and are
  unchanged.

## 2.21.0-dev-lightroom-import — 2026-12-20

### Lightroom

- Lightroom presets now import with the same translation as Import
  Lightroom Edits, so a preset and an imported edit with the same
  settings look alike. For presets this changes Exposure (now the same
  number of stops), Shadows and HSL Hue, which were scaled differently
  before; presets also gain Color Calibration, black-and-white profiles
  and settings written in Lightroom's longer XMP form.
- Import Lightroom Edits now brings over Color Grading and manual
  Chromatic Aberration, as preset import already did.
- A preset's name is now always its own, never the name of the profile
  it uses.

## 2.20.0-dev-label-sets — 2026-12-20

### Library

- New Library → Map Labels… lists every custom label text in the
  library with its photo count. Give a text one of the five colors, or
  keep it as a custom label. Labels whose name matched a different color
  in two label sets are listed too: confirm the color picked or choose
  another. Applying changes the labels and their XMP, as setting a label
  by hand does.
- After you switch or rename a label set, Edit Label Sets… shows how
  many photos have XMP labels written under another name. Update XMP
  Labels rewrites just those. Virtual copies and JPEGs that share their
  RAW's XMP are left alone.
- When you open a folder whose photos were labelled with another label
  set, ThisIsRAW offers to switch to it: Switch, Not Now (asks again
  next time), or Don't Ask Again for This Set. If some labels matched
  two colors, Review in Map Labels… opens the list.
- Custom labels saved in lowercase by older versions get their original
  capitals back from the photo's XMP.
- Smart album Label rules show each color with its own name; hover a
  color to see its name in the active label set.

### Keyboard

- Settings → Keyboard has Lightroom Classic Label Keys: keys 6 to 9 set
  Red, Yellow, Green and Blue in place of Shift+1 to Shift+4. The default
  keys are unchanged.

### Notes

- The library index is read once more after this update, so keywords,
  smart albums and label counts may take a moment to fill in.

## 2.19.0-dev-label-sets — 2026-12-20

### Library

- Pick the color label set from Metadata → Color Label Set: one click
  switches sets, and Edit Label Sets… opens the dialog. The switcher in
  the Library header is gone.
- The Quick Filter and Select By have a white Custom chip that finds
  every photo with a custom label.
- The Label column of the metadata filter bar lists the colors with the
  active set's names, then Custom, then each custom label's text, then
  No Label. Saved filters keep working when you rename or switch sets.
- Smart albums can pick Custom in the Label rule, and a new Custom
  Label Text rule finds custom labels that contain or match a text.
  Color labels are left out of it, so switching sets never changes what
  a smart album shows.
- Filter chips above the grid show labels with the active set's names.

## 2.18.2-dev-label-sets — 2026-12-20

### Library

- The label set switcher in the Library header now shows a small
  "Labels" tag before the set's name instead of colored dots.

## 2.18.1-dev-label-sets — 2026-12-20

### Library

- The label set switcher in the Library header shows the five label
  colors before the set's name, so it is easy to tell apart from the
  saved filters beside it.
- Closing Label Sets with changed names that are not saved to the set
  now asks first: keep editing to update the set or save it as a new
  one, or discard the changes. Before, the changes were dropped without
  a word.

## 2.18.0-dev-label-sets — 2026-12-20

### Library

- Color label sets: name the five color labels your way. Pick a set in
  the new switcher in the Library header, or open Metadata → Label
  Sets… to create, edit, rename, delete, export and import sets.
  Default, Review Status (Lightroom Classic) and Bridge Default are
  built in.
- Switching sets never changes a photo's label: every photo keeps its
  color, and only the names shown and the name written to the XMP
  change. Lightroom Classic changes the labels when you switch sets;
  ThisIsRAW does not.
- Labels show the set's names in tooltips, menus, the Metadata panel,
  the bottom toolbar, the culling view and the list view.
- Labels written by Lightroom Classic's Review Status set or by Bridge
  now read as their colors instead of white custom labels.
- A label that matches no color is kept exactly as written and shows as
  a white chip with its text.
- ThisIsRAW also saves the color itself in the XMP, so a label keeps its
  color even if another app renames it.

## 2.17.0-dev-noise-reduction — 2026-12-19

### Develop

- Noise Reduction is rebuilt on a new engine. It first measures the
  noise in each photo, then removes luminance noise in several passes
  at different scales and colour noise with an edge-aware filter. Fine
  detail is kept, and the blotchy patches and halos of the old filter
  are gone. It works the same in the preview, in exports and inside
  masks.
- Existing edits with Noise Reduction use the new engine, so the same
  slider value now cleans noticeably more.
- If Noise Reduction cannot run on a photo, the editor shows the photo
  without it and a warning, and exporting that photo fails instead of
  quietly saving it without noise reduction.
- Lens Blur no longer makes Noise Reduction too weak: the noise is
  measured on the photo before the blur.
- Sharpening now also brings out fine texture away from strong edges,
  so higher values keep adding punch up to 100. The Alt/Option map of
  Sharpening Threshold shows this texture too.
- Fixed a magenta or purple tint and lifted blacks in the deep shadows
  of some RAW files (for example Canon CR3 at high ISO).
- Because of this fix, AI Denoise and Super Resolution are worked out
  once more for RAW photos that use them, so the first time such a
  photo is opened or exported after this update takes longer.
- Previews and thumbnails now average pixels the standard way when
  shrinking the photo, so their deep shadows match the full-size image
  instead of looking slightly brighter in noisy areas.

## 2.16.1-dev-stack-frame — 2026-12-19

### Library

- In an opened stack, only the top photo keeps the light frame; the
  other photos are framed by the stack's shading. Closed stacks keep
  the frame.

## 2.16.0-dev-stack-frame — 2026-12-19

### Library

- Stacked photos now stand out in the grid and the filmstrip: each one
  is drawn a little smaller inside a light frame, in closed and opened
  stacks alike. Opened stacks keep the shading that joins their photos;
  the thin outline on the top photo is gone, as the frame replaces it.

## 2.15.0-dev-thumbnail-prefetch — 2026-12-19

### Library

- When a folder opens, its missing thumbnails are now made in the
  background, top to bottom in grid order, so scrolling shows them at
  once. The Library header shows "Preparing thumbnails n/m" while this
  runs. Thumbnails on screen still come first, and Develop, exports and
  AI masks stay smooth: the background work pauses while they run.
  Switching folders stops the previous folder's work.
- New setting "Prepare All Thumbnails When a Folder Opens" (Settings →
  Library, on by default).
- An edited RAW photo whose thumbnail is still being made now shows the
  camera's own preview first, marked with a small hourglass, until the
  edited thumbnail is ready.

## 2.14.1-dev-thumbnail-prefetch — 2026-12-19

### Library

- Changing Thumbnail Resolution now makes thumbnails at the new size.
- Changing a setting that affects thumbnails (for example Always Decode
  RAW Thumbnails, the default tone mapper, RAW decoding or hot pixel
  removal) now updates the thumbnails already shown, also in folders
  opened before the change.
- Refresh Thumbnails now makes every thumbnail of the folder again, even
  when nothing about the photo changed, and shows the new ones at once.
- After Clear Thumbnail Cache, thumbnails come back without restarting
  the app.
- Thumbnails rendered again (after AI Denoise or Super Resolution, a
  preset or an automatic adjustment) now always show the new image.
- All thumbnails are made once more after this update, as you browse.

## 2.14.0-dev-stack-tweaks — 2026-12-19

### Bottom toolbar

- New setting "Toolbar per View and Tool" (Settings → Interface → Bottom
  Toolbar, off by default): Library, Cull, Develop, Crop, Masks and
  Compare each keep their own toolbar, which switches as you move
  between them. Customize Toolbar then shows and changes only the layout
  you are in, and offers "Use This Layout Everywhere" and "Reset This
  Layout". Your current Library and Develop toolbars stay as they are
  when you turn it on; Keep RAW Only and Keep JPEG/HEIF Only are then
  shown in Library and Cull unless you had turned them off.
- New setting "Hide unavailable buttons": buttons that cannot act on the
  current selection are hidden instead of greyed out.
- Stack by Name is now in the toolbar's stack buttons.
- The image count can now be hidden in Customize Toolbar.
- Denoise is no longer in the toolbar; it stays in the Photo menu and the
  right-click menus.

## 2.13.0-dev-stack-tweaks — 2026-12-19

### Library

- "Top of stack" can now put a JPEG, HEIF or TIFF file on top, as well as
  the RAW file, in Stack by Name, Auto-Stack by Capture Time and the
  "Top of New Stacks" setting. A stack without such a file keeps the
  current order.
- Stack by Name can now cut the name at the first, second, third or a
  later -, _ or space: choose "Up to a -, _ or space" and set which one.
  For IMG_1234-Edit_v2, the second gives IMG_1234.

## 2.12.0-dev-pair-culling — 2026-12-18

### Library

- Culling RAW+JPEG and RAW+HEIF pairs is now one pass: a pick, reject,
  rating or colour label set on a collapsed pair (a RAW+JPEG/HEIF group,
  or a stack whose files all share one name) reaches both files. Other
  stacks, such as bursts, still change only their top photo. Turn this
  off with "Collapsed pair acts on both files" in Settings → Library.
- New **Keep RAW Only** and **Keep JPEG/HEIF Only** commands (Photo →
  Flag, the thumbnail right-click menu, and optional buttons in the
  bottom toolbar via Customize toolbar; assign keys in Keyboard
  Shortcuts). They reject the other file of every pair in the selection,
  also in stacks of several pairs, and move the kept file to the top of
  its stack. Running the same command again restores both files. A
  message offers Undo.
- The pair badge on a thumbnail strikes through the file that is set to
  go.
- Delete Rejected now says how many whole pairs, JPEG/HEIF-only files,
  RAW-only files and other files it will delete.
- Deleting a RAW whose JPEG or HEIF stays now also removes the RAW's XMP,
  so the kept file no longer picks up the RAW's edit, rating or stack.

## 2.11.0-dev-camera-import — 2026-12-18

- On Linux, a camera connected over USB can now be imported from when
  the desktop shows it in the file manager (GNOME, Cinnamon, Xfce): it
  is listed in the Import dialog by its name, opens Import when
  connected (unless turned off), and its photos are always copied,
  with nothing on the camera changed. A camera with two card slots is
  listed once per card.
- Every imported photo is now written under a hidden name and gets its
  name only once it is complete, also from memory cards and folders, so
  a card or camera removed during an import leaves no partial photos
  behind.

## 2.10.0-dev-camera-import — 2026-12-18

- Previous Import, as in Lightroom Classic: the photos of your last
  import are listed at the top of the Albums list (from the first
  import with this version on). When an import
  starts, the Library switches to it and shows each photo as it
  arrives; an open photo in Develop stays open. Each import replaces
  the list, a cancelled import keeps the photos it imported, and the
  list stays after a restart and follows renamed, moved and deleted
  photos.
- In the Import dialog, Shift-click ticks or unticks every photo from
  the one clicked before to the one clicked now, also across days.

## 2.9.0-dev-camera-import — 2026-12-18

- Import can leave out photos you already have: turn on "Don't import
  suspected duplicates" in the Import dialog. A photo counts as a
  suspected duplicate when a photo in the Library has the same original
  file name (also after a rename on import), the same capture time and
  the same file size, as in Lightroom Classic. Those photos are marked
  "In Library" and cannot be ticked; the dialog says how many there are.
- Photos on a camera connected over USB are checked from the camera's
  list of photos, without copying them first.
- The switch is off at first, is remembered for the next import and is
  saved in Import Presets. Presets saved earlier leave it as it is.
- After this update, the Library reads all its folders once again in
  the background, which also lets the duplicate check recognise photos
  renamed on import. Smart albums and the Keyword List fill up again
  while it runs.

## 2.8.1-dev-camera-import — 2026-12-18

- Importing from a camera connected over USB is much faster: previews
  no longer keep loading from the camera after the Import dialog
  closes, and none are made while the import runs.
- Previews of HEIF photos on a camera appear faster when the same shot
  was also taken as RAW: the RAW's preview is shown for both.
- Cancel now stops an import from a camera right away instead of
  finishing the photo being copied first; that photo is not kept.

## 2.8.0-dev-camera-import — 2026-12-18

- Photos on a camera connected over USB (macOS) can now be imported,
  with the same naming, date folders, name clash choice, keywords,
  author and copyright as photos from a memory card. Photos are always
  copied and nothing on the camera is changed.
- Each photo is copied under a hidden name and gets its final name only
  once it is complete, so an unplugged camera or a cancelled import
  leaves no partial photos behind. Imported photos keep the camera's
  file date.
- When the file name uses details from the photo (such as camera, lens
  or ISO), they are filled in as for a photo from a memory card.
- The "Open Import for new cards" setting now says that connecting a
  camera opens Import too.

## 2.7.3-dev-camera-import — 2026-12-18

- Portrait RAW photos on a camera connected over USB are now shown
  upright in Import: ThisIsRAW reads the orientation from the start of
  the photo, as it does for photos on a drive.

## 2.7.2-dev-camera-import — 2026-12-18

- Portrait photos on a camera connected over USB are now shown upright
  in Import: the photo's orientation is read from the camera.
- HEIF photos on such a camera now show a preview: the camera sends
  none, so ThisIsRAW reads the photo and makes one.

## 2.7.1-dev-camera-import — 2026-12-18

- Previews of HEIF photos on a camera connected over USB now show
  instead of an empty tile, and portrait photos are shown upright.
- iPhones and iPads are no longer listed as cameras in Import and no
  longer open it when connected.

## 2.7.0-dev-camera-import — 2026-12-18

- On macOS, a camera connected over USB that does not show up as a drive
  (such as the Fujifilm X-M5) now appears in Import as a source, with a
  camera icon. Connecting it opens Import by itself, like a memory card.
  Its photos are listed by capture time with previews from the camera.
- Photos on a camera are always copied: Move is not available for a
  camera, and nothing on it is changed.
- Importing the photos from such a camera comes in the next version;
  for now Import reports that it is not available yet.

## 2.6.3-fix-upstream-batch-2 — 2026-12-18

- Keywords added by AI tagging now look different from your own
  keywords everywhere they are listed: they show a small sparkle, are
  slightly dimmed and say "AI keyword" when you hover over them.
- Colour labels written by Lightroom Classic in another language (for
  example "Rot" or "Lila") now show as their colour and match the colour
  filters. Label text that is not a colour, such as "To Print", is kept
  exactly as written instead of being changed to "To print".
- Back and Forward in the Library return to where you had scrolled the
  grid, and the folder tree scrolls to the folder or album shown, also
  after clearing the folder search.
- Leaving Develop by opening another folder now resets the zoom, so the
  next photo opens fitted. A fitted photo stays centred when the window
  changes size.
- Unticking AI Denoise or Super Resolution now stops its running job at
  once, also when Paste, a preset or Auto Sync turns it off. Hiding the
  section with its eye does not stop it.
- Culling many large photos no longer fills the memory: at most two full
  previews are made at a time, and the analysis uses fewer threads on
  computers with less memory.
- With subfolders shown, a subfolder that cannot be read is left out
  with a warning naming it. A folder that cannot be read all the way
  now shows an error instead of an incomplete list of photos.
- Folders marked as caches (with a `CACHEDIR.TAG` file, such as build
  output) are skipped in the folder tree, counts and listings.
- Going Home while a folder is still loading no longer opens that folder
  afterwards.
- Exporting one photo to a name without a file extension adds the
  extension of the chosen format instead of failing; a name ending in
  another format's extension (such as `.png` or `.cube`) is saved in that
  format.
- A GPU error during a render no longer leaves the preview broken until
  ThisIsRAW is restarted: that render fails with a message and the next
  one works again.

## 2.6.2-fix-data-loss — 2026-12-17

- Deleting photos or a folder never deletes them for good without
  asking. When they cannot go to the Trash (for example on a network
  drive), ThisIsRAW now asks whether to delete them for good or keep
  them. On Windows, only files on local fixed drives go to the Recycle
  Bin; others are asked about instead of being deleted silently. The
  delete dialogs now say that photos go to the Trash.
- A settings file that cannot be read no longer resets every setting.
  A single setting ThisIsRAW cannot read falls back to its default on
  its own; a damaged file is kept as `settings.json.broken` before the
  defaults are used.
- Presets that cannot be loaded are no longer replaced by an empty list
  on the next save: ThisIsRAW shows an error and leaves the presets file
  untouched.
- Downloads of AI models no longer hang on a stalled server; they fail
  after a timeout and can be tried again.
- Cancelling an export now also stops AI Denoise and Super Resolution
  that were running for it, instead of waiting for them to finish.
- RAW exports no longer write the lens's focal length as the 35 mm
  equivalent. Photos already in the Library drop this wrong value too,
  so their next export is correct.
- Generative Replace uploads the photo again after it changed, instead
  of working on an older upload.

## 2.6.1-fix-pink-dng — 2026-12-17

- The small file type badge on Library thumbnails and in the list shows
  DNG for DNG files instead of RAW.

## 2.6.0-fix-pink-dng — 2026-12-17

- DNG is now a file type of its own in every Library filter, as in
  Lightroom Classic: the Quick Filter has a DNG button beside RAW, and
  Select by, the metadata bar's File Type column, smart album rules and
  filter presets all tell DNG and RAW apart. RAW now means camera RAW
  files only, so existing RAW filters, presets and smart albums no
  longer include DNG files; add DNG to them where you want both.

## 2.5.2-fix-pink-dng — 2026-12-17

- Panoramas merged in Lightroom Classic no longer open pink and far too
  bright: ThisIsRAW now applies the tone curve Lightroom stores in these
  DNG files for each colour channel.
- HDR photos merged in Lightroom Classic now open as real RAWs. Before,
  they could not be decoded and ThisIsRAW showed their embedded JPEG
  preview instead.

## 2.5.1-dev-size-filter — 2026-12-17

- The folder path at the top of the Library is no longer cut short while
  filters are active: it shows in full when there is room, and the
  filter chips take the space left. Hover over a path that still does
  not fit to read it whole.

## 2.5.0-dev-size-filter — 2026-12-17

- The Library's metadata filter bar has two new columns, Megapixels and
  Dimensions, to find photos by their size. Megapixels lists ranges in
  10 MP steps (0–10, 10–20 … 100+ MP); Dimensions lists the long edge in
  1000 px steps (0–1000 … 10000+ px), so a portrait and a landscape
  photo of the same size share a row. Both use the photo's original size,
  before any crop. Pick a range or Shift-click several, as in the other
  columns.
- Smart albums have matching Megapixels and Dimensions rules: "is" picks
  the same ranges; "at least", "at most" and "in range" take exact
  values, e.g. Megapixels at least 24.

## 2.4.2-dev-ui-tweaks — 2026-12-17

- LUT Studio: the R, G and B curves are tinted behind the graph like
  Develop's curves: the channel's colour above the diagonal and its
  opposite below, so you see at a glance which way a point pushes.

## 2.4.1-dev-ui-tweaks — 2026-12-17

- LUT Studio: right-clicking a curve opens its reset menu without
  adding a point. Only the main mouse button adds or drags points.

## 2.4.0-dev-ui-tweaks — 2026-12-17

- The Library's Quick Filter can show only photos in a stack: the new
  stack button beside EDIT and ORIG. Filter presets keep it, and smart
  albums have a matching "In a Stack" rule.
- The Import window has a clearer layout that matches the rest of the
  app: a title bar, the photos on the Library's grid background, the
  settings in headed sections beside them (Import Preset, Destination
  with Copy or Move, File Naming, Metadata), and the example file name
  with Start Import in a bar at the bottom. Copy and Move are easier to
  tell apart.
- LUT Studio: each section has a reset button while it is changed.
  Right-click a curve to reset it, or all four curves.
- LUT Studio: the curve's end points show an up-and-down cursor, since
  they move only up and down.
- LUT Studio: the Color Bands and Calibration sliders show their colors,
  as in Develop. Calibration picks its primary with Develop's red, green
  and blue swatches.

## 2.3.3-dev-sync-tweak — 2026-12-16

- Notes at the bottom right now have a subtle orange background with an
  orange frame, spinner and bar, the same in every theme.

## 2.3.2-dev-sync-tweak — 2026-12-16

- Every note that pops up at the bottom right now stands out clearly
  from the panels behind it, whatever it reports: a lighter background
  with its frame, spinner and timer bar in the accent color, the same
  for all of them.

## 2.3.1-dev-sync-tweak — 2026-12-16

- Finish in the background now counts and processes the photo open in
  Develop too: with three photos selected, its progress reads "of 3".
  The open photo comes first, and Cancel also stops its run.
- Finish in the background's note has a clearer Cancel button.

## 2.3.0-dev-sync-tweak — 2026-12-16

- New setting, Settings → AI → Finish in the background: when Auto Sync,
  Paste, a preset or the photo menu turns on AI Denoise or Super
  Resolution for photos that are not open, they are processed right
  away, one at a time, with progress and a Cancel button, as in
  Lightroom Classic. Their thumbnails update as each one finishes.
  The setting is off by default; then each photo is processed when it
  is opened, as before.
- The sizes of the AI Denoise and Super Resolution caches can now be set
  in Settings → Storage.
- Opening a photo whose Lens Blur, Fog, Relight or Motion Blur depth was
  turned on elsewhere, e.g. by Auto Sync or a paste, now makes its depth
  map by itself, without clicking Generate.

## 2.2.1-fix-selected-images — 2026-12-16

- Selected photos in the grid and the filmstrip now stand out clearly,
  also inside an expanded stack: their shading sits midway between the
  stack shading and the active photo's bright frame, in every theme.

## 2.2.0-fix-sidecars — 2026-12-15

- Edits, ratings, labels, flags and keywords no longer get lost when
  several changes reach the same photo at once, e.g. Auto Sync or a
  paste while you edit, rating during an edit, or AI keywords arriving
  in the background.
- A RAW and the JPEG of the same name no longer overwrite each other in
  their shared XMP file: it now carries only the RAW's rating, label,
  edit and stack, and the JPEG keeps its own in ThisIsRAW. Shared XMPs
  written before are corrected once in the background at the first
  launch with XMP sync on; one changed since in another program is
  left as it is.
- Read XMP from Folder no longer gives the JPEG of such a pair the RAW's
  rating or edit.
- Renaming only the JPEG of a pair leaves the XMP with the RAW; renaming
  the RAW takes the XMP along.
- Opening a folder no longer replaces ratings, labels or keywords with
  older values from an XMP file. A photo seen for the first time still
  takes its XMP, and Read XMP from Folder brings in changes made in
  other programs.

## 2.1.1-dev-lo-filename — 2026-12-15

- Stacks of a RAW and its JPEG keep the photo you put on top after the
  app restarts; before, some of them came back with the JPEG on top.

## 2.1.0-dev-lo-filename — 2026-12-15

- Lights Out can show the photo's file name, with its extension, quietly
  under the photo in Develop. Turn it on in Settings → Interface →
  Lights Out file name. Its tone follows the screen color, it fades with
  the photo when you step to the next one, and it is left out when there
  is no room under the photo.

## 2.0.5-fix-thumb-numbers — 2026-12-15

- In the filmstrip a photo's number is no longer covered by its stack
  mark: the number now sits right of the stack icon or count.

## 2.0.4-fix-active-image — 2026-12-15

- The active photo's frame in the filmstrip is twice as wide, so it
  reads as a clear border around the photo.

## 2.0.3-fix-active-image — 2026-12-15

- In the filmstrip every photo but the active one is slightly dimmed, so
  the active photo stands out even when it is very bright.

## 2.0.2-fix-active-image — 2026-12-15

- The active photo stands out more in the filmstrip and the Library grid:
  its frame is brighter (darker in the Light theme), with a thin dark
  edge around the photo.

## 2.0.1-fix-lint — 2026-12-15

- Fixes the Linux and Windows builds, which failed the code check after
  LUT Studio's quit guard was added. No change in how the app works.

## 2.0.0-dev-lutstudio — 2026-12-15

ThisIsRAW 2.0: LUT Studio and the new interface.

### LUT Studio

- Switching to LUT Studio no longer adds the selected photos or the
  photo open in Develop to the open project. Add photos on purpose with
  the new **Add to LUT Studio** in the photo's right-click menu (Library
  and Develop) or with Add Photos…. Edit in LUT Studio no longer adds
  the selected photos either.
- New Project is now also a button at the top of the left panel; a new
  project starts empty.
- The + Grade, + ThisIsRAW recipe, + Point edits and + Base cube… buttons
  are always under the layers, after a divider, and stay in view however
  many layers there are.

## 1.194.0-dev-lutstudio — 2026-12-15

### LUT Studio

- The preview now shows the steps ThisIsRAW applies after the LUT: Black
  & White, the Zone Editor (the photo's and a custom profile's), grain
  and mask blend modes. A Black & White photo stays Black & White while
  you build a look for it, and every change stays live. Grain is drawn
  at the preview's size, so its pattern is a close likeness rather than
  the exported photo's grain pixel for pixel. The note that said these
  steps were not shown is gone.
- Add Photos… has moved to the bar above the preview, next to a new
  Export LUT… button that does the same as File → Export LUT….

## 1.193.1-dev-lutstudio — 2026-12-15

### LUT Studio

- Export LUT now also suggests the name and group of a LUT opened with
  Edit in LUT Studio when it had no project beside it, such as an
  imported cube, so Replace updates it instead of saving an Untitled LUT
  outside its group.

## 1.193.0-dev-lutstudio — 2026-12-14

### LUT Studio

- Export LUT suggests the LUT the project was exported as: the last
  export, or the LUT you opened with Edit in LUT Studio, with its group.
  Exporting a changed version therefore offers to replace that LUT,
  instead of saving a new one outside its group.

### Looks

- When a LUT file has changed since a photo took it (for example after
  replacing it from LUT Studio), the photo keeps its old version, and
  Looks → LUTs now shows it as such: at the top in italics, with Save to
  my LUTs. One click on the LUT gives the photo the new version.

## 1.192.3-dev-lutstudio — 2026-12-14

### LUT Studio

- All LUT Studio buttons now look like the rest of ThisIsRAW: the Base
  cube and Turn into Sliders actions, the empty layer list's add
  buttons, Show where it applies, Set Radius, Show the Test Chart, Add
  Photos… and the bars above the preview and the Library.
- Export size spans the panel, so 17³, 33³ and 65³ are easy to read and
  click.
- The Grade's curve uses Develop's round RGB, R, G and B buttons and
  channel colors, with a dot on each channel you have changed; the
  selected RGB button no longer looks blank.
- Section titles, field labels and hints follow ThisIsRAW's text sizes,
  so Name, Export size and Title in the .cube match Intensity.
- Notes that need attention are outlined, so their buttons stand out.

## 1.192.2-dev-lutstudio — 2026-12-14

### LUT Studio

- Match References keeps all its controls in one panel: pick or create a
  group from a dropdown, see its stills as a grid, add stills with the
  Add from Library and Add Files buttons, then Lock Tone and Match. The
  filmstrip keeps showing the photos being matched.
- Buttons in the Match panel now look like the rest of ThisIsRAW.
- The layer type under a layer's name is plain text instead of a badge.

## 1.192.1-dev-lutstudio — 2026-12-14

### LUT Studio

- Turning on Match References no longer leaves the window blank.

## 1.192.0-dev-lutstudio — 2026-12-14

### LUT Studio

- Match References: turn it on in the preview's toolbar, add reference
  stills from the Library or as files, and Match suggests a Grade layer
  that takes your photos, as they look now, towards the stills' look.
- Keep stills in named groups and match one group at a time. The
  filmstrip shows the group's stills while matching; click one to see it
  large.
- The report compares the stills' tints, hue and color by band, and
  tone with your photos before and after the suggestion, with a
  difference score. Lock Tone matches color only and keeps black, white
  and contrast as they are.
- Before you add it, the preview's split shows your photos now and with
  the suggestion, and a strip shows every preview photo both ways. Add
  as Layer turns the suggestion into an ordinary Grade layer you can
  edit.
- Cancel stops a match that is running.

## 1.191.1-dev-lutstudio — 2026-12-14

### LUT Studio

- The preview's toolbar now looks like Develop's: Before, Split and
  After, Check Accuracy, Words and Numbers, and the point tools (Pick
  Color, Show Area, Markers) are icon buttons in one row, with their
  names and keys in the tooltips.

## 1.191.0-dev-lutstudio — 2026-12-14

### LUT Studio

- Point edits: add a Point edits layer and pick colors on your photo or
  the test chart with Pick Color (P). A loupe shows exactly what you
  pick. Move each point's hue, color and lightness, and set how far its
  change reaches.
- Drag a point's marker to pick again elsewhere, or hold Alt and scroll
  to change its radius. Show Area (A) shows what the selected point
  changes; M shows or hides the markers. Each point says how much of its move the
  look delivers, with Set Radius when its neighbours hold it back.
- Pick Color, Show Area and the markers have their own LUT Studio
  shortcuts in Settings.
- Export LUT checks the look for banding first, says where it shows, and
  can show you the test chart; Export Anyway still exports.
- Check Accuracy measures how closely the preview matches the exact look
  at the export size.
- A built-in test chart is always the last tile in the filmstrip, and
  shows until you add photos.
- On macOS, quitting with unsaved changes in the LUT project now asks
  first, like closing the window.

## 1.190.2-dev-lutstudio — 2026-12-14

### LUT Studio

- Export LUT replacing an existing LUT now updates it everywhere at
  once: its preview in Looks → LUTs, the hover preview, and the look
  applied when you choose it again. Photos that already use the LUT keep
  the copy saved in their edit until you apply it again.

## 1.190.1-dev-lutstudio — 2026-12-14

### LUT Studio

- A layer's tone range curve now spans the whole lightness track, from
  black to white, and is twice as tall.

## 1.190.0-dev-lutstudio — 2026-12-14

### LUT Studio

- Start a LUT from a base cube: Import Base Cube… in the add menu (or
  the empty project) uses any `.cube` file as the look's starting
  point. Layers above the base apply before it, layers below after it.
- The base cube is linked to its file or embedded in the project. A
  linked file that goes missing or changes is noticed, also when you
  come back to ThisIsRAW, with Locate… or Use the Changed File. Replace
  Base Cube… and Remove Base are in its panel.
- Turn into Sliders finds the Grade settings closest to the base cube
  and keeps what they can't express in a locked leftover layer, so the
  look stays the same and you can edit it with sliders. A report says
  how much the sliders explain, and the preview shows the cube next to
  the sliders alone before you choose Replace with Sliders or Keep the
  Cube. A cube that can't be matched closely enough is kept as it is.
- Edit in LUT Studio in the menu of a LUT in Looks → LUTs opens the
  project saved with it, or a new project with the LUT as its base
  cube.

## 1.189.0-dev-lutstudio — 2026-12-14

### LUT Studio

- Edit LUTs: Grade layers have color wheels for shadows, midtones and
  highlights with lightness and balance, Contrast and an RGB/R/G/B
  curve, eight color bands (hue, saturation, lightness), Saturation and
  Calibration. ThisIsRAW recipe layers have Exposure, Contrast, Gain,
  Lift, Gamma, Wheel gain, Saturation, Split tone, Monochrome and
  Curves.
- Every layer has a name, Opacity, a blend mode (Normal, Luminosity,
  Color, Hue, Saturation) and a tone range with presets and four
  handles. Show where it applies turns the preview into a mask of where
  the layer works.
- Add, duplicate, delete (Delete or Backspace), turn on and off, and
  reorder layers with the arrows or by dragging. Undo and redo cover
  every change; one slider drag is one step.
- Project settings: name, Intensity, export size (17³, 33³ or 65³) and
  the title written into the cube.
- The preview follows a slider while you drag and then settles at the
  export size, so it shows exactly the cube you export.
- A Words / Numbers switch shows readouts as a short description or as
  numbers.

## 1.188.0-dev-lutstudio — 2026-12-14

### LUT Studio

- New LUT Studio module after Library and Develop (module switch, Window
  menu, or Cmd/Ctrl+Opt+3). It opens and saves LUT projects
  (`.lutproj`, with Open Recent) and shows the project's base and
  layers with their settings.
- See the LUT on your own photos as ThisIsRAW renders them, in Before,
  Split or After view. The photos selected in the Library when you open
  the module are added; Add Photos… picks more from anywhere in the
  Library. The photo open in Develop shows its current edit.
  Monochrome, Zone Editor, grain and mask blend modes come after the LUT
  and are not shown yet; a note says when a photo uses them.
- Export LUT saves the cube into a LUT group, with its project beside
  it, and it appears in Looks → LUTs right away. An existing LUT is
  replaced only after you confirm.
- ThisIsRAW asks before closing the window, starting a new project or
  opening another one while a project has unsaved changes. Switching
  modules keeps the project open.

## 1.187.0-dev-kelvin-wb — 2026-12-13

### Develop and Library

- Upgrade to Kelvin: a RAW photo whose white balance was set with the
  earlier relative Temperature and Tint sliders shows a notice in the
  White Balance section with an Upgrade to Kelvin button. It changes the
  edit to the Kelvin white and Tint closest to how it looked, as Custom.
  Upgrade White Balance to Kelvin in the menu bar and the thumbnail
  menu does the same for every selected photo, one undo step each.
- The Orbit Blend Pad's Temperature and Tint now work on RAW photos in
  Kelvin: they move the photo's white about as strongly as the relative
  sliders did, the sliders show where the pad has moved it, and Bake
  writes the moved white as Custom.

## 1.186.0-dev-kelvin-wb — 2026-12-13

### Develop and Library

- Presets, Copy & Paste and Auto Sync carry white balance as Lightroom
  Classic does: a white in Kelvin from a RAW applies to RAW photos only,
  and Temperature and Tint from a JPEG or TIFF apply to JPEG and TIFF
  files only. As Shot applies to every photo, and Auto is worked out
  again for each photo it is applied to.
- Copy & Paste Settings and the preset dialog show one White Balance
  tick instead of separate Temperature and Tint ticks.
- The preset Amount slider moves a Kelvin white smoothly from the
  photo's As Shot white.
- Import Lightroom Edits and imported Lightroom presets take a RAW's
  white balance one to one in Kelvin (As Shot, Daylight, Custom and the
  others), instead of an approximation from a fixed 5500 K.

## 1.185.0-dev-kelvin-wb — 2026-12-13

### Develop

- White balance in Kelvin for RAW photos, as in Lightroom Classic:
  Temperature runs from 2000 K to 50000 K on a slider that moves in
  even steps of color, and Tint runs from −150 to +150. A new or reset
  RAW starts at the camera's own white balance (As Shot); double-click
  a slider to go back to it.
- A white balance menu above the sliders: As Shot, Auto, Daylight,
  Cloudy, Shade, Tungsten, Fluorescent, Flash and Custom for RAWs; As
  Shot, Auto and Custom for JPEG and TIFF files. Moving a slider shows
  Custom.
- Auto white balance finds the light the photo was taken in, without
  being pulled by large colored areas such as a red wall.
- The white balance picker now works with the GPU renderer: click
  something that should be neutral grey and the photo is balanced for
  it (in Kelvin for RAWs). The picker turns itself off after a pick.
- JPEG and TIFF files, masks, and RAW edits made with the earlier
  Temperature and Tint sliders keep those sliders and look exactly as
  before.

## 1.184.0-dev-kelvin-wb — 2026-12-13

### Develop

- Groundwork for white balance in Kelvin: the renderer can now set a
  RAW's white balance as a color temperature and tint, the way the
  camera would have balanced for that light. Existing edits keep their
  current Temperature and Tint and look exactly as before; the Kelvin
  controls follow in a later build.

## 1.183.0-dev-kelvin-wb — 2026-12-13

### Develop

- Groundwork for white balance in Kelvin: opening a RAW now reads the
  white balance the camera chose as a color temperature and tint, ready
  for the Kelvin sliders that follow. Photos look exactly as before.

## 1.182.1-fix-toolbar-overflow — 2026-12-12

### Library and Develop

- The bottom toolbar no longer runs past the photo area in a small
  window: the groups that do not fit move into a » button at the end of
  the toolbar's buttons, which opens them in a small menu. Rating, color
  labels and flags stay on the bar longest; zoom, the filmstrip toggle
  and Customize Toolbar always stay.

## 1.182.0-dev-snapshots-history — 2026-12-12

### Develop

- **Focus point color:** Settings → Interface → Focus point color sets
  the color View → Show Focus Point draws the camera's focus point in:
  White (as before), Red, Yellow, Green, Cyan or Magenta.

## 1.181.1-dev-snapshots-history — 2026-12-12

### Develop

- The History tab separates Snapshots and History with a thin line, so
  the two lists no longer run into each other.

## 1.181.0-dev-snapshots-history — 2026-12-12

### Develop

- **Snapshots:** the History tab now starts with the photo's snapshots.
  + saves the current edit as a snapshot, named with the date and time
  and ready to rename; click a snapshot to show it (one history step,
  "Snapshot: name"). Right-click a snapshot to rename it, update it
  with the current settings, delete it, or create a virtual copy with
  its edit.
- Snapshots are kept with the photo and, with XMP sync on, written to
  its XMP (compressed), so another computer reading the XMP gets them
  too. Clear History keeps them; a new virtual copy or duplicate, a
  preset and Copy/Paste Settings never take them along.

## 1.180.0-dev-snapshots-history — 2026-12-12

### Develop

- **History tab:** a new History tab in Develop's tool switcher (next
  to Looks, shortcut H, also in the Tools menu) lists the photo's
  history steps; click a step to go back to it. The Undo/Redo
  right-click list shows the same steps.
- **Clear History:** the History tab's button, the Develop menu and an
  assignable shortcut remove every step of the photo's history except
  the edit it shows, after asking. The edit itself stays.

## 1.179.1-dev-snapshots-history — 2026-12-12

### Develop

- Right-clicking Undo or Redo now opens the history list also when
  both are greyed out, so a new virtual copy or duplicate shows its
  "Created from …" step straight away.

## 1.179.0-dev-snapshots-history — 2026-12-12

### Develop

- **Every change is a named history step:** applying a preset from the
  Library, Paste Settings, Auto Sync, Reset, Auto Adjust, Auto Lens
  Correction, Auto Straighten, Use Updated Lens Correction and Import
  Lightroom Edits now each add one named step to every photo they
  change, instead of clearing the photo's history. Undo goes back to
  the edit the photo had before.
- **Copies start fresh:** a new virtual copy or duplicate keeps the
  edit but not the original's history; its history starts with
  "Created from …".

## 1.178.0-dev-snapshots-history — 2026-12-12

### Develop

- **Edit history that stays with the photo:** each photo now keeps the
  history of its edits, up to the last 500 steps, like Lightroom
  Classic. Switch to another photo or restart ThisIsRAW, come back, and
  Undo, Redo and the history list (right-click Undo or Redo) still go
  back through every step. Virtual copies keep their own history.
- An edit made outside ThisIsRAW's history (for example in another
  ThisIsRAW through the XMP, or by a Library command) appears as one
  step, "Changed outside ThisIsRAW history", so the list always matches
  the photo.

## 1.177.0-dev-foreground-edges — 2026-12-12

### Masks

- **Crisper Foreground masks:** new Foreground masks follow the photo's
  own edges, like Subject, Sky and Text masks already do: sharp where
  the photo is sharp (a hard outline against the background) and still
  soft where it is soft (hair, fur, blur). Foreground masks made before
  keep their look.

## 1.176.2-dev-library-albums — 2026-12-12

### Presets

- Preset lists with presets that come with the app (export presets and
  Tone Curve presets) show a thin line between those and your own.

## 1.176.1-dev-library-albums — 2026-12-12

### Presets

- **Presets are listed A–Z**, with natural numbers ("Preset 2" before
  "Preset 10") and upper and lower case treated alike: in Looks →
  Presets (groups and the presets inside them, and Favorites), in Apply
  Preset…, and in the preset lists for export, import, Library filters,
  file naming, the Blend Pad, the Zone Editor and the Tone Curve. The
  presets that come with the app stay at the top (the Tone Curve's
  Linear, Medium Contrast and High Contrast in that order).
- **Your own order is still there:** the new button at the top of Looks
  → Presets switches between A–Z and your own order, which you arrange
  by dragging. The choice is remembered, and Apply Preset… follows it.
  In A–Z you can still drag a preset into or out of a group. Sort All
  (right-click the empty space) is offered in your own order, where it
  saves A–Z as that order.

## 1.176.0-dev-library-albums — 2026-12-12

### Library

- **Go to Folder**, as in Lightroom Classic: right-click a photo in an
  album or smart album and choose Go to Folder to jump to the folder
  where the photo is stored. The folder opens in the Library, the
  folder tree unfolds to it and the photo is selected; a virtual copy
  goes to its original's folder. Go Back (the ← arrow above the folder
  tree, shown while the pointer is over the left panel) returns to the
  album. In Develop the photo stays open and the filmstrip shows its
  folder.
- Also in the menu bar under Library → Albums, and it can get a key in
  Settings → Shortcuts. With several photos selected, the right-click
  entry uses the photo you clicked; the menu and the key use the active
  photo.

## 1.175.0-dev-library-albums — 2026-12-12

### Menu bar

- **Library → Albums** gains New Smart Album…, Mark as Up-to-Date and the
  open album's publishing: Set Up Publishing…, Publish, Republish All
  and Stop Publishing…, as in the album's right-click menu. They are
  greyed while they don't apply, for example while an export or Publish
  runs.
- **Library → Remove from Comparison** drops the photo under the pointer
  (or the active one) from the Culling view and shows its key
  (Backspace).

## 1.174.0-dev-library-albums — 2026-12-11

### Library

- **Elimination culling** in the Culling view: compare up to 12 photos
  side by side (− and + above the photos; the number is remembered).
  Press **Backspace** or click a photo's **×** to drop the weakest frame:
  it is deselected and the next selected photo of the series moves into
  its place while the others stay where they are, so a long burst can be
  narrowed down to the best shots. **Cmd/Ctrl+Z**, Edit → Undo or the
  undo button brings dropped photos back. The key can be changed under
  Settings → Shortcuts.
- When more photos are selected than fit, the Culling view shows how
  many are on screen ("Showing 6 of 23 selected").

## 1.173.0-dev-focus-point — 2026-12-11

### Develop

- **View → Show Focus Point** draws the autofocus area the camera
  recorded over the photo, for OM System/Olympus, Fujifilm and Canon
  photos (RAW and JPEG). The area follows the edit: lens correction,
  Transform, rotation, flips and crop. Manual-focus photos and other
  cameras show nothing, with a brief note. It is remembered between
  sessions and can get a shortcut under Settings → Shortcuts.

### Library

- The folder list of a smart album's Folder "is" rule shows long folder
  paths in full, wrapped onto more lines, in the list and in the field,
  instead of cutting them off so that many folders looked the same.

## 1.172.0-dev-focus-point — 2026-12-11

### Library

- Smart album Folder rules can now check **contains** and **does not
  contain**: type part of a folder path (for example `Holiday 2025`)
  instead of scrolling through every library folder. Upper and lower
  case do not matter. New Folder rules start with "contains"; "is",
  which picks one folder and includes its subfolders, is still there
  and saved smart albums keep working.
- A long folder path that does not fit its field shows in full in a
  tooltip.

## 1.171.1-dev-raw-decode — 2026-12-11

### Performance

- Thumbnails no longer run hot pixel removal, which made each one
  slower without a visible difference at thumbnail size. Thumbnails
  are no longer made again after updating or when the setting is
  switched.

## 1.171.0-dev-raw-decode — 2026-12-11

### Processing

- Hot and dead pixels are removed automatically when a RAW photo
  opens: stuck sensor pixels that show as bright or dark dots are
  replaced from their neighbours. Only isolated single pixels change,
  so stars and fine highlights are kept. A stuck pixel also no longer
  misleads capture sharpening, which measures how soft each photo is
  from its sharpest edges. It is on by default and can
  be turned off under Settings → Processing → Hot Pixel Removal.
  Thumbnails are made again once after updating.

## 1.170.1-dev-raw-decode — 2026-12-11

### Performance

- RAW photos open faster: demosaicing and capture sharpening do less
  work on the GPU, and the next part of the photo is prepared while the
  previous one is read back. Photos look the same as before.

## 1.170.0-dev-album-publish — 2026-12-11

### Library

- Published albums are now marked in the Albums list with their
  destination's icon (a folder, or a cloud for an SFTP server) and, in
  the accent colour, how many photos wait to be published. The count is
  remembered: it updates after a Publish, while the album is open, when
  you edit one of its photos and when you add photos to it, without
  reading any other photo or waking the drives. Changes made outside
  ThisIsRAW show once the album is opened.
- Right-clicking a published album that is not open now shows its
  remembered count too, as in "Publish 3 Photos".

## 1.169.1-dev-album-publish — 2026-12-11

### Library

- A published album's "N originals missing" now shows which photos
  they are: click it in the Publish bar or the Export panel to see their
  file paths, and remove them from the album if they are gone for good.
  Before, the count gave no way to find them: an album cannot show a
  photo whose file is missing, so the Photos with Missing Originals
  section always stayed empty. That section has been removed.

## 1.169.0-dev-album-publish — 2026-12-11

### Library

- Right-clicking an album now offers publishing: Set Up Publishing…
  for an album that is not published yet (it opens the album's Export
  panel on the Folder or SFTP choice), and Publish, Republish All and
  Stop Publishing… for a published one. Publish and Republish All open
  the album, so its Publish bar shows the progress. The entries are
  greyed while an export or Publish runs.
- New Mark as Up-to-Date, as in Lightroom Classic: right-click photos
  in a published album's Modified Photos to Re-Publish section to keep
  their published files as they are. They move back to Published
  Photos and are not written again until they change. Photos that
  would get a new file name still need a Publish.

## 1.168.0-dev-album-publish — 2026-12-11

### Library

- Opening a published album now shows a Publish bar above its photos:
  where the album publishes, how many photos wait and how many are
  published, a Publish N Photos button that shows its progress while it
  runs, and Settings…, which opens the album's Export panel. You no
  longer need to open Export to see or run an album's publishing.

## 1.167.0-dev-album-publish — 2026-12-11

### Export

- Inside an album, the Export panel now always opens on the album,
  even when photos are selected. A new Album | Selection switch at the
  top exports only the selected photos instead. Before, a selection
  silently took over, so after editing a photo of a published album the
  panel no longer showed its publishing.
- A published album's Publish block now sits at the top of the panel:
  where the album publishes, with Change…, a status line such as
  "3 waiting · 45 published", and a … menu with Republish All and
  Stop Publishing….
- A published album's panel no longer shows the Destination section,
  which only applies to one-off exports and suggested the album
  published there.

## 1.166.1-fix-upstream-small — 2026-12-11

### Export

- A published album's Export panel now shows the album's own settings,
  and every change you make there is saved to the album. Before, the
  panel showed your last export settings while Publish kept using the
  ones saved when the album was set up, so a new size or quality could
  be silently ignored. Your other export settings come back when you
  leave the album. The Use Current Settings button is no longer needed
  and has been removed.

## 1.166.0-fix-upstream-small — 2026-12-11

### Library

- Albums set up for publishing now show their photos in sections, as
  Lightroom Classic does: New Photos to Publish, Modified Photos to
  Re-Publish, Photos with Missing Originals and Published Photos. A
  photo moves to Modified as soon as its edit changes, and back to
  Published after the next Publish. Each section keeps the chosen sort
  order and can be collapsed; the filmstrip follows the same order.

## 1.165.12-fix-upstream-small — 2026-12-10

### Develop

- Color pickers now show an eyedropper cursor over the photo instead of
  a cross: the white balance picker, Point Color and Zone Editor
  pickers, and the color, luminance and depth mask pickers. Tools that
  draw or place something keep the cross.

## 1.165.11-fix-upstream-small — 2026-12-10

### Interface

- Menus now grow to fit their longest entry, so entries such as
  "Auto-Stack by Capture Time" are no longer cut off.
- Long keyword names in the keyword menu now wrap instead of running
  out of their chip.

## 1.165.10-fix-upstream-small — 2026-12-10

### Under the hood

- If a newer version of ThisIsRAW saved settings for a photo that this
  version does not know, they are now kept when this version saves the
  photo again, instead of being dropped.

## 1.165.9-fix-upstream-small — 2026-12-10

### Develop

- Crop: the orientation switch now also works when Original is
  selected, so you can crop to the photo's own ratio in portrait or
  landscape.
- Crop: saved custom ratios taller than wide now show the portrait
  icon.

## 1.165.8-fix-upstream-small — 2026-12-10

### Interface

- New setting, Settings → About → Check for Updates: turn it off and
  ThisIsRAW no longer asks GitHub for the latest release at start-up.

## 1.165.7-fix-upstream-small — 2026-12-10

### Interface

- The Poppins font now ships with the app instead of being downloaded
  from Google Fonts at every start, so the interface looks the same
  offline and nothing is requested from Google.

## 1.165.6-fix-upstream-small — 2026-12-10

### Under the hood

- AI features no longer send usage data to Microsoft: ONNX Runtime's
  telemetry, which its Windows builds enable, is now turned off.

## 1.165.5-fix-upstream-small — 2026-12-10

### Interface

- Right-click menus no longer close when you scroll inside a long
  menu.

## 1.165.4-fix-upstream-small — 2026-12-10

### Library

- Moving or copying photos from several folders into one folder now
  stops before touching any file when two names differ only in upper
  and lower case (such as `IMG_1.JPG` and `img_1.jpg`), instead of one
  overwriting the other on drives that ignore case.

## 1.165.3-fix-upstream-small — 2026-12-10

### Export

- Exported files keep the camera's time-zone offsets and fractions of
  a second, and the original modification date, alongside the capture
  date.
- Dates in exports from RAW files are written in the standard EXIF
  form, and the digitized and modified dates are no longer swapped.

## 1.165.2-fix-upstream-small — 2026-12-10

### Export

- Exported files carry the photo's comment correctly: other apps no
  longer show it garbled or as a row of hexadecimal digits.

## 1.165.1-fix-point-color-tweaks — 2026-12-10

### Develop

- Point Color: after you pick a colour, the colour field shows only the
  colours around it (as in Lightroom Classic) instead of the whole
  spectrum, so fine-tuning the target is easier.
- Range bars are easier to handle, as in Lightroom Classic: a slim bar
  with a box over the fully selected range (drag it to move, drag its
  sides to resize), a dot at the picked value, a triangle under the bar
  at each end of the fades, and the values shown at both ends. This
  applies to Point Color's Hue, Saturation and Luminance Range, the
  Luminance range mask and the Depth Range of Lens Blur and depth
  masks.

## 1.165.0-dev-ui-look — 2026-12-10

### Interface

- New installs start with the Graphite theme and the Compact panel
  density. If you already use ThisIsRAW, your theme stays as it is;
  you can switch to Graphite in Settings → Interface.

## 1.164.0-dev-ui-look — 2026-12-10

### Library

- New setting, Settings → Library → Always Show Image Counts: the
  number of photos stays visible beside every folder and album, not
  only while you hover over the sidebar. It appears once Folder Image
  Counts is on.

## 1.163.3-dev-ui-look — 2026-12-10

### Interface

- Divider lines are a little easier to see in every theme: between
  sections and tools, around section boxes and between toolbar groups.

## 1.163.2-dev-ui-look — 2026-12-10

### Interface

- The same thin line now separates the sections of the Crop, Metadata
  and Lens & Geometry panels, the Import, Copy & Paste, Collage,
  Transform and Negative Conversion dialogs, and Library's View
  Options.

## 1.163.1-dev-ui-look — 2026-12-10

### Interface

- Inside a Develop section, each tool (for example Motion Blur and
  Gaussian Blur under Blur) is separated from the one above by a thin
  line and a little more space.

## 1.163.0-dev-ui-look — 2026-12-10

### Interface

- Each Develop section's eye is always visible at the left of its
  heading, as in Lightroom Classic: dimmed while the section is on,
  lit when it is switched off. It no longer hides until you hover.
- The Export panel's sections are separated by a thin line, so
  Destination, File Settings, File Naming, Image Sizing, Watermark and
  Advanced are easier to tell apart.

## 1.162.0-dev-ui-look — 2026-12-10

### Export

- Export presets use the same preset bar as the other tools: pick one to
  load it, save the current settings as a new preset, update a preset
  with unsaved changes, and rename, delete, export or import presets
  from the … menu. Exported preset files leave out your last export
  folder.
- High Quality and Fast (Web) still load as before, but stay unchanged:
  changes to them are saved as a new preset.

### Interface

- Long names in dropdown lists show in full: a list widens past its
  button (up to a limit) instead of cutting names off.
- Preset bars line up: the list and its buttons are the same height in
  the Export panel, Zone Editor, Orbit Blend Pad, Import and Rename.

## 1.161.4-dev-ui-look — 2026-12-10

### Fixes

- Library grid: photos no longer run into the row below; the gap
  between rows is back, and the shade between photos of a stack now
  ends exactly where the photos do.

### Interface

- Stacked photos stand out more clearly from other photos in every
  theme. Selected photos are a little lighter (darker on Light) so they
  stay easy to tell from stacked ones.

## 1.161.3-dev-ui-look — 2026-12-10

### Fixes

- The shade behind an expanded stack no longer pokes out above and below
  its photos where rows meet, and two stacks side by side no longer run
  together: each stack ends at its first and last photo, with its
  collapse grips in the gap beside it.

## 1.161.2-dev-ui-look — 2026-12-10

### Interface

- An expanded stack's photos now stand out by the same amount in every
  theme: lighter than other photos on Dark, Graphite and Grey, darker on
  Light.
- Graphite: selected photos are a touch lighter, so they stay clearly
  apart from stacked ones.

## 1.161.1-dev-ui-look — 2026-12-10

### Interface

- The shade of an expanded stack's photos is now clearly lighter than
  other photos on dark themes (and clearly darker on Light).

## 1.161.0-dev-ui-look — 2026-12-10

### Interface

- Stacks read as one unit: when a stack is expanded, its photos share a
  slightly lighter cell shade (darker in the Light theme), joined across
  the gaps, in the Library grid and the filmstrip.
- Graphite: the Library grid and the filmstrip sit on a lighter grey
  ground with slightly lighter cells, after Lightroom Classic, so the
  selected and active photos stand out from the panels around them.

## 1.160.0-dev-ui-look — 2026-12-10

### Interface

- New installs start with a shorter bottom toolbar: of the photo tools,
  Apply Preset, Auto Adjust, Denoise and Cull are shown, while Auto
  Straighten, Convert Negative, Panorama, HDR and Frame start hidden.
  They stay in the menus and can be shown in Customize toolbar.
  Existing toolbar settings are not changed.

## 1.159.1-dev-ui-look — 2026-12-10

### Interface

- The filter preset menu in the Library header now matches the header's
  other controls: same height and framed box as Search and the view
  switch, with icons the same size.

## 1.159.0-dev-ui-look — 2026-12-10

### Interface

- **Library** and **Develop** now sit together at the left of the top
  bar, right after the menus. Info, Tagging and Export stay at the
  right, next to the panels they open.
- The filter preset menu has moved from the Quick Filter to the Library
  header, beside Search and the metadata filter button. It is wider, so
  preset names are no longer cut off, and the Quick Filter is shorter,
  so it stays open in narrower windows.

## 1.158.0-dev-ui-look — 2026-12-09

### Interface

- A **Library** switch now sits beside Info, Tagging, Export and
  Develop. It replaces the Back arrow in Develop's toolbar and opens the
  Library grid, as Window → Library does. In the Library it closes the
  open side panel and shows the grid.
- The Library switch can be hidden in the toolbar's Customize menu,
  like the other switches.

## 1.157.0-dev-ui-look — 2026-12-09

### Interface

- In Develop, the toolbar (rating, flags, copy and paste, zoom) now sits
  directly under the photo, above the filmstrip, as in Lightroom
  Classic.
- **Shift+T** shows or hides the toolbar, in Library and Develop; also
  in Window → Toolbar. The choice is remembered, and the key can be
  changed in Settings → Keyboard Shortcuts.
- A little more space between the adjustment sections in Compact
  density.

## 1.156.0-dev-ui-look — 2026-12-09

### Interface

- Calmer toolbars: the top bar, the row above the photo in Develop and
  the bottom toolbar now share one look, with smaller icons, square
  buttons instead of round ones, a lighter tile behind whatever is
  switched on (Compare, Before/After, the open side panel) instead of a
  bright white one, and thin dividers between groups of buttons.
  Nothing has moved.

## 1.155.1-dev-ui-look — 2026-12-09

### Fixes

- In Compact density, the adjustment sections now line up on both sides
  with the histogram and the All / Favorites switch above them, and the
  switch no longer touches the first section.

## 1.155.0-dev-ui-look — 2026-12-09

### Interface

- Adjustment sections now sit edge to edge as separate boxes, divided
  by a thin dark line below and a light line on top, instead of
  floating with gaps between them. This applies to every theme, in its
  own greys.
- In Compact density, tool headings inside a section (such as Tone or
  White Balance) are thin grey bands with small capital labels, section
  titles are smaller, and slider rows sit closer together on thinner
  tracks, so more fits on screen without looking crowded.

## 1.154.0-dev-ui-look — 2026-12-09

### Interface

- New **Graphite** theme (Settings → Interface → Theme), the first step
  of a calmer interface look: panels, section boxes and highlights are
  told apart by close shades of grey instead of large gaps, after
  Lightroom Classic's greys, with labels kept bright enough to read
  easily. Dark stays available and is still the default.

## 1.153.3-dev-slider-previews-albums — 2026-12-09

### Fixes

- A published album's Publish section now updates its "changed" count
  and the Publish button as soon as you edit one of its photos, instead
  of only after reopening the album.

## 1.153.2-dev-slider-previews-albums — 2026-12-09

### Albums

- Clearer SFTP messages: when a server does not allow SFTP for the
  account you sign in with, ThisIsRAW now says so plainly, instead of
  a vague "no SFTP". A login script on the server that interferes with
  SFTP and a server that does not answer get their own messages.
- **Forget Host Key** in a server's settings: after the server's owner
  confirms that its key changed (for example after a reinstall), this
  clears the key ThisIsRAW recorded, and the next connection shows the
  new fingerprint to compare. Your own `~/.ssh/known_hosts` is never
  changed; if the server is listed there, ThisIsRAW tells you how to
  remove it.
- A server renamed in the SFTP dialog now shows its new name in the
  Publish section right away.

## 1.153.1-dev-slider-previews-albums — 2026-12-09

### Albums

- SFTP servers now sign in with **SSH Key** the way Terminal's `ssh`
  does: ThisIsRAW uses the keys in ssh-agent, then your standard key
  files in `~/.ssh` (`id_ed25519`, `id_ecdsa`, `id_rsa`), asking for a
  key's passphrase when it has one. If `ssh` works in Terminal, it
  works here, with nothing to choose. Keys are read only while
  connecting and never copied. Servers set up with ssh-agent switch
  over by themselves; Key File remains for a key kept elsewhere.
- When signing in with SSH keys fails, ThisIsRAW says why (no key
  found, or none accepted) instead of asking for a password.

## 1.153.0-dev-slider-previews-albums — 2026-12-09

### Albums

- **Publish albums to an SFTP server.** Set Up Publishing… now asks
  where to publish: a folder on this computer, or an SFTP server. Pick
  a saved server or add one (name, host, port, user and how to sign
  in), name the remote folder, and use Test Connection to check it.
  Publish then works as with a folder: only new and changed photos are
  uploaded, and files of photos that left the album are deleted once
  you confirm. Change Server… moves a published album to another server
  or folder.
- Sign in with ssh-agent, a key file (only its location is saved) or a
  password. Passwords and key passphrases are asked when needed and
  used for that connection only, unless you tick "Remember", which
  keeps them in the system's credential store (macOS Keychain, Windows
  Credential Manager or the Linux Secret Service). Forget, removing the
  server or unticking Remember deletes them.
- Security first: the first time ThisIsRAW connects to a server it
  shows the server's fingerprint and connects only after you trust it.
  A server whose identity changed since then, or whose key is revoked
  in known_hosts, is refused. Keys already in `~/.ssh/known_hosts` are
  recognised. Only modern encryption is used (no SHA-1 signatures, DSA,
  3DES or CBC).
- Each photo is uploaded under a temporary name and renamed when it is
  complete, so the remote folder never holds a half-written file. The
  Publish button shows the upload progress and can cancel it.

## 1.152.4-dev-slider-previews-albums — 2026-12-09

### Fixes

- Inside an album, a smart album or a keyword view, the metadata filter
  bar and EXIF sorting now see each photo's date, camera, lens and other
  camera data instead of showing everything as "Unknown".

## 1.152.3-dev-slider-previews-albums — 2026-12-09

### Fixes

- ThisIsRAW no longer freezes for a few seconds when an edit adds a
  photo to an open smart album or removes one from it.

## 1.152.2-dev-slider-previews-albums — 2026-12-09

### Albums

- **Smart albums**, like Lightroom Classic's smart collections: an
  album whose photos are found by rules instead of being added. New
  Smart Album… in the Albums "+" or right-click menu opens the rule
  editor: "Match all / any / none of the following rules", then rows of
  field, condition and value. "+" adds a row; Alt/Option-click "+" adds
  a group of rules with its own all / any / none. The editor counts the
  matching photos as you type.
- Rules can use rating, flag, colour label, keywords, AI tags, file
  name, file type, edit state, album, folder, capture date (a day,
  month or year; before; after; in a range; in the last days, weeks,
  months or years), camera, lens, focal length, ISO, shutter speed
  and aperture. "Is empty" finds photos without a value.
- Smart albums search the whole library and stay up to date: a photo
  joins or leaves as soon as its rating, keywords or other details
  change. The album list shows each smart album with its own icon and
  photo count.
- New Smart Album from Filter… turns the Library filter in use into a
  smart album.
- Right-click a smart album to edit, rename, duplicate, move or delete
  it, or to export its photos (Export Album…). The top bar's Export
  switch exports an open smart album as it does an album.
- While the library is still being read, an open smart album shows the
  photos found so far with "Reading library…".

### Fixes

- Renaming a folder or an album now closes the rename dialog.

## 1.152.1-dev-slider-previews-albums — 2026-12-09

### Library

- **Library filter presets**, like Lightroom Classic's: a preset menu
  inside the Quick Filter saves the current filter by name, the Quick
  Filter together with the metadata filter bar (its picks, its columns,
  and whether it is shown). Picking a preset brings all of that back.
  The search is not part of a preset.
- Six presets to start with: Filters Off, Flagged, Rated, Unrated,
  Edited and Unedited. They can be changed, renamed or deleted like any
  preset.
- A red `*` shows when the filter differs from the chosen preset; the
  save button then updates the preset. Presets can be exported to and
  imported from a file.

## 1.152.0-dev-slider-previews-albums — 2026-12-09

### Library

- **Groundwork for smart albums**: the library index, which the Keyword
  List uses, now also records each photo's rating, flag, colour label,
  edit state and camera data (date, camera, lens, focal length, ISO,
  shutter speed, aperture). After this update the library folders are
  read once more in the background; photos whose camera data was never
  read before are read from their files this one time.
- The Keyword List now also updates when keywords change through any
  other part of ThisIsRAW, not only through tagging.

## 1.151.3-dev-slider-previews-albums — 2026-12-08

### Albums

- **Export in an open album**: with no photos selected, the top bar's
  Export switch and the Export key open the album's export, as Export
  Album… does. With photos selected, they still export the selection.

## 1.151.2-dev-slider-previews-albums — 2026-12-08

### Albums

- A published photo that is moved to another folder or renamed is no
  longer published again just because it moved: the album remembers
  it, as it already kept the photo in the album. A rename still
  rewrites the file when the album's File Naming uses the file name,
  and the old file is offered for deletion.

## 1.151.1-dev-slider-previews-albums — 2026-12-08

### Albums

- **A published album's main button now publishes it**: in its export
  panel the big button at the bottom reads "Publish N Photos" (the new
  and changed ones) and shows the publishing progress, instead of a
  second Publish button beside an Export button. The Publish section
  keeps Republish All and the publishing settings. To export a
  published album's photos once, select them and export the selection.

## 1.151.0-dev-slider-previews-albums — 2026-12-08

### Albums

- **Publish albums to a folder**, like Lightroom Classic's publish
  services. In an album's export panel (Export Album…), Set Up
  Publishing binds the album to a folder and the panel's current
  settings. The panel then shows what a Publish would do: new, changed
  and to-delete photos.
- **Publish writes only what changed**: new photos and photos whose
  edit, original file or publish settings changed since they were last
  published. Ratings, flags, colour labels and keywords do not count as
  changes. **Republish All** writes every photo again, for example
  after files were changed or deleted in the folder by hand.
- Files of photos removed from the album, or published under an old
  name, are listed and deleted only after you confirm; a file you keep
  is offered again on the next Publish. Only files ThisIsRAW published
  are ever deleted, and a file in the folder that it did not publish is
  replaced only if you choose to.
- Use Current Settings, Change Folder… and Stop Publishing change or end
  an album's publishing; files already published stay in the folder.
  The publishing records are included in settings backups.

## 1.150.6-dev-slider-previews-albums — 2026-12-08

### Export

- After a restart, the export panel names the preset its restored
  settings come from, when they equal a saved preset, instead of
  showing no preset.

## 1.150.5-dev-slider-previews-albums — 2026-12-07

### Export

- **Export Album now opens the album**, so the grid shows the photos
  being exported. Opening another folder, album or keyword ends the
  album export: the panel then exports the selection as usual.

## 1.150.4-dev-slider-previews-albums — 2026-12-07

### Export

- **Original is now a File Settings format**, next to JPEG, PNG and
  the others, like Lightroom Classic. It replaces the album-only Copy
  Originals switch and works for every export: the selection, an album
  or the photo open in Develop. Each original file is copied unchanged
  with its own extension; virtual copies are skipped (the panel says
  how many). Being a format, it is saved in export presets.

## 1.150.3-dev-slider-previews-albums — 2026-12-07

### Export

- **One set of export settings everywhere.** Develop's Export tab and
  the Library's export panel now show the same settings, destination,
  file naming and selected preset; a change in one is there in the
  other. What is exported still follows where you are: the open photo
  in Develop, the selection or album in the Library.
- Export Album chosen while a photo is open in Develop now returns to
  the Library and opens the album's export there, instead of opening a
  second export panel beside Develop's.

## 1.150.2-dev-slider-previews-albums — 2026-12-07

### Export

- A selected export preset now shows a red * after its name when the
  panel's settings differ from it (any setting, the destination
  included), as the other preset lists already do. Saving over the
  preset clears it.

## 1.150.1-dev-slider-previews-albums — 2026-12-07

### Export

- **Destination in the export panel, like Lightroom Classic's Export
  To.** Choose where files go before exporting: **Choose folder at
  export** (the folder picker opens when you export, as before), a
  **Specific folder** (picked once with Choose..., then every export
  goes straight there), or **Same folder as source** (moved here from
  the advanced settings, with its subfolder). Copy Originals uses the
  same destination.
- The destination is saved in export presets and remembered between
  sessions. If a saved folder is not available (for example an
  unplugged drive), the export stops with a message instead of creating
  the folder.

## 1.150.0-dev-slider-previews-albums — 2026-12-07

### Library

- **Export Album.** Right-click an album and choose Export Album..., or
  use Library > Albums > Export Album... while the album is open. The
  export panel opens with the album's photos (virtual copies included),
  so your selection stays as it is.
- **Copy Originals.** When exporting an album, switch to Copy Originals
  to copy each original file unchanged into a folder of your choice: no
  rendering, no sidecar or XMP files. File Naming, Preserve Folder
  Structure and the capture-date timestamps option still apply, and
  each copy keeps its own file extension. Virtual copies are skipped,
  and the panel says how many. Existing files are never replaced
  without asking. Without the timestamps option, a copy keeps its
  original's modified date.

## 1.149.2-dev-slider-previews-albums — 2026-12-07

### Develop

- **The histogram's clipping triangles, the clipping warning (J) and the
  Alt/Option clipping previews now always agree.** All three mark a
  channel as clipped when it ends up at the first or last level of the
  finished image, as Photoshop and Lightroom do. Before, the histogram
  could report clipped blacks or whites that the warning did not show.
  The photo itself and exports are unchanged.

## 1.149.1-dev-slider-previews-albums — 2026-12-07

### Develop

- Holding Alt/Option now lights up the labels of the sliders that have
  an Alt/Option preview, so you can see where it works before dragging.

## 1.149.0-dev-slider-previews-albums — 2026-12-07

### Develop

- **Alt/Option slider previews, like Lightroom Classic.** Hold Alt/Option
  while dragging a slider to see only what it affects:
  - **Whites, Exposure, Highlights:** the photo turns black and shows
    only the clipped highlights, in the colour of each clipped channel
    (white where all three clip).
  - **Blacks, Shadows:** the photo turns white and shows only the
    crushed shadows (black where all three are crushed).
  - **Sharpening Amount:** the photo in grey, so sharpening is easier to
    judge.
  - **Sharpening Threshold:** white where sharpening applies, black where
    Threshold holds it back.
- The previews also work on a mask's sliders. Releasing Alt/Option or
  the slider shows the photo again; the histogram keeps showing the
  photo meanwhile.
- **Fine adjustment is now Shift only.** Alt/Option no longer slows a
  slider drag, also on the photo (Speed Edit, Targeted Adjustment).

## 1.148.0-dev-blend-pad-cumulative — 2026-12-07

### Develop

- **Orbit Blend Pad: slider plus pad can go past the slider's range.**
  The pad now adds its full amount on top of a slider even when the
  slider is near its end, up to a limit per tool where the picture still
  renders cleanly: Exposure and Brightness ±8.00; Contrast, Clarity,
  Structure, Centré and Vignette ±150; Highlights, Shadows, Whites, Blacks
  and Temperature ±110; Tint and Dehaze ±200; Vibrance and Saturation
  −100 to +150; Glow, Light Flare and Grain up to 200. The sliders keep
  their ranges; a slider the pad moves shows the real total in brackets.
- **Bake into sliders** is greyed out while a tool's total is past its
  slider's range, so Bake never changes the photo; its tooltip names the
  tools.
- Photos edited earlier whose pad was held back at a slider's end now
  look stronger, up to the new limit. All other pads look exactly as
  before.

## 1.147.4-dev-library-small — 2026-12-07

### Library

- Auto-Stack by Capture Time: the time between stacks now starts at
  1 second, for bursts.

## 1.147.3-dev-library-small — 2026-12-07

### Library

- Stack by Name: the number of characters has up and down arrows.

## 1.147.2-dev-library-small — 2026-12-07

### Library

- Stack by Name now replaces earlier Stack by Name stacks and the
  automatic stacks of edits and exports where they overlap, so every
  stack it makes is new and topped by the chosen rule. Stacks made by
  Auto-Stack by Capture Time or Group into Stack are left as they are,
  and their photos are skipped. The dialog says how many stacks it
  replaces. Stacks made before this version count as left alone.

## 1.147.0-dev-library-small — 2026-12-06

### Library

- New **Stack by Name…** in the Stacking menus: stacks photos of one
  folder whose file names share a root, such as `IMG_1234.CR3`,
  `IMG_1234.jpg` and `IMG_1234-Edit.tif`. It works on the selection, or
  on every photo in view when nothing is selected. The root runs up to
  the end of the first number, up to the first `-`, `_` or space, or
  over the first characters you choose; a preview lists the stacks
  before you apply. Photos already in a stack join it. A shortcut can
  be set in Settings → Shortcuts.
- New setting **Top of New Stacks** (Settings → Library): RAW file,
  highest rating, biggest file, biggest image or the current order
  decides which photo tops a stack made by Stack by Name or Auto-Stack
  by Capture Time. Both dialogs can change it for one run.

## 1.146.0-dev-library-small — 2026-12-06

### Library

- Clicking a keyword in the Tagging panel's Keyword List now shows its
  photos with the keyword as a chip in the search field. Cmd/Ctrl-click
  further keywords to see photos with any of them (OR) or all of them
  (AND), set by the search's AND/OR switch. Removing a chip drops that
  keyword; removing the last one, or clearing the search, returns to the
  previous folder. The keywords and their AND/OR choice are kept across
  restarts.
- The Library search field is always open and uses the free space in
  the header, so longer searches stay readable. It narrows in small
  windows and in Compact density.

## 1.145.0-dev-library-small — 2026-12-06

### Shortcuts

- More functions have keyboard shortcuts, with Lightroom Classic's keys
  where they are free: Show in Finder (Cmd/Ctrl+R), Unstack
  (Cmd/Ctrl+Shift+G), Create Virtual Copy (Cmd/Ctrl+'), Auto Adjust
  (Cmd/Ctrl+U), Black & White on or off (V), clipping warnings (J),
  Tagging panel (Cmd/Ctrl+K), Keyboard Shortcuts (Cmd/Ctrl+/), filmstrip
  (F6) and left panel (F7). Cull view, List view, Delete Rejected,
  Panorama, HDR and Denoise can be given a key in Settings → Shortcuts.
  The menu bar shows these keys.
- D in the Library opens the active photo in Develop, like Lightroom
  Classic.
- Settings → Shortcuts: Esc now cancels recording a key instead of
  clearing the shortcut. Each row has a button to clear its key, or to
  restore the default key of a cleared one.
- Fixed: a cleared shortcut no longer keeps working with its default key.

## 1.144.1-dev-library-small — 2026-12-06

### Library

- Fixed: deleting the album you are viewing (or its group) now goes back
  to the folder shown before it, instead of still showing the deleted
  album's photos. Back and Forward skip deleted albums.

## 1.144.0-dev-library-small — 2026-12-06

### Library

- Albums work more like Lightroom Classic's collections:
  - Drag photos onto an album to add them. Groups and folders are not
    album drop targets.
  - Set a target album (right-click an album → Set as Target Album; it
    shows a "+" after its name). Shift+B, the photo right-click menu and
    Library → Albums → Add to Target Album then add the selected photos to
    it, or remove them when they are all in it already.
  - New Album (Cmd/Ctrl+N, or the "+" that appears when you point at the
    Albums heading) can include the selected photos right away and make
    the new album the target album.
  - Adding photos to an album now confirms how many were added.
- Add Folder is now a button below the folder search, always visible,
  instead of a row that appeared at the end of the folder list only on
  hover.

## 1.143.1-dev-library-small — 2026-12-06

### Develop

- Fixed: a new virtual copy created from the filmstrip now shows its
  thumbnail right away instead of a grey placeholder until clicked.

## 1.143.0-dev-library-small — 2026-12-06

### Library

- The active photo is much easier to find, like in Lightroom Classic:
  thumbnails in the grid and filmstrip sit in a thin frame that turns
  bright behind the active photo and mid-grey behind the other selected
  photos, instead of a thin outline that got lost on bright photos.
  Hovering a thumbnail outlines its frame.

## 1.142.0-dev-library-small — 2026-12-06

### Library

- Rejected photos are much easier to spot: the whole thumbnail (photo,
  number, file name and badges) is dimmed more strongly in the grid, list
  and filmstrip, and culling now dims rejected photos too. The outline of
  the active or selected photo stays fully visible.

## 1.141.0-dev-library-small — 2026-12-06

### Library

- Thumbnails in the grid, list, filmstrip and culling view now share one
  look for the active, selected and rejected photo and for their badges,
  so upcoming changes to them apply everywhere at once. Nothing looks
  different yet.

## 1.140.1-dev-natural-fit — 2026-12-06

### Tone

- Under **Natural**, Highlights, Shadows, Whites and Blacks act on the
  same tones on screen as before Natural became brighter: Blacks no
  longer darkens the midtones too much, and Whites to the left pulls the
  highlights as strongly as before. They also follow a RAW file's own
  exposure compensation (such as Fujifilm DR200), so they act on the
  tones you see. Basic and AgX are unchanged.
- Custom profiles made from a photo in Natural bake its tone sliders the
  way they look in Natural.

## 1.140.0-dev-natural-fit — 2026-12-06

> **RAW photos in Natural look brighter.** Natural's tone curve is now
> measured against Lightroom Classic's Adobe Standard instead of
> estimated. Every RAW photo that uses Natural, including unedited ones,
> presets and Orbit Blend Pad results, renders brighter after updating.
> Files you exported earlier stay as they are until you export them
> again.

### Tone

- **Natural** now renders RAW photos about as bright as Lightroom
  Classic does with Adobe Standard: midtones and shadows sit noticeably
  higher than before, highlights still roll off into white. One curve
  serves every camera; Fujifilm, Canon and OM photos land within about
  a third of a stop of Lightroom Classic.
- Canon photos taken with **Auto Lighting Optimizer** on no longer get
  extra brightness in Natural, matching Lightroom Classic. Highlight
  Tone Priority is still compensated.
- Lightroom Classic edits read from XMP render closer to Lightroom
  Classic, since they use Natural.

### Library

- Thumbnails are made again once after updating, so they show the new
  Natural look.

## 1.139.0-dev-furka — 2026-12-05

> **Whites and Blacks look different.** Both sliders now work like
> Lightroom Classic's. Every photo, preset and Orbit Blend Pad result
> that uses Whites or Blacks renders differently after updating. Files
> you exported earlier stay as they are until you export them again.

### Tone

- **Whites** to the right now brightens the whole photo, the shadows and
  midtones as well as the highlights, like moving the white point in
  Lightroom Classic. Before, it only touched the brightest tones and
  looked weak. Whites to the left is unchanged.
- **Blacks** now reaches into the midtones in both directions, like
  moving the black point in Lightroom Classic: to the left it deepens
  the shadows more strongly, to the right it lifts them further. The
  highlights stay almost untouched.

### Library

- Thumbnails are made again once after updating, so they show the new
  look of tone, sharpening and RAW decoding.

## 1.138.5-dev-furka — 2026-12-05

### Masks

- An AI mask still being made when you open the next photo no longer
  uses that photo by mistake, which could give a mask that does not fit
  either photo. Such a request now stops with a message.

## 1.138.4-dev-furka — 2026-12-05

### Masks

- AI masks (Sky, Subject, Foreground, Text, Depth) and AI edits now line
  up with the photo when lens correction is on. Before, the AI looked at
  the photo without the lens correction Develop shows, so a mask could hold a shifted
  copy of poles, lamps or edges. Masks made earlier keep the offset until
  you generate them again.
- AI masks also follow Guided Upright now.

## 1.138.3-dev-furka — 2026-12-05

### RAW decoding

- Capture sharpening is back to its earlier speed: the change in
  1.138.2 made it slower and is undone.

## 1.138.2-dev-furka — 2026-12-05

### RAW decoding

- Capture sharpening on the graphics card works in a different way. The
  result is unchanged, but it turned out slower, so the next version
  undoes it.

## 1.138.1-dev-furka — 2026-12-05

### RAW decoding

- Capture sharpening writes how long each of its steps takes to the log,
  to guide making it faster.

## 1.138.0-dev-furka — 2026-12-05

> **RAW files look sharper.** Capture sharpening from RapidRAW 1.7
> ("Furka") replaces the base pre-sharpening, so every RAW file renders
> with crisper fine detail after updating. Files you exported earlier
> stay as they are until you export them again.

### RAW decoding

- **Capture sharpening** restores the fine detail the lens, sensor and
  demosaicing soften. It measures how soft each RAW file is and sharpens
  only real detail: flat areas such as skies and nearly clipped
  highlights are left alone. Runs on the graphics card, or on the
  processor without one.
- Set its strength under Settings → Processing → Image Preprocessing →
  **Capture Sharpening** (0–100, default 100). It replaces the **Base
  Pre-Sharpening** slider; a value you had set there is not carried
  over.
- JPEG, TIFF and other non-RAW files are no longer pre-sharpened.
  **Apply Preprocessing to Non-RAWs** now applies only the base colour
  noise reduction.
- AI Super Resolution still feeds its AI model the pre-sharpened photo
  it was trained with, so its results look as before.

## 1.137.1-dev-furka — 2026-12-05

### RAW decoding

- RAW files demosaiced on the graphics card are handed back with less
  copying, so they open a little faster.

## 1.137.0-dev-furka — 2026-12-04

> **RAW files look slightly different.** RAW files from Bayer and
> Fujifilm X-Trans cameras are now demosaiced with the methods from
> RapidRAW 1.7 ("Furka"), so fine detail and edges render a little
> differently after updating. Colours, white balance and highlights stay
> as before. Files you exported earlier stay as they are until you export
> them again.

### RAW decoding

- **Bayer** RAW files are demosaiced with RCD and residual
  interpolation: sharper fine detail, cleaner colour along edges, and no
  maze patterns or green checkerboard in bright flat areas such as snow.
- **Fujifilm X-Trans** RAW files are demosaiced with three-pass
  Markesteijn: crisper detail and fewer false colours.
- Demosaicing runs on the graphics card. Without a usable graphics card
  the same method runs on the processor.

## 1.136.0-dev-furka — 2026-12-04

> **Sharpened photos will look different.** Sharpening now uses the new
> sharpening from RapidRAW 1.7 ("Furka"). Every photo, preset and Orbit
> Blend Pad result that uses Sharpening renders differently after
> updating, and so do photos with a manual Chromatic Aberration
> correction (slightly). Files you exported earlier stay as they are
> until you export them again.

### Develop

- **Sharpening** no longer draws light or dark halos along edges, and
  works the same at any Exposure. It sharpens fine detail and slightly
  larger texture together, holds each pixel within the brightness of its
  neighbours, and leaves deep shadows and near-white areas alone.
- **Threshold** now sets how faint a detail can be and still be left
  unsharpened, so a higher value keeps flat areas and noise smooth.
  Masks keep their own Threshold.
- With **Luminance** noise reduction on, Sharpening leaves the noise it
  removed alone.
- Negative Sharpening softens evenly, without wormy edges, also when
  Clarity, Structure or the tone sliders are used.
- **Chromatic Aberration** correction shifts red and blue by fractions
  of a pixel, so corrected edges are cleaner and fringes no longer step.

## 1.135.0-dev-furka — 2026-12-04

> **Your edits will look different.** The tone sliders and Dehaze now use
> the new tone engine from RapidRAW 1.7 ("Furka"). Every photo that uses
> Highlights, Shadows, Whites, Blacks, Contrast, Clarity, Structure,
> Centré or Dehaze, including presets and Orbit Blend Pad results, renders
> differently after updating. Files you exported earlier stay as they are
> until you export them again. To re-export old work exactly as before,
> keep the previous version of ThisIsRAW.

### Develop

- **Highlights** and **Shadows** work on an edge-aware base: they change
  the tone of whole areas and keep fine detail, without halos around
  edges. Highlights recovers much more from bright skies and clouds and
  holds blown-out areas at white instead of turning them grey.
- **Whites** and **Blacks** shape the ends of the tone range after
  Contrast. Whites now brightens only the brightest tones instead of the
  whole photo, so it is much gentler than before. Blacks is stronger: it
  reaches true black, and raising it lifts what Contrast crushed without
  flattening the shadows.
- **Contrast** curves around the photo's own middle tone, so dark and
  bright photos keep detail at both ends instead of crushing to black.
- **Clarity** and **Structure** (and Centré's clarity) use the same base:
  cleaner edges, no halos, and negative values soften more naturally.
- **Dehaze** estimates the haze colour from the photo and removes it
  while keeping colour and detail; negative values add a soft mist tinted
  by the scene.
- **Auto** sets Highlights, Shadows, Whites and Blacks to suit the new
  strengths.
- Custom profiles: Highlights, Whites and Contrast are now baked as close
  approximations too (like Shadows and Blacks), since they also look at
  the photo as a whole.

### Presets

- Imported Lightroom presets with strongly negative Shadows no longer
  turn them into an over-strong darkening.

## 1.134.2-dev-compare — 2026-12-04

### Develop

- While Compare is on, three small buttons next to the Compare button
  switch between Side by Side, Split Left/Right and Split Top/Bottom.
  The layouts in the Compare button's right-click menu show the same
  icons.
- **Y** in a split now switches to Side by Side; in Side by Side it turns
  Compare off. Before, Y in a split turned Compare off and reopened the
  same split, so no key led back to Side by Side.
- The Compare button has a new icon.

## 1.134.1-dev-compare — 2026-12-04

### Develop

- Compare marks which photo is which with small "Before" and "After"
  labels in the photos' corners.
- Side by Side has a thin gap between the two photos.

## 1.134.0-dev-compare — 2026-12-04

### Develop

- New Compare view for Before and After, like Lightroom Classic:
  - **Side by Side**: Before on the left, your edit on the right.
    Zooming and panning move both together.
  - **Split Left/Right** and **Split Top/Bottom**: one photo, Before on
    one side of a line and your edit on the other. Drag the line to
    move it.
- Turn Compare on or off with the new Compare button in the toolbar or
  with **Y**. It opens in the layout you used last. Right-click the button
  to choose a layout.
- **Shift+Y** shows Split Left/Right and **Alt+Y** Split Top/Bottom. All
  three keys can be changed in Settings → Shortcuts, and all
  three are in the Develop menu.
- The layout and the place of the split line are remembered, also after
  restarting the app.
- Compare works in Lights Dim and Lights Out: the whole compared area stays
  lit.
- **B** (Show Original) now shows the same Before as Compare: the photo
  with every setting reset but your crop, rotation, flips, transform and
  lens corrections kept. On RAW files, and on edits that use Relight or
  Fog, B can therefore look a little different from before.
- Zoom is kept when the photo area changes size, such as when a side panel
  opens or closes.

## 1.133.0-dev-mask-brush-settings — 2026-12-04

### Masks

- The mask brush keeps its Size and Feather when you move to another
  photo and after restarting the app.
- The AI panel's brush has its own Size and Feather, kept apart from the
  mask brush and remembered the same way.
- A new Brush or Flow component starts at the Opacity you last set on
  one, instead of 100.

## 1.132.1-dev-mask-edges — 2026-12-04

### Masks

- New Subject masks are more accurate. A subject inside a smaller box is
  looked at again close up, so thin or less defined edges are found
  better. The inside of the subject stays solid instead of picking up
  streaks from windows, stonework or other texture.
- New Subject masks stop at the box you drew, fading out over only a
  few pixels past it instead of running into what lies below or beside
  the box.
- Sky and Text masks that find nothing now show "No sky found" or "No
  match found" instead of staying empty without a message.

## 1.132.0-dev-mask-edges — 2026-12-03

### Masks

- New Subject, Sky and Text masks have much cleaner edges: they follow
  the photo's own edges, crisp where the subject has a hard outline and
  soft where it is soft, such as hair, leaves or motion blur.
- Subject, Foreground, Sky and Text masks have a new Edge slider that
  tightens the mask's border without moving it. It also works on masks
  you made before.
- Feather on new Subject, Foreground, Sky and Text masks reaches much
  further, for soft transitions across large areas. Masks you made
  before keep their look.

## 1.131.1-dev-mask-edges — 2026-12-03

### Masks

- Color and Luminance masks now always select from their own photo.
  Exporting, or showing the thumbnail of, a photo that is not open in
  Develop used to build these masks from the photo that was open, so the
  mask could cover the wrong areas.

## 1.131.0-dev-mask-edges — 2026-12-03

### Masks

- New Radial and Linear masks fade smoothly: the fade eases in and out
  instead of starting and stopping abruptly, so strong edits no longer
  show a ring at either end of the feather. Masks you made before keep
  their fade and look exactly as before.

## 1.130.1-dev-furka-guided — 2026-12-03

### Under the hood

- The new edge-aware filter is prepared only for photos that use
  Shadows, Blacks, Highlights, Clarity, Structure, Dehaze or Centré, so
  other photos open as fast as before.

## 1.130.0-dev-furka-guided — 2026-12-03

### Under the hood

- The image engine gains an edge-aware filter, the groundwork for
  upcoming improvements to Shadows, Blacks, Highlights, Clarity,
  Structure and Dehaze. Photos render exactly as before.

## 1.129.9-dev-shader-split — 2026-12-03

### Under the hood

- The image engine's GPU code is split into smaller parts, one for each
  of ThisIsRAW's own tools, to prepare for the coming engine upgrades.
  Photos render exactly as before.

## 1.129.8-fix-backlog-1 — 2026-12-03

### Under the hood

- GPU effects that work in layers (Relight shadows, Motion Blur on a
  subject) now work correctly on computers where the app falls back to
  OpenGL, mostly older Linux systems. Nothing changes elsewhere.

## 1.129.7-fix-backlog-1 — 2026-12-03

### Fixes

- The waveform in the Masks panel is readable in light themes, as the
  one in the Adjustments panel already was.

## 1.129.6-fix-backlog-1 — 2026-12-03

### Fixes

- **Focal length shows for JPEGs** in the Develop info bar, the Culling
  view and the Info panel. Photos that record only the lens's own focal
  length (many phone and edited JPEGs) showed none; they now show it, as
  the Library grid already did. The Info panel also finds the ISO of
  such files.

## 1.129.5-fix-backlog-1 — 2026-12-03

### Develop

- **Brightness now sits right under Exposure** in Light → Tone, the
  order Copy & Paste and preset dialogs already used.

## 1.129.4-fix-backlog-1 — 2026-12-03

### Fixes

- **The preset Amount slider works with Zone Color Grading and the Orbit
  Blend Pad.** A preset's zones and pad now fade in with the slider
  instead of switching on at full strength at 1 %. A preset's LUT,
  profile, AI Denoise, Fog and Lens Blur fade in the same way.
- Moving the Amount slider to 0 no longer resets settings the preset
  does not hold, such as your masks and crop.

## 1.129.3-fix-backlog-1 — 2026-12-03

### Fixes

- **Deleting many photos is much faster and no longer freezes the
  app.** Each folder is now read once instead of once per photo, the
  XMP files of deleted photos go to the Trash together, and the window
  stays responsive while the delete runs. A large delete shows a
  "Deleting N images…" note until it finishes.

## 1.129.2-fix-backlog-1 — 2026-12-03

### Fixes

- **The filmstrip keeps its height.** The height you drag the filmstrip
  to in Develop is now remembered across photos and restarts, like the
  side panel widths. Double-clicking its edge still resets it.

## 1.129.1-dev-render-safety-net — 2026-12-03

### Under the hood

- Export's full-size render now runs through one shared step that the
  new reference renders and engine benchmark also use, so future engine
  changes can be checked against fixed results and timings before they
  ship. Exports look and behave as before.

## 1.129.0-dev-auto-straighten — 2026-11-30

### Develop

- **Auto Straighten.** A new wand button beside the angle in the Crop
  panel levels the photo by its straight lines: building edges, door
  frames, poles, or a lone sea horizon. It sets the crop angle and fits
  the crop to it, just as turning the angle yourself does; Escape in Crop
  undoes it with the rest of your crop changes. A photo without clear
  lines is left as it is, with a short note.
- **Shortcut:** Cmd/Ctrl+Shift+S (change it in Settings → Shortcuts).
  It also opens the Crop panel, so you see the result.
- Auto Geometry in Lens & Geometry is unchanged.

### Library and batch

- **Auto Straighten many photos at once:** Productivity → Auto
  Straighten in the right-click menu of thumbnails and of the photo in
  Develop, a new button in the bottom bar's Productivity group, and
  Develop → Auto Straighten in the menu bar. Each photo gets its own
  angle and crop; photos without clear lines are left untouched.

## 1.128.1-dev-cancel-ai-tasks — 2026-11-30

### Develop

- **The Cancel button for AI Denoise and Super Resolution is easy to
  see,** with light text and an outline, and the progress bar shows its
  full length.
- **The "Generate" button of Fog, Lens Blur and Relight** (shown when
  the effect is on without its map, e.g. after a paste) has readable
  text.

## 1.128.0-dev-cancel-ai-tasks — 2026-11-30

### Develop

- **AI Denoise and AI Super Resolution can be cancelled.** While either
  runs, the Details panel shows a progress bar with a Cancel button.
  Cancel, or switching the effect off, stops it within moments and
  leaves the effect off; switch it on again to start over.

## 1.127.1-fix-library-small-fixes — 2026-11-28

### Library

- **The bottom bar always shows how many photos are in view.** It
  counts what the grid shows after filters and search; with more than
  one photo selected it shows "N of M images selected" as before.
- **The Info panel shows the file size** under the dimensions in File
  Information.
- **Leaving a keyword view.** After clicking a keyword in the Keyword
  List, a × beside "Keyword: …" in the Library header (also in album
  views) takes you back to the folder you were in; clicking the
  highlighted keyword again does the same.

## 1.127.0-dev-embedded-colour-profiles — 2026-11-28

### Files

- **JPEG, PNG, TIFF, WebP and JPEG XL photos show their true colours.**
  ThisIsRAW now reads the colour profile stored in the file, so Display
  P3 photos (from iPhones and many cameras) and Adobe RGB or ProPhoto
  photos no longer look dull or shifted; they match what other viewers
  show. Their thumbnails are made again.
- **Note:** existing edits of such photos look different when you open
  them, more saturated, as the photo really is. Photos without a profile
  or with an sRGB profile, RAW files and files exported from ThisIsRAW
  are not affected. Files you already exported stay as they are until
  you export them again.

## 1.126.3-fix-v1-7-1-fixes — 2026-11-28

### Library

- **Faster first thumbnails of unedited RAWs on hard disks.** On an
  external or internal hard disk, ThisIsRAW no longer reads each whole
  RAW file ahead when the thumbnail comes from the small preview inside
  the file; only photos that need a full decode are read ahead.

## 1.126.2-fix-v1-7-1-fixes — 2026-11-28

### Develop

- **Leaving Crop keeps the crop exactly where you placed it.** After a
  drag that ran into the photo's edge (also on a rotated photo) or below
  the smallest crop size, the saved crop could differ from the frame
  you saw.

## 1.126.1-fix-v1-7-1-fixes — 2026-11-28

### Export

- **16-bit TIFFs keep their full precision.** They were written with
  only about 11 bits of real detail, so smooth highlights such as skies
  could show fine banding after strong edits in another program. This
  applies to exports and to copies opened in an external editor,
  including Open as Layers.

## 1.126.0-dev-embedded-lut — 2026-11-28

### Looks

- **A LUT that came with a photo from another computer can be saved to
  your LUTs.** A photo carries its LUT in its edit, so it looks the
  same everywhere, but until now that LUT was invisible on a computer
  that did not have its file. Looks → LUTs now shows it at the top, in
  italics, with its Intensity and show/hide eye, and a **Save to my
  LUTs** button that writes it as a `.cube` file into the group you
  pick.
- **Looks → LUTs recognises a photo's LUT by its contents**, not by
  where the file was on the other computer, so a LUT you already have,
  even under another name, shows as selected with its controls.

### Library

- **Photos whose LUT is not in your LUTs are marked** with a small LUT
  icon on their thumbnail; point at it for the LUT's name.
- The Info panel shows the photo's LUT under File Information, with
  "not in your LUTs" when this computer does not have it.

## 1.125.6-fix-xmp-read-keeps-edits — 2026-11-28

### Import

- **The import progress is easy to see in every folder:** the Library
  header shows "Importing 12 / 80" with a larger bar and the current
  file. Before, the full progress screen appeared only when the open
  folder was empty, so an import into a folder with photos was easy to
  miss.
- The import dialog shows the whole destination path, wrapping onto a
  second line when it is long, instead of cutting off the folder name.

## 1.125.5-fix-xmp-read-keeps-edits — 2026-11-28

### Library

- **The rating stars in the filter bar and in Select show the chosen
  rating as solid stars from the left**, as in Lightroom Classic:
  "≥ 3" shows three solid stars, not the two empty ones followed by
  three solid. The ≥ / = / ≤ button beside them still sets how the
  rating is compared.

### Looks

- **Applying or removing a LUT is its own History step**, named after
  the LUT ("LUT removed" when it is taken off), so Undo takes back
  just the LUT.

## 1.125.4-fix-xmp-read-keeps-edits — 2026-11-28

### Library

- **Read XMP from Folder no longer replaces a newer edit with an older
  one.** When XMP sync was off while you kept editing, a photo's XMP
  still held its earlier edit, and reading it brought that edit back:
  for example a LUT applied since was lost. A photo now takes the
  edit from its XMP only when the XMP was changed elsewhere since
  ThisIsRAW last wrote or read it. Ratings, labels and keywords are
  read as before. The message at the end says how many photos kept
  their own edit.
- Edits saved before this version cannot tell whether their XMP is
  newer, so Read XMP keeps them. From the first read or save on, a
  later change to the XMP made elsewhere is taken.
- Read XMP from Folder and Refresh Folders show a progress bar while
  they work, so you can see they are running; Refresh Folders follows
  the thumbnails until they are all rendered again.

## 1.125.3-fix-preset-mask-bitmaps — 2026-11-27

### Masks

- **Linear, Radial and Subject masks in presets and pasted settings fit
  the photo they are applied to:** a photo of another size (another
  camera, a JPEG from a RAW, a portrait from a landscape) gets them at
  the same place relative to the picture, instead of at the original
  photo's pixel positions. Masks drawn before this version have no size
  recorded and apply as before until they are saved into a preset or
  copied again in Develop.
- Paste Mask on another photo fits the mask the same way. Auto Sync
  keeps the masks exactly as drawn.

## 1.125.2-fix-preset-mask-bitmaps — 2026-11-27

### Masks

- **Presets and Copy & Paste no longer carry one photo's AI masks onto
  other photos.** A preset or pasted edit with a Subject, Sky,
  Foreground, Text or Depth mask now makes that mask again for each
  photo it is applied to, instead of laying the original photo's mask
  (for example its depth map) over it and drawing ghost edges. In
  Develop the mask is made right after you apply or paste; Apply Preset
  in the Library, pasting onto several photos and Auto Sync make it for
  each photo before saving its edit, which takes longer.
- Brush, Flow and Quick Eraser parts are painted for one photo, so
  presets and copied settings now leave them out; a mask made only of
  them is not saved. The Save New Preset dialog says so. Auto Sync still
  syncs them.
- Existing presets are cleaned once when ThisIsRAW starts: they drop the
  stored mask images and painted parts, which also makes large presets
  much smaller.
- An inverted mask whose parts are all hidden, or not made yet, no
  longer covers the whole photo; it has no effect.
- Paste Mask on another photo works like Copy & Paste: the mask's AI
  parts are made for that photo.
- Making a Sky or Foreground mask again no longer resets its other
  settings.

## 1.125.1-dev-mask-cue-thumb-numbers — 2026-11-27

### Library

- The grid's thumbnail numbers now stay faintly visible on every photo:
  they sit over the photo with a soft blend instead of behind it, where
  wide photos hid them.

## 1.125.0-dev-mask-cue-thumb-numbers — 2026-11-27

### Library

- **Thumbnails are numbered, as in Lightroom Classic:** each photo's
  place in the current view. In the grid a large, faint number sits in
  the tile's corner behind the photo (over the photo's corner when
  thumbnails fill the tile); the filmstrip shows it bold in the corner.

### Masks

- **A mask's adjustments look different from the photo's:** in the
  Masks panel every section header (Light, Color, …) has a faint accent
  tint and the mask icon, whose tooltip says it edits the selected mask
  only.

## 1.124.1-dev-looks-browser — 2026-11-27

### Adjustments

- **The Look section is now called Color Grading** and holds only Color
  Grading, without a second heading of the same name (the heading still
  shows in Favorites).
- **The LUT is no longer in Adjustments:** choose it, set its Intensity
  and show or hide it in Looks → LUTs, where a new eye button next to
  Intensity hides the LUT while keeping it in the edit. Copy & Paste and
  New Look list the LUT under its own heading.
- Copying, pasting or resetting the Color Grading section leaves the
  LUT alone; Reset All still removes it.

## 1.124.0-dev-looks-browser — 2026-11-27

### Looks

- **One New Look dialog** for presets, profiles and LUTs: ＋ in Looks
  opens it on the kind shown, and a Preset · Profile · LUT switch
  changes what it saves. It has the name, the group and one list of
  settings. For a profile or LUT, the settings it cannot hold are
  greyed out; ticks are kept when you switch. Update and Configure
  Preset, Update Profile and Rename Profile use the same dialog.
- **Looks → LUTs** has a ＋ to save the photo's settings as a LUT.
- **Presets preview on the photo when you point at them**, as profiles
  and LUTs do.

### Fixes

- Pointing at a LUT in Looks now keeps its preview on the photo; it
  used to switch back to the photo after a moment.

## 1.123.0-dev-looks-browser — 2026-11-27

### Looks

- **LUTs have the same browser as profiles in Looks:** a grid of previews
  or a list, Favorites first, groups, search; pointing at a LUT
  previews it, a click applies it, and its Intensity slider appears
  under it.
- **LUT groups are folders** inside the LUT folder, so they can be seen
  and arranged in Finder or Explorer, and a folder of LUTs copied there
  shows up as a group. Right-click a LUT for Move to Group; right-click
  a group to import LUTs straight into it, rename it or delete it (its
  LUTs move out of the group, nothing is deleted).
- **Save as LUT** (in the Create Profile dialog) can save into a group.
- **Look → LUT is now a short row** like Basic → Profile: the LUT's
  name opens Looks → LUTs, with a button to remove it and Intensity.
- Older edits that point at a LUT by its file still find it after it
  has been moved to another group.

## 1.122.0-dev-looks-browser — 2026-11-27

### Looks

- **Profiles have their own browser in Looks:** a grid of previews or a
  list (now with previews too), Favorites first, then each group and No
  Group; every group opens and closes and stays so; search by name.
  Pointing at a profile previews it on the photo, a click applies it,
  and its Amount slider appears under it.
- **Profile groups:** Create, Update and Rename Profile choose the group
  from a list (or New Group…) instead of typing it. Right-click a
  profile for Move to Group; right-click a group to rename it or delete
  it (its profiles move to No Group).
- **Basic → Profile is now a short row:** the profile's name, a button to
  remove it, Amount, Save to my profiles and the Edit Profile bar.
  Clicking the name opens Looks → Profiles at the current profile, with
  a **Back to Adjustments** button. Create Profile and Import are in
  Looks.
- Opening Looks scrolls to the applied preset or profile.

## 1.121.1-dev-looks-browser — 2026-11-27

### Window (macOS)

- **Quitting in full screen no longer breaks the next start:** the app
  opens in full screen again, and leaving full screen returns to your
  normal window size. Before, it opened as a normal window covering the
  whole screen, behind the Dock and under the menu bar.
- A saved window position that no longer fits (for example after
  rearranging displays) is moved inside the screen, below the menu bar
  and beside the Dock.

## 1.121.0-dev-looks-browser — 2026-11-27

### Looks

- **The Presets tab is now Looks.** A Presets · Profiles · LUTs switch at
  the top shows one kind at a time; the key is still P. For now,
  Profiles and LUTs show their usual tools there; they get the same
  browser as presets in coming versions.
- **Presets as a grid or a list:** switch between a grid of previews and
  the familiar list; the choice is remembered.
- **Favorite presets:** a star on each preset adds it to a Favorites
  group at the top; it also stays in its own group.
- **Search** presets by name.
- **Groups:** preset folders are now called groups. Every group opens and
  closes, and stays as you left it. New Preset, Update and Configure
  Preset have a Group field (an existing group, No Group, or New
  Group…), and each preset's right-click menu has Move to Group. A
  group's right-click menu offers New Preset in that group.
- **Delete Group asks first and keeps the presets:** they move to No
  Group instead of being deleted with the group.

## 1.120.0-dev-menu-bar-entries — 2026-11-27

### Menu bar

- **Windows and Linux now have the menu bar too:** File, Edit, View,
  Window and Help, plus Library, Photo and Metadata in the Library and
  Photo, Develop and Tools in Develop, in the top bar where the app's
  name was. Each entry shows its key and is greyed out when it does
  not apply; on/off entries show a check mark. Settings… is in Edit,
  Exit in File, and About ThisIsRAW in Help; Window has Minimize,
  Maximize, Full Screen and Close Window.
- **Help → Keyboard Shortcuts…** now opens the Keyboard Shortcuts page
  of Settings directly.

## 1.119.0-dev-menu-bar-entries — 2026-11-27

### Menu bar (macOS)

- The menus now offer the commands that were only in the right-click
  menus:
  - **File:** Open in (your external editors, Open as Layers, Original
    File), Import Lightroom Edits…, New Folder….
  - **Library:** Show Photos in Subfolders (with a check mark), Stacking
    → Unstack Photos and Auto-Stack by Capture Time…, and a new
    **Albums** menu with Add to Album, Remove from Album and New Album….
  - **Photo:** Create Virtual Copy, Duplicate File, Photo Merge
    (Panorama…, HDR…), Frame / Collage…, Cull Similar…, and **Enhance**
    (Denoise…, AI Denoise and Super Resolution on or off, Convert
    Negative…).
  - **Metadata:** Tagging Panel and Read Metadata from XMP Files.
  - **Develop:** Apply Preset…, Auto Adjust Image, Auto Lens Correction
    and Use Updated Lens Correction.
  - **Tools:** Lens & Geometry, Blend Pad and Zone Editor.
  - **Window:** Left Panel and Filmstrip, with check marks.
- Each command acts on the selected photos, like the keys, and is greyed
  out when it does not apply (for example Panorama needs 2–30 photos,
  HDR 2–9).

### Library

- **E** opens the Export panel and **I** the Info panel in the Library
  too, like the switches in the top bar (Export needs a selection). So
  File → Export… and Metadata → Metadata Panel now also work there.

## 1.118.0-dev-user-data — 2026-11-27

### Settings

- **Back Up Settings** (Settings → Storage, or File → Back Up
  Settings…): saves your settings, presets, LUTs, profiles and albums in
  one `.zip` file, to keep or to move to another computer. **Include
  library catalog** (on by default) adds the catalog, so a restore needs
  no rescan. Edits stay in the XMP files beside your photos.
- **Restore Settings** (Settings → Storage, or File → Restore
  Settings…): replaces your settings, presets, LUTs, profiles and albums
  (and the catalog, if the backup has one) with a backup, then restarts.
  The current state is saved first in the `restore-backups` folder of
  the app's data folder (the last three are kept). This computer's
  catalog and AI models locations and its processing and GPU choices
  stay as they are.

## 1.117.0-dev-user-data — 2026-11-27

### Settings

- **AI Models Location** (Settings → Storage): the downloaded AI models
  now live in their own folder instead of beside your settings, presets,
  LUTs and profiles, so that folder holds only your own files. Existing
  models move there once at the first start. Choose another folder, for
  example on an external drive, or go back with **Use Default**; the
  models already downloaded move along. If the chosen folder is not
  available (drive unplugged), the AI tools say so instead of downloading
  the models somewhere else.

## 1.116.0-dev-custom-profiles — 2026-11-26

### Develop

- **Save as LUT**: in Create Profile (the **+** in the Profile row),
  choose **LUT** at the top to save the ticked settings as a LUT instead
  of a profile. It appears in Look → LUT for any photo; the photo you made
  it from stays as it is. A LUT works on the finished photo, after every
  slider, so it matches JPEGs closely and RAW photos only approximately.
- Export as LUT (`.cube`) no longer applies the AgX tone mapper or the
  Settings tone mapper override a second time, so the exported LUT
  matches the edit.

## 1.115.1-dev-custom-profiles — 2026-11-26

### Develop

- A LUT chosen in Look → LUT now travels with the photo: its look is saved
  in the edit and the XMP sidecar, so the photo looks the same on another
  computer, or after the LUT file is moved or deleted. Photos edited
  before keep using the LUT file; choose the LUT again to store it with
  the photo.
- A photo whose LUT file cannot be found no longer turns black; it shows
  without the LUT instead.

## 1.115.0-dev-custom-profiles — 2026-11-26

### Develop

- The profile list can now show **previews**: each profile on the open
  photo, in a grid, as in Adobe's Profile Browser. Switch between the
  grid and a plain list with the buttons above it; your choice is
  remembered.
- Star a profile to add it to **Favorites**, listed first. Hover a
  profile to see the star; click it again to remove the favorite.

## 1.114.0-dev-custom-profiles — 2026-11-26

### Develop

- The Profile now has its own row at the top of Light, as in Lightroom
  Classic: the chosen profile in a field you click to open the list, with
  buttons beside it to remove it, create a profile and import profiles.
- **Import Profiles…** adds `.tirprofile` files, and right-click a
  profile → **Export…** saves a copy, so profiles can be shared or moved
  to another computer.
- A photo whose profile is not in your list (for example opened from
  another computer) shows **Save to my profiles** under the Profile row.
- New profiles are stored more compactly again, with the same quality.

## 1.113.0-dev-custom-profiles — 2026-11-26

### Develop

- Profiles can now be edited: right-click a profile and choose **Edit
  Profile**. The settings it was made from come back on the sliders of
  the open photo; change them and click **Update Profile** to bake it
  again, or **Cancel** to go back. Photos that already use the profile
  keep the version they have.
- Right-click a profile and choose **Rename…** to change its name, its
  group or whether it is a Black & White profile.
- Profiles made with the previous version can be renamed but not edited,
  as they do not keep the settings they were made from.
- New profiles are stored much more compactly, with the same quality, so
  photos that use one keep small sidecar files. Existing profiles keep
  working.

## 1.112.1-dev-custom-profiles — 2026-11-26

### Develop

- Create Profile can now bake everything a profile can hold:
  - **Color Calibration**.
  - **Brightness, Contrast, Highlights, Shadows, Whites and Blacks** each on
    their own line; only Shadows and Blacks are marked approximate.
  - The **Zone Editor**: the profile carries it and applies it before the
    photo's own.
  - The photo's **current profile** at its Amount, so a profile made on a
    photo that already has one keeps the whole look.
- When the current profile already carries a tone curve or Zone Editor,
  the photo keeps its own, and a note says so.

## 1.112.0-dev-custom-profiles — 2026-11-26

### Develop

- New **Profile** at the top of Light: custom profiles like Adobe Camera
  Raw's. Set up a look, click **+** (Create Profile), name it, optionally
  give it a group, and tick what to bake in: Exposure, White Balance,
  Tone, Curves, Presence, Hue, Color Mixer, Point Color and Color Grading,
  and whether it is a Black & White profile. The ticked settings move into
  the profile and are reset in the photo, which keeps its look.
- A profile is the base of the look: every slider works on top of it, and
  nothing is capped. Exposure baked into a profile and Exposure on the
  slider add up exactly; brighter or darker looks keep their full range,
  so Highlights, Whites and the other tools still recover them.
- Choose a profile from the list (grouped, with a live preview on the
  photo while you hover), set its **Amount** from 0 to 200, remove it with
  the cross, or right-click a profile to delete it. Choosing a profile
  switches Black & White on or off as the profile says.
- A profile travels with the photo: its look is saved in the edit and in
  the XMP sidecar, so the photo looks the same on another computer
  without the profile file. Profiles can be copied, pasted and synced like
  other settings.
- On a photo with a profile, Color Calibration acts before the profile,
  as in Adobe Camera Raw. Photos without a profile look exactly as before.
- LUT: Intensity set to 0 no longer jumps back to 100 in the panel.

## 1.111.1-dev-stack-markers — 2026-11-26

### Library

- New shortcut **Alt/Option+S** expands or collapses the stack of the
  selected photo (change it in Settings → Shortcuts); also in the menu
  bar under Library → Stacking.

## 1.111.0-dev-stack-markers — 2026-11-26

### Library

- Stacks look like Lightroom Classic's: the photos of an expanded stack
  share a slightly lighter band with small grip bars at its start and end,
  the top of the stack shows a white square with the number of photos and a
  thin accent outline, and the other photos a small stack icon. Click the
  number square or a grip bar to collapse or expand the stack. This
  replaces the coloured edge markers, in the grid, the list and Develop's
  filmstrip.

## 1.110.0-dev-develop-tweaks — 2026-11-26

### Library

- OM System **.ORI** files (the original frame the camera keeps beside a
  computational shot) are now listed and open like any other RAW.

### Develop

- Crop: drag anywhere outside the crop frame to rotate the photo, as in
  Lightroom Classic, not only just outside its corners. Dragging there no
  longer draws a new crop frame; Cmd/Ctrl-drag still moves the frame and
  Shift still rotates finely.
- **Reset** is now in Develop's bottom bar, whatever tool is open, and on
  Cmd/Ctrl+Shift+R (change it in Settings → Shortcuts) and Develop → Reset
  in the menu bar. It removes every edit of the photo, including crop,
  masks, lens and geometry, Blend Pad, Zone Editor and AI edits, as one
  History step: Undo brings the edit back. The photo's right-click Reset
  works the same way and no longer asks for confirmation.

## 1.109.3-fix-batch-sync-freeze — 2026-11-21

### Develop

- Syncing an edit to hundreds of photos (Auto Sync, Paste Settings,
  Reset, Auto Adjust, lens corrections) no longer freezes editing: the
  thumbnails are rebuilt in the background, a few at a time and newest
  first, while the photo you are editing keeps updating at full
  resolution. A thumbnail that has been changed again before its turn
  is rebuilt only once.
- New RAW photos that already carry a rating (for example from the
  camera or an imported XMP) now open with the **Natural** tone mapper,
  like every other unedited RAW, instead of Basic. Photos you have
  edited keep their look.
- Syncing, pasting, Auto Adjust or a preset applied to an unedited RAW
  keeps its Natural look instead of switching it to Basic.
- Settings → Processing: the tone mapper override now suggests Natural
  for RAW files.

1## 1.109.2-dev-open-as-layers — 2026-11-21

### Edit in external editors

- With several photos selected, **Open in → (editor)** opens each of them
  as its own copy, one after another, as Lightroom Classic's Edit In
  does. **Open as Layers** is offered below the editors.
- When the editor's Save dialog suggests the hidden name (starting with a
  dot), you can simply remove the dot: the file saved as
  `-Edit.tif` is then your copy, listed and stacked with the photo, and
  later saves go straight to it. Keeping the dot still works too.

## 1.109.1-dev-open-as-layers — 2026-11-21

### Edit in external editors

- **Open in** and **Open as Layers** work as in Lightroom Classic with
  Photoshop again: nothing new appears in the Library until you save in
  the editor. Then `-Edit.tif` (or `-Edit.jpg`) appears beside the photo,
  stacked with it, and every later save updates it.
- The file the editor opens is a hidden working copy in the photo's own
  folder, so an editor that asks where to save, as Photo Craft does,
  opens its dialog in the right place: confirm the suggested name. A
  working copy that is never saved is removed after 7 days.
- Hidden files (names starting with a dot) are no longer listed in the
  Library.

## 1.109.0-dev-open-as-layers — 2026-11-21

### Edit in external editors

- **Open as Layers**, as in Lightroom Classic: select two or more photos,
  right-click and choose **Open in → Open as Layers → (editor)**. ThisIsRAW
  renders each photo with its edits into one 16-bit layered TIFF, one
  layer per photo named after its file, with the first selected photo on
  top. Photos of different sizes are centred on a canvas that fits the
  largest. The file is saved beside the first photo as `-Edit.tif`,
  stacked with it, and opened in the editor; editors without layers show
  the combined image. With more than 10 photos, ThisIsRAW asks first.
- **Open in** now writes its copy straight beside your photo
  (`-Edit.tif` or `-Edit.jpg`), adds it to the Library stacked with the
  photo, and opens it. When your editor asks where to save, as Photo
  Craft does, save over that file in the photo's folder. Before, saves
  had to go into a hidden working folder and were missed whenever the
  editor's Save dialog pointed elsewhere.
- Every save of the copy refreshes its thumbnail, also when you save
  while ThisIsRAW is closed. An edit you abandon leaves the copy; delete
  it like any photo.
- **Settings → Storage → Clear External Edit Copies** is gone: there is no
  hidden working folder any more. Saves still waiting in it from an
  earlier version are placed beside their photos at the next launch.

## 1.108.0-dev-refine-photos — 2026-11-21

### Library

- **Refine Photos**, as in Lightroom Classic, for the next culling pass:
  press **Cmd+Option+R** (Ctrl+Alt+R on Windows and Linux), choose
  **Library → Refine Photos…**, or right-click the grid's empty area.
  After you confirm, every unflagged photo in the grid becomes Rejected
  and every Selected photo becomes Unflagged. Rejected and Deferred
  photos keep their flags.
- Refine Photos acts on what the grid shows after filters and search,
  including photos in collapsed stacks. The confirmation shows both
  counts, and **Undo** in the message that follows restores the earlier
  flags.

## 1.107.1-develop — 2026-11-21

### Import

- Fixed: disconnecting a camera or memory card while the Import dialog
  was reading it closed ThisIsRAW. The photos that could not be read now
  fail on their own, and the app keeps running.

## 1.107.0-dev-lights-out-frameless — 2026-11-21

### Develop

- **Lights Out has a frameless step.** When a Lights Out border is set,
  pressing **L** once more after Lights Out shows the photo on the same
  screen without its border. The photo then fills the space the border
  left free. Press **L** again to return to Normal. Without a border,
  Lights Out keeps its three steps.

## 1.106.7-dev-stack-top-color — 2026-11-21

### Library

- **The stack top now stands out in an expanded stack.** Its edge marker
  is yellow, and the other photos in the stack keep the orange one.
  This applies in the grid, the list and the filmstrip.

## 1.106.6-fix-filter-bar-and-stack-toggle — 2026-11-20

### Library

- **Hiding the metadata filter bar now turns its filter off.** The grid
  shows every photo again while the bar is hidden; showing the bar
  brings your picks back.
- Fixed: with several stacks selected, **Expand Stack** and **Collapse
  Stack** (right-click menu and bottom bar) changed only the active
  photo's stack. They now expand or collapse every selected stack.

## 1.106.5-fix-folder-tree-launch-scan — 2026-11-20

### Library

- **The Keyword List no longer reads your whole library at every
  launch.** With the Tagging panel open, ThisIsRAW used to go through
  every photo's sidecar on each start, which kept external disks busy
  for minutes. Each library folder is now read once, the first time;
  after that the list updates when you open a folder and when you add,
  change or remove keywords in ThisIsRAW.
- Fixed: the Keyword List could forget every keyword at launch, or when
  a library disk was not connected, and then had to read the whole
  library again.
- The keyword scan keeps its progress if you quit while it runs.
- **Rescan Keywords** in the Keyword List's right-click menu reads every
  library folder again, for keywords added by other apps.

## 1.106.4-fix-folder-tree-launch-scan — 2026-11-20

### Library

- **Faster launch with Folder Image Counts or Hide Empty Folders on.**
  The folder tree now remembers how many photos each folder holds
  instead of reading through every folder of your library at every
  launch, so external disks no longer spin for minutes on startup. The
  first launch after updating counts once more.
- A folder's count is updated when you open it and when ThisIsRAW
  imports, deletes, moves, copies or renames photos in it. Photos added
  by another app are counted when you open that folder or choose
  **Refresh** in the folder's right-click menu.

## 1.106.3-dev-square-corners — 2026-11-20

### Library

- Select by in the title bar shows all four flag choices again; Deferred
  and Unflagged were cut off at its right end.

## 1.106.2-dev-square-corners — 2026-11-20

### Interface

- **Square corners.** Panels, buttons, fields, menus, switches and
  thumbnails inside the window now have square corners instead of
  rounded ones. Round controls such as slider knobs and colour-label
  dots stay round.

## 1.106.1-dev-menu-bar — 2026-11-20

### Library

- **F2 renames the selected photos**, as in Lightroom Classic. The key
  can be changed in Settings → Keybinds and shows beside Library →
  Rename Photos… in the menu bar.

## 1.106.0-dev-menu-bar — 2026-11-20

### Interface

- **Menu bar on the Mac, in the style of Lightroom Classic.** The menus
  at the top of the screen now hold ThisIsRAW's commands: File, Edit,
  Photo, View, Window and Help, plus Library and Metadata in the Library
  and Develop and Tools in Develop. Each entry shows its keyboard
  shortcut, including shortcuts you changed in Settings → Keybinds, and
  is greyed out when it doesn't apply.
- Cut, Copy, Paste and Select All keep working in text fields.

## 1.105.1-dev-delete-rejected-photos — 2026-11-20

### Library

- **Delete Rejected Files** is now also in the right-click menu of a
  photo, of the Library's empty background and of the photo in Develop,
  next to the bottom bar's button. It deletes every photo flagged
  Rejected in the open folder after one confirmation, as the button
  does.

## 1.105.0-dev-movable-vignette-centre — 2026-11-20

### Develop

- **Move the Vignette and Centré centre on the photo.** Press any
  Vignette slider (or Centré) and a crosshair appears on the photo with
  a dashed outline of the effect; drag it to place the effect's centre
  anywhere, for example on an off-centre subject. Vignette and Centré
  each have their own centre.
- Double-click the crosshair, or double-click the Vignette Amount or
  Centré slider, to put the centre back in the middle. The crosshair
  hides when you click elsewhere in the panels.
- The centre stays at the same place in the frame when you crop again.
  It is saved with the edit, in XMP, presets and Copy & Paste. Edits
  made before look exactly as they did.

## 1.104.1-dev-library-metadata-filter — 2026-11-20

### Library

- The metadata filter bar lists each camera, lens and keyword once, even
  when files write it differently (for example "FUJIFILM X-M5" and
  "Fujifilm X-M5"); picking it shows all of them.

## 1.104.0-dev-library-metadata-filter — 2026-11-20

### Library

- **Metadata filter bar**, like Lightroom Classic's Library Filter: the
  new filter button in the Library header (or `\`) opens columns above
  the grid that list the values found in the folder with how many photos
  have each: Date (by year, month and day), Camera, Lens and Focal Length
  by default.
- Click a value to show only those photos; Cmd/Ctrl-click adds more
  values, Shift-click picks a run. Values picked in one column add up;
  picks in several columns narrow each other. **All** clears a column.
- Each column's header switches it to another field: ISO, Shutter Speed,
  Aperture, Keyword, Label, Flag, Rating or File Type. Add columns with
  **+** (up to eight) or remove them; the columns and the bar stay as you
  left them.
- The picks show among the active filters under the Library title and
  are cleared with the Quick Filter's Clear All. While a large folder is
  still being read, the bar says how many photos are left, and those
  photos appear once their details are known.

## 1.103.0-dev-preset-sections — 2026-11-20

### Develop

- **Choose what a preset saves.** The preset dialog now lists every
  setting, as in Lightroom Classic: sections, their groups and the single
  sliders inside them (for example Tone → Contrast, Highlights, Shadows),
  each with its own checkbox, plus Check All and Check None. A new preset
  starts with the settings you changed on the photo ticked.
- Applying a preset changes only the settings it holds; everything else
  on the photo stays as it is. Masks and Crop & Transform are entries in
  the same list.
- **Update with Current Settings…** (was Overwrite) opens the list too,
  so you can choose again which settings the preset takes from the
  photo. **Configure Preset** renames a preset and removes or adds
  settings while keeping its saved values.
- The Tool / Style choice is gone; each preset shows how many settings it
  holds, and hovering the number lists their groups. Presets saved before apply
  exactly as they did.

## 1.102.0-dev-lens-correction-rework — 2026-11-20

### Develop

- **Updated lens correction.** Lens profiles now follow the Lensfun model
  exactly: distortion takes the camera's sensor size into account,
  chromatic aberration is corrected across the whole frame instead of by
  one fixed amount, vignetting is matched to the focal length, aperture
  and focus distance, and the automatic crop removes empty corners without
  cutting away more than needed. A profile made for a smaller sensor than
  the camera's is no longer picked.
- New edits use the updated lens correction. Edits made before keep the
  lens correction they had and look exactly as before; the Lens & Geometry
  panel says so and offers **Use Updated Lens Correction**. Choosing a
  lens or switching between Auto and Manual also moves an edit to the
  updated correction.
- To update many photos at once, right-click them in the Library and
  choose **Productivity → Use Updated Lens Correction**.
- The lens profile is looked up for each photo from its own lens, focal
  length and aperture. Pasting lens settings onto photos taken with other
  focal lengths or lenses now corrects each of them with its own profile.
- The Lens & Geometry panel shows which lens was found and which
  corrections its profile has; Distortion, Chromatic Aberration and
  Vignetting are greyed out when the profile has none.
- With the updated correction, Amount 100 applies exactly the measured
  correction, and the Distortion slider in Transform acts before the lens
  profile.

## 1.101.4-fix-header-height-slider-overflow — 2026-11-20

### Library

- The Import button now sits in the same frame as the view switch and
  the search bar, so the Library header's controls line up at one
  height, in normal and compact density.

### Develop

- A slider's coloured fill always stays inside its track; it can no
  longer reach past the slider's label.

## 1.101.3-dev-streamlined-import — 2026-11-20

### Library

- A RAW+JPEG pair whose files sit in different folders (for example two
  card slots, or separate RAW and JPG folders) now imports under one
  name too, without a `-1` on the RAW and its XMP.

## 1.101.2-dev-streamlined-import — 2026-11-20

### Library

- Deleting photos updates the folder tree's photo counts at once; an
  emptied folder no longer keeps its old count.
- Deleting a photo also moves its XMP sidecars to the trash. A RAW+JPEG
  pair's shared XMP goes once the last photo of that name is deleted.
  "Delete with associated files" includes the XMPs too.

## 1.101.1-dev-streamlined-import — 2026-11-20

### Library

- Importing a RAW+JPEG pair no longer gives the second file a `-1`;
  both keep the same name, as intended.
- The Save Preset dialog's button is shorter and stays on one line.

## 1.101.0-dev-streamlined-import — 2026-11-20

### Library

- **Import Presets**: save the Import dialog's keywords, author,
  copyright and file naming (template and custom texts) under a name,
  and pick them again for the next shoot. Presets can be updated,
  renamed, deleted, and exported or imported as files. Destination,
  subfolders and the name-clash choice are not part of a preset; they
  are remembered as before.
- The dialog reopens with the last preset you imported with, its
  keywords included. Without a preset, keywords still start empty.
- A switch beside the presets decides what happens to fields a preset
  leaves empty: on, they are cleared; off, they keep what you typed.

## 1.100.0-dev-streamlined-import — 2026-11-19

### Library

- The Import dialog has a **Metadata** section: keywords, author and
  copyright for every imported photo. Keywords are typed with commas
  between them (`Places > Berlin` for a hierarchy), with suggestions
  from your keyword list; author and copyright are remembered for the
  next import, keywords start empty each time.
- The import summary lists the keywords that were added.

### Metadata

- Author and copyright are now saved in the XMP sidecar too (when XMP
  sync is on), so Lightroom and other ThisIsRAW installations see them,
  and they are read back from XMP. This applies to the Metadata panel
  as well; clearing a field there removes it from the XMP.

## 1.99.3-dev-streamlined-import — 2026-11-19

### Library

- Import now brings each photo's XMP sidecars along (for example
  Lightroom edits, ratings and keywords), renamed with the photo; a
  RAW+JPEG pair's shared XMP comes along once. Move also moves them.
- A photo is never imported under a name whose XMP already exists at
  the destination, so it cannot pick up another photo's edits; it gets
  a number or is skipped, as chosen.
- The Import button in the Library header is as tall as the buttons
  beside it.

## 1.99.2-dev-streamlined-import — 2026-11-19

### Library

- Photos that are already in the Library show their Library thumbnail
  in the Import dialog at once, instead of being read again.
- The Import previews are a third larger, and the leftmost ones are no
  longer cut off.

## 1.99.1-dev-streamlined-import — 2026-11-19

### Library

- The Import dialog lists a folder of large TIFFs at once: capture dates
  of TIFF files (and TIFF-based RAWs) are read without reading the
  whole file, which also speeds up naming and sorting by capture date.
- Choosing another source, or switching subfolders on or off, stops the
  listing that was still running.
- Previews of very large files load one at a time, so a folder of scans
  does not use several gigabytes of memory at once.
- The Import dialog uses nearly the whole window, with larger previews.

## 1.99.0-dev-streamlined-import — 2026-11-19

### Library

- The Import dialog now picks its own **source**: a whole folder (with
  or without its subfolders), single files, or a memory card or camera
  that shows up as a drive, listed by name.
- The photos of the source appear as a grid of previews, grouped by
  capture day. All are ticked; untick the ones you do not want, tick or
  untick a whole day at once, or use Check All and Uncheck All. The
  ticked photos import in capture order.
- Connecting a memory card, or a camera that shows up as a drive, opens
  the Import dialog with it as the source. This can be turned off in
  Settings → Library.
- The dialog also remembers whether subfolders are included.

## 1.98.0-dev-streamlined-import — 2026-11-19

### Library

- A new **Import** button in the Library header (also Cmd/Ctrl+Shift+I)
  starts an import; right-clicking a folder still offers Import too.
- The Import dialog now has a **destination** you can choose. It
  remembers the last one, and a folder outside the Library is added to
  it after the import.
- **Subfolders** by capture date can be picked from a list, as in
  Lightroom Classic (for example `YYYY/YYYY-MM-DD` or
  `YYYY/YYYY-MM/YYYY-MM-DD`), or typed as a custom pattern, now also
  with `MMMM` for the month's name. The dialog shows an example path.
- **Copy** or **Move** is chosen at the top of the dialog; Move puts
  the originals in the Trash after copying. The dialog always opens on
  Copy.
- When a file name is already taken, the photo gets a number
  (`name-1`) or is skipped, as you choose. A RAW+JPEG pair gets the
  same number.
- One failing file no longer stops the whole import: the other photos
  still import.
- While importing, the Library header shows a progress bar with the
  current file and a button to cancel.
- When the import ends, a summary shows how many photos were imported,
  numbered, skipped or failed (with the reasons), the folders they went
  to and the time taken, with a button to show them in the Library.
- The dialog reopens with your last destination, subfolders, file name
  template and name choice.

## 1.97.1-dev-mask-revamp — 2026-11-19

### Develop

- Hovering a mask (or an AI edit) in the list now shows its whole
  combined area on the photo, even with the mask overlay switched off,
  just as hovering one of its components shows that component.

## 1.97.0-dev-mask-revamp — 2026-11-19

### Develop

- Hovering a mask component in the list shows just that component's
  area on the photo, as in Lightroom Classic; for a Subtract component
  that is the area it removes. Moving the pointer away shows the whole
  mask again. This works even with the mask overlay switched off, and
  for the components of AI edits too.

## 1.96.1-dev-mask-revamp — 2026-11-19

### Develop

- The mask tool icons above the mask list are larger and always sit in
  two rows of six across the panel, whatever its width. In AI edits,
  Clone and Heal have the first row and the other tools the second.

## 1.96.0-dev-mask-revamp — 2026-11-19

### Develop

- Building masks is quicker, as in Lightroom Classic:
  - Once a photo has masks, the mask tools stay available as a row of
    small icons above the list. Click one to add it to the selected
    mask (right-click for a new mask), or drag it onto a mask, onto a
    component to insert it there, or onto empty space for a new mask.
  - Hold Alt/Option while dropping a tool on a mask to add it as a
    Subtract.
  - Hovering a mask shows Add and Subtract buttons; each opens the tool
    list. Alt/Option-click Add to add a Subtract.
  - A mask's right-click menu has "Intersect Mask with".
  - "Add New Component" now shows whenever a mask is open, not only
    when it is selected.
- AI edits get the same tool row, buttons and menu item.

## 1.95.1-dev-mask-revamp — 2026-11-19

### Develop

- A mask component's +, − or ∩ mark now sits in front of its name and is
  larger, so it is easier to see and click.

## 1.95.0-dev-mask-revamp — 2026-11-19

### Develop

- Each mask component now shows its mode at all times: a small +, − or ∩
  on the corner of its icon (the first component is the base and shows
  none). Click the mark, or right-click the component, to pick Add,
  Subtract or Intersect directly instead of clicking through them.
  Subtract components have a faint background so they stand out. The
  same applies to the components of AI edits.

## 1.94.8-dev-mask-revamp — 2026-11-19

### Develop

- Moving, resizing or rotating a mask shape is smoother: while you drag,
  the photo is drawn at a lower resolution so it keeps up with the
  pointer, as in Lightroom Classic, and it is sharp again as soon as you
  let go.

## 1.94.7-dev-mask-revamp — 2026-11-19

### Develop

- Fixed the window going blank when opening the masks of a photo after
  working on masks in another one. The mask outlines now use far less
  memory on high-resolution screens, and if drawing them ever fails,
  only the outlines are left out instead of the whole window.

## 1.94.6-dev-mask-revamp — 2026-11-19

### Develop

- The photo renders faster on the GPU: tone curves and mask settings are
  read in place instead of being copied for every pixel. Previews,
  slider and mask drags, thumbnails and exports should all benefit.
  Edits look the same.

## 1.94.5-dev-mask-revamp — 2026-11-18

### Develop

- For troubleshooting slow previews, starting the app with
  `THISISRAW_GPU_PROFILE=1` logs how long each processing stage of a
  preview takes. Without it nothing changes.

## 1.94.4-dev-mask-revamp — 2026-11-18

### Develop

- The log now records how long each preview takes until it is on
  screen, to track down remaining delays.

## 1.94.3-dev-mask-revamp — 2026-11-18

### Develop

- Edits show sooner after a change such as turning a mask on or off:
  updating the photo's thumbnail no longer makes the next preview
  prepare the photo again from scratch. Starting and ending a drag on a
  slider or mask is quicker for the same reason.

## 1.94.2-dev-mask-revamp — 2026-11-18

### Develop

- Dragging a mask shape on the photo is smoother still: the red mask
  overlay, which is hidden during the drag, is no longer drawn in the
  background on every step; it returns when you let go.

## 1.94.1-dev-mask-revamp — 2026-11-18

### Develop

- Dragging, resizing or rotating a radial or linear mask on the photo now
  previews as smoothly as moving a slider: the photo follows the drag
  without fading in each step, and the full-quality render and the save
  happen when you let go.

## 1.94.0-dev-mask-revamp — 2026-11-18

### Develop

- Masks with several components update much faster: moving, resizing or
  editing one component, or turning one on or off, no longer redraws the
  others. For example, dragging a radial that is subtracted from a large
  brush mask no longer redraws every brush stroke on each step. Radial
  and linear gradients also draw faster. Masks look exactly as before.

## 1.93.0-dev-mask-revamp — 2026-11-18

### Develop

- A mask's first component is now its base, as in Lightroom Classic:
  whatever its mode, it shows its area, and the components below it add,
  subtract or intersect with it. Before, a mask whose first component was
  a Subtract or Intersect stayed empty, for example after dragging one to
  the top, or deleting or hiding the component above it. Older edits with
  such a mask now show that component.
- The same applies to the components of an AI edit.

## 1.92.0-dev-small-library-editor-tweaks — 2026-11-18

### Library

- The Quick Filter and Select By have a TIFF button in place of OTHER: it
  finds `.tif` and `.tiff` files only. PNG, WebP and other formats show
  while no file-type button is on. A saved filter with OTHER on now
  shows TIFF.
- In the Recursive view, a new "Group by folder" switch in View Options
  turns the folder headers off, so all photos show as one grid in the
  chosen sort order. It is on by default and remembered.

### Develop

- Zone Color Grading is now called the Zone Editor. Edits, presets and
  exported preset files are unchanged and keep loading.
- Right-click an Adjustments or mask section header to switch Focus Mode
  on or off (opening a section closes the others, like Lightroom
  Classic's Solo Mode); a check mark shows when it is on.

## 1.91.0-dev-settings-streamline — 2026-11-18

### Settings

- The Settings window is reorganised into ten smaller pages, listed down
  the left side: Interface, Library, Editor, Tagging, Processing, AI,
  Export, Storage, Shortcuts and About. Mouse and trackpad controls are
  now under Editor, Speed Edit and the keyboard shortcuts under
  Shortcuts.
- A search field above the page list finds settings on every page by
  name or description, including keyboard shortcuts; clear it or press
  Escape to return to the page you were on.
- Each setting now takes one line: its name and description on the left,
  its control on the right, so the pages are much shorter.
- A setting that needs a relaunch shows "Save & Relaunch" at the top of
  the window, so it stays visible while you look at other pages.
- The preview strategy switch now shows the strategy actually in use for
  installations that never changed it (Dynamic).

## 1.90.1-dev-heif-support — 2026-11-18

### Library

- 10-bit HEIF photos from cameras such as the Fujifilm X-M5 and Sony
  Alpha 7C II open on macOS instead of failing with "Unsupported HEIF
  pixel layout".

## 1.90.0-dev-heif-support — 2026-11-18

### Library

- HEIF photos open: iPhone `.heic` and `.heif` files and the `.hif`
  files of Canon, Sony and Fujifilm cameras show in the library with
  thumbnails, open in Develop and export like other photos. The HEIF
  Quick Filter button now finds them.
- HEIF photos are decoded by your computer's own decoder. On Linux this
  needs libheif with its HEVC plugin (for example `libheif1` and
  `libheif-plugin-libde265`); on Windows the "HEIF Image Extensions" and
  "HEVC Video Extensions" from the Microsoft Store. Without them the
  error message says what to install.
- Colours follow the photo's own colour profile: wide-gamut Display P3
  colours are converted into sRGB, and 10-bit camera files keep their
  full precision. HEIF photos can be opened but not yet exported as HEIF.
- HDR HEIF files (HDR PQ or HLG) open with a notice: their HDR curve is
  not decoded yet, so they look flat. The HDR gain map of newer iPhone
  photos is ignored for now; the normal photo opens.

## 1.89.0-dev-library-type-filter — 2026-11-18

### Library

- The Quick Filter's file-type buttons are now RAW, JPEG, HEIF and Other,
  and they combine: turn on RAW and JPEG to see both, or none to see every
  file. The IMG button is gone; a saved non-RAW filter becomes JPEG, HEIF
  and Other. HEIF finds files once HEIF/HEIC photos can be opened.
- Select by offers the same file types: DNG, RAW, JPEG, HEIF and Other.

## 1.88.1-dev-zone-luminance-strength — 2026-11-18

### Develop

- Zone Color Grading's zone scale shows brightness changes: a ▲ or ▼
  marks every zone that is brightened or darkened, and a grade that only
  changes brightness gets a visible white or black band. Hover a zone to
  see its luminance value.

## 1.88.0-dev-zone-luminance-strength — 2026-11-18

### Develop

- Zone Color Grading's Luminance is much stronger: ±100 now shifts a
  zone by 1.5 zones instead of half a zone. Luminance spreads gently
  into the neighbouring zones, so a single zone moves most of a zone and
  a range of zones the full 1.5 zones, with smooth transitions and tones
  kept in order. Photos already graded with Luminance open brighter or
  darker than before; colour is unchanged.

## 1.87.0-dev-blend-pad-compact-list — 2026-11-17

### Develop

- The Orbit Blend Pad's tool list is compact: each tool is one line with
  its name and value at the dot, and only the selected tool opens to show
  its slider, curve and Reverse. Click a line or a tool's dot on the pad
  to open it; the eye and bin work without opening the line.

## 1.86.1-dev-relight-light-visibility — 2026-11-17

### Develop

- Relight lights move only when you drag them: clicking elsewhere on the
  photo no longer jumps the selected light to that spot. Instead it
  releases the selected light, and clicking a light selects it again.

## 1.86.0-dev-relight-light-visibility — 2026-11-17

### Develop

- Relight shows every light on the photo while the Relight tool is open,
  with the selected light highlighted, so you no longer have to click each
  light in the panel to see where it is.
- Click a light on the photo to select it; drag it to move or aim it. A
  click on the photo itself moves the selected light, or adds one, only
  while a light is picked in the panel, as before.

## 1.85.2-fix-mask-drop-insert — 2026-11-17

### Masks

- Internal fix for inserting a mask component by drag and drop, in
  preparation for making the mask tools draggable once a photo has masks.
  Nothing changes in how masks look or behave today.

## 1.85.1-fix-keyword-case — 2026-11-17

### Keywords

- Keywords keep the capitalisation you type them in, everywhere you add
  them: the Tagging panel, Keyword Sets, the Metadata panel, the culling
  view and the right-click Tagging menu. Before, every typed keyword was
  turned into lowercase.
- A keyword that already exists with different capitalisation is reused
  as it is spelled in your library, so typing `Berlin` next to an existing
  `berlin` no longer creates a second keyword. To change a keyword's
  spelling everywhere, rename it in the Keyword List.
- Keyword Set shortcuts recognise a keyword on a photo whatever its
  capitalisation, so pressing the shortcut again removes it.

## 1.85.0-dev-gpu-compute-foundation — 2026-11-17

### Masks

- Grow and Feather on AI, Color and Luminance masks are several times
  faster on large photos. Masks look exactly as before.

## 1.84.0-dev-gpu-compute-foundation — 2026-11-17

### Develop

- Behind-the-scenes tidy-up of the graphics-card rendering. Photos look
  and behave exactly as in 1.83.1.

## 1.83.1-dev-gpu-compute-foundation — 2026-11-17

### Develop

- Perspective and lens corrections computed on the processor are now
  exact across the whole width of the photo; before, they could shift
  the right side of wide photos by a small fraction of a pixel. The
  processor and the graphics card now warp a photo the same way.

## 1.83.0-dev-gpu-compute-foundation — 2026-11-17

### Develop

- Perspective, Guided Perspective, Distortion and the lens profile
  corrections (distortion, chromatic aberration, vignetting) now run on
  the graphics card in the Develop preview, presets, the uncropped crop
  view, thumbnails and exports. Moving a geometry slider no longer
  warps the full-size photo on the processor first. If the graphics card
  cannot do it, the processor takes over as before.
- The preview and thumbnails of a straightened or corrected photo are
  now warped at twice their size and then shrunk, which keeps them sharp.
- Thumbnails now apply Relight, Fog and Lens Blur on the graphics card
  too. The Before view still uses the processor.

## 1.82.1-dev-gpu-compute-foundation — 2026-11-17

### Develop

- Fixed a very slight darkening on Mac when Relight, Fog, Lens Blur,
  straightening, the crop or the preview size was applied on the
  graphics card: each of these steps rounded its result down instead of
  to the nearest value. The graphics card now rounds the same way as the
  processor.

## 1.82.0-dev-gpu-compute-foundation — 2026-11-17

### Develop

- Relight now runs on the graphics card in the Develop preview, presets,
  the uncropped crop view and exports, including its shadows. Photos
  look the same. If the graphics card cannot do it, the processor takes
  over as before. Thumbnails and the Before view still apply Relight on
  the processor for now.

## 1.81.0-dev-gpu-compute-foundation — 2026-11-17

### Develop

- Fog now runs on the graphics card in the Develop preview, presets,
  the uncropped crop view and exports, including Fog Feather. Moving a
  Fog slider no longer recomputes Relight. Photos look the same. If the
  graphics card cannot do it, the processor takes over as before.
  Thumbnails and the Before view still apply Fog on the processor for
  now.

## 1.80.0-dev-gpu-compute-foundation — 2026-11-17

### Develop

- Lens Blur now runs on the graphics card in the Develop preview,
  presets, the uncropped crop view and exports. Moving a Lens Blur
  slider no longer recomputes Relight and Fog. Photos look the same.
  If the graphics card cannot do it, the processor takes over as
  before. Thumbnails still blur on the processor for now.

## 1.79.0-dev-gpu-compute-foundation — 2026-11-16

### Develop

- Orientation, flips, straightening and the crop are now applied on the
  graphics card for the Develop preview, thumbnails, presets and
  exports, instead of on the processor. Photos look the same; rotating
  or cropping a large photo no longer copies it through the processor
  first. If the graphics card cannot do it (for example when it runs
  out of memory on a very large export), the processor takes over as
  before.
- The interactive preview while dragging a slider no longer keeps a
  second, smaller copy of the photo in memory.
- Export size estimates for the photo being edited no longer render the
  full-size photo just to measure it.

## 1.78.0-dev-lightroom-rename — 2026-11-16

### Library

- Filename templates can use three Custom Texts: `{text}`, `{text2}` and
  `{text3}` (`{text1}` works as `{text}`). Each has its own field in
  Rename, Export and Import, shown only when the template uses it, is
  saved with a template, and is remembered for next time. Templates
  saved with one Custom Text keep it.

## 1.77.0-dev-lightroom-rename — 2026-11-16

### Export

- File naming in Export now uses the same editor as Rename: the saved
  filename templates, grouped token chips, Custom Text, mistakes in the
  template explained inline, and an example name for the first photo.
  It shows for a single photo too.
- The default export name is `{filename}_edited` (also a new starter
  template, "Filename - Edited"). It no longer drops `_edited` by itself
  when a filename suffix is set in Settings; pick "Filename" for names
  without it.
- The name suggested when exporting a single photo now follows the
  whole template, e.g. dates and camera data, not only the file name.
- The built-in export presets name files `{filename}` and
  `{filename}_web`.

### Library

- Import uses the same file naming editor, with Custom Text and an
  example name.
- A photo imported under a new name remembers its camera file name, so
  `{original_filename}` still gives it later.

## 1.76.3-dev-lightroom-rename — 2026-11-16

### Library

- Rename: a saved filename template that uses `{text}` now keeps its
  Custom Text. Picking the template fills both fields, and changing the
  text marks the template as changed so you can update it.
- The last Custom Text you used is remembered after ThisIsRAW quits and
  offered when no saved template brings its own.

## 1.76.2-dev-lightroom-rename — 2026-11-16

### Library

- Rename: the template list shows the saved template whose text is in
  the template field, e.g. when the dialog reopens with the last template
  used, instead of its placeholder.

## 1.76.1-dev-lightroom-rename — 2026-11-16

### Library

- ThisIsRAW now remembers a photo's name from before its first rename
  (in its sidecar and, with XMP sync on, in its XMP as
  `xmpMM:PreservedFileName`, the field Adobe Bridge and Lightroom use; a
  name they recorded there is picked up). `{original_filename}` and
  `{original_filename_number}` use it, so the camera's file name and
  number survive any number of renames.
- New token `{filename}` for the current file name. The "Filename"
  starter template uses it.
- Note: for a photo renamed in ThisIsRAW, an export template with
  `{original_filename}` (including the default `…_edited`) now uses the
  camera's name; use `{filename}` for the current one. Photos renamed
  before this version have no remembered name and keep using their
  current one.

## 1.76.0-dev-lightroom-rename — 2026-11-16

### Library

- A new Rename dialog, for one photo or many:
  - Token chips grouped by File, Sequence, Date, Camera, Library and
    Custom; click one to insert it.
  - A live preview of the first and last new name that updates as you
    type, with mistakes in the template explained inline.
  - Names that are already taken are shown before you rename, and the
    Rename button stays off until they are resolved; photos missing a
    value (for example no lens data) are pointed out.
  - A Custom Text field for templates that use `{text}`.
- Saved filename templates, as in Lightroom Classic: save, update,
  rename, delete, export and import them. Five starter templates are
  included (Filename; Custom Name - Sequence; Custom Name - Original
  File Number; Date - Filename; Date - Time - Camera). Export and import
  will use the same list.
- Sequence numbers follow the order of the grid, not the order in which
  the photos were selected.
- New token `{YY}` for the two-digit year (e.g. `26`).

## 1.75.0-dev-lightroom-rename — 2026-11-16

### Library

- Renaming photos now takes their XMP sidecars along (both `IMG_1.xmp`
  and `IMG_1.CR3.xmp`), so edits and metadata stay with the photo in other
  apps and on other computers. Before, the old XMP stayed behind under the
  old name.
- A RAW+JPEG pair shares one `IMG_1.xmp`. Renaming only one of the two
  gives it its own copy of that XMP and leaves the original with the
  other; renaming both moves it.
- A rename now happens completely or not at all: if any file cannot be
  renamed, every file goes back to its old name.
- Names are checked for the whole batch before anything changes, the
  same way macOS and Windows compare names (ignoring upper and lower
  case). Renaming a photo to a name another photo has, or to the name of
  a leftover sidecar whose edits it would take over, is refused.
- Changing only the case of a name (`img_1` → `IMG_1`) and renaming photos
  onto names that other photos of the same batch give up now work.
- A just-made edit is saved before the rename, so no sidecar reappears
  under the old name.
- Keyword views, thumbnails and running external edits follow a renamed
  photo right away.

## 1.74.0-dev-lightroom-rename — 2026-11-16

### Library

- File-name templates for rename, import and export understand many more
  tokens, written as `{token:format|filter?fallback}`:
  - Dates: `{date:YYYYMMDD}` (also `{capture:…}`), `{filedate:…}` and
    `{today:…}`, with `YYYY`, `YY`, `MMMM`, `MMM`, `MM`, `DD`, `hh`, `mm`
    and `ss`.
  - Sequence numbers with a width and a start: `{seq:4:start=101}`.
  - Camera data: `{camera}`, `{lens}`, `{iso}`, `{focal}`, `{aperture}`
    and `{shutter}`.
  - Library data: `{rating}` and `{label}`.
  - Filters `upper`, `lower`, `slug` and `trim:N`, e.g.
    `{camera|lower}`, and a fallback for missing values, e.g.
    `{lens?unknown}`.
  - All existing tokens and saved templates work as before.
- Names made from a template are always valid file names: characters such
  as `/` and `:` become `_`, Windows device names (`CON`, `LPT1`, …) are
  avoided, and overlong names are shortened.
- Dates in rename, export and import names now use the capture time
  exactly as the camera recorded it. Before,
  outside UTC they were shifted by your time zone, so a photo taken
  shortly after midnight could be named with the previous day.

### Export

- An exported file's date in Finder or Explorer now matches the capture
  time; before, it was off by your time zone's offset from UTC.

## 1.73.0-dev-crop-drag-rotate — 2026-11-16

### Develop

- Crop: rotate the photo Lightroom-style by dragging just outside a corner
  of the crop frame, where the pointer turns into a curved arrow. Hold
  Shift to rotate finely. The angle shows beside the pointer while you
  drag, and the Rotation slider follows along. Ctrl/Cmd+drag outside the
  frame still moves the crop.
- Crop leaves a small margin around the photo, so every corner has room
  to rotate.
- The round rotate button at the top of the crop frame is gone.

## 1.72.2-dev-rapidres — 2026-11-16

### Library

- Thumbnails of photos with Super Resolution on show its icon next to the
  edited mark.

## 1.72.1-dev-rapidres — 2026-11-16

### Develop

- With Super Resolution on, the size next to the photo's name shows the
  doubled size, and a **2×** tag marks the photo.
- Zoom now counts Super Resolution's pixels: 100 % shows one upscaled
  pixel per screen pixel, so zooming in shows the added detail, up to
  200 % of the upscaled photo.

## 1.72.0-dev-rapidres — 2026-11-16

### Develop

- New **AI Super Resolution (2x)** in the Detail section: doubles the
  photo's resolution with an AI model, with a **Detail** slider that
  brings out fine texture without boosting noise. Crops, masks and
  retouching stay where they are, zooming in shows the extra detail, and
  exports come out at twice the size. Works together with AI Denoise.
  Based on RapidRAW's RapidRes; the model is downloaded once when first
  used.
- AI Denoise and Super Resolution can now be switched on or off from the
  right-click menu (Productivity), for the open photo or a whole
  selection of thumbnails.
- Photos with only AI Denoise or Super Resolution now count as edited.

### Export

- Exports larger than the graphics card can process (such as very large
  panoramas) are now scaled down to fit instead of failing.

### Settings

- Settings → Data Management can clear the Super Resolution cache.

## 1.71.0-dev-compressed-ai-cache — 2026-11-16

### Develop

- AI Denoise results are now stored compressed on disk, without any loss
  of quality, so more denoised photos fit in the cache before older ones
  have to be denoised again. Results cached by earlier versions are still
  used.

## 1.70.0-dev-v1-7-0-small-features — 2026-11-16

### Export

- JPEG XL and WebP exports can now carry the photo's EXIF, like JPEG and
  TIFF: the **Include EXIF metadata** and **Remove GPS** switches are
  shown for them too.

### Develop

- When ThisIsRAW cannot decode a RAW file and shows the camera's
  embedded JPEG preview instead, a notice now says so, because that
  preview has lower quality and less editing headroom.
- A photo opened from Finder or Explorer now fills the filmstrip with
  the other photos in its folder, without adding the folder to the
  Library. Only that folder is listed, even in Recursive view.

### Library

- The metadata panel shows the camera, make and model together, above
  the lens (for example "FUJIFILM X-T4", or "Canon EOS R5" without the
  make twice).

## 1.69.5-fix-v1-7-0-fixes — 2026-11-16

### Develop

- Opening a photo in Develop no longer saves it: its `.tirdata` and
  `.xmp` are written only once you change something. Browsing photos,
  exports included, leaves their folders untouched.

## 1.69.4-fix-v1-7-0-fixes — 2026-11-16

### Export

- Exported files no longer get `.tirdata` or `.xmp` files beside them.
  An export is still stacked with its source in the Library, but that
  stack is kept in ThisIsRAW only and is not written to XMP; the
  source's own files do not mention the export either.

### Library

- JPEG, TIFF, PNG and other non-RAW photos no longer get a `.tirdata`
  just because the Library listed or opened them; one appears only
  once you edit, rate, tag or stack the photo. RAW files keep their
  cached EXIF as before.

## 1.69.3-fix-v1-7-0-fixes — 2026-11-16

### Export

- Exporting into a folder that already holds a file of the same name now
  asks first: **Overwrite**, **Skip** or **Rename**, with a switch to do
  the same for the other existing files. Every file is checked before
  the first one is written, and **Cancel Export** writes nothing.
  Rename, and any clash nobody is asked about, such as the command-line
  export, writes `name_1`, `name_2`, … beside the existing file.
- Virtual copies are named `_VC01`, `_VC02`, … per photo in the order
  they are exported. A copy exported without its original no longer
  takes the original's name, so it can no longer replace the original's
  earlier export.
- Two photos of one export that would get the same name no longer
  replace each other: the later one gets a free name.
- An export beside its source never replaces the source photo; it gets a
  free name instead of failing.

### Library

- Albums no longer lose a change when two updates happen at the same
  time (for example adding photos while a rename updates the album).

### Linux

- AI masks (sky, subject, foreground) work again under languages that
  write decimals with a comma, such as German. Dates and numbers in the
  app keep following your language.

## 1.69.2-dev-develop-regroup — 2026-11-15

### Develop

- The tool bar above the right sidebar now sits exactly level with the
  photo's toolbar, with the same spacing on both sides of the divider
  between them.

## 1.69.1-dev-develop-regroup — 2026-11-15

### Develop

- The tool bar above the right sidebar now lines up with the photo's
  toolbar (undo, redo, settings) on its left.

## 1.69.0-dev-develop-regroup — 2026-11-15

### Develop

- **Lens & Geometry**: Lens Correction and Geometry are now one panel
  and one button, top to bottom **Lens Profile** (Auto or Manual, the
  lens, Distortion, Vignetting), **Chromatic Aberration** (the profile's
  correction and the manual Red/Cyan and Blue/Yellow sliders, moved here
  from Detail) and **Perspective** (everything Geometry had). Every
  change applies at once and can be undone step by step.
- The tool bar now reads **Adjust, Crop, Lens & Geometry | Blend Pad,
  Zone Color Grading | Masks, Inpaint | Presets**.
- A starred Chromatic Aberration slider or block keeps working from
  Favorites, and a starred Detail section keeps chromatic aberration as
  a favourite of its own.
- The lens panel's Reset also resets the manual chromatic aberration;
  the Adjustments panel's Reset no longer does. In Copy & Paste
  Settings, Chromatic Aberration is listed under Lens & Geometry.

## 1.68.0-dev-develop-regroup — 2026-11-15

### Develop

- The tool bar moved from the narrow strip beside the right sidebar to a
  row **above** it, with bigger icons that share the full width.
- The tools follow the editing workflow: **Presets**; **Crop, Geometry,
  Lens Correction**; **Adjustments, Blend Pad, Zone Color Grading**;
  **Masks, AI**.
- Clicking the highlighted tool no longer closes the sidebar. The top
  bar's switches, the hide-panels shortcut, Lights Out and full screen
  hide it as before.

## 1.67.0-dev-develop-regroup — 2026-11-15

### Develop

- **Favorites** moved into the **Adjustments** panel: an **All /
  ★ Favorites** switch at its top shows either every section or just
  your starred sections, tools and sliders. The separate Favorites
  button in the tool strip is gone.
- The Adjustments header (Auto Adjust, histogram, Customize Panels,
  Reset) and the histogram stay in both views, and the view you chose
  is remembered after a restart.
- Starring, reordering and everything a favourite does on the photo,
  such as placing Relight lights, work as before.

## 1.66.0-dev-develop-regroup — 2026-11-15

### Develop

- The **Adjustments** panel is regrouped to follow the editing workflow:
  **Light, Curves, Color, Look, Light & Atmosphere, Blur, Detail,
  Finish**. Nothing a tool does has changed, and every photo, preset and
  XMP file looks exactly as before.
  - **Light** (formerly Basic) starts with Black & White, then the tone
    mapper, White Balance, the tone sliders (Exposure now at the top)
    and Presence (Clarity, Dehaze, Structure, Centre).
  - **Color** keeps Color Presence, Hue, the Color Mixer and Point
    Color, and Calibration.
  - **Look** holds Color Grading and the LUT.
  - **Light & Atmosphere** holds Relight, Fog, Glow, Halation and Light
    Flares; **Blur** holds Lens Blur, Motion Blur and Gaussian Blur.
  - **Detail** (formerly Details) holds Sharpening, Noise Reduction,
    AI Denoise and Chromatic Aberration; **Finish** holds Vignette and
    Grain. The Effects section is gone.
- Masks show the same sections in the same order, with their section
  names now translated.
- Your layout carries over: a custom section order keeps its order with
  the new sections in place of the old ones, reordered tools keep their
  order, open sections stay open, and every starred section, tool and
  slider stays in Favorites. A starred section whose tools moved
  elsewhere brings those tools along as their own favourites.
- The Copy & Paste Settings dialog follows the new sections.
- Each section's eye now switches only its own tools. An older edit with
  an eye switched off still looks the same; where only some of a
  section's tools are off, its eye is highlighted and those tools are
  dimmed, and a click turns them all back on. Older versions of
  ThisIsRAW ignore the new eyes and show every tool.
- The tone mapper's Reset now resets only the tone mapper; Exposure has
  its own double-click reset. Choosing a LUT switches on only the LUT.

## 1.65.0-dev-zone-advanced-mode — 2026-11-15

### Develop

- **Zone Color Grading** has an **Advanced** switch. It shows
  **Centre** and **Width** for the selected zones: move a zone's centre
  by up to half a zone, or give it its own width instead of the
  Softness. Double-click a slider to reset it. Changed zones carry a
  small tick on the zone scale, also with the switch off, and the
  switch is remembered for every photo.
- Zone presets now also keep each zone's centre and width. Presets
  saved earlier load with every zone in its standard place.
- **Fix:** opposite Luminance settings on neighbouring zones (for
  example Zone V +100 next to Zone VI −100) could make a slightly
  darker grey come out brighter than a lighter one. Tones now always
  keep their order: only in such cases are the luminance shifts reduced
  together, just enough. Every other edit looks exactly as before.

## 1.64.1-dev-zone-presets — 2026-11-15

### Develop

- **Zone Color Grading** presets: a photo with an unchanged preset no
  longer shows that preset as modified (\*) after the app is restarted,
  for the built-in and your own presets alike.

## 1.64.0-dev-zone-presets — 2026-11-15

### Develop

- **Zone Color Grading** has its own presets, like the Orbit Blend
  Pad: a bar at the top of the panel saves the whole look (grades,
  Softness, Protect, Smoothing and Amount) under a name. Loading one
  replaces the photo's grading and switches the tool on; change it and
  **Update** the preset, or save it as a new one.
- Four starter looks are included: **Selenium**, **Sepia**, **Split
  Tone** and **Platinum**. Change, rename or delete them like your own.
- Presets can be renamed, deleted, and exported or imported as JSON
  files.

## 1.63.0-dev-zone-mask-smoothing — 2026-11-15

### Develop

- **Zone Color Grading** has a **Smoothing** slider (0–4). On grainy
  photos, neighbouring pixels of the same surface could fall into
  different zones and take different colours, so the colour looked
  speckled; Smoothing picks each pixel's zone from its surroundings, so
  the colour stays even. The photo itself is not blurred, and brightness
  and black and white stay as they were.
- The Alt/Option preview shows where the colour goes with smoothing.
  Edits made before keep their look (Smoothing 0).

## 1.62.0-dev-zone-mask-preview — 2026-11-15

### Develop

- **Zone Color Grading** can show where it colours: hold **Alt**
  (**Option** on macOS) over a zone on the scale, and the photo shows that
  zone's area in red, like a mask overlay, stronger where the zone gives
  more of its colour. Over a row in the **Grades** list it shows all of
  that grade's zones together.
- The preview follows Softness and Protect, so you see exactly how a
  zone fades into its neighbours. It works for zones without a colour
  too, and changes nothing.

## 1.61.0-dev-zone-grading-phase-3 — 2026-11-15

### Develop

- **Zone Color Grading** shows which zone you are pointing at: with its
  panel open, a small label beside the cursor on the photo names the
  zone under it and its lightness, for example "Zone VI · L 0.62", and
  that zone is outlined on the zone scale.
- The label reads the tones before the grading, exactly as the pipette
  does, so it always names the zone a click would pick. It works with
  the pickers on or off and changes nothing.

## 1.60.0-dev-zone-grade-visibility — 2026-11-15

### Develop

- **Zone Color Grading**: each grade in the **Grades** list has an eye
  that hides or shows it. A hidden grade keeps its settings but has no
  effect on the photo; its row is dimmed and its band on the scale is
  faded, and it no longer counts as an overlap.
- Moving the wheel on a hidden grade shows it again. Hiding and showing
  are undo steps, and the choice is saved with the edit.
- **Fill between** reads its end colours from the grades you can see and
  also clears its zones from hidden grades, so the ramp stays exact when
  they are shown again.

## 1.59.0-dev-zone-color-pickers — 2026-11-14

### Develop

- **Zone Color Grading** now works in **grades**: select one or more
  zones (on the scale, with the pipette or with a rectangle), move the
  wheel, and that selection becomes a grade with its own colour,
  strength and luminance. Make another selection and colour it: it
  becomes a second grade, even when it shares zones with the first.
- Grades that share zones **add up** there: two similar colours
  strengthen each other, opposite colours soften towards neutral, and
  luminance shifts add. Each grade keeps its own settings.
- Overlaps are marked: the scale shows each grade's colour side by side
  with a layers icon on shared zones, and the **Grades** list shows
  "Overlaps …" under every grade that shares zones.
- Click a grade in the list to select it and edit it on the wheel; ×
  removes it.
- **Fill between** now creates one gradient grade on the zones between
  the two ends, replacing other grades there, so the ramp looks exactly
  as before.
- Edits made with earlier versions open unchanged: each run of zones with
  the same settings becomes a grade.

## 1.58.0-dev-zone-color-pickers — 2026-11-14

### Develop

- **Zone Color Grading** has two pickers in its header that choose zones
  from the photo itself:
  - **Pick a zone** (pipette): click the photo to select the zone of the
    tones under the cursor. Shift-click selects every zone from the
    current one to the clicked one; Cmd/Ctrl-click adds or removes a zone.
  - **Pick zones in an area**: drag a rectangle over part of the photo,
    such as a sky or a face, to select every zone it contains. Zones with
    only a few stray pixels in the rectangle are left out, and the wheel
    shows the zone that fills most of it. Hold Shift or Cmd/Ctrl to add
    the zones to the current selection.
- Both pickers read the tones as they are before the grading, so a photo
  that is already graded picks the same zones. They stay on until clicked
  again, Escape is pressed or another panel is opened.

## 1.57.5-dev-zone-tint — 2026-11-14

### Develop

- **Zone Tint** is now called **Zone Color Grading**.
- Each zone also has a **Luminance** slider, under the colour wheel, that
  brightens or darkens that zone's tones by up to half a zone, with or
  without a colour. Neighbouring zones blend smoothly and the tones always
  keep their order, so a lifted zone never jumps above a lighter one.
  Lifting Zone 0 gives faded blacks; the Protect slider only limits
  colour, not luminance.
- The scale shows each zone's grey after its luminance, and the list
  below (now **Adjusted zones**) shows luminance too. **Fill between**
  blends luminance along with colour, and **Amount** scales both.
- Moving one setting on the wheel for several zones now changes only that
  setting, so each zone keeps its own values for the others.

## 1.57.4-dev-zone-tint — 2026-11-14

### Develop

- **Zone Tint** now works on colour photos too, as a colour grade by
  tonal zone: each zone's colour shifts the colours already there, and
  the brightness stays the same. On Black & White photos it tones as
  before. A tint set in Black & White stays when you switch back to
  colour.
- A photo whose Zone Tint has no colour left no longer counts as edited.

## 1.57.3-dev-zone-tint — 2026-11-14

### Develop

- **Zone Tint** has a new **Amount** slider that makes the whole tint
  weaker or stronger, up to double, without changing the colours you set
  for each zone. Edits made before keep their look.
- **Fill between** blends a colour across a range of zones: colour the
  first and last zone, Shift-click to select the range, pick a curve
  (Linear, Soft or Ease in, as on the Orbit Blend Pad) and fill. The
  zones in between move from one end's colour and strength to the
  other's; opposite colours, like cool shadows and warm highlights, meet
  in a soft neutral. Each filled zone can still be changed on its own.

## 1.57.2-dev-zone-tint — 2026-11-14

### Develop

- **Zone Tint** zones now stand as an upright scale beside the colour
  wheel, X at the top and 0 at the bottom, so every zone name stays
  readable however narrow the sidebar is. Each zone's colour shows as a
  band along the scale's edge.
- A new **Tinted zones** list below the sliders shows every zone that has
  a colour, with its hue and strength; neighbouring zones with the same
  colour share one line, such as "Zones II–IV". Click a line to select
  those zones, or its × to remove their tint.

## 1.57.1-dev-zone-tint — 2026-11-14

### Develop

- **Zone Tint** has moved out of the Adjustments panel into its own
  panel in the right toolbar, under the Orbit Blend Pad. On a colour
  photo it offers a Black & White switch to get started; its eye and
  reset buttons sit in the panel header.
- The zones are now one continuous grey ramp from 0 to X: each zone's
  colour shows as a band along the top, the selected zones are
  underlined, and the zone numbers sit below the ramp where they are
  easy to read. A selection of neighbouring zones is named as a range,
  such as "Zones IV–VII".

## 1.57.0-dev-zone-tint — 2026-11-14

### Develop

- New **Zone Tint** section for Black & White photos: give each of the
  11 Zone System zones, from 0 (black) to X (white), its own colour
  without changing the photo's tones. It shows up below the other
  sections while Black & White is on.
- Click a zone to colour it. Shift-click selects a range of zones and
  Cmd/Ctrl-click adds or removes one, so one colour can go on several
  zones at once; each zone can still be changed on its own later.
- Pick the colour and its strength on a colour wheel. Neighbouring zones
  blend smoothly, **Softness** sets how far each zone reaches, and
  **Protect** keeps the deepest blacks and brightest whites neutral.
- The tint stays even inside masks set to a blend mode. It is saved with
  the edit, in XMP, copy/paste and presets; the section's eye turns it
  off for a quick before and after.

## 1.56.2-dev-editor-copies — 2026-11-14

### External editors

- **Open in** now handles every way an editor saves. A Save As under
  another name or format (for example a JPEG next to the TIFF, or a second
  TIFF version) appears beside the original under the name you chose,
  and the first copy is kept too.
- Each saved image keeps its own copy, and saving it again updates only
  that copy. Switching between formats no longer creates extra
  `-Edit-2` files.
- Several saves made at the same moment are all picked up.

## 1.56.1-fix-constrain-crop-perspective — 2026-11-14

### Develop

- **Constrain Crop** no longer changes how strongly a perspective
  correction straightens. It now only zooms the corrected photo enough to
  hide the empty borders, so turning it on or off keeps vertical lines
  exactly as straight as before.
- Auto and Vertical now give the same correction with Constrain Crop on
  or off.
- **Note for existing edits** with a perspective correction and Constrain
  Crop turned on: they now look different.
  - A Manual Transform Vertical or Horizontal correction now straightens
    exactly as set on the sliders; before, the zoom made it stronger.
  - An Auto or Vertical result saved with Constrain Crop on may now look
    under-corrected; click Auto or Vertical again to redo it.
  - Their Library thumbnails update when the photo is edited again or the
    thumbnail cache is cleared.

## 1.56.0-dev-orbit-blend-pad — 2026-11-13

### Develop

- **Orbit Blend Pad blend modes**: a new Mode setting next to Shape.
  - **Axis** works as before: each tool along its own line, full at its
    dot, nothing at the centre, its reverse on the far side.
  - **Normalized** crossfades between the tools by closeness. The shares
    always add up to the whole, so the pad is never neutral; on a tool's
    dot only that tool counts.
  - **Polar**: the direction from the centre mixes the two neighbouring
    tools, and the distance from the centre sets the strength. The centre
    is neutral.
- Pad presets keep the mode. Existing pads stay in Axis mode.

## 1.55.0-dev-orbit-blend-pad — 2026-11-13

### Develop

- **Orbit Blend Pad**: each tool card now remembers its value for every
  tool it has had. Switch Exposure to Contrast and back, and Exposure gets
  its earlier value again instead of a converted one.
- New pads now start with **Exposure +0.50** at the top, **Whites +25** at
  the bottom right and **Blacks −25** at the bottom left. Existing pads and
  presets are unchanged.

## 1.54.1-dev-orbit-blend-pad — 2026-11-13

### Develop

- **Orbit Blend Pad presets**: the preset picker no longer forgets the
  loaded preset's name when you switch to another panel and back. The
  name now also stays after reopening the photo or restarting, and comes
  along when you copy the pad to another photo.

## 1.54.0-dev-orbit-blend-pad — 2026-11-13

### Develop

- **Orbit Blend Pad**: each tool's label now always shows what the tool
  gives right now ("now +75"), followed by its value at the dot. The tool
  cards show the same, and "Target" is now called "At the dot".
- Select a tool (click its dot or its card) to see its line drawn from the
  dot to the opposite side, with the value it gives at the far end.
- New **Reverse on the opposite side** switch per tool. On (as before),
  the far side gives the opposite; off, the tool fades to nothing at the
  centre and stays off beyond it, so a tool that should only darken never
  brightens.

## 1.53.0-dev-orbit-blend-pad — 2026-11-13

### Develop

- **Orbit Blend Pad presets**: save the pad under a name and load it on
  any photo. With the puck position included, a preset is a finished
  look; without it, it is a set of tools to explore, starting at the
  centre. Presets can be updated, renamed and deleted, and exported or
  imported as JSON files, one or all at once. They hold only the pad;
  regular presets still include the pad as part of a whole look.

## 1.52.0-dev-orbit-blend-pad — 2026-11-13

### Develop

- **Orbit Blend Pad shapes**: choose a circle, triangle, square,
  rectangle, pentagon or hexagon. Tools keep their place along the edge
  when the shape changes, and every tool still reaches its full target at
  its anchor and its full reverse on the opposite edge, even where that
  edge is closer to the centre.
- Sliders the pad moves now also show the combined value in brackets next
  to their own value, e.g. **[60] 20**.

## 1.51.0-dev-orbit-blend-pad — 2026-11-13

### Develop

- **Orbit Blend Pad**: add up to 8 tools (they appear in the largest free
  space on the circle), drag a tool's dot along the edge to move it, and
  give each its own curve (Linear, Soft, Ease in), mute it or remove it.
  A faint ring marks where each tool's reverse sits.
- New tools on the pad: **Gaussian Blur, Glow, Light Flare and Grain**.
  The pad's values combine with these sliders too, so the reverse side
  can also reduce them.
- **Bake into sliders** writes the pad's values into the sliders and
  centres the puck, so the photo looks the same without the pad.
- Sliders the pad moves show a small mark where the photo's value really
  is.
- **Gaussian Blur** is now available for the whole photo in Effects, as
  it already was in masks.

## 1.50.0-dev-orbit-blend-pad — 2026-11-13

### Develop

- New **Orbit Blend Pad** tab: three tools sit on a circle, and dragging
  one puck blends them all at once. Moving toward a tool brings it to its
  target, moving away reverses it, and the centre leaves the photo as the
  sliders set it. Choose each tool (Exposure, Contrast, white balance,
  Saturation, Clarity, Dehaze and more) and its target, set the overall
  Amount, or switch the pad off. Hold Shift for finer moves, nudge with the
  arrow keys, and double-click the puck to centre it. The pad is saved with
  the edit and travels with copy/paste, presets and XMP.

## 1.49.0-dev-orbit-blend-pad — 2026-11-13

### Develop

- Groundwork for the upcoming **Orbit Blend Pad**, a control that blends
  several sliders by dragging one point: edits can now carry a blend pad,
  and previews, exports, thumbnails and XMP sync all apply it. The pad's
  panel follows in a later version, so nothing changes on screen yet.

## 1.48.1-fix-subject-mask-box — 2026-11-13

### Develop

- **AI subject masks** now stay inside the box you draw: the mask ends at
  the box edge with a short soft fade instead of spilling onto nearby
  objects, also on a rotated photo. Masks made before keep their shape.

## 1.48.0-dev-edit-in-borrowings — 2026-11-13

### Library

- **Open in** (external editors): a save the editor writes into a subfolder
  of its working folder, as some editors do when exporting, is now picked
  up like any other save.
- When an external editor quits with an error right after it was started,
  ThisIsRAW now says so and stops waiting for a save, instead of keeping
  the edit open for a week.

## 1.47.0-dev-quick-wins — 2026-11-13

### Develop

- **Auto Lens Correction** in the right-click Productivity menu turns on
  automatic lens correction (profile, distortion, chromatic aberration and
  vignetting) for the photo, or for every selected photo in the Library,
  without touching their other adjustments. Auto Adjust now has its own
  icon, so the two are easy to tell apart.
- Fixed-lens cameras such as the Ricoh GR and Fujifilm X100 now get their
  lens profile in Auto lens correction, also when the camera writes no lens
  name. Such photos edited in Auto before may now show the correction.
- **Crop**: hold Ctrl (Cmd on macOS) while dragging a handle to resize the
  crop from its centre, scroll with Ctrl/Cmd to zoom the frame in or out
  around the pointer, and Ctrl/Cmd+drag outside the frame to move it. A new
  **Center** overlay marks the middle of the frame.

### Interface

- Double-click a panel divider to reset that panel to its default size.
- Shortcuts on punctuation keys (such as `[`, `]` and `\`) follow the
  symbol of your keyboard layout, and the number row still sets ratings on
  layouts that type punctuation there.

## 1.46.1-fix-lensfun-db — 2026-11-13

### Develop

- **Lens Correction**: updated lens profile database with many new cameras
  and lenses (among them OM System, Nikon Z, Sigma, Tamron, Fujifilm,
  Canon RF, Sony, Leica and Panasonic) and corrected entries for some
  Sony and Tamron lenses.

## 1.46.0-dev-reorder-favourites — 2026-11-12

### Develop

- **Favorites**: a new Favorites tab (star icon) in the Develop tool strip
  collects the sections, tools and sliders you use most. Hover a section
  title, a tool's heading or a slider's label and click the star that
  appears, or right-click it and choose Add to Favorites. Drag the
  favorites into any order; they change the same values as in
  Adjustments, with the same undo history and Speed Edit.
- **Customize Panels**: reorder the adjustment sections (Basic, Curves,
  Color, Details, Effects) and the tools inside each one by dragging, from
  the new button in the Adjustments header or from a section's right-click
  menu. Reset to Default restores the original order. The order applies to
  masks too.
- The adjustment sections you leave open now stay open after a restart.

## 1.45.0-dev-small-items — 2026-11-11

### Develop

- Basic panel labels follow RapidRAW: **EV Shift** is now called
  **Exposure**, and the former **Exposure** slider is now **Brightness**,
  placed below Blacks. Edits are unchanged.
- **Relight**: turning it on selects the first light, or adds one if there
  is none, so you can place it right away. New edits start with Ambient at
  −50 and new lights at intensity 40; existing edits look as before.

### Export

- With **Include EXIF metadata** on, TIFF exports now keep the photo's EXIF
  just like JPEG exports: image description, white balance, metering,
  sub-second times, serial numbers and more, with non-English text intact.
  Turning on GPS removal still removes the location.
- Denoised, negative-converted, panorama and HDR images now carry the
  source photo's EXIF, so other applications see the camera, lens and
  capture details.
- New `{ss}` filename token for the capture time's seconds.

## 1.44.0-dev-mask-glow-color — 2026-11-11

### Masks

- **Glow and Halation colours in masks**: a mask's Glow now has its own
  Hue and Saturation, and its Halation its own Hue. Until you move them, a
  mask follows the photo's colours; double-click a slider to make it
  follow the photo again. Where a mask's glow overlaps the photo's, the
  colours blend by their amounts.
- Masks made before this version look exactly as before.

### Speed Edit

- Glow Hue, Glow Saturation and Halation Hue can be chosen as Speed Edit
  sliders in Settings.

## 1.43.1-fix-live-mask-overlay — 2026-11-11

### Masks

- The red mask overlay now stays on screen while you shape a mask and
  follows the drag, as in Lightroom Classic: the Luminance and Depth range
  bars, Tolerance, Grow, Feather and Global Feather. Dragging a mask's
  adjustment sliders still hides it so you can judge the effect.

## 1.43.0-dev-point-color — 2026-11-11

### Develop

- **Point Color**, as in Lightroom Classic: switch the Color Mixer to
  Point Color, turn on its pipette and click a colour in the photo. Each
  click adds a point (up to eight per photo) that changes only the colours
  close to the one you picked.
- For the selected point, Hue Shift, Sat Shift and Lum Shift change those
  colours, and Variance widens or narrows how many similar colours follow.
- Refine the picked colour by dragging in the hue and saturation field or
  the luminance strip beside it. A pair of swatches shows the colour
  before and after.
- Hue Range, Saturation Range and Luminance Range bars set exactly which
  colours are affected, with soft edges. Turn on Visualize Range to see
  the selected point's colours while everything else turns grey.
- Point Color applies to the whole photo; masks keep the Color Mixer.

## 1.42.0-dev-luminance-range-bar — 2026-11-11

### Masks

- **Luminance range bar**, as in Lightroom Classic: a Luminance mask now
  has a dark-to-light bar. Drag its two lower handles to set the tones
  that are fully selected, drag the upper handles to soften the edges of
  the range, or drag the middle to move the whole range. Click the
  title to reset it to every tone.
- Clicking the photo with a Luminance mask sets the range around the
  tone you clicked, which you can then refine on the bar.
- Luminance masks made before this version keep their Tolerance slider
  and look unchanged; clicking the photo switches them to the range bar.

## 1.41.6-dev-rr-gap — 2026-11-11

### Fixes

- **Depth masks no longer outline near objects or the photo's edge.** A
  depth range in the middle distance used to also select a thin line
  around everything in front of it (such as a branch against rocks) and a
  line along the top or side of the photo. New Depth masks now separate
  near and far cleanly at object edges. Depth maps for Lens Blur, Fog and
  Motion Blur generated from now on are also more accurate along the
  photo's edges. Existing masks and maps are unchanged until they are
  regenerated.

## 1.41.5-dev-rr-gap — 2026-11-11

### Fixes

- **Depth masks cover distant areas fully.** A new Depth mask now masks
  its whole depth range at full strength, so a picked background (for
  example a far waterfall) is fully selected instead of only faintly.
  Depth masks made before this version keep their earlier look, where
  strength fell off with distance.

## 1.41.4-dev-rr-gap — 2026-11-11

### Fixes

- **Picking a depth no longer zooms the photo.** A click on the photo with
  a Depth mask selected only sets the depth range, as with Color and
  Luminance masks. Pan with the middle mouse button while picking.

## 1.41.3-dev-rr-gap — 2026-11-11

### Improvements

- **Depth masks pick their range with a click.** A new Depth mask now
  starts on the nearest part of the photo instead of a middle band that
  barely covered the foreground. Click the photo, as with Color and
  Luminance masks, and the depth range centres on that spot with soft
  fades; click again to pick another depth. The Depth Range bar and the 3D
  view still fine-tune it, and double-clicking the bar returns to the
  nearest range. Existing depth masks are unchanged.

## 1.41.2-dev-rr-gap — 2026-11-11

### Fixes

- **Motion Blur on Auto no longer jumps between looks** on a mask that is
  mostly a fade, such as an AI mask with a Linear gradient subtracted. A
  one-step change (for example the gradient's opacity from 92 to 93) could
  switch between a sharp wall and a grey smear. Auto now blurs such masks
  evenly, with the strength following the fade. Moving Subject and Panning
  can still be chosen by hand.

## 1.41.1-dev-rr-gap — 2026-11-11

### Fixes

- **Motion Blur in a mixed mask fades smoothly.** When an AI mask is
  combined with a Linear, Radial or Brush component (for example an
  inverted Foreground minus a Linear gradient), the blur now follows the
  gradient instead of stopping at a hard line. The same applies to Color
  and Luminance components and to components below full opacity. AI
  outlines stay crisp. Existing Motion Blur edits on such masks change
  accordingly; masks made only of AI components look the same as before.

## 1.41.0-dev-rr-gap — 2026-11-10

### Develop

- **Color Mixer pipette** (from RapidRAW 1.6.9): turn it on, then click a
  spot in the photo and drag up or down. Every colour band found there
  moves together, in the tab you have open (Hue, Saturation or
  Luminance). Double-click a spot to reset its bands.
- **Tone Curve pipette**: click a tone in the photo and drag up or down to
  brighten or darken that tone in the active channel. A point is added to
  the curve (or the nearest one is moved); with the parametric curve, the
  slider for that tone's region moves. Double-click to remove the point or
  reset the region.
- Both pipettes work in masks, and Shift or Alt makes the drag finer.
  Escape turns a pipette off.
- The pipette cursor is a crosshair with an up/down arrow, as in Lightroom
  Classic.
- **Expanded Color Mixer:** the Sliders button shows all eight colour
  bands at once for Hue, Saturation or Luminance.

## 1.40.0-dev-rr-gap — 2026-11-10

### Develop

- **Motion Blur** has a new engine (from RapidRAW 1.6.9):
  - **Type:** Linear, Zoom and Spin, plus Smooth in masks.
  - **Highlights:** bright lights keep their brightness as they streak,
    like a real long exposure.
  - The photo's grain is restored over blurred areas, so they no longer
    look smooth next to sharp ones.
  - **Motion** (in AI subject masks): Moving Subject, Panning, Uniform or
    Auto. The subject and the background are separated, so the blur no
    longer leaves halos around the subject.
  - **Depth:** near objects streak more than distant ones, using an AI
    depth map, with its own 3D view.
  - Long blurs stay smooth at any length.
  - The direction dial and typed angle stay as before.
- Photos that already use Motion Blur look different: above an Amount of
  about 20 the new blur is longer, and it brightens highlights by default.
  Adjust Amount or Highlights to taste.

## 1.39.0-dev-rr-gap — 2026-11-10

### Develop

- New **3D depth view** in Lens Blur, Relight, Fog and AI depth masks (from
  RapidRAW 1.6.9). It shows the photo as a 3D scene built from its depth
  map, with the effect applied:
  - **Lens Blur:** the in-focus range and its fades as planes in depth.
    Drag a plane to move it, drag the range to shift it, or click a spot in
    the scene to focus there.
  - **Fog:** the fog over the scene, including its start, feather, density,
    ground fog and colour. Drag the start plane, or click a spot to start
    the fog there.
  - **Relight:** the lights in the scene with their colour, falloff, cone,
    softness and shine. Drag the selected light freely or along one axis,
    including in depth.
  - **AI depth masks:** the selected depth band. Drag its planes like Lens
    Blur's.
  - Drag the background to turn the view, Ctrl/Cmd+scroll to zoom,
    Ctrl/Cmd+drag to pan, and double-click to switch between the default
    and a side view.
- The 3D view is a preview of the settings: edits render exactly as before.

### Fixes

- Choosing a Relight light type from its list no longer turns off placing
  lights on the photo.
- Lens Blur's depth range shows the fade the photo is actually rendered
  with for edits that never changed it (15, not 20).

## 1.38.11-dev-rr-gap — 2026-11-10

### Fixes

- Sorting by file name now puts numbers in order: `IMG_2` comes before
  `IMG_10`, and a folder of numbered frames no longer sorts as 1, 10, 11, 2.
- OM System and Olympus ORF files could open with the wrong white balance,
  black level, or crop. They now read these values from the right part of
  the file.
- Updated RAW decoder (from RapidRAW 1.6.9): support for the OM SYSTEM PEN,
  Sony A7R VI and RX10 V, Panasonic DC-L10, and Leica SL3-P; correct colours
  for the Olympus E-M1X; correct white balance for the Canon EOS-1D and
  1Ds; correct orientation for Fujifilm SuperCCD cameras; fixed black levels
  for some Panasonic RW2 and linear DNG files; fixed crops of Canon mRAW and
  sRAW files; and fixes for some lossless-JPEG-compressed DNGs.

## 1.38.10-fix-perf — 2026-11-10

### Fixes

- Hidden `._` files that macOS writes beside photos on memory cards,
  external drives and network shares no longer appear as broken photos in
  the Library, imports or keyword searches.

### Under the hood

- The temporary timing logs of the measurement builds are removed.

## 1.38.9-fix-perf — 2026-11-10

### Performance

- The preview updates faster while a slider moves: the detail blurs behind
  sharpening, clarity, structure, dehaze and the tone controls are now
  computed once per photo and view instead of on every slider step. The
  image looks exactly the same.

### Under the hood

- This build still records timing in the log for measurement.

## 1.38.8-fix-perf — 2026-11-10

### Under the hood

- Third measurement build: the log records the cost of each image
  processing step while a slider moves. Previews may update slightly more
  slowly in this build. No change to editing.

## 1.38.7-fix-perf — 2026-11-10

### Under the hood

- Second measurement build: the log also records how long the graphics
  card takes for each preview while a slider moves. No change to editing.

## 1.38.6-fix-perf — 2026-11-10

### Under the hood

- Measurement build: the editor records render and preview timings in its
  log so slider responsiveness can be profiled. No change to editing.

## 1.38.5-fix-perf — 2026-11-09

### Fixes

- Drop-down lists are no longer cut off by the panel they are in. They open
  below or above, wherever there is more room, and use the available
  window height, so the mask **Blend Mode** list shows all modes without
  scrolling in a normal-sized window.

## 1.38.4-fix-perf — 2026-11-09

### Under the hood

- Internal cleanup of the Masks and AI panels, tone curves, lens
  correction, sorting, and keywords. Nothing looks or works differently.

## 1.38.3-fix-perf — 2026-11-09

### Performance

- Editing photos with brush or AI masks is lighter: mask images the app
  already has are no longer copied and sent again for every preview and
  mask overlay, and masks are recognized from the cache without being
  re-encoded each time.

### Fixes

- Settings changed in quick succession are now always saved in the order
  you made them. Before, a change made while image stacks were being
  written to XMP could be overwritten on disk by the older settings.

## 1.38.2-fix-perf — 2026-11-09

### Performance

- The window no longer freezes while ThisIsRAW saves your edits, draws a
  mask overlay, renders the Before view or preset previews, runs Auto
  Adjust, or rates, labels, renames, copies, or duplicates photos. That
  work now runs in the background, still in the order you started it.
- Showing the Before view uses less memory on large RAW files.
- Adjusting the photo in Crop no longer starts a new background render for
  every change; only the latest one is drawn, so older frames can no longer
  flash up.

### Reliability

- Edit sidecars (`.tirdata`) and XMP files are now replaced in one step, so
  a crash, power loss, or full disk while saving can no longer leave them
  cut off.

## 1.38.1-fix-perf — 2026-11-09

### Performance

- Previews update with less overhead while you move a slider: settings are
  no longer read from disk for every preview, and each finished preview
  updates the screen once instead of twice.
- The AI connector is only checked when an address is set, and a newly
  entered address is checked right away instead of within 10 seconds.

## 1.38.0-fix-tweaks — 2026-11-09

### Develop

- The histogram now has **clipping indicators** in its top corners, like
  Lightroom Classic: the left one for shadows, the right one for highlights.
  They stay grey while nothing clips, turn white when all colours clip, and
  show the colour of the clipped channels otherwise (for example red when
  only red highlights clip). Click one to turn the clipping warning on the
  photo on or off.
- The histogram is no longer distorted by the red and blue clipping warning
  while it is shown.

## 1.37.2-fix-tweaks — 2026-11-09

### Develop

- Effects no longer has a **Creative** group. **Glow**, **Halation**, and
  **Light Flares** each have their own section with a heading, like Fog and
  LUT, and their strength slider is called **Amount**.

## 1.37.1-fix-tweaks — 2026-11-09

### Develop

- In Effects → Creative, **Glow**, **Halation**, and **Light Flares** are
  now spaced apart, so each effect's colour sliders are easy to tell apart.

## 1.37.0-fix-tweaks — 2026-11-09

### Develop

- **Crop:** double-click inside the crop frame to keep the crop and close
  Crop, like pressing Enter (as in Lightroom Classic).
- **Glow** now has a colour: **Hue** and **Saturation** below the Glow
  slider. At Saturation 0 the glow keeps the photo's own colours, as before.
- **Halation** now has a **Hue**. It starts at the familiar red-orange.
- **Fog** has a new **Feather** setting that fades the fog in gently where it
  starts, instead of a hard edge when Start is above 0.
- The mask editor no longer offers **Vignette**. Masks that already use one
  keep the controls so you can change or remove it.
- With Compact panel density, the Adjustments sections (Basic, Curves,
  Color, and so on) have a little more room between them.
- Glow and halation colours and Fog Feather need ThisIsRAW 1.37.0 or newer;
  older versions show those photos with the default glow, halation, and fog.

## 1.36.1-fix-tweaks — 2026-11-09

### Library and Develop

- **Preview Lightroom Edits** is now called **Import Lightroom Edits**.
- Importing Lightroom edits onto a RAW photo now switches it to the
  **Natural** tone mapper, which matches Lightroom's Adobe Standard rendering
  that those edits were made on. Before, a RAW photo without ThisIsRAW edits
  turned to Basic. The switch is listed in the review like any other change.
  Run the import again on photos imported earlier to move them to Natural.
- Imported Lightroom **Exposure** now gives the same number of stops in
  ThisIsRAW. It was 25 % too strong before.

## 1.36.0-dev-info-sort — 2026-11-08

### Library and Develop

- Four switches at the top right are always there, in the Library and in
  Develop: **Info**, **Tagging**, **Export**, and **Develop**. The open
  one is highlighted.
- In Develop, Info, Tagging, and Export show that panel for the photo you
  are editing, which stays on screen. Develop returns to the editing tool
  you used last. The tool strip on the right now holds only the editing
  tools.
- In the Library, **Develop** opens the active photo, like double-clicking
  it.
- The top bar now stays in fullscreen and with native window decorations,
  so the switches, Quick Filter, and Select by never move.

### Develop

- Info, Tagging, and Export in Develop now change and export only the
  photo being edited, even when several filmstrip photos are selected.
- Choosing **Export** in the filmstrip's right-click menu with several
  photos selected opens them in the Library's Export panel.

## 1.35.0-dev-info-sort — 2026-11-08

### Library

- New **Metadata** panel next to the Library grid, like Lightroom Classic:
  file information, camera details, author and copyright, rating and
  labels, the GPS map, and the full EXIF of the active photo, without
  opening it in Develop.
- The **Metadata**, **Tagging**, and **Export** panel buttons moved to the
  right of the title bar. They now show their names, and the open panel's
  button is highlighted. With native window decorations or in fullscreen
  they stay in the bottom toolbar.
- Sorting by Date Taken now keeps RAW+JPEG pairs together. JPEGs, TIFFs,
  and other non-RAW photos were sorted after all RAW photos from the same
  year, even when they were taken at the same moment.

## 1.34.2-fix-demosaic — 2026-11-08

### Develop

- Natural is now the first option in the Tone Mapper switch (Natural,
  Basic, AgX).
- Natural's tuning is preliminary: it is tuned to the shape of Adobe's
  default tone curve and has not yet been measured against Lightroom
  Classic reference exports (still to be provided). How bright Natural
  renders may change once those measurements are made.

## 1.34.1-fix-demosaic — 2026-11-08

### Develop

- Reset Adjustments and the Basic section's Reset now return a RAW photo
  to the Natural tone mapper, like the other Reset commands.

## 1.34.0-fix-demosaic — 2026-11-08

### Develop

- New **Natural** tone mapper next to Basic and AgX. It renders RAW photos
  close to Lightroom Classic's Adobe Standard profile, for every camera:
  more open shadows, and bright skies and highlights that roll off into
  white instead of clipping early, which leaves more room for the
  Highlights, Whites, and Blacks sliders. Colours keep their hue as they
  brighten.
- Natural adds back the exposure a RAW file asks for: the DNG baseline
  exposure, and the exposure the camera held back in highlight-protection
  modes (Fujifilm DR200/DR400, Canon Highlight Tone Priority and Auto
  Lighting Optimizer, Nikon Active D-Lighting and HLG, OM/Olympus
  gradation, Pentax dynamic range expansion).
- RAW photos without edits now open in Natural, and Reset returns a RAW
  photo to Natural. Photos you have already edited keep their tone mapper
  and look exactly as before. Non-RAW images look the same in Natural and
  Basic.
- Natural is also available in Settings → Global Tonemapper Override.
- Natural edits need ThisIsRAW 1.34.0 or newer: older versions show them
  as Basic.

### Library

- Thumbnails keep the same highlight detail as the editor, so bright skies
  in thumbnails match what Develop shows.

## 1.33.0-dev-rr-gap — 2026-11-08

### Develop

- In Crop, Enter keeps your crop and returns to Adjustments.
- In Crop, Escape now undoes this crop session: the crop, aspect ratio,
  straightening, rotation, and flips go back to how they were when you
  opened Crop, and you return to Adjustments. Undo brings the discarded crop
  back. Perspective and other Geometry settings are not affected.
- Escape also works right after you used a slider, without clicking
  elsewhere first.

## 1.32.0-dev-rr-gap — 2026-11-08

### Develop

- The edit history (right-click Undo or Redo) now names each step clearly:
  the controls you changed with their new values, the mask and its changed
  setting, the HSL colour, the curve channel, and the crop ratio.
- Applying a preset, Paste Adjustments, Auto Adjust, and the Reset button in
  the Adjustments panel each get their own history step under their own
  name, so one Undo takes back exactly that action.
- History names stay correct after undoing and making a new edit, and in
  long sessions past 50 steps.
- The history list is wider, wraps long names onto two lines, shows the
  full name on hover, and stays inside the window.

## 1.31.0-dev-rr-gap — 2026-11-08

### Develop

- New **Speed Edit**: hold W, or tap it to keep it on, and drag anywhere on
  the photo to change the slider you used last. Drag right or up to raise
  it, hold Shift for fine steps, and double-click to reset it. A small
  display next to the pointer shows the slider and its value.
- While Speed Edit is on, A and D switch to the previous or next slider, the
  arrow keys change the value one step, R resets it, C and V copy and paste
  a value between sliders, Q and E go to the previous or next photo, and Esc
  turns Speed Edit off.
- Choose which sliders A and D switch between in Settings → Controls →
  Speed Edit, which also shows every Speed Edit key.

## 1.30.16-dev-rr-gap — 2026-11-08

### Develop

- The next and previous photo are prepared in the background while you edit,
  so stepping to them in Develop no longer waits for the photo to load.
  The preparation runs at low priority, stops when you move on, and stays
  within the photo cache size set in Settings.

## 1.30.15-dev-rr-gap — 2026-11-07

### Develop

- Zooming in, opening a portrait after landscape photos, and exporting at
  full size no longer pause while the graphics card prepares its shaders
  again.
- Slider changes show up faster where previews are sent as JPEG (Linux, and
  macOS or Windows with the GPU renderer turned off), and full-size
  previews load faster.

## 1.30.14-dev-rr-gap — 2026-11-07

### Library

- Virtual copies no longer change the original photo's XMP. Their rating,
  color label, and keywords stay with the copy, and opening a copy no longer
  takes over the original's XMP values, as in Lightroom Classic.
- On macOS, Ctrl+click on a thumbnail in the grid, list, or filmstrip now
  adds it to or removes it from the selection, like Cmd+click, instead of
  opening the context menu. Right-click still opens the menu.
- Renaming or deleting a subfolder while viewing its parent in Recursive mode
  no longer leaves the old photos in the grid.
- Culling with "Group similar" turned on now also reports blurry photos, and
  culling works for virtual copies.

### Develop

- Undo right after an edit no longer skips that edit, and the first edit can
  be undone at once.
- Deleting a mask or AI patch with the Delete key can now be undone.
- Opening Crop after switching photos or pasting settings no longer moves or
  shrinks the saved crop.
- Pressing Enter in a slider's number field no longer opens or switches the
  photo. Keyboard shortcuts work again after clicking a checkbox.
- Ctrl-dragging a color wheel on macOS no longer opens the context menu.

### Merge and export

- HDR merge now works with virtual copies.
- A new HDR, panorama, or collage no longer overwrites an earlier one from
  the same photos or inherits its old edits; it gets a numbered name.
- Exporting a virtual copy together with its original now uses each photo's
  own edits.
- Photos too large for the graphics card now report an error instead of
  exporting without edits.
- Lossless JPEG XL export needs far less memory and time; the files are
  somewhat larger.
- The export panel stays visible while a padding or border value is
  invalid, so it can be corrected, and Enter confirms these number fields.
- LUT files whose names contain ".." can be loaded.

### General

- Settings, presets, and albums are saved safely: an interrupted save can no
  longer leave them empty or truncated.
- Opening a photo from the command line with a relative path now works.

## 1.30.13-dev-rr-gap — 2026-11-07

### Library

- Folders of RAW photos on network drives, NAS, and USB disks open much
  faster. ThisIsRAW now reads only the start of each photo for its EXIF and
  embedded preview instead of the whole file.
- Reading EXIF for a large folder no longer slows down thumbnails and
  Develop while it runs.

## 1.30.12-fix-library-scan — 2026-11-06

### Library

- Clicking a folder switches to it at once, even while another folder is
  still loading. The folder is selected in the folder list right away, and
  the previous folder's photos no longer stay on screen.
- Folders you opened earlier in the session appear instantly. In Recursive
  mode, a subfolder of the folder you are viewing appears instantly too.
- Ratings, keywords, and EXIF of a folder you return to no longer reset and
  load again; only changes are picked up.
- Leaving a folder stops scanning it, so the folder you open next loads
  faster.
- EXIF that ThisIsRAW has already read is not read from the photos again.

## 1.30.11-fix-library-scan — 2026-11-06

### Library

- Opening a folder no longer scans it twice. The second scan, which also
  re-read the folder's metadata and EXIF from the start, is gone, so large
  folders and folders with subfolders open faster.
- Thumbnails that are already loading are no longer requested again each
  time ratings or EXIF arrive, and the thumbnail progress count stays
  accurate.
- On hard disks, thumbnails that are already cached no longer read the
  original photo again.

## 1.30.10-fix-lo — 2026-11-06

### Develop

- Stepping to another photo keeps the current photo on screen until the next
  one is fully rendered, then switches with a short fade. There is no blank
  screen and no unedited preview in between.

### Lights Out

- The **Lights Out border** fades out and in with the photo when you step
  to another one.
- Lights Dim and Lights Out use less processing power while the screen is
  idle.

## 1.30.9-fix-lo — 2026-11-06

### Lights Out

- In Develop with **Lights Dim** or **Lights Out**, stepping to another photo
  no longer shows an unedited, low-resolution preview first: the photo
  appears once it is fully rendered with all its edits.

## 1.30.8-feature-lights-out — 2026-11-06

### Lights Out

- The **Lights Out border** now appears only around the photo in Develop.
  The Library and Culling show just the photos on the Lights Out background.

## 1.30.7-feature-lights-out — 2026-11-06

### Lights Out

- The **Lights Out border** can now be up to 128 px wide (new sizes 48, 64,
  96, and 128 px).
- In the Library grid, the border no longer shows black stripes or covers
  parts of neighboring thumbnails: the borders of adjacent photos merge into
  one even frame.

## 1.30.6-feature-lights-out — 2026-11-06

### Lights Out

- The **Lights Out border** now appears on all sides at once when you step
  to a photo that is still loading.

## 1.30.5-feature-lights-out — 2026-11-06

### Lights Out

- Stepping to the next photo in Lights Out no longer shows gray bars beside
  it while it loads: the darkness fits the photo from the first moment.

## 1.30.4-feature-lights-out — 2026-11-06

### Lights Out

- The **Lights Out frame** setting is gone: the whole screen around the
  photo now darkens, so it no longer added anything.
- At Fit zoom the photo shrinks just enough to keep the **Lights Out
  border** fully visible, even with the panels hidden.

## 1.30.3-feature-lights-out — 2026-11-06

### Lights Out

- New **Lights Out border** setting in **General**: draw a border of 1 to
  32 px around the photo in Lights Out, in black, gray, or white, for example
  a white border on a black screen. The frame preview shows it.

## 1.30.2-feature-lights-out — 2026-11-06

### Lights Out

- On macOS, notification banners no longer appear on top of Lights Dim or
  Lights Out.
- The thin light line along the window edge and the uncovered window corners
  are gone in Lights Dim and Lights Out.

## 1.30.1-feature-lights-out — 2026-11-06

### Lights Out

- **Lights Dim** and **Lights Out** now darken the entire screen, like
  Lightroom Classic: the desktop, other monitors, and on macOS the menu bar
  and Dock fade together with the interface.
- Lights Dim still lets you click anything on screen. Lights Out also blocks
  clicks outside the app window.
- Switching to another app, or opening a system dialog, turns Lights Out off;
  it stays off when you come back.

## 1.30.0-feature-lights-out — 2026-11-05

### Lights Out

- **Lights Out** now works like Lightroom Classic. Press **L** to go from
  Normal to Lights Dim to Lights Out: everything except your photo fades
  darker while the panels and the photo stay exactly where they are.
- In the Library, all thumbnails stay lit; select two or more photos and only
  those stay lit. In Develop only the photo you are editing stays lit.
- Lights Dim keeps the interface usable. Lights Out covers it completely and
  ignores clicks outside the photo.
- New settings in **General**: **Lights Dim level** (50–90 %) and **Lights Out
  screen color** (black, dark gray, medium gray, light gray, or white).
- The **Lights Out frame** now sets the minimum distance between the photo and
  the window edges. Hide the panels with **F** to see your photo framed.
- Lights Out no longer switches the window to fullscreen or rearranges the
  interface.

## 1.29.2-fix-top-bar — 2026-11-05

### Library and Develop

- **Quick Filter** and **Select by** in the top bar now start at the left,
  in line with the rating stars in the bottom toolbar.

## 1.29.1-fix-top-bar — 2026-11-05

### Develop

- **Open in** is now also available when you right-click the image you are
  editing, so you can send it to Photoshop, Photo Craft, or another external
  editor without going back to the Library.

### Library and Develop

- **Quick Filter** and **Select by** moved from the bottom toolbar to the top
  bar, right-aligned with the main view. Both stay open while the window is
  wide enough and fold back into their buttons only when space runs out.

## 1.29.0-fix-geometry — 2026-11-04

### Geometry

- New **Guided Perspective**, from RapidRAW, replaces Guided Transform. Draw
  guides directly on the image along edges that should be vertical or
  horizontal, and see the correction live. Drag a guide's ends to refine it.
- Any combination of up to two vertical and two horizontal guides is
  straightened exactly, including all four at once. Two guides of the same kind
  can also simply level a tilted photo.
- When you finish, the photo is cropped to the largest area without empty
  borders, keeping a fixed aspect ratio if one is set.
- **Manual Transform** sliders now fine-tune on top of the guides instead of
  replacing them.
- Photos edited with Guided Transform keep their look.

## 1.28.4-fix-geometry — 2026-11-04

### Geometry

- **Auto**, **Level**, and **Vertical** no longer let a few strong edges,
  such as the splayed legs of stacked chairs, outweigh the real verticals
  and horizontals of a scene, which could tilt an almost straight photo.

## 1.28.3-fix-geometry — 2026-11-04

### Geometry

- **Auto** now picks a balanced strength: steep upward shots keep a little
  convergence instead of being pinched at the bottom and losing much of the
  frame. Gentle corrections are still applied in full, and **Auto
  Strength** shows the chosen amount so you can change it.
- **Auto** straightens verticals first and adds a horizontal correction only
  when it keeps them straight, so railings, tabletops, and string lights no
  longer skew the photo.
- **Vertical** still applies the full correction.

## 1.28.2-fix-geometry — 2026-11-04

### Geometry

- Fixed streaks of repeated edge pixels along the borders after a
  perspective correction on photos with a lens profile.
- **Auto**, **Level**, and **Vertical** are much more accurate: they measure
  straight edges precisely, account for lens correction and Constrain Crop,
  and no longer mistake lines receding into the scene (a street, a
  tabletop) for tilted horizontals.
- **Vertical** and **Auto** now work on photos rotated a quarter turn.
- New **Auto Strength** slider after Auto or Vertical: 100 % straightens
  fully; lower values keep some convergence for a more natural look.
  Leveling always stays complete.
- **Guided** now accounts for Scale, Aspect, and Constrain Crop.

## 1.28.1-dev-curves — 2026-11-03

### Tone Curve

- A dot under each channel button shows which curves you have adjusted.
- The Red, Green, and Blue curves are tinted with the colour they add when
  raised and its complement when lowered (cyan, magenta, or yellow), as in
  Lightroom Classic.

## 1.28.0-dev-photocraft-integration — 2026-11-02

### External editors

- Settings → General → External Editors finds an installed Photo Craft and
  offers to add it, set up for 16-bit TIFF.
- Each editor can now have a preferred format (TIFF or JPEG), so **Open
  in** opens it in one click. Editors without one still ask each time.
- **Open in** now lists your editors first; **Original File** follows them.
- The External Editors settings are now translated.

## 1.27.0-dev-photocraft-integration — 2026-11-02

### External editors

- **Open in → Original File** opens a TIFF, JPEG, or other non-RAW photo
  itself in the editor, like Lightroom's **Edit Original**. Saving it
  refreshes its thumbnail. Use it to keep working on an `-Edit` copy
  without making another one.
- Working copies for external editors are removed automatically after 7
  days without a save. Copies already saved beside your photos are never
  removed.
- **Settings → Data Management → Clear External Edit Copies** shows how
  much space the working copies use and removes them.

## 1.26.0-dev-photocraft-integration — 2026-11-02

### External editors

- **Open in** now works like Lightroom's **Edit In**. The copy for the
  editor is prepared in ThisIsRAW's own cache, and appears beside the
  original as `<name>-Edit.tif` (or `.jpg`) only once you save it in the
  editor. Edits you abandon no longer leave files next to your photos or in
  your Library.
- Saving again in the editor updates the same `-Edit` copy and its
  thumbnail, without reloading the whole folder.
- Several photos can be open in external editors at once, and saves made
  while ThisIsRAW was closed are picked up when it starts again.
- The new copy is stacked with its original, as before, when automatic
  stacking is on.

### Fixes

- TIFF exports saved with a `.tif` extension now keep the photo's metadata.

## 1.25.2-dev-photocraft-integration — 2026-11-01

### Fixes

- TIFF exports, including copies opened with **Open in**, now carry an sRGB
  colour profile, as JPEG and PNG exports already did. Photoshop, Photo
  Craft, and other colour-managed apps now show their colours correctly
  instead of guessing the colour space.

## 1.25.1-develop — 2026-10-31

### Fixes

- With the **RAW** or **IMG** filter on, a collapsed stack no longer shows a
  top photo that the filter excludes. The stack now appears as its first
  matching photo; for example, a TIFF export stacked on top of its RAW no
  longer shows up under the RAW filter. The same applies to search and the
  other filters.

## 1.25.0-dev-read-embedded-xmp — 2026-10-30

### Keywords

- Keywords, ratings, and color labels that Lightroom Classic saved inside
  JPEG, TIFF, DNG, and PNG files now carry over to ThisIsRAW. Lightroom
  stores these formats' metadata in the file itself rather than in a
  separate `.xmp` file, which ThisIsRAW previously did not read.
- With **Enable XMP Sync** on, they are picked up when a folder opens, and
  again only after Lightroom changes the file, so keywords you remove in
  ThisIsRAW do not come back. **Read XMP from Folder** always reads them.
- ThisIsRAW does not change these files; your own changes stay in its own
  data.

## 1.24.1-dev-advanced-stack — 2026-10-30

### Fixes

- Auto-Stack by Capture Time now reads the photos' capture times. Before,
  it reported that every photo had no capture time and created no stacks.

## 1.24.0-dev-advanced-stack — 2026-10-30

### Stacking

- **Auto-Stack by Capture Time**, as in Lightroom Classic: choose it from the
  Stacking menu or the new clock button in the bottom bar, set the time
  between stacks (5 seconds to 1 hour), and see how many stacks it will
  create before you confirm. It stacks the selected photos, or every photo in
  the current view when nothing is selected. Photos that are already in a
  stack stay as they are.
- **Stack Selected Photos** now adds to an existing stack: select a stack and
  other photos, and they join that stack instead of breaking it apart.
  Selecting photos from several stacks merges them into one.
- New keyboard shortcuts: **Command+G** (Ctrl+G on Windows and Linux) stacks
  the selected photos, and **Shift+S** moves the active photo to the top of
  its stack. Both can be changed in Settings → Shortcuts.

## 1.23.2-dev-advanced-stack — 2026-10-30

### Fixes

- Stacking photos no longer freezes the app. The freeze could last until the
  background update of the Keyword List had finished, which takes a long time
  on large libraries and network drives.
- Stacking, unstacking, and expanding or collapsing a stack now update only
  the photos whose stack actually changed, instead of every stacked photo in
  the library.

## 1.23.1-dev-gui-tweaks — 2026-10-30

### Interface

- Compact layout: the adjustment sections (Basic, Curves, Color, Details,
  Effects) now have a little space between them, and their titles are larger
  and easier to read.

## 1.23.0-dev-gui-tweaks — 2026-10-30

### Interface

- New **Compact** layout, now the default: the side panels and the top bars
  of the Library and Develop take far less space, similar to Lightroom
  Classic, so you see many more controls without scrolling. Sliders show the
  name, slider, and value on one line, and panel sections are separated by
  slim title bars instead of floating cards. Every control works as before.
- Prefer the previous roomier layout? Choose **Settings → General → Panel
  Density → Comfortable**. The setting applies immediately.

## 1.22.1-dev-advanced-tags — 2026-10-29

### Keywords

- The Tagging panel next to the Library grid now stays open until you hide
  it, also after opening a photo in the editor and after restarting the
  app. Opening Export shows it in place of the Tagging panel; closing Export
  brings the Tagging panel back.

## 1.22.0-dev-advanced-tags — 2026-10-29

### Keywords

- Rename, move, merge, and delete keywords across your whole library.
  Right-click a keyword in the Keyword List and choose **Rename or Move…**
  (type a path such as `places > germany` to move it) or **Delete…**, or
  drag a keyword onto another keyword to move it there. Renaming onto an
  existing keyword merges the two. You first see how many photos will
  change, then the progress, and you can cancel at any time.
- Keywords under the changed keyword follow it, and your keyword sets are
  updated too.
- The Tagging panel is now also available next to the Library grid: click
  the tag button in the bottom bar. Drag photos from the grid onto a keyword
  in the Keyword List to add it to them.
- Consistent English wording: what you add is called a **keyword**, and
  **AI tags** are only the tags the AI suggested. The Tagging panel shows
  them in separate **Keywords** and **AI Tags** sections.

## 1.21.0-dev-advanced-tags — 2026-10-29

### Keywords

- New **Keyword List** in the Tagging panel: every keyword in your library,
  shown as a tree with photo counts and a search box.
  - Tick a keyword to add it to the selected photos, or untick it to remove
    it. A dash means only some of the selected photos have it.
  - Click a keyword to see every photo in your library that has it, or any
    keyword under it.
  - AI tags are listed in their own group, separate from your keywords.
- All Tagging panel sections can now be collapsed, so long tag lists no
  longer push everything else out of view.
- **Current Tags** shows your keywords and AI tags separately. A keyword on
  only some of the selected photos is outlined; click it to add it to the
  rest. Use × to remove a keyword from all selected photos.
- Search the library with `keyword:places>germany` to find photos with that
  keyword or any keyword under it.

### Fixes

- **Clear AI Tags** and **Clear All Tags** now also update the photos' XMP
  files, so the cleared tags no longer come back.

## 1.20.2-dev-advanced-tags — 2026-10-29

### Keywords

- Keyword suggestions no longer come from photos taken around the same time,
  which carried keywords over to unrelated photos from the same shoot. They
  now show keywords you often use together with the ones the photo already
  has, so a photo without keywords shows none until you add one.

## 1.20.1-dev-advanced-tags — 2026-10-29

### Keywords

- Keyword suggestions now depend on the photo: they come from photos taken
  around the same time and from keywords used together with the ones the
  photo already has. Keywords you added elsewhere no longer stay suggested
  on every photo.
- **AI Suggestions** is now its own part of the Tagging panel, with a
  **Suggest with AI** button and its results directly below it, separate
  from the other suggestions.

## 1.20.0-dev-advanced-tags — 2026-10-29

### Keywords

- New **Keyword Suggestions** in the Tagging panel, as in Lightroom Classic.
  They come from keywords you added recently, keywords on photos taken
  around the same time, and keywords used in the folder. Click a suggestion
  to add it.
- **Suggest with AI** looks at the photo and suggests keywords, preferring
  your own keywords (with their hierarchy) when they match. It runs only
  when you click it, in the Tagging panel or in the right-click tagging menu.
  The first use downloads the AI model.

## 1.19.0-dev-advanced-tags — 2026-10-29

### Keywords

- New **Keyword Sets**, as in Lightroom Classic: groups of nine keywords
  shown as a grid in the Tagging panel. Click a keyword to add it to the
  selected photos, or click it again to remove it. A keyword already on some
  of the selected photos is shown with a dashed outline.
- Press Option+1 to Option+9 (Alt+1 to Alt+9 on Windows and Linux) to add or
  remove the matching keyword; Option/Alt+0 switches to the next set. With
  Caps Lock on, the selection then moves to the next photo. All shortcuts can
  be changed in Settings → Shortcuts.
- Create, rename, edit, and delete sets in the Tagging panel. Outdoor,
  Portrait, and Event sets are included to start with.
- Your existing tagging shortcuts become the **My Keywords** set. The
  right-click tagging menu and the Metadata panel now offer the keywords of
  the active set, and the shortcut list in Settings has been removed.

## 1.18.0-dev-advanced-tags — 2026-10-29

### Keywords

- Keywords can now have levels, as in Lightroom Classic. Type `>` between
  levels, for example `places > germany > berlin`. Searching for any level,
  such as "germany", finds the photo.
- Keywords are written to XMP the way Lightroom Classic writes them, with
  the full keyword hierarchy, so Lightroom and other apps show them as
  normal keywords.
- Keywords from Lightroom Classic and other apps, including their hierarchy,
  are read as your own keywords. **Clear AI Tags** no longer removes them.
- Adding or removing a keyword now updates the XMP file right away when XMP
  sync is on. Previously a removed keyword could come back from the XMP file.

### Fixes

- AI tagging now also tags flagged photos. Previously a photo with a flag was
  skipped.

## 1.17.2-fix-tweaks — 2026-10-29

### Fixes

- Black & White photos stay black and white when a mask uses a blend mode
  other than Normal. Previously the masked area could turn back to color.
- The Color panel switch is now always labelled **Black & White**; turning it
  on or off switches black and white on or off.

## 1.17.1-fix-tweaks — 2026-10-29

### Fixes

- The crop rotation handle now sits inside the top of the crop frame instead
  of above it, so it is always visible and easy to grab, even when the photo
  fills the window. It is also larger and stands out on both bright and dark
  photos.

## 1.17.0-dev-motion-blur — 2026-10-28

### Effects

- New **Motion Blur** effect that blurs the photo along a straight line, as
  if the camera or subject moved. **Amount** sets the length of the blur.
- Set the direction with the compass dial (hold Shift to snap to 15° steps,
  double-click to reset), or type the **Angle** from −90° to 90°.
- Motion Blur is also available in masks, so you can blur only part of the
  photo, such as a moving car or the background behind it.
- Motion Blur settings are included in presets, copy & paste, Auto Sync,
  and XMP.

## 1.16.1-dev-edit-multiple-images — 2026-10-27

### Develop

- **Auto Sync** now sits at the bottom of the Develop sidebar and is always
  visible, whichever panel is open. It shows whether edits are being synced
  and to how many images, and its settings button chooses which settings
  sync. It is no longer in the bottom toolbar.

## 1.16.0-dev-edit-multiple-images — 2026-10-27

### Develop

- **Auto Sync** edits across several images, as in Lightroom Classic. Select
  images in the filmstrip, turn on Auto Sync in the Develop bottom bar (or
  press Command/Ctrl+Option/Alt+Shift+A), and every change you make is
  applied to all selected images.
- Only the control you change is synced. Adjusting one Color Mixer channel,
  color-grading wheel, or curve channel no longer replaces that whole section
  on the other images.
- Choose which sections Auto Sync includes with the checkboxes in **Copy &
  Paste Settings**, for example to leave crop or masks out.

### Fixes

- Fast edits with Auto Sync on, or pastes in quick succession, no longer lose
  changes on the other images.
- Pasting or syncing edits onto an unedited RAW keeps its automatic lens
  profile.

## 1.15.2-develop — 2026-10-27

### Fixes

- Applying Lightroom edits now finishes right away. Previously the dialog
  waited while the whole folder was reloaded, which could take minutes on
  network drives and made Develop unresponsive in the meantime.

## 1.15.1-develop — 2026-10-27

### Lightroom Import

- **Preview Lightroom Edits** is now also available when you right-click the
  image in Develop.
- The review now warns when Lightroom settings would replace edits you have
  already made in ThisIsRAW. Each affected change is marked, and a summary
  shows how many approved images would lose existing edits.

## 1.15.0-feature-auto-lens-profile — 2026-10-27

### Lens Correction

- RAW images you have not edited yet now open with their lens profile
  applied automatically, using the lens recorded in the photo. Exports and
  thumbnails match what you see in Develop.
- If no matching profile is found, lens correction stays in Manual mode.
- Images you have already edited keep their own lens settings.
- **Reset** returns lens correction to Manual with no profile linked.
- An automatically applied profile alone does not mark an image as edited.
- Turn this off with **Apply Lens Profile Automatically** in Settings →
  My Lenses.

### Fixes

- Automatic lens correction is no longer removed when you save a virtual copy
  or paste settings onto an image whose camera details were not loaded yet.

## 1.14.5-fix-lrc-curve — 2026-10-26

### Fixes

- **Preview Lightroom Edits** no longer mixes a Lightroom profile's built-in
  settings into your own. With profiles such as Adobe Monochrome, tone curves
  previously showed extra points and a second line, and Clarity could take
  the profile's value instead of yours. Run **Preview Lightroom Edits** again
  on affected images to correct them.
- Black-and-white Lightroom profiles still import as Black & White, and the
  review now names the profile whose built-in settings were not applied.

## 1.14.4 — 2026-10-26

### Maintenance

- Maintenance release with no changes to features or behavior.

## 1.14.3-dev-brush-fix — 2026-10-26

### Masking

- Brush and Flow masks now show their adjustments while you paint, not only
  after you release the mouse.
- Brush strokes follow fast mouse movements more smoothly instead of forming
  sharp corners.
- Change the brush size with **[** and **]**, as in Lightroom Classic. The
  shortcuts also work for the brushes in the AI panel, and each press changes
  the size by about 10%.
- The maximum brush size is now 1000 (previously 200).
- Rotate 90° moves to **Command+[** and **Command+]** on Mac
  (**Ctrl+[** and **Ctrl+]** on Windows and Linux). Shortcuts you have
  customized in Settings are kept.

## 1.14.2-dev-dev-module-top — 2026-10-26

### Develop

- The photo information at the top of Develop now shows the file name,
  resolution, shutter speed, aperture, ISO, focal length, and capture date and
  time in a single row. Click it to hide or show the camera details; your
  choice is remembered.

## 1.14.1-dev-port-features-from-rr — 2026-10-26

### Fixes

- AI sky masks no longer stop partway down the sky when it has a sharp change
  in brightness, such as a bright band below dark clouds. Regenerate an
  existing sky mask to get the complete sky.

## 1.14.0-dev-port-features-from-rr — 2026-10-26

### Library

- **Back** and **Forward** buttons in the folder panel step through the
  folders and albums you have visited.
- Up and Down arrow keys in the Library grid now move to the image above or
  below instead of the previous or next image.
- Copy Adjustments now works with several images selected; it copies from the
  image you right-clicked or the active image.
- **Copy Image Path** (Command+L on Mac, Ctrl+L on Windows and Linux) copies
  the file paths of the open or selected images. The shortcut can be changed
  in Settings.
- The Quick Filter remembers whether it was open, and all of its choices,
  including flags and the ≤/≥ rating comparison, are kept between launches.
- Rating filters and Select by gain an **=** option for an exact star rating.
- When a rating, flag, color label, or tag change hides the active image under
  the current filter, the selection moves to the next visible image.
- Filters are now applied before RAW+JPEG grouping, so a "RAW only" filter no
  longer hides pairs where the JPEG is shown.
- New `{original_filename_number}` naming token uses the number at the end of
  the file name, for example `1234` from `IMG_1234`. Rename and import no
  longer add a hidden `_{sequence}`; a warning appears instead when several
  files could end up with the same name.

### Export

- TIFF exports can be saved as true 8-bit or 16-bit files. 16-bit TIFFs now
  keep the full precision of the edit.
- New **Resolution (DPI)** setting under Advanced for JPEG, PNG, and TIFF
  exports, set to 300 by default.
- JPEG and PNG exports include an sRGB color profile, so color-managed apps
  and print services show them correctly.
- **Add Border** adds a colored border measured from the long edge, short
  edge, or each edge.
- **Pad to Aspect Ratio** places the photo on a colored canvas of the chosen
  shape, for example 1:1 for social media.
- **Export to same folder as source** can now export into a subfolder, such
  as `final`.
- Bit depth, DPI, border, padding, and subfolder choices are saved in export
  presets.

### Editing

- Custom crop aspect ratios can be saved as presets and removed again.
- New **Neutral grey canvas** setting shows the photo on 50% grey for color
  and exposure judgement.
- New **Zoom photo to 100%** setting: clicking the photo zooms straight to
  1:1 pixels.
- Several preset files can be imported at once; files that cannot be read
  are skipped instead of stopping the import.
- The LUT browser now also lists and imports HALD image LUTs (PNG, JPEG,
  TIFF).

### Fixes

- Settings were not saved while the Quick Filter showed only unrated images.
- On Linux with Wayland and an Nvidia graphics card, ThisIsRAW uses a more
  reliable workaround for the window crash.
- Failed exports from the command line now end with an error exit code.

## 1.13.0-dev-port-features-from-rr — 2026-10-26

### AI text masks

- New **Text** mask: describe what to select, for example "water", "boat",
  or "person", and ThisIsRAW masks it. Type the description in the mask
  settings and press Enter or **Generate Mask**.
- Text masks are named after their description, can be grown and feathered
  like other AI masks, and are saved with your edits, including in XMP.
- The text model downloads the first time you generate a text mask. A sky
  mask and a text mask on the same image share the image analysis, so the
  second one is faster.

## 1.12.0-dev-port-features-from-rr — 2026-10-25

### New AI sky and foreground masks

- AI sky masks now use EfficientSAM3, the model RapidRAW uses. It recognizes
  overcast, stormy, and dark skies that the previous model missed, and
  follows treelines and fine structures much more precisely.
- AI foreground masks now use BiRefNet, with sharper, more detailed edges
  around hair, branches, and thin objects.
- AI subject masks follow image edges more closely. Masks drawn for
  generative replace keep their original shape.
- Each AI mask type now downloads its model the first time it is used,
  instead of downloading every mask model at once.
- Existing masks in your edits are unchanged. Only new masks, or masks you
  regenerate, use the new models.
- The previous sky and foreground model files are removed automatically once
  their replacements have downloaded, freeing about 350 MB.
- When no sky or foreground is found, a clear message is shown.

## 1.11.1-dev-port-features-from-rr — 2026-10-25

### Fixes

- AI sky and foreground masks run on the processor again on Mac, as they did
  before 1.11.0. AI Denoise and depth maps still use the graphics card.

## 1.11.0-dev-port-features-from-rr — 2026-10-25

### Faster AI on Mac

- AI Denoise, the AI sky and foreground masks, and the depth maps used by Fog
  and Lens Blur now run on the Mac's graphics card and Neural Engine when
  available, for faster results.
- New **Settings → Processing → Built-in AI → GPU Acceleration** switch, on by
  default. Turn it off if AI results look wrong or AI features crash; the
  change applies immediately.
- If the graphics card cannot run a model, ThisIsRAW automatically switches
  that feature, and every later AI task, back to the processor.
- AI models now load only when a feature first needs them, which lowers memory
  use.
- An error while rendering the editor preview no longer stops later previews
  from updating.
- "Built-in AI (CPU)" is now called "Built-in AI".

## 1.10.3-fix-upstream-fixes — 2026-10-25

### File safety

- Deleting images from several folders at once no longer also deletes
  unrelated files that share a name with a selected image in another folder.
- Copying or moving images with the same file name from different folders
  into one folder is now refused before any file is changed, instead of one
  file overwriting the other. Copying into another folder also no longer
  overwrites existing files there.
- The edits of an image whose name begins with another image's full name (for
  example `IMG.CR2.jpg` next to `IMG.CR2`) are no longer moved, copied,
  deleted, or renamed together with the other image.
- Tags containing characters such as `&`, `<`, or `$` are now written to XMP
  correctly instead of producing an invalid or altered XMP file.

### Renaming

- Renaming an image together with its virtual copies renames the file once
  and keeps the sequence numbers continuous.
- After renaming several images, the selection and the open image follow the
  renamed files correctly.
- Renaming several images to the same name is now refused instead of
  overwriting files.
- Renaming a folder no longer affects the view of a different folder whose
  name starts the same way, and pinned folders and nested library folders
  inside the renamed folder follow the new name.

### Library

- Thumbnails now update when RAW processing or tonemapper settings change.
  Existing thumbnails are regenerated once as they come into view.
- Searching for ordinary words such as "sunset" or "flowers" no longer treats
  them as camera-setting filters.
- Opening a folder expands the correct library folder when one folder's name
  begins with another's, such as `Photos` and `Photos-2022`.
- After deleting an image that has virtual copies, the next remaining image is
  selected.

## 1.10.2-fix-upstream-fixes — 2026-10-24

### Fixes

- Relight lights now strike surfaces from the correct direction after
  rotating, straightening, or applying perspective and Guided Transform
  corrections.
- Healing and generative replace now sample the AI-denoised image, so patches
  on a denoised photo no longer show noise.
- Photos changed on disk under the same name, for example after saving from an
  external editor, now reload with their new content instead of an outdated
  copy. Changed RAW preprocessing settings likewise apply to recently opened
  images the next time they are opened.
- Photos on network shares and other drives that do not support file locking
  load their embedded previews and as-shot white balance correctly again.

## 1.10.1-dev-ai-denoise — 2026-10-18

### RAW metadata fix

- Camera, lens, and exposure metadata loads again for RAW formats such as
  Fujifilm RAF and Olympus ORF. Recent versions showed only the image
  dimensions for these files.
- Images affected by the issue repair themselves automatically the next time
  they are loaded; no manual action is needed.

## 1.10.0-dev-ai-denoise — 2026-10-18

### Non-destructive AI Denoise

- New **AI Denoise** section in Details applies AI noise reduction as a
  regular, reversible adjustment, with **Amount** and **Detail** controls. No
  new file is created.
- The image is denoised once in the background, with progress shown in the
  panel. The result is cached on disk, so reopening the image or changing
  Amount and Detail is instant.
- Exports always include AI Denoise. If the result is not cached yet, it is
  calculated during export.
- Thumbnails update automatically once denoising finishes.
- AI Denoise settings sync through XMP and copy/paste. Another device
  calculates its own denoised result the first time the image is opened.
- **Settings → Processing** shows the AI Denoise cache size and can clear it.
  The cache is limited to 4 GB.
- The existing **Denoise Image** action uses improved tile blending, which
  removes faint seams between processed tiles.

## 1.9.0-dev-spatial — 2026-10-18

### Atmospheric fog

- New **Fog** section in Effects adds depth-aware atmospheric haze, using an
  AI depth map, with amount, start distance, density, ground fog, variation,
  glow, temperature, and tint.

### Spatial effects

- Lens blur, Relight, and Fog maps now stay aligned with the photo when you
  change lens corrections, transforms, or Guided Transform.
- Adjusting Lens Blur, Relight, or Fog updates the Develop preview much faster.
- Lens blur and fog depth maps are kept locally, like the Relight normal map.
  Edits synced through XMP offer to regenerate them on another device.

## 1.8.0-dev-spatial — 2026-10-18

### Relight

- New **Relight** section in Effects adds point, spot, and directional lights
  that shape the photo using an AI-generated surface normal map.
- Click the image to place a light, drag it to move it, and drag its aim handle
  to point spot and directional lights. Right-click a light to duplicate or
  remove it.
- Adjust ambient light, softness, shine, and optional cast shadows, plus each
  light's color, temperature, tint, intensity, depth, falloff, angle,
  elevation, cone, and feather.
- The normal-map model downloads the first time Relight is used.
- Light settings sync through XMP. The normal map is kept locally; when an edit
  arrives from another device, Relight offers to regenerate it.

## 1.7.28-improve-lightroom-review — 2026-09-30

### More focused Lightroom review

- The detailed Lightroom change list is now collapsed by default for each
  image. Expand **Review changes** only when you want to inspect the proposed
  field-by-field edits; approvals and important warnings remain visible.

## 1.7.27-fix-lightroom-white-balance — 2026-09-30

### Lightroom white balance import

- Lightroom Classic XMP previews now translate absolute temperature and tint
  into ThisIsRAW's relative white-balance controls, so an image with only
  white-balance edits can be approved and applied.
- The conversion uses the XMP's as-shot temperature when available and labels
  the result as approximate. Camera profiles and lens-profile corrections
  remain visible warnings because they cannot be reproduced safely.

## 1.7.26-fix-grid-metadata — 2026-09-29

### Grid image resolution

- Library Grid thumbnail metadata now shows each image's pixel dimensions and
  megapixel count alongside the existing camera settings, including RAW files
  that omit EXIF pixel-dimension tags.
- Returning to a recently viewed folder retains its known Grid metadata while
  EXIF is refreshed in the background, avoiding an empty metadata flash.

## 1.7.26-feature-thumb-resize — 2026-09-23

### Dynamically resizable Library thumbnails

- Grid thumbnails resize continuously with a slider on the bottom toolbar,
  replacing the fixed Small/Medium/Large options.
- Hold Command/Ctrl and scroll over the grid to resize thumbnails in steps.
- Thumbnail size is remembered between sessions; existing settings carry over
  automatically.

## 1.7.25-feature-openin — 2026-09-11

### External-editor handoff

- Add Photoshop, Pixelmator Pro, or another desktop editor in General Settings.
- Right-click a photo to render a TIFF or JPEG derivative and open it directly
  in that editor.
- Saved external edits refresh automatically in the ThisIsRAW Library.
- macOS Adobe installation folders now resolve their contained application
  bundle automatically, so Photoshop launches from its standard install layout.

## 1.7.24-feature-dragdrop-files — 2026-08-26

### Library file and folder transfers

- Drag selected Library images onto folders to move image and sidecar files.
- Drag folders onto folders to move their entire tree, or hold Command/Ctrl to
  copy a folder tree.
- Enabled reliable HTML drag-and-drop by disabling Tauri’s native drop handler,
  which otherwise intercepts WKWebView drag events on macOS.

## 1.7.23-fix-crop-rotation — 2026-08-25

### Faster freeform cropping

- New images now open Crop in **Free** aspect ratio; **Original** remains an
  explicit preset.
- Drag the rotation handle above the crop frame for a Lightroom-style visual
  rotation adjustment, while retaining the slider for precise values.

## 1.7.22-fix-lightsout-native-overlay — 2026-08-25

### Native Black Lights Out image

- Black Lights Out on macOS now keeps the exact live Develop image on screen.
- Four 95%-black panels dim only the area around the photograph, avoiding
  cached previews, renderer swaps, resolution changes, and transition flashes.

## 1.7.21-fix-transformation — 2026-08-24

### Clearer Geometry reset

- Moved Geometry Reset out of the transformation-mode grid into a prominent,
  full-width action.

## 1.7.20-fix-transformation — 2026-08-24

### Reliable automatic perspective

- Auto and Vertical now derive camera rotation from upright structures, while
  Level derives it only from horizon-like structures.
- Diagonal features such as fire escapes are excluded from the perspective
  evidence, preventing them from distorting architectural corrections.

## 1.7.19-fix-transformation — 2026-08-24

### More reliable Upright transforms

- **Level** now confines its adjustment to reliable horizon straightening,
  avoiding an unwanted perspective warp.
- **Vertical** applies a valid zero-keystone result for parallel upright
  structures instead of treating it as a failed correction.
- **Auto** now continues through adaptive detection passes before falling back
  to a level-only result, so it can find vertical and horizontal convergence.

## 1.7.18-feature-deselect-shortcut — 2026-08-22

### Deselect All shortcut

- Added a configurable **Deselect All** keyboard shortcut, defaulting to
  Command+D on macOS and Ctrl+D on Windows and Linux.
- The shortcut clears Select-by state along with the image selection, keeping
  its toolbar indicator accurate.

## 1.7.17-fix-selection-indicator — 2026-08-22

### Accurate Select-by state and RAW choices

- The bottom-toolbar **Select by** indicator now activates only when the
  selection was created through that toolbar, not when an image is selected
  normally.
- **Select by** now offers separate DNG, other RAW, and non-RAW choices.

## 1.7.16-fix-lightsout — 2026-08-22

### Immediate Black Lights Out frame gating

- Black Lights Out now hides an incoming preview synchronously while its frame
  is being calculated. Removing the inherited opacity animation eliminates the
  last borderless flash during image navigation.

## 1.6.0-feature-lights-out — 2026-08-21

### Lights Out viewing

- Added Lightroom-style **Lights Out** viewing in both Library and Develop.
- Press **L** to cycle Normal → Dim → Black, or **Shift+L** to cycle backward;
  both shortcuts are configurable in Settings.
- Photographs, thumbnails, selection indicators, and editing overlays remain
  fully visible while surrounding application chrome is subdued.
- **Escape** restores normal lighting before performing its existing action.

## 1.5.9-fix-filter-cleanup — 2026-08-21

### Consistent selected-rating highlights

- Rating-based selection now keeps every star in the active **≤** or **≥**
  range visibly enabled, even when an included star has no standalone matches.
- Filtering and selection now use the same shared star-range calculation.

## 1.5.8-fix-filter-cleanup — 2026-08-21

### Directional rating filters and selection

- Rating-based filtering and **Select by** now provide explicit **≤** and
  **≥** controls for choosing “up to” or “and up” behavior.
- Star highlights now match the actual criterion: **≤ 4** highlights stars
  one through four, while **≥ 4** highlights stars four and five.
- Changing the comparison direction immediately updates the visible images or
  the current rating-based selection.

## 1.5.7-fix-filter-cleanup — 2026-08-21

### Unified Library filtering

- The top **View Options** menu now contains only display, sorting, metadata,
  and grouping controls; all image-filter criteria live in the bottom toolbar.
- The expanded bottom **Quick Filter** now includes unrated and rating filters,
  RAW/non-RAW file types, edited/original status, color labels, and flags.
- **Clear all filters** is now available directly in the expanded Quick Filter,
  and the collapsed filter icon clearly indicates when any filter is active.

## 1.5.6-feature-selection — 2026-08-21

### Immediate Clear Selection

- **Clear selection** now updates the Library selection store directly and
  atomically, so thumbnail highlights disappear immediately without closing
  the expanded selection toolbar.
- Develop retains its existing current-image selection behavior.

## 1.5.5-feature-selection — 2026-08-21

### Cumulative rating highlight

- Selecting a rating threshold now fills every star through that threshold, so
  **3 & up** visibly activates stars one through three while retaining the
  existing toggle behavior.

## 1.5.4-feature-selection — 2026-08-21

### Toggleable selection criteria

- The active **Select by** criterion now has a clear visual highlight across
  rating, file type, edit status, color-label, and flag controls.
- Clicking the active criterion again deactivates it and clears its selected
  images; Clear Selection also removes the active state.
- Manually changing the resulting image selection removes a stale criterion
  highlight, and the inline selection bar remains open while criteria change.

## 1.5.3-feature-selection — 2026-08-21

### Rating-based selection fix

- Rating controls in the Library **Select by** bar now receive the loaded
  folder's rating data, show their correct match counts, and can select rated
  images.

## 1.5.2-feature-selection — 2026-08-21

### Clearer selection icon

- Replaced the generic pointer on **Select by** with a checklist icon that more
  clearly communicates selecting images by matching properties.

## 1.5.1-feature-selection — 2026-08-21

### Selection toolbar refinement

- **Select by** now expands inline using the same interaction, animation,
  spacing, grouped controls, and visual language as **Quick Filter**.
- Added **Clear selection** directly inside the expanded selection controls.
- Match counts remain available in each option's tooltip, while the compact
  selection icon retains its active-selection indicator.

## 1.5.0-feature-selection — 2026-08-21

### Select by image properties

- Added a compact expandable **Select by** control to the shared Library and
  Develop bottom toolbar.
- Images can be selected by every existing filter property—rating, file type,
  edit status, color label, or flag—without changing the active filters or
  hiding other images.
- Each choice shows its match count, unavailable choices are disabled, and the
  control gains a distinct accent treatment whenever an image selection is
  active.
- **Select by** can be shown or hidden through the existing toolbar
  customization menu.

## 1.4.4-develop — 2026-08-20

### Active-folder thumbnail priority

- Cached thumbnails display immediately when a folder is selected, while only
  missing visible thumbnails are generated and stored.
- Selecting another folder now discards queued work from the previous folder
  and gives the new active folder immediate priority.
- Full-folder thumbnail generation runs only after an explicit **Refresh
  folders** action, uses a dedicated low-priority worker, and follows the
  current direct or recursive Library mode.
- Missing thumbnail files referenced by the Library catalog are detected and
  regenerated instead of leaving permanent placeholders.

## 1.4.3-fix-thumbs-refresh — 2026-08-20

### Thumbnails match Develop edits

- All adjusted thumbnails now use the same GPU adjustment pipeline as Develop,
  including Lightroom imports, normal editing, presets, resets, and automatic
  adjustments.
- The app no longer publishes an unprocessed fallback when an adjusted
  thumbnail cannot be rendered accurately.
- Thumbnails created by the previous incomplete renderer are invalidated once
  and regenerated progressively as they become visible.

## 1.4.2-fix-thumbs-refresh — 2026-08-20

### Immediate folder navigation on launch

- Previously scanned folder trees now restore immediately from the Library
  catalog while filesystem counts and stale folders refresh in the background.
- A usable root tree appears even before the first catalog snapshot exists,
  and temporarily unavailable folders retain their last known navigation tree.
- Catalog thumbnail restoration now queries only the active folder's images,
  improving startup efficiency for large libraries.

## 1.4.1-fix-thumbs-refresh — 2026-08-20

### Accurate thumbnails after Lightroom edits

- Applying reviewed Lightroom Classic edits now regenerates every affected
  grid thumbnail from the updated ThisIsRAW adjustments.
- Thumbnail regeneration uses the existing cache and update events, refreshes
  only images whose edits were actually applied, and runs off the UI thread so
  Library navigation remains responsive.

## 1.4.0-feature-migrate-lrc — 2026-08-17

### Lightroom Classic edit translation trial

- Added **Preview Lightroom Edits** for selected physical images with matching
  XMP sidecars.
- Review proposed Lightroom-to-ThisIsRAW mappings, previous and proposed
  values, confidence levels, and unsupported settings before applying them.
- Previewing never changes `.tirdata` or Lightroom XMP files. Applying requires
  explicit per-image approval and merges only supported fields while preserving
  masks and other ThisIsRAW-only editing data.
- Added change detection that requires another review if the Lightroom XMP or
  ThisIsRAW sidecar changes after preview.
- The initial translator supports global tone, presence, HSL, sharpening and
  noise reduction, color calibration, point curves, monochrome, grain, and
  post-crop vignette settings.

## 1.3.1-feature-rename-sidecar — 2026-08-17

### ThisIsRAW sidecar format

- ThisIsRAW stores edits, metadata, and virtual copies in proprietary
  `.tirdata` sidecars, keeping its working data separate from RapidRAW.
- Added an explicit, non-destructive Settings action to import compatible
  RapidRAW `.rrdata` sidecars without overwriting `.tirdata` or changing the
  original RapidRAW files.
- File operations, folder scanning, tag management, and sidecar cleanup
  consistently handle `.tirdata` while preserving editing and XMP features.

## 1.2.21-fix-gui-density — 2026-08-14

### Reliable macOS installation

- Fixed the Apple Silicon package so ONNX Runtime is loaded only from inside
  ThisIsRAW instead of a Homebrew path from the build machine.
- Added package validation that rejects missing ONNX Runtime libraries and
  non-portable Mach-O dependencies before macOS artifacts are accepted.
- Fixed macOS CI packaging when Apple signing secrets are absent or incomplete;
  ordinary builds skip signing, while releases require complete credentials.
- Fixed post-build verification to inspect the application inside Tauri's DMG
  instead of a temporary app staging directory removed during packaging.

### Clearer editor toolbar grouping

- Added subtle spacing around the right editor toolbar separators so related
  tool groups are easier to distinguish while retaining the compact layout.

## 1.2.20-fix-gui-density — 2026-08-14

### More compact side panels

- Reduced desktop spacing throughout the folder browser and editor side panels
  so more controls and folders remain visible without scrolling.
- Refined default sidebar widths, section spacing, corner radii, and the editor
  tool switcher for a denser Lightroom Classic-style layout.
- Preserved comfortable touch layouts, resizable panel widths, control
  readability, and all existing editing features.

## 1.2.19-fix-responsiveness — 2026-08-14

### Responsive live histogram and waveform

- Histogram and waveform feedback now refreshes periodically while Develop
  sliders are dragged instead of waiting exclusively for release.
- Analytics refresh automatically slows when preview rendering is expensive,
  avoids building an analytics backlog, and keeps the visible image preview as
  the priority.
- Releasing a slider still triggers the exact full-quality preview, histogram,
  and waveform result.

## 1.2.18-fix-responsiveness — 2026-08-14

### Faster Develop slider response

- Coalesced rapid slider movements to the display refresh cycle while always
  applying the exact final value when dragging ends.
- Changed preview scheduling to keep only the newest pending adjustment instead
  of queuing obsolete intermediate frames behind the visible result.
- Improved the default interactive preview path with a temporary resolution
  reduction and deferred histogram/waveform analysis during active dragging;
  the full-quality preview and analytics still refresh immediately afterward.
- Removed the additional post-adjustment delay before the final Develop preview
  is requested.

## 1.2.17-fix-lint-error — 2026-08-11

### CI lint reliability

- Fixed all Rust diagnostics reported by the strict all-targets, all-features
  Clippy workflow with warnings treated as errors.
- Kept the thumbnail concurrency test at the end of its module and simplified
  equivalent migration and background-indexing control flow without changing
  runtime behavior.

## 1.2.16-fix-app-optimization — 2026-08-11

### Non-blocking thumbnail validation during folder scans

- Removed the renderer-wide thumbnail-cache invalidation introduced in 1.2.15,
  which could turn stale-folder validation into a large concurrent thumbnail
  rebuild while background scanning was already active.
- Existing catalog thumbnails remain immediately available and visible items
  are checked using their established source-and-sidecar cache identity, so
  unchanged thumbnails remain inexpensive cache hits.
- Develop thumbnail autosaves remain coalesced and latest-only, preserving the
  stale-thumbnail correction without allowing obsolete jobs to overwrite the
  newest edit.

## 1.2.15-fix-app-optimization — 2026-08-11

### Accurate, responsive Library thumbnails

- Catalog thumbnails still appear immediately, then visible Grid and Culling
  items are validated against the current image and sidecar adjustments in the
  background.
- A versioned thumbnail-cache identity replaces thumbnails produced by older
  rendering code without invalidating or eagerly rebuilding an entire large
  library.
- Develop autosaves now coalesce thumbnail work per image, skip superseded
  renders, and prevent an older render from replacing the newest thumbnail.
- The changes reduce redundant processing while preserving edits, sidecars,
  catalog persistence, and responsive navigation on Ubuntu, macOS ARM, and
  Windows x64.

## 1.2.14-fix-app-optimization — 2026-08-10

### Lens correction in the Develop sidebar

- Lens correction now has its own Develop-sidebar icon instead of opening a
  modal from Geometry.
- Auto detection, manual profile selection, correction toggles, amounts, and
  reset controls now update the full Develop image directly.
- Lens-correction settings, including Auto mode, are saved in Tool and Style
  presets independently of the optional crop/transform preset setting.
- The sidebar implementation retains Lensfun profile detection and works with
  the existing cross-platform image-processing and sidecar pipeline on Ubuntu,
  macOS ARM, and Windows x64.

## 1.2.13-fix-app-optimization — 2026-08-10

### Background preset application for images and folders

- Presets can now be applied to selected images from the Productivity context
  menu or the new customizable bottom-toolbar button.
- Multiple folders can be selected with Ctrl on Ubuntu/Windows or Command on
  macOS, with separate direct-folder and include-subfolders scopes.
- A shared searchable preset selector preserves unrelated adjustments and
  applies the preset to `.rrdata` and optional XMP metadata.
- Folder discovery and preset application run in a cancellable, deduplicated,
  single-worker background job that progressively refreshes thumbnails without
  blocking navigation or saturating the machine.
- Physical images and virtual copies are supported, while filters never cause
  images in a selected folder to be skipped.

## 1.2.12-fix-app-optimization — 2026-08-10

### Application identity migration

- Changed the application identifier to `io.github.ColrBent.ThisIsRAW` across
  desktop, mobile, and Flatpak packaging.
- Existing settings, catalogs, and application data migrate automatically and
  non-destructively from the previous identifier on Ubuntu, macOS, and Windows.
- Large thumbnail caches migrate in a retry-safe background task so the first
  launch under the new identity remains responsive and existing cached paths
  stay usable until migration completes.
- Custom catalog locations beneath an application-managed directory and stored
  thumbnail paths are rebased only after their files are safely copied. The
  previous application directories remain intact as a recovery copy.

## 1.2.11-fix-app-optimization — 2026-08-10

### Customizable library catalog location

- General Settings now shows the active catalog path and can safely move the
  existing catalog to a user-selected folder.
- The catalog can be moved back to the platform-default application-data
  location at any time.
- Catalog reads, background thumbnail writes, and moves are synchronized across
  Ubuntu, macOS, and Windows. A failed move preserves the original catalog and
  existing destination catalogs are never overwritten.

## 1.2.10-fix-app-optimization — 2026-08-09

### Immediate library restore with background revalidation

- Previously scanned folders and their generated thumbnails now restore from an
  embedded catalog immediately after launch and during navigation.
- Files, `.rrdata` sidecars, and XMP remain authoritative; the disposable
  catalog is refreshed only after successful filesystem scans.
- Folder-tree loading and filesystem revalidation no longer block restoration
  of the last visible folder.
- Thumbnail catalog writes are batched on a dedicated worker so large
  thumbnail runs do not add UI or filesystem pressure.
- Removed the redundant memory-only folder cache and eager startup image scan.
- The embedded SQLite library is bundled in the application and requires no
  database server on Ubuntu, macOS ARM64, or Windows x64.

## 1.2.9-fix-app-optimization — 2026-08-02

### Responsive navigation during very large background scans

- Previously scanned folders now reopen immediately from a bounded cache while
  their contents are safely revalidated in the background.
- Folder and album transitions retain the current usable view until the
  destination is ready, preventing false empty-folder messages and stale
  asynchronous results.
- Thumbnail references remain reusable across folder switches, while visible
  thumbnail work takes priority over optional AI indexing.
- Large direct and recursive folders defer persisted sidecar/XMP reconciliation
  to bounded background workers instead of saturating the machine.
- Large roots expose their initial folder tree first and refine optional image
  counts and empty-folder filtering in the background.
- Background indexing progress and completion are scoped to the job and folder
  that produced them, preventing unrelated folder refreshes.

## 1.2.8-fix-app-optimization — 2026-08-01

### Stable thumbnails during large scans

- Prevented an older delayed folder request from clearing the thumbnails and
  image list belonging to the folder currently visible during a large scan.
- Rapid folder switching remains responsive while stale loading completions no
  longer overwrite the current loading state or surface irrelevant errors.

## 1.2.7-feature-transform-add-auto — 2026-08-01

### Clearer Guided Transform completion

- Moved Apply and Cancel directly below Clear All Guides so the action required
  to retain a previewed Guided correction is immediately visible.

## 1.2.6-feature-transform-add-auto — 2026-08-01

### Transform reset placement

- Moved Reset into the Geometry mode-button grid so it is available beside the
  transformation choices.
- Reset clears every transform mode, guide, correction, offset, scale, aspect,
  and Constrain Crop setting while preserving separate lens corrections.

## 1.2.5-feature-transform-add-auto — 2026-08-01

### Guided Transform reset access

- Added the full Geometry reset button to the Guided Transform panel so every
  transform and lens correction can be reset while Guided editing is open.

## 1.2.4-feature-transform-add-auto — 2026-08-01

### Guided Transform active state

- The Guided button now remains highlighted whenever a completed Guided
  Transform is applied, including after persisted adjustments are restored.

## 1.2.3-feature-transform-add-auto — 2026-08-01

### Precise Guided Transform lines

- Replaced the heavy outlined Guided Transform markers with precise, thin blue
  guide lines and invisible endpoint drag targets.
- Drawing or adjusting a guide no longer triggers the Develop image click-zoom
  action.

## 1.2.2-feature-transform-add-auto — 2026-08-01

### Guided Transform on the Develop image

- Guided Transform lines are now drawn and adjusted directly on the full
  Develop image instead of inside a small preview popup.
- Guided controls remain available in the Geometry panel while the main image
  retains its normal zoom and pan workflow.
- Source/corrected preview, endpoint adjustment, guide removal, clearing,
  Apply, Cancel, Constrain Crop, and XMP synchronization are preserved.

## 1.2.0-feature-transform-add-auto — 2026-08-01

### Automatic perspective correction

- Added Auto geometry correction that jointly balances image rotation and
  converging vertical and horizontal structures.
- Auto correction uses the existing non-destructive transform and Constrain
  Crop pipeline, with its mode and resolved corrections synchronized through
  XMP for use on other ThisIsRAW installations.

## 1.1.9-fix-app-optimization — 2026-08-01

### Continuous library access during large-folder scans

- Previously loaded images and thumbnails now remain available while a newly
  added large folder is scanned in the background.
- The Library switches to the new folder only after its initial image list is
  ready, preserving responsive scanning without removing existing content.

## 1.1.8-fix-app-optimization — 2026-08-01

### macOS large-library compatibility

- Updated thumbnail disk readahead to use the native macOS mechanism while
  retaining the non-copying Linux implementation.
- Preserved the responsive background recursive scan and bounded filesystem
  reconciliation behavior across supported desktop platforms.

## 1.1.7-fix-app-optimization — 2026-08-01

### Responsive very large libraries

- Moved recursive folder discovery and reconciliation off the application event
  loop so opening very large libraries no longer blocks the rest of the
  interface.
- Large recursive libraries now reconcile files on a bounded background thread
  instead of saturating every CPU core, improving responsiveness on macOS and
  other platforms without skipping images or metadata.
- Thumbnail generation preserves visible-image request priority and no longer
  copies complete source files into temporary memory merely to trigger disk
  readahead.

## 1.1.6-fix-app-optimization — 2026-08-01

### Faster, more responsive large libraries

- Large recursive libraries no longer schedule unnecessary sidecar work for
  images that have no existing RapidRAW or XMP metadata.
- Thumbnail, sidecar, and EXIF results are applied in larger background batches
  so scrolling and other interface interactions remain responsive while
  metadata is discovered.
- Background EXIF extraction now yields to active interface work without
  removing metadata, search, sorting, or filtering capabilities.
- Reduced repeated filesystem checks while loading recursive libraries.

### Updated application icon

- Replaced the application icon across desktop and mobile packages with the
  latest ThisIsRAW artwork.

## 1.1.6-fix-ciisue — 2026-07-31

### Updated application identity

- Replaced the application icon across desktop and mobile packages with the
  new ThisIsRAW artwork.

## 1.1.5-fix-ciisue — 2026-07-31

### Reliable release packaging

- Release builds now retain their source-branch context throughout packaging,
  allowing detached release-tag checkouts to produce and upload application
  bundles correctly.

## 1.1.3-fix-ci — 2026-07-31

### CI compatibility

- Updated Rust formatting and resolved Rust 1.96 Clippy checks so builds pass
  the enforced CI quality gates.

## 1.1.2-feature-transform — 2026-07-31

### Refined Guided Transform controls

- Reduced the visual weight of Guided Transform lines for a clearer view of
  image details while positioning guides.

## 1.1.1-feature-transform — 2026-07-31

### Guided perspective correction

- Added Guided Transform with separate two-line vertical and horizontal pairs.
- Completed guide pairs correct parallelism; using both pairs also corrects the
  relationship between horizontal and vertical structures.
- Guided lines can be adjusted, removed, previewed, and used with Constrain
  Crop.
- Guided lines and their resolved perspective correction synchronize through
  XMP for use on other ThisIsRAW installations.

## 1.1.0-feature-transform — 2026-07-31

### Guided perspective correction

- Added Guided Transform with separate two-line vertical and horizontal pairs.
- Completed guide pairs correct parallelism; using both pairs also corrects the
  relationship between horizontal and vertical structures.
- Guided lines can be adjusted, removed, previewed, and used with Constrain
  Crop.
- Guided lines and their resolved perspective correction synchronize through
  XMP for use on other ThisIsRAW installations.

## 1.0.9-fix-transform — 2026-07-31

### More reliable automatic geometry

- Improved Level and Vertical detection for shorter and lower-contrast lines.
- Improved Vertical correction stability for parallel and subtly converging
  architectural structures.

## 1.0.7-feature-mask-enhancements — 2026-07-31

### Mask overlay and Gaussian Blur

- Added a configurable `O` shortcut and Masking-panel visibility button for
  hiding the colored mask overlay without disabling the mask or its edits.
- Added Gaussian Blur to local-mask Effects with a controllable Amount.
- Gaussian Blur settings persist with mask edits and synchronize through XMP.

## 1.0.6-feature-mask-enhancements — 2026-07-31

### Mask layers and blend modes

- Added per-mask blend modes: Normal; Darken, Multiply, Color Burn, and Linear
  Burn; Lighten, Screen, Color Dodge, and Linear Dodge; Overlay, Soft Light,
  and Hard Light; Vivid Light, Linear Light, Pin Light, and Hard Mix; and Hue,
  Saturation, Color, and Luminosity.
- Existing mask drag ordering now controls the order used for blend-mode
  compositing.
- Added a versioned ThisIsRAW XMP adjustment payload so mask ordering, blend
  modes, and the complete editable adjustment state can move between
  installations.

## 1.0.3-develop — 2026-07-30

### Branch-qualified build versions

- Development builds now append their active branch name to the application
  version and package filename.
- Builds from `main` retain the plain semantic version without a branch suffix.
- Local, pull-request, continuous-integration, and release workflows use the
  same automatic branch-versioning rule.

## 1.0.2 — 2026-07-30

### Editor toolbar customization

- Fixed the Customize Toolbar panel being clipped behind the image editor in
  Develop mode.
- The customization panel now remains fully visible above the editor while
  retaining the established filmstrip and fullscreen behavior.

## 1.0.1 — 2026-07-30

### Product name normalization

- Standardized the application, package, executable, workflow artifacts, and
  release branding as **ThisIsRAW**.
- Updated exported metadata and application-facing descriptions to use the
  same product name consistently.

## 1.0.0 — 2026-07-30

### Workflow and panel organization

- Split Crop and Geometry into separate right-toolbar modules. Geometry now
  contains Manual Transform, Lens, Level, Vertical, and Constrain Crop.
- Made all mask creation options directly visible without an **Others** submenu.
- Added customizable color-label controls to the shared bottom toolbar.
- Added a dedicated Tagging panel for adding or removing tags from one or
  multiple selected images.
- Added a persistent **Hide Empty Folders** setting for simplifying the folder
  tree while retaining library and pinned roots.

## 1.6.1-colrbent.61 — 2026-07-30

### Automatic geometry persistence

- Level and Vertical buttons now remain visibly highlighted while their
  automatic correction mode is active.
- Automatic geometry mode, rotation, vertical correction, and Constrain Crop
  are now synchronized through XMP for use by other ThisIsRAW installations.
- Applying Manual Transform clears the automatic-mode highlight while
  preserving the manually selected geometry values.

## 1.6.1-colrbent.60 — 2026-07-30

### Automatic geometry correction

- Added **Level** correction for automatically straightening prominent
  horizontal or vertical lines.
- Added **Vertical** correction for automatically straightening converging
  architectural lines.
- Added a persistent **Constrain Crop** option that automatically zooms enough
  to prevent empty edges after geometry corrections.
- Renamed **Transform** to **Manual Transform** to distinguish the existing
  editable controls from the new automatic modes.

## 1.6.1-colrbent.59 — 2026-07-30

### Automatic geometry correction

- Added **Level** correction for automatically straightening prominent
  horizontal or vertical lines.
- Added **Vertical** correction for automatically straightening converging
  architectural lines.
- Added a persistent **Constrain Crop** option that automatically zooms enough
  to prevent empty edges after geometry corrections.
- Renamed **Transform** to **Manual Transform** to distinguish the existing
  editable controls from the new automatic modes.

## 1.6.1-colrbent.58 — 2026-07-30

### Stronger vignetting

- Increased vignette strength by approximately 30% for both dark and bright
  vignettes.
- Global and masked vignettes share the stronger response while remaining
  safely bounded at black and white.

## 1.6.1-colrbent.57 — 2026-07-30

### Launch screen subtitle

- Added **A Modern RAW Workflow for Photographers** between the application
  name and **Built on RapidRAW** tagline.

## 1.6.1-colrbent.55 — 2026-07-30

### Launch screen branding

- Removed the inherited RapidRAW marketing description from the launch screen.
- The launch screen now presents **ThisIsRAW**, **Built on RapidRAW**, and
  the concise folder or library instruction.

## 1.6.1-colrbent.54 — 2026-07-30

### ThisIsRAW

- The application is now named **ThisIsRAW**.
- Product presentation now carries the tagline **Built on RapidRAW** and
  identifies ColrBent as its builder.
- Application windows, launch screen, packages, executables, workflows,
  release artifacts, desktop metadata, export metadata, XMP metadata, Android
  labels, documentation, and issue templates now use the new identity.

## 1.6.1-colrbent.53 — 2026-07-30

### Masked Light Flares

- Fixed Light Flares applied through a mask not appearing unless the global
  Light Flares adjustment was also enabled.

## 1.6.1-colrbent.52 — 2026-07-30

### Expanded local mask adjustments

- Masks now support localized Black & White conversion and Color Calibration.
- Light Flares, Vignette, and Grain controls are now available within mask
  adjustments.
- Mask opacity and feathering blend the new effects consistently in previews
  and full-resolution exports.

## 1.6.1-colrbent.51 — 2026-07-29

### Faster first thumbnails in large folders

- Visible thumbnails now receive a head start when opening large folders that
  have not been accessed previously.
- Background EXIF extraction is delayed briefly and processed in bounded
  batches, preventing a cold folder-wide scan from competing with the first
  thumbnails.
- Obsolete EXIF work stops automatically when another folder is selected.

## 1.6.1-colrbent.50 — 2026-07-29

### Large recursive folder responsiveness

- Large recursive folders now display their image list and begin loading
  thumbnails without waiting for every metadata sidecar to be processed.
- Ratings, flags, stack information, and edit status are loaded in the
  background and applied to the Library in efficient batches.

## 1.6.1-colrbent.49 — 2026-07-29

### Recursive folder XMP import

- **Read XMP from Folder** now imports matching sidecars from the selected
  folder and all of its subfolders.
- Both `image.xmp` and `image.ext.xmp` sidecar naming conventions are
  recognized.

## 1.6.1-colrbent.48 — 2026-07-29

### XMP folder import count fix

- **Read XMP from Folder** now reports the imported-image count directly,
  preventing successful folder imports from being displayed as zero.

## 1.6.1-colrbent.47 — 2026-07-29

### Delete Rejected availability fix

- **Delete Rejected Files** now uses the same loaded flag state as thumbnail
  badges and filtering, so it becomes available whenever the current folder
  view contains rejected images.
- Newly applied Rejected flags update against the latest Library state,
  preventing asynchronous metadata work from applying the change to a stale
  image list.

## 1.6.1-colrbent.43 — 2026-07-28

### Thumbnail file-type badges

- Library thumbnail metadata now includes a compact neutral badge identifying
  the image as `RAW`, `JPG`, `TIF`, `PNG`, or its corresponding file type.
- File-type badges follow the existing Metadata Off/Hover/Always setting and
  remain hidden when thumbnail metadata is disabled.

## 1.6.1-colrbent.41 — 2026-07-28

### Release asset naming

- macOS build artifacts and GitHub Release assets now use `macos` in their
  filenames instead of the underlying `darwin` platform identifier.
- Windows and Linux assets retain stable explicit platform labels.

## 1.6.1-colrbent.38 — 2026-07-28

### Explicit folder XMP import

- Folder-tree context menus now provide **Read XMP from Folder** directly below
  **Refresh Folders**.
- The action reads only physical images directly inside the selected folder;
  it does not recurse into subfolders.
- XMP is treated as authoritative for ratings, labels, keywords, flags and
  physical stack metadata, replacing the corresponding local sidecar values.
- The current Library view refreshes automatically when its folder is
  imported, and a completion message reports the number of XMP files read.

## 1.6.1-colrbent.37 — 2026-07-28

### Portable XMP flags and stacks

- Physical-image flags now synchronize through application-specific XMP metadata
  and are restored by another ThisIsRAW installation.
- Physical stacks now store a shared stack identifier, member order, cover
  status and collapsed state in each member's XMP sidecar.
- Existing stacks are backfilled when settings load, and stacks discovered in
  XMP are reconstructed using the paths available on the current machine.
- Virtual copies continue using their independent ThisIsRAW sidecars because
  multiple virtual copies share one physical XMP file.

## 1.6.1-colrbent.36 — 2026-07-28

### CI lint reliability

- Updated the tone-curve preset settings test to follow the enforced Rust
  linting rules without changing application behavior.

## 1.6.1-colrbent.33 — 2026-07-28

### Caps Lock auto-advance

- With Caps Lock enabled, keyboard-applied ratings, color labels, and flags now
  advance to the next visible image in Library and Develop.
- Auto-advance stops at the final visible image and suppresses held-key repeats
  to prevent unintended rapid changes.
- Grid navigation and all four flag shortcuts remain independently
  configurable in Main Settings with conflict detection and reset support.

## 1.6.1-colrbent.32 — 2026-07-28

### Splash ownership notice

- The launch-screen footer now identifies ColrBent's copyright ownership of
  ThisIsRAW modifications beside the current application version.
- The notice uses the current year automatically, remains visually subtle, and
  can wrap without overflowing narrower layouts.
- Its wording limits the ownership claim to fork modifications and does not
  claim the original RapidRAW work.

## 1.6.1-colrbent.31 — 2026-07-28

### Fork branding cleanup

- Removed the inherited funding configuration and donation link.
- Removed upstream personal promotional links and attribution from the launch
  screen while preserving required upstream attribution in project
  documentation.
- Update checks, release downloads, contribution links, ownership metadata,
  package authorship, and packaging sources now point to or identify the
  ThisIsRAW fork.
- Upstream compatibility identifiers and required technical dependencies
  remain unchanged.

## 1.6.1-colrbent.30 — 2026-07-28

### Build automation

- Continuous, pull-request, and release packaging matrices now contain only
  the four currently supported desktop targets.
- Main-branch builds can also be started manually for reliable pipeline
  testing.
- Workflow artifacts are uploaded from the packaging action's reported output
  paths, and a missing bundle now fails the job instead of completing without a
  downloadable build.
- The reusable build uses deterministic dependency installation, exact
  caller-commit checkout, and a current immutable packaging-action release.

## 1.6.1-colrbent.29 — 2026-07-28

### Clear active filters

- A subtle **Clear all filters** action now appears beside the Library header's
  active-filter summary.
- The action resets rating, file-type, edit-state, color, and flag filters
  together, then disappears with the summary.
- Filter chips continue to clip before the action and the header retains its
  existing height.

## 1.6.1-colrbent.28 — 2026-07-28

### Active filter summary

- The Library header now lists active rating, file-type, edit-state, color, and
  flag filters as subtle compact chips beside the current folder path.
- The summary remains on the header's existing second line and cannot increase
  header height.
- Long combinations are clipped to the available width, with the complete
  filter list available in a tooltip.

## 1.6.1-colrbent.26 — 2026-07-28

### Flag presentation and filtering

- Rejected images now use a neutral dark thumbnail overlay in the Library
  grid/list and Develop filmstrip, while badges and other thumbnail information
  remain readable.
- Flag badges and toolbar states now use monochrome icons consistent with the
  rest of ThisIsRAW.
- Added combinable Rejected, Selected, Deferred, and Unflagged filters to View
  Options and the bottom Quick Filter.
- Added advanced flag queries such as `flag:rejected`.

## 1.6.1-colrbent.24 — 2026-07-27

### Flag badge refinement

- Removed the bright circular outline that made flag badges resemble a halo or
  contour.
- Flag badges now use a compact translucent dark square with a colored glyph,
  retaining visibility without obscuring the thumbnail.

## 1.6.1-colrbent.23 — 2026-07-27

### Image flags

- Added persistent **Rejected**, **Selected**, **Deferred**, and **Unflagged**
  states for physical images and virtual copies.
- Added distinct flag badges to Library grid/list thumbnails and the Develop
  filmstrip.
- Added a separate Flags group to the bottom toolbar in both Library and
  Develop, including a confirmed action to permanently delete rejected files
  from the current folder only.
- Added configurable shortcuts: `X` for Rejected, `U` for Unflagged,
  `Shift+P` for Selected, and `Shift+D` for Deferred. The modified shortcuts
  avoid the existing `P` Presets and `D` Adjustments bindings.
- Flag metadata remains independent of color labels and ordinary editable
  tags.

## 1.6.1-colrbent.22 — 2026-07-27

### Stack presentation and ordering

- Added the Library grid's stack presentation to the Develop filmstrip:
  collapsed stacks use the same high-contrast count badge, while expanded
  stacks use the same orange spine and cover cue.
- Renamed **Set as Stack Cover** to **Move to Top of Stack**.
- Moving an image to the top now updates both the persisted stack order and its
  cover. New stacks and loaded legacy stacks also keep their cover in the first
  position.

## 1.6.1-colrbent.20 — 2026-07-27

### Export metadata controls

- Removed the redundant standalone Metadata section and the separate
  full/safe inheritance switch.
- JPEG and TIFF now expose one **Include EXIF metadata** toggle inside
  **Advanced → Export Settings**, with **Remove GPS Data** nested below it.
- The single toggle automatically selects the correct implementation: complete
  readable EXIF for JPEG and the validated safe allowlist for TIFF.
- Export presets retain only the existing `keepMetadata` choice as the active
  source of truth. Older presets remain compatible.

## 1.6.1-colrbent.19 — 2026-07-27

### TIFF metadata

- Added **Preserve safe EXIF data from source** for TIFF exports.
- TIFF exports can preserve camera make/model, lens make/model, capture and
  creation dates, exposure time, aperture, ISO, exposure compensation, focal
  lengths, artist, copyright, description, and GPS when GPS removal is
  disabled.
- Software is rewritten as `ThisIsRAW`.
- Structural TIFF fields, embedded previews, MakerNote, and other
  source-layout-dependent metadata are not copied.
- Metadata is merged into the newly encoded TIFF's own structural directories.
  ThisIsRAW then fully decodes the result; if metadata writing or validation
  fails, it safely uses the metadata-free encoded TIFF.

## 1.6.1-colrbent.18 — 2026-07-27

### Export workflow

- Added **Inherit all EXIF data from source** for JPEG exports. Supported
  source formats copy their complete readable EXIF structure; RAW and
  unsupported sources retain the established camera/capture metadata fallback.
- **Remove GPS Data** remains authoritative when complete EXIF inheritance is
  enabled.
- Added **Export to same folder as source**. Batch exports resolve each output
  beside its corresponding source, even when sources span multiple folders.
- Same-folder export is mutually exclusive with Preserve Folder Structure and
  prevents accidental source-file replacement.
- Both new export choices are retained by named and last-used export presets.

### Naming and stacking

- When the optional export suffix is enabled, the untouched built-in
  `_edited` suffix is omitted. Custom filename templates are unchanged.
- Successful exports now wait for automatic-stack persistence and library
  refresh, allowing new same-folder outputs and their expanded stacks to
  appear immediately in the Editor/Develop filmstrip.
