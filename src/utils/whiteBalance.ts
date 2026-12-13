/**
 * White balance as Lightroom Classic shows it (Plan item 139): a RAW's white as a colour
 * temperature in Kelvin and a Tint, chosen from a dropdown, the sliders, the eyedropper or Auto
 * (`white_balance.rs`). JPEG/TIFF files, RAWs without a colour matrix, masks and edits made
 * with the relative sliders before keep the relative Temperature and Tint. Presets, pastes and
 * Auto Sync fit a white to each photo as Lightroom does (`fitWhiteBalance`).
 */
import { invoke } from '@tauri-apps/api/core';
import { Invokes } from '../components/ui/AppProperties';
import { Adjustments, ColorAdjustment, WHITE_BALANCE_CHOICE_KEYS, WHITE_BALANCE_KEYS } from './adjustments';
import { BlendPadParameter, resolveBlendPad } from './blendPad';

/** A white as Kelvin and Lightroom's Tint (`white_balance::TemperatureTint`). */
export interface TemperatureTint {
  temperature: number;
  tint: number;
}

/** `whiteBalanceVersion` of an edit whose RAW white is in Kelvin (`WhiteBalanceVersion::V2`). */
export const KELVIN_WHITE_BALANCE_VERSION = 2;

/** The white balance dropdown's choices, stored as `whiteBalanceMode`. */
export enum WhiteBalanceMode {
  AsShot = 'asShot',
  Auto = 'auto',
  Daylight = 'daylight',
  Cloudy = 'cloudy',
  Shade = 'shade',
  Tungsten = 'tungsten',
  Fluorescent = 'fluorescent',
  Flash = 'flash',
  Custom = 'custom',
}

/** Lightroom Classic's preset whites for RAWs. */
const PRESET_WHITES: Partial<Record<WhiteBalanceMode, TemperatureTint>> = {
  [WhiteBalanceMode.Daylight]: { temperature: 5500, tint: 10 },
  [WhiteBalanceMode.Cloudy]: { temperature: 6500, tint: 10 },
  [WhiteBalanceMode.Shade]: { temperature: 7500, tint: 10 },
  [WhiteBalanceMode.Tungsten]: { temperature: 2850, tint: 0 },
  [WhiteBalanceMode.Fluorescent]: { temperature: 3800, tint: 21 },
  [WhiteBalanceMode.Flash]: { temperature: 5500, tint: 0 },
};

/** The dropdown's entries in Lightroom's order: every mode for a RAW in Kelvin, else As Shot, Auto and Custom. */
export const whiteBalanceModes = (isKelvin: boolean): Array<WhiteBalanceMode> =>
  isKelvin
    ? Object.values(WhiteBalanceMode)
    : [WhiteBalanceMode.AsShot, WhiteBalanceMode.Auto, WhiteBalanceMode.Custom];

/** A preset's white, or null for As Shot, Auto and Custom. */
export const presetWhite = (mode: WhiteBalanceMode): TemperatureTint | null => PRESET_WHITES[mode] ?? null;

/** Lightroom's Temperature range in Kelvin and Tint range. */
const TEMPERATURE_MIN = 2000;
const TEMPERATURE_MAX = 50000;
export const KELVIN_TINT_LIMIT = 150;

/** Positions along the Temperature slider; equal steps in mireds (1e6 / K), as in Lightroom. */
export const TEMPERATURE_SLIDER_POSITIONS = 1000;
const MIRED_MIN = 1e6 / TEMPERATURE_MAX;
const MIRED_MAX = 1e6 / TEMPERATURE_MIN;

const clampTemperature = (kelvin: number) => Math.max(TEMPERATURE_MIN, Math.min(TEMPERATURE_MAX, kelvin));

/** Where `kelvin` sits on the Temperature slider (0 … `TEMPERATURE_SLIDER_POSITIONS`). */
export const temperatureToPosition = (kelvin: number) =>
  ((MIRED_MAX - 1e6 / clampTemperature(kelvin)) / (MIRED_MAX - MIRED_MIN)) * TEMPERATURE_SLIDER_POSITIONS;

/** The Kelvin at a Temperature slider position, whole. */
export const positionToTemperature = (position: number) =>
  Math.round(1e6 / (MIRED_MAX - (position / TEMPERATURE_SLIDER_POSITIONS) * (MIRED_MAX - MIRED_MIN)));

/** The Temperature slider's value text: Kelvin shown, Kelvin typed. */
export const TEMPERATURE_SLIDER_SCALE = {
  format: (position: number) => String(positionToTemperature(position)),
  parse: (text: string) => {
    const kelvin = parseFloat(text);
    return Number.isNaN(kelvin) ? null : temperatureToPosition(kelvin);
  },
};

