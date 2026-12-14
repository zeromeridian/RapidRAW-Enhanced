import { useLayoutEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Lattice, Photo } from '../../utils/lutStudio/api';
import { type CompareMode, PreviewRenderer } from '../../utils/lutStudio/renderer';

/** The photo's place in the preview, in CSS pixels. */
interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface LutPreviewProps {
  photo: Photo | null;
  lattice: Lattice | null;
  /** The look on the "before" side of the split; the photo itself when null. */
  beforeLattice?: Lattice | null;
  /** The split's corner labels, when they are not Before and After. */
  labels?: [string, string];
  mode: CompareMode;
  split: number;
  onSplit(split: number): void;
}

const TAG_CLASS = 'absolute px-2 py-0.5 rounded bg-black/60 text-white text-xs font-semibold pointer-events-none';

/**
 * The photo through the baked look, with a draggable before/after split. Adapted from Huebend's
 * `ui/src/preview/Preview.tsx` (`src-tauri/crates/lut_studio/SOURCE.md`): ThisIsRAW's styles and strings, the
 * corner labels as props, and without the point markers and the accuracy check of later phases.
 */
export default function LutPreview({
  photo,
  lattice,
  beforeLattice = null,
  labels,
  mode,
  split,
  onSplit,
}: LutPreviewProps) {
  const { t } = useTranslation();
  const canvas = useRef<HTMLCanvasElement>(null);
  const renderer = useRef<PreviewRenderer | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rect, setRect] = useState<Rect>({ x: 0, y: 0, w: 0, h: 0 });

  const draw = () => {
    const r = renderer.current;
    if (!r) return;
    r.draw(mode, split);
    const next = r.rect;
    setRect((old) =>
      old.x === next.x && old.y === next.y && old.w === next.w && old.h === next.h ? old : { ...next },
    );
  };
  // The resize observer outlives renders; it calls the latest `draw`.
  const drawRef = useRef(draw);
  drawRef.current = draw;

  // Created in a layout effect declared first, so it exists before the photo and lattice effects below run,
  // even when this view remounts with a photo already loaded.
  useLayoutEffect(() => {
    try {
      renderer.current = new PreviewRenderer(canvas.current!);
    } catch (e) {
      setError(String(e));
    }
    const ro = new ResizeObserver(() => drawRef.current());
    ro.observe(canvas.current!);
    return () => ro.disconnect();
  }, []);

  useLayoutEffect(() => {
    if (photo) renderer.current?.setPhoto(photo);
  }, [photo]);

  useLayoutEffect(() => {
    if (lattice) renderer.current?.setLattice(lattice);
  }, [lattice]);

  useLayoutEffect(() => {
    renderer.current?.setBeforeLattice(beforeLattice);
  }, [beforeLattice]);

  useLayoutEffect(draw);

  const dragSplit = (e: React.PointerEvent) => {
    if (mode !== 'split' || !(e.buttons & 1) || rect.w === 0) return;
    const box = canvas.current!.getBoundingClientRect();
    const x = (e.clientX - box.left - rect.x) / rect.w;
    onSplit(Math.min(1, Math.max(0, x)));
  };

  return (
    <div
      className="relative w-full h-full min-h-0 overflow-hidden"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        dragSplit(e);
      }}
      onPointerMove={dragSplit}
    >
      <canvas ref={canvas} className="block w-full h-full" />
      {error && (
        <div className="absolute inset-0 flex items-center justify-center p-6 text-center text-sm text-red-400">
          {error}
        </div>
      )}
      {mode === 'split' && rect.w > 0 && (
        <>
          <div
            className="absolute w-px -translate-x-1/2 bg-white/80 cursor-ew-resize"
            style={{ left: rect.x + rect.w * split, top: rect.y, height: rect.h }}
          >
            <div className="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-7 h-7 rounded-full bg-white shadow flex items-center justify-center">
              <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#161618" strokeWidth="1.6">
                <path d="M6 4 2 8l4 4M10 4l4 4-4 4" />
              </svg>
            </div>
          </div>
          <span className={TAG_CLASS} style={{ left: rect.x + 12, top: rect.y + 12 }}>
            {labels?.[0] ?? t('lutStudio.preview.before')}
          </span>
          <span className={`${TAG_CLASS} -translate-x-full`} style={{ left: rect.x + rect.w - 12, top: rect.y + 12 }}>
            {labels?.[1] ?? t('lutStudio.preview.after')}
          </span>
        </>
      )}
    </div>
  );
}
