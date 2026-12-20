import { useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';

import { Invokes, type AppSettings } from '../components/ui/AppProperties';
import { useSettingsStore } from '../store/useSettingsStore';
import { LIBRARY_INDEX_UPDATED_EVENT, useIndexedLibraryRoots } from './useKeywordIndex';
import {
  COLOR_LABEL_SLOTS,
  COLOR_LABELS,
  CUSTOM_LABEL_COLOR,
  CUSTOM_LABEL_VALUE,
  ColorLabelCheck,
  ColorLabelSlot,
  DEFAULT_COLOR_LABEL_SET_ID,
  activeColorLabelSet,
  colorLabelSetsFromSettings,
  isColorLabelSlot,
  storedColorLabel,
} from '../utils/colorLabels';

/** How a photo's label shows: its swatch and the active set's name, or a Custom label's text. */
export interface ShownColorLabel {
  /** Null for a Custom label. */
  slot: ColorLabelSlot | null;
  color: string;
  name: string;
}

/**
 * The colour label sets and the one in use (Plan item 155): the one place that names a label, so every chip, button
 * and menu shows the active set's names.
 */
export function useColorLabels() {
  const { t } = useTranslation();
  const userSets = useSettingsStore((state) => state.appSettings?.colorLabelSets);
  const activeId = useSettingsStore((state) => state.appSettings?.activeColorLabelSet);

  return useMemo(() => {
    const sets = colorLabelSetsFromSettings(userSets, {
      [DEFAULT_COLOR_LABEL_SET_ID]: t('colorLabels.sets.default'),
      'lightroom-review-status': t('colorLabels.sets.reviewStatus'),
      'bridge-default': t('colorLabels.sets.bridgeDefault'),
    });
    const active = activeColorLabelSet(sets, activeId);
    /** The colour's own name in the app's language. */
    const colorName = (slot: ColorLabelSlot) => t(`contextMenus.colors.${slot}`);
    /** The active set's name for a slot, or the colour's name when the set leaves it empty. */
    const slotName = (slot: ColorLabelSlot) => active.names[COLOR_LABEL_SLOTS.indexOf(slot)] || colorName(slot);
    const slots = COLOR_LABELS.map(({ name: slot, color }) => ({ slot, color, name: slotName(slot) }));
    const labelOf = (tags?: string[] | null): ShownColorLabel | null => {
      const stored = storedColorLabel(tags);
      if (!stored) return null;
      if (isColorLabelSlot(stored)) {
        return { slot: stored, color: COLOR_LABELS[COLOR_LABEL_SLOTS.indexOf(stored)].color, name: slotName(stored) };
      }
      return { slot: null, color: CUSTOM_LABEL_COLOR, name: t('colorLabels.custom', { text: stored }) };
    };
    /** A label value in filters and rules: a slot, any Custom label, or one Custom label's text. */
    const valueName = (value: string) =>
      isColorLabelSlot(value)
        ? slotName(value)
        : value === CUSTOM_LABEL_VALUE
          ? t('colorLabels.anyCustom')
          : t('colorLabels.custom', { text: value });
    return { sets, active, slots, colorName, slotName, labelOf, valueName };
  }, [userSets, activeId, t]);
}

/**
 * The labels of the whole library (`check_color_labels`) while `isEnabled`: read again when the library index or the
 * label sets change; null until read.
 */
export function useLibraryColorLabelCheck(isEnabled: boolean) {
  const { t } = useTranslation();
  const userSets = useSettingsStore((state) => state.appSettings?.colorLabelSets);
  const activeId = useSettingsStore((state) => state.appSettings?.activeColorLabelSet);
  const [check, setCheck] = useState<ColorLabelCheck | null>(null);

  useIndexedLibraryRoots(isEnabled);

  useEffect(() => {
    setCheck(null);
    if (!isEnabled) return;
    let isActive = true;
    const load = () =>
      invoke<ColorLabelCheck>(Invokes.CheckColorLabels, { paths: null })
        .then((loaded) => isActive && setCheck(loaded))
        .catch((error) => toast.error(t('colorLabels.checkFailed', { error: String(error) })));
    const unlisten = listen(LIBRARY_INDEX_UPDATED_EVENT, load);
    void load();
    return () => {
      isActive = false;
      void unlisten.then((stop) => stop());
    };
  }, [isEnabled, userSets, activeId, t]);

  return check;
}

/**
 * Keeps label set changes in the settings. It reads the settings when called, so two changes in a row (a new set,
 * then making it the one in use) both stay.
 */
export const saveColorLabelSettings = (
  patch: Pick<AppSettings, 'colorLabelSets' | 'activeColorLabelSet' | 'ignoredColorLabelSetOffers'>,
) => {
  const { appSettings, handleSettingsChange } = useSettingsStore.getState();
  if (appSettings) void handleSettingsChange({ ...appSettings, ...patch });
};