/**
 * Whether the photo's white is in Kelvin: a RAW with a camera reading (`asShot`) whose edit is
 * version 2, or still has the relative sliders at 0 (a new or reset edit starts in Kelvin).
 */
export const usesKelvinWhiteBalance = (
  adjustments: Partial<Adjustments>,
  asShot: TemperatureTint | null | undefined,
): asShot is TemperatureTint =>
  !!asShot &&
  (adjustments.whiteBalanceVersion === KELVIN_WHITE_BALANCE_VERSION || (!adjustments.temperature && !adjustments.tint));

/** The dropdown's current choice; Custom for a mode this build does not know. */
export const getWhiteBalanceMode = (adjustments: Partial<Adjustments>, isKelvin: boolean): WhiteBalanceMode => {
  if (!isKelvin) {
    if (adjustments.whiteBalanceMode === WhiteBalanceMode.Auto) return WhiteBalanceMode.Auto;
    return adjustments.temperature || adjustments.tint ? WhiteBalanceMode.Custom : WhiteBalanceMode.AsShot;
  }
  const mode = adjustments.whiteBalanceMode ?? WhiteBalanceMode.AsShot;
  return (Object.values(WhiteBalanceMode) as Array<string>).includes(mode)
    ? (mode as WhiteBalanceMode)
    : WhiteBalanceMode.Custom;
};

/** The white a version 2 edit renders: As Shot, or the mode's stored white (`white_balance::edited_white`). */
export const getKelvinWhite = (adjustments: Partial<Adjustments>, asShot: TemperatureTint): TemperatureTint =>
  adjustments.whiteBalanceVersion !== KELVIN_WHITE_BALANCE_VERSION ||
  getWhiteBalanceMode(adjustments, true) === WhiteBalanceMode.AsShot
    ? asShot
    : {
        temperature: adjustments.whiteBalanceTemperature ?? asShot.temperature,
        tint: adjustments.whiteBalanceTint ?? asShot.tint,
      };

/** The edit keys that set a RAW's white to `white` with the dropdown showing `mode`. */
export const kelvinWhiteChange = (mode: WhiteBalanceMode, white: TemperatureTint): Partial<Adjustments> => ({
  [ColorAdjustment.WhiteBalanceVersion]: KELVIN_WHITE_BALANCE_VERSION,
  [ColorAdjustment.WhiteBalanceMode]: mode,
  [ColorAdjustment.WhiteBalanceTemperature]: Math.round(clampTemperature(white.temperature)),
  [ColorAdjustment.WhiteBalanceTint]: Math.round(Math.max(-KELVIN_TINT_LIMIT, Math.min(KELVIN_TINT_LIMIT, white.tint))),
});

/**
 * The edit keys that set the relative sliders to `sliders` (relative units) with the dropdown
 * showing `mode`; only Auto is stored, As Shot and Custom follow from the values.
 */
export const relativeWhiteChange = (mode: WhiteBalanceMode, sliders: TemperatureTint): Partial<Adjustments> => ({
  [ColorAdjustment.Temperature]: Math.round(sliders.temperature),
  [ColorAdjustment.Tint]: Math.round(sliders.tint),
  [ColorAdjustment.WhiteBalanceMode]: mode === WhiteBalanceMode.Auto ? mode : undefined,
});

/**
 * A preset's Kelvin white at the Amount slider's `fraction` (0–2) of the way from the photo's
 * `asShot` white, in even steps of colour (mireds) as the Temperature slider moves; Custom in
 * between, As Shot at 0. Nothing for a preset without a Kelvin white, or at full strength.
 */
export const mixKelvinWhite = (
  preset: Partial<Adjustments>,
  fraction: number,
  asShot: TemperatureTint | null | undefined,
): Partial<Adjustments> => {
  if (!asShot || fraction === 1 || preset.whiteBalanceVersion !== KELVIN_WHITE_BALANCE_VERSION) return {};
  const white = getKelvinWhite(preset, asShot);
  const mired = 1e6 / asShot.temperature + (1e6 / white.temperature - 1e6 / asShot.temperature) * fraction;
  return kelvinWhiteChange(fraction === 0 ? WhiteBalanceMode.AsShot : WhiteBalanceMode.Custom, {
    temperature: 1e6 / Math.max(MIRED_MIN, Math.min(MIRED_MAX, mired)),
    tint: asShot.tint + (white.tint - asShot.tint) * fraction,
  });
};

/**
 * How far one step of the Orbit Blend Pad's Temperature and Tint (relative slider units) moves a
 * Kelvin white: in mireds and Tint, as strongly as the relative sliders near daylight
 * (`white_balance::PAD_MIREDS_PER_STEP`).
 */
