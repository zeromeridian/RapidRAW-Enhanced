// Readouts in words and in numbers for point edits, the checks and reference matching; the Words / Numbers
// switch picks which one shows, and the other is in the tooltip (`ToneRange`'s `Readout`). Adapted from
// Huebend's `ui/src/words.ts` and `src-tauri/src/words.rs` (`SOURCE.md`): worded with i18next, Huebend's
// cut-offs kept. Colour names, tints and band hues come from the core as codes.

import i18n, { type ParseKeys, type TOptions } from 'i18next';
import type { BandColour, BandingPath, ColourName, Tint } from './api';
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

const DASH = '—';
const same = (text: string): ReadoutText => ({ words: text, numbers: text });

/** A zone tint: "clear orange" / "orange 18". */
export function tint(value: Tint | null): ReadoutText {
  if (!value) return same(DASH);
  if (value.strength < 1) return same(t('lutStudio.match.neutral'));
  const hue = t(`lutStudio.colour.hue.${value.hue}`);
  const strength = grade<string>(
    value.strength,
    [
      [4, 'faint'],
      [10, 'slight'],
      [20, 'clear'],
      [35, 'strong'],
    ],
    'veryStrong',
  );
  return {
    words: t(`lutStudio.match.tint.${strength}`, { hue }),
    numbers: t('lutStudio.match.tint.numbers', { hue, strength: value.strength }),
  };
}

/** Band `band`'s typical colour: "reddish orange, muted" / "48° · 5". */
export function bandColour(band: string, value: BandColour | null): ReadoutText {
  if (!value) return same(DASH);
  const name = t(`lutStudio.colour.hue.${band}`);
  const hue = value.leaning
    ? t(`lutStudio.match.leaning.${value.leaning}`, { hue: name })
    : t('lutStudio.match.trueHue', { hue: name });
  const colour = grade<string>(
    value.colour / 100,
    [
      [0.03, 'greyish'],
      [0.06, 'muted'],
      [0.1, 'moderate'],
      [0.16, 'rich'],
    ],
    'vivid',
  );
  return {
    words: t('lutStudio.match.band.words', { hue, colour: t(`lutStudio.match.band.colour.${colour}`) }),
    numbers: t('lutStudio.match.band.numbers', { hue: value.hue, colour: value.colour }),
  };
}

/** Each overall measure's words, by its value (0–1). */
const TONE_SCALES: Record<string, [[number, string][], string]> = {
  colourPeak: [
    [
      [0.06, 'muted'],
      [0.12, 'moderate'],
      [0.2, 'rich'],
    ],
    'vivid',
  ],
  black: [
    [
      [0.08, 'deep'],
      [0.18, 'soft'],
      [0.3, 'lifted'],
    ],
    'faded',
  ],
  middle: [
    [
      [0.3, 'veryDark'],
      [0.45, 'dark'],
      [0.6, 'medium'],
      [0.72, 'bright'],
    ],
    'veryBright',
  ],
  white: [
    [
      [0.7, 'grey'],
      [0.85, 'dim'],
      [0.95, 'soft'],
    ],
    'bright',
  ],
};

/** An overall measure (`colourPeak`, `black`, `middle`, `white`): "soft" / "12". */
export function tone(measure: string, value: number | null): ReadoutText {
  if (value === null) return same(DASH);
  const [scale, last] = TONE_SCALES[measure];
  return {
    words: t(`lutStudio.match.tone.${measure}.${grade(value, scale, last)}`),
    numbers: String(Math.round(value * 100)),
  };
}

/** The difference to the references (0 = matches): "close" / "2.4". */
export function matchScore(value: number): ReadoutText {
  const words = grade<string>(
    value,
    [
      [1, 'matches'],
      [3, 'close'],
      [7, 'someWayOff'],
    ],
    'farOff',
  );
  return { words: t(`lutStudio.match.score.${words}`), numbers: value.toFixed(1) };
}

/** How long a match took: "in a moment" / "in 1.2 s". */
export function matchTime(ms: number): ReadoutText {
  const words = grade<string>(
    ms,
    [
      [1500, 'moment'],
      [10000, 'fewSeconds'],
    ],
    'while',
  );
  return {
    words: t(`lutStudio.match.time.${words}`),
    numbers: t('lutStudio.match.time.seconds', { seconds: (ms / 1000).toFixed(1) }),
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
