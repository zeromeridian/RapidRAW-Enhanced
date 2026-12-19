import type { GroupPreference, ImageFile, ImageStack } from '../components/ui/AppProperties';
import { ImageFileType } from '../components/ui/AppProperties';
import { getImageFileType } from './imageFileTypes';
import { getImageFlag, ImageFlag } from './imageFlags';
import {
  type GroupBadgeInfo,
  type GroupId,
  type PairBadgePart,
  getVariantLabel,
  pickGroupPrimary,
} from './imageGrouping';
import { normalizeImageStacks, splitPhotoPath } from './imageStacks';

/**
 * Pair culling (Plan item 157, `PAIR_CULLING_PLAN.md`): the camera files of one shot, a RAW and its JPEG
 * and/or HEIF of the same name in one folder, are culled as one. A flag, rating or label on a collapsed
 * tile that shows one shot reaches all its files; Keep RAW Only and Keep JPEG/HEIF Only reject the other
 * side of each pair, so Delete Rejected removes exactly what was decided. Pure functions: the handlers in
 * `useLibraryActions.ts` call them, so the upstream files stay thin.
 */

/** A pair's two sides: its RAW (a DNG too), and its rendered JPEG or HEIF. */
export type PairSide = 'raw' | 'rendered';

/** The side of a pair a file is on; null for a virtual copy or any other file (TIFF, PNG…), never touched. */
export const getPairSide = (image: ImageFile): PairSide | null => {
  if (image.is_virtual_copy) return null;
  switch (getImageFileType(image)) {
    case ImageFileType.Raw:
    case ImageFileType.Dng:
      return 'raw';
    case ImageFileType.Jpeg:
    case ImageFileType.Heif:
      return 'rendered';
    default:
      return null;
  }
};

const otherSide = (side: PairSide): PairSide => (side === 'raw' ? 'rendered' : 'raw');

/** The files of one shot share this: their folder and file name without extension. */
const shotKey = (path: string) => {
  const { folder, stem } = splitPhotoPath(path);
  return `${folder}\u0000${stem}`;
};

const isRejected = (image: ImageFile) => getImageFlag(image.tags) === ImageFlag.Rejected;

const uniqueFiles = (files: ImageFile[]) => Array.from(new Map(files.map((file) => [file.path, file])).values());

export interface ShotGrouping {
  /** The groups `buildImageGroups` made of every loaded photo, or null while grouping is off. */
  groups: Map<GroupId, ImageFile[]> | null;
  preference: GroupPreference;
}

/**
 * The grid tiles that stand for one shot, each with the files it holds (decisions 1, 8, 11): a collapsed
 * RAW+JPEG/HEIF group, or a collapsed stack whose files all share one name (a TIFF of that name too),
 * with the group partners grouping hides. Expanded stacks show their files one by one; a collapsed stack
 * of several shots (a burst) acts on its top photo. Virtual copies are no file of a shot.
 */
export function getShotTiles(
  displayList: ImageFile[],
  images: ImageFile[],
  stacks: ImageStack[] | undefined,
  { groups, preference }: ShotGrouping,
): Map<string, ImageFile[]> {
  const imagesByPath = new Map(images.map((image) => [image.path, image]));
  const stackByPath = new Map<string, ImageStack>();
  for (const stack of normalizeImageStacks(stacks, new Set(imagesByPath.keys()))) {
    for (const path of stack.paths) if (!stackByPath.has(path)) stackByPath.set(path, stack);
  }
  const groupOf = (image: ImageFile) => (image.group_id && groups?.get(image.group_id)) || [];

  const tiles = new Map<string, ImageFile[]>();
  for (const tile of displayList) {
    if (tile.is_virtual_copy) continue;
    const stack = stackByPath.get(tile.path);
    if (stack?.collapsed) {
      const members = stack.paths
        .map((path) => imagesByPath.get(path))
        .filter((image): image is ImageFile => !!image && !image.is_virtual_copy);
      const key = shotKey(tile.path);
      if (members.every((member) => shotKey(member.path) === key)) {
        const files = uniqueFiles(members.flatMap((member) => [member, ...groupOf(member)]));
        if (files.length >= 2) tiles.set(tile.path, files);
      }
      continue;
    }
    const files = groupOf(tile);
    if (files.length >= 2 && pickGroupPrimary(files, preference).path === tile.path) tiles.set(tile.path, files);
  }
  return tiles;
}

