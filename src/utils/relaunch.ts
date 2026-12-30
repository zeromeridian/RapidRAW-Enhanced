import { invoke } from '@tauri-apps/api/core';
import { relaunch } from '@tauri-apps/plugin-process';
import i18n, { type ParseKeys } from 'i18next';
import { toast } from 'react-toastify';
import { Invokes } from '../components/ui/AppProperties';
import { confirmDiscardLutProject } from '../store/useLutStudioStore';
import { waitForSettingsSaves } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { flushPendingSaves } from './pendingSaves';

/** Work a restart would lose: `library::known::UnfinishedJob`, and a merge started without its dialog. */
type UnfinishedJob =
  'import' | 'export' | 'presetBatch' | 'backgroundAi' | 'duplicateSearch' | 'keywordChange' | 'merge';

const JOB_LABELS: Record<UnfinishedJob, ParseKeys> = {
  import: 'relaunch.jobs.import',
  export: 'relaunch.jobs.export',
  presetBatch: 'relaunch.jobs.presetBatch',
  backgroundAi: 'relaunch.jobs.backgroundAi',
  duplicateSearch: 'relaunch.jobs.duplicateSearch',
  keywordChange: 'relaunch.jobs.keywordChange',
  merge: 'relaunch.jobs.merge',
};

/** Whether such work runs; the user is then told which. */
const isBusy = async () => {
  const job = useUIStore.getState().isMergingWithoutDialog
    ? 'merge'
    : await invoke<UnfinishedJob | null>(Invokes.GetUnfinishedJob);
  if (!job) return false;
  toast.warning(i18n.t('relaunch.busy', { job: i18n.t(JOB_LABELS[job]) }), { toastId: 'relaunch-busy' });
  return true;
};

/**
 * Starts the app again without losing anything: refuses while work runs that cannot go on later, asks about unsaved
 * LUT Studio changes and does every delayed save. `prepare` runs last, and nothing restarts when it fails; its error
 * then shows after `failed`. The Library's background tasks just stop and go on another time.
 */
export async function relaunchApp(prepare: () => Promise<unknown>, failed: string) {
  const start = async () => {
    try {
      // Asked again after the question about LUT Studio, which may have stayed open.
      if (await isBusy()) return;
      await flushPendingSaves();
      await waitForSettingsSaves();
      await prepare();
      await relaunch();
    } catch (error) {
      toast.error(`${failed}: ${error}`, { autoClose: false });
    }
  };
  try {
    if (await isBusy()) return;
  } catch (error) {
    toast.error(`${failed}: ${error}`);
    return;
  }
  confirmDiscardLutProject(() => void start());
}
