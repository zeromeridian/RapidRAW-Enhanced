import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import {
  CollapsibleSectionsState,
  DevelopSection,
  ImageFile,
  Invokes,
  LibraryViewMode,
  Panel,
  UiVisibility,
  CullingSuggestions,
} from '../components/ui/AppProperties';
import { pickCropGeometry } from '../utils/adjustments';
import type { LibraryRuleSet } from '../utils/libraryRules';
import { lightsOutCycle, normalizeLightsOutBorderWidth } from '../utils/lightsOut';
import {
  DEFAULT_MERGE_SETTINGS,
  MergeKind,
  MergePreview,
  MergeSettings,
  readLastMergeSettings,
  readMergeCreateStack,
} from '../utils/photoMerge';
import { useEditorStore } from './useEditorStore';
import { useSettingsStore } from './useSettingsStore';

/**
 * The smart album editor (Plan item 78): `smartAlbumId` edits that smart album; without it a new one is made in the
 * group `parentId`, starting from `rules` when given (Create Smart Album from the Library filter).
 */
export interface SmartAlbumEditorState {
  smartAlbumId: string | null;
  parentId: string | null;
  rules?: LibraryRuleSet;
}

/** Opening Crop records its values for Escape to restore; leaving Crop forgets them. */
const updateCropSession = (current: Panel | null, next: Panel | null) => {
  if (next === current) return;
  const { selectedImage, adjustments, setEditor } = useEditorStore.getState();
  if (next === Panel.Crop) {
    setEditor({
      cropSessionSnapshot: { path: selectedImage?.path ?? null, geometry: pickCropGeometry(adjustments) },
    });
  } else if (current === Panel.Crop) {
    setEditor({ cropSessionSnapshot: null });
  }
};

/** The tool bar's order, so a panel slides in from the side of its button. */
const RIGHT_PANEL_ORDER = [
  Panel.Metadata,
  Panel.Adjustments,
  Panel.Crop,
  Panel.LensGeometry,
  Panel.BlendPad,
  Panel.ZoneTint,
  Panel.Masks,
  Panel.Ai,
  Panel.Presets,
  Panel.History,
  Panel.Tagging,
  Panel.Export,
];

/** Right panel tabs whose content Develop's left panel holds when it exists (`hasDevelopLeftPanel`). */
export const LEFT_PANEL_TABS: ReadonlyArray<Panel> = [Panel.Presets, Panel.History];

/** `frameless` is full Lights Out without its border around the photo. */
export type LightsOutMode = 'off' | 'dim' | 'out' | 'frameless';

/** Right panels next to the Library grid. */
export type LibraryPanel = 'metadata' | 'tagging' | 'export';

/** Develop's right panels that the top bar switches to; every other Develop panel is an editing tool. */
export const DEVELOP_PANEL_BY_LIBRARY_PANEL: Record<LibraryPanel, Panel> = {
  metadata: Panel.Metadata,
  tagging: Panel.Tagging,
  export: Panel.Export,
};
const isEditingPanel = (panel: Panel) => !Object.values(DEVELOP_PANEL_BY_LIBRARY_PANEL).includes(panel);

/**
 * The Library right panel that is shown. Export is opened per task and covers the others; Metadata
 * or Tagging stays open, also across restarts, until hidden, and only next to the grid.
 */
export const getLibraryPanel = (
  ui: Pick<UIState, 'isLibraryExportPanelVisible' | 'uiVisibility'>,
  isLibraryGridShown: boolean,
): LibraryPanel | null => {
  if (ui.isLibraryExportPanelVisible) return 'export';
  if (!isLibraryGridShown) return null;
  if (ui.uiVisibility.libraryMetadata) return 'metadata';
  return ui.uiVisibility.libraryTagging ? 'tagging' : null;
};

