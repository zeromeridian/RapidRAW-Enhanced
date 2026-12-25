import { open, save } from '@tauri-apps/plugin-dialog';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import { create } from 'zustand';
import { useEditorStore } from './useEditorStore';
import { useUIStore } from './useUIStore';
import { runShortcutAction } from '../hooks/useKeyboardShortcuts';
import type { LutEntry } from '../hooks/useLuts';
import * as api from '../utils/lutStudio/api';
import type {
  BaseStatus,
  DecomposeView,
  ImportedBase,
  Layer,
  LayerDefaults,
  MatchOutcome,
  Picked,
  Point,
  Project,
} from '../utils/lutStudio/api';
import * as model from '../utils/lutStudio/model';
import { BASE_ID, History, type Path, UNTITLED, allLayers, hasBase } from '../utils/lutStudio/model';
import type { CompareMode } from '../utils/lutStudio/renderer';
import { pickImportFiles } from '../utils/importSettings';
import { confirmWithAppModal } from '../utils/settingsBackup';
import { UI_STATE_LISTS, currentUiState, rememberUiState } from '../utils/uiState';

/**
 * LUT Studio's open project (Plan item 140, `docs/LUT_STUDIO_PLAN.md`): kept while the other modules are
 * shown, with its own undo history (`model.ts`'s `History`), apart from the photo history.
 */
interface LutStudioState {
  project: Project | null;
  /** The project as last opened or saved: `project` differs from it while there are unsaved changes. */
  savedProject: Project | null;
  /** The `.lutproj` it was opened from or saved to; null until saved. */
  path: string | null;
  /** Top-level keys of the file this version does not understand; kept on save. */
  unknownKeys: string[];
  /** The layer shown in the inspector, `BASE_ID` for the base cube. */
  selectedId: string | null;
  /** The preview photo chosen in the filmstrip (`shownPreviewPhoto`). */
  activePhoto: string | null;
  compareMode: CompareMode;
  /** The split line across the photo, 0–1 from the left. */
  split: number;
  /** Add Photos… or Add from Library…: the Library is shown to choose preview photos or reference stills
   *  (`LutStudioPickBar`). */
  photoPick: 'preview' | 'references' | null;
  /** Match References: the reference stills replace the filmstrip and the Match panel the inspector. */
  isMatching: boolean;
  /** The reference group chosen (`shownMatchGroup`). */
  matchGroup: string | null;
  /** A group made with + Group and not filled yet (a group exists only through its stills). */
  extraGroup: string | null;
  /** Lock tone: match colour only; black, white and contrast stay as they are. */
  lockTone: boolean;
  /** The running match, or how the last one ended (a stopped match leaves nothing). */
  match: 'running' | Exclude<MatchOutcome, { kind: 'stopped' }> | null;
  isExportDialogOpen: boolean;
  /** The LUT Export LUT suggests: the one this project was last exported as in this session, else the one
   *  Edit in LUT Studio opened it from. */
  exportedAs: ExportTarget | null;
  /** "Show where it applies": the preview shows the selected layer's tone range as a mask. */
  isShowingRange: boolean;
  /** The selected point of the selected points layer; may be past its end after an undo. */
  selectedPoint: number | null;
  /** Pick colour: clicking the photo adds a point, or picks point `replace` again. */
  picking: { replace: number | null } | null;
  /** Show area: the preview dims every colour the selected point leaves alone. */
  isShowingArea: boolean;
  /** The selected points layer's markers are drawn on the photo. */
  showMarkers: boolean;
  /** Readouts in words or numbers; the other form is in the tooltip. */
  readouts: ReadoutMode;
  /** Whether the base cube is there and unchanged; null without a base or before the first check. */
  baseStatus: BaseStatus | null;
  /** Turn into sliders: running, or its result waiting to be applied or kept. Any edit drops a result. */
  decomposition: DecomposeView | 'running' | null;
  canUndo: boolean;
  canRedo: boolean;
}

export const useLutStudioStore = create<LutStudioState>(() => ({
  project: null,
  savedProject: null,
  path: null,
  unknownKeys: [],
  selectedId: null,
  activePhoto: null,
  compareMode: 'split',
  split: 0.5,
  photoPick: null,
  isMatching: false,
  matchGroup: null,
  extraGroup: null,
  lockTone: false,
  match: null,
  isExportDialogOpen: false,
  exportedAs: null,
  isShowingRange: false,
  selectedPoint: null,
  picking: null,
  isShowingArea: false,
  showMarkers: true,
  readouts: 'words',
  baseStatus: null,
  decomposition: null,
  canUndo: false,
  canRedo: false,
}));

