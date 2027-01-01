import { ImageFile, ImageFileType, ImageStack, StackTopRule } from '../components/ui/AppProperties';
import type { GroupBadgeInfo, GroupId, StackMemberPosition } from './imageGrouping';
import { getImageDimensions } from './imageDimensions';
import { getImageFileType } from './imageFileTypes';

export interface AutoStackPair {
  sourcePath: string;
  outputPath: string;
}

interface AutoStackFileTypes {
  nonRaw: string[];
  raw: string[];
}

const NON_RAW_QUALITY: Record<string, number> = {
  exr: 950,
  tif: 900,
  tiff: 900,
  hdr: 850,
  png: 800,
  jxl: 700,
  avif: 600,
  heic: 600,
  heif: 600,
  hif: 600,
  webp: 500,
  jpg: 400,
  jpeg: 400,
  qoi: 350,
  bmp: 300,
  tga: 300,
  gif: 200,
};

const getPathExtension = (path: string) => {
  const physicalPath = path.split('?')[0];
  const extensionIndex = physicalPath.lastIndexOf('.');
  return extensionIndex === -1 ? '' : physicalPath.slice(extensionIndex + 1).toLowerCase();
};

const normalizeExtensions = (extensions: string[]) =>
  new Set(extensions.map((extension) => extension.replace(/^\./, '').toLowerCase()));

