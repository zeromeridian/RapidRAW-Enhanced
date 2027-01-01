import { useState, useEffect, useRef, useCallback, memo, useMemo } from 'react';
import ReactCrop from 'react-image-crop';
import 'react-image-crop/dist/ReactCrop.css';
import { Stage, Layer, Ellipse, Line, Transformer, Group, Circle, Rect } from 'react-konva';
import type Konva from 'konva';
import { PercentCrop, Crop } from 'react-image-crop';
import { Stamp, Bandage } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import {
  Adjustments,
  AiPatch,
  Coord,
  INITIAL_ADJUSTMENTS,
  MaskContainer,
  RelightLight,
  RelightRemoveLine,
  aiDepthMaskRangeAround,
  luminanceMaskRangeAround,
  MASK_PICK_RADIUS,
} from '../../../utils/adjustments';
import { favoriteKey } from '../../../utils/adjustmentControls';
import { sampleDepthMap } from '../../ui/depthScope/DepthScope';
import ErrorBoundary from '../../ui/ErrorBoundary';
import { Mask, SubMask, SubMaskMode, ToolType } from '../right/Masks';
import { AppSettings, BrushSettings, Invokes, Panel, SelectedImage } from '../../ui/AppProperties';
import { RenderSize } from '../../../hooks/useImageRenderSize';
import { useImageNaturalSize } from '../../../hooks/useImageNaturalSize';
import { useOsPlatform } from '../../../hooks/useOsPlatform';
import { useTargetedAdjustment } from '../../../hooks/useTargetedAdjustment';
import { useCanvasHover } from '../../../hooks/useCanvasHover';
import { isClickPickTarget } from '../../../utils/targetedAdjustment';
import { useZoneHoverReadout } from '../../../hooks/useZoneHoverReadout';
import { useZoneTintOverlay } from '../../../hooks/useZoneTintOverlay';
import { useTranslation } from 'react-i18next';
import type { OverlayMode } from '../right/CropPanel';
import CompositionOverlays from './overlays/CompositionOverlays';
import CropRotateArea from './overlays/CropRotateArea';
import RelightLightShape, { RelightBasis } from './overlays/RelightLightShape';
import CenterMarkerShape from './overlays/CenterMarkerShape';
import { CENTER_MARKERS, CENTER_MARKER_CONTROLS_ATTRIBUTE } from '../../../utils/centerMarkers';
import { useEditorStore } from '../../../store/useEditorStore';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { useUIStore } from '../../../store/useUIStore';
import {
  getCropOrigin,
  getCropViewSize,
  photoPointToCropFrame,
  rotatePoint,
  unorientNormalizedPoint,
} from '../../../utils/cropUtils';
import { lightsOutTarget } from '../../../utils/lightsOut';
import { applyCrop } from '../../../hooks/useEditorActions';
import { createSubMask, stripSentMaskData } from '../../../utils/maskUtils';
import {
  createAiPatch,
  getCleanupSource,
  getStrokesCenter,
  isCleanupType,
  nextPatchNumber,
  withCleanupStroke,
  withPickedSource,
} from '../../../utils/cleanupSpots';
import { smartBrushTolerance } from '../../../utils/brushSettings';

interface CursorPreview {
  visible: boolean;
  x: number;
  y: number;
}

interface DrawnLine {
  brushSize: number;
  feather?: number;
  /** The brush's Flow and Density when the stroke was painted (Plan item 167). */
  flow?: number;
  density?: number;
  /** Builds up where it comes back over itself; strokes painted before `2.53.3` do not. */
  buildUp?: boolean;
  /** Covers what the stroke encloses too; the strokes of AI edits, Clone and Heal since `2.60.0`. */
  fillLoops?: boolean;
  points: Array<Coord>;
  /** Paints only what looks like the photo under the brush (Plan item 176). */
  smart?: boolean;
  tool: ToolType;
}

const RELIGHT_FAVORITES = [favoriteKey('tool', 'relight'), favoriteKey('section', 'lightAtmosphere')];
/** The brush cursor's outline, in screen pixels, drawn in this order. */
const BRUSH_OUTLINE_STROKES = [
  { stroke: 'rgba(0, 0, 0, 0.6)', width: 3 },
  { stroke: 'rgba(255, 255, 255, 0.9)', width: 1.25 },
];
const STROKE_SMOOTHING_SPACING = 4;
const STROKE_SMOOTHING_MAX_STEPS = 16;
const MASK_CANVAS_DRAG_ENDED = { isSliderDragging: false, isMaskShapeDragging: false, isMaskCanvasDragging: false };

// Centripetal Catmull-Rom through the sampled pointer positions, so fast strokes
// curve instead of forming polygon corners between sparse mouse samples.
function smoothStrokePoints(points: Array<Coord>): Array<Coord> {
  if (points.length < 3) {
    return points;
  }

  const knot = (a: Coord, b: Coord) => Math.max(Math.sqrt(Math.hypot(b.x - a.x, b.y - a.y)), 1e-4);
  const mix = (a: Coord, b: Coord, ta: number, tb: number, t: number) => {
    const w = (t - ta) / (tb - ta);
    return { x: a.x + (b.x - a.x) * w, y: a.y + (b.y - a.y) * w };
  };

  const smoothed: Array<Coord> = [points[0]];
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[Math.max(0, i - 1)];
    const p1 = points[i];
    const p2 = points[i + 1];
    const p3 = points[Math.min(points.length - 1, i + 2)];

    const t1 = knot(p0, p1);
    const t2 = t1 + knot(p1, p2);
    const t3 = t2 + knot(p2, p3);
    const steps = Math.min(
      STROKE_SMOOTHING_MAX_STEPS,
      Math.max(1, Math.ceil(Math.hypot(p2.x - p1.x, p2.y - p1.y) / STROKE_SMOOTHING_SPACING)),
    );

    for (let s = 1; s <= steps; s++) {
      const t = t1 + ((t2 - t1) * s) / steps;
      const a1 = mix(p0, p1, 0, t1, t);
      const a2 = mix(p1, p2, t1, t2, t);
      const a3 = mix(p2, p3, t2, t3, t);
      const b1 = mix(a1, a2, 0, t2, t);
      const b2 = mix(a2, a3, t1, t3, t);
      smoothed.push(mix(b1, b2, t1, t2, t));
    }
  }
  return smoothed;
}

/** A straight stroke from `start` to `end`, in framed-image pixels. */
const straightStrokePoints = (start: Coord, end: Coord): Array<Coord> => {
  const dx = end.x - start.x;
  const dy = end.y - start.y;
  const steps = Math.max(Math.ceil(Math.hypot(dx, dy)), 2);
  return Array.from({ length: steps + 1 }, (_, i) => ({
    x: start.x + (dx * i) / steps,
    y: start.y + (dy * i) / steps,
  }));
};

/** How far the pointer may move, in canvas pixels, for a press to still count as a click. */
const CLICK_TOLERANCE = 5;

/** `patch` as a live preview draws it: the repair made anew from its strokes and source. */
const asPaintedRepair = (patch: AiPatch): AiPatch => ({ ...patch, isPainting: true, patchData: null });

/** `patches` with `previewed` in its place, or last when new, and the repairs of `pendingIds` (components) drawn live too. */
const withPreviewedPatch = (patches: AiPatch[], previewed: AiPatch, pendingIds: string[]): AiPatch[] =>
  (patches.some((patch) => patch.id === previewed.id) ? patches : [...patches, previewed]).map((patch) => {
    if (patch.id === previewed.id) return previewed;
    return patch.subMasks.some((subMask) => pendingIds.includes(subMask.id)) ? asPaintedRepair(patch) : patch;
  });

interface ImageCanvasProps {
  appSettings: AppSettings | null;
  activeAiPatchContainerId: string | null;
  activeAiSubMaskId: string | null;
  activeMaskContainerId: string | null;
  activeMaskId: string | null;
  adjustments: Adjustments;
  brushSettings: BrushSettings | null;
  crop: Crop | null;
  finalPreviewUrl: string | null;
  handleCropComplete(c: Crop, cp: PercentCrop): void;
  /** Space `imageRenderSize` keeps free around the fitted image; also applied before that size is known. */
  imageFitInset: number;
  imageRenderSize: RenderSize;
  isAiEditing: boolean;
  isCropping: boolean;
  isMaskControlHovered: boolean;
  isMasking: boolean;
  /** The native display still shows the previous photo; this one is neither shown nor lit until it takes over. */
  isPhotoHeld: boolean;
  isSliderDragging: boolean;
  isStraightenActive: boolean;
  isRotationActive?: boolean;
  maskOverlayUrl: string | null;
  onGenerateAiMask(id: string | null, start: Coord, end: Coord): void;
  onLiveMaskPreview?: (previewMaskDef: any) => void;
  onManualCleanup?(subMaskId: string): Promise<void> | void;
  onQuickErase(subMaskId: string | null, startPoint: Coord, endpoint: Coord): void;
  onSelectAiSubMask(id: string | null): void;
  onSelectMask(id: string | null): void;
  onSelectAiPatchContainer?: (id: string | null) => void;
  onSelectMaskContainer?: (id: string | null) => void;
  onRotationDragStart(rotation: number): void;
  onRotationDragChange(rotation: number): void;
  onRotationDragEnd(rotation: number): void;
  onStraighten(val: number): void;
  selectedImage: SelectedImage;
  setCrop(crop: Crop, perfentCrop: PercentCrop): void;
  setIsMaskHovered(isHovered: boolean): void;
  setIsMaskTouchInteracting(isInteracting: boolean): void;
  /** The Before photo covers the whole edit (Show Original, B): the mask overlays hide. */
  showOriginal: boolean;
  useNativePreview: boolean;
  uncroppedAdjustedPreviewUrl: string | null;
  updateSubMask(id: string | null, subMask: Partial<SubMask>): void;
  interactivePatch?: { url: string; normX: number; normY: number; normW: number; normH: number } | null;
  setAdjustments(fn: (prev: Adjustments) => Adjustments): void;
  overlayMode?: OverlayMode;
  overlayRotation?: number;
  cursorStyle: string;
  isMaxZoom?: boolean;
  liveRotation?: number | null;
  transformState: { scale: number; positionX: number; positionY: number };
  hasRenderedFirstFrame: boolean;
}

interface MaskOverlayProps {
  adjustments: Adjustments;
  imageHeight: number;
  imageWidth: number;
  onMaskInteractionEnd(): void;
  onMaskInteractionStart(event?: any): void;
  isToolActive: boolean;
  isSelected: boolean;
  showBrushStrokes?: boolean;
  /** The pointer entered or left the shape, or the shape went away while hovered (`useCanvasHover`). */
  onHoverChange(isHovered: boolean): void;
  onPreviewUpdate?(id: string, subMask: Partial<SubMask>): void;
  onSelect(): void;
  onUpdate(id: string, subMask: Partial<SubMask>): void;
  scale: number;
  subMask: SubMask;
  offsetX: number;
  offsetY: number;
  stageScale: number;
}

const getEdgeFadeStyle = (fadeDistancePx: number = 128): React.CSSProperties => ({
  WebkitMaskImage: `
    linear-gradient(to right, transparent, black ${fadeDistancePx}px, black calc(100% - ${fadeDistancePx}px), transparent),
    linear-gradient(to bottom, transparent, black ${fadeDistancePx}px, black calc(100% - ${fadeDistancePx}px), transparent)
  `,
  WebkitMaskComposite: 'source-in',
  maskImage: `
    linear-gradient(to right, transparent, black ${fadeDistancePx}px, black calc(100% - ${fadeDistancePx}px), transparent),
    linear-gradient(to bottom, transparent, black ${fadeDistancePx}px, black calc(100% - ${fadeDistancePx}px), transparent)
  `,
  maskComposite: 'intersect',
});

const OptimizedBrushLine = memo(
  ({ line, scale, cropX, cropY }: { line: DrawnLine; scale: number; cropX: number; cropY: number }) => {
    const flattenedPoints = useMemo(() => {
      const pts = new Float32Array(line.points.length * 2);
      for (let i = 0; i < line.points.length; i++) {
        pts[i * 2] = (line.points[i].x - cropX) * scale;
        pts[i * 2 + 1] = (line.points[i].y - cropY) * scale;
      }
      return Array.from(pts);
    }, [line.points, scale, cropX, cropY]);

    return (
      <Line
        hitStrokeWidth={line.brushSize * scale}
        lineCap="round"
        lineJoin="round"
        points={flattenedPoints}
        stroke="transparent"
        strokeScaleEnabled={false}
        perfectDrawEnabled={false}
        shadowForStrokeEnabled={false}
      />
    );
  },
);

const SourcePreviewLine = memo(
  ({
    line,
    scale,
    cropX,
    cropY,
    dx,
    dy,
  }: {
    line: DrawnLine;
    scale: number;
    cropX: number;
    cropY: number;
    dx: number;
    dy: number;
  }) => {
    const flattenedPoints = useMemo(() => {
      const pts = new Float32Array(line.points.length * 2);
      for (let i = 0; i < line.points.length; i++) {
        pts[i * 2] = (line.points[i].x + dx - cropX) * scale;
        pts[i * 2 + 1] = (line.points[i].y + dy - cropY) * scale;
      }
      return Array.from(pts);
    }, [line.points, scale, cropX, cropY, dx, dy]);

    return (
      <Group>
        <Line
          lineCap="round"
          lineJoin="round"
          points={flattenedPoints}
          stroke="rgba(255, 255, 255, 0.15)"
          strokeWidth={line.brushSize * scale}
          strokeScaleEnabled={false}
          perfectDrawEnabled={false}
          shadowForStrokeEnabled={false}
        />
        <Line
          lineCap="round"
          lineJoin="round"
          points={flattenedPoints}
          stroke="white"
          strokeWidth={1.5}
          dash={[4, 4]}
          opacity={0.8}
          strokeScaleEnabled={false}
          perfectDrawEnabled={false}
          shadowForStrokeEnabled={false}
        />
      </Group>
    );
  },
);