/** The Settings pages (`SettingsPanel`'s `SETTINGS_PAGES`). */
export type SettingsPageId =
  'interface' | 'library' | 'editor' | 'tagging' | 'processing' | 'ai' | 'export' | 'storage' | 'shortcuts' | 'about';

/**
 * Whether `toggleLibraryPanel` may run: Export opens only with photos to export (a selection, or the open album's
 * photos: `getAlbumToExport`), and a shown panel can always close.
 */
export const canToggleLibraryPanel = (
  ui: Pick<UIState, 'isLibraryExportPanelVisible' | 'uiVisibility'>,
  panel: LibraryPanel,
  hasPhotosToExport: boolean,
) => panel !== 'export' || hasPhotosToExport || getLibraryPanel(ui, true) === 'export';

export interface ConfirmModalState {
  cancelText?: string;
  /** False for a choice that cannot be undone: Enter then does not confirm it. */
  confirmOnEnter?: boolean;
  confirmText?: string;
  confirmVariant?: string;
  isOpen: boolean;
  message?: string;
  onConfirm?(): void;
  title?: string;
}

/** Asks for a new library's name and place (`NewLibraryModal`). */
export interface NewLibraryRequest {
  title: string;
  description: string;
  confirmText: string;
  name?: string;
  onConfirm(name: string, location: string): void;
}

export interface CollageModalState {
  isOpen: boolean;
  sourceImages: Array<Pick<ImageFile, 'path'>>;
}

export interface MergeModalState {
  /** Stack the merged photo on top of its sources, as Lightroom Classic's Create Stack. */
  createStack: boolean;
  error: string | null;
  isOpen: boolean;
  isProcessing: boolean;
  isUpdatingPreview: boolean;
  kind: MergeKind;
  preview: MergePreview | null;
  /** The preview's long side in device pixels, measured from the dialog's preview area. */
  previewSize: number;
  progressMessage: string | null;
  settings: MergeSettings;
  sourcePaths: Array<string>;
}

const CLOSED_MERGE_MODAL_STATE: MergeModalState = {
  createStack: true,
  error: null,
  isOpen: false,
  isProcessing: false,
  isUpdatingPreview: false,
  kind: 'panorama',
  preview: null,
  previewSize: 0,
  progressMessage: null,
  settings: DEFAULT_MERGE_SETTINGS.panorama,
  sourcePaths: [],
};

export interface DenoiseModalState {
  isOpen: boolean;
  isProcessing: boolean;
  previewBase64: string | null;
  originalBase64?: string | null;
  error: string | null;
  targetPaths: string[];
  progressMessage: string | null;
  isRaw: boolean;
}

export interface NegativeConversionModalState {
  isOpen: boolean;
  targetPaths: Array<string>;
}

export interface CullingModalState {
  isOpen: boolean;
  suggestions: CullingSuggestions | null;
  progress: { current: number; total: number; stage: string } | null;
  error: string | null;
  pathsToCull: Array<string>;
}

export interface PresetBatchTarget {
  folderPaths: string[];
  imagePaths: string[];
  includeSubfolders: boolean;
}

export interface PresetBatchModalState {
  isOpen: boolean;
  target: PresetBatchTarget;
}

export interface LightroomImportModalState {
  isOpen: boolean;
  targetPaths: string[];
}

/** A stacking dialog (Auto-Stack by Capture Time, Stack by Name) and its photos in grid order. */
export interface StackModalState {
  isOpen: boolean;
  targetPaths: string[];
}