/** `paths` with every tile of a shot among them widened to all files of that shot (decision 1). */
export const expandPathsToShots = (paths: string[], shotTiles: Map<string, ImageFile[]>): string[] =>
  Array.from(new Set(paths.flatMap((path) => shotTiles.get(path)?.map((file) => file.path) ?? [path])));

interface SidedFiles {
  raw: ImageFile[];
  rendered: ImageFile[];
}

const splitSides = (files: ImageFile[]): SidedFiles => {
  const sides: SidedFiles = { raw: [], rendered: [] };
  for (const file of files) {
    const side = getPairSide(file);
    if (side) sides[side].push(file);
  }
  return sides;
};

/** The side of a pair a Keep command dropped: rejected while the other side is not; null for none. */
const droppedSideOf = (sides: SidedFiles): PairSide | null => {
  if (sides.raw.length === 0 || sides.rendered.length === 0) return null;
  const rawRejected = sides.raw.every(isRejected);
  const renderedRejected = sides.rendered.every(isRejected);
  if (rawRejected === renderedRejected) return null;
  return rawRejected ? 'raw' : 'rendered';
};

/** The pair badge of a tile's files while one side is dropped (`RAF + HIF` with the dropped side struck). */
export function getPairBadgeParts(files: ImageFile[]): PairBadgePart[] | undefined {
  const sides = splitSides(files);
  const dropped = droppedSideOf(sides);
  if (!dropped) return undefined;
  const partsOf = (side: PairSide) =>
    Array.from(new Set(sides[side].map((file) => getVariantLabel(file.path))))
      .sort()
      .map((label) => ({ label, dropped: side === dropped }));
  return [...partsOf('raw'), ...partsOf('rendered')];
}

/**
 * `badges` with the pair badge parts of every shot tile that has a dropped side: on the tile's stack
 * badge, else on its group's badge. The same map when none has.
 */
export function withPairBadgeParts(
  badges: Map<GroupId, GroupBadgeInfo> | null,
  shotTiles: Map<string, ImageFile[]>,
): Map<GroupId, GroupBadgeInfo> | null {
  if (!badges) return badges;
  let result = badges;
  for (const [path, files] of shotTiles) {
    const pairParts = getPairBadgeParts(files);
    if (!pairParts) continue;
    const key = badges.has(path) ? path : files.find((file) => file.path === path)?.group_id;
    const badge = key ? badges.get(key) : undefined;
    if (!key || !badge) continue;
    if (result === badges) result = new Map(badges);
    result.set(key, { ...badge, pairParts });
  }
  return result;
}

/** The pair badge parts `withPairBadgeParts` gave a tile: on its stack badge, else on its group's. */
export const getTilePairParts = (
  badges: Map<GroupId, GroupBadgeInfo> | null | undefined,
  image: ImageFile,
): PairBadgePart[] | undefined =>
  badges?.get(image.path)?.pairParts ?? (image.group_id ? badges?.get(image.group_id)?.pairParts : undefined);

export interface KeepPlan {
  /** True when every reached pair was already reduced this way, so the command gives back both files. */
  restores: boolean;
  /** The pairs the command reached. */
  pairCount: number;
  /** The flags to save, each with its paths. */
  flagChanges: Array<[ImageFlag, string[]]>;
  /** The flags the changed files had, for Undo. */
  previousFlags: Array<[ImageFlag, string[]]>;
  /** The stacks whose top photo the command rejects, with the kept file to put on top (decision 10). */
  coverMoves: Array<{ stackId: string; path: string }>;
}

const flagGroups = (flags: Map<string, ImageFlag>): Array<[ImageFlag, string[]]> => {
  const groups = new Map<ImageFlag, string[]>();
  for (const [path, flag] of flags) groups.set(flag, [...(groups.get(flag) ?? []), path]);
  return Array.from(groups);
};

/**
 * What Keep RAW Only (`keep` = `raw`) or Keep JPEG/HEIF Only (`rendered`) does to the `selection`
 * (decisions 2, 3, 9, 10, 12): every pair it reaches, by name whatever the grouping (each selected photo's,
 * and all pairs of a selected collapsed stack), gets its other side rejected. A pair whose kept side is
 * rejected too is a rejected shot and left alone. When all reached pairs are already reduced this way,
 * the command is a toggle: the dropped side takes the kept side's flag again. Null when it reaches no pair.
 */
