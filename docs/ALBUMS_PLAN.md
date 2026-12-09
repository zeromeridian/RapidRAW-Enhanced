# Albums Plan (Plan items 75–78)

More power for albums, closer to Lightroom Classic's collections: an easier
New Album, drag and drop, a target album, album export (rendered or as a
copy), SFTP upload, and smart albums. Owner request and decisions
2026-11-26. Plan entries: `UPSTREAM_FEATURE_GAP.md` items 75–78. Each item
is its own MINOR on its own `dev/…` branch from `develop`.

**When the album work is finished (owner 2026-12-09):** this file can
probably be removed; keep its owner decisions and deferred items
somewhere first (ask the owner where when items 77 phase 2 and 78 are
done).

## Progress

- Item 75: done `1.144.0`–`1.144.1`, `169b1ddf` on `dev/library-small`
  (wave 6, with item 99; owner-checked 2026-12-06; `1.144.1` leaves a
  deleted open album's view). Shared helpers in `src/utils/albums.ts`;
  photo drags carry an extra `application/x-thisisraw-files` type so an
  album can refuse folder drags while still over it; the "+" on the Albums
  header opens the album root right-click menu (New Album, New Group).
  Adding through the right-click menu now also toasts the count.
- Item 76: done `1.150.0`–`1.150.6`, `83067404` and `ec265f97` on
  `dev/slider-previews-albums` (wave 8; owner-checked "all looks ok"
  2026-12-08). Backend: `copy_originals` beside `export_images`;
  `ExportDestination.output_format` is `None` for copies (each keeps its
  extension); `report_export_results` is shared by both. UI:
  `useUIStore.exportAlbumId`, `openAlbumExport` and the panel's `album`
  prop. Two deviations from the section, stated to the owner: the
  skipped virtual copies are counted in the panel before copying (not in
  a final toast), and a copy keeps its original's modified time unless
  the capture-date timestamps option is on. Copy Originals is not
  offered on Android. Refined `1.150.1`–`1.150.6` (owner 2026-12-07/08):
  export Destination saved in presets; red `*` for preset changes; one
  shared export state for Develop and Library; Copy Originals became
  the export format **Original** (any export, saved in presets), so the
  album-only mode switch is gone; Export Album opens the album, and
  leaving the album ends the album export (`1.150.5`); after a restart
  the panel names the preset equal to the restored settings (`1.150.6`).
- Item 77: reshaped by the owner 2026-12-07 into Publish albums (LrC
  Publish Services): phase 1 folder, phase 2 SFTP; see its section.
  **Phase 1 started 2026-12-08:** `1.151.0` built (owner check
  pending): record, fingerprint, plan, Publish / Republish All through
  export, confirmed deletes (declined ones kept as `stale_files`),
  Replace/Skip for files in the way, Publish section in the album
  export panel (setup from the panel's settings, rendered formats only).
  `1.151.1`: the panel's main button publishes a published album.
  Owner 2026-12-08: works fine; layout to be redone in the GUI work.
  `1.151.2`: records follow renamed and moved photos
  (`moved_album_path`, shared with the albums); virtual copy test.
  Owner-checked "looks ok" 2026-12-08; **phase 1 done, committed as
  `d7b38ad2`.** **Owner request (2026-12-08,
  with the next task):** the top bar's Export switch, enabled in an open
  album, opens the album export like Export Album….
  **Deferred to the GUI work (owner 2026-12-08):** right-click Publish
  entries, the album-list icon and counts, the Publish layout; also
  (owner 2026-12-09) the Library filter preset menu, which is "a bit
  hidden" inside the Quick Filter row.
  **Order (owner 2026-12-07):** phase 1 (folder) right after
  item 76 in wave 8; phase 2 (SFTP) in wave 9, after item 106 or 112.
  Phase 1 keeps the destination behind one small interface (exists,
  write, delete; no listing since P2's revision of 2026-12-08) so SFTP
  adds a second destination without touching the tracking.
- Item 78 with 70: started 2026-12-08 (`1.152.0`); decisions S1–S7 in
  its section. Export switch in an open album: `1.151.3`, committed by
  the owner as `dfa3f714`. **Rule module done (2026-12-09, not built
  yet, no visible change):** `src/utils/libraryRules.ts` (format,
  operators per field, evaluator, `filterCriteriaToRules`,
  `sanitizeRuleSet`); the Library filter and Select By now run through
  it (`createLibraryFilter`), proven identical to the old filter on 12
  million generated checks. **Metadata index done (2026-12-09,
  `1.152.0`):** `library_index_photos` table (a row per photo in
  `ImageFile` shape: rating, all tags, edited, RAW, the 11 EXIF fields
  rules read), `LIBRARY_INDEX_VERSION` empties the index once
  (`reset_on_version_change`, shared with the thumbnail version);
  `library_exif` (shared with `read_exif_for_paths`); stamp also follows
  the image file and the tone-mapper override; `write_metadata_file`
  feeds `follow_sidecar_writes` (300 ms batches), replacing
  `record_tags`; command `get_library_index_photos`. Owner-checked "all
  looks ok" and committed as `dd8cec79` (2026-12-09, with the rule
  module). **Filter presets (item 70) `1.152.1`, owner-checked "all
  looks ok", committed as `336e9213` (2026-12-09):** `utils/libraryFilterPresets.ts`
  (`LibraryFilterSetup`, canonical `cleanFilterCriteria`, seeded
  defaults as in Zone Editor presets), `LibraryFilterPresetBar.tsx` on
  `NamedPresetBar` inside the Quick Filter row, `filterPresetId` in the
  Library store, `libraryFilterPresets` setting (`None` = never set),
  `export/import_library_filter_presets` in `preset_file.rs`,
  `shownMetadataColumns` shared with the metadata bar. **Smart albums
  `1.152.2` (2026-12-09, owner-checked with `1.152.3`):** storage
  `smart_albums.rs` (`get/save_smart_albums`, rules kept as written) and
  `utils/smartAlbums.ts` (`mergeSmartAlbums` draws them in the tree,
  `countSmartAlbums`, `listLibraryFolders`); `useLibraryIndex` keeps
  `libraryIndex` loaded only while smart albums exist (roots indexed
  through `useIndexedLibraryRoots`, shared with the Keyword List);
  `activeSmartAlbumId`, `SMART_ALBUM_VIEW_PREFIX` (a collection view),
  nav history and session restore; `refreshSmartAlbumView` updates an
  open smart album in place; `SmartAlbumModal` (rule editor, live
  count); right-click New Smart Album (also "from Filter"), Edit,
  Rename, Duplicate, Move To, Export Album, Delete. Deviations stated
  to the owner: "Reading library…" has no "N left" (the scan has no
  count of what is left); smart albums export but are not published
  (the Publish section needs an album's stored photos). Also fixed: the
  rename dialog now closes after a rename (as upstream). `1.152.3`:
  `get_album_images` and `get_library_index_photos` run off the main
  thread (an edit that moved a photo in or out of an open smart album
  froze the window for seconds).
  Owner 2026-12-09: S8 and S9 (see item 78's decisions); the AI tag
  field is in (`isAiTag` in `keywords.ts`, shared with the Tagging
  panel).

## Owner decisions (2026-11-26)

1. **Order:** item 75 (New Album, drag and drop, target album) → item 76
   (album export) → item 77 (SFTP upload) → item 78 (smart albums, with
   item 70's saved filter presets). **Revised (owner 2026-12-07):** item
   77 became Publish albums; its folder phase follows 76, its SFTP phase
   moves to wave 9 (after 106 or 112).
2. **New Album** is reachable without a right-click: a "+" on the Albums
   section header and a keybind.
3. **Drag and drop:** photos dropped on an album are added to it. Album
   groups do not accept drops.
4. **Target album key:** a free, rebindable key. B stays Show Original.
5. **Copy export** copies the **original files only** (no XMP, no `.tirdata`,
   no Edit In files). **Virtual copies are skipped** in a copy export.
6. **Rendered album export** (JPEG, TIFF, …) **includes virtual copies**,
   like any export.
7. **Remembered settings:** only an album with an upload target remembers
   its export preset and destination (like an LrC published collection).
   Local exports are set up each time.
8. **Upload:** SFTP only. No plain FTP (it sends the password unencrypted),
   no FTPS, WebDAV, S3 or photo-site APIs for now. Immich stays Not wanted
   (owner 2026-11-10).
9. **Sign-in:** SSH keys through ssh-agent, or a password typed once per
   app session and kept in memory only. Passwords are never stored.
10. **Smart album scope:** all library folders, from the first version.
11. **Smart album rules:** LrC-style rows with Match all / any / none and
    nested groups, in **one rule format shared with item 70** (saved Library
    filter presets).
12. **First-version rule fields:** rating, flag, colour label, keywords,
    file name, file type, has edits, is in album, is in folder. No EXIF or
    date rules yet (can come later on the same index). **Revised (owner
    2026-12-08):** EXIF and date rules come in the first version (S4).

## How Lightroom Classic does it (reference)

- **Collections panel "+"**: Create Collection, Create Smart Collection,
  Create Collection Set. The Create Collection dialog has Location (inside a
  set) and options Include selected photos, Make new virtual copies, Set as
  target collection.
- **Target collection:** right-click a collection → Set as Target
  Collection; its name gets a "+". B adds the selection to it, or removes
  photos already in it. The Quick Collection is the default target. Smart
  collections cannot be targets.
- **Drag and drop:** dragging photos onto a collection adds them; smart
  collections and collection sets don't accept drops.
- **Smart collection:** "Match [all / any / none] of the following rules";
  Alt/Option-click on "+" adds a nested group with its own all/any/none.
  Members update live as photos change.
- **Publish services** (for item 77's remembered target): a collection
  bound to a service and settings; changed photos are marked for
  republishing.

## Code check (2026-11-26)

- **Storage:** `AlbumItem` (`file_management.rs`, serde-tagged `Album` /
  `Group`) in one `albums.json` in the app data folder (`get_albums_path`).
  Writes are serialized since item 34c (`lock_albums`, `read_albums`,
  `write_albums`). The frontend saves the whole tree (`SaveAlbums`); the
  backend adds paths with `AddToAlbum` (no duplicates) and follows renames
  and moves with `sync_album_path_changes`. Virtual copies are stored as
  `?vc=` paths. Albums are not in XMP; that matches LrC (collections live in
  the catalog), so nothing here touches XMP or presets.
- **Album view:** `handleSelectAlbum` (`useAppNavigation.ts`) →
  `get_album_images`. View prefixes in `utils/libraryViews.ts`
  (`ALBUM_VIEW_PREFIX`, `isCollectionView`).
- **Creating:** only the Albums section's right-click
  (`handleAlbumTreeContextMenu`, `useAppContextMenus.ts`) →
  `isCreateAlbumModalOpen` / `isCreateAlbumGroupModalOpen` →
  `handleCreateAlbumItem(name, type)` (`App.tsx`, `AppModals.tsx`). The
  Albums `SectionHeader` (`FolderTree.tsx`) has no button; other sections
  already show hover buttons (`showHeaderButtons`).
- **Dragging:** thumbnails start a drag with
  `writeLibraryDragPayload(…, { kind: 'files', paths })`
  (`LibraryItems.tsx`); folder nodes read it with `readLibraryDragPayload`
  and **move** files (`onDropFiles`). `AlbumTreeNode` has no drop handler.
- **Keys:** B = `show_original` (`keyboardUtils.ts`). Free today: Shift+B,
  Cmd/Ctrl+N.
- **Export:** `export_images(paths, …)` (`export_processing.rs`) takes any
  list of paths, with `ExportSettings`, presets (`ExportPresetsList`,
  `appSettings.exportPresets`) and conflict handling that never overwrites
  unasked (`ExportConflictModal.tsx`). `ExportPanel.tsx` exports
  `pathsToExport` = `multiSelectedPaths` in the Library. No copy-originals
  mode, no upload.
- **Library-wide data:** `keyword_index.rs` already walks every library
  root (`library_roots`, `scan_scopes`, own 4-thread pool), stamps each
  sidecar and XMP (`index_stamp`), reads each photo's metadata
  (`read_entry` → `load_sidecar` + `sync_metadata_from_xmp`) and keeps only
  keyword tags (`keyword_tags`) in `keyword_index_files` /
  `keyword_index_tags` (`library_catalog.rs`). Flags and colour labels are
  tags too (`color:…`, `utils/imageFlags.ts`), and the sidecar holds rating
  and adjustments, so the same pass can record everything item 78 needs.
- **Filters:** `utils/libraryFilters.ts` (rating, flags, colours, file
  types, edit state), `utils/metadataFilter.ts` (item 63's bar), search
  (`ADVANCED_QUERY_REGEX`, `useSortedLibrary.ts`).
- **Network:** `reqwest` with `rustls` is already a dependency. No SSH
  crate.
- **Upstream (v1.7.0, up to `3bb44170`):** no smart albums, target album or
  album export. Drag to album and album export exist only inside the Immich
  integration (`bca01587`, `50fa28c1`), which is Not wanted. Nothing to
  port; keep `AlbumItem` and `albums.json` as upstream has them.

## Item 75: New Album, drag and drop, target album

**New Album**
- Hover "+" on the Albums header (same style as the other section header
  buttons) with New Album, New Album Group and, from item 78, New Smart
  Album. Right-click entries stay.
- Keybind `new_album`, default Cmd/Ctrl+N, Library section, rebindable;
  also in the menu bar's Library menu (item 69, `menuBar.ts`).
- The create dialog gains, for albums: **Include selected photos** (on by
  default when photos are selected, hidden when none) and **Set as target
  album**. The new album goes inside the group that was right-clicked, as
  today; from the "+" it goes to the top level.

**Drag and drop**
- `AlbumTreeNode` accepts the `files` payload on albums only: highlight on
  drag over, `dropEffect = 'copy'`, drop → `AddToAlbum` → refresh
  `albumTree`, toast with the number added ("3 photos added to Travel";
  "already in the album" when none were new). Folder drops keep moving
  files; the cursor and highlight must make the difference clear.
- Groups, smart albums (item 78) and the `folders` payload are refused
  (`dropEffect = 'none'`).
- Dropping virtual copies adds the `?vc=` paths, as the context menu does.

**Target album**
- Album right-click → **Set as Target Album** / **Clear Target Album**.
  The target shows a "+" after its name in the tree. One target at a time;
  none by default (there is no Quick Collection).
- Keybind `toggle_target_album`, default **Shift+B** (free; rebindable):
  adds the selection to the target, or removes it when **every** selected
  photo is already in it (LrC's toggle). Toast says which. With no target,
  the toast says how to set one.
- Also a photo right-click entry "Add to Target Album" and a menu bar
  entry (item 69).
- Stored as `targetAlbumId` in settings. Cleared when that album is
  deleted (and checked at load against the tree).

**Saving and compatibility:** no change to `albums.json`'s shape. New
strings in `en.json` only (porting rule on translations).

## Item 76: Export album

- Album right-click → **Export Album…** opens the export panel with the
  album's photos as the export set (an explicit source list beside
  `pathsToExport`, so the selection is not changed), title showing the
  album name and count. Also from the menu bar (item 69).
- **Mode switch** in the panel when the source is an album:
  - **Export** (default): the normal rendered export with every current
    setting and preset. Virtual copies are included.
  - **Copy originals**: copies each original file unchanged to the chosen
    folder. No sidecars, no XMP, no Edit In files. Virtual copies are
    skipped; the final toast says how many were skipped. The file settings
    (format, size, quality, watermark, metadata) are hidden; destination,
    subfolder and Keep folder structure stay. Name clashes go through the
    same conflict handling as export (never overwrite unasked). A photo
    whose original is missing or a cloud placeholder is reported, not
    fatal.
- The copy mode is new backend code (a small `copy_originals` command
  next to `export_images`, same progress events and cancel) rather than a
  flag inside the render path.
- Destination and preset are not remembered per album (decision 7); the
  panel keeps its usual last-used settings.
- **Started 2026-12-07** (wave 8, `dev/slider-previews-albums`, `1.150.0`).
  **Copy names (owner 2026-12-07):** like LrC's Original export, the
  panel's File Naming (template, suffix) applies to copies, each keeping
  its own extension. **Defaults (Claude, stated to the owner at start):**
  Export to source folder is hidden in Copy originals mode; the menu
  bar's Export Album… acts on the album open in the Library, greyed out
  otherwise. Code check: `Album.images` holds the paths (virtual copies
  as `?vc=`); the panel's export set is one line (`ExportPanel.tsx`
  `pathsToExport`); the copy reuses export's destination and clash
  handling (`ExportDestination`, `find_conflicts`,
  `resolve_output_paths`) with the original's extension instead of a
  render format.

## Item 77: Publish albums (folder, then SFTP)

**Owner 2026-12-07:** item 77 follows LrC Publish Services: the app
tracks what is at an album's destination and in which state, so Publish
writes only what differs. Decisions (asked one at a time):

- **P1 Destinations:** phase 1 a local or mounted folder (like LrC's
  Hard Drive service), which builds the tracking with no network risk;
  phase 2 SFTP on the same tracking (the SFTP design below still holds).
- **P2 What needs writing (revised by the owner 2026-12-08):** the app's
  own record only (a fingerprint of the photo's edit, the album's export
  preset and the original file); the destination is **not** listed or
  checked. Publish writes new and changed photos; **Republish All**
  writes every photo again (the fix for files changed or deleted by hand
  at the destination). A new file's name is still checked before writing,
  as export does, so a file the app did not publish is never silently
  overwritten. P3 deletes from the record; an already missing file is
  skipped.
- **P3 Removed photos:** the next Publish lists the files it would delete
  and asks once; only files the app itself published are ever deleted.

**Defaults (Claude, to confirm when the item starts):** Publish is
manual (a button and the album's right-click), never automatic
(**confirmed by the owner 2026-12-08**, as in LrC); the
album shows its counts (new, changed, to delete) and a publish icon
(**confirmed 2026-12-08**);
virtual copies are published (rendered, `_VC01` names as in export;
**confirmed 2026-12-08**);
the record is local app data beside `albums.json` (library state, not
an image edit, so not XMP; **confirmed 2026-12-08**, and it must be in
the settings backup: kept under `albums/publish/`, which
`settings_backup.rs` already backs up and restores with the `albums`
folder); names follow the album's File Naming, and a
renamed published file is replaced (old name deleted with P3's
confirmation; **confirmed 2026-12-08**). Decision 7 applies: a published album remembers its
destination and export preset. Item 76's rendered export path and
`ExportDestination` naming are reused. **Render only (owner
2026-12-08):** Publish always renders; the format Original (item 76) is
not offered in a published album's settings and stays a one-off export.
The owner first asked for Original in Publish, then left it out as it
complicates things (virtual copies, a second fingerprint rule).

**Phase 2: SFTP** (original item 77 design):

- An album can have an **upload target**: host, port, user, remote folder,
  sign-in method (SSH key through ssh-agent, or password), export preset,
  and what to do with existing remote files (skip / replace / rename, the
  same choices as export conflicts). Set in a dialog from the album's
  right-click (**Set Up Upload…**); the album shows an upload icon.
- **Upload Album** renders the photos with the album's preset into a
  temporary folder, uploads them, then deletes the temporary folder
  (also after a failure or cancel). Progress and cancel like export.
- **Security (owner priority; speed is secondary):**
  - Library: `russh` + `russh-sftp` (pure Rust, same code on macOS, Linux
    and Windows). Do not use `ssh2` (C libssh2 and OpenSSL on Linux). Check
    the crates' current versions, licences and maintenance before adding.
  - Host keys checked against `~/.ssh/known_hosts`. Unknown host: show the
    key's SHA-256 fingerprint and ask before trusting; a changed key is an
    error that names the host, never a prompt to accept. Trusted keys
    added by the app go to the app's own known-hosts file, not the user's.
  - Sign-in: ssh-agent (`SSH_AUTH_SOCK`) first. A password, if chosen, is
    asked once per app session, kept in memory only, and dropped on quit.
    Nothing secret is written to settings, logs, toasts or error messages.
    No keychain (decision 9), so no Linux Secret Service dependency.
  - Each file is written as `name.part` and renamed when complete, so a
    broken upload never leaves a half file under the real name. Remote
    paths are built from the album's remote folder and the export file
    name only; reject `..` and absolute names.
  - Upload targets live in settings (no secrets in them). Older builds
    ignore the field.
- **Windows:** ssh-agent on Windows is a named pipe (OpenSSH agent) or
  Pageant; it must compile and fail clearly if it can't connect. macOS and
  Linux are the tested platforms.
- Changed photos are found by phase 1's tracking (P2), so SFTP
  publishes only what differs; "upload into a temporary folder" above
  then covers only those photos. The owner's earlier "not in this item"
  for republishing is superseded (2026-12-07).

## Item 78: Smart albums

**Decisions when the item started (owner 2026-12-08, asked one at a
time):**
- S1 "In folder" lists only library roots and their subfolders.
- S2 Rules are checked in TypeScript with the Library filter helpers;
  Rust only supplies the indexed rows (one definition).
- S3 Item 70's presets hold the Quick Filter and the metadata bar (picks,
  columns, open or not), not the search text.
- S4 One rule format for presets and smart albums (decision 11 kept), so
  **EXIF and date rules come now** (decision 12 revised): Capture date
  (is a day, before, after, in range, in the last N days/weeks/months/
  years), Camera and Lens (is, is not, contains), ISO, Focal length,
  Aperture, Shutter (is, ≥, ≤, in range), and "is empty" on every EXIF
  field. A preset is always made from the filter bar, so it is flat and
  the bar can show it; smart albums use the full nested form.
- S5 The index takes EXIF from the sidecar cache, else reads the image
  header once (complete results; a one-time slower first scan; cloud
  placeholders skipped). Its stamp also follows the image file.
- S6 The preset picker sits in the bottom bar beside the Quick Filter.
- S7 Default presets (Filters Off, Flagged, Rated, Unrated, Edited,
  Unedited) are seeded once as ordinary, editable presets.
- S8 (owner 2026-12-09) A preset stores the filter bar's own settings and
  becomes rules through `filterCriteriaToRules` (the Library filter
  itself runs through it), so S4's "one rule format" holds without a
  reverse conversion.
- S9 (owner 2026-12-09) Keyword rules read user keywords, as the metadata
  bar does; AI tags are a separate field (contains, contains all, does
  not contain, is empty).

**Rules**
- LrC-style editor: "Match all / any / none of the following rules", rule
  rows (field, operator, value), "+" adds a row, Alt/Option-click "+" adds
  a nested group with its own all / any / none.
- Fields and operators (first version):
  - Rating: is, is not, ≥, ≤ (0–5).
  - Flag: is Pick / Rejected / Deferred / Unflagged.
  - Colour label: is, is not, none.
  - Keywords: contains, contains all, does not contain, is empty (user
    keywords; AI tags as in the Keyword List).
  - File name: contains, starts with, ends with, is.
  - File type: is RAW / JPEG / TIFF / … (the Quick Filter's types,
    `libraryFilters.ts`).
  - Has edits: yes / no (same test as the edit-state filter).
  - In album: is / is not a chosen album (plain albums only, so no loops).
  - In folder: is within a chosen folder (including subfolders).
- **One rule format with item 70:** a versioned JSON (`{ version, match,
  rules: [ … | { group } ] }`) in one module used by smart albums and by
  item 70's filter presets, so a filter preset can later become a smart
  album and back. Evaluate with the same helpers as the Library filters
  (no second parser), so a rule and its Quick Filter match the same photos.

**Library-wide index**
- Widen `keyword_index.rs` into the library metadata index rather than a
  second scanner: the same roots, stamps, pool and events, also recording
  per photo (and virtual copy) rating, flag, colour label and has-edits
  (file name, type and folder come from the path). Existing tables keep
  serving the Keyword List. Bump the catalog's index version so the first
  launch rescans; the catalog stays a disposable acceleration index
  (`LARGE_LIBRARY_BACKGROUND_SCANNING_PLAN.md`: no full scans on the UI
  path, external disks not spun up more than today, item 71's launch
  behaviour kept).
- Changes made in the app update the index at once (as `record_tags`
  does for keywords); changes made outside are picked up by the stamps on
  the next scan.
- While a scan is running, a smart album shows what is indexed so far
  with "Reading library… N left", as the metadata bar does.

**Saving and compatibility**
- Smart albums are saved in their **own file**
  (`albums/smart_albums.json`, versioned), not as a new `AlbumItem`
  variant: an older build would fail to read the whole `albums.json` and
  show no albums. A smart album can sit inside a group: its own record
  stores the parent group's id (the group's `children` are unchanged), and
  the tree merges the two files when it is drawn. An older build shows the
  plain albums and simply no smart albums. Deleting a group moves its
  smart albums to the top level.
- In the tree: own icon, live count, open view like an album
  (`ALBUM_VIEW_PREFIX` path or a new `Smart: ` view prefix in
  `libraryViews.ts`, counted as a collection view, so import and paste
  stay off). Right-click: Edit Smart Album…, Rename, Duplicate, Delete,
  Export Album… (item 76). No drops, no target, no Remove from Album.
- Renamed or moved photos need no sync: membership is computed.

## Open points (ask one at a time when each item starts)

- Item 75: does Include selected photos default to on? **Answered (owner
  2026-12-06): on when photos are selected** (hidden when none).
- Item 77: one upload target per album, or reusable targets (servers)
  picked per album? (Proposal: reusable servers, album picks one plus a
  remote folder.) **Answered for phase 1 (owner 2026-12-08):** each
  album stores its own destination folder; reusable servers are decided
  when phase 2 (SFTP) starts.
- Item 78: should a smart album's "In folder" rule list only library
  roots and their subfolders? (Proposal: yes.) **Answered (owner
  2026-12-08): yes** ("proceed" on the proposal).
- Item 78: EXIF and date rules: when? (Owner 2026-11-26: not in the first
  version.) **Revised (owner 2026-12-08): now**, see S4.

## Validation (beyond `AGENTS.md`)

- Item 75: drop on album, on group (refused), on folder (still moves);
  Shift+B add, remove, no target; delete the target album.
- Item 76: rendered export of an album with virtual copies (all exported,
  names per item 34a); copy mode skips virtual copies and reports them;
  clashes; missing originals.
- Item 77: a test SFTP server (OpenSSH in a local container or VM): key
  sign-in through the agent, password sign-in, unknown host prompt,
  changed host key refused, cancel mid-upload (no `.part` left under the
  real name, temp folder removed), no secret in logs.
- Item 78: rules against the Quick Filter on the same photos; a large
  library on an external disk (scan time, no extra spin-ups); an older
  build opening the albums folder still shows every plain album.
