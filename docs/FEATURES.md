# ThisIsRAW Features

This is the concise, current inventory of features added to ThisIsRAW. It
describes the application as it exists now; release history and validation
details are in `RELEASE_NOTES.MD`.

## Library and workflow

- **Panel Density** (Settings → Interface): **Compact**, the default, tightens
  the left and right panels and the Library and Develop top bars to a
  Lightroom Classic-like density, with full-width sliders under a label and
  value line, flat section bars, and
  smaller headers; **Comfortable** keeps the original roomier layout. The
  bottom bar and filmstrip are the same in both.
- Drag selected Library images onto a folder to move their image and ThisIsRAW
  sidecar files. Drag a folder onto another folder to move its complete tree;
  hold Command on macOS or Ctrl on Windows/Linux to copy a folder tree instead.
  Transfers prevent same-parent, self/descendant, and name-collision drops.
- **Several folders together** (`2.52.0`): Cmd/Ctrl-click adds or removes a
  folder in the tree, Shift-click selects a range; the Library lists the
  photos of all of them as one view (with subfolders in Recursive view
  mode, each photo once), kept in Back/Forward and across restarts.
  Importing, pasting and Delete Rejected need one open folder.
- A photo opened from Finder or Explorer fills the filmstrip with its own
  folder (never its subfolders) without adding it to the Library; editor
  round trips still show only their photo.
- The Metadata panel shows the camera (make and model, the make not
  repeated) above the lens, and the file size under the dimensions.
- The Library bottom bar always shows the number of photos in view (after
  filters, search and collapsed stacks), or "N of M images selected" with
  more than one selected.
- Lightroom-style **Lights Out** in Library and Develop: **L** cycles Normal →
  Lights Dim → Lights Out (**Shift+L** backward, both configurable; Escape
  restores Normal first). One fading layer darkens everything except the
  photo without changing the layout, and covers the rest of every screen,
  including the menu bar, Dock, and notification banners on macOS (not on Wayland, where only the app
  window darkens). Lights Out turns off when the window loses focus, for
  example when switching apps. In Develop only the photo being edited
  stays lit; in the Library Grid or List every thumbnail stays lit unless two
  or more photos are selected, in which case only those do; in Culling the
  compared photos stay lit. Dim keeps the interface usable; Lights Out blocks
  clicks outside the photo. Settings → Interface sets the **Lights Dim level**
  (50/70/80/90 %), the **Lights Out screen color** (black, three greys, white),
  and an optional **Lights Out border** around the photo in Develop (1–128 px, same
  colors; Fit zoom leaves room for it). With a border set, the cycle in
  Develop gains a fourth step after Lights Out: the same screen without the
  border, with the photo fitted to the full space. An optional **Lights Out
  file name** writes the photo's file name (with extension) in small, muted
  text under the photo in Develop, in both full Lights Out steps; it is
  left out where there is no room under the photo.
- Fast stepping in Develop: the next two photos in the direction of travel
  and the one behind are prepared in the background (decoded, sharpened and
  shrunk for the Fit view), within the image cache size setting. The current
  photo stays on screen until the next one is ready and is then replaced
  directly; when that takes longer than a moment, the next photo's thumbnail
  stands in for it, in Lights Out too (GPU renderer).
- Customizable bottom toolbar shared by Library and Develop, with Productivity,
  Copy, Stacking (one button with a menu, like Photo Merge), Flags, and
  direct color-label controls; the image count can be hidden too. When the window is
  too narrow, the groups that do not fit move into a » menu on the bar.
  **Toolbar per View and Tool** (Settings → Interface, off by default):
  Library (Grid and List), Cull, Develop, Crop, Masks/AI and Compare each
  keep their own layout, chosen by view and tool, never by the selection;
  Customize toolbar edits the current one, with Use This Layout
  Everywhere and Reset This Layout. Library and Develop start from the
  shared layout. **Hide unavailable buttons** hides buttons that cannot
  act on the selection instead of greying them out.
- Lightroom-style **Metadata** panel next to the Library grid: file
  information, camera details, an **IPTC** editor (IPTC Core as in
  Lightroom Classic: Content, Contact, Image, Status and Copyright, with
  Caption as EXIF `ImageDescription`, Creator as `Artist`, and Copyright
  Status), rating and labels, GPS map, and the full EXIF of the active
  photo. Edits apply to the whole Library selection and are kept in XMP
  with XMP sync on; IPTC written by Lightroom is read in. **Metadata
  presets** (shared preset bar) save the shown photo's fields of the
  groups picked, apply to the selection (empty fields keep the photos'
  own) and are picked in Import.
- Labelled **Info**, **Tagging**, **Export**, and **Develop** switches at the
  top right of the top bar, always shown in Library and Develop, with the
  open panel highlighted. Library: one right panel at a time; Develop opens
  the active photo. Develop: Info, Tagging, and Export show that panel for
  the edited photo only, and Develop returns to the last editing tool; the
  tool bar above the right sidebar keeps only the editing tools (Adjust,
  Crop, Lens & Geometry; Blend Pad, Zone Editor; Masks, Inpaint;
  Presets), with large icons sharing its
  width; clicking the highlighted tool keeps it open. The top bar also stays in
  fullscreen and with native window decorations (without its window
  buttons).
- **Quick Filter** and **Select by** sit in the title bar, left-aligned with
  the bottom toolbar's controls in the main pane below, in Library and Develop. Both stay fully expanded while
  the window is wide enough and collapse to click-to-open icons only when it
  is too narrow; only on Android, which has no top bar, they remain in the
  bottom toolbar. Select by replaces the current selection
  using any rating, RAW/DNG/JPEG/HEIF/TIFF file type, edit-status, color-label, or flag criterion
  without changing active filters. It follows the Quick Filter inline design,
  exposes match counts in tooltips, and provides an in-place clear-selection
  action. The chosen criterion remains visibly active and acts as a toggle;
  clicking it again clears its selection, while manual selection changes remove
  stale criterion highlighting. Its active dot and accent frame indicate only
  selections created through Select by, not ordinary thumbnail selections.
  **Deselect All** is configurable in Keyboard Shortcuts and defaults to
  Command+D on macOS or Ctrl+D on Windows and Linux.
- **Graphite theme** (Plan item 106, in progress): sections and panels
  separated by close grey levels after Lightroom Classic (panel 44,
  section boxes 70, labels 190); the default for new installs (with
  Compact density), selectable beside Dark, Light and Grey. Dark separates
  its panels, boxes and controls about halfway to Graphite (`2.52.0`).
  In every theme, panel sections are edge-to-edge boxes split by a
  dark-over-light divider pair; in Dark and Graphite the section titles
  sit on the panel's own grey and only the content is a lighter box.
  Tool headings are in capitals, one size below the panel titles; in
  Compact they are padded grey bands, one size above the slider names.
  A section's eye is always shown
  at the left of its heading, dimmed while on, lit when off. The same
  divider pair runs between the tools inside a section and between the
  headed sections of other panels and dialogs (Export, Crop, Metadata,
  Lens & Geometry, Import, Copy & Paste, Collage, Transform, Negative
  Conversion, Library View Options). Toolbars (title bar, Develop's
  photo row, bottom bar) share 16 px icons, square tile buttons with a
  lighter tile for the active state, and the divider pair between groups.
  In Develop the bottom toolbar sits between the photo and the filmstrip;
  Shift+T (Window → Toolbar, rebindable) hides or shows it, remembered.
  A Library | Develop module switch at the left of the top bar replaces
  Develop's Back arrow; Info, Tagging and Export stay at the right.
  New installs show a smaller Productivity set (Apply Preset, Auto
  Adjust, Cull); the rest start hidden in Customize toolbar. Denoise is
  in the Photo and right-click menus, not the toolbar.
- **Square corners** inside the window (one theme setting in `styles.css`);
  circles such as slider knobs and colour dots, and the macOS window
  corners, stay round.
- **Menu bar** (Lightroom Classic style; native menus on macOS, the same
  menus behind one ☰ button in the top bar on Windows and Linux, with
  Settings… in Edit, Exit in File and About in Help there): File, Edit, Photo, View, Window and Help, plus
  Library and Metadata in Library and Develop and Tools in Develop. Entries
  run the same actions as the keys and the right-click menus (Open in,
  albums, smart albums and the open album's publishing, culling, virtual
  copies, Photo Merge, Enhance, Auto Adjust, lens corrections, tool panels
  and more), act on the selection, show the bound
  shortcut (following Settings → Keybinds) and grey out when they don't
  apply; on/off entries (subfolders, Left Panel, Filmstrip) show a check
  mark; text fields keep Cut, Copy, Paste and Select All. E and I open
  Export and Info in the Library too.
- Manual image stacks with collapse/expand, Lightroom Classic-style stack
  marks (in the grid and filmstrip every stacked photo, collapsed or
  expanded, has a clearly darker cell, with grip bars where the stack
  starts and ends and a line of its own shade after its last photo; the
  top shows a count square, the other members a
  small stack icon; the count square, the grips and Alt/Option+S
  collapse or expand the stack), drag
  ordering,
  move-to-top covers, and matching Develop-filmstrip presentation. Stacking a
  selection adds it to, or merges, the stacks it touches (Lightroom's Group
  into Stack); configurable Command/Ctrl+G and Shift+S shortcuts stack the
  selection and move the selected photos to the top of their stacks
  (several stacks at once; in a stack with several selected, the active
  photo). Expand/Collapse
  Stack acts on every stack in the selection, following the active photo's
  stack (collapsed: all expand; expanded: all collapse). When filters
  or search hide a collapsed stack's cover, its first matching member
  represents the stack.
- Lightroom-style **Auto-Stack by Capture Time** for the selection or the
  current view, with a 1-second to 1-hour gap and a preview of the resulting
  stacks; photos already in a stack are left unchanged.
- **Stack by Name** for the selection or the current view: photos of one
  folder sharing a name root (up to the end of the first number, up to
  the Nth `-`, `_` or space (all counted alike), or the first N
  characters) are stacked
  after a preview. New name stacks replace older name stacks and
  automatic edit/export stacks where they overlap; time, manual and
  older stacks are left alone and their photos skipped. Menus, menu bar
  and a bindable shortcut.
- **Top of New Stacks** setting (current order, RAW, JPEG, HEIF or TIFF
  file, highest rating, biggest file, biggest image) for the stacks of
  both dialogs until a dialog is used; each dialog then reopens with the
  choices it last stacked with (top rule, name root, characters,
  separator, time gap); ties keep the grid order. Group into Stack keeps the active
  photo on top and created images keep their RAW on top.
- Automatic stacking of physical copies, virtual copies, and exported images,
  with optional automatic expansion. An export's stack stays in ThisIsRAW
  (not in XMP), so nothing is written beside exported files.
- Only RAW files get a `.tirdata` just to cache EXIF; other images get one
  once they are edited, rated, tagged or stacked. Viewing a photo in
  Develop writes nothing until something changes.
- Configurable external-editor round trip, like Lightroom's Edit In: add
  Photoshop, Pixelmator Pro, or any desktop editor executable in Settings →
  Export (an installed Photo Craft is found and offered automatically),
  choose TIFF, JPEG, or ask-each-time per editor, then right-click one image
  in the Library or the image being edited in Develop (**Open in**) to open a
  16-bit TIFF or JPEG copy in that editor. As in Lightroom Classic with
  Photoshop, the copy appears beside the original as `<name>-Edit`
  (`-Edit-2`, … when taken), stacked with it, only once it is saved in the
  editor; later saves update it. The editor works on a hidden working copy
  in the photo's own folder, so a Save that asks for a location (Photo
  Craft) opens there. Several edits can run at once, saves made while
  ThisIsRAW was closed are picked up on the next launch, and unsaved
  working copies are removed after 7 days. An editor that quits with an
  error right after starting is reported instead of being waited for.
  Hidden files (dot names) are never listed in the Library.
  With several photos selected, each editor entry opens every one as its
  own copy, one after another, as Lightroom Classic's Edit In does.
  **Open in → Open as Layers** (two or more photos selected, as in
  Lightroom Classic): one 16-bit layered TIFF, one layer per photo named
  after its file, the first selected on top, different sizes centred on a
  canvas that fits the largest; once saved, it appears beside the first
  photo as `<name>-Edit.tif` with its EXIF, stacked with it; editors
  without layers show the combined image; above 10 photos it asks first.
  **Open in → Original File** opens a non-RAW file itself and refreshes its
  thumbnail when it is saved.
- Rejected, Selected, Deferred, and Unflagged states with keyboard shortcuts,
  thumbnail badges, rejected-image dimming (the photo in the grid, filmstrip
  and culling; the whole row in the list), filtering, and rejected-file
  deletion for the currently loaded folder view (bottom-bar button and
  **Delete Rejected Files** in the photo, Library background and Develop
  right-click menus).
