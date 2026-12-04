import { useCallback } from 'react';
import clsx from 'clsx';

interface CompareSplitDividerProps {
  /** The visible part of the photo, in container pixels; the line moves across it. */
  bounds: { left: number; top: number; width: number; height: number };
  isVertical: boolean;
  /** 0–1 across `bounds`. */
  position: number;
  onPositionChange(position: number): void;
}

/**
 * Compare's split line between Before and After, dragged by its handle or anywhere along it. Its
 * pointer events stop here, so dragging it never pans or zooms the photo.
 */
export default function CompareSplitDivider({
  bounds,
  isVertical,
  position,
  onPositionChange,
}: CompareSplitDividerProps) {
  const updatePosition = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const rect = e.currentTarget.parentElement!.getBoundingClientRect();
      const fraction = isVertical ? (e.clientX - rect.left) / rect.width : (e.clientY - rect.top) / rect.height;
      onPositionChange(Math.min(1, Math.max(0, fraction)));
    },
    [isVertical, onPositionChange],
  );

  return (
    <div className="absolute pointer-events-none z-20" style={bounds}>
      <div
        className={clsx(
          'absolute flex items-center justify-center pointer-events-auto touch-none group',
          isVertical
            ? 'inset-y-0 w-8 -translate-x-1/2 cursor-col-resize'
            : 'inset-x-0 h-8 -translate-y-1/2 cursor-row-resize',
        )}
        style={isVertical ? { left: `${position * 100}%` } : { top: `${position * 100}%` }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          e.stopPropagation();
          e.currentTarget.setPointerCapture(e.pointerId);
          updatePosition(e);
        }}
        onPointerMove={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId)) updatePosition(e);
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className={clsx(
            'absolute bg-accent/80 shadow-[0_0_3px_rgba(0,0,0,0.5)]',
            isVertical ? 'inset-y-0 w-0.5' : 'inset-x-0 h-0.5',
          )}
        />
        <div className="relative shrink-0 w-4 h-4 rounded-full bg-accent shadow-md transition-transform group-hover:scale-110 group-active:scale-125" />
      </div>
    </div>
  );
}
