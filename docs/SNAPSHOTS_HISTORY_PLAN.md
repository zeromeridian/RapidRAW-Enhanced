# Snapshots and Recorded History (Plan item 130)

Wave 15, branch `dev/snapshots-history` (from develop `86a9c78c`).
Status: **done** (2026-12-12): phases 1–4, `1.178.0`–`1.181.1`, owner
"all checks ok", last commit `b17fea78`. Reference only. Open: the
save-time measurement under "Performance".

## Owner decisions (2026-12-12)

1. History and snapshots live in the photo's `.tirdata` (a virtual copy
   in its own). Mask images are stored once, not again for every step.
2. The last 500 steps are kept; older ones drop silently. Clear History
   removes them.
3. Snapshots (not history) are also copied into the XMP's ThisIsRAW
   payload (physical photos, while XMP sync is on).
4. A History tab in Develop's right-panel switcher: Snapshots on top
   (+ to save, rename, update, delete), History below; click a step or
   snapshot to go there. The Undo/Redo dropdown stays as a quick jump.
5. As in Lightroom Classic: (a) right-click a snapshot → Create Virtual
   Copy; (b) a new virtual copy starts with no history and no snapshots,
   first step "Created from <original>"; (c) preset, paste settings,
   Auto, Reset and Lightroom import each become one named step instead
   of wiping history; (d) presets and copy/paste never carry history or
   snapshots.

## What the code does today

- History is editor memory only: 50 full copies of the adjustments
  (`useEditorStore.ts`), lost on every photo switch, back to Library or
  folder change. A step is pushed 500 ms after the last change; the save
  goes out 300 ms after it (`useEditorActions.ts`), so the two do not
  line up.
- `resetHistory` wipes history on open (correct) and also after a
  Library Reset, preset batch, batch Auto/lens/straighten, and Lightroom
  import. In Develop, preset, paste, Auto and Reset already add one
  labelled step.
- Ten Rust paths change a photo's adjustments: the editor save,
  `apply_adjustments_to_paths` (paste, Auto Sync), preset batch, Reset,
  batch lens correction and lens upgrade, batch Auto and straighten, XMP
  import, Lightroom import, and virtual-copy creation.
- Mask images (`maskDataBase64`, AI patch data) are stored inside the
  adjustments and already go into the XMP's `rr:Adjustments`.
- Creating a virtual copy copies the source's whole sidecar.

## Design

### One place records history: Rust

A new `src-tauri/src/edit_history.rs` owns the recorded history. Every
path that changes adjustments goes through one function,
`set_adjustments(metadata, new, label)`, which records the step and
replaces the adjustments. This means Library batch commands record steps
as well, so 5(c) holds without a reload that wipes history.

**Safety net:** when a photo is loaded and its adjustments differ from
the last recorded state (an older ThisIsRAW, a hand-edited sidecar, a
path that was missed), one step "Changed outside ThisIsRAW history" is
added. History can therefore never show a state that is not the
photo's real edit.

### `.tirdata` format (new optional fields; older versions keep them via `unknown_fields`)

```jsonc
"history": {
  "base": { /* adjustments where the kept history starts */ },
  "steps": [ { "label": "Exposure", "time": "2026-12-12T10:00:00Z",
               "changes": { "exposure": 0.5 }, "removed": [] } ],
  "position": 12            // the step the photo shows now; later steps are redo
},
"snapshots": [ { "id": "a1b2c3", "name": "Warm", "time": "…",
                 "adjustments": { /* full state */ } } ],
"maskBitmaps": { "<blake3 hash>": "<base64 image>" }
```

- A step stores only the top-level adjustment keys that changed. The
  state at step N is `base` with steps 1..N applied.
- Inside `history` and `snapshots`, every mask image (the keys in
  `SUB_MASK_DATA_KEYS` and the AI patch data) is replaced by
  `{"$bitmap": "<hash>"}`, and the image goes once into `maskBitmaps`.
  The same image used by 40 steps is stored once. An old image is kept
  while any step or snapshot refers to it, so undoing a regenerated mask
  brings back the old image. Images nothing refers to are removed on
  save.
- The live `adjustments` field stays unchanged (images inline), so
  rendering, export, presets and older versions are not affected.
- 500-step cap: the oldest step is folded into `base`. Clear History
  sets `base` to the current state and empties `steps`.
- **Local-only depth maps** (`LOCAL_ONLY_ADJUSTMENT_KEYS`) are treated
  like mask images.

### How editor undo relates to recorded history

- `load_metadata` also returns the step labels and the position (not
  the states). The editor shows the full list at once.
- The editor keeps full states for steps made in this session, so
  undo/redo stay instant. Older steps are fetched on demand with
  `get_history_state(path, index)`.
