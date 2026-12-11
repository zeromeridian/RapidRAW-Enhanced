import { useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { toast } from 'react-toastify';
import { Invokes } from '../components/ui/AppProperties';
import { AlbumPublished, PublishedAlbum, PublishPlan, PublishSettings } from '../components/ui/ExportImportProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { usePublishStore } from '../store/usePublishStore';
import { findAlbum, getOpenAlbum, getOpenAlbumPublishStatus } from '../utils/albums';
import { NO_ACCESS } from '../utils/sftpAccess';

/** Rust `EDITS_SAVED_EVENT`: the photos of each batch of saved edits. */
const EDITS_SAVED_EVENT = 'edits-saved';

let refreshId = 0;
let listId = 0;

/**
 * Reads every published album with its remembered count of waiting photos into `publishedAlbums`, for the album
 * list (Plan item 123 step 4, owner 2026-12-11): from the publish records alone, never a photo.
 */
export async function refreshPublishedAlbums() {
  const id = ++listId;
  try {
    const albums = await invoke<PublishedAlbum[]>(Invokes.ListPublishedAlbums);
    if (id === listId) {
      usePublishStore.setState({ publishedAlbums: new Map(albums.map((album) => [album.albumId, album])) });
    }
  } catch (error) {
    if (id === listId) toast.error(String(error));
  }
}

/** Puts the open album's state, just read (and remembered by the backend), into `publishedAlbums`. */
const showInAlbumList = (albumId: string, settings: PublishSettings | null, plan: PublishPlan | null) => {
  const publishedAlbums = new Map(usePublishStore.getState().publishedAlbums);
  if (settings && plan) {
    publishedAlbums.set(albumId, {
      albumId,
      isSftp: settings.sftp !== undefined,
      waiting: plan.new.length + plan.changed.length,
    });
  } else if (!publishedAlbums.delete(albumId)) {
    return;
  }
  // A list read before this would be older.
  listId++;
  usePublishStore.setState({ publishedAlbums });
};

/**
 * Reads the open album's Publish setup and what a Publish would do now (an SFTP album is not connected to for it)
 * into `albumPublishStatus`; `null` when the open album is not published.
 */
export async function refreshAlbumPublishStatus() {
  const id = ++refreshId;
  const { rootPaths, setLibrary } = useLibraryStore.getState();
  const albumId = getOpenAlbum()?.id ?? null;
  try {
    const settings = albumId ? await invoke<PublishSettings | null>(Invokes.GetAlbumPublishing, { albumId }) : null;
    const plan = settings
      ? await invoke<PublishPlan>(Invokes.PlanAlbumPublish, {
          albumId,
          baseOriginFolders: rootPaths,
          republishAll: false,
          checkDestination: false,
          ...NO_ACCESS,
        })
      : null;
    if (id !== refreshId) return;
    setLibrary({ albumPublishStatus: albumId && settings && plan ? { albumId, settings, plan } : null });
    if (albumId) showInAlbumList(albumId, settings, plan);
  } catch (error) {
    if (id === refreshId) toast.error(String(error));
  }
}

/**
 * Keeps the open album's Publish state current (Plan item 77): read when the album opens or its photos change, and
 * again after an edit of one of its photos (the backend sends saves in batches) or a Publish of it.
 */
export function useAlbumPublishStatus() {
  const albumId = useLibraryStore((state) => state.activeAlbumId);
  const albumPhotos = useLibraryStore((state) => getOpenAlbum(state)?.images);
  const rootPaths = useLibraryStore((state) => state.rootPaths);
  const isPublished = useLibraryStore((state) => getOpenAlbumPublishStatus(state) !== null);

  useEffect(() => {
    void refreshAlbumPublishStatus();
  }, [albumId, albumPhotos, rootPaths]);

  useEffect(() => {
    if (!albumId) return;
    const unlisten = listen<AlbumPublished>('album-published', (event) => {
      if (event.payload.albumId === albumId) void refreshAlbumPublishStatus();
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, [albumId]);

  // The album list's published albums: read again when albums change (the backend counts photos added to one).
  const albumTree = useLibraryStore((state) => state.albumTree);
  useEffect(() => {
    void refreshPublishedAlbums();
  }, [albumTree]);

  useEffect(() => {
    const published = listen<AlbumPublished>('album-published', () => void refreshPublishedAlbums());
    // The backend has counted the edited photos before this event; the open album is read again above.
    const edited = listen<string[]>(EDITS_SAVED_EVENT, (event) => {
      const { albumTree, activeAlbumId } = useLibraryStore.getState();
      const photos = new Set(event.payload);
      const isClosedAlbumEdited = [...usePublishStore.getState().publishedAlbums.keys()].some(
        (id) => id !== activeAlbumId && findAlbum(albumTree, id)?.images.some((path) => photos.has(path)),
      );
      if (isClosedAlbumEdited) void refreshPublishedAlbums();
    });
    return () => {
      published.then((stop) => stop());
      edited.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    if (!isPublished || !albumPhotos) return;
    const photos = new Set(albumPhotos);
    const unlisten = listen<string[]>(EDITS_SAVED_EVENT, (event) => {
      if (event.payload.some((path) => photos.has(path))) void refreshAlbumPublishStatus();
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, [albumPhotos, isPublished]);
}
