import { type PointerEvent as ReactPointerEvent, useState, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import Text from './Text';
import { TextVariants } from '../../types/typography';

/** A range bar's values in percent: the fully selected span and the fades beyond each end. */
export interface RangeValues {
  min: number;
  max: number;
  minFade: number;
  maxFade: number;
}

/**
 * A range bar drawn as Lightroom Classic draws it (Plan item 26): a box over the fully selected
 * span (drag it to move, drag its sides to resize), a triangle under the bar at each fade's end,
 * and each end's fade/span values beside the bar. Clicking the title resets it.
 */
export function RangePicker({
  title,
  gradient,
  value,
  defaults,
  marker,
  onChange,
  onDragStateChange,
}: {
  title: string;
  /** CSS background of the track, from the 0 end to the 100 end. */
  gradient: string;
  value: RangeValues;
  defaults: RangeValues;
  /** Where the picked value sits on the bar (0–100), shown as a dot. */
  marker?: number;
  onChange: (values: RangeValues) => void;
  onDragStateChange?: (isDragging: boolean) => void;
}) {
  const { t } = useTranslation();
  const trackRef = useRef<HTMLDivElement>(null);
  const [activeHandle, setActiveHandle] = useState<string | null>(null);
  const [dragValues, setDragValues] = useState<RangeValues | null>(null);
  const rafRef = useRef<number>(0);
  const [isLabelHovered, setIsLabelHovered] = useState(false);

  const vals = dragValues ?? value;
  const fadeLeftEdge = Math.max(0, vals.min - vals.minFade);
  const fadeRightEdge = Math.min(100, vals.max + vals.maxFade);

  useEffect(() => {
    return () => {
      if (rafRef.current) cancelAnimationFrame(rafRef.current);
    };
  }, []);

  const getVal = (e: { clientX: number }): number => {
    if (!trackRef.current) return 0;
    const rect = trackRef.current.getBoundingClientRect();
    return Math.max(0, Math.min(100, Math.round(((e.clientX - rect.left) / rect.width) * 100)));
  };

  const compute = (handle: string, val: number, init: RangeValues & { startVal: number }): RangeValues => {
    switch (handle) {
      case 'min': {
        const v = Math.max(0, Math.min(val, init.max));
        return { min: v, max: init.max, minFade: Math.min(init.minFade, v), maxFade: init.maxFade };
      }
      case 'max': {
        const v = Math.max(init.min, Math.min(100, val));
        return {
          min: init.min,
          max: v,
          minFade: init.minFade,
          maxFade: Math.min(init.maxFade, 100 - v),
        };
      }
      case 'fadeLeft': {
        const edge = Math.max(0, Math.min(val, init.min));
        return {
          min: init.min,
          max: init.max,
          minFade: init.min - edge,
          maxFade: init.maxFade,
        };
      }
      case 'fadeRight': {
        const edge = Math.max(init.max, Math.min(100, val));
        return {
          min: init.min,
          max: init.max,
          minFade: init.minFade,
          maxFade: edge - init.max,
        };
      }
      case 'range': {
        const delta = val - init.startVal;
        const width = init.max - init.min;
        let nMin = Math.round(init.min + delta);
        let nMax = Math.round(init.max + delta);
        if (nMin < 0) {
          nMin = 0;
          nMax = width;
        }
        if (nMax > 100) {
          nMax = 100;
          nMin = 100 - width;
        }
        return {
          min: nMin,
          max: nMax,
          minFade: Math.min(init.minFade, nMin),
          maxFade: Math.min(init.maxFade, 100 - nMax),
        };
      }
      default:
        return { min: init.min, max: init.max, minFade: init.minFade, maxFade: init.maxFade };
    }
  };

  const beginDrag = (handle: string) => (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    setActiveHandle(handle);
    onDragStateChange?.(true);

    const init = { ...vals, startVal: getVal(e) };
    let latest = { ...vals };
    let pending = false;
    const pointerId = e.pointerId;
    const previousTouchAction = document.documentElement.style.touchAction;
    const previousUserSelect = document.documentElement.style.userSelect;

    const target = e.currentTarget;

    target.setPointerCapture?.(pointerId);
    document.documentElement.style.touchAction = 'none';
    document.documentElement.style.userSelect = 'none';

    const onMove = (me: PointerEvent) => {
      if (me.pointerId !== pointerId) return;
      if (me.cancelable) me.preventDefault();
      latest = compute(handle, getVal(me), init);
      setDragValues(latest);

      if (!pending) {
        pending = true;
        rafRef.current = requestAnimationFrame(() => {
          onChange(latest);
          pending = false;
        });
      }
    };

    const onUp = (upEvent: PointerEvent) => {
      if (upEvent.pointerId !== pointerId) return;
      setActiveHandle(null);
      if (target.hasPointerCapture?.(pointerId)) target.releasePointerCapture(pointerId);
      if (rafRef.current) cancelAnimationFrame(rafRef.current);
      onChange(latest);
      onDragStateChange?.(false);
      document.documentElement.style.touchAction = previousTouchAction;
      document.documentElement.style.userSelect = previousUserSelect;

      requestAnimationFrame(() => setDragValues(null));

      document.removeEventListener('pointermove', onMove);
      document.removeEventListener('pointerup', onUp);
      document.removeEventListener('pointercancel', onUp);
    };

    document.addEventListener('pointermove', onMove, { passive: false });
    document.addEventListener('pointerup', onUp);
    document.addEventListener('pointercancel', onUp);
  };

  const handleReset = () => {
    onChange(defaults);
  };

  const isDragging = activeHandle !== null;
  const isBoxActive = activeHandle === 'range' || activeHandle === 'min' || activeHandle === 'max';
  const endValues = (outer: number, inner: number) => `${Math.round(outer)}/${Math.round(inner)}`;
  const endLabelClass = 'w-12 shrink-0 tabular-nums select-none';

  return (
    <div className="space-y-1">
      <div
        className="grid w-fit cursor-pointer"
        onClick={handleReset}
        onMouseEnter={() => setIsLabelHovered(true)}
        onMouseLeave={() => setIsLabelHovered(false)}
      >
        <Text
          variant={TextVariants.label}
          aria-hidden={isLabelHovered}
          className={`col-start-1 row-start-1 select-none transition-opacity duration-200 ease-in-out ${
            isLabelHovered ? 'opacity-0' : 'opacity-100'
          }`}
        >
          {title}
        </Text>
        <Text
          variant={TextVariants.label}
          aria-hidden={!isLabelHovered}
          className={`col-start-1 row-start-1 text-accent! select-none transition-opacity duration-200 ease-in-out pointer-events-none ${
            isLabelHovered ? 'opacity-100' : 'opacity-0'
          }`}
        >
          {t('ui.slider.reset')}
        </Text>
      </div>
      {isDragging && (
        <div className="fixed inset-0 z-9999" style={{ cursor: activeHandle === 'range' ? 'grabbing' : 'ew-resize' }} />
      )}
      <div className="flex items-start gap-2">
        <Text as="span" variant={TextVariants.small} className={`${endLabelClass} leading-5 compact:leading-4`}>
          {endValues(fadeLeftEdge, vals.min)}
        </Text>
        <div className="relative grow select-none">
          <div ref={trackRef} className="relative h-5 compact:h-4" style={{ background: gradient }}>
            {/* The fully selected span: drag inside to move it, drag a side to resize it. */}
            <div
              className={`absolute -inset-y-px border-2 shadow-[0_0_0_1px_rgba(0,0,0,0.6)] ${
                isBoxActive ? 'border-accent' : 'border-white/90'
              }`}
              style={{
                left: `${vals.min}%`,
                width: `${Math.max(0, vals.max - vals.min)}%`,
                cursor: activeHandle === 'range' ? 'grabbing' : 'grab',
              }}
              onPointerDown={beginDrag('range')}
            >
              {[
                { key: 'min', side: 'left' },
                { key: 'max', side: 'right' },
              ].map(({ key, side }) => (
                <div
                  key={key}
                  className="absolute inset-y-0 w-2.5 cursor-ew-resize"
                  style={{ [side]: -6 }}
                  onPointerDown={beginDrag(key)}
                />
              ))}
            </div>
            {marker !== undefined && (
              <div
                className="absolute top-1/2 size-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white shadow-[0_0_0_1px_rgba(0,0,0,0.7)] pointer-events-none"
                style={{ left: `${Math.min(100, Math.max(0, marker))}%` }}
              />
            )}
          </div>
          {/* The fades' outer ends: a triangle under the bar each, dragged sideways. */}
          <div className="relative h-2.5">
            {[
              { pos: fadeLeftEdge, key: 'fadeLeft' },
              { pos: fadeRightEdge, key: 'fadeRight' },
            ].map(({ pos, key }) => (
              <div
                key={key}
                className={`absolute top-0 flex w-4 -translate-x-1/2 justify-center cursor-ew-resize ${
                  activeHandle === key ? 'text-accent' : 'text-text-secondary'
                }`}
                style={{ left: `${pos}%` }}
                onPointerDown={beginDrag(key)}
              >
                <svg width="9" height="7" viewBox="0 0 9 7" aria-hidden>
                  <polygon points="4.5,0 9,7 0,7" fill="currentColor" />
                </svg>
              </div>
            ))}
          </div>
        </div>
        <Text
          as="span"
          variant={TextVariants.small}
          className={`${endLabelClass} text-right leading-5 compact:leading-4`}
        >
          {endValues(vals.max, fadeRightEdge)}
        </Text>
      </div>
    </div>
  );
}

/** A depth range in nearness percent (100 nearest), as Lens Blur and depth masks store it. */
export interface DepthRange {
  minDepth: number;
  maxDepth: number;
  minFade: number;
  maxFade: number;
}

const DEPTH_RANGE_GRADIENT = 'linear-gradient(to right, #ddd 0%, #bbb 20%, #999 35%, #666 55%, #333 80%, #111 100%)';

/** The bar shows Near on the left, so it runs opposite to the stored nearness. */
const depthToBar = ({ minDepth, maxDepth, minFade, maxFade }: DepthRange): RangeValues => ({
  min: 100 - maxDepth,
  max: 100 - minDepth,
  minFade: maxFade,
  maxFade: minFade,
});

/** A range bar over depth, from Near (light, left) to Far (dark, right). */
export function DepthRangePicker({
  value,
  defaults,
  onChange,
  onDragStateChange,
}: {
  value: DepthRange;
  defaults: DepthRange;
  onChange: (range: DepthRange) => void;
  onDragStateChange?: (isDragging: boolean) => void;
}) {
  const { t } = useTranslation();
  return (
    <RangePicker
      title={t('editor.masks.depthRange.title')}
      gradient={DEPTH_RANGE_GRADIENT}
      value={depthToBar(value)}
      defaults={depthToBar(defaults)}
      onChange={({ min, max, minFade, maxFade }) =>
        onChange({ minDepth: 100 - max, maxDepth: 100 - min, minFade: maxFade, maxFade: minFade })
      }
      onDragStateChange={onDragStateChange}
    />
  );
}
