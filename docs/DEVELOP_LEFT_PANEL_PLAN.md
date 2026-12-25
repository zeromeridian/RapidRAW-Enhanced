# Develop Left Panel Plan (Presets, Profiles, LUTs, Snapshots, History)

Status (2026-12-23): **planned, not started.** Revives Plan item **49**
("Presets in the left panel, under the folder tree", deferred by the
owner 2026-11-18, restart: owner request) with a new design: the panel
replaces the folder tree in Develop instead of sharing the space with it.

Goal: in Develop, the left panel holds **Presets**, **Profiles**,
**LUTs**, **Snapshots** and **History** as separate collapsible sections.
The folder tree shows in the Library only. Looks and history then stay in
view while the right panel is used for editing. "Looks" below means
presets, profiles and LUTs together.

**For the coding agent**
- "Owner decisions" are settled; do not reopen them. The former open
  decision is decision 11.
- Code facts were read on `dev/lightroom-import` (`c8b311d3`, `2.28.2`).
  Check them again when starting. "To verify" points are assumptions.
- Starts from `develop` after `dev/lightroom-import` is merged (owner
  rule: never two unmerged branches) and Plan item 162 is done (owner
  decision 10).
- Work one phase at a time and stop at its owner check.

## Progress

- 2026-12-24 (asked by Claude, answered by the owner): the open
  decision is settled (decision 11 below); start now, with item 162
  counted as done for ordering (its phase 3 and curve-point fix stay
  deferred in `LIGHTROOM_MASKS_PLAN.md`); this plan is local-only like
  the others (added to `.git/info/exclude`; the owner untracks it with
  `git rm --cached`, since it was committed in `8cfed246`).
