import { useEffect, useMemo, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu } from '@tauri-apps/api/menu';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { Resource } from '@tauri-apps/api/core';
import type { ParseKeys } from 'i18next';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import {
  Invokes,
  LibraryDisplayMode,
  LibraryViewMode,
  Option,
  OPTION_SEPARATOR,
  Panel,
} from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { useLibrariesStore } from '../store/useLibrariesStore';
import { useLibraryStore } from '../store/useLibraryStore';
import {
  newLutProject,
  openLutProject,
  pickPreviewPhotos,
  recentLutProjects,
  saveLutProject,
  useLutStudioStore,
} from '../store/useLutStudioStore';
import { useProcessStore } from '../store/useProcessStore';
import { usePublishStore } from '../store/usePublishStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { SettingsPageId, isModalOpen, useUIStore } from '../store/useUIStore';
import { isPublishBusy, markPhotosUpToDate, publishAlbum, stopPublishing } from '../utils/albumPublish';
import { getModifiedPublishedPaths, getOpenAlbum, getOpenAlbumPublishStatus, openAlbumExport } from '../utils/albums';
import { isBuiltInColorLabelSet } from '../utils/colorLabels';
import { getRejectedPathsForLoadedFolder } from '../utils/imageFlags';
import { findCommandKeybind, formatActionCombo } from '../utils/keyboardUtils';
import { newLibrary, openLibrary, switchLibrary } from '../utils/libraries';
import { DUPLICATES_VIEW, isCollectionView } from '../utils/libraryViews';
import type { CompareMode } from '../utils/lutStudio/renderer';
import {
  MenuCommand,
  MenuEntry,
  MenuOptionSource,
  MenuView,
  NativeMenuItem,
  PhotoMenuOptionSource,
  getMenuAccelerator,
  menusForView,
} from '../utils/menuBar';
import { presetDropdownOptions, sortPresetsByName } from '../utils/namedPresets';
import { backUpSettings, confirmWithAppModal, restoreSettings } from '../utils/settingsBackup';
import {
  MenuCommandHandler,
  canRunShortcutAction,
  isTypingKeyPress,
  runShortcutAction,
  setMenuCommandSource,
} from './useKeyboardShortcuts';
import { saveColorLabelSettings, useColorLabels } from './useColorLabels';
import { rejectAllDuplicateOthers } from '../utils/duplicates';
import { getActionPaths } from './useLibraryActions';
import type { PathCommand, PhotoCommand } from './usePhotoCommands';

interface MenuBarProps {
  handleDeleteRejected(): void;
  handleLibraryRefresh(): Promise<void>;
  libraryViewMode: LibraryViewMode;
  /** The right-click menus' submenus (LUT Studio's Open Recent is built here). */
  menuOptions: Record<PhotoMenuOptionSource, () => Option>;
  photoCommands: Record<PhotoCommand, PathCommand>;
  readXmpFromFolder(folderPath: string): Promise<void>;
  setLibraryViewMode(mode: LibraryViewMode): void;
}

type NativeItem = MenuItem | CheckMenuItem | PredefinedMenuItem | Submenu;

/** A menu of the Windows and Linux bar: its title and, built when it opens, its entries. */
export interface InAppMenu {
  id: string;
  label: string;
}

export interface MenuBarModel {
  /** Empty on macOS (native menus) and Android (no menus). */
  menus: InAppMenu[];
  buildMenuOptions(menuId: string): Option[];
}

/** The window items the Windows and Linux bar offers itself (`IN_APP_NATIVE_ITEMS`). */
const IN_APP_WINDOW_ITEMS: Partial<Record<NativeMenuItem, { label: ParseKeys; run(): Promise<void> }>> = {
  CloseWindow: { label: 'menuBar.items.closeWindow', run: () => getCurrentWindow().close() },
  Fullscreen: {
    label: 'menuBar.items.fullScreen',
    run: async () => {
      const appWindow = getCurrentWindow();
      await appWindow.setFullscreen(!(await appWindow.isFullscreen()));
    },
  },
  Maximize: { label: 'menuBar.items.maximize', run: () => getCurrentWindow().toggleMaximize() },
  Minimize: { label: 'menuBar.items.minimize', run: () => getCurrentWindow().minimize() },
};