export type ReadoutMode = 'words' | 'numbers';

/** A LUT's name and group (`''` for none) in the LUT folder, as Export LUT writes it. */
export interface ExportTarget {
  name: string;
  group: string;
}

export function setLutReadouts(readouts: ReadoutMode) {
  useLutStudioStore.setState({ readouts });
  rememberUiState({ lutStudioReadouts: readouts });
}

const history = new History();

const PROJECT_FILTERS = [{ name: 'LUT Studio', extensions: ['lutproj'] }];
const CUBE_FILTERS = [{ name: 'Cube LUT', extensions: ['cube'] }];

export const isLutStudioDirty = (state: LutStudioState) => state.project !== state.savedProject;

const firstRow = (project: Project) => (hasBase(project) ? BASE_ID : (allLayers(project)[0]?.id ?? null));

/** Shows `project` as just opened or created: nothing to undo, nothing unsaved. */
function startProject(
  project: Project,
  path: string | null,
  unknownKeys: string[],
  exportedAs: ExportTarget | null = null,
) {
  history.clear();
  useLutStudioStore.setState({
    project,
    savedProject: project,
    path,
    unknownKeys,
    activePhoto: null,
    exportedAs,
    baseStatus: null,
    decomposition: null,
    canUndo: false,
    canRedo: false,
    matchGroup: null,
    extraGroup: null,
  });
  clearLutMatch();
  selectLutRow(firstRow(project));
}

/** Shows an edited, undone or redone project. A waiting Turn into sliders result is for the project as it
 *  was (applying it would undo the change), so it is dropped. */
function showChanged(project: Project) {
  const { decomposition } = useLutStudioStore.getState();
  useLutStudioStore.setState({
    project,
    decomposition: decomposition === 'running' ? decomposition : null,
    canUndo: history.canUndo,
    canRedo: history.canRedo,
  });
}

/**
 * One undo step: `change` returns the project itself when nothing changes. Changes with the same `coalesce`
 * key (one control) join one step until `sealLutHistory`, so a drag is one step.
 */
export function editLutProject(change: (project: Project) => Project, coalesce?: string) {
  const { project } = useLutStudioStore.getState();
  if (!project) return;
  const next = change(project);
  if (next === project) return;
  history.push(project, coalesce);
  showChanged(next);
}

/** Ends the current drag's undo step (pointer released, field left). */
export const sealLutHistory = () => history.seal();

export const editLutLayer = (id: string, change: (layer: Layer) => Layer, coalesce?: string) =>
  editLutProject((project) => model.editLayer(project, id, change), coalesce);

/** Sets one param of layer `id`; a drag of one control is one undo step. */
export const setLutParam = (defaults: LayerDefaults, id: string, path: Path, value: unknown) =>
  editLutProject((project) => model.setParam(project, defaults, id, path, value), `${id}:${path.join('.')}`);

/** The points of the selected layer when it is a points layer, else null. */
export const selectedLutPoints = (state: LutStudioState) => {
  const layer = state.project ? model.findLayer(state.project, state.selectedId) : null;
  return layer?.type === 'points' ? model.pointsOf(layer) : null;
};

/** The selected point's index while it exists (an undo can remove it), else null. */
export const shownLutPoint = (state: LutStudioState) => {
  const points = selectedLutPoints(state);
  return points && state.selectedPoint !== null && state.selectedPoint < points.length ? state.selectedPoint : null;
};

/**
 * Selects a row; "Show where it applies" and Show area end with the selection they were for. A points layer
 * starts on its first point, and in Pick colour while it has none.
 */
export function selectLutRow(id: string | null) {
  useLutStudioStore.setState({ selectedId: id, isShowingRange: false, isShowingArea: false });
  const points = selectedLutPoints(useLutStudioStore.getState());
  useLutStudioStore.setState({
    selectedPoint: points?.length ? 0 : null,
    picking: points?.length === 0 ? { replace: null } : null,
  });
}

export function addLutLayer(type: model.NewLayerType) {
  const { project } = useLutStudioStore.getState();
  if (!project) return;
  const added = model.addLayer(project, type);
  editLutProject(() => added.project);
  selectLutRow(added.id);
}

