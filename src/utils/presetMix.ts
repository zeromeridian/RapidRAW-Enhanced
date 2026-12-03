// The preset Amount slider's maths (Presets panel). Imports types only, so
// scripts/check-preset-mix.mjs can run it under Node.
import type { Adjustments, Coord } from './adjustments';

type Values = Record<string, unknown>;

const isRecord = (value: unknown): value is Values =>
  value !== null && typeof value === 'object' && !Array.isArray(value);

const isCurve = (value: Array<unknown>): value is Array<Coord> =>
  value.length > 0 && isRecord(value[0]) && typeof value[0].x === 'number' && typeof value[0].y === 'number';

/**
 * Amounts that do nothing without the setting they belong to. When the preset turns that setting
 * on and the starting point has it off, the slider fades the amount in from 0 (no LUT → the
 * preset's LUT) instead of jumping to the preset's full strength.
 */
const GATED_AMOUNTS: ReadonlyArray<{ amount: keyof Adjustments; isOn: (values: Values) => boolean }> = [
  { amount: 'lutIntensity', isOn: (values) => Boolean(values.lutPath) },
  { amount: 'profileAmount', isOn: (values) => Boolean(values.profile) },
  { amount: 'aiDenoiseAmount', isOn: (values) => values.aiDenoiseEnabled === true },
  { amount: 'fogAmount', isOn: (values) => values.fogEnabled === true },
  { amount: 'lensBlurAmount', isOn: (values) => values.lensBlurEnabled === true },
];

/**
 * Looks with their own master strength (`amount`; absent means `missing`): a preset's look is kept
 * whole and only that strength follows the slider, so the look fades in as one.
 */
const LOOKS_WITH_AMOUNT: ReadonlyArray<{ key: keyof Adjustments; missing: number }> = [
  { key: 'zoneTint', missing: 1 },
  { key: 'blendPad', missing: 1 },
];

const evaluateCurveY = (curve: Array<Coord>, targetX: number): number => {
  const len = curve.length;
  if (len === 1) return curve[0].y;
  if (targetX <= curve[0].x) return curve[0].y;
  if (targetX >= curve[len - 1].x) return curve[len - 1].y;

  for (let i = 0; i < len - 1; i++) {
    const p2 = curve[i + 1];
    if (targetX <= p2.x) {
      const p1 = curve[i];
      const range = p2.x - p1.x;
      return range === 0 ? p1.y : p1.y + ((targetX - p1.x) / range) * (p2.y - p1.y);
    }
  }
  return targetX;
};

/** `preset` moved `fraction` of the way from `start`: every point of either, on both curves. */
const mixCurves = (start: Array<Coord>, preset: Array<Coord>, fraction: number): Array<Coord> => {
  const xVals: number[] = [];
  let p1 = 0,
    p2 = 0;
  while (p1 < start.length && p2 < preset.length) {
    const x1 = start[p1].x,
      x2 = preset[p2].x;
    if (x1 < x2) {
      xVals.push(x1);
      p1++;
    } else if (x1 > x2) {
      xVals.push(x2);
      p2++;
    } else {
      xVals.push(x1);
      p1++;
      p2++;
    }
  }
  while (p1 < start.length) xVals.push(start[p1++].x);
  while (p2 < preset.length) xVals.push(preset[p2++].x);

  return xVals.map((x) => {
    const yStart = evaluateCurveY(start, x);
    const y = yStart + (evaluateCurveY(preset, x) - yStart) * fraction;
    return { x, y: y < 0 ? 0 : y > 255 ? 255 : y };
  });
};

/** Each value of `presetObj` moved `fraction` of the way from `startObj` (`initial` fills gaps). */
const mixValues = (presetObj: Values, fraction: number, startObj: Values, initial: Values): Values => {
  if (fraction === 1) return { ...presetObj };

  // At 0 too only the preset's own keys are set (to their starting values), so the photo's
  // other settings, its masks and crop among them, stay as they are.
  const result: Values = {};
  const pick = (presetVal: unknown, startVal: unknown) => (fraction > 0 ? presetVal : startVal);
  for (const key of Object.keys(presetObj)) {
    const presetVal = presetObj[key];
    const startVal = startObj[key] !== undefined ? startObj[key] : initial[key];

    if (typeof presetVal === 'number') {
      result[key] = typeof startVal === 'number' ? startVal + (presetVal - startVal) * fraction : presetVal;
    } else if (Array.isArray(presetVal)) {
      result[key] =
        Array.isArray(startVal) && isCurve(presetVal) && isCurve(startVal)
          ? mixCurves(startVal, presetVal, fraction)
          : pick(presetVal, startVal);
    } else if (isRecord(presetVal)) {
      result[key] =
        startVal === null && fraction === 0
          ? null
          : mixValues(presetVal, fraction, isRecord(startVal) ? startVal : {}, initial);
    } else {
      result[key] = pick(presetVal, startVal);
    }
  }
  return result;
};

/**
 * The adjustments a preset gives at `intensity` (0–100): numbers and curves move from `initial`
 * (the adjustments of an unedited photo) towards the preset's; gated amounts and looks with their
 * own strength fade in with the slider; other values (lists, switches, names) are the preset's
 * from the first step.
 */
export const mixPresetAdjustments = (
  preset: Partial<Adjustments>,
  intensity: number,
  initial: Adjustments,
): Partial<Adjustments> => {
  const fraction = intensity / 100;
  const values = preset as Values;
  const start = initial as unknown as Values;
  const mixed = mixValues(values, fraction, start, start);
  if (fraction > 0 && fraction < 1) {
    for (const { amount, isOn } of GATED_AMOUNTS) {
      const full = typeof values[amount] === 'number' ? values[amount] : start[amount];
      if (isOn(values) && !isOn(start) && typeof full === 'number') mixed[amount] = full * fraction;
    }
    for (const { key, missing } of LOOKS_WITH_AMOUNT) {
      const look = values[key];
      if (isRecord(look) && !start[key]) {
        mixed[key] = { ...look, amount: (typeof look.amount === 'number' ? look.amount : missing) * fraction };
      }
    }
  }
  return mixed as Partial<Adjustments>;
};
