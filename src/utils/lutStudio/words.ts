// Readouts in words and in numbers for point edits and the checks; the Words / Numbers switch picks which one
// shows, and the other is in the tooltip (`ToneRange`'s `Readout`). Adapted from Huebend's `ui/src/words.ts`
// (`SOURCE.md`): worded with i18next, Huebend's cut-offs kept. Colour names come from the core as codes.

import i18n, { type ParseKeys, type TOptions } from 'i18next';
import type { BandingPath, ColourName } from './api';
import type { CheckResult } from './check';

/** A readout's two forms. */
export interface ReadoutText {
  words: string;
  numbers: string;
}

const t = (key: string, options?: TOptions): string => i18n.t(key as ParseKeys, options);

/** The first value whose limit `v` is below, else `last`. */
function grade<T>(v: number, scale: [number, T][], last: T): T {
  return scale.find(([limit]) => v < limit)?.[1] ?? last;
}

const signed = (v: number, unit = '') => `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(Math.round(v))}${unit}`;

/** A point's move, from its slider values. */
export function pointMove(s: { hue: number; colour: number; light: number }): ReadoutText {
  const parts: string[] = [];
  const h = Math.abs(s.hue);
  if (Math.round(h) >= 1) {
    parts.push(
      t(
        `lutStudio.points.move.${grade(
          h,
          [
            [8, 'hueNudged'],
            [25, 'hueShifted'],
          ],
          'hueFar',
        )}`,
      ),
    );
  }
  const amount = (v: number, more: string, less: string) => {
    if (Math.abs(Math.round(v)) < 1) return;
    const key = `lutStudio.points.move.${v > 0 ? more : less}`;
    parts.push(Math.abs(v) < 15 ? t('lutStudio.points.move.slightly', { change: t(key) }) : t(key));
  };
  amount(s.colour, 'moreColour', 'lessColour');
  amount(s.light, 'lighter', 'darker');
  return {
    words: parts.length > 0 ? parts.join(' · ') : t('lutStudio.points.move.none'),
    numbers: t('lutStudio.points.move.numbers', {
      hue: signed(s.hue, '°'),
      colour: signed(s.colour),
      light: signed(s.light),
    }),
  };
}

/** How far a point reaches, as ΔE. */
export function reach(deltaE: number): ReadoutText {
  const near = grade<string>(
    deltaE,
    [
      [6, 'veryClose'],
      [15, 'close'],
      [30, 'similar'],
    ],
    'broad',
  );
  return {
    words: t(`lutStudio.points.reach.${near}`),
    numbers: t('lutStudio.points.reach.numbers', { deltaE: Math.round(deltaE) }),
  };
}

/** How much of the radius's limit a move uses (1 = at it). */
export function moveUsed(used: number): ReadoutText {
  const pct = Math.round(Math.min(used, 1) * 100);
  if (used > 1 + 1e-9 || pct >= 100) {
    const atLimit = t('lutStudio.points.used.atLimit');
    return { words: atLimit, numbers: atLimit };
  }
  const share = grade<string>(
    used,
    [
      [0.25, 'little'],
      [0.6, 'half'],
      [0.9, 'most'],
    ],
    'nearlyAll',
  );
  return { words: t(`lutStudio.points.used.${share}`), numbers: t('lutStudio.points.used.numbers', { pct }) };
}

/** A colour named from the core's codes: "dark muted orange", "mid grey". */
export function colourName(name: ColourName): string {
  if (name.kind === 'grey') return t(`lutStudio.colour.grey.${name.tone}`);
  return t(`lutStudio.colour.${name.lightness}${name.muted ? 'Muted' : ''}`, {
    hue: t(`lutStudio.colour.hue.${name.hue}`),
  });
}

const rgb = ([r, g, b]: [number, number, number]) => t('lutStudio.colour.rgb', { r, g, b });

/** The banding check's warning. */
export function banding(
  spikes: number,
  path: BandingPath,
  at8: [number, number, number],
  name: ColourName,
): ReadoutText {
  const where = { path: t(`lutStudio.banding.path.${path}`) };
  return {
    words: t('lutStudio.banding.warning', {
      places: t(`lutStudio.banding.places.${spikes === 1 ? 'one' : spikes <= 5 ? 'few' : 'many'}`),
      ...where,
      colour: colourName(name),
    }),
    numbers: t('lutStudio.banding.warning', {
      places: t('lutStudio.banding.places.count', { count: spikes }),
      ...where,
      colour: rgb(at8),
    }),
  };
}

/** Check Accuracy's result; `worst` names the worst colour when the check fails. */
export function accuracy(result: CheckResult, size: number, worst: ColourName | null): ReadoutText {
  const figures = {
    max: result.max.toFixed(3),
    mean: result.mean.toFixed(4),
    colours: result.colours,
    size,
  };
  if (result.pass) {
    return {
      words: t(result.max <= 0.1 ? 'lutStudio.accuracy.exact' : 'lutStudio.accuracy.within'),
      numbers: t('lutStudio.accuracy.okNumbers', figures),
    };
  }
  return {
    words: t('lutStudio.accuracy.off', { colour: worst ? colourName(worst) : rgb(result.worst) }),
    numbers: t('lutStudio.accuracy.offNumbers', { ...figures, worst: result.worst.join(', ') }),
  };
}