interface UIState {
  // View & Layout
  activeView: string;
  isFullScreen: boolean;
  isWindowFullScreen: boolean;
  isInstantTransition: boolean;
  isLayoutReady: boolean;
  /** The top bar's list of background tasks (Plan item 177). */
  isBackgroundActivityOpen: boolean;
  // Horizontal extent of the main pane in window pixels, published by the mounted BottomBar so the
  // title bar can align its controls with the pane; null when no BottomBar is shown.
  mainPaneBounds: { left: number; right: number } | null;
  uiVisibility: UiVisibility;
  isLibraryExportPanelVisible: boolean;
  /** The album the Library export panel exports (Export Album…); `null` exports the selection. */
  exportAlbumId: string | null;
  /** Set Up Publishing… from the album menu: the panel's Publish block opens on the Folder / SFTP choice. */
  publishSetupAlbumId: string | null;
  isSettingsOpen: boolean;
  /** The page Settings opens on next (About, Keyboard Shortcuts from the menu bar); cleared when read. */
  settingsPage: SettingsPageId | null;
  lightsOutMode: LightsOutMode;

  // Dimensions
  leftPanelWidth: number;
  developLeftPanelWidth: number;
  rightPanelWidth: number;
  bottomPanelHeight: number;
  compactEditorPanelHeightOverride: number | null;

  // Right Panel
  activeRightPanel: Panel | null;
  renderedRightPanel: Panel | null;
  // The editing tool (Adjustments, Crop, Masks, ...) last shown in Develop, reopened by the Develop switch.
  lastEditingPanel: Panel;
  /** The panel a tool row opened Looks from (Basic → Profile), for Looks' Back pill; cleared on leaving Looks. */
  looksReturnPanel: Panel | null;
  /**
   * Develop has its left panel with Looks, Snapshots and History (Plan item 49): not in compact portrait or on
   * Android, which keep `LEFT_PANEL_TABS` as right panel tabs. Set by the App from the window's shape.
   */
  hasDevelopLeftPanel: boolean;
  /** Counts per left panel section the requests to scroll to its selected item (Basic → Profile's name). */
  developSectionReveals: Partial<Record<DevelopSection, number>>;
  slideDirection: number;
  collapsibleSectionsState: CollapsibleSectionsState;

  // Modals & Dialogs
  isCreateFolderModalOpen: boolean;
  isRenameFolderModalOpen: boolean;
  isRenameFileModalOpen: boolean;
  renameTargetPaths: Array<string>;
  isImportModalOpen: boolean;
  isCopyPasteSettingsModalOpen: boolean;
  /** Metadata → Label Sets… (Plan item 155). */
  isLabelSetsModalOpen: boolean;
  /** Library → Map Labels… (Plan item 155). */
  isMapLabelsModalOpen: boolean;
  /** Library → Find Duplicates… (Plan item 151). */
  isFindDuplicatesModalOpen: boolean;
  /** Library → Clean Up Sidecars… (Plan item 180). */
  isSidecarCleanupModalOpen: boolean;
  importTargetFolder: string | null;
  importSourcePaths: Array<string>;
  folderActionTarget: string | null;

  // Album Modals
  isCreateAlbumModalOpen: boolean;
  isCreateAlbumGroupModalOpen: boolean;
  isRenameAlbumModalOpen: boolean;
  albumActionTarget: string | null;
  /** The open smart album editor, or null. */
  smartAlbumEditor: SmartAlbumEditorState | null;

  // Libraries (Plan item 171)
  newLibraryRequest: NewLibraryRequest | null;
  /** Why the library could not be opened at launch; `LibraryChooser` covers the app meanwhile. */
  libraryProblem: string | null;
  /** This launch asks which library to open, with `LibraryChooser` too. */
  isChoosingLibrary: boolean;

  // Complex Modal States
  confirmModalState: ConfirmModalState;
  mergeModalState: MergeModalState;
  /** A merge started with Shift runs (`mergeWithoutDialog`); Rust keeps one merge at a time. */
  isMergingWithoutDialog: boolean;
  negativeModalState: NegativeConversionModalState;
  denoiseModalState: DenoiseModalState;
  cullingModalState: CullingModalState;
  collageModalState: CollageModalState;
  presetBatchModalState: PresetBatchModalState;
  lightroomImportModalState: LightroomImportModalState;
  captureTimeStackModalState: StackModalState;
  stackByNameModalState: StackModalState;

