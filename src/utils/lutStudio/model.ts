// Project editing helpers: reading layer params with the core's defaults,
// writing them immutably, and creating layers. No colour maths here.

import type { ImportedBase, ImportedRecipe, Layer, LayerDefaults, Params, PickedAt, Point, Project, Reference } from "./api";

export type Path = (string | number)[];

export function getIn(obj: unknown, path: Path): unknown {
  let cur = obj;
  for (const key of path) {
    if (cur === null || typeof cur !== "object") return undefined;
    cur = (cur as Record<string | number, unknown>)[key];
  }
  return cur;
}

/** A copy of `obj` with `value` at `path`; missing objects are created. */
export function setIn<T>(obj: T, path: Path, value: unknown): T {
  if (path.length === 0) return value as T;
  const [key, ...rest] = path;
  const base: Record<string | number, unknown> = Array.isArray(obj)
    ? ([...obj] as unknown as Record<number, unknown>)
    : { ...((obj as Record<string, unknown>) ?? {}) };
  base[key] = setIn(base[key], rest, value);
  return base as T;
}

/** A param's value: the layer's own if set, else the core's default. */
export function param(layer: Layer, defaults: LayerDefaults, path: Path): unknown {
  const own = getIn(layer.params, path);
  if (own !== undefined) return own;
  return getIn(defaults[layer.type as keyof LayerDefaults], path);
}

export function isDefault(layer: Layer, defaults: LayerDefaults, path: Path): boolean {
  const d = getIn(defaults[layer.type as keyof LayerDefaults], path);
  return JSON.stringify(param(layer, defaults, path)) === JSON.stringify(d);
}

export const LAYER_LABEL: Record<string, string> = { grade: "Grade", tirRecipe: "TIR recipe", points: "Point edits", residual: "Leftover" };

// ------------------------------------------------------------ leftovers

/** A decomposed cube's leftover (FORMAT.md "residual"): locked, tied to
 *  the layer named in `params.of`, and kept right under it. */
export const isLeftover = (l: Layer | null | undefined): boolean => l?.type === "residual";

/** The layer a leftover is tied to. */
export function tiedTo(p: Project, l: Layer): Layer | null {
  return isLeftover(l) && typeof l.params.of === "string" ? findLayer(p, l.params.of) : null;
}

/** A leftover's lattice size, from its data's length (float32 RGB,
 *  base64); null when it can't tell. */
export function leftoverSize(l: Layer): number | null {
  const data = l.params.data;
  if (typeof data !== "string" || !data) return null;
  const pad = data.endsWith("==") ? 2 : data.endsWith("=") ? 1 : 0;
  const count = ((data.length / 4) * 3 - pad) / 12;
  const n = Math.round(Math.cbrt(count));
  return n * n * n === count ? n : null;
}

/** The list split into rows that move together: a layer and the
 *  leftovers right under it that are tied to it. `null` is the base row. */
function blocks(seq: (Layer | null)[]): (Layer | null)[][] {
  const out: (Layer | null)[][] = [];
  for (const l of seq) {
    const last = out[out.length - 1];
    if (l && isLeftover(l) && last?.[0] && l.params.of === last[0].id) last.push(l);
    else out.push([l]);
  }
  return out;
}

/** Ids of the rows that move and delete with layer `id`: itself and its
 *  leftovers. */
export function blockOf(p: Project, id: string): string[] {
  const b = blocks(allLayers(p)).find((x) => x[0]?.id === id);
  return b ? b.map((l) => l!.id) : [id];
}

export type NewLayerType = "grade" | "tirRecipe" | "points";

/** Blend modes (docs/FORMAT.md, "Layers"): how a layer's result combines
 *  with what it got, before opacity. */
export const BLENDS = [
  { value: "normal", label: "Normal", hint: "" },
  { value: "luminosity", label: "Luminosity", hint: "Only this layer's lightness change is used; colours keep their hue and strength." },
  { value: "color", label: "Colour", hint: "Only this layer's hue and colour change is used; lightness stays as it was." },
  { value: "hue", label: "Hue", hint: "Only this layer's hue change is used; lightness and colour strength stay as they were." },
  { value: "saturation", label: "Saturation", hint: "Only this layer's colour-strength change is used; hue and lightness stay as they were, and greys stay grey." },
] as const;

export const blendInfo = (l: Layer) => BLENDS.find((b) => b.value === blendOf(l))!;
export type BlendMode = (typeof BLENDS)[number]["value"];

