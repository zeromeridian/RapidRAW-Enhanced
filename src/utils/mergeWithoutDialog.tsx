import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import i18n from 'i18next';
import { Invokes } from '../components/ui/AppProperties';
import CancelableProgress from '../components/ui/CancelableProgress';
import { stackImagesUnder } from '../hooks/useLibraryActions';
import { useSettingsStore } from '../store/useSettingsStore';
import { isMergeRunning, useUIStore } from '../store/useUIStore';
import { MergeKind, MergePreview, MERGE_KIND_TEXT, readLastMergeSettings, readMergeCreateStack } from './photoMerge';
import { showProgressToast } from './progressToast';

/** Nobody sees this preview, so it is made at the smallest size Rust allows (`merge::PREVIEW_SIZE_RANGE`). */
const UNSEEN_PREVIEW_SIZE = 1024;

/**
 * Lightroom Classic's headless merge (Shift on a merge's menu entry or key): merges and saves
 * `sourcePaths` with the kind's last saved options, a progress toast instead of the dialog. The
 * selection stays as it is, since the user may be working on other photos by then.
 */
export const mergeWithoutDialog = async (
  kind: MergeKind,
  sourcePaths: string[],
  refreshImageList: () => Promise<void>,
) => {
  if (isMergeRunning()) return;
  const { setUI } = useUIStore.getState();
  setUI({ isMergingWithoutDialog: true });
  const { appSettings } = useSettingsStore.getState();
  const settings = readLastMergeSettings(appSettings?.lastMergeSettings)[kind];
  const text = MERGE_KIND_TEXT[kind];

  let isCancelled = false;
  let detail: string = i18n.t(text.initializing);
  const content = () => (
    <CancelableProgress
      cancelLabel={i18n.t(text.cancel)}
      detail={detail}
      isCancelling={isCancelled}
      onCancel={cancel}
      title={isCancelled ? i18n.t('modals.merge.cancelling') : i18n.t(text.progress)}
    />
  );
  const cancel = () => {
    isCancelled = true;
    toast.update(content(), 0, 0);
    invoke(Invokes.DiscardMerge).catch((err) => console.error('Failed to cancel the merge:', err));
  };
  const toast = showProgressToast(content());
  const unlisten = await listen<string>('merge-progress', ({ payload }) => {
    detail = payload;
    toast.update(content(), 0, 0);
  });

  try {
    const { excludedCount, unalignedCount }: MergePreview = await invoke(Invokes.StartMerge, {
      kind,
      paths: sourcePaths,
      previewSize: UNSEEN_PREVIEW_SIZE,
      settings,
    });
    const savedPath: string = await invoke(Invokes.SaveMerge, { settings });
    if (readMergeCreateStack(appSettings)) await stackImagesUnder(savedPath, sourcePaths);
    await refreshImageList();

    const notes = [i18n.t('modals.merge.saved', { name: savedPath.split(/[\\/]/).pop() })];
    if (excludedCount > 0) notes.push(`${i18n.t('modals.merge.excludedImages', { count: excludedCount })}.`);
    if (unalignedCount > 0) notes.push(`${i18n.t('modals.merge.unalignedImages', { count: unalignedCount })}.`);
    toast.done(notes.join(' '), notes.length > 1 ? 'warning' : 'success');
  } catch (err) {
    if (isCancelled) {
      toast.dismiss();
    } else {
      console.error('Failed to merge without the dialog:', err);
      toast.fail(`${i18n.t(text.failed)}: ${String(err)}`);
    }
  } finally {
    unlisten();
    setUI({ isMergingWithoutDialog: false });
  }
};
