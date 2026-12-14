// Tone range, adapted from Huebend's `ui/src/range.tsx` (`SOURCE.md`): presets, a lightness bar with the
// range's curve (drawn from the core) and four handles, a readout and "Show where it applies".

import { useEffect, useRef, useState } from 'react';
import clsx from 'clsx';
import type { ParseKeys } from 'i18next';
import { useTranslation } from 'react-i18next';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Text from '../ui/Text';
import { useLutStudioStore } from '../../store/useLutStudioStore';
import { type Layer, rangeCurve } from '../../utils/lutStudio/api';
import {
  ALL_RANGE,
  RANGE_PRESETS,
  type Range,
  type RangePreset,
  hasHardEdge,
  moveRangeHandle,
  presetOf,
  rangeHandleToMove,
  rangeOf,
} from '../../utils/lutStudio/model';
import { TextColors, TextVariants } from '../../types/typography';

const HANDLES = ['fadeIn', 'fullFrom', 'fullTo', 'fadeOut'] as const;
const PRESETS: ReadonlyArray<RangePreset> = [...RANGE_PRESETS.map((preset) => preset.value), 'custom'];

/** A readout in the chosen form, the other in its tooltip. */
export function Readout({ words, numbers, className }: { words: string; numbers: string; className?: string }) {
  const mode = useLutStudioStore((state) => state.readouts);
  return (
    <Text variant={TextVariants.small} className={className} data-tooltip={mode === 'words' ? numbers : words}>
      {mode === 'words' ? words : numbers}
    </Text>
  );
}

const zoneOf = (x: number) => (x <= 33 ? 'shadows' : x < 67 ? 'midtones' : 'highlights');

/** The range's readout in words and in numbers (Huebend's `rangeWords`). */
function useRangeReadout() {
  const { t } = useTranslation();
  return (range: Range, preset: RangePreset, isHard: boolean) => {
    if (preset === 'all') return { words: t('lutStudio.range.words.all'), numbers: t('lutStudio.range.numbersAll') };
    const numbers = t('lutStudio.range.numbers', { values: range.map((x) => Math.round(x)).join(' · ') });
    if (preset !== 'custom') return { words: t(`lutStudio.range.words.${preset}` as ParseKeys), numbers };
    const softness = Math.min(range[1] <= 0 ? 99 : range[1] - range[0], range[2] >= 100 ? 99 : range[3] - range[2]);
    const edge = isHard ? 'hard' : softness > 15 ? 'gentle' : 'short';
    const words = t(`lutStudio.range.words.custom.${edge}` as ParseKeys, {
      from:
        range[1] <= 0 ? t('lutStudio.range.from.black') : t(`lutStudio.range.from.${zoneOf(range[1])}` as ParseKeys),
      to: range[2] >= 100 ? t('lutStudio.range.to.white') : t(`lutStudio.range.to.${zoneOf(range[2])}` as ParseKeys),
    });
    return { words, numbers };
  };
}

interface ToneRangeProps {
  layer: Layer;
  /** `isLive` while a handle moves: one drag is one undo step. */
  onChange(range: Range, isLive: boolean): void;
}

