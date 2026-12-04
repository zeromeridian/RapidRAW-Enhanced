import { useState, useEffect, useRef, useCallback, useMemo, useLayoutEffect, useImperativeHandle } from 'react';
import { Crop, PercentCrop } from 'react-image-crop';
import { Loader2 } from 'lucide-react';
import clsx from 'clsx';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'react-toastify';

import { ImageDimensions, RenderSize, useImageRenderSize } from '../../hooks/useImageRenderSize';
import { Adjustments, AiPatch, MaskContainer, getUpscaleFactor } from '../../utils/adjustments';
import {
  calculateCenteredCrop,
  fitCropTowards,
  getOrientedDimensions,
  moveCropInsideBounds,
  rotateCropCenter,
  zoomCrop,
} from '../../utils/cropUtils';
import { stripSentMaskData, stripSentSubMasks } from '../../utils/maskUtils';
import { isCtrlKeyDown } from '../../utils/keyboardUtils';
import EditorToolbar from './editor/EditorToolbar';
import GuidedPerspectiveOverlay from './editor/GuidedPerspectiveOverlay';
import ImageCanvas from './editor/ImageCanvas';
import CompareLabels from './editor/overlays/CompareLabels';
import CompareSplitDivider from './editor/overlays/CompareSplitDivider';
import SpeedEditOverlay from './editor/overlays/SpeedEditOverlay';
import ZoneHoverReadout from './editor/overlays/ZoneHoverReadout';
import { Mask, SubMask, SubMaskMode } from './right/Masks';
import { BrushKind, CompareView, Panel, TransformState, Invokes } from '../ui/AppProperties';
import { brushKindForPanel } from '../../utils/brushSettings';
import { moveCompareSplit, toggleShowOriginal } from '../../utils/compare';
import Text from '../ui/Text';
import { TextColors, TextVariants, TextWeights } from '../../types/typography';
import { canUndoEdit, useEditorStore } from '../../store/useEditorStore';
import { useEditorActions } from '../../hooks/useEditorActions';
import { useSettingsStore } from '../../store/useSettingsStore';
import { useUIStore } from '../../store/useUIStore';
import { useLibraryStore } from '../../store/useLibraryStore';
import { useAiMasking } from '../../hooks/useAiMasking';
import {
  isPhotoHeld,
  PHOTO_SWAP_FADE_IN_MS,
  PHOTO_SWAP_FADE_OUT_MS,
  PhotoRect,
  usePhotoSwap,
} from '../../hooks/usePhotoSwap';
import {
  lightsOutBorderWidthIn,
  lightsOutClip,
  lightsOutColor,
  lightsOutOpacity,
  lightsOutTarget,
  normalizeLightsOutBorderWidth,
  normalizeLightsOutDimLevel,
  normalizeLightsOutScreenColor,
} from '../../utils/lightsOut';

const parseRgb = (rgbStr: string): [number, number, number, number] => {
  const match = rgbStr.match(/[\d.]+/g);
  if (match && match.length >= 3) {
    return [parseFloat(match[0]) / 255, parseFloat(match[1]) / 255, parseFloat(match[2]) / 255, 1.0];
  }
  return [0, 0, 0, 1.0];
};

const NEUTRAL_GREY_RGB: [number, number, number, number] = [128 / 255, 128 / 255, 128 / 255, 1.0];
const NEUTRAL_GREY_CSS = '#808080';
/** Linear size of the mask overlay while a drag shapes the mask (a quarter of the pixels). */
const MASK_OVERLAY_DRAG_SCALE = 0.5;

/** The display's split, in window pixels (`DisplayTransform::split_origin`); none shows only the edit. */
interface DisplaySplit {
  splitOrigin: [number, number];
  splitNormal: [number, number];
  splitOffset: [number, number];
}
const NO_SPLIT: DisplaySplit = { splitOrigin: [0, 0], splitNormal: [0, 0], splitOffset: [0, 0] };

interface ImageRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** The part of the photo inside its container, in container pixels. */
const visibleImageRect = (
  { positionX, positionY, scale }: TransformState,
  { offsetX, offsetY, width, height }: Pick<RenderSize, 'offsetX' | 'offsetY' | 'width' | 'height'>,
  containerWidth: number,
  containerHeight: number,
): ImageRect => {
  const left = Math.max(0, positionX + offsetX * scale);
  const top = Math.max(0, positionY + offsetY * scale);
  const right = Math.min(containerWidth, positionX + (offsetX + width) * scale);
  const bottom = Math.min(containerHeight, positionY + (offsetY + height) * scale);
  return { left, top, width: Math.max(0, right - left), height: Math.max(0, bottom - top) };
};

/**
 * `event` with its `clientX` moved by `shift`: Compare's Before pane hands its pointer and wheel
 * events to the edit's handlers as if they happened at the same place on the edit, so both
 * panes zoom and pan together.
 */
const withClientXShift = <T extends object>(event: T, shift: number): T =>
  new Proxy(event, {
    get: (target, key) => {
      if (key === 'clientX') return (target as { clientX: number }).clientX + shift;
      const value = Reflect.get(target, key);
      return typeof value === 'function' ? value.bind(target) : value;
    },
  });

/**
 * What the overlay shows for an item hovered in the panel list, even when it is hidden: a mask or
 * AI edit combined as usual, or the one holding a component reduced to that component drawn on
 * its own as an Add (a Subtract then shows the area it removes).
 */
const hoveredMaskItemDef = (containers: Array<MaskContainer | AiPatch> | undefined, itemId: string) => {
  for (const container of containers || []) {
    if (container.id === itemId) {
      return { opacity: 100, ...container, visible: true, adjustments: {} };
    }
    const subMask = container.subMasks?.find((sm: SubMask) => sm.id === itemId);
    if (subMask) {
      return {
        ...container,
        visible: true,
        invert: false,
        opacity: 100,
        adjustments: {},
        subMasks: [{ ...subMask, visible: true, mode: SubMaskMode.Additive }],
      };
    }
  }
  return null;
};

const checkCropValid = (pixelCrop: Partial<Crop>, imageW: number, imageH: number, rotation: number) => {
  if (pixelCrop.x === undefined || pixelCrop.y === undefined || !pixelCrop.width || !pixelCrop.height) {
    return false;
  }

  const cx = imageW / 2;
  const cy = imageH / 2;
  const rad = (-rotation * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);

  const pts = [
    { x: pixelCrop.x, y: pixelCrop.y },
    { x: pixelCrop.x + pixelCrop.width, y: pixelCrop.y },
    { x: pixelCrop.x, y: pixelCrop.y + pixelCrop.height },
    { x: pixelCrop.x + pixelCrop.width, y: pixelCrop.y + pixelCrop.height },
  ];

  for (let i = 0; i < 4; i++) {
    const p = pts[i];
    const nx = cos * (p.x - cx) - sin * (p.y - cy) + cx;
    const ny = sin * (p.x - cx) + cos * (p.y - cy) + cy;
    if (nx < -1 || nx > imageW + 1 || ny < -1 || ny > imageH + 1) {
      return false;
    }
  }
  return true;
};

interface WgpuRenderState {
  useWgpuRenderer: boolean | undefined;
  nativePreviewVisible: boolean;
  isReady: boolean;
  hasRenderedFirstFrame: boolean;
  /** Keep the previous photo on the display while the next one renders. */
  holdFrame: boolean;
  isCropping: boolean;
  uncroppedAdjustedPreviewUrl: string | null;
  /** Show Original with its Before photo ready: the display shows only the Before photo. */
  isOriginalShown: boolean;
  /** Compare's layout once its Before photo is ready, else 'off'. */
  compareView: CompareView;
  splitPosition: number;
  bgPrimary: [number, number, number, number];
  bgSecondary: [number, number, number, number];
}

interface EditorProps {
  onBackToLibrary(): void;
  onContextMenu(event: any): void;
  onImageSelect?(path: string, event?: any): void;
  transformWrapperRef: any;
}

