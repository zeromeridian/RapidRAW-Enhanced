import React, { useState, useEffect, useMemo, useRef } from 'react';
import clsx from 'clsx';
import { getVersion } from '@tauri-apps/api/app';
import { open } from '@tauri-apps/plugin-shell';
import {
  AlertTriangle,
  Folder,
  FolderInput,
  Home,
  Loader2,
  RefreshCw,
  Settings,
  Search,
  Users,
  LayoutGrid,
  Columns,
  SlidersHorizontal,
  Rows3,
  ListFilter,
  X,
} from 'lucide-react';
import CullingView from './library/CullingView';
import { motion, AnimatePresence } from 'framer-motion';
import { useTranslation } from 'react-i18next';
import Button from '../ui/Button';
import { ThemeProps, THEMES, DEFAULT_THEME_ID } from '../../utils/themes';
import {
  AppSettings,
  ImageFile,
  LibraryViewMode,
  Progress,
  ThumbnailSize,
  ThumbnailAspectRatio,
  IMAGE_FILE_TYPE_LABELS,
  IMAGE_FILE_TYPES,
  EditedStatus,
  LibraryDisplayMode,
  RATING_COMPARISON_SYMBOLS,
} from '../ui/AppProperties';
import { GroupBadgeInfo, GroupId } from '../../utils/imageGrouping';
import { PublishSectionGroup } from '../../utils/albums';
import { ImportState, Status } from '../ui/ExportImportProperties';
import Text from '../ui/Text';
import { TextColors, TextVariants, TextWeights } from '../../types/typography';
import { useLibraryStore } from '../../store/useLibraryStore';
import { useProcessStore } from '../../store/useProcessStore';
import { useUIStore } from '../../store/useUIStore';
import SettingsPanel from './SettingsPanel';

import LibraryGrid from './library/LibraryGrid';
import { SearchInput, ViewOptionsDropdown } from './library/LibraryHeader';
import ImportProgress from './library/ImportProgress';
import LabelSetSwitcher from './library/LabelSetSwitcher';
import LibraryFilterPresetBar from './library/LibraryFilterPresetBar';
import MetadataFilterBar, { useMetadataFilterLabels } from './library/MetadataFilterBar';
import PublishBar from './library/PublishBar';
import { MetadataField } from '../../utils/metadataFilter';
import { getActiveFilterCriteria } from '../../utils/libraryFilters';
import { KEYWORD_VIEW_PREFIX, isCollectionView } from '../../utils/libraryViews';

export interface ColumnWidths {
  thumbnail: number;
  name: number;
  date: number;
  rating: number;
  color: number;
}

interface MainLibraryProps {
  activePath: string | null;
  aiModelDownloadStatus: string | null;
  appSettings: AppSettings | null;
  currentFolderPath: string | null;
  pendingFolderPath: string | null;
  groupBadgeInfo: Map<GroupId, GroupBadgeInfo> | null;
  /** A published album's sections, in `imageList` order (`useSortedLibrary`). */
  publishSections: PublishSectionGroup[] | null;
  imageList: Array<ImageFile>;
  imageRatings: Record<string, number>;
  importState: ImportState;
  indexingProgress: Progress;
  isLoading: boolean;
  isIndexing: boolean;
  isAndroid: boolean;
  isTreeLoading: boolean;
  libraryViewMode: LibraryViewMode;
  multiSelectedPaths: Array<string>;
  onClearSelection(): void;
  onContextMenu(event: any, path: string): void;
  onContinueSession(): void;
  onEmptyAreaContextMenu(event: any): void;
  onGoHome(): void;
  onImageClick(path: string, event: any): void;
  onImageDoubleClick(path: string): void;
  onImportClick(): void;
  onLibraryRefresh(): void;
  onOpenFolder(): void;
  onSettingsChange(settings: AppSettings): Promise<void>;
  onThumbnailAspectRatioChange(aspectRatio: ThumbnailAspectRatio): void;
  onThumbnailSizeChange(size: ThumbnailSize): void;
  onRequestThumbnails?(paths: string[]): void;
  rootPaths: string[];
  setLibraryViewMode(mode: LibraryViewMode): void;
  theme: string;
  thumbnailAspectRatio: ThumbnailAspectRatio;
  thumbnailProgress: Progress;
  thumbnailSize: ThumbnailSize;
  onNavigateToCommunity(): void;
}

