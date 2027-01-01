import { Crop } from 'react-image-crop';
import { v4 as uuidv4 } from 'uuid';
import { Mask, SubMask, SubMaskMode, ToolType } from '../components/panel/right/Masks';
import type { AdjustmentLayout, AppSettings } from '../components/ui/AppProperties';
import { HSL_MIXER_BANDS, type HslMixerBand } from './hslMixer';

export enum ActiveChannel {
  Blue = 'blue',
  Green = 'green',
  Luma = 'luma',
  Red = 'red',
}

export enum DisplayMode {
  Luma = 'luma',
  Rgb = 'rgb',
  Parade = 'parade',
  Vectorscope = 'vectorscope',
  Histogram = 'histogram',
}

export enum PasteMode {
  Merge = 'merge',
  Replace = 'replace',
}

export interface CopyPasteSettings {
  mode: PasteMode;
  includedAdjustments: Array<string>;
  knownAdjustments: Array<string>;
  autoSync: boolean;
}

export enum BasicAdjustment {
  Blacks = 'blacks',
  Brightness = 'brightness',
  Contrast = 'contrast',
  Exposure = 'exposure',
  Highlights = 'highlights',
  Shadows = 'shadows',
  Whites = 'whites',
}

export enum ColorAdjustment {
  ColorGrading = 'colorGrading',
  Hsl = 'hsl',
  Hue = 'hue',
  Luminance = 'luminance',
  Monochrome = 'monochrome',
  MonochromeMix = 'monochromeMix',
  PointColors = 'pointColors',
  Saturation = 'saturation',
  Temperature = 'temperature',
  Tint = 'tint',
  Vibrance = 'vibrance',
  WhiteBalanceVersion = 'whiteBalanceVersion',
  WhiteBalanceMode = 'whiteBalanceMode',
  WhiteBalanceTemperature = 'whiteBalanceTemperature',
  WhiteBalanceTint = 'whiteBalanceTint',
}

export enum ColorGrading {
  Balance = 'balance',
  Blending = 'blending',
  Global = 'global',
  Highlights = 'highlights',
  Midtones = 'midtones',
  Shadows = 'shadows',
}

export enum DetailsAdjustment {
  AiDenoiseAmount = 'aiDenoiseAmount',
  AiDenoiseDetail = 'aiDenoiseDetail',
  AiDenoiseEnabled = 'aiDenoiseEnabled',
  AiUpscaleDetail = 'aiUpscaleDetail',
  AiUpscaleEnabled = 'aiUpscaleEnabled',
  Clarity = 'clarity',
  Dehaze = 'dehaze',
  DehazeVersion = 'dehazeVersion',
  Structure = 'structure',
  Centré = 'centré',
  CentréX = 'centréX',
  CentréY = 'centréY',
  ColorNoiseReduction = 'colorNoiseReduction',
  LumaNoiseReduction = 'lumaNoiseReduction',
  Sharpness = 'sharpness',
  SharpnessThreshold = 'sharpnessThreshold',
  ChromaticAberrationRedCyan = 'chromaticAberrationRedCyan',
  ChromaticAberrationBlueYellow = 'chromaticAberrationBlueYellow',
}

export enum Effect {
  GaussianBlurAmount = 'gaussianBlurAmount',
  MotionBlurAmount = 'motionBlurAmount',
  MotionBlurAngle = 'motionBlurAngle',
  MotionBlurType = 'motionBlurType',
  MotionBlurLayer = 'motionBlurLayer',
  MotionBlurHighlights = 'motionBlurHighlights',
  MotionBlurDepthEnabled = 'motionBlurDepthEnabled',
  MotionBlurDepth = 'motionBlurDepth',
  MotionBlurDepthMap = 'motionBlurDepthMap',
  GrainAmount = 'grainAmount',
  GrainRoughness = 'grainRoughness',
  GrainSize = 'grainSize',
  LutData = 'lutData',
  LutIntensity = 'lutIntensity',
  LutName = 'lutName',
  LutPath = 'lutPath',
  LutSize = 'lutSize',
  VignetteAmount = 'vignetteAmount',
  VignetteCenterX = 'vignetteCenterX',
  VignetteCenterY = 'vignetteCenterY',
  VignetteFeather = 'vignetteFeather',
  VignetteMidpoint = 'vignetteMidpoint',
  VignetteRoundness = 'vignetteRoundness',
  LensBlurEnabled = 'lensBlurEnabled',
  LensBlurAmount = 'lensBlurAmount',
  lensBlurDiffusion = 'lensBlurDiffusion',
  LensBlurShape = 'lensBlurShape',
  LensBlurDepthMap = 'lensBlurDepthMap',
  LensBlurMinDepth = 'lensBlurMinDepth',
  LensBlurMaxDepth = 'lensBlurMaxDepth',
  LensBlurMinFade = 'lensBlurMinFade',
  LensBlurMaxFade = 'lensBlurMaxFade',
  RelightEnabled = 'relightEnabled',
  RelightNormalMap = 'relightNormalMap',
  RelightLights = 'relightLights',
  RelightRemoveLines = 'relightRemoveLines',
  RelightAmbient = 'relightAmbient',
  RelightSoftness = 'relightSoftness',
  RelightShine = 'relightShine',
  RelightShadows = 'relightShadows',
  RelightShadowSoftness = 'relightShadowSoftness',
  FogEnabled = 'fogEnabled',
  FogDepthMap = 'fogDepthMap',
  FogAmount = 'fogAmount',
  FogStart = 'fogStart',
  FogFeather = 'fogFeather',
  FogDensity = 'fogDensity',
  FogHeight = 'fogHeight',
  FogVariation = 'fogVariation',
  FogGlow = 'fogGlow',
  FogTemperature = 'fogTemperature',
  FogTint = 'fogTint',
}

export interface RelightLight {
  id: string;
  type: 'point' | 'spot' | 'directional';
  x: number;
  y: number;
  depth: number;
  intensity: number;
  radius: number;
  angle: number;
  elevation: number;
  cone: number;
  feather: number;
  temperature: number;
  tint: number;
  color: string;
}

/**
 * A Remove Brush stroke (Plan item 169), read by `relight.rs` as a Brush part's line: Remove paints
 * (`ToolType.Brush`), Restore erases. Its points are 0–1 of the unrotated photo and its `brushSize`
 * a share of the photo's long side, like the lights' places, so it fits every render size.
 */
export interface RelightRemoveLine {
  tool: ToolType.Brush | ToolType.Eraser;
  brushSize: number;
  feather: number;
  flow: number;
  density: number;
  points: Array<Coord>;
}

/** Strength of a newly added Relight light. */
export const DEFAULT_RELIGHT_INTENSITY = 40;

export const createRelightLight = (x: number, y: number): RelightLight => ({
  id: uuidv4(),
  type: 'point',
  x,
  y,
  depth: 0,
  intensity: DEFAULT_RELIGHT_INTENSITY,
  radius: 30,
  angle: 135,
  elevation: 60,
  cone: 40,
  feather: 50,
  temperature: 0,
  tint: 0,
  color: '#ffffff',
});

export const getRelightLightColor = (light: RelightLight): string => {
  const hex = parseInt((light.color || '#ffffff').slice(1), 16);
  const t = light.temperature / 100;
  const m = light.tint / 100;
  const rgb = [
    (((hex >> 16) & 255) / 255) * (1 + 0.45 * t + 0.15 * m),
    (((hex >> 8) & 255) / 255) * (1 - 0.35 * m),
    ((hex & 255) / 255) * (1 - 0.45 * t + 0.15 * m),
  ].map((c) => Math.max(0, c));
  const peak = Math.max(...rgb, 1e-3);
  return `rgb(${rgb.map((c) => Math.round((c / peak) * 255)).join(', ')})`;
};

/** Built-in halation colour (degrees); mirrors `DEFAULT_HALATION_HUE` in `image_processing.rs`. */
export const DEFAULT_HALATION_HUE = 10;
/** Glow colour hue (degrees) before one is chosen; mirrors `DEFAULT_GLOW_HUE` in `image_processing.rs`. */
export const DEFAULT_GLOW_HUE = 35;

export enum CreativeAdjustment {
  GlowAmount = 'glowAmount',
  GlowHue = 'glowHue',
  GlowSaturation = 'glowSaturation',
  HalationAmount = 'halationAmount',
  HalationHue = 'halationHue',
  FlareAmount = 'flareAmount',
}

export enum TransformAdjustment {
  TransformAutoMode = 'transformAutoMode',
  TransformAutoStrength = 'transformAutoStrength',
  TransformDistortion = 'transformDistortion',
  TransformVertical = 'transformVertical',
  TransformHorizontal = 'transformHorizontal',
  TransformRotate = 'transformRotate',
  TransformAspect = 'transformAspect',
  TransformScale = 'transformScale',
  TransformXOffset = 'transformXOffset',
  TransformYOffset = 'transformYOffset',
  TransformConstrainCrop = 'transformConstrainCrop',
}

/** The lens correction new edits use (`Adjustments.lensCorrectionVersion`). */
export const LENS_CORRECTION_VERSION = 2;

/** The Dehaze new edits use (`Adjustments.dehazeVersion`). */
export const DEHAZE_VERSION = 2;

export enum LensAdjustment {
  LensCorrectionMode = 'lensCorrectionMode',
  LensCorrectionVersion = 'lensCorrectionVersion',
  LensMaker = 'lensMaker',
  LensModel = 'lensModel',
  LensDistortionAmount = 'lensDistortionAmount',
  LensVignetteAmount = 'lensVignetteAmount',
  LensTcaAmount = 'lensTcaAmount',
  LensDistortionParams = 'lensDistortionParams',
  LensDistortionEnabled = 'lensDistortionEnabled',
  LensTcaEnabled = 'lensTcaEnabled',
  LensVignetteEnabled = 'lensVignetteEnabled',
}

export enum ProfileAdjustment {
  Profile = 'profile',
  ProfileAmount = 'profileAmount',
}

/** A custom profile as an edit embeds it and its file stores it (`custom_profile::ProfileData`). */
export interface CustomProfile {
  version: number;
  id: string;
  name: string;
  group: string;
  /** Choosing the profile turns Black & White on (off for a colour profile), as in Adobe Camera Raw. */
  monochrome: boolean;
  size: number;
  shaper: { stopsBelow: number; stopsAbove: number };
  table: string;
  curves?: Curves;
  zoneTint?: ZoneTint;
  /** How often Update Profile has baked it again; photos keep the revision they were given. */
  revision?: number;
  /** The settings it was baked from; only the profile's file has it, never an edit. */
  recipe?: Partial<Adjustments>;
}

/** A profile file's extension (`custom_profile::FILE_EXTENSION`). */
export const PROFILE_FILE_EXTENSION = 'tirprofile';

/** A profile in the profile folder, without its table (`custom_profile::ProfileEntry`). */
export interface CustomProfileEntry {
  path: string;
  id: string;
  name: string;
  group: string;
  monochrome: boolean;
  /** It keeps its recipe, so Edit Profile can reopen it (profiles from `1.112.x` cannot). */
  canEdit: boolean;
}

export interface ProfileBakeGroup {
  id: string;
  label: string;
  keys: string[];
  /** Baked per pixel from a slider that reads the pixel's surround or the photo's levels: close, not identical. */
  isApproximate?: boolean;
  /** Shown only while the photo has a profile (the current one, baked in at its Amount). */
  needsProfile?: boolean;
}

/**
 * What Create Profile can bake into a profile, as in Adobe Camera Raw
 * (`custom_profile::BAKEABLE_KEYS`): every per-pixel stage from Exposure to the tone mapper,
 * the current profile, and the tone curve and Zone Editor, which the profile carries.
 * White Balance is off by default.
 */
