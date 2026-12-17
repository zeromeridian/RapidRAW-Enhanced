// LUT Studio's colour wheel and curve editor, adapted from Huebend's `ui/src/controls.tsx` (`SOURCE.md`).
// Both draw what the core computes: the wheel's ring is the OKLab hue circle the Grade tints along (TIR's
// `ColorWheel` draws HSV hues, which would put the puck on another colour than the tint), and the curve is
// sampled from the core's monotone cubic. Sliders are TIR's own (`ui/Slider`).

import { useEffect, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CurveTint } from '../ui/CurveChannelPicker';
import Text from '../ui/Text';
import { curveSamples, wheelRing } from '../../utils/lutStudio/api';
import { TextColors, TextVariants } from '../../types/typography';

let ringRequest: Promise<string> | null = null;

/** The wheels' hue ring as a CSS conic gradient: hue grows counter-clockwise from the right (OKLab +a). */
function ringGradient(): Promise<string> {
  ringRequest ??= wheelRing(36).then((colours) => {
    // Conic gradients run clockwise from the right (`from 90deg`), so hue h sits at 360 − h.
    const stops = [`${colours[0]} 0deg`];
    for (let i = colours.length - 1; i >= 1; i--) stops.push(`${colours[i]} ${360 - i * 10}deg`);
    stops.push(`${colours[0]} 360deg`);
    return `conic-gradient(from 90deg, ${stops.join(', ')})`;
  });
  return ringRequest;
}

interface LutWheelProps {
  label: string;
  hue: number;
  strength: number;
  onChange(hue: number, strength: number): void;
  onReset(): void;
}

/**
 * A Grade tint: the angle is its OKLab hue, the distance from the centre its strength (0–100), both whole
 * numbers. Arrow keys move hue and strength by 1 (Shift: 10); double-click resets both.
 */
export function LutWheel({ label, hue, strength, onChange, onReset }: LutWheelProps) {
  const { t } = useTranslation();
  const [ring, setRing] = useState<string | null>(null);
  const wheel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    ringGradient().then(setRing, (err) => console.error('Failed to read the wheel ring:', err));
  }, []);

  const s = Math.min(Math.max(strength, 0), 100) / 100;
  const angle = (hue * Math.PI) / 180;
  const update = (event: React.PointerEvent) => {
    const box = wheel.current?.getBoundingClientRect();
    if (!box) return;
    const r = box.width / 2;
    const dx = event.clientX - box.left - r;
    const dy = event.clientY - box.top - r;
    const nextHue = ((Math.atan2(-dy, dx) * 180) / Math.PI + 360) % 360;
    onChange(Math.round(nextHue), Math.round(Math.min(Math.hypot(dx, dy) / r, 1) * 100));
  };
  const nudge = (event: React.KeyboardEvent) => {
    const step = event.shiftKey ? 10 : 1;
    if (event.key === 'ArrowLeft') onChange((hue + step) % 360, strength);
    else if (event.key === 'ArrowRight') onChange((hue - step + 360) % 360, strength);
    else if (event.key === 'ArrowUp') onChange(hue, Math.min(100, strength + step));
    else if (event.key === 'ArrowDown') onChange(hue, Math.max(0, strength - step));
    else return;
    event.preventDefault();
  };

  return (
    <div className="flex flex-col items-center gap-1 min-w-0">
      <Text variant={TextVariants.label} className="truncate">
        {label}
      </Text>
      <div
        ref={wheel}
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-valuetext={`${Math.round(hue)}° · ${Math.round(strength)}`}
        data-tooltip={t('lutStudio.grade.wheelTooltip')}
        className="relative w-full aspect-square rounded-full cursor-pointer touch-none bg-surface focus:outline-hidden focus-visible:ring-1 focus-visible:ring-accent"
        style={ring ? { background: ring } : undefined}
        onPointerDown={(event) => {
          event.currentTarget.setPointerCapture(event.pointerId);
          update(event);
        }}
        onPointerMove={(event) => {
          if (event.buttons & 1) update(event);
        }}
        onDoubleClick={onReset}
        onKeyDown={nudge}
      >
        {/* Grey towards the centre, as the tint fades to none there. */}
        <div className="absolute inset-0 rounded-full bg-[radial-gradient(circle,var(--color-bg-secondary)_0%,transparent_72%)] pointer-events-none" />
        <div
          className="absolute w-3 h-3 -ml-1.5 -mt-1.5 rounded-full border-2 border-white shadow-[0_0_2px_rgba(0,0,0,0.6)] pointer-events-none"
          style={{ left: `${50 + 50 * s * Math.cos(angle)}%`, top: `${50 - 50 * s * Math.sin(angle)}%` }}
        />
      </div>
      <Text variant={TextVariants.small} color={TextColors.secondary} className="tabular-nums">
        {`${Math.round(hue)}° · ${Math.round(strength)}`}
      </Text>
    </div>
  );
}

type CurvePoint = [number, number];
const CURVE_WIDTH = 300;
const CURVE_HEIGHT = 160;

interface CurveEditorProps {
  points: CurvePoint[];
  /** Any CSS colour, a theme variable too (`var(--color-accent)` for RGB, as Develop's curve). */
  colour: string;
  /** A colour channel's background tint, as Develop's curve (`curveTint`). */
  tint?: CurveTint;
  onChange(points: CurvePoint[]): void;
}

/**
 * A tone curve, 0–255 in and out. Click to add a point (not within 3 of another), drag to move it (the end
 * points move only up and down, middle points stay 1 from their neighbours), double-click a middle point to
 * remove it.
 */
