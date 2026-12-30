import type { ReactNode } from 'react';
import { toast, type Id, type TypeOptions } from 'react-toastify';

/**
 * Every toast (the `ToastContainer` in `App.tsx`) stands out from the panels behind it, whatever
 * it reports, in one design: a subtle orange ground with its frame, bar and spinner (`styles.css`)
 * in the notice color (owner, 2026-12-16: "very obvious … with consistent design").
 */
export const TOAST_CLASS =
  'relative flex min-h-16 p-4 rounded-lg justify-between overflow-hidden cursor-pointer mb-4 bg-notice-ground! text-text-primary! border! border-notice! shadow-2xl! tabular-nums min-w-[min(320px,100vw)]! max-w-[min(640px,calc(100vw-2rem))]!';
export const TOAST_PROGRESS_CLASS = 'bg-notice!';

/** How long a task runs before `showLoadingToastAfterDelay` (or the library activity toast) shows its note. */
export const LOADING_TOAST_DELAY_MS = 1000;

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
 * `onClose` runs when the toast goes, also when the user clicks it away.
 */
export function showProgressToast(message: ReactNode, onClose?: () => void) {
  const id = toast.loading(message, { onClose });
  const finish = (render: string, type: TypeOptions, autoClose: number) =>
    // `progress: undefined` hands the bar back to `autoClose`.
    toast.update(id, { autoClose, isLoading: false, onClick: undefined, progress: undefined, render, type });
  return {
    /**
     * A controlled bar closes the toast at 1, so it stops just short until `done`. With `onClick` a click on the
     * toast runs it and closes the toast (react-toastify reports clicks only on a toast that a click closes).
     */
    update: (render: ReactNode, current: number, total: number, onClick?: () => void) =>
      toast.update(id, {
        closeOnClick: !!onClick,
        onClick,
        progress: total > 0 ? Math.min(current / total, 0.99) : undefined,
        render,
      }),
    done: (render: string, type: TypeOptions = 'success') => finish(render, type, 5000),
    fail: (render: string) => finish(render, 'error', 8000),
    /** Closes the toast without a closing note, for background work that ends quietly. */
    dismiss: () => toast.dismiss(id),
  };
}
