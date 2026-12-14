import { open, save } from '@tauri-apps/plugin-dialog';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import { create } from 'zustand';
import { useUIStore } from './useUIStore';
import { runShortcutAction } from '../hooks/useKeyboardShortcuts';
import * as api from '../utils/lutStudio/api';
import type { Project } from '../utils/lutStudio/api';
import { BASE_ID, History, UNTITLED, allLayers, hasBase } from '../utils/lutStudio/model';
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
  canUndo: false,
  canRedo: false,
}));

const history = new History();

const PROJECT_FILTERS = [{ name: 'LUT Studio', extensions: ['lutproj'] }];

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
    canUndo: false,
    canRedo: false,
  });
}

/** One undo step: `change` returns the project itself when nothing changes. */
export function editLutProject(change: (project: Project) => Project) {
  const { project } = useLutStudioStore.getState();
  if (!project) return;
  const next = change(project);
  if (next === project) return;
  history.push(project);
  useLutStudioStore.setState({ project: next, canUndo: history.canUndo, canRedo: history.canRedo });
}

export function undoLutProject() {
  const { project } = useLutStudioStore.getState();
  const previous = project && history.undo(project);
  if (previous) useLutStudioStore.setState({ project: previous, canUndo: history.canUndo, canRedo: history.canRedo });
}

export function redoLutProject() {
  const { project } = useLutStudioStore.getState();
  const next = project && history.redo(project);
  if (next) useLutStudioStore.setState({ project: next, canUndo: history.canUndo, canRedo: history.canRedo });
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
  useLutStudioStore.setState({ isPickingPhotos: false });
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
