// Typed wrappers around LUT Studio's Rust commands (`src-tauri/src/lut_studio/mod.rs`), adapted from
// Huebend's `ui/src/api.ts` (`src-tauri/crates/lut_studio/SOURCE.md`). The UI never computes colour; it
// edits project JSON, asks the core to bake the look, and draws what the core returns. The types
// `model.ts` (copied unchanged) imports are kept as Huebend has them.

import { invoke } from '@tauri-apps/api/core';
import { Invokes } from '../../components/ui/AppProperties';

/** The lattice sizes a LUT exports at. */
export const EXPORT_SIZES = [17, 33, 65] as const;

export type Params = Record<string, unknown>;

/** A layer object as stored in the project (Huebend's docs/FORMAT.md). */
export interface Layer {
  type: string;
  id: string;
  name: string;
  enabled: boolean;
  opacity: number;
  params: Params;
  [key: string]: unknown;
}

/** The base cube (FORMAT.md, "base"). In the UI's copy, `embedded` is `""` for an embedded base: the core
 *  holds the data (keyed by `sha256`) and writes it back on save, so it never crosses IPC. */
export interface Base {
  kind: 'none' | 'cube';
  path?: string | null;
  sha256?: string | null;
  embedded?: string | null;
  [key: string]: unknown;
}

/** A `.lutproj` project. Only the fields the UI edits are typed; every other field is passed back to the
 *  core unchanged. */
export interface Project {
  format: string;
  version: number;
  name: string;
  base: Base;
  /** Layers applied before the base cube (only with a base). */
  pre: Layer[];
  /** Layers applied after the base cube (all layers, without one). */
  layers: Layer[];
  intensity: number;
  export: { size: number; title: string; interp: string; [key: string]: unknown };
  preview: { images: string[]; [key: string]: unknown };
  /** Reference stills for matching (FORMAT.md, "references"). */
  references?: Reference[];
  [key: string]: unknown;
}

/** A reference still and the group (look) it belongs to. */
export interface Reference {
  path: string;
  group: string;
  [key: string]: unknown;
}

export interface Opened {
  path: string;
  project: Project;
  unknown_keys: string[];
}

/** Export LUT: written, or a LUT of that name is already in the group and nothing was written. */
export type ExportOutcome =
  { status: 'exported'; path: string; warnings: string[] } | { status: 'exists'; path: string };

/** A TIR recipe imported as one layer (`model.ts`'s `addImportedRecipe`). */
export interface ImportedRecipe {
  layer: Layer;
  name: string;
  export_size: number;
  recipe_size: number;
  warnings: string[];
}

/** A `.cube` file read for use as the base (`model.ts`'s `setBase`). */
export interface ImportedBase {
  base: Base;
  size: number;
  title: string | null;
  warnings: string[];
}

/** Whether the base cube is there and unchanged. */
export interface BaseStatus {
  state: 'none' | 'ok' | 'missing' | 'changed' | 'error';
  /** Empty when `ok` or `none`. */
  message: string;
  size: number | null;
  title: string | null;
  embedded: boolean;
  /** The file's hash now, when it differs from the stored one. */
  found_sha256: string | null;
}

/** How large a colour difference (ΔE) looks (`decomposing.rs`). */
export type Difference = 'none' | 'barely' | 'slight' | 'noticeable' | 'large';

/** How much of a cube the sliders explain (`decomposing.rs`). */
export type Explained = 'all' | 'almostAll' | 'most' | 'broadShape' | 'roughOutline';

/** Turn into sliders: the project with the base replaced by a Grade and its leftover, or why the cube is
 *  kept. */
export type DecomposeView =
  | {
      kind: 'fits';
      project: Project;
      grade_id: string;
      residual_id: string;
      explained: Explained;
      /** 0.05–1, for a bar. */
      share: number;
      grade_mean: number;
      grade_max: number;
      alone: Difference;
      chain_max: number;
      chain: Difference;
      residual_size: number;
      nonlinear: boolean;
    }
  | { kind: 'doesNotFit'; size: number; max: number; limit: number };

export interface Lattice {
  size: number;
  /** RGB float32 triplets, red fastest. */
  data: Float32Array;
}

/** What the steps after the LUT (Black & White, Zone tints, grain, mask blend modes) read for a preview photo,
 *  besides the colour through the LUT (`render.rs`, `preview_bytes`); each plane is the photo's size, top row
 *  first. */