const MaskOverlay = memo(
  ({
    adjustments,
    imageHeight,
    imageWidth,
    onMaskInteractionEnd,
    onMaskInteractionStart,
    isToolActive,
    isSelected,
    showBrushStrokes = true,
    onHoverChange,
    onPreviewUpdate,
    onSelect,
    onUpdate,
    scale,
    subMask,
    offsetX,
    offsetY,
    stageScale,
  }: MaskOverlayProps) => {
    const setHovered = useCanvasHover(onHoverChange, !isToolActive && subMask.visible);
    const onMaskMouseEnter = () => !isToolActive && setHovered(true);
    const onMaskMouseLeave = () => !isToolActive && setHovered(false);
    const shapeRef = useRef<any>(null);
    const trRef = useRef<any>(null);
    const rotateStartRef = useRef<any>(null);

    const crop = adjustments.crop;
    const isPercent = crop?.unit === '%';
    const cropX = crop ? (isPercent ? (crop.x / 100) * imageWidth : crop.x) : 0;
    const cropY = crop ? (isPercent ? (crop.y / 100) * imageHeight : crop.y) : 0;
    const cropW = crop ? (isPercent ? (crop.width / 100) * imageWidth : crop.width) : imageWidth;
    const cropH = crop ? (isPercent ? (crop.height / 100) * imageHeight : crop.height) : imageHeight;

    const [p, setP] = useState(subMask.parameters);
    const pRef = useRef(p);
    const isDragging = useRef(false);

    const dragStartPointer = useRef<Coord | null>(null);
    const dragStartParams = useRef<any>(null);

    const getPointer = useCallback(
      (stage: any) => {
        const pos = stage.getPointerPosition();
        if (!pos) return null;
        return { x: pos.x / stageScale - offsetX, y: pos.y / stageScale - offsetY };
      },
      [offsetX, offsetY, stageScale],
    );

    useEffect(() => {
      if (!isDragging.current) {
        setP(subMask.parameters);
        pRef.current = subMask.parameters;
      }
    }, [subMask.parameters]);

    const updateP = useCallback((newP: any) => {
      setP(newP);
      pRef.current = newP;
    }, []);

    const handleMaskTouchStart = useCallback(
      (e: any) => {
        if (e.evt && typeof e.evt.button === 'number' && e.evt.button !== 0) return;

        onMaskInteractionStart(e);
        if (e.evt.cancelable) e.evt.preventDefault();
        e.evt.stopPropagation?.();
      },
      [onMaskInteractionStart],
    );

    const handleMaskTouchEnd = useCallback(() => {
      onMaskInteractionEnd();
    }, [onMaskInteractionEnd]);

    const handleSelect = isToolActive ? undefined : onSelect;

    useEffect(() => {
      if (isSelected && trRef.current && shapeRef.current) {
        trRef.current?.nodes([shapeRef.current]);
        trRef.current?.getLayer().batchDraw();
      }
    }, [isSelected, isToolActive]);

    const lockDragBoundFunc = useCallback(function (this: any) {
      return this.getAbsolutePosition();
    }, []);

    const handleRadialDragStart = useCallback(
      (e: any) => {
        if (e.evt && typeof e.evt.button === 'number' && e.evt.button !== 0) return;
        isDragging.current = true;
        onMaskInteractionStart(e);
        dragStartPointer.current = getPointer(e.target.getStage());
        dragStartParams.current = { ...pRef.current };
      },
      [onMaskInteractionStart, getPointer],
    );

    const handleRadialDragMove = useCallback(
      (e: any) => {
        const pointerPos = getPointer(e.target.getStage());
        if (!pointerPos || !dragStartPointer.current || !dragStartParams.current) return;

        const dx = (pointerPos.x - dragStartPointer.current.x) / scale;
        const dy = (pointerPos.y - dragStartPointer.current.y) / scale;

        const newP = {
          ...dragStartParams.current,
          centerX: dragStartParams.current.centerX + dx,
          centerY: dragStartParams.current.centerY + dy,
        };

        updateP(newP);
        if (onPreviewUpdate) onPreviewUpdate(subMask.id, { parameters: newP });

        onUpdate(subMask.id, { parameters: newP });
      },
      [scale, updateP, onPreviewUpdate, subMask.id, getPointer, onUpdate],
    );

    const handleRadialDragEnd = useCallback(() => {
      isDragging.current = false;
      onMaskInteractionEnd();
      onUpdate(subMask.id, { parameters: pRef.current });
    }, [subMask.id, onMaskInteractionEnd, onUpdate]);

    const handleRadialTransformStart = useCallback(
      (e: any) => {
        isDragging.current = true;
        onMaskInteractionStart(e);
      },
      [onMaskInteractionStart],
    );

    const handleRadialTransform = useCallback(() => {
      const node = shapeRef.current;
      if (!node) return;

      const scaleX = Math.abs(node.scaleX());
      const scaleY = Math.abs(node.scaleY());

      if (pRef.current.radiusX * scaleX < 5 || pRef.current.radiusY * scaleY < 5) {
        node.scaleX(node.lastValidScaleX || 1);
        node.scaleY(node.lastValidScaleY || 1);
      } else {
        node.lastValidScaleX = scaleX;
        node.lastValidScaleY = scaleY;
      }

      const newRadiusX = pRef.current.radiusX * node.scaleX();
      const newRadiusY = pRef.current.radiusY * node.scaleY();

      const newP = {
        ...pRef.current,
        centerX: node.x() / scale + cropX,
        centerY: node.y() / scale + cropY,
        radiusX: newRadiusX,
        radiusY: newRadiusY,
        rotation: node.rotation(),
      };

      if (onPreviewUpdate) {
        onPreviewUpdate(subMask.id, { parameters: newP });
      }

      onUpdate(subMask.id, { parameters: newP });
    }, [onPreviewUpdate, scale, cropX, cropY, subMask.id, onUpdate]);

    const handleRadialTransformEnd = useCallback(() => {
      const node = shapeRef.current;
      if (!node) return;

      const scaleX = node.scaleX();
      const scaleY = node.scaleY();

      const newRadiusX = pRef.current.radiusX * scaleX;
      const newRadiusY = pRef.current.radiusY * scaleY;

      node.scaleX(1);
      node.scaleY(1);

      const newP = {
        ...pRef.current,
        centerX: node.x() / scale + cropX,
        centerY: node.y() / scale + cropY,
        radiusX: newRadiusX,
        radiusY: newRadiusY,
        rotation: node.rotation(),
      };

      updateP(newP);
      isDragging.current = false;
      onMaskInteractionEnd();
      onUpdate(subMask.id, { parameters: newP });
    }, [scale, cropX, cropY, updateP, onMaskInteractionEnd, onUpdate, subMask.id]);

    const setRotateCursor = useCallback(
      (stage: any, pointerPos: any) => {
        const cx = (pRef.current.centerX - cropX) * scale;
        const cy = (pRef.current.centerY - cropY) * scale;
        const angle = Math.atan2(pointerPos.y - cy, pointerPos.x - cx) * (180 / Math.PI);

        const svgStr = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none" stroke="white" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" style="filter: drop-shadow(0px 1px 2px rgba(0,0,0,0.8));">
          <g transform="rotate(${Math.round(angle)} 16 16)">
            <path d="M 23 9 A 10 10 0 0 1 23 23" />
            <path d="M 28 9 L 23 9 L 23 14" />
            <path d="M 28 23 L 23 23 L 23 18" />
          </g>
        </svg>`;
        const encodedSvg = encodeURIComponent(svgStr);
        stage.container().style.cursor = `url('data:image/svg+xml;utf8,${encodedSvg}') 16 16, crosshair`;
      },
      [cropX, cropY, scale],
    );

    const handleRotateStart = useCallback(
      (e: any) => {
        if (e.evt && typeof e.evt.button === 'number' && e.evt.button !== 0) return;

        isDragging.current = true;
        onMaskInteractionStart(e);
        e.cancelBubble = true;
        if (e.evt && e.evt.cancelable) e.evt.preventDefault();

        const stage = e.target.getStage();
        const pointer = getPointer(stage);
        if (!pointer) return;

        const cx = (pRef.current.centerX - cropX) * scale;
        const cy = (pRef.current.centerY - cropY) * scale;

        const startAngle = Math.atan2(pointer.y - cy, pointer.x - cx);
        rotateStartRef.current = {
          angle: startAngle,
          rotation: pRef.current.rotation || 0,
        };
      },
      [onMaskInteractionStart, cropX, cropY, scale, getPointer],
    );

    const handleRotateMove = useCallback(
      (e: any) => {
        if (!rotateStartRef.current) return;
        const stage = e.target.getStage();
        const pointer = getPointer(stage);
        if (!pointer) return;

        setRotateCursor(stage, pointer);

        const cx = (pRef.current.centerX - cropX) * scale;
        const cy = (pRef.current.centerY - cropY) * scale;

        const currentAngle = Math.atan2(pointer.y - cy, pointer.x - cx);
        const angleDiff = currentAngle - rotateStartRef.current.angle;
        const angleDiffDeg = (angleDiff * 180) / Math.PI;

        const newRotation = rotateStartRef.current.rotation + angleDiffDeg;

        const newP = {
          ...pRef.current,
          rotation: newRotation,
        };

        updateP(newP);
        if (onPreviewUpdate) onPreviewUpdate(subMask.id, { parameters: newP });
        onUpdate(subMask.id, { parameters: newP });
      },
      [cropX, cropY, scale, updateP, onPreviewUpdate, subMask.id, setRotateCursor, getPointer, onUpdate],
    );

    const handleRotateEnd = useCallback(
      (e: any) => {
        isDragging.current = false;
        rotateStartRef.current = null;
        onMaskInteractionEnd();
        onUpdate(subMask.id, { parameters: pRef.current });

        if (e?.target?.getStage) {
          e.target.getStage().container().style.cursor = '';
        }
      },
      [subMask.id, onMaskInteractionEnd, onUpdate],
    );

    const handleRotateHoverMove = useCallback(
      (e: any) => {
        if (isToolActive || isDragging.current) return;
        const stage = e.target.getStage();
        const pointer = getPointer(stage);
        if (pointer) setRotateCursor(stage, pointer);
      },
      [isToolActive, setRotateCursor, getPointer],
    );

    const handleRotateMouseEnter = useCallback(
      (e: any) => {
        onMaskMouseEnter();
        if (!isToolActive && !isDragging.current) {
          const stage = e.target.getStage();
          const pointer = getPointer(stage);
          if (pointer) setRotateCursor(stage, pointer);
        }
      },
      [onMaskMouseEnter, isToolActive, setRotateCursor, getPointer],
    );

    const handleRotateMouseLeave = useCallback(
      (e: any) => {
        onMaskMouseLeave();
        if (!isDragging.current) {
          const stage = e.target.getStage();
          stage.container().style.cursor = '';
        }
      },
      [onMaskMouseLeave],
    );

    const handleLinearGroupDragStart = useCallback(
      (e: any) => {
        if (e.evt && typeof e.evt.button === 'number' && e.evt.button !== 0) return;
        isDragging.current = true;
        onMaskInteractionStart(e);
        dragStartPointer.current = getPointer(e.target.getStage());
        dragStartParams.current = { ...pRef.current };
        e.cancelBubble = true;
      },
      [onMaskInteractionStart, getPointer],
    );

    const handleLinearGroupDragMove = useCallback(
      (e: any) => {
        const pointerPos = getPointer(e.target.getStage());
        if (!pointerPos || !dragStartPointer.current || !dragStartParams.current) return;

        const dx = (pointerPos.x - dragStartPointer.current.x) / scale;
        const dy = (pointerPos.y - dragStartPointer.current.y) / scale;

        const newP = {
          ...dragStartParams.current,
          startX: dragStartParams.current.startX + dx,
          startY: dragStartParams.current.startY + dy,
          endX: dragStartParams.current.endX + dx,
          endY: dragStartParams.current.endY + dy,
        };

        updateP(newP);
        if (onPreviewUpdate) onPreviewUpdate(subMask.id, { parameters: newP });
        onUpdate(subMask.id, { parameters: newP });
      },
      [scale, updateP, onPreviewUpdate, subMask.id, getPointer, onUpdate],
    );

    const handleLinearGroupDragEnd = useCallback(
      (e: any) => {
        isDragging.current = false;
        e.cancelBubble = true;
        onMaskInteractionEnd();
        onUpdate(subMask.id, { parameters: pRef.current });
      },
      [subMask.id, onMaskInteractionEnd, onUpdate],
    );

    const handleLinearPointDragStart = useCallback(
      (e: any) => {
        if (e.evt && typeof e.evt.button === 'number' && e.evt.button !== 0) return;
        isDragging.current = true;
        onMaskInteractionStart(e);
        e.cancelBubble = true;
      },
      [onMaskInteractionStart],
    );

    const handleLinearPointDragMove = useCallback(
      (e: any, pointType: string) => {
        const stage = e.target.getStage();
        const pointerPos = getPointer(stage);
        if (!pointerPos) return;

        const newX = pointerPos.x / scale + cropX;
        const newY = pointerPos.y / scale + cropY;

        const newP = { ...pRef.current };
        if (pointType === 'start') {
          newP.startX = newX;
          newP.startY = newY;
        } else {
          newP.endX = newX;
          newP.endY = newY;
        }
        updateP(newP);
        if (onPreviewUpdate) onPreviewUpdate(subMask.id, { parameters: newP });
        onUpdate(subMask.id, { parameters: newP });
      },
      [scale, cropX, cropY, updateP, onPreviewUpdate, subMask.id, getPointer, onUpdate],
    );

    const handleLinearRangeDragMove = useCallback(
      (e: any) => {
        const stage = e.target.getStage();
        const pointerPos = getPointer(stage);
        if (!pointerPos) return;

        const { startX, startY, endX, endY } = pRef.current;
        const sX = (startX - cropX) * scale;
        const sY = (startY - cropY) * scale;
        const eX = (endX - cropX) * scale;
        const eY = (endY - cropY) * scale;

        const dx = eX - sX;
        const dy = eY - sY;
        const len = Math.sqrt(dx * dx + dy * dy);

        let newRange = pRef.current.range;
        if (len > 0) {
          const dist = Math.abs(dx * (sY - pointerPos.y) - (sX - pointerPos.x) * dy) / len;
          newRange = Math.max(0.1, dist / scale);
        }

        const newP = { ...pRef.current, range: newRange };
        updateP(newP);
        if (onPreviewUpdate) onPreviewUpdate(subMask.id, { parameters: newP });

        onUpdate(subMask.id, { parameters: newP });
      },
      [scale, cropX, cropY, updateP, onPreviewUpdate, subMask.id, getPointer, onUpdate],
    );

    const handleLinearPointDragEnd = useCallback(
      (e: any) => {
        isDragging.current = false;
        e.cancelBubble = true;
        onMaskInteractionEnd();
        onUpdate(subMask.id, { parameters: pRef.current });
      },
      [subMask.id, onMaskInteractionEnd, onUpdate],
    );

    if (!subMask.visible) {
      return null;
    }

    const commonProps = {
      dash: [4, 4],
      // A see-through outline needs no off-screen copy of the whole stage to draw correctly.
      perfectDrawEnabled: false,
      onClick: handleSelect,
      onTap: handleSelect,
      opacity: isSelected ? 1 : 0.7,
      stroke: isSelected
        ? '#0ea5e9'
        : subMask.mode === SubMaskMode.Subtractive
          ? '#f43f5e'
          : subMask.mode === SubMaskMode.Intersect
            ? '#a855f7'
            : 'white',
      strokeScaleEnabled: false,
      strokeWidth: isSelected ? 3 : 2,
    };

    if (subMask.type === Mask.AiSubject || subMask.type === Mask.QuickEraser) {
      const { startX, startY, endX, endY } = p;
      if (startX !== undefined && startY !== undefined && endX !== undefined && endY !== undefined) {
        const isPoint = Math.abs(startX - endX) < 1e-6 && Math.abs(startY - endY) < 1e-6;
        if (isPoint) {
          return (
            <Circle
              x={(startX - cropX) * scale}
              y={(startY - cropY) * scale}
              radius={5}
              stroke={isSelected ? '#0ea5e9' : 'white'}
              strokeWidth={2}
              listening={!isToolActive}
              onClick={handleSelect}
              onTap={handleSelect}
              onTouchEnd={handleMaskTouchEnd}
              onTouchStart={handleMaskTouchStart}
              onMouseEnter={onMaskMouseEnter}
              onMouseLeave={onMaskMouseLeave}
              shadowColor="black"
              shadowBlur={2}
              shadowOpacity={0.8}
            />
          );
        } else {
          return (
            <Rect
              height={Math.max(0.1, Math.abs(endY - startY) * scale)}
              onMouseEnter={onMaskMouseEnter}
              onMouseLeave={onMaskMouseLeave}
              onTouchEnd={handleMaskTouchEnd}
              onTouchStart={handleMaskTouchStart}
              width={Math.max(0.1, Math.abs(endX - startX) * scale)}
              x={(Math.min(startX, endX) - cropX) * scale}
              y={(Math.min(startY, endY) - cropY) * scale}
              {...commonProps}
            />
          );
        }
      }
      return null;
    }

    if (subMask.type === Mask.Brush || subMask.type === Mask.Clone || subMask.type === Mask.Heal) {
      const { lines = [] } = p;
      const source = isCleanupType(subMask.type) ? getCleanupSource(p) : null;
      const center = source && getStrokesCenter(lines);

      return (
        <Group
          onClick={handleSelect}
          onTap={handleSelect}
          onTouchEnd={handleMaskTouchEnd}
          onTouchStart={handleMaskTouchStart}
        >
          <Group visible={showBrushStrokes !== false}>
            {/* Invisible, only there to be clicked, which no tool allows. */}
            {!isToolActive &&
              lines.map((line: DrawnLine, i: number) => (
                <OptimizedBrushLine key={i} line={line} scale={scale} cropX={cropX} cropY={cropY} />
              ))}

            {source &&
              center &&
              isSelected &&
              lines.map((line: DrawnLine, i: number) => (
                <SourcePreviewLine
                  key={`source-${i}`}
                  line={line}
                  scale={scale}
                  cropX={cropX}
                  cropY={cropY}
                  dx={source.x - center.x}
                  dy={source.y - center.y}
                />
              ))}
          </Group>

          {source && isSelected && (
            <Group x={(source.x - cropX) * scale} y={(source.y - cropY) * scale}>
              <Circle
                radius={6 / stageScale}
                stroke="white"
                strokeWidth={2 / stageScale}
                shadowColor="black"
                shadowBlur={2 / stageScale}
              />
              <Circle
                radius={6 / stageScale}
                stroke="black"
                strokeWidth={1 / stageScale}
                dash={[2 / stageScale, 2 / stageScale]}
              />
              <Line
                points={[-10 / stageScale, 0, 10 / stageScale, 0]}
                stroke="white"
                strokeWidth={1.5 / stageScale}
                shadowColor="black"
                shadowBlur={2 / stageScale}
              />
              <Line
                points={[0, -10 / stageScale, 0, 10 / stageScale]}
                stroke="white"
                strokeWidth={1.5 / stageScale}
                shadowColor="black"
                shadowBlur={2 / stageScale}
              />
            </Group>
          )}
        </Group>
      );
    }

    if (subMask.type === Mask.Radial) {
      const { centerX, centerY, radiusX, radiusY, rotation } = p;
      if (p.isInitialDraw && (radiusX < 1 || radiusY < 2)) return null;

      return (
        <Group>
          {isSelected && !isToolActive && (
            <Ellipse
              x={(centerX - cropX) * scale}
              y={(centerY - cropY) * scale}
              radiusX={Math.max(0.1, radiusX * scale) + 35}
              radiusY={Math.max(0.1, radiusY * scale) + 35}
              rotation={rotation}
              fill="transparent"
              draggable
              dragBoundFunc={lockDragBoundFunc}
              onDragStart={handleRotateStart}
              onDragMove={handleRotateMove}
              onDragEnd={handleRotateEnd}
              onMouseEnter={handleRotateMouseEnter}
              onMouseMove={handleRotateHoverMove}
              onMouseLeave={handleRotateMouseLeave}
              onTouchStart={handleRotateStart}
              onTouchMove={handleRotateMove}
              onTouchEnd={handleRotateEnd}
            />
          )}

          <Ellipse
            {...commonProps}
            ref={shapeRef}
            fill="transparent"
            draggable={!isToolActive}
            dragBoundFunc={lockDragBoundFunc}
            onDragStart={handleRadialDragStart}
            onDragMove={handleRadialDragMove}
            onDragEnd={handleRadialDragEnd}
            onMouseEnter={(e: any) => {
              onMaskMouseEnter();
              if (!isToolActive && !isDragging.current) {
                e.target.getStage().container().style.cursor = 'move';
              }
            }}
            onMouseLeave={(e: any) => {
              onMaskMouseLeave();
              if (!isDragging.current && e?.target?.getStage) {
                e.target.getStage().container().style.cursor = '';
              }
            }}
            onTouchEnd={handleMaskTouchEnd}
            onTouchStart={handleMaskTouchStart}
            radiusX={Math.max(0.1, radiusX * scale)}
            radiusY={Math.max(0.1, radiusY * scale)}
            rotation={rotation}
            x={(centerX - cropX) * scale}
            y={(centerY - cropY) * scale}
          />
          {isSelected && !isToolActive && (
            <Transformer
              ref={trRef}
              centeredScaling={true}
              rotateEnabled={false}
              enabledAnchors={[
                'top-left',
                'top-right',
                'bottom-left',
                'bottom-right',
                'top-center',
                'bottom-center',
                'middle-left',
                'middle-right',
              ]}
              onMouseDown={(e) => {
                if (e.evt && typeof e.evt.button === 'number' && e.evt.button !== 0) return;
                e.cancelBubble = true;
                e.evt.preventDefault();
              }}
              onTouchStart={(e) => {
                handleMaskTouchStart(e);
                e.cancelBubble = true;
                e.evt.preventDefault();
              }}
              onTouchEnd={handleMaskTouchEnd}
              boundBoxFunc={(oldBox, newBox) => {
                if (Math.abs(newBox.width) < 5 || Math.abs(newBox.height) < 5) {
                  return oldBox;
                }
                return newBox;
              }}
              onTransformStart={handleRadialTransformStart}
              onTransform={handleRadialTransform}
              onTransformEnd={handleRadialTransformEnd}
              onMouseEnter={onMaskMouseEnter}
              onMouseLeave={onMaskMouseLeave}
            />
          )}
        </Group>
      );
    }

    if (subMask.type === Mask.Linear) {
      const defaultRange = Math.min(cropW, cropH) * 0.1;
      const { startX, startY, endX, endY, range = defaultRange } = p;

      const flickDistX = startX - endX;
      const flickDistY = startY - endY;
      if (p.isInitialDraw && Math.sqrt(flickDistX * flickDistX + flickDistY * flickDistY) < 1) return null;

      const sX = (startX - cropX) * scale;
      const sY = (startY - cropY) * scale;
      const eX = (endX - cropX) * scale;
      const eY = (endY - cropY) * scale;
      const r = range * scale;

      const idx = endX - startX;
      const idy = endY - startY;
      const angle = Math.atan2(idy, idx);
      const angleDeg = (angle * 180) / Math.PI;

      const centerX = sX + (eX - sX) / 2;
      const centerY = sY + (eY - sY) / 2;

      const nx = -Math.sin(angle);
      const ny = Math.cos(angle);
      const dx_norm = Math.cos(angle);
      const dy_norm = Math.sin(angle);

      const EXT = 5000;
      const topRangePts = [
        sX + nx * r - dx_norm * EXT,
        sY + ny * r - dy_norm * EXT,
        eX + nx * r + dx_norm * EXT,
        eY + ny * r + dy_norm * EXT,
      ];
      const botRangePts = [
        sX - nx * r - dx_norm * EXT,
        sY - ny * r - dy_norm * EXT,
        eX - nx * r + dx_norm * EXT,
        eY - ny * r + dy_norm * EXT,
      ];

      const lineProps = {
        ...commonProps,
        strokeWidth: isSelected ? 2.5 : 2,
        dash: [6, 6],
        hitStrokeWidth: 40,
      };

      const showFeatherLines = isSelected && (!isToolActive || p.isInitialDraw);

      return (
        <Group>
          <Group
            x={centerX}
            y={centerY}
            rotation={angleDeg}
            draggable={isSelected && !isToolActive}
            dragBoundFunc={lockDragBoundFunc}
            onDragStart={handleLinearGroupDragStart}
            onDragMove={handleLinearGroupDragMove}
            onDragEnd={handleLinearGroupDragEnd}
            onClick={handleSelect}
            onTap={handleSelect}
            onTouchEnd={handleMaskTouchEnd}
            onTouchStart={handleMaskTouchStart}
            onMouseEnter={(e: any) => {
              onMaskMouseEnter();
              if (!isToolActive) e.target.getStage().container().style.cursor = 'move';
            }}
            onMouseLeave={(e: any) => {
              onMaskMouseLeave();
              e.target.getStage().container().style.cursor = '';
            }}
          >
            <Line points={[-5000, 0, 5000, 0]} {...lineProps} dash={[2, 3]} />
          </Group>

          {showFeatherLines && (
            <>
              <Line
                points={topRangePts}
                {...lineProps}
                draggable={!isToolActive}
                dragBoundFunc={lockDragBoundFunc}
                onDragStart={handleLinearPointDragStart}
                onDragMove={handleLinearRangeDragMove}
                onDragEnd={handleLinearPointDragEnd}
                onTouchEnd={handleMaskTouchEnd}
                onTouchStart={handleMaskTouchStart}
                onMouseEnter={(e: any) => {
                  onMaskMouseEnter();
                  if (!isToolActive) e.target.getStage().container().style.cursor = 'row-resize';
                }}
                onMouseLeave={(e: any) => {
                  onMaskMouseLeave();
                  e.target.getStage().container().style.cursor = '';
                }}
              />
              <Line
                points={botRangePts}
                {...lineProps}
                draggable={!isToolActive}
                dragBoundFunc={lockDragBoundFunc}
                onDragStart={handleLinearPointDragStart}
                onDragMove={handleLinearRangeDragMove}
                onDragEnd={handleLinearPointDragEnd}
                onTouchEnd={handleMaskTouchEnd}
                onTouchStart={handleMaskTouchStart}
                onMouseEnter={(e: any) => {
                  onMaskMouseEnter();
                  if (!isToolActive) e.target.getStage().container().style.cursor = 'row-resize';
                }}
                onMouseLeave={(e: any) => {
                  onMaskMouseLeave();
                  e.target.getStage().container().style.cursor = '';
                }}
              />
            </>
          )}

          {isSelected && !isToolActive && (
            <>
              <Circle
                x={sX}
                y={sY}
                radius={8 / stageScale}
                fill="#0ea5e9"
                stroke="white"
                strokeWidth={2 / stageScale}
                draggable
                dragBoundFunc={lockDragBoundFunc}
                onDragStart={handleLinearPointDragStart}
                onDragMove={(e) => handleLinearPointDragMove(e, 'start')}
                onDragEnd={handleLinearPointDragEnd}
                onTouchEnd={handleMaskTouchEnd}
                onTouchStart={handleMaskTouchStart}
                onMouseEnter={(e: any) => {
                  onMaskMouseEnter();
                  e.target.getStage().container().style.cursor = 'grab';
                }}
                onMouseLeave={(e: any) => {
                  onMaskMouseLeave();
                  e.target.getStage().container().style.cursor = '';
                }}
              />
              <Circle
                x={eX}
                y={eY}
                radius={8 / stageScale}
                fill="#0ea5e9"
                stroke="white"
                strokeWidth={2 / stageScale}
                draggable
                dragBoundFunc={lockDragBoundFunc}
                onDragStart={handleLinearPointDragStart}
                onDragMove={(e) => handleLinearPointDragMove(e, 'end')}
                onDragEnd={handleLinearPointDragEnd}
                onTouchEnd={handleMaskTouchEnd}
                onTouchStart={handleMaskTouchStart}
                onMouseEnter={(e: any) => {
                  onMaskMouseEnter();
                  e.target.getStage().container().style.cursor = 'grab';
                }}
                onMouseLeave={(e: any) => {
                  onMaskMouseLeave();
                  e.target.getStage().container().style.cursor = '';
                }}
              />
            </>
          )}

          {!isSelected && (
            <>
              <Line
                points={topRangePts}
                {...lineProps}
                opacity={0.7}
                stroke="white"
                listening={true}
                onClick={handleSelect}
                onTap={handleSelect}
                onTouchEnd={handleMaskTouchEnd}
                onTouchStart={handleMaskTouchStart}
                onMouseEnter={(e: any) => {
                  onMaskMouseEnter();
                  if (!isToolActive) e.target.getStage().container().style.cursor = 'row-resize';
                }}
                onMouseLeave={(e: any) => {
                  onMaskMouseLeave();
                  e.target.getStage().container().style.cursor = '';
                }}
              />
              <Line
                points={botRangePts}
                {...lineProps}
                opacity={0.7}
                stroke="white"
                listening={true}
                onClick={handleSelect}
                onTap={handleSelect}
                onTouchEnd={handleMaskTouchEnd}
                onTouchStart={handleMaskTouchStart}
                onMouseEnter={(e: any) => {
                  onMaskMouseEnter();
                  if (!isToolActive) e.target.getStage().container().style.cursor = 'row-resize';
                }}
                onMouseLeave={(e: any) => {
                  onMaskMouseLeave();
                  e.target.getStage().container().style.cursor = '';
                }}
              />
            </>
          )}
        </Group>
      );
    }

    if (subMask.type === Mask.Color || subMask.type === Mask.Luminance || subMask.type === Mask.AiDepth) {
      const { targetX, targetY } = p;
      if (targetX !== undefined && targetX >= 0 && targetY !== undefined && targetY >= 0) {
        return (
          <Circle
            x={(targetX - cropX) * scale}
            y={(targetY - cropY) * scale}
            radius={5}
            stroke={isSelected ? '#0ea5e9' : 'white'}
            strokeWidth={2}
            listening={false}
            onTouchEnd={handleMaskTouchEnd}
            onTouchStart={handleMaskTouchStart}
            shadowColor="black"
            shadowBlur={2}
            shadowOpacity={0.8}
          />
        );
      }
      return null;
    }
    return null;
  },
);

/**
 * The targeted adjustment cursor, after Lightroom Classic's: a crosshair at the sampled
 * point and an up/down arrow pair for the drag. Drawn white over a dark outline so it
 * shows on light and dark photos.
 */
const TARGETED_ADJUSTMENT_CURSOR = (() => {
  const shapes = `<circle cx="11" cy="11" r="4" fill="none"/>
    <path d="M11 1v6M11 15v6M1 11h6M15 11h6" fill="none"/>
    <path d="M25 15l-3.5 4.5h7z M25 30l-3.5-4.5h7z" stroke-linejoin="round"/>`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">
    <g stroke="rgba(0,0,0,0.75)" stroke-width="3" fill="rgba(0,0,0,0.75)">${shapes}</g>
    <g stroke="white" stroke-width="1.25" fill="white">${shapes}</g>
  </svg>`;
  return `url('data:image/svg+xml;utf8,${encodeURIComponent(svg)}') 11 11, crosshair`;
})();

/**
 * The cursor of every tool that samples the photo with a click (White Balance, Point Color, Zone
 * Editor, Color and Luminance range masks, depth pick): the pipette the panels show, sampling at
 * its tip, drawn like the targeted adjustment cursor. Tools that draw or place keep the crosshair.
 */
const EYEDROPPER_CURSOR = (() => {
  const shapes = `<path d="m2 22 1-1h3l9-9"/><path d="M3 21v-3l9-9"/>
    <path d="m15 6 3.4-3.4a2.1 2.1 0 1 1 3 3L18 9l.4.4a2.1 2.1 0 1 1-3 3l-3.8-3.8a2.1 2.1 0 1 1 3-3l.4.4Z"/>`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke-linecap="round" stroke-linejoin="round">
    <g stroke="rgba(0,0,0,0.75)" stroke-width="3.5">${shapes}</g>
    <g stroke="white" stroke-width="1.5">${shapes}</g>
  </svg>`;
  return `url('data:image/svg+xml;utf8,${encodeURIComponent(svg)}') 2 22, crosshair`;
})();

const ImageCanvas = memo(
  ({
    appSettings,
    activeAiPatchContainerId,
    activeAiSubMaskId,
    activeMaskContainerId,
    activeMaskId,
    adjustments,
    brushSettings,
    crop,
    finalPreviewUrl,
    handleCropComplete,
    imageFitInset,
    imageRenderSize,
    interactivePatch,
    isAiEditing,
    isCropping,
    isMaskControlHovered,
    isMasking,
    isPhotoHeld,
    isSliderDragging,
    isStraightenActive,
    isRotationActive,
    maskOverlayUrl,
    onGenerateAiMask,
    onLiveMaskPreview,
    onManualCleanup,
    onQuickErase,
    onSelectAiSubMask,
    onSelectMask,
    onSelectAiPatchContainer,
    onSelectMaskContainer,
    onRotationDragStart,
    onRotationDragChange,
    onRotationDragEnd,
    onStraighten,
    selectedImage,
    setCrop,
    setIsMaskHovered,
    setIsMaskTouchInteracting,
    showOriginal,
    useNativePreview,
    uncroppedAdjustedPreviewUrl,
    updateSubMask,
    setAdjustments,
    overlayRotation,
    overlayMode,
    cursorStyle,
    isMaxZoom,
    liveRotation,
    transformState,
    hasRenderedFirstFrame,
  }: ImageCanvasProps) => {
    const [isCropViewVisible, setIsCropViewVisible] = useState(false);
    const cropImageRef = useRef<HTMLImageElement>(null);
    const [displayedMaskUrl, setDisplayedMaskUrl] = useState<string | null>(null);
    const [localInitialDrawParams, setLocalInitialDrawParams] = useState<any>(null);
    const [isMaskInteractionActive, setIsMaskInteractionActive] = useState(false);
    const [hoveredMarkerId, setHoveredMarkerId] = useState<string | null>(null);
    const isDrawing = useRef(false);
    const drawingStageRef = useRef<any>(null);
    const dragStartPointer = useRef<Coord | null>(null);
    /** Counts Colour/Luminance picks, so only the latest pick's sampled tone is applied. */
    const maskPickRef = useRef(0);
    const lastBrushPoint = useRef<Coord | null>(null);
    const currentLine = useRef<DrawnLine | null>(null);
    const previewBoxRef = useRef<{ start: Coord; end: Coord } | null>(null);
    const [previewBox, setPreviewBox] = useState<{ start: Coord; end: Coord } | null>(null);
    const [isBrushStrokeActive, setIsBrushStrokeActive] = useState(false);
    const pendingStrokePreview = useRef<MaskContainer | AiPatch | null>(null);
    const strokePreviewFrame = useRef<number | null>(null);
    const isStrokeOverrideActive = useRef(false);

    // The brush cursor is moved on the canvas directly, so it keeps up with the pointer however
    // long the editor takes to render.
    const cursorPreview = useRef<CursorPreview>({ x: 0, y: 0, visible: false });
    const brushCursorNode = useRef<Konva.Group | null>(null);
    const updateCursorPreview = useCallback((change: Partial<CursorPreview>) => {
      Object.assign(cursorPreview.current, change);
      brushCursorNode.current?.setAttrs(change);
    }, []);
    const attachBrushCursor = useCallback((node: Konva.Group | null) => {
      brushCursorNode.current = node;
      node?.setAttrs(cursorPreview.current);
    }, []);
    const [straightenLine, setStraightenLine] = useState<any>(null);
    const isStraightening = useRef(false);

    const [displayState, setDisplayState] = useState({
      base: finalPreviewUrl || selectedImage.thumbnailUrl,
      fade: null as string | null,
    });
    const [isFadingIn, setIsFadingIn] = useState(false);
    const prevImageIdentityRef = useRef(selectedImage.thumbnailUrl);
    const hasRenderSize = imageRenderSize.width > 0 && imageRenderSize.height > 0;
    // Until the image's own size is known, the thumbnail's size frames the lit area in Lights Out, so the hole
    // matches the fitted thumbnail instead of the whole stage.
    const thumbnailSize = useImageNaturalSize(hasRenderSize ? null : selectedImage.thumbnailUrl);

    const [baseTool, setBaseTool] = useState<ToolType>(brushSettings?.tool ?? ToolType.Brush);
    const [isAltPressed, setIsAltPressed] = useState(false);
    const [isCtrlPressed, setIsCtrlPressed] = useState(false);
    const retainedPatchRef = useRef<typeof interactivePatch>(null);

    const isWgpuActive =
      useNativePreview && appSettings?.useWgpuRenderer !== false && selectedImage?.isReady && hasRenderedFirstFrame;
    // The thumbnail stands in until the photo's final render is ready; without either, nothing is shown or lit.
    const isPhotoShown = !isPhotoHeld && (isWgpuActive || !!finalPreviewUrl || !!selectedImage.thumbnailUrl);
    const { t } = useTranslation();
    const osPlatform = useOsPlatform();
    const modifierKey = osPlatform === 'macos' ? 'Cmd' : 'Ctrl';

    /** The last Clone or Heal repair, after the ones before it. */
    const cleanupQueue = useRef<Promise<void>>(Promise.resolve());
    /** The Clone and Heal components whose saved repair is not there yet, once per repair. */
    const pendingRepairs = useRef<Array<string>>([]);
    /** The edit a Clone or Heal stroke makes once it is painted; null when it joins the active one. */
    const newSpot = useRef<AiPatch | null>(null);
    /** Where the straight line of a Shift-click in Clone or Heal starts, until the stroke ends. */
    const straightLineStart = useRef<Coord | null>(null);
    /** Clone's or Heal's source while it is dragged, and from the pointer to it. */
    const [draggedSource, setDraggedSource] = useState<Coord | null>(null);
    const sourceGrab = useRef<Coord | null>(null);

    const paddingX = imageRenderSize.width * 0.5;
    const paddingY = imageRenderSize.height * 0.5;

    const stageLeft = imageRenderSize.offsetX - paddingX;
    const stageTop = imageRenderSize.offsetY - paddingY;
    const stageWidth = imageRenderSize.width > 0 ? imageRenderSize.width + paddingX * 2 : 0;
    const stageHeight = imageRenderSize.height > 0 ? imageRenderSize.height + paddingY * 2 : 0;

    const groupOffsetX = paddingX;
    const groupOffsetY = paddingY;

    const [settledScale, setSettledScale] = useState(transformState.scale);
    useEffect(() => {
      const timer = setTimeout(() => {
        setSettledScale(transformState.scale);
      }, 150);
      return () => clearTimeout(timer);
    }, [transformState.scale]);

    // Konva draws the stage at the screen's pixel ratio, so the limit counts device pixels: each
    // canvas of the stage stays within 4092 of them a side, which keeps its scene, hit and buffer
    // canvases inside WebKit's canvas memory (past it, drawing throws and blanks the window).
    const devicePixelRatio = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    const maxDimension = Math.max(stageWidth, stageHeight, 1) * devicePixelRatio;
    const maxSafeScale = Math.max(1, Math.min(settledScale, 4092 / maxDimension));

    const getCanvasPointer = useCallback(
      (stage: any) => {
        const pos = stage.getPointerPosition();
        if (!pos) return null;
        return {
          x: pos.x / maxSafeScale - groupOffsetX,
          y: pos.y / maxSafeScale - groupOffsetY,
        };
      },
      [groupOffsetX, groupOffsetY, maxSafeScale],
    );

    useEffect(() => {
      if (interactivePatch) {
        retainedPatchRef.current = interactivePatch;
      }
    }, [interactivePatch]);

    useEffect(() => {
      const newSrc = finalPreviewUrl || selectedImage.thumbnailUrl;
      const isNewImage = prevImageIdentityRef.current !== selectedImage.thumbnailUrl;

      if (isNewImage) {
        prevImageIdentityRef.current = selectedImage.thumbnailUrl;
        setDisplayState({ base: newSrc, fade: null });
        setIsFadingIn(false);
        return;
      }

      if (isSliderDragging) {
        setDisplayState({ base: newSrc, fade: null });
        setIsFadingIn(false);
      } else {
        if (displayState.base !== newSrc && displayState.base) {
          setDisplayState((prev) => ({ base: prev.base, fade: newSrc }));
          setIsFadingIn(false);

          let frame1: number;
          let frame2: number;

          frame1 = requestAnimationFrame(() => {
            frame2 = requestAnimationFrame(() => {
              setIsFadingIn(true);
            });
          });

          const timer = setTimeout(() => {
            setDisplayState({ base: newSrc, fade: null });
            setIsFadingIn(false);
          }, 150);

          return () => {
            cancelAnimationFrame(frame1);
            cancelAnimationFrame(frame2);
            clearTimeout(timer);
          };
        } else {
          setDisplayState({ base: newSrc, fade: null });
          setIsFadingIn(false);
        }
      }
    }, [finalPreviewUrl, selectedImage.thumbnailUrl, isSliderDragging]);

    useEffect(() => {
      setBaseTool(brushSettings?.tool ?? ToolType.Brush);
    }, [brushSettings?.tool]);

    useEffect(() => {
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Alt') {
          e.preventDefault();
          (window as any).altKeyDown = true;
          setIsAltPressed(true);
        }
        if (e.key === 'Control' || e.key === 'Meta') {
          (window as any).ctrlKeyDown = true;
          setIsCtrlPressed(true);
        }
      };
      const handleKeyUp = (e: KeyboardEvent) => {
        if (e.key === 'Alt') {
          e.preventDefault();
          (window as any).altKeyDown = false;
          setIsAltPressed(false);
        }
        if (e.key === 'Control' || e.key === 'Meta') {
          (window as any).ctrlKeyDown = false;
          setIsCtrlPressed(false);
        }
      };
      const handleBlur = () => {
        (window as any).altKeyDown = false;
        setIsAltPressed(false);
        (window as any).ctrlKeyDown = false;
        setIsCtrlPressed(false);
      };

      window.addEventListener('keydown', handleKeyDown);
      window.addEventListener('keyup', handleKeyUp);
      window.addEventListener('blur', handleBlur);

      return () => {
        window.removeEventListener('keydown', handleKeyDown);
        window.removeEventListener('keyup', handleKeyUp);
        window.removeEventListener('blur', handleBlur);
        (window as any).altKeyDown = false;
        (window as any).ctrlKeyDown = false;
      };
    }, []);

    const activeContainer = useMemo(() => {
      if (isMasking) {
        return adjustments.masks.find((c: MaskContainer) => c.id === activeMaskContainerId);
      }
      if (isAiEditing) {
        return adjustments.aiPatches.find((p: AiPatch) => p.id === activeAiPatchContainerId);
      }
      return null;
    }, [
      adjustments.masks,
      adjustments.aiPatches,
      activeMaskContainerId,
      activeAiPatchContainerId,
      isMasking,
      isAiEditing,
    ]);

    const activeSubMask = useMemo(() => {
      if (!activeContainer) {
        return null;
      }
      if (isMasking) {
        return activeContainer.subMasks.find((m: SubMask) => m.id === activeMaskId);
      }
      if (isAiEditing) {
        return activeContainer.subMasks.find((m: SubMask) => m.id === activeAiSubMaskId);
      }
      return null;
    }, [activeContainer, activeMaskId, activeAiSubMaskId, isMasking, isAiEditing]);

    const effectiveImageDimensions = useMemo(() => {
      const steps = adjustments.orientationSteps || 0;
      const w = selectedImage.width || 0;
      const h = selectedImage.height || 0;
      if (steps === 1 || steps === 3) {
        return { width: h, height: w };
      }
      return { width: w, height: h };
    }, [selectedImage.width, selectedImage.height, adjustments.orientationSteps]);

    const { x: cropX, y: cropY } = getCropOrigin(
      adjustments.crop,
      effectiveImageDimensions.width,
      effectiveImageDimensions.height,
    );

    const effectiveZoomScale = transformState.scale > 0 ? transformState.scale : 1;
    // Point Color, Zone Color Grading and white balance pick on a click (or a rectangle); the other pipettes drag.
    const isClickPicking = useEditorStore((state) => isClickPickTarget(state.targetedAdjustment));

    const {
      isActive: isTargetedAdjustmentActive,
      pickArea,
      start: startTargetedAdjustment,
      reset: resetTargetedAdjustment,
    } = useTargetedAdjustment({
      activeMaskContainerId,
      getCanvasPointer,
      imageRenderSize,
      isMasking,
      zoomScale: effectiveZoomScale,
      setAdjustments,
    });

    // Zone Color Grading's hover readout reads the zone under the cursor while its panel is open.
    const photoFrameRef = useRef<SVGSVGElement>(null);
    const isZoneTintPanelOpen = useUIStore((state) => state.activeRightPanel === Panel.ZoneTint);
    useZoneHoverReadout(photoFrameRef, isZoneTintPanelOpen && hasRenderSize && isPhotoShown && !isCropViewVisible);
    // Its Alt/Option mask preview shows in the mask overlay's place.
    const zoneTintOverlayUrl = useZoneTintOverlay(isZoneTintPanelOpen && !isCropViewVisible);

    const isMaskShapeDragging = useEditorStore((state) => state.isMaskShapeDragging);
    const activeRelightLightId = useEditorStore((state) => state.activeRelightLightId);
    const isRelightBrushActive = useEditorStore((state) => state.isRelightBrushActive);
    const isOverlayVisible = useEditorStore((state) => state.maskOverlayVisible);
    const setEditor = useEditorStore((state) => state.setEditor);
    // Relight's lights are placed from its tool, shown in Light & Atmosphere or, in the Favorites
    // view, by a Relight favourite.
    const isFavoritesView = useSettingsStore((state) => state.appSettings?.showFavoriteAdjustments ?? false);
    const hasRelightFavorite = useSettingsStore((state) =>
      RELIGHT_FAVORITES.some((key) => state.appSettings?.adjustmentLayout?.favorites?.includes(key)),
    );
    const isRelightToolOpen = useUIStore(
      (state) =>
        state.activeRightPanel === Panel.Adjustments &&
        (isFavoritesView ? hasRelightFavorite : state.collapsibleSectionsState.lightAtmosphere),
    );
    const activeRotation = liveRotation ?? adjustments.rotation ?? 0;

    const mapRelightUvToCanvas = useCallback(
      (uv: Coord): Coord => {
        const { width, height } = effectiveImageDimensions;
        if (!width || !height) return { x: 0, y: 0 };
        const [x, y] = photoPointToCropFrame(uv.x, uv.y, adjustments, width, height, activeRotation, cropX, cropY);
        const scale = imageRenderSize.scale || 1;
        return { x: x * scale, y: y * scale };
      },
      [effectiveImageDimensions, adjustments, activeRotation, imageRenderSize.scale, cropX, cropY],
    );

    /** Relight's place (0–1 of the unrotated photo, before the frame) of a point of the framed image, unclamped. */
    const imagePointToRelightUv = useCallback(
      (point: Coord): Coord => {
        const { width, height } = effectiveImageDimensions;
        if (!width || !height) return { x: 0, y: 0 };
        const [x, y] = rotatePoint(point.x, point.y, width / 2, height / 2, -activeRotation);
        const [u, v] = unorientNormalizedPoint(x / width, y / height, adjustments);
        return { x: u, y: v };
      },
      [effectiveImageDimensions, adjustments, activeRotation],
    );

    const mapCanvasPointToRelightUv = useCallback(
      (pos: Coord): Coord => {
        const scale = imageRenderSize.scale || 1;
        const { x, y } = imagePointToRelightUv({ x: pos.x / scale + cropX, y: pos.y / scale + cropY });
        return { x: Math.max(0, Math.min(1, x)), y: Math.max(0, Math.min(1, y)) };
      },
      [imagePointToRelightUv, imageRenderSize.scale, cropX, cropY],
    );

    const moveRelightLight = useCallback(
      (id: string, pos: Coord) => {
        const uv = mapCanvasPointToRelightUv(pos);
        setAdjustments((prev: Adjustments) => ({
          ...prev,
          relightLights: (prev.relightLights || []).map((l: RelightLight) =>
            l.id === id ? { ...l, x: uv.x, y: uv.y } : l,
          ),
        }));
      },
      [mapCanvasPointToRelightUv, setAdjustments],
    );

    const aimRelightLight = useCallback(
      (id: string, angle: number, elevation: number) => {
        setAdjustments((prev: Adjustments) => ({
          ...prev,
          relightLights: (prev.relightLights || []).map((l: RelightLight) =>
            l.id === id ? { ...l, angle, elevation } : l,
          ),
        }));
      },
      [setAdjustments],
    );

    const relightBasis = useMemo((): RelightBasis => {
      const width = selectedImage.width || 1920;
      const height = selectedImage.height || 1080;
      const longSide = Math.max(width, height);
      const step = 0.01;
      const origin = mapRelightUvToCanvas({ x: 0.5, y: 0.5 });
      const px = mapRelightUvToCanvas({ x: 0.5 + (step * longSide) / width, y: 0.5 });
      const py = mapRelightUvToCanvas({ x: 0.5, y: 0.5 + (step * longSide) / height });
      return {
        ex: { x: (px.x - origin.x) / step, y: (px.y - origin.y) / step },
        ey: { x: (py.x - origin.x) / step, y: (py.y - origin.y) / step },
      };
    }, [mapRelightUvToCanvas, selectedImage.width, selectedImage.height]);

    // Every light's handle shows while the tool is open; a light is selected by its handle and moved
    // or aimed only by dragging it.
    const showRelightLights = isRelightToolOpen && !!adjustments.relightEnabled;
    // Relight's Remove Brush paints while the tool shows; it turns off with it (Plan item 169).
    const isRelightPainting = showRelightLights && isRelightBrushActive;
    useEffect(() => {
      if (isRelightBrushActive && !showRelightLights) setEditor({ isRelightBrushActive: false });
    }, [isRelightBrushActive, showRelightLights, setEditor]);
    // The Remove Brush stroke being painted, in canvas points, for the overlay.
    const [relightStroke, setRelightStroke] = useState<DrawnLine | null>(null);

    // Vignette's and Centré's movable centre (upstream `b39884b3`): it shows after pressing one of
    // the tool's sliders, while its section (or the Favorites view) is open, and is stored 0–1 in
    // the cropped frame, which the canvas draws at `imageRenderSize`.
    const activeCenterMarker = useEditorStore((state) => state.activeCenterMarker);
    const centerMarkerConfig = activeCenterMarker ? CENTER_MARKERS[activeCenterMarker] : null;
    const isCenterMarkerToolOpen = useUIStore(
      (state) =>
        !!centerMarkerConfig &&
        state.activeRightPanel === Panel.Adjustments &&
        (isFavoritesView || !!state.collapsibleSectionsState[centerMarkerConfig.section]),
    );
    const showCenterMarker =
      !!centerMarkerConfig && isCenterMarkerToolOpen && !isMasking && !isAiEditing && !isCropViewVisible;
    const centerMarkerPos = useMemo((): Coord => {
      if (!centerMarkerConfig) return { x: 0, y: 0 };
      const [keyX, keyY] = centerMarkerConfig.keys;
      return {
        x: ((adjustments[keyX] as number | undefined) ?? 0.5) * imageRenderSize.width,
        y: ((adjustments[keyY] as number | undefined) ?? 0.5) * imageRenderSize.height,
      };
    }, [centerMarkerConfig, adjustments, imageRenderSize.width, imageRenderSize.height]);
    const setCenterMarker = useCallback(
      (pos: Coord | null) => {
        if (!centerMarkerConfig || !imageRenderSize.width || !imageRenderSize.height) return;
        const [keyX, keyY] = centerMarkerConfig.keys;
        const clamp01 = (value: number) => Math.min(1, Math.max(0, value));
        setAdjustments((prev: Adjustments) => ({
          ...prev,
          [keyX]: pos ? clamp01(pos.x / imageRenderSize.width) : INITIAL_ADJUSTMENTS[keyX],
          [keyY]: pos ? clamp01(pos.y / imageRenderSize.height) : INITIAL_ADJUSTMENTS[keyY],
        }));
      },
      [centerMarkerConfig, imageRenderSize.width, imageRenderSize.height, setAdjustments],
    );
    useEffect(() => {
      if (activeCenterMarker && !isCenterMarkerToolOpen) setEditor({ activeCenterMarker: null });
    }, [activeCenterMarker, isCenterMarkerToolOpen, setEditor]);
    // A press anywhere but the photo or the tool's own sliders hides the marker.
    useEffect(() => {
      if (!activeCenterMarker) return;
      const handlePointerDown = (event: PointerEvent) => {
        const target = event.target as HTMLElement;
        if (
          target.closest('.konvajs-content') ||
          target.closest(`[${CENTER_MARKER_CONTROLS_ATTRIBUTE}="${activeCenterMarker}"]`)
        ) {
          return;
        }
        setEditor({ activeCenterMarker: null });
      };
      window.addEventListener('pointerdown', handlePointerDown, true);
      return () => window.removeEventListener('pointerdown', handlePointerDown, true);
    }, [activeCenterMarker, setEditor]);

    const brushStageSize = (brushSettings?.size ?? 0) / effectiveZoomScale;
    const brushImageSpaceSize = brushStageSize / (imageRenderSize.scale || 1);

    const isBrushActive =
      isRelightPainting ||
      ((isMasking || isAiEditing) && (activeSubMask?.type === Mask.Brush || isCleanupType(activeSubMask?.type)));
    const isManualCleanupActive = isAiEditing && isCleanupType(activeSubMask?.type);

    // The next click sets the point Clone or Heal copies from, instead of painting.
    const isPickingCleanupSource = isManualCleanupActive && isCtrlPressed;

    const isCloneOrHealActive = (isMasking || isAiEditing) && isCleanupType(activeSubMask?.type);

    const strokeFlow = brushSettings?.flow ?? 100;
    const strokeDensity = brushSettings?.density ?? 100;

    const isSmartStroke = isMasking && activeSubMask?.type === Mask.Brush && !!brushSettings?.smart;

    /** The brush's settings as a stroke records them, in framed-image pixels. */
    const strokeSettings = useMemo(
      () => ({
        brushSize: brushImageSpaceSize,
        feather: (brushSettings?.feather ?? 0) / 100,
        flow: strokeFlow,
        density: strokeDensity,
        buildUp: true,
        ...(isSmartStroke && { smart: true }),
        ...(isAiEditing && { fillLoops: true }),
      }),
      [brushImageSpaceSize, brushSettings?.feather, strokeFlow, strokeDensity, isSmartStroke, isAiEditing],
    );

    /**
     * What a smart stroke records on its Brush component: its Tolerance, and how the photo is turned, so the backend
     * finds the photo under the stroke (`SmartBrushParameters` in `smart_brush.rs`).
     */
    const smartStrokeParameters = useMemo(
      () =>
        isSmartStroke
          ? {
              tolerance: smartBrushTolerance(activeSubMask?.parameters),
              rotation: adjustments.rotation || 0,
              flipHorizontal: adjustments.flipHorizontal || false,
              flipVertical: adjustments.flipVertical || false,
              orientationSteps: adjustments.orientationSteps || 0,
            }
          : null,
      [
        isSmartStroke,
        activeSubMask?.parameters,
        adjustments.rotation,
        adjustments.flipHorizontal,
        adjustments.flipVertical,
        adjustments.orientationSteps,
      ],
    );

    const toImageSpaceLine = useCallback(
      (line: DrawnLine): DrawnLine => {
        const { scale } = imageRenderSize;
        return {
          ...strokeSettings,
          points: smoothStrokePoints(line.points).map((p: Coord) => ({
            x: p.x / scale + cropX,
            y: p.y / scale + cropY,
          })),
          tool: line.tool,
        };
      },
      [imageRenderSize, strokeSettings, cropX, cropY],
    );

    /** Adds a stroke (in framed-image pixels, as `toImageSpaceLine` gives it) to the Remove Brush's, in Relight's space. */
    const commitRelightRemoveLine = useCallback(
      (line: DrawnLine) => {
        const { width, height } = effectiveImageDimensions;
        const removeLine: RelightRemoveLine = {
          tool: line.tool === ToolType.Eraser ? ToolType.Eraser : ToolType.Brush,
          brushSize: line.brushSize / Math.max(width, height, 1),
          feather: line.feather ?? 0,
          flow: line.flow ?? 100,
          density: line.density ?? 100,
          points: line.points.map(imagePointToRelightUv),
        };
        setAdjustments((prev: Adjustments) => ({
          ...prev,
          relightRemoveLines: [...(prev.relightRemoveLines || []), removeLine],
        }));
      },
      [effectiveImageDimensions, imagePointToRelightUv, setAdjustments],
    );

    // The Remove Brush's overlay while it paints and the mask overlay is shown (`O`): its strokes and the one being
    // painted, red like the mask overlay (drawn half opaque), each as strong as its Flow and Density; Restore strokes
    // cut it away.
    const isRelightOverlayShown = isRelightPainting && isOverlayVisible;
    const relightOverlayLines = useMemo(() => {
      if (!isRelightOverlayShown) return [];
      const longSide = Math.max(effectiveImageDimensions.width, effectiveImageDimensions.height, 1);
      const canvasSize = longSide * (imageRenderSize.scale || 1);
      const flatten = (points: Array<Coord>) =>
        (points.length === 1 ? [points[0], points[0]] : points).flatMap((p) => [p.x, p.y]);
      const overlayLine = (
        { tool, flow, density }: Pick<RelightRemoveLine, 'flow' | 'density'> & { tool: string },
        points: Array<Coord>,
        width: number,
      ) => ({
        points: flatten(points),
        width,
        opacity: (flow / 100) * (density / 100),
        isRestore: tool === ToolType.Eraser,
      });
      const lines = (adjustments.relightRemoveLines || []).map((line) =>
        overlayLine(line, line.points.map(mapRelightUvToCanvas), line.brushSize * canvasSize),
      );
      if (relightStroke) {
        const settings = { tool: relightStroke.tool, flow: strokeFlow, density: strokeDensity };
        lines.push(overlayLine(settings, relightStroke.points, relightStroke.brushSize));
      }
      return lines;
    }, [
      isRelightOverlayShown,
      effectiveImageDimensions,
      imageRenderSize.scale,
      adjustments.relightRemoveLines,
      mapRelightUvToCanvas,
      relightStroke,
      strokeFlow,
      strokeDensity,
    ]);

    // Clone and Heal show the repair itself while they paint; without live previews, the stroke.
    const showsLiveRepair = isManualCleanupActive && appSettings?.enableLivePreviews !== false;

    // Coalesces in-progress brush strokes to one preview per frame. In the Masks panel the
    // stroke also renders the mask's adjustments live, and Clone and Heal their repair, through
    // the interactive pipeline and `previewOverride`, so history and autosave only see the
    // committed stroke.
    const flushStrokePreview = useCallback(() => {
      strokePreviewFrame.current = null;
      const container = pendingStrokePreview.current;
      pendingStrokePreview.current = null;
      if (!container) return;

      if (!showsLiveRepair) onLiveMaskPreview?.(container);
      if (isMasking || showsLiveRepair) {
        isStrokeOverrideActive.current = true;
        setEditor(({ adjustments: current }) => ({
          isSliderDragging: true,
          isMaskBrushPainting: true,
          previewOverride: isMasking
            ? {
                ...current,
                masks: current.masks.map((c) => (c.id === container.id ? (container as MaskContainer) : c)),
              }
            : {
                ...current,
                aiPatches: withPreviewedPatch(current.aiPatches, container as AiPatch, pendingRepairs.current),
              },
        }));
      }
    }, [onLiveMaskPreview, isMasking, showsLiveRepair, setEditor]);

    const scheduleStrokePreview = useCallback(
      (container: MaskContainer | AiPatch) => {
        pendingStrokePreview.current = container;
        if (strokePreviewFrame.current === null) {
          strokePreviewFrame.current = requestAnimationFrame(flushStrokePreview);
        }
      },
      [flushStrokePreview],
    );

    const endStrokePreview = useCallback(() => {
      if (strokePreviewFrame.current !== null) {
        cancelAnimationFrame(strokePreviewFrame.current);
        strokePreviewFrame.current = null;
      }
      pendingStrokePreview.current = null;
      setIsBrushStrokeActive(false);
      if (isStrokeOverrideActive.current) {
        isStrokeOverrideActive.current = false;
        setEditor({ isSliderDragging: false, isMaskBrushPainting: false, previewOverride: null });
      }
    }, [setEditor]);

    useEffect(() => endStrokePreview, [endStrokePreview]);

    /** Previews `container` with its component `id` holding `parameters`, which are not saved yet. */
    const previewParameters = useCallback(
      (container: MaskContainer | AiPatch, id: string, parameters: SubMask['parameters']) => {
        const changed = {
          ...container,
          subMasks: container.subMasks.map((sm: SubMask) => (sm.id === id ? { ...sm, parameters } : sm)),
        };
        scheduleStrokePreview(isManualCleanupActive ? asPaintedRepair(changed as AiPatch) : changed);
      },
      [isManualCleanupActive, scheduleStrokePreview],
    );

    /** The component a stroke goes to, in its container: the active one, or a new Clone or Heal spot's. */
    const strokeTarget = useCallback((): { container: MaskContainer | AiPatch; subMask: SubMask } | null => {
      if (newSpot.current) return { container: newSpot.current, subMask: newSpot.current.subMasks[0] };
      return activeContainer && activeSubMask ? { container: activeContainer, subMask: activeSubMask } : null;
    }, [activeContainer, activeSubMask]);

    const withStroke = useCallback(
      (parameters: SubMask['parameters'], line: DrawnLine): SubMask['parameters'] =>
        isManualCleanupActive
          ? withCleanupStroke(parameters, line)
          : { ...parameters, ...smartStrokeParameters, lines: [...(parameters?.lines || []), line] },
      [isManualCleanupActive, smartStrokeParameters],
    );

    /** Previews `line` (in framed-image pixels), which is not saved yet, where it will go. */
    const previewStroke = useCallback(
      (line: DrawnLine) => {
        const target = strokeTarget();
        if (target) previewParameters(target.container, target.subMask.id, withStroke(target.subMask.parameters, line));
      },
      [strokeTarget, withStroke, previewParameters],
    );

    /** Makes the saved repair of the Clone or Heal component `id`, after the ones already waiting. */
    const repairSpot = useCallback(
      (id: string) => {
        pendingRepairs.current.push(id);
        const repair = cleanupQueue.current.then(() => onManualCleanup?.(id));
        cleanupQueue.current = repair;
        // The live picture stays until the saved repair is there, or the next stroke shows its own.
        repair.finally(() => {
          pendingRepairs.current.splice(pendingRepairs.current.indexOf(id), 1);
          if (cleanupQueue.current === repair && !isDrawing.current && !sourceGrab.current) endStrokePreview();
        });
      },
      [onManualCleanup, endStrokePreview],
    );

    /** Saves `line` (in framed-image pixels) where it goes. */
    const commitStroke = useCallback(
      (line: DrawnLine) => {
        const target = strokeTarget();
        if (!target) return;
        const { container, subMask } = target;
        const parameters = withStroke(subMask.parameters, line);
        if (newSpot.current) {
          const spot = { ...newSpot.current, subMasks: [{ ...subMask, parameters }] };
          newSpot.current = null;
          setAdjustments((prev: Adjustments) => ({ ...prev, aiPatches: [...(prev.aiPatches || []), spot] }));
          onSelectAiPatchContainer?.(spot.id);
          onSelectAiSubMask(subMask.id);
        } else {
          updateSubMask(subMask.id, { parameters });
        }
        if (isManualCleanupActive) {
          previewParameters(container, subMask.id, parameters);
          repairSpot(subMask.id);
        } else {
          endStrokePreview();
        }
      },
      [
        strokeTarget,
        withStroke,
        setAdjustments,
        onSelectAiPatchContainer,
        onSelectAiSubMask,
        updateSubMask,
        isManualCleanupActive,
        previewParameters,
        repairSpot,
        endStrokePreview,
      ],
    );

    /** An edit for the next Clone or Heal spot, like the active one but without strokes or a source. */
    const createSpot = useCallback(
      (type: Mask): AiPatch =>
        createAiPatch(
          t(type === Mask.Heal ? 'editor.ai.patches.heal' : 'editor.ai.patches.clone', {
            count: nextPatchNumber(adjustments.aiPatches, type),
          }),
          createSubMask(type, selectedImage),
        ),
      [t, adjustments.aiPatches, selectedImage],
    );

    /** Shows the active Clone or Heal spot with its source at `source`, or saves it there. */
    const moveCleanupSource = useCallback(
      (source: Coord, isSaved: boolean) => {
        if (!activeContainer || !activeSubMask) return;
        const parameters = withPickedSource(activeSubMask.parameters, source);
        const hasStrokes = parameters.lines?.length > 0;
        if (hasStrokes) previewParameters(activeContainer, activeSubMask.id, parameters);
        if (!isSaved) return;
        updateSubMask(activeSubMask.id, { parameters });
        if (hasStrokes) repairSpot(activeSubMask.id);
      },
      [activeContainer, activeSubMask, previewParameters, updateSubMask, repairSpot],
    );

    /** The pointer's place on the photo, in framed-image pixels. */
    const getPhotoPointer = useCallback(
      (e: React.PointerEvent): Coord | null => {
        const stage = maskStageRef.current;
        if (!stage) return null;
        stage.setPointersPositions(e.nativeEvent);
        const pos = getCanvasPointer(stage);
        const { scale } = imageRenderSize;
        return pos && { x: pos.x / scale + cropX, y: pos.y / scale + cropY };
      },
      [getCanvasPointer, imageRenderSize, cropX, cropY],
    );

    const handleSourceDragStart = (e: React.PointerEvent, source: Coord) => {
      e.stopPropagation();
      const pointer = e.button === 0 ? getPhotoPointer(e) : null;
      if (!pointer) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      sourceGrab.current = { x: source.x - pointer.x, y: source.y - pointer.y };
    };

    const handleSourceDragMove = (e: React.PointerEvent) => {
      const grab = sourceGrab.current;
      const pointer = grab && getPhotoPointer(e);
      if (!grab || !pointer) return;
      const source = { x: pointer.x + grab.x, y: pointer.y + grab.y };
      setDraggedSource(source);
      moveCleanupSource(source, false);
    };

    const handleSourceDragEnd = (e: React.PointerEvent) => {
      if (!sourceGrab.current) return;
      sourceGrab.current = null;
      setDraggedSource(null);
      if (draggedSource && e.type === 'pointerup') moveCleanupSource(draggedSource, true);
      else if (draggedSource) endStrokePreview();
    };

    const brushCursorPreview = useMemo(() => {
      const radius = Math.max(0.1, brushStageSize / 2);
      const feather = Math.max(0, Math.min(1, (brushSettings?.feather ?? 0) / 100));
      const subMaskOpacity = Math.max(0, Math.min(1, (activeSubMask?.opacity ?? 100) / 100));
      const containerOpacity =
        activeContainer && 'opacity' in activeContainer && typeof activeContainer.opacity === 'number'
          ? Math.max(0, Math.min(1, activeContainer.opacity / 100))
          : 1;
      // What one stroke lays down: Flow of the way up to Density.
      const strokeOpacity = Math.max(0, Math.min(1, (strokeFlow / 100) * (strokeDensity / 100)));
      const alpha = Math.max(0, Math.min(0.5, 0.5 * subMaskOpacity * containerOpacity * strokeOpacity));

      const isEraser = isAltPressed ? baseTool !== ToolType.Eraser : baseTool === ToolType.Eraser;

      const strokeColor = isEraser
        ? (a: number) => `rgba(244, 63, 94, ${a.toFixed(3)})`
        : (a: number) => `rgba(14, 165, 233, ${a.toFixed(3)})`;

      if (feather <= 0.001) {
        return {
          fill: strokeColor(alpha),
          radius,
        };
      }

      const innerStop = 1 - feather;
      const colorStops: Array<number | string> = [0, strokeColor(alpha)];

      if (innerStop > 0.001) {
        colorStops.push(innerStop, strokeColor(alpha));
      }

      for (const t of [0.25, 0.5, 0.75, 1]) {
        const smoothstep = t * t * (3 - 2 * t);
        const intensity = 1 - smoothstep;
        colorStops.push(Math.min(1, innerStop + feather * t), strokeColor(alpha * intensity));
      }

      return {
        colorStops,
        radius,
      };
    }, [
      activeContainer,
      activeSubMask?.opacity,
      strokeFlow,
      strokeDensity,
      brushSettings?.feather,
      brushStageSize,
      baseTool,
      isAltPressed,
    ]);

    const isAiSubjectActive =
      (isMasking || isAiEditing) &&
      (activeSubMask?.type === Mask.AiSubject || activeSubMask?.type === Mask.QuickEraser);
    const isDepthPickActive =
      (isMasking || isAiEditing) && activeSubMask?.type === Mask.AiDepth && !!activeSubMask.parameters?.maskDataBase64;
    const isParametricActive =
      ((isMasking || isAiEditing) && (activeSubMask?.type === Mask.Color || activeSubMask?.type === Mask.Luminance)) ||
      isDepthPickActive;
    const isInitialDrawing = (isMasking || isAiEditing) && activeSubMask?.parameters?.isInitialDraw === true;

    const isToolActive = isBrushActive || isAiSubjectActive || isInitialDrawing || isParametricActive;

    useEffect(() => {
      if (maskOverlayUrl && (isMasking || isAiEditing)) {
        setDisplayedMaskUrl(maskOverlayUrl);
      } else {
        setDisplayedMaskUrl(zoneTintOverlayUrl);
      }
    }, [maskOverlayUrl, isMasking, isAiEditing, zoneTintOverlayUrl]);

    useEffect(() => {
      if (isToolActive) {
        return;
      }
      isDrawing.current = false;
      drawingStageRef.current = null;
      dragStartPointer.current = null;
      currentLine.current = null;
      lastBrushPoint.current = null;
      newSpot.current = null;
      straightLineStart.current = null;
      setPreviewBox(null);
      previewBoxRef.current = null;
      setLocalInitialDrawParams(null);
      endStrokePreview();
    }, [isToolActive, endStrokePreview]);

    // A source drag ends with its spot's selection (undo, Escape), which fires no pointer event.
    useEffect(() => {
      sourceGrab.current = null;
      setDraggedSource(null);
    }, [activeAiSubMaskId]);

    useEffect(() => {
      if (!isMasking && !isAiEditing) {
        setIsMaskInteractionActive(false);
      }
    }, [isMasking, isAiEditing]);

    useEffect(() => {
      const clearTouchInteraction = () => {
        setIsMaskTouchInteracting(false);
      };

      window.addEventListener('touchend', clearTouchInteraction);
      window.addEventListener('touchcancel', clearTouchInteraction);

      return () => {
        window.removeEventListener('touchend', clearTouchInteraction);
        window.removeEventListener('touchcancel', clearTouchInteraction);
      };
    }, [setIsMaskTouchInteracting]);

    const sortedSubMasks = useMemo(() => {
      if (!activeContainer) {
        return [];
      }
      const activeId = isMasking ? activeMaskId : activeAiSubMaskId;
      const selectedMask = activeContainer.subMasks.find((m: SubMask) => m.id === activeId);
      const otherMasks = activeContainer.subMasks.filter((m: SubMask) => m.id !== activeId);
      return selectedMask ? [...otherMasks, selectedMask] : activeContainer.subMasks;
    }, [activeContainer, activeMaskId, activeAiSubMaskId, isMasking, isAiEditing]);

    const cloneHealMarkers = useMemo(() => {
      const markers: any[] = [];
      if (!adjustments.aiPatches && !adjustments.masks) return markers;

      const processContainers = (containers: any[], isAi: boolean) => {
        containers.forEach((container) => {
          container.subMasks.forEach((sm: SubMask) => {
            if (!isCleanupType(sm.type)) return;
            const center = getStrokesCenter(sm.parameters?.lines);
            if (!center) return;
            const source = getCleanupSource(sm.parameters) ?? center;

            markers.push({
              id: sm.id,
              containerId: container.id,
              type: sm.type,
              cx: (center.x + source.x) / 2,
              cy: (center.y + source.y) / 2,
              isAi,
            });
          });
        });
      };

      if (isAiEditing && adjustments.aiPatches) processContainers(adjustments.aiPatches, true);
      if (isMasking && adjustments.masks) processContainers(adjustments.masks, false);

      return markers;
    }, [adjustments, isAiEditing, isMasking]);

    // A Clone or Heal marker removed under the pointer (deleted, its panel closed) fires no mouse leave.
    useEffect(() => {
      if (hoveredMarkerId && !cloneHealMarkers.some((marker) => marker.id === hoveredMarkerId)) {
        setHoveredMarkerId(null);
        setIsMaskHovered(false);
      }
    }, [cloneHealMarkers, hoveredMarkerId, setIsMaskHovered]);

    useEffect(() => {
      if (isCropping && uncroppedAdjustedPreviewUrl) {
        const timer = setTimeout(() => setIsCropViewVisible(true), 10);
        return () => clearTimeout(timer);
      } else {
        setIsCropViewVisible(false);
      }
    }, [isCropping, uncroppedAdjustedPreviewUrl]);

    const handleStart = useCallback(
      (e: any) => {
        if (e.evt && typeof e.evt.button === 'number' && e.evt.button !== 0) {
          return;
        }

        if (e.evt && e.evt.cancelable) e.evt.preventDefault();

        // A press on a light's handle belongs to the handle, not to a photo tool; a press beside the
        // handles releases the selected light.
        if (showRelightLights) {
          if (e.target !== e.target.getStage()) return;
          if (activeRelightLightId) setEditor({ activeRelightLightId: null });
        }

        if (isTargetedAdjustmentActive) {
          startTargetedAdjustment(e);
          return;
        }

        if (isParametricActive && activeSubMask) {
          const pos = getCanvasPointer(e.target.getStage());
          if (!pos) return;

          const { scale } = imageRenderSize;
          const x = pos.x / scale + cropX;
          const y = pos.y / scale + cropY;

          const activeId = isMasking ? activeMaskId : activeAiSubMaskId;

          if (isDepthPickActive) {
            // The map is stored in the source frame; undo the mask's rotation and orientation
            // like `mask_generation::transform_full_mask`.
            const { width, height } = effectiveImageDimensions;
            const parameters = activeSubMask.parameters;
            const [ux, uy] = rotatePoint(x, y, width / 2, height / 2, -(parameters.rotation ?? 0));
            const [u, v] = unorientNormalizedPoint(ux / width, uy / height, parameters);
            sampleDepthMap(parameters.maskDataBase64, u, v).then((depth) => {
              if (depth === null) return;
              updateSubMask(activeId, {
                parameters: { ...parameters, ...aiDepthMaskRangeAround(depth), targetX: x, targetY: y },
              });
            });
            return;
          }

          let newParams = { ...activeSubMask.parameters };
          newParams.targetX = x;
          newParams.targetY = y;
          newParams.rotation = adjustments.rotation || 0;
          newParams.flipHorizontal = adjustments.flipHorizontal || false;
          newParams.flipVertical = adjustments.flipVertical || false;
          newParams.orientationSteps = adjustments.orientationSteps || 0;
          newParams.pickRadius = MASK_PICK_RADIUS;
          delete newParams.isInitialDraw;

          const pick = ++maskPickRef.current;
          if (activeSubMask.type !== Mask.Luminance) {
            updateSubMask(activeId, { parameters: newParams });
            return;
          }

          // A pick sets the range around the picked tone (older Tolerance masks switch to a range).
          const { patchesSentToBackend } = useEditorStore.getState();
          invoke<number | null>(Invokes.SampleMaskLuminance, {
            jsAdjustments: stripSentMaskData(adjustments, patchesSentToBackend),
            x,
            y,
            pickRadius: MASK_PICK_RADIUS,
          })
            .catch((err) => {
              console.error('Failed to sample the luminance at the pick:', err);
              return null;
            })
            .then((luminance) => {
              // A later pick on the photo wins over this one if it answers first.
              if (pick !== maskPickRef.current) return;
              updateSubMask(activeId, {
                parameters: luminance === null ? newParams : { ...newParams, ...luminanceMaskRangeAround(luminance) },
              });
            });
          return;
        }

        if (isInitialDrawing && activeSubMask) {
          isDrawing.current = true;
          drawingStageRef.current = e.target.getStage();
          const pos = getCanvasPointer(e.target.getStage());
          if (!pos) return;

          const { scale } = imageRenderSize;
          const x = pos.x / scale + cropX;
          const y = pos.y / scale + cropY;

          dragStartPointer.current = { x, y };

          let initialParams = { ...activeSubMask.parameters };

          if (activeSubMask.type === Mask.Radial) {
            initialParams = {
              ...initialParams,
              centerX: x,
              centerY: y,
              radiusX: 0,
              radiusY: 0,
              rotation: 0,
            };
          } else if (activeSubMask.type === Mask.Linear) {
            initialParams = {
              ...initialParams,
              startX: x,
              startY: y,
              endX: x,
              endY: y,
              range: 0,
            };
          }

          setLocalInitialDrawParams(initialParams);
          return;
        }

        if (isManualCleanupActive) {
          const isCtrlPressedLocal = e.evt.ctrlKey || e.evt.metaKey || (window as any).ctrlKeyDown;
          if (isCtrlPressedLocal) {
            const pos = getCanvasPointer(e.target.getStage());
            if (!pos) return;
            const { scale } = imageRenderSize;
            moveCleanupSource({ x: pos.x / scale + cropX, y: pos.y / scale + cropY }, true);
            return;
          }
        }

        if (isToolActive) {
          const stage = e.target.getStage();
          const pos = getCanvasPointer(stage);
          if (!pos) {
            isDrawing.current = false;
            currentLine.current = null;
            setPreviewBox(null);
            previewBoxRef.current = null;
            setIsMaskInteractionActive(false);
            return;
          }

          if (isAiSubjectActive) {
            isDrawing.current = true;
            drawingStageRef.current = stage;
            const newBox = { start: pos, end: pos };
            previewBoxRef.current = newBox;
            setPreviewBox(newBox);
            setIsMaskInteractionActive(true);
            return;
          }

          const isAltPressed = e.evt.altKey || (window as any).altKeyDown;
          let effectiveTool;

          if (isAiSubjectActive) {
            effectiveTool = ToolType.AiSeletor;
          } else if (isAltPressed) {
            effectiveTool = baseTool === ToolType.Brush ? ToolType.Eraser : ToolType.Brush;
          } else {
            effectiveTool = baseTool;
          }
          if (isManualCleanupActive && activeSubMask) {
            const strokes: Array<DrawnLine> = activeSubMask.parameters?.lines ?? [];
            const isErasing = effectiveTool === ToolType.Eraser;
            if (isErasing && strokes.length === 0) return;
            // Every stroke is a spot with a source of its own; the eraser and Shift stay with the active one, where a
            // Shift-click also draws a straight line from the last stroke's end (`handleUp`).
            const joinsSpot = strokes.length === 0 || isErasing || e.evt.shiftKey;
            newSpot.current = joinsSpot ? null : createSpot(activeSubMask.type);
            straightLineStart.current = e.evt.shiftKey ? (strokes.at(-1)?.points.at(-1) ?? null) : null;
          }
          const isShiftClick = isBrushActive && !isManualCleanupActive && e.evt.shiftKey && lastBrushPoint.current;

          if (isShiftClick) {
            const { scale } = imageRenderSize;
            const endImageSpace = {
              x: pos.x / scale + cropX,
              y: pos.y / scale + cropY,
            };

            const imageSpaceLine: DrawnLine = {
              ...strokeSettings,
              points: straightStrokePoints(lastBrushPoint.current!, endImageSpace),
              tool: effectiveTool,
            };

            if (isRelightPainting) {
              commitRelightRemoveLine(imageSpaceLine);
            } else {
              commitStroke(imageSpaceLine);
            }

            lastBrushPoint.current = endImageSpace;
            isDrawing.current = false;
            currentLine.current = null;
            return;
          }

          isDrawing.current = true;
          drawingStageRef.current = stage;

          const newLine: DrawnLine = {
            brushSize: isBrushActive && brushSettings?.size ? brushStageSize : 2,
            points: [pos],
            tool: effectiveTool,
          };
          currentLine.current = newLine;
          if (isRelightPainting) {
            setRelightStroke(newLine);
          } else if (isBrushActive && (isMasking || (isManualCleanupActive && !showsLiveRepair))) {
            setIsBrushStrokeActive(true);
          }
        } else {
          if (e.target === e.target.getStage()) {
            if (isMasking) {
              onSelectMask(null);
            }
            if (isAiEditing) {
              onSelectAiSubMask(null);
            }
          }
        }
      },
      [
        showRelightLights,
        activeRelightLightId,
        isRelightPainting,
        commitRelightRemoveLine,
        setEditor,
        isTargetedAdjustmentActive,
        startTargetedAdjustment,
        isInitialDrawing,
        isBrushActive,
        isManualCleanupActive,
        showsLiveRepair,
        strokeSettings,
        commitStroke,
        createSpot,
        moveCleanupSource,
        isAiSubjectActive,
        isParametricActive,
        isDepthPickActive,
        effectiveImageDimensions,
        brushSettings,
        onSelectMask,
        onSelectAiSubMask,
        isMasking,
        isAiEditing,
        imageRenderSize,
        adjustments,
        activeMaskId,
        activeAiSubMaskId,
        activeSubMask,
        updateSubMask,
        cropX,
        cropY,
        isToolActive,
        brushStageSize,
        baseTool,
        getCanvasPointer,
      ],
    );

    const handleMove = useCallback(
      (e: any) => {
        if (isTargetedAdjustmentActive) {
          return;
        }

        let pos;
        if (e && typeof e.target?.getStage === 'function') {
          const stage = e.target.getStage();
          pos = getCanvasPointer(stage);
        } else if (e && (e.clientX != null || (e.touches && e.touches[0]))) {
          const stage = drawingStageRef.current;
          if (stage) {
            stage.setPointersPositions(e);
            pos = getCanvasPointer(stage);
          }
        }

        if (isToolActive) {
          updateCursorPreview(pos ? { x: pos.x, y: pos.y, visible: true } : { visible: false });
        }

        if (!isDrawing.current || !isToolActive) {
          return;
        }

        if (isAiSubjectActive && previewBoxRef.current && pos) {
          const updatedBox = { ...previewBoxRef.current, end: pos };
          previewBoxRef.current = updatedBox;
          setPreviewBox(updatedBox);
          if (e.evt && e.evt.cancelable) e.evt.preventDefault();
          return;
        }

        if (isInitialDrawing && dragStartPointer.current && activeSubMask && localInitialDrawParams) {
          const stage =
            drawingStageRef.current || (e && typeof e.target?.getStage === 'function' ? e.target.getStage() : null);
          if (!stage) return;
          const pointerPos = getCanvasPointer(stage);
          if (!pointerPos) return;

          const { scale } = imageRenderSize;
          const x = pointerPos.x / scale + cropX;
          const y = pointerPos.y / scale + cropY;

          const distX = x - dragStartPointer.current.x;
          const distY = y - dragStartPointer.current.y;
          const screenThreshold = 15;
          if (Math.sqrt(distX * distX + distY * distY) < screenThreshold / scale) {
            return;
          }

          let updatedParams = { ...localInitialDrawParams };

          if (activeSubMask.type === Mask.Radial) {
            updatedParams.radiusX = Math.max(1, Math.abs(x - dragStartPointer.current.x));
            updatedParams.radiusY = Math.max(1, Math.abs(y - dragStartPointer.current.y));
          } else if (activeSubMask.type === Mask.Linear) {
            const dx = x - dragStartPointer.current.x;
            const dy = y - dragStartPointer.current.y;
            const R = Math.max(1, Math.sqrt(dx * dx + dy * dy));

            const px = -dy / R;
            const py = dx / R;
            const handleDist = Math.min(effectiveImageDimensions.width, effectiveImageDimensions.height) * 0.2;

            updatedParams.startX = dragStartPointer.current.x + px * handleDist;
            updatedParams.startY = dragStartPointer.current.y + py * handleDist;
            updatedParams.endX = dragStartPointer.current.x - px * handleDist;
            updatedParams.endY = dragStartPointer.current.y - py * handleDist;
            updatedParams.range = R;
          }

          setLocalInitialDrawParams(updatedParams);

          if (onLiveMaskPreview && activeContainer && activeSubMask) {
            const previewSubMask = {
              ...activeSubMask,
              parameters: updatedParams,
            };
            const previewContainer = {
              ...activeContainer,
              subMasks: activeContainer.subMasks.map((sm: SubMask) =>
                sm.id === activeSubMask.id ? previewSubMask : sm,
              ),
            };
            onLiveMaskPreview(previewContainer);
          }

          const activeId = isMasking ? activeMaskId : activeAiSubMaskId;
          if (activeId) {
            updateSubMask(activeId, { parameters: updatedParams });
          }

          if (e.evt && e.evt.cancelable) e.evt.preventDefault();
          return;
        }

        if (!pos) {
          return;
        }

        if (currentLine.current) {
          const lastPoint = currentLine.current.points[currentLine.current.points.length - 1];
          if (lastPoint) {
            const dx = pos.x - lastPoint.x;
            const dy = pos.y - lastPoint.y;
            if (dx * dx + dy * dy < 4) {
              if (e.evt && e.evt.cancelable) e.evt.preventDefault();
              return;
            }
          }

          const updatedLine = {
            ...currentLine.current,
            points: [...currentLine.current.points, pos],
          };
          currentLine.current = updatedLine;

          if (isRelightPainting) {
            setRelightStroke(updatedLine);
          } else if (isBrushActive) {
            previewStroke(toImageSpaceLine(updatedLine));
          }
          if (e.evt && e.evt.cancelable) e.evt.preventDefault();
        }
      },
      [
        isToolActive,
        isTargetedAdjustmentActive,
        isInitialDrawing,
        activeMaskId,
        activeAiSubMaskId,
        updateSubMask,
        onLiveMaskPreview,
        activeContainer,
        activeSubMask,
        isBrushActive,
        isRelightPainting,
        isAiSubjectActive,
        imageRenderSize,
        cropX,
        cropY,
        effectiveImageDimensions,
        isMasking,
        localInitialDrawParams,
        toImageSpaceLine,
        previewStroke,
        getCanvasPointer,
        updateCursorPreview,
      ],
    );

    const handleUp = useCallback(() => {
      if (!isDrawing.current) {
        return;
      }

      setIsMaskInteractionActive(false);

      if (isInitialDrawing && activeSubMask) {
        isDrawing.current = false;
        const activeId = isMasking ? activeMaskId : activeAiSubMaskId;

        const newParams = { ...localInitialDrawParams };
        delete newParams.isInitialDraw;

        if (activeSubMask.type === Mask.Radial && newParams.radiusX < 10 && newParams.radiusY < 10) {
          newParams.radiusX = 100;
          newParams.radiusY = 100;
        } else if (activeSubMask.type === Mask.Linear) {
          if (!newParams.range || newParams.range < 10) {
            const handleDist = Math.min(effectiveImageDimensions.width, effectiveImageDimensions.height) * 0.2;
            newParams.startX = dragStartPointer.current!.x + handleDist;
            newParams.startY = dragStartPointer.current!.y;
            newParams.endX = dragStartPointer.current!.x - handleDist;
            newParams.endY = dragStartPointer.current!.y;
            newParams.range = 100;
          }
        }

        updateSubMask(activeId, { parameters: newParams });
        setLocalInitialDrawParams(null);
        dragStartPointer.current = null;
        return;
      }

      if (!currentLine.current && !(isAiSubjectActive && previewBoxRef.current)) {
        return;
      }

      if (isAiSubjectActive && previewBoxRef.current) {
        const wasDrawing = isDrawing.current;
        isDrawing.current = false;
        const box = previewBoxRef.current;
        previewBoxRef.current = null;
        setPreviewBox(null);
        drawingStageRef.current = null;

        if (!wasDrawing || !box) {
          return;
        }

        const { scale } = imageRenderSize;
        const activeId = isMasking ? activeMaskId : activeAiSubMaskId;

        let startPoint = { x: box.start.x / scale + cropX, y: box.start.y / scale + cropY };
        let endPoint = { x: box.end.x / scale + cropX, y: box.end.y / scale + cropY };

        const dx = box.end.x - box.start.x;
        const dy = box.end.y - box.start.y;
        if (Math.sqrt(dx * dx + dy * dy) < CLICK_TOLERANCE) {
          endPoint = { x: startPoint.x, y: startPoint.y };
        }

        if (activeId) {
          updateSubMask(activeId, {
            parameters: {
              ...activeSubMask?.parameters,
              startX: startPoint.x,
              startY: startPoint.y,
              endX: endPoint.x,
              endY: endPoint.y,
            },
          });
        }

        if (activeSubMask?.type === Mask.QuickEraser && onQuickErase) {
          onQuickErase(activeId, startPoint, endPoint);
        } else if (activeSubMask?.type === Mask.AiSubject && onGenerateAiMask) {
          onGenerateAiMask(activeId, startPoint, endPoint);
        }
        return;
      }

      const wasDrawing = isDrawing.current;
      isDrawing.current = false;
      const line = currentLine.current;
      currentLine.current = null;
      drawingStageRef.current = null;

      if (!wasDrawing || !line) {
        return;
      }

      const { scale } = imageRenderSize;

      if (isBrushActive) {
        const imageSpaceLine = toImageSpaceLine(line);
        const lineStart = straightLineStart.current;
        straightLineStart.current = null;
        const [first] = line.points;
        const isClick = line.points.every((p) => Math.hypot(p.x - first.x, p.y - first.y) < CLICK_TOLERANCE);
        if (lineStart && isClick) {
          imageSpaceLine.points = straightStrokePoints(lineStart, {
            x: first.x / scale + cropX,
            y: first.y / scale + cropY,
          });
        }
        if (isRelightPainting) {
          commitRelightRemoveLine(imageSpaceLine);
          setRelightStroke(null);
        } else {
          commitStroke(imageSpaceLine);
        }

        const lastPoint = line.points[line.points.length - 1];
        if (lastPoint) {
          lastBrushPoint.current = {
            x: lastPoint.x / scale + cropX,
            y: lastPoint.y / scale + cropY,
          };
        }
      }
    }, [
      isInitialDrawing,
      activeAiSubMaskId,
      activeMaskId,
      activeSubMask,
      cropX,
      cropY,
      imageRenderSize.scale,
      isAiEditing,
      isBrushActive,
      isRelightPainting,
      commitRelightRemoveLine,
      isMasking,
      onGenerateAiMask,
      onQuickErase,
      updateSubMask,
      effectiveImageDimensions,
      localInitialDrawParams,
      toImageSpaceLine,
      commitStroke,
    ]);

    const handleMouseEnter = useCallback(() => {
      if (isToolActive) {
        updateCursorPreview({ visible: true });
      }
    }, [isToolActive, updateCursorPreview]);

    const handleMouseLeave = useCallback(() => {
      updateCursorPreview({ visible: false });
    }, [updateCursorPreview]);

    useEffect(() => {
      if (!isToolActive) return;

      function onGlobalMove(e: MouseEvent | TouchEvent) {
        if (!isDrawing.current) return;
        handleMove(e);
      }

      function onGlobalUp() {
        if (!isDrawing.current) return;
        handleUp();
      }

      window.addEventListener('mousemove', onGlobalMove, { passive: false });
      window.addEventListener('mouseup', onGlobalUp);
      window.addEventListener('touchmove', onGlobalMove, { passive: false });
      window.addEventListener('touchcancel', onGlobalUp);
      return () => {
        window.removeEventListener('mousemove', onGlobalMove);
        window.removeEventListener('mouseup', onGlobalUp);
        window.removeEventListener('touchmove', onGlobalMove);
        window.removeEventListener('touchcancel', onGlobalUp);
      };
    }, [isToolActive, handleMove, handleUp]);

    const handleStraightenMouseDown = (e: any) => {
      if (e.evt.button !== 0 && !e.evt.touches) {
        return;
      }

      isStraightening.current = true;
      const pos = e.target.getStage().getPointerPosition();
      setStraightenLine({ start: pos, end: pos });
    };

    const handleStraightenMouseMove = (e: any) => {
      if (!isStraightening.current) {
        return;
      }

      const pos = e.target.getStage().getPointerPosition();
      setStraightenLine((prev: any) => ({ ...prev, end: pos }));
      if (e.evt && e.evt.cancelable) e.evt.preventDefault();
    };

    const handleStraightenMouseUp = () => {
      if (!isStraightening.current) {
        return;
      }
      isStraightening.current = false;
      if (
        !straightenLine ||
        (straightenLine.start.x === straightenLine.end.x && straightenLine.start.y === straightenLine.start.y)
      ) {
        setStraightenLine(null);
        return;
      }

      const { start, end } = straightenLine;
      const { rotation = 0 } = adjustments;
      const theta_rad = (rotation * Math.PI) / 180;
      const cos_t = Math.cos(theta_rad);
      const sin_t = Math.sin(theta_rad);
      const width = uncroppedImageRenderSize?.width ?? 0;
      const height = uncroppedImageRenderSize?.height ?? 0;
      const cx = width / 2;
      const cy = height / 2;

      const unrotate = (p: Coord) => {
        const x = p.x - cx;
        const y = p.y - cy;
        return {
          x: cx + x * cos_t + y * sin_t,
          y: cy - x * sin_t + y * cos_t,
        };
      };

      const start_unrotated = unrotate(start);
      const end_unrotated = unrotate(end);
      const dx = end_unrotated.x - start_unrotated.x;
      const dy = end_unrotated.y - start_unrotated.y;
      const angle = Math.atan2(dy, dx) * (180 / Math.PI);
      let targetAngle;

      if (angle > -45 && angle <= 45) {
        targetAngle = 0;
      } else if (angle > 45 && angle <= 135) {
        targetAngle = 90;
      } else if (angle > 135 || angle <= -135) {
        targetAngle = 180;
      } else {
        targetAngle = -90;
      }

      let correction = targetAngle - angle;
      if (correction > 180) {
        correction -= 360;
      }
      if (correction < -180) {
        correction += 360;
      }

      onStraighten(correction);
      setStraightenLine(null);
    };

    const handleStraightenMouseLeave = () => {
      if (isStraightening.current) {
        isStraightening.current = false;
        setStraightenLine(null);
      }
    };

    const cropPreviewUrl = uncroppedAdjustedPreviewUrl || selectedImage.thumbnailUrl;

    const currentTarget = finalPreviewUrl || selectedImage.thumbnailUrl;
    const baseIsReady = displayState.base === currentTarget && !displayState.fade;

    const visiblePatch = interactivePatch ?? (baseIsReady ? null : retainedPatchRef.current);

    useEffect(() => {
      if (baseIsReady && !interactivePatch) {
        retainedPatchRef.current = null;
      }
    }, [baseIsReady, interactivePatch]);

    const uncroppedImageRenderSize = useMemo<Partial<RenderSize> | null>(() => {
      if (!selectedImage?.width || !selectedImage?.height || !imageRenderSize?.width || !imageRenderSize?.height) {
        return null;
      }

      const viewportWidth = imageRenderSize.width + 2 * imageRenderSize.offsetX;
      const viewportHeight = imageRenderSize.height + 2 * imageRenderSize.offsetY;

      let uncroppedEffectiveWidth = selectedImage.width;
      let uncroppedEffectiveHeight = selectedImage.height;
      const orientationSteps = adjustments.orientationSteps || 0;
      if (orientationSteps === 1 || orientationSteps === 3) {
        [uncroppedEffectiveWidth, uncroppedEffectiveHeight] = [uncroppedEffectiveHeight, uncroppedEffectiveWidth];
      }

      if (uncroppedEffectiveWidth <= 0 || uncroppedEffectiveHeight <= 0 || viewportWidth <= 0 || viewportHeight <= 0) {
        return null;
      }

      return getCropViewSize(viewportWidth, viewportHeight, uncroppedEffectiveWidth, uncroppedEffectiveHeight);
    }, [selectedImage?.width, selectedImage?.height, imageRenderSize, adjustments.orientationSteps]);

    const cropRotation = liveRotation ?? adjustments.rotation ?? 0;
    const cropImageTransforms = `rotate(${cropRotation}deg)`;

    // Double-clicking inside the crop frame accepts the crop like Enter (as in Lightroom Classic).
    // The frame's edges and corner handles keep their own gestures.
    const handleCropDoubleClick = useCallback(
      (event: React.MouseEvent<HTMLDivElement>) => {
        if (event.button !== 0 || isStraightenActive) return;
        const target = event.target as HTMLElement;
        if (!target.closest('.ReactCrop__crop-selection')) return;
        if (target.closest('button, .ReactCrop__drag-handle, .ReactCrop__drag-bar')) return;
        event.preventDefault();
        applyCrop();
      },
      [isStraightenActive],
    );

    const getCropDimensions = () => {
      if (!crop || !uncroppedImageRenderSize?.width || !uncroppedImageRenderSize?.height) {
        return { width: 0, height: 0 };
      }

      const width = crop.unit === '%' ? uncroppedImageRenderSize.width * (crop.width / 100) : crop.width;
      const height = crop.unit === '%' ? uncroppedImageRenderSize.height * (crop.height / 100) : crop.height;

      return { width, height };
    };

    const effectiveCursor = useMemo(() => {
      if (isTargetedAdjustmentActive) return isClickPicking ? EYEDROPPER_CURSOR : TARGETED_ADJUSTMENT_CURSOR;
      if (isParametricActive) return EYEDROPPER_CURSOR;
      if (isInitialDrawing) return 'crosshair';

      if (isPickingCleanupSource) {
        const targetSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.5" style="filter: drop-shadow(0px 1px 2px rgba(0,0,0,0.8));">
        <circle cx="12" cy="12" r="5" />
        <line x1="12" y1="2" x2="12" y2="10" />
        <line x1="12" y1="14" x2="12" y2="22" />
        <line x1="2" y1="12" x2="10" y2="12" />
        <line x1="14" y1="12" x2="22" y2="12" />
      </svg>`;

        return `url('data:image/svg+xml;utf8,${encodeURIComponent(targetSvg)}') 12 12, crosshair`;
      }

      if (isBrushActive) return 'none';

      if (isAiSubjectActive) return 'crosshair';

      return cursorStyle;
    }, [
      isTargetedAdjustmentActive,
      isClickPicking,
      isInitialDrawing,
      isBrushActive,
      isPickingCleanupSource,
      isAiSubjectActive,
      isParametricActive,
      cursorStyle,
    ]);

    const handlePreviewUpdate = useCallback(
      (id: string, subMaskPreview: Partial<SubMask>) => {
        if (!activeContainer || !onLiveMaskPreview) return;
        const previewContainer = {
          ...activeContainer,
          subMasks: activeContainer.subMasks.map((sm: SubMask) => (sm.id === id ? { ...sm, ...subMaskPreview } : sm)),
        };
        onLiveMaskPreview(previewContainer);
      },
      [activeContainer, onLiveMaskPreview],
    );

    // Dragging, resizing or rotating a mask shape on the photo is a drag like the panel's shape
    // sliders (`onMaskShapeDragStateChange`): the preview renders through the interactive
    // pipeline without the crossfade, and the full render and the save follow the release. The
    // overlay is hidden meanwhile (`maskOpacity`), so the editor skips it (`isMaskCanvasDragging`).
    const isMaskShapeDragRef = useRef(false);

    // A shape's hover; when it ends the shape's move or resize cursor goes too, also for a shape
    // removed under the pointer (`useCanvasHover`).
    const maskStageRef = useRef<Konva.Stage>(null);
    const handleShapeHoverChange = useCallback(
      (isHovered: boolean) => {
        setIsMaskHovered(isHovered);
        if (!isHovered && maskStageRef.current) maskStageRef.current.container().style.cursor = '';
      },
      [setIsMaskHovered],
    );

    const handleMaskInteractionStart = useCallback(
      (e?: any) => {
        setIsMaskInteractionActive(true);
        isMaskShapeDragRef.current = true;
        setEditor({ isSliderDragging: true, isMaskShapeDragging: true, isMaskCanvasDragging: true });
        const eventType = e?.evt?.type;
        if (eventType === 'touchstart') {
          setIsMaskTouchInteracting(true);
        }
      },
      [setIsMaskTouchInteracting, setEditor],
    );

    const handleMaskInteractionEnd = useCallback(() => {
      setIsMaskInteractionActive(false);
      if (isMaskShapeDragRef.current) {
        isMaskShapeDragRef.current = false;
        setEditor(MASK_CANVAS_DRAG_ENDED);
      }
      setIsMaskTouchInteracting(false);
    }, [setIsMaskTouchInteracting, setEditor]);

    useEffect(
      () => () => {
        if (isMaskShapeDragRef.current) setEditor(MASK_CANVAS_DRAG_ENDED);
      },
      [setEditor],
    );

    /** Where the active Clone or Heal spot copies from, also while that is dragged. */
    const cleanupSource = isCloneOrHealActive ? (draggedSource ?? getCleanupSource(activeSubMask?.parameters)) : null;

    const currentActiveSubMaskId = activeAiSubMaskId || activeMaskId;
    const maskOpacity =
      showOriginal || (isSliderDragging && !isBrushStrokeActive && !isMaskShapeDragging) || isMaskInteractionActive
        ? 0
        : isCloneOrHealActive
          ? hoveredMarkerId === currentActiveSubMaskId || isMaskControlHovered || isBrushStrokeActive
            ? 1
            : 0
          : isMaskControlHovered
            ? 0
            : 1;

    return (
      <div className="relative" data-zone-hover-area style={{ width: '100%', height: '100%', cursor: effectiveCursor }}>
        <div
          className="absolute inset-0 w-full h-full transition-opacity duration-200 flex items-center justify-center"
          style={{
            opacity: isCropViewVisible ? 0 : 1,
            pointerEvents: isCropViewVisible ? 'none' : 'auto',
          }}
        >
          <div
            className="opacity-100"
            style={{
              height: '100%',
              position: 'relative',
              width: '100%',
            }}
          >
            <div className="absolute inset-0 w-full h-full">
              <svg
                className="pointer-events-none"
                ref={photoFrameRef}
                {...lightsOutTarget(isPhotoShown && hasRenderSize && !isCropViewVisible, 0, true)}
                viewBox={thumbnailSize ? `0 0 ${thumbnailSize.width} ${thumbnailSize.height}` : undefined}
                style={
                  hasRenderSize
                    ? {
                        position: 'absolute',
                        left: `${imageRenderSize.offsetX}px`,
                        top: `${imageRenderSize.offsetY}px`,
                        width: `${imageRenderSize.width}px`,
                        height: `${imageRenderSize.height}px`,
                        overflow: 'visible',
                      }
                    : {
                        position: 'absolute',
                        inset: `${imageFitInset}px`,
                        width: `calc(100% - ${2 * imageFitInset}px)`,
                        height: `calc(100% - ${2 * imageFitInset}px)`,
                        overflow: 'visible',
                      }
                }
                preserveAspectRatio={hasRenderSize ? 'none' : 'xMidYMid meet'}
              >
                {thumbnailSize && (
                  <rect
                    fill="none"
                    height={thumbnailSize.height}
                    width={thumbnailSize.width}
                    {...lightsOutTarget(isPhotoShown && !isCropViewVisible, 0, true)}
                  />
                )}
                {displayState.base && !isPhotoHeld && !isWgpuActive && (
                  <image
                    href={displayState.base}
                    x="0"
                    y="0"
                    width="100%"
                    height="100%"
                    style={{ imageRendering: isMaxZoom ? 'pixelated' : 'auto' }}
                  />
                )}

                {displayState.fade && !isPhotoHeld && !isWgpuActive && (
                  <image
                    href={displayState.fade}
                    x="0"
                    y="0"
                    width="100%"
                    height="100%"
                    style={{
                      imageRendering: isMaxZoom ? 'pixelated' : 'auto',
                      opacity: isFadingIn ? 1 : 0,
                      transition: 'opacity 150ms ease-in-out',
                    }}
                  />
                )}

                {visiblePatch && !isWgpuActive && (
                  <image
                    href={visiblePatch.url}
                    x={`${visiblePatch.normX * 100}%`}
                    y={`${visiblePatch.normY * 100}%`}
                    width={`${visiblePatch.normW * 100}%`}
                    height={`${visiblePatch.normH * 100}%`}
                    preserveAspectRatio="none"
                    style={{ imageRendering: isMaxZoom ? 'pixelated' : 'auto' }}
                  />
                )}
              </svg>

              {displayedMaskUrl && (
                <img
                  alt="Mask Overlay"
                  className="absolute object-contain pointer-events-none"
                  src={displayedMaskUrl}
                  style={{
                    height: `${imageRenderSize.height}px`,
                    left: `${imageRenderSize.offsetX}px`,
                    opacity: maskOpacity,
                    top: `${imageRenderSize.offsetY}px`,
                    transition: 'opacity 300ms ease-in-out',
                    width: `${imageRenderSize.width}px`,
                    imageRendering: isMaxZoom ? 'pixelated' : 'auto',
                    zIndex: 3,
                  }}
                />
              )}
            </div>

            <div className="absolute inset-0 pointer-events-none z-50">
              {!isDrawing.current &&
                !draggedSource &&
                cloneHealMarkers.map((m) => {
                  const left = (m.cx - cropX) * imageRenderSize.scale + imageRenderSize.offsetX;
                  const top = (m.cy - cropY) * imageRenderSize.scale + imageRenderSize.offsetY;

                  return (
                    <div
                      key={`html-marker-${m.id}`}
                      className="absolute pointer-events-auto flex items-center justify-center cursor-pointer"
                      style={{
                        left,
                        top,
                        transform: `translate(-50%, -50%) scale(${1 / maxSafeScale})`,
                        transformOrigin: 'center',
                      }}
                      onMouseEnter={() => {
                        setHoveredMarkerId(m.id);
                        setIsMaskHovered(true);
                      }}
                      onMouseLeave={() => {
                        setHoveredMarkerId(null);
                        setIsMaskHovered(false);
                      }}
                      onPointerDown={(e) => {
                        e.stopPropagation();
                      }}
                      onClick={(e) => {
                        e.stopPropagation();
                        if (m.isAi) {
                          if (onSelectAiPatchContainer) onSelectAiPatchContainer(m.containerId);
                          onSelectAiSubMask(m.id);
                        } else {
                          if (onSelectMaskContainer) onSelectMaskContainer(m.containerId);
                          onSelectMask(m.id);
                        }
                      }}
                    >
                      <div className="p-1.5 rounded-full shadow-md transition-transform hover:scale-110 bg-surface/70 text-text-primary shadow-black/20">
                        {m.type === Mask.Clone ? <Stamp size={16} /> : <Bandage size={16} />}
                      </div>
                    </div>
                  );
                })}

              {!isDrawing.current && cleanupSource && (
                <div
                  className="absolute pointer-events-auto rounded-full"
                  style={{
                    left: (cleanupSource.x - cropX) * imageRenderSize.scale + imageRenderSize.offsetX,
                    top: (cleanupSource.y - cropY) * imageRenderSize.scale + imageRenderSize.offsetY,
                    width: 32,
                    height: 32,
                    transform: `translate(-50%, -50%) scale(${1 / maxSafeScale})`,
                    transformOrigin: 'center',
                    cursor: draggedSource ? 'grabbing' : 'grab',
                    touchAction: 'none',
                  }}
                  data-tooltip={t('editor.masks.tooltips.selectNewSourcePoint', { modifier: modifierKey })}
                  onPointerDown={(e) => handleSourceDragStart(e, cleanupSource)}
                  onPointerMove={handleSourceDragMove}
                  onPointerUp={handleSourceDragEnd}
                  onPointerCancel={handleSourceDragEnd}
                />
              )}
            </div>
          </div>

          {(isMasking || isAiEditing || isTargetedAdjustmentActive || showRelightLights || showCenterMarker) && (
            <div
              style={{
                position: 'absolute',
                top: stageTop,
                left: stageLeft,
                transformOrigin: '0 0',
                transform: `scale(${1 / maxSafeScale})`,
                width: stageWidth * maxSafeScale,
                height: stageHeight * maxSafeScale,
                zIndex: 4,
                touchAction: 'none',
                userSelect: 'none',
                opacity: showOriginal ? 0 : 1,
                transition: 'opacity 150ms ease-in-out',
                ...getEdgeFadeStyle(128),
              }}
            >
              <ErrorBoundary
                name="Mask canvas"
                resetKey={`${selectedImage.path}|${activeMaskContainerId}|${activeAiPatchContainerId}`}
              >
                <Stage
                  ref={maskStageRef}
                  width={stageWidth * maxSafeScale}
                  height={stageHeight * maxSafeScale}
                  onMouseDown={handleStart}
                  onTouchStart={handleStart}
                  onMouseEnter={handleMouseEnter}
                  onMouseLeave={handleMouseLeave}
                  onMouseMove={handleMove}
                  onTouchMove={handleMove}
                  onMouseUp={handleUp}
                  onTouchEnd={handleUp}
                  onDblClick={isTargetedAdjustmentActive ? resetTargetedAdjustment : undefined}
                >
                  {isRelightOverlayShown && (
                    // Its own layer, so Restore strokes cut only the overlay away.
                    <Layer listening={false} opacity={0.5}>
                      <Group scaleX={maxSafeScale} scaleY={maxSafeScale}>
                        <Group x={groupOffsetX} y={groupOffsetY}>
                          {relightOverlayLines.map((line, index) => (
                            <Line
                              key={index}
                              points={line.points}
                              stroke="#ff0000"
                              strokeWidth={line.width}
                              opacity={line.opacity}
                              globalCompositeOperation={line.isRestore ? 'destination-out' : 'source-over'}
                              lineCap="round"
                              lineJoin="round"
                              listening={false}
                              perfectDrawEnabled={false}
                            />
                          ))}
                        </Group>
                      </Group>
                    </Layer>
                  )}
                  <Layer listening={!showOriginal && !isTargetedAdjustmentActive}>
                    <Group scaleX={maxSafeScale} scaleY={maxSafeScale}>
                      <Group x={groupOffsetX} y={groupOffsetY}>
                        {(isMasking || isAiEditing) &&
                          activeContainer &&
                          sortedSubMasks.map((subMask: SubMask) => {
                            const activeId = isMasking ? activeMaskId : activeAiSubMaskId;
                            let renderSubMask = subMask;
                            if (subMask.id === activeId && localInitialDrawParams) {
                              renderSubMask = { ...subMask, parameters: localInitialDrawParams };
                            } else if (subMask.id === activeId && draggedSource) {
                              const parameters = withPickedSource(subMask.parameters, draggedSource);
                              renderSubMask = { ...subMask, parameters };
                            }

                            const isCloneOrHeal = isCleanupType(renderSubMask.type);
                            // The active spot steps back while the next one is painted.
                            const isThisSubMaskActive =
                              renderSubMask.id === activeId && !(isDrawing.current && newSpot.current);
                            const isActivelyDrawingThis =
                              isThisSubMaskActive && (isDrawing.current || draggedSource !== null);
                            const isHoveringThisMarker = hoveredMarkerId === renderSubMask.id;

                            let showBrushStrokes = true;
                            if (isCloneOrHeal) {
                              showBrushStrokes =
                                isActivelyDrawingThis ||
                                isHoveringThisMarker ||
                                (isThisSubMaskActive && isMaskControlHovered);
                            }

                            return (
                              <MaskOverlay
                                adjustments={adjustments}
                                imageHeight={effectiveImageDimensions.height}
                                imageWidth={effectiveImageDimensions.width}
                                isSelected={isThisSubMaskActive}
                                isToolActive={isToolActive}
                                showBrushStrokes={showBrushStrokes}
                                key={renderSubMask.id}
                                onMaskInteractionEnd={handleMaskInteractionEnd}
                                onMaskInteractionStart={handleMaskInteractionStart}
                                onHoverChange={handleShapeHoverChange}
                                onPreviewUpdate={handlePreviewUpdate}
                                onSelect={() =>
                                  isMasking ? onSelectMask(renderSubMask.id) : onSelectAiSubMask(renderSubMask.id)
                                }
                                onUpdate={updateSubMask}
                                scale={imageRenderSize.scale}
                                subMask={renderSubMask}
                                offsetX={groupOffsetX}
                                offsetY={groupOffsetY}
                                stageScale={maxSafeScale}
                              />
                            );
                          })}

                        {previewBox && (
                          <Rect
                            x={Math.min(previewBox.start.x, previewBox.end.x)}
                            y={Math.min(previewBox.start.y, previewBox.end.y)}
                            width={Math.max(0.1, Math.abs(previewBox.end.x - previewBox.start.x))}
                            height={Math.max(0.1, Math.abs(previewBox.end.y - previewBox.start.y))}
                            stroke="#0ea5e9"
                            strokeWidth={2}
                            dash={[4, 4]}
                            listening={false}
                          />
                        )}
                        {pickArea && (
                          <Rect
                            {...pickArea}
                            stroke="#ffffff"
                            strokeWidth={1.5}
                            dash={[4, 4]}
                            shadowColor="black"
                            shadowBlur={2}
                            shadowOpacity={0.8}
                            listening={false}
                          />
                        )}
                        {showRelightLights &&
                          (adjustments.relightLights || []).map((light: RelightLight) => (
                            <RelightLightShape
                              key={light.id}
                              light={light}
                              pos={mapRelightUvToCanvas(light)}
                              basis={relightBasis}
                              zoomScale={effectiveZoomScale}
                              isActive={light.id === activeRelightLightId}
                              onSelect={() => setEditor({ activeRelightLightId: light.id })}
                              onMove={(pos) => moveRelightLight(light.id, pos)}
                              onAim={(angle, elevation) => aimRelightLight(light.id, angle, elevation)}
                              onDragStateChange={(isDragging) => setEditor({ isSliderDragging: isDragging })}
                              onHoverChange={handleShapeHoverChange}
                              onTouchInteraction={() => setIsMaskTouchInteracting(true)}
                            />
                          ))}
                        {showCenterMarker && centerMarkerConfig && (
                          <CenterMarkerShape
                            {...centerMarkerConfig.getContour(adjustments)}
                            pos={centerMarkerPos}
                            imageWidth={imageRenderSize.width}
                            imageHeight={imageRenderSize.height}
                            zoomScale={effectiveZoomScale}
                            onMove={setCenterMarker}
                            onReset={() => setCenterMarker(null)}
                            onDragStateChange={(isDragging) => setEditor({ isSliderDragging: isDragging })}
                            onHoverChange={handleShapeHoverChange}
                            onTouchInteraction={() => setIsMaskTouchInteracting(true)}
                          />
                        )}
                      </Group>
                    </Group>
                  </Layer>
                  {isBrushActive && !isTargetedAdjustmentActive && (
                    // Its own layer, so moving the cursor redraws nothing else.
                    <Layer listening={false}>
                      <Group scaleX={maxSafeScale} scaleY={maxSafeScale}>
                        <Group x={groupOffsetX} y={groupOffsetY}>
                          <Group ref={attachBrushCursor}>
                            {!isPickingCleanupSource && (
                              <Circle
                                {...(brushCursorPreview.colorStops
                                  ? {
                                      fillRadialGradientColorStops: brushCursorPreview.colorStops,
                                      fillRadialGradientEndPoint: { x: 0, y: 0 },
                                      fillRadialGradientEndRadius: brushCursorPreview.radius,
                                      fillRadialGradientStartPoint: { x: 0, y: 0 },
                                      fillRadialGradientStartRadius: 0,
                                    }
                                  : { fill: brushCursorPreview.fill })}
                                perfectDrawEnabled={false}
                                radius={brushCursorPreview.radius}
                              />
                            )}
                            {/* The brush's size: a white line on a dark one, so it shows on every photo. */}
                            {BRUSH_OUTLINE_STROKES.map(({ stroke, width }) => (
                              <Circle
                                key={stroke}
                                perfectDrawEnabled={false}
                                radius={brushCursorPreview.radius}
                                stroke={stroke}
                                strokeWidth={width / effectiveZoomScale}
                              />
                            ))}
                          </Group>
                        </Group>
                      </Group>
                    </Layer>
                  )}
                </Stage>
              </ErrorBoundary>
            </div>
          )}
        </div>

        <CropRotateArea
          className="absolute inset-0 w-full h-full flex items-center justify-center transition-opacity duration-200"
          enabled={isCropViewVisible && !isStraightenActive}
          onRotate={onRotationDragChange}
          onRotateEnd={onRotationDragEnd}
          onRotateStart={onRotationDragStart}
          rotation={cropRotation}
          style={{
            opacity: isCropViewVisible ? 1 : 0,
            pointerEvents: isCropViewVisible ? 'auto' : 'none',
          }}
        >
          {cropPreviewUrl && uncroppedImageRenderSize && (
            <div
              {...lightsOutTarget(isCropViewVisible, 0, true)}
              onDoubleClick={handleCropDoubleClick}
              style={{
                height: uncroppedImageRenderSize.height,
                position: 'relative',
                width: uncroppedImageRenderSize.width,
              }}
            >
              <ReactCrop
                aspect={adjustments.aspectRatio ?? undefined}
                crop={crop ?? undefined}
                onChange={setCrop}
                onComplete={handleCropComplete}
                ruleOfThirds={false}
                renderSelectionAddon={() => {
                  const { width, height } = getCropDimensions();
                  if (width <= 0 || height <= 0) {
                    return null;
                  }
                  const showDenseGrid = isRotationActive && !isStraightenActive;
                  const currentOverlayMode = isRotationActive || isStraightenActive ? 'none' : overlayMode || 'none';
                  return (
                    <>
                      <CompositionOverlays
                        width={width}
                        height={height}
                        mode={currentOverlayMode}
                        rotation={overlayRotation || 0}
                        denseVisible={showDenseGrid}
                      />
                    </>
                  );
                }}
              >
                <img
                  alt="Crop preview"
                  ref={cropImageRef}
                  src={cropPreviewUrl}
                  style={{
                    display: 'block',
                    width: `${uncroppedImageRenderSize.width}px`,
                    height: `${uncroppedImageRenderSize.height}px`,
                    objectFit: 'contain',
                    transform: cropImageTransforms,
                    imageRendering: isMaxZoom ? 'pixelated' : 'auto',
                  }}
                />
              </ReactCrop>

              {isStraightenActive && (
                <Stage
                  height={uncroppedImageRenderSize.height}
                  onMouseDown={handleStraightenMouseDown}
                  onTouchStart={handleStraightenMouseDown}
                  onMouseLeave={handleStraightenMouseLeave}
                  onMouseMove={handleStraightenMouseMove}
                  onTouchMove={handleStraightenMouseMove}
                  onMouseUp={handleStraightenMouseUp}
                  onTouchEnd={handleStraightenMouseUp}
                  style={{
                    position: 'absolute',
                    top: 0,
                    left: 0,
                    zIndex: 10,
                    cursor: 'crosshair',
                    touchAction: 'none',
                  }}
                  width={uncroppedImageRenderSize.width}
                >
                  <Layer>
                    {straightenLine && (
                      <Line
                        dash={[4, 4]}
                        listening={false}
                        points={[
                          straightenLine.start.x,
                          straightenLine.start.y,
                          straightenLine.end.x,
                          straightenLine.end.y,
                        ]}
                        stroke="#0ea5e9"
                        strokeWidth={2}
                      />
                    )}
                  </Layer>
                </Stage>
              )}
            </div>
          )}
        </CropRotateArea>
      </div>
    );
  },
);

export default ImageCanvas;