export const blendOf = (l: Layer): BlendMode => (BLENDS.some((b) => b.value === l.blend) ? (l.blend as BlendMode) : "normal");

/** Sets a layer's blend mode; normal (the default) removes the key. */
export function setBlend(p: Project, id: string, blend: BlendMode): Project {
  const cur = [...(p.pre ?? []), ...p.layers].find((l) => l.id === id);
  if (!cur || blendOf(cur) === blend) return p;
  return mapLayer(p, id, (l) => {
    const { blend: _old, ...rest } = l;
    return (blend === "normal" ? rest : { ...rest, blend }) as Layer;
  });
}

/** A tone range (FORMAT.md "range"): fade in from [0] to [1], full to [2],
 *  faded out by [3], on OKLab L × 100 of what reaches the layer. */
export type Range = [number, number, number, number];
export type RangePreset = "all" | "shadows" | "midtones" | "highlights" | "custom";

export const ALL_RANGE: Range = [0, 0, 100, 100];
export const RANGE_PRESETS: { value: Exclude<RangePreset, "custom">; label: string; range: Range }[] = [
  { value: "all", label: "All", range: ALL_RANGE },
  { value: "shadows", label: "Shadows", range: [0, 0, 30, 55] },
  { value: "midtones", label: "Midtones", range: [25, 45, 70, 90] },
  { value: "highlights", label: "Highlights", range: [60, 80, 100, 100] },
];

const validRange = (v: unknown): v is Range =>
  Array.isArray(v) &&
  v.length === 4 &&
  v.every((x) => typeof x === "number" && x >= 0 && x <= 100) &&
  v[0] <= v[1] &&
  v[1] <= v[2] &&
  v[2] <= v[3];

/** A layer's range; all tones when it has none (or an invalid one). */
export const rangeOf = (l: Layer): Range => (validRange(l.range) ? ([...l.range] as Range) : ALL_RANGE);

export const isAllRange = (r: Range) => r[1] <= 0 && r[2] >= 100;

/** The preset a range equals, else custom. */
export function presetOf(r: Range): RangePreset {
  if (isAllRange(r)) return "all";
  return RANGE_PRESETS.find((p) => p.range.every((v, i) => v === r[i]))?.value ?? "custom";
}

/** Sets a layer's tone range; all tones removes the key. */
export function setRange(p: Project, id: string, range: Range): Project {
  const cur = allLayers(p).find((l) => l.id === id);
  if (!cur || !validRange(range)) return p;
  const old = rangeOf(cur);
  if (old.every((v, i) => v === range[i]) || (isAllRange(old) && isAllRange(range))) return p;
  return mapLayer(p, id, (l) => {
    const { range: _old, ...rest } = l;
    return (isAllRange(range) ? rest : { ...rest, range: [...range] }) as Layer;
  });
}

/** Moves handle `i` of a range to `x` (rounded, 0–100), kept between its
 *  neighbours so the range stays in order. */
export function moveRangeHandle(r: Range, i: number, x: number): Range {
  const lo = i === 0 ? 0 : r[i - 1];
  const hi = i === 3 ? 100 : r[i + 1];
  const next = [...r] as Range;
  next[i] = Math.min(hi, Math.max(lo, Math.round(x)));
  return next;
}

/** The handle a drag from handle `i` moves: of the handles stacked at its
 *  position, the last when dragging right and the first when dragging
 *  left, so a stack (such as both ends of All) can always be pulled apart. */
export function rangeHandleToMove(r: Range, i: number, right: boolean): number {
  let j = i;
  if (right) while (j < 3 && r[j + 1] === r[i]) j++;
  else while (j > 0 && r[j - 1] === r[i]) j--;
  return j;
}

/** An inner edge narrower than this counts as hard (may band). */
export const HARD_EDGE = 3;

/** True when the range has an inner edge with (almost) no fade. */
export function hasHardEdge(r: Range): boolean {
  const lo = r[1] > 0 && r[1] - r[0] < HARD_EDGE;
  const hi = r[2] < 100 && r[3] - r[2] < HARD_EDGE;
  return lo || hi;
}

/** What the layer list shows for a range: "" for all tones. */
export function rangeLabel(l: Layer): string {
  const preset = presetOf(rangeOf(l));
  if (preset === "all") return "";
  return preset === "custom" ? "Custom range" : RANGE_PRESETS.find((p) => p.value === preset)!.label;
}

/** Selection id of the base cube's row in the layer list. */
export const BASE_ID = "__base__";

export const hasBase = (p: Project) => p.base?.kind === "cube";

