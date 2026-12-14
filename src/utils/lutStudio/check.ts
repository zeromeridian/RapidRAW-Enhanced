// Check Accuracy: compares what the GPU preview draws with what the exported cube gives (both from the core;
// this file only subtracts). Adapted from Huebend's `ui/src/preview/check.ts` (`SOURCE.md`): the readout is
// worded with i18next in `LutStudioView`, so `formatCheck` is left out.

/** One step of a 10-bit value: the parity target is one step. */
export const STEP = 1 / 1023;

export interface CheckResult {
  colours: number;
  /** Largest and mean difference, in 1/1023 steps. */
  max: number;
  mean: number;
  /** The input (8-bit RGB) with the largest difference. */
  worst: [number, number, number];
  pass: boolean;
}

/** `inputs` RGBA bytes; `expected` and `got` RGB floats, one per input. */
export function compare(inputs: Uint8Array, expected: Float32Array, got: Float32Array): CheckResult {
  if (expected.length !== got.length || inputs.length / 4 !== expected.length / 3) {
    throw new Error("check sizes don't match");
  }
  let max = 0;
  let sum = 0;
  let worst = 0;
  for (let i = 0; i < expected.length; i++) {
    const d = Math.abs(expected[i] - got[i]);
    if (!(d <= max)) {
      // Also catches NaN, which then fails the check.
      max = Number.isNaN(d) ? Infinity : d;
      worst = Math.floor(i / 3);
    }
    sum += d;
  }
  const colours = expected.length / 3;
  return {
    colours,
    max: max / STEP,
    mean: sum / expected.length / STEP,
    worst: [inputs[worst * 4], inputs[worst * 4 + 1], inputs[worst * 4 + 2]],
    pass: max <= STEP,
  };
}