- **Pair culling** for RAW+JPEG and RAW+HEIF shots: a flag, rating or
  colour label set on a collapsed group or a collapsed stack whose files
  share one name reaches every file of that shot (setting "Collapsed
  pair acts on both files", Settings → Library, on by default); other
  stacks, expanded stacks and single tiles act on one file. **Keep RAW
  Only** and **Keep JPEG/HEIF Only** (Photo → Flag menu, right-click
  menu, optional bottom-toolbar buttons, bindable keys without
  defaults) reject the other side of every pair in the selection,
  whatever the grouping, move the kept file to the top of its stack,
  and toggle back when pressed again; a toast offers Undo. The pair
  badge strikes through the dropped side. Delete Rejected's
  confirmation counts whole pairs, JPEG/HEIF only, RAW only and other
  files, and a deleted RAW takes the shared XMP with it when only its
  JPEG/HEIF stays.
- **Elimination culling** in the Library's Culling view (ported from
  upstream): up to 12 selected photos side by side in even rows (− and +,
  remembered; "Showing X of Y selected" when more are selected). Backspace
  (rebindable) or a frame's × removes the photo under the pointer (else the
  active one) and deselects it; the next selected photo in list order takes
  its slot while the others stay put. Cmd/Ctrl+Z, Edit → Undo or the undo
  button brings removed photos back into their slots; the last photo cannot
  be removed. Small frames hide less important bar controls.
- **Refine Photos** (Lightroom Classic's Library → Refine Photos,
  Cmd/Ctrl+Alt+R, Library menu and the grid background's right-click
  menu): after one confirmation with both counts, every unflagged photo the
  grid shows (after filters and search, including photos in collapsed
  stacks) becomes Rejected and every Selected one Unflagged; Rejected and
  Deferred stay. A toast offers Undo.
