import type { CSSProperties } from 'react';
import { useTranslation } from 'react-i18next';
import { CompareMode } from '../../../ui/AppProperties';

/** Gap between a label and the photo's edge, in pixels. */
const INSET = 8;
/** A side narrower than this (pixels across the split) shows no label, so it never overflows it. */
const MIN_SIDE = { vertical: 72, horizontal: 32 };

interface CompareLabelsProps {
  /** The visible part of the photo, in container pixels. */
  bounds: { left: number; top: number; width: number; height: number };
  containerHeight: number;
  containerWidth: number;
  mode: CompareMode;
  /** Side by Side draws each pane's label in its own pane. */
  side?: 'before' | 'after';
  /** 0–1 across `bounds`. */
  splitPosition: number;
}

function Label({ text, style }: { text: string; style: CSSProperties }) {
  return (
    <div
      className="absolute z-20 pointer-events-none select-none rounded-full bg-black/40 px-2 py-0.5 text-[11px] font-medium text-white/85 backdrop-blur-sm"
      style={style}
    >
      {text}
    </div>
  );
}

/**
 * Compare's "Before" and "After" labels, in the photo's corners: both top left in Side by Side,
 * top left and top right in a left/right split, top left and bottom left in a top/bottom split.
 */
export default function CompareLabels({
  bounds,
  containerHeight,
  containerWidth,
  mode,
  side,
  splitPosition,
}: CompareLabelsProps) {
  const { t } = useTranslation();
  const topLeft = { left: bounds.left + INSET, top: bounds.top + INSET };

  if (mode === 'sideBySide') {
    return <Label text={side === 'before' ? t('editor.compare.before') : t('editor.compare.after')} style={topLeft} />;
  }

  const isVertical = mode === 'vertical';
  const extent = isVertical ? bounds.width : bounds.height;
  const minSide = isVertical ? MIN_SIDE.vertical : MIN_SIDE.horizontal;
  const afterStyle = isVertical
    ? { right: containerWidth - bounds.left - bounds.width + INSET, top: bounds.top + INSET }
    : { left: bounds.left + INSET, bottom: containerHeight - bounds.top - bounds.height + INSET };

  return (
    <>
      {extent * splitPosition >= minSide && <Label text={t('editor.compare.before')} style={topLeft} />}
      {extent * (1 - splitPosition) >= minSide && <Label text={t('editor.compare.after')} style={afterStyle} />}
    </>
  );
}
