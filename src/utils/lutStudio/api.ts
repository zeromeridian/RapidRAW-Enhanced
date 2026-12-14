// Typed wrappers around LUT Studio's Rust commands (`src-tauri/src/lut_studio/mod.rs`), adapted from
// Huebend's `ui/src/api.ts` (`src-tauri/crates/lut_studio/SOURCE.md`). The UI never computes colour; it
// edits project JSON, asks the core to bake the look, and draws what the core returns. The types
// `model.ts` (copied unchanged) imports are kept as Huebend has them.

import { invoke } from '@tauri-apps/api/core';
import { Invokes } from '../../components/ui/AppProperties';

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

export interface Lattice {
  size: number;
  /** RGB float32 triplets, red fastest. */
  data: Float32Array;
}

/** A preview photo as ThisIsRAW feeds it to a LUT (`render.rs`). */
export interface Photo {
  width: number;
  height: number;
  /** RGBA, 0–1, top row first. */
  pixels: Float32Array;
  /** The photo's edit uses Black & White, Zone tints, grain or a mask blend mode, which run after the LUT
   *  and so are missing from the preview. */
  usesStepsAfterLut: boolean;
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

export async function bake(project: Project, size: number): Promise<Lattice> {
  const buf = await invoke<ArrayBuffer>(Invokes.LutStudioBake, { project, size });
  const n = new DataView(buf).getUint32(0, true);
  return { size: n, data: new Float32Array(buf, 4, n * n * n * 3) };
}

/** The photo at `path` through its edit up to the LUT; `activeAdjustments` is Develop's edit when `path` is
 *  the photo open there, which may not be saved yet. */
export async function renderPhoto(path: string, activeAdjustments: unknown): Promise<Photo> {
  const buf = await invoke<ArrayBuffer>(Invokes.LutStudioRenderPhoto, { path, activeAdjustments });
  const view = new DataView(buf);
  const width = view.getUint32(0, true);
  const height = view.getUint32(4, true);
  const values = new Uint16Array(buf, 12, width * height * 4);
  const pixels = new Float32Array(values.length);
  for (let i = 0; i < values.length; i++) pixels[i] = values[i] / 65535;
  return { width, height, pixels, usesStepsAfterLut: view.getUint32(8, true) === 1 };
}