const BLEND_PAD_MIREDS_PER_STEP = 1.55;
const BLEND_PAD_TINT_PER_STEP = 0.85;
/** The relative sliders the pad drives, which a Kelvin white replaces. */
const RELATIVE_WHITE_KEYS: ReadonlyArray<string> = [ColorAdjustment.Temperature, ColorAdjustment.Tint];

/**
 * The white the Orbit Blend Pad moves a RAW's Kelvin white to (`white_balance::rendered_white`):
 * a warmer Temperature offset lowers its mireds, a magenta Tint offset raises its Tint. Null when
 * the photo's white is relative, where the pad moves those sliders, or when the pad leaves it.
 */
export const blendPadWhite = (
  adjustments: Partial<Adjustments>,
  parameters: Array<BlendPadParameter>,
  asShot: TemperatureTint | null | undefined,
): TemperatureTint | null => {
  if (!usesKelvinWhiteBalance(adjustments, asShot)) return null;
  const offsets = resolveBlendPad(
    adjustments.blendPad,
    parameters.filter((parameter) => RELATIVE_WHITE_KEYS.includes(parameter.id)),
  );
  const temperature = offsets[ColorAdjustment.Temperature] ?? 0;
  const tint = offsets[ColorAdjustment.Tint] ?? 0;
  if (!temperature && !tint) return null;
  const white = getKelvinWhite(adjustments, asShot);
  const mired = 1e6 / white.temperature - temperature * BLEND_PAD_MIREDS_PER_STEP;
  return {
    temperature: 1e6 / Math.max(MIRED_MIN, Math.min(MIRED_MAX, mired)),
    tint: Math.max(-KELVIN_TINT_LIMIT, Math.min(KELVIN_TINT_LIMIT, white.tint + tint * BLEND_PAD_TINT_PER_STEP)),
  };
};

/**
 * Bake's slider totals (`blendPadTotals`) for a photo: on a RAW in Kelvin the relative
 * Temperature and Tint it ignores give way to its white as the pad moves it, as Custom.
 */
export const withBlendPadWhite = (
  totals: Record<string, number>,
  adjustments: Partial<Adjustments>,
  parameters: Array<BlendPadParameter>,
  asShot: TemperatureTint | null | undefined,
): Partial<Adjustments> => {
  if (!usesKelvinWhiteBalance(adjustments, asShot)) return totals;
  const white = blendPadWhite(adjustments, parameters, asShot);
  return {
    ...withoutKeys(totals, RELATIVE_WHITE_KEYS),
    ...(white ? kelvinWhiteChange(WhiteBalanceMode.Custom, white) : {}),
  };
};

const withoutKeys = <T extends Partial<Adjustments>>(adjustments: T, keys: ReadonlyArray<string>): T =>
  Object.fromEntries(Object.entries(adjustments).filter(([key]) => !keys.includes(key))) as T;

/**
 * `adjustments` (a preset's, a paste's) with their white balance fitted to the open photo, whose
 * edit is `edit` (`white_balance::fit_to_photo`): As Shot and Auto, measured on this photo, apply
 * to every photo; a RAW's Kelvin white only to a RAW, relative sliders only to a photo whose
 * white is relative. A white that does not apply is left out, so the photo keeps its own.
 */
export const fitWhiteBalance = async <T extends Partial<Adjustments>>(
  adjustments: T,
  edit: Partial<Adjustments>,
): Promise<T> => {
  const white = pickWhiteBalance(adjustments);
  if (Object.keys(white).length === 0) return adjustments;
  const fitted: Partial<Adjustments> = await invoke(Invokes.FitWhiteBalance, { white, edit: pickWhiteBalance(edit) });
  return { ...withoutKeys(adjustments, WHITE_BALANCE_KEYS), ...fitted };
};

/** The white balance keys `adjustments` hold (`WHITE_BALANCE_KEYS`). */
export const pickWhiteBalance = (adjustments: Partial<Adjustments>): Partial<Adjustments> =>
  Object.fromEntries(Object.entries(adjustments).filter(([key]) => WHITE_BALANCE_KEYS.includes(key)));

/**
 * `adjustments` for a mask, which has the relative sliders only: a RAW's Kelvin white means
 * nothing there, so it is left out whole; otherwise only the dropdown's choice is.
 */
export const withMaskWhiteBalance = <T extends Partial<Adjustments>>(adjustments: T): T =>
  withoutKeys(
    adjustments,
    adjustments.whiteBalanceVersion === KELVIN_WHITE_BALANCE_VERSION ? WHITE_BALANCE_KEYS : WHITE_BALANCE_CHOICE_KEYS,
  );