- Each editor save carries `{ step, label }`. A save for the current
  step changes that step (a slider drag stays one step). A save for the
  next step starts a new one and drops the redo steps. Undo, redo or a
  click in the list sends `go_to_history_step(path, index)`, which moves
  `position` and keeps the redo steps.
- Steps are pushed and saved on one clock (the history debounce flushes
  the save), so a saved state always matches a step.
- Photo switch, back to Library and folder change flush the pending step
  instead of dropping it, so the last change is not lost from history.
- The 50-step limit in `useEditorStore.ts` is replaced by the recorded
  history.

### Snapshots

- Commands: create (the current state), rename, update (to the current
  state), delete, and apply (sets the adjustments; recorded as one step
  "Snapshot: <name>").
- XMP: a new `rr:Snapshots` element next to `rr:Adjustments`: base64
  JSON `{ snapshots, maskBitmaps }`, encoded like `rr:Adjustments` (same
  `portable_xmp_adjustments` rules). When the XMP is read and holds
  snapshots this computer does not have, they are added by id; snapshots
  with the same id take the newer one.
- Create Virtual Copy from a snapshot: a new virtual copy whose
  adjustments are the snapshot's.

### Virtual copies, presets, copy/paste

- `create_virtual_copy_blocking` stops copying `history` and
  `snapshots`, and records one step "Created from <original>".
- Presets and copy/paste already work on adjustments only. Tests
  confirm they never carry history or snapshots.

## Phases

1. **Recorded history engine.** `edit_history.rs`, the `.tirdata`
   fields, the shared mask-image store, the 500-step cap, the safety
   net, and the editor save, undo and jump wired to it. History survives
   photo switches and restarts. Tests: the round trip from diffs back to
   state, the cap, image sharing and clean-up, and an old sidecar
   without history.
2. **Every change becomes a step.** All ten Rust paths go through
   `set_adjustments` with their label. `resetHistory` stays only for
   opening a photo. Virtual copies start fresh (5b).
3. **History tab.** A new panel (`Panel.History`) with the step list and
   Clear History, plus its shortcut and menu entries. The Undo/Redo
   dropdown shows the same list.
4. **Snapshots.** Snapshot commands and UI, `rr:Snapshots` in the XMP
   (written and read back), and Create Virtual Copy from a snapshot.

Each phase is one build (`1.178.0` …) with release notes.

**Performance:** the history adds no rendering work. What it does add is
a larger `.tirdata` write on each save. Measure editor save time for a
photo with AI masks and 500 steps; the item 115 renders must be
unchanged.

## Open points (to ask one at a time before the phase that needs them)

- ~~Phase 1: Duplicate~~ **decided (owner 2026-12-12):** a Duplicate
  starts fresh like a virtual copy (edit copied, no history or
  snapshots, first step "Created from <original>"); done in phase 2
  with virtual copies.
- ~~Phase 4: compress `rr:Snapshots`?~~ **decided (owner 2026-12-12):**
  zstd-compress it: base64 of zstd-compressed JSON, as custom profiles
  do, with a version field (`rr:SnapshotsVersion`).

## Progress

- 2026-12-12: owner decisions 1–5; code mapped; this design written.
- Phase 1 done: `1.178.0`, owner "all checks ok", commit `de9955cb`
  (2026-12-12). As built:
  - `src-tauri/src/edit_history.rs`: `EditHistory` (`base_id`, `base`,
    `steps`, `position`, `adjustments_digest`) and `mask_bitmaps` on
    `ImageMetadata` (snake_case like its other fields). Steps are named
    by editor-made ids; a save sends `{ id, parentId, label }`
    (`historyStepToSave` in `useEditorStore.ts`). A known id moves the
    position (the last step is updated, as while dragging); an unknown
    id is a new step after its parent, or after the shown step when the
    parent was never saved (an edit superseded within the 300 ms save
    debounce). An empty id (the cached open, before the recorded
    history arrives) saves without touching history.
  - Safety net by digest, not by comparing states: the adjustments'
    blake3 digest is kept with history; a different digest at load or
    save adds `@changedOutside` with an id from the digest, so the step
    the editor was shown and the one the next save records match
    without writing at load. The editor's own paste into the open photo
    (`apply_adjustments_to_paths` with `editor_path`) refreshes the
    digest (`adopt_editor_write`).
  - `load_metadata` returns `edit_history` (ids, labels, position) and
    never the history itself; `load_image` strips it too
    (`without_history`). `load_history_state` loads an older step on
    demand; the editor keeps states made since opening.
  - Until phase 2, Library batch commands (preset batch, Reset, Auto,
    lens, straighten, Auto Sync to other photos, Lightroom import), XMP
    import and virtual copies/Duplicates (which still copy the history)
    record no named step; their edits appear as "Changed outside
    ThisIsRAW history".
  - Cost: the `.tirdata` holds each mask image twice (inline in the live
    adjustments and once in `mask_bitmaps`); each save hashes the
    adjustments twice and rebuilds one state.