export interface ColumnWidths {
  thumbnail: number;
  name: number;
  date: number;
  rating: number;
  color: number;
  shutter: number;
  aperture: number;
  iso: number;
  focal: number;
}

// Frame shared by the header's control groups; their contents are h-12 (compact h-9),
// so every group and the Import button line up at the same height.
const HEADER_GROUP_CLASS = 'flex items-center bg-surface p-1 rounded-lg border border-border-color/20';

interface DisplayModeSwitchProps {
  displayMode: LibraryDisplayMode;
  setDisplayMode: (mode: LibraryDisplayMode) => void;
  t: any;
}

function DisplayModeSwitch({ displayMode, setDisplayMode, t }: DisplayModeSwitchProps) {
  const options = useMemo(
    () => [
      {
        id: LibraryDisplayMode.Grid,
        Icon: LayoutGrid,
        tooltip: t('library.viewMode.grid', { defaultValue: 'Grid View' }),
      },
      {
        id: LibraryDisplayMode.List,
        Icon: Rows3,
        tooltip: t('library.viewMode.list', { defaultValue: 'List View' }),
      },
      {
        id: LibraryDisplayMode.Cull,
        Icon: Columns,
        tooltip: t('library.viewMode.culling', { defaultValue: 'Culling View' }),
      },
    ],
    [t],
  );

  const selectedIndex = options.findIndex((opt) => opt.id === displayMode);
  const safeIndex = selectedIndex >= 0 ? selectedIndex : 0;

  return (
    <div className={clsx(HEADER_GROUP_CLASS, 'w-40 compact:w-32 select-none')}>
      <div className="relative flex w-full h-12 compact:h-9">
        <motion.div
          className="absolute top-0 bottom-0 z-0 bg-bg-primary rounded-md shadow-sm"
          initial={false}
          animate={{
            x: `${safeIndex * 100}%`,
            width: `${100 / options.length}%`,
          }}
          transition={{ type: 'spring', bounce: 0.2, duration: 0.6 }}
        />
        {options.map((opt) => {
          const Icon = opt.Icon;
          const isActive = displayMode === opt.id;
          return (
            <button
              key={opt.id}
              onClick={() => setDisplayMode(opt.id)}
              className={`relative z-10 flex-1 h-full flex items-center justify-center rounded-md transition-colors duration-200 outline-none focus:outline-none ${
                isActive ? 'text-text-primary' : 'text-text-secondary hover:text-text-primary'
              }`}
              data-tooltip={opt.tooltip}
              style={{ WebkitTapHighlightColor: 'transparent' }}
            >
              <Icon className="w-5 h-5" />
            </button>
          );
        })}
      </div>
    </div>
  );
}

