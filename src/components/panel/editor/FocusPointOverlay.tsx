import { useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'react-toastify';
import { useTranslation } from 'react-i18next';

import { RenderSize } from '../../../hooks/useImageRenderSize';
import { useEditorStore } from '../../../store/useEditorStore';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { Adjustments } from '../../../utils/adjustments';
import { FOCUS_POINT_COLORS, normalizeFocusPointColor } from '../../../utils/focusPoint';
import { getCropOrigin, getOrientedDimensions, photoPointToCropFrame } from '../../../utils/cropUtils';
import { Invokes } from '../../ui/AppProperties';

/** An AF area as fractions of the photo as it loads (`get_focus_areas`); a size of 0 marks a point. */
interface FocusArea {
  x: number;
  y: number;
  width: number;
  height: number;
}

type PhotoPoint = [number, number];

/** The square drawn for a recorded point (Fujifilm), as a share of the photo's shorter side. */
const POINT_SIZE = 0.04;
const NO_FOCUS_POINT_TOAST = 'focus-point-none';

/** The edit's settings that move photo points (`get_geometry_params_from_json`). */
const geometryOf = (adjustments: Adjustments) =>
  JSON.stringify(Object.entries(adjustments).filter(([key]) => /^(transform|lens|guidedPerspective)/.test(key)));

const isPoint = (area: FocusArea) => area.width === 0 && area.height === 0;

/** The photo points an area is drawn from: its four corners, or its centre for a point. */
const pointsOf = (area: FocusArea): PhotoPoint[] =>
  isPoint(area)
    ? [[area.x, area.y]]
    : [
        [area.x, area.y],
        [area.x + area.width, area.y],
        [area.x + area.width, area.y + area.height],
        [area.x, area.y + area.height],
      ];

interface FocusPointOverlayProps {
  imageRenderSize: RenderSize;
}

/**
 * View → Show Focus Point (Plan item 112), as in Lightroom Classic: the AF area the camera recorded,
 * drawn where the edit shows it (lens corrections and Transform in Rust, then quarter turns, flips,
 * straightening and crop), in the colour chosen in Settings → Interface (Plan item 137). A photo
 * without one shows nothing and a brief note.
 */
export default function FocusPointOverlay({ imageRenderSize }: FocusPointOverlayProps) {
  const { t } = useTranslation();
  const selectedImage = useEditorStore((state) => state.selectedImage);
  const adjustments = useEditorStore((state) => state.adjustments);
  const color = useSettingsStore((state) => normalizeFocusPointColor(state.appSettings?.focusPointColor));
  const [found, setFound] = useState<{ path: string; areas: FocusArea[] } | null>(null);
  const [warped, setWarped] = useState<{ points: PhotoPoint[]; result: Array<PhotoPoint | null> } | null>(null);
  const path = selectedImage?.path;
  const width = selectedImage?.width ?? 0;
  const height = selectedImage?.height ?? 0;

  useEffect(() => {
    if (!path || !width || !height) return;
    let isCurrent = true;
    invoke<FocusArea[]>(Invokes.GetFocusAreas, { path, width, height })
      .then((areas) => {
        if (!isCurrent) return;
        setFound({ path, areas });
        if (areas.length === 0) toast.info(t('editor.focusPoint.none'), { toastId: NO_FOCUS_POINT_TOAST });
      })
      .catch((error) => console.error('Failed to read the focus point:', error));
    return () => {
      isCurrent = false;
    };
  }, [path, width, height, t]);

  const areas = useMemo(() => (found && found.path === path ? found.areas : []), [found, path]);
  const points = useMemo(() => areas.flatMap(pointsOf), [areas]);
  // Only a change to the geometry moves the points, not every slider.
  const geometry = geometryOf(adjustments);

  useEffect(() => {
    if (!path || points.length === 0) return;
    let isCurrent = true;
    invoke<Array<PhotoPoint | null>>(Invokes.WarpPhotoPoints, {
      path,
      points,
      width,
      height,
      jsAdjustments: useEditorStore.getState().adjustments,
    })
      .then((result) => {
        if (isCurrent) setWarped({ points, result });
      })
      .catch((error) => console.error('Failed to place the focus point:', error));
    return () => {
      isCurrent = false;
    };
  }, [geometry, path, points, width, height]);

  if (!warped || warped.points !== points || !imageRenderSize.width || !imageRenderSize.height) return null;

  const oriented = getOrientedDimensions(width, height, adjustments.orientationSteps || 0);
  const crop = getCropOrigin(adjustments.crop, oriented.width, oriented.height);
  const { scale } = imageRenderSize;
  const toCanvas = (point: PhotoPoint | null): PhotoPoint | null => {
    if (!point) return null;
    const [x, y] = photoPointToCropFrame(
      point[0],
      point[1],
      adjustments,
      oriented.width,
      oriented.height,
      adjustments.rotation ?? 0,
      crop.x,
      crop.y,
    );
    return [x * scale, y * scale];
  };
  const pointSize = POINT_SIZE * Math.min(oriented.width, oriented.height) * scale;

  let next = 0;
  const shapes = areas.map((area) => {
    const corners = pointsOf(area).map(() => toCanvas(warped.result[next++] ?? null));
    if (corners.some((corner) => !corner)) return null;
    const placed = corners as PhotoPoint[];
    if (placed.length === 1) {
      const [[x, y]] = placed;
      const half = pointSize / 2;
      return [
        [x - half, y - half],
        [x + half, y - half],
        [x + half, y + half],
        [x - half, y + half],
      ] as PhotoPoint[];
    }
    return placed;
  });

  return (
    <svg
      aria-hidden="true"
      className="absolute z-40 pointer-events-none overflow-hidden"
      style={{
        height: imageRenderSize.height,
        left: imageRenderSize.offsetX,
        top: imageRenderSize.offsetY,
        width: imageRenderSize.width,
      }}
    >
      {shapes.map((shape, index) => {
        if (!shape) return null;
        const outline = shape.map(([x, y]) => `${x},${y}`).join(' ');
        return (
          <g key={index}>
            <polygon
              fill="none"
              points={outline}
              stroke="rgba(0, 0, 0, 0.6)"
              strokeWidth={3}
              vectorEffect="non-scaling-stroke"
            />
            <polygon
              fill="none"
              points={outline}
              stroke={FOCUS_POINT_COLORS[color]}
              strokeWidth={1.5}
              vectorEffect="non-scaling-stroke"
            />
          </g>
        );
      })}
    </svg>
  );
}
