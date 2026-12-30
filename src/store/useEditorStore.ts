import { RefObject } from 'react';
import { create } from 'zustand';
import debounce from 'lodash.debounce';
import { invoke } from '@tauri-apps/api/core';
import {
  Adjustments,
  INITIAL_ADJUSTMENTS,
  MaskContainer,
  AiPatch,
  CropGeometry,
  EffectMapKey,
  getUpscaleFactor,
  normalizeLoadedAdjustments,
  pickCropGeometry,
  SliderPreview,
} from '../utils/adjustments';
import {
  Invokes,
  SelectedImage,
  WaveformData,
  BrushKind,
  BrushSettings,
  CompareView,
  DEFAULT_BRUSH_SETTINGS,
} from '../components/ui/AppProperties';
import { ChannelConfig } from '../components/adjustments/Curves';
import { ImageDimensions } from '../hooks/useImageRenderSize';
import { OverlayMode } from '../components/panel/right/CropPanel';
import type { SpeedEditTarget } from '../components/ui/Slider';
import { describeHistoryChange } from '../utils/editHistory';
import type { TargetedAdjustment } from '../utils/targetedAdjustment';
import { INITIAL_ZONE_SELECTION, ZoneHover, ZoneSelection } from '../utils/zoneTint';
import type { CenterMarker } from '../utils/centerMarkers';

/**
 * Undo history keeps at most this many steps after its first state; the oldest is dropped first.
 * The photo's recorded history keeps as many (`MAX_HISTORY_STEPS` in `edit_history.rs`).
 */
const MAX_HISTORY_STEPS = 500;

/** A photo's recorded history as `load_metadata` returns it (`edit_history.rs` `HistorySummary`). */
export interface RecordedHistory {
  /** Every kept state, its first state first (label ''). */
  steps: { id: string; label: string }[];
  /** The state the photo shows. */
  position: number;
  /** The photo's snapshots, oldest first. */
  snapshots: SnapshotSummary[];
}

/** A snapshot as the History tab lists it; `label` is its name. */
export interface SnapshotSummary {
  id: string;
  label: string;
}

/** The history step a save shows (`edit_history.rs` `HistoryStepRef`). */
export interface HistoryStepRef {
  /** '' for a state without a recorded id, saved without changing history. */
  id: string;
  /** The step `id` follows. */
  parentId: string | null;
  label: string;
}

const newHistoryId = () => crypto.randomUUID();

export interface InteractivePatch {
  url: string;
  normX: number;
  normY: number;
  normW: number;
  normH: number;
}

interface BaseRenderSize extends ImageDimensions {
  containerHeight: number;
  containerWidth: number;
  offsetX: number;
  offsetY: number;
}

export interface EditorState {
  // Core Image & Adjustments
  selectedImage: SelectedImage | null;
  adjustments: Adjustments;
  previewOverride: Adjustments | null;
  /** Guided Perspective guides are being drawn on the image. */
  isGuidedPerspectiveActive: boolean;

  // History State
  /** The adjustments of each history step; null for a recorded step not loaded yet (`goToHistoryIndex` loads it). */
  history: (Adjustments | null)[];
  /** One readable name per history step, recorded when it is pushed; the initial step is ''. */
  historyLabels: string[];
  /** Each step's id in the photo's recorded history ('' when it has none yet). */
  historyIds: string[];
  /** The id the next pushed step gets; a save of an edit not pushed yet records it under this id. */
  nextHistoryId: string;
  historyIndex: number;
  /** The open photo's snapshots (History tab). */
  snapshots: SnapshotSummary[];

  // Previews & Overlays
  finalPreviewUrl: string | null;
  uncroppedAdjustedPreviewUrl: string | null;
  interactivePatch: InteractivePatch | null;
  /** Show Original (B): the Before photo in place of the edit. */
  showOriginal: boolean;
  /** Compare's layout, or 'off'; it stays on from photo to photo. */
  compareView: CompareView;
  /** Where Compare's split line sits across the photo, 0–1 (remembered as `compareSplit`). */
  splitPosition: number;
  /** The Before photo rendered for `path`: a JPEG URL, or null when it is on the WGPU display. */
  originalPreview: { path: string; url: string | null } | null;
  maskOverlayVisible: boolean;

  // Analytics
  histogram: ChannelConfig | null;
  waveform: WaveformData | null;
  isWaveformVisible: boolean;
  activeWaveformChannel: string;
  waveformHeight: number;

