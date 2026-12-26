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

const COLLECTION_VIEW_PREFIXES = [
  ALBUM_VIEW_PREFIX,
  KEYWORD_VIEW_PREFIX,
  SMART_ALBUM_VIEW_PREFIX,
  PREVIOUS_IMPORT_VIEW,
  DUPLICATES_VIEW,
];

/**
 * True for album, smart album, keyword, Previous Import and Duplicates views, which have no folder to import or
 * paste into.
 */
export const isCollectionView = (folderPath: string | null | undefined) =>
  !!folderPath && COLLECTION_VIEW_PREFIXES.some((prefix) => folderPath.startsWith(prefix));

/** Whether `path` is `folder` or lies inside it (image paths may carry a `?vc=` suffix). */
export const isPathWithin = (path: string, folder: string) =>
  path === folder || (path.startsWith(folder) && (/[\\/]$/.test(folder) || ['/', '\\'].includes(path[folder.length])));