/** Every layer in the order they apply: pre-base, then post-base. */
export function allLayers(p: Project): Layer[] {
  return [...(p.pre ?? []), ...p.layers];
}

export function findLayer(p: Project, id: string | null): Layer | null {
  return allLayers(p).find((l) => l.id === id) ?? null;
}

export function nextLayerId(project: Project): string {
  const all = allLayers(project);
  const used = new Set(all.map((l) => l.id));
  for (let i = all.length + 1; ; i++) {
    if (!used.has(`l${i}`)) return `l${i}`;
  }
}

export function newLayer(project: Project, type: NewLayerType): Layer {
  const count = allLayers(project).filter((l) => l.type === type).length;
  const base = LAYER_LABEL[type];
  return {
    type,
    id: nextLayerId(project),
    name: count ? `${base} ${count + 1}` : base,
    enabled: true,
    opacity: 1,
    params: (type === "points" ? { points: [] } : {}) as Params,
  };
}

// Project edits. Each returns a new project (or the same object when nothing
// changes, which the undo history treats as "no edit").

export const UNTITLED = "Untitled look";
export const PHOTO_EXT = /\.(jpe?g|png|tiff?|hei[cf]|hif)$/i;

function mapLayer(p: Project, id: string, change: (l: Layer) => Layer): Project {
  const map = (list: Layer[]) => (list.some((l) => l.id === id) ? list.map((l) => (l.id === id ? change(l) : l)) : list);
  return { ...p, pre: map(p.pre ?? []), layers: map(p.layers) };
}

/** Which list holds a layer. */
function listOf(p: Project, id: string): "pre" | "layers" | null {
  if ((p.pre ?? []).some((l) => l.id === id)) return "pre";
  if (p.layers.some((l) => l.id === id)) return "layers";
  return null;
}

/** Sets one param of a layer. Writing inside a group (a wheel, a band)
 *  starts from the group's current value, so its other keys keep the
 *  core's defaults instead of disappearing. */
export function setParam(p: Project, defaults: LayerDefaults, id: string, path: Path, value: unknown): Project {
  return mapLayer(p, id, (l) => {
    const top = path[0] as string;
    const current = param(l, defaults, [top]);
    return { ...l, params: { ...l.params, [top]: setIn(current, path.slice(1), value) } };
  });
}

export function editLayer(p: Project, id: string, change: (l: Layer) => Layer): Project {
  return mapLayer(p, id, change);
}

export function addLayer(p: Project, type: NewLayerType): { project: Project; id: string } {
  const layer = newLayer(p, type);
  return { project: { ...p, layers: [...p.layers, layer] }, id: layer.id };
}

// ---------------------------------------------------------------- matching

/** The group a reference saved without one belongs to (as the core reads it). */
export const DEFAULT_GROUP = "References";

export const referencesOf = (p: Project): Reference[] =>
  (p.references ?? []).map((r) => ({ ...r, group: r.group || DEFAULT_GROUP }));

/** Groups in the order they first appear, with their sizes; `extra` (a new
 *  group the user has made but not filled yet) is listed too. */
export function groupsOf(p: Project, extra?: string): { name: string; count: number }[] {
  const out: { name: string; count: number }[] = [];
  for (const r of referencesOf(p)) {
    const g = out.find((x) => x.name === r.group);
    if (g) g.count++;
    else out.push({ name: r.group, count: 1 });
  }
  if (extra && !out.some((g) => g.name === extra)) out.push({ name: extra, count: 0 });
  return out;
}

/** A name for a new group: "Look 2", "Look 3"… not in use yet. */
export function newGroupName(p: Project): string {
  const used = new Set(groupsOf(p).map((g) => g.name));
  for (let i = used.size + 1; ; i++) if (!used.has(`Look ${i}`)) return `Look ${i}`;
}

export const referencesIn = (p: Project, group: string) => referencesOf(p).filter((r) => r.group === group);

/** Adds stills to a group, skipping ones it already has. */
export function addReferences(p: Project, group: string, paths: string[]): Project {
  const have = new Set(referencesIn(p, group).map((r) => r.path));
  const add = [...new Set(paths)].filter((x) => !have.has(x)).map((path) => ({ path, group }));
  return add.length ? { ...p, references: [...(p.references ?? []), ...add] } : p;
}

export function removeReference(p: Project, group: string, path: string): Project {
  const refs = p.references ?? [];
  const next = refs.filter((r) => !(r.path === path && (r.group || DEFAULT_GROUP) === group));
  return next.length === refs.length ? p : { ...p, references: next };
}

