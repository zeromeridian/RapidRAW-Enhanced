/**
 * The colour mixer's eight bands and how strongly each one acts on a sampled area. The
 * band ranges, falloff and saturation gates mirror `apply_hsl_panel` in `shader.wgsl` (and
 * `apply_monochrome_mix` for the B&W Mix), so the targeted pipette moves the bands the mixer
 * would apply to those pixels.
 */
export const HSL_MIXER_BANDS = [
  'reds',
  'oranges',
  'yellows',
  'greens',
  'aquas',
  'blues',
  'purples',
  'magentas',
] as const;

export type HslMixerBand = (typeof HSL_MIXER_BANDS)[number];
export type HslMixerProperty = 'hue' | 'saturation' | 'luminance';
/** What a pipette weighs the bands for: a colour mixer property, or the B&W Mix. */
export type HslPresenceMode = HslMixerProperty | 'monochrome';
/** Each present band's share of the sample, relative to the strongest band (1). */
export type HslPresence = Partial<Record<HslMixerBand, number>>;

const HSL_RANGES: Array<[number, number]> = [
  [358, 35],
  [25, 45],
  [60, 40],
  [115, 90],
  [180, 60],
  [225, 60],
  [280, 55],
  [330, 50],
];

/** `PALE_COLOUR_EXPONENTS` in `monochrome_mix.rs`, in `HSL_RANGES`' order. */
const MONOCHROME_MIX_PALE_EXPONENTS = [1.7, 1.8, 1.1, 1.0, 0.7, 1.3, 0.9, 1.5];
/** `MONOCHROME_MIX_SATURATION_GAMMA` in `monochrome_mix.wgsl`. */
const MONOCHROME_MIX_SATURATION_GAMMA = 2.2;

/** Bands weaker than this (relative to the strongest) are left alone. */
const MIN_PRESENCE = 0.03;

const smoothstep = (edge0: number, edge1: number, x: number) => {
  const t = Math.min(Math.max((x - edge0) / (edge1 - edge0), 0), 1);
  return t * t * (3 - 2 * t);
};

const bandInfluence = (hue: number, center: number, width: number) => {
  const dist = Math.min(Math.abs(hue - center), 360 - Math.abs(hue - center));
  const falloff = dist / (width * 0.5);
  return Math.exp(-1.5 * falloff * falloff);
};

/**
 * `monochrome_mix_gate`: the saturation read at gamma 2.2 (the probe's HSV saturation gives
 * min / max = 1 − saturation) raised to the hue's pale-colour exponent (the bands' exponents
 * weighed by their influence), faded out for greys and dark pixels.
 */
const monochromeGate = (saturation: number, value: number, raw: number[], total: number) => {
  const encoded = 1 - Math.pow(1 - saturation, 1 / MONOCHROME_MIX_SATURATION_GAMMA);
  const exponent = raw.reduce((sum, v, band) => sum + v * MONOCHROME_MIX_PALE_EXPONENTS[band], 0) / total;
  return Math.pow(encoded, exponent) * smoothstep(0.02, 0.08, encoded) * smoothstep(0, 0.1, saturation * value);
};

const presenceGate = (saturation: number, value: number, mode: HslPresenceMode, raw: number[], total: number) => {
  if (mode === 'monochrome') return monochromeGate(saturation, value, raw, total);
  return mode === 'luminance' ? smoothstep(0, 1, saturation) : smoothstep(0.05, 0.2, saturation);
};

const hslBandWeights = (hue: number, saturation: number, value: number, mode: HslPresenceMode): number[] => {
  const raw = HSL_RANGES.map(([center, width]) => bandInfluence(hue, center, width));
  const total = raw.reduce((sum, v) => sum + v, 0);
  const gate = presenceGate(saturation, value, mode, raw, total);
  return raw.map((v) => (v / total) * gate);
};

/** The bands present in an RGBA8 `hsl` probe (hue/360, saturation, value per pixel). */
export const sampleHslPresence = (probe: Uint8Array, mode: HslPresenceMode): HslPresence => {
  const totals = HSL_RANGES.map(() => 0);
  const count = probe.length / 4;
  for (let i = 0; i < probe.length; i += 4) {
    hslBandWeights((probe[i] / 255) * 360, probe[i + 1] / 255, probe[i + 2] / 255, mode).forEach((w, band) => {
      totals[band] += w;
    });
  }
  const max = Math.max(...totals);
  const presence: HslPresence = {};
  if (count === 0 || max / count < MIN_PRESENCE) return presence;
  HSL_MIXER_BANDS.forEach((band, i) => {
    if (totals[i] / max >= MIN_PRESENCE) presence[band] = totals[i] / max;
  });
  return presence;
};