export function planKeep(
  selection: string[],
  keep: PairSide,
  images: ImageFile[],
  stacks: ImageStack[] | undefined,
): KeepPlan | null {
  const imagesByPath = new Map(images.map((image) => [image.path, image]));
  const normalizedStacks = normalizeImageStacks(stacks, new Set(imagesByPath.keys()));
  const stackOf = (path: string) => normalizedStacks.find((stack) => stack.paths.includes(path));

  const shots = new Map<string, ImageFile[]>();
  for (const image of images) {
    if (!getPairSide(image)) continue;
    const key = shotKey(image.path);
    shots.set(key, [...(shots.get(key) ?? []), image]);
  }

  const reachedPaths = selection.flatMap((path) => {
    const stack = stackOf(path);
    return stack?.collapsed ? stack.paths : [path];
  });
  const drop = otherSide(keep);
  const pairs = Array.from(new Set(reachedPaths.map(shotKey)))
    .map((key) => splitSides(shots.get(key) ?? []))
    .filter((sides) => sides[keep].length > 0 && sides[drop].length > 0 && !sides[keep].every(isRejected));
  if (pairs.length === 0) return null;

  const restores = pairs.every((sides) => droppedSideOf(sides) === drop);
  const nextFlags = new Map<string, ImageFlag>();
  for (const sides of pairs) {
    const flag = restores ? getImageFlag(sides[keep].find((file) => !isRejected(file))?.tags) : ImageFlag.Rejected;
    for (const file of sides[drop]) if (getImageFlag(file.tags) !== flag) nextFlags.set(file.path, flag);
  }
  const previousFlags = new Map(
    Array.from(nextFlags.keys(), (path) => [path, getImageFlag(imagesByPath.get(path)?.tags)] as const),
  );

  const coverMoves = restores
    ? []
    : normalizedStacks.flatMap((stack) => {
        if (nextFlags.get(stack.coverPath) !== ImageFlag.Rejected) return [];
        const keyOfCover = shotKey(stack.coverPath);
        const kept = stack.paths.find((path) => {
          const image = imagesByPath.get(path);
          return !!image && shotKey(path) === keyOfCover && getPairSide(image) === keep && !isRejected(image);
        });
        return kept ? [{ stackId: stack.id, path: kept }] : [];
      });

  return {
    restores,
    pairCount: pairs.length,
    flagChanges: flagGroups(nextFlags),
    previousFlags: flagGroups(previousFlags),
    coverMoves,
  };
}

/** How many rejected files Delete Rejected removes, by what is left of each shot (its confirmation). */
export interface RejectedBreakdown {
  wholePairs: number;
  renderedOnly: number;
  rawOnly: number;
  others: number;
}

/**
 * Sorts the rejected `paths` for Delete Rejected's confirmation: pairs going whole, JPEG/HEIF files whose
 * RAW stays, RAWs whose JPEG/HEIF stays, and the other files (single photos, TIFFs, virtual copies).
 */
export function getRejectedBreakdown(paths: string[], images: ImageFile[]): RejectedBreakdown {
  const rejected = new Set(paths);
  const shots = new Map<string, SidedFiles>();
  for (const image of images) {
    const side = getPairSide(image);
    if (!side) continue;
    const key = shotKey(image.path);
    const sides = shots.get(key) ?? { raw: [], rendered: [] };
    sides[side].push(image);
    shots.set(key, sides);
  }
  const imagesByPath = new Map(images.map((image) => [image.path, image]));
  const breakdown: RejectedBreakdown = { wholePairs: 0, renderedOnly: 0, rawOnly: 0, others: 0 };
  const countedShots = new Set<string>();
  for (const path of rejected) {
    const image = imagesByPath.get(path);
    const side = image ? getPairSide(image) : null;
    const key = shotKey(path);
    const sides = shots.get(key);
    if (!side || !sides || sides.raw.length === 0 || sides.rendered.length === 0) {
      breakdown.others += 1;
      continue;
    }
    const goes = (files: ImageFile[]) => files.every((file) => rejected.has(file.path));
    if (goes(sides.raw) && goes(sides.rendered)) {
      if (!countedShots.has(key)) breakdown.wholePairs += 1;
      countedShots.add(key);
    } else if (side === 'raw') breakdown.rawOnly += 1;
    else breakdown.renderedOnly += 1;
  }
  return breakdown;
}
