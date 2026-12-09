// `currentFolderPath` labels for library views that list images from anywhere in the library.
export const ALBUM_VIEW_PREFIX = 'Album: ';
export const KEYWORD_VIEW_PREFIX = 'Keyword: ';
export const SMART_ALBUM_VIEW_PREFIX = 'Smart Album: ';

const COLLECTION_VIEW_PREFIXES = [ALBUM_VIEW_PREFIX, KEYWORD_VIEW_PREFIX, SMART_ALBUM_VIEW_PREFIX];

/** True for album, smart album and keyword views, which have no folder to import or paste into. */
export const isCollectionView = (folderPath: string | null | undefined) =>
  !!folderPath && COLLECTION_VIEW_PREFIXES.some((prefix) => folderPath.startsWith(prefix));

/** Whether `path` is `folder` or lies inside it (image paths may carry a `?vc=` suffix). */
export const isPathWithin = (path: string, folder: string) =>
  path === folder || (path.startsWith(folder) && (/[\\/]$/.test(folder) || ['/', '\\'].includes(path[folder.length])));
