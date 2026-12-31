import { useEffect, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'react-toastify';
import { useShallow } from 'zustand/react/shallow';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useEditorStore } from '../store/useEditorStore';
import { useProcessStore } from '../store/useProcessStore';
import { THEMES, DEFAULT_THEME_ID, ThemeProps } from '../utils/themes';
import { COPYABLE_ADJUSTMENT_KEYS, withAdjustmentLayout } from '../utils/adjustments';
import { toXmpStacks } from '../utils/imageStacks';
import { refreshLibraries } from '../utils/libraries';
import {
  DEFAULT_PANEL_DENSITY,
  FilterCriteria,
  Invokes,
  ImageFileType,
  LibraryViewMode,
  EditedStatus,
  Theme,
  ThumbnailSize,
  ThumbnailAspectRatio,
  parseThumbnailSize,
} from '../components/ui/AppProperties';
import { useTranslation } from 'react-i18next';
import { RootFolderTree, mergeRefreshedFolderTrees } from '../utils/folderTreeCache';

interface UseAppInitializationProps {
  preloadedDataRef: React.RefObject<any>;
  thumbnailSize: ThumbnailSize;
  setThumbnailSize: (size: ThumbnailSize) => void;
  thumbnailAspectRatio: ThumbnailAspectRatio;
  setThumbnailAspectRatio: (ratio: ThumbnailAspectRatio) => void;
  libraryViewMode: LibraryViewMode;
  setLibraryViewMode: (mode: LibraryViewMode) => void;
}

/** The file types a filter saved before 1.89.0 (`rawStatus`) showed. */
const LEGACY_RAW_STATUS_FILE_TYPES: Record<string, ImageFileType[]> = {
  rawOnly: [ImageFileType.Raw],
  nonRawOnly: [ImageFileType.Jpeg, ImageFileType.Heif, ImageFileType.Tiff],
};

/** Saved file types as the current types: OTHER (1.89.0–1.91.x) became TIFF; unknown values go. */
const toCurrentFileTypes = (fileTypes: string[]): ImageFileType[] => [
  ...new Set(
    fileTypes
      .map((fileType) => (fileType === 'other' ? ImageFileType.Tiff : fileType))
      .filter((fileType): fileType is ImageFileType =>
        Object.values(ImageFileType).includes(fileType as ImageFileType),
      ),
  ),
];

const getDefaultLanguage = (i18nInstance: any): string => {
  const browserLang = navigator.language || (navigator as any).userLanguage || 'en';
  const shortLang = browserLang.split('-')[0].toLowerCase();
  const supportedLanguages = Object.keys(i18nInstance.options.resources || {});
  const fallbackLang =
    typeof i18nInstance.options.fallbackLng === 'string'
      ? i18nInstance.options.fallbackLng
      : i18nInstance.options.fallbackLng?.[0] || 'en';

  return supportedLanguages.includes(browserLang)
    ? browserLang
    : supportedLanguages.includes(shortLang)
      ? shortLang
      : fallbackLang;
};