- 2026-12-24: phase 0 built as `2.33.1` on `dev/develop-left-panel`
  (from `develop` `c878c341`), all four fixes in one PATCH. Code facts
  checked again on `c878c341`: unchanged.
  - Problem 1: the panel keeps only the values the preset replaced
    (`replacedValues`) and what it last wrote (`writtenValuesRef`, also
    at its Amount). A second click puts back the replaced values only.
    It stops being applied when a written value differs (by reference;
    masks by their ids, since the editor adds AI images after applying).
    So Undo, a history step or a snapshot end it only when they change
    one of its settings, a slightly narrower reading of the plan's
    bullet, with the same safety (a second click never undoes anything
    else). Editing inside one of the preset's masks keeps it applied.
  - Problem 2: `ui/LooksBrowser/previewQueue.ts`, one queue for the
    three kinds, one job at a time, after the photo is ready and drawn
    (`isPhotoOnScreen`, now shared with `useImagePreloader`); a photo
    change drops every waiting job. `usePreviews.ts` gives
    `GroupedBrowser` the previews of open groups only, from a cache per
    kind and context (8 states), replacing the two copies in the
    profile and LUT browsers; each item renders in its own call.
    Presets use the queue directly (blob URLs, their own staleness).
    `generate_lut_previews` runs through `run_blocking`.
  - Problem 4: profile previews use the edit as when Looks opened or
    the photo became ready, and catch up on pointer enter (`onPointerEnter`
    of `GroupedBrowser`); masks are left out of the context key, as Rust
    leaves them out of the render.
  - Problem 5: `BrowserItem` calls `onMouseEnter` only with no button
    held (`event.buttons === 0`), for all three kinds.
  Owner check pending (plan's phase 0 check), plus the speed test
  (20 RAWs, 5 % rule).

## Owner decisions (owner, 2026-12-23)

1. Looks (presets, profiles, LUTs) moves to the left side in Develop.
2. Develop has no folder tree; it appears only in the Library.
3. History can move there too ("we could even move history there"), and
   the parts are collapsible.
4. LUTs, profiles and presets each get their own collapsible section
   instead of one Looks section with a switch. They keep their shared
   dialogs and everything else they share: "They would just be physically
   separated." This replaces decision L6 of `LOOKS_BROWSER_PLAN.md` ("One
   Looks tab", 2026-11-27) for the wide layout; record it there too.
5. **Order:** Presets, Profiles, LUTs, Snapshots, History by default; the
   user can change it by dragging.
6. **Height:** one long scrolling column, as LrC. With the existing Focus
   Mode on, opening a section closes the others.
7. **An applied preset** stops being applied when one of its own settings
   is changed elsewhere.
8. **While Crop is open:** no hover preview; a click applies the look and
   Crop stays open. A preset that holds crop or transform closes Crop
   first, keeping the crop.
9. **Open the first time:** Presets and History. Afterwards the user's own
   choice is remembered.
10. **Plan order:** after item 162 (owner 2026-12-24: 162 counts as
    done for this, though its phase 3 is deferred).
11. **History reads newest first in both** the left panel and the
    Undo/Redo dropdown (owner 2026-12-24; was the open decision, option
    (b)).

## Today (code check 2026-12-23)

- **Folder tree:** `App.tsx` `renderFolderTree` draws `FolderTree` left
  of both Library and Develop; only LUT Studio and Android leave it out.
  Pinned folders, albums and Previous Import are in the same component,
  so they leave Develop with it.
- **What Develop loses:** choosing a folder there already closes the
  photo and returns to the Library (`handleSelectSubfolder` clears
  `selectedImage` unless `preserveEditor`), so changing folder costs one
  extra step. The filmstrip has no drag source, so no drag and drop to
  albums is lost.
- **Looks and History:** two tabs of the right panel (`Panel.Presets`,
  `Panel.History` in `EditorView.tsx`), last group of
  `RightPanelSwitcher`. Only one right panel shows at a time, and the
  others are unmounted.
- **Width:** `leftPanelWidth` (200–500, default 240) is shared by the
  Library, Develop and LUT Studio. The right panel's minimum is 280.
- **Shown or hidden:** `uiVisibility.folderTree`, F7 and Window → Left
  Panel.

## Design

### Layout

```
Library:  [ folders / albums ] [ grid               ] [ Info/Tagging/Export ]
Develop:  [ Presets          ] [ photo              ] [ tool bar            ]
          [ Profiles         ] [ toolbar, filmstrip ] [ Adjust, Crop, Masks ]
          [ LUTs             ]
          [ Snapshots        ]
          [ History          ]
```

- New `DevelopLeftPanel` in `EditorView`, left of the photo, with the
  same `Resizer`, 32 px collapsed strip and full-screen behaviour as the
  folder tree. LUT Studio hides `EditorView` without unmounting it, so
  the panel comes back as it was.
- **Order:** dragging a section's header moves it (owner decision 5). Use
  `useReorderableList`, as the Adjustments sections in Customize Panels
  and the Favorites do. A click still opens or closes the section, so a
  drag starts only after a few pixels. Presets have their own drag and
  drop (dnd-kit) inside the section; the two must not react to each other.
  The header's right-click menu offers Focus Mode and Reset Order.
- **Sections:** a header with a chevron, the title and the section's own
  buttons (Presets: sort, community, import, export, ＋; Profiles and
  LUTs: import, ＋; Snapshots: ＋; History: Clear History). The buttons of
  Presets, Profiles and LUTs show only while their section is open.
- **Height:** the whole column scrolls; no section scrolls on its own
  (owner decision 6). The browsers and the History panel lose their own
  scroll area here and keep it in the compact layout.
- **Focus Mode** is the existing setting (`enableFocusMode`, Settings →
  Interface; LrC's Solo Mode). The same switch covers Adjustments, Masks
  and this panel, but each side closes only its own sections.
- P, H and the Profile name scroll the column to the section they open.
- **Each look section** keeps its own search, grid/list switch, groups and
  favourites, which are already stored per kind (`useLooksBrowser`). The
  Presets · Profiles · LUTs switch goes, except in the compact layout.
- **Shared parts stay shared** (owner decision 4): the New Look dialog
  (each section's ＋ opens it on its own type, as today), the group
  picker, the New / Rename Group dialogs, and the grid, list, section and
  search components in `ui/LooksBrowser/`. No copies per section.
- Reuse `CollapsibleSection` without its eye, extended with a place for
  header buttons and a drag handle, so both sides look the same.
- `HistoryPanel` splits into a Snapshots part and a History part.
  `PresetsPanel` and `GroupedBrowser` (profiles, LUTs) draw `LooksHeader`
  themselves today. All five take their header from outside, so the same
  components serve the left panel and the compact layout.
- **Folder tree:** stays mounted but collapsed to zero width and `inert`
  in Develop, as full screen already collapses it. Unmounting would drop
  the folder search text and scroll position, and reload the albums on
  every return.

### Right panel

- The tool bar loses Looks and History. Seven tools stay: Adjust, Crop,
  Lens & Geometry; Blend Pad, Zone Editor; Masks, Inpaint.
- **Compact portrait** (portrait window up to 900 px wide) **and
  Android** have no left panel in Develop and keep the Looks and History
  tabs where they are. When the window becomes wide while one of those
  tabs is open, the right panel falls back to Adjustments.

### Keys and menus

| Control | In Develop |
|---|---|
| F7, Window → Left Panel | shows or hides the whole left panel |
| P, Tools → Presets | opens the Presets section, and the panel if hidden; again: closes the section |
| Tools → Profiles, Tools → LUTs (new) | the same for those sections; no default key, assignable in Settings |
| H, Tools → History | the same for History |
| Basic → Profile's name | opens the Profiles section at the current profile |

- Action ids (`toggle_presets`, `toggle_history`, `toggle_left_panel`)
  stay, so custom shortcuts keep working.
- The "Back to Adjustments" pill is no longer needed, because the right
  panel does not change. It stays in the compact layout only.
- `useRevealWhenSelected` scrolls to the current item only on mount.
  Clicking the Profile name while Profiles is already open needs an
  explicit scroll request.

### What is saved

- **No edit data changes:** no XMP, `.tirdata`, preset or profile format
  change. Old edits and presets are unaffected.
- `uiVisibility` gains `developLeftPanel`, `developPresets`,
  `developProfiles`, `developLuts`, `developSnapshots` and
  `developHistory`. `looksKind` stays for the compact layout.
- `uiState` gains `developLeftPanelWidth` (240–500, default 280) and the
  section order (a new list in `UI_STATE_LISTS`; unknown names are
  dropped, missing sections are added in their default place).
- Rust stores both objects as free JSON, so no Rust settings change.
  Missing keys take the defaults.
- The Library keeps its own width and its own shown/hidden state.

## Problems caused by Looks always being open

Today Looks closes whenever another right-panel tool opens, which hides
these. They must be fixed **before** the move.

1. **A second click on a preset can throw away later edits.**
   `PresetsPanel` stores the whole edit from before the preset
   (`baseAdjustments`) and puts it back when the applied preset is
   clicked again. With Looks always open: apply a preset, change
   Exposure, crop, add a mask, click the preset again, and all of it is
   gone (Undo still brings it back). Moving Amount also overwrites any
   slider the preset holds. Fix (owner decision 7):
   - Clicking again restores only the settings the preset holds.
   - The preset stops being "applied" (no highlight, no Amount) once one
     of its own settings is changed elsewhere, or after Undo, Redo, a
     history step or a snapshot.
   - Changing other settings leaves it applied.
2. **Previews are rendered for every photo opened.** This already
   happens while the Looks tab is open; it becomes the normal case.
   - Presets render one at a time, open groups only, and stop on a photo
     change. Keep that.
   - Profiles and LUTs render **all** items in one call that cannot be
     stopped, even for closed groups.
   - `generate_lut_previews` is a synchronous Tauri command, so it can
     block the window while it runs.
   - Separate sections make this worse: all three kinds can be open at
     once, where the switch showed one at a time.
   - Fix: one shared queue for all three kinds, open groups only, one
     item at a time, dropped on a photo change, started only once the
     photo itself has rendered. LUT previews run through `run_blocking`.
     Nothing renders while the panel or the section is closed.
3. **Preset previews would never appear on the left.** They render only
   when `activeRightPanel === Panel.Presets`. The condition becomes
   "the Presets section is open".
4. **Profile previews go stale.** They show the edit as it was when Looks
   opened. Refresh them when the pointer enters the panel and the edit
   has changed, not on every slider move.
5. **Hover preview during a drag.** Hover and mask gestures both write
   `previewOverride`. Dragging a gradient or a slider across the left
   panel must not start a hover preview: ignore hover while a mouse
   button is down.
6. **Looks while Crop is open** (not possible today, since P leaves
   Crop). Crop shows its own render, made from the edit without
   `previewOverride`, so hover would show nothing. Escape restores the
   crop from when Crop opened, which would undo a crop set by a preset.
   See owner decision 8.
7. **Looks while Masks or Inpaint is open.** A preset holding masks
   replaces the mask list, so the selected mask may no longer exist.
   Clear the mask selection when the list is replaced. To verify: what
   the Masks panel does today with a missing id (also for snapshots and
   history steps).
8. **History would pull the panel down on every edit.** `HistoryList`
   scrolls the current step into view whenever it changes. In one long
   column that would move the panel away from the presets after each
   slider move. In the left panel an edit must not scroll the column; the
   Undo/Redo dropdown keeps today's behaviour.

## Phases

**Phase 0: make Looks safe to keep open** (PATCH per fix, S–M). Problems
1, 2, 4 and 5, with Looks still on the right.
Owner check: apply a preset, change Exposure and crop, click the preset
again: Exposure and the crop stay if the preset does not hold them.

**Phase 1: Looks on the left, folder tree in the Library only** (MINOR,
M). `DevelopLeftPanel` with the Presets, Profiles and LUTs sections, own
width and visibility, F7 and P, the Tools menu entries, the Profile row,
the compact fallback, Focus Mode, dragging the order, problems 3, 6 and 7.
Owner check: presets, profiles and LUTs with Adjust, Crop and Masks
open; F7 in both modules; back to the Library with its search text and
scroll position kept.

**Phase 2: Snapshots and History on the left** (MINOR, S). Split
`HistoryPanel`, add both sections and H, problem 8, and take the last
button off the tool bar.
Owner check: a long history with Presets open; rename a snapshot; H and P
with the panel hidden.

**Later, only on request:** a Navigator; albums in Develop.

Each phase: English strings only (listed under "Pending translations"),
`FEATURES.md` and release notes updated. Clippy and
`cargo test --workspace` for phase 0 (Rust changes).

## Tests

- **Speed:** time from one photo to the next in Develop, 20 RAWs, panel
  with none, one and all three look sections open, before and after
  phase 0, with a large LUT folder. The owner's 5 % rule applies to
  photo switching.
- Hover, click, second click and Amount for a preset that holds: tone
  only, white balance, masks, crop.
- Auto Sync on with several photos selected: a look applied from the left
  reaches them all.
- Resizing and collapsing the panel with the native GPU display on, on
  macOS and Linux: the photo must follow its frame.
- Section order: drag, restart, Reset Order; dragging a preset between
  groups does not move a section, and the reverse.
- Focus Mode on and off, on both sides.
- Folder tree after Develop, on macOS and Linux: scroll, search, expanded
  folders. Go to Folder from Develop.
- Lights Out, full screen, Compare, the External Edit bar, compact
  portrait, LUT Studio and back.

## Effect on upstream ports

Upstream now has movable panels in four regions (`SidePanelArea.tsx`,
`panelLayout`, with `leftTop` and `leftBottom`), deferred by the owner
2026-11-11. A second fixed layout moves the fork further from it. To
limit that, the five sections' contents stay free of layout code, so
they could be placed in upstream's regions later.

## Open decision (settled 2026-12-24: (b), decision 11)

1. **Which way round is History in the left panel?** Today the oldest step
   is at the top, so in one long column the newest of up to 500 steps is
   at the far bottom.
   - (a) Newest first in the left panel, as LrC; the Undo/Redo dropdown
     stays as it is.
   - (b) Newest first in both.
   - (c) Oldest first, as today.
   - **Recommended: (b).** The newest step sits right under the History
     header, and both lists read the same way.
