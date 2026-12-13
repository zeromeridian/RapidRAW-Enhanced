import { invoke } from '@tauri-apps/api/core';
import { useEditorStore } from '../store/useEditorStore';
import { Invokes } from '../components/ui/AppProperties';
import type { SliderChangeEvent, SliderProps } from '../components/ui/Slider';
import { Adjustments, ColorAdjustment } from '../utils/adjustments';
import { useBlendPadParameters } from './useBlendPadParameters';
import {
  KELVIN_TINT_LIMIT,
  TEMPERATURE_SLIDER_POSITIONS,
  TEMPERATURE_SLIDER_SCALE,
  TemperatureTint,
  WhiteBalanceMode,
  blendPadWhite,
  getKelvinWhite,
  kelvinWhiteChange,
  pickWhiteBalance,
  positionToTemperature,
  presetWhite,
  relativeWhiteChange,
  temperatureToPosition,
  usesKelvinWhiteBalance,
} from '../utils/whiteBalance';

type SetAdjustments = (updater: (prev: Partial<Adjustments>) => Partial<Adjustments>) => void;

/** The white the open photo's camera balanced for, if its white balance can be in Kelvin. */
export const useAsShotWhite = () => useEditorStore((state) => state.selectedImage?.asShotWhite ?? null);

/**
 * The white found for the open photo by the eyedropper or Auto, applied with the dropdown showing
 * `mode`: in Kelvin or relative as `isKelvin` asked the backend. Ignored once another photo is open.
 */
export const applyFoundWhite = <T extends Partial<Adjustments>>(
  path: string | undefined,
  isKelvin: boolean,
  mode: WhiteBalanceMode,
  white: TemperatureTint | null,
  setAdjustments: (updater: (prev: T) => T) => void,
) => {
  if (!white || useEditorStore.getState().selectedImage?.path !== path) return;
  setAdjustments((prev) => ({
    ...prev,
    ...(isKelvin ? kelvinWhiteChange(mode, white) : relativeWhiteChange(mode, white)),
  }));
};

/**
 * "Upgrade to Kelvin" for the open photo (decision 6 in `KELVIN_WB_PLAN.md`): a RAW edit with the
 * earlier relative Temperature and Tint gets the Kelvin white they come closest to, as Custom
 * (`white_balance::upgrade_to_kelvin`). Ignored once another photo is open.
 */
export const upgradeWhiteBalance = (adjustments: Partial<Adjustments>, setAdjustments: SetAdjustments) => {
  const path = useEditorStore.getState().selectedImage?.path;
  invoke<Partial<Adjustments> | null>(Invokes.UpgradeWhiteBalance, { edit: pickWhiteBalance(adjustments) })
    .then((keys) => {
      if (keys && useEditorStore.getState().selectedImage?.path === path) {
        setAdjustments((prev) => ({ ...prev, ...keys }));
      }
    })
    .catch((err) => console.error('Failed to upgrade the white balance:', err));
};

/** Applies a choice of the white balance dropdown; Auto asks the backend for the photo's white. */
export function useWhiteBalanceModeChange(adjustments: Partial<Adjustments>, setAdjustments: SetAdjustments) {
  const asShot = useAsShotWhite();
  const isKelvin = usesKelvinWhiteBalance(adjustments, asShot);

  return (mode: WhiteBalanceMode) => {
    if (mode === WhiteBalanceMode.Auto) {
      const path = useEditorStore.getState().selectedImage?.path;
      invoke<TemperatureTint | null>(Invokes.EstimateAutoWhiteBalance, { kelvin: isKelvin })
        .then((white) => applyFoundWhite(path, isKelvin, mode, white, setAdjustments))
        .catch((err) => console.error('Failed to estimate Auto white balance:', err));
      return;
    }
    if (!isKelvin) {
      // Custom keeps the sliders; As Shot puts them back to 0.
      if (mode === WhiteBalanceMode.AsShot) {
        setAdjustments((prev) => ({ ...prev, ...relativeWhiteChange(mode, { temperature: 0, tint: 0 }) }));
      }
      return;
    }
    setAdjustments((prev) => ({
      ...prev,
      ...kelvinWhiteChange(mode, presetWhite(mode) ?? getKelvinWhite(prev, asShot)),
    }));
  };
}

/**
 * The photo's Temperature and Tint sliders as its white balance needs them (also in Favorites):
 * Kelvin on a mired-spaced track and Lightroom's Tint for a RAW in Kelvin, where a reset is As Shot;
 * otherwise the relative sliders, which show Custom once moved. Null for any other control and
 * for masks, which keep their relative sliders.
 */
export function useWhiteBalanceSliderProps(
  control: string,
  adjustments: Partial<Adjustments>,
  setAdjustments: SetAdjustments,
  isForMask: boolean,
): Partial<SliderProps> | null {
  const asShot = useAsShotWhite();
  const blendPadParameters = useBlendPadParameters();
  const isTemperature = control === ColorAdjustment.Temperature;
  if (isForMask || (!isTemperature && control !== ColorAdjustment.Tint)) return null;

  if (!usesKelvinWhiteBalance(adjustments, asShot)) {
    const setRelative = (value: number) =>
      setAdjustments((prev) => ({
        ...prev,
        [control]: value,
        ...(prev.whiteBalanceMode ? { [ColorAdjustment.WhiteBalanceMode]: undefined } : {}),
      }));
    return {
      onChange: (e: SliderChangeEvent) => setRelative(Math.round(Number(e.target.value))),
      onReset: () => setRelative(0),
    };
  }

  const white = getKelvinWhite(adjustments, asShot);
  // Where the Orbit Blend Pad moves the white, marked only on the slider whose value it changes.
  const padWhite = blendPadWhite(adjustments, blendPadParameters, asShot);
  const ghostOf = (value: number, padValue: number | undefined) =>
    padValue !== undefined && padValue !== value ? padValue : undefined;
  const setWhite = (change: Partial<TemperatureTint>) =>
    setAdjustments((prev) => ({
      ...prev,
      ...kelvinWhiteChange(WhiteBalanceMode.Custom, { ...getKelvinWhite(prev, asShot), ...change }),
    }));
  const kelvinProps: Partial<SliderProps> = {
    onReset: () => setAdjustments((prev) => ({ ...prev, ...kelvinWhiteChange(WhiteBalanceMode.AsShot, asShot) })),
    step: 1,
  };
  if (isTemperature) {
    const value = temperatureToPosition(white.temperature);
    return {
      ...kelvinProps,
      min: 0,
      max: TEMPERATURE_SLIDER_POSITIONS,
      defaultValue: temperatureToPosition(asShot.temperature),
      value,
      ghostValue: ghostOf(value, padWhite ? temperatureToPosition(padWhite.temperature) : undefined),
      onChange: (e: SliderChangeEvent) => setWhite({ temperature: positionToTemperature(Number(e.target.value)) }),
      scale: TEMPERATURE_SLIDER_SCALE,
    };
  }
  return {
    ...kelvinProps,
    min: -KELVIN_TINT_LIMIT,
    max: KELVIN_TINT_LIMIT,
    defaultValue: asShot.tint,
    value: white.tint,
    ghostValue: ghostOf(white.tint, padWhite?.tint),
    onChange: (e: SliderChangeEvent) => setWhite({ tint: Math.round(Number(e.target.value)) }),
  };
}
