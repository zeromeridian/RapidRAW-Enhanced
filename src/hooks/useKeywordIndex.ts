import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import { Invokes } from '../components/ui/AppProperties';
import { useLibraryStore } from '../store/useLibraryStore';

export interface KeywordCount {
  keyword: string;
  count: number;
}

export interface KeywordIndex {
  // User keyword paths without the `user:` prefix
  keywords: KeywordCount[];
  aiTags: KeywordCount[];
  isScanning: boolean;
}

/** Sent by the backend when the library index (keywords and smart album data) changed or a scan began or ended. */
export const LIBRARY_INDEX_UPDATED_EVENT = 'keyword-index-updated';

const EMPTY_INDEX: KeywordIndex = { keywords: [], aiTags: [], isScanning: false };
// Roots already requested this session; the backend scans only roots it never scanned.
let refreshedRootsKey: string | null = null;

/** The Keyword List's Rescan Keywords: reads every library root, re-reading changed sidecars. */
export const rescanKeywordIndex = () =>
  invoke(Invokes.RefreshKeywordIndex, { rootPaths: useLibraryStore.getState().rootPaths, rescanAll: true }).catch(
    (error) => console.error('Failed to rescan the keyword index:', error),
  );

/**
 * Has the backend index every library root it never scanned. A root is scanned once, the first
 * time; afterwards opened folders and ThisIsRAW's own edits keep the index current, so a launch
 * reads nothing (Plan item 71). Used by the Keyword List and, while there are any, by smart albums.
 */
export function useIndexedLibraryRoots(isEnabled = true) {
  const rootPaths = useLibraryStore((state) => state.rootPaths);
  const rootsKey = rootPaths.join('\n');

  useEffect(() => {
    // Before the roots are loaded there is nothing to scan.
    if (!isEnabled || rootPaths.length === 0 || refreshedRootsKey === rootsKey) return;
    refreshedRootsKey = rootsKey;
    invoke(Invokes.RefreshKeywordIndex, { rootPaths }).catch((error) =>
      console.error('Failed to refresh the keyword index:', error),
    );
  }, [isEnabled, rootPaths, rootsKey]);
}

/** The library-wide keyword index, reloaded whenever the backend reports an update. */
export function useKeywordIndex() {
  const [index, setIndex] = useState<KeywordIndex>(EMPTY_INDEX);
  useIndexedLibraryRoots();

  useEffect(() => {
    let isActive = true;
    const load = () =>
      invoke<KeywordIndex>(Invokes.GetKeywordIndex)
        .then((loaded) => isActive && setIndex(loaded))
        .catch((error) => console.error('Failed to load the keyword index:', error));

    const unlisten = listen(LIBRARY_INDEX_UPDATED_EVENT, load);
    void load();
    return () => {
      isActive = false;
      void unlisten.then((stop) => stop());
    };
  }, []);

  return index;
}