  // Actions
  setUI: (updater: Partial<UIState> | ((state: UIState) => Partial<UIState>)) => void;
  setRightPanel: (panel: Panel | null) => void;
  // Shows a Library right panel in place of the one shown, or hides it when it is the one shown. Export shows the
  // album `exportAlbumId` (`getAlbumToExport`), or the selection when it is null.
  toggleLibraryPanel: (panel: LibraryPanel, exportAlbumId?: string | null) => void;
  // Shows or hides the metadata filter bar above the Library grid.
  toggleMetadataFilterBar: () => void;
  customEscapeHandler: (() => void) | null;
  setCustomEscapeHandler: (handler: (() => void) | null) => void;
  imageSelectHandler: ((path: string) => void) | null;
  setImageSelectHandler: (handler: ((path: string) => void) | null) => void;
  // Shows the keyword view of these stored tags; none leaves it
  keywordSelectHandler: ((tags: string[]) => void) | null;
  setKeywordSelectHandler: (handler: ((tags: string[]) => void) | null) => void;
  // Leaves an album or keyword view for the folder shown before it
  collectionLeaveHandler: (() => void) | null;
  setCollectionLeaveHandler: (handler: (() => void) | null) => void;
  // Shows the Duplicates view (Plan item 151)
  duplicatesSelectHandler: (() => void) | null;
  setDuplicatesSelectHandler: (handler: (() => void) | null) => void;
  // Open state of the Tagging panel sections that the user has toggled, by section id
  taggingSectionsOpen: Record<string, boolean>;
  toggleTaggingSection: (section: string, defaultOpen: boolean) => void;
  searchFocusRequest: number;
  requestSearchFocus: () => void;
  selectionClearRequest: number;
  requestSelectionClear: () => void;
  cycleLightsOut: (direction?: 1 | -1) => void;
}

/** Whether a modal dialog owns the keyboard. */
export const isModalOpen = (ui: UIState) =>
  ui.isCreateFolderModalOpen ||
  ui.isRenameFolderModalOpen ||
  ui.isRenameFileModalOpen ||
  ui.isImportModalOpen ||
  ui.isCopyPasteSettingsModalOpen ||
  ui.isLabelSetsModalOpen ||
  ui.isMapLabelsModalOpen ||
  ui.isFindDuplicatesModalOpen ||
  ui.isSidecarCleanupModalOpen ||
  ui.newLibraryRequest !== null ||
  ui.libraryProblem !== null ||
  ui.isChoosingLibrary ||
  ui.confirmModalState.isOpen ||
  ui.mergeModalState.isOpen ||
  ui.cullingModalState.isOpen ||
  ui.collageModalState.isOpen ||
  ui.lightroomImportModalState.isOpen ||
  ui.denoiseModalState.isOpen ||
  ui.negativeModalState.isOpen;

export const DEFAULT_LEFT_PANEL_WIDTH = 240;
export const DEFAULT_DEVELOP_LEFT_PANEL_WIDTH = 280;
export const DEFAULT_RIGHT_PANEL_WIDTH = 296;
export const DEFAULT_BOTTOM_PANEL_HEIGHT = 144;

