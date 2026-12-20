import { useEffect, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';

import { showChoiceToast } from '../components/ui/ActionToast';
import { Invokes } from '../components/ui/AppProperties';
import { LibraryState, useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { ColorLabelCheck } from '../utils/colorLabels';
import { saveColorLabelSettings, useColorLabels } from './useColorLabels';

/**
 * A folder's "other set found" offer (Plan item 155, decision 9): once an opened folder's photos are read, offers the
 * label set whose names their XMP labels use, when it names more of them than the set in use. Not Now asks again the
 * next time the folder is opened; Don't Ask Again stops offering that set.
 */
export function useLabelSetOffer() {
  const { t } = useTranslation();
  const { sets } = useColorLabels();
  const currentFolderPath = useLibraryStore((state) => state.currentFolderPath);
  // The folder last checked, so a set switched from the offer does not check the same folder again.
  const checkedFolder = useRef<string | null>(null);

  useEffect(() => {
    if (!currentFolderPath || checkedFolder.current === currentFolderPath) return;

    const offer = ({ suggestedSet, ambiguous }: ColorLabelCheck) => {
      const ignored = useSettingsStore.getState().appSettings?.ignoredColorLabelSetOffers ?? [];
      const set = sets.find((candidate) => candidate.id === suggestedSet?.id);
      if (!set || ignored.includes(set.id)) return;
      showChoiceToast(t('colorLabels.offer.message', { name: set.name }), [
        {
          label: t('colorLabels.offer.switch'),
          onAction: () => saveColorLabelSettings({ activeColorLabelSet: set.id }),
        },
        ...(ambiguous.length > 0
          ? [
              {
                label: t('colorLabels.offer.review'),
                onAction: () => useUIStore.getState().setUI({ isMapLabelsModalOpen: true }),
              },
            ]
          : []),
        { label: t('colorLabels.offer.notNow'), onAction: () => {} },
        {
          label: t('colorLabels.offer.dontAskAgain'),
          onAction: () => saveColorLabelSettings({ ignoredColorLabelSetOffers: [...ignored, set.id] }),
        },
      ]);
    };

    // Waits until the folder's listing and every photo's metadata (XMP read on first sight) are in.
    const isRead = (state: LibraryState) =>
      state.currentFolderPath === currentFolderPath &&
      !state.isViewLoading &&
      state.imageList.length > 0 &&
      !state.imageList.some((image) => image.metadataPending);
    let isActive = true;
    const check = (state: LibraryState) => {
      unsubscribe();
      checkedFolder.current = currentFolderPath;
      invoke<ColorLabelCheck>(Invokes.CheckColorLabels, { paths: state.imageList.map((image) => image.path) })
        .then((result) => isActive && offer(result))
        .catch((error) => console.error('Failed to check the folder labels:', error));
    };
    const unsubscribe = useLibraryStore.subscribe((state) => isRead(state) && check(state));
    const state = useLibraryStore.getState();
    if (isRead(state)) check(state);
    return () => {
      isActive = false;
      unsubscribe();
    };
  }, [currentFolderPath, sets, t]);
}
