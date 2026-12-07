import { RefObject } from 'react';
import { create } from 'zustand';
import debounce from 'lodash.debounce';
import {
  Adjustments,
  INITIAL_ADJUSTMENTS,
  MaskContainer,
  AiPatch,
  CropGeometry,
  getUpscaleFactor,
  pickCropGeometry,
  SliderPreview,
} from '../utils/adjustments';
import {
  SelectedImage,
  WaveformData,
  BrushKind,
  BrushSettings,
  CompareView,
  DEFAULT_BRUSH_SETTINGS,
} from '../components/ui/AppProperties';
import { ChannelConfig } from '../components/adjustments/Curves';
import { ImageDimensions } from '../hooks/useImageRenderSize';
import type { PhotoSwapPhase } from '../hooks/usePhotoSwap';
import { OverlayMode } from '../components/panel/right/CropPanel';
import type { SpeedEditTarget } from '../components/ui/Slider';
import { describeHistoryChange } from '../utils/editHistory';
import type { TargetedAdjustment } from '../utils/targetedAdjustment';
import { INITIAL_ZONE_SELECTION, ZoneHover, ZoneSelection } from '../utils/zoneTint';
import type { CenterMarker } from '../utils/centerMarkers';

/** Undo history keeps at most this many steps; the oldest is dropped first. */
const MAX_HISTORY_STEPS = 50;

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
  history: Adjustments[];
  /** One readable name per history step, recorded when it is pushed; the initial step is ''. */
  historyLabels: string[];
  historyIndex: number;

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
  speedEditTarget: RefObject<SpeedEditTarget | null> | null;
  isSpeedEditActive: boolean;
  zoom: number;
  displaySize: ImageDimensions;
  previewSize: ImageDimensions;
  baseRenderSize: BaseRenderSize;
  originalSize: ImageDimensions;

  // Tools State
  isRotationActive: boolean;
  overlayMode: OverlayMode;
  overlayRotation: number;
  isStraightenActive: boolean;
  /** Auto Straighten is looking for lines in the open photo. */
  isAutoStraightening: boolean;
  isWbPickerActive: boolean;
  /** The colour mixer or tone curve pipette acting on the photo, or null. */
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
  isAIConnectorConnected: boolean;
  hasRenderedFirstFrame: boolean;
  photoSwapPhase: PhotoSwapPhase;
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
  resetHistory: (initialState: Adjustments) => void;
  goToHistoryIndex: (index: number) => void;
}

type CanvasToolState = Pick<EditorState, 'isWbPickerActive' | 'targetedAdjustment' | 'activeCenterMarker'>;

/** Turns every tool that takes clicks on the photo off, except `activeTool` if given (one is active at a time). */
export const canvasToolState = (activeTool: Partial<CanvasToolState> = {}): CanvasToolState => ({
  isWbPickerActive: false,
  targetedAdjustment: null,
  activeCenterMarker: null,
  ...activeTool,
});

export const useEditorStore = create<EditorState>((set) => ({
  selectedImage: null,
  adjustments: INITIAL_ADJUSTMENTS,
  previewOverride: null,
  isGuidedPerspectiveActive: false,
  history: [INITIAL_ADJUSTMENTS],
  historyLabels: [''],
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
  originalSize: { width: 0, height: 0 },

  isRotationActive: false,
  overlayMode: 'thirds',
  overlayRotation: 0,
  isStraightenActive: false,
  isAutoStraightening: false,
  isWbPickerActive: false,
  targetedAdjustment: null,
  activePointColorId: null,
  isPointColorRangeVisualized: false,
  zoneTintSelection: INITIAL_ZONE_SELECTION,
  zoneTintHover: null,
  zoneTintPreviewZones: null,
  activeRelightLightId: null,
  activeCenterMarker: null,
  liveRotation: null,
  cropSessionSnapshot: null,

  copiedSectionAdjustments: null,
  copiedMask: null,
  copiedMaskPath: null,
  brushSettings: { [BrushKind.Mask]: DEFAULT_BRUSH_SETTINGS, [BrushKind.Ai]: DEFAULT_BRUSH_SETTINGS },
  copiedAdjustments: null,

  isGeneratingAiMask: false,
  aiSubMasksToMake: [],
  isAIConnectorConnected: false,
  isGeneratingAi: false,
  aiDenoiseProgress: {},
  aiUpscaleProgress: {},
  isMaskControlHovered: false,
  hoveredMaskItemId: null,
  hasRenderedFirstFrame: false,
  photoSwapPhase: 'idle',
  patchesSentToBackend: new Set<string>(),

  setEditor: (updater) => set((state) => (typeof updater === 'function' ? updater(state) : updater)),

  pushHistory: (newAdj, label) =>
    set((state) => {
      const newHistory = state.history.slice(0, state.historyIndex + 1);
      const newLabels = state.historyLabels.slice(0, state.historyIndex + 1);
      newLabels.push(label || describeHistoryChange(state.history[state.historyIndex], newAdj));
      newHistory.push(newAdj);
      if (newHistory.length > MAX_HISTORY_STEPS) {
        newHistory.shift();
        newLabels.shift();
      }
      return { history: newHistory, historyLabels: newLabels, historyIndex: newHistory.length - 1 };
    }),

  undo: () => {
    debouncedSetHistory.flush();
    set((state) => {
      if (state.historyIndex > 0) {
        const newIndex = state.historyIndex - 1;
        return { historyIndex: newIndex, adjustments: state.history[newIndex] };
      }
      return state;
    });
  },

  redo: () => {
    debouncedSetHistory.flush();
    set((state) => {
      if (state.historyIndex < state.history.length - 1) {
        const newIndex = state.historyIndex + 1;
        return { historyIndex: newIndex, adjustments: state.history[newIndex] };
      }
      return state;
    });
  },

  resetHistory: (initialState) =>
    set((state) => ({
      history: [initialState],
      historyLabels: [''],
      historyIndex: 0,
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
    })),

  goToHistoryIndex: (index) => {
    debouncedSetHistory.flush();
    set((state) => {
      if (index >= 0 && index < state.history.length) {
        return { historyIndex: index, adjustments: state.history[index] };
      }
      return state;
    });
  },
}));

/**
 * Records an edit in the undo history once it settles. Undo, redo, and history jumps flush it
 * first, so an edit made just before them is recorded instead of skipped.
 */
export const debouncedSetHistory = debounce((newAdj: Adjustments, label?: string) => {
  useEditorStore.getState().pushHistory(newAdj, label);
}, 500);

/** Whether undo has something to restore: an earlier entry, or an edit not yet recorded. */
/**
 * The size zoom percentages count in: the photo's, doubled while Super Resolution is on, so 100 %
 * shows one rendered pixel per screen pixel. Crops, masks and `imageRenderSize` stay in photo pixels.
 */
export const getZoomPixelSize = (state: Pick<EditorState, 'adjustments' | 'originalSize'>): ImageDimensions => {
  const factor = getUpscaleFactor(state.adjustments);
  return { width: state.originalSize.width * factor, height: state.originalSize.height * factor };
};

export const canUndoEdit = (state: Pick<EditorState, 'adjustments' | 'history' | 'historyIndex'>) =>
  state.historyIndex > 0 || state.adjustments !== state.history[state.historyIndex];