export default function Editor({ onBackToLibrary, onContextMenu, onImageSelect, transformWrapperRef }: EditorProps) {
  const appSettings = useSettingsStore((s) => s.appSettings);
  const osPlatform = useSettingsStore((s) => s.osPlatform);
  const isFullScreen = useUIStore((s) => s.isFullScreen);
  const activeRightPanel = useUIStore((s) => s.activeRightPanel);
  const isInstantTransition = useUIStore((s) => s.isInstantTransition);
  const lightsOutMode = useUIStore((s) => s.lightsOutMode);
  const setUI = useUIStore((s) => s.setUI);
  const isLoading = useLibraryStore((s) => s.isViewLoading);
  const selectedImage = useEditorStore((s) => s.selectedImage);
  const adjustments = useEditorStore((s) => s.adjustments);
  const isGuidedPerspectiveActive = useEditorStore((s) => s.isGuidedPerspectiveActive);
  const adjustmentsHistory = useEditorStore((s) => s.history);
  const adjustmentsHistoryLabels = useEditorStore((s) => s.historyLabels);
  const adjustmentsHistoryIndex = useEditorStore((s) => s.historyIndex);
  const finalPreviewUrl = useEditorStore((s) => s.finalPreviewUrl);
  const uncroppedAdjustedPreviewUrl = useEditorStore((s) => s.uncroppedAdjustedPreviewUrl);
  const interactivePatch = useEditorStore((s) => s.interactivePatch);
  const showOriginal = useEditorStore((s) => s.showOriginal);
  const compareView = useEditorStore((s) => s.compareView);
  const splitPosition = useEditorStore((s) => s.splitPosition);
  const originalPreview = useEditorStore((s) => s.originalPreview);
  const maskOverlayVisible = useEditorStore((s) => s.maskOverlayVisible);
  const isSliderDragging = useEditorStore((s) => s.isSliderDragging);
  const isMaskShapeDragging = useEditorStore((s) => s.isSliderDragging && s.isMaskShapeDragging);
  const isMaskCanvasDragging = useEditorStore((s) => s.isMaskCanvasDragging);
  const targetZoom = useEditorStore((s) => s.zoom);
  const originalSize = useEditorStore((s) => s.originalSize);
  // Zoom levels count Super Resolution's pixels (`getZoomPixelSize`); the canvas keeps photo pixels.
  const upscaleFactor = useEditorStore((s) => getUpscaleFactor(s.adjustments));
  const upscaleFactorRef = useRef(upscaleFactor);
  upscaleFactorRef.current = upscaleFactor;
  const isRotationActive = useEditorStore((s) => s.isRotationActive);
  const overlayMode = useEditorStore((s) => s.overlayMode);
  const overlayRotation = useEditorStore((s) => s.overlayRotation);
  const isStraightenActive = useEditorStore((s) => s.isStraightenActive);
  const isWbPickerActive = useEditorStore((s) => s.isWbPickerActive);
  const isTargetedAdjustmentActive = useEditorStore((s) => s.targetedAdjustment !== null);
  const liveRotation = useEditorStore((s) => s.liveRotation);
  const brushSettings = useEditorStore((s) => s.brushSettings[brushKindForPanel(activeRightPanel) ?? BrushKind.Mask]);
  const activeMaskContainerId = useEditorStore((s) => s.activeMaskContainerId);
  const activeMaskId = useEditorStore((s) => s.activeMaskId);
  const activeAiPatchContainerId = useEditorStore((s) => s.activeAiPatchContainerId);
  const activeAiSubMaskId = useEditorStore((s) => s.activeAiSubMaskId);
  const isMaskControlHovered = useEditorStore((s) => s.isMaskControlHovered);
  const hoveredMaskItemId = useEditorStore((s) => s.hoveredMaskItemId);
  const hasRenderedFirstFrame = useEditorStore((s) => s.hasRenderedFirstFrame);

  const setEditor = useEditorStore((s) => s.setEditor);
  const undo = useEditorStore((s) => s.undo);
  const redo = useEditorStore((s) => s.redo);
  const goToHistoryIndex = useEditorStore((s) => s.goToHistoryIndex);
  const canUndo = useEditorStore(canUndoEdit);
  const canRedo = adjustmentsHistoryIndex < adjustmentsHistory.length - 1;

  const isAndroid = osPlatform === 'android';

  const { setAdjustments } = useEditorActions();

  const { handleGenerateAiMask, handleQuickErase, handleManualCleanup, makeAiSubMasks } = useAiMasking();

  // A preset or paste brought AI mask parts without bitmaps: make them for this photo (Plan item 90).
  const aiSubMasksToMake = useEditorStore((s) => s.aiSubMasksToMake);
  useEffect(() => {
    if (aiSubMasksToMake.length === 0) return;
    setEditor({ aiSubMasksToMake: [] });
    void makeAiSubMasks(aiSubMasksToMake);
  }, [aiSubMasksToMake]);

  const [crop, setCrop] = useState<Crop | null>(null);
  const prevCropParams = useRef<any>(null);
  const lastValidCropRef = useRef<PercentCrop | null>(null);
  /** The crop when a Crop handle drag started; Ctrl/Cmd then resizes it from its centre. */
  const cropResizeStartRef = useRef<PercentCrop | null>(null);

  const [isMaskHovered, setIsMaskHovered] = useState(false);
  const [isMaskTouchInteracting, setIsMaskTouchInteracting] = useState(false);
  const [isLoaderVisible, setIsLoaderVisible] = useState(false);
  // The overlay image and the hovered mask or component it shows (null: the selected mask), so a
  // hover never shows another request's image while the overlay is switched off.
  const [maskOverlay, setMaskOverlay] = useState<{ url: string | null; hoveredMaskItemId: string | null }>({
    url: null,
    hoveredMaskItemId: null,
  });
  const [transformState, setTransformState] = useState<TransformState>({ scale: 1, positionX: 0, positionY: 0 });

  const viewportRef = useRef<HTMLDivElement>(null);
  const imageContainerRef = useRef<HTMLDivElement>(null);
  /** Compare's Before pane in Side by Side. */
  const originalPaneRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const isInitialMount = useRef(true);
  const transformStateRef = useRef<TransformState>(transformState);
  transformStateRef.current = transformState;
  const [isPanningState, setIsPanningState] = useState(false);
  const isClickAnimating = useRef(false);
  const clickAnimationTime = 250;
  const zoomDebounceTimeoutRef = useRef<number | null>(null);
  const mouseDownPos = useRef<{ x: number; y: number } | null>(null);
  const savedZoomState = useRef<{ scale: number; positionX: number; positionY: number } | null>(null);
  const focalPointRef = useRef({ x: 0.5, y: 0.5 });
  const isTransitioningRef = useRef(false);
  const [toolbarOverflowVisible, setToolbarOverflowVisible] = useState(!isFullScreen);
  const isGeneratingOverlayRef = useRef(false);
  const pendingOverlayRequestRef = useRef<any>(null);
  const animationFrameId = useRef<number | null>(null);
  const physicsFrameId = useRef<number | null>(null);
  const activePointers = useRef<Map<number, { x: number; y: number }>>(new Map());
  const lastPanPos = useRef<{ x: number; y: number } | null>(null);
  const lastPinch = useRef<{ dist: number; midX: number; midY: number } | null>(null);
  const panVelocityHistory = useRef<{ x: number; y: number; t: number }[]>([]);
  const wheelSnapTimeout = useRef<number | null>(null);
  const isMiddleMousePanning = useRef(false);
  const wasPanningDisabledOnDown = useRef(false);

  const prevRenderState = useRef({
    containerLeft: 0,
    containerTop: 0,
    offsetX: 0,
    offsetY: 0,
    width: 0,
    height: 0,
    containerWidth: 0,
    containerHeight: 0,
  });
  const transitionAnchorRef = useRef<{
    active: boolean;
    screenImageLeft: number;
    screenImageTop: number;
    physicalImageWidth: number;
  } | null>(null);
  const wgpuSyncRef = useRef<number | null>(null);
  const lastWgpuTransformRef = useRef<string | null>(null);

  const handleToggleFullScreen = useCallback(() => {
    const currentlyZoomed = targetZoom > 1.01;
    setUI({ isInstantTransition: currentlyZoomed });

    if (isFullScreen) {
      setUI({ isFullScreen: false });
    } else {
      if (selectedImage) setUI({ isFullScreen: true });
    }

    if (currentlyZoomed) {
      setTimeout(() => setUI({ isInstantTransition: false }), 100);
    }
  }, [isFullScreen, selectedImage, targetZoom, setUI]);

  const handleDisplaySizeChange = useCallback(
    (size: RenderSize) => {
      setEditor({ displaySize: { width: size.width, height: size.height } });
      if (size.scale) {
        const baseWidth = size.width / size.scale;
        const baseHeight = size.height / size.scale;
        const newSize = {
          width: baseWidth,
          height: baseHeight,
          offsetX: size.offsetX || 0,
          offsetY: size.offsetY || 0,
          containerWidth: size.containerWidth || 0,
          containerHeight: size.containerHeight || 0,
        };
        setEditor({ baseRenderSize: newSize });
      }
    },
    [setEditor],
  );

  const handleZoomed = useCallback(
    (state: TransformState) => {
      setEditor({ zoom: state.scale });
    },
    [setEditor],
  );

  const handleStraighten = useCallback(
    (angleCorrection: number) => {
      setAdjustments((prev: Adjustments) => {
        const newRotation = (prev.rotation || 0) + angleCorrection;
        return { ...prev, rotation: newRotation };
      });
      setEditor({ isStraightenActive: false });
    },
    [setAdjustments, setEditor],
  );

  const updateSubMaskLocal = useCallback(
    (subMaskId: string, updatedData: any) => {
      setAdjustments((prev: Adjustments) => ({
        ...prev,
        masks: prev.masks.map((c: MaskContainer) => ({
          ...c,
          subMasks: c.subMasks.map((sm: SubMask) => (sm.id === subMaskId ? { ...sm, ...updatedData } : sm)),
        })),
        aiPatches: (prev.aiPatches || []).map((p: AiPatch) => ({
          ...p,
          subMasks: p.subMasks.map((sm: SubMask) => (sm.id === subMaskId ? { ...sm, ...updatedData } : sm)),
        })),
      }));
    },
    [setAdjustments],
  );

  const handleWbPicked = useCallback(() => {}, []);

  useEffect(() => {
    if (isFullScreen) {
      setToolbarOverflowVisible(false);
    } else {
      const timer = setTimeout(() => {
        setToolbarOverflowVisible(true);
      }, 300);
      return () => clearTimeout(timer);
    }
  }, [isFullScreen]);

  const isCropping = activeRightPanel === Panel.Crop;
  const isMasking = activeRightPanel === Panel.Masks;
  const isAiEditing = activeRightPanel === Panel.Ai;

  // Compare and Show Original pause in Crop and while guides are drawn, where the edit shows its
  // whole frame; their Before photo shows once it is rendered for this photo
  // (`useImageProcessing`). Side by Side keeps its layout meanwhile, so nothing jumps.
  const isBeforeAllowed = !isCropping && !isGuidedPerspectiveActive;
  const isBeforeReady = isBeforeAllowed && !!selectedImage && originalPreview?.path === selectedImage.path;
  const isSideBySide = isBeforeAllowed && compareView === 'sideBySide';
  const activeCompareView: CompareView = isBeforeReady ? compareView : 'off';
  const isOriginalShown = isBeforeReady && showOriginal;

  const getOriginalPaneShift = useCallback(
    () =>
      (imageContainerRef.current?.getBoundingClientRect().left ?? 0) -
      (originalPaneRef.current?.getBoundingClientRect().left ?? 0),
    [],
  );

  const croppedDimensions = useMemo<ImageDimensions | null>(() => {
    if (!selectedImage?.width || !selectedImage?.height) {
      return null;
    }
    // Guides are drawn on the whole frame, which the preview then shows uncropped.
    if (adjustments.crop && !isGuidedPerspectiveActive) {
      return { width: adjustments.crop.width, height: adjustments.crop.height } as ImageDimensions;
    }
    if (selectedImage) {
      const orientationSteps = adjustments.orientationSteps || 0;
      const isSwapped = orientationSteps === 1 || orientationSteps === 3;
      const width = isSwapped ? selectedImage.height : selectedImage.width;
      const height = isSwapped ? selectedImage.width : selectedImage.height;
      return { width, height } as ImageDimensions;
    }
    return null;
  }, [selectedImage, adjustments.crop, adjustments.orientationSteps, isGuidedPerspectiveActive]);

  // Fit leaves room for the Lights Out border, which is drawn outside the photo and clipped to the stage.
  const lightsOutBorderInset = lightsOutBorderWidthIn(
    lightsOutMode,
    normalizeLightsOutBorderWidth(appSettings?.lightsOutBorderWidth),
  );
  const imageRenderSize = useImageRenderSize(
    imageContainerRef,
    croppedDimensions,
    lightsOutBorderInset,
    selectedImage?.path,
  );
  const imageRenderSizeRef = useRef(imageRenderSize);
  imageRenderSizeRef.current = imageRenderSize;

  const isNativePhotoShown =
    appSettings?.useWgpuRenderer !== false && !!selectedImage?.isReady && hasRenderedFirstFrame;
  const canHoldPhoto = appSettings?.useWgpuRenderer !== false && !(isCropping && uncroppedAdjustedPreviewUrl);
  const photoRect = useMemo<PhotoRect | null>(() => {
    if (imageRenderSize.width <= 0 || imageRenderSize.height <= 0) return null;
    const { positionX, positionY, scale } = transformState;
    return {
      left: positionX + imageRenderSize.offsetX * scale,
      top: positionY + imageRenderSize.offsetY * scale,
      width: imageRenderSize.width * scale,
      height: imageRenderSize.height * scale,
    };
  }, [imageRenderSize, transformState]);
  const { heldRect, phase: photoSwapPhase } = usePhotoSwap(
    selectedImage?.path ?? null,
    isNativePhotoShown,
    canHoldPhoto,
    photoRect,
  );
  const isPreviousPhotoHeld = isPhotoHeld(photoSwapPhase);

  const transformConfig = useMemo(() => {
    if (!selectedImage || !imageRenderSize.scale || !originalSize) {
      return { minScale: 0.1, maxScale: 20 };
    }

    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    const scaleFor100Percent = upscaleFactor / imageRenderSize.scale;

    const minScale = (0.1 / dpr) * scaleFor100Percent;
    const maxScale = (2.0 / dpr) * scaleFor100Percent;

    return {
      minScale: Math.max(0.1, minScale),
      maxScale: Math.max(20, maxScale),
    };
  }, [selectedImage, imageRenderSize.scale, originalSize, upscaleFactor]);

  const minScaleRef = useRef(transformConfig.minScale);
  const maxScaleRef = useRef(transformConfig.maxScale);

  useEffect(() => {
    minScaleRef.current = transformConfig.minScale;
    maxScaleRef.current = transformConfig.maxScale;
  }, [transformConfig.minScale, transformConfig.maxScale]);

  const getTransformBounds = useCallback((scale: number) => {
    const container = imageContainerRef.current;
    if (!container) return { minX: 0, maxX: 0, minY: 0, maxY: 0 };

    const cw = container.clientWidth;
    const ch = container.clientHeight;
    const scaledW = cw * scale;
    const scaledH = ch * scale;

    let minX, maxX, minY, maxY;

    if (scaledW <= cw) {
      minX = maxX = (cw - scaledW) / 2;
    } else {
      minX = cw - scaledW;
      maxX = 0;
    }

    if (scaledH <= ch) {
      minY = maxY = (ch - scaledH) / 2;
    } else {
      minY = ch - scaledH;
      maxY = 0;
    }

    return { minX, maxX, minY, maxY };
  }, []);

  const clampToBounds = useCallback(
    (x: number, y: number, scale: number) => {
      const safeScale = Math.min(
        Math.max(Number.isFinite(scale) ? scale : 1, minScaleRef.current),
        maxScaleRef.current,
      );

      const bounds = getTransformBounds(safeScale);

      const safeX = Number.isFinite(x) ? x : 0;
      const safeY = Number.isFinite(y) ? y : 0;

      const newX = Math.min(Math.max(safeX, bounds.minX), bounds.maxX);
      const newY = Math.min(Math.max(safeY, bounds.minY), bounds.maxY);

      return { x: newX, y: newY, scale: safeScale };
    },
    [getTransformBounds],
  );

  const applyTransform = useCallback(
    (x: number, y: number, scale: number) => {
      transformStateRef.current = { positionX: x, positionY: y, scale };
      setTransformState({ scale, positionX: x, positionY: y });

      if (contentRef.current) {
        contentRef.current.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
      }

      if (!isTransitioningRef.current) {
        if (scale > 1.01) {
          const container = imageContainerRef.current;
          if (container) {
            const cw = container.offsetWidth;
            const ch = container.offsetHeight;
            focalPointRef.current = {
              x: (cw / 2 - x) / (cw * scale),
              y: (ch / 2 - y) / (ch * scale),
            };
          }
        } else {
          focalPointRef.current = { x: 0.5, y: 0.5 };
        }
      }

      if (zoomDebounceTimeoutRef.current) clearTimeout(zoomDebounceTimeoutRef.current);
      zoomDebounceTimeoutRef.current = window.setTimeout(() => {
        handleZoomed({ scale, positionX: x, positionY: y });
      }, 100);
    },
    [handleZoomed],
  );

  const animateTransform = useCallback(
    (targetX: number, targetY: number, targetScale: number, duration: number) => {
      if (physicsFrameId.current) cancelAnimationFrame(physicsFrameId.current);

      const startX = transformStateRef.current.positionX;
      const startY = transformStateRef.current.positionY;
      const startScale = transformStateRef.current.scale;
      const boundedTarget = clampToBounds(targetX, targetY, targetScale);

      const startTime = performance.now();

      const step = (currentTime: number) => {
        const elapsed = currentTime - startTime;
        const progress = Math.min(elapsed / duration, 1);
        const easeProgress = 1 - Math.pow(1 - progress, 3);

        const currX = startX + (boundedTarget.x - startX) * easeProgress;
        const currY = startY + (boundedTarget.y - startY) * easeProgress;
        const currScale = startScale + (boundedTarget.scale - startScale) * easeProgress;

        applyTransform(currX, currY, currScale);

        if (progress < 1) {
          animationFrameId.current = requestAnimationFrame(step);
        }
      };

      if (animationFrameId.current) cancelAnimationFrame(animationFrameId.current);
      animationFrameId.current = requestAnimationFrame(step);
    },
    [applyTransform, clampToBounds],
  );

  const startPhysicsLoop = useCallback(
    (initialVx: number, initialVy: number) => {
      if (physicsFrameId.current) cancelAnimationFrame(physicsFrameId.current);
      if (animationFrameId.current) cancelAnimationFrame(animationFrameId.current);

      let vx = initialVx;
      let vy = initialVy;
      let lastTime = performance.now();

      const step = (time: number) => {
        const dt = Math.min(time - lastTime, 32);
        lastTime = time;

        let { positionX: x, positionY: y, scale } = transformStateRef.current;
        const bounds = getTransformBounds(scale);

        x += vx * dt;
        y += vy * dt;

        const decay = Math.pow(0.994, dt);
        vx *= decay;
        vy *= decay;

        let outOfBounds = false;
        if (x > bounds.maxX || x < bounds.minX || y > bounds.maxY || y < bounds.minY) {
          outOfBounds = true;
        }

        if (outOfBounds) {
          vx *= 0.5;
          vy *= 0.5;

          const correction = 0.15;
          if (x > bounds.maxX) x += (bounds.maxX - x) * correction;
          else if (x < bounds.minX) x += (bounds.minX - x) * correction;

          if (y > bounds.maxY) y += (bounds.maxY - y) * correction;
          else if (y < bounds.minY) y += (bounds.minY - y) * correction;
        }

        applyTransform(x, y, scale);

        const speed = Math.hypot(vx, vy);

        if (speed < 0.02 && !outOfBounds) {
          const finalPos = clampToBounds(x, y, scale);
          if (Math.abs(x - finalPos.x) > 0.05 || Math.abs(y - finalPos.y) > 0.05) {
            applyTransform(finalPos.x, finalPos.y, scale);
          }
          return;
        }

        if (outOfBounds && speed < 0.05 && Math.abs(vx) < 0.05 && Math.abs(vy) < 0.05) {
          const dist = Math.max(
            x > bounds.maxX ? x - bounds.maxX : x < bounds.minX ? bounds.minX - x : 0,
            y > bounds.maxY ? y - bounds.maxY : y < bounds.minY ? bounds.minY - y : 0,
          );
          if (dist < 0.5) {
            const finalPos = clampToBounds(x, y, scale);
            applyTransform(finalPos.x, finalPos.y, scale);
            return;
          }
        }

        physicsFrameId.current = requestAnimationFrame(step);
      };
      physicsFrameId.current = requestAnimationFrame(step);
    },
    [applyTransform, getTransformBounds, clampToBounds],
  );

  const zoomToCenter = useCallback(
    (newScale: number, duration: number) => {
      const container = imageContainerRef.current;
      if (!container) return;
      const cw = container.clientWidth;
      const ch = container.clientHeight;
      const centerX = cw / 2;
      const centerY = ch / 2;

      const ratio = newScale / transformStateRef.current.scale;
      const newX = centerX - (centerX - transformStateRef.current.positionX) * ratio;
      const newY = centerY - (centerY - transformStateRef.current.positionY) * ratio;

      if (duration > 0) {
        animateTransform(newX, newY, newScale, duration);
      } else {
        const bounded = clampToBounds(newX, newY, newScale);
        applyTransform(bounded.x, bounded.y, bounded.scale);
      }
    },
    [animateTransform, applyTransform, clampToBounds],
  );

  useImperativeHandle(
    transformWrapperRef,
    () => ({
      zoomIn: (factor: number, time?: number) => {
        zoomToCenter(transformStateRef.current.scale * Math.exp(factor), time || 0);
      },
      zoomOut: (factor: number, time?: number) => {
        zoomToCenter(transformStateRef.current.scale * Math.exp(-factor), time || 0);
      },
      resetTransform: (time?: number) => {
        if (time) animateTransform(0, 0, 1, time);
        else applyTransform(0, 0, 1);
      },
      setTransform: (x: number, y: number, scale: number, time?: number) => {
        if (time && time > 0) animateTransform(x, y, scale, time);
        else {
          const bounded = clampToBounds(x, y, scale);
          applyTransform(bounded.x, bounded.y, bounded.scale);
        }
      },
      instance: {
        wrapperComponent: imageContainerRef.current,
        contentComponent: contentRef.current,
        get transformState() {
          return transformStateRef.current;
        },
      },
    }),
    [animateTransform, applyTransform, clampToBounds, zoomToCenter],
  );

  useEffect(() => {
    if (!transformWrapperRef.current || !targetZoom || targetZoom <= 0) return;

    const currentScale = transformStateRef.current.scale || 1;
    if (Math.abs(currentScale - targetZoom) < 0.001) return;

    const animationTime = 200;
    if (targetZoom > currentScale) {
      transformWrapperRef.current.zoomIn(Math.log(targetZoom / currentScale), animationTime);
    } else {
      transformWrapperRef.current.zoomOut(Math.log(currentScale / targetZoom), animationTime);
    }
  }, [targetZoom, transformWrapperRef]);

  const activeSubMask = useMemo(() => {
    if (isMasking && activeMaskId) {
      const container = adjustments.masks.find((c: MaskContainer) =>
        c.subMasks.some((sm: SubMask) => sm.id === activeMaskId),
      );
      return container?.subMasks.find((sm) => sm.id === activeMaskId);
    }
    if (isAiEditing && activeAiSubMaskId) {
      const container = adjustments.aiPatches.find((c: AiPatch) =>
        c.subMasks.some((sm: SubMask) => sm.id === activeAiSubMaskId),
      );
      return container?.subMasks?.find((sm: SubMask) => sm.id === activeAiSubMaskId);
    }
    return null;
  }, [adjustments.masks, adjustments.aiPatches, activeMaskId, activeAiSubMaskId, isMasking, isAiEditing]);

  // A depth mask with a map picks its range by click (`ImageCanvas` `isDepthPickActive`).
  const isDepthPicking = activeSubMask?.type === Mask.AiDepth && !!activeSubMask.parameters?.maskDataBase64;

  const isPanningDisabled =
    isMaskHovered ||
    isMaskTouchInteracting ||
    isCropping ||
    (isMasking &&
      (activeSubMask?.type === Mask.Brush ||
        activeSubMask?.type === Mask.Flow ||
        activeSubMask?.type === Mask.AiSubject ||
        activeSubMask?.type === Mask.Color ||
        activeSubMask?.type === Mask.Luminance ||
        isDepthPicking ||
        activeSubMask?.parameters?.isInitialDraw)) ||
    (isAiEditing &&
      (activeSubMask?.type === Mask.Brush ||
        activeSubMask?.type === Mask.Flow ||
        activeSubMask?.type === Mask.Clone ||
        activeSubMask?.type === Mask.Heal ||
        activeSubMask?.type === Mask.AiSubject ||
        activeSubMask?.type === Mask.QuickEraser ||
        activeSubMask?.type === Mask.Color ||
        activeSubMask?.type === Mask.Luminance ||
        isDepthPicking ||
        activeSubMask?.parameters?.isInitialDraw)) ||
    isWbPickerActive ||
    isTargetedAdjustmentActive;

  /**
   * Crop panel geometry for Ctrl/Cmd reframing: the oriented image size, rotation, current pixel crop,
   * and the on-screen rectangle of the uncropped photo (the crop frame's coordinate space).
   */
  const getCropGeometry = useCallback(() => {
    if (!selectedImage?.width || !selectedImage?.height) return null;
    const orientationSteps = adjustments.orientationSteps || 0;
    const { width, height } = getOrientedDimensions(selectedImage.width, selectedImage.height, orientationSteps);
    const rotation = liveRotation ?? (adjustments.rotation || 0);
    const crop =
      adjustments.crop ??
      calculateCenteredCrop(
        selectedImage.width,
        selectedImage.height,
        orientationSteps,
        adjustments.aspectRatio || width / height,
        rotation,
      );
    const frame = imageContainerRef.current?.querySelector<HTMLElement>('.ReactCrop')?.getBoundingClientRect();
    if (!crop || !frame?.width || !frame?.height) return null;
    return { width, height, rotation, crop, frame };
  }, [
    selectedImage,
    adjustments.orientationSteps,
    adjustments.rotation,
    adjustments.crop,
    adjustments.aspectRatio,
    liveRotation,
  ]);

  const setPixelCrop = useCallback(
    (crop: Crop) =>
      setAdjustments((prev: Adjustments) => ({
        ...prev,
        crop: {
          unit: 'px',
          x: Math.ceil(crop.x),
          y: Math.ceil(crop.y),
          width: Math.floor(crop.width),
          height: Math.floor(crop.height),
        },
      })),
    [setAdjustments],
  );

  // In Crop: remember where a handle drag starts (Ctrl/Cmd resizes from the centre), and let a
  // Ctrl/Cmd drag on the photo outside the frame move the frame instead of drawing a new one.
  const handleCropPointerDownCapture = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!isCropping || e.button !== 0) return;
      const target = e.target as HTMLElement;
      cropResizeStartRef.current = target.closest('[data-ord]') ? lastValidCropRef.current : null;

      // On macOS Ctrl+click opens the context menu, so Cmd is the modifier there.
      const isModifierDown = e.metaKey || (e.ctrlKey && osPlatform !== 'macos');
      if (!isModifierDown || !target.closest('.ReactCrop') || target.closest('.ReactCrop__crop-selection')) return;
      const geometry = getCropGeometry();
      if (!geometry) return;
      e.preventDefault();
      e.stopPropagation();

      const { width, height, rotation, crop, frame } = geometry;
      const { pointerId, clientX: startX, clientY: startY } = e;
      const handleMove = (moveEvent: PointerEvent) => {
        if (moveEvent.pointerId !== pointerId) return;
        const dx = ((moveEvent.clientX - startX) / frame.width) * width;
        const dy = ((moveEvent.clientY - startY) / frame.height) * height;
        setPixelCrop(moveCropInsideBounds(crop, dx, dy, width, height, rotation));
      };
      const handleUp = (upEvent: PointerEvent) => {
        if (upEvent.pointerId !== pointerId) return;
        window.removeEventListener('pointermove', handleMove);
        window.removeEventListener('pointerup', handleUp);
        window.removeEventListener('pointercancel', handleUp);
      };
      window.addEventListener('pointermove', handleMove);
      window.addEventListener('pointerup', handleUp);
      window.addEventListener('pointercancel', handleUp);
    },
    [isCropping, osPlatform, getCropGeometry, setPixelCrop],
  );

  useEffect(() => {
    const clearCropResizeStart = () => {
      cropResizeStartRef.current = null;
    };
    window.addEventListener('pointerup', clearCropResizeStart);
    window.addEventListener('pointercancel', clearCropResizeStart);
    return () => {
      window.removeEventListener('pointerup', clearCropResizeStart);
      window.removeEventListener('pointercancel', clearCropResizeStart);
    };
  }, []);

  useEffect(() => {
    const container = imageContainerRef.current;
    if (!container) return;

    const handleNativeWheel = (e: WheelEvent) => {
      e.preventDefault();
      if (animationFrameId.current) cancelAnimationFrame(animationFrameId.current);
      if (physicsFrameId.current) cancelAnimationFrame(physicsFrameId.current);

      // Ctrl/Cmd+scroll in Crop zooms the crop frame around the pointer. The key state comes from
      // the key events, because a trackpad pinch also sends wheel events with ctrlKey set.
      if (isCropping && isCtrlKeyDown()) {
        const geometry = getCropGeometry();
        if (geometry) {
          const { width, height, rotation, crop, frame } = geometry;
          const delta = e.deltaY !== 0 ? e.deltaY : e.deltaX;
          const originX = ((e.clientX - frame.left) / frame.width) * width;
          const originY = ((e.clientY - frame.top) / frame.height) * height;
          setPixelCrop(
            zoomCrop(crop, delta > 0 ? 1.05 : 0.95, width, height, rotation, adjustments.aspectRatio, originX, originY),
          );
        }
        return;
      }

      const isPinch = e.ctrlKey;

      const isTrackpad = appSettings?.canvasInputMode === 'trackpad';
      let zoomSpeedMult = appSettings?.zoomSpeedMultiplier ?? 1.0;

      if (isTrackpad) {
        zoomSpeedMult *= 5;
      }

      const isZoomIntent = isPinch || (!isTrackpad && !e.shiftKey && !e.altKey);

      if (isZoomIntent) {
        const rect = container.getBoundingClientRect();
        const mouseX = e.clientX - rect.left;
        const mouseY = e.clientY - rect.top;

        const delta = e.deltaY !== 0 ? e.deltaY : e.deltaX;
        const zoomSensitivity = 0.002 * zoomSpeedMult;
        const exponent = delta * zoomSensitivity;

        let newScale = transformStateRef.current.scale * Math.exp(-exponent);
        newScale = Math.max(minScaleRef.current, Math.min(maxScaleRef.current, newScale));

        const ratio = newScale / transformStateRef.current.scale;
        const newX = mouseX - (mouseX - transformStateRef.current.positionX) * ratio;
        const newY = mouseY - (mouseY - transformStateRef.current.positionY) * ratio;

        const bounded = clampToBounds(newX, newY, newScale);
        applyTransform(bounded.x, bounded.y, bounded.scale);
      } else {
        if (transformStateRef.current.scale <= 1.01) return;

        const { positionX: curX, positionY: curY, scale } = transformStateRef.current;
        const bounds = getTransformBounds(scale);

        let dx = e.deltaX;
        let dy = e.deltaY;

        if (!isTrackpad) {
          if (e.shiftKey && e.altKey) {
            dx = e.deltaY !== 0 ? e.deltaY : e.deltaX;
            dy = dx;
          } else if (e.shiftKey) {
            dx = e.deltaY !== 0 ? e.deltaY : e.deltaX;
            dy = 0;
          } else if (e.altKey) {
            dx = 0;
            dy = e.deltaY !== 0 ? e.deltaY : e.deltaX;
          }
        }

        let newX = curX - dx;
        let newY = curY - dy;

        const resistance = 0.5;

        if (newX > bounds.maxX) newX = bounds.maxX + (newX - bounds.maxX) * resistance;
        else if (newX < bounds.minX) newX = bounds.minX + (newX - bounds.minX) * resistance;

        if (newY > bounds.maxY) newY = bounds.maxY + (newY - bounds.maxY) * resistance;
        else if (newY < bounds.minY) newY = bounds.minY + (newY - bounds.minY) * resistance;

        applyTransform(newX, newY, scale);

        if (wheelSnapTimeout.current) clearTimeout(wheelSnapTimeout.current);
        wheelSnapTimeout.current = window.setTimeout(() => {
          startPhysicsLoop(0, 0);
        }, 150);
      }
    };

    const originalPane = originalPaneRef.current;
    const handleOriginalPaneWheel = (e: WheelEvent) => handleNativeWheel(withClientXShift(e, getOriginalPaneShift()));

    container.addEventListener('wheel', handleNativeWheel, { passive: false });
    originalPane?.addEventListener('wheel', handleOriginalPaneWheel, { passive: false });
    return () => {
      container.removeEventListener('wheel', handleNativeWheel);
      originalPane?.removeEventListener('wheel', handleOriginalPaneWheel);
    };
  }, [
    isSideBySide,
    getOriginalPaneShift,
    applyTransform,
    clampToBounds,
    getTransformBounds,
    startPhysicsLoop,
    appSettings?.canvasInputMode,
    appSettings?.zoomSpeedMultiplier,
    isCropping,
    getCropGeometry,
    setPixelCrop,
    adjustments.aspectRatio,
  ]);

  const handlePointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      wasPanningDisabledOnDown.current = isPanningDisabled;

      if (e.pointerType === 'mouse' && e.button !== 0 && e.button !== 1) return;

      const isMiddleClick = e.pointerType === 'mouse' && e.button === 1;

      if (isPanningDisabled && !isMiddleClick) return;

      if (isMiddleClick) {
        isMiddleMousePanning.current = true;
      }

      if (animationFrameId.current) cancelAnimationFrame(animationFrameId.current);
      if (physicsFrameId.current) cancelAnimationFrame(physicsFrameId.current);

      panVelocityHistory.current = [];
      mouseDownPos.current = { x: e.clientX, y: e.clientY };
      activePointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });

      if (activePointers.current.size === 1) {
        lastPanPos.current = { x: e.clientX, y: e.clientY };
        setIsPanningState(true);
      } else if (activePointers.current.size === 2) {
        const pts = Array.from(activePointers.current.values());
        lastPinch.current = {
          dist: Math.hypot(pts[0].x - pts[1].x, pts[0].y - pts[1].y),
          midX: (pts[0].x + pts[1].x) / 2,
          midY: (pts[0].y + pts[1].y) / 2,
        };
      }

      if (e.pointerType === 'mouse') e.currentTarget.setPointerCapture(e.pointerId);
    },
    [isPanningDisabled],
  );

  useEffect(() => {
    if (!isPanningDisabled) return;
    if (isMiddleMousePanning.current) return;

    activePointers.current.clear();
    lastPanPos.current = null;
    lastPinch.current = null;
    panVelocityHistory.current = [];
    mouseDownPos.current = null;
    setIsPanningState(false);
  }, [isPanningDisabled]);

  const handlePointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!activePointers.current.has(e.pointerId)) return;
      activePointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });

      const canPan = !isPanningDisabled || isMiddleMousePanning.current;

      if (activePointers.current.size === 1 && lastPanPos.current && isPanningState && canPan) {
        panVelocityHistory.current.push({ x: e.clientX, y: e.clientY, t: performance.now() });
        if (panVelocityHistory.current.length > 6) panVelocityHistory.current.shift();

        let dx = e.clientX - lastPanPos.current.x;
        let dy = e.clientY - lastPanPos.current.y;
        lastPanPos.current = { x: e.clientX, y: e.clientY };

        const bounds = getTransformBounds(transformStateRef.current.scale);
        let curX = transformStateRef.current.positionX;
        let curY = transformStateRef.current.positionY;

        if (curX < bounds.minX && dx < 0) dx *= 0.35;
        if (curX > bounds.maxX && dx > 0) dx *= 0.35;
        if (curY < bounds.minY && dy < 0) dy *= 0.35;
        if (curY > bounds.maxY && dy > 0) dy *= 0.35;

        applyTransform(curX + dx, curY + dy, transformStateRef.current.scale);
      } else if (activePointers.current.size === 2 && lastPinch.current) {
        const pts = Array.from(activePointers.current.values());
        const dist = Math.hypot(pts[0].x - pts[1].x, pts[0].y - pts[1].y);
        const midX = (pts[0].x + pts[1].x) / 2;
        const midY = (pts[0].y + pts[1].y) / 2;

        const distDelta = dist / lastPinch.current.dist;
        let newScale = transformStateRef.current.scale * distDelta;
        newScale = Math.max(minScaleRef.current, Math.min(maxScaleRef.current, newScale));

        const rect = imageContainerRef.current?.getBoundingClientRect();
        if (rect) {
          const mouseX = midX - rect.left;
          const mouseY = midY - rect.top;
          const ratio = newScale / transformStateRef.current.scale;

          const panX = midX - lastPinch.current.midX;
          const panY = midY - lastPinch.current.midY;

          let newX = mouseX - (mouseX - transformStateRef.current.positionX) * ratio + panX;
          let newY = mouseY - (mouseY - transformStateRef.current.positionY) * ratio + panY;

          const bounded = clampToBounds(newX, newY, newScale);
          applyTransform(bounded.x, bounded.y, bounded.scale);
        }

        lastPinch.current = { dist, midX, midY };
      }
    },
    [applyTransform, clampToBounds, getTransformBounds, isPanningDisabled, isPanningState],
  );

  const handlePointerUp = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      activePointers.current.delete(e.pointerId);

      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }

      if (activePointers.current.size === 1) {
        const pts = Array.from(activePointers.current.values());
        lastPanPos.current = { x: pts[0].x, y: pts[0].y };
        lastPinch.current = null;
      } else if (activePointers.current.size === 0) {
        lastPanPos.current = null;
        lastPinch.current = null;
        setIsPanningState(false);
        isMiddleMousePanning.current = false;

        let vx = 0,
          vy = 0;
        const history = panVelocityHistory.current;
        if (history.length > 1) {
          const first = history[0];
          const last = history[history.length - 1];
          const dt = last.t - first.t;
          if (dt > 0 && performance.now() - last.t < 50) {
            vx = (last.x - first.x) / dt;
            vy = (last.y - first.y) / dt;
          }
        }

        const { positionX, positionY, scale } = transformStateRef.current;
        const bounds = getTransformBounds(scale);
        const outOfBounds =
          positionX > bounds.maxX || positionX < bounds.minX || positionY > bounds.maxY || positionY < bounds.minY;

        if (Math.abs(vx) > 0.05 || Math.abs(vy) > 0.05 || outOfBounds) {
          startPhysicsLoop(vx, vy);
        }
      }
    },
    [getTransformBounds, startPhysicsLoop],
  );

  const handleClick = useCallback(
    (e: React.MouseEvent) => {
      if (e.button !== 0) return;
      if (isPanningDisabled || wasPanningDisabledOnDown.current) return;

      if (mouseDownPos.current) {
        const dx = Math.abs(e.clientX - mouseDownPos.current.x);
        const dy = Math.abs(e.clientY - mouseDownPos.current.y);
        if (dx > 5 || dy > 5) return;
      }

      const currentScale = transformStateRef.current.scale;

      if (isClickAnimating.current || currentScale > 1.01) {
        if (!isClickAnimating.current && currentScale > 1.01) {
          savedZoomState.current = {
            scale: currentScale,
            positionX: transformStateRef.current.positionX,
            positionY: transformStateRef.current.positionY,
          };
        }
        animateTransform(0, 0, 1, clickAnimationTime);
        isClickAnimating.current = false;
      } else {
        isClickAnimating.current = true;
        setTimeout(() => {
          isClickAnimating.current = false;
        }, clickAnimationTime + 50);

        const container = imageContainerRef.current;
        if (!container) return;

        const currentPositionX = transformStateRef.current.positionX;
        const currentPositionY = transformStateRef.current.positionY;

        const rect = container.getBoundingClientRect();
        const mouseX = e.clientX - rect.left;
        const mouseY = e.clientY - rect.top;

        let zoomTarget = Math.min(currentScale * 2, maxScaleRef.current);
        if (appSettings?.zoomPhotoToPixelClick ?? false) {
          const scaleFor100Percent = imageRenderSizeRef.current.scale
            ? upscaleFactorRef.current / imageRenderSizeRef.current.scale
            : 1;
          zoomTarget = Math.min(scaleFor100Percent, maxScaleRef.current);
        } else {
          zoomTarget = savedZoomState.current ? savedZoomState.current.scale : zoomTarget;
        }
        const ratio = zoomTarget / currentScale;

        const newPositionX = mouseX - (mouseX - currentPositionX) * ratio;
        const newPositionY = mouseY - (mouseY - currentPositionY) * ratio;

        animateTransform(newPositionX, newPositionY, zoomTarget, clickAnimationTime);
      }
    },
    [
      isCropping,
      isMasking,
      isAiEditing,
      isWbPickerActive,
      isTargetedAdjustmentActive,
      animateTransform,
      appSettings?.zoomPhotoToPixelClick,
    ],
  );

  useEffect(() => {
    if (isInitialMount.current) {
      isInitialMount.current = false;
      return;
    }
    if (showOriginal) {
      setEditor({ showOriginal: false });
    }
  }, [adjustments, setEditor]);

  useEffect(() => {
    if (!isMasking && !isAiEditing) {
      setIsMaskTouchInteracting(false);
    }
  }, [isMasking, isAiEditing]);

  const hasDisplayableImage = finalPreviewUrl || selectedImage?.thumbnailUrl;
  const showSpinner = isLoading && !hasDisplayableImage;

  useLayoutEffect(() => {
    const container = imageContainerRef.current;
    if (!container || imageRenderSize.width === 0) return;

    const currentRect = container.getBoundingClientRect();
    const scaleOld = transformStateRef.current.scale;
    const posOldX = transformStateRef.current.positionX;
    const posOldY = transformStateRef.current.positionY;

    if (isInstantTransition && !transitionAnchorRef.current && scaleOld > 1.01) {
      transitionAnchorRef.current = {
        active: true,
        screenImageLeft: prevRenderState.current.containerLeft + posOldX + prevRenderState.current.offsetX * scaleOld,
        screenImageTop: prevRenderState.current.containerTop + posOldY + prevRenderState.current.offsetY * scaleOld,
        physicalImageWidth: prevRenderState.current.width * scaleOld,
      };
    }

    if (!isInstantTransition && transitionAnchorRef.current) {
      transitionAnchorRef.current = null;
    }

    if (transitionAnchorRef.current && transitionAnchorRef.current.active) {
      const anchor = transitionAnchorRef.current;

      const scaleNew = anchor.physicalImageWidth / imageRenderSize.width;

      const posNewX = anchor.screenImageLeft - currentRect.left - imageRenderSize.offsetX * scaleNew;
      const posNewY = anchor.screenImageTop - currentRect.top - imageRenderSize.offsetY * scaleNew;

      if (
        Math.abs(scaleNew - scaleOld) > 0.001 ||
        Math.abs(posNewX - posOldX) > 0.5 ||
        Math.abs(posNewY - posOldY) > 0.5
      ) {
        applyTransform(posNewX, posNewY, scaleNew);
      }
    } else {
      // The stage changed size without a transition (Compare's Side by Side on or off): a zoomed
      // photo keeps its zoom on screen and the point at the stage's centre.
      const prev = prevRenderState.current;
      const containerResized =
        Math.abs(prev.containerWidth - imageRenderSize.containerWidth) > 0.5 ||
        Math.abs(prev.containerHeight - imageRenderSize.containerHeight) > 0.5;

      if (containerResized && prev.width > 0 && prev.height > 0 && scaleOld > 1.01) {
        const imgX = ((prev.containerWidth / 2 - posOldX) / scaleOld - prev.offsetX) / prev.width;
        const imgY = ((prev.containerHeight / 2 - posOldY) / scaleOld - prev.offsetY) / prev.height;
        const scaleNew = Math.max(1, (scaleOld * prev.width) / imageRenderSize.width);
        const posNewX =
          imageRenderSize.containerWidth / 2 - (imageRenderSize.offsetX + imgX * imageRenderSize.width) * scaleNew;
        const posNewY =
          imageRenderSize.containerHeight / 2 - (imageRenderSize.offsetY + imgY * imageRenderSize.height) * scaleNew;
        const bounded = clampToBounds(posNewX, posNewY, scaleNew);
        applyTransform(bounded.x, bounded.y, bounded.scale);
      }
    }

    prevRenderState.current = {
      containerLeft: currentRect.left,
      containerTop: currentRect.top,
      offsetX: imageRenderSize.offsetX,
      offsetY: imageRenderSize.offsetY,
      width: imageRenderSize.width,
      height: imageRenderSize.height,
      containerWidth: imageRenderSize.containerWidth,
      containerHeight: imageRenderSize.containerHeight,
    };
  }, [isFullScreen, imageRenderSize, isInstantTransition, applyTransform, clampToBounds]);

  useEffect(() => {
    const timer = setTimeout(() => {
      if (handleDisplaySizeChange && imageRenderSize.width > 0) {
        const currentDisplaySize = {
          width: imageRenderSize.width * transformState.scale,
          height: imageRenderSize.height * transformState.scale,
          scale: transformState.scale,
          offsetX: imageRenderSize.offsetX,
          offsetY: imageRenderSize.offsetY,
          containerWidth: imageContainerRef.current?.clientWidth || 0,
          containerHeight: imageContainerRef.current?.clientHeight || 0,
        };
        handleDisplaySizeChange(currentDisplaySize);
      }
    }, 100);
    return () => clearTimeout(timer);
  }, [imageRenderSize, transformState.scale, handleDisplaySizeChange]);

  const processOverlayQueue = useCallback(async () => {
    if (isGeneratingOverlayRef.current || !pendingOverlayRequestRef.current) return;

    const { maskDef, renderSize, jsAdjustments, hoveredMaskItemId } = pendingOverlayRequestRef.current;
    pendingOverlayRequestRef.current = null;
    const showOverlay = (url: string | null) => setMaskOverlay({ url, hoveredMaskItemId });

    if (!maskDef || !maskDef.visible || renderSize.width === 0) {
      showOverlay(null);
      return;
    }

    isGeneratingOverlayRef.current = true;
    try {
      const cropOffset = [jsAdjustments.crop?.x || 0, jsAdjustments.crop?.y || 0];

      const { patchesSentToBackend } = useEditorStore.getState();

      const strippedAdjustments = stripSentMaskData(jsAdjustments, patchesSentToBackend);
      const strippedMaskDef = Array.isArray(maskDef.subMasks)
        ? { ...maskDef, subMasks: stripSentSubMasks(maskDef.subMasks, patchesSentToBackend) }
        : maskDef;

      const dataUrl: string = await invoke(Invokes.GenerateMaskOverlay, {
        cropOffset,
        height: Math.round(renderSize.height),
        maskDef: strippedMaskDef,
        scale: renderSize.scale,
        width: Math.round(renderSize.width),
        jsAdjustments: strippedAdjustments,
      });

      showOverlay(dataUrl || null);
    } catch (e) {
      console.error('Failed to generate live mask overlay:', e);
      showOverlay(null);
    } finally {
      isGeneratingOverlayRef.current = false;
      if (pendingOverlayRequestRef.current) {
        requestAnimationFrame(processOverlayQueue);
      }
    }
  }, []);

  const requestMaskOverlay = useCallback(
    (maskDef: any, renderSize: any, currentAdjustments: any, hoveredMaskItemId: string | null = null) => {
      pendingOverlayRequestRef.current = { maskDef, renderSize, jsAdjustments: currentAdjustments, hoveredMaskItemId };
      processOverlayQueue();
    },
    [processOverlayQueue],
  );

  const handleLiveMaskPreview = useCallback(
    (maskDef: any) => {
      if (useEditorStore.getState().isMaskCanvasDragging) return;
      let normalizedDef = maskDef;
      if (maskDef && !maskDef.adjustments) {
        normalizedDef = {
          ...maskDef,
          adjustments: {},
          opacity: 100,
        };
      }
      requestMaskOverlay(normalizedDef, imageRenderSize, adjustments);
    },
    [imageRenderSize, adjustments, requestMaskOverlay],
  );

  const croppedDimensionsRef = useRef(croppedDimensions);
  useEffect(() => {
    croppedDimensionsRef.current = croppedDimensions;
  }, [croppedDimensions]);

  const wgpuStateRef = useRef<WgpuRenderState>({
    useWgpuRenderer: appSettings?.useWgpuRenderer,
    nativePreviewVisible: true,
    isReady: selectedImage?.isReady ?? false,
    hasRenderedFirstFrame,
    holdFrame: isPreviousPhotoHeld,
    isCropping,
    uncroppedAdjustedPreviewUrl,
    isOriginalShown,
    compareView: activeCompareView,
    splitPosition,
    bgPrimary: [24 / 255, 24 / 255, 24 / 255, 1.0],
    bgSecondary: [35 / 255, 35 / 255, 35 / 255, 1.0],
  });

  useEffect(() => {
    const rootStyle = getComputedStyle(document.documentElement);
    const bgPrimaryStr = rootStyle.getPropertyValue('--app-bg-primary') || 'rgb(24, 24, 24)';
    const bgSecondaryStr = rootStyle.getPropertyValue('--app-bg-secondary') || 'rgb(35, 35, 35)';
    const nativePreviewVisible = true;
    const bgPrimary = parseRgb(bgPrimaryStr);
    const bgSecondary = appSettings?.editorNeutralGreyBg ? NEUTRAL_GREY_RGB : parseRgb(bgSecondaryStr);

    wgpuStateRef.current = {
      useWgpuRenderer: appSettings?.useWgpuRenderer,
      nativePreviewVisible,
      isReady: selectedImage?.isReady ?? false,
      hasRenderedFirstFrame,
      holdFrame: isPreviousPhotoHeld,
      isCropping,
      uncroppedAdjustedPreviewUrl,
      isOriginalShown,
      compareView: activeCompareView,
      splitPosition,
      bgPrimary,
      bgSecondary,
    };
  }, [
    appSettings?.useWgpuRenderer,
    appSettings?.editorNeutralGreyBg,
    selectedImage?.isReady,
    hasRenderedFirstFrame,
    isPreviousPhotoHeld,
    isCropping,
    uncroppedAdjustedPreviewUrl,
    isOriginalShown,
    activeCompareView,
    splitPosition,
    appSettings?.theme,
    finalPreviewUrl,
  ]);

  useEffect(() => {
    let isEffectActive = true;
    let isInvoking = false;

    // Where the display shows the Before photo: everywhere (Show Original), on one side of the
    // split line, or in Side by Side's Before pane, drawn from the edit's place beside it.
    const displaySplit = (state: WgpuRenderState, rect: DOMRect, dpr: number, windowWidth: number): DisplaySplit => {
      if (state.isOriginalShown) return { ...NO_SPLIT, splitOrigin: [windowWidth * 2, 0], splitNormal: [1, 0] };
      if (state.compareView === 'off') return NO_SPLIT;
      if (state.compareView === 'sideBySide') {
        const paneLeft = originalPaneRef.current?.getBoundingClientRect().left;
        return paneLeft === undefined
          ? NO_SPLIT
          : { splitOrigin: [rect.left * dpr, 0], splitNormal: [1, 0], splitOffset: [(rect.left - paneLeft) * dpr, 0] };
      }
      const visible = visibleImageRect(transformStateRef.current, imageRenderSizeRef.current, rect.width, rect.height);
      return state.compareView === 'vertical'
        ? {
            ...NO_SPLIT,
            splitOrigin: [(rect.left + visible.left + visible.width * state.splitPosition) * dpr, 0],
            splitNormal: [1, 0],
          }
        : {
            ...NO_SPLIT,
            splitOrigin: [0, (rect.top + visible.top + visible.height * state.splitPosition) * dpr],
            splitNormal: [0, 1],
          };
    };

    const syncWgpu = () => {
      if (!isEffectActive) return;

      const state = wgpuStateRef.current;
      const container = imageContainerRef.current;

      if (!container) {
        if (isEffectActive) {
          wgpuSyncRef.current = requestAnimationFrame(syncWgpu);
        }
        return;
      }

      const currentRect = container.getBoundingClientRect();

      if (currentRect.width < 10 || currentRect.height < 10) {
        if (isEffectActive) {
          wgpuSyncRef.current = requestAnimationFrame(syncWgpu);
        }
        return;
      }

      const dpr = window.devicePixelRatio || 1;
      const windowWidth = Math.max(window.innerWidth * dpr, 1);
      const windowHeight = Math.max(window.innerHeight * dpr, 1);

      // The display draws the whole stage: with Compare's Side by Side, both panes.
      const viewportRect = viewportRef.current?.getBoundingClientRect() ?? currentRect;
      const OVERLAP = 2;
      const clipX = (viewportRect.left - OVERLAP) * dpr;
      const clipY = (viewportRect.top - OVERLAP) * dpr;
      const clipW = Math.max((viewportRect.width + OVERLAP * 2) * dpr, 1);
      const clipH = Math.max((viewportRect.height + OVERLAP * 2) * dpr, 1);
      const irs = imageRenderSizeRef.current;
      const hasValidImageGeometry = irs.width > 0 && irs.height > 0;

      // Sends the display transform when it differs from the last one sent.
      const sendTransform = (
        x: number,
        y: number,
        width: number,
        height: number,
        pixelated: boolean,
        holdFrame: boolean,
        split: DisplaySplit = NO_SPLIT,
      ) => {
        const transform = `${windowWidth},${windowHeight},${x},${y},${width},${height},${clipX},${clipY},${clipW},${clipH},${state.nativePreviewVisible},${state.bgPrimary?.join(',')},${state.bgSecondary?.join(',')},${holdFrame},${split.splitOrigin},${split.splitNormal},${split.splitOffset}`;
        if (lastWgpuTransformRef.current === transform || isInvoking) return;
        lastWgpuTransformRef.current = transform;
        isInvoking = true;
        invoke('update_wgpu_transform', {
          payload: {
            windowWidth,
            windowHeight,
            x,
            y,
            width,
            height,
            clipX,
            clipY,
            clipWidth: clipW,
            clipHeight: clipH,
            visible: state.nativePreviewVisible,
            bgPrimary: state.bgPrimary || [0, 0, 0, 1],
            bgSecondary: state.bgSecondary || [0, 0, 0, 1],
            pixelated,
            holdFrame,
            ...split,
          },
        })
          .catch((err) => console.warn('WGPU Sync Error:', err))
          .finally(() => {
            isInvoking = false;
          });
      };

      if (state.holdFrame || state.useWgpuRenderer === false || !state.isReady || !state.hasRenderedFirstFrame) {
        // A held frame stays where it is; otherwise the display is moved out of sight.
        sendTransform(-999999, -999999, 1, 1, false, state.holdFrame);
        if (isEffectActive) {
          wgpuSyncRef.current = requestAnimationFrame(syncWgpu);
        }
        return;
      }

      // A ResizeObserver publishes the new Fit geometry after a Lights Out
      // layout/fullscreen transition. Keep the native surface on its last
      // valid frame during that one-frame gap instead of clearing it black.
      if (!hasValidImageGeometry) {
        if (isEffectActive) {
          wgpuSyncRef.current = requestAnimationFrame(syncWgpu);
        }
        return;
      }

      const scale = transformStateRef.current.scale;
      const posX = transformStateRef.current.positionX;
      const posY = transformStateRef.current.positionY;

      const offsetX = irs.offsetX;
      const offsetY = irs.offsetY;
      const baseW = irs.width;
      const baseH = irs.height;

      let screenX = (currentRect.left + posX + offsetX * scale) * dpr || 0;
      let screenY = (currentRect.top + posY + offsetY * scale) * dpr || 0;
      let screenW = baseW * scale * dpr || 1;
      let screenH = baseH * scale * dpr || 1;

      const isCropViewVisible = state.isCropping && state.uncroppedAdjustedPreviewUrl;

      if (isCropViewVisible) {
        screenX = -999999;
        screenY = -999999;
        screenW = 1;
        screenH = 1;
      } else {
        screenW = Math.max(screenW, 1);
        screenH = Math.max(screenH, 1);
      }

      sendTransform(
        screenX,
        screenY,
        screenW,
        screenH,
        scale >= maxScaleRef.current - 0.5,
        false,
        isCropViewVisible ? NO_SPLIT : displaySplit(state, currentRect, dpr, windowWidth),
      );

      if (isEffectActive) {
        wgpuSyncRef.current = requestAnimationFrame(syncWgpu);
      }
    };

    wgpuSyncRef.current = requestAnimationFrame(syncWgpu);

    return () => {
      isEffectActive = false;
      if (wgpuSyncRef.current !== null) {
        cancelAnimationFrame(wgpuSyncRef.current);
      }
    };
  }, []);

  const overlayTriggerHash = useMemo(() => {
    let activeMaskDef = null;
    if (activeRightPanel === Panel.Masks && activeMaskContainerId) {
      activeMaskDef = adjustments.masks?.find((c: MaskContainer) => c.id === activeMaskContainerId);
    } else if (activeRightPanel === Panel.Ai && activeAiPatchContainerId) {
      activeMaskDef = adjustments.aiPatches?.find((p: AiPatch) => p.id === activeAiPatchContainerId);
    }

    if (!activeMaskDef) return null;

    const geometryKeys = [
      'crop',
      'rotation',
      'flipHorizontal',
      'flipVertical',
      'orientationSteps',
      'transformDistortion',
      'transformVertical',
      'transformHorizontal',
      'transformRotate',
      'transformAspect',
      'transformScale',
      'transformXOffset',
      'transformYOffset',
      'transformConstrainCrop',
      'lensDistortionAmount',
      'lensVignetteAmount',
      'lensTcaAmount',
      'lensCorrectionVersion',
      'lensCorrectionMode',
      'lensDistortionParams',
      'lensMaker',
      'lensModel',
      'lensDistortionEnabled',
      'lensTcaEnabled',
      'lensVignetteEnabled',
    ];

    const geometry: any = {};
    geometryKeys.forEach((k) => {
      geometry[k] = (adjustments as any)[k];
    });

    const subMasks = activeMaskDef.subMasks?.map((sm: any) => {
      const { parameters, ...rest } = sm;
      const cleanParams = { ...parameters };
      const maskDataFingerprint = cleanParams.mask_data_base64
        ? `${cleanParams.mask_data_base64.length}-${cleanParams.mask_data_base64.slice(-20)}`
        : null;
      const maskDataCamelFingerprint = cleanParams.maskDataBase64
        ? `${cleanParams.maskDataBase64.length}-${cleanParams.maskDataBase64.slice(-20)}`
        : null;
      delete cleanParams.mask_data_base64;
      delete cleanParams.maskDataBase64;
      return {
        ...rest,
        parameters: cleanParams,
        _maskDataFingerprint: maskDataFingerprint,
        _maskDataCamelFingerprint: maskDataCamelFingerprint,
      };
    });

    return JSON.stringify({
      id: activeMaskDef.id,
      invert: activeMaskDef.invert,
      ...('opacity' in activeMaskDef ? { opacity: activeMaskDef.opacity } : {}),
      subMasks,
      geometry,
      renderSize: { w: imageRenderSize.width, h: imageRenderSize.height },
    });
  }, [
    activeRightPanel,
    activeMaskContainerId,
    activeAiPatchContainerId,
    adjustments,
    imageRenderSize.width,
    imageRenderSize.height,
  ]);

  useEffect(() => {
    // Hidden while a shape is dragged on the photo; the release renders it again.
    if (isMaskCanvasDragging) return;
    let maskDefForOverlay = null;

    if (activeRightPanel === Panel.Masks && activeMaskContainerId) {
      const activeMask = adjustments.masks?.find((c: MaskContainer) => c.id === activeMaskContainerId);
      if (activeMask) {
        maskDefForOverlay = {
          ...activeMask,
          adjustments: {},
        };
      }
    } else if (activeRightPanel === Panel.Ai && activeAiPatchContainerId) {
      const activePatch = adjustments.aiPatches?.find((p: AiPatch) => p.id === activeAiPatchContainerId);
      if (activePatch) {
        maskDefForOverlay = {
          ...activePatch,
          adjustments: {},
          opacity: 100,
        };
      }
    }

    // While a drag shapes the mask, a smaller overlay keeps up with it; the canvas stretches it
    // to the photo, and release renders it at full size again.
    const overlaySize = isMaskShapeDragging
      ? {
          ...imageRenderSize,
          width: imageRenderSize.width * MASK_OVERLAY_DRAG_SCALE,
          height: imageRenderSize.height * MASK_OVERLAY_DRAG_SCALE,
          scale: imageRenderSize.scale * MASK_OVERLAY_DRAG_SCALE,
        }
      : imageRenderSize;
    // A mask or component hovered in the panel list shows its own area instead.
    const hoveredMaskDef = hoveredMaskItemId
      ? hoveredMaskItemDef(
          activeRightPanel === Panel.Masks
            ? adjustments.masks
            : activeRightPanel === Panel.Ai
              ? adjustments.aiPatches
              : undefined,
          hoveredMaskItemId,
        )
      : null;
    requestMaskOverlay(
      hoveredMaskDef ?? maskDefForOverlay,
      overlaySize,
      adjustments,
      hoveredMaskDef ? hoveredMaskItemId : null,
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    overlayTriggerHash,
    requestMaskOverlay,
    activeRightPanel,
    activeMaskContainerId,
    activeAiPatchContainerId,
    imageRenderSize,
    isMaskShapeDragging,
    isMaskCanvasDragging,
    hoveredMaskItemId,
  ]);

  useEffect(() => {
    let timer: number;
    if (showSpinner) {
      setIsLoaderVisible(true);
    } else {
      timer = setTimeout(() => setIsLoaderVisible(false), 300);
    }
    return () => clearTimeout(timer);
  }, [showSpinner]);

  useEffect(() => {
    const { aspectRatio, orientationSteps = 0, crop: currentAdjCrop, rotation = 0 } = adjustments;

    // Outside Crop, follow the current geometry, so opening Crop after switching photos or
    // pasting geometry does not mistake it for a change and refit the saved crop.
    if (!isCropping) {
      prevCropParams.current = { rotation, aspectRatio, orientationSteps };
      return;
    }

    if (!selectedImage?.width) {
      return;
    }
    const effectiveRotation = liveRotation !== null && liveRotation !== undefined ? liveRotation : rotation;

    const geometryChanged =
      prevCropParams.current?.rotation !== rotation ||
      prevCropParams.current?.aspectRatio !== aspectRatio ||
      prevCropParams.current?.orientationSteps !== orientationSteps;

    const isDraggingRotation = liveRotation !== null && liveRotation !== undefined;
    const needsRecalc = currentAdjCrop === null || geometryChanged || isDraggingRotation;

    if (needsRecalc) {
      const isSwapped = orientationSteps === 1 || orientationSteps === 3;
      const W = isSwapped ? selectedImage.height : selectedImage.width;
      const H = isSwapped ? selectedImage.width : selectedImage.height;
      const A = aspectRatio || W / H;

      let nextPixelCrop = currentAdjCrop;
      const aspectChanged = prevCropParams.current?.aspectRatio !== aspectRatio;
      const orientationChanged = prevCropParams.current?.orientationSteps !== orientationSteps;
      const rotationChanged = prevCropParams.current?.rotation !== rotation || isDraggingRotation;

      let isMaximized = false;
      if (currentAdjCrop) {
        const referenceRotation = prevCropParams.current?.rotation ?? rotation;
        const maxCropForReference = calculateCenteredCrop(
          selectedImage.width,
          selectedImage.height,
          orientationSteps,
          A,
          referenceRotation,
        );

        if (
          maxCropForReference &&
          Math.abs(currentAdjCrop.x - maxCropForReference.x) <= 2 &&
          Math.abs(currentAdjCrop.y - maxCropForReference.y) <= 2 &&
          Math.abs(currentAdjCrop.width - maxCropForReference.width) <= 2 &&
          Math.abs(currentAdjCrop.height - maxCropForReference.height) <= 2
        ) {
          isMaximized = true;
        }
      }

      if (!currentAdjCrop || orientationChanged) {
        nextPixelCrop = calculateCenteredCrop(
          selectedImage.width,
          selectedImage.height,
          orientationSteps,
          A,
          effectiveRotation,
        );
      } else if (aspectChanged) {
        if (!aspectRatio) {
          nextPixelCrop = currentAdjCrop;
        } else {
          const curW = currentAdjCrop.width;
          const curH = currentAdjCrop.height;
          const curCx = currentAdjCrop.x + curW / 2;
          const curCy = currentAdjCrop.y + curH / 2;

          let newW = curW;
          let newH = curW / A;

          if (newH > curH) {
            newH = curH;
            newW = curH * A;
          }

          nextPixelCrop = {
            unit: 'px',
            x: Math.ceil(curCx - newW / 2),
            y: Math.ceil(curCy - newH / 2),
            width: Math.floor(newW),
            height: Math.floor(newH),
          };
        }

        if (!checkCropValid(nextPixelCrop, W, H, effectiveRotation)) {
          nextPixelCrop = calculateCenteredCrop(
            selectedImage.width,
            selectedImage.height,
            orientationSteps,
            A,
            effectiveRotation,
          );
        }
      } else if (isMaximized && rotationChanged) {
        nextPixelCrop = calculateCenteredCrop(
          selectedImage.width,
          selectedImage.height,
          orientationSteps,
          A,
          effectiveRotation,
        );
      } else {
        const referenceRotation = prevCropParams.current?.rotation ?? rotation;
        const rotationDelta = effectiveRotation - referenceRotation;
        const followedCrop =
          rotationChanged && rotationDelta !== 0
            ? rotateCropCenter(currentAdjCrop, W, H, rotationDelta)
            : currentAdjCrop;

        if (checkCropValid(followedCrop, W, H, effectiveRotation)) {
          nextPixelCrop = followedCrop;
        } else {
          let low = 0.1;
          let high = 1.0;
          let bestCrop = followedCrop;

          for (let i = 0; i < 10; i++) {
            let mid = (low + high) / 2;
            let cx = followedCrop.x + followedCrop.width / 2;
            let cy = followedCrop.y + followedCrop.height / 2;
            let nw = followedCrop.width * mid;
            let nh = followedCrop.height * mid;
            let testCrop = {
              unit: 'px' as const,
              x: cx - nw / 2,
              y: cy - nh / 2,
              width: nw,
              height: nh,
            };

            if (checkCropValid(testCrop, W, H, effectiveRotation)) {
              bestCrop = testCrop;
              low = mid;
            } else {
              high = mid;
            }
          }

          if (low < 0.15) {
            nextPixelCrop = calculateCenteredCrop(
              selectedImage.width,
              selectedImage.height,
              orientationSteps,
              A,
              effectiveRotation,
            );
          } else {
            nextPixelCrop = {
              unit: 'px',
              x: Math.ceil(bestCrop.x),
              y: Math.ceil(bestCrop.y),
              width: Math.floor(bestCrop.width),
              height: Math.floor(bestCrop.height),
            };
          }
        }
      }

      if (isDraggingRotation) {
        if (nextPixelCrop) {
          const pc: PercentCrop = {
            unit: '%',
            x: (nextPixelCrop.x / W) * 100,
            y: (nextPixelCrop.y / H) * 100,
            width: (nextPixelCrop.width / W) * 100,
            height: (nextPixelCrop.height / H) * 100,
          };
          setCrop(pc);
          lastValidCropRef.current = pc;
        }
      } else {
        prevCropParams.current = { rotation, aspectRatio, orientationSteps };

        if (
          nextPixelCrop &&
          (!currentAdjCrop ||
            Math.abs(currentAdjCrop.x - nextPixelCrop.x) > 1 ||
            Math.abs(currentAdjCrop.y - nextPixelCrop.y) > 1 ||
            Math.abs(currentAdjCrop.width - nextPixelCrop.width) > 1 ||
            Math.abs(currentAdjCrop.height - nextPixelCrop.height) > 1)
        ) {
          setAdjustments((prev: Adjustments) => ({ ...prev, crop: nextPixelCrop }));
        }
      }
    }
  }, [
    adjustments.aspectRatio,
    adjustments.crop,
    adjustments.orientationSteps,
    adjustments.rotation,
    liveRotation,
    isCropping,
    selectedImage,
    setAdjustments,
  ]);

  useEffect(() => {
    if (!isCropping || !selectedImage?.width) {
      setCrop(null);
      lastValidCropRef.current = null;
      return;
    }

    if (liveRotation !== null && liveRotation !== undefined) {
      return;
    }

    const orientationSteps = adjustments.orientationSteps || 0;
    const isSwapped = orientationSteps === 1 || orientationSteps === 3;
    const cropBaseWidth = isSwapped ? selectedImage.height : selectedImage.width;
    const cropBaseHeight = isSwapped ? selectedImage.width : selectedImage.height;

    const { crop: pixelCrop } = adjustments;

    if (pixelCrop) {
      const pct: PercentCrop = {
        unit: '%',
        x: (pixelCrop.x / cropBaseWidth) * 100,
        y: (pixelCrop.y / cropBaseHeight) * 100,
        width: (pixelCrop.width / cropBaseWidth) * 100,
        height: (pixelCrop.height / cropBaseHeight) * 100,
      };
      setCrop(pct);
      lastValidCropRef.current = pct;
    } else {
      // Another photo without a crop: never commit the previous photo's frame.
      lastValidCropRef.current = null;
    }
  }, [isCropping, adjustments.crop, adjustments.orientationSteps, selectedImage, liveRotation]);

  const handleCropChange = useCallback(
    (_pixelCrop: Crop, percentCrop: PercentCrop) => {
      if (!selectedImage) return;

      const orientationSteps = adjustments.orientationSteps || 0;
      const isSwapped = orientationSteps === 1 || orientationSteps === 3;
      const W = isSwapped ? selectedImage.height : selectedImage.width;
      const H = isSwapped ? selectedImage.width : selectedImage.height;
      const rotation = liveRotation !== null && liveRotation !== undefined ? liveRotation : adjustments.rotation || 0;

      const MIN_CROP_PX = 64;
      const minPctW = (MIN_CROP_PX / W) * 100;
      const minPctH = (MIN_CROP_PX / H) * 100;

      if (percentCrop.width < minPctW || percentCrop.height < minPctH) {
        return;
      }

      const toPixel = (pc: PercentCrop): Crop => ({
        unit: 'px',
        x: (pc.x / 100) * W,
        y: (pc.y / 100) * H,
        width: (pc.width / 100) * W,
        height: (pc.height / 100) * H,
      });

      // Ctrl/Cmd while dragging a handle resizes the crop symmetrically around its centre.
      const resizeStart = cropResizeStartRef.current;
      if (resizeStart && isCtrlKeyDown()) {
        const width = 2 * percentCrop.width - resizeStart.width;
        const height = 2 * percentCrop.height - resizeStart.height;
        if (width < minPctW || height < minPctH) return;

        const centered: PercentCrop = {
          unit: '%',
          x: resizeStart.x + resizeStart.width / 2 - width / 2,
          y: resizeStart.y + resizeStart.height / 2 - height / 2,
          width,
          height,
        };
        const nextCrop = fitCropTowards(resizeStart, centered, (candidate) =>
          checkCropValid(toPixel(candidate), W, H, rotation),
        );
        setCrop(nextCrop);
        lastValidCropRef.current = nextCrop;
        return;
      }

      if (checkCropValid(toPixel(percentCrop), W, H, rotation)) {
        setCrop(percentCrop);
        lastValidCropRef.current = percentCrop;
        return;
      }

      if (!lastValidCropRef.current) {
        setCrop(percentCrop);
        lastValidCropRef.current = percentCrop;
        return;
      }

      if (!checkCropValid(toPixel(lastValidCropRef.current), W, H, rotation)) {
        const lv = lastValidCropRef.current;
        const cx = lv.x + lv.width / 2;
        const cy = lv.y + lv.height / 2;
        let lo = 0;
        let hi = 1;
        let healed: PercentCrop = lv;
        for (let i = 0; i < 15; i++) {
          const mid = (lo + hi) / 2;
          const factor = 1 - mid;
          const test: PercentCrop = {
            unit: '%',
            x: cx - (lv.width / 2) * factor,
            y: cy - (lv.height / 2) * factor,
            width: lv.width * factor,
            height: lv.height * factor,
          };
          if (checkCropValid(toPixel(test), W, H, rotation)) {
            healed = test;
            hi = mid;
          } else {
            lo = mid;
          }
        }
        lastValidCropRef.current = healed;
      }

      const lastValid = lastValidCropRef.current;
      const oldL = lastValid.x;
      const oldT = lastValid.y;
      const oldR = lastValid.x + lastValid.width;
      const oldB = lastValid.y + lastValid.height;
      const oldW = lastValid.width;
      const oldH = lastValid.height;

      const newL = percentCrop.x;
      const newT = percentCrop.y;
      const newR = percentCrop.x + percentCrop.width;
      const newB = percentCrop.y + percentCrop.height;
      const newW = percentCrop.width;
      const newH = percentCrop.height;

      if (Math.abs(newW - oldW) < 1e-3 && Math.abs(newH - oldH) < 1e-3) {
        let finalCrop = { ...lastValid };

        const applyAxis = (axis: 'X' | 'Y') => {
          let low = 0,
            high = 1;
          let bestValid = { ...finalCrop };

          for (let i = 0; i < 15; i++) {
            const mid = (low + high) / 2;
            const testCrop = { ...finalCrop };

            if (axis === 'X') {
              testCrop.x = finalCrop.x + (percentCrop.x - lastValid.x) * mid;
            } else {
              testCrop.y = finalCrop.y + (percentCrop.y - lastValid.y) * mid;
            }

            if (checkCropValid(toPixel(testCrop), W, H, rotation)) {
              bestValid = { ...testCrop };
              low = mid;
            } else {
              high = mid;
            }
          }
          finalCrop = bestValid;
        };

        const dx = Math.abs(percentCrop.x - lastValid.x);
        const dy = Math.abs(percentCrop.y - lastValid.y);

        if (dx > dy) {
          applyAxis('X');
          applyAxis('Y');
        } else {
          applyAxis('Y');
          applyAxis('X');
        }

        setCrop(finalCrop);
        lastValidCropRef.current = finalCrop;
        return;
      }

      const lastRatio = oldW / oldH;
      const newRatio = newW / newH;
      const isProportional = adjustments.aspectRatio || Math.abs(lastRatio - newRatio) < 0.005;

      if (isProportional) {
        const oldCX = oldL + oldW / 2;
        const oldCY = oldT + oldH / 2;
        const newCX = newL + newW / 2;
        const newCY = newT + newH / 2;

        const dTL = Math.hypot(newL - oldL, newT - oldT);
        const dTR = Math.hypot(newR - oldR, newT - oldT);
        const dBL = Math.hypot(newL - oldL, newB - oldB);
        const dBR = Math.hypot(newR - oldR, newB - oldB);
        const dTC = Math.hypot(newCX - oldCX, newT - oldT);
        const dBC = Math.hypot(newCX - oldCX, newB - oldB);
        const dLC = Math.hypot(newL - oldL, newCY - oldCY);
        const dRC = Math.hypot(newR - oldR, newCY - oldCY);
        const dC = Math.hypot(newCX - oldCX, newCY - oldCY);

        const minD = Math.min(dTL, dTR, dBL, dBR, dTC, dBC, dLC, dRC, dC);

        let targetCrop: PercentCrop = { ...percentCrop };

        if (minD === dTL) {
          targetCrop = { unit: '%', x: oldL, y: oldT, width: newW, height: newH };
        } else if (minD === dTR) {
          targetCrop = { unit: '%', x: oldR - newW, y: oldT, width: newW, height: newH };
        } else if (minD === dBL) {
          targetCrop = { unit: '%', x: oldL, y: oldB - newH, width: newW, height: newH };
        } else if (minD === dBR) {
          targetCrop = { unit: '%', x: oldR - newW, y: oldB - newH, width: newW, height: newH };
        } else if (minD === dTC) {
          targetCrop = { unit: '%', x: oldCX - newW / 2, y: oldT, width: newW, height: newH };
        } else if (minD === dBC) {
          targetCrop = { unit: '%', x: oldCX - newW / 2, y: oldB - newH, width: newW, height: newH };
        } else if (minD === dLC) {
          targetCrop = { unit: '%', x: oldL, y: oldCY - newH / 2, width: newW, height: newH };
        } else if (minD === dRC) {
          targetCrop = { unit: '%', x: oldR - newW, y: oldCY - newH / 2, width: newW, height: newH };
        } else if (minD === dC) {
          targetCrop = { unit: '%', x: oldCX - newW / 2, y: oldCY - newH / 2, width: newW, height: newH };
        }

        const isValidInitially = checkCropValid(toPixel(targetCrop), W, H, rotation);

        if (newW <= oldW && isValidInitially) {
          setCrop(targetCrop);
          lastValidCropRef.current = targetCrop;
        } else {
          let low = 0;
          let high = 1;
          let bestValid = { ...lastValid };

          for (let i = 0; i < 15; i++) {
            const mid = (low + high) / 2;
            const testCrop: PercentCrop = {
              unit: '%',
              x: oldL + (targetCrop.x - oldL) * mid,
              y: oldT + (targetCrop.y - oldT) * mid,
              width: oldW + (targetCrop.width - oldW) * mid,
              height: oldH + (targetCrop.height - oldH) * mid,
            };

            if (checkCropValid(toPixel(testCrop), W, H, rotation)) {
              bestValid = testCrop;
              low = mid;
            } else {
              high = mid;
            }
          }
          setCrop(bestValid);
          lastValidCropRef.current = bestValid;
        }
      } else {
        const eps = 1e-3;
        const tgtL = Math.abs(newL - oldL) < eps ? oldL : newL;
        const tgtT = Math.abs(newT - oldT) < eps ? oldT : newT;
        const tgtR = Math.abs(newR - oldR) < eps ? oldR : newR;
        const tgtB = Math.abs(newB - oldB) < eps ? oldB : newB;

        let currL = tgtL > oldL ? tgtL : oldL;
        let currT = tgtT > oldT ? tgtT : oldT;
        let currR = tgtR < oldR ? tgtR : oldR;
        let currB = tgtB < oldB ? tgtB : oldB;

        const expandEdge = (edge: 'L' | 'T' | 'R' | 'B', target: number) => {
          let low = 0,
            high = 1;
          let startVal = edge === 'L' ? currL : edge === 'T' ? currT : edge === 'R' ? currR : currB;
          let bestVal = startVal;

          for (let i = 0; i < 15; i++) {
            let mid = (low + high) / 2;
            let testVal = startVal + (target - startVal) * mid;

            let testCrop: PercentCrop = {
              unit: '%',
              x: edge === 'L' ? testVal : currL,
              y: edge === 'T' ? testVal : currT,
              width: (edge === 'R' ? testVal : currR) - (edge === 'L' ? testVal : currL),
              height: (edge === 'B' ? testVal : currB) - (edge === 'T' ? testVal : currT),
            };

            if (checkCropValid(toPixel(testCrop), W, H, rotation)) {
              bestVal = testVal;
              low = mid;
            } else {
              high = mid;
            }
          }

          if (edge === 'L') currL = bestVal;
          if (edge === 'T') currT = bestVal;
          if (edge === 'R') currR = bestVal;
          if (edge === 'B') currB = bestVal;
        };

        const expansions: Array<{ edge: 'L' | 'T' | 'R' | 'B'; target: number; delta: number }> = [];
        if (tgtL < oldL) expansions.push({ edge: 'L', target: tgtL, delta: oldL - tgtL });
        if (tgtT < oldT) expansions.push({ edge: 'T', target: tgtT, delta: oldT - tgtT });
        if (tgtR > oldR) expansions.push({ edge: 'R', target: tgtR, delta: tgtR - oldR });
        if (tgtB > oldB) expansions.push({ edge: 'B', target: tgtB, delta: tgtB - oldB });

        expansions.sort((a, b) => b.delta - a.delta);

        for (const exp of expansions) {
          expandEdge(exp.edge, exp.target);
        }

        const finalCrop: PercentCrop = {
          unit: '%',
          x: currL,
          y: currT,
          width: currR - currL,
          height: currB - currT,
        };

        setCrop(finalCrop);
        lastValidCropRef.current = finalCrop;
      }
    },
    [selectedImage, adjustments.orientationSteps, adjustments.rotation, adjustments.aspectRatio, liveRotation],
  );

  const handleCropComplete = useCallback(
    (_: any, completedCrop: PercentCrop) => {
      // ReactCrop reports its own last crop, which skips what `handleCropChange` kept
      // (a drag held inside the rotated photo, a crop below the minimum size).
      const pc = lastValidCropRef.current ?? completedCrop;
      if (!pc.width || !pc.height || !selectedImage?.width) {
        return;
      }
      if (liveRotation !== null && liveRotation !== undefined) {
        return;
      }

      const orientationSteps = adjustments.orientationSteps || 0;
      const isSwapped = orientationSteps === 1 || orientationSteps === 3;

      const baseW = isSwapped ? selectedImage.height : selectedImage.width;
      const baseH = isSwapped ? selectedImage.width : selectedImage.height;

      const newPixelCrop: Crop = {
        unit: 'px',
        x: Math.ceil((pc.x / 100) * baseW),
        y: Math.ceil((pc.y / 100) * baseH),
        width: Math.floor((pc.width / 100) * baseW),
        height: Math.floor((pc.height / 100) * baseH),
      };

      setAdjustments((prev: Adjustments) => {
        if (JSON.stringify(newPixelCrop) !== JSON.stringify(prev.crop)) {
          return { ...prev, crop: newPixelCrop };
        }
        return prev;
      });
    },
    [selectedImage, adjustments.orientationSteps, setAdjustments, liveRotation],
  );

  const handleRotationDragStart = useCallback(
    (rotation: number) => {
      setEditor({ isRotationActive: true, liveRotation: rotation });
    },
    [setEditor],
  );

  const handleRotationDragChange = useCallback(
    (rotation: number) => {
      setEditor({ liveRotation: rotation });
    },
    [setEditor],
  );

  const handleRotationDragEnd = useCallback(
    (rotation: number) => {
      setEditor({ isRotationActive: false, liveRotation: null });
      setAdjustments((previous: Adjustments) =>
        previous.rotation === rotation ? previous : { ...previous, rotation },
      );
    },
    [setAdjustments, setEditor],
  );

  const forwardFromOriginalPane = useCallback(
    <E extends React.MouseEvent<HTMLDivElement>>(handler: (e: E) => void) =>
      (e: E) =>
        handler(withClientXShift(e, getOriginalPaneShift())),
    [getOriginalPaneShift],
  );

  if (!selectedImage) {
    return null;
  }

  const isZoomActionActive = !isPanningDisabled;
  const isMaxZoom = transformState.scale >= maxScaleRef.current - 0.5;

  let cursorStyle = 'default';
  if (isPanningState && isMiddleMousePanning.current) {
    cursorStyle = 'grabbing';
  } else if (isZoomActionActive) {
    if (isPanningState) {
      cursorStyle = 'grabbing';
    } else if (transformState.scale > 1.01) {
      cursorStyle = 'zoom-out';
    } else {
      cursorStyle = 'zoom-in';
    }
  }

  const useNativePreview = true;
  const isWgpuActive = useNativePreview && appSettings?.useWgpuRenderer !== false && hasRenderedFirstFrame;
  const hasRenderedAnyPreview = hasRenderedFirstFrame || !!finalPreviewUrl;

  // While photos swap, the stage is covered by its own background, and the photo's place by what surrounds the
  // photo on screen: the background seen through the Lights Out layer. The covered place stays lit while the
  // previous photo is held, so Lights Out shows it there.
  const editorBackground = appSettings?.editorNeutralGreyBg ? NEUTRAL_GREY_CSS : 'var(--app-bg-secondary)';
  const photoCoverColor =
    lightsOutMode === 'off'
      ? editorBackground
      : `color-mix(in srgb, ${lightsOutColor(lightsOutMode, normalizeLightsOutScreenColor(appSettings?.lightsOutScreenColor))} ${
          lightsOutOpacity(lightsOutMode, normalizeLightsOutDimLevel(appSettings?.lightsOutDimLevel)) * 100
        }%, ${editorBackground})`;
  const photoCoverRect = photoSwapPhase === 'fadingIn' ? (photoRect ?? heldRect) : heldRect;

  // Compare and Show Original. The WGPU display draws the Before photo itself (`displaySplit`);
  // without it (Linux, or the renderer off) the page shows the Before picture over the edit.
  const contentTransform = `translate(${transformState.positionX}px, ${transformState.positionY}px) scale(${transformState.scale})`;
  const isSplit = activeCompareView === 'vertical' || activeCompareView === 'horizontal';
  const visibleRect = visibleImageRect(
    transformState,
    imageRenderSize,
    imageRenderSize.containerWidth,
    imageRenderSize.containerHeight,
  );
  const splitClip =
    activeCompareView === 'vertical'
      ? `inset(0 ${imageRenderSize.containerWidth - visibleRect.left - visibleRect.width * splitPosition}px 0 0)`
      : activeCompareView === 'horizontal'
        ? `inset(0 0 ${imageRenderSize.containerHeight - visibleRect.top - visibleRect.height * splitPosition}px 0)`
        : undefined;
  const compareLabels = (side?: 'before' | 'after') =>
    activeCompareView !== 'off' && (
      <CompareLabels
        bounds={visibleRect}
        containerHeight={imageRenderSize.containerHeight}
        containerWidth={imageRenderSize.containerWidth}
        mode={activeCompareView}
        side={side}
        splitPosition={splitPosition}
      />
    );
  /** The Before photo where the edit is; lit in Lights Out when it is a photo of its own (Side by Side). */
  const beforeLayer = (isLit: boolean) => (
    <div className="absolute inset-0 origin-top-left pointer-events-none" style={{ transform: contentTransform }}>
      <div
        className="absolute"
        style={{
          left: imageRenderSize.offsetX,
          top: imageRenderSize.offsetY,
          width: imageRenderSize.width,
          height: imageRenderSize.height,
        }}
        {...lightsOutTarget(isLit, 0, true)}
      >
        {originalPreview?.url && (
          <img
            alt=""
            className="w-full h-full"
            src={originalPreview.url}
            style={{ imageRendering: isMaxZoom ? 'pixelated' : 'auto' }}
          />
        )}
      </div>
    </div>
  );

  return (
    <div
      className={clsx(
        'flex-1 flex flex-col relative overflow-hidden min-h-0',
        !isInstantTransition && 'transition-all duration-300 ease-in-out',
        isFullScreen
          ? 'rounded-none p-0 gap-0'
          : clsx('rounded-lg p-2 gap-2', appSettings?.useWgpuRenderer !== false ? 'bg-transparent' : 'bg-bg-secondary'),
      )}
    >
      {hasRenderedAnyPreview && <div className="hidden" data-bench-id="editor-first-frame" />}
      <div
        className={clsx(
          'shrink-0 relative z-10',
          !isInstantTransition && 'transition-all duration-300 ease-in-out',
          isFullScreen ? 'max-h-0 opacity-0 m-0' : 'max-h-25 opacity-100',
          toolbarOverflowVisible ? 'overflow-visible' : 'overflow-hidden',
        )}
      >
        <EditorToolbar
          canRedo={canRedo}
          canUndo={canUndo}
          compareView={compareView}
          isAndroid={isAndroid}
          isLoading={isLoading}
          onBackToLibrary={onBackToLibrary}
          onImageSelect={onImageSelect}
          onRedo={redo}
          onToggleFullScreen={handleToggleFullScreen}
          onToggleShowOriginal={toggleShowOriginal}
          onUndo={undo}
          selectedImage={selectedImage}
          showOriginal={showOriginal}
          adjustmentsHistoryLabels={adjustmentsHistoryLabels}
          adjustmentsHistoryIndex={adjustmentsHistoryIndex}
          goToAdjustmentsHistoryIndex={goToHistoryIndex}
        />
      </div>

      <div
        ref={viewportRef}
        className={clsx(
          'flex-1 flex relative overflow-hidden isolate',
          isFullScreen ? 'rounded-none' : 'rounded-lg',
          appSettings?.useWgpuRenderer !== false && !isFullScreen && 'ring-[9999px] ring-bg-secondary',
          !isWgpuActive &&
            !isPreviousPhotoHeld &&
            (appSettings?.editorNeutralGreyBg ? 'bg-[#808080]' : 'bg-bg-secondary'),
        )}
      >
        {isSideBySide && (
          <div
            ref={originalPaneRef}
            className="flex-1 relative overflow-hidden touch-none"
            style={{ cursor: cursorStyle }}
            onContextMenu={onContextMenu}
            {...lightsOutClip}
            onPointerDown={forwardFromOriginalPane(handlePointerDown)}
            onPointerMove={forwardFromOriginalPane(handlePointerMove)}
            onPointerUp={forwardFromOriginalPane(handlePointerUp)}
            onPointerCancel={forwardFromOriginalPane(handlePointerUp)}
            onClick={forwardFromOriginalPane(handleClick)}
          >
            {activeCompareView === 'sideBySide' && beforeLayer(true)}
            {compareLabels('before')}
          </div>
        )}
        {/* Side by Side's divider: a thin gap in the editor's background, opaque so it also covers
            the native display drawn beneath the page. */}
        {isSideBySide && (
          <div
            aria-hidden="true"
            className="w-1 shrink-0 relative z-10"
            style={{ backgroundColor: editorBackground }}
          />
        )}
        <div
          className="flex-1 relative overflow-hidden touch-none"
          style={{ cursor: cursorStyle }}
          onContextMenu={onContextMenu}
          ref={imageContainerRef}
          {...lightsOutClip}
          onPointerDownCapture={handleCropPointerDownCapture}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onClick={handleClick}
        >
          {showSpinner && (
            <div
              className={clsx(
                'absolute inset-0 bg-bg-secondary/80 flex items-center justify-center z-50 transition-opacity duration-300',
                isLoaderVisible ? 'opacity-100' : 'opacity-0 pointer-events-none',
              )}
            >
              <Loader2 size={48} className="animate-spin text-accent" />
            </div>
          )}

          <div
            ref={contentRef}
            className="w-full h-full flex items-center justify-center origin-top-left"
            style={{ transform: contentTransform }}
          >
            <ImageCanvas
              appSettings={appSettings}
              activeAiPatchContainerId={activeAiPatchContainerId}
              activeAiSubMaskId={activeAiSubMaskId}
              activeMaskContainerId={activeMaskContainerId}
              activeMaskId={activeMaskId}
              adjustments={adjustments}
              brushSettings={brushSettings}
              crop={crop}
              finalPreviewUrl={finalPreviewUrl}
              handleCropComplete={handleCropComplete}
              imageFitInset={lightsOutBorderInset}
              imageRenderSize={imageRenderSize}
              interactivePatch={interactivePatch}
              isAiEditing={isAiEditing}
              isCropping={isCropping}
              isMaskControlHovered={isMaskControlHovered}
              isMasking={isMasking}
              isStraightenActive={isStraightenActive}
              isRotationActive={isRotationActive}
              isSliderDragging={isSliderDragging}
              maskOverlayUrl={
                maskOverlayVisible ||
                (hoveredMaskItemId !== null && maskOverlay.hoveredMaskItemId === hoveredMaskItemId)
                  ? maskOverlay.url
                  : null
              }
              onGenerateAiMask={handleGenerateAiMask}
              onSelectAiPatchContainer={(id) => setEditor({ activeAiPatchContainerId: id })}
              onSelectMaskContainer={(id) => setEditor({ activeMaskContainerId: id })}
              onRotationDragStart={handleRotationDragStart}
              onRotationDragChange={handleRotationDragChange}
              onRotationDragEnd={handleRotationDragEnd}
              onLiveMaskPreview={handleLiveMaskPreview}
              onManualCleanup={handleManualCleanup}
              onQuickErase={handleQuickErase}
              onSelectAiSubMask={(id) => setEditor({ activeAiSubMaskId: id })}
              onSelectMask={(id) => setEditor({ activeMaskId: id })}
              onStraighten={handleStraighten}
              selectedImage={selectedImage}
              isPhotoHeld={isPreviousPhotoHeld}
              showLoadingThumbnail={lightsOutMode === 'off'}
              setCrop={handleCropChange}
              setIsMaskHovered={setIsMaskHovered}
              setIsMaskTouchInteracting={setIsMaskTouchInteracting}
              showOriginal={isOriginalShown}
              useNativePreview={useNativePreview}
              uncroppedAdjustedPreviewUrl={uncroppedAdjustedPreviewUrl}
              updateSubMask={updateSubMaskLocal}
              isWbPickerActive={isWbPickerActive}
              onWbPicked={handleWbPicked}
              setAdjustments={setAdjustments}
              overlayRotation={overlayRotation}
              overlayMode={overlayMode}
              cursorStyle={cursorStyle}
              isMaxZoom={isMaxZoom}
              liveRotation={liveRotation}
              transformState={transformState}
              hasRenderedFirstFrame={hasRenderedFirstFrame}
            />
            {isGuidedPerspectiveActive && <GuidedPerspectiveOverlay imageRenderSize={imageRenderSize} />}
          </div>

          {originalPreview?.url && (isOriginalShown || isSplit) && (
            <div className="absolute inset-0 pointer-events-none" style={{ clipPath: splitClip }}>
              {beforeLayer(false)}
            </div>
          )}
          {compareLabels('after')}
          {isSplit && (
            <CompareSplitDivider
              bounds={visibleRect}
              isVertical={activeCompareView === 'vertical'}
              position={splitPosition}
              onPositionChange={moveCompareSplit}
            />
          )}

          {photoSwapPhase !== 'idle' && (
            <div
              aria-hidden="true"
              className="absolute inset-0 pointer-events-none"
              style={{
                backgroundColor: editorBackground,
                opacity: photoSwapPhase === 'fadingOut' ? 1 : 0,
                transition: `opacity ${photoSwapPhase === 'fadingIn' ? PHOTO_SWAP_FADE_IN_MS : PHOTO_SWAP_FADE_OUT_MS}ms ease-in-out`,
              }}
            >
              {photoCoverRect && (
                <div
                  className="absolute"
                  style={{ ...photoCoverRect, backgroundColor: photoCoverColor }}
                  {...lightsOutTarget(isPreviousPhotoHeld, 0, photoSwapPhase === 'held')}
                />
              )}
            </div>
          )}
          <SpeedEditOverlay />
          <ZoneHoverReadout />
        </div>
      </div>
    </div>
  );
}