export const PROFILE_BAKE_GROUPS: Array<ProfileBakeGroup> = [
  {
    id: 'profile',
    label: 'modals.createProfile.currentProfile',
    keys: [ProfileAdjustment.Profile, ProfileAdjustment.ProfileAmount],
    needsProfile: true,
  },
  { id: 'exposure', label: 'adjustments.basic.exposure', keys: [BasicAdjustment.Exposure] },
  { id: 'whiteBalance', label: 'adjustments.color.whiteBalance', keys: ['temperature', 'tint'] },
  { id: 'brightness', label: 'adjustments.basic.brightness', keys: [BasicAdjustment.Brightness] },
  { id: 'contrast', label: 'adjustments.basic.contrast', keys: [BasicAdjustment.Contrast], isApproximate: true },
  {
    id: 'highlights',
    label: 'adjustments.basic.highlights',
    keys: [BasicAdjustment.Highlights],
    isApproximate: true,
  },
  { id: 'shadows', label: 'adjustments.basic.shadows', keys: [BasicAdjustment.Shadows], isApproximate: true },
  { id: 'whites', label: 'adjustments.basic.whites', keys: [BasicAdjustment.Whites], isApproximate: true },
  { id: 'blacks', label: 'adjustments.basic.blacks', keys: [BasicAdjustment.Blacks], isApproximate: true },
  {
    id: 'curves',
    label: 'modals.copyPaste.groups.curves',
    keys: ['curves', 'pointCurves', 'parametricCurve', 'curveMode'],
  },
  { id: 'presence', label: 'modals.copyPaste.groups.presence', keys: ['saturation', 'vibrance'] },
  { id: 'hue', label: 'modals.copyPaste.groups.hueShift', keys: ['hue'] },
  { id: 'colorMixer', label: 'modals.copyPaste.groups.colorMixer', keys: ['hsl'] },
  { id: 'monochromeMix', label: 'modals.copyPaste.groups.monochromeMix', keys: ['monochromeMix'] },
  { id: 'pointColor', label: 'modals.copyPaste.groups.pointColor', keys: ['pointColors'] },
  { id: 'colorCalibration', label: 'modals.copyPaste.groups.colorCalibration', keys: ['colorCalibration'] },
  { id: 'colorGrading', label: 'modals.copyPaste.groups.colorGrading', keys: ['colorGrading'] },
  { id: 'zoneTint', label: 'editor.adjustments.sections.zoneTint', keys: ['zoneTint'] },
];

/** Every key a profile or a saved LUT can bake (`custom_profile::BAKEABLE_KEYS`). */
export const PROFILE_BAKEABLE_KEYS: ReadonlySet<string> = new Set(PROFILE_BAKE_GROUPS.flatMap((bake) => bake.keys));

/** The bake groups that carry `key`, a key Create Profile left in the photo (`kept_keys`). */
export const getProfileBakeGroupOfKey = (key: string): ProfileBakeGroup | undefined =>
  PROFILE_BAKE_GROUPS.find((bake) => bake.keys.includes(key));

export interface ColorCalibration {
  shadowsTint: number;
  redHue: number;
  redSaturation: number;
  greenHue: number;
  greenSaturation: number;
  blueHue: number;
  blueSaturation: number;
}

export interface ParametricCurveSettings {
  darks: number;
  shadows: number;
  highlights: number;
  lights: number;
  whiteLevel: number;
  blackLevel: number;
  split1: number;
  split2: number;
  split3: number;
}

export interface ParametricCurve {
  [index: string]: ParametricCurveSettings;
  blue: ParametricCurveSettings;
  green: ParametricCurveSettings;
  luma: ParametricCurveSettings;
  red: ParametricCurveSettings;
}

/**
 * What the preview shows while a slider is dragged with Alt/Option held, like Lightroom Classic
 * (`image_processing::SliderPreview`): clipped highlights on black, crushed shadows on white,
 * the photo in grey, or where sharpening passes its Threshold.
 */
export type SliderPreview = 'highlightClipping' | 'shadowClipping' | 'grey' | 'sharpeningMap';

export interface Adjustments {
  [index: string]: any;
  aiDenoiseAmount: number;
  aiDenoiseDetail: number;
  aiDenoiseEnabled: boolean;
  aiPatches: Array<AiPatch>;
  aiUpscaleDetail: number;
  aiUpscaleEnabled: boolean;
  aspectRatio: number | null;
  blacks: number;
  blendPad: BlendPad | null;
  brightness: number;
  centré: number;
  /** Centré's centre in the cropped frame, 0–1 (middle 0.5); upstream's keys. */
  centréX: number;
  centréY: number;
  clarity: number;
  chromaticAberrationBlueYellow: number;
  chromaticAberrationRedCyan: number;
  colorCalibration: ColorCalibration;
  colorGrading: ColorGradingProps;
  colorNoiseReduction: number;
  contrast: number;
  curves: Curves;
  pointCurves?: Curves;
  parametricCurve?: ParametricCurve;
  curveMode?: 'point' | 'parametric';
  crop: Crop | null;
  dehaze: number;
  /**
   * 1: upstream's Dehaze, also for every edit saved without this key; 2: the Lightroom-like
   * Dehaze (`dehaze::DehazeVersion`). New edits, and edits without Dehaze, use 2.
   */
  dehazeVersion: number;
  exposure: number;
  flipHorizontal: boolean;
  flipVertical: boolean;
  flareAmount: number;
  fogAmount: number;
  fogDensity: number;
  fogDepthMap: string | null;
  fogEnabled: boolean;
  fogFeather: number;
  fogGlow: number;
  fogHeight: number;
  fogStart: number;
  fogTemperature: number;
  fogTint: number;
  fogVariation: number;
  gaussianBlurAmount: number;
  glowAmount: number;
  glowHue: number;
  glowSaturation: number;
  grainAmount: number;
  grainRoughness: number;
  grainSize: number;
  guidedPerspective: GuidedPerspective;
  halationAmount: number;
  halationHue: number;
  highlights: number;
  hsl: Hsl;
  hue: number;
  pointColors: PointColor[];
  lensBlurAmount: number;
  lensBlurDiffusion: number;
  lensBlurShape: 'circle' | 'hexagon' | 'octagon' | 'ring';
  lensBlurDepthMap: string | null;
  lensBlurEnabled: boolean;
  lensBlurMaxDepth: number;
  lensBlurMaxFade: number;
  lensBlurMinDepth: number;
  lensBlurMinFade: number;
  lensCorrectionMode: 'auto' | 'manual';
  /**
   * 1: the stored `lensDistortionParams` and the lens maths before the rework, also for every
   * edit saved without this key; 2: the photo's Lensfun profile, looked up at each render
   * (`lens_correction::LensCorrectionVersion`). New edits start at 2.
   */
  lensCorrectionVersion: number;
  lensDistortionAmount: number;
  lensVignetteAmount: number;
  lensTcaAmount: number;
  lensDistortionEnabled: boolean;
  lensTcaEnabled: boolean;
  lensVignetteEnabled: boolean;
  lensDistortionParams: {
    k1: number;
    k2: number;
    k3: number;
    model: number;
    tca_vr: number;
    tca_vb: number;
    vig_k1: number;
    vig_k2: number;
    vig_k3: number;
  } | null;
  lensMaker: string | null;
  lensModel: string | null;
  lumaNoiseReduction: number;
  lutData?: string | null;
  lutIntensity?: number;
  lutName?: string | null;
  lutPath?: string | null;
  lutSize?: number;
  /** The custom profile the look starts from, its table embedded (`custom_profile.rs`). */
  profile?: CustomProfile | null;
  /** The custom profile's Amount, 0–200. */
  profileAmount?: number;
  masks: Array<MaskContainer>;
  monochrome: boolean;
  monochromeMix: MonochromeMix;
  motionBlurAmount: number;
  motionBlurAngle: number;
  motionBlurType?: MotionBlurType;
  motionBlurLayer?: MotionBlurLayer;
  motionBlurHighlights?: number;
  motionBlurDepthEnabled?: boolean;
  motionBlurDepth?: number;
  /** Local AI depth map for Motion Blur depth, shared by the photo and its masks. */
  motionBlurDepthMap?: string | null;
  orientationSteps: number;
  relightAmbient: number;
  relightEnabled: boolean;
  relightLights: Array<RelightLight>;
  relightNormalMap: string | null;
  relightRemoveLines: Array<RelightRemoveLine>;
  relightShadowSoftness: number;
  relightShadows: boolean;
  relightShine: number;
  relightSoftness: number;
  rotation: number;
  saturation: number;
  sectionVisibility: SectionVisibility;
  shadows: number;
  sharpness: number;
  sharpnessThreshold: number;
  showClipping: boolean;
  structure: number;
  temperature: number;
  tint: number;
  /**
   * 1: the relative `temperature`/`tint`, also for every edit saved without this key; 2: a
   * RAW's white in Kelvin, the next three keys, which replace the relative sliders
   * (`white_balance::WhiteBalanceVersion`). Non-RAWs keep the relative sliders in both.
   */
  whiteBalanceVersion?: number;
  /** The white balance dropdown's choice (`WhiteBalanceMode`); missing means As Shot. */
  whiteBalanceMode?: string;
  /** The white in Kelvin and Lightroom's Tint, as the mode resolved them. */
  whiteBalanceTemperature?: number;
  whiteBalanceTint?: number;
  toneMapper: ToneMapper;
  transformAutoMode: 'auto' | 'level' | 'vertical' | 'guided' | null;
  transformAutoStrength: number;
  transformDistortion: number;
  transformVertical: number;
  transformHorizontal: number;
  transformRotate: number;
  transformAspect: number;
  transformScale: number;
  transformXOffset: number;
  transformYOffset: number;
  transformConstrainCrop: boolean;
  vibrance: number;
  vignetteAmount: number;
  /** The vignette's centre in the cropped frame, 0–1 (middle 0.5); upstream's keys. */
  vignetteCenterX: number;
  vignetteCenterY: number;
  vignetteFeather: number;
  vignetteMidpoint: number;
  vignetteRoundness: number;
  whites: number;
  zoneTint: ZoneTint | null;
}

export type GuideOrientation = 'vertical' | 'horizontal';

export type ToneMapper = 'agx' | 'basic' | 'natural';

/**
 * A Guided Perspective line in normalized coordinates of the unoriented,
 * lens-corrected source image (before the geometry warp).
 */
export interface GuideLine {
  id: string;
  type: GuideOrientation;
  p1: Coord;
  p2: Coord;
}

export interface GuidedPerspective {
  enabled: boolean;
  lines: GuideLine[];
  autoCrop: boolean;
}

/** At most this many guides of each orientation. */
export const MAX_GUIDES_PER_ORIENTATION = 2;

export interface AiPatch {
  id: string;
  isLoading: boolean;
  /** Only in a live preview: a Clone or Heal edit being painted, its source being moved, or its repair not saved yet. */
  isPainting?: boolean;
  invert: boolean;
  name: string;
  patchData: any | null;
  prompt: string;
  subMasks: Array<SubMask>;
  visible: boolean;
}

interface ColorGradingProps {
  [index: string]: number | HueSatLum;
  balance: number;
  blending: number;
  global: HueSatLum;
  highlights: HueSatLum;
  midtones: HueSatLum;
  shadows: HueSatLum;
}

export interface Coord {
  x: number;
  y: number;
}

export interface Curves {
  [index: string]: Array<Coord>;
  blue: Array<Coord>;
  green: Array<Coord>;
  luma: Array<Coord>;
  red: Array<Coord>;
}

export interface HueSatLum {
  hue: number;
  saturation: number;
  luminance: number;
}

/**
 * A Point Color range around the picked value: offsets from it (hue in degrees, saturation
 * and luminance in percent) and the fades beyond them, as in `image_processing::PointColorRange`.
 */
export interface PointColorRange {
  min: number;
  max: number;
  minFade: number;
  maxFade: number;
}

/**
 * A Point Color, as in Lightroom Classic: the picked colour (perceptual hue in degrees,
 * saturation and luminance in percent), its shifts (−100–100, the colour mixer's scales),
 * Variance (0–100, 50 keeps the ranges as set) and the ranges it selects.
 */
export interface PointColor {
  id: string;
  hue: number;
  saturation: number;
  luminance: number;
  hueShift: number;
  saturationShift: number;
  luminanceShift: number;
  variance: number;
  hueRange: PointColorRange;
  saturationRange: PointColorRange;
  luminanceRange: PointColorRange;
}

/** Point Colors per photo; mirrors `image_processing::MAX_POINT_COLORS`. */
export const MAX_POINT_COLORS = 8;

