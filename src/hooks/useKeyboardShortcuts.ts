import { useCallback, useEffect, useRef } from 'react';
import { toast } from 'react-toastify';
import {
  ImageFile,
  Panel,
  ExifOverlay,
  LibraryDisplayMode,
  LooksKind,
  stepBrushSize,
} from '../components/ui/AppProperties';
import { toggleLooks } from '../components/panel/right/LooksHeader';
import { toggleDevelopSection } from '../utils/developLeftPanel';
import { brushKindForPanel, updateBrushSettings } from '../utils/brushSettings';
import i18n from 'i18next';
import {
  KEYBIND_DEFINITIONS,
  type KeybindModules,
  LUT_STUDIO_SHARED_ACTIONS,
  getEffectiveCombo,
  isTextEntryTarget,
  keybindModules,
  normalizeCombo,
} from '../utils/keyboardUtils';
import { EditorState, canClearHistory, canUndoEdit, getZoomPixelSize, useEditorStore } from '../store/useEditorStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { canToggleLibraryPanel, isModalOpen, useUIStore } from '../store/useUIStore';
import { useProcessStore } from '../store/useProcessStore';
import {
  deleteLutLayer,
  enterLutStudio,
  leaveLutStudio,
  redoLutProject,
  selectedLutPoints,
  shownLutPoint,
  toggleLutArea,
  toggleLutMarkers,
  toggleLutPicking,
  undoLutProject,
  useLutStudioStore,
} from '../store/useLutStudioStore';
import { findLayer } from '../utils/lutStudio/model';
import { applyCrop, cancelCrop, clearHistory, toggleAutoSync, useEditorActions } from './useEditorActions';
import {
  canRefinePhotos,
  getActionPaths,
  getStackTargetPath,
  moveImagesToStackTop,
  stackImages,
  toggleStacksOfPaths,
  useLibraryActions,
} from './useLibraryActions';
import type { PathCommand, PhotoCommand } from './usePhotoCommands';
import type { MenuCommand } from '../utils/menuBar';
import { canMoveImagesToTopOfStacks, findToggleTargetStack } from '../utils/imageStacks';
import { getAlbumToExport } from '../utils/albums';
import { cycleCompareKey, toggleCompareMode, toggleShowOriginal } from '../utils/compare';
import { ImageFlag } from '../utils/imageFlags';
import { KEYWORD_SET_SIZE, getActiveKeywordSet, getKeywordSets } from '../utils/keywords';

/** While Speed Edit is on, Q and E step to the previous and next photo. */
const SPEED_EDIT_IMAGE_DIRECTIONS: Record<string, number> = { KeyQ: -1, KeyE: 1 };

/** P and the Tools menu's look entries: the left panel's sections, or the Looks tab in the compact layout (Plan item 49). */
const looksToggle = (kind: LooksKind) => ({
  shouldFire: () => !!useEditorStore.getState().selectedImage,
  execute: (e: KeyboardEvent) => {
    e.preventDefault();
    toggleLooks(kind);
  },
});

/** What a shortcut action gets when the menu bar runs it: no key, no Caps Lock auto-advance. */
const MENU_EVENT = {
  preventDefault: () => {},
  repeat: false,
  getModifierState: () => false,
} as unknown as KeyboardEvent;
/** A native menu accelerator can follow the key press the page already handled; this long, it is the same press. */
const SAME_PRESS_MS = 300;

let shortcutRunner: { canRun(action: string): boolean; run(action: string): void } | null = null;

/** A menu bar command as a key runs it (`useMenuBar`'s `commands`). */
export interface MenuCommandHandler {
  canRun(): boolean;
  /** Shown as a check mark (an on/off entry). */
  isChecked?(): boolean;
  run(): void;
  /** What the entry or its key does with Shift held, where that differs. */
  runWithShift?(): void;
}
let menuCommandSource: (() => Partial<Record<MenuCommand, MenuCommandHandler>>) | null = null;
/** Lets keys bound to a menu bar command (`KeybindDefinition.command`) run it; set by `useMenuBar`. */
export const setMenuCommandSource = (source: typeof menuCommandSource) => {
  menuCommandSource = source;
};
const getMenuCommand = (command: MenuCommand) => menuCommandSource?.()[command];

/** What the Culling view's keys act on while it is open (Plan item 124): removing a frame and undoing that. */
export interface CullingCommands {
  canRemove(): boolean;
  remove(): void;
  canUndo(): boolean;
  undo(): void;
}
let cullingCommands: CullingCommands | null = null;
/** Set by `CullingView` while it is open, cleared when it closes. */
export const setCullingCommands = (commands: CullingCommands | null) => {
  cullingCommands = commands;
};
let lastKeyAction: { action: string; time: number } | null = null;
let lastKeyDownTime = 0;

/**
 * Whether a key was just pressed into a text field: a native menu accelerator fired by typing, which
 * the field keeps, as the keydown handler does, rather than a click on the menu.
 */
