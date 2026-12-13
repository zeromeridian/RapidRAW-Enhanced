/**
 * White balance as Lightroom Classic shows it (Plan item 139): a RAW's white as a colour
 * temperature in Kelvin and a Tint, chosen from a dropdown, the sliders, the eyedropper or Auto
 * (`white_balance.rs`). JPEG/TIFF files, RAWs without a colour matrix, masks and edits made
 * with the relative sliders before keep the relative Temperature and Tint.
 */
import { Adjustments, ColorAdjustment } from './adjustments';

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