/** The ranges a new Point Color starts with, also what each range bar resets to. */
export const POINT_COLOR_RANGE_DEFAULTS = {
  hueRange: { min: -10, max: 10, minFade: 15, maxFade: 15 },
  saturationRange: { min: -15, max: 15, minFade: 20, maxFade: 20 },
  luminanceRange: { min: -20, max: 20, minFade: 25, maxFade: 25 },
} as const satisfies Record<string, PointColorRange>;

export const DEFAULT_POINT_COLOR_VARIANCE = 50;

/** A Point Color on a picked colour, with no shift yet. */
export const createPointColor = (hue: number, saturation: number, luminance: number): PointColor => ({
  id: uuidv4(),
  hue,
  saturation,
  luminance,
  hueShift: 0,
  saturationShift: 0,
  luminanceShift: 0,
  variance: DEFAULT_POINT_COLOR_VARIANCE,
  ...POINT_COLOR_RANGE_DEFAULTS,
});

/** How an anchor's offset grows along its axis, the same on both sides of the centre. */
export type BlendPadCurve = 'linear' | 'soft' | 'easeIn';

/** How the puck's position becomes each tool's share (`blend_pad::Mode`). */
export type BlendPadMode = 'axis' | 'normalized' | 'polar';

/** The pad's outline (`blend_pad::Shape`); every shape fits the unit circle. */
export type BlendPadShape = 'circle' | 'triangle' | 'square' | 'rectangle' | 'pentagon' | 'hexagon';

/** An Orbit Blend Pad anchor: one slider and the offset it reaches at the anchor. */
export interface BlendPadAnchor {
  id: string;
  /** The adjustment key it drives, one of `blend_pad::PARAMETERS`. */
  param: string;
  /** Perimeter position, 0–1 from the right, anticlockwise (top = 0.25). */
  t: number;
  /** The offset at the anchor; the opposite edge gives its reverse. */
  target: number;
  curve: BlendPadCurve;
  muted: boolean;
  /**
   * Whether the opposite side gives the target's reverse (default, also when absent); off,
   * the tool fades to 0 at the centre and gives nothing beyond it.
   */
  reverse?: boolean;
  /**
   * The last value at the dot for each tool this anchor had, so switching back restores it
   * (Exposure → Contrast → Exposure). Only the panel reads it; the renderer ignores it.
   */
  targets?: Record<string, number>;
}

/**
 * The Orbit Blend Pad, resolved by `blend_pad.rs`: the puck's position adds an offset from every
 * anchor to its slider. Normalised space centred on (0, 0), y up; the centre adds nothing.
 */
export interface BlendPad {
  /** `blend_pad::BLEND_PAD_VERSION`. */
  version: 1;
  enabled: boolean;
  shape: BlendPadShape;
  /** Axis when absent (pads saved before modes existed). */
  mode?: BlendPadMode;
  /** Master strength, 0–1. */
  amount: number;
  puck: Coord;
  anchors: BlendPadAnchor[];
  /** The pad preset it was loaded from or saved as, so the pad panel shows its name; the renderer ignores it. */
  presetId?: string;
}

/** Zones 0 to X; mirrors `zone_tint::ZONE_COUNT`. */
export const ZONE_TINT_ZONE_COUNT = 11;

/** Zone Tint defaults and ranges; mirror the constants in `zone_tint.rs`. */
export const ZONE_TINT_SOFTNESS = { default: 0.04, min: 0.02, max: 0.08 } as const;
export const ZONE_TINT_PROTECT = { default: 0.08, min: 0, max: 0.2 } as const;
/** `zone_tint::MAX_MASK_SMOOTHING`: how far the zones' colour weights are smoothed, 0 off. */
export const ZONE_TINT_MASK_SMOOTHING = { default: 0, min: 0, max: 4 } as const;
/** `zone_tint::MAX_AMOUNT`: the overall Amount scales every zone's strength, up to double. */
export const ZONE_TINT_AMOUNT = { default: 1, min: 0, max: 2 } as const;
/**
 * `zone_tint::MAX_CENTER_OFFSET`: Advanced mode moves a zone's centre by up to half a zone in
 * OKLab L; its own width shares `ZONE_TINT_SOFTNESS`'s range.
 */
export const ZONE_TINT_CENTER_OFFSET = { default: 0, min: -0.05, max: 0.05 } as const;

/**
 * One Zone System zone's colour: the colour wheel's hue (degrees) and strength (0–100, 0
 * neutral), and its luminance (−100 to 100, absent in older edits: 0), which moves its tones
 * by up to half a zone.
 */
export interface ZoneTintZone {
  hue: number;
  strength: number;
  luminance?: number;
  /**
   * Advanced mode: the centre's offset in OKLab L and the zone's own width (σ); absent, the
   * standard place and the block's softness (`ZoneShape` in `utils/zoneTint.ts`).
   */
  centerOffset?: number;
  width?: number | null;
}

/**
 * One grade of Zone Color Grading: the zones a selection coloured, each with its settings (equal
 * for a plain grade, changing across a Fill between). `null` marks a zone outside the grade.
 */
export interface ZoneTintGrade {
  id: string;
  zones: Array<ZoneTintZone | null>;
  /** False while the grade is hidden (left out of the rendered sum); absent means shown. */
  visible?: boolean;
}

/**
 * Zone Tint, rendered by `zone_tint.rs` on colour and Black & White photos: a colour per zone 0–X of
 * OKLab lightness, added without changing any tone. Absent (`null`) means off.
 */
export interface ZoneTint {
  /** `zone_tint::VERSION`. */
  version: 1;
  enabled: boolean;
  /**
   * What Rust renders: the sum of `grades` (`withZoneTintGrades` in `utils/zoneTint.ts`), so older
   * builds render the same. Advanced mode's `centerOffset` and `width` live only here.
   */
  zones: ZoneTintZone[];
  /** The editable grades, which overlap and add up; absent in older edits (see `zoneTintGrades`). */
  grades?: ZoneTintGrade[];
  /** Zone softness, σ in OKLab L. */
  softness: number;
  /** How far from black and white the colour fades out, in OKLab L. */
  protect: number;
  /** Multiplies every zone's strength when rendered; absent in older edits, which means 1. */
  amount?: number;
  /** Mask smoothing, 0–4: grain no longer picks the zones; absent in older edits, which means 0. */
  maskSmoothing?: number;
  /** The Zone Color Grading preset this look was loaded from or saved as (the bar's selection). */
  presetId?: string;
}

export const createZoneTintGrade = (zones: Array<ZoneTintZone | null>, id: string = uuidv4()): ZoneTintGrade => ({
  id,
  zones,
});

export const createZoneTint = (): ZoneTint => ({
  version: 1,
  enabled: true,
  zones: Array.from({ length: ZONE_TINT_ZONE_COUNT }, () => ({ hue: 0, strength: 0 })),
  grades: [],
  softness: ZONE_TINT_SOFTNESS.default,
  protect: ZONE_TINT_PROTECT.default,
  amount: ZONE_TINT_AMOUNT.default,
});

/**
 * B&W Mix: how light each colour turns while the photo is in Black & White, −100 to 100 per
 * band (`apply_monochrome_mix`). An edit without it loads as all 0, which changes nothing.
 */
export type MonochromeMix = Record<HslMixerBand, number>;

const NEUTRAL_MONOCHROME_MIX = Object.fromEntries(HSL_MIXER_BANDS.map((band) => [band, 0])) as MonochromeMix;

interface Hsl {
  [index: string]: HueSatLum;
  aquas: HueSatLum;
  blues: HueSatLum;
  greens: HueSatLum;
  magentas: HueSatLum;
  oranges: HueSatLum;
  purples: HueSatLum;
  reds: HueSatLum;
  yellows: HueSatLum;
}

export interface MaskAdjustments {
  [index: string]: any;
  blacks: number;
  brightness: number;
  clarity: number;
  colorCalibration: ColorCalibration;
  colorGrading: ColorGradingProps;
  colorNoiseReduction: number;
  contrast: number;
  curves: Curves;
  pointCurves?: Curves;
  parametricCurve?: ParametricCurve;
  curveMode?: 'point' | 'parametric';
  dehaze: number;
  exposure: number;
  flareAmount: number;
  gaussianBlurAmount: number;
  glowAmount: number;
  /** The mask's own glow and halation colour; when a key is missing the photo's is used. */
  glowHue?: number;
  glowSaturation?: number;
  grainAmount: number;
  grainRoughness: number;
  grainSize: number;
  halationAmount: number;
  halationHue?: number;
  highlights: number;
  hsl: Hsl;
  hue: number;
  id?: string;
  lumaNoiseReduction: number;
  monochrome: boolean;
  motionBlurAmount: number;
  motionBlurAngle: number;
  motionBlurType?: MotionBlurType;
  motionBlurLayer?: MotionBlurLayer;
  motionBlurHighlights?: number;
  motionBlurDepthEnabled?: boolean;
  motionBlurDepth?: number;
  saturation: number;
  sectionVisibility: SectionVisibility;
  shadows: number;
  sharpness: number;
  sharpnessThreshold: number;
  structure: number;
  temperature: number;
  tint: number;
  vibrance: number;
  vignetteAmount: number;
  vignetteFeather: number;
  vignetteMidpoint: number;
  vignetteRoundness: number;
  whites: number;
}

export interface MaskContainer {
  adjustments: MaskAdjustments;
  blendMode: MaskBlendMode;
  id?: any;
  /**
   * The Lightroom mask (`crs:CorrectionSyncID`) this one was imported from, so importing again
   * replaces it (`LIGHTROOM_ID_KEY` in `lightroom_masks.rs`); a copy of the mask drops it.
   */
  lightroomId?: string;
  invert: boolean;
  name: string;
  opacity: number;
  subMasks: Array<SubMask>;
  visible: boolean;
}

export enum MaskBlendMode {
  Normal = 'normal',
  Darken = 'darken',
  Multiply = 'multiply',
  ColorBurn = 'colorBurn',
  LinearBurn = 'linearBurn',
  Lighten = 'lighten',
  Screen = 'screen',
  ColorDodge = 'colorDodge',
  LinearDodge = 'linearDodge',
  Overlay = 'overlay',
  SoftLight = 'softLight',
  HardLight = 'hardLight',
  VividLight = 'vividLight',
  LinearLight = 'linearLight',
  PinLight = 'pinLight',
  HardMix = 'hardMix',
  Hue = 'hue',
  Saturation = 'saturation',
  Color = 'color',
  Luminosity = 'luminosity',
}

export interface Sections {
  [index: string]: Array<string>;
  light: Array<string>;
  curves: Array<string>;
  color: Array<string>;
  look: Array<string>;
  lightAtmosphere: Array<string>;
  blur: Array<string>;
  detail: Array<string>;
  finish: Array<string>;
}

/**
 * The eyes of the edit: one per tool group (the `ADJUSTMENT_SECTION_TOOLS` ids, `tone` and
 * `curves`), absent meaning shown, plus Zone Color Grading's panel eye. Edits from before
 * `1.66.0` hold the old section eyes instead (`LEGACY_VISIBILITY_GROUPS`); read them with
 * `isGroupVisible`.
 */
export interface SectionVisibility {
  [group: string]: boolean | undefined;
  /** Zone Color Grading's own panel, not an Adjustments section; Rust checks it as `is_visible("zoneTint")`. */
  zoneTint: boolean;
}

const INITIAL_COLOR_GRADING: ColorGradingProps = {
  balance: 0,
  blending: 50,
  global: { hue: 0, saturation: 0, luminance: 0 },
  highlights: { hue: 0, saturation: 0, luminance: 0 },
  midtones: { hue: 0, saturation: 0, luminance: 0 },
  shadows: { hue: 0, saturation: 0, luminance: 0 },
};

const INITIAL_COLOR_CALIBRATION: ColorCalibration = {
  shadowsTint: 0,
  redHue: 0,
  redSaturation: 0,
  greenHue: 0,
  greenSaturation: 0,
  blueHue: 0,
  blueSaturation: 0,
};

export const DEFAULT_PARAMETRIC_CURVE_SETTINGS: ParametricCurveSettings = {
  darks: 0,
  shadows: 0,
  highlights: 0,
  lights: 0,
  whiteLevel: 0,
  blackLevel: 0,
  split1: 25,
  split2: 50,
  split3: 75,
};