export const isTypingKeyPress = () =>
  isTextEntryTarget(document.activeElement) && performance.now() - lastKeyDownTime < SAME_PRESS_MS;

/** Whether a keybind action applies right now (the menu bar greys out the others, Plan item 69). */
export const canRunShortcutAction = (action: string) => shortcutRunner?.canRun(action) ?? false;
/** Runs a keybind action as if its key were pressed, unless that key press has just run it. */
export const runShortcutAction = (action: string) => {
  if (lastKeyAction?.action === action && performance.now() - lastKeyAction.time < SAME_PRESS_MS) return;
  shortcutRunner?.run(action);
};

/** The current zoom, 1 = 100 % (one rendered pixel per screen pixel). */
const currentZoomPercent = (s: { editor: EditorState }): number => {
  const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
  const zoomWidth = getZoomPixelSize(s.editor).width;
  return zoomWidth > 0 && s.editor.displaySize?.width > 0 ? (s.editor.displaySize.width * dpr) / zoomWidth : 1.0;
};

/**
 * The mask and AI-edit selections Escape and Delete act on: only while their panel is open, so a
 * mask still selected from an earlier visit to the Masks panel is never deleted from another panel
 * (upstream `0b24a152`).
 */
const keyboardSelection = (s: { editor: EditorState; ui: { activeRightPanel: Panel | null } }) => {
  const isMasking = s.ui.activeRightPanel === Panel.Masks;
  const isAiEditing = s.ui.activeRightPanel === Panel.Ai;
  return {
    maskContainerId: isMasking ? s.editor.activeMaskContainerId : null,
    maskId: isMasking ? s.editor.activeMaskId : null,
    aiPatchContainerId: isAiEditing ? s.editor.activeAiPatchContainerId : null,
    aiSubMaskId: isAiEditing ? s.editor.activeAiSubMaskId : null,
  };
};

interface KeyboardShortcutsProps {
  sortedImageList: Array<ImageFile>;
  handleBackToLibrary(): void;
  handleClearSelection(): void;
  handleDeleteSelected(): void;
  handleImageSelect(path: string): void;
  /** Opens the Import dialog (after picking the photos). */
  handleImportClick(): Promise<void>;
  handlePasteFiles(str: string): void;
  handleRenameFiles(paths: string[]): void;
  handleToggleFullScreen(): void;
  handleZoomChange(zoomValue: number, fitToWindow?: boolean): void;
  /** The right-click menus' photo commands, for the keys that run one on the selection. */
  photoCommands: Record<PhotoCommand, PathCommand>;
}

