import { useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { toast } from 'react-toastify';
import { Invokes } from '../components/ui/AppProperties';
import { AlbumPublished, PublishPlan, PublishSettings } from '../components/ui/ExportImportProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { getOpenAlbum, getOpenAlbumPublishStatus } from '../utils/albums';
import { NO_ACCESS } from '../utils/sftpAccess';

/** Rust `EDITS_SAVED_EVENT`: the photos of each batch of saved edits. */
const EDITS_SAVED_EVENT = 'edits-saved';

let refreshId = 0;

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
