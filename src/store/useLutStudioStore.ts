import { open, save } from '@tauri-apps/plugin-dialog';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import { create } from 'zustand';
import { useUIStore } from './useUIStore';
import { runShortcutAction } from '../hooks/useKeyboardShortcuts';
import * as api from '../utils/lutStudio/api';
import type { BaseStatus, DecomposeView, ImportedBase, Layer, LayerDefaults, Project } from '../utils/lutStudio/api';
import * as model from '../utils/lutStudio/model';
import { BASE_ID, History, type Path, UNTITLED, allLayers, hasBase } from '../utils/lutStudio/model';
import type { CompareMode } from '../utils/lutStudio/renderer';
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
  /** Add Photos…: the Library is shown to choose photos (`LutStudioPickBar`). */
  isPickingPhotos: boolean;
  isExportDialogOpen: boolean;
  /** "Show where it applies": the preview shows the selected layer's tone range as a mask. */
  isShowingRange: boolean;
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
  isPickingPhotos: false,
  isExportDialogOpen: false,
  isShowingRange: false,
  readouts: 'words',
  baseStatus: null,
  decomposition: null,
  canUndo: false,
  canRedo: false,
}));

export type ReadoutMode = 'words' | 'numbers';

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
function startProject(project: Project, path: string | null, unknownKeys: string[]) {
  history.clear();
  useLutStudioStore.setState({
    project,
    savedProject: project,
    path,
    unknownKeys,
    selectedId: firstRow(project),
    activePhoto: null,
    isShowingRange: false,
    baseStatus: null,
    decomposition: null,
    canUndo: false,
    canRedo: false,
  });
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

/** Selects a row; "Show where it applies" ends with the selection it was for. */
export const selectLutRow = (id: string | null) =>
  useLutStudioStore.setState({ selectedId: id, isShowingRange: false });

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

/** The preview photo shown: the one chosen while the project still has it, else its first. */
export const shownPreviewPhoto = (state: LutStudioState) => {
  const images = state.project?.preview.images ?? [];
  return state.activePhoto && images.includes(state.activePhoto) ? state.activePhoto : (images[0] ?? null);
};

/**
 * Opens LUT Studio, with a new project the first time; the photos selected in the Library (or the photo open
 * in Develop) join its preview photos (decision 5).
 */
export async function enterLutStudio(selectedPaths: string[]) {
  if (!useLutStudioStore.getState().project) {
    try {
      startProject(await api.newProject(UNTITLED), null, []);
    } catch (err) {
      toast.error(String(err));
      return;
    }
  }
  if (selectedPaths.length > 0) addPreviewPhotos(selectedPaths);
  useLutStudioStore.setState({ isPickingPhotos: false, readouts: currentUiState('lutStudioReadouts') ?? 'words' });
  useUIStore.getState().setUI({ activeView: 'lutStudio' });
}

/** Add Photos…: the Library is shown with `LutStudioPickBar`, which comes back through `enterLutStudio`. */
export function pickPreviewPhotos() {
  useLutStudioStore.setState({ isPickingPhotos: true });
  leaveLutStudio();
  // The Library's grid, also when a photo is open in Develop (which stays as the Library's active photo).
  runShortcutAction('show_library_grid');
}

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
 * project with the cube as its base; `photos` join the preview photos.
 */
export function editLutInStudio(cubePath: string, photos: string[]) {
  confirmDiscardLutProject(async () => {
    try {
      const projectPath = await api.siblingProject(cubePath);
      if (projectPath) {
        const opened = await api.openProject(projectPath);
        startProject(opened.project, opened.path, opened.unknown_keys);
        rememberRecent(opened.path, true);
      } else {
        const [project, imported] = await Promise.all([api.newProject(UNTITLED), api.readBaseCube(cubePath)]);
        startProject(project, null, []);
        applyBase(imported);
      }
    } catch (err) {
      toast.error(i18n.t('lutStudio.editFailed', { name: model.fileStem(cubePath), error: String(err) }));
      return;
    }
    await enterLutStudio(photos);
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
