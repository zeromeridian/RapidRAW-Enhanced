import { useMemo } from 'react';
import { DevelopSection, LooksKind, UiVisibility } from '../components/ui/AppProperties';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { readUiState, rememberUiState } from './uiState';

/**
 * Develop's left panel (Plan item 49, `docs/DEVELOP_LEFT_PANEL_PLAN.md`): which sections are open, their
 * order, and the keys and rows that open them. In compact portrait and on Android Looks and History stay
 * right panel tabs (`hasDevelopLeftPanel`).
 */

/** The sections in their default order (owner decision 5). */
export const DEVELOP_SECTIONS: ReadonlyArray<DevelopSection> = ['presets', 'profiles', 'luts', 'snapshots', 'history'];

/** Where each section's open state is kept. */
const OPEN_KEYS: Record<DevelopSection, keyof UiVisibility> = {
  presets: 'developPresets',
  profiles: 'developProfiles',
  luts: 'developLuts',
  snapshots: 'developSnapshots',
  history: 'developHistory',
};

/** The sections that hold a look browser (their header buttons show only while open). */
export const isLooksSection = (section: DevelopSection): section is LooksKind =>
  section === 'presets' || section === 'profiles' || section === 'luts';

export const isDevelopSectionOpen = (uiVisibility: UiVisibility, section: DevelopSection) =>
  Boolean(uiVisibility[OPEN_KEYS[section]]);

/** Opens or closes a section; with Focus Mode on, opening one closes the others (owner decision 6). */
export const setDevelopSectionOpen = (section: DevelopSection, isOpen: boolean) => {
  const closesOthers = isOpen && (useSettingsStore.getState().appSettings?.enableFocusMode ?? false);
  useUIStore.getState().setUI((state) => ({
    uiVisibility: {
      ...state.uiVisibility,
      ...(closesOthers && Object.fromEntries(DEVELOP_SECTIONS.map((other) => [OPEN_KEYS[other], false]))),
      [OPEN_KEYS[section]]: isOpen,
    },
  }));
};

/** Shows the panel with `section` open, scrolled to it and to its selected item (Basic → Profile's name). */
export const revealDevelopSection = (section: DevelopSection) => {
  setDevelopSectionOpen(section, true);
  useUIStore.getState().setUI((state) => ({
    uiVisibility: { ...state.uiVisibility, developLeftPanel: true },
    developSectionReveals: {
      ...state.developSectionReveals,
      [section]: (state.developSectionReveals[section] ?? 0) + 1,
    },
  }));
};

/** P and the Tools menu: reveals the section, or closes it when it already shows. */
export const toggleDevelopSection = (section: DevelopSection) => {
  const { uiVisibility } = useUIStore.getState();
  if (uiVisibility.developLeftPanel && isDevelopSectionOpen(uiVisibility, section)) {
    setDevelopSectionOpen(section, false);
  } else {
    revealDevelopSection(section);
  }
};

/** A saved section order: unknown or repeated names dropped, missing sections added in their default place. */
export const developSectionOrder = (saved: ReadonlyArray<string> | undefined): DevelopSection[] => {
  const isSection = (name: string): name is DevelopSection => DEVELOP_SECTIONS.includes(name as DevelopSection);
  const order = (saved ?? []).filter(
    (name, index, names): name is DevelopSection => isSection(name) && names.indexOf(name) === index,
  );
  DEVELOP_SECTIONS.forEach((section, index) => {
    if (order.includes(section)) return;
    const before = DEVELOP_SECTIONS.slice(0, index).findLast((other) => order.includes(other));
    order.splice(before ? order.indexOf(before) + 1 : 0, 0, section);
  });
  return order;
};

/** The sections in the user's order. */
export const useDevelopSectionOrder = () => {
  const uiState = useSettingsStore((state) => state.appSettings?.uiState);
  return useMemo(() => developSectionOrder(readUiState(uiState, 'developSectionOrder')), [uiState]);
};

export const rememberDevelopSectionOrder = (order: ReadonlyArray<DevelopSection>) =>
  rememberUiState({ developSectionOrder: [...order] });
