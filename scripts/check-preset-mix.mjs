// Checks the preset Amount slider's maths (src/utils/presetMix.ts) at 0, 50 and 100. Needs Node
// 22.18+ (it runs the TypeScript directly). Run: node scripts/check-preset-mix.mjs
import { isDeepStrictEqual } from 'node:util';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const repositoryRoot = resolve(fileURLToPath(new URL('..', import.meta.url)));
const { mixPresetAdjustments } = await import(resolve(repositoryRoot, 'src', 'utils', 'presetMix.ts'));

const failures = [];
const check = (condition, message) => condition || failures.push(message);
const near = (actual, expected) => Math.abs(actual - expected) < 1e-9;

// The parts of an unedited photo's adjustments (`INITIAL_ADJUSTMENTS`) the presets below touch.
const initial = {
  exposure: 0,
  contrast: 0,
  curves: {
    luma: [
      { x: 0, y: 0 },
      { x: 255, y: 255 },
    ],
  },
  hsl: { reds: { hue: 0, saturation: 0, luminance: 0 } },
  lutPath: null,
  lutIntensity: 100,
  profile: null,
  profileAmount: 100,
  aiDenoiseEnabled: false,
  aiDenoiseAmount: 100,
  zoneTint: null,
  blendPad: null,
  pointColors: [],
  masks: [],
  crop: null,
};

const zoneTint = { version: 1, enabled: true, zones: [{ hue: 30, strength: 0.6 }], softness: 0.04, amount: 1.5 };
const blendPad = { version: 1, enabled: true, amount: 0.8, puck: { x: 0.2, y: 0 }, anchors: [{ param: 'exposure' }] };
const preset = {
  exposure: 1,
  curves: {
    luma: [
      { x: 0, y: 0 },
      { x: 128, y: 160 },
      { x: 255, y: 255 },
    ],
  },
  hsl: { reds: { hue: 20, saturation: -40, luminance: 0 } },
  lutPath: '/looks/film.cube',
  lutIntensity: 80,
  profile: 'Portrait',
  aiDenoiseEnabled: true,
  zoneTint,
  blendPad,
  pointColors: [{ id: 'p1' }],
};

// 100: exactly the preset.
check(isDeepStrictEqual(mixPresetAdjustments(preset, 100, initial), preset), '100 is not the preset itself');

// 50: numbers and curves halfway; gated amounts and looks fade in; lists and names are the preset's.
{
  const half = mixPresetAdjustments(preset, 50, initial);
  check(near(half.exposure, 0.5), `50: exposure is ${half.exposure}`);
  check(near(half.hsl.reds.saturation, -20), `50: red saturation is ${half.hsl.reds.saturation}`);
  const mid = half.curves.luma.find((point) => point.x === 128);
  check(mid && near(mid.y, 144), `50: the curve at 128 is ${mid?.y}`);
  check(half.lutPath === preset.lutPath && near(half.lutIntensity, 40), `50: LUT at ${half.lutIntensity}`);
  check(half.profile === 'Portrait' && near(half.profileAmount, 50), `50: profile at ${half.profileAmount}`);
  check(half.aiDenoiseEnabled === true && near(half.aiDenoiseAmount, 50), `50: denoise at ${half.aiDenoiseAmount}`);
  check(
    isDeepStrictEqual({ ...half.zoneTint, amount: zoneTint.amount }, zoneTint) && near(half.zoneTint.amount, 0.75),
    `50: Zone Color Grading is ${JSON.stringify(half.zoneTint)}`,
  );
  check(
    isDeepStrictEqual({ ...half.blendPad, amount: blendPad.amount }, blendPad) && near(half.blendPad.amount, 0.4),
    `50: Orbit Blend Pad is ${JSON.stringify(half.blendPad)}`,
  );
  check(isDeepStrictEqual(half.pointColors, preset.pointColors), '50: Point Color is not the preset’s');
  check(!('masks' in half) && !('crop' in half), '50: keys the preset does not hold were set');
}

// A Zone look saved before `amount` existed counts as amount 1.
{
  const { amount: _amount, ...older } = zoneTint;
  const half = mixPresetAdjustments({ zoneTint: older }, 50, initial);
  check(near(half.zoneTint.amount, 0.5), `50: an older Zone look is at ${half.zoneTint.amount}`);
}

// A photo whose starting point already has the setting on mixes its amount normally.
{
  const withLut = { ...initial, lutPath: '/looks/other.cube', lutIntensity: 60 };
  const half = mixPresetAdjustments({ lutPath: '/looks/film.cube', lutIntensity: 80 }, 50, withLut);
  check(near(half.lutIntensity, 70), `50 over a LUT: intensity ${half.lutIntensity}`);
}

// 0: the preset's keys back at their starting values, nothing else touched.
{
  const none = mixPresetAdjustments(preset, 0, initial);
  check(none.exposure === 0 && none.lutPath === null && none.profile === null, '0: values not at their start');
  check(none.zoneTint === null && none.blendPad === null, '0: looks are not off');
  check(isDeepStrictEqual(none.pointColors, []), '0: Point Color is not empty');
  check(
    isDeepStrictEqual(Object.keys(none).sort(), Object.keys(preset).sort()),
    `0: sets ${Object.keys(none).join(', ')}`,
  );
}

if (failures.length > 0) {
  console.error(failures.join('\n'));
  process.exit(1);
}
console.log('Preset mix: 0, 50 and 100 give the expected adjustments.');
