import { invoke } from '@tauri-apps/api/core';
import {
  Album,
  AlbumGroup,
  AlbumItem,
  ImageFile,
  ImageStack,
  Invokes,
  SmartAlbum,
} from '../components/ui/AppProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { libraryFilterContext, ratingsOf } from './libraryFilters';
import {
  LIBRARY_RULES_VERSION,
  LibraryRuleSet,
  RuleContext,
  RuleField,
  RuleOperator,
  createRuleMatcher,
  sanitizeRuleSet,
} from './libraryRules';
import { isPathWithin } from './libraryViews';

/**
 * Smart albums (Plan item 78): albums whose photos are found by rules (`libraryRules.ts`) among the photos of the
 * library index, so renamed or moved photos need no sync. They are saved in their own file (`get_smart_albums`) and
 * drawn inside the album tree (`mergeSmartAlbums`).
 */

/** The library index (`get_library_index_photos`): every indexed photo; `isScanning` says the list may still grow. */
export interface LibraryIndex {
  photos: ImageFile[];
  isScanning: boolean;
}

/** A smart album in the drawn album tree. */
export interface SmartAlbumItem extends SmartAlbum {
  type: 'smart';
}

/** An album group in the drawn album tree, with its smart albums. */
export interface AlbumTreeGroup extends Omit<AlbumGroup, 'children'> {
  children: AlbumTreeItem[];
}

export type AlbumTreeItem = Album | AlbumTreeGroup | SmartAlbumItem;

/** The rules of a new smart album: Match all, with one Rating row as Lightroom Classic starts. */
export const newSmartAlbumRules = (): LibraryRuleSet => ({
  version: LIBRARY_RULES_VERSION,
  match: 'all',
  rules: [{ field: RuleField.Rating, operator: RuleOperator.AtLeast, values: ['1'] }],
});

/** The smart albums read from the file, without entries that are not smart albums. */
function sanitizeSmartAlbums(value: unknown): SmartAlbum[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((entry): SmartAlbum[] => {
    const { id, name, icon, parentId, rules } = (entry ?? {}) as Record<string, unknown>;
    const ruleSet = sanitizeRuleSet(rules);
    if (typeof id !== 'string' || typeof name !== 'string' || !ruleSet) return [];
    return [
      {
        id,
        name,
        ...(typeof icon === 'string' ? { icon } : {}),
        ...(typeof parentId === 'string' ? { parentId } : {}),
        rules: ruleSet,
      },
    ];
  });
}

export const refreshSmartAlbums = async (): Promise<SmartAlbum[]> => {
  const smartAlbums = sanitizeSmartAlbums(await invoke<unknown>(Invokes.GetSmartAlbums));
  useLibraryStore.getState().setLibrary({ smartAlbums });
  return smartAlbums;
};

/** Saves `smartAlbums` as the whole list; leaves the view of an open smart album that is no longer in it. */
export const saveSmartAlbums = async (smartAlbums: SmartAlbum[]) => {
  await invoke(Invokes.SaveSmartAlbums, { smartAlbums });
  const { activeSmartAlbumId, setLibrary } = useLibraryStore.getState();
  setLibrary({ smartAlbums });
  if (activeSmartAlbumId && !findSmartAlbum(smartAlbums, activeSmartAlbumId)) {
    useUIStore.getState().collectionLeaveHandler?.();
  }
};

export const findSmartAlbum = (smartAlbums: SmartAlbum[], id: string) =>
  smartAlbums.find((smartAlbum) => smartAlbum.id === id) ?? null;

/** The smart album shown in the Library. */
export const getOpenSmartAlbum = () => {
  const { activeSmartAlbumId, smartAlbums } = useLibraryStore.getState();
  return activeSmartAlbumId ? findSmartAlbum(smartAlbums, activeSmartAlbumId) : null;
};

const collectGroupIds = (nodes: AlbumItem[], ids: Set<string>) => {
  for (const node of nodes) {
    if (node.type === 'group') {
      ids.add(node.id);
      collectGroupIds(node.children, ids);
    }
  }
  return ids;
};

/** Whether a smart album lies in an existing group; one whose group is gone shows at the top level. */
export const smartAlbumParentId = (smartAlbum: SmartAlbum, albumTree: AlbumItem[]) =>
  smartAlbum.parentId && collectGroupIds(albumTree, new Set()).has(smartAlbum.parentId) ? smartAlbum.parentId : null;