export interface AfterLut {
  /** `afterLut.glsl`'s `AfterLut`, laid out as its uniform block. */
  settings: Uint8Array;
  /** The blend backdrop, RGB, 0–65535; present when a mask has a blend mode. */
  backdrop: Uint16Array | null;
  /** The photo's and the profile's Zone smoothing factors, RG, as `SampleProbe::ZoneSmoothing` stores them. */
  smoothing: Uint16Array | null;
  /** One influence plane (0–255) per mask the settings list. */
  masks: Uint8Array[];
}

/** A photo as ThisIsRAW feeds it to a LUT (`render.rs`). */
export interface Photo {
  width: number;
  height: number;
  /** RGBA, 0–1, top row first. */
  pixels: Float32Array;
  /** The steps after the LUT, for a preview photo whose edit has any. */
  afterLut: AfterLut | null;
}

export type LayerDefaults = { tirRecipe: Params; grade: Params };

/** Where a point's colour was picked: a preview photo's path, or "" for the test chart; x, y are 0–1 from
 *  the top left. */
export interface PickedAt {
  image: string;
  x: number;
  y: number;
}

/** One point of a `points` layer (FORMAT.md, "points"). */
export interface Point {
  src: [number, number, number];
  shift: { h: number; c: number; l: number };
  radius: number;
  enabled: boolean;
  at?: PickedAt;
  [key: string]: unknown;
}

/** A colour picked on a photo, as the layer sees it. */
export interface Picked {
  rgb: [number, number, number];
  rgb8: [number, number, number];
}

/** What the points list shows for one point (from the core). */
export interface PointView {
  src_hex: string;
  src8: [number, number, number];
  result_hex: string;
  /** Share of the radius's reach the move uses; above 1 it is cut short. */
  used: number;
  /** The smallest radius that fits the move (0–1 units). */
  fitting_radius: number;
}

/** A colour named as codes (`words.rs`); `hue` is an HSL band (`red` … `magenta`). */
export type ColourName =
  | { kind: 'grey'; tone: 'nearBlack' | 'darkGrey' | 'midGrey' | 'lightGrey' | 'nearWhite' }
  | { kind: 'hue'; hue: string; lightness: 'dark' | 'mid' | 'light'; muted: boolean };

/** Which banding check path a spike is on (`points.rs`). */
export type BandingPath = 'greyRamp' | 'hueSaturated' | 'hueMuted' | 'hueDark';

/** The banding check's result: `spikes` places, the strongest on `path` near the input colour `at8`. */
export interface BandingView {
  spikes: number;
  path: BandingPath;
  at8: [number, number, number];
  at_name: ColourName;
}

/** A zone tint as a wheel sets it: strength 0–100 (below 1 neutral) and its HSL band. */
export interface Tint {
  strength: number;
  hue: string;
}

/** A band's typical colour: hue (degrees), colour (×100), and the band it leans towards, or null when true. */
export interface BandColour {
  hue: number;
  colour: number;
  leaning: string | null;
}

/** One line of a match report (`matching.rs`): the references, the photos now and with the suggestion. */
export interface MatchRow<T> {
  /** A zone (`shadows`…), band (`red`…) or measure (`colourPeak`, `black`, `middle`, `white`). */
  label: string;
  target: T | null;
  before: T | null;
  after: T | null;
  /** Whether the suggestion comes close to the references; null when not fitted. */
  close: boolean | null;
  /** The references disagree on it, so it counted for half. */
  low_confidence: boolean;
  fitted: boolean;
}

/** A reference match: the suggested Grade layer's params and the report. */
export interface MatchView {
  group: string;
  params: Params;
  report: { tints: MatchRow<Tint>[]; bands: MatchRow<BandColour>[]; overall: MatchRow<number>[] };
  score_before: number;
  score_after: number;
  /** No preview photo could be used: only the tints were matched, against neutral greys. */
  neutral_source: boolean;
  references: number;
  photos: number;
  /** File names of references that couldn't be rendered. */
  skipped: string[];
  millis: number;
}

/** How a match ended. */
export type MatchOutcome =
  | ({ kind: 'matched' } & MatchView)
  | { kind: 'noReferences' }
  | { kind: 'unreadable'; skipped: string[] }
  | { kind: 'clipped'; name: string }
  | { kind: 'stopped' };

/** Test colours and what the exported cube gives for them (sampled as ThisIsRAW samples it), for Check
 *  Accuracy. */