/** Where a layer applies, by the lightness of the colours coming into it. */
export default function ToneRange({ layer, onChange }: ToneRangeProps) {
  const { t } = useTranslation();
  const readout = useRangeReadout();
  const isShowing = useLutStudioStore((state) => state.isShowingRange);
  const range = rangeOf(layer);
  const preset = presetOf(range);
  const isHard = hasHardEdge(range);
  const [curve, setCurve] = useState<number[] | null>(null);
  const key = range.join(',');

  useEffect(() => {
    let isActive = true;
    rangeCurve(key.split(',').map(Number) as Range).then(
      (next) => isActive && setCurve(next),
      () => isActive && setCurve(null),
    );
    return () => {
      isActive = false;
    };
  }, [key]);

  const track = useRef<HTMLDivElement>(null);
  const drag = (event: React.PointerEvent<HTMLButtonElement>, i: number) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const handle = event.currentTarget;
    handle.setPointerCapture(event.pointerId);
    let current = range;
    // Picked at the first move, once the direction is known (stacked handles part that way).
    let moving: number | undefined;
    const move = (moveEvent: PointerEvent) => {
      const box = track.current?.getBoundingClientRect();
      if (!box) return;
      const x = ((moveEvent.clientX - box.left) / box.width) * 100;
      if (moving === undefined) {
        if (Math.round(x) === current[i]) return;
        moving = rangeHandleToMove(current, i, x > current[i]);
      }
      const next = moveRangeHandle(current, moving, x);
      if (next.some((v, k) => v !== current[k])) {
        current = next;
        onChange(current, true);
      }
    };
    const up = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', up);
      handle.removeEventListener('pointercancel', up);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up);
    handle.addEventListener('pointercancel', up);
  };
  const nudge = (event: React.KeyboardEvent, i: number) => {
    const step = event.shiftKey ? 5 : 1;
    const by =
      event.key === 'ArrowLeft' || event.key === 'ArrowDown'
        ? -step
        : event.key === 'ArrowRight' || event.key === 'ArrowUp'
          ? step
          : 0;
    if (!by) return;
    event.preventDefault();
    onChange(moveRangeHandle(range, i, range[i] + by), true);
  };

  const line = curve ? curve.map((w, k) => `${k ? 'L' : 'M'}${k * 2} ${(40 - 36 * w).toFixed(2)}`).join(' ') : '';
  const { words, numbers } = readout(range, preset, isHard);

  return (
    <section className="flex flex-col gap-2" aria-label={t('lutStudio.range.title')}>
      <div className="flex items-baseline justify-between gap-2">
        <Text variant={TextVariants.label}>{t('lutStudio.range.title')}</Text>
        <Text variant={TextVariants.small}>{t('lutStudio.range.subtitle')}</Text>
      </div>
      <SegmentedSwitch
        value={preset}
        onChange={(value) => {
          const chosen = RANGE_PRESETS.find((p) => p.value === value);
          if (chosen) onChange(chosen.range, false);
        }}
        options={PRESETS.map((value) => ({
          value,
          label: t(`lutStudio.range.${value}` as ParseKeys),
          disabled: value === 'custom',
        }))}
      />
      <div
        className="relative h-18"
        onDoubleClick={() => onChange(ALL_RANGE, false)}
        data-tooltip={t('lutStudio.range.resetTooltip')}
      >
        <svg
          aria-hidden="true"
          viewBox="0 0 100 40"
          preserveAspectRatio="none"
          // An absolutely placed svg does not stretch between `left` and `right`, so it gets the track's width.
          className="absolute left-[7px] top-0 w-[calc(100%-14px)] h-14"
        >
          {line && <path d={`${line} L100 40 L0 40 Z`} className="fill-accent/25" />}
          {line && (
            <path d={line} className="stroke-accent fill-none" strokeWidth="1.5" vectorEffect="non-scaling-stroke" />
          )}
        </svg>
        <div
          ref={track}
          className="absolute inset-x-[7px] top-14 h-1.5 rounded-sm bg-linear-to-r from-black to-white"
        />
        {range.map((x, i) => {
          const label = t(`lutStudio.range.handles.${HANDLES[i]}` as ParseKeys, { value: Math.round(x) });
          return (
            <button
              key={i}
              type="button"
              aria-label={label}
              data-tooltip={label}
              className="absolute top-15 w-3.5 h-3 -ml-[7px] text-text-primary cursor-ew-resize touch-none focus:outline-hidden focus-visible:text-accent"
              style={{ left: `calc(7px + (100% - 14px) * ${x / 100})` }}
              onPointerDown={(event) => drag(event, i)}
              onKeyDown={(event) => nudge(event, i)}
              onDoubleClick={(event) => event.stopPropagation()}
            >
              <svg aria-hidden="true" width="14" height="12" viewBox="0 0 14 12">
                <path
                  d="M7 1 13 11H1Z"
                  className={clsx('stroke-current', i === 1 || i === 2 ? 'fill-current' : 'fill-bg-secondary')}
                  strokeWidth="1.2"
                />
              </svg>
            </button>
          );
        })}
      </div>
      <Readout words={words} numbers={numbers} />
      {isHard && (
        <Text variant={TextVariants.small} color={TextColors.error}>
          {t('lutStudio.range.hardEdge')}
        </Text>
      )}
      <button
        type="button"
        aria-pressed={isShowing}
        onClick={() => useLutStudioStore.setState({ isShowingRange: !isShowing })}
        className={clsx(
          'self-start px-2.5 py-1 rounded-md text-xs transition-colors',
          isShowing ? 'bg-accent text-button-text' : 'bg-surface text-text-primary hover:bg-card-active',
        )}
      >
        {t('lutStudio.range.show')}
      </button>
      <Text variant={TextVariants.small}>{t('lutStudio.range.help')}</Text>
    </section>
  );
}