export const useUIStore = create<UIState>((set, get) => ({
  activeView: 'library',
  isFullScreen: false,
  isWindowFullScreen: false,
  isInstantTransition: false,
  isLayoutReady: false,
  isBackgroundActivityOpen: false,
  mainPaneBounds: null,
  uiVisibility: {
    folderTree: true,
    filmstrip: true,
    bottomToolbar: true,
    quickFilter: false,
    editorExif: true,
    developLeftPanel: true,
    // Presets and History are the sections open the first time (owner decision 9).
    developPresets: true,
    developHistory: true,
  },
  isLibraryExportPanelVisible: false,
  exportAlbumId: null,
  publishSetupAlbumId: null,
  isSettingsOpen: false,
  settingsPage: null,
  lightsOutMode: 'off',

  leftPanelWidth: DEFAULT_LEFT_PANEL_WIDTH,
  developLeftPanelWidth: DEFAULT_DEVELOP_LEFT_PANEL_WIDTH,
  rightPanelWidth: DEFAULT_RIGHT_PANEL_WIDTH,
  bottomPanelHeight: DEFAULT_BOTTOM_PANEL_HEIGHT,
  compactEditorPanelHeightOverride: null,

  activeRightPanel: Panel.Adjustments,
  renderedRightPanel: Panel.Adjustments,
  lastEditingPanel: Panel.Adjustments,
  looksReturnPanel: null,
  hasDevelopLeftPanel: true,
  developSectionReveals: {},
  slideDirection: 1,
  collapsibleSectionsState: {
    light: true,
    curves: true,
    color: false,
    look: false,
    lightAtmosphere: false,
    blur: false,
    detail: false,
    finish: false,
  },

  isCreateFolderModalOpen: false,
  isRenameFolderModalOpen: false,
  isRenameFileModalOpen: false,
  renameTargetPaths: [],
  isImportModalOpen: false,
  isCopyPasteSettingsModalOpen: false,
  isLabelSetsModalOpen: false,
  isMapLabelsModalOpen: false,
  isFindDuplicatesModalOpen: false,
  isSidecarCleanupModalOpen: false,
  importTargetFolder: null,
  importSourcePaths: [],
  folderActionTarget: null,

  isCreateAlbumModalOpen: false,
  isCreateAlbumGroupModalOpen: false,
  isRenameAlbumModalOpen: false,
  albumActionTarget: null,
  smartAlbumEditor: null,

  newLibraryRequest: null,
  libraryProblem: null,
  isChoosingLibrary: false,

  confirmModalState: { isOpen: false },
  mergeModalState: CLOSED_MERGE_MODAL_STATE,
  isMergingWithoutDialog: false,
  negativeModalState: { isOpen: false, targetPaths: [] },
  denoiseModalState: {
    isOpen: false,
    isProcessing: false,
    previewBase64: null,
    error: null,
    targetPaths: [],
    progressMessage: null,
    isRaw: false,
  },
  cullingModalState: { isOpen: false, suggestions: null, progress: null, error: null, pathsToCull: [] },
  collageModalState: { isOpen: false, sourceImages: [] },
  presetBatchModalState: {
    isOpen: false,
    target: { folderPaths: [], imagePaths: [], includeSubfolders: false },
  },
  lightroomImportModalState: { isOpen: false, targetPaths: [] },
  captureTimeStackModalState: { isOpen: false, targetPaths: [] },
  stackByNameModalState: { isOpen: false, targetPaths: [] },

  setUI: (updater) => set((state) => (typeof updater === 'function' ? updater(state) : updater)),

  toggleLibraryPanel: (panel, exportAlbumId = null) =>
    set((state) => {
      const isShown = getLibraryPanel(state, true) === panel;
      if (panel === 'export') {
        return { isLibraryExportPanelVisible: !isShown, exportAlbumId: isShown ? null : exportAlbumId };
      }
      return {
        isLibraryExportPanelVisible: false,
        uiVisibility: {
          ...state.uiVisibility,
          libraryMetadata: panel === 'metadata' && !isShown,
          libraryTagging: panel === 'tagging' && !isShown,
        },
      };
    }),

  toggleMetadataFilterBar: () =>
    set((state) => ({
      uiVisibility: { ...state.uiVisibility, metadataFilterBar: !state.uiVisibility.metadataFilterBar },
    })),

  setRightPanel: (requestedPanel) => {
    // With the left panel, Looks and History are no right panel tabs: their sections open through
    // `toggleLooks` and `toggleDevelopSection`.
    const panelId =
      requestedPanel && LEFT_PANEL_TABS.includes(requestedPanel) && get().hasDevelopLeftPanel
        ? Panel.Adjustments
        : requestedPanel;
    const current = get().activeRightPanel;
    updateCropSession(current, panelId === current ? null : panelId);
    if (panelId !== Panel.Presets) set({ looksReturnPanel: null });
    if (panelId === current) {
      set({ activeRightPanel: null, looksReturnPanel: null });
    } else {
      const currentIndex = current ? RIGHT_PANEL_ORDER.indexOf(current) : -1;
      const newIndex = panelId ? RIGHT_PANEL_ORDER.indexOf(panelId) : -1;
      set({
        slideDirection: newIndex > currentIndex ? 1 : -1,
        activeRightPanel: panelId,
        renderedRightPanel: panelId,
        ...(panelId && isEditingPanel(panelId) && { lastEditingPanel: panelId }),
      });
    }
  },

  customEscapeHandler: null,
  setCustomEscapeHandler: (handler) => set({ customEscapeHandler: handler }),
  imageSelectHandler: null,
  setImageSelectHandler: (handler) => set({ imageSelectHandler: handler }),
  keywordSelectHandler: null,
  setKeywordSelectHandler: (handler) => set({ keywordSelectHandler: handler }),
  collectionLeaveHandler: null,
  setCollectionLeaveHandler: (handler) => set({ collectionLeaveHandler: handler }),
  duplicatesSelectHandler: null,
  setDuplicatesSelectHandler: (handler) => set({ duplicatesSelectHandler: handler }),
  taggingSectionsOpen: {},
  toggleTaggingSection: (section, defaultOpen) =>
    set((state) => ({
      taggingSectionsOpen: {
        ...state.taggingSectionsOpen,
        [section]: !(state.taggingSectionsOpen[section] ?? defaultOpen),
      },
    })),

  searchFocusRequest: 0,
  requestSearchFocus: () => set((state) => ({ searchFocusRequest: state.searchFocusRequest + 1 })),
  selectionClearRequest: 0,
  requestSelectionClear: () => set((state) => ({ selectionClearRequest: state.selectionClearRequest + 1 })),
  cycleLightsOut: (direction = 1) =>
    set((state) => {
      const hasBorder =
        !!useEditorStore.getState().selectedImage &&
        normalizeLightsOutBorderWidth(useSettingsStore.getState().appSettings?.lightsOutBorderWidth) > 0;
      const modes = lightsOutCycle(hasBorder);
      // A frameless step left without a border to drop continues from full Lights Out.
      const currentIndex = modes.indexOf(modes.includes(state.lightsOutMode) ? state.lightsOutMode : 'out');
      return { lightsOutMode: modes[(currentIndex + direction + modes.length) % modes.length] };
    }),
}));

/** Whether a merge without the dialog still runs, which a new merge would cancel; says so if it does. */
export const isMergeRunning = () => {
  const { isMergingWithoutDialog } = useUIStore.getState();
  if (isMergingWithoutDialog) toast.info(i18n.t('modals.merge.alreadyRunning'));
  return isMergingWithoutDialog;
};

/** Opens the Photo Merge dialog for these photos with the kind's last saved options. */
export const openMergeModal = (kind: MergeKind, sourcePaths: Array<string>) => {
  if (isMergeRunning()) return;
  const appSettings = useSettingsStore.getState().appSettings;
  useUIStore.getState().setUI({
    mergeModalState: {
      ...CLOSED_MERGE_MODAL_STATE,
      createStack: readMergeCreateStack(appSettings),
      isOpen: true,
      kind,
      settings: readLastMergeSettings(appSettings?.lastMergeSettings)[kind],
      sourcePaths,
    },
  });
};

/** Closes the Photo Merge dialog and drops the merge Rust keeps for its preview. */
export const closeMergeModal = () => {
  useUIStore.getState().setUI({ mergeModalState: CLOSED_MERGE_MODAL_STATE });
  invoke(Invokes.DiscardMerge).catch((err) => console.error('Failed to discard the merge:', err));
};