/** Renames a group; merging into an existing name keeps one copy of each still. */
export function renameGroup(p: Project, from: string, to: string): Project {
  const name = to.trim();
  if (!name || name === from || !(p.references ?? []).some((r) => (r.group || DEFAULT_GROUP) === from)) return p;
  const seen = new Set<string>();
  const next: Reference[] = [];
  for (const r of p.references ?? []) {
    const group = (r.group || DEFAULT_GROUP) === from ? name : r.group || DEFAULT_GROUP;
    const key = `${group}\n${r.path}`;
    if (seen.has(key)) continue;
    seen.add(key);
    next.push({ ...r, group });
  }
  return { ...p, references: next };
}

/** The suggestion as a Grade layer, named after its group. */
export function suggestionLayer(p: Project, group: string, params: Params): Layer {
  return { type: "grade", id: nextLayerId(p), name: `Suggested: ${group}`, enabled: true, opacity: 1, params };
}

/** Adds the suggestion at the end of the layers (after everything it was
 *  matched through). */
export function addSuggestion(p: Project, group: string, params: Params): { project: Project; id: string } {
  const layer = suggestionLayer(p, group, params);
  return { project: { ...p, layers: [...p.layers, layer] }, id: layer.id };
}

/** Swaps a layer with its neighbour; unchanged at either end. With a base
 *  cube, the base sits between the pre and post layers, and moving past it
 *  moves the layer to the other side. */
export function moveLayer(p: Project, id: string, by: number): Project {
  const bs = blocks(rowSeq(p));
  const i = bs.findIndex((b) => b[0]?.id === id);
  const j = i + by;
  if (i < 0 || isLeftover(bs[i][0]) || j < 0 || j >= bs.length) return p;
  [bs[i], bs[j]] = [bs[j], bs[i]];
  return fromSeq(p, bs.flat());
}

/** The rows in order: pre layers, the base (`null`) when there is one,
 *  then the layers. */
function rowSeq(p: Project): (Layer | null)[] {
  return hasBase(p) ? [...(p.pre ?? []), null, ...p.layers] : [...p.layers];
}

function fromSeq(p: Project, seq: (Layer | null)[]): Project {
  if (!hasBase(p)) return { ...p, layers: seq as Layer[] };
  const at = seq.indexOf(null);
  return { ...p, pre: seq.slice(0, at) as Layer[], layers: seq.slice(at + 1) as Layer[] };
}

/** Moves layer `id` to position `to` of the list as shown without it:
 * pre layers, the base cube's row (when there is one), then the layers.
 * A layer dropped above the base becomes a pre layer. One edit, so one
 * undo step per drag. Returns `p` itself when nothing moves. */
export function reorder(p: Project, id: string, to: number): Project {
  const seq = rowSeq(p);
  const from = seq.findIndex((l) => l?.id === id);
  const moved = blocks(seq).find((b) => b[0]?.id === id);
  if (from < 0 || !moved || isLeftover(moved[0])) return p;
  const rest = seq.filter((l) => !moved.includes(l));
  let at = Math.max(0, Math.min(rest.length, Math.round(to)));
  // Never between a layer and its leftover: drop below the leftover.
  while (at > 0 && at < rest.length && isLeftover(rest[at])) at++;
  if (at === from) return p;
  rest.splice(at, 0, ...moved);
  return fromSeq(p, rest);
}

/** Whether `moveLayer(p, id, by)` would move anything. */
export const canMove = (p: Project, id: string, by: number) => moveLayer(p, id, by) !== p;

/** A deep copy placed right after the original, with a fresh id. */
export function duplicateLayer(p: Project, id: string): { project: Project; id: string } | null {
  const key = listOf(p, id);
  if (!key) return null;
  const list = key === "pre" ? p.pre : p.layers;
  const i = list.findIndex((l) => l.id === id);
  const src = list[i];
  // A leftover belongs to one layer; a copy of that layer has none.
  if (isLeftover(src)) return null;
  const copy = { ...structuredClone(src), id: nextLayerId(p), name: `${src.name} copy` };
  const next = [...list];
  next.splice(i + blockOf(p, id).length, 0, copy);
  return { project: { ...p, [key]: next }, id: copy.id };
}

/** Removes a layer, with its leftover if it has one; `selected` is the
 *  row that takes its place in the list (the next layer, else the
 *  previous; the base cube's row when it is the neighbour), or null when
 *  none is left. */
