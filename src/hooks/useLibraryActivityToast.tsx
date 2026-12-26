import { useEffect, useMemo, useRef, type MouseEvent, type ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import { useShallow } from 'zustand/react/shallow';
import { Invokes, Progress } from '../components/ui/AppProperties';
import { Status } from '../components/ui/ExportImportProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { useProcessStore } from '../store/useProcessStore';
import { LOADING_TOAST_DELAY_MS, showProgressToast } from '../utils/progressToast';

/** How long the toast stays after the work ends, so one step following another does not flicker. */
const LINGER_MS = 500;

interface Activity {
  content: ReactNode;
  progress?: Progress;
}

const NO_PROGRESS: Progress = { current: 0, total: 0 };

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

const isRunning = ({ current = 0, total }: Progress) => total > 0 && current < total;

const cancelImport = (event: MouseEvent) => {
  // The toast stays to show the cancelling.
  event.stopPropagation();
  useProcessStore.getState().setImportState({ status: Status.Cancelling });
  invoke(Invokes.CancelImport).catch((error) => console.error('Failed to cancel the import:', error));
};

const importContent = (progress: Progress, path: string | undefined, isCancelling: boolean) => (
  <div className="flex items-center justify-between gap-3 min-w-0">
    <div className="flex flex-col min-w-0">
      <span className="tabular-nums">
        {isCancelling ? i18n.t('library.import.cancelling') : i18n.t('library.import.count', { ...progress })}
      </span>
      <span className="truncate text-xs text-text-secondary">
        {path ? fileName(path) : i18n.t('library.import.starting')}
      </span>
    </div>
    <button
      className="shrink-0 rounded-md border border-border-color px-3 py-1 text-text-primary transition-colors hover:bg-surface disabled:opacity-50"
      disabled={isCancelling}
      onClick={cancelImport}
      type="button"
    >
      {i18n.t('library.import.cancel')}
    </button>
  </div>
);

/**
 * The Library's background work, one step at a time and most important first: import, AI model download, opening a
 * folder, indexing, reading the library for a smart album, preparing thumbnails. `null` when nothing runs.
 */
function useLibraryActivity(): Activity | null {
  const process = useProcessStore(
    useShallow((state) => ({
      importState: state.importState,
      aiModelDownloadStatus: state.aiModelDownloadStatus,
      isIndexing: state.isIndexing,
      indexingProgress: state.indexingProgress,
      thumbnailProgress: state.thumbnailProgress,
      folderThumbnailProgress: state.folderThumbnailProgress,
      isThumbnailRefreshFollowed: state.isThumbnailRefreshFollowed,
    })),
  );
  const library = useLibraryStore(
    useShallow((state) => ({
      isViewLoading: state.isViewLoading,
      pendingFolderPath: state.pendingFolderPath,
      isReadingSmartAlbum: !!state.activeSmartAlbumId && (!state.libraryIndex || state.libraryIndex.isScanning),
    })),
  );

  return useMemo(() => {
    const { importState } = process;
    if (importState.status === Status.Importing || importState.status === Status.Cancelling) {
      const progress = importState.progress ?? NO_PROGRESS;
      const isCancelling = importState.status === Status.Cancelling;
      return { content: importContent(progress, importState.path, isCancelling), progress };
    }
    if (process.aiModelDownloadStatus) {
      return { content: i18n.t('library.status.downloading', { status: process.aiModelDownloadStatus }) };
    }
    if (library.isViewLoading && library.pendingFolderPath) {
      return { content: i18n.t('library.status.opening', { name: fileName(library.pendingFolderPath) }) };
    }
    if (process.isIndexing) {
      const progress = process.indexingProgress;
      const content =
        progress.total > 0
          ? i18n.t('library.status.indexing', { ...progress })
          : i18n.t('library.status.indexingStarting');
      return { content, progress };
    }
    if (library.isReadingSmartAlbum) return { content: i18n.t('modals.smartAlbum.readingLibrary') };
    // Refresh Folders follows its own thumbnails in its own toast.
    const visible = process.isThumbnailRefreshFollowed ? NO_PROGRESS : process.thumbnailProgress;
    const thumbnails = [visible, process.folderThumbnailProgress].find(isRunning);
    if (thumbnails) {
      return { content: i18n.t('library.status.preparingThumbnails', { ...thumbnails }), progress: thumbnails };
    }
    return null;
  }, [process, library]);
}

/**
 * Reports the Library's background work in one bottom-right toast, like every other progress (Plan item 166, owner
 * 2026-12-26: consistent design). It shows only once the work has run for a moment, follows it step by step and
 * closes quietly when it ends; clicked away, it stays away until the work ends. A failed import shows its error.
 */
export function useLibraryActivityToast() {
  const activity = useLibraryActivity();
  const toastRef = useRef<ReturnType<typeof showProgressToast> | null>(null);
  const showTimer = useRef<number | undefined>(undefined);
  const hideTimer = useRef<number | undefined>(undefined);
  const isClickedAway = useRef(false);
  const activityRef = useRef(activity);

  useEffect(() => {
    activityRef.current = activity;
    window.clearTimeout(hideTimer.current);
    if (!activity) {
      window.clearTimeout(showTimer.current);
      showTimer.current = undefined;
      isClickedAway.current = false;
      hideTimer.current = window.setTimeout(() => {
        const shown = toastRef.current;
        toastRef.current = null;
        shown?.dismiss();
      }, LINGER_MS);
      return;
    }
    const { content, progress = NO_PROGRESS } = activity;
    if (toastRef.current) {
      toastRef.current.update(content, progress.current ?? 0, progress.total);
      return;
    }
    if (isClickedAway.current || showTimer.current !== undefined) return;
    showTimer.current = window.setTimeout(() => {
      showTimer.current = undefined;
      const current = activityRef.current;
      if (!current) return;
      const shown = showProgressToast(current.content, () => {
        // Clicked away by the user (a quiet close clears the ref first): stay away until the work ends.
        if (toastRef.current !== shown) return;
        toastRef.current = null;
        isClickedAway.current = true;
      });
      toastRef.current = shown;
      if (current.progress) shown.update(current.content, current.progress.current ?? 0, current.progress.total);
    }, LOADING_TOAST_DELAY_MS);
  }, [activity]);

  useEffect(
    () => () => {
      window.clearTimeout(showTimer.current);
      window.clearTimeout(hideTimer.current);
      const shown = toastRef.current;
      toastRef.current = null;
      shown?.dismiss();
    },
    [],
  );

  const { status, errorMessage } = useProcessStore(
    useShallow((state) => ({ status: state.importState.status, errorMessage: state.importState.errorMessage })),
  );
  useEffect(() => {
    if (status === Status.Error) toast.error(i18n.t('library.import.failed', { error: errorMessage }));
  }, [status, errorMessage]);
}