- **Metadata filter bar** (Lightroom Classic's Library Filter › Metadata):
  toggled from the Library header or `\`, columns above the grid list
  the values found with counts; Date as Year › Month › Day, Camera, Lens,
  Focal Length by default, each column switchable to ISO, Shutter Speed,
  Aperture, Megapixels, Dimensions, Keyword, Label, Flag, Rating, File
  Type or the IPTC fields Creator, Country, State / Province, City,
  Location, Copyright Status and Job (also smart album rules; text that
  differs only in case or spacing is one value), up to eight columns. Megapixels (10 MP steps, 100+ MP) and
  Dimensions (the long edge, 1000 px steps, 10000+ px) list ranges of the
  original pixel size; smart albums pick the same ranges with Is and
  compare exact values with at least, at most and in range.
  Click, Cmd/Ctrl-click and Shift-click pick values; values in
  a column add up, columns narrow each other; counts follow the other
  filters and the search. Picks join the active filters and Clear All
  and filter only while the bar is shown: hiding it shows every photo
  again, showing it brings the picks back; columns, picks and the bar's
  state are remembered; photos still being read wait until their EXIF
  is known.
- **Library filter presets** (Lightroom Classic's Library Filter
  presets): a preset menu in the Library header, beside Search, saves the Quick
  Filter and the metadata bar (picks, columns, shown or hidden; not the
  search) by name; picking one restores them. Defaults Filters Off,
  Flagged, Rated, Unrated, Edited and Unedited are added once and are
  editable like any preset; a red `*` marks changes, which update the
  preset in one click; rename, delete, export and import as JSON. The
  Library filter is checked through the same rules smart albums use.
- Unified **Quick Filter** controls for unrated and rating thresholds,
  file types (RAW, DNG, JPEG, HEIF incl. `.hif` and TIFF buttons that combine; none on shows
  every type, including PNG, WebP and other formats without a button; RAW and DNG are apart as in
  Lightroom Classic, in every filter: Quick Filter, Select by, the metadata bar's File Type column,
  smart album rules and filter presets, so RAW means camera RAWs only), edited/original status, stacks only
  (photos in a stack; a collapsed stack shows its top photo; smart albums' "In a Stack" rule), color labels, and flags, with an
  in-place clear-all action and a persistent active-filter indicator. Rating
  filters and rating-based selection provide explicit **up to (≤)** and **and
  up (≥)** comparisons, with star highlights matching the selected range. The
  top **View Options** menu remains focused on display, sorting, metadata, and
  grouping controls, while the Library header retains its compact active-filter
  summary. In the Recursive view its **Group by folder** switch (on by
  default, remembered) turns the per-folder headers off for one flat grid
  in the sort order.
- **Thumbnail numbers like Lightroom Classic's**: each photo's place in
  the current view, large and faint in the grid tile's corner (a soft
  blend keeps it visible on dark and bright photos) and bold in the
  filmstrip.
- **Cells like Lightroom Classic's**: grid and filmstrip cells touch,
  parted only by a thin line (greys per theme). The cell turns bright
  behind the active photo, with a dark edge around the photo, and mid-grey
  behind the selected ones; hover outlines it. A colour label colours the
  whole cell; on an active or selected photo it frames the photo instead.
  A rating shows as stars under the photo (display only). In the grid the
  file name, file type and EXIF stand above the photo; Show EXIF (View
  Options, the Library menu or T: off, on hover, always) hides only the
  EXIF lines, and on hover they keep their place. The filmstrip also dims every photo but the
  active one and draws the active one a little smaller.
- Compact neutral file-type badges in Library grid and list metadata, using a
  shared `RAW` label for camera formats, `DNG` for DNG files (as the filters
  tell them apart) and normalized labels such as `JPG` and
  `TIF` for rendered files. Grid metadata also shows the image pixel
  resolution and megapixel count from EXIF, with a metadata-only RAW-decoder
  fallback for camera formats that omit EXIF pixel-dimension tags.
- Configurable shortcuts for Library Grid and flag actions.
- Lightroom Classic's shortcuts as the starting point for what is bindable:
  Show in Finder (Cmd/Ctrl+R), Unstack (Cmd/Ctrl+Shift+G), Create Virtual
  Copy (Cmd/Ctrl+'), Auto Adjust (Cmd/Ctrl+U), Black & White (V), clipping
  warnings (J), Tagging panel (Cmd/Ctrl+K), Keyboard Shortcuts (Cmd/Ctrl+/),
  filmstrip (F6), left panel (F7); Cull and List view, Delete Rejected,
  the five Photo Merge tools and Denoise bindable without a default. D in the Library
  opens the photo in Develop. A cleared shortcut stays off; each row in
  Settings → Shortcuts can clear its key or restore its default, and Esc
  cancels recording.
- Library back/forward history across folders and albums, which returns to
  where the grid was scrolled; the folder tree scrolls to the folder or album
  shown, also after its search is cleared. Grid-row Up/Down navigation, Copy
  Image Path (Command/Ctrl+L), and copying adjustments with several images
  selected.
- Folder scans skip hidden folders and cache folders marked with a
  `CACHEDIR.TAG` file (such as build output). With subfolders shown, a
  subfolder that cannot be read is left out with a warning naming it.
- Rating filters and Select by offer ≤, =, and ≥ comparisons; the Quick
  Filter's open state and every filter choice persist between launches, and
  filters apply before RAW+JPEG grouping.
- Albums like Lightroom Classic's collections: drag photos onto an album
  (groups and folder drags refused), a target album (right-click Set as /
  Clear Target Album, marked "+" in the tree) filled or emptied with
  Shift+B, the photo right-click menu or Library → Albums, New Album
  (Cmd/Ctrl+N or the Albums header "+") that can include the selected
  photos and become the target, and a toast with the number added.
- Show in Library Folder (LrC's Go to Folder in Library; photo right-click
  wherever the photo's folder is not the open one, Library → Albums,
  rebindable key without a default): opens the photo's folder in the
  current view mode, unfolds the folder tree to it and selects the photo
  (a virtual copy: its original's folder), expanding a stack that hides
  it; Back returns to the view; in Develop the photo stays open and the
  filmstrip lists the folder.
- Export Album (album right-click or Library → Albums while it is open):
  opens the album and the Library export panel with all its photos, the
  selection untouched (from Develop it returns to the Library first);
  leaving the album turns the panel back into the selection export.
- Inside an album the Library Export panel opens on the album (its
  Publish, or an album export) even when photos are selected; an
  Album | Selection (N) switch on top exports only the selection, and
  the panel returns to the album once nothing is selected.
- Publish albums to a folder (like LrC's publish services), from the
  album's export panel: an album bound to a folder and the panel's
  settings (rendered formats only) shows its new, changed and to-delete
  counts, and the panel's main button becomes Publish N Photos (one-off
  exports go through a selection, as in LrC); Publish writes only new
  and changed photos (edit, original or
  settings; not ratings, labels, flags or keywords), Republish All writes
  every photo, removed or renamed photos' files are deleted after a
  confirmation, files ThisIsRAW did not publish are replaced only when
  chosen. The destination is never listed; records follow renamed and
  moved photos and go with settings backups. Not on Android.
- A published album's grid is split into LrC's sections: New Photos to
  Publish, Modified Photos to Re-Publish, Published Photos (empty ones
  hidden, collapsible, sort kept inside
  each; the filmstrip, selection and editor navigation follow the same
  order).
- A published album's Export panel shows and edits the album's own
  settings (saved to it as they change); the panel's other settings
  return when it leaves the album. Its Publish block sits on top:
  destination (folder or cloud icon) with Change…, "N waiting · M
  published" (plus files to delete, missing originals) and a … menu
  with Republish All and Stop Publishing…; no Destination section.
- A Publish bar above a published album's grid (Library only):
  destination, "N waiting · M published", Publish N Photos (with its
  progress while it runs) and Settings… (opens the album's Export
  panel). In the bar and the panel, "N originals missing" lists those
  photos' paths (an album cannot show a photo without its file) and
  offers Remove from Album.
- Album right-click Publish entries: Set Up Publishing… (unpublished
  album; opens the panel on the Folder / SFTP choice), Publish N Photos,
  Republish All (both open the album first) and Stop Publishing…;
  greyed while an export or Publish runs.
- The Albums list marks published albums with the destination icon
  and their waiting count (accent). The count is remembered in the
  album's publish record: updated after a Publish, while the album is
  open, per edited photo and for added photos; no photo is read for it.
  Changes made outside the app show once the album is opened.
- Mark as Up-to-Date (LrC) on photos in a published album's Modified
  section: records them as published as they are, writing nothing;
  photos that would get a new file name are left for a Publish.
- Publish albums to an SFTP server: Set Up Publishing… asks Folder or
  SFTP server; reusable servers (name, host, port, user; SSH Key as
  `ssh` finds them (ssh-agent, then `~/.ssh/id_ed25519`, `id_ecdsa`,
  `id_rsa`), one key file, or password) are added, edited, removed and tested in the setup
  dialog, and an album picks a server and remote folder. Passwords and
  passphrases are asked per connection, or kept in the OS credential
  store only with Remember. New hosts are trusted only after the user
  compares the fingerprint (`~/.ssh/known_hosts` is honoured); changed
  or revoked host keys are refused (Forget Host Key clears the app's own
  record after a confirmed change); modern algorithms only. Uploads go
  through `.part` files renamed when complete, with progress and cancel.
- **Smart albums** (LrC's smart collections): albums whose photos are
  found by rules across the library index, live as photos change. A rule
  editor (Match all / any / none, rows of field, condition and value,
  Alt/Option-click "+" for a nested group) with a live photo count;
  fields: rating, flag, colour label, keyword, AI tag, file name, file
  type, has edits, album, folder, capture date (incl. in the last N
  days/weeks/months/years), camera, lens, focal length, ISO, shutter,
  aperture, with "is empty"; folder by contains / does not contain
  (typed part of the folder path, any case) or is (a picked folder and
  its subfolders). Own icon and count in the album tree, in a
  group or at the top; New Smart Album from Filter; right-click Edit,
  Rename, Duplicate, Move To, Export Album, Delete. Saved apart from the
  albums (`smart_albums.json`), so older builds still read the albums.
  Not published.
- Export format Original (like LrC): copies each original unchanged (no
  render, no sidecars) with the File Naming template, each keeping its
  extension; virtual copies are skipped and counted; clashes ask as for
  an export; saved in presets. Not on Android.
- One set of export settings (and selected preset) shared by Develop's
  Export tab and the Library's export panel.
- Add Folder is a button below the folder search, always visible.
- The selection advances when a rating, flag, label, or tag change hides the
  active image under the current filter.
- File-name templates for rename, import, and export with the syntax
  `{token:format|filter?fallback}`: the original tokens
  (`{original_filename}`, `{original_filename_number}`, `{sequence}`,
  `{YYYY}`…`{ss}`), `{YY}`, `{filename}` (current name; the
  `{original_filename}` tokens use the name from before the first rename,
  kept in the sidecar and XMP `xmpMM:PreservedFileName`), dates (`{date:…}`/`{capture:…}`, `{filedate:…}`,
  `{today:…}`), `{seq:width:start=N}`, EXIF (`{camera}`, `{lens}`,
  `{iso}`, `{focal}`, `{aperture}`, `{shutter}`), library (`{rating}`,
  `{label}`) and three Custom Texts `{text}`, `{text2}`, `{text3}`;
  filters `upper`, `lower`, `slug`, `trim:N`.
  Names use the capture time as the camera recorded it and are cleaned
  for every file system. A warning shows when a multi-file template is not
  unique.
- Safe rename: all or nothing with rollback, a case-insensitive clash
  check across the whole batch (including leftover sidecars), case-only
  renames and name chains; `.tirdata`, virtual-copy sidecars and both XMP
  naming styles move with the photo. The shared stem XMP of a RAW+JPEG
  pair stays or moves with the RAW; for other photos sharing a name, a
  partner left behind keeps it and the renamed file gets a copy. A RAW and
  another photo renamed to one name become a pair: the RAW's XMP takes the
  stem name, the other's becomes `IMG_1.JPG.xmp` (an unused second XMP goes
  to the Trash); renamed apart, it gets its stem XMP back. An
  `IMG_1.JPG.xmp` of another program, such as darktable, keeps that form of
  name (`2.58.1`). Albums, keyword index, thumbnails and external-edit
  sessions follow the new name.
- Lightroom-style Rename dialog for one or many photos (F2, rebindable, or
  Library → Rename Photos…): grouped token
  chips, live preview of the first and last name, inline template errors,
  clash and missing-value warnings (Rename disabled on clashes), a Custom
  Text field per `{text}`/`{text2}`/`{text3}` used (kept with a saved
  template, else the last texts used), and
  sequence numbers in grid order. Saved filename templates
  (save, update, rename, delete, export, import; six starters), stored
  once in the settings for rename, export and import.
- Export and Import use the same template editor (saved templates,
  chips, inline errors, Custom Text, example name); the default export
  name is `{filename}_edited`; a photo imported under a new name
  remembers its camera name.
- Lightroom Classic-style import (Plan item 64, phases 1–4): Import
  Presets of keywords, metadata preset and file naming, including
  which saved file name template was picked, shown by name (shared
  preset bar: save, update, rename, delete, export, import; the last
  one used loads again; a switch decides whether a preset's empty
  fields clear the dialog's); keywords and a metadata preset for every
  imported photo (keyword suggestions from the Library; the metadata
  preset remembered), XMP sidecars
  imported with their photos; an Import
  button in the Library header and Cmd/Ctrl+Shift+I; a source of a
  folder (subfolders optional), single files, or a card or camera drive
  (`DCIM`, found by itself; connecting one opens Import unless turned
  off in Settings → Library); on macOS also a camera connected over USB
  that is not a drive (PTP, as Image Capture reads it; Plan item 138,
  `2.7.0`–`2.8.0`; iPhones and iPads left out), always a Copy; on Linux
  such a camera as the desktop's GVfs serves it (GNOME, Cinnamon, Xfce;
  one source per card slot; `2.11.0`), also always a Copy; every photo
  written under a hidden name and named when complete (from cards and
  folders too since `2.11.0`); an
  optional "Don't import suspected duplicates" (`2.9.0`; same original
  name, capture time and size as a Library photo, as in Lightroom
  Classic; remembered and kept in Import Presets); the
  source's photos in a preview grid by
  capture day (each day collapsible) with per-photo and per-day ticks
  (Shift-click ticks or unticks a range, `2.10.0`), Check All / Uncheck All, imported in
  capture order; Previous Import at the top of the Albums list with the
  photos of the last import, which the Library opens by itself as an
  import starts and fills as photos arrive (`2.10.0`; kept across
  restarts, following renames, moves and deletions); a remembered
  destination (one outside the Library is added to it); date subfolders
  from a list or a custom `YYYY`/`MM`/`MMMM`/`DD` pattern with an
  example path; Copy or Move; a taken name gets a number (shared by
  RAW+JPEG partners) or is skipped; failures no longer stop the import;
  progress with Cancel in the library activity toast; a summary of what was imported,
  numbered, skipped or failed. The dialog reopens with its last choices
  (always on Copy). Its layout follows the Export panel: a title bar,
  the source bar over the photos on the Library grid's ground, headed
  sections beside them (Import Preset, Destination with Copy or Move
  and subfolders, File Naming with taken names, Metadata), and the
  example path with Start Import in a bottom bar.
- Caps Lock auto-advance after applying ratings, color labels, or flags.
- Color label sets: the five label colours get names from a set (built
  in: Default, Review Status, Bridge Default; switched with one click in
  Metadata → Color Label Set; user sets saved, renamed, exported and
  imported in Edit Label Sets…). Unlike Lightroom Classic, a photo
  stores its colour, so switching sets changes only the names shown and
  the name written to `xmp:Label`. A label matching no colour is a
  Custom label, shown as a white chip with its text. Filters, the
  metadata bar's Label column and smart albums offer Custom (any Custom
  label) and each Custom text; the smart album rule Custom Label Text
  matches Custom labels only, so a set switch never changes an album.
  Library → Map Labels… gives Custom texts a colour and confirms or
  changes the colour picked for a text two sets name differently; Edit
  Label Sets… counts photos whose XMP label was written under another
  name and rewrites them (Update XMP Labels); opening a folder labelled
  with another set offers to switch (Switch, Not Now, Don't Ask Again
  for This Set). Settings → Keyboard offers Lightroom Classic's label
  keys (6–9) as a preset.
- Sidecar clean-up (`2.58.0`): Library → Clean Up Sidecars… scans the open
  folder with its subfolders, or the whole Library, for sidecars no photo
  uses and lists them by reason in collapsible groups: redundant XMPs ThisIsRAW created
  (ticked), and, unticked, those of other programs (`2.58.1`), sidecars
  whose photo is gone, kept copies of damaged sidecars and RapidRAW's
  `.rrdata` beside a `.tirdata`. The ticked files, each checked again
  first, go to the Trash or to `_Deleted Sidecars` in the scanned folder,
  which the Library does not show; Lightroom presets are left alone.
- Duplicate finder (`2.40.0`): Library → Find Duplicates… groups photos
  with the same image data (metadata aside; a fingerprint confirmed by
  hashing all of the image data) and the same shot saved as different
  files (camera, serial, capture time with sub-seconds or image ID, else
  the original name; same file type and pixel size). Scope: Library,
  current source (the folder or album shown, with subfolders under Show
  Subfolders) or selection, each comparing only its own photos
  (`2.40.1`); copies in one stack and photos with chosen keywords
  can be left out; virtual copies and RAW+JPEG pairs never count. The
  result is a Duplicates view beside Previous Import, kept until the
  next search and following renames, moves and deletions, with one
  header per group: its reason, the photo to keep and why (reorderable,
  switchable keeper rules) and Reject the Others (Undo); Library →
  Reject Suggested Duplicates does every group. Nothing is deleted.
  Fingerprints are cached, so later searches read only new or changed
  files; progress with Cancel. Likely duplicates (`2.41.0`, optional):
  the other photos grouped by weighted metadata (names, capture time,
  file size, pixel size, location, camera, lens, exposure; Required/
  Strong/Medium/Weak, a lowest confidence, tolerances under Advanced;
  an anchor criterion must match), each group complete-linked and shown
  with its weakest pair's confidence. Find Duplicates presets: three
  built-in (Likely: Conservative/Balanced/Aggressive) plus saved ones
  with export/import, holding every choice but the scope. Marking
  (`2.42.0`): optional keywords on the photos not kept and on those
  kept (names in Settings → Tagging; XMP), an album folder with an album
  per group, or a dry run; the finder records what it set (Reject the
  Others too) and clears only that, now or before the next search. Each
  photo has a Keep / Cull button (`2.52.0`) that starts from the
  suggestion and allows several keepers; Cull rejects, Keep clears it,
  and the keywords follow when marking uses them.
- Main Settings access from both Library and Develop. The Settings window
  has ten pages listed down the left (Interface, Library, Editor, Tagging,
  Processing, AI, Export, Storage, Shortcuts, About), one line per setting
  (name and description left, control right), and a search field that
  shows the matching settings and shortcuts from every page; a setting
  that needs a relaunch shows Save & Relaunch at the top of the window.
- Optional launch directly into the last library, bypassing the splash screen.
- Proprietary `.tirdata` sidecars keep ThisIsRAW edits, metadata, and virtual
  copies separate from RapidRAW. Settings provides an explicit non-destructive
  importer for compatible `.rrdata` files that never overwrites existing
  `.tirdata` data or alters the RapidRAW originals.
- **Import Lightroom Edits**: non-destructive Lightroom Classic XMP
  translation preview for selected physical images. RAW photos are switched
  to the Natural tone mapper (Lightroom's settings are made on top of Adobe
  Standard), shown as its own reviewed change, and Lightroom Exposure is
  converted to the same number of stops. A RAW's white balance imports in
  Kelvin one to one (mode, Temperature, Tint), a JPEG's as the relative
  sliders. A creative profile's (Look's) tone curve and settings join the
  edit's, and Lightroom's tone curves (profile, region and point curve)
  are redrawn with Lightroom's shape. An enabled lens profile turns on
  ThisIsRAW's automatic lens profile with Lightroom's Distortion and
  Vignetting amounts, and Remove Chromatic Aberration turns on TCA; crop,
  straightening and Transform are not imported (warned). Edits from
  Process Version 2010 or 2003 are warned, naming the old-process Basic
  settings they use, which are not imported. Lightroom's B&W
  Mix imports into B&W Mix whenever the XMP holds it (black-and-white
  edits and presets; Lightroom writes none for colour photos), converted
  per colour through tables measured from Lightroom exports, the user's
  values over a profile's; black-and-white imports add a Blues lift to
  match Lightroom's plain conversion and leave the Color Mixer's HSL out
  (Lightroom ignores it in black and white, warned). A preset whose profile is only named
  (a stub) turns black and white when that profile is one of Adobe's or
  a camera's monochrome profiles. Lightroom presets (`.xmp`, `.lrtemplate`) go through the same
  translation, so a preset and an imported edit with the same settings
  render alike; presets take no lens or geometry settings. Lightroom's
  masks import as masks: radial and linear gradients, luminance ranges
  and AI parts (Subject, Objects with their box, landscape parts, Sky)
  with their add, subtract, invert and opacity, and each mask's local
  sliders, tone curve and Color swatch (as its Color Grading global
  wheel, approximate) scaled by its Amount. AI parts take Lightroom's own bitmaps
  from the photo's `.acr` sidecar, else ThisIsRAW's AI makes them on
  import (said in the review). A mask with a part not imported (brush,
  People, colour or depth range) comes in hidden with a warning. Importing again replaces only the
  masks that came from Lightroom; the user's own masks stay. Each image's detailed proposed mappings and confidence are
  available from a collapsed review disclosure,
  leaves `.tirdata` and Lightroom XMP untouched until explicit approval, then
  merges only approved supported fields while preserving ThisIsRAW-only edits.
  Successfully changed images regenerate their grid thumbnails from the new
  adjustments without reloading or blocking the complete Library. Available
  from the Library and Develop thumbnail menus and the Develop image menu; the
  review warns, per image, per change, and for the approved selection, when a
  change would replace an existing ThisIsRAW edit.
- Bulk preset application for selected images or multiple selected folders,
  with direct-folder and recursive scopes, search, progress, cancellation, and
  background continuation.
- Persistent Library and Develop sidebar widths.
- Optional empty-folder hiding that preserves configured and pinned roots while
  removing branches with no supported images.
- Folder photo counts and empty-folder hiding use per-folder counts remembered
  in the catalog (Lightroom Classic style), so a launch does not walk the
  library roots; a folder is recounted when opened, when ThisIsRAW changes its
  files, or with the folder menu's Refresh. The counts show while the
  sidebar is hovered, or all the time with Settings → Library → Always
  Show Image Counts (folders and albums, as in Lightroom Classic).
- Responsive loading for large direct and recursive folders, with transactional
  folder/album navigation, embedded image and folder-tree catalog snapshots,
  persistent cross-launch thumbnail references, progressive root-tree
  refinement, and generation-guarded state commits. Cataloged content and
  navigation appear immediately while the filesystem is revalidated in the
  background; temporarily unavailable roots retain their last usable tree.
  Sidecar/XMP reconciliation uses bounded background workers, and optional AI
  indexing yields to visible thumbnails and cannot refresh an unrelated folder.
  AI tagging, the keyword scan and thumbnails that are not on screen
  (prefetch, Refresh, after multi-photo edits) run at low priority and
  wait, between photos, for everything the user starts: delete, move,
  copy, rename, import, Develop, AI masks and exports; during long work
  they still do one photo every 30 seconds. Ratings and labels of large
  folders load at low priority without waiting. AI tagging starts after
  the folder's thumbnails and uses one processor core (`2.53.7`).
  Files, `.tirdata`, and XMP remain authoritative; the bundled SQLite catalog
  requires no server.
- **Background Activity** (`2.54.0`): a list of everything the Library does
  in the background, with progress: photo info, thumbnails after edits,
  folder thumbnails, Refresh Folders, the keyword scan, AI tagging, and
  background AI Denoise and Super Resolution. It opens from an icon in the
  top bar (there while something runs or was cancelled) or by clicking the
  progress note. The tasks take turns in that order; photo info and the AI
  results run beside them. Folder thumbnails, Refresh Folders, the scan and
  AI tagging have Cancel and Restart: finished photos are kept, and the rest
  is done after Restart or when the folder is opened again.
- The library catalog location is visible and customizable in Settings → Library;
  changing it safely moves the existing catalog, with an option to restore the
  platform-default location.
- Thumbnail-prioritized cold-folder loading with delayed, bounded, cancelable
  background EXIF extraction. Catalog thumbnails display immediately and
  previously loaded EXIF remains visible from a bounded in-memory folder cache
  while that folder is revalidated in the background.
  visible Grid/Culling items are then validated against source and current
  sidecar adjustment cache keys. Develop autosaves coalesce superseded
  thumbnail renders so stale jobs cannot replace the latest edit. All adjusted
  thumbnail entry points reuse the Develop GPU pipeline and refuse to publish
  an inaccurate unprocessed fallback; renderer-version changes invalidate
  incompatible cached thumbnails once. Folder navigation replaces obsolete
  visible-thumbnail work with the new active folder's requests. **Refresh
  folders** re-renders a folder's thumbnails on one separate low-priority
  worker; direct/recursive scope follows the current Library mode.
- **Thumbnail folder prefetch** (setting "Prepare All Thumbnails When a
  Folder Opens", Settings → Library, on by default): an opened folder's
  missing thumbnails are made in the background in grid order (collapsed
  stack members and, in the recursive view, subfolders included), with a
  "Preparing thumbnails n/m" in the library activity toast. On-screen
  thumbnails go first, the fill uses all but one worker at background
  priority, pauses while Develop, export or AI-mask work runs, and stops
  when the folder changes. Settings that change thumbnails, Refresh and
  Clear Thumbnail Cache restart it.
- An on-screen RAW thumbnail that needs a full render shows the camera's
  embedded preview first, with an hourglass mark, until it is ready.

## Develop

- **White balance in Kelvin (Plan item 139)**: RAWs set their white as a
  colour temperature (2000–50000 K, mired-spaced slider) and Tint
  (−150…+150), as Lightroom Classic, rendered as if the camera had
  balanced for that light; As Shot reads the camera's own white. A
  dropdown offers As Shot, Auto, Daylight, Cloudy, Shade, Tungsten,
  Fluorescent, Flash and Custom (JPEG/TIFF: As Shot, Auto, Custom).
  Auto votes per pixel for a plausible light, so large coloured areas
  do not pull it. The white balance picker samples the GPU preview and
  sets the white that renders the spot neutral. JPEG/TIFF files, masks,
  RAWs without a colour matrix and edits made with the earlier relative
  Temperature/Tint keep the relative sliders (`whiteBalanceVersion`).
  Presets, Copy & Paste (one "White Balance" tick) and Auto Sync carry
  white balance as Lightroom does: a RAW's Kelvin white applies to RAWs
  only, relative sliders to JPEG/TIFF only, As Shot to every photo, and
  Auto is measured again for each photo. Upgrade to Kelvin (a notice in
  the White Balance section, plus menu bar and thumbnail menu entries for
  the selection) converts an old relative RAW edit to the closest Kelvin
  white once. The Orbit Blend Pad's Temperature and Tint shift a Kelvin
  white in mireds and Tint, about as strongly as the relative sliders.
- **Edge-aware tone sliders (RapidRAW "Furka" engine, ported in wave 5)**:
  Highlights, Shadows, Whites and Blacks move each area's tone on an
  edge-aware base and keep its detail, with no halos; Highlights recovers
  more and holds clipped areas at the tone mapper's white (Basic, AgX, and
  Natural's headroom for RAWs); Blacks reaches true black and can lift
  what Contrast crushed; Whites (to the right) and Blacks reach as far
  as Lightroom Classic's, moving the white and black points of the whole
  photo (fork tuning); Contrast curves around the photo's own median;
  Clarity and Structure work on the same base; Dehaze estimates the haze
  colour from the photo (negative values add mist). Existing edits render
  with the new engine.
- **Lightroom-like Dehaze** (`2.25.0`, fork): a second Dehaze, fitted to
  Lightroom Classic's, that also acts on clear photos: positive removes
  the haze veil without the guards of upstream's (darkening bright, flat
  areas most, adding detail and colour), with the haze measured on the
  finished picture before it (after Exposure, the tone sliders and the
  tone mapper); negative flattens detail and
  adds a light mist. An edit stores which Dehaze it uses
  (`dehazeVersion`, in `.tirdata` and XMP): new edits, edits without
  Dehaze and Lightroom imports use the new one; edits that already use
  Dehaze keep upstream's until **Use Updated Dehaze** (Dehaze tool,
  thumbnail menu, menu bar). Paste, sync and presets carry the version
  with Dehaze; Auto Adjust sets half its Dehaze on the new one.
- **Halo-free Sharpening (RapidRAW "Furka" engine, ported in wave 5)**:
  fine detail plus a slightly wider edge-aware band, the same at any
  Exposure, held within each pixel's neighbourhood so it draws no halos;
  Threshold cores faint detail, Luminance NR raises it so noise stays
  removed, and negative Sharpening softens without wormy edges. A micro
  band (RapidRAW `de37aa47`, item 127) brings out fine texture away from
  clean edges, so the slider keeps adding punch up to 100. Masks
  keep their own Sharpening and Threshold. Manual Chromatic Aberration
  shifts red and blue by fractions of a pixel. Existing edits render with
  the new sharpening.
- **Noise Reduction engine (RapidRAW, item 127)**: Luminance and Color
  run as their own GPU pass before the other adjustments. The noise is
  measured from each photo (before Lens Blur); luminance gets DCT
  thresholding and Wiener filtering per pyramid level plus a DA3D
  refinement, colour a single pass with a guided filter. Same result in
  preview and export, per-mask amounts. If it fails, the editor warns
  and shows the photo without it, and an export fails. Existing edits
  use the new engine.
- **Read noise below black kept (RapidRAW `798e846a`, item 127)**: the
  demosaic measures the sensor's read noise and keeps the noise below
  black, so deep shadows of RAWs such as high-ISO Canon CR3 files are
  neither lifted nor tinted magenta. Previews and thumbnails shrink the
  photo with a plain area average.
- **GPU demosaicing (RapidRAW "Furka" engine, ported in wave 5)**: Bayer
  RAWs use RCD with residual interpolation (no maze patterns, no green
  checkerboard in bright flat areas), Fujifilm X-Trans RAWs three-pass
  Markesteijn; on the graphics card, with the same method on the
  processor as fallback. Colour, white balance and highlights are
  unchanged; thumbnails keep the fast decode.
- **Capture sharpening (RapidRAW "Furka" engine, ported in wave 5)**:
  RawTherapee-style deconvolution of RAWs with the blur radius measured
  from each mosaic, sparing flat areas and nearly clipped highlights; on
  the graphics card with a processor fallback. One app-wide strength
  (Settings → Processing → Capture Sharpening, 0–100, default 100)
  replaces the base pre-sharpening; non-RAWs get none. Super Resolution
  keeps the pre-sharpened input its model was trained with.
- **Hot pixel removal (RapidRAW port, wave 11)**: stuck bright or dark
  sensor pixels in RAWs are replaced from their same-colour neighbours
  before demosaicing; only isolated single pixels change, so stars and
  fine highlights are kept. On the graphics card with a processor
  fallback; Settings → Processing → Hot Pixel Removal, on by default.
  Thumbnails skip it (invisible at their size).
- **Compare Before and After**, like Lightroom Classic: Side by Side
  (zoom and pan linked) or a split of one photo, left/right or
  top/bottom, with a draggable line; small "Before"/"After" labels in the
  photos' corners, and a thin gap between the Side by Side photos. The toolbar's Compare button or **Y**
  opens the layout last used (right-click the button to choose one; while
  Compare is on, three layout buttons beside it switch layouts);
  **Shift+Y** and **Alt+Y** toggle the two splits, and **Y** in a split
  switches to Side by Side; all are rebindable and in the Develop menu. Layout and line position are remembered in the app's
  UI state. Works in Lights Dim and Lights Out. Before is the photo with
  every setting reset but its crop, rotation, flips, transform and lens
  corrections; **B** (Show Original) shows the same Before over the whole
  photo, and turns Compare off.
- **Show Focus Point** (View menu, like Lightroom Classic): the AF area
  the camera recorded, drawn over the photo in Develop where the edit
  shows it (lens corrections, Transform, quarter turns, flips,
  straightening, crop). OM System/Olympus (the area that focused),
  Fujifilm (the focus point) and Canon (the points in focus), RAW and
  JPEG; read from the maker notes only for the photo on screen while
  it is on. Manual focus or other cameras: nothing, with a brief note.
  Its colour is set in Settings → Interface (White, Red, Yellow, Green,
  Cyan, Magenta; one for all photos).
  Remembered between sessions; rebindable, no default key. Hidden while
  cropping or drawing perspective guides.
- **A mask's adjustments are marked as such**: in the Masks panel every
  section header has a faint accent tint and the mask icon ("Edits the
  selected mask only"), so they are not mistaken for the photo's.
- **Custom profiles, as Adobe Camera Raw creates them** (Light → Profile):
  Create Profile bakes the chosen settings (the current profile, Exposure,
  White Balance, each tone slider, Curves, Presence, Hue, Color Mixer,
  Point Color, Color Calibration, Color Grading, Zone Editor; a B&W flag)
  into a profile in the user's profile folder and resets them in the
  photo. The profile is the base of the look: applied after White Balance
  and Brightness on linear, unclipped light, so every later slider works on
  its whole result without a cap. Profiles are browsed in Looks →
  Profiles (see Looks tab); the Lightroom-style Profile row shows the
  chosen profile (its name opens Looks), Amount 0–200 and Save to my
  profiles; right-click a profile in Looks to
  Edit Profile (its settings back on the sliders, then Update Profile;
  photos using it keep their version), Rename (name, group, B&W), Move to
  Group, Export or Delete; Import Profiles adds `.tirprofile` files; Save to my profiles
  keeps a photo's embedded profile. The same dialog can **Save as LUT**:
  the ticked settings as a finishing LUT for Looks → LUTs (the photo left
  as it is). The profile is embedded in
  the edit and XMP, so it renders without the file; Copy & Paste, presets
  and Auto Sync carry it. With a profile, Color Calibration acts before it.
- **Adjustments sections in workflow order**: Light (Profile, Black &
  White, tone mapper, White Balance, tone sliders, Presence), Curves, Color (Color
  Presence, Hue, Color Mixer and Point Color, Calibration), Color
  Grading, Light & Atmosphere (Relight, Fog, Glow, Halation, Light
  Flares), Blur (Lens, Motion, Gaussian), Detail (Sharpening, Noise
  Reduction, AI Denoise), Finish (Vignette, Grain),
  in the photo's and the masks' panels and the Copy & Paste dialog. Each
  section's eye switches its own tools (one stored eye per tool); older
  edits with an old section eye off render unchanged, and a section only
  partly off shows a highlighted eye and dimmed tools. Saved layouts, open
  sections and favourites convert once to the new sections.
- **Natural** tone mapper (Light → Tone Mapper, next to Basic and AgX), the
  default for RAW photos without edits (a rating alone is not an edit) and
  for the Global Tonemapper Override's RAW choice: one curve for every
  camera, measured against Lightroom Classic's Adobe Standard (Fujifilm,
  Canon and OM within about ±0.3 EV), with open shadows and highlights
  that roll off into white instead of clipping early, keeping hue. It adds
  back the exposure a RAW file asks for (DNG baseline exposure and the
  camera's highlight-protection modes, such as Fujifilm DR200/DR400, Canon
  Highlight Tone Priority, Nikon Active D-Lighting, and OM/Olympus
  gradation; not Canon Auto Lighting Optimizer, as in Lightroom Classic). Non-RAW images render as in Basic. Existing edits keep their
  tone mapper; Reset returns a RAW to Natural, and syncing, pasting or a
  preset applied to an unedited RAW keeps it.
- Lightroom-style **Reset** in Develop: a button in the bottom bar,
  Cmd/Ctrl+Shift+R (rebindable), Develop → Reset in the menu bar and the
  photo's right-click menu remove every edit of the photo (sliders, crop,
  masks, lens and geometry, Blend Pad, Zone Editor, AI edits) as one History
  step that Undo brings back.
- Lightroom-style **Auto Sync**: with several images selected, each edit made
  in Develop is applied to every selected image. Only the changed control is
  synced (one Color Mixer channel, for example), and the Copy & Paste Settings
  checkboxes choose which sections sync. Its switch and sync status are always
  visible at the bottom of the Develop sidebar; Command/Ctrl+Option/Alt+Shift+A
  also toggles it.
- Crop now opens in unrestricted **Free** aspect ratio for new images; the
  source ratio remains available as an explicit preset. Custom aspect ratios
  can be saved as presets. In Crop, Enter or a double-click inside the crop
  frame keeps the crop and Escape restores the crop, ratio, rotation, and
  flips from when Crop was opened (undoable). In Crop, Ctrl/Cmd on a handle
  resizes from the centre, Ctrl/Cmd+scroll zooms the frame around the
  pointer, and Ctrl/Cmd+drag outside the frame moves it; a **Center**
  overlay marks the middle. Dragging in a small zone just outside a crop
  corner rotates the photo (Lightroom style; Shift for fine rotation, the
  angle beside the pointer); Crop leaves a margin around the photo so every
  corner has that room.
- **Speed Edit**: hold W (or tap it to keep it on) and drag anywhere on the
  photo to change the last-used slider; Shift drags finely and a double-click
  resets. A and D switch between the sliders chosen in Settings → Shortcuts,
  the arrow keys nudge, R resets, C and V copy and paste a value, and Q and E
  change photos. A small display at the pointer shows the slider and value.
- **Favorites** view of the Adjustments panel (its All / ★ Favorites
  switch, remembered across restarts): star whole sections, tool
  blocks, or single sliders (a star appears on hover beside the title or
  label; the right-click menu offers the same) and arrange them by drag.
  They edit the photo's own values, with the same history, XMP and Speed
  Edit. For the photo only; masks keep their full panels. A tool that is
  one slider (Hue, Light Flares, Gaussian Blur) has no heading: the
  slider carries the tool's name and its one star.
- **Orbit Blend Pad** tab in the Develop tool bar: up to 8 tools sit on
  a circle (new pads start with Exposure, Whites, Blacks), each
  with a target; dragging one puck adds their values on top of the
  sliders (they combine or cancel), full target at a tool's anchor and
  its reverse on the opposite side, nothing at the centre. Add tools (21
  global sliders, including Gaussian Blur, Glow, Light Flare and Grain),
  drag them along the edge, set target, curve, mute or remove (switching
  a card's tool back restores its earlier target; one line per tool,
  only the selected tool opens into its card); Amount,
  on/off, Shift for finer drags, arrow keys, double-click to centre.
  Slider plus pad may pass the slider's range up to each tool's limit,
  where the picture still renders cleanly (e.g. Exposure ±8, Contrast
  ±150). Bake writes the values into the sliders (greyed out while a
  total is past its slider's range); sliders show a mark and the
  combined value in brackets where the pad moves them. Six shapes
  (circle, triangle, square, rectangle, pentagon, hexagon); tools keep
  their place along the edge when the shape changes, and each reaches its
  full reverse at its opposite edge point. Pad presets in the panel:
  named pad setups in the app settings, with or without the puck
  position; load, update, rename, delete, export and import JSON.
  Saved with the edit and in XMP, copy/paste and regular presets;
  previews, exports and thumbnails apply it. For the photo only.
  Three blend modes: Axis (two-sided lines through the centre), Normalized
  (a crossfade by closeness, never neutral) and Polar (direction mixes
  two neighbouring tools, distance sets the strength).
  Each tool's label shows its current value and its value at the dot;
  a per-tool Reverse switch; the selected tool's line shows both ends.
  Full behaviour with examples: `docs/ORBIT_BLEND_PAD_GUIDE.md`.
- **Gaussian Blur** for the whole photo in Blur (masks had it before).
- **Customize Panels** (Adjustments header button or section right-click
  menu): drag the adjustment sections and the tools inside each into a new
  order, shared by the photo's and the masks' adjustments, with Reset to
  Default. Open sections are remembered across restarts.
- **Focus Mode** (Lightroom Classic's Solo Mode) on the same section
  right-click menus (photo and masks), with a check mark when on, as well
  as in Settings → Interface: opening a section closes the others.
- Readable **edit history** (Develop's left panel History section, or the
  History tab in a narrow portrait window, shortcut H, and right-click
  Undo/Redo; newest step first, as in Lightroom Classic; click a step to
  go there): each step is named when
  it is made, with the changed controls and their values, mask, HSL, curve,
  and crop details; presets, Paste, Reset, and Auto Adjust are separate,
  named steps. Each photo keeps its last 500 steps in its `.tirdata`
  (a virtual copy in its own), so history survives switching photos and
  restarting; mask images are stored once however many steps use them.
  Library commands (presets, Paste, Auto Sync, Reset, Auto Adjust, lens
  correction, Auto Straighten, Lightroom import) add one named step to
  each photo instead of clearing its history; a virtual copy or
  duplicate keeps the edit and starts its own history ("Created from
  …"). An edit made outside the history (an XMP written elsewhere, an
  older version) shows as one step, "Changed outside ThisIsRAW
  history". **Clear History** (History header, Develop menu, assignable
  shortcut) keeps only the shown edit, as "History cleared".
- **Snapshots** (their own left panel section, or the top of the History
  tab, as in Lightroom Classic): + saves
  the edit under the date and time, ready to rename; click to show one
  (a history step "Snapshot: name"); right-click to rename, update with
  current settings, delete or Create Virtual Copy with its edit. Kept in
  the `.tirdata` (images shared with history) and, with XMP sync, in the
  XMP (`rr:Snapshots`, zstd-compressed), merged by id on another
  computer. Clear History keeps them; copies, presets and Copy/Paste
  never carry them.
- Optional neutral grey editor canvas and click-to-100% zoom.
- Single-row photo information bar in Develop (file name, resolution, and
  capture details); clicking it hides or shows the capture details, and the
  choice persists.
- In Crop, the fine rotation can be adjusted either precisely with the slider
  or, as in Lightroom Classic, by dragging anywhere outside the crop frame
  (Shift for fine rotation; Cmd/Ctrl-drag there moves the frame instead).
- Dedicated **Crop** and **Geometry** modules separate composition from
  perspective work. Geometry includes full **Auto** correction that jointly
  balances rotation and both perspective axes (and remains useful for a
  level-only scene), focused horizon-straightening **Level** correction,
  **Vertical** keystone correction, **Guided Perspective**, editable **Manual Transform**
  controls, and a persistent **Constrain Crop** option that zooms the
  corrected result to hide empty borders without changing how strongly it
  is straightened. Auto straightens
  verticals first, adds a horizontal keystone only when it keeps them
  straight, and picks a balanced strength that limits uneven stretch and
  lost frame; Vertical corrects fully. After either, an **Auto Strength**
  slider scales the perspective correction while leveling stays complete.
  Automatic modes
  measure sub-pixel line segments in the lens-corrected image, keep only
  lines that share a vanishing point beyond the frame (so receding streets
  and tabletops are ignored), and follow quarter-turn orientation.
  Guided Perspective (ported from upstream RapidRAW) draws up to two vertical
  and two horizontal guides directly on the uncropped, live-corrected image,
  with draggable endpoints and a guide list in Lens & Geometry's Perspective part. Any two or
  more guides (1V+1H, 2V, 2H, 2V+1H, 2H+1V, 2V+2H) become exactly vertical and
  horizontal through an exact homography under the manual sliders. Leaving
  guide drawing crops to the largest rectangle without empty borders,
  honouring a fixed aspect ratio. Guides persist through presets, adjustment
  copying, and XMP. A clearly separated full-width Reset action below the
  transformation-mode buttons clears all transforms while retaining separate
  lens corrections. Active modes remain highlighted. Automatic modes
  synchronize their rotation, vertical, and horizontal correction values
  through XMP. Adaptive
  contrast and line-length analysis recognizes shorter, lower-contrast
  structures, while robust grouped-line perspective estimation handles both
  parallel and converging architectural edges.
- **Lens & Geometry** panel (one tool bar button): Lens Profile applies Auto
  detection or a manually selected Lensfun profile directly to the full
  Develop image, with independent distortion and vignetting controls;
  Chromatic Aberration holds the profile's correction and the manual
  Red/Cyan and Blue/Yellow sliders; Perspective holds the geometry tools
  below. Every change applies live with undo. Lens
  settings, including Auto mode, can be saved in presets without crop and
  transform. Auto finds the built-in
  lens of fixed-lens cameras (Ricoh GR, Fujifilm X100) through the camera's
  mount; **Auto Lens Correction** in the right-click Productivity menu turns
  it on for the photo or a whole selection.
- **Auto Straighten** (`1.129.0`, upstream's detector with a fork addition
  for a lone horizon): a wand button beside the Crop panel's angle levels the
  photo by its straight lines (vertical and horizontal edges, or one long
  horizon) and sets the fine crop angle, the crop refitted as the angle
  slider does; photos without clear lines are left alone. Cmd/Ctrl+Shift+S
  (rebindable) opens Crop and runs it; Productivity → Auto Straighten in the
  right-click menus, the bottom bar and the menu bar's Develop menu levels a
  whole selection in the background. Separate from Auto Geometry.
- **Two lens corrections, old edits unchanged** (`1.102.0`): new edits use
  upstream's Lensfun model (sensor-size-aware distortion, chromatic
  aberration per radius, vignetting interpolated over focal length,
  aperture and distance, exact automatic crop, crop-aware lens matching),
  with the profile looked up for each photo at every render, so pasted lens
  settings fit each photo's own lens and focal length. Edits made before
  keep the previous correction exactly (`lensCorrectionVersion`, in XMP);
  the panel marks them and offers **Use Updated Lens Correction**, also for
  a selection in the right-click Productivity menu. Changing the lens
  choice moves an edit to the updated correction. The panel shows the lens
  found and greys out corrections the profile lacks. Without a Lensfun
  lens, Auto uses the corrections a DNG stores itself (DJI drones, phones;
  distortion, colour fringing, vignetting and colour shading), named after
  the camera (`2.46.16`).
- **Apply Lens Profile Automatically** (Settings → Editor → My Lenses, on by default)
  starts unedited RAW images in Auto lens correction with the profile detected
  from EXIF, in Develop, exports, and thumbnails (also DNGs with their own
  corrections). Images without a matching profile stay in Manual mode, edited images keep their own lens settings,
  Reset returns to Manual with no profile, and an automatic profile alone does
  not mark an image as edited.
- The Masking module presents every mask source directly, without an additional
  **Others** submenu.
- A dedicated **Tagging** module adds and removes tags across the current image
  or multi-image selection, with common and mixed tags clearly distinguished.
  Wherever keywords are listed (Tagging and Metadata panels, the tagging
  context menu, Culling), keywords AI tagging added show a sparkle, are
  dimmed and are named "AI keyword" on hover.
- Hierarchical keywords, as in Lightroom Classic: type `places > germany >
  berlin` to file a keyword under its parents. Searching any level finds the
  photo. Keywords keep the case they are typed in; a keyword that already
  exists in another case is reused with its existing spelling, as in
  Lightroom Classic (AI tags stay lowercase).
- Lightroom-style **Keyword Sets**: editable named sets of nine keywords,
  shown as a toggle grid in the Tagging panel and applied with configurable
  Option/Alt+1…9 shortcuts (Option/Alt+0 cycles sets, Caps Lock
  auto-advances). The active set also feeds the tagging context menu and the
  Metadata panel.
- Per-photo **Keyword Suggestions** of keywords often used together with the
  photo's own, plus a separate on-demand **AI Suggestions** part (CLIP) that
  prefers the user's own keyword paths, in the Tagging panel and the tagging
  context menu.
- Library-wide **Keyword List** in the Tagging panel (tree, counts, search,
  checkboxes that add or remove a keyword for the selection, a separate AI tag
  group); clicking a keyword shows every library photo with it or its child
  keywords, shown as a removable chip in the Library search field;
  Cmd/Ctrl-click adds or removes further keywords, combined by the
  search's AND/OR switch (kept across restarts). Clicking the only shown
  keyword again, or removing the last chip, returns to the previous
  folder (albums keep the × beside the view name in the Library header).
  The Library search is a magnifier until used: a click or Find
  (Ctrl/Cmd+F) opens the field at the header's free width; it stays
  open while it holds text, tags or keywords and closes when left empty
  (Esc or a click elsewhere).
  Library-wide rename, move, merge, and delete as a cancellable
  background job. The Tagging panel is available in the editor and next to
  the Library grid (stays open across restarts; drop photos on a keyword to
  tag them). Collapsible
  sections and a `keyword:` search query. Its index reads each library root
  once, then follows opened folders and ThisIsRAW's own keyword edits (no
  scan at launch); **Rescan Keywords** in its right-click menu reads the
  library again.
- **Library activity toast:** the Library's background work (import
  with Cancel, AI model download, opening a slow folder, indexing,
  reading the library for a smart album, preparing thumbnails) reports
  in one bottom-right toast like every other progress, one step at a
  time with a bar where counted. It appears after about a second,
  closes quietly when the work ends and, clicked away, stays away until
  then; a failed import shows its error there.
- Persisted **Black & White** switch in the global Color section.
- **Presets save chosen settings** (Lightroom Classic's New Develop
  Preset): the save dialog lists every setting as a tree of sections,
  groups and single sliders with Check All / Check None; a new preset
  starts with the photo's edited settings ticked. Applying a preset
  changes only the settings it holds. **Update with Current Settings…**
  and **Configure Preset** open the same tree (Update takes the photo's
  values, Configure keeps the preset's). Each preset shows how many
  settings it holds; replaces the Tool/Style choice, and older presets
  apply as before.
- **Presets listed A–Z** (natural numbers, case ignored) in Looks →
  Presets (groups, their presets, Favorites), Apply Preset… and every
  preset dropdown (export, import, Library filter, file naming, Blend
  Pad, Zone Editor, Tone Curve); presets that ship with the app stay
  first (Tone Curve built-ins flat to strong), set off from the user's by
  a thin divider. A header button in Looks
  → Presets switches to the user's own drag order (remembered; Apply
  Preset… follows it); in A–Z dragging still moves presets between
  groups; Sort All saves A–Z as the own order.
- **Masks in presets and copied settings fit each photo:** they carry no
  mask images; Subject, Sky, Foreground, Text and Depth parts are made
  again for every photo they are applied to (in Develop at once; Library
  Apply Preset, paste onto several photos and Auto Sync per photo before
  saving). Brush and Quick Eraser parts stay with their photo
  (Auto Sync still syncs them); a mask with nothing painted yet (a new
  Brush, or no parts) is kept with its adjustments. Linear, Radial and Subject masks record
  the photo size they were drawn on and are fitted to each photo's size
  (positions per side, lengths by the short side); Auto Sync keeps them
  as drawn.
- **Smooth Radial and Linear fades:** new Radial and Linear masks fade
  along an S-curve, so strong edits show no ring where the fade starts
  or ends; masks made before keep their straight fade and look the same.
- **Crisp AI masks with Edge:** new Subject, Foreground, Sky and Text masks follow
  the photo's own edges, sharp where the photo is sharp and soft where it
  is soft (hair, foliage, blur). New Subject masks look again close up
  at a smaller box, keep their inside solid and stop at the drawn box.
  Subject, Foreground, Sky and Text masks
  have an Edge slider (0–100) that tightens the border around the same
  outline; new ones also reach much further with Feather. Masks made
  before keep their look.
- **Develop's left panel**: Presets, Profiles, LUTs, Snapshots and
  History are sections of one scrolling column left of the photo, as in
  Lightroom Classic, beside any right-panel tool (Adjust, Crop, Masks).
  Sections open and close (Focus Mode opens one at a time), are dragged
  into any order (Reset Section Order in their right-click menu); the
  look sections show their buttons while open. The panel has its own
  width and F7 / Window → Left Panel collapses it. P, H, Tools →
  Presets / Profiles / LUTs / History (Profiles and LUTs without a
  default key) and Basic → Profile's name open their section and scroll
  to it; an edit never scrolls the column. The folder tree, pinned folders and albums are
  Library only, and keep their search and scroll position. While Crop is
  open, looks do not preview on hover; a preset with crop or transform
  leaves Crop first, keeping the crop.
- **Looks tab** (compact portrait window and Android, key P): a
  Presets · Profiles · LUTs switch shows one kind at a time. Presets,
  profiles and LUTs share one
  browser: a grid of previews or a list, Favorites (star) listed first,
  name search, groups that open and close and stay so, a group picker
  when saving, Move to Group, Rename Group, and Delete Group that keeps
  the items (they move to No Group); the applied item's strength slider
  sits under it, and Looks opens at it. One New Look dialog (＋ in
  Looks) saves a preset, profile or LUT from the photo: Type, name,
  group and one settings tree, where a profile or LUT greys out what it
  cannot hold; Update / Configure Preset and Update / Rename Profile use
  it too. Presets, profiles and LUTs preview on
  hover, once the pointer has rested on one for half a second (not while
  a button is held, e.g. dragging a slider across);
  their grid previews render one at a time once the photo is shown,
  open groups only, in the background; profile previews follow the
  edit when the pointer comes back to the browser. Clicking the applied
  preset again puts back only the settings it changed; it stops counting
  as applied once one of its own settings changes elsewhere (other
  edits keep it). In the Looks tab, Basic → Profile's name opens Looks
  with a Back to Adjustments button. The LUT lives only in Looks → LUTs (Intensity and an eye to
  hide it under the applied LUT), not in Adjustments. LUT groups are subfolders of the
  LUT folder (a group's menu can import straight into it; Save as LUT
  can save into one); edits that only name a LUT's file still find it
  after a move.
- Named tone-curve presets with unique names, built-in Linear and contrast
  presets, modification indicators, update, save-as-new, and delete actions.
- Tone Curve channel buttons show a dot under each adjusted channel, and the
  Red, Green, and Blue graphs are tinted with the channel's colour above the
  diagonal and its complement (cyan, magenta, yellow) below, as in Lightroom
  Classic.
- **Point Color** in the Color Mixer, as in Lightroom Classic (whole photo):
  up to eight points picked with a pipette, each with Hue/Sat/Lum Shift,
  Variance, a hue–saturation field (the hues within ±60° of the pick) and
  luminance strip to refine the picked colour, before/after swatches,
  Hue/Saturation/Luminance range bars, and Visualize Range. Points travel
  with the edit (XMP, copy/paste, presets).
- **B&W Mix** in the Color Mixer, like Lightroom Classic's B&W panel
  (whole photo, Black & White only): a third mode beside Mixer and Point
  Color with eight sliders (−100 to +100) for how light each colour
  turns, and a pipette that drags the colours under the cursor. Even
  steps in stops: −100 takes a strong colour 6 stops darker (nearly
  black), +100 3½ stops lighter (bright colours too, until white); pale colours take less by hue (pale
  skin tones least, a pale sky still responds). Neutral greys never move; the colour stays a colour until the usual Black &
  White conversion at the end, so all sliders at 0 render as before.
  Values stay when Black & White goes off and travel with the edit (XMP,
  copy/paste, presets, sync, custom profiles). Guide:
  `BW_MIXER_GUIDE.md`.
- **Range bars drawn as in Lightroom Classic** (Point Color ranges,
  Luminance range mask, Depth Range of Lens Blur and depth masks): a box
  over the fully selected span (drag to move, drag a side to resize), a
  dot at the picked value, a triangle under the bar at each fade's end,
  and each end's fade/span values beside the bar.
- **Zone Editor** panel in the Develop tool bar (whole photo; formerly
  Zone Color Grading, internally Zone Tint): a colour and a luminance for each of the 11 Zone System
  zones (0–X), toning a Black & White photo or grading a colour one by
  tonal zone (the zone's colour shifts the colours there). The colour never
  changes a tone; Luminance (−100 to 100) shifts a zone by up to 1.5
  zones, spread wider than the colour so it reaches into the neighbouring
  zones (a lone zone's tones move most of a zone, a run of zones the full
  1.5), and keeps them in order; the scale marks such zones with a ▲/▼
  arrow (and brightness-only grades with a white or black band). Select
  a zone, or a range
  with Shift-click (Cmd/Ctrl-click adds or removes one), on an upright
  grey scale (X at the top) or from the photo: a pipette selects the zone
  under a click (same modifiers), a rectangle picker selects every zone
  holding a fair share of the dragged area (Shift or Cmd/Ctrl adds them);
  both read the tones before the grading. While the panel is open, a
  label beside the cursor names the zone under it and its lightness
  ("Zone VI · L 0.62") and outlines that zone on the scale. Holding
  Alt/Option over a zone or a grade shows in red, like a mask overlay,
  where on the photo it colours (Softness and Protect included). Moving the colour wheel turns
  the selection into a **grade** with its own colour, strength and
  luminance; each further coloured selection is another grade, and
  grades that share zones add up there (colours as colour-wheel vectors,
  so opposites soften towards neutral; luminance summed). The scale shows
  each grade's colour as a band, side by side with a layers mark where
  grades overlap; the Grades list shows every grade with its values and
  an "Overlaps …" line, selects it for editing on click (only the moved
  value is written), hides or shows it with its eye (a hidden grade is
  dimmed, has no effect and does not overlap; editing it shows it again)
  and removes it with ×. Neighbouring zones blend
  smoothly, Softness sets how far a zone's colour reaches, and Protect
  keeps black and white free of colour; Smoothing (0–4) picks each
  pixel's zone from its surroundings so grain does not speckle the
  colour. An **Advanced** switch (a view setting for every photo) shows
  Centre and Width sliders for the selected zones: a zone's centre moves
  by up to half a zone and it can have its own width instead of the
  Softness; double-click resets; moved zones stay marked on the scale
  with the switch off. Luminance that would reverse tones (opposite
  shifts on close zones) is scaled down just enough to keep them in
  order. Its own preset bar, like the Blend Pad's, keeps named looks
  (the whole panel, zone shapes included; loading replaces the photo's grading), with
  editable and deletable Selenium, Sepia, Split Tone and Platinum
  starters, and JSON export and import. Amount scales the whole effect
  (0–200 %) without changing the stored settings. Fill between makes one
  gradient grade on the zones between the first and last selected zone,
  from one end's colour to the other's along a Blend Pad curve (Linear,
  Soft, Ease in), replacing other grades there. Masks in a blend mode
  keep the grade. The panel's eye switches it off and its reset clears
  it. It travels with the edit (XMP, copy/paste, presets); older edits
  open as grades. Guide: `ZONE_EDITOR_GUIDE.md`.
- **Targeted adjustment pipettes**, as in Lightroom Classic: drag up or down
  on the photo to change what is under the cursor, double-click to reset it.
  The **Color Mixer** pipette (from RapidRAW) moves every colour band found
  there, in the active Hue, Saturation or Luminance tab. The **Tone Curve**
  pipette moves the curve at that tone in the active channel: a point is
  added or the nearest one reused; a parametric curve moves the region's
  slider. Both work in masks too. The Color Mixer also has an expanded view
  with all eight bands of one property.
- AI sky masks use EfficientSAM3 and AI foreground masks use BiRefNet, as in
  upstream RapidRAW; AI subject masks are edge-refined and stay inside the
  drawn box (a short soft fade at its edge). AI text masks select
  whatever a typed description names, such as "water" or "boat". Each mask
  type downloads its model on first use, and existing masks keep their stored
  result. A new AI depth mask starts on the nearest part of the photo; a
  click on the photo, as with Color and Luminance masks, centres its depth
  range on that spot with soft fades, separates near and far cleanly at
  object edges, and masks the whole range at full
  strength, far ranges included (older depth masks keep their
  distance-weighted strength).
- **Luminance range bar** for Luminance masks, as in Lightroom Classic: a
  dark-to-light bar with range and fade handles (the same bar as the depth
  range); a click on the photo sets the range around that tone. Luminance
  masks made before `1.42.0` keep their Tolerance selection until a tone is
  picked again.
- **Motion Blur** in Blur (engine from RapidRAW): linear, zoom and spin
  blurs, plus smooth in masks, with Highlights (bright lights keep their
  energy in the streak) and the image's grain restored over blurred areas.
  In AI-subject masks the Motion setting separates subject and background
  (Auto, Moving Subject, Panning, Uniform) without halos. When an AI mask
  also has drawn or colour-range components, or one below full opacity,
  the blur keeps their soft fades and sharpens only the AI outlines; Auto
  blurs such a mask uniformly when it is mostly fade. **Depth** uses an
  AI depth map so near objects streak more than distant ones. The linear
  direction is set with a compass dial (Shift snaps to 15°) or a typed angle
  from −90° to 90°.
- Local masks support Black & White conversion, Color Calibration, Light
  Flares, Gaussian Blur, Motion Blur, and Grain in addition to the existing
  tonal, color, detail, curve, glow, and halation adjustments. The mask
  editor offers no Vignette; a mask that already has one keeps its controls.
- **Movable centre for Vignette and Centré** (upstream `b39884b3`):
  pressing one of their sliders shows a crosshair with the effect's
  dashed midpoint outline on the photo; dragging it moves that tool's
  own centre (stored 0–1 in the cropped frame, `vignetteCenterX/Y`,
  `centréX/Y`); double-click on it, or on Vignette Amount / Centré,
  recentres. Saved in XMP, presets and Copy & Paste; older edits render
  unchanged; a centre moved with its amount at 0 is no edit.
- Lightroom-style **clipping indicators** in the histogram's top corners:
  grey when nothing clips, white when every channel clips, and the clipped
  channels' colour otherwise; clicking one toggles the clipping warning.
  The triangles, the clipping warning and the Alt/Option clipping
  previews share one definition: a channel stored at the first or last
  8-bit level of the finished image is clipped.
- Lightroom-style **Alt/Option slider previews**: dragging a slider with
  Alt/Option held shows only what it affects, on the photo's and the
  masks' sliders: Whites, Exposure and Highlights show the clipped
  highlights on black (each clipped channel in its colour), Blacks and
  Shadows the crushed shadows on white, Sharpening Amount the photo in
  grey, and Sharpening Threshold a map (white where sharpening applies,
  fine texture included).
  Never saved or exported; the histogram keeps showing the photo. Holding
  Alt/Option lights up these sliders' labels in the accent colour. Shift
  alone moves sliders finely.
- Light & Atmosphere has separate **Glow**, **Halation**, and **Light Flares** tools.
  Glow has a colour (Hue and Saturation) and Halation a Hue. Masks have the
  same colour sliders; a mask follows the photo's colours until one is
  moved (double-click follows the photo again), and overlapping glows
  blend their colours by amount. The three colour sliders can be Speed
  Edit sliders.
- The Masks button in Develop's tool bar carries a small red dot while
  the photo has a mask that is on with a part shown. The Crop, AI, Orbit
  Blend Pad and Zone Editor buttons carry the same dot while their tool
  changes the photo (Crop: a crop, rotation, turn or flip; AI: an edit
  that is on and has a result).
- Mask overlays can be hidden without disabling the selected mask through a
  dedicated Masking-panel control or configurable `O` shortcut. The
  overlay stays visible and follows the drag while range bars, Tolerance,
  Grow, Feather or Global Feather shape the mask.
- Brush masks preview their adjustments live while painting, with
  smoothed strokes, a brush size of up to 1000, and Lightroom-style `[` / `]`
  size shortcuts (Rotate 90° uses Command/Ctrl+`[` / `]`). Every brush (the
  mask Brush, the AI panel's Brush, Clone and Heal) has Lightroom Classic's
  Flow (what each pass adds, so passes build up, also within one stroke)
  and Density (the most they build up to; how much the eraser removes),
  both 100 by default. Strokes painted before `2.53.3` build up only
  between strokes.
  In AI edits, Clone and Heal a closed loop covers its inside too: circle
  an object to select all of it. A loop is closed when its paint leaves no
  gap or it ends within a brush width of its start; the eraser clears the
  inside of its loops. The mask Brush paints rings as rings.
  The former Flow mask is a Brush with low Flow: old Flow parts open as
  Brush parts with the same look. The Masks and AI panels each have their
  own brush, whose Size, Feather, Flow and Density are remembered across
  photos and relaunches; a new Brush component starts at the last Opacity
  set on one. Every brush shows its size as a light and dark outline.
- **Smart Brush** (a switch on the mask Brush): strokes painted while it is
  on cover, or with the eraser clear, only areas that look like the photo
  under the middle of the brush, by colour, tone and texture, and follow its
  edges. One Brush mixes smart and normal strokes; its **Tolerance** shapes
  all its smart strokes, also afterwards. The switch and the last Tolerance
  are remembered.
- Mask containers can be drag-reordered and composited with Normal, darkening,
  lightening, contrast, and component blend modes. Mask order and blend mode
  persist with the complete editable state in XMP.
- A mask's (or AI edit's) first visible component is its base, as in
  Lightroom Classic: it shows whatever its mode, and later components add,
  subtract or intersect with it; it is stored as Add. Every other
  component shows its mode (+, −, ∩) in front of its name; a click on it or the
  component's right-click menu sets Add, Subtract or Intersect directly,
  and Subtract rows are faintly tinted. Once masks (or AI edits) exist,
  the tools stay in an icon strip above the list: click to add to the
  selected mask (right-click: new mask), or drag onto empty space, a
  mask or a component (insert there); Alt/Option while dropping adds a
  Subtract. Mask rows have Add (Alt/Option-click: Subtract) and Subtract
  buttons opening the tool list, "Intersect Mask with" in their menu,
  and an always visible "Add New Component" row. Hovering a mask or a
  component shows its own area on the photo (even with the overlay off). Each component's
  bitmap is cached on its own, so editing, moving or toggling one
  component does not redraw the others.
- **AI edits** fill a painted or detected area in one of three ways, chosen
  per edit and remembered. **Fast** fills on this computer in seconds and
  takes the photo's own texture in large areas. **Object** (AI Object
  Removal) removes a thing with its surroundings rebuilt by a larger model
  (2.7 GB, downloaded at first use, with progress); running it again on the
  same edit gives another version. **Generative** makes new content from a
  prompt through a connected AI server. A running edit or its download can be
  cancelled. The model leaves memory two minutes after the last use. Quick
  Eraser uses Fast or Object, whichever was chosen last. A **Remove Object**
  tile, also in the Add New Edit menu, starts a Brush edit with Object
  chosen. Object is on Apple
  Silicon Macs and Linux and needs GPU Acceleration; where the graphics
  card can't run it, it uses the processor, which is much slower. It is not
  shown on Windows and Intel Macs.
- **Live Clone and Heal:** a repair copies from the photo as it is rendered,
  so it follows AI Denoise, Super Resolution and the edits before it in the
  list, and keeps a RAW file's highlight detail. Heal takes the source's
  detail and the brightness and colour around the painted area. The repair
  shows under the brush while painting. The source is found automatically:
  the place nearby whose surroundings match best, inside the crop when it
  has room. Every stroke is a spot of its own; Shift adds to the selected
  spot and the eraser trims it. The source can be dragged, picked with
  Command/Ctrl-click, or changed to the next best with **New Source**.
  Repairs made before `2.61.0` keep their stored pixels until they are painted on or get a
  new source.
- Clear green enabled styling and dimmed neutral styling for shared toggle
  switches throughout the application.
- **Relight** in Light & Atmosphere adds point, spot, and directional lights to a photo
  using an AI-generated surface normal map, with ambient, softness, shine,
  optional cast shadows, and per-light color, temperature, tint, intensity,
  depth, falloff, angle, elevation, cone, and feather. Lights are placed,
  moved, aimed, and duplicated directly on the image; every light's handle
  shows on the photo while the tool is open (the selected one highlighted);
  a light is selected by clicking its handle and moved or aimed only by
  dragging it, and a click elsewhere on the photo releases it; turning Relight on
  selects the first light (or adds one), and new edits start with Ambient
  −50 so the lights stand out. Light settings travel in
  XMP; the image-derived normal map stays local and can be regenerated on
  another device. A **Remove Brush** takes the relight away where it
  paints (Restore, or Alt/Option, paints it back), with Size, Feather,
  Flow and Density remembered like the other brushes, a red overlay of
  its strokes while on (hidden with the mask overlay's eye button or `O`),
  and Clear Remove Brush; its strokes are kept in
  the unrotated photo's space like the lights, follow crop, rotation and
  flips, and travel in XMP.
- **Fog** in Light & Atmosphere adds depth-aware atmospheric haze from an AI depth map,
  with amount, start, feather (a soft fade-in at the start distance), density,
  ground fog, variation, glow, temperature, and tint.
- Non-destructive **AI Denoise** in Detail, with Amount and Detail. Each
  image is denoised once in the background, and the result is cached on disk
  losslessly compressed (4 GB by default; size and Clear in Settings →
  Storage). Exports always include it, and
  thumbnails refresh when it finishes. Settings sync through XMP and
  copy/paste; the denoised result is regenerated per device.
- **AI Super Resolution (2x)** in Detail, after AI Denoise (ported from
  RapidRAW's RapidRes): doubles the photo's width and height with an AI
  model, with a noise-aware **Detail** slider. Crops, masks, brush strokes
  and AI patches keep their place; the editor zooms into the extra detail
  and exports come out at twice the size (shrunk to the GPU's limit,
  16,384 px on Apple GPUs, when larger). With AI Denoise on, both versions
  are upscaled, so the Denoise sliders still work at 2×. Results are cached
  losslessly on disk (20 GB by default; size and Clear in Settings →
  Storage); only the switch
  and Detail travel in the edit (XMP, copy/paste, presets). Thumbnails and
  small previews stay at the original size. While it is on, Develop's
  toolbar shows the doubled size and a **2×** tag, and zoom percentages
  count the upscaled pixels (100 % = one upscaled pixel per screen pixel);
  Library thumbnails show its icon beside the edited mark.
- AI Denoise and Super Resolution can be switched on or off from the photo's
  and the thumbnails' right-click menus (Productivity), also for a
  selection.
- While AI Denoise or Super Resolution runs, Detail shows a progress bar
  and **Cancel**; Cancel or switching the effect off stops the run before
  its next tile and leaves the effect off.
- **Finish in the background** (Settings → AI, off by default): when Auto
  Sync, Paste, a preset or the right-click menu turns on AI Denoise or
  Super Resolution for photos that are not open, they are processed at
  once, one at a time, like Lightroom Classic, with a progress toast and
  **Cancel**; thumbnails update as each finishes. The open photo goes
  first. Off: each photo is processed when opened or exported.
- A photo opened with Lens Blur, Fog, Relight or Motion Blur depth on but
  no depth map (e.g. after Auto Sync or a paste) makes the map by itself.
- Full-size renders larger than the GPU's texture limit (for example big
  panoramas) are shrunk to fit instead of failing.
- The geometry warp (perspective, Guided Perspective, distortion, lens
  profile corrections), Relight, Fog, Lens Blur, orientation, flips,
  straightening, crop and preview downscaling run on the GPU for every
  render except the Before view (from RapidRAW, in steps; Fog keeps TIR's
  feather, TCA keeps TIR's black edges), and fall back to the CPU when the
  GPU stage fails. Warped previews and thumbnails are warped at twice
  their size, then shrunk. Mask Grow and Feather use every CPU core
  (from RapidRAW), with unchanged results.
- On macOS, AI Denoise, Super Resolution and the depth maps for Fog, Lens Blur, and depth masks
  run on the GPU and Neural Engine through CoreML, with an
  automatic CPU fallback and a **GPU Acceleration** switch in Settings →
  Processing. AI models load only when first needed.
- Lens Blur, Relight, and Fog maps stay aligned through lens, transform, and
  Guided Perspective geometry changes. Their effects render at preview resolution in
  Develop for fast adjustment. Generated depth and normal maps stay local, and
  synced edits offer to regenerate them.
- An interactive **3D depth view** (from RapidRAW) in Lens Blur, Relight,
  Fog, Motion Blur depth, and AI depth masks shows the scene from its depth map with the effect
  applied (including TIR's Fog feather and Relight shine), and lets the
  focus range, fog start, depth-mask band, or selected light be dragged in
  depth; rotate, zoom, and pan the view. It only previews the settings.

## LUT Studio

- **LUT Studio**, a third module after Library and Develop (module switch,
  Window menu, Cmd/Ctrl+Opt+3), built from the standalone Huebend app.
  It opens and saves `.lutproj` LUT projects (Open Recent included).
  New Project is in the File menu and the left panel's header.
- Layers: **Grade** (OKLab color wheels with lightness and balance,
  Contrast, RGB/R/G/B curves, eight color bands, Saturation,
  Calibration) and **ThisIsRAW recipe** (the recipe template's sliders),
  each with Opacity, a blend mode (Normal, Luminosity, Color, Hue,
  Saturation) and a tone range (presets, four handles, Show where it
  applies). Add buttons stay in view under the layers. Add, duplicate,
  delete, turn off and reorder by arrows or drag; project undo and redo,
  one step per drag.
- **Point edits**: pick colors on a photo or the test chart (Pick Color,
  P; a loupe shows the 5×5 patch, read from the 16-bit preview) and move
  each one's hue, color and light with a radius of reach. Markers can be
  dragged, Alt+wheel changes the radius; Show Area (A) shows what a point
  reaches, M shows or hides the markers. Each point says how much of its move the
  look delivers, with Set Radius when neighbours hold it back. The three
  keys are LUT Studio keybinds in Settings.
- **Checks**: Export LUT warns about banding first, names where it is and
  offers the test chart; Check Accuracy measures how closely the preview
  follows the exact look at the export size. A built-in test chart is the
  filmstrip's last tile.
- **Match References** (preview toolbar): one Match panel holds reference
  stills in named groups (group dropdown with New Group…, stills grid, Add
  from Library and Add Files), Lock Tone, Match and the result; the
  filmstrip keeps the preview photos being matched. Match suggests a Grade layer that takes the preview photos,
  through the current layers, towards a group's look; the report compares
  tints, hue and color by band and tone before and after, with a
  difference score. Lock Tone matches color only. The split shows Now and
  With Suggestion; Add as Layer and Discard close Match References;
  Cancel stops a running match.
- **Base cube**: any `.cube` as the look's starting point, linked (path
  and SHA-256, checked on change and when the window regains focus, with
  Locate… and Use the Changed File) or embedded in the project; Replace
  and Remove. Layers above it apply before it.
- **Turn into Sliders** replaces the base cube with the closest Grade and
  a locked leftover layer that keeps the look exact (within the core's
  ΔE limit), after a report on how much the sliders explain and a
  preview of the cube beside the sliders alone. A cube that can't be
  matched is kept.
- **Edit in LUT Studio** on a `.cube` in Looks → LUTs opens the project
  saved beside it, or a new project with it as the base cube.
- Project settings: name, Intensity, export size (17³ / 33³ / 65³) and
  the cube's title. Readouts in Words or Numbers.
- The LUT is previewed on Library photos as ThisIsRAW renders them up to
  the LUT, with Before, Split and After views. Photos are added only on
  purpose: **Add to LUT Studio** in the photo menu of the Library and
  Develop, and **Add Photos…** above the preview, which picks from
  anywhere in the Library (switching modules adds none); the photo open in
  Develop shows its current edit. It bakes 33³ while a control moves and
  the export size once it settles. The steps after the LUT (Black & White,
  the photo's and the profile's Zone Editor, grain, mask blend modes) run
  live in the preview after the look, as in Develop; grain is drawn at
  preview size.
- **Export LUT** (File menu or the button above the preview) writes the
  cube into a LUT group with the project beside it, so it appears in
  Looks → LUTs at once; an existing LUT is replaced
  only after asking. It suggests the LUT the project was exported as (the
  last export, or the LUT opened with Edit in LUT Studio), so a changed
  version replaces it. Photos get the LUT in Looks → LUTs; LUT Studio
  never changes a photo. Guide: `docs/LUT_STUDIO_GUIDE.md`.
- Unsaved changes are asked about before closing the window, quitting
  (macOS Quit included), New and opening another project; switching
  modules keeps the project open.

## Files, export, and metadata

- Photo Merge › Panorama (upstream's merge engine, `19c99d4c`): a
  near full-window dialog like Lightroom Classic's Merge Preview that
  starts stitching as it opens, with a live preview filling the dialog
  at the screen's resolution and, in a column beside it, Projection
  (Auto, Spherical, Cylindrical, Perspective; Auto says which it used),
  Boundary Warp, Auto Crop, Exposure Compensation and Create Stack
  (the panorama on top of its sources), remembered for the next merge.
  Saving closes the dialog with the new panorama selected.
  RAW frames save as a linear DNG that edits like any RAW (`-Pano.dng`
  beside the first frame); JPEG/TIFF frames as a 16-bit TIFF. With Auto
  Crop off, the DNG marks the empty corners transparent, so they show
  white as in Lightroom. The merged file records its source photos
  (relative names, in its sidecar and XMP).
- Photo Merge › HDR (same engine and dialog; replaces the old HDR merge):
  Auto Crop and Create Stack, merging as the dialog opens. Exposures come
  from EXIF and are corrected by measuring the frames (up to 2× off);
  frames are aligned. For RAW brackets, **Deghost Amount** (None, Low,
  Medium, High; starts at None, then the last saved choice) takes moving
  subjects from the middle exposure (ghost masks, refined by GPU optical
  flow when a GPU is available), and **Show Deghost Overlay** marks those
  areas in red. The saved file is the same whatever the window. RAW brackets merge to a linear DNG with the full range
  that opens with the RAW defaults (`-HDR.dng`); JPEG/TIFF brackets are
  blended by exposure fusion into a 16-bit TIFF.
- Photo Merge › Focus Stack (same engine and dialog; 2–100 photos): Method
  (Detail or Smooth), Auto Crop and Create Stack; the preview switches
  between the result and a depth map. Frames are aligned and evened out in
  brightness; the saved file is the same whatever the window or computer.
  A frame that can't be aligned is left out, unless the others follow a path
  steady enough to estimate its position (tripod, rail).
  RAW stacks save as a linear DNG (`-FocusStack.dng`), JPEG/TIFF stacks as
  a 16-bit TIFF.
- Photo Merge › Burst Denoise (same engine and dialog; 2–100 photos): merges
  a burst, handheld or not, into one cleaner photo as large as its frames.
  Frames are aligned to a reference; the noise is measured from the photos,
  and whatever moved is taken from the reference, without ghosts. Saves as
  `-Burst` (linear DNG for RAW frames, 16-bit TIFF for JPEG/TIFF).
- Photo Merge › Long Exposure (same engine and dialog; 2–100 photos): blends
  a burst into one long exposure: what stands still stays sharp, what moves
  blurs. Auto Crop, Create Stack and Smooth Motion, which fills the time
  between frames so trails are continuous (needs a GPU). Frames that can't
  be aligned are left out. Saves as
  `-LongExposure` (DNG or TIFF as above).
- All five merges sit in one Photo Merge entry of the menu
  bar and both right-click menus, behind one bottom-toolbar button, and
  have bindable keys without a default. **Shift** on a
  merge's menu entry or key merges without the dialog: the kind's last
  saved options, a progress note with Cancel, the selection unchanged; one
  merge runs at a time. The Metadata panel's **Merged from** lists a
  merged photo's sources; a click goes to the photo, missing files are grey.
  Guide: `PHOTO_MERGE_GUIDE.md`.
- HEIF photos (`.heic`, `.heif`, and cameras' `.hif`) open, edit and get
  thumbnails like other non-RAW images, read-only, decoded by the operating
  system (macOS ImageIO, Linux libheif, Windows' HEIF/HEVC extensions; a
  missing decoder says what to install). Embedded colour profiles such as
  Display P3 convert into sRGB, 10-bit files keep their precision, and
  rotation follows the file; HDR gain maps are ignored and HDR (PQ/HLG)
  files open with a notice that their HDR curve is not decoded.
- JPEG, PNG, TIFF, WebP and JPEG XL files are read with their embedded
  colour profile (Display P3, Adobe RGB, ProPhoto and others convert into
  sRGB, colours beyond it are clipped), in Develop, thumbnails and export;
  sRGB-tagged and untagged files, the app's own exports included, keep
  their exact values; grey, CMYK and unreadable profiles are ignored.
- OM System `.ORI` files (the unprocessed original kept beside a
  computational shot) are listed and open as RAW.
- A versioned ThisIsRAW XMP payload carries the complete editable adjustment
  document between installations, including ordered masks and blend modes.

- Optional, remembered filename suffixes for exports and separate suffixes for
  physical and virtual copies.
- Export directly beside each source image, optionally into a named
  subfolder.
- Exports never replace a file unasked: before writing, the Export panel
  asks Overwrite, Skip or Rename for each existing file (or for all);
  unasked clashes (command line, two photos with one name, the source
  itself) get a free `name_N`. Virtual copies export as `_VC01`, `_VC02`
  per photo.
- Export Destination like LrC's Export To: choose the folder at export, a
  saved specific folder (no dialog), or the source folder with a subfolder;
  saved in export presets and the last-used settings. A saved folder that
  is not available stops the export with a message (never created).
- True 8-bit or 16-bit TIFF export, a DPI setting for JPEG, PNG, and TIFF, an
  embedded sRGB profile in JPEG and PNG, colored borders, and padding to an
  aspect ratio, all saved in export presets.
- Export presets on the shared preset bar: load, save as new, update
  with unsaved changes (red `*`), rename, delete, export and import JSON
  (checked on import; the last export folder is left out). The built-in
  High Quality and Fast (Web) load but are read-only.
- Dropdown lists widen past their button (up to 360 px) so long names
  show in full; every preset bar's list and buttons share one height.
- Several preset files can be imported at once, and the LUT browser lists
  HALD image LUTs.
- A chosen LUT travels with the photo: its table is embedded in the edit
  and XMP (up to 65³), so the look renders without the LUT file; a LUT
  that cannot be found is left out instead of darkening the photo.
  Looks → LUTs recognises the photo's LUT by its contents; one this
  computer lacks, or an older version of a LUT file changed since,
  shows at the top in italics with Intensity, its eye and Save to my
  LUTs (a `.cube` into a chosen group). Such photos carry a
  LUT mark on their Library thumbnail, and the Info panel names the
  photo's LUT ("not in your LUTs" when missing).
- Consolidated EXIF export controls with optional GPS removal.
- Complete readable EXIF preservation for JPEG and TIFF (TIFF exports write
  their EXIF and GPS blocks while encoding, with UTF-8 text), and EXIF in
  JPEG XL and WebP exports, with ThisIsRAW recorded as the exporting
  software. Denoised, negative-converted and HDR images embed
  their source's EXIF too. Exports keep the capture, digitized and
  modified dates with their time-zone offsets and fractions of a second
  (EXIF date form), and the comment with its character code (upstream
  `98580422`, `797cf542`, widened). Data of the source file itself
  (strips, thumbnail, colour profile, Photoshop and layer data, maker
  notes) is never copied, and inherited EXIF is capped at 48 KB so a
  JPEG holds it (upstream `8b43c52f`).
- A RAW the decoder cannot read opens with its embedded JPEG preview and a
  notice saying so.
- XMP synchronization for ratings, color labels, keywords, physical-image
  flags, and physical stack membership, order, cover, and collapsed state.
  Keywords are written and read in Lightroom Classic's format, including the
  keyword hierarchy; keywords from other applications become user keywords,
  and AI keywords stay distinguishable between ThisIsRAW installations.
  Colour labels are written as the active label set's name in `xmp:Label`
  plus the colour itself in ThisIsRAW's namespace, which wins when read
  back. Names from any label set and colour names in other languages
  (Rot, Lila, 赤 …) are read as their colour; a text found on two colours
  is marked for review; any other label text is kept exactly as written.
  XMP that Lightroom Classic embeds in JPEG, TIFF, DNG, and PNG files is read
  too (never written): when a folder opens it is imported again only after
  the file changes, and it wins over an older sidecar. As in Lightroom
  Classic, the XMP belongs to the original photo only: virtual copies keep
  their rating, label, keywords, and flag in their own `.tirdata` and never
  read or write the XMP.
- The `.tirdata` is the only source of truth; a sidecar XMP is read in
  only when a photo is seen for the first time and through Read XMP from
  Folder. Every change to a photo's `.tirdata` and XMP runs under a lock
  per photo name, so changes arriving at once (editor, Auto Sync, paste,
  ratings, keywords, AI keywords) never overwrite each other. A RAW owns
  the XMP of its name (`IMG_1.xmp`): a JPEG or other photo beside a RAW
  of the same name neither writes nor reads it and keeps its own values
  in its `.tirdata`. Shared XMPs written before `2.2.0` are rewritten
  once from the RAW, except one changed elsewhere since.
- Recursive **Read XMP from Folder** action that treats XMP as authoritative
  for ratings, labels, keywords and flags of matching images, recognizes
  basename and full-filename sidecars and embedded XMP, shows a progress
  bar, reports the imported-image count, and refreshes the currently open
  folder. It takes an XMP's ThisIsRAW edit only when the XMP changed
  elsewhere since ThisIsRAW last wrote or read it (a digest in the
  `.tirdata`), so an XMP left behind while XMP sync was off never replaces
  a newer edit; the message counts the photos that kept their own edit.
- **Refresh Folders** shows a progress bar until the folders' thumbnails are
  rendered again.
- Lightroom Classic translation covers global tone, presence, HSL,
  sharpening/noise reduction, color calibration, color grading, manual
  chromatic aberration, point curves, monochrome (including black-and-white
  profiles such as Adobe Monochrome), grain, and post-crop vignette
  settings. Highlights, Whites, Blacks, Clarity, Texture and HSL
  Luminance are converted at strengths measured against Lightroom
  Classic exports; the other sliders match one to one. Dehaze imports
  onto the Lightroom-like Dehaze. A raw edit's or
  preset's Sharpening and Color Noise Reduction count from Lightroom's
  own defaults (40, 25), which become ThisIsRAW's 0; vignette and grain
  shape sliders are skipped while their Amount is 0. A profile's tone
  curve and its own settings are imported and added to the user's, as
  Lightroom does; its colors are not. The review identifies
  approximate mappings and warns about camera profiles, lens corrections,
  crop/geometry, masks, and retouching that cannot be reproduced safely.

## Application identity and data continuity

- Uses `io.github.ColrBent.ThisIsRAW` consistently across supported packaging.
- Privacy: the Poppins font ships with the app (nothing fetched from Google
  Fonts), ONNX Runtime telemetry is off, and Settings → About → Check for
  Updates (on by default) can stop the start-up request to GitHub
  (upstream `1dafb833`, `a6518de2`).
- Sidecars keep top-level fields written by a newer ThisIsRAW when an older
  one saves them (upstream `e41833b6`).
- No silent data loss (upstream `6be43a5f`, `65ef51f7`): deleted photos and
  folders go to the Trash, and what the Trash does not take (network
  drives; on Windows anything off a local fixed drive) is deleted for good
  only after asking; an unreadable setting falls back to its default alone
  and a damaged `settings.json` is kept as `settings.json.broken`; an
  unreadable `presets.json` is never overwritten.
- Several libraries, one open at a time (`2.56.0`): each has its own
  folders, pins, stacks, target album, catalog, sort, filter, last view and
  last import choices (`library.json`) and albums, in a folder of its own;
  edits, ratings and keywords stay with the photo, and all other settings
  with the app. File → New Library…, Open Library…, Open Recent Library;
  Settings → Library lists them with Open, Rename, Show in File Explorer
  and Remove from List (keeps the files). Opening another one restarts the
  app after doing all pending saves; it is refused while an import, export,
  Publish, preset batch, background AI result, duplicate search, keyword
  change or merge runs. The top bar names the open library once there are
  two. A library that cannot be opened at launch shows a chooser (Try
  Again, Open Another, Restore from Backup) and is never replaced or saved
  over. A note appears when a folder is in two libraries, and on network
  drives when making a library.
- Libraries that share photos stay in step (`2.57.0`): renames, moves and
  deletions made in one are followed by the others' folders, pins, albums,
  stacks, Previous Import, duplicate results and publish records when they
  open. Opening another library reads the shared folders' changed ratings
  and keywords again in the background. Settings → Library can ask which
  library to open at launch (off by default; not when a photo is opened
  from another app).
- Automatically preserves settings, catalogs, and cached thumbnails from the
  previous application identifier without blocking the UI on large caches.
- Downloaded AI models live outside the user-data folder (default: a sibling
  `io.github.ColrBent.ThisIsRAW.models` in the local, non-roaming data
  location; moved there once from the old `models/`), so that folder holds
  only user files. Settings → Storage → AI Models Location chooses another
  folder (for example an external drive) or the default, moving the
  downloaded models; an unavailable chosen folder stops the AI tools with a
  message instead of downloading elsewhere.
- Back Up / Restore Settings (Settings → Storage and the File menu): one
  `.zip` of settings, presets, LUTs, profiles, SFTP servers and the open
  library: its folders, albums and, optionally (on by default), its catalog.
  A restore replaces them, after saving the current state in
  `restore-backups/` (last three kept), keeps this machine's catalog and
  models locations, processing/GPU choices and SFTP servers the backup
  lacks, and relaunches the app. The library's part goes only into the
  library it came from or an empty one; otherwise it becomes a new library.
