import { useEffect, useMemo, useRef, type ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import { useShallow } from 'zustand/react/shallow';
import { Invokes, Progress } from '../components/ui/AppProperties';
import CancelableProgress from '../components/ui/CancelableProgress';
import { Status } from '../components/ui/ExportImportProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { useProcessStore } from '../store/useProcessStore';
import { type BackgroundTask, type BackgroundTaskKind, openBackgroundActivity } from '../utils/backgroundActivity';
import { LOADING_TOAST_DELAY_MS, showProgressToast } from '../utils/progressToast';

/** How long the toast stays after the work ends, so one step following another does not flicker. */
const LINGER_MS = 500;

interface Activity {
  content: ReactNode;
  progress?: Progress;
  onClick?(): void;
}

/**
 * The background tasks the toast reports. Refresh Folders has its own toast; photo info and the keyword scan show
 * only in the activity list.
 */
const TOAST_TASKS: BackgroundTaskKind[] = ['editThumbnails', 'folderThumbnails', 'aiTagging'];

const NO_PROGRESS: Progress = { current: 0, total: 0 };

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

const isRunning = ({ current = 0, total }: Progress) => total > 0 && current < total;

const cancelImport = () => {
  useProcessStore.getState().setImportState({ status: Status.Cancelling });
  invoke(Invokes.CancelImport).catch((error) => console.error('Failed to cancel the import:', error));
};

const importContent = (progress: Progress, path: string | undefined, isCancelling: boolean) => (
  <CancelableProgress
    cancelLabel={i18n.t('library.import.cancel')}
    detail={path ? fileName(path) : i18n.t('library.import.starting')}
    isCancelling={isCancelling}
    onCancel={cancelImport}
    title={isCancelling ? i18n.t('library.import.cancelling') : i18n.t('library.import.count', { ...progress })}
  />
);

/** The background task whose turn it is, else the next one waiting; a folder still being checked is left out. */
const findTask = (tasks: BackgroundTask[]) => {
  const shown = tasks.filter(({ kind, total }) => TOAST_TASKS.includes(kind) && (total > 0 || kind === 'aiTagging'));
  return shown.find(({ status }) => status === 'running') ?? shown.find(({ status }) => status === 'waiting');
};

const thumbnailsContent = ({ current, total }: Progress) =>
  i18n.t('library.status.preparingThumbnails', { current, total });

const taskContent = ({ kind, current, total }: BackgroundTask) => {
  if (kind !== 'aiTagging') return thumbnailsContent({ current, total });
  return total > 0 ? i18n.t('library.status.indexing', { current, total }) : i18n.t('library.status.indexingStarting');
};

/**
 * The Library's background work, one step at a time and most important first: import, AI model download, opening a
 * folder, reading the library for a smart album, the background tasks (a click opens their list), thumbnails on
 * screen. `null` when nothing runs.
 */
function useLibraryActivity(): Activity | null {
  const process = useProcessStore(
    useShallow((state) => ({
      importState: state.importState,
      aiModelDownloadStatus: state.aiModelDownloadStatus,
      backgroundTasks: state.backgroundTasks,
      thumbnailProgress: state.thumbnailProgress,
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
    if (library.isReadingSmartAlbum) {
      return { content: i18n.t('modals.smartAlbum.readingLibrary'), onClick: openBackgroundActivity };
    }
    const task = findTask(process.backgroundTasks);
    if (task) return { content: taskContent(task), progress: task, onClick: openBackgroundActivity };
    const { thumbnailProgress } = process;
    if (isRunning(thumbnailProgress)) {
      return { content: thumbnailsContent(thumbnailProgress), progress: thumbnailProgress };
    }
    return null;
  }, [process, library]);
}

/**
 * Reports the Library's background work in one bottom-right toast, like every other progress (Plan item 166, owner
 * 2026-12-26: consistent design). It shows only once the work has run for a moment, follows it step by step and
 * closes quietly when it ends. A click on a background task opens the activity list instead (Plan item 177), and the
 * toast stays away until the work ends. A failed import shows its error.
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
    const show = (shown: ReturnType<typeof showProgressToast>, { content, progress, onClick }: Activity) => {
      const { current = 0, total } = progress ?? NO_PROGRESS;
      shown.update(content, current, total, onClick);
    };
    if (toastRef.current) {
      show(toastRef.current, activity);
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
      show(shown, current);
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