export const useKeyboardShortcuts = ({
  sortedImageList,
  handleBackToLibrary,
  handleClearSelection,
  handleDeleteSelected,
  handleImageSelect,
  handleImportClick,
  handlePasteFiles,
  handleRenameFiles,
  handleToggleFullScreen,
  handleZoomChange,
  photoCommands,
}: KeyboardShortcutsProps) => {
  const { handleRotate, handleCopyAdjustments, handlePasteAdjustments, handleResetEdit, setAdjustments } =
    useEditorActions();
  const { handleRate, handleSetColorLabel, handleSetFlag, handleRefinePhotos, handleToggleKeyword } =
    useLibraryActions();

  const sortedListRef = useRef(sortedImageList);
  useEffect(() => {
    sortedListRef.current = sortedImageList;
  }, [sortedImageList]);

  const handleCopyImagePaths = useCallback(async (paths: Array<string>) => {
    const physicalPaths = [...new Set(paths.map((path) => path.split('?vc=')[0]))];
    if (physicalPaths.length === 0) {
      return;
    }
    try {
      await navigator.clipboard.writeText(physicalPaths.join('\n'));
    } catch (err) {
      console.error('Failed to copy image path to clipboard', err);
      toast.error(`Failed to copy path: ${err}`);
    }
  }, []);

  useEffect(() => {
    const getStoreState = () => ({
      editor: useEditorStore.getState(),
      library: useLibraryStore.getState(),
      ui: useUIStore.getState(),
      settings: useSettingsStore.getState(),
      process: useProcessStore.getState(),
    });

    // One combo map per module, so LUT Studio's keys can share combos with keys of the Library and Develop.
    const comboMaps: Record<KeybindModules, Map<string, string>> = {
      lutStudio: new Map(),
      libraryAndDevelop: new Map(),
    };
    const keybinds = useSettingsStore.getState().appSettings?.keybinds;

    for (const def of KEYBIND_DEFINITIONS) {
      const effective = getEffectiveCombo(def, keybinds);
      if (effective.length > 0) {
        for (const module of keybindModules(def)) comboMaps[module].set(effective.join('+'), def.action);
      }
    }

    // Steps through the visible photos the way Develop navigation does, wrapping at the ends.
    const selectAdjacentImage = (s: ReturnType<typeof getStoreState>, direction: number) => {
      const list = sortedListRef.current;
      const currentIndex = list.findIndex((img) => img.path === s.editor.selectedImage!.path);
      if (currentIndex === -1) return;
      handleImageSelect(list[(currentIndex + direction + list.length) % list.length].path);
    };

    const activeBrushKind = (s: ReturnType<typeof getStoreState>) =>
      brushKindForPanel(s.ui.activeRightPanel, s.editor.isRelightBrushActive);

    const isBrushPanelActive = (s: ReturnType<typeof getStoreState>) =>
      !!s.editor.selectedImage && activeBrushKind(s) !== null;

    const stepActiveBrushSize = (s: ReturnType<typeof getStoreState>, direction: 1 | -1) => {
      const kind = activeBrushKind(s);
      if (kind)
        updateBrushSettings(kind, (settings) => ({ ...settings, size: stepBrushSize(settings.size, direction) }));
    };

    const advanceToNextImage = (state: ReturnType<typeof getStoreState>) => {
      const currentPath = state.editor.selectedImage?.path || state.library.libraryActivePath;
      if (!currentPath) return;

      const currentIndex = sortedListRef.current.findIndex((image) => image.path === currentPath);
      if (currentIndex < 0) return;

      const nextImage = sortedListRef.current[currentIndex + 1];
      if (!nextImage) return;

      if (state.editor.selectedImage) {
        state.library.setLibrary({
          libraryActivePath: nextImage.path,
          multiSelectedPaths: [nextImage.path],
        });
        handleImageSelect(nextImage.path);
      } else {
        state.library.setLibrary({
          libraryActivePath: nextImage.path,
          multiSelectedPaths: [nextImage.path],
        });
      }
    };

    const selectNextKeywordSet = () => {
      const { appSettings, handleSettingsChange } = useSettingsStore.getState();
      const sets = getKeywordSets(appSettings);
      const activeIndex = sets.findIndex((set) => set.id === getActiveKeywordSet(appSettings)?.id);
      const next = sets[(activeIndex + 1) % sets.length];
      if (!appSettings || !next) return;
      void handleSettingsChange({ ...appSettings, activeKeywordSet: next.id });
      toast.info(i18n.t('editor.tagging.keywordSetSelected', { name: next.name }));
    };

    const executeCullingShortcut = (
      event: KeyboardEvent,
      state: ReturnType<typeof getStoreState>,
      action: () => void,
    ) => {
      event.preventDefault();
      const shouldAutoAdvance = event.getModifierState('CapsLock');
      if (shouldAutoAdvance && event.repeat) return;

      action();
      if (shouldAutoAdvance) advanceToNextImage(state);
    };

    const getImagePathsForCopy = (s: ReturnType<typeof getStoreState>): Array<string> => {
      if (s.editor.selectedImage) {
        return [s.editor.selectedImage.path];
      }
      const { libraryActivePath, multiSelectedPaths } = s.library;
      if (multiSelectedPaths.length > 0) {
        const listOrder = new Map(sortedListRef.current.map((image: ImageFile, index: number) => [image.path, index]));
        return [...multiSelectedPaths].sort(
          (a: string, b: string) =>
            (listOrder.get(a) ?? Number.MAX_SAFE_INTEGER) - (listOrder.get(b) ?? Number.MAX_SAFE_INTEGER),
        );
      }
      return libraryActivePath ? [libraryActivePath] : [];
    };

    const actions: Record<string, any> = {
      open_image: {
        shouldFire: (s: any) => !s.editor.selectedImage && s.library.libraryActivePath !== null,
        execute: (e: any, s: any) => {
          e.preventDefault();
          handleImageSelect(s.library.libraryActivePath!);
        },
      },
      open_lut_studio: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => s.ui.activeView !== 'lutStudio',
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          void enterLutStudio();
        },
      },
      show_library_grid: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          if (s.settings.appSettings?.libraryDisplayMode !== LibraryDisplayMode.Grid) {
            s.settings.handleSettingsChange({
              ...s.settings.appSettings,
              libraryDisplayMode: LibraryDisplayMode.Grid,
            });
          }
          if (s.editor.selectedImage) {
            handleBackToLibrary();
          }
        },
      },
      copy_adjustments: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleCopyAdjustments();
        },
      },
      paste_adjustments: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handlePasteAdjustments();
        },
      },
      toggle_auto_sync: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          toggleAutoSync();
        },
      },
      reset_adjustments: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          handleResetEdit();
        },
      },
      clear_history: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => canClearHistory(s.editor),
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          clearHistory();
        },
      },
      copy_image_path: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => getImagePathsForCopy(s).length > 0,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          handleCopyImagePaths(getImagePathsForCopy(s));
        },
      },
      copy_files: {
        shouldFire: (s: any) => s.library.multiSelectedPaths.length > 0,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.process.setProcess({ copiedFilePaths: s.library.multiSelectedPaths });
        },
      },
      paste_files: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handlePasteFiles('copy');
        },
      },
      import_photos: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          void handleImportClick();
        },
      },
      select_all: {
        shouldFire: () => sortedListRef.current.length > 0,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.library.setLibrary({ multiSelectedPaths: sortedListRef.current.map((f: ImageFile) => f.path) });
          if (!s.editor.selectedImage) {
            s.library.setLibrary({ libraryActivePath: sortedListRef.current[sortedListRef.current.length - 1].path });
          }
        },
      },
      deselect_all: {
        shouldFire: (s: ReturnType<typeof getStoreState>) =>
          s.library.multiSelectedPaths.length > 0 || s.library.selectedFolderPaths.length > 0,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          s.ui.requestSelectionClear();
          handleClearSelection();
        },
      },
      stack_selected: {
        shouldFire: () => getActionPaths().length >= 2,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          const paths = getActionPaths();
          const coverPath = getStackTargetPath(paths);
          if (coverPath) stackImages(paths, coverPath);
        },
      },
      toggle_stack: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => {
          const paths = getActionPaths();
          return !!findToggleTargetStack(s.settings.appSettings?.imageStacks || [], paths, getStackTargetPath(paths));
        },
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          toggleStacksOfPaths(getActionPaths());
        },
      },
      move_to_top_of_stack: {
        shouldFire: (s: ReturnType<typeof getStoreState>) =>
          canMoveImagesToTopOfStacks(s.settings.appSettings?.imageStacks || [], getActionPaths()),
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          moveImagesToStackTop(getActionPaths());
        },
      },
      delete_selected: {
        shouldFire: (s: any) => !s.editor.activeMaskContainerId && !s.editor.activeAiPatchContainerId,
        execute: (e: any) => {
          e.preventDefault();
          handleDeleteSelected();
        },
      },
      cull_remove: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !s.editor.selectedImage && !!cullingCommands?.canRemove(),
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          if (!e.repeat) cullingCommands?.remove();
        },
      },
      rename_photos: {
        shouldFire: () => getActionPaths().length > 0,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          handleRenameFiles(getActionPaths());
        },
      },
      refine_photos: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !s.editor.selectedImage && canRefinePhotos(),
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          handleRefinePhotos();
        },
      },
      new_album: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          s.ui.setUI({ albumActionTarget: null, isCreateAlbumModalOpen: true });
        },
      },
      toggle_target_album: {
        shouldFire: () => photoCommands.toggleTargetAlbum.canRun(getActionPaths()),
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          photoCommands.toggleTargetAlbum.run(getActionPaths());
        },
      },
      preview_prev: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          selectAdjacentImage(s, -1);
        },
      },
      preview_next: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          selectAdjacentImage(s, 1);
        },
      },
      zoom_in_step: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          handleZoomChange(Math.min(currentZoomPercent(s) + 0.1, 2.0));
        },
      },
      zoom_out_step: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          handleZoomChange(Math.max(currentZoomPercent(s) - 0.1, 0.1));
        },
      },
      cycle_zoom: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
          const { baseRenderSize } = s.editor;
          const originalSize = getZoomPixelSize(s.editor);
          const currentPercent = Math.round(currentZoomPercent(s) * 100);
          let fitPercent = 100;

          if (originalSize?.width > 0 && baseRenderSize?.width > 0) {
            const originalAspect = originalSize.width / originalSize.height;
            const baseAspect = baseRenderSize.width / baseRenderSize.height;
            fitPercent =
              originalAspect > baseAspect
                ? Math.round(((baseRenderSize.width * dpr) / originalSize.width) * 100)
                : Math.round(((baseRenderSize.height * dpr) / originalSize.height) * 100);
          }

          const doubleFitPercent = fitPercent * 2;
          if (Math.abs(currentPercent - fitPercent) < 5) {
            handleZoomChange(doubleFitPercent < 100 ? doubleFitPercent / 100 : 1.0);
          } else if (Math.abs(currentPercent - doubleFitPercent) < 5 && doubleFitPercent < 100) {
            handleZoomChange(1.0);
          } else {
            handleZoomChange(0, true);
          }
        },
      },
      zoom_in: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          handleZoomChange(Math.min(currentZoomPercent(s) * 1.2, 2.0));
        },
      },
      zoom_out: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          handleZoomChange(Math.max(currentZoomPercent(s) / 1.2, 0.1));
        },
      },
      zoom_fit: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any) => {
          e.preventDefault();
          handleZoomChange(0, true);
        },
      },
      zoom_100: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any) => {
          e.preventDefault();
          handleZoomChange(1.0);
        },
      },
      rotate_left: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any) => {
          e.preventDefault();
          handleRotate(-90);
        },
      },
      rotate_right: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any) => {
          e.preventDefault();
          handleRotate(90);
        },
      },
      // In Develop it undoes an edit; in the Library's Culling view, the last removed frame.
      undo: {
        shouldFire: (s: any) => (s.editor.selectedImage ? canUndoEdit(s.editor) : !!cullingCommands?.canUndo()),
        execute: (e: any, s: any) => {
          e.preventDefault();
          if (s.editor.selectedImage) s.editor.undo();
          else cullingCommands?.undo();
        },
      },
      redo: {
        shouldFire: (s: any) => !!s.editor.selectedImage && s.editor.historyIndex < s.editor.history.length - 1,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.editor.redo();
        },
      },
      toggle_fullscreen: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any) => {
          e.preventDefault();
          handleToggleFullScreen();
        },
      },
      cycle_lights_out: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          s.ui.cycleLightsOut(1);
        },
      },
      cycle_lights_out_reverse: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          s.ui.cycleLightsOut(-1);
        },
      },
      show_original: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          toggleShowOriginal();
        },
      },
      toggle_compare: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          cycleCompareKey();
        },
      },
      compare_split_vertical: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          toggleCompareMode('vertical');
        },
      },
      compare_split_horizontal: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          toggleCompareMode('horizontal');
        },
      },
      // In the Library it opens the active photo in Develop, as Lightroom Classic's D does.
      toggle_adjustments: {
        shouldFire: (s: ReturnType<typeof getStoreState>) =>
          !!s.editor.selectedImage || s.library.libraryActivePath !== null,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          if (s.editor.selectedImage) {
            s.ui.setRightPanel(Panel.Adjustments);
            return;
          }
          handleImageSelect(s.library.libraryActivePath!);
          // Opens the panel, never closes it (`setRightPanel` toggles).
          if (s.ui.activeRightPanel !== Panel.Adjustments) s.ui.setRightPanel(Panel.Adjustments);
        },
      },
      toggle_crop_panel: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setRightPanel(Panel.Crop);
        },
      },
      toggle_masks: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setRightPanel(Panel.Masks);
        },
      },
      toggle_mask_overlay: {
        // Also Relight's Remove Brush overlay while that brush is on (Plan item 169).
        shouldFire: (s: any) =>
          !!s.editor.selectedImage &&
          (!!s.editor.activeMaskContainerId || !!s.editor.activeAiPatchContainerId || s.editor.isRelightBrushActive),
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.editor.setEditor({ maskOverlayVisible: !s.editor.maskOverlayVisible });
        },
      },
      toggle_ai: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setRightPanel(Panel.Ai);
        },
      },
      toggle_presets: looksToggle('presets'),
      toggle_profiles: looksToggle('profiles'),
      toggle_luts: looksToggle('luts'),
      toggle_history: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          // The left panel's History section, or the History tab in the compact layout (Plan item 49).
          if (s.ui.hasDevelopLeftPanel) toggleDevelopSection('history');
          else s.ui.setRightPanel(Panel.History);
        },
      },
      // Metadata and Export also work in the Library, as the top bar's Info and Export switches (owner 2026-11-27).
      toggle_metadata: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          if (s.editor.selectedImage) s.ui.setRightPanel(Panel.Metadata);
          else s.ui.toggleLibraryPanel('metadata');
        },
      },
      toggle_analytics: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.editor.setEditor({ isWaveformVisible: !s.editor.isWaveformVisible });
        },
      },
      toggle_export: {
        shouldFire: (s: ReturnType<typeof getStoreState>) =>
          !!s.editor.selectedImage ||
          canToggleLibraryPanel(
            s.ui,
            'export',
            s.library.multiSelectedPaths.length > 0 || getAlbumToExport(s.library) !== null,
          ),
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          if (s.editor.selectedImage) s.ui.setRightPanel(Panel.Export);
          else s.ui.toggleLibraryPanel('export', getAlbumToExport(s.library));
        },
      },
      toggle_library_exif: {
        shouldFire: (s: any) => !s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          const current = s.settings.appSettings?.exifOverlay || ExifOverlay.Off;
          const nextState = {
            [ExifOverlay.Off]: ExifOverlay.Hover,
            [ExifOverlay.Hover]: ExifOverlay.Always,
            [ExifOverlay.Always]: ExifOverlay.Off,
          }[current as ExifOverlay];
          s.settings.handleSettingsChange({ ...s.settings.appSettings, exifOverlay: nextState });
        },
      },
      open_settings: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setUI({ isSettingsOpen: true });
        },
      },
      focus_search: {
        shouldFire: (s: any) => !s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.requestSearchFocus();
        },
      },
      toggle_metadata_filter: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !s.editor.selectedImage,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          s.ui.toggleMetadataFilterBar();
        },
      },
      toggle_crop: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          if (s.ui.activeRightPanel === Panel.Crop) {
            s.editor.setEditor({ isStraightenActive: !s.editor.isStraightenActive });
          } else {
            s.ui.setRightPanel(Panel.Crop);
            s.editor.setEditor({ isStraightenActive: true });
          }
        },
      },
      auto_straighten: {
        shouldFire: () => photoCommands.autoStraighten.canRun(getActionPaths()),
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          photoCommands.autoStraighten.run(getActionPaths());
        },
      },
      rate_0: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleRate(0)),
      },
      rate_1: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleRate(1)),
      },
      rate_2: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleRate(2)),
      },
      rate_3: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleRate(3)),
      },
      rate_4: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleRate(4)),
      },
      rate_5: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleRate(5)),
      },
      color_label_none: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetColorLabel(null)),
      },
      color_label_red: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetColorLabel('red')),
      },
      color_label_yellow: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetColorLabel('yellow')),
      },
      color_label_green: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetColorLabel('green')),
      },
      color_label_blue: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetColorLabel('blue')),
      },
      color_label_purple: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetColorLabel('purple')),
      },
      flag_rejected: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetFlag(ImageFlag.Rejected)),
      },
      flag_selected: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetFlag(ImageFlag.Selected)),
      },
      flag_deferred: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetFlag(ImageFlag.Deferred)),
      },
      flag_unflagged: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          executeCullingShortcut(e, s, () => handleSetFlag(ImageFlag.Unflagged)),
      },
      ...Object.fromEntries(
        Array.from({ length: KEYWORD_SET_SIZE }, (_, index) => [
          `apply_keyword_${index + 1}`,
          {
            shouldFire: () => !!getActiveKeywordSet(useSettingsStore.getState().appSettings)?.keywords[index],
            execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
              executeCullingShortcut(e, s, () =>
                handleToggleKeyword(getActiveKeywordSet(s.settings.appSettings)?.keywords[index] ?? ''),
              ),
          },
        ]),
      ),
      next_keyword_set: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          selectNextKeywordSet();
        },
      },
      brush_size_up: {
        shouldFire: isBrushPanelActive,
        execute: (e: any, s: any) => {
          e.preventDefault();
          stepActiveBrushSize(s, 1);
        },
      },
      brush_size_down: {
        shouldFire: isBrushPanelActive,
        execute: (e: any, s: any) => {
          e.preventDefault();
          stepActiveBrushSize(s, -1);
        },
      },
      // The clipping warnings and Black & White are edit settings, so a key press is an undo step,
      // as their switches are.
      toggle_clipping: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          setAdjustments((prev) => ({ ...prev, showClipping: !prev.showClipping }));
        },
      },
      toggle_black_and_white: {
        shouldFire: (s: ReturnType<typeof getStoreState>) => !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          setAdjustments((prev) => ({ ...prev, monochrome: !prev.monochrome }));
        },
      },
    };
    // Keys bound to a menu bar command run the menu's own handler.
    for (const { action, command } of KEYBIND_DEFINITIONS) {
      if (!command) continue;
      actions[action] = {
        shouldFire: () => getMenuCommand(command)?.canRun() ?? false,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          getMenuCommand(command)?.run();
        },
      };
    }

    // LUT Studio (Plan item 140) has keys of its own: Undo and Redo act on its project, the module keys leave
    // it for the Library or Develop as they were, and the keys of the hidden Library and Develop do nothing.
    type StoreState = ReturnType<typeof getStoreState>;
    const deleteLayerKey = {
      shouldFire: () => {
        const { project, selectedId } = useLutStudioStore.getState();
        return !!project && findLayer(project, selectedId) !== null;
      },
      execute: (e: KeyboardEvent) => {
        e.preventDefault();
        const { selectedId } = useLutStudioStore.getState();
        if (selectedId) deleteLutLayer(selectedId);
      },
    };
    /** A point tool's key: while a points layer is selected, outside the Export dialog. */
    const pointToolKey = (run: () => void, needsPoint = false) => ({
      shouldFire: () => {
        const lutState = useLutStudioStore.getState();
        return (
          !lutState.isExportDialogOpen &&
          selectedLutPoints(lutState) !== null &&
          (!needsPoint || shownLutPoint(lutState) !== null)
        );
      },
      execute: (e: KeyboardEvent) => {
        e.preventDefault();
        run();
      },
    });
    const lutStudioActions: Record<
      string,
      { shouldFire: (s: StoreState) => boolean; execute: (e: KeyboardEvent, s: StoreState) => void }
    > = {
      undo: {
        shouldFire: () => useLutStudioStore.getState().canUndo,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          undoLutProject();
        },
      },
      redo: {
        shouldFire: () => useLutStudioStore.getState().canRedo,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          redoLutProject();
        },
      },
      // The Library's Delete and Backspace delete the selected layer here (Huebend's ⌫).
      delete_selected: deleteLayerKey,
      cull_remove: deleteLayerKey,
      lut_studio_pick_colour: pointToolKey(() => toggleLutPicking()),
      lut_studio_show_area: pointToolKey(toggleLutArea, true),
      lut_studio_hide_markers: pointToolKey(toggleLutMarkers),
      show_library_grid: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent) => {
          leaveLutStudio();
          actions.show_library_grid.execute(e, getStoreState());
        },
      },
      open_image: {
        shouldFire: (s) => !!s.editor.selectedImage || s.library.libraryActivePath !== null,
        execute: (e, s) => {
          e.preventDefault();
          leaveLutStudio();
          if (!s.editor.selectedImage) handleImageSelect(s.library.libraryActivePath!);
        },
      },
    };
    const handlerFor = (action: string, state: StoreState) => {
      if (state.ui.activeView !== 'lutStudio') return actions[action];
      if (lutStudioActions[action]) return lutStudioActions[action];
      const isShared =
        LUT_STUDIO_SHARED_ACTIONS.has(action) ||
        KEYBIND_DEFINITIONS.some((definition) => definition.action === action && definition.section === 'lutStudio');
      return isShared ? actions[action] : undefined;
    };

    const builtinShortcuts = [
      {
        match: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          s.editor.isSpeedEditActive &&
          !!s.editor.selectedImage &&
          !e.ctrlKey &&
          !e.metaKey &&
          e.code in SPEED_EDIT_IMAGE_DIRECTIONS,
        execute: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) => {
          e.preventDefault();
          selectAdjacentImage(s, SPEED_EDIT_IMAGE_DIRECTIONS[e.code]);
        },
      },
      {
        match: (e: KeyboardEvent) => e.code === 'Escape',
        execute: (e: KeyboardEvent, s: any) => {
          e.preventDefault();
          if (s.ui.lightsOutMode !== 'off') s.ui.setUI({ lightsOutMode: 'off' });
          else if (s.editor.targetedAdjustment) s.editor.setEditor({ targetedAdjustment: null });
          else if (s.editor.isStraightenActive) s.editor.setEditor({ isStraightenActive: false });
          else if (s.editor.isGuidedPerspectiveActive) s.editor.setEditor({ isGuidedPerspectiveActive: false });
          else if (s.ui.customEscapeHandler) s.ui.customEscapeHandler();
          else if (keyboardSelection(s).aiSubMaskId) s.editor.setEditor({ activeAiSubMaskId: null });
          else if (keyboardSelection(s).aiPatchContainerId) s.editor.setEditor({ activeAiPatchContainerId: null });
          else if (keyboardSelection(s).maskId) s.editor.setEditor({ activeMaskId: null });
          else if (keyboardSelection(s).maskContainerId) s.editor.setEditor({ activeMaskContainerId: null });
          else if (s.ui.activeRightPanel === Panel.Crop) cancelCrop();
          else if (s.ui.isFullScreen) handleToggleFullScreen();
          else if (s.editor.selectedImage) handleBackToLibrary();
        },
      },
      {
        match: (e: KeyboardEvent, s: ReturnType<typeof getStoreState>) =>
          (e.code === 'Enter' || e.code === 'NumpadEnter') &&
          !e.ctrlKey &&
          !e.metaKey &&
          !e.altKey &&
          !!s.editor.selectedImage &&
          s.ui.activeRightPanel === Panel.Crop,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          applyCrop();
        },
      },
      {
        match: (e: KeyboardEvent, s: any) => {
          const isDeleteKey = s.settings.osPlatform === 'macos' ? e.code === 'Backspace' : e.code === 'Delete';
          const { maskContainerId, aiPatchContainerId } = keyboardSelection(s);
          return isDeleteKey && (!!maskContainerId || !!aiPatchContainerId);
        },
        execute: (e: KeyboardEvent, s: any) => {
          e.preventDefault();
          const { maskContainerId, aiPatchContainerId } = keyboardSelection(s);
          // setAdjustments records the deletion in the undo history.
          if (maskContainerId) {
            setAdjustments((prev) => ({
              ...prev,
              masks: prev.masks.filter((c) => c.id !== maskContainerId),
            }));
            s.editor.setEditor({ activeMaskContainerId: null, activeMaskId: null });
          } else if (aiPatchContainerId) {
            setAdjustments((prev) => ({
              ...prev,
              aiPatches: prev.aiPatches.filter((c) => c.id !== aiPatchContainerId),
            }));
            s.editor.setEditor({ activeAiPatchContainerId: null, activeAiSubMaskId: null });
          }
        },
      },
      {
        match: (e: KeyboardEvent, s: any) =>
          !s.editor.selectedImage && ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.code),
        execute: (e: KeyboardEvent, s: any) => {
          e.preventDefault();
          const activePath = s.library.libraryActivePath;
          if (!activePath || sortedListRef.current.length === 0) return;
          const selectPath = (path: string) => {
            s.library.setLibrary({ libraryActivePath: path, multiSelectedPaths: [path] });
          };
          const isVertical = e.code === 'ArrowUp' || e.code === 'ArrowDown';
          const isNext = e.code === 'ArrowRight' || e.code === 'ArrowDown';
          const gridRows: Array<Array<{ path: string; center: number }>> = s.library.libraryGridRows;
          const rowIndex = isVertical ? gridRows.findIndex((row) => row.some((item) => item.path === activePath)) : -1;
          if (rowIndex !== -1) {
            const targetRow = gridRows[rowIndex + (isNext ? 1 : -1)];
            if (!targetRow) return;
            const center = gridRows[rowIndex].find((item) => item.path === activePath)!.center;
            const closest = targetRow.reduce((best, item) =>
              Math.abs(item.center - center) < Math.abs(best.center - center) ? item : best,
            );
            selectPath(closest.path);
            return;
          }
          const currentIndex = sortedListRef.current.findIndex((img) => img.path === activePath);
          if (currentIndex === -1) return;
          let nextIndex = isNext ? currentIndex + 1 : currentIndex - 1;
          if (nextIndex >= sortedListRef.current.length) nextIndex = 0;
          if (nextIndex < 0) nextIndex = sortedListRef.current.length - 1;
          const nextImage = sortedListRef.current[nextIndex];
          if (nextImage) selectPath(nextImage.path);
        },
      },
    ];

    const handleKeyDown = (event: KeyboardEvent) => {
      const state = getStoreState();
      const normalized = normalizeCombo(event, state.settings.osPlatform);
      const module: KeybindModules = state.ui.activeView === 'lutStudio' ? 'lutStudio' : 'libraryAndDevelop';
      const action = comboMaps[module].get(normalized.join('+'));

      if (state.ui.lightsOutMode !== 'off') {
        if (event.code === 'Escape') {
          event.preventDefault();
          state.ui.setUI({ lightsOutMode: 'off' });
          return;
        }

        if (action === 'cycle_lights_out' || action === 'cycle_lights_out_reverse') {
          event.preventDefault();
          state.ui.cycleLightsOut(action === 'cycle_lights_out' ? 1 : -1);
          return;
        }
      }

      if (isModalOpen(state.ui)) return;

      if (state.ui.isSettingsOpen) {
        if (event.code === 'Escape') {
          event.preventDefault();
          state.ui.setUI({ isSettingsOpen: false });
        }
        return;
      }

      // Keys typed into a text field stay there, also when the field blurs itself on Enter
      // (`event.target` is still the field). A focused slider keeps its arrow keys; it blurs
      // itself for the global shortcut keys (`Slider`). Checkboxes and buttons never block.
      const isTyping = isTextEntryTarget(event.target);
      const focused = document.activeElement;
      const isSliderFocused = focused instanceof HTMLInputElement && focused.type === 'range';
      if (isTyping || isSliderFocused) return;

      // The built-in keys (Escape, arrows, Delete) act on the Library and Develop.
      if (state.ui.activeView !== 'lutStudio') {
        for (const builtin of builtinShortcuts) {
          if (builtin.match(event, state)) {
            builtin.execute(event, state);
            return;
          }
        }
      }

      if (action) {
        const handler = handlerFor(action, state);
        if (handler && (!handler.shouldFire || handler.shouldFire(state))) {
          lastKeyAction = { action, time: performance.now() };
          handler.execute(event, state);
          return;
        }
      } else if (event.shiftKey && !event.repeat) {
        // A merge's key with Shift added merges without the dialog, unless that combo is bound.
        const plainAction = comboMaps[module].get(normalized.filter((key) => key !== 'shift').join('+'));
        const definition = KEYBIND_DEFINITIONS.find(({ action }) => action === plainAction);
        const command = definition?.command && getMenuCommand(definition.command);
        if (command?.runWithShift && command.canRun()) {
          event.preventDefault();
          command.runWithShift();
        }
      }
    };

    const canRun = (action: string) => {
      const state = getStoreState();
      if (isModalOpen(state.ui) || state.ui.isSettingsOpen) return false;
      const handler = handlerFor(action, state);
      return !!handler && (!handler.shouldFire || handler.shouldFire(state));
    };
    shortcutRunner = {
      canRun,
      run: (action) => {
        const state = getStoreState();
        if (canRun(action)) handlerFor(action, state).execute(MENU_EVENT, state);
      },
    };

    // Capture phase: also key presses a field stops from bubbling.
    const markKeyDown = () => {
      lastKeyDownTime = performance.now();
    };

    window.addEventListener('keydown', markKeyDown, true);
    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('keydown', markKeyDown, true);
      window.removeEventListener('keydown', handleKeyDown);
      shortcutRunner = null;
    };
  }, [
    photoCommands,
    handleBackToLibrary,
    handleClearSelection,
    handleDeleteSelected,
    handleImageSelect,
    handleImportClick,
    handlePasteFiles,
    handleRenameFiles,
    handleToggleFullScreen,
    handleZoomChange,
    handleRotate,
    handleCopyAdjustments,
    handlePasteAdjustments,
    handleResetEdit,
    setAdjustments,
    handleRate,
    handleSetColorLabel,
    handleSetFlag,
    handleRefinePhotos,
    handleToggleKeyword,
    handleCopyImagePaths,
  ]);
};