export const getDefaultParametricCurve = (): ParametricCurve => ({
  luma: { ...DEFAULT_PARAMETRIC_CURVE_SETTINGS },
  red: { ...DEFAULT_PARAMETRIC_CURVE_SETTINGS },
  green: { ...DEFAULT_PARAMETRIC_CURVE_SETTINGS },
  blue: { ...DEFAULT_PARAMETRIC_CURVE_SETTINGS },
});

export const getDefaultCurves = (): Curves => ({
  blue: [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ],
  green: [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ],
  luma: [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ],
  red: [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ],
});

export const DEFAULT_PARAMETRIC_CURVE = getDefaultParametricCurve();

export const INITIAL_MASK_ADJUSTMENTS: MaskAdjustments = {
  blacks: 0,
  brightness: 0,
  clarity: 0,
  colorCalibration: { ...INITIAL_COLOR_CALIBRATION },
  colorGrading: { ...INITIAL_COLOR_GRADING },
  colorNoiseReduction: 0,
  contrast: 0,
  curves: getDefaultCurves(),
  pointCurves: getDefaultCurves(),
  parametricCurve: getDefaultParametricCurve(),
  curveMode: 'point',
  dehaze: 0,
  exposure: 0,
  flareAmount: 0,
  gaussianBlurAmount: 0,
  glowAmount: 0,
  grainAmount: 0,
  grainRoughness: 50,
  grainSize: 25,
  halationAmount: 0,
  highlights: 0,
  hsl: {
    aquas: { hue: 0, saturation: 0, luminance: 0 },
    blues: { hue: 0, saturation: 0, luminance: 0 },
    greens: { hue: 0, saturation: 0, luminance: 0 },
    magentas: { hue: 0, saturation: 0, luminance: 0 },
    oranges: { hue: 0, saturation: 0, luminance: 0 },
    purples: { hue: 0, saturation: 0, luminance: 0 },
    reds: { hue: 0, saturation: 0, luminance: 0 },
    yellows: { hue: 0, saturation: 0, luminance: 0 },
  },
  hue: 0,
  lumaNoiseReduction: 0,
  monochrome: false,
  motionBlurAmount: 0,
  motionBlurAngle: 0,
  saturation: 0,
  sectionVisibility: { zoneTint: true },
  shadows: 0,
  sharpness: 0,
  sharpnessThreshold: 15,
  structure: 0,
  temperature: 0,
  tint: 0,
  vibrance: 0,
  vignetteAmount: 0,
  vignetteFeather: 50,
  vignetteMidpoint: 50,
  vignetteRoundness: 0,
  whites: 0,
};

export const INITIAL_MASK_CONTAINER: MaskContainer = {
  adjustments: INITIAL_MASK_ADJUSTMENTS,
  blendMode: MaskBlendMode.Normal,
  invert: false,
  name: 'New Mask',
  opacity: 100,
  subMasks: [],
  visible: true,
};

export const INITIAL_ADJUSTMENTS: Adjustments = {
  aiDenoiseAmount: 100,
  aiDenoiseDetail: 0,
  aiDenoiseEnabled: false,
  aiPatches: [],
  aiUpscaleDetail: 30,
  aiUpscaleEnabled: false,
  aspectRatio: null,
  blacks: 0,
  blendPad: null,
  brightness: 0,
  centré: 0,
  centréX: 0.5,
  centréY: 0.5,
  clarity: 0,
  chromaticAberrationBlueYellow: 0,
  chromaticAberrationRedCyan: 0,
  colorCalibration: { ...INITIAL_COLOR_CALIBRATION },
  colorGrading: { ...INITIAL_COLOR_GRADING },
  colorNoiseReduction: 0,
  contrast: 0,
  crop: null,
  curves: getDefaultCurves(),
  pointCurves: getDefaultCurves(),
  parametricCurve: getDefaultParametricCurve(),
  curveMode: 'point',
  dehaze: 0,
  dehazeVersion: DEHAZE_VERSION,
  exposure: 0,
  flipHorizontal: false,
  flipVertical: false,
  flareAmount: 0,
  fogAmount: 50,
  fogDensity: 50,
  fogDepthMap: null,
  fogEnabled: false,
  fogFeather: 0,
  fogGlow: 25,
  fogHeight: 0,
  fogStart: 0,
  fogTemperature: 0,
  fogTint: 0,
  fogVariation: 25,
  gaussianBlurAmount: 0,
  glowAmount: 0,
  glowHue: DEFAULT_GLOW_HUE,
  glowSaturation: 0,
  grainAmount: 0,
  grainRoughness: 50,
  grainSize: 25,
  guidedPerspective: { enabled: false, lines: [], autoCrop: true },
  halationAmount: 0,
  halationHue: DEFAULT_HALATION_HUE,
  highlights: 0,
  hsl: {
    aquas: { hue: 0, saturation: 0, luminance: 0 },
    blues: { hue: 0, saturation: 0, luminance: 0 },
    greens: { hue: 0, saturation: 0, luminance: 0 },
    magentas: { hue: 0, saturation: 0, luminance: 0 },
    oranges: { hue: 0, saturation: 0, luminance: 0 },
    purples: { hue: 0, saturation: 0, luminance: 0 },
    reds: { hue: 0, saturation: 0, luminance: 0 },
    yellows: { hue: 0, saturation: 0, luminance: 0 },
  },
  pointColors: [],
  hue: 0,
  lensBlurAmount: 40,
  lensBlurDiffusion: 0,
  lensBlurShape: 'circle',
  lensBlurDepthMap: null,
  lensBlurEnabled: false,
  lensBlurMaxDepth: 100,
  lensBlurMaxFade: 20,
  lensBlurMinDepth: 20,
  lensBlurMinFade: 20,
  lensCorrectionMode: 'manual',
  lensCorrectionVersion: LENS_CORRECTION_VERSION,
  lensDistortionAmount: 100,
  lensVignetteAmount: 100,
  lensTcaAmount: 100,
  lensDistortionEnabled: true,
  lensTcaEnabled: true,
  lensVignetteEnabled: true,
  lensDistortionParams: null,
  lensMaker: null,
  lensModel: null,
  lumaNoiseReduction: 0,
  lutData: null,
  lutIntensity: 100,
  lutName: null,
  lutPath: null,
  lutSize: 0,
  profile: null,
  profileAmount: 100,
  masks: [],
  monochrome: false,
  monochromeMix: NEUTRAL_MONOCHROME_MIX,
  motionBlurAmount: 0,
  motionBlurAngle: 0,
  orientationSteps: 0,
  // New edits start darker so the lights stand out; older edits keep their stored value.
  relightAmbient: -50,
  relightEnabled: false,
  relightLights: [],
  relightNormalMap: null,
  relightRemoveLines: [],
  relightShadowSoftness: 15,
  relightShadows: false,
  relightShine: 0,
  relightSoftness: 25,
  rotation: 0,
  saturation: 0,
  sectionVisibility: { zoneTint: true },
  shadows: 0,
  sharpness: 0,
  sharpnessThreshold: 15,
  showClipping: false,
  structure: 0,
  temperature: 0,
  tint: 0,
  toneMapper: 'basic',
  transformAutoMode: null,
  transformAutoStrength: 100,
  transformDistortion: 0,
  transformVertical: 0,
  transformHorizontal: 0,
  transformRotate: 0,
  transformAspect: 0,
  transformScale: 100,
  transformXOffset: 0,
  transformYOffset: 0,
  transformConstrainCrop: false,
  vibrance: 0,
  vignetteAmount: 0,
  vignetteCenterX: 0.5,
  vignetteCenterY: 0.5,
  vignetteFeather: 50,
  vignetteMidpoint: 50,
  vignetteRoundness: 0,
  whites: 0,
  zoneTint: null,
};

const deepCloneCurves = (curves: any): Curves => ({
  blue: curves?.blue?.map((p: Coord) => ({ ...p })) || [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ],
  green: curves?.green?.map((p: Coord) => ({ ...p })) || [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ],
  luma: curves?.luma?.map((p: Coord) => ({ ...p })) || [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ],
  red: curves?.red?.map((p: Coord) => ({ ...p })) || [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ],
});

const deepCloneParametric = (pCurve: any): ParametricCurve => ({
  luma: { ...DEFAULT_PARAMETRIC_CURVE_SETTINGS, ...(pCurve?.luma || {}) },
  red: { ...DEFAULT_PARAMETRIC_CURVE_SETTINGS, ...(pCurve?.red || {}) },
  green: { ...DEFAULT_PARAMETRIC_CURVE_SETTINGS, ...(pCurve?.green || {}) },
  blue: { ...DEFAULT_PARAMETRIC_CURVE_SETTINGS, ...(pCurve?.blue || {}) },
});

const clampUnit = (value: unknown, fallback: number) =>
  Math.min(1, Math.max(0, typeof value === 'number' && Number.isFinite(value) ? value : fallback));

/** Upstream's normalization: valid coordinates and at most two guides per orientation. */
export const normalizeGuidedPerspective = (loaded?: Partial<GuidedPerspective>): GuidedPerspective => {
  const lines: GuideLine[] = (loaded?.lines || []).map((line) => ({
    id: line.id || uuidv4(),
    type: line.type === 'horizontal' ? 'horizontal' : 'vertical',
    p1: { x: clampUnit(line.p1?.x, 0), y: clampUnit(line.p1?.y, 0) },
    p2: { x: clampUnit(line.p2?.x, 1), y: clampUnit(line.p2?.y, 1) },
  }));
  const ofType = (type: GuideOrientation) =>
    lines.filter((line) => line.type === type).slice(0, MAX_GUIDES_PER_ORIENTATION);
  return {
    enabled: loaded?.enabled ?? false,
    lines: [...ofType('vertical'), ...ofType('horizontal')],
    autoCrop: loaded?.autoCrop ?? true,
  };
};

/**
 * Tone mapper for an image without edits (mirrors `default_tone_mapper` in
 * `tone_mapping.rs`). Saved edits without a `toneMapper` stay Basic, which is
 * why `INITIAL_ADJUSTMENTS` keeps Basic.
 */
export const getDefaultToneMapper = (isRaw: boolean): ToneMapper => (isRaw ? 'natural' : 'basic');

/** Adjustments of an unedited image, as after a reset. */
export const getInitialAdjustments = (isRaw: boolean): Adjustments => ({
  ...INITIAL_ADJUSTMENTS,
  toneMapper: getDefaultToneMapper(isRaw),
});

/** Whether Guided Perspective has enough guides to correct the image. */
export const hasGuidedPerspective = (guided: GuidedPerspective) => guided.enabled && guided.lines.length >= 2;

/**
 * A mask's first component is its base and has no mode (as in Lightroom Classic; the
 * renderer ignores it), so it is stored as Additive. Returns the same list when nothing
 * changes.
 */
export const withAdditiveBase = (subMasks: Array<SubMask>): Array<SubMask> =>
  subMasks.length === 0 || subMasks[0].mode === SubMaskMode.Additive
    ? subMasks
    : [{ ...subMasks[0], mode: SubMaskMode.Additive }, ...subMasks.slice(1)];

/** `withAdditiveBase` for every mask or AI edit in a list, after its components change. */
export const withAdditiveBases = <T extends { subMasks: Array<SubMask> }>(containers: Array<T>): Array<T> =>
  containers.map((container) => {
    const subMasks = withAdditiveBase(container.subMasks);
    return subMasks === container.subMasks ? container : { ...container, subMasks };
  });

/** Whether Dehaze is set on the photo or on any of its masks (`dehaze::uses_dehaze`). */
export const usesDehaze = (adjustments: Partial<Adjustments>): boolean =>
  !!adjustments.dehaze || (adjustments.masks ?? []).some((mask) => !!mask.adjustments?.dehaze);

/**
 * The former Flow mask's component type (Plan item 167): the Brush now has Flow, so a loaded edit's
 * Flow component becomes a Brush (`brushFromFlowSubMask`). The renderer still draws one as a Brush.
 */
export const LEGACY_FLOW_SUB_MASK_TYPE = 'flow';

/** The Flow a former Flow component's stroke had when it recorded none. */
const LEGACY_FLOW_DEFAULT = 10;

