import { invoke } from '@tauri-apps/api/core';
import type { TFunction } from 'i18next';
import { toast } from 'react-toastify';
import { Album, AlbumItem, ImageFile, Invokes } from '../components/ui/AppProperties';
import type { PublishPlan } from '../components/ui/ExportImportProperties';
import type { LibrarySection } from './libraryViews';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';

/** Album helpers shared by the album tree, the right-click menus, the menu bar and the keys (Plan item 75). */

export const findAlbum = (nodes: AlbumItem[], albumId: string): Album | null => {
  for (const node of nodes) {
    if (node.id === albumId && node.type === 'album') return node as Album;
    if (node.type === 'group') {
      const found = findAlbum(node.children, albumId);
      if (found) return found;
    }
  }
  return null;
};

export const refreshAlbumTree = async (): Promise<AlbumItem[]> => {
  const albumTree = await invoke<AlbumItem[]>(Invokes.GetAlbums);
  useLibraryStore.getState().setLibrary({ albumTree });
  return albumTree;
};

/** Reads the photos of the last import (Plan item 138) into the store; resolves to them, none before the first. */
export const refreshPreviousImport = async (): Promise<string[]> => {
  const previousImportPaths = await invoke<string[] | null>(Invokes.GetPreviousImport);
  useLibraryStore.getState().setLibrary({ previousImportPaths });
  return previousImportPaths ?? [];
};

/** Adds `paths` to an album; resolves to how many were not in it yet. */
export const addPhotosToAlbum = async (albumId: string, paths: string[]): Promise<number> => {
  const album = findAlbum(useLibraryStore.getState().albumTree, albumId);
  const added = album ? paths.filter((path) => !album.images.includes(path)).length : paths.length;
  await invoke(Invokes.AddToAlbum, { albumId, paths });
  await refreshAlbumTree();
  return added;
};

/** Says how many photos `addPhotosToAlbum` added, or that they were all in the album already. */
export const toastAddedToAlbum = (t: TFunction, added: number, albumName: string) =>
  added > 0
    ? toast.success(t('library.albums.addedToAlbum', { count: added, album: albumName }))
    : toast.info(t('library.albums.alreadyInAlbum', { album: albumName }));

/** Removes `paths` from an album; resolves to the saved album tree. */
export const removePhotosFromAlbum = async (albumId: string, paths: string[]): Promise<AlbumItem[]> => {
  const tree = structuredClone(useLibraryStore.getState().albumTree);
  const album = findAlbum(tree, albumId);
  if (album) album.images = album.images.filter((path) => !paths.includes(path));
  await invoke(Invokes.SaveAlbums, { tree });
  return refreshAlbumTree();
};

/**
 * The target album, Lightroom Classic's target collection: the one the target key and Add to Target Album
 * fill. `null` when none is set or the saved one no longer exists.
 */
export const getTargetAlbum = (): Album | null => {
  const targetAlbumId = useSettingsStore.getState().appSettings?.targetAlbumId;
  return targetAlbumId ? findAlbum(useLibraryStore.getState().albumTree, targetAlbumId) : null;
};

export const setTargetAlbumId = (targetAlbumId: string | null) => {
  const { appSettings, handleSettingsChange } = useSettingsStore.getState();
  if (appSettings && (appSettings.targetAlbumId ?? null) !== targetAlbumId) {
    void handleSettingsChange({ ...appSettings, targetAlbumId });
  }
};

type LibraryStoreState = ReturnType<typeof useLibraryStore.getState>;

/** The album shown in the Library. */
export const getOpenAlbum = (
  { activeAlbumId, albumTree }: Pick<LibraryStoreState, 'activeAlbumId' | 'albumTree'> = useLibraryStore.getState(),
) => (activeAlbumId ? findAlbum(albumTree, activeAlbumId) : null);