export function deleteLayer(p: Project, id: string): { project: Project; selected: string | null } {
  const key = listOf(p, id);
  if (!key) return { project: p, selected: null };
  const gone = new Set(blockOf(p, id));
  const rows = hasBase(p) ? [...(p.pre ?? []).map((l) => l.id), BASE_ID, ...p.layers.map((l) => l.id)] : p.layers.map((l) => l.id);
  const i = rows.indexOf(id);
  const left = rows.filter((r) => !gone.has(r));
  const project = { ...p, [key]: (key === "pre" ? p.pre : p.layers).filter((l) => !gone.has(l.id)) };
  return { project, selected: left[Math.min(i, left.length - 1)] ?? null };
}

// ------------------------------------------------------------ point edits

/** Slider units to the format's (docs/FORMAT.md, "points"): Colour and
 *  Lightness are −100..100 for chroma ±0.2 and L ±0.3; Radius 2..50 is
 *  0.02..0.5. Hue is degrees in both. */
export const POINT_UNIT = { colour: 0.002, light: 0.003, radius: 0.01 } as const;

/** Rounds away float noise (0.1 × 3 = 0.30000000000000004) before saving. */
export const tidy = (v: number) => Math.round(v * 1e6) / 1e6;

export function pointsOf(layer: Layer | null): Point[] {
  const pts = layer?.params.points;
  return Array.isArray(pts) ? (pts as Point[]) : [];
}

function setPoints(p: Project, layerId: string, change: (pts: Point[]) => Point[]): Project {
  return mapLayer(p, layerId, (l) => ({ ...l, params: { ...l.params, points: change(pointsOf(l)) } }));
}

export function newPoint(src: [number, number, number], at?: PickedAt): Point {
  return { src, shift: { h: 0, c: 0, l: 0 }, radius: 0.1, enabled: true, ...(at ? { at } : {}) };
}

export function addPoint(p: Project, layerId: string, point: Point): { project: Project; index: number } {
  const index = pointsOf(findLayer(p, layerId)).length;
  return { project: setPoints(p, layerId, (pts) => [...pts, point]), index };
}

export function updatePoint(p: Project, layerId: string, index: number, change: (pt: Point) => Point): Project {
  return setPoints(p, layerId, (pts) => pts.map((pt, i) => (i === index ? change(pt) : pt)));
}

export function deletePoint(p: Project, layerId: string, index: number): Project {
  return setPoints(p, layerId, (pts) => pts.filter((_, i) => i !== index));
}