export default function MainLibrary(props: MainLibraryProps) {
  const { t } = useTranslation();
  const isImportRunning = [Status.Importing, Status.Cancelling].includes(props.importState.status);
  const setUI = useUIStore((state) => state.setUI);
  const [appVersion, setAppVersion] = useState('');
  const [isUpdateAvailable, setIsUpdateAvailable] = useState(false);
  const [latestVersion, setLatestVersion] = useState('');
  const [isBusyDelayed, setIsBusyDelayed] = useState(false);
  const [isBusyLoaderMounted, setIsBusyLoaderMounted] = useState(false);
  const [isProgressHovered, setIsProgressHovered] = useState(false);
  const isSettingsOpen = useUIStore((state) => state.isSettingsOpen);
  const splashBypassAttemptedRef = useRef(false);

  const libraryDisplayMode = props.appSettings?.libraryDisplayMode || LibraryDisplayMode.Grid;

  const setLibraryDisplayMode = (mode: LibraryDisplayMode) => {
    if (props.appSettings) {
      props.onSettingsChange({
        ...props.appSettings,
        libraryDisplayMode: mode,
      });
    }
  };

  const searchCriteria = useLibraryStore((state) => state.searchCriteria);
  const folderThumbnailProgress = useProcessStore((state) => state.folderThumbnailProgress);
  const isMetadataFilterBarOpen = useUIStore((state) => Boolean(state.uiVisibility.metadataFilterBar));
  const storedFilterCriteria = useLibraryStore((state) => state.filterCriteria);
  const filterCriteria = useMemo(
    () => getActiveFilterCriteria(storedFilterCriteria, isMetadataFilterBarOpen),
    [storedFilterCriteria, isMetadataFilterBarOpen],
  );
  const toggleMetadataFilterBar = useUIStore((state) => state.toggleMetadataFilterBar);
  const collectionLeaveHandler = useUIStore((state) => state.collectionLeaveHandler);
  const isKeywordView = !!props.currentFolderPath?.startsWith(KEYWORD_VIEW_PREFIX);
  // An open smart album shows what is indexed so far while the library is read.
  const isReadingSmartAlbum = useLibraryStore(
    (state) => !!state.activeSmartAlbumId && (!state.libraryIndex || state.libraryIndex.isScanning),
  );
  const { fieldLabel, valueLabel } = useMetadataFilterLabels();

  useEffect(() => {
    const hasStoredLibrary = !!props.appSettings?.lastRootPath || !!props.appSettings?.rootFolders?.length;
    if (
      props.rootPaths.length > 0 ||
      !props.appSettings?.skipSplashScreen ||
      !hasStoredLibrary ||
      isSettingsOpen ||
      splashBypassAttemptedRef.current
    ) {
      return;
    }

    splashBypassAttemptedRef.current = true;
    props.onContinueSession();
  }, [
    isSettingsOpen,
    props.appSettings?.lastRootPath,
    props.appSettings?.rootFolders,
    props.appSettings?.skipSplashScreen,
    props.onContinueSession,
    props.rootPaths.length,
  ]);

  const translatedRatingFilterOptions = useMemo(
    () => [
      { value: 0, label: t('library.filters.rating.all') },
      { value: -1, label: t('library.filters.rating.unrated') },
      { value: 1, label: t('library.filters.rating.oneAndUp') },
      { value: 2, label: t('library.filters.rating.twoAndUp') },
      { value: 3, label: t('library.filters.rating.threeAndUp') },
      { value: 4, label: t('library.filters.rating.fourAndUp') },
      { value: 5, label: t('library.filters.rating.fiveOnly') },
    ],
    [t],
  );

  const translatedEditedStatusOptions = useMemo(
    () => [
      { key: EditedStatus.All, label: t('library.filters.edited.all') },
      { key: EditedStatus.EditedOnly, label: t('library.filters.edited.editedOnly') },
      { key: EditedStatus.UneditedOnly, label: t('library.filters.edited.uneditedOnly') },
    ],
    [t],
  );

  const activeFilterLabels = useMemo(() => {
    const filters: Array<{ key: string; label: string }> = [];

    if (filterCriteria.rating !== 0) {
      const rating =
        filterCriteria.rating > 0
          ? `${RATING_COMPARISON_SYMBOLS[filterCriteria.ratingComparison ?? 'atLeast']} ${filterCriteria.rating}`
          : translatedRatingFilterOptions.find((option) => option.value === filterCriteria.rating)?.label;
      if (rating) {
        filters.push({
          key: 'rating',
          label: t('library.header.activeFilters.rating', { value: rating }),
        });
      }
    }

    const fileTypes = IMAGE_FILE_TYPES.filter((fileType) => filterCriteria.fileTypes?.includes(fileType));
    if (fileTypes.length > 0) {
      filters.push({
        key: 'file-type',
        label: t('library.header.activeFilters.fileType', {
          value: fileTypes.map((fileType) => IMAGE_FILE_TYPE_LABELS[fileType]).join(', '),
        }),
      });
    }

    if (filterCriteria.editedStatus && filterCriteria.editedStatus !== EditedStatus.All) {
      const edited = translatedEditedStatusOptions.find((option) => option.key === filterCriteria.editedStatus)?.label;
      if (edited) {
        filters.push({
          key: 'edited',
          label: t('library.header.activeFilters.edited', { value: edited }),
        });
      }
    }

    if (filterCriteria.stacked) {
      filters.push({ key: 'stacked', label: t('library.filters.stackedOnly') });
    }

    for (const color of filterCriteria.colors || []) {
      const value =
        color === 'none'
          ? t('library.header.viewOptions.noLabel')
          : t(`contextMenus.colors.${color}`, {
              defaultValue: color.charAt(0).toUpperCase() + color.slice(1),
            });
      filters.push({
        key: `color-${color}`,
        label: t('library.header.activeFilters.color', { value }),
      });
    }

    for (const flag of filterCriteria.flags || []) {
      filters.push({
        key: `flag-${flag}`,
        label: t('library.header.activeFilters.flag', { value: t(`flags.${flag}`) }),
      });
    }

    for (const [field, values] of Object.entries(filterCriteria.metadata ?? {}) as Array<[MetadataField, string[]]>) {
      if (!values?.length) continue;
      filters.push({
        key: `metadata-${field}`,
        label: `${fieldLabel(field)}: ${values.map((value) => valueLabel(field, value, true)).join(', ')}`,
      });
    }

    return filters;
  }, [filterCriteria, fieldLabel, t, translatedEditedStatusOptions, translatedRatingFilterOptions, valueLabel]);

  const translatedThumbnailAspectRatioOptions = useMemo(
    () => [
      { id: ThumbnailAspectRatio.Cover, label: t('library.thumbnailFit.fillSquare') },
      { id: ThumbnailAspectRatio.Contain, label: t('library.thumbnailFit.originalRatio') },
    ],
    [t],
  );

  const translatedSortOptions = useMemo(
    () => [
      { key: 'name', label: t('library.sort.fileName') },
      { key: 'date', label: t('library.sort.dateModified') },
      { key: 'rating', label: t('library.sort.rating') },
      { key: 'date_taken', label: t('library.sort.dateTaken') },
      { key: 'focal_length', label: t('library.sort.focalLength') },
      { key: 'iso', label: t('library.sort.iso') },
      { key: 'shutter_speed', label: t('library.sort.shutterSpeed') },
      { key: 'aperture', label: t('library.sort.aperture') },
      { key: 'edited', label: t('library.sort.editedStatus') },
    ],
    [t],
  );

  const isBusy =
    props.isLoading ||
    ((props.thumbnailProgress?.total ?? 0) > 0 &&
      (props.thumbnailProgress?.current ?? 0) < (props.thumbnailProgress?.total ?? 0));

  useEffect(() => {
    let timer: number | undefined;

    if (isBusy) {
      timer = window.setTimeout(() => setIsBusyDelayed(true), 1000);
    } else {
      timer = window.setTimeout(() => setIsBusyDelayed(false), 500);
    }

    return () => clearTimeout(timer);
  }, [isBusy]);

  useEffect(() => {
    if (isBusyDelayed) {
      setIsBusyLoaderMounted(true);
    }
  }, [isBusyDelayed]);

  useEffect(() => {
    getVersion()
      .then(setAppVersion)
      .catch((error) => console.error('Failed to read app version:', error));
  }, []);

  const settingsLoaded = !!props.appSettings;
  const checkForUpdates = props.appSettings?.checkForUpdates ?? true;

  useEffect(() => {
    // Waits for the settings, so turning the check off makes no request at all.
    if (!appVersion || !settingsLoaded || !checkForUpdates) return;

    const compareVersions = (v1: string, v2: string) => {
      const parts1 = v1.split('.').map(Number);
      const parts2 = v2.split('.').map(Number);
      const len = Math.max(parts1.length, parts2.length);
      for (let i = 0; i < len; i++) {
        const p1 = parts1[i] || 0;
        const p2 = parts2[i] || 0;
        if (p1 < p2) return -1;
        if (p1 > p2) return 1;
      }
      return 0;
    };

    let cancelled = false;
    const checkVersion = async () => {
      try {
        const response = await fetch('https://api.github.com/repos/zeromeridian/This-Is-Raw/releases/latest');
        if (!response.ok) {
          console.error('Failed to fetch latest release info from GitHub.');
          return;
        }
        const data = await response.json();
        const latestTag = data.tag_name;
        if (!latestTag || cancelled) return;

        const latestVersionStr = latestTag.startsWith('v') ? latestTag.substring(1) : latestTag;
        setLatestVersion(latestVersionStr);
        setIsUpdateAvailable(compareVersions(appVersion, latestVersionStr) < 0);
      } catch (error) {
        console.error('Error checking for updates:', error);
      }
    };

    checkVersion();
    return () => {
      cancelled = true;
      setLatestVersion('');
      setIsUpdateAvailable(false);
    };
  }, [appVersion, settingsLoaded, checkForUpdates]);

  if (!props.rootPaths || props.rootPaths.length === 0) {
    if (!props.appSettings) {
      return null;
    }
    const hasLastPath = !!props.appSettings.lastRootPath || !!props.appSettings.rootFolders?.length;
    const currentThemeId = props.theme || DEFAULT_THEME_ID;
    const selectedTheme: ThemeProps | undefined =
      THEMES.find((t: ThemeProps) => t.id === currentThemeId) ||
      THEMES.find((t: ThemeProps) => t.id === DEFAULT_THEME_ID);
    const splashImage = selectedTheme?.splashImage;

    return (
      <div className="flex-1 flex h-full p-2 bg-transparent">
        <div className="flex w-full h-full bg-bg-secondary rounded-lg border border-border-color/25 overflow-hidden">
          <div className="w-1/2 hidden md:block relative overflow-hidden bg-black">
            <AnimatePresence>
              <motion.img
                alt="Splash screen background"
                className="absolute inset-0 w-full h-full object-cover"
                key={splashImage}
                src={splashImage}
              />
            </AnimatePresence>
          </div>

          <div className="w-full md:w-1/2 relative overflow-hidden isolate">
            <div className="absolute inset-0 -z-10 pointer-events-none">
              <AnimatePresence>
                {splashImage && (
                  <motion.img
                    key={splashImage + '-ambient'}
                    src={splashImage}
                    className="absolute inset-0 w-full h-full object-cover blur-2xl opacity-50 pointer-events-none"
                    aria-hidden="true"
                  />
                )}
              </AnimatePresence>
              <div className="absolute inset-0 bg-bg-secondary/90"></div>
            </div>

            <div className="w-full h-full flex flex-col p-8 lg:p-16 overflow-y-auto custom-scrollbar relative z-10">
              {isSettingsOpen && props.appSettings ? (
                <SettingsPanel
                  appSettings={props.appSettings}
                  onBack={() => setUI({ isSettingsOpen: false })}
                  onLibraryRefresh={props.onLibraryRefresh}
                  onSettingsChange={props.onSettingsChange}
                  rootPaths={props.rootPaths}
                />
              ) : (
                <>
                  <div className="my-auto text-left relative z-10">
                    <Text variant={TextVariants.displayLarge}>{t('library.splash.brand')}</Text>
                    <Text
                      variant={TextVariants.display}
                      color={TextColors.secondary}
                      weight={TextWeights.normal}
                      className="mb-2 max-w-lg"
                    >
                      {t('library.splash.subtitle')}
                    </Text>
                    <Text
                      variant={TextVariants.heading}
                      color={TextColors.secondary}
                      weight={TextWeights.normal}
                      className="mb-4"
                    >
                      {t('library.splash.tagline')}
                    </Text>
                    <Text
                      variant={TextVariants.heading}
                      color={TextColors.secondary}
                      weight={TextWeights.normal}
                      className="mb-10 max-w-md drop-shadow-sm"
                    >
                      {hasLastPath ? (
                        <>
                          {t('library.splash.welcomeBack')}
                          <br />
                          {t('library.splash.welcomeBackDesc')}
                        </>
                      ) : props.isAndroid ? (
                        t('library.splash.descriptionAndroid')
                      ) : (
                        t('library.splash.descriptionDesktop')
                      )}
                    </Text>
                    <div className="flex flex-col w-full max-w-xs gap-4 relative z-10">
                      {hasLastPath && (
                        <Button
                          className="rounded-md h-11 w-full flex justify-center items-center shadow-md transition-transform duration-200 hover:scale-[1.01] active:scale-[.98]"
                          onClick={props.onContinueSession}
                          size="lg"
                        >
                          <RefreshCw size={20} className="mr-2" /> {t('library.splash.continueSession')}
                        </Button>
                      )}
                      <div className="flex items-center gap-2">
                        <Button
                          className={`rounded-md grow flex justify-center items-center shadow-md h-11 transition-transform duration-200 hover:scale-[1.01] active:scale-[.98] ${
                            hasLastPath ? 'bg-surface text-text-primary' : ''
                          }`}
                          onClick={props.onOpenFolder}
                          size="lg"
                        >
                          <Folder size={20} className="mr-2" />
                          {props.isAndroid
                            ? t('library.splash.openLibrary')
                            : hasLastPath
                              ? t('library.splash.addFolder')
                              : t('library.splash.openFolder')}
                        </Button>
                        <Button
                          className="px-3 bg-surface text-text-primary shadow-md h-11 transition-transform duration-200 hover:scale-[1.03] active:scale-[.96]"
                          onClick={() => setUI({ isSettingsOpen: true })}
                          size="lg"
                          data-tooltip={t('settings.general.title')}
                          variant="ghost"
                        >
                          <Settings size={20} />
                        </Button>
                      </div>
                    </div>
                  </div>

                  <Text
                    variant={TextVariants.small}
                    as="div"
                    className="absolute bottom-8 left-8 lg:left-16 space-y-1 z-10 drop-shadow-sm"
                  >
                    {appVersion && (
                      <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                        <p>
                          <span
                            className={`group transition-all duration-300 ease-in-out rounded-md py-1 ${
                              isUpdateAvailable
                                ? 'cursor-pointer border border-yellow-500 px-2 hover:bg-yellow-500/20'
                                : ''
                            }`}
                            onClick={() => {
                              if (isUpdateAvailable) {
                                open('https://github.com/zeromeridian/This-Is-Raw/releases/latest');
                              }
                            }}
                            data-tooltip={
                              isUpdateAvailable
                                ? t('library.splash.downloadVersion', { version: latestVersion })
                                : latestVersion
                                  ? t('library.splash.latestVersion')
                                  : undefined
                            }
                          >
                            <span className={isUpdateAvailable ? 'group-hover:hidden' : ''}>
                              {t('library.splash.version', { version: appVersion })}
                            </span>
                            {isUpdateAvailable && (
                              <span className="hidden group-hover:inline text-yellow-400">
                                {t('library.splash.newVersionAvailable')}
                              </span>
                            )}
                          </span>
                        </p>
                        <span>-</span>
                        <p>
                          <a
                            href="https://github.com/zeromeridian/This-Is-Raw"
                            className="hover:underline"
                            target="_blank"
                            rel="noopener noreferrer"
                          >
                            {t('library.splash.contribute')}
                          </a>
                        </p>
                        <span>-</span>
                        <p className="whitespace-nowrap text-text-secondary/80">
                          {t('library.splash.ownership', { year: new Date().getFullYear() })}
                        </p>
                      </div>
                    )}
                  </Text>
                </>
              )}
            </div>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="relative flex-1 flex flex-col h-full min-w-0 bg-bg-secondary rounded-lg overflow-hidden">
      <header
        className="@container p-4 compact:px-3 compact:py-2 shrink-0 flex justify-between items-center border-b border-surface gap-4 compact:gap-3"
        onMouseEnter={() => setIsProgressHovered(true)}
        onMouseLeave={() => setIsProgressHovered(false)}
      >
        <div className="min-w-0 flex-1">
          <Text variant={TextVariants.headline} className="compact:text-lg">
            {t('library.header.title')}
          </Text>
          {!props.isAndroid && (
            <div className="flex h-5 min-w-0 items-center gap-2 overflow-hidden">
              {/* A keyword view shows its keywords as chips in the search field instead. */}
              {props.currentFolderPath && !isKeywordView ? (
                // The path takes the room it needs; the filter chips get what is left.
                <Text className="min-w-0 truncate" data-tooltip={props.currentFolderPath}>
                  {props.currentFolderPath}
                </Text>
              ) : (
                <p className="text-sm invisible select-none pointer-events-none h-5 overflow-hidden"></p>
              )}
              {isCollectionView(props.currentFolderPath) && !isKeywordView && (
                <button
                  className="shrink-0 rounded-sm p-0.5 text-text-secondary transition-colors hover:bg-surface hover:text-text-primary"
                  data-tooltip={t('library.header.leaveCollectionView')}
                  onClick={() => collectionLeaveHandler?.()}
                  type="button"
                >
                  <X size={14} />
                </button>
              )}
              {isReadingSmartAlbum && (
                <Text className="flex shrink-0 items-center gap-1.5 text-text-secondary">
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  {t('modals.smartAlbum.readingLibrary')}
                </Text>
              )}
              {props.isLoading && props.pendingFolderPath && (
                <Text className="flex shrink-0 items-center gap-1.5 text-text-secondary">
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  <span className="max-w-48 truncate">{props.pendingFolderPath}</span>
                </Text>
              )}
              {activeFilterLabels.length > 0 && (
                <>
                  <div
                    className="flex min-w-24 flex-1 items-center gap-1 overflow-hidden whitespace-nowrap"
                    data-tooltip={activeFilterLabels.map((filter) => filter.label).join(' · ')}
                  >
                    <span className="shrink-0 text-[10px] uppercase tracking-wide text-text-secondary/70">
                      {t('library.header.activeFilters.label')}
                    </span>
                    {activeFilterLabels.map((filter) => (
                      <span
                        key={filter.key}
                        className="shrink-0 rounded-sm bg-surface/70 px-1.5 py-0.5 text-[10px] leading-4 text-text-secondary"
                      >
                        {filter.label}
                      </span>
                    ))}
                  </div>
                </>
              )}
              <div
                className={`flex items-center gap-2 overflow-hidden transition-all duration-300 whitespace-nowrap ${
                  isBusyDelayed ? 'max-w-xs opacity-100' : 'max-w-0 opacity-0'
                }`}
                onTransitionEnd={(e) => {
                  if (e.propertyName === 'opacity' && !isBusyDelayed) {
                    setIsBusyLoaderMounted(false);
                  }
                }}
              >
                {isBusyLoaderMounted && <Loader2 size={14} className="animate-spin text-text-secondary shrink-0" />}
                <div
                  className={`flex items-center transition-all duration-300 ease-out overflow-hidden ${
                    isProgressHovered && isBusyDelayed && (props.thumbnailProgress?.total ?? 0) > 0
                      ? 'max-w-xs opacity-100'
                      : 'max-w-0 opacity-0'
                  }`}
                >
                  <Text variant={TextVariants.small} color={TextColors.secondary} className="whitespace-nowrap">
                    ({props.thumbnailProgress?.current ?? 0}/{props.thumbnailProgress?.total ?? 0})
                  </Text>
                </div>
              </div>
              {folderThumbnailProgress.total > 0 && (
                <Text variant={TextVariants.small} color={TextColors.secondary} className="shrink-0 whitespace-nowrap">
                  {t('library.status.preparingThumbnails', {
                    current: folderThumbnailProgress.current,
                    total: folderThumbnailProgress.total,
                  })}
                </Text>
              )}
            </div>
          )}
        </div>
        <div className="flex items-center gap-4 compact:gap-2 shrink-0">
          {isImportRunning ? (
            <ImportProgress importState={props.importState} />
          ) : (
            !props.isAndroid && (
              <div className={HEADER_GROUP_CLASS}>
                <Button
                  className="h-12 compact:h-9 px-4 compact:px-2"
                  onClick={() => props.onImportClick()}
                  data-tooltip={t('library.tooltips.importImages')}
                >
                  <FolderInput className="w-4 h-4" />
                  <span className="compact:hidden">{t('library.import.button')}</span>
                </Button>
              </div>
            )
          )}
          {props.importState.status === Status.Error && (
            <Text
              as="div"
              color={TextColors.error}
              className="flex items-center gap-2"
              data-tooltip={props.importState.errorMessage || undefined}
            >
              <AlertTriangle size={16} />
              <span>{t('library.import.failed')}</span>
            </Text>
          )}
          <DisplayModeSwitch displayMode={libraryDisplayMode} setDisplayMode={setLibraryDisplayMode} t={t} />

          <div className={clsx(HEADER_GROUP_CLASS, 'w-48 compact:w-40 shrink-0')}>
            <LabelSetSwitcher />
          </div>

          {/* Saved filters sit with Search and the metadata filter bar they set (Plan item 106). */}
          <div className={clsx(HEADER_GROUP_CLASS, 'w-72 compact:w-60 shrink-0')}>
            <LibraryFilterPresetBar />
          </div>

          <div className={clsx(HEADER_GROUP_CLASS, 'gap-1')}>
            <SearchInput indexingProgress={props.indexingProgress} isIndexing={props.isIndexing} />
            <Button
              className={clsx(
                'h-12 compact:h-9 w-12 shadow-none p-0 flex items-center justify-center',
                isMetadataFilterBarOpen ? 'bg-bg-primary text-text-primary' : 'bg-transparent text-text-primary',
              )}
              onClick={toggleMetadataFilterBar}
              data-tooltip={t('library.metadataFilter.toggle')}
            >
              <ListFilter className="w-5 h-5" />
            </Button>
            <ViewOptionsDropdown
              libraryViewMode={props.libraryViewMode}
              onSelectAspectRatio={props.onThumbnailAspectRatioChange}
              onLibraryRefresh={props.onLibraryRefresh}
              setLibraryViewMode={props.setLibraryViewMode}
              thumbnailAspectRatio={props.thumbnailAspectRatio}
              thumbnailAspectRatioOptions={translatedThumbnailAspectRatioOptions}
              sortOptions={translatedSortOptions}
            />
            <Button
              className="h-12 compact:h-9 w-12 bg-transparent text-text-primary shadow-none p-0 flex items-center justify-center"
              onClick={() => setUI({ isSettingsOpen: true })}
              data-tooltip={t('library.splash.goToSettings')}
            >
              <Settings className="w-5 h-5" />
            </Button>
            {!props.isAndroid && (
              <Button
                className="h-12 compact:h-9 w-12 bg-transparent text-text-primary shadow-none p-0 flex items-center justify-center"
                onClick={props.onNavigateToCommunity}
                data-tooltip={t('library.tooltips.communityPresets')}
              >
                <Users className="w-5 h-5" />
              </Button>
            )}
            <Button
              className="h-12 compact:h-9 w-12 bg-transparent text-text-primary shadow-none p-0 flex items-center justify-center"
              onClick={props.onGoHome}
              data-tooltip={t('library.tooltips.goHome')}
            >
              <Home className="w-5 h-5" />
            </Button>
          </div>
        </div>
      </header>

      {isMetadataFilterBarOpen && <MetadataFilterBar />}
      <PublishBar />

      {props.imageList.length > 0 ? (
        libraryDisplayMode === LibraryDisplayMode.Cull ? (
          <CullingView {...props} />
        ) : (
          <LibraryGrid {...props} libraryDisplayMode={libraryDisplayMode} />
        )
      ) : props.isLoading ||
        props.isIndexing ||
        props.aiModelDownloadStatus ||
        props.importState.status === Status.Importing ? (
        <div className="flex-1 flex flex-col items-center justify-center" onContextMenu={props.onEmptyAreaContextMenu}>
          <Loader2 className="h-12 w-12 text-secondary animate-spin mb-4" />
          <Text variant={TextVariants.heading} color={TextColors.secondary}>
            {props.aiModelDownloadStatus
              ? t('library.status.downloading', { status: props.aiModelDownloadStatus })
              : props.isIndexing && props.indexingProgress.total > 0
                ? t('library.status.indexing', {
                    current: props.indexingProgress.current,
                    total: props.indexingProgress.total,
                  })
                : props.importState.status === Status.Importing &&
                    props.importState?.progress?.total &&
                    props.importState.progress.total > 0
                  ? t('library.status.importing', {
                      current: props.importState.progress?.current,
                      total: props.importState.progress?.total,
                    })
                  : t('library.status.processing')}
          </Text>
          <Text className="mt-2">{t('library.status.moment')}</Text>
        </div>
      ) : searchCriteria.tags.length > 0 || searchCriteria.text ? (
        <div
          className="flex-1 flex flex-col items-center justify-center text-text-secondary text-center"
          onContextMenu={props.onEmptyAreaContextMenu}
        >
          <Search className="h-12 w-12 text-secondary mb-4" />
          <Text variant={TextVariants.heading} color={TextColors.secondary}>
            {t('library.search.noResults')}
          </Text>
          <Text className="mt-2 max-w-sm">
            {t('library.search.noResultsDesc')}
            {!props.appSettings?.enableAiTagging && t('library.search.noResultsAiHint')}
          </Text>
        </div>
      ) : (
        <div className="flex-1 flex flex-col items-center justify-center" onContextMenu={props.onEmptyAreaContextMenu}>
          <SlidersHorizontal className="h-12 w-12 mb-4 text-text-secondary" />
          <Text>{t('library.filters.noMatch')}</Text>
        </div>
      )}
      {props.isAndroid && (
        <Button
          className="absolute bottom-18 right-8 h-12 w-12 bg-accent text-button-text shadow-lg p-0 flex items-center justify-center z-50 border border-border-color/50"
          onClick={(e) => {
            e.stopPropagation();
            props.onImportClick();
          }}
          data-tooltip={t('library.tooltips.importImages')}
        >
          <FolderInput className="w-6 h-6" />
        </Button>
      )}
    </div>
  );
}