/** The open album's Publish state; `null` while it is not published, or while its state is being read. */
export const getOpenAlbumPublishStatus = (
  {
    activeAlbumId,
    albumPublishStatus,
  }: Pick<LibraryStoreState, 'activeAlbumId' | 'albumPublishStatus'> = useLibraryStore.getState(),
) => (albumPublishStatus && albumPublishStatus.albumId === activeAlbumId ? albumPublishStatus : null);

/**
 * The photos among `paths` that Mark as Up-to-Date takes (owner 2026-12-11): those in the open published album's
 * Modified section. `null` when the open album is not published.
 */
export const getModifiedPublishedPaths = (paths: string[]) => {
  const status = getOpenAlbumPublishStatus();
  return status ? { albumId: status.albumId, paths: paths.filter((path) => status.plan.changed.includes(path)) } : null;
};

/**
 * The sections of a published album's grid, in their order, after Lightroom Classic's published collections:
 * new photos, changed photos to republish, published photos. Photos whose original is missing are not listed in
 * an album (`get_album_images`); the status line names them instead (`PublishStatusLine`).
 */
export const PUBLISH_SECTIONS = ['new', 'changed', 'published'] as const;
export type PublishSection = (typeof PUBLISH_SECTIONS)[number];

/** Orders photos by publish section, each keeping the sort order; empty sections are left out. */
export const splitByPublishSection = (images: ImageFile[], plan: PublishPlan) => {
  const sectionOf = new Map<string, PublishSection>([
    ...plan.new.map((path): [string, PublishSection] => [path, 'new']),
    ...plan.changed.map((path): [string, PublishSection] => [path, 'changed']),
  ]);
  const bySection: Record<PublishSection, ImageFile[]> = { new: [], changed: [], published: [] };
  images.forEach((image) => bySection[sectionOf.get(image.path) ?? 'published'].push(image));
  const filled = PUBLISH_SECTIONS.filter((section) => bySection[section].length > 0);
  return {
    displayList: filled.flatMap((section) => bySection[section]),
    sections: filled.map((section): LibrarySection => ({
      kind: 'publish',
      id: section,
      count: bySection[section].length,
    })),
  };
};

/**
 * The album the Library's Export panel opens on (Plan item 123, owner 2026-12-10): the open album or smart album,
 * while it has photos, even when photos are selected; the panel's Album | Selection switch exports the selection.
 */
export const getAlbumToExport = (
  state: Pick<
    LibraryStoreState,
    'activeAlbumId' | 'activeSmartAlbumId' | 'albumTree' | 'imageList'
  > = useLibraryStore.getState(),
): string | null => {
  if (state.activeSmartAlbumId) return state.imageList.length > 0 ? state.activeSmartAlbumId : null;
  const album = getOpenAlbum(state);
  return album?.images.length ? album.id : null;
};

/** Export Album… (Plan item 76): the Library export panel with the album's photos, the selection untouched. */
export const openAlbumExport = (albumId: string) =>
  useUIStore.getState().setUI({ isLibraryExportPanelVisible: true, exportAlbumId: albumId });

/**
 * For albums no longer in `albumTree` (deleted, or with their group): forgets the target album, closes the
 * album's export panel and leaves the open album's view for the folder shown before it.
 */
export const forgetMissingAlbums = (albumTree: AlbumItem[]) => {
  const targetAlbumId = useSettingsStore.getState().appSettings?.targetAlbumId;
  if (targetAlbumId && !findAlbum(albumTree, targetAlbumId)) setTargetAlbumId(null);
  const { exportAlbumId, setUI } = useUIStore.getState();
  if (exportAlbumId && !findAlbum(albumTree, exportAlbumId)) {
    setUI({ isLibraryExportPanelVisible: false, exportAlbumId: null });
  }
  const { activeAlbumId } = useLibraryStore.getState();
  if (activeAlbumId && !findAlbum(albumTree, activeAlbumId)) useUIStore.getState().collectionLeaveHandler?.();
};