export function duplicateLutLayer(id: string) {
  const { project } = useLutStudioStore.getState();
  const copy = project && model.duplicateLayer(project, id);
  if (!copy) return;
  editLutProject(() => copy.project);
  selectLutRow(copy.id);
}

/** Deletes a layer (a Grade with its leftover) and selects the next row, else the previous one. */
export function deleteLutLayer(id: string) {
  const { project } = useLutStudioStore.getState();
  if (!project || !model.findLayer(project, id)) return;
  const removed = model.deleteLayer(project, id);
  editLutProject(() => removed.project);
  selectLutRow(removed.selected);
}

export const moveLutLayer = (id: string, by: number) => editLutProject((project) => model.moveLayer(project, id, by));

/** Drops a layer (with its leftover) at row `to` of the rows it does not take up. */
export const reorderLutLayer = (id: string, to: number) => editLutProject((project) => model.reorder(project, id, to));

/** Changes point `index` of the selected points layer; changes with the same `coalesce` key are one step. */
export function editLutPoint(index: number, change: (point: Point) => Point, coalesce?: string) {
  const { selectedId } = useLutStudioStore.getState();
  if (selectedId) editLutProject((project) => model.updatePoint(project, selectedId, index, change), coalesce);
}

/** Deletes point `index` of the selected points layer and selects the one now in its place. */
export function deleteLutPoint(index: number) {
  const state = useLutStudioStore.getState();
  const points = selectedLutPoints(state);
  if (!points || !state.selectedId) return;
  const layerId = state.selectedId;
  editLutProject((project) => model.deletePoint(project, layerId, index));
  const left = points.length - 1;
  useLutStudioStore.setState({ selectedPoint: left <= 0 ? null : Math.min(state.selectedPoint ?? 0, left - 1) });
}

/** Selects point `index`; one picked on another preview photo (or the test chart) shows that photo. */
export function selectLutPoint(index: number) {
  const state = useLutStudioStore.getState();
  const image = selectedLutPoints(state)?.[index]?.at?.image;
  const isShownElsewhere =
    image !== undefined && (image === TEST_CHART || state.project?.preview.images.includes(image));
  useLutStudioStore.setState({ selectedPoint: index, ...(isShownElsewhere ? { activePhoto: image } : {}) });
}

/** Pick colour (P): on to add points, off when it is on. */
export const toggleLutPicking = () =>
  useLutStudioStore.setState((state) => ({ picking: state.picking ? null : { replace: null } }));

/** Pick again: the next click picks point `index`'s colour again. */
export const pickLutPointAgain = (index: number) => useLutStudioStore.setState({ picking: { replace: index } });

export const stopLutPicking = () => useLutStudioStore.setState({ picking: null });

export const toggleLutArea = () => useLutStudioStore.setState((state) => ({ isShowingArea: !state.isShowingArea }));

export const toggleLutMarkers = () => useLutStudioStore.setState((state) => ({ showMarkers: !state.showMarkers }));

/**
 * A click in Pick colour at (x, y) (0–1) of the shown photo: `pixels` (its RGB values around the spot) go
 * through the layers before the selected one. Adds a point and stays in Pick colour, or picks point `replace`
 * again and ends it.
 */
export async function pickLutPoint(x: number, y: number, pixels: number[]) {
  const state = useLutStudioStore.getState();
  const { project, selectedId: layerId, picking } = state;
  if (!project || !layerId || !picking) return;
  let picked: Picked;
  try {
    picked = await api.pointPick(project, layerId, pixels);
  } catch (err) {
    toast.error(i18n.t('lutStudio.points.pickFailed', { error: String(err) }));
    return;
  }
  const at = { image: shownPreviewPhoto(useLutStudioStore.getState()), x, y };
  const { replace } = picking;
  if (replace !== null) {
    editLutProject((current) =>
      model.updatePoint(current, layerId, replace, (point) => ({ ...point, src: picked.rgb, at })),
    );
    useLutStudioStore.setState({ picking: null, selectedPoint: replace });
    return;
  }
  const current = useLutStudioStore.getState().project;
  if (!current) return;
  const added = model.addPoint(current, layerId, model.newPoint(picked.rgb, at));
  editLutProject(() => added.project);
  useLutStudioStore.setState({ selectedPoint: added.index });
}

export function undoLutProject() {
  const { project } = useLutStudioStore.getState();
  const previous = project && history.undo(project);
  if (previous) showChanged(previous);
}

