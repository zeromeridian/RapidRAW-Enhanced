import type { ReactNode } from 'react';
import { toast, type Id, type TypeOptions } from 'react-toastify';

/** How long a task runs before `showLoadingToastAfterDelay` shows its note. */
const LOADING_TOAST_DELAY_MS = 1000;

/**
 * A loading note (spinner, no bar) for a task that is usually quick, shown only once it has run
 * for about a second (deleting many photos). Call the returned function when the task ends.
 */
export function showLoadingToastAfterDelay(message: string): () => void {
  let id: Id | null = null;
  const timer = setTimeout(() => {
    id = toast.loading(message);
  }, LOADING_TOAST_DELAY_MS);
  return () => {
    clearTimeout(timer);
    if (id !== null) toast.dismiss(id);
  };
}

/**
 * A loading toast with a progress bar for a longer task (Read XMP from Folder, Refresh Folders,
 * background AI results), so it is clear something is happening. Its text may carry a button.
 */
export function showProgressToast(message: ReactNode) {
  const id = toast.loading(message);
  const finish = (render: string, type: TypeOptions, autoClose: number) =>
    // `progress: undefined` hands the bar back to `autoClose`.
    toast.update(id, { autoClose, isLoading: false, progress: undefined, render, type });
  return {
    /** A controlled bar closes the toast at 1, so it stops just short until `done`. */
    update: (render: ReactNode, current: number, total: number) =>
      toast.update(id, { progress: total > 0 ? Math.min(current / total, 0.99) : undefined, render }),
    done: (render: string, type: TypeOptions = 'success') => finish(render, type, 5000),
    fail: (render: string) => finish(render, 'error', 8000),
  };
}