/** A point's shift and radius in slider units. */
export function pointSliders(pt: Point) {
  return {
    hue: pt.shift.h,
    colour: pt.shift.c / POINT_UNIT.colour,
    light: pt.shift.l / POINT_UNIT.light,
    radius: pt.radius / POINT_UNIT.radius,
  };
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Sets one slider of a point (values in slider units). */
export function setPointSlider(pt: Point, key: "hue" | "colour" | "light" | "radius", v: number): Point {
  switch (key) {
    case "hue":
      return { ...pt, shift: { ...pt.shift, h: tidy(clamp(v, -180, 180)) } };
    case "colour":
      return { ...pt, shift: { ...pt.shift, c: tidy(clamp(v, -100, 100) * POINT_UNIT.colour) } };
    case "light":
      return { ...pt, shift: { ...pt.shift, l: tidy(clamp(v, -100, 100) * POINT_UNIT.light) } };
    case "radius":
      return { ...pt, radius: tidy(clamp(v, 2, 50) * POINT_UNIT.radius) };
  }
}

/** Pixels per slider unit when dragging a marker. */
export const DRAG_PER_PX = { hue: 0.5, colour: 0.5, light: 0.5 } as const;

/** A marker drag of (dx, dy) pixels from `start`: sideways = hue, up =
 *  more colour, or with shift up = lighter. */
export function dragPoint(start: Point, dx: number, dy: number, shift: boolean): Point {
  const s = pointSliders(start);
  const moved = setPointSlider(start, "hue", s.hue + dx * DRAG_PER_PX.hue);
  return shift
    ? setPointSlider(moved, "light", s.light - dy * DRAG_PER_PX.light)
    : setPointSlider(moved, "colour", s.colour - dy * DRAG_PER_PX.colour);
}

/** The RGB values of a 5 × 5 patch around (x, y) (0–1) of an RGBA image
 *  (bytes, or floats), clipped at its edges. Only copies values: the core
 *  averages them. */
export function patchAround(pixels: ArrayLike<number>, width: number, height: number, x: number, y: number, size = 5): number[] {
  const cx = clamp(Math.floor(x * width), 0, width - 1);
  const cy = clamp(Math.floor(y * height), 0, height - 1);
  const h = Math.floor(size / 2);
  const out: number[] = [];
  for (let j = cy - h; j <= cy + h; j++) {
    for (let i = cx - h; i <= cx + h; i++) {
      if (i < 0 || j < 0 || i >= width || j >= height) continue;
      const o = (j * width + i) * 4;
      out.push(pixels[o], pixels[o + 1], pixels[o + 2]);
    }
  }
  return out;
}

/** The file name without folder or extension. */
export function fileStem(path: string): string {
  const name = path.split(/[\\/]/).pop() ?? path;
  return name.replace(/\.[^.]+$/, "");
}

/** Sets (or replaces) the base cube. A replaced base stays embedded if it
 *  was; a fresh project (untitled, no layers, no base) takes the file's
 *  name. */
export function setBase(p: Project, imp: ImportedBase): Project {
  const embedded = hasBase(p) && p.base.embedded != null ? "" : null;
  const fresh = !hasBase(p) && allLayers(p).length === 0 && p.name === UNTITLED;
  const name = fileStem(imp.base.path ?? "") || UNTITLED;
  return {
    ...p,
    ...(fresh ? { name, export: { ...p.export, title: name } } : {}),
    base: { ...p.base, ...imp.base, embedded },
  };
}

/** Removes the base cube. Its pre layers join the front of the list, so
 *  they still apply first. */
export function removeBase(p: Project): Project {
  if (!hasBase(p)) return p;
  return { ...p, base: { kind: "none", embedded: null }, pre: [], layers: [...(p.pre ?? []), ...p.layers] };
}

/** Embeds the base's data in the project (saved inside it) or links its
 *  file again. A base with no file to link stays embedded. */
export function setEmbedded(p: Project, embedded: boolean): Project {
  if (!hasBase(p) || (p.base.embedded != null) === embedded) return p;
  if (!embedded && !p.base.path) return p;
  return { ...p, base: { ...p.base, embedded: embedded ? "" : null } };
}

/** Photo paths not in the project yet, with a supported extension. */
export function newPhotos(p: Project, paths: string[]): string[] {
  const out: string[] = [];
  for (const path of paths) {
    if (PHOTO_EXT.test(path) && !p.preview.images.includes(path) && !out.includes(path)) out.push(path);
  }
  return out;
}

export function addPhotos(p: Project, paths: string[]): Project {
  const fresh = newPhotos(p, paths);
  if (!fresh.length) return p;
  return { ...p, preview: { ...p.preview, images: [...p.preview.images, ...fresh] } };
}

/** Adds an imported recipe layer. A fresh project (untitled, no layers)
 *  also takes the recipe's name, title and export size. */
export function addImportedRecipe(p: Project, imp: ImportedRecipe): { project: Project; id: string } {
  const layer = { ...imp.layer, id: nextLayerId(p) };
  const fresh = allLayers(p).length === 0 && !hasBase(p) && p.name === UNTITLED;
  return {
    project: {
      ...p,
      ...(fresh ? { name: imp.name, export: { ...p.export, title: imp.name, size: imp.export_size } } : {}),
      layers: [...p.layers, layer],
    },
    id: layer.id,
  };
}

/** Undo history of whole projects. Consecutive edits with the same
 *  `coalesce` key (one slider drag) form one undo step. */
export class History {
  private past: Project[] = [];
  private future: Project[] = [];
  private lastKey: string | null = null;

  push(before: Project, coalesce?: string) {
    if (coalesce && coalesce === this.lastKey) return;
    this.past.push(before);
    if (this.past.length > 200) this.past.shift();
    this.future = [];
    this.lastKey = coalesce ?? null;
  }

  /** Ends the current coalesced step (pointer released, field left). */
  seal() {
    this.lastKey = null;
  }

  undo(current: Project): Project | null {
    const prev = this.past.pop();
    if (!prev) return null;
    this.future.push(current);
    this.lastKey = null;
    return prev;
  }

  redo(current: Project): Project | null {
    const next = this.future.pop();
    if (!next) return null;
    this.past.push(current);
    this.lastKey = null;
    return next;
  }

  clear() {
    this.past = [];
    this.future = [];
    this.lastKey = null;
  }

  get canUndo() {
    return this.past.length > 0;
  }
  get canRedo() {
    return this.future.length > 0;
  }
}