export function redoLutProject() {
  const { project } = useLutStudioStore.getState();
  const next = project && history.redo(project);
  if (next) showChanged(next);
}

/** Checks whether the base cube is there and unchanged (when it changes, and when the window regains focus,
 *  as its file may have changed meanwhile). Only the latest check is shown. */
let baseCheck = 0;

export async function refreshLutBaseStatus() {
  const { project } = useLutStudioStore.getState();
  const check = ++baseCheck;
  if (!project || !hasBase(project)) {
    useLutStudioStore.setState({ baseStatus: null });
    return;
  }
  let status: BaseStatus;
  try {
    status = await api.baseStatus(project);
  } catch (err) {
    status = {
      state: 'error',
      message: String(err),
      size: null,
      title: null,
      embedded: project.base.embedded != null,
      found_sha256: null,
    };
  }
  if (check === baseCheck) useLutStudioStore.setState({ baseStatus: status });
}

/** The base cube is missing, changed or unreadable, so it can't be exported or turned into sliders. */
export const isLutBaseUnusable = (status: BaseStatus | null) =>
  status !== null && status.state !== 'ok' && status.state !== 'none';

/** Sets `imported` as the base (one undo step) and selects it; what reading the file warned about is shown. */
function applyBase(imported: ImportedBase) {
  editLutProject((project) => model.setBase(project, imported));
  selectLutRow(BASE_ID);
  if (imported.warnings.length > 0) {
    toast.warning(i18n.t('lutStudio.base.readWarnings', { warnings: imported.warnings.join('; ') }));
  }
}

async function readBase(path: string) {
  try {
    return await api.readBaseCube(path);
  } catch (err) {
    toast.error(i18n.t('lutStudio.base.readFailed', { error: String(err) }));
    return null;
  }
}

async function pickCube() {
  const chosen = await open({
    multiple: false,
    directory: false,
    filters: CUBE_FILTERS,
    title: i18n.t('lutStudio.base.choose'),
  });
  return typeof chosen === 'string' ? chosen : null;
}

/** Import or Replace: a cube chosen in a dialog becomes the base. A replaced base stays embedded if it was. */
export async function importLutBase() {
  const path = await pickCube();
  const imported = path && (await readBase(path));
  if (imported) applyBase(imported);
}

/** Locate…: links a missing base to its file again. A file with other contents is still used, with a warning,
 *  as the look changes. */
export async function locateLutBase() {
  const before = useLutStudioStore.getState().project?.base.sha256;
  const path = await pickCube();
  const imported = path && (await readBase(path));
  if (!imported) return;
  applyBase(imported);
  if (before && imported.base.sha256 !== before) {
    toast.warning(i18n.t('lutStudio.base.otherContents', { name: model.fileStem(imported.base.path ?? '') }));
  }
}

/** Use the changed file: accepts the base's file as it is now. */
export async function acceptChangedLutBase() {
  const path = useLutStudioStore.getState().project?.base.path;
  const imported = path && (await readBase(path));
  if (imported) applyBase(imported);
}

/** Removes the base; its pre layers join the front of the list, so they still apply first. */
export function removeLutBase() {
  const { project } = useLutStudioStore.getState();
  if (!project) return;
  const next = model.removeBase(project);
  editLutProject(() => next);
  selectLutRow(firstRow(next));
}

/** Saves the base's data inside the project, or links its file again. */
export const setLutBaseEmbedded = (embedded: boolean) =>
  editLutProject((project) => model.setEmbedded(project, embedded));

/** Turn into sliders, off the main thread; nothing changes until `applyLutDecomposition`. */
export async function decomposeLutBase() {
  const { project, decomposition } = useLutStudioStore.getState();
  if (!project || decomposition === 'running') return;
  useLutStudioStore.setState({ decomposition: 'running' });
  try {
    const view = await api.decomposeBase(project);
    // Any change meanwhile makes the result stale (applying it would undo that change), so it is dropped.
    if (useLutStudioStore.getState().project === project) {
      useLutStudioStore.setState({ decomposition: view });
      return;
    }
    toast.warning(i18n.t('lutStudio.decompose.dropped'));
  } catch (err) {
    toast.error(i18n.t('lutStudio.decompose.failed', { error: String(err) }));
  }
  useLutStudioStore.setState({ decomposition: null });
}