/** Opens Settings on one of its pages. */
const openSettingsPage = (settingsPage: SettingsPageId): MenuCommandHandler => ({
  canRun: () => true,
  run: () => useUIStore.getState().setUI({ isSettingsOpen: true, settingsPage }),
});

/** How many libraries Open Recent Library lists; Settings → Library has them all. */
const RECENT_LIBRARIES_SHOWN = 10;

/** Greying out follows the app's state at most this often. */
const ENABLED_REFRESH_MS = 150;

const setLibraryDisplayMode = (mode: LibraryDisplayMode) => {
  const { appSettings, handleSettingsChange } = useSettingsStore.getState();
  if (appSettings && appSettings.libraryDisplayMode !== mode) {
    void handleSettingsChange({ ...appSettings, libraryDisplayMode: mode });
  }
};

/** The folder shown in the Library, unless it is a collection (an album or a search). */
const getOpenFolder = () => {
  const { currentFolderPath } = useLibraryStore.getState();
  return currentFolderPath && !isCollectionView(currentFolderPath) ? currentFolderPath : null;
};

type VisibilityKey = 'bottomToolbar' | 'developLeftPanel' | 'filmstrip' | 'focusPoint' | 'folderTree';

/** Shows or hides a part of the window; `key` may depend on the module shown. */
const visibilityToggle = (key: VisibilityKey | (() => VisibilityKey)): MenuCommandHandler => {
  const getKey = typeof key === 'function' ? key : () => key;
  return {
    canRun: () => true,
    isChecked: () => Boolean(useUIStore.getState().uiVisibility[getKey()]),
    run: () => {
      const shownKey = getKey();
      useUIStore
        .getState()
        .setUI((state) => ({ uiVisibility: { ...state.uiVisibility, [shownKey]: !state.uiVisibility[shownKey] } }));
    },
  };
};

/** F7 and Window → Left Panel: Develop's own left panel there (Plan item 49), the folder tree elsewhere. */
const leftPanelKey = (): VisibilityKey =>
  useEditorStore.getState().selectedImage && useUIStore.getState().hasDevelopLeftPanel
    ? 'developLeftPanel'
    : 'folderTree';

/** The open album when it publishes (Plan item 123's entries act on it, as the Publish bar does). */
const getOpenPublishedAlbumId = () => {
  const album = getOpenAlbum();
  return album && usePublishStore.getState().publishedAlbums.has(album.id) ? album.id : null;
};

/** A Publish entry for the open published album, greyed while an export or Publish runs. */
const publishCommand = (canRun: (albumId: string) => boolean, run: (albumId: string) => void): MenuCommandHandler => ({
  canRun: () => {
    const albumId = getOpenPublishedAlbumId();
    return albumId !== null && !isPublishBusy() && canRun(albumId);
  },
  run: () => {
    const albumId = getOpenPublishedAlbumId();
    if (albumId) run(albumId);
  },
});

/** A Develop tool panel, as the right panel's switcher opens it. */
const toolPanel = (panel: Panel): MenuCommandHandler => ({
  canRun: () => !!useEditorStore.getState().selectedImage,
  run: () => useUIStore.getState().setRightPanel(panel),
});

/** Whether LUT Studio is shown with its project, so its entries and keys (Cmd+S) apply. */
const isLutStudioOpen = () =>
  useUIStore.getState().activeView === 'lutStudio' && useLutStudioStore.getState().project !== null;

const lutStudioCommand = (run: () => void): MenuCommandHandler => ({ canRun: isLutStudioOpen, run });

/** LUT Studio's View menu: how the preview compares the look with the photo. */
const compareModeCommand = (mode: CompareMode): MenuCommandHandler => ({
  canRun: isLutStudioOpen,
  isChecked: () => useLutStudioStore.getState().compareMode === mode,
  run: () => useLutStudioStore.setState({ compareMode: mode }),
});

/** What a right-click submenu shows; it is rebuilt only when this changes. */
const optionSignature = (option: Option) =>
  `${JSON.stringify(option, ['label', 'disabled', 'checked', 'type', 'submenu'])}\n${getActionPaths().join('\n')}`;

