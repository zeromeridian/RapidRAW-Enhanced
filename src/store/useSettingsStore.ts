import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';
import { platform } from '@tauri-apps/plugin-os';
import { AppSettings, SupportedTypes, Invokes } from '../components/ui/AppProperties';
import { DEFAULT_THEME_ID } from '../utils/themes';
import { getChangedXmpStackPaths, toXmpStacks } from '../utils/imageStacks';

interface SettingsState {
  appSettings: AppSettings | null;
  theme: string;
  supportedTypes: SupportedTypes | null;
  osPlatform: string;

  // Actions
  initPlatform: () => void;
  setAppSettings: (settings: AppSettings | null) => void;
  setTheme: (theme: string) => void;
  setSupportedTypes: (types: SupportedTypes | null) => void;
  handleSettingsChange: (newSettings: AppSettings) => Promise<void>;
}

/** The last queued settings save; see `handleSettingsChange`. */
let settingsSaveQueue: Promise<void> = Promise.resolve();

/** Resolves once every settings save so far is done. */
export const waitForSettingsSaves = () => settingsSaveQueue;

export const useSettingsStore = create<SettingsState>((set, get) => ({
  appSettings: null,
  theme: DEFAULT_THEME_ID,
  supportedTypes: null,
  osPlatform: '',

  initPlatform: () => {
    try {
      set({ osPlatform: platform() });
    } catch (_err) {
      set({ osPlatform: '' });
    }
  },

  setAppSettings: (settings) => set({ appSettings: settings }),

  setTheme: (theme) => set({ theme }),

  setSupportedTypes: (types) => set({ supportedTypes: types }),

  handleSettingsChange: async (newSettings: AppSettings) => {
    if (!newSettings) {
      console.error('handleSettingsChange was called with null settings. Aborting save operation.');
      return;
    }

    if (newSettings.theme && newSettings.theme !== get().theme) {
      set({ theme: newSettings.theme });
    }

    const nextStacks = newSettings.imageStacks || [];
    const affectedStackPaths = getChangedXmpStackPaths(get().appSettings?.imageStacks || [], nextStacks);

    const { searchCriteria: _searchCriteria, ...settingsToSave } = newSettings as any;
    set({ appSettings: newSettings });

    // Saves run one after another: otherwise a save waiting for the XMP stack sync could
    // land after a later save and put the older settings back on disk.
    const save = settingsSaveQueue.then(async () => {
      try {
        if (affectedStackPaths.length > 0) {
          await invoke(Invokes.SyncImageStacksToXmp, {
            stacks: toXmpStacks(nextStacks),
            affectedPaths: affectedStackPaths,
          });
        }
        await invoke(Invokes.SaveSettings, { settings: settingsToSave });
      } catch (err) {
        console.error('Failed to save settings:', err);
      }
    });
    settingsSaveQueue = save;
    await save;
  },
}));

/** Sections open before the user toggles any: the folder tree's Current Folder. */
export const DEFAULT_OPEN_SECTIONS = ['current'];

/** The sections (folder tree, Metadata panel) open across sessions, `openTreeSections`. */
export const useOpenSections = () => useSettingsStore((s) => s.appSettings?.openTreeSections) ?? DEFAULT_OPEN_SECTIONS;

/** Opens `section` if it is closed and closes it if it is open, remembered in the settings. */
export const toggleOpenSection = (section: string) => {
  const { appSettings, handleSettingsChange } = useSettingsStore.getState();
  if (!appSettings) return;
  const openSections = appSettings.openTreeSections ?? DEFAULT_OPEN_SECTIONS;
  void handleSettingsChange({
    ...appSettings,
    openTreeSections: openSections.includes(section)
      ? openSections.filter((open) => open !== section)
      : [...openSections, section],
  });
};
