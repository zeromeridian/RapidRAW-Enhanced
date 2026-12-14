// Point edits over the preview: Pick colour (a crosshair, and a loupe with the 5 × 5 pixels under it and the
// colour the layer would get) and the numbered markers, dragged to move a point's colour. Adapted from
// Huebend's `PointOverlay` in `ui/src/points.tsx` (`SOURCE.md`): ThisIsRAW's styles and strings, its 16-bit
// preview pixels, and the store's point state.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Rect } from './LutPreview';
import {
  editLutPoint,
  pickLutPoint,
  selectLutPoint,
  stopLutPicking,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { type Photo, type Picked, type Point, type Project, pointPick } from '../../utils/lutStudio/api';
import { dragPoint, patchAround, pointSliders, setPointSlider } from '../../utils/lutStudio/model';

/** A drag starts after this many pixels, so a click only selects. */
const DRAG_START_PX = 3;

interface PointOverlayProps {
  rect: Rect;
  photo: Photo | null;
  /** The shown photo's key in `PickedAt.image` (`TEST_CHART` for the test chart). */
  image: string;
  project: Project;
  layerId: string;
  points: Point[];
  selected: number | null;
}

const css = (v: number) => Math.round(Math.min(1, Math.max(0, v)) * 255);

export default function PointOverlay({ rect, photo, image, project, layerId, points, selected }: PointOverlayProps) {
  const { t } = useTranslation();
  const picking = useLutStudioStore((state) => state.picking);
  const showMarkers = useLutStudioStore((state) => state.showMarkers);
  const [hover, setHover] = useState<{ x: number; y: number; px: number; py: number } | null>(null);
  const [read, setRead] = useState<Picked | null>(null);
  const reading = useRef<{ isBusy: boolean; next: number[] | null }>({ isBusy: false, next: null });
  const drag = useRef<{ index: number; x: number; y: number; start: Point; hasMoved: boolean } | null>(null);
  const latest = useRef({ project, layerId });
  latest.current = { project, layerId };

  // Esc ends Pick colour.
  useEffect(() => {
    if (!picking) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      stopLutPicking();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [picking]);

  // The loupe's colour, from the core; one request at a time, the latest spot next.
  const ask = (pixels: number[]) => {
    const r = reading.current;
    if (r.isBusy) {
      r.next = pixels;
      return;
    }
    r.isBusy = true;
    pointPick(latest.current.project, latest.current.layerId, pixels)
      .then(setRead, () => setRead(null))
      .finally(() => {
        r.isBusy = false;
        const next = r.next;
        r.next = null;
        if (next) ask(next);
      });
  };

  const at = (e: React.PointerEvent) => {
    const box = e.currentTarget.getBoundingClientRect();
    const x = (e.clientX - box.left) / box.width;
    const y = (e.clientY - box.top) / box.height;
    return {
      x: Math.min(1, Math.max(0, x)),
      y: Math.min(1, Math.max(0, y)),
      px: e.clientX - box.left,
      py: e.clientY - box.top,
    };
  };
  const patch = (x: number, y: number) => (photo ? patchAround(photo.pixels, photo.width, photo.height, x, y) : []);
  const cells = picking && hover ? patch(hover.x, hover.y) : [];
  const pickLabel =
    picking?.replace != null
      ? t('lutStudio.points.pickAgainAt', { number: picking.replace + 1 })
      : t('lutStudio.points.addAt', { number: points.length + 1 });

  return (
    <div className="absolute pointer-events-none" style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}>
      {picking && (
        <div
          className="absolute inset-0 pointer-events-auto cursor-crosshair"
          onPointerDown={(e) => {
            e.stopPropagation();
            const p = at(e);
            const pixels = patch(p.x, p.y);
            if (pixels.length > 0) void pickLutPoint(p.x, p.y, pixels);
          }}
          onPointerMove={(e) => {
            e.stopPropagation();
            const p = at(e);
            setHover(p);
            const pixels = patch(p.x, p.y);
            if (pixels.length > 0) ask(pixels);
          }}
          onPointerLeave={() => setHover(null)}
        />
      )}
      {showMarkers &&
        points.map((point, i) =>
          point.at && point.at.image === image ? (
            <button
              key={i}
              type="button"
              aria-label={t('lutStudio.points.markerLabel', { number: i + 1 })}
              data-tooltip={t('lutStudio.points.markerLabel', { number: i + 1 })}
              className={`absolute -translate-x-1/2 -translate-y-1/2 w-6 h-6 rounded-full text-xs font-semibold pointer-events-auto cursor-grab active:cursor-grabbing shadow border-2 transition-colors ${
                i === selected ? 'bg-accent text-button-text border-white' : 'bg-black/60 text-white border-white/80'
              } ${point.enabled ? '' : 'opacity-40'}`}
              style={{ left: `${point.at.x * 100}%`, top: `${point.at.y * 100}%` }}
              onPointerDown={(e) => {
                e.stopPropagation();
                e.currentTarget.setPointerCapture(e.pointerId);
                selectLutPoint(i);
                drag.current = { index: i, x: e.clientX, y: e.clientY, start: point, hasMoved: false };
              }}
              onPointerMove={(e) => {
                e.stopPropagation();
                const d = drag.current;
                if (!d || d.index !== i || !(e.buttons & 1)) return;
                const dx = e.clientX - d.x;
                const dy = e.clientY - d.y;
                if (!d.hasMoved && Math.hypot(dx, dy) < DRAG_START_PX) return;
                d.hasMoved = true;
                editLutPoint(i, () => dragPoint(d.start, dx, dy, e.shiftKey), `point:${i}:drag`);
              }}
              // The window's pointer-up listener ends the drag's undo step (`LutStudioView`).
              onPointerUp={() => (drag.current = null)}
              onWheel={(e) => {
                if (!e.altKey) return;
                editLutPoint(
                  i,
                  (q) => setPointSlider(q, 'radius', pointSliders(q).radius + (e.deltaY < 0 ? 1 : -1)),
                  `point:${i}:radius`,
                );
              }}
            >
              {i + 1}
            </button>
          ) : null,
        )}
      {picking && hover && cells.length > 0 && (
        <div
          className="absolute flex gap-2 p-2 rounded-md bg-surface/95 shadow-lg pointer-events-none"
          style={{
            left: hover.px > rect.w - 240 ? hover.px - 228 : hover.px + 18,
            top: hover.py > rect.h - 100 ? hover.py - 92 : hover.py + 18,
          }}
          aria-hidden="true"
        >
          <div className="relative grid grid-cols-5 w-[70px] h-[70px] shrink-0 border border-white/30">
            {Array.from({ length: cells.length / 3 }, (_, k) => (
              <span
                key={k}
                style={{ background: `rgb(${css(cells[k * 3])}, ${css(cells[k * 3 + 1])}, ${css(cells[k * 3 + 2])})` }}
              />
            ))}
            <span className="absolute left-1/2 top-1/2 w-[14px] h-[14px] -translate-x-1/2 -translate-y-1/2 border border-white" />
          </div>
          <div className="flex flex-col justify-center text-xs text-text-primary w-36">
            <span>{pickLabel}</span>
            {read && (
              <span className="text-text-secondary tabular-nums">
                {t('lutStudio.colour.rgb', { r: read.rgb8[0], g: read.rgb8[1], b: read.rgb8[2] })}
              </span>
            )}
            <span className="text-text-secondary">{t('lutStudio.points.asLayerSees')}</span>
          </div>
        </div>
      )}
    </div>
  );
}