/** A former Flow component as the Brush it draws like: every stroke keeps its Flow. */
export const brushFromFlowSubMask = (subMask: SubMask): SubMask => {
  // The component's own Flow only seeded new strokes; each stroke records the one it was painted with.
  const parameters = { ...subMask.parameters };
  delete parameters.flow;
  return {
    ...subMask,
    type: Mask.Brush,
    parameters: {
      ...parameters,
      lines: (parameters.lines ?? []).map((line: { flow?: number }) => ({
        ...line,
        flow: line.flow ?? LEGACY_FLOW_DEFAULT,
      })),
    },
  };
};

export const normalizeLoadedAdjustments = (loadedAdjustments: Adjustments): any => {
  if (!loadedAdjustments) {
    return INITIAL_ADJUSTMENTS;
  }

  const subMaskModes = Object.values(SubMaskMode) as unknown[];
  // Before 1.85.2, dropping a mask tool onto a component saved a number as its mode. Before 2.44.0
  // a Flow component painted with its own Flow; the Brush has it now (Plan item 167).
  const normalizeSubMasks = (subMasks: any[]) => {
    return withAdditiveBase(
      (subMasks || []).map((subMask: Partial<SubMask>) => {
        const normalized = {
          visible: true,
          invert: false,
          opacity: 100,
          ...subMask,
          mode: subMaskModes.includes(subMask.mode) ? subMask.mode : SubMaskMode.Additive,
        } as SubMask;
        const isLegacyFlow = (normalized.type as string) === LEGACY_FLOW_SUB_MASK_TYPE;
        return isLegacyFlow ? brushFromFlowSubMask(normalized) : normalized;
      }),
    );
  };

  const normalizedMasks = (loadedAdjustments.masks || []).map((maskContainer: MaskContainer) => {
    const containerAdjustments = maskContainer.adjustments || {};
    const normalizedSubMasks = normalizeSubMasks(maskContainer.subMasks);

    return {
      ...INITIAL_MASK_CONTAINER,
      id: maskContainer.id || uuidv4(),
      ...maskContainer,
      adjustments: {
        ...INITIAL_MASK_ADJUSTMENTS,
        ...containerAdjustments,
        flareAmount: containerAdjustments.flareAmount ?? INITIAL_MASK_ADJUSTMENTS.flareAmount,
        glowAmount: containerAdjustments.glowAmount ?? INITIAL_MASK_ADJUSTMENTS.glowAmount,
        halationAmount: containerAdjustments.halationAmount ?? INITIAL_MASK_ADJUSTMENTS.halationAmount,
        hue: containerAdjustments.hue ?? INITIAL_MASK_ADJUSTMENTS.hue,
        colorCalibration: {
          ...INITIAL_MASK_ADJUSTMENTS.colorCalibration,
          ...(containerAdjustments.colorCalibration || {}),
        },
        colorGrading: { ...INITIAL_MASK_ADJUSTMENTS.colorGrading, ...(containerAdjustments.colorGrading || {}) },
        hsl: { ...INITIAL_MASK_ADJUSTMENTS.hsl, ...(containerAdjustments.hsl || {}) },
        curves: containerAdjustments.curves ? deepCloneCurves(containerAdjustments.curves) : getDefaultCurves(),
        pointCurves: containerAdjustments.pointCurves
          ? deepCloneCurves(containerAdjustments.pointCurves)
          : getDefaultCurves(),
        parametricCurve: containerAdjustments.parametricCurve
          ? deepCloneParametric(containerAdjustments.parametricCurve)
          : getDefaultParametricCurve(),
        curveMode: containerAdjustments.curveMode || INITIAL_MASK_ADJUSTMENTS.curveMode,
        sectionVisibility: {
          ...INITIAL_MASK_ADJUSTMENTS.sectionVisibility,
          ...(containerAdjustments.sectionVisibility || {}),
        },
        sharpnessThreshold: containerAdjustments.sharpnessThreshold ?? INITIAL_MASK_ADJUSTMENTS.sharpnessThreshold,
      },
      subMasks: normalizedSubMasks,
    };
  });

  const normalizedAiPatches = (loadedAdjustments.aiPatches || []).map((patch: any) => ({
    visible: true,
    ...patch,
    subMasks: normalizeSubMasks(patch.subMasks),
  }));

  // Guided Transform (before `1.29.0`) stored guides that solved into the
  // sliders. Those edits keep their slider values; the guides are dropped.
  const { transformGuides: _legacyGuides, ...current } = loadedAdjustments as Adjustments & {
    transformGuides?: unknown;
  };
  const guidedPerspective = normalizeGuidedPerspective(current.guidedPerspective);

  return {
    ...INITIAL_ADJUSTMENTS,
    ...current,
    flareAmount: loadedAdjustments.flareAmount ?? INITIAL_ADJUSTMENTS.flareAmount,
    fogAmount: loadedAdjustments.fogAmount ?? INITIAL_ADJUSTMENTS.fogAmount,
    fogDensity: loadedAdjustments.fogDensity ?? INITIAL_ADJUSTMENTS.fogDensity,
    fogDepthMap: loadedAdjustments.fogDepthMap ?? INITIAL_ADJUSTMENTS.fogDepthMap,
    fogEnabled: loadedAdjustments.fogEnabled ?? INITIAL_ADJUSTMENTS.fogEnabled,
    fogFeather: loadedAdjustments.fogFeather ?? INITIAL_ADJUSTMENTS.fogFeather,
    fogGlow: loadedAdjustments.fogGlow ?? INITIAL_ADJUSTMENTS.fogGlow,
    fogHeight: loadedAdjustments.fogHeight ?? INITIAL_ADJUSTMENTS.fogHeight,
    fogStart: loadedAdjustments.fogStart ?? INITIAL_ADJUSTMENTS.fogStart,
    fogTemperature: loadedAdjustments.fogTemperature ?? INITIAL_ADJUSTMENTS.fogTemperature,
    fogTint: loadedAdjustments.fogTint ?? INITIAL_ADJUSTMENTS.fogTint,
    fogVariation: loadedAdjustments.fogVariation ?? INITIAL_ADJUSTMENTS.fogVariation,
    glowAmount: loadedAdjustments.glowAmount ?? INITIAL_ADJUSTMENTS.glowAmount,
    glowHue: loadedAdjustments.glowHue ?? INITIAL_ADJUSTMENTS.glowHue,
    glowSaturation: loadedAdjustments.glowSaturation ?? INITIAL_ADJUSTMENTS.glowSaturation,
    halationAmount: loadedAdjustments.halationAmount ?? INITIAL_ADJUSTMENTS.halationAmount,
    halationHue: loadedAdjustments.halationHue ?? INITIAL_ADJUSTMENTS.halationHue,
    lensBlurAmount: loadedAdjustments.lensBlurAmount ?? INITIAL_ADJUSTMENTS.lensBlurAmount,
    lensBlurDiffusion: loadedAdjustments.lensBlurDiffusion ?? INITIAL_ADJUSTMENTS.lensBlurDiffusion,
    lensBlurShape: loadedAdjustments.lensBlurShape ?? INITIAL_ADJUSTMENTS.lensBlurShape,
    lensBlurDepthMap: loadedAdjustments.lensBlurDepthMap ?? INITIAL_ADJUSTMENTS.lensBlurDepthMap,
    lensBlurEnabled: loadedAdjustments.lensBlurEnabled ?? INITIAL_ADJUSTMENTS.lensBlurEnabled,
    lensBlurMaxDepth: loadedAdjustments.lensBlurMaxDepth ?? INITIAL_ADJUSTMENTS.lensBlurMaxDepth,
    lensBlurMaxFade: loadedAdjustments.lensBlurMaxFade ?? INITIAL_ADJUSTMENTS.lensBlurMaxFade,
    lensBlurMinDepth: loadedAdjustments.lensBlurMinDepth ?? INITIAL_ADJUSTMENTS.lensBlurMinDepth,
    lensBlurMinFade: loadedAdjustments.lensBlurMinFade ?? INITIAL_ADJUSTMENTS.lensBlurMinFade,
    lensCorrectionMode: loadedAdjustments.lensCorrectionMode || 'manual',
    // Edits saved before the lens rework keep their lens correction (owner, 2026-11-10).
    lensCorrectionVersion: loadedAdjustments.lensCorrectionVersion ?? 1,
    // An edit that uses Dehaze keeps its version (saved without one: the previous Dehaze); one
    // without Dehaze takes the new one (Plan item 161 decision 18, `DehazeVersion::start_unless_used`).
    dehazeVersion: usesDehaze(loadedAdjustments) ? (loadedAdjustments.dehazeVersion ?? 1) : DEHAZE_VERSION,
    relightAmbient: loadedAdjustments.relightAmbient ?? INITIAL_ADJUSTMENTS.relightAmbient,
    relightEnabled: loadedAdjustments.relightEnabled ?? INITIAL_ADJUSTMENTS.relightEnabled,
    relightLights: (loadedAdjustments.relightLights ?? INITIAL_ADJUSTMENTS.relightLights).map(
      (light: RelightLight) => ({ ...createRelightLight(light.x, light.y), ...light }),
    ),
    relightNormalMap: loadedAdjustments.relightNormalMap ?? INITIAL_ADJUSTMENTS.relightNormalMap,
    relightRemoveLines: loadedAdjustments.relightRemoveLines ?? INITIAL_ADJUSTMENTS.relightRemoveLines,
    relightShadowSoftness: loadedAdjustments.relightShadowSoftness ?? INITIAL_ADJUSTMENTS.relightShadowSoftness,
    relightShadows: loadedAdjustments.relightShadows ?? INITIAL_ADJUSTMENTS.relightShadows,
    relightShine: loadedAdjustments.relightShine ?? INITIAL_ADJUSTMENTS.relightShine,
    relightSoftness: loadedAdjustments.relightSoftness ?? INITIAL_ADJUSTMENTS.relightSoftness,
    lensMaker: loadedAdjustments.lensMaker ?? INITIAL_ADJUSTMENTS.lensMaker,
    lensModel: loadedAdjustments.lensModel ?? INITIAL_ADJUSTMENTS.lensModel,
    lensDistortionAmount: loadedAdjustments.lensDistortionAmount ?? INITIAL_ADJUSTMENTS.lensDistortionAmount,
    lensVignetteAmount: loadedAdjustments.lensVignetteAmount ?? INITIAL_ADJUSTMENTS.lensVignetteAmount,
    lensTcaAmount: loadedAdjustments.lensTcaAmount ?? INITIAL_ADJUSTMENTS.lensTcaAmount,
    lensDistortionEnabled: loadedAdjustments.lensDistortionEnabled ?? INITIAL_ADJUSTMENTS.lensDistortionEnabled,
    lensTcaEnabled: loadedAdjustments.lensTcaEnabled ?? INITIAL_ADJUSTMENTS.lensTcaEnabled,
    lensVignetteEnabled: loadedAdjustments.lensVignetteEnabled ?? INITIAL_ADJUSTMENTS.lensVignetteEnabled,
    lensDistortionParams: loadedAdjustments.lensDistortionParams ?? INITIAL_ADJUSTMENTS.lensDistortionParams,
    guidedPerspective,
    transformAutoMode:
      current.transformAutoMode === 'guided' && !hasGuidedPerspective(guidedPerspective)
        ? INITIAL_ADJUSTMENTS.transformAutoMode
        : (current.transformAutoMode ?? INITIAL_ADJUSTMENTS.transformAutoMode),
    transformAutoStrength: loadedAdjustments.transformAutoStrength ?? INITIAL_ADJUSTMENTS.transformAutoStrength,
    transformDistortion: loadedAdjustments.transformDistortion ?? INITIAL_ADJUSTMENTS.transformDistortion,
    transformVertical: loadedAdjustments.transformVertical ?? INITIAL_ADJUSTMENTS.transformVertical,
    transformHorizontal: loadedAdjustments.transformHorizontal ?? INITIAL_ADJUSTMENTS.transformHorizontal,
    transformRotate: loadedAdjustments.transformRotate ?? INITIAL_ADJUSTMENTS.transformRotate,
    transformAspect: loadedAdjustments.transformAspect ?? INITIAL_ADJUSTMENTS.transformAspect,
    transformScale: loadedAdjustments.transformScale ?? INITIAL_ADJUSTMENTS.transformScale,
    transformXOffset: loadedAdjustments.transformXOffset ?? INITIAL_ADJUSTMENTS.transformXOffset,
    transformYOffset: loadedAdjustments.transformYOffset ?? INITIAL_ADJUSTMENTS.transformYOffset,
    transformConstrainCrop: loadedAdjustments.transformConstrainCrop ?? INITIAL_ADJUSTMENTS.transformConstrainCrop,
    colorCalibration: { ...INITIAL_ADJUSTMENTS.colorCalibration, ...(loadedAdjustments.colorCalibration || {}) },
    colorGrading: { ...INITIAL_ADJUSTMENTS.colorGrading, ...(loadedAdjustments.colorGrading || {}) },
    hsl: { ...INITIAL_ADJUSTMENTS.hsl, ...(loadedAdjustments.hsl || {}) },
    pointColors: loadedAdjustments.pointColors ?? INITIAL_ADJUSTMENTS.pointColors,
    blendPad: loadedAdjustments.blendPad ?? INITIAL_ADJUSTMENTS.blendPad,
    zoneTint: loadedAdjustments.zoneTint ?? INITIAL_ADJUSTMENTS.zoneTint,
    curves: loadedAdjustments.curves ? deepCloneCurves(loadedAdjustments.curves) : getDefaultCurves(),
    pointCurves: loadedAdjustments.pointCurves ? deepCloneCurves(loadedAdjustments.pointCurves) : getDefaultCurves(),
    parametricCurve: loadedAdjustments.parametricCurve
      ? deepCloneParametric(loadedAdjustments.parametricCurve)
      : getDefaultParametricCurve(),
    curveMode: loadedAdjustments.curveMode || INITIAL_ADJUSTMENTS.curveMode,
    masks: normalizedMasks,
    monochrome: loadedAdjustments.monochrome ?? INITIAL_ADJUSTMENTS.monochrome,
    monochromeMix: { ...INITIAL_ADJUSTMENTS.monochromeMix, ...(loadedAdjustments.monochromeMix || {}) },
    aiDenoiseAmount: loadedAdjustments.aiDenoiseAmount ?? INITIAL_ADJUSTMENTS.aiDenoiseAmount,
    aiDenoiseDetail: loadedAdjustments.aiDenoiseDetail ?? INITIAL_ADJUSTMENTS.aiDenoiseDetail,
    aiDenoiseEnabled: loadedAdjustments.aiDenoiseEnabled ?? INITIAL_ADJUSTMENTS.aiDenoiseEnabled,
    aiPatches: normalizedAiPatches,
    aiUpscaleDetail: loadedAdjustments.aiUpscaleDetail ?? INITIAL_ADJUSTMENTS.aiUpscaleDetail,
    aiUpscaleEnabled: loadedAdjustments.aiUpscaleEnabled ?? INITIAL_ADJUSTMENTS.aiUpscaleEnabled,
    sectionVisibility: {
      ...INITIAL_ADJUSTMENTS.sectionVisibility,
      ...(loadedAdjustments.sectionVisibility || {}),
    },
    sharpnessThreshold: loadedAdjustments.sharpnessThreshold ?? INITIAL_ADJUSTMENTS.sharpnessThreshold,
  };
};