/** Replace with sliders: the base becomes the Grade and its leftover, in one undo step. */
export function applyLutDecomposition() {
  const { decomposition } = useLutStudioStore.getState();
  if (!decomposition || decomposition === 'running' || decomposition.kind !== 'fits') return;
  editLutProject(() => decomposition.project);
  selectLutRow(decomposition.grade_id);
}

/** Keep the cube: the result is dropped. */
export const keepLutBase = () => useLutStudioStore.setState({ decomposition: null });

// ---------------------------------------------------------------- reference matching

/** Develop's open photo and its edit, which may not be saved yet: preview photos render with it. */
export const activeLutEdit = (): api.ActiveEdit => {
  const editor = useEditorStore.getState();
  return { activePath: editor.selectedImage?.path ?? null, activeAdjustments: editor.adjustments };
};

/** The last groups worked out, so `lutMatchGroups` gives the same array while its inputs stay the same (a
 *  selector that returns a new array on every call re-renders without end). */
let groupsCache: { project: Project | null; extraGroup: string | null; groups: { name: string; count: number }[] } = {
  project: null,
  extraGroup: null,
  groups: [],
};

/** The reference groups, with a new one not filled yet. */
export const lutMatchGroups = ({ project, extraGroup }: LutStudioState) => {
  if (groupsCache.project !== project || groupsCache.extraGroup !== extraGroup) {
    groupsCache = { project, extraGroup, groups: project ? model.groupsOf(project, extraGroup ?? undefined) : [] };
  }
  return groupsCache.groups;
};

/** The group shown: the one chosen while it exists, else the first, else the default one. */
export const shownMatchGroup = (state: LutStudioState) => {
  const groups = lutMatchGroups(state);
  return state.matchGroup && groups.some((group) => group.name === state.matchGroup)
    ? state.matchGroup
    : (groups[0]?.name ?? model.DEFAULT_GROUP);
};

/** Counts matches, so the answer of one that was cancelled or replaced is ignored. */
let matchRun = 0;

/** Drops the last match's result, stopping it if it is still running. */
export function clearLutMatch() {
  if (useLutStudioStore.getState().match === 'running') void api.cancelMatch();
  matchRun++;
  useLutStudioStore.setState({ match: null });
}

/** Match References on or off; the point tools, tone range and area views end with it. */
export function toggleLutMatching() {
  const isMatching = !useLutStudioStore.getState().isMatching;
  if (!isMatching) clearLutMatch();
  useLutStudioStore.setState({ isMatching, picking: null, isShowingRange: false, isShowingArea: false });
}

export function pickLutMatchGroup(group: string) {
  if (group === shownMatchGroup(useLutStudioStore.getState())) return;
  clearLutMatch();
  useLutStudioStore.setState({ matchGroup: group });
}

/** + Group: a new, empty group, named "Look 2", "Look 3"…. */
export function newLutMatchGroup() {
  const { project } = useLutStudioStore.getState();
  if (!project) return;
  const name = model.newGroupName(project);
  clearLutMatch();
  useLutStudioStore.setState({ extraGroup: name, matchGroup: name });
}

export function renameLutMatchGroup(to: string) {
  const state = useLutStudioStore.getState();
  const from = shownMatchGroup(state);
  const name = to.trim();
  if (!name || name === from) return;
  if (state.extraGroup === from) useLutStudioStore.setState({ extraGroup: name });
  else editLutProject((project) => model.renameGroup(project, from, name));
  useLutStudioStore.setState({ matchGroup: name });
}

/** Adds stills to the shown group; a result for the group as it was is dropped. */
export function addLutReferences(paths: string[]) {
  const state = useLutStudioStore.getState();
  const group = shownMatchGroup(state);
  editLutProject((project) => model.addReferences(project, group, paths));
  if (state.extraGroup === group) useLutStudioStore.setState({ extraGroup: null });
  useLutStudioStore.setState({ matchGroup: group });
  clearLutMatch();
}

/** Add Files…: stills from anywhere on disk, in any format ThisIsRAW reads. */
export async function pickLutReferenceFiles() {
  const paths = await pickImportFiles(i18n.t('lutStudio.references.addFilesTitle'));
  if (paths) addLutReferences(paths);
}

export function removeLutReference(path: string) {
  const group = shownMatchGroup(useLutStudioStore.getState());
  editLutProject((project) => model.removeReference(project, group, path));
  clearLutMatch();
}

