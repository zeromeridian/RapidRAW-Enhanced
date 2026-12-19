import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { ImageFile, Invokes } from '../components/ui/AppProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { computeFilteredLibrary } from './useSortedLibrary';
import { selectThumbnailContext } from './useThumbnails';

/** Waits this long after the list last changed, so EXIF batches re-sorting it send it once. */
const PREFETCH_DELAY_MS = 500;

/** The grid's tiles in their order, then the photos hidden in collapsed stacks. */
function folderPaths(displayList: ImageFile[]): string[] {
  const shown = displayList.map((image) => image.path);
  const seen = new Set(shown);
  const hidden = computeFilteredLibrary(useLibraryStore.getState())
    .map((image) => image.path)
    .filter((path) => !seen.has(path));
  return [...shown, ...hidden];
}

/**
 * Sends the open folder's photos to have their missing thumbnails made in the background (Plan
 * item 159): once the folder has loaded, again when its list changes or the thumbnails were
 * invalidated, and an empty list (which stops the fill) when the setting is turned off.
 */
export function useFolderThumbnailPrefetch(displayList: ImageFile[]) {
  const context = useLibraryStore(selectThumbnailContext);
  const isViewLoading = useLibraryStore((state) => state.isViewLoading);
  const isEnabled = useSettingsStore((state) => state.appSettings?.prepareFolderThumbnails ?? true);
  const [invalidations, setInvalidations] = useState(0);
  const lastSentRef = useRef('');

  useEffect(() => {
    const unlisten = listen('thumbnails-invalidated', () => {
      lastSentRef.current = '';
      setInvalidations((count) => count + 1);
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    if (isViewLoading) return;
    const timer = window.setTimeout(() => {
      const paths = isEnabled ? folderPaths(displayList) : [];
      const key = `${context}\n${paths.join('\n')}`;
      if (key === lastSentRef.current) return;
      lastSentRef.current = key;
      invoke(Invokes.PrepareFolderThumbnails, { contextId: context, paths }).catch((err) => {
        console.error('Failed to prepare folder thumbnails:', err);
      });
    }, PREFETCH_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [context, displayList, invalidations, isEnabled, isViewLoading]);
}