  // Interaction State
  isSliderDragging: boolean;
  /** What the preview shows while a slider is dragged with Alt/Option held, or null (never saved). */
  sliderPreview: SliderPreview | null;
  /** The drag in progress shapes the active mask (range bars, Tolerance, Grow, Feather), so its overlay stays visible. */
  isMaskShapeDragging: boolean;
  /** A mask shape is dragged on the photo, which hides the overlay, so none is generated. */
  isMaskCanvasDragging: boolean;
  /** A mask's brush paints a stroke, shown live through `previewOverride`. */
  isMaskBrushPainting: boolean;
  speedEditTarget: RefObject<SpeedEditTarget | null> | null;
  isSpeedEditActive: boolean;
  zoom: number;
  displaySize: ImageDimensions;
  previewSize: ImageDimensions;
  baseRenderSize: BaseRenderSize;
  /**
   * The size a photo's first frame renders at: the largest the Fit view needed in the present stage, so photos
   * prepared ahead fit whatever their shape. `null` until a photo was shown at Fit.
   */
  fitPreviewDim: number | null;
  originalSize: ImageDimensions;

  // Tools State
  isRotationActive: boolean;
  overlayMode: OverlayMode;
  overlayRotation: number;
  isStraightenActive: boolean;
  /** Auto Straighten is looking for lines in the open photo. */
  isAutoStraightening: boolean;
  /** The pipette acting on the photo (colour mixer, tone curve, white balance …), or null. */
  targetedAdjustment: TargetedAdjustment | null;
  /** The Point Color the Color Mixer edits, and whether the preview shows its range only. */
  activePointColorId: string | null;
  isPointColorRangeVisualized: boolean;
  /** The zones Zone Color Grading edits, chosen on its scale or with its pickers on the photo. */
  zoneTintSelection: ZoneSelection;
  /** Zone Color Grading's hover readout: the zone under the cursor on the photo, or null. */
  zoneTintHover: ZoneHover | null;
  /** The zones Zone Color Grading's Alt/Option mask preview shows on the photo, or null. */
  zoneTintPreviewZones: number[] | null;
  activeRelightLightId: string | null;
  /** Whether Relight's Remove Brush paints on the photo (Plan item 169). */
  isRelightBrushActive: boolean;
  /** The tool whose movable centre shows on the photo (after touching its sliders), or null. */
  activeCenterMarker: CenterMarker | null;
  liveRotation: number | null;
  /** The Crop panel's values when it was opened (null outside Crop); Escape restores them. */
  cropSessionSnapshot: { path: string | null; geometry: CropGeometry } | null;
  /** Each panel's brush; change them through `utils/brushSettings.ts`, which remembers them. */
  brushSettings: Record<BrushKind, BrushSettings>;

  // Masks & AI
  activeMaskContainerId: string | null;
  activeMaskId: string | null;
  activeAiPatchContainerId: string | null;
  activeAiSubMaskId: string | null;
  isMaskControlHovered: boolean;
  /** The mask, AI edit or component under the pointer in the panel list; the photo shows its area alone. */
  hoveredMaskItemId: string | null;
  isGeneratingAiMask: boolean;
  /** AI mask components a preset or paste brought without bitmaps; the editor makes them for the open photo. */
  aiSubMasksToMake: string[];
  isGeneratingAi: boolean;
  aiDenoiseProgress: Record<string, number>;
  aiUpscaleProgress: Record<string, number>;
  /** The effect maps being made for the open photo (`useGenerateEffectMap`). */
  generatingEffectMaps: Partial<Record<EffectMapKey, boolean>>;
  isAIConnectorConnected: boolean;
  hasRenderedFirstFrame: boolean;
  /** The native display still shows the previous photo; the open one is neither shown nor lit yet (`usePhotoSwap`). */
  isPhotoHeld: boolean;
  patchesSentToBackend: Set<string>;

  // Clipboard
  copiedSectionAdjustments: any | null;
  copiedMask: MaskContainer | null;
  /** The photo `copiedMask` was copied from; on another one it pastes without its bitmaps. */
  copiedMaskPath: string | null;
  copiedAdjustments: Adjustments | null;

  // Actions
  setEditor: (updater: Partial<EditorState> | ((state: EditorState) => Partial<EditorState>)) => void;
  pushHistory: (newAdjustments: Adjustments, label?: string) => void;
  undo: () => void;
  redo: () => void;
  /** Starts the undo history at `initialState`, the photo's `recorded` history when given. */
  resetHistory: (initialState: Adjustments, recorded?: RecordedHistory) => void;
  goToHistoryIndex: (index: number) => void;
}

type CanvasToolState = Pick<EditorState, 'targetedAdjustment' | 'activeCenterMarker' | 'isRelightBrushActive'>;

