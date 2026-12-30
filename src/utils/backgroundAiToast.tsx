import { invoke } from '@tauri-apps/api/core';
import i18n from 'i18next';
import { Invokes } from '../components/ui/AppProperties';
import { useProcessStore } from '../store/useProcessStore';
import type { BackgroundAiProgress } from './backgroundActivity';
import { showProgressToast } from './progressToast';

let toast: ReturnType<typeof showProgressToast> | null = null;

const progressContent = ({ done, total }: BackgroundAiProgress) => (
  <div className="flex items-center justify-between gap-3">
    <span>{i18n.t('editor.ai.background.progress', { done, total })}</span>
    <button
      className="shrink-0 rounded-md border border-border-color px-3 py-1 text-text-primary transition-colors hover:bg-surface"
      onClick={() => void invoke(Invokes.CancelBackgroundAi)}
      type="button"
    >
      {i18n.t('editor.ai.cancel')}
    </button>
  </div>
);

/** Shows the job's progress in one toast, with a button that cancels it, and in the activity list. */
export function showBackgroundAiProgress(progress: BackgroundAiProgress) {
  useProcessStore.getState().setProcess({ backgroundAiProgress: progress });
  toast ??= showProgressToast(progressContent(progress));
  toast.update(progressContent(progress), progress.done, progress.total);
}

/** Ends the toast with what the job made. */
export function finishBackgroundAiProgress({ done, total, cancelled }: BackgroundAiProgress) {
  useProcessStore.getState().setProcess({ backgroundAiProgress: null });
  if (!toast) return;
  if (cancelled) toast.done(i18n.t('editor.ai.background.cancelled', { done, total }), 'info');
  else toast.done(i18n.t('editor.ai.background.done', { count: done }));
  toast = null;
}