export function CurveEditor({ points, colour, tint, onChange }: CurveEditorProps) {
  const { t } = useTranslation();
  const tintId = `lut-curve-tint-${useId()}`;
  const svg = useRef<SVGSVGElement>(null);
  const [dragged, setDragged] = useState<number | null>(null);
  const [samples, setSamples] = useState<number[] | null>(null);
  const sorted = [...points].sort((a, b) => a[0] - b[0]);
  const key = JSON.stringify(sorted);

  useEffect(() => {
    let isActive = true;
    curveSamples(JSON.parse(key) as CurvePoint[], 96).then(
      (next) => isActive && setSamples(next),
      () => isActive && setSamples(null),
    );
    return () => {
      isActive = false;
    };
  }, [key]);

  const toXY = ([x, y]: CurvePoint) => [(x / 255) * CURVE_WIDTH, CURVE_HEIGHT - (y / 255) * CURVE_HEIGHT];
  const fromEvent = (event: React.PointerEvent): CurvePoint => {
    const box = svg.current!.getBoundingClientRect();
    const x = Math.round(Math.min(255, Math.max(0, ((event.clientX - box.left) / box.width) * 255)));
    const y = Math.round(Math.min(255, Math.max(0, (1 - (event.clientY - box.top) / box.height) * 255)));
    return [x, y];
  };
  const move = (i: number, [x, y]: CurvePoint) => {
    const next = sorted.map((point) => [...point] as CurvePoint);
    const last = next.length - 1;
    const clampedX = i === 0 ? 0 : i === last ? 255 : Math.min(next[i + 1][0] - 1, Math.max(next[i - 1][0] + 1, x));
    next[i] = [clampedX, y];
    onChange(next);
  };

  const line = samples
    ? samples
        .map(
          (v, i) =>
            `${i ? 'L' : 'M'}${((i / (samples.length - 1)) * CURVE_WIDTH).toFixed(1)} ${(CURVE_HEIGHT - v * CURVE_HEIGHT).toFixed(1)}`,
        )
        .join(' ')
    : '';
  const quarter = (n: number) => (n * CURVE_WIDTH) / 4;
  const grid = [1, 2, 3]
    .map((n) => `M${quarter(n)} 0V${CURVE_HEIGHT}M0 ${(n * CURVE_HEIGHT) / 4}H${CURVE_WIDTH}`)
    .join('');

  return (
    <svg
      ref={svg}
      viewBox={`0 0 ${CURVE_WIDTH} ${CURVE_HEIGHT}`}
      role="img"
      aria-label={t('lutStudio.curve.help')}
      data-tooltip={t('lutStudio.curve.help')}
      className="w-full h-auto bg-bg-primary rounded-md touch-none cursor-crosshair"
      onPointerDown={(event) => {
        // Only the main button edits; a right-click is left to the curve's reset menu.
        if (event.button !== 0) return;
        if (event.target !== svg.current && (event.target as Element).tagName !== 'path') return;
        const point = fromEvent(event);
        if (sorted.some(([x]) => Math.abs(x - point[0]) < 3)) return;
        const next = [...sorted, point].sort((a, b) => a[0] - b[0]);
        onChange(next);
        setDragged(next.findIndex(([x]) => x === point[0]));
        svg.current!.setPointerCapture(event.pointerId);
      }}
      onPointerMove={(event) => {
        if (dragged !== null && event.buttons & 1) move(dragged, fromEvent(event));
      }}
      onPointerUp={() => setDragged(null)}
    >
      {tint && (
        <>
          {/* Bounding-box units put the gradient's middle on the diagonal of the wide graph too. */}
          <defs>
            <linearGradient id={tintId} x1="0" y1="0" x2="1" y2="1">
              <stop offset="0" stopColor={tint.raise} stopOpacity={tint.opacity} />
              <stop offset="0.5" stopColor={tint.raise} stopOpacity="0" />
              <stop offset="0.5" stopColor={tint.lower} stopOpacity="0" />
              <stop offset="1" stopColor={tint.lower} stopOpacity={tint.opacity} />
            </linearGradient>
          </defs>
          <rect fill={`url(#${tintId})`} width={CURVE_WIDTH} height={CURVE_HEIGHT} pointerEvents="none" />
        </>
      )}
      <path d={grid} className="stroke-surface" strokeWidth="1" fill="none" />
      <path d={`M0 ${CURVE_HEIGHT}L${CURVE_WIDTH} 0`} className="stroke-surface" strokeWidth="1" fill="none" />
      <path d={line} fill="none" style={{ stroke: colour }} strokeWidth="1.6" pointerEvents="none" />
      {sorted.map((point, i) => {
        const [cx, cy] = toXY(point);
        return (
          <circle
            key={i}
            cx={cx}
            cy={cy}
            r={5}
            style={{ fill: colour }}
            // The end points stay at 0 and 255 (the core's rule): their cursor says they move only up and down.
            className={`${i === 0 || i === sorted.length - 1 ? 'cursor-ns-resize' : 'cursor-grab'} stroke-bg-primary`}
            strokeWidth="1.5"
            onPointerDown={(event) => {
              event.stopPropagation();
              if (event.button !== 0) return;
              setDragged(i);
              svg.current!.setPointerCapture(event.pointerId);
            }}
            onDoubleClick={() => {
              if (i > 0 && i < sorted.length - 1) onChange(sorted.filter((_, j) => j !== i));
            }}
          />
        );
      })}
    </svg>
  );
}