export interface AdjustmentGroup {
  label: string;
  keys: string[];
  /** The settings the preset dialog lists one by one; together they hold exactly the group's keys. */
  parts?: AdjustmentGroup[];
}

/** A group whose settings are listed one by one; a setting is a key or keys saved together. */
const groupOfSettings = (label: string, settings: Array<[keys: string | string[], label: string]>): AdjustmentGroup => {
  const parts = settings.map(([keys, partLabel]) => ({ label: partLabel, keys: [keys].flat() }));
  return { label, keys: parts.flatMap((part) => part.keys), parts };
};

/**
 * The finishing LUT's keys. It has no Adjustments section since Looks → LUTs sets it (Plan item
 * 86), so a section's copy, paste and reset leave it alone; Reset All still clears it.
 */
export const LUT_ADJUSTMENT_KEYS: ReadonlyArray<string> = [
  Effect.LutIntensity,
  Effect.LutName,
  Effect.LutPath,
  Effect.LutSize,
  Effect.LutData,
];

/**
 * White balance's keys besides the relative sliders: the dropdown's choice and a RAW's white in
 * Kelvin (Plan item 139). Masks keep only the relative sliders.
 */
export const WHITE_BALANCE_CHOICE_KEYS: ReadonlyArray<string> = [
  ColorAdjustment.WhiteBalanceVersion,
  ColorAdjustment.WhiteBalanceMode,
  ColorAdjustment.WhiteBalanceTemperature,
  ColorAdjustment.WhiteBalanceTint,
];

/**
 * Every white balance key; copied, pasted, synced and saved in presets together, as one "White
 * Balance" (`white_balance::UNIT_KEYS`), and fitted to each photo (`fitWhiteBalance`).
 */
export const WHITE_BALANCE_KEYS: ReadonlyArray<string> = [
  ColorAdjustment.Temperature,
  ColorAdjustment.Tint,
  ...WHITE_BALANCE_CHOICE_KEYS,
];

/**
 * The Copy & Paste Settings checkboxes, under the Adjustments sections they belong to; the
 * preset dialog also lists each group's parts.
 */
export const ADJUSTMENT_GROUPS: Record<string, AdjustmentGroup[]> = {
  light: [
    { label: 'modals.copyPaste.groups.profile', keys: [ProfileAdjustment.Profile, ProfileAdjustment.ProfileAmount] },
    { label: 'adjustments.color.blackAndWhite', keys: [ColorAdjustment.Monochrome] },
    groupOfSettings('modals.copyPaste.groups.exposureToneMapper', [
      [BasicAdjustment.Exposure, 'adjustments.basic.exposure'],
      ['toneMapper', 'adjustments.basic.toneMapper'],
    ]),
    { label: 'modals.copyPaste.groups.whiteBalance', keys: [...WHITE_BALANCE_KEYS] },
    groupOfSettings('modals.copyPaste.groups.tone', [
      [BasicAdjustment.Brightness, 'adjustments.basic.brightness'],
      [BasicAdjustment.Contrast, 'adjustments.basic.contrast'],
      [BasicAdjustment.Highlights, 'adjustments.basic.highlights'],
      [BasicAdjustment.Shadows, 'adjustments.basic.shadows'],
      [BasicAdjustment.Whites, 'adjustments.basic.whites'],
      [BasicAdjustment.Blacks, 'adjustments.basic.blacks'],
    ]),
    groupOfSettings('modals.copyPaste.groups.clarityDehaze', [
      [DetailsAdjustment.Clarity, 'adjustments.details.clarity'],
      [DetailsAdjustment.Structure, 'adjustments.details.structure'],
      [[DetailsAdjustment.Dehaze, DetailsAdjustment.DehazeVersion], 'adjustments.details.dehaze'],
      [[DetailsAdjustment.Centré, DetailsAdjustment.CentréX, DetailsAdjustment.CentréY], 'adjustments.details.centre'],
    ]),
  ],
  curves: [
    {
      label: 'modals.copyPaste.groups.curves',
      keys: ['curves', 'pointCurves', 'parametricCurve', 'curveMode'],
    },
  ],
  color: [
    groupOfSettings('modals.copyPaste.groups.presence', [
      [ColorAdjustment.Saturation, 'adjustments.color.saturation'],
      [ColorAdjustment.Vibrance, 'adjustments.color.vibrance'],
    ]),
    {
      label: 'modals.copyPaste.groups.hueShift',
      keys: [ColorAdjustment.Hue],
    },
    { label: 'modals.copyPaste.groups.colorMixer', keys: [ColorAdjustment.Hsl] },
    { label: 'modals.copyPaste.groups.monochromeMix', keys: [ColorAdjustment.MonochromeMix] },
    { label: 'modals.copyPaste.groups.pointColor', keys: [ColorAdjustment.PointColors] },
    { label: 'modals.copyPaste.groups.colorCalibration', keys: ['colorCalibration'] },
  ],
  look: [{ label: 'modals.copyPaste.groups.colorGrading', keys: [ColorAdjustment.ColorGrading] }],
  // Not an Adjustments section: the LUT is chosen and set in Looks → LUTs (Plan item 86).
  lut: [{ label: 'modals.copyPaste.groups.lut', keys: [...LUT_ADJUSTMENT_KEYS] }],
  lightAtmosphere: [
    {
      label: 'modals.copyPaste.groups.halationGlow',
      keys: [
        CreativeAdjustment.GlowAmount,
        CreativeAdjustment.GlowHue,
        CreativeAdjustment.GlowSaturation,
        CreativeAdjustment.HalationAmount,
        CreativeAdjustment.HalationHue,
        CreativeAdjustment.FlareAmount,
      ],
      parts: [
        {
          label: 'adjustments.effects.glow',
          keys: [CreativeAdjustment.GlowAmount, CreativeAdjustment.GlowHue, CreativeAdjustment.GlowSaturation],
        },
        {
          label: 'adjustments.effects.halation',
          keys: [CreativeAdjustment.HalationAmount, CreativeAdjustment.HalationHue],
        },
        { label: 'adjustments.effects.lightFlares', keys: [CreativeAdjustment.FlareAmount] },
      ],
    },
  ],
  blur: [
    {
      label: 'modals.copyPaste.groups.motionBlur',
      keys: [
        Effect.MotionBlurAmount,
        Effect.MotionBlurAngle,
        Effect.MotionBlurType,
        Effect.MotionBlurLayer,
        Effect.MotionBlurHighlights,
        Effect.MotionBlurDepthEnabled,
        Effect.MotionBlurDepth,
      ],
    },
    { label: 'adjustments.effects.gaussianBlur', keys: [Effect.GaussianBlurAmount] },
  ],
  detail: [
    {
      label: 'modals.copyPaste.groups.sharpness',
      keys: [DetailsAdjustment.Sharpness, DetailsAdjustment.SharpnessThreshold],
    },
    {
      label: 'modals.copyPaste.groups.noiseReduction',
      keys: [
        DetailsAdjustment.LumaNoiseReduction,
        DetailsAdjustment.ColorNoiseReduction,
        DetailsAdjustment.AiDenoiseEnabled,
        DetailsAdjustment.AiDenoiseAmount,
        DetailsAdjustment.AiDenoiseDetail,
      ],
      parts: [
        { label: 'adjustments.details.luminance', keys: [DetailsAdjustment.LumaNoiseReduction] },
        { label: 'adjustments.details.color', keys: [DetailsAdjustment.ColorNoiseReduction] },
        {
          label: 'adjustments.details.aiDenoise',
          keys: [
            DetailsAdjustment.AiDenoiseEnabled,
            DetailsAdjustment.AiDenoiseAmount,
            DetailsAdjustment.AiDenoiseDetail,
          ],
        },
      ],
    },
    {
      label: 'modals.copyPaste.groups.aiUpscale',
      keys: [DetailsAdjustment.AiUpscaleEnabled, DetailsAdjustment.AiUpscaleDetail],
    },
  ],
  finish: [
    {
      label: 'modals.copyPaste.groups.vignette',
      keys: [
        Effect.VignetteAmount,
        Effect.VignetteFeather,
        Effect.VignetteMidpoint,
        Effect.VignetteRoundness,
        Effect.VignetteCenterX,
        Effect.VignetteCenterY,
      ],
    },
    { label: 'modals.copyPaste.groups.grain', keys: [Effect.GrainAmount, Effect.GrainRoughness, Effect.GrainSize] },
  ],
  geometry: [
    { label: 'modals.copyPaste.groups.cropAspectRatio', keys: ['crop', 'aspectRatio'] },
    {
      label: 'modals.copyPaste.groups.transformRotation',
      keys: [
        'rotation',
        'flipHorizontal',
        'flipVertical',
        'orientationSteps',
        TransformAdjustment.TransformAutoMode,
        TransformAdjustment.TransformAutoStrength,
        'guidedPerspective',
        TransformAdjustment.TransformDistortion,
        TransformAdjustment.TransformVertical,
        TransformAdjustment.TransformHorizontal,
        TransformAdjustment.TransformRotate,
        TransformAdjustment.TransformAspect,
        TransformAdjustment.TransformScale,
        TransformAdjustment.TransformXOffset,
        TransformAdjustment.TransformYOffset,
        TransformAdjustment.TransformConstrainCrop,
      ],
    },
  ],
  lensGeometry: [
    {
      label: 'modals.copyPaste.groups.lensCorrection',
      keys: [
        LensAdjustment.LensCorrectionMode,
        LensAdjustment.LensCorrectionVersion,
        LensAdjustment.LensMaker,
        LensAdjustment.LensModel,
        LensAdjustment.LensDistortionAmount,
        LensAdjustment.LensVignetteAmount,
        LensAdjustment.LensTcaAmount,
        LensAdjustment.LensDistortionEnabled,
        LensAdjustment.LensTcaEnabled,
        LensAdjustment.LensVignetteEnabled,
      ],
    },
    groupOfSettings('modals.copyPaste.groups.chromaticAberration', [
      [DetailsAdjustment.ChromaticAberrationRedCyan, 'adjustments.details.redCyan'],
      [DetailsAdjustment.ChromaticAberrationBlueYellow, 'adjustments.details.blueYellow'],
    ]),
  ],
  masks: [{ label: 'modals.copyPaste.groups.masks', keys: ['masks'] }],
  blendPad: [{ label: 'editor.blendPad.title', keys: ['blendPad'] }],
  zoneTint: [{ label: 'editor.adjustments.sections.zoneTint', keys: ['zoneTint'] }],
};