/** Turns every tool that takes clicks on the photo off, except `activeTool` if given (one is active at a time). */
export const canvasToolState = (activeTool: Partial<CanvasToolState> = {}): CanvasToolState => ({
  targetedAdjustment: null,
  activeCenterMarker: null,
  isRelightBrushActive: false,
  ...activeTool,
});

export const useEditorStore = create<EditorState>((set, get) => ({
  selectedImage: null,
  adjustments: INITIAL_ADJUSTMENTS,
  previewOverride: null,
  isGuidedPerspectiveActive: false,
  history: [INITIAL_ADJUSTMENTS],
  historyLabels: [''],
  historyIds: [''],
  snapshots: [],
  nextHistoryId: newHistoryId(),
  historyIndex: 0,

  finalPreviewUrl: null,
  uncroppedAdjustedPreviewUrl: null,
  showOriginal: false,
  compareView: 'off',
  splitPosition: 0.5,
  originalPreview: null,
  maskOverlayVisible: true,
  histogram: null,
  waveform: null,
  isWaveformVisible: false,
  activeWaveformChannel: 'luma',
  waveformHeight: 220,

  isSliderDragging: false,
  sliderPreview: null,
  isMaskShapeDragging: false,
  isMaskCanvasDragging: false,
  isMaskBrushPainting: false,
  speedEditTarget: null,
  isSpeedEditActive: false,
  interactivePatch: null,
  activeMaskContainerId: null,
  activeMaskId: null,
  activeAiPatchContainerId: null,
  activeAiSubMaskId: null,

  zoom: 1,
  displaySize: { width: 0, height: 0 },
  previewSize: { width: 0, height: 0 },
  baseRenderSize: { width: 0, height: 0, offsetX: 0, offsetY: 0, containerWidth: 0, containerHeight: 0 },
  fitPreviewDim: null,
  originalSize: { width: 0, height: 0 },

  isRotationActive: false,
  overlayMode: 'thirds',
  overlayRotation: 0,
  isStraightenActive: false,
  isAutoStraightening: false,
  targetedAdjustment: null,
  activePointColorId: null,
  isPointColorRangeVisualized: false,
  zoneTintSelection: INITIAL_ZONE_SELECTION,
  zoneTintHover: null,
  zoneTintPreviewZones: null,
  activeRelightLightId: null,
  isRelightBrushActive: false,
  activeCenterMarker: null,
  liveRotation: null,
  cropSessionSnapshot: null,

  copiedSectionAdjustments: null,
  copiedMask: null,
  copiedMaskPath: null,
  brushSettings: {
    [BrushKind.Mask]: DEFAULT_BRUSH_SETTINGS,
    [BrushKind.Ai]: DEFAULT_BRUSH_SETTINGS,
    [BrushKind.Relight]: DEFAULT_BRUSH_SETTINGS,
  },
  copiedAdjustments: null,

  isGeneratingAiMask: false,
  aiSubMasksToMake: [],
  isAIConnectorConnected: false,
  isGeneratingAi: false,
  aiDenoiseProgress: {},
  aiUpscaleProgress: {},
  generatingEffectMaps: {},
  isMaskControlHovered: false,
  hoveredMaskItemId: null,
  hasRenderedFirstFrame: false,
  isPhotoHeld: false,
  patchesSentToBackend: new Set<string>(),

  setEditor: (updater) => set((state) => (typeof updater === 'function' ? updater(state) : updater)),

  pushHistory: (newAdj, label) =>
    set((state) => {
      const keep = state.historyIndex + 1;
      const newHistory = state.history.slice(0, keep);
      const newLabels = state.historyLabels.slice(0, keep);
      const newIds = state.historyIds.slice(0, keep);
      newLabels.push(label || describeHistoryChange(state.history[state.historyIndex] ?? newAdj, newAdj));
      newHistory.push(newAdj);
      newIds.push(state.nextHistoryId);
      if (newHistory.length > MAX_HISTORY_STEPS + 1) {
        newHistory.shift();
        newLabels.shift();
        newIds.shift();
      }
      return {
        history: newHistory,
        historyLabels: newLabels,
        historyIds: newIds,
        nextHistoryId: newHistoryId(),
        historyIndex: newHistory.length - 1,
      };
    }),

  undo: () => {
    debouncedSetHistory.flush();
    const { historyIndex, goToHistoryIndex } = get();
    if (historyIndex > 0) goToHistoryIndex(historyIndex - 1);
  },

  redo: () => {
    debouncedSetHistory.flush();
    const { historyIndex, history, goToHistoryIndex } = get();
    if (historyIndex < history.length - 1) goToHistoryIndex(historyIndex + 1);
  },

  resetHistory: (initialState, recorded) =>
    set((state) => {
      const steps = recorded?.steps.length ? recorded.steps : [{ id: '', label: '' }];
      const position = Math.min(recorded?.position ?? 0, steps.length - 1);
      return {
        history: steps.map((_, i) => (i === position ? initialState : null)),
        historyLabels: steps.map((step) => step.label),
        historyIds: steps.map((step) => step.id),
        nextHistoryId: newHistoryId(),
        historyIndex: position,
        snapshots: recorded?.snapshots ?? [],
        adjustments: initialState,
        // A photo loaded while Crop is open starts a new crop session from its own values.
        ...(state.cropSessionSnapshot
          ? {
              cropSessionSnapshot: {
                path: state.selectedImage?.path ?? null,
                geometry: pickCropGeometry(initialState),
              },
            }
          : {}),
      };
    }),

  goToHistoryIndex: (index) => {
    debouncedSetHistory.flush();
    const { history, historyIds, selectedImage } = get();
    if (index < 0 || index >= history.length) return;
    const loaded = history[index];
    if (loaded) {
      set({ historyIndex: index, adjustments: loaded });
      return;
    }
    // A step recorded before the photo was opened is loaded from its sidecar.
    const path = selectedImage?.path;
    const id = historyIds[index];
    if (!path || !id) return;
    invoke<Adjustments | null>(Invokes.LoadHistoryState, { path, id })
      .then((state) => {
        const current = get();
        if (!state || current.selectedImage?.path !== path || current.historyIds[index] !== id) return;
        const adjustments: Adjustments = normalizeLoadedAdjustments(state);
        set({
          history: current.history.map((step, i) => (i === index ? adjustments : step)),
          historyIndex: index,
          adjustments,
        });
      })
      .catch((err) => console.error('Failed to load a history step:', err));
  },
}));