export const useAppInitialization = ({
  preloadedDataRef,
  thumbnailSize,
  setThumbnailSize,
  thumbnailAspectRatio,
  setThumbnailAspectRatio,
  libraryViewMode,
  setLibraryViewMode,
}: UseAppInitializationProps) => {
  const isInitialMount = useRef(true);
  const { i18n } = useTranslation();

  const {
    appSettings,
    theme,
    osPlatform,
    setAppSettings,
    setTheme,
    setSupportedTypes,
    initPlatform,
    handleSettingsChange,
  } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      theme: state.theme,
      osPlatform: state.osPlatform,
      setAppSettings: state.setAppSettings,
      setTheme: state.setTheme,
      setSupportedTypes: state.setSupportedTypes,
      initPlatform: state.initPlatform,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const { uiVisibility, collapsibleSectionsState, setUI } = useUIStore(
    useShallow((state) => ({
      uiVisibility: state.uiVisibility,
      collapsibleSectionsState: state.collapsibleSectionsState,
      setUI: state.setUI,
    })),
  );

  const {
    sortCriteria,
    filterCriteria,
    currentFolderPath,
    expandedFolders,
    activeAlbumId,
    activeSmartAlbumId,
    activeKeywords,
    keywordMatchAll,
    activeFolderPaths,
    expandedAlbumGroups,
    setSortCriteria,
    setFilterCriteria,
    setLibrary,
  } = useLibraryStore(
    useShallow((state) => ({
      sortCriteria: state.sortCriteria,
      filterCriteria: state.filterCriteria,
      currentFolderPath: state.currentFolderPath,
      expandedFolders: state.expandedFolders,
      activeAlbumId: state.activeAlbumId,
      activeSmartAlbumId: state.activeSmartAlbumId,
      activeKeywords: state.activeKeywords,
      // How a keyword view of several keywords combines them, kept with it.
      keywordMatchAll: state.activeKeywords.length > 1 && state.searchCriteria.mode === 'AND',
      activeFolderPaths: state.activeFolderPaths,
      expandedAlbumGroups: state.expandedAlbumGroups,
      setSortCriteria: state.setSortCriteria,
      setFilterCriteria: state.setFilterCriteria,
      setLibrary: state.setLibrary,
    })),
  );

  const { setEditor } = useEditorStore(
    useShallow((state) => ({
      setEditor: state.setEditor,
    })),
  );

  const isAndroid = osPlatform === 'android';
  const defaultThumbnailSize = isAndroid ? 160 : 240;
  const defaultLibraryViewMode = isAndroid ? LibraryViewMode.Recursive : LibraryViewMode.Flat;
  const prevImageCountsNeed = useRef<boolean | undefined>(undefined);
  const prevHideEmptyFolders = useRef<boolean | undefined>(undefined);

  useEffect(() => {
    initPlatform();
  }, [initPlatform]);

  useEffect(() => {
    invoke(Invokes.GetSupportedFileTypes)
      .then((types: any) => setSupportedTypes(types))
      .catch((err) => console.error('Failed to load supported file types:', err));
  }, [setSupportedTypes]);

  useEffect(() => {
    const notifyReady = () =>
      invoke('frontend_ready')
        .then((launch: any) => {
          if (launch?.editSession || launch?.openWithFile) setUI({ isChoosingLibrary: false });
          if (launch?.editSession) {
            useProcessStore.getState().setProcess({ externalEditSession: launch.editSession });
          } else if (launch?.openWithFile) {
            useProcessStore.getState().setProcess({ initialFileToOpen: launch.openWithFile });
          }
        })
        .catch((e) => console.error('Failed to notify backend of readiness:', e));

    invoke(Invokes.LoadSettings)
      .then(async (settings: any) => {
        if (
          !settings.copyPasteSettings ||
          !settings.copyPasteSettings.includedAdjustments ||
          settings.copyPasteSettings.includedAdjustments.length === 0
        ) {
          settings.copyPasteSettings = { mode: 'merge', includedAdjustments: COPYABLE_ADJUSTMENT_KEYS };
        }

        if (!settings.language) {
          settings.language = getDefaultLanguage(i18n);
          handleSettingsChange(settings);
        }

        // legacy: before 1.89.0 the file-type filter was the single choice `rawStatus`.
        if (settings?.filterCriteria) {
          const { rawStatus, ...savedFilter } = settings.filterCriteria as FilterCriteria & { rawStatus?: string };
          settings.filterCriteria = {
            ...savedFilter,
            fileTypes: savedFilter.fileTypes
              ? toCurrentFileTypes(savedFilter.fileTypes)
              : (LEGACY_RAW_STATUS_FILE_TYPES[rawStatus ?? ''] ?? []),
          };
          if (rawStatus === 'groupVariants' || rawStatus === 'rawOverNonRaw') {
            const legacyPref = settings?.groupPreferredType === 'jpeg' ? 'jpeg' : 'raw';
            settings.grouping = legacyPref;
            handleSettingsChange(settings);
          }
        }

        setAppSettings(settings);
        if (settings.imageStacks?.length) {
          const xmpStacks = toXmpStacks(settings.imageStacks);
          const affectedPaths = Array.from(new Set(xmpStacks.flatMap((stack) => stack.paths)));
          void invoke(Invokes.SyncImageStacksToXmp, {
            stacks: xmpStacks,
            affectedPaths,
          }).catch((err) => console.error('Failed to backfill image stacks to XMP:', err));
        }
        i18n.changeLanguage(settings.language);

        if (settings?.sortCriteria) setSortCriteria(settings.sortCriteria);

        if (settings?.filterCriteria) {
          setFilterCriteria((prev: FilterCriteria) => ({
            ...prev,
            ...settings.filterCriteria,
            editedStatus: settings.filterCriteria.editedStatus || EditedStatus.All,
            colors: settings.filterCriteria.colors || [],
          }));
        }

        if (settings?.theme) setTheme(settings.theme);

        if (settings?.uiVisibility)
          setUI((state) => ({ uiVisibility: { ...state.uiVisibility, ...settings.uiVisibility } }));

        const openSections = settings?.adjustmentLayout?.openSections;
        if (openSections) {
          setUI((state) => ({ collapsibleSectionsState: { ...state.collapsibleSectionsState, ...openSections } }));
        }

        if (settings?.isWaveformVisible !== undefined) setEditor({ isWaveformVisible: settings.isWaveformVisible });
        if (settings?.activeWaveformChannel) setEditor({ activeWaveformChannel: settings.activeWaveformChannel });
        if (typeof settings?.waveformHeight === 'number') setEditor({ waveformHeight: settings.waveformHeight });

        setLibraryViewMode(settings?.libraryViewMode ?? defaultLibraryViewMode);
        setThumbnailSize(parseThumbnailSize(settings?.thumbnailSize, defaultThumbnailSize));
        if (settings?.thumbnailAspectRatio) setThumbnailAspectRatio(settings.thumbnailAspectRatio);

        if (settings?.pinnedFolders && settings.pinnedFolders.length > 0) {
          const pinnedPaths = settings.pinnedFolders;
          const pinnedTreeArgs = {
            paths: pinnedPaths,
            expandedFolders: settings.lastFolderState?.expandedFolders || [],
            showImageCounts: settings.enableFolderImageCounts || settings.folderTreeSort?.key === 'imageCount',
            hideEmptyFolders: settings.hideEmptyFolders ?? false,
          };
          void invoke<RootFolderTree[]>(Invokes.LoadCatalogFolderTrees, pinnedTreeArgs)
            .then((cachedTrees) => {
              if (cachedTrees.length > 0) setLibrary({ pinnedFolderTrees: cachedTrees });
            })
            .catch((error) => console.warn('Pinned folder-tree catalog could not be read:', error))
            .then(() => invoke<RootFolderTree[]>(Invokes.GetPinnedFolderTrees, pinnedTreeArgs))
            .then((refreshedTrees) =>
              setLibrary((state) => ({
                pinnedFolderTrees: mergeRefreshedFolderTrees(pinnedPaths, state.pinnedFolderTrees, refreshedTrees),
              })),
            )
            .catch((err) => console.error('Failed to load pinned folder trees:', err));
        }

        const rootFolders = settings.rootFolders?.length
          ? settings.rootFolders
          : settings.lastRootPath
            ? [settings.lastRootPath]
            : [];

        if (!isAndroid && rootFolders.length > 0) {
          const rootTreeArgs = {
            paths: rootFolders,
            expandedFolders: settings.lastFolderState?.expandedFolders ?? rootFolders,
            showImageCounts: settings.enableFolderImageCounts || settings.folderTreeSort?.key === 'imageCount',
            hideEmptyFolders: settings.hideEmptyFolders ?? false,
          };
          const cachedTrees = invoke<RootFolderTree[]>(Invokes.LoadCatalogFolderTrees, rootTreeArgs);
          preloadedDataRef.current = {
            rootPaths: rootFolders,
            cachedTrees,
            trees: cachedTrees
              .catch((error) => {
                console.warn('Library folder-tree catalog could not be read:', error);
                return [];
              })
              .then(() => invoke(Invokes.GetPinnedFolderTrees, rootTreeArgs)),
          };
        }

        if (settings?.lastFolderState) {
          setLibrary({
            expandedFolders: new Set(settings.lastFolderState.expandedFolders || []),
            expandedAlbumGroups: new Set(settings.lastFolderState.expandedAlbumGroups || []),
          });
        }

        const libraryChoice = refreshLibraries()
          .then(({ chooseAtLaunch }) => setUI({ isChoosingLibrary: chooseAtLaunch }))
          .catch((err) => console.error('Failed to read the list of libraries:', err));
        // The window shows once the app is ready: with the question already there, if it asks.
        if (settings.askForLibraryAtLaunch) await libraryChoice;
        notifyReady();
      })
      .catch((err) => {
        console.error('Failed to load settings:', err);
        // A library that cannot be opened shows its chooser (`LibraryChooser`).
        refreshLibraries()
          .catch(() => null)
          .then((launch) => {
            if (launch?.error) setUI({ libraryProblem: launch.error });
            else toast.error(i18n.t('settings.loadFailed', { error: String(err) }), { autoClose: false });
          })
          .finally(notifyReady);
        // The backend saves no settings until they load, so these stand-ins replace nothing.
        setAppSettings({
          lastRootPath: null,
          theme: DEFAULT_THEME_ID as Theme,
          thumbnailSize: String(defaultThumbnailSize),
          libraryViewMode: defaultLibraryViewMode,
        });
      })
      .finally(() => {
        isInitialMount.current = false;
      });
  }, [
    isAndroid,
    setAppSettings,
    setTheme,
    setUI,
    defaultLibraryViewMode,
    defaultThumbnailSize,
    setSortCriteria,
    setFilterCriteria,
    setEditor,
    setLibrary,
    preloadedDataRef,
    setLibraryViewMode,
    setThumbnailSize,
    setThumbnailAspectRatio,
  ]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    if (JSON.stringify(appSettings.uiVisibility) !== JSON.stringify(uiVisibility)) {
      handleSettingsChange({ ...appSettings, uiVisibility });
    }
  }, [uiVisibility, appSettings, handleSettingsChange]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    const savedOpenSections = appSettings.adjustmentLayout?.openSections ?? {};
    const isSaved = Object.entries(collapsibleSectionsState).every(
      ([section, isOpen]) => savedOpenSections[section as keyof typeof savedOpenSections] === isOpen,
    );
    if (!isSaved) {
      handleSettingsChange(withAdjustmentLayout(appSettings, { openSections: collapsibleSectionsState }));
    }
  }, [collapsibleSectionsState, appSettings, handleSettingsChange]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    if (appSettings.thumbnailSize !== String(thumbnailSize)) {
      handleSettingsChange({ ...appSettings, thumbnailSize: String(thumbnailSize) });
    }
  }, [thumbnailSize, appSettings, handleSettingsChange]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    if (appSettings.thumbnailAspectRatio !== thumbnailAspectRatio) {
      handleSettingsChange({ ...appSettings, thumbnailAspectRatio });
    }
  }, [thumbnailAspectRatio, appSettings, handleSettingsChange]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    if (appSettings.libraryViewMode !== libraryViewMode) {
      handleSettingsChange({ ...appSettings, libraryViewMode });
    }
  }, [libraryViewMode, appSettings, handleSettingsChange]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    if (JSON.stringify(appSettings.sortCriteria) !== JSON.stringify(sortCriteria)) {
      handleSettingsChange({ ...appSettings, sortCriteria });
    }
  }, [sortCriteria, appSettings, handleSettingsChange]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    if (JSON.stringify(appSettings.filterCriteria) !== JSON.stringify(filterCriteria)) {
      handleSettingsChange({ ...appSettings, filterCriteria });
    }
  }, [filterCriteria, appSettings, handleSettingsChange]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    if (appSettings.language && appSettings.language !== i18n.language) {
      i18n.changeLanguage(appSettings.language);
    }
  }, [appSettings?.language, i18n.language]);

  useEffect(() => {
    if (isInitialMount.current || !appSettings) return;
    if (!currentFolderPath && !activeAlbumId) return;

    const currentExpanded = Array.from(expandedFolders);
    const currentExpandedAlbums = Array.from(expandedAlbumGroups);

    const prevFolderState = appSettings.lastFolderState || {
      currentFolderPath: null,
      expandedFolders: [],
      activeAlbumId: null,
      activeKeywords: [],
      keywordMatchAll: false,
      expandedAlbumGroups: [],
    };

    const pathChanged = prevFolderState.currentFolderPath !== currentFolderPath;
    const expandedChanged = JSON.stringify(prevFolderState.expandedFolders || []) !== JSON.stringify(currentExpanded);
    const albumChanged =
      prevFolderState.activeAlbumId !== activeAlbumId ||
      (prevFolderState.activeSmartAlbumId ?? null) !== activeSmartAlbumId;
    const keywordChanged =
      JSON.stringify(prevFolderState.activeKeywords ?? []) !== JSON.stringify(activeKeywords) ||
      !!prevFolderState.keywordMatchAll !== keywordMatchAll;
    const foldersChanged =
      JSON.stringify(prevFolderState.activeFolderPaths ?? []) !== JSON.stringify(activeFolderPaths);
    const albumExpandedChanged =
      JSON.stringify(prevFolderState.expandedAlbumGroups || []) !== JSON.stringify(currentExpandedAlbums);

    if (pathChanged || expandedChanged || albumChanged || keywordChanged || foldersChanged || albumExpandedChanged) {
      handleSettingsChange({
        ...appSettings,
        lastFolderState: {
          currentFolderPath,
          expandedFolders: currentExpanded,
          activeAlbumId,
          activeSmartAlbumId,
          activeKeywords,
          keywordMatchAll,
          activeFolderPaths,
          expandedAlbumGroups: currentExpandedAlbums,
        },
      });
    }
  }, [
    currentFolderPath,
    expandedFolders,
    activeAlbumId,
    activeSmartAlbumId,
    activeKeywords,
    keywordMatchAll,
    activeFolderPaths,
    expandedAlbumGroups,
    appSettings,
    handleSettingsChange,
  ]);

  useEffect(() => {
    if (!appSettings) return;

    const needsImageCounts = Boolean(
      appSettings.enableFolderImageCounts || appSettings.folderTreeSort?.key === 'imageCount',
    );

    const hideEmptyFolders = appSettings.hideEmptyFolders ?? false;
    if (prevImageCountsNeed.current === undefined || prevHideEmptyFolders.current === undefined) {
      prevImageCountsNeed.current = needsImageCounts;
      prevHideEmptyFolders.current = hideEmptyFolders;
      return;
    }

    if (prevImageCountsNeed.current !== needsImageCounts || prevHideEmptyFolders.current !== hideEmptyFolders) {
      prevImageCountsNeed.current = needsImageCounts;
      prevHideEmptyFolders.current = hideEmptyFolders;

      const rootFolders = appSettings.rootFolders?.length
        ? appSettings.rootFolders
        : appSettings.lastRootPath
          ? [appSettings.lastRootPath]
          : [];
      const pinnedFolders = appSettings.pinnedFolders || [];

      const currentExpanded = Array.from(useLibraryStore.getState().expandedFolders);

      setLibrary({ isTreeLoading: true });

      const promises = [];

      if (pinnedFolders.length > 0) {
        promises.push(
          invoke(Invokes.GetPinnedFolderTrees, {
            paths: pinnedFolders,
            expandedFolders: currentExpanded,
            showImageCounts: needsImageCounts,
            hideEmptyFolders,
          }).then((trees: any) => ({ type: 'pinned', trees })),
        );
      }

      if (rootFolders.length > 0) {
        promises.push(
          invoke(Invokes.GetPinnedFolderTrees, {
            paths: rootFolders,
            expandedFolders: currentExpanded,
            showImageCounts: needsImageCounts,
            hideEmptyFolders,
          }).then((trees: any) => ({ type: 'root', trees })),
        );
      }

      Promise.all(promises)
        .then((results) => {
          useLibraryStore.getState().setLibrary((_state) => {
            const updates: any = { isTreeLoading: false };
            results.forEach((res) => {
              if (res.type === 'pinned') updates.pinnedFolderTrees = res.trees;
              if (res.type === 'root') updates.folderTrees = res.trees;
            });
            return updates;
          });
        })
        .catch((err) => {
          console.error('Failed to re-fetch trees for image counts:', err);
          setLibrary({ isTreeLoading: false });
        });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [appSettings?.enableFolderImageCounts, appSettings?.folderTreeSort?.key]);

  useEffect(() => {
    const root = document.documentElement;
    const currentThemeId = theme || DEFAULT_THEME_ID;

    const baseTheme =
      THEMES.find((t: ThemeProps) => t.id === currentThemeId) ||
      THEMES.find((t: ThemeProps) => t.id === DEFAULT_THEME_ID);
    if (!baseTheme) return;

    let finalCssVariables: any = { ...baseTheme.cssVariables };

    Object.entries(finalCssVariables).forEach(([key, value]) => {
      root.style.setProperty(key, value as string);
    });

    const fontFamily = appSettings?.fontFamily || 'poppins';
    const fontStack =
      fontFamily === 'system'
        ? '-apple-system, BlinkMacSystemFont, system-ui, sans-serif'
        : "'Poppins', system-ui, sans-serif";
    root.style.setProperty('--font-family', fontStack);
  }, [theme, appSettings?.fontFamily]);

  useEffect(() => {
    document.documentElement.dataset.density = appSettings?.panelDensity || DEFAULT_PANEL_DENSITY;
  }, [appSettings?.panelDensity]);
};