export const SPEED_EDIT_ROTATION = 'rotation';

export const SPEED_EDIT_ADJUSTMENTS = [
  { id: BasicAdjustment.Exposure, label: 'adjustments.basic.exposure' },
  { id: BasicAdjustment.Contrast, label: 'adjustments.basic.contrast' },
  { id: BasicAdjustment.Highlights, label: 'adjustments.basic.highlights' },
  { id: BasicAdjustment.Shadows, label: 'adjustments.basic.shadows' },
  { id: BasicAdjustment.Whites, label: 'adjustments.basic.whites' },
  { id: BasicAdjustment.Blacks, label: 'adjustments.basic.blacks' },
  { id: ColorAdjustment.Temperature, label: 'adjustments.color.temperature' },
  { id: ColorAdjustment.Tint, label: 'adjustments.color.tint' },
  { id: ColorAdjustment.Vibrance, label: 'adjustments.color.vibrance' },
  { id: ColorAdjustment.Saturation, label: 'adjustments.color.saturation' },
  { id: DetailsAdjustment.Clarity, label: 'adjustments.details.clarity' },
  { id: DetailsAdjustment.Dehaze, label: 'adjustments.details.dehaze' },
  { id: DetailsAdjustment.Structure, label: 'adjustments.details.structure' },
  { id: CreativeAdjustment.GlowHue, label: 'adjustments.effects.glowHue' },
  { id: CreativeAdjustment.GlowSaturation, label: 'adjustments.effects.glowSaturation' },
  { id: CreativeAdjustment.HalationHue, label: 'adjustments.effects.halationHue' },
  { id: Effect.VignetteAmount, label: 'adjustments.effects.vignette' },
  { id: SPEED_EDIT_ROTATION, label: 'editor.crop.rotationHeading' },
] as const;

export const DEFAULT_SPEED_EDIT_ADJUSTMENTS: string[] = [
  BasicAdjustment.Exposure,
  BasicAdjustment.Contrast,
  BasicAdjustment.Highlights,
  BasicAdjustment.Shadows,
  ColorAdjustment.Temperature,
  ColorAdjustment.Tint,
  ColorAdjustment.Saturation,
  SPEED_EDIT_ROTATION,
];

export const COPYABLE_ADJUSTMENT_KEYS: string[] = Object.values(ADJUSTMENT_GROUPS)
  .flat()
  .flatMap((group) => group.keys);

/** The values the Crop panel edits; Escape in Crop restores them as they were when Crop opened. */
export const CROP_GEOMETRY_KEYS = [
  'crop',
  'aspectRatio',
  'rotation',
  'orientationSteps',
  'flipHorizontal',
  'flipVertical',
] as const satisfies ReadonlyArray<keyof Adjustments>;

export type CropGeometry = Pick<Adjustments, (typeof CROP_GEOMETRY_KEYS)[number]>;

/** The AI maps behind Lens Blur, Relight and Fog. */
export type EffectMapKey = 'lensBlurDepthMap' | 'relightNormalMap' | 'fogDepthMap' | 'motionBlurDepthMap';

/**
 * Each effect map: the command that makes it for the photo open in Develop, the photo's switch
 * that turns its effect on (off again when the map cannot be made), and whether an edit uses it.
 * Motion Blur's depth map belongs to the photo, also when a mask's blur uses it.
 */
export const EFFECT_MAPS: Record<
  EffectMapKey,
  {
    command: string;
    enabledKey: 'lensBlurEnabled' | 'relightEnabled' | 'fogEnabled' | 'motionBlurDepthEnabled';
    errorLabel: string;
    isUsed(adjustments: Adjustments): boolean;
  }
> = {
  lensBlurDepthMap: {
    command: 'generate_full_image_depth_map',
    enabledKey: 'lensBlurEnabled',
    errorLabel: 'depth map',
    isUsed: (adjustments) => !!adjustments.lensBlurEnabled,
  },
  relightNormalMap: {
    command: 'generate_relight_normal_map',
    enabledKey: 'relightEnabled',
    errorLabel: 'normal map',
    isUsed: (adjustments) => !!adjustments.relightEnabled,
  },
  fogDepthMap: {
    command: 'generate_full_image_depth_map',
    enabledKey: 'fogEnabled',
    errorLabel: 'depth map',
    isUsed: (adjustments) => !!adjustments.fogEnabled,
  },
  motionBlurDepthMap: {
    command: 'generate_full_image_depth_map',
    enabledKey: 'motionBlurDepthEnabled',
    errorLabel: 'depth map',
    isUsed: (adjustments) =>
      !!adjustments.motionBlurDepthEnabled ||
      (adjustments.masks ?? []).some((mask) => !!mask.adjustments?.motionBlurDepthEnabled),
  },
};

export type MotionBlurType = 'linear' | 'zoom' | 'spin' | 'smooth';
export type MotionBlurLayer = 'auto' | 'subject' | 'panning' | 'uniform';

/** Motion blur defaults when an edit has none; mirror `motion_blur.rs`. */
export const DEFAULT_MOTION_BLUR_HIGHLIGHTS = 30;
export const DEFAULT_MOTION_BLUR_DEPTH = 50;

/**
 * Values that warp the photo (transform, Guided Upright, lens corrections), as the backend reads
 * them for the AI tools and effect maps; mirrors `GEOMETRY_KEYS` in `cache_utils.rs`.
 */
export const WARP_GEOMETRY_KEYS = [
  'transformDistortion',
  'transformVertical',
  'transformHorizontal',
  'transformRotate',
  'transformAspect',
  'transformScale',
  'transformXOffset',
  'transformYOffset',
  'transformConstrainCrop',
  'guidedPerspective',
  'lensDistortionAmount',
  'lensVignetteAmount',
  'lensTcaAmount',
  'lensCorrectionVersion',
  'lensCorrectionMode',
  'lensDistortionParams',
  'lensMaker',
  'lensModel',
  'lensDistortionEnabled',
  'lensTcaEnabled',
  'lensVignetteEnabled',
] as const satisfies ReadonlyArray<keyof Adjustments>;

export type WarpGeometry = Pick<Adjustments, (typeof WARP_GEOMETRY_KEYS)[number]>;

/** Lens Blur's focus range when an edit has none; mirrors the fallbacks in `lens_blur.rs`. */
export const LENS_BLUR_RANGE_DEFAULTS = { minDepth: 20, maxDepth: 100, minFade: 15, maxFade: 15 } as const;

/**
 * An AI depth mask's range before a depth is picked: the nearest part of the photo. Depths are
 * nearness in percent (100 nearest), as in `mask_generation::generate_ai_depth_bitmap`.
 */
export const AI_DEPTH_MASK_RANGE_DEFAULTS = { minDepth: 70, maxDepth: 100, minFade: 15, maxFade: 0 } as const;

/**
 * A Luminance mask's tone range in percent (0 black, 100 white), as in
 * `mask_generation::LuminanceRangeParameters`. New masks start on every tone, as in Lightroom.
 */
export const LUMINANCE_MASK_RANGE_DEFAULTS = { minLuminance: 0, maxLuminance: 100, minFade: 0, maxFade: 0 } as const;

/** A range bar's span centred on a picked value, with soft fades that stay inside 0–100. */
const rangeAround = (value: number, halfWidth: number, fade: number) => {
  const min = Math.round(Math.max(0, value - halfWidth));
  const max = Math.round(Math.min(100, value + halfWidth));
  return { min, max, minFade: Math.min(fade, min), maxFade: Math.min(fade, 100 - max) };
};

/** A depth mask range centred on a picked nearness. */
export const aiDepthMaskRangeAround = (depth: number) => {
  const { min, max, minFade, maxFade } = rangeAround(depth, 8, 12);
  return { minDepth: min, maxDepth: max, minFade, maxFade };
};

/**
 * Radius in photo pixels of the circle a Colour or Luminance mask pick averages, stored in the
 * mask as `pickRadius` so the pick renders the same everywhere (upstream `72db9e0d`). Picks
 * made before it read one pixel.
 */
export const MASK_PICK_RADIUS = 8;

/** A Luminance mask range centred on a picked tone. */
export const luminanceMaskRangeAround = (luminance: number) => {
  const { min, max, minFade, maxFade } = rangeAround(luminance, 10, 15);
  return { minLuminance: min, maxLuminance: max, minFade, maxFade };
};

export const pickCropGeometry = (adjustments: Adjustments): CropGeometry =>
  Object.fromEntries(CROP_GEOMETRY_KEYS.map((key) => [key, structuredClone(adjustments[key])])) as CropGeometry;

/** The edit's `WARP_GEOMETRY_KEYS`: what the backend needs to warp the photo as Develop shows it. */
export const pickWarpGeometry = (adjustments: Adjustments): WarpGeometry =>
  Object.fromEntries(WARP_GEOMETRY_KEYS.map((key) => [key, adjustments[key]])) as WarpGeometry;

/**
 * The Before photo of Compare and Show Original: the photo as a reset leaves it, framed like the
 * edit (its crop, rotation, flips, transform and lens corrections), so both line up.
 */
export const getBeforeAdjustments = (adjustments: Adjustments, isRaw: boolean): Adjustments => ({
  ...getInitialAdjustments(isRaw),
  ...pickCropGeometry(adjustments),
  ...pickWarpGeometry(adjustments),
});

const isPlainObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

const diffAdjustmentValue = (previous: unknown, next: unknown): unknown => {
  if (isPlainObject(previous) && isPlainObject(next)) {
    const changes: Record<string, unknown> = {};
    for (const key of Object.keys(next)) {
      const change = diffAdjustmentValue(previous[key], next[key]);
      if (change !== undefined) changes[key] = change;
    }
    return Object.keys(changes).length > 0 ? changes : undefined;
  }
  return JSON.stringify(previous) === JSON.stringify(next) ? undefined : next;
};

/**
 * Describes what changed between two adjustment states, limited to `keys`.
 * `changes` holds only the changed controls (nested objects such as HSL keep
 * just the changed channel and field; arrays stay whole), and `complete` holds
 * the full value of each changed key, as `apply_adjustments_to_paths` expects.
 */
export const getAdjustmentChanges = (
  previous: Adjustments,
  next: Adjustments,
  keys: Array<string>,
): { changes: Partial<Adjustments>; complete: Partial<Adjustments> } | null => {
  const changes: Record<string, unknown> = {};
  const complete: Record<string, unknown> = {};
  for (const key of keys) {
    const change = diffAdjustmentValue(previous[key as keyof Adjustments], next[key as keyof Adjustments]);
    if (change !== undefined) {
      changes[key] = change;
      complete[key] = next[key as keyof Adjustments];
    }
  }
  // White balance syncs whole, so each photo can tell which white it is (`fitWhiteBalance`).
  if (WHITE_BALANCE_KEYS.some((key) => key in changes)) {
    for (const key of WHITE_BALANCE_KEYS.filter((key) => keys.includes(key))) {
      changes[key] = complete[key] = next[key as keyof Adjustments];
    }
  }
  return Object.keys(changes).length > 0
    ? { changes: changes as Partial<Adjustments>, complete: complete as Partial<Adjustments> }
    : null;
};

