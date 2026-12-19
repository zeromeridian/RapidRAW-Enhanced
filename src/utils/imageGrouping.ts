import { GroupPreference, ImageFile } from '../components/ui/AppProperties';

export type GroupId = string;

export type StackMemberPosition = 'only' | 'first' | 'middle' | 'last';

export interface StackVisualInfo {
  collapsed: boolean;
  isCover: boolean;
  position: StackMemberPosition;
}

/** One file type of a pair badge (`RAF`, `HIF`); `dropped` when a Keep command rejected that side (Plan item 157). */
export interface PairBadgePart {
  label: string;
  dropped: boolean;
}

export interface GroupBadgeInfo {
  count: number;
  label: string;
  stackVisual?: StackVisualInfo;
  /** Set while one side of the tile's RAW+JPEG/HEIF pair is dropped (`utils/pairs.ts`). */
  pairParts?: PairBadgePart[];
}

export interface GroupingResult {
  displayList: ImageFile[];
  badges: Map<GroupId, GroupBadgeInfo>;
  /** The files of each group of two or more, the first shown in front of the others by `pickGroupPrimary`. */
  groups: Map<GroupId, ImageFile[]>;
}

export function buildImageGroups(
  images: ImageFile[],
  preference: GroupPreference,
  groupEditedFiles = true,
): GroupingResult {
  const buckets = new Map<GroupId, ImageFile[]>();

  for (const image of images) {
    if (!image.group_id || image.is_virtual_copy) continue;
    if (!groupEditedFiles && image.is_edited) continue;

    let bucket = buckets.get(image.group_id);
    if (!bucket) {
      bucket = [];
      buckets.set(image.group_id, bucket);
    }
    bucket.push(image);
  }

  const groupedPaths = new Set<string>();
  const badges = new Map<GroupId, GroupBadgeInfo>();
  const groups = new Map<GroupId, ImageFile[]>();

  for (const [groupId, files] of buckets) {
    if (files.length < 2) continue;
    groups.set(groupId, files);

    const primary = pickGroupPrimary(files, preference);
    for (const file of files) {
      if (file.path !== primary.path) {
        groupedPaths.add(file.path);
      }
    }

    const extensions = new Set(files.map((f) => getVariantLabel(f.path)));
    badges.set(groupId, {
      count: files.length,
      label: Array.from(extensions).sort().join('+'),
    });
  }

  const displayList = images.filter((img) => !groupedPaths.has(img.path));
  return { displayList, badges, groups };
}

/** The file of a group the grid shows: its RAW or its other file, as `preference` says. */
export function pickGroupPrimary(files: ImageFile[], preference: GroupPreference): ImageFile {
  const raw = files.find((f) => f.is_raw);
  const nonRaw = files.find((f) => !f.is_raw);

  switch (preference) {
    case 'raw':
      return raw ?? nonRaw ?? files[0];
    case 'jpeg':
      return nonRaw ?? raw ?? files[0];
    default:
      return files[0];
  }
}

export function getFileExtension(path: string): string {
  const clean = path.split('?')[0];
  const dot = clean.lastIndexOf('.');
  if (dot === -1) return '';
  return clean.substring(dot + 1).toLowerCase();
}

export function getVariantLabel(path: string): string {
  const ext = getFileExtension(path);
  return ext ? ext.toUpperCase() : 'FILE';
}

export function findGroupVariants(images: ImageFile[], groupId: string | null | undefined): ImageFile[] {
  if (!groupId) return [];
  return images.filter((img) => img.group_id === groupId && !img.is_virtual_copy);
}