/**
 * The menu bar from the shared list (`utils/menuBar.ts`), rebuilt per view: native menus on macOS, and
 * on Windows and Linux the model for the title bar's own menus (`MenuBarMenus`).
 */
export function useMenuBar({
  handleDeleteRejected,
  handleLibraryRefresh,
  libraryViewMode,
  menuOptions,
  photoCommands,
  readXmpFromFolder,
  setLibraryViewMode,
}: MenuBarProps): MenuBarModel {
  const { t, i18n } = useTranslation();
  const osPlatform = useSettingsStore((state) => state.osPlatform);
  const keybinds = useSettingsStore((state) => state.appSettings?.keybinds);
  const isDevelop = useEditorStore((state) => Boolean(state.selectedImage));
  const isLutStudio = useUIStore((state) => state.activeView === 'lutStudio');
  const view: MenuView = isLutStudio ? 'lutStudio' : isDevelop ? 'develop' : 'library';
  // The Color Label items show the active label set's names (Plan item 155).
  const colorLabels = useColorLabels();
  const { slotName } = colorLabels;
  const actionLabel = (entry: Extract<MenuEntry, { kind: 'action' }>) =>
    entry.colorLabelSlot
      ? slotName(entry.colorLabelSlot)
      : String(t(entry.label as ParseKeys, entry.labelOptions as never));

  // The right-click menus' photo commands act on the selection, as the keys do.
  const photoMenuCommands = Object.fromEntries(
    Object.entries(photoCommands).map(([id, command]) => [
      id,
      {
        canRun: () => command.canRun(getActionPaths()),
        run: () => command.run(getActionPaths()),
        runWithShift: command.runWithShift && (() => command.runWithShift?.(getActionPaths())),
      },
    ]),
  ) as Record<PhotoCommand, MenuCommandHandler>;

  const commands: Record<MenuCommand, MenuCommandHandler> = {
    ...photoMenuCommands,
    about: openSettingsPage('about'),
    backUpSettings: { canRun: () => true, run: () => void backUpSettings(t) },
    blendPad: toolPanel(Panel.BlendPad),
    deleteRejected: {
      canRun: () => {
        const { imageList, currentFolderPath } = useLibraryStore.getState();
        return getRejectedPathsForLoadedFolder(imageList, currentFolderPath).length > 0;
      },
      run: handleDeleteRejected,
    },
    displayCull: { canRun: () => true, run: () => setLibraryDisplayMode(LibraryDisplayMode.Cull) },
    displayList: { canRun: () => true, run: () => setLibraryDisplayMode(LibraryDisplayMode.List) },
    exportAlbum: {
      canRun: () => !!getOpenAlbum()?.images.length,
      run: () => {
        const album = getOpenAlbum();
        if (album) openAlbumExport(album.id);
      },
    },
    filmstrip: visibilityToggle('filmstrip'),
    focusPoint: visibilityToggle('focusPoint'),
    toolbar: visibilityToggle('bottomToolbar'),
    keyboardShortcuts: openSettingsPage('shortcuts'),
    leftPanel: visibilityToggle(leftPanelKey),
    lensGeometry: toolPanel(Panel.LensGeometry),
    lutStudioAddPhotos: lutStudioCommand(pickPreviewPhotos),
    lutStudioAfter: compareModeCommand('after'),
    lutStudioBefore: compareModeCommand('before'),
    lutStudioExport: lutStudioCommand(() => useLutStudioStore.setState({ isExportDialogOpen: true })),
    lutStudioNew: lutStudioCommand(newLutProject),
    lutStudioOpen: lutStudioCommand(() => openLutProject()),
    lutStudioSave: lutStudioCommand(() => void saveLutProject()),
    lutStudioSaveAs: lutStudioCommand(() => void saveLutProject(true)),
    lutStudioSplit: compareModeCommand('split'),
    markUpToDate: {
      canRun: () => {
        const modified = getModifiedPublishedPaths(getActionPaths());
        return (
          !!modified && modified.paths.length > 0 && usePublishStore.getState().publishingAlbumId !== modified.albumId
        );
      },
      run: () => {
        const modified = getModifiedPublishedPaths(getActionPaths());
        if (modified && modified.paths.length > 0) void markPhotosUpToDate(modified.albumId, modified.paths);
      },
    },
    mapLabels: {
      canRun: () => true,
      run: () => useUIStore.getState().setUI({ isMapLabelsModalOpen: true }),
    },
    cleanUpSidecars: {
      canRun: () => useLibraryStore.getState().rootPaths.length > 0,
      run: () => useUIStore.getState().setUI({ isSidecarCleanupModalOpen: true }),
    },
    findDuplicates: {
      canRun: () => true,
      run: () => useUIStore.getState().setUI({ isFindDuplicatesModalOpen: true }),
    },
    rejectDuplicates: {
      canRun: () => {
        const { currentFolderPath, duplicateGroups } = useLibraryStore.getState();
        return currentFolderPath === DUPLICATES_VIEW && !!duplicateGroups?.length;
      },
      run: rejectAllDuplicateOthers,
    },
    newFolder: {
      canRun: () => !!getOpenFolder(),
      run: () => useUIStore.getState().setUI({ folderActionTarget: getOpenFolder(), isCreateFolderModalOpen: true }),
    },
    newLibrary: { canRun: () => !isModalOpen(useUIStore.getState()), run: newLibrary },
    openLibrary: { canRun: () => !isModalOpen(useUIStore.getState()), run: () => void openLibrary() },
    newSmartAlbum: {
      canRun: () => true,
      run: () => useUIStore.getState().setUI({ smartAlbumEditor: { smartAlbumId: null, parentId: null } }),
    },
    publishAlbum: publishCommand(
      () => {
        const plan = getOpenAlbumPublishStatus()?.plan;
        return !!plan && plan.new.length + plan.changed.length + plan.toDelete.length > 0;
      },
      (albumId) => void publishAlbum(albumId, false),
    ),
    // Closes the window as its close button does, so its usual saving on close runs.
    quit: { canRun: () => true, run: () => void getCurrentWindow().close() },
    readXmp: {
      canRun: () => !!getOpenFolder(),
      run: () => {
        const folder = getOpenFolder();
        if (folder) void readXmpFromFolder(folder);
      },
    },
    refreshView: {
      canRun: () => !!useLibraryStore.getState().currentFolderPath,
      run: () => void handleLibraryRefresh(),
    },
    republishAll: publishCommand(
      () => true,
      (albumId) => void publishAlbum(albumId, true),
    ),
    restoreSettings: { canRun: () => true, run: () => void restoreSettings(t, confirmWithAppModal) },
    // As the album's right-click entry: the Export panel opens on the Folder or SFTP choice.
    setUpPublishing: {
      canRun: () => {
        const album = getOpenAlbum();
        return !!album?.images.length && !usePublishStore.getState().publishedAlbums.has(album.id) && !isPublishBusy();
      },
      run: () => {
        const album = getOpenAlbum();
        if (!album) return;
        useUIStore.getState().setUI({ publishSetupAlbumId: album.id });
        openAlbumExport(album.id);
      },
    },
    showInFinder: {
      canRun: () => getActionPaths().length === 1,
      run: () =>
        invoke(Invokes.ShowInFinder, { path: getActionPaths()[0] }).catch((err) =>
          toast.error(t('contextMenus.toasts.couldNotShowExplorer', { err })),
        ),
    },
    showSubfolders: {
      canRun: () => true,
      isChecked: () => libraryViewMode === LibraryViewMode.Recursive,
      run: () =>
        setLibraryViewMode(
          libraryViewMode === LibraryViewMode.Recursive ? LibraryViewMode.Flat : LibraryViewMode.Recursive,
        ),
    },
    stopPublishing: publishCommand(
      () => true,
      (albumId) => void stopPublishing(albumId),
    ),
    taggingPanel: {
      canRun: () => true,
      run: () => {
        const ui = useUIStore.getState();
        if (useEditorStore.getState().selectedImage) ui.setRightPanel(Panel.Tagging);
        else ui.toggleLibraryPanel('tagging');
      },
    },
    zoneEditor: toolPanel(Panel.ZoneTint),
  };
  const commandsRef = useRef(commands);
  commandsRef.current = commands;
  useEffect(() => {
    setMenuCommandSource(() => commandsRef.current);
    return () => setMenuCommandSource(null);
  }, []);
  const allMenuOptions: Record<MenuOptionSource, () => Option> = {
    ...menuOptions,
    lutStudioRecent: () => {
      const recent = recentLutProjects();
      return {
        label: t('lutStudio.menu.openRecent'),
        disabled: recent.length === 0,
        submenu: recent.map((path) => ({ label: path, onClick: () => openLutProject(path) })),
      };
    },
    recentLibraries: () => {
      const others = useLibrariesStore
        .getState()
        .libraries.filter((library) => !library.isOpen)
        .slice(0, RECENT_LIBRARIES_SHOWN);
      return {
        label: t('menuBar.items.openRecentLibrary'),
        disabled: others.length === 0 || isModalOpen(useUIStore.getState()),
        submenu: others.map(({ id, name, isAvailable }) => ({
          label: name,
          disabled: !isAvailable,
          onClick: () => void switchLibrary(id),
        })),
      };
    },
    // Metadata › Color Label Set: one click makes a set the one in use (decision 8 as revised 2026-12-20).
    colorLabelSet: () => ({
      label: t('menuBar.items.colorLabelSet'),
      submenu: [
        ...presetDropdownOptions(
          sortPresetsByName(colorLabels.sets, isBuiltInColorLabelSet),
          isBuiltInColorLabelSet,
        ).flatMap(({ value, label, dividerAbove }): Option[] => [
          ...(dividerAbove ? [{ type: OPTION_SEPARATOR }] : []),
          {
            label,
            checked: value === colorLabels.active.id,
            onClick: () => saveColorLabelSettings({ activeColorLabelSet: value }),
          },
        ]),
        { type: OPTION_SEPARATOR },
        {
          label: t('menuBar.items.editLabelSets'),
          onClick: () => useUIStore.getState().setUI({ isLabelSetsModalOpen: true }),
        },
      ],
    }),
  };
  const menuOptionsRef = useRef(allMenuOptions);
  menuOptionsRef.current = allMenuOptions;
  const refreshRef = useRef<() => void>(() => {});

  // The view mode is the App's own state, not a store the menu listens to.
  useEffect(() => refreshRef.current(), [libraryViewMode]);

  useEffect(() => {
    if (osPlatform !== 'macos') return;
    let isCancelled = false;
    const created: Resource[] = [];
    const toggles: Array<{
      item: MenuItem | CheckMenuItem;
      canRun(): boolean;
      enabled: boolean;
      isChecked?(): boolean;
    }> = [];
    // `resources` holds every handle of the submenu's current items, freed when they are replaced.
    const optionMenus: Array<{
      submenu: Submenu;
      source: MenuOptionSource;
      signature: string;
      items: NativeItem[];
      resources: Resource[];
      update: Promise<void>;
    }> = [];

    const runAction = (actionId: string) => {
      // A key typed into a text field stays with the field, as with the keydown handler; Undo and
      // Redo then act on its text.
      if (isTypingKeyPress()) {
        if (actionId === 'undo' || actionId === 'redo') document.execCommand(actionId);
        return;
      }
      runShortcutAction(actionId);
    };

    const addToggle = async (
      text: string,
      canRun: () => boolean,
      run: () => void,
      { accelerator, isChecked }: { accelerator?: string; isChecked?(): boolean } = {},
    ) => {
      const enabled = canRun();
      const checked = isChecked?.();
      const item =
        checked === undefined
          ? await MenuItem.new({ text, accelerator, enabled, action: run })
          : await CheckMenuItem.new({ text, accelerator, enabled, checked, action: run });
      toggles.push({ item, canRun, enabled, isChecked });
      return item;
    };

    // A right-click menu entry as a native item, its handles added to `resources`; its own submenus are
    // built the same way.
    const buildOption = async (option: Option, resources: Resource[]): Promise<NativeItem> => {
      const item =
        option.type === OPTION_SEPARATOR
          ? await PredefinedMenuItem.new({ item: 'Separator' })
          : option.submenu
            ? await Submenu.new({
                text: option.label ?? '',
                enabled: !option.disabled,
                items: await buildOptions(option.submenu, resources),
              })
            : option.checked !== undefined
              ? await CheckMenuItem.new({
                  text: option.label ?? '',
                  enabled: !option.disabled && !!option.onClick,
                  checked: option.checked,
                  action: () => option.onClick?.(),
                })
              : await MenuItem.new({
                  text: option.label ?? '',
                  enabled: !option.disabled && !!option.onClick,
                  action: () => option.onClick?.(),
                });
      resources.push(item);
      return item;
    };
    const buildOptions = (items: Option[] | undefined, resources: Resource[]) =>
      Promise.all((items ?? []).map((option) => buildOption(option, resources)));

    const refreshOptionMenu = (entry: (typeof optionMenus)[number]) => {
      entry.update = entry.update.then(async () => {
        const option = menuOptionsRef.current[entry.source]();
        const signature = optionSignature(option);
        if (isCancelled || signature === entry.signature) return;
        entry.signature = signature;
        await Promise.all(entry.items.map((item) => entry.submenu.remove(item)));
        entry.resources.forEach((resource) => void resource.close());
        entry.resources = [];
        entry.items = await buildOptions(option.submenu, entry.resources);
        await entry.submenu.append(entry.items);
        await entry.submenu.setEnabled(!option.disabled);
      });
    };

    const buildEntry = async (entry: MenuEntry): Promise<NativeItem> => {
      let item: NativeItem;
      switch (entry.kind) {
        case 'separator':
          item = await PredefinedMenuItem.new({ item: 'Separator' });
          break;
        case 'native':
          item = await PredefinedMenuItem.new({ item: entry.item === 'About' ? { About: null } : entry.item });
          break;
        case 'options': {
          const option = menuOptionsRef.current[entry.source]();
          const resources: Resource[] = [];
          const items = await buildOptions(option.submenu, resources);
          const submenu = await Submenu.new({ text: option.label ?? '', enabled: !option.disabled, items });
          optionMenus.push({
            submenu,
            source: entry.source,
            signature: optionSignature(option),
            items,
            resources,
            update: Promise.resolve(),
          });
          item = submenu;
          break;
        }
        case 'submenu':
          item = await Submenu.new({
            text: t(entry.label as ParseKeys),
            items: await Promise.all(entry.entries.map(buildEntry)),
          });
          break;
        case 'action':
          item = await addToggle(
            actionLabel(entry),
            () => canRunShortcutAction(entry.action),
            () => runAction(entry.action),
            { accelerator: getMenuAccelerator(entry.action, keybinds, osPlatform) },
          );
          break;
        case 'command': {
          const handler = () => commandsRef.current[entry.command];
          // A command with a key runs through its keybind action, which skips the key press just handled.
          const keybindAction = findCommandKeybind(entry.command);
          const run = () => {
            if (keybindAction) runAction(keybindAction);
            else if (handler().canRun()) handler().run();
          };
          item = await addToggle(
            t(entry.label as ParseKeys),
            () => handler().canRun(),
            async () => {
              // A native entry reports its click without the keys held, so Rust looks at Shift.
              const isShiftHeld =
                !!handler().runWithShift && (await invoke<boolean>(Invokes.IsShiftHeld).catch(() => false));
              if (!isShiftHeld) run();
              else if (handler().canRun()) handler().runWithShift?.();
            },
            {
              accelerator: keybindAction && getMenuAccelerator(keybindAction, keybinds, osPlatform),
              isChecked: handler().isChecked && (() => handler().isChecked?.() ?? false),
            },
          );
          break;
        }
      }
      created.push(item);
      return item;
    };

    let refreshTimer: ReturnType<typeof setTimeout> | undefined;
    const refreshEnabled = () => {
      refreshTimer = undefined;
      for (const toggle of toggles) {
        const enabled = toggle.canRun();
        if (enabled !== toggle.enabled) {
          toggle.enabled = enabled;
          void toggle.item.setEnabled(enabled);
        }
        // A click flips a native check mark itself, so it is always set to the app's state.
        const checked = toggle.isChecked?.();
        if (checked !== undefined && toggle.item instanceof CheckMenuItem) void toggle.item.setChecked(checked);
      }
      optionMenus.forEach(refreshOptionMenu);
    };
    const scheduleRefresh = () => {
      if (refreshTimer === undefined) refreshTimer = setTimeout(refreshEnabled, ENABLED_REFRESH_MS);
    };
    refreshRef.current = scheduleRefresh;
    const unsubscribes = [
      useEditorStore,
      useLibrariesStore,
      useLibraryStore,
      useLutStudioStore,
      useUIStore,
      useSettingsStore,
      useProcessStore,
      usePublishStore,
    ].map((store) => store.subscribe(scheduleRefresh));

    const build = async () => {
      const menus = menusForView(view, osPlatform);
      const submenus = await Promise.all(
        menus.map(async (menu) => {
          const submenu = await Submenu.new({
            text: menu.isAppMenu ? menu.label : t(menu.label as ParseKeys),
            items: await Promise.all(menu.entries.map(buildEntry)),
          });
          created.push(submenu);
          return submenu;
        }),
      );
      const menuBar = await Menu.new({ items: submenus });
      created.push(menuBar);
      if (isCancelled) return;
      const previous = await menuBar.setAsAppMenu();
      await Promise.all(
        menus.map((menu, index) =>
          menu.role === 'window'
            ? submenus[index].setAsWindowsMenuForNSApp()
            : menu.role === 'help'
              ? submenus[index].setAsHelpMenuForNSApp()
              : undefined,
        ),
      );
      void previous?.close();
      scheduleRefresh();
    };
    build().catch((err) => console.error('Failed to build the menu bar:', err));

    return () => {
      isCancelled = true;
      clearTimeout(refreshTimer);
      refreshRef.current = () => {};
      unsubscribes.forEach((unsubscribe) => unsubscribe());
      // The next menu bar replaces this one in the system; only the handles are freed here.
      [...created, ...optionMenus.flatMap((entry) => entry.resources)].forEach((resource) => void resource.close());
    };
  }, [osPlatform, view, keybinds, i18n.language, t, slotName]);

  // Windows and Linux: the title bar's menus, their entries built from the app's state when one opens.
  const hasInAppMenus = osPlatform === 'linux' || osPlatform === 'windows';
  const inAppMenus = useMemo(
    () => (hasInAppMenus ? menusForView(view, osPlatform) : []),
    [hasInAppMenus, osPlatform, view],
  );

  const toOption = (entry: MenuEntry): Option | null => {
    switch (entry.kind) {
      case 'separator':
        return { type: OPTION_SEPARATOR };
      case 'native': {
        const windowItem = IN_APP_WINDOW_ITEMS[entry.item];
        return windowItem ? { label: t(windowItem.label), onClick: () => void windowItem.run() } : null;
      }
      case 'options':
        return menuOptionsRef.current[entry.source]();
      case 'submenu':
        return { label: t(entry.label as ParseKeys), submenu: toOptions(entry.entries) };
      case 'action':
        return {
          label: actionLabel(entry),
          disabled: !canRunShortcutAction(entry.action),
          shortcut: formatActionCombo(entry.action, keybinds, osPlatform) || undefined,
          onClick: () => runShortcutAction(entry.action),
        };
      case 'command': {
        const handler = commandsRef.current[entry.command];
        const keybindAction = findCommandKeybind(entry.command);
        return {
          label: t(entry.label as ParseKeys),
          checked: handler.isChecked?.(),
          disabled: !handler.canRun(),
          shortcut: (keybindAction && formatActionCombo(keybindAction, keybinds, osPlatform)) || undefined,
          onClick: handler.run,
          onShiftClick: handler.runWithShift,
        };
      }
    }
  };
  const toOptions = (entries: MenuEntry[]) =>
    entries.map(toOption).filter((option): option is Option => option !== null);

  return {
    menus: inAppMenus.map((menu) => ({ id: menu.id, label: t(menu.label as ParseKeys) })),
    buildMenuOptions: (menuId) => toOptions(inAppMenus.find((menu) => menu.id === menuId)?.entries ?? []),
  };
}