export const setLutLockTone = (lockTone: boolean) => useLutStudioStore.setState({ lockTone });

/** Matches the shown group, off the main thread; Cancel (`clearLutMatch`) stops it. */
export async function matchLutReferences() {
  const state = useLutStudioStore.getState();
  const { project, lockTone } = state;
  if (!project || state.match === 'running') return;
  const run = ++matchRun;
  useLutStudioStore.setState({ match: 'running' });
  try {
    const outcome = await api.matchReferences(project, shownMatchGroup(state), lockTone, activeLutEdit());
    if (run !== matchRun) return;
    useLutStudioStore.setState({ match: outcome.kind === 'stopped' ? null : outcome });
  } catch (err) {
    if (run !== matchRun) return;
    useLutStudioStore.setState({ match: null });
    toast.error(i18n.t('lutStudio.match.failed', { error: String(err) }));
  }
}

/** Discard and Add as Layer leave Match References: the reference stills and panel close (owner, 2026-12-24). */
export function closeLutMatching() {
  if (useLutStudioStore.getState().isMatching) toggleLutMatching();
}

/** Add as Layer: the suggestion becomes an ordinary Grade layer at the end, selected in the inspector. */
export function addLutMatchLayer() {
  const { project, match } = useLutStudioStore.getState();
  if (!project || match === null || match === 'running' || match.kind !== 'matched') return;
  const added = model.addSuggestion(project, match.group, match.params);
  editLutProject(() => added.project);
  selectLutRow(added.id);
  closeLutMatching();
}

/**
 * The project with `paths` added to its preview photos, skipping ones it has. Any Library photo can be one
 * (RAW files and virtual copies too, as ThisIsRAW renders them), so `model.ts`'s `addPhotos`, which keeps
 * the image types Huebend decodes, is not used.
 */
const withPreviewPhotos = (project: Project, paths: string[]): Project => {
  const images = [...new Set([...project.preview.images, ...paths])];
  return images.length === project.preview.images.length
    ? project
    : { ...project, preview: { ...project.preview, images } };
};

export const addPreviewPhotos = (paths: string[]) => editLutProject((project) => withPreviewPhotos(project, paths));

export const removePreviewPhoto = (path: string) =>
  editLutProject((project) => {
    const images = project.preview.images.filter((image) => image !== path);
    return images.length === project.preview.images.length
      ? project
      : { ...project, preview: { ...project.preview, images } };
  });

/** The test chart's key where a preview photo's path goes (`activePhoto`, a point's `at.image`). */
export const TEST_CHART = '';

/** The preview photo shown: the one chosen while the project still has it (or the test chart), else its
 *  first, else the test chart. */
export const shownPreviewPhoto = (state: LutStudioState) => {
  const images = state.project?.preview.images ?? [];
  const { activePhoto } = state;
  return activePhoto === TEST_CHART || (activePhoto !== null && images.includes(activePhoto))
    ? activePhoto
    : (images[0] ?? TEST_CHART);
};

/**
 * Opens LUT Studio as it was left, with a new empty project the first time. Switching modules adds no photos
 * (owner, 2026-12-15): only `addedPaths`, which the user chose to add (Add to LUT Studio, or the pick bar after
 * Add Photos… or Add from Library…), join the preview photos or the shown reference group.
 */
export async function enterLutStudio(addedPaths: string[] = []) {
  if (!useLutStudioStore.getState().project) {
    try {
      startProject(await api.newProject(UNTITLED), null, []);
    } catch (err) {
      toast.error(String(err));
      return;
    }
  }
  if (addedPaths.length > 0) {
    if (useLutStudioStore.getState().photoPick === 'references') addLutReferences(addedPaths);
    else addPreviewPhotos(addedPaths);
  }
  useLutStudioStore.setState({ photoPick: null, readouts: currentUiState('lutStudioReadouts') ?? 'words' });
  useUIStore.getState().setUI({ activeView: 'lutStudio' });
}

/** Add to LUT Studio (the photo menus in the Library and Develop): `paths` join the preview photos, also
 *  while an Add Photos… or Add from Library… pick is open, which it ends. */
export function addToLutStudio(paths: string[]) {
  useLutStudioStore.setState({ photoPick: null });
  void enterLutStudio(paths);
}