/** The order of `sort_album_tree` (groups first, then by name apart from case), smart albums among the albums. */
const compareTreeItems = (left: AlbumTreeItem, right: AlbumTreeItem) => {
  const leftRank = left.type === 'group' ? 0 : 1;
  const rightRank = right.type === 'group' ? 0 : 1;
  if (leftRank !== rightRank) return leftRank - rightRank;
  const leftName = left.name.toLowerCase();
  const rightName = right.name.toLowerCase();
  return leftName < rightName ? -1 : leftName > rightName ? 1 : 0;
};

/** The album tree to draw: the plain albums with each smart album in its group. */
export function mergeSmartAlbums(albumTree: AlbumItem[], smartAlbums: SmartAlbum[]): AlbumTreeItem[] {
  const groupIds = collectGroupIds(albumTree, new Set());
  const byParent = new Map<string | null, SmartAlbumItem[]>();
  for (const smartAlbum of smartAlbums) {
    const parentId = smartAlbum.parentId && groupIds.has(smartAlbum.parentId) ? smartAlbum.parentId : null;
    byParent.set(parentId, [...(byParent.get(parentId) ?? []), { ...smartAlbum, type: 'smart' }]);
  }
  const merge = (nodes: AlbumItem[], parentId: string | null): AlbumTreeItem[] =>
    [
      ...nodes.map((node): AlbumTreeItem =>
        node.type === 'group' ? { ...node, children: merge(node.children, node.id) } : node,
      ),
      ...(byParent.get(parentId) ?? []),
    ].sort(compareTreeItems);
  return merge(albumTree, null);
}

/** The photos of each plain album by album id, for In Album rules. */
const albumPathsById = (albumTree: AlbumItem[]) => {
  const paths = new Map<string, Set<string>>();
  const collect = (nodes: AlbumItem[]) => {
    for (const node of nodes) {
      if (node.type === 'album') paths.set(node.id, new Set(node.images));
      else collect(node.children);
    }
  };
  collect(albumTree);
  return paths;
};

/** What rules read for the photos of the library index. */
export const libraryIndexContext = (
  photos: ImageFile[],
  albumTree: AlbumItem[],
  stacks: ImageStack[] | undefined,
): RuleContext => ({
  ...libraryFilterContext(photos, ratingsOf(photos), stacks),
  albumPaths: albumPathsById(albumTree),
});

/** The photos of the library index that `rules` match, in index order. */
export const matchRules = (rules: LibraryRuleSet, photos: ImageFile[], context: RuleContext) =>
  photos.filter(createRuleMatcher(rules, context));

/** The paths of the open smart album's photos, from the library index; null before the index is read. */
export const getSmartAlbumPaths = (smartAlbum: SmartAlbum): string[] | null => {
  const { libraryIndex, albumTree } = useLibraryStore.getState();
  if (!libraryIndex) return null;
  const stacks = useSettingsStore.getState().appSettings?.imageStacks;
  const context = libraryIndexContext(libraryIndex.photos, albumTree, stacks);
  return matchRules(smartAlbum.rules, libraryIndex.photos, context).map((photo) => photo.path);
};

/** How many photos each smart album has, by id. */
export function countSmartAlbums(
  smartAlbums: SmartAlbum[],
  index: LibraryIndex,
  albumTree: AlbumItem[],
  stacks: ImageStack[] | undefined,
) {
  const context = libraryIndexContext(index.photos, albumTree, stacks);
  return new Map(
    smartAlbums.map((smartAlbum) => [smartAlbum.id, matchRules(smartAlbum.rules, index.photos, context).length]),
  );
}

/** The library folders that hold indexed photos, with the folders between them and their roots, sorted. */
export function listLibraryFolders(photos: ImageFile[], rootPaths: string[]): string[] {
  const folders = new Set<string>(rootPaths);
  for (const photo of photos) {
    const root = rootPaths.find((rootPath) => isPathWithin(photo.path, rootPath));
    if (!root) continue;
    let folder = photo.path.replace(/\?vc=.*$/, '');
    for (;;) {
      const separator = Math.max(folder.lastIndexOf('/'), folder.lastIndexOf('\\'));
      if (separator <= 0) break;
      folder = folder.slice(0, separator);
      if (folders.has(folder) || folder.length < root.length) break;
      folders.add(folder);
    }
  }
  return [...folders].sort((left, right) => left.localeCompare(right, undefined, { numeric: true }));
}
