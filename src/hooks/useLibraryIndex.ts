import { useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import { Invokes } from '../components/ui/AppProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { LibraryIndex, refreshSmartAlbums } from '../utils/smartAlbums';
import { LIBRARY_INDEX_UPDATED_EVENT, useIndexedLibraryRoots } from './useKeywordIndex';

// Changes reported close together (a scan's batches, edits) are read once.
const INDEX_RELOAD_DELAY_MS = 300;

/**
 * Reads the smart albums once and, while there are any, keeps every indexed photo in `libraryIndex` (Plan item 78):
 * the library roots are indexed, and the photos are read again whenever the backend reports a change. Without smart
 * albums nothing is read.
 */
export function useLibraryIndex() {
  const hasSmartAlbums = useLibraryStore((state) => state.smartAlbums.length > 0);
  useIndexedLibraryRoots(hasSmartAlbums);

  useEffect(() => {
    refreshSmartAlbums().catch((error) => console.error('Failed to load smart albums:', error));
  }, []);

  useEffect(() => {
    const { setLibrary } = useLibraryStore.getState();
    if (!hasSmartAlbums) {
      setLibrary({ libraryIndex: null });
      return;
    }
    let isActive = true;
    let timer: number | undefined;
    // Only the newest read applies: an earlier, slower one must not replace a later one.
    let latestLoad = 0;
    const load = () => {
      const thisLoad = ++latestLoad;
      return invoke<LibraryIndex>(Invokes.GetLibraryIndexPhotos)
        .then((libraryIndex) => isActive && thisLoad === latestLoad && setLibrary({ libraryIndex }))
        .catch((error) => console.error('Failed to load the library index:', error));
    };
    const unlisten = listen(LIBRARY_INDEX_UPDATED_EVENT, () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(load, INDEX_RELOAD_DELAY_MS);
    });
    void load();
    return () => {
      isActive = false;
      window.clearTimeout(timer);
      void unlisten.then((stop) => stop());
    };
  }, [hasSmartAlbums]);
}
