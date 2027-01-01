import type { PublishSection } from './albums';
import type { DuplicateGroup } from './duplicates';

/**
 * A run of the sorted Library list under one header row (`LibraryGrid`), `count` photos long: a published album's
 * section, or a group of duplicates.
 */
export type LibrarySection =
  | { kind: 'publish'; id: PublishSection; count: number }
  | { kind: 'duplicate'; id: string; count: number; group: DuplicateGroup };

// `currentFolderPath` labels for library views that list images from anywhere in the library.
export const ALBUM_VIEW_PREFIX = 'Album: ';
export const KEYWORD_VIEW_PREFIX = 'Keyword: ';
export const SMART_ALBUM_VIEW_PREFIX = 'Smart Album: ';
/** The photos of the last import (Plan item 138, `previous_import.rs`); the whole label, not a prefix. */
export const PREVIOUS_IMPORT_VIEW = 'Previous Import';
/** The last duplicate search's groups (Plan item 151, `duplicate_finder.rs`); the whole label, not a prefix. */
export const DUPLICATES_VIEW = 'Duplicates';
/** Several folders shown together (Plan item 175); their paths are in `activeFolderPaths`. */
export const FOLDERS_VIEW_PREFIX = 'Folders: ';

const COLLECTION_VIEW_PREFIXES = [
  ALBUM_VIEW_PREFIX,
  KEYWORD_VIEW_PREFIX,
  SMART_ALBUM_VIEW_PREFIX,
  PREVIOUS_IMPORT_VIEW,
  DUPLICATES_VIEW,
  FOLDERS_VIEW_PREFIX,
];

/**
 * True for album, smart album, keyword, Previous Import, Duplicates and several-folders views, which have no single
 * folder to import or paste into.
 */
export const isCollectionView = (folderPath: string | null | undefined) =>
  !!folderPath && COLLECTION_VIEW_PREFIXES.some((prefix) => folderPath.startsWith(prefix));

/** The folders the open view lists: one, several, or none in any other view. */
export const openFoldersOf = ({
  currentFolderPath,
  activeFolderPaths,
}: {
  currentFolderPath: string | null;
  activeFolderPaths: string[];
}) => {
  if (activeFolderPaths.length > 0) return activeFolderPaths;
  return currentFolderPath && !isCollectionView(currentFolderPath) ? [currentFolderPath] : [];
};

/** The view label of several folders: their names, then the folder that holds them all, if there is one. */
export const foldersViewLabel = (paths: string[]) => {
  const separator = paths.some((path) => path.includes('/')) ? '/' : '\\';
  const parts = paths.map((path) => path.split(separator));
  let shared = 0;
  while (parts.every((part) => shared < part.length - 1 && part[shared] === parts[0][shared])) shared++;
  const names = parts.map((part) => part.slice(shared).join(separator)).join(', ');
  const parent = parts[0].slice(0, shared).join(separator);
  return `${FOLDERS_VIEW_PREFIX}${names}${parent ? ` (${parent})` : ''}`;
};

/** `path` from its library root on, the root's own name included; unchanged when it lies in none of `rootPaths`. */
export const pathFromRoot = (path: string, rootPaths: string[]) => {
  const root = rootPaths
    .filter((rootPath) => isPathWithin(path, rootPath))
    .reduce((longest, rootPath) => (rootPath.length > longest.length ? rootPath : longest), '');
  const separator = root.includes('/') ? '/' : '\\';
  return path.slice(root.replace(/[\\/]+$/, '').lastIndexOf(separator) + 1);
};

/** The open view's name for the Library header, with every folder shown from its library root on. */
export const shownViewLabel = (currentFolderPath: string, activeFolderPaths: string[], rootPaths: string[]) =>
  activeFolderPaths.length > 0
    ? foldersViewLabel(activeFolderPaths.map((path) => pathFromRoot(path, rootPaths)))
    : pathFromRoot(currentFolderPath, rootPaths);

/**
 * The folders selected after a click on `path`: Shift selects the range from the first selected folder (`shown` holds
 * the rows of each section of the tree, top to bottom), Cmd/Ctrl adds or removes it, a plain click selects it alone.
 * The last selected folder stays selected.
 */
export const folderSelectionAfterClick = (
  selected: string[],
  path: string,
  { isRange, isToggle }: { isRange: boolean; isToggle: boolean },
  shown: string[][],
) => {
  const anchor = selected[0];
  const rows = isRange ? shown.find((section) => section.includes(anchor) && section.includes(path)) : undefined;
  if (rows) {
    const from = rows.indexOf(anchor);
    const to = rows.indexOf(path);
    // The anchor stays first, so the next Shift-click starts from it too.
    return from <= to ? rows.slice(from, to + 1) : rows.slice(to, from + 1).reverse();
  }
  if (!isToggle) return [path];
  if (!selected.includes(path)) return [...selected, path];
  return selected.length > 1 ? selected.filter((folder) => folder !== path) : selected;
};

/** Whether the photo at `path` (a `?vc=` suffix is fine) lies in `folder` itself, not in a subfolder. */
export const isPhotoDirectlyIn = (path: string, folder: string) =>
  isPathWithin(path, folder) &&
  !/[\\/]/.test(
    path
      .split('?vc=')[0]
      .slice(folder.length)
      .replace(/^[\\/]/, ''),
  );

/** Whether `path` is `folder` or lies inside it (image paths may carry a `?vc=` suffix). */
export const isPathWithin = (path: string, folder: string) =>
  path === folder || (path.startsWith(folder) && (/[\\/]$/.test(folder) || ['/', '\\'].includes(path[folder.length])));
