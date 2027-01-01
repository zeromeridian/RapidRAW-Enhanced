import { v4 as uuidv4 } from 'uuid';
import { Mask, SubMask } from '../components/panel/right/Masks';
import { AiPatch, Coord } from './adjustments';

interface Stroke {
  points: Array<Coord>;
}

/** Clone and Heal, which copy from a source elsewhere in the photo; every spot is an edit of its own. */
export const isCleanupType = (type: string | undefined): boolean => type === Mask.Clone || type === Mask.Heal;

/** The middle of `strokes`, which a spot's source point belongs to (`CleanupSpot` in `inpainting.rs`). */
export const getStrokesCenter = (strokes: Array<Stroke> | undefined): Coord | null => {
  const points = (strokes ?? []).flatMap((stroke) => stroke.points);
  if (points.length === 0) return null;
  const min = { ...points[0] };
  const max = { ...points[0] };
  for (const { x, y } of points) {
    min.x = Math.min(min.x, x);
    min.y = Math.min(min.y, y);
    max.x = Math.max(max.x, x);
    max.y = Math.max(max.y, y);
  }
  return { x: (min.x + max.x) / 2, y: (min.y + max.y) / 2 };
};

/** The point a spot copies from; null until one is picked or found. */
export const getCleanupSource = (parameters: SubMask['parameters']): Coord | null =>
  typeof parameters?.sourceX === 'number' && typeof parameters?.sourceY === 'number'
    ? { x: parameters.sourceX, y: parameters.sourceY }
    : null;

/**
 * A spot's parameters with one more stroke. Its source moves along with the middle of the strokes, so
 * what is painted already keeps copying the same pixels; a source picked before the first stroke
 * belongs to where that stroke begins.
 */
export const withCleanupStroke = (parameters: SubMask['parameters'], stroke: Stroke): SubMask['parameters'] => {
  const strokes: Array<Stroke> = parameters?.lines ?? [];
  const lines = [...strokes, stroke];
  const source = getCleanupSource(parameters);
  const before = getStrokesCenter(strokes) ?? stroke.points[0];
  const after = getStrokesCenter(lines);
  if (!source || !before || !after) return { ...parameters, lines };
  return { ...parameters, lines, sourceX: source.x + after.x - before.x, sourceY: source.y + after.y - before.y };
};

/** A spot's parameters with the source moved to `source` by hand; the next New Source starts at the best again. */
export const withPickedSource = (parameters: SubMask['parameters'], source: Coord): SubMask['parameters'] => {
  const { sourceVariant: _sourceVariant, ...rest } = parameters ?? {};
  return { ...rest, sourceX: source.x, sourceY: source.y };
};

/** How many edits with a component of `type` there will be with one more, for its name. */
export const nextPatchNumber = (patches: AiPatch[] | undefined, type: Mask): number =>
  (patches ?? []).filter((patch) => patch.subMasks.some((subMask) => subMask.type === type)).length + 1;

/** A new edit holding `subMask`. */
export const createAiPatch = (name: string, subMask: SubMask): AiPatch => ({
  id: uuidv4(),
  invert: false,
  isLoading: false,
  name,
  patchData: null,
  prompt: '',
  subMasks: [subMask],
  visible: true,
});