const createStackId = () => `stack-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;

/** A new collapsed stack of `paths` with `coverPath` on top. */
const createNewStack = (paths: string[], coverPath: string, origin?: ImageStack['origin']): ImageStack => ({
  id: createStackId(),
  paths: [coverPath, ...paths.filter((path) => path !== coverPath)],
  coverPath,
  collapsed: true,
  ...(origin && { origin }),
});

/** `localPaths` limited to the stack's members, left out when none remain. */
const withLocalPaths = (stack: ImageStack, localPaths: string[] | undefined): ImageStack => {
  const { localPaths: _previous, ...rest } = stack;
  const members = (localPaths || []).filter((path) => stack.paths.includes(path));
  return members.length > 0 ? { ...rest, localPaths: Array.from(new Set(members)) } : rest;
};

const removePathsFromStacks = (stacks: ImageStack[], paths: Set<string>): ImageStack[] =>
  stacks
    .map((stack) =>
      withLocalPaths({ ...stack, paths: stack.paths.filter((path) => !paths.has(path)) }, stack.localPaths),
    )
    .filter((stack) => stack.paths.length >= 2)
    .map((stack) => ({
      ...stack,
      coverPath: stack.paths.includes(stack.coverPath) ? stack.coverPath : stack.paths[0],
    }));

/**
 * The stacks as XMP records them: without their `localPaths` members, so nothing is written beside
 * those and no other member's XMP points at them. A stack left with fewer than two members is
 * dropped from the sync by `getXmpStackStates` and the backend alike.
 */
export const toXmpStacks = (stacks: ImageStack[]): ImageStack[] =>
  stacks.map(({ localPaths, ...stack }) => {
    if (!localPaths?.length) return stack;
    const paths = stack.paths.filter((path) => !localPaths.includes(path));
    return { ...stack, paths, coverPath: paths.includes(stack.coverPath) ? stack.coverPath : (paths[0] ?? '') };
  });

const selectAutoStackTopPath = (paths: string[], fileTypes: AutoStackFileTypes) => {
  const rawExtensions = normalizeExtensions(fileTypes.raw);
  return paths.reduce((bestPath, candidatePath) => {
    const bestExtension = getPathExtension(bestPath);
    const candidateExtension = getPathExtension(candidatePath);
    const bestQuality = rawExtensions.has(bestExtension) ? 1000 : (NON_RAW_QUALITY[bestExtension] ?? 0);
    const candidateQuality = rawExtensions.has(candidateExtension) ? 1000 : (NON_RAW_QUALITY[candidateExtension] ?? 0);
    return candidateQuality > bestQuality ? candidatePath : bestPath;
  });
};

const getStackMemberPosition = (index: number, memberCount: number): StackMemberPosition => {
  if (memberCount === 1) return 'only';
  if (index === 0) return 'first';
  if (index === memberCount - 1) return 'last';
  return 'middle';
};

const createStackBadge = (
  stack: ImageStack,
  path: string,
  index: number,
  visibleMemberCount: number,
): GroupBadgeInfo => ({
  count: stack.paths.length,
  label: `Stack · ${stack.paths.length}`,
  stackVisual: {
    collapsed: stack.collapsed,
    isCover: path === stack.coverPath,
    position: getStackMemberPosition(index, visibleMemberCount),
  },
});

export const findImageStack = (stacks: ImageStack[], path: string) =>
  stacks.find((stack) => stack.paths.includes(path));

// The per-image stack fields that `sync_image_stacks_to_xmp` writes, keyed by physical path.
const getXmpStackStates = (stacks: ImageStack[]) => {
  const states = new Map<string, string>();
  for (const stack of toXmpStacks(stacks)) {
    const physicalPaths = stack.paths.filter((path) => !path.includes('?vc='));
    if (physicalPaths.length < 2) continue;
    physicalPaths.forEach((path, order) => {
      if (!states.has(path)) {
        states.set(path, JSON.stringify([stack.id, order, path === stack.coverPath, stack.collapsed]));
      }
    });
  }
  return states;
};

export const getChangedXmpStackPaths = (previousStacks: ImageStack[], nextStacks: ImageStack[]): string[] => {
  const previousStates = getXmpStackStates(previousStacks);
  const nextStates = getXmpStackStates(nextStacks);
  return Array.from(new Set([...previousStates.keys(), ...nextStates.keys()])).filter(
    (path) => previousStates.get(path) !== nextStates.get(path),
  );
};

/**
 * The stacks with those the `images`' XMP describes taken from there. A known member leaves its stack only when its
 * XMP was read and does not name it; XMP says nothing about exports, virtual copies and photos still being read.
 */
export function mergeXmpImageStacks(stacks: ImageStack[], images: ImageFile[]): ImageStack[] {
  const pendingPaths = new Set(images.filter((image) => image.metadataPending).map((image) => image.path));
  const membersByStack = new Map<string, ImageFile[]>();
  for (const image of images) {
    if (!image.xmpStack?.id) continue;
    const members = membersByStack.get(image.xmpStack.id) || [];
    members.push(image);
    membersByStack.set(image.xmpStack.id, members);
  }

  const importedStacks: ImageStack[] = [];
  for (const [id, members] of membersByStack) {
    if (members.length < 2) continue;
    // XMP also leaves out the stack's origin; keep what this install knows.
    const knownStack = stacks.find((stack) => stack.id === id);
    // A RAW and its JPEG share one sidecar (`IMG_1.xmp`), so both read whichever stack fields were written last:
    // the same order, and both or neither the cover. This install's own stack then settles what XMP cannot.
    const knownIndex = (member: ImageFile) => knownStack?.paths.indexOf(member.path) ?? -1;
    members.sort(
      (left, right) =>
        (left.xmpStack?.order ?? 0) - (right.xmpStack?.order ?? 0) || knownIndex(left) - knownIndex(right),
    );
    const localPaths = knownStack?.localPaths || [];
    const memberPaths = members.map((member) => member.path);
    const keptPaths = (knownStack?.paths ?? []).filter(
      (path) =>
        !memberPaths.includes(path) && (localPaths.includes(path) || path.includes('?vc=') || pendingPaths.has(path)),
    );
    const paths = [...memberPaths, ...keptPaths];
    const claimedCovers = members.filter((member) => member.xmpStack?.isCover);
    const coverPath =
      claimedCovers.length === 1
        ? claimedCovers[0].path
        : (paths.find((path) => path === knownStack?.coverPath) ??
          (members.find((member) => member.is_raw) ?? members[0]).path);
    const cover = members.find((member) => member.path === coverPath) ?? members[0];
    importedStacks.push(
      withLocalPaths(
        {
          ...(knownStack?.origin && { origin: knownStack.origin }),
          id,
          paths: [coverPath, ...paths.filter((path) => path !== coverPath)],
          coverPath,
          collapsed: cover.xmpStack?.collapsed ?? members[0].xmpStack?.collapsed ?? true,
        },
        localPaths,
      ),
    );
  }

  if (importedStacks.length === 0) return stacks;
  const importedPaths = new Set(importedStacks.flatMap((stack) => stack.paths));
  const retainedStacks = removePathsFromStacks(
    stacks.filter((stack) => !importedStacks.some((imported) => imported.id === stack.id)),
    importedPaths,
  );
  return [...retainedStacks, ...importedStacks];
}

/**
 * Stacks `paths` together, as Lightroom Classic's Group into Stack: every stack they touch is merged
 * in, so selecting a stack and other photos adds them to it. The stack holding `coverPath` keeps its
 * id, cover, and collapsed state; otherwise `coverPath` tops a new collapsed stack.
 */
export const createImageStack = (stacks: ImageStack[], paths: string[], coverPath: string): ImageStack[] => {
  const touchedStacks = stacks.filter((stack) => stack.paths.some((path) => paths.includes(path)));
  const coverStack = touchedStacks.find((stack) => stack.paths.includes(coverPath)) ?? touchedStacks[0];
  const orderedStacks = coverStack ? [coverStack, ...touchedStacks.filter((stack) => stack !== coverStack)] : [];
  const memberPaths = Array.from(new Set([...orderedStacks.flatMap((stack) => stack.paths), ...paths]));
  if (memberPaths.length < 2 || (touchedStacks.length === 1 && memberPaths.length === coverStack?.paths.length)) {
    return stacks;
  }

  const resolvedCoverPath = coverStack?.coverPath ?? (paths.includes(coverPath) ? coverPath : paths[0]);
  return [
    ...stacks.filter((stack) => !touchedStacks.includes(stack)),
    withLocalPaths(
      {
        id: coverStack?.id ?? createStackId(),
        paths: [resolvedCoverPath, ...memberPaths.filter((path) => path !== resolvedCoverPath)],
        coverPath: resolvedCoverPath,
        collapsed: coverStack?.collapsed ?? true,
      },
      touchedStacks.flatMap((stack) => stack.localPaths || []),
    ),
  ];
};

/**
 * Capture time in seconds, from EXIF `DateTimeOriginal`. The backend normalizes it to
 * `YYYY-MM-DD HH:MM:SS`; unparsed values keep the raw EXIF `YYYY:MM:DD HH:MM:SS`.
 */
export const getCaptureTime = (image: ImageFile): number | null => {
  const match = image.exif?.DateTimeOriginal?.match(/^(\d{4})[-:](\d{2})[-:](\d{2})[ T](\d{2}):(\d{2}):(\d{2})/);
  if (!match) return null;
  const [year, month, day, hours, minutes, seconds] = match.slice(1).map(Number);
  return Date.UTC(year, month - 1, day, hours, minutes, seconds) / 1000;
};

export interface CaptureTimeStackPlan {
  groups: string[][];
  // Unstacked candidates whose capture time is unknown (EXIF missing or not loaded yet).
  undatedCount: number;
}

/**
 * Lightroom-style Auto-Stack by Capture Time: unstacked `images` taken at most `maxGapSeconds`
 * after the previous one form a group. Photos already in a stack are left alone.
 */
export function planCaptureTimeStacks(
  images: ImageFile[],
  stacks: ImageStack[],
  maxGapSeconds: number,
): CaptureTimeStackPlan {
  const stackedPaths = new Set(stacks.flatMap((stack) => stack.paths));
  const candidates = images.filter((image) => !stackedPaths.has(image.path));
  const dated = candidates
    .map((image) => ({ path: image.path, time: getCaptureTime(image) }))
    .filter((entry): entry is { path: string; time: number } => entry.time !== null)
    .sort((left, right) => left.time - right.time);

  const groups: string[][] = [];
  let current: string[] = [];
  dated.forEach((entry, index) => {
    if (index > 0 && entry.time - dated[index - 1].time > maxGapSeconds) {
      if (current.length >= 2) groups.push(current);
      current = [];
    }
    current.push(entry.path);
  });
  if (current.length >= 2) groups.push(current);

  return { groups, undatedCount: candidates.length - dated.length };
}

/** New collapsed stacks of `groups`, each topped by `getTopPath`'s pick. */
export const addCaptureTimeStacks = (
  stacks: ImageStack[],
  groups: string[][],
  getTopPath: (paths: string[]) => string,
): ImageStack[] => [...stacks, ...groups.map((paths) => createNewStack(paths, getTopPath(paths)))];

const isFileType = (type: ImageFileType) => (image: ImageFile) => (getImageFileType(image) === type ? 1 : 0);

const STACK_TOP_SCORES: Record<Exclude<StackTopRule, 'order'>, (image: ImageFile) => number> = {
  raw: (image) => (image.is_raw ? 1 : 0),
  jpeg: isFileType(ImageFileType.Jpeg),
  heif: isFileType(ImageFileType.Heif),
  tiff: isFileType(ImageFileType.Tiff),
  rating: (image) => image.rating,
  fileSize: (image) => image.size ?? 0,
  imageSize: (image) => {
    const dimensions = getImageDimensions(image.exif);
    return dimensions ? dimensions.width * dimensions.height : 0;
  },
};

/**
 * The photo of `paths` that `rule` puts on top (Plan item 103): the highest-scoring one, else the first, so
 * ties and photos without the data (EXIF not loaded, size unknown) keep the order of `paths`.
 */
export const selectStackTopPath = (paths: string[], images: Map<string, ImageFile>, rule: StackTopRule): string => {
  if (rule === 'order') return paths[0];
  const score = STACK_TOP_SCORES[rule];
  const scoreOf = (path: string) => {
    const image = images.get(path);
    return image ? score(image) : 0;
  };
  return paths.reduce((best, path) => (scoreOf(path) > scoreOf(best) ? path : best));
};

/** How Stack by Name finds a photo's name root (Plan item 103). */
export const NAME_ROOT_RULES = ['firstNumber', 'separator', 'characters'] as const;
export type NameRootRule = (typeof NAME_ROOT_RULES)[number];

// IMG_1234-Edit, IMG_1234_HDR and IMG_1234 v2 → IMG_1234.
const FIRST_NUMBER_PATTERN = /^\D*\d+/;
const NAME_SEPARATORS = new Set(['-', '_', ' ']);

/** `stem` up to its `count`th -, _ or space, all three counted alike (IMG_1234-Edit_v2, 2 → IMG_1234). */
const rootBeforeSeparator = (stem: string, count: number): string => {
  let seen = 0;
  for (let index = 0; index < stem.length; index += 1) {
    if (NAME_SEPARATORS.has(stem[index]) && ++seen === count) return stem.slice(0, index) || stem;
  }
  return stem;
};

/** A photo's folder and its file name without extension; a virtual copy has its file's. */
export const splitPhotoPath = (path: string) => {
  const physicalPath = path.split('?')[0];
  const nameStart = Math.max(physicalPath.lastIndexOf('/'), physicalPath.lastIndexOf('\\')) + 1;
  const fileName = physicalPath.slice(nameStart);
  const extensionIndex = fileName.lastIndexOf('.');
  return {
    folder: physicalPath.slice(0, nameStart),
    stem: extensionIndex > 0 ? fileName.slice(0, extensionIndex) : fileName,
  };
};

/**
 * The name root `rule` finds in `stem`; `count` is the number of characters or which separator ends the
 * root. A name the rule does not fit is its own root.
 */
export const getNameRoot = (stem: string, rule: NameRootRule, count: number): string => {
  switch (rule) {
    case 'characters':
      return stem.slice(0, count);
    case 'separator':
      return rootBeforeSeparator(stem, count);
    case 'firstNumber':
      return stem.match(FIRST_NUMBER_PATTERN)?.[0] ?? stem;
  }
};

export interface NameStackGroup {
  root: string;
  paths: string[];
}

export interface NameStackPlan {
  groups: NameStackGroup[];
  /** Existing name and edit/export stacks the new stacks take photos from. */
  replacedCount: number;
}

/**
 * Stacks Stack by Name may replace (owner 2026-12-07): its own and the automatic edit/export stacks.
 * Time stacks, manual ones and unmarked ones (older, or read from XMP) are left alone.
 */
const isReplaceableByName = (stack: ImageStack) => stack.origin === 'name' || stack.origin === 'created';

/**
 * Stack by Name (Plan item 103): `paths` sharing a name root in the same folder, in the order of
 * `paths`. Photos in a stack it leaves alone are left out. `count` as in `getNameRoot`.
 */
export function planNameStacks(
  paths: string[],
  stacks: ImageStack[],
  rule: NameRootRule,
  count: number,
): NameStackPlan {
  const keptPaths = new Set(stacks.filter((stack) => !isReplaceableByName(stack)).flatMap((stack) => stack.paths));
  const groupsByKey = new Map<string, NameStackGroup>();
  for (const path of paths) {
    if (keptPaths.has(path)) continue;
    const { folder, stem } = splitPhotoPath(path);
    const root = getNameRoot(stem, rule, count);
    const key = `${folder}\u0000${root}`;
    const group = groupsByKey.get(key);
    if (group) group.paths.push(path);
    else groupsByKey.set(key, { root, paths: [path] });
  }
  const groups = Array.from(groupsByKey.values()).filter((group) => group.paths.length >= 2);
  const groupedPaths = new Set(groups.flatMap((group) => group.paths));
  const replacedCount = stacks.filter((stack) => stack.paths.some((path) => groupedPaths.has(path))).length;
  return { groups, replacedCount };
}

/**
 * The name stacks of `groups`, each topped by `getTopPath`'s pick: they replace the stacks they overlap,
 * whose other photos stay stacked when two or more remain.
 */
export const addNameStacks = (
  stacks: ImageStack[],
  groups: string[][],
  getTopPath: (paths: string[]) => string,
): ImageStack[] => {
  const localPaths = stacks.flatMap((stack) => stack.localPaths || []);
  return [
    ...removePathsFromStacks(stacks, new Set(groups.flat())),
    ...groups.map((paths) => withLocalPaths(createNewStack(paths, getTopPath(paths), 'name'), localPaths)),
  ];
};

const isStackInPaths = (stack: ImageStack, paths: Set<string>) => stack.paths.some((path) => paths.has(path));

/** The stack Expand/Collapse Stack follows for `paths`: the one holding `targetPath`, else the first touched. */
export const findToggleTargetStack = (stacks: ImageStack[], paths: string[], targetPath?: string) => {
  const selectedPaths = new Set(paths);
  return (
    (targetPath ? findImageStack(stacks, targetPath) : undefined) ??
    stacks.find((stack) => isStackInPaths(stack, selectedPaths))
  );
};

/** Expand/Collapse Stack: every stack holding one of `paths` takes the opposite of the target stack's state. */
export const toggleImageStacks = (stacks: ImageStack[], paths: string[], targetPath?: string): ImageStack[] => {
  const targetStack = findToggleTargetStack(stacks, paths, targetPath);
  if (!targetStack) return stacks;
  const collapsed = !targetStack.collapsed;
  const selectedPaths = new Set(paths);
  return stacks.map((stack) =>
    stack.collapsed !== collapsed && (stack === targetStack || isStackInPaths(stack, selectedPaths))
      ? { ...stack, collapsed }
      : stack,
  );
};

export const moveImageToTopOfStack = (stacks: ImageStack[], stackId: string, imagePath: string): ImageStack[] =>
  stacks.map((stack) =>
    stack.id === stackId && stack.paths.includes(imagePath)
      ? {
          ...stack,
          paths: [imagePath, ...stack.paths.filter((path) => path !== imagePath)],
          coverPath: imagePath,
        }
      : stack,
  );

// Move to Top of Stack for several photos: each stack holding one of `paths` gets the first of them on top,
// so `paths` lists the target photo first; a stack already topped by that photo is left out.
const getStackTopMoves = (stacks: ImageStack[], paths: string[]) => {
  const moves = new Map<ImageStack, string>();
  paths.forEach((path) => {
    const stack = findImageStack(stacks, path);
    if (stack && !moves.has(stack)) moves.set(stack, path);
  });
  return [...moves].filter(([stack, path]) => stack.coverPath !== path);
};

export const canMoveImagesToTopOfStacks = (stacks: ImageStack[], paths: string[]) =>
  getStackTopMoves(stacks, paths).length > 0;

export const moveImagesToTopOfStacks = (stacks: ImageStack[], paths: string[]): ImageStack[] =>
  getStackTopMoves(stacks, paths).reduce((next, [stack, path]) => moveImageToTopOfStack(next, stack.id, path), stacks);

/**
 * Gives the stacks of `stackIds` the order and top photo they had in `previous` (an Undo), as long as they still
 * hold the same photos; any other stack, or one changed since, stays as it is.
 */
export const restoreStackOrders = (stacks: ImageStack[], previous: ImageStack[], stackIds: string[]): ImageStack[] =>
  stacks.map((stack) => {
    const earlier = stackIds.includes(stack.id) ? previous.find((candidate) => candidate.id === stack.id) : undefined;
    const sameMembers =
      !!earlier &&
      earlier.paths.length === stack.paths.length &&
      earlier.paths.every((path) => stack.paths.includes(path));
    return earlier && sameMembers ? { ...stack, paths: earlier.paths, coverPath: earlier.coverPath } : stack;
  });

export const unstackImagePaths = (stacks: ImageStack[], paths: string[]): ImageStack[] => {
  const selectedPaths = new Set(paths);
  return stacks.filter((stack) => !stack.paths.some((path) => selectedPaths.has(path)));
};

/**
 * Stacks each output with its source. With `outputsStayLocal` (exports) the outputs join the stack's
 * `localPaths`, so the XMP stack sync writes no sidecar beside them.
 */
export const autoStackImagePairs = (
  stacks: ImageStack[],
  pairs: AutoStackPair[],
  fileTypes: AutoStackFileTypes,
  expandNewStacks = true,
  outputsStayLocal = false,
): ImageStack[] => {
  const supportedExtensions = normalizeExtensions([...fileTypes.raw, ...fileTypes.nonRaw]);
  const localPathsWith = (stack: ImageStack, outputPath: string) =>
    outputsStayLocal ? [...(stack.localPaths || []), outputPath] : stack.localPaths;

  return pairs.reduce((currentStacks, { sourcePath, outputPath }) => {
    if (
      !sourcePath ||
      !outputPath ||
      sourcePath === outputPath ||
      !supportedExtensions.has(getPathExtension(sourcePath)) ||
      !supportedExtensions.has(getPathExtension(outputPath))
    ) {
      return currentStacks;
    }

    const sourceStack = findImageStack(currentStacks, sourcePath);
    const stacksWithoutOutput = removePathsFromStacks(currentStacks, new Set([outputPath]));
    const retainedSourceStack = sourceStack
      ? stacksWithoutOutput.find((stack) => stack.id === sourceStack.id)
      : undefined;

    if (retainedSourceStack) {
      return stacksWithoutOutput.map((stack) =>
        stack.id === retainedSourceStack.id
          ? withLocalPaths({ ...stack, paths: [...stack.paths, outputPath] }, localPathsWith(stack, outputPath))
          : stack,
      );
    }

    const paths = [sourcePath, outputPath];
    const topPath = selectAutoStackTopPath(paths, fileTypes);
    const orderedPaths = topPath === sourcePath ? paths : [outputPath, sourcePath];
    const newStack: ImageStack = {
      id: createStackId(),
      paths: orderedPaths,
      coverPath: topPath,
      collapsed: !expandNewStacks,
      origin: 'created',
    };
    return [
      ...removePathsFromStacks(stacksWithoutOutput, new Set([sourcePath])),
      withLocalPaths(newStack, localPathsWith(newStack, outputPath)),
    ];
  }, stacks);
};

export function reorderStackPaths(
  paths: string[],
  sourcePath: string,
  targetPath: string,
  placeAfterTarget: boolean,
): string[] {
  if (sourcePath === targetPath || !paths.includes(sourcePath) || !paths.includes(targetPath)) return paths;

  const reordered = paths.filter((path) => path !== sourcePath);
  const targetIndex = reordered.indexOf(targetPath);
  reordered.splice(targetIndex + (placeAfterTarget ? 1 : 0), 0, sourcePath);
  return reordered;
}

export function normalizeImageStacks(stacks: ImageStack[] | undefined, availablePaths: Set<string>): ImageStack[] {
  return (stacks || [])
    .map((stack) => {
      const paths = Array.from(new Set(stack.paths)).filter((path) => availablePaths.has(path));
      const coverPath = paths.includes(stack.coverPath) ? stack.coverPath : paths[0];
      return {
        ...stack,
        paths: coverPath ? [coverPath, ...paths.filter((path) => path !== coverPath)] : paths,
        coverPath,
      };
    })
    .filter((stack) => stack.paths.length >= 2 && stack.coverPath);
}

/** The paths of `images` in a stack: one of at least two of them, as `applyImageStacks` shows stacks. */
export const stackedPathsOf = (stacks: ImageStack[] | undefined, images: ImageFile[]): Set<string> =>
  new Set(normalizeImageStacks(stacks, new Set(images.map((image) => image.path))).flatMap((stack) => stack.paths));

export function applyImageStacks(
  sortedImages: ImageFile[],
  allImages: ImageFile[],
  stacks: ImageStack[] | undefined,
  existingBadges: Map<GroupId, GroupBadgeInfo> | null,
): { displayList: ImageFile[]; badges: Map<GroupId, GroupBadgeInfo> | null } {
  const availableByPath = new Map(allImages.map((image) => [image.path, image]));
  const normalizedStacks = normalizeImageStacks(stacks, new Set(availableByPath.keys()));
  if (normalizedStacks.length === 0) {
    return { displayList: sortedImages, badges: existingBadges };
  }

  let displayList = [...sortedImages];
  const badges = new Map(existingBadges || []);

  for (const stack of normalizedStacks) {
    const memberPaths = new Set(stack.paths);
    const visibleMembers = displayList.filter((image) => memberPaths.has(image.path));
    if (visibleMembers.length === 0) continue;

    const insertionIndex = Math.min(...visibleMembers.map((image) => displayList.indexOf(image)));
    displayList = displayList.filter((image) => !memberPaths.has(image.path));

    const visibleByPath = new Map(visibleMembers.map((image) => [image.path, image]));
    const orderedMembers = stack.paths
      .map((path) => visibleByPath.get(path))
      .filter((image): image is ImageFile => Boolean(image));

    if (stack.collapsed) {
      // Filters and search may hide the cover; the first visible member then stands in for it.
      const cover = orderedMembers[0];
      displayList.splice(insertionIndex, 0, cover);
      badges.set(cover.path, createStackBadge(stack, cover.path, 0, 1));
      continue;
    }

    displayList.splice(insertionIndex, 0, ...orderedMembers);
    orderedMembers.forEach((member, index) => {
      badges.set(member.path, createStackBadge(stack, member.path, index, orderedMembers.length));
    });
  }

  return { displayList, badges };
}