/** The adjustment keys of each Adjustments section (section copy, paste and reset). */
export const ADJUSTMENT_SECTIONS: Sections = {
  light: [
    ProfileAdjustment.Profile,
    ProfileAdjustment.ProfileAmount,
    ColorAdjustment.Monochrome,
    'toneMapper',
    ColorAdjustment.Temperature,
    ColorAdjustment.Tint,
    ColorAdjustment.WhiteBalanceVersion,
    ColorAdjustment.WhiteBalanceMode,
    ColorAdjustment.WhiteBalanceTemperature,
    ColorAdjustment.WhiteBalanceTint,
    BasicAdjustment.Exposure,
    BasicAdjustment.Brightness,
    BasicAdjustment.Contrast,
    BasicAdjustment.Highlights,
    BasicAdjustment.Shadows,
    BasicAdjustment.Whites,
    BasicAdjustment.Blacks,
    DetailsAdjustment.Clarity,
    DetailsAdjustment.Dehaze,
    DetailsAdjustment.DehazeVersion,
    DetailsAdjustment.Structure,
    DetailsAdjustment.Centré,
    DetailsAdjustment.CentréX,
    DetailsAdjustment.CentréY,
  ],
  curves: ['curves', 'pointCurves', 'parametricCurve', 'curveMode'],
  color: [
    ColorAdjustment.Saturation,
    ColorAdjustment.Vibrance,
    ColorAdjustment.Hue,
    ColorAdjustment.Hsl,
    ColorAdjustment.MonochromeMix,
    ColorAdjustment.PointColors,
    'colorCalibration',
  ],
  look: [ColorAdjustment.ColorGrading],
  lightAtmosphere: [
    Effect.RelightEnabled,
    Effect.RelightLights,
    Effect.RelightRemoveLines,
    Effect.RelightAmbient,
    Effect.RelightSoftness,
    Effect.RelightShine,
    Effect.RelightShadows,
    Effect.RelightShadowSoftness,
    Effect.FogEnabled,
    Effect.FogAmount,
    Effect.FogStart,
    Effect.FogFeather,
    Effect.FogDensity,
    Effect.FogHeight,
    Effect.FogVariation,
    Effect.FogGlow,
    Effect.FogTemperature,
    Effect.FogTint,
    CreativeAdjustment.GlowAmount,
    CreativeAdjustment.GlowHue,
    CreativeAdjustment.GlowSaturation,
    CreativeAdjustment.HalationAmount,
    CreativeAdjustment.HalationHue,
    CreativeAdjustment.FlareAmount,
  ],
  blur: [
    Effect.LensBlurEnabled,
    Effect.LensBlurAmount,
    Effect.lensBlurDiffusion,
    Effect.LensBlurShape,
    Effect.LensBlurMinDepth,
    Effect.LensBlurMaxDepth,
    Effect.LensBlurMinFade,
    Effect.LensBlurMaxFade,
    Effect.MotionBlurAmount,
    Effect.MotionBlurAngle,
    Effect.MotionBlurType,
    Effect.MotionBlurLayer,
    Effect.MotionBlurHighlights,
    Effect.MotionBlurDepthEnabled,
    Effect.MotionBlurDepth,
    Effect.GaussianBlurAmount,
  ],
  detail: [
    DetailsAdjustment.Sharpness,
    DetailsAdjustment.SharpnessThreshold,
    DetailsAdjustment.LumaNoiseReduction,
    DetailsAdjustment.ColorNoiseReduction,
    DetailsAdjustment.AiDenoiseEnabled,
    DetailsAdjustment.AiDenoiseAmount,
    DetailsAdjustment.AiDenoiseDetail,
    DetailsAdjustment.AiUpscaleEnabled,
    DetailsAdjustment.AiUpscaleDetail,
  ],
  finish: [
    Effect.VignetteAmount,
    Effect.VignetteFeather,
    Effect.VignetteMidpoint,
    Effect.VignetteRoundness,
    Effect.VignetteCenterX,
    Effect.VignetteCenterY,
    Effect.GrainAmount,
    Effect.GrainRoughness,
    Effect.GrainSize,
  ],
};

const reconcileOrder = (defaultOrder: string[], order: string[] = []): string[] => {
  const savedOrder = order.filter((id, index) => defaultOrder.includes(id) && order.indexOf(id) === index);
  return [...savedOrder, ...defaultOrder.filter((id) => !savedOrder.includes(id))];
};

/** The sections in the order Customize Panels set; unknown ids are dropped and new sections appended. */
export const getAdjustmentSectionOrder = (order?: string[]): string[] =>
  reconcileOrder(Object.keys(ADJUSTMENT_SECTIONS), order);

export const withAdjustmentLayout = (settings: AppSettings, changes: Partial<AdjustmentLayout>): AppSettings => ({
  ...settings,
  adjustmentLayout: { ...settings.adjustmentLayout, ...changes },
});

export interface AdjustmentSectionTool {
  id: string;
  label: string;
}

/** The tone mapper block: in Light, but under no eye (the Basic eye never hid it either). */
export const TONE_MAPPER_TOOL = 'toneMapper';

/** The blocks inside each section, in their default order; Curves is a single block. */
export const ADJUSTMENT_SECTION_TOOLS: Record<string, Array<AdjustmentSectionTool>> = {
  light: [
    { id: 'profile', label: 'adjustments.profile.title' },
    { id: 'blackAndWhite', label: 'adjustments.color.blackAndWhite' },
    { id: TONE_MAPPER_TOOL, label: 'adjustments.basic.toneMapper' },
    { id: 'whiteBalance', label: 'adjustments.color.whiteBalance' },
    { id: 'tone', label: 'modals.copyPaste.groups.tone' },
    { id: 'presence', label: 'adjustments.details.presence' },
  ],
  color: [
    { id: 'colorPresence', label: 'adjustments.color.presence' },
    { id: 'hue', label: 'adjustments.color.hue' },
    { id: 'colorMixer', label: 'adjustments.color.colorMixer' },
    { id: 'colorCalibration', label: 'adjustments.color.calibration.title' },
  ],
  look: [{ id: 'colorGrading', label: 'adjustments.color.colorGrading' }],
  lightAtmosphere: [
    { id: 'relight', label: 'adjustments.effects.relight' },
    { id: 'fog', label: 'adjustments.effects.fog' },
    { id: 'glow', label: 'adjustments.effects.glow' },
    { id: 'halation', label: 'adjustments.effects.halation' },
    { id: 'lightFlares', label: 'adjustments.effects.lightFlares' },
  ],
  blur: [
    { id: 'lensBlur', label: 'adjustments.effects.lensBlur' },
    { id: 'motionBlur', label: 'adjustments.effects.motionBlur' },
    { id: 'gaussianBlur', label: 'adjustments.effects.gaussianBlur' },
  ],
  detail: [
    { id: 'sharpening', label: 'adjustments.details.sharpening' },
    { id: 'noiseReduction', label: 'adjustments.details.noiseReduction' },
    { id: 'aiDenoise', label: 'adjustments.details.aiDenoise' },
    { id: 'superResolution', label: 'adjustments.details.superResolution' },
  ],
  finish: [
    { id: 'vignette', label: 'adjustments.effects.vignette' },
    { id: 'grain', label: 'adjustments.effects.grain' },
  ],
};

/** The Lens & Geometry panel: not an Adjustments section, but its chromatic aberration block can be a favourite. */
export const LENS_GEOMETRY_SECTION = 'lensGeometry';

/** Every tool block by where it is shown: the Adjustments sections, and Lens & Geometry. */
const TOOLS_BY_SECTION: Record<string, Array<AdjustmentSectionTool>> = {
  ...ADJUSTMENT_SECTION_TOOLS,
  [LENS_GEOMETRY_SECTION]: [{ id: 'chromaticAberration', label: 'adjustments.details.chromaticAberration' }],
};

/**
 * The section eyes saved before `1.66.0` and the tool groups each one hid; a group without its
 * own key follows its old eye. Mirrors `LEGACY_VISIBILITY_GROUPS` in `adjustment_utils.rs`, which
 * the render reads.
 */
const LEGACY_VISIBILITY_GROUPS: Record<string, Array<string>> = {
  basic: ['tone'],
  curves: ['curves'],
  color: ['blackAndWhite', 'whiteBalance', 'colorPresence', 'hue', 'colorGrading', 'colorMixer', 'colorCalibration'],
  details: ['presence', 'sharpening', 'noiseReduction', 'aiDenoise', 'superResolution', 'chromaticAberration'],
  effects: [
    'glow',
    'halation',
    'lightFlares',
    'lensBlur',
    'relight',
    'fog',
    'lut',
    'gaussianBlur',
    'motionBlur',
    'vignette',
    'grain',
  ],
};

const LEGACY_EYE_OF_GROUP: Record<string, string> = Object.fromEntries(
  Object.entries(LEGACY_VISIBILITY_GROUPS).flatMap(([legacy, groups]) => groups.map((group) => [group, legacy])),
);

/** Whether a tool group's eye is on: its own key, else the old section eye that covered it, else shown. */
export const isGroupVisible = (visibility: SectionVisibility | undefined, group: string): boolean =>
  visibility?.[group] ?? visibility?.[LEGACY_EYE_OF_GROUP[group]] ?? true;

/** How much larger than the photo an edit renders: 2 with Super Resolution on. Mirrors `ai_upscale::factor`. */
export const getUpscaleFactor = (adjustments: Adjustments): number =>
  adjustments.aiUpscaleEnabled && isGroupVisible(adjustments.sectionVisibility, 'superResolution') ? 2 : 1;

/** The tool groups a section's eye switches (Curves is one group; the tone mapper is under no eye). */
export const getSectionGroups = (section: string): Array<string> =>
  TOOLS_BY_SECTION[section]
    ? TOOLS_BY_SECTION[section].map((tool) => tool.id).filter((id) => id !== TONE_MAPPER_TOOL)
    : [section];

export type SectionEye = 'on' | 'off' | 'partial';

/** A section's eye: on or off when its groups agree, partial when they differ (only from an older edit). */
export const getSectionEye = (visibility: SectionVisibility | undefined, section: string): SectionEye => {
  const shown = getSectionGroups(section).map((group) => isGroupVisible(visibility, group));
  if (shown.every(Boolean)) return 'on';
  return shown.some(Boolean) ? 'partial' : 'off';
};

/** The tool groups of a section whose eye is off, while the section's eye is partial. */
export const getHiddenSectionGroups = (visibility: SectionVisibility | undefined, section: string): Array<string> =>
  getSectionGroups(section).filter((group) => !isGroupVisible(visibility, group));

/** Switches every tool group of a section on or off. */
export const withSectionVisible = (
  visibility: SectionVisibility,
  section: string,
  isVisible: boolean,
): SectionVisibility => ({
  ...visibility,
  ...Object.fromEntries(getSectionGroups(section).map((group) => [group, isVisible])),
});

/** The eye click: an on section goes off; an off or partly off one turns all its tools on. */
export const withSectionEyeToggled = (visibility: SectionVisibility, section: string): SectionVisibility =>
  withSectionVisible(visibility, section, getSectionEye(visibility, section) !== 'on');

export const ADJUSTMENT_TOOLS_BY_ID: Record<string, AdjustmentSectionTool & { section: string }> = Object.fromEntries(
  Object.entries(TOOLS_BY_SECTION).flatMap(([section, tools]) => tools.map((tool) => [tool.id, { ...tool, section }])),
);

/** A section's blocks in the order Customize Panels set; unknown ids are dropped and new blocks appended. */
export const getAdjustmentToolOrder = (section: string, toolOrder?: Record<string, string[]>): string[] =>
  reconcileOrder(
    (ADJUSTMENT_SECTION_TOOLS[section] ?? []).map((tool) => tool.id),
    toolOrder?.[section],
  );