- Phase 2 done: `1.179.0`–`1.179.1`, owner "all checks ok", commit
  `69593ace` (2026-12-12; `1.179.1`: the Undo/Redo right-click opens the
  history while both are disabled and shows a single named entry). As
  built:
  - `edit_history::start_change` (right after loading the sidecar) and
    `record_change(label)` (before saving) around every command that
    changes an edit: `apply_adjustments_to_paths` (paste, Auto Sync, AI
    tool on/off; the photo open in Develop still adopts and records with
    the editor's save), preset batch, Library Reset, Auto Lens
    Correction, Use Updated Lens Correction, batch Auto Adjust and Auto
    Straighten, Lightroom import. A step goes after the shown one and
    drops its redo steps, as an editor step does.
  - Labels come from the frontend, translated as the editor's are
    (`historyLabel` on each command): the command's menu name,
    `presetHistoryLabel` ("Preset: name", shared with Develop), and for
    Auto Sync the same `describeHistoryChange` label the open photo gets.
  - Virtual copies and Duplicates: `start_fresh` drops the copied
    history and names the first state (`base_label`, new optional field)
    "Created from <name>" (`createdFromHistoryLabel`). The base also
    takes the name of a step folded into it at the 500-step limit.
  - Library Reset now waits for its writes (it returned before) and,
    like the batch edits, reloads the open photo with its recorded
    history (`reloadSavedEdits`), after saving its pending edit first.
  - **Deviation from the plan:** XMP imports stay "Changed outside
    ThisIsRAW history" instead of a "Read from XMP" step: naming them
    would hash every photo's edit on each folder listing (the import runs
    there); the safety net already shows them as one step.
- Phase 3 done: `1.180.0`, owner "all checks ok", commit `be383185`
  (2026-12-12). As built:
  - `Panel.History` (`HistoryPanel.tsx`), in the switcher's last group
    after Looks; shortcut `toggle_history` (H, unused before), Tools
    menu entry. The list is one component, `HistoryList.tsx`, shown by
    the tab and the Undo/Redo dropdown (moved out of `EditorToolbar`).
  - Clear History: `clearHistory` in `useEditorActions.ts` asks first,
    records and saves the pending edit, then the Rust command
    `clear_history` runs `start_fresh` (base = the saved edit, steps
    and unused images dropped) and returns the summary for
    `resetHistory`. The single state is named "History cleared". Entry
    points: the tab's button, the Develop menu, keybind
    `clear_history` (unassigned by default, as in LrC). Enabled with
    more than one step or an unrecorded edit (`canClearHistory`).
  - The Snapshots area joins the tab in phase 4.
- Phase 4 done: `1.181.0`–`1.181.1`, owner "all checks ok", commits
  `29a1d017`, `b17fea78` (2026-12-12; `1.181.1`: a thin rule between
  Snapshots and History). As built:
  - `.tirdata`: `snapshots` (`id`, `name`, `time`, `adjustments` with
    images by reference in the shared `mask_bitmaps`) and
    `xmp_snapshots_digest`. `drop_unused_bitmaps` counts snapshot
    images, so Clear History (`edit_history::clear_history`, now apart
    from `start_fresh`) keeps them; `start_fresh` (copies) and
    `without_history` (what the frontend gets) drop snapshots.
  - Commands: `change_snapshots(path, change)` (`SnapshotChange`:
    create, rename, update, delete; writes the XMP while sync is on)
    and `load_snapshot_state`; both return/use the `HistorySummary`,
    which now lists snapshots (`load_metadata`'s `edit_history` too).
    `create_virtual_copy` takes an optional `snapshot_id`.
  - XMP: `rr:SnapshotsVersion` `1` and `rr:Snapshots` = base64 of zstd
    (level 3, not 19: written on every save) JSON `{ snapshots,
    maskBitmaps }`, local-only depth maps left out; removed when the
    photo has none. Reading merges only when the value's digest differs
    from `xmp_snapshots_digest` (so a snapshot deleted here does not
    return from an unchanged XMP); new ids are added, a same id takes
    the newer `time`; nothing is removed by a read.
  - UI (`HistoryPanel.tsx`): Snapshots above History; + names the new
    snapshot with the local date and time and opens its inline rename;
    click applies it as one step `Snapshot: name` (`applySnapshot`);
    right-click: Rename, Update with Current Settings, Create Virtual
    Copy (`createSnapshotCopy` in `usePhotoCommands`, first step
    "Created from snapshot "…" of …"), Delete. Snapshots are listed in
    creation order (Lightroom Classic sorts by name).