export interface CheckTargets {
  width: number;
  height: number;
  /** The exported cube's size. */
  size: number;
  /** 8-bit RGBA, row by row from the top. */
  inputs: Uint8Array;
  /** Expected RGB per input. */
  expected: Float32Array;
}

export const newProject = (name: string) => invoke<Project>(Invokes.LutStudioNewProject, { name });

export const openProject = (path: string) => invoke<Opened>(Invokes.LutStudioOpenProject, { path });

/** Saves to `path` (`.lutproj` added when missing); resolves to the path saved to. */
export const saveProject = (project: Project, path: string) =>
  invoke<string>(Invokes.LutStudioSaveProject, { project, path });

/** Writes `<name>.cube` and its project into `group` of the LUT folder (`''`: the folder itself). */
export const exportLut = (project: Project, name: string, group: string, overwrite: boolean) =>
  invoke<ExportOutcome>(Invokes.LutStudioExportLut, { project, name, group, overwrite });

export const layerDefaults = () => invoke<LayerDefaults>(Invokes.LutStudioLayerDefaults);

export const baseStatus = (project: Project) => invoke<BaseStatus>(Invokes.LutStudioBaseStatus, { project });

/** Reads a `.cube` file for use as the base (linked). */
export const readBaseCube = (path: string) => invoke<ImportedBase>(Invokes.LutStudioReadBaseCube, { path });

export const decomposeBase = (project: Project) => invoke<DecomposeView>(Invokes.LutStudioDecomposeBase, { project });

/** The project saved beside an exported cube, if it has one. */
export const siblingProject = (cubePath: string) =>
  invoke<string | null>(Invokes.LutStudioSiblingProject, { cubePath });

const lattice = (buf: ArrayBuffer): Lattice => {
  const n = new DataView(buf).getUint32(0, true);
  return { size: n, data: new Float32Array(buf, 4, n * n * n * 3) };
};

export const bake = async (project: Project, size: number) =>
  lattice(await invoke<ArrayBuffer>(Invokes.LutStudioBake, { project, size }));

/** "Show where it applies": the layer's tone range as a lattice, white where the layer applies fully. */
export const bakeRange = async (project: Project, layerId: string, size: number) =>
  lattice(await invoke<ArrayBuffer>(Invokes.LutStudioBakeRange, { project, layerId, size }));

/** Show Area: the look with the colours point `index` doesn't change drawn darker. */
export const bakeArea = async (project: Project, layerId: string, index: number, size: number) =>
  lattice(await invoke<ArrayBuffer>(Invokes.LutStudioBakeArea, { project, layerId, index, size }));

/** The colour a points layer sees, from RGB pixels (0–1) of the 16-bit preview photo around a spot. */
export const pointPick = (project: Project, layerId: string, pixels: number[]) =>
  invoke<Picked>(Invokes.LutStudioPointPick, { project, layerId, pixels });

export const pointInfo = (project: Project, layerId: string) =>
  invoke<PointView[]>(Invokes.LutStudioPointInfo, { project, layerId });

/** 8-bit sRGB colours named, as codes. */
export const colourNames = (colours: [number, number, number][]) =>
  invoke<ColourName[]>(Invokes.LutStudioColourNames, { colours });

export const bandingCheck = (project: Project) => invoke<BandingView>(Invokes.LutStudioBandingCheck, { project });

export async function checkTargets(project: Project): Promise<CheckTargets> {
  const buf = await invoke<ArrayBuffer>(Invokes.LutStudioCheckTargets, { project });
  const view = new DataView(buf);
  const width = view.getUint32(0, true);
  const height = view.getUint32(4, true);
  const n = width * height;
  return {
    width,
    height,
    size: view.getUint32(8, true),
    inputs: new Uint8Array(buf, 12, n * 4),
    expected: new Float32Array(buf, 12 + n * 4, n * 3),
  };
}

/** A tone range's weight at lightness 0, 2, …, 100. */
export const rangeCurve = (range: [number, number, number, number]) =>
  invoke<number[]>(Invokes.LutStudioRangeCurve, { range });

/** `count` samples (0–1) of the curve through `points` (0–255), as the core applies it. */
export const curveSamples = (points: [number, number][], count: number) =>
  invoke<number[]>(Invokes.LutStudioCurveSamples, { points, count });

/** CSS colours of the Grade wheels' OKLab hue ring, hue 0 first. */
export const wheelRing = (count: number) => invoke<string[]>(Invokes.LutStudioWheelRing, { count });