/**
 * Records an edit in the undo history once it settles. Undo, redo, and history jumps flush it
 * first, so an edit made just before them is recorded instead of skipped.
 */
export const debouncedSetHistory = debounce((newAdj: Adjustments, label?: string) => {
  useEditorStore.getState().pushHistory(newAdj, label);
}, 500);

/**
 * The history step a save of `adjustments` records: the shown step when they are its adjustments
 * (after undo, redo or a push), otherwise the edit not pushed yet, under `nextHistoryId`.
 */
export const historyStepToSave = (
  state: Pick<EditorState, 'history' | 'historyIds' | 'historyLabels' | 'historyIndex' | 'nextHistoryId'>,
  adjustments: Adjustments,
): HistoryStepRef => {
  const { history, historyIds, historyLabels, historyIndex } = state;
  const shown = history[historyIndex];
  if (adjustments === shown) {
    return {
      id: historyIds[historyIndex],
      parentId: historyIds[historyIndex - 1] || null,
      label: historyLabels[historyIndex],
    };
  }
  return {
    id: state.nextHistoryId,
    parentId: historyIds[historyIndex] || null,
    label: shown ? describeHistoryChange(shown, adjustments) : '',
  };
};

/**
 * The size zoom percentages count in: the photo's, doubled while Super Resolution is on, so 100 %
 * shows one rendered pixel per screen pixel. Crops, masks and `imageRenderSize` stay in photo pixels.
 */
export const getZoomPixelSize = (state: Pick<EditorState, 'adjustments' | 'originalSize'>): ImageDimensions => {
  const factor = getUpscaleFactor(state.adjustments);
  return { width: state.originalSize.width * factor, height: state.originalSize.height * factor };
};

/** Whether the open photo has been drawn: its first native frame, or its first preview image. */
export const isPhotoOnScreen = (state: Pick<EditorState, 'hasRenderedFirstFrame' | 'finalPreviewUrl'>) =>
  state.hasRenderedFirstFrame || Boolean(state.finalPreviewUrl);

/** Whether undo has something to restore: an earlier entry, or an edit not yet recorded. */
export const canUndoEdit = (state: Pick<EditorState, 'adjustments' | 'history' | 'historyIndex'>) =>
  state.historyIndex > 0 || state.adjustments !== state.history[state.historyIndex];

/** Whether Clear History has steps to drop: more than one, or an edit not yet recorded. */
export const canClearHistory = (
  state: Pick<EditorState, 'selectedImage' | 'adjustments' | 'history' | 'historyIndex'>,
) => Boolean(state.selectedImage) && (state.history.length > 1 || canUndoEdit(state));