/** Shows the Library with `LutStudioPickBar`, which comes back through `enterLutStudio`. */
function pickFromLibrary(photoPick: 'preview' | 'references') {
  useLutStudioStore.setState({ photoPick });
  leaveLutStudio();
  // The Library's grid, also when a photo is open in Develop (which stays as the Library's active photo).
  runShortcutAction('show_library_grid');
}

/** Add Photos…: preview photos from anywhere in the Library. */
export const pickPreviewPhotos = () => pickFromLibrary('preview');

/** Add from Library…: reference stills for the shown group. */
export const pickLutReferencesFromLibrary = () => pickFromLibrary('references');

/** Leaves LUT Studio for the Library or Develop, as it was before; the project stays open. */
export const leaveLutStudio = () => useUIStore.getState().setUI({ activeView: 'library' });

/** Runs `discard` at once, or after the user agrees to lose the open project's unsaved changes. */
export function confirmDiscardLutProject(discard: () => void) {
  const state = useLutStudioStore.getState();
  if (!isLutStudioDirty(state)) {
    discard();
    return;
  }
  confirmWithAppModal({
    title: i18n.t('lutStudio.discard.title'),
    message: i18n.t('lutStudio.discard.message', { name: state.project?.name ?? '' }),
    confirmText: i18n.t('lutStudio.discard.confirm'),
    onConfirm: discard,
  });
}

/** LUT Studio's File → Open Recent: project paths, newest first. */
export const recentLutProjects = () => currentUiState('lutStudioRecent') ?? [];

const rememberRecent = (path: string, keep: boolean) => {
  const others = recentLutProjects().filter((recent) => recent !== path);
  const list = keep ? [path, ...others] : others;
  rememberUiState({ lutStudioRecent: list.slice(0, UI_STATE_LISTS.lutStudioRecent.max) });
};

/** New Project (File menu and the left panel's header): an empty untitled project. */
export function newLutProject() {
  confirmDiscardLutProject(async () => {
    try {
      startProject(await api.newProject(UNTITLED), null, []);
    } catch (err) {
      toast.error(String(err));
    }
  });
}

/** Opens `path`, or a project chosen in a dialog; one in Open Recent that fails to open leaves that list. */
export function openLutProject(path?: string) {
  confirmDiscardLutProject(async () => {
    const chosen =
      path ??
      (await open({ multiple: false, directory: false, filters: PROJECT_FILTERS, title: i18n.t('lutStudio.open') }));
    if (typeof chosen !== 'string') return;
    try {
      const opened = await api.openProject(chosen);
      startProject(opened.project, opened.path, opened.unknown_keys);
      rememberRecent(opened.path, true);
    } catch (err) {
      if (path) rememberRecent(path, false);
      toast.error(i18n.t('lutStudio.openFailed', { error: String(err) }));
    }
  });
}

/**
 * Edit in LUT Studio (Looks → LUTs): opens the project saved beside the cube when it has one, else a new
 * project with the cube as its base; either way Export LUT suggests replacing `lut`.
 */
export function editLutInStudio(lut: LutEntry) {
  confirmDiscardLutProject(async () => {
    const target: ExportTarget = { name: model.fileStem(lut.path), group: lut.group };
    try {
      const projectPath = await api.siblingProject(lut.path);
      if (projectPath) {
        const opened = await api.openProject(projectPath);
        startProject(opened.project, opened.path, opened.unknown_keys, target);
        rememberRecent(opened.path, true);
      } else {
        const [project, imported] = await Promise.all([api.newProject(UNTITLED), api.readBaseCube(lut.path)]);
        startProject(project, null, [], target);
        applyBase(imported);
      }
    } catch (err) {
      toast.error(i18n.t('lutStudio.editFailed', { name: target.name, error: String(err) }));
      return;
    }
    await enterLutStudio();
  });
}

/** Saves to the project's file, or asks where first (Save As, or a project never saved). */
export async function saveLutProject(saveAs = false) {
  const { project, path } = useLutStudioStore.getState();
  if (!project) return;
  const target =
    !saveAs && path
      ? path
      : await save({ defaultPath: `${project.name || UNTITLED}.lutproj`, filters: PROJECT_FILTERS });
  if (!target) return;
  try {
    const savedPath = await api.saveProject(project, target);
    // A change made while saving stays unsaved.
    useLutStudioStore.setState({ savedProject: project, path: savedPath });
    rememberRecent(savedPath, true);
  } catch (err) {
    toast.error(i18n.t('lutStudio.saveFailed', { error: String(err) }));
  }
}