/** The photo at `path` through its edit up to the LUT; `activeAdjustments` is Develop's edit when `path` is
 *  the photo open there, which may not be saved yet. */
export const renderPhoto = async (path: string, activeAdjustments: unknown) =>
  previewPhotoFrom(await invoke<ArrayBuffer>(Invokes.LutStudioRenderPhoto, { path, activeAdjustments }));

let chartRequest: Promise<Photo> | null = null;

/** The built-in test chart, as a preview photo; it never changes, so it is made once. */
export function testChart(): Promise<Photo> {
  chartRequest ??= invoke<ArrayBuffer>(Invokes.LutStudioTestChart)
    .then(photoFrom)
    .catch((err) => {
      chartRequest = null;
      throw err;
    });
  return chartRequest;
}

/** Tells the core whether the project has unsaved changes, for macOS Quit (`quit.rs`). */
export const setUnsaved = (unsaved: boolean) => invoke<void>(Invokes.LutStudioSetUnsaved, { unsaved });

/** A reference still finished with its whole look, as a match measures it. */
export const renderReference = async (path: string) =>
  photoFrom(await invoke<ArrayBuffer>(Invokes.LutStudioRenderReference, { path }));

/** Develop's open photo and its edit (which may not be saved yet), for renders of the preview photos. */
export interface ActiveEdit {
  activePath: string | null;
  activeAdjustments: unknown;
}

/** Matches `group`'s references, with the preview photos through the current layers. */
export const matchReferences = (project: Project, group: string, lockTone: boolean, active: ActiveEdit) =>
  invoke<MatchOutcome>(Invokes.LutStudioMatchReferences, { project, group, lockTone, ...active });

/** Stops the running match; it ends as `stopped`. */
export const cancelMatch = () => invoke<void>(Invokes.LutStudioCancelMatch);

/** Each preview photo, small, now and with the suggestion. */
export async function matchStrip(project: Project, params: Params, active: ActiveEdit): Promise<[Photo, Photo][]> {
  const buf = await invoke<ArrayBuffer>(Invokes.LutStudioMatchStrip, { project, params, ...active });
  const pairs: [Photo, Photo][] = [];
  let at = 4;
  for (let i = new DataView(buf).getUint32(0, true); i > 0; i--) {
    const now = photoFrom(buf, at);
    at += photoBytes(now);
    const then = photoFrom(buf, at);
    at += photoBytes(then);
    pairs.push([now, then]);
  }
  return pairs;
}

/** A photo's size in `render.rs`'s 16-bit format. */
const photoBytes = (photo: Photo) => 8 + photo.width * photo.height * 8;

/** A photo from `render.rs`'s 16-bit format, starting `at` bytes into `buf`. */
function photoFrom(buf: ArrayBuffer, at = 0): Photo {
  const view = new DataView(buf, at);
  const width = view.getUint32(0, true);
  const height = view.getUint32(4, true);
  const values = new Uint16Array(buf, at + 8, width * height * 4);
  const pixels = new Float32Array(values.length);
  for (let i = 0; i < values.length; i++) pixels[i] = values[i] / 65535;
  return { width, height, pixels, afterLut: null };
}

/** `preview_bytes`' flags. */
const ANY_STEP = 1;
const HAS_BACKDROP = 2;
const HAS_SMOOTHING = 4;

/** A preview photo (`render.rs`, `preview_bytes`): the photo, then what its steps after the LUT read. */
function previewPhotoFrom(buf: ArrayBuffer): Photo {
  const photo = photoFrom(buf);
  let at = photoBytes(photo);
  const view = new DataView(buf, at);
  const flags = view.getUint32(0, true);
  const maskCount = view.getUint32(4, true);
  const settingsLength = view.getUint32(8, true);
  at += 16;
  if (!(flags & ANY_STEP)) return photo;
  const settings = new Uint8Array(buf, at, settingsLength);
  at += settingsLength;
  const pixelCount = photo.width * photo.height;
  const plane = (channels: number) => {
    const values = new Uint16Array(buf, at, pixelCount * channels);
    at += values.byteLength;
    return values;
  };
  const backdrop = flags & HAS_BACKDROP ? plane(3) : null;
  const smoothing = flags & HAS_SMOOTHING ? plane(2) : null;
  const masks = Array.from({ length: maskCount }, () => {
    const values = new Uint8Array(buf, at, pixelCount);
    at += pixelCount;
    return values;
  });
  return { ...photo, afterLut: { settings, backdrop, smoothing, masks } };
}
