import { type PointerEvent as ReactPointerEvent, useState, useEffect, useCallback, useRef, useMemo } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ClerkProvider } from '@clerk/react';
import { ToastContainer, toast, Slide } from 'react-toastify';
import clsx from 'clsx';

import TitleBar, { useIsTitleBarShown } from './window/TitleBar';
import FolderTree from './components/panel/FolderTree';
import SettingsPanel from './components/panel/SettingsPanel';
import ExportPanel from './components/panel/right/ExportPanel';
import TaggingPanel from './components/panel/right/TaggingPanel';
import MetadataPanel from './components/panel/right/MetadataPanel';
import Resizer from './components/ui/Resizer';
import GlobalTooltip from './components/ui/GlobalTooltip';
import LightsOutVeil from './components/ui/LightsOutVeil';
import AppModals from './components/modals/AppModals';
import NewLibraryModal from './components/modals/NewLibraryModal';
import PublishDialogs from './components/modals/PublishDialogs';
import LibraryChooser from './components/LibraryChooser';

import EditorView from './components/views/EditorView';
import LibraryView from './components/views/LibraryView';
import LutStudioView from './components/lutStudio/LutStudioView';
import LutStudioPickBar from './components/lutStudio/LutStudioPickBar';

import { ContextMenuProvider } from './context/ContextMenuContext';
import { useSettingsStore } from './store/useSettingsStore';
import {
  DEFAULT_BOTTOM_PANEL_HEIGHT,
  DEFAULT_DEVELOP_LEFT_PANEL_WIDTH,
  DEFAULT_LEFT_PANEL_WIDTH,
  DEFAULT_RIGHT_PANEL_WIDTH,
  getLibraryPanel,
  LEFT_PANEL_TABS,
  useUIStore,
} from './store/useUIStore';
import { useLibraryStore } from './store/useLibraryStore';
import { useLutStudioStore } from './store/useLutStudioStore';
import { useLutStudioCloseGuard } from './hooks/useLutStudioCloseGuard';
import { canvasToolState, useEditorStore } from './store/useEditorStore';
import { useProcessStore } from './store/useProcessStore';
import { useShallow } from 'zustand/react/shallow';

import { useThumbnails } from './hooks/useThumbnails';
import { useFolderThumbnailPrefetch } from './hooks/useFolderThumbnailPrefetch';
import { ImageDimensions } from './hooks/useImageRenderSize';
import { useKeyboardShortcuts } from './hooks/useKeyboardShortcuts';
import { useMenuBar } from './hooks/useMenuBar';
import { useTauriListeners } from './hooks/useTauriListeners';
import { useImportCardWatcher } from './hooks/useImportCardWatcher';
import { useFileOperations } from './hooks/useFileOperations';
import { useAppContextMenus } from './hooks/useAppContextMenus';
import { useSortedLibrary } from './hooks/useSortedLibrary';
import { useAlbumPublishStatus } from './hooks/useAlbumPublishStatus';
import { useBackgroundActivity } from './hooks/useBackgroundActivity';
import { useLibraryActivityToast } from './hooks/useLibraryActivityToast';
import { useImagePreloader } from './hooks/useImagePreloader';
import { useAppNavigation } from './hooks/useAppNavigation';
import { useLibraryIndex } from './hooks/useLibraryIndex';
import { useLabelSetOffer } from './hooks/useLabelSetOffer';
import { useExternalEditSession } from './hooks/useExternalEditSession';
import ExternalEditBar from './components/ui/ExternalEditBar';
import { Status } from './components/ui/ExportImportProperties';

import { useEditorActions } from './hooks/useEditorActions';
import { useLibraryActions } from './hooks/useLibraryActions';
import { useProductivityActions } from './hooks/useProductivityActions';

import { useAppInitialization } from './hooks/useAppInitialization';
import { useAndroidBackHandler } from './hooks/useAndroidBackHandler';
import './i18n';

import {
  Album,
  Invokes,
  ImageFile,
  LibraryViewMode,
  Panel,
  Theme,
  Orientation,
  ThumbnailAspectRatio,
} from './components/ui/AppProperties';
import { findAlbum, getAlbumToExport, refreshPreviousImport } from './utils/albums';
import { refreshDuplicateResult } from './utils/duplicates';
import { findSmartAlbum } from './utils/smartAlbums';
import {
  ALBUM_VIEW_PREFIX,
  DUPLICATES_VIEW,
  FOLDERS_VIEW_PREFIX,
  KEYWORD_VIEW_PREFIX,
  PREVIOUS_IMPORT_VIEW,
  SMART_ALBUM_VIEW_PREFIX,
} from './utils/libraryViews';
import { clampUiState, readUiState, rememberUiState } from './utils/uiState';
import { restoreBrushSettings } from './utils/brushSettings';
import { TOAST_CLASS, TOAST_PROGRESS_CLASS } from './utils/progressToast';

import ImageProcessingManager from './components/managers/ImageProcessingManager';
import ImageLoaderManager from './components/managers/ImageLoaderManager';

const CLERK_PUBLISHABLE_KEY = 'pk_test_YnJpZWYtc2Vhc25haWwtMTIuY2xlcmsuYWNjb3VudHMuZGV2JA'; // local dev key

const insertChildrenIntoTree = (node: any, targetPath: string, newChildren: any[]): any => {
  if (!node) return null;

  if (node.path === targetPath) {
    const mergedChildren = newChildren.map((newChild: any) => {
      const existingChild = node.children?.find((c: any) => c.path === newChild.path);
      if (existingChild && existingChild.children && existingChild.children.length > 0) {
        return { ...newChild, children: existingChild.children };
      }
      return newChild;
    });
    return { ...node, children: mergedChildren };
  }

  if (node.children && node.children.length > 0) {
    return {
      ...node,
      children: node.children.map((child: any) => insertChildrenIntoTree(child, targetPath, newChildren)),
    };
  }

  return node;
};

function App() {
  const COMPACT_EDITOR_MAX_WIDTH = 900;

  const { appSettings, theme, osPlatform, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      theme: state.theme,
      osPlatform: state.osPlatform,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const {
    isFullScreen,
    isWindowFullScreen,
    isInstantTransition,
    isLayoutReady,
    uiVisibility,
    isLibraryExportPanelVisible,
    exportAlbumId,
    activeView,
    leftPanelWidth,
    rightPanelWidth,
    compactEditorPanelHeightOverride,
    activeRightPanel,
    isSettingsOpen,
    isLightsOut,
    setUI,
    setRightPanel,
    toggleLibraryPanel,
  } = useUIStore(
    useShallow((state) => ({
      isFullScreen: state.isFullScreen,
      isWindowFullScreen: state.isWindowFullScreen,
      isInstantTransition: state.isInstantTransition,
      isLayoutReady: state.isLayoutReady,
      uiVisibility: state.uiVisibility,
      isLibraryExportPanelVisible: state.isLibraryExportPanelVisible,
      exportAlbumId: state.exportAlbumId,
      activeView: state.activeView,
      leftPanelWidth: state.leftPanelWidth,
      rightPanelWidth: state.rightPanelWidth,
      compactEditorPanelHeightOverride: state.compactEditorPanelHeightOverride,
      activeRightPanel: state.activeRightPanel,
      isSettingsOpen: state.isSettingsOpen,
      isLightsOut: state.lightsOutMode !== 'off',
      setUI: state.setUI,
      setRightPanel: state.setRightPanel,
      toggleLibraryPanel: state.toggleLibraryPanel,
    })),
  );

  const { rootPaths, currentFolderPath, expandedFolders, multiSelectedPaths, setLibrary } = useLibraryStore(
    useShallow((state) => ({
      rootPaths: state.rootPaths,
      currentFolderPath: state.currentFolderPath,
      expandedFolders: state.expandedFolders,
      multiSelectedPaths: state.multiSelectedPaths,
      setLibrary: state.setLibrary,
    })),
  );
  // Album export lasts while its album is open and has photos.
  const exportPlainAlbum = useLibraryStore((state) =>
    exportAlbumId && exportAlbumId === state.activeAlbumId ? findAlbum(state.albumTree, exportAlbumId) : null,
  );
  const exportSmartAlbum = useLibraryStore((state) =>
    exportAlbumId && exportAlbumId === state.activeSmartAlbumId
      ? findSmartAlbum(state.smartAlbums, exportAlbumId)
      : null,
  );
  const openImageList = useLibraryStore((state) => state.imageList);
  // A smart album exports the photos its view lists.
  const exportAlbum = useMemo<Album | null>(
    () =>
      exportPlainAlbum ??
      (exportSmartAlbum && {
        type: 'album',
        id: exportSmartAlbum.id,
        name: exportSmartAlbum.name,
        images: openImageList.map((image) => image.path),
      }),
    [exportPlainAlbum, exportSmartAlbum, openImageList],
  );
  // The panel follows the open album (Plan item 123): it moves with the Library to another album, and goes back to
  // the album once nothing is selected; the Album | Selection switch exports the selection while there is one.
  const albumToExport = useLibraryStore((state) => getAlbumToExport(state));
  const hasSelection = multiSelectedPaths.length > 0;
  useEffect(() => {
    if (exportAlbumId && exportAlbumId !== albumToExport) {
      setUI({ exportAlbumId: isLibraryExportPanelVisible ? albumToExport : null });
    } else if (isLibraryExportPanelVisible && !exportAlbumId && !hasSelection && albumToExport) {
      setUI({ exportAlbumId: albumToExport });
    }
  }, [albumToExport, exportAlbumId, hasSelection, isLibraryExportPanelVisible, setUI]);

  const {
    selectedImage,
    activeMaskContainerId,
    activeAiPatchContainerId,
    hasRenderedFirstFrame,
    isPhotoHeld,
    setEditor,
  } = useEditorStore(
    useShallow((state) => ({
      selectedImage: state.selectedImage,
      activeMaskContainerId: state.activeMaskContainerId,
      activeAiPatchContainerId: state.activeAiPatchContainerId,
      hasRenderedFirstFrame: state.hasRenderedFirstFrame,
      isPhotoHeld: state.isPhotoHeld,
      setEditor: state.setEditor,
    })),
  );

  const { exportState, setExportState } = useProcessStore(
    useShallow((state) => ({
      exportState: state.exportState,
      setExportState: state.setExportState,
    })),
  );

  const defaultThumbnailSize = osPlatform === 'android' ? 160 : 240;

  const savedUiState = appSettings?.uiState;
  useEffect(() => {
    if (!savedUiState) return;
    const leftWidth = readUiState(savedUiState, 'leftPanelWidth');
    const developLeftWidth = readUiState(savedUiState, 'developLeftPanelWidth');
    const rightWidth = readUiState(savedUiState, 'rightPanelWidth');
    const filmstripHeight = readUiState(savedUiState, 'filmstripHeight');
    setUI({
      ...(leftWidth !== undefined ? { leftPanelWidth: leftWidth } : {}),
      ...(developLeftWidth !== undefined ? { developLeftPanelWidth: developLeftWidth } : {}),
      ...(rightWidth !== undefined ? { rightPanelWidth: rightWidth } : {}),
      ...(filmstripHeight !== undefined ? { bottomPanelHeight: filmstripHeight } : {}),
    });
  }, [savedUiState, setUI]);
  // Restored once: later saves only echo the brushes' own changes back (Plan item 111).
  const areBrushesRestoredRef = useRef(false);
  useEffect(() => {
    if (!savedUiState || areBrushesRestoredRef.current) return;
    areBrushesRestoredRef.current = true;
    restoreBrushSettings(savedUiState);
  }, [savedUiState]);
  const defaultLibraryViewMode = osPlatform === 'android' ? LibraryViewMode.Recursive : LibraryViewMode.Flat;

  const selectedImagePathRef = useRef<string | null>(null);
  useEffect(() => {
    selectedImagePathRef.current = selectedImage?.path ?? null;
  }, [selectedImage?.path]);

  const prevAdjustmentsRef = useRef<any>(null);

  const [viewportSize, setViewportSize] = useState<ImageDimensions>(() => {
    if (typeof window === 'undefined') {
      return { width: 0, height: 0 };
    }

    return {
      width: Math.round(window.visualViewport?.width ?? window.innerWidth),
      height: Math.round(window.visualViewport?.height ?? window.innerHeight),
    };
  });

  const isBackendReadyRef = useRef(true);
  const previewJobIdRef = useRef<number>(0);
  const latestRenderedJobIdRef = useRef<number>(0);
  const currentResRef = useRef<number>(1280);
  const cachedEditStateRef = useRef<any | null>(null);

  const [libraryViewMode, setLibraryViewMode] = useState<LibraryViewMode>(defaultLibraryViewMode);
  const [isResizing, setIsResizing] = useState(false);
  const [thumbnailSize, setThumbnailSize] = useState(defaultThumbnailSize);
  const [thumbnailAspectRatio, setThumbnailAspectRatio] = useState(ThumbnailAspectRatio.Cover);

  const { requestThumbnails, markGenerated, resetGenerated } = useThumbnails();

  const transformWrapperRef = useRef<any>(null);
  const preloadedDataRef = useRef<{
    cachedTrees?: Promise<Array<{ path: string }>>;
    trees?: Promise<any>;
    rootPaths?: string[];
  }>({});

  useAppInitialization({
    preloadedDataRef,
    thumbnailSize,
    setThumbnailSize,
    thumbnailAspectRatio,
    setThumbnailAspectRatio,
    libraryViewMode,
    setLibraryViewMode,
  });

  const isAndroid = osPlatform === 'android';
  const isTitleBarShown = useIsTitleBarShown();
  const isPortraitViewport = viewportSize.width > 0 && viewportSize.height > viewportSize.width;
  const isCompactPortrait =
    viewportSize.width > 0 && viewportSize.width <= COMPACT_EDITOR_MAX_WIDTH && isPortraitViewport;
  // Develop's left panel holds Looks and History except in compact portrait and on Android (Plan item 49);
  // one of those tabs open when the window becomes wide gives way to Adjustments.
  const hasDevelopLeftPanel = !isCompactPortrait && !isAndroid;
  useEffect(() => {
    setUI({ hasDevelopLeftPanel });
    const { activeRightPanel } = useUIStore.getState();
    if (hasDevelopLeftPanel && activeRightPanel && LEFT_PANEL_TABS.includes(activeRightPanel)) {
      setRightPanel(Panel.Adjustments);
    }
  }, [hasDevelopLeftPanel, setRightPanel, setUI]);

  const compactEditorPanelMinHeight = 220;
  const compactEditorPanelMaxHeight =
    viewportSize.height > 0
      ? Math.max(compactEditorPanelMinHeight, Math.min(Math.round(viewportSize.height * 0.85), 850))
      : 520;

  const getDynamicCompactPanelHeight = () => {
    const { originalSize, adjustments } = useEditorStore.getState();
    const halfScreenHeight = viewportSize.height > 0 ? Math.round(viewportSize.height * 0.5) : 340;

    if (!selectedImage || originalSize.width === 0 || originalSize.height === 0 || viewportSize.width === 0) {
      return halfScreenHeight;
    }
    let effectiveRatio = originalSize.width / originalSize.height;
    const orientationSteps = adjustments?.orientationSteps || 0;
    if (orientationSteps % 2 !== 0) {
      effectiveRatio = originalSize.height / originalSize.width;
    }
    if (adjustments?.aspectRatio && adjustments.aspectRatio > 0) {
      effectiveRatio = adjustments.aspectRatio;
    }
    const desiredImageHeight = viewportSize.width / effectiveRatio;
    const topUiEstimation = isTitleBarShown ? 110 : 60;
    const totalDesiredTopHeight = desiredImageHeight + topUiEstimation;
    const calculatedBottomHeight = Math.round(viewportSize.height - totalDesiredTopHeight);
    return Math.max(halfScreenHeight, calculatedBottomHeight);
  };

  const compactEditorPanelDefaultHeight = getDynamicCompactPanelHeight();
  const compactEditorPanelHeight = Math.max(
    compactEditorPanelMinHeight,
    Math.min(compactEditorPanelHeightOverride ?? compactEditorPanelDefaultHeight, compactEditorPanelMaxHeight),
  );
  const compactEditorPanelCollapsedHeight = 96;

  const { handleCopyAdjustments, handlePasteAdjustments, handleResetEdit, handleZoomChange } = useEditorActions();

  const navigationRefs = useMemo(
    () => ({
      transformWrapperRef,
      preloadedDataRef,
      cachedEditStateRef,
      selectedImagePathRef,
      isBackendReadyRef,
      latestRenderedJobIdRef,
      previewJobIdRef,
      currentResRef,
      prevAdjustmentsRef,
    }),
    [],
  );

  const {
    handleGoHome,
    handleBackToLibrary,
    handleImageSelect,
    handleSelectSubfolder,
    handleSelectFolders,
    handleSelectAlbum,
    handleSelectSmartAlbum,
    refreshSmartAlbumView,
    handleSelectPreviousImport,
    refreshPreviousImportView,
    handleSelectDuplicates,
    handleSelectKeyword,
    handleLeaveCollectionView,
    handleOpenFolder,
    handleOpenContainingFolder,
    handleGoToFolder,
    handleGoToPhoto,
    handleNavBack,
    handleNavForward,
    handleContinueSession,
  } = useAppNavigation({
    refs: navigationRefs,
  });

  useLibraryIndex();
  useLabelSetOffer();
  const libraryIndex = useLibraryStore((state) => state.libraryIndex);
  const smartAlbums = useLibraryStore((state) => state.smartAlbums);
  const albumTree = useLibraryStore((state) => state.albumTree);
  // An open smart album follows the index, its rules and the albums its In Album rules name.
  useEffect(() => {
    void refreshSmartAlbumView();
  }, [libraryIndex, smartAlbums, albumTree, refreshSmartAlbumView]);

  const {
    externalEditSession,
    isFinishing: isExternalEditFinishing,
    finishExternalEdit,
  } = useExternalEditSession(handleImageSelect, handleOpenContainingFolder);

  const {
    handleRate,
    handleClearSelection,
    handleLibraryImageSingleClick,
    handleImageClick,
    handleSetColorLabel,
    handleSetFlag,
    refreshAllFolderTrees,
    handleTogglePinFolder,
    handleCreateAlbumItem,
    handleRenameAlbumItem,
  } = useLibraryActions(handleImageSelect);

  useEffect(() => {
    const { setImageSelectHandler } = useUIStore.getState();
    setImageSelectHandler(handleImageSelect);
    return () => setImageSelectHandler(null);
  }, [handleImageSelect]);

  useEffect(() => {
    const { setKeywordSelectHandler } = useUIStore.getState();
    setKeywordSelectHandler((tags) => (tags.length > 0 ? void handleSelectKeyword(tags) : handleLeaveCollectionView()));
    return () => setKeywordSelectHandler(null);
  }, [handleSelectKeyword, handleLeaveCollectionView]);

  useEffect(() => {
    const { setCollectionLeaveHandler } = useUIStore.getState();
    setCollectionLeaveHandler(handleLeaveCollectionView);
    return () => setCollectionLeaveHandler(null);
  }, [handleLeaveCollectionView]);

  useEffect(() => {
    const { setDuplicatesSelectHandler } = useUIStore.getState();
    setDuplicatesSelectHandler(() => void handleSelectDuplicates());
    return () => setDuplicatesSelectHandler(null);
  }, [handleSelectDuplicates]);

  useAlbumPublishStatus();
  useBackgroundActivity();
  useLibraryActivityToast();
  const { displayList: sortedImageList, badges: groupBadgeInfo, sections } = useSortedLibrary();
  useFolderThumbnailPrefetch(sortedImageList);
  useImagePreloader(sortedImageList);

  const isLibraryGridShown = activeView === 'library' && !selectedImage;
  // LUT Studio keeps Develop and the Library mounted but hidden, so leaving it returns to them as they were.
  const isLutStudio = activeView === 'lutStudio';
  const isPickingLutStudioPhotos = useLutStudioStore((state) => state.photoPick !== null);
  useLutStudioCloseGuard();
  // Develop has its own Export panel, so the Library's right panels never show beside it.
  const libraryRightPanel =
    selectedImage || isLutStudio
      ? null
      : getLibraryPanel({ isLibraryExportPanelVisible, uiVisibility }, isLibraryGridShown);

  const handleLibraryRefresh = useCallback(async () => {
    // Deleting, renaming or moving photos changes Previous Import's and the duplicate groups' photos too.
    if (currentFolderPath === PREVIOUS_IMPORT_VIEW) {
      await handleSelectPreviousImport(true, true);
      return;
    }
    if (currentFolderPath === DUPLICATES_VIEW) {
      await handleSelectDuplicates(true, true);
      return;
    }
    void refreshPreviousImport();
    void refreshDuplicateResult();
    if (currentFolderPath) {
      if (currentFolderPath.startsWith(FOLDERS_VIEW_PREFIX)) {
        const { activeFolderPaths } = useLibraryStore.getState();
        if (activeFolderPaths.length > 0) await handleSelectFolders(activeFolderPaths, true, true);
      } else if (currentFolderPath.startsWith(KEYWORD_VIEW_PREFIX)) {
        const { activeKeywords } = useLibraryStore.getState();
        if (activeKeywords.length > 0) await handleSelectKeyword(activeKeywords, true, true);
      } else if (currentFolderPath.startsWith(SMART_ALBUM_VIEW_PREFIX)) {
        const { activeSmartAlbumId } = useLibraryStore.getState();
        if (activeSmartAlbumId) await handleSelectSmartAlbum(activeSmartAlbumId, true, true);
      } else if (currentFolderPath.startsWith(ALBUM_VIEW_PREFIX)) {
        const { activeAlbumId, albumTree } = useLibraryStore.getState();
        if (activeAlbumId) {
          const findObj = (nodes: any[]): any => {
            for (const n of nodes) {
              if (n.id === activeAlbumId) return n;
              if (n.type === 'group') {
                const f = findObj(n.children);
                if (f) return f;
              }
            }
            return null;
          };
          const album = findObj(albumTree);
          if (album) await handleSelectAlbum(album.id, album.name, album.images, true);
        }
      } else {
        await handleSelectSubfolder(currentFolderPath, false, undefined, false, true);
      }
    }
  }, [
    currentFolderPath,
    handleSelectSubfolder,
    handleSelectFolders,
    handleSelectAlbum,
    handleSelectSmartAlbum,
    handleSelectKeyword,
    handleSelectPreviousImport,
    handleSelectDuplicates,
  ]);

  const {
    executeDelete,
    handleDeleteSelected,
    handleDeleteRejected,
    handleCreateFolder,
    handleRenameFolder,
    handleSaveRename,
    handleRenameFiles,
    handleStartImport,
    handleImportClick,
    handlePasteFiles,
  } = useFileOperations(
    handleLibraryRefresh,
    refreshAllFolderTrees,
    handleImageSelect,
    handleBackToLibrary,
    sortedImageList,
  );

  const handleDropFiles = useCallback(
    async (sourcePaths: string[], destinationFolder: string) => {
      try {
        await invoke(Invokes.MoveFiles, { sourcePaths, destinationFolder });
        setLibrary({ libraryActivePath: null, multiSelectedPaths: [] });
        await Promise.all([handleLibraryRefresh(), refreshAllFolderTrees()]);
      } catch (error) {
        toast.error(`Failed to move files: ${error}`);
      }
    },
    [handleLibraryRefresh, refreshAllFolderTrees, setLibrary],
  );

  const handleDropFolders = useCallback(
    async (sourcePaths: string[], destinationFolder: string, copy: boolean) => {
      try {
        await invoke(copy ? Invokes.CopyFolders : Invokes.MoveFolders, { sourcePaths, destinationFolder });
        setLibrary({ selectedFolderPaths: [] });
        await refreshAllFolderTrees();

        const currentFolderWasMoved =
          !copy &&
          sourcePaths.some(
            (sourcePath) =>
              currentFolderPath === sourcePath ||
              currentFolderPath?.startsWith(`${sourcePath}${sourcePath.includes('\\') ? '\\' : '/'}`),
          );
        if (currentFolderWasMoved) {
          handleBackToLibrary();
        } else {
          await handleLibraryRefresh();
        }
      } catch (error) {
        toast.error(`Failed to ${copy ? 'copy' : 'move'} folder: ${error}`);
      }
    },
    [currentFolderPath, handleBackToLibrary, handleLibraryRefresh, refreshAllFolderTrees, setLibrary],
  );

  const {
    handleMergeCreateStackChange,
    handleMergeSettingsChange,
    handleSaveMerge,
    handleStartMerge,
    handleApplyDenoise,
    handleBatchDenoise,
    handleSaveDenoisedImage,
    handleSaveCollage,
  } = useProductivityActions(handleLibraryRefresh);

  const {
    handleEditorContextMenu,
    handleThumbnailContextMenu,
    handleFolderTreeContextMenu,
    handleAlbumTreeContextMenu,
    handleMainLibraryContextMenu,
    menuOptions,
    photoCommands,
    readXmpFromFolder,
    createSnapshotCopy,
  } = useAppContextMenus({
    handleImageSelect,
    handleBackToLibrary,
    handleSelectAlbum,
    handleSelectSmartAlbum,
    handleGoToFolder,
    handleLibraryRefresh,
    handleRenameFiles,
    handleImportClick,
    refreshAllFolderTrees,
    refreshImageList: handleLibraryRefresh,
    executeDelete,
    handleDeleteRejected,
    handleTogglePinFolder,
  });

  useImportCardWatcher();

  useTauriListeners({
    refreshAllFolderTrees,
    handleSelectSubfolder,
    handleSelectPreviousImport,
    refreshPreviousImportView,
    refreshImageList: handleLibraryRefresh,
    markGenerated,
    resetGenerated,
  });

  useAndroidBackHandler();

  const handleToggleFullScreen = useCallback(() => {
    const { zoom, selectedImage } = useEditorStore.getState();
    const currentlyZoomed = zoom > 1.01;
    setUI({ isInstantTransition: currentlyZoomed });

    if (isFullScreen) {
      setUI({ isFullScreen: false });
    } else {
      if (!selectedImage) return;
      setUI({ isFullScreen: true });
    }

    if (currentlyZoomed) {
      setTimeout(() => setUI({ isInstantTransition: false }), 100);
    }
  }, [isFullScreen, setUI]);

  useKeyboardShortcuts({
    sortedImageList,
    handleBackToLibrary,
    handleClearSelection,
    handleDeleteSelected,
    handleImageSelect,
    handleImportClick,
    handlePasteFiles,
    handleRenameFiles,
    handleToggleFullScreen,
    handleZoomChange,
    photoCommands,
  });

  const buildMenuOptions = useMenuBar({
    handleDeleteRejected,
    handleLibraryRefresh,
    libraryViewMode,
    menuOptions,
    photoCommands,
    readXmpFromFolder,
    setLibraryViewMode,
  });

  useEffect(() => {
    if (typeof window === 'undefined') return;

    const updateViewportSize = () => {
      const nextViewportSize = {
        width: Math.round(window.visualViewport?.width ?? window.innerWidth),
        height: Math.round(window.visualViewport?.height ?? window.innerHeight),
      };

      setViewportSize((prev) =>
        prev.width === nextViewportSize.width && prev.height === nextViewportSize.height ? prev : nextViewportSize,
      );
    };

    updateViewportSize();

    window.addEventListener('resize', updateViewportSize);
    window.addEventListener('orientationchange', updateViewportSize);
    window.visualViewport?.addEventListener('resize', updateViewportSize);

    return () => {
      window.removeEventListener('resize', updateViewportSize);
      window.removeEventListener('orientationchange', updateViewportSize);
      window.visualViewport?.removeEventListener('resize', updateViewportSize);
    };
  }, []);

  useEffect(() => {
    const handleGlobalContextMenu = (event: MouseEvent) => {
      event.preventDefault();
    };
    window.addEventListener('contextmenu', handleGlobalContextMenu);
    return () => window.removeEventListener('contextmenu', handleGlobalContextMenu);
  }, []);

  const isLightTheme = useMemo(() => [Theme.Light, Theme.Snow, Theme.Arctic].includes(theme as Theme), [theme]);

  useEffect(() => {
    if (
      (activeRightPanel !== Panel.Masks || !activeMaskContainerId) &&
      (activeRightPanel !== Panel.Ai || !activeAiPatchContainerId)
    ) {
      setEditor({ isMaskControlHovered: false });
    }
  }, [activeRightPanel, activeMaskContainerId, activeAiPatchContainerId, setEditor]);

  const aiConnectorAddress = appSettings?.aiConnectorAddress;
  useEffect(() => {
    // Without an address the backend always reports "not connected", so there is nothing to poll.
    if (!aiConnectorAddress) {
      setEditor({ isAIConnectorConnected: false });
      return;
    }
    const unlisten = listen('ai-connector-status-update', (event: any) => {
      setEditor({ isAIConnectorConnected: event.payload.connected });
    });
    invoke(Invokes.CheckAIConnectorStatus);
    const interval = setInterval(() => invoke(Invokes.CheckAIConnectorStatus), 10000);
    return () => {
      clearInterval(interval);
      unlisten.then((f) => f());
    };
  }, [aiConnectorAddress, setEditor]);

  const rememberPanelSize = (stateKey: string) => {
    const { leftPanelWidth, developLeftPanelWidth, rightPanelWidth, bottomPanelHeight } = useUIStore.getState();
    if (stateKey === 'left') rememberUiState({ leftPanelWidth });
    else if (stateKey === 'developLeft') rememberUiState({ developLeftPanelWidth });
    else if (stateKey === 'right') rememberUiState({ rightPanelWidth });
    else if (stateKey === 'bottom') rememberUiState({ filmstripHeight: bottomPanelHeight });
  };

  const createResizeHandler = (stateKey: string, startSize: number) => (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    setIsResizing(true);

    const pointerId = e.pointerId;
    const target = e.currentTarget;
    const startX = e.clientX;
    const startY = e.clientY;

    const previousTouchAction = document.documentElement.style.touchAction;
    const previousUserSelect = document.documentElement.style.userSelect;

    target.setPointerCapture?.(pointerId);
    document.documentElement.style.touchAction = 'none';
    document.documentElement.style.userSelect = 'none';

    const doDrag = (moveEvent: PointerEvent) => {
      if (moveEvent.pointerId !== pointerId) return;
      moveEvent.preventDefault();

      if (stateKey === 'left') {
        setUI({ leftPanelWidth: clampUiState('leftPanelWidth', startSize + (moveEvent.clientX - startX)) });
      } else if (stateKey === 'developLeft') {
        setUI({
          developLeftPanelWidth: clampUiState('developLeftPanelWidth', startSize + (moveEvent.clientX - startX)),
        });
      } else if (stateKey === 'right') {
        setUI({ rightPanelWidth: clampUiState('rightPanelWidth', startSize - (moveEvent.clientX - startX)) });
      } else if (stateKey === 'bottom') {
        setUI({ bottomPanelHeight: clampUiState('filmstripHeight', startSize - (moveEvent.clientY - startY)) });
      } else if (stateKey === 'compact') {
        setUI({
          compactEditorPanelHeightOverride: Math.round(
            Math.max(
              compactEditorPanelMinHeight,
              Math.min(startSize - (moveEvent.clientY - startY), compactEditorPanelMaxHeight),
            ),
          ),
        });
      }
    };

    const stopDrag = (upEvent: PointerEvent) => {
      if (upEvent.pointerId !== pointerId) return;
      if (target.hasPointerCapture?.(pointerId)) target.releasePointerCapture(pointerId);

      document.documentElement.style.cursor = '';
      document.documentElement.style.touchAction = previousTouchAction;
      document.documentElement.style.userSelect = previousUserSelect;

      window.removeEventListener('pointermove', doDrag);
      window.removeEventListener('pointerup', stopDrag);
      window.removeEventListener('pointercancel', stopDrag);
      setIsResizing(false);
      rememberPanelSize(stateKey);
    };
    document.documentElement.style.cursor =
      stateKey === 'bottom' || stateKey === 'compact' ? 'row-resize' : 'col-resize';

    window.addEventListener('pointermove', doDrag, { passive: false });
    window.addEventListener('pointerup', stopDrag);
    window.addEventListener('pointercancel', stopDrag);
  };

  const createResizeResetHandler = (stateKey: string) => () => {
    if (stateKey === 'left') {
      setUI((state) => ({
        leftPanelWidth: DEFAULT_LEFT_PANEL_WIDTH,
        uiVisibility: { ...state.uiVisibility, folderTree: true },
      }));
    } else if (stateKey === 'developLeft') {
      setUI((state) => ({
        developLeftPanelWidth: DEFAULT_DEVELOP_LEFT_PANEL_WIDTH,
        uiVisibility: { ...state.uiVisibility, developLeftPanel: true },
      }));
    } else if (stateKey === 'right') {
      setUI({ rightPanelWidth: DEFAULT_RIGHT_PANEL_WIDTH });
    } else if (stateKey === 'bottom') {
      setUI((state) => ({
        bottomPanelHeight: DEFAULT_BOTTOM_PANEL_HEIGHT,
        uiVisibility: { ...state.uiVisibility, filmstrip: true },
      }));
    } else if (stateKey === 'compact') {
      setUI({ compactEditorPanelHeightOverride: null });
    }
    rememberPanelSize(stateKey);
  };

  useEffect(() => {
    const appWindow = getCurrentWindow();
    const checkFullscreen = async () => {
      setUI({ isWindowFullScreen: await appWindow.isFullscreen() });
    };
    checkFullscreen();
    const unlistenPromise = appWindow.onResized(checkFullscreen);
    return () => {
      unlistenPromise.then((unlisten: any) => unlisten());
    };
  }, [setUI]);

  const handleRightPanelSelect = useCallback(
    (panelId: Panel) => {
      setRightPanel(panelId);
      setEditor({ activeMaskId: null, activeAiSubMaskId: null, ...canvasToolState() });
    },
    [setRightPanel, setEditor],
  );

  const handleToggleFolder = useCallback(
    async (path: string) => {
      const isExpanding = !expandedFolders.has(path);
      setLibrary((state) => {
        const newSet = new Set(state.expandedFolders);
        if (isExpanding) {
          newSet.add(path);
        } else {
          newSet.delete(path);
        }
        return { expandedFolders: newSet };
      });
      if (!isExpanding) return;
      try {
        const showCounts = appSettings?.enableFolderImageCounts ?? false;
        const newChildren: any[] = await invoke(Invokes.GetFolderChildren, {
          path,
          showImageCounts: showCounts,
          hideEmptyFolders: appSettings?.hideEmptyFolders ?? false,
        });
        setLibrary((state) => ({
          folderTrees: state.folderTrees.map((t: any) => insertChildrenIntoTree(t, path, newChildren)),
        }));
        setLibrary((state) => ({
          pinnedFolderTrees: state.pinnedFolderTrees.map((tree) => insertChildrenIntoTree(tree, path, newChildren)),
        }));
      } catch (err) {
        toast.error(`Failed to load folder: ${err}`);
      }
    },
    [expandedFolders, appSettings?.enableFolderImageCounts, appSettings?.hideEmptyFolders, setLibrary],
  );

  const hasRoots = rootPaths && rootPaths.length > 0;
  const hasMainContent = hasRoots || !!selectedImage;

  const renderFolderTree = () => {
    if (!hasRoots) return null;
    // Develop has its own left panel (Plan item 49): the tree folds away there but stays mounted, keeping its
    // search, scroll position and loaded albums for the return to the Library.
    const isFolded = isFullScreen || Boolean(selectedImage);

    return (
      <div
        className={clsx(
          'flex h-full overflow-hidden shrink-0',
          !isResizing && !isInstantTransition && 'transition-all duration-300 ease-in-out',
        )}
        inert={Boolean(selectedImage)}
        style={{
          maxWidth: isFolded ? '0px' : '1000px',
          opacity: isFolded ? 0 : 1,
        }}
      >
        <FolderTree
          isResizing={isResizing}
          isVisible={uiVisibility.folderTree}
          onContextMenu={handleFolderTreeContextMenu}
          onAlbumContextMenu={handleAlbumTreeContextMenu}
          onSelectAlbum={handleSelectAlbum}
          onSelectSmartAlbum={(smartAlbumId) => void handleSelectSmartAlbum(smartAlbumId)}
          onSelectPreviousImport={() => void handleSelectPreviousImport()}
          onSelectDuplicates={() => void handleSelectDuplicates()}
          onFoldersSelect={(paths) => void handleSelectFolders(paths)}
          onToggleFolder={handleToggleFolder}
          onOpenFolder={handleOpenFolder}
          onNavBack={handleNavBack}
          onNavForward={handleNavForward}
          onDropFiles={handleDropFiles}
          onDropFolders={handleDropFolders}
          setIsVisible={(value: boolean) =>
            setUI((state) => ({ uiVisibility: { ...state.uiVisibility, folderTree: value } }))
          }
          style={{ width: uiVisibility.folderTree ? `${leftPanelWidth}px` : '32px' }}
          isInstantTransition={isInstantTransition}
        />
        <Resizer
          direction={Orientation.Vertical}
          onMouseDown={createResizeHandler('left', leftPanelWidth)}
          onDoubleClick={createResizeResetHandler('left')}
        />
      </div>
    );
  };

  const shouldHideFolderTree = isAndroid;
  // A photo held on the native display while the next one renders must stay visible through the window too.
  // LUT Studio covers the display: the window stays opaque while it is shown.
  const isWgpuActive =
    !isLutStudio &&
    ((appSettings?.useWgpuRenderer !== false && selectedImage?.isReady && hasRenderedFirstFrame) || isPhotoHeld);
  // Lights Out squares the window so its corners darken with the screen covers.
  const useMacWindowShell =
    osPlatform === 'macos' && !appSettings?.decorations && !isWindowFullScreen && !isFullScreen && !isLightsOut;

  return (
    <>
      <ImageProcessingManager
        transformWrapperRef={transformWrapperRef}
        prevAdjustmentsRef={prevAdjustmentsRef}
        previewJobIdRef={previewJobIdRef}
        latestRenderedJobIdRef={latestRenderedJobIdRef}
        currentResRef={currentResRef}
      />
      <ImageLoaderManager cachedEditStateRef={cachedEditStateRef} prevAdjustmentsRef={prevAdjustmentsRef} />
      <div
        className={clsx(
          'relative flex flex-col h-screen font-sans text-text-primary overflow-hidden select-none',
          useMacWindowShell && 'macos-window-shell',
          isWgpuActive ? 'bg-transparent' : 'bg-bg-primary',
        )}
      >
        <div
          className={clsx(
            'shrink-0 overflow-hidden z-50',
            !isInstantTransition && 'transition-all duration-300 ease-in-out',
            isFullScreen ? 'max-h-0 opacity-0 pointer-events-none' : 'max-h-[60px] opacity-100',
          )}
        >
          {isTitleBarShown && <TitleBar buildMenuOptions={buildMenuOptions} />}
        </div>
        <div
          className={clsx(
            'flex-1 flex flex-col min-h-0',
            isLayoutReady && hasMainContent && !isInstantTransition && 'transition-all duration-300 ease-in-out',
            [hasMainContent && (isFullScreen ? 'p-0 gap-0' : 'p-2 gap-2')],
          )}
        >
          <div className="flex flex-row grow h-full min-h-0">
            {!shouldHideFolderTree && !isLutStudio && renderFolderTree()}
            <div className="relative flex-1 flex flex-col min-w-0">
              {isPickingLutStudioPhotos && isLibraryGridShown && <LutStudioPickBar />}
              {isLutStudio && (
                <LutStudioView requestThumbnails={requestThumbnails} thumbnailAspectRatio={thumbnailAspectRatio} />
              )}
              {selectedImage && externalEditSession && !isLutStudio && (
                <ExternalEditBar
                  session={externalEditSession}
                  isFinishing={isExternalEditFinishing}
                  errorMessage={exportState.status === Status.Error ? exportState.errorMessage : ''}
                  onDone={finishExternalEdit}
                />
              )}
              <div className={isLutStudio ? 'hidden' : 'contents'}>
                {selectedImage ? (
                  <EditorView
                    transformWrapperRef={transformWrapperRef}
                    isResizing={isResizing}
                    isCompactPortrait={isCompactPortrait}
                    isAndroid={isAndroid}
                    hasDevelopLeftPanel={hasDevelopLeftPanel}
                    compactEditorPanelHeight={compactEditorPanelHeight}
                    compactEditorPanelCollapsedHeight={compactEditorPanelCollapsedHeight}
                    thumbnailAspectRatio={thumbnailAspectRatio}
                    sortedImageList={sortedImageList}
                    groupBadgeInfo={groupBadgeInfo}
                    createResizeHandler={createResizeHandler}
                    createResizeResetHandler={createResizeResetHandler}
                    handleBackToLibrary={handleBackToLibrary}
                    handleGoToPhoto={handleGoToPhoto}
                    handleEditorContextMenu={handleEditorContextMenu}
                    createSnapshotCopy={createSnapshotCopy}
                    handleThumbnailContextMenu={handleThumbnailContextMenu}
                    handleImageClick={handleImageClick}
                    handleLibraryRefresh={handleLibraryRefresh}
                    handleClearSelection={handleClearSelection}
                    handleCopyAdjustments={handleCopyAdjustments}
                    handlePasteAdjustments={handlePasteAdjustments}
                    handleResetEdit={handleResetEdit}
                    handleRate={handleRate}
                    handleSetFlag={handleSetFlag}
                    handleSetColorLabel={handleSetColorLabel}
                    handleDeleteRejected={handleDeleteRejected}
                    handleZoomChange={handleZoomChange}
                    handleRightPanelSelect={handleRightPanelSelect}
                    requestThumbnails={requestThumbnails}
                  />
                ) : (
                  <LibraryView
                    sortedImageList={sortedImageList}
                    groupBadgeInfo={groupBadgeInfo}
                    sections={sections}
                    thumbnailSize={thumbnailSize}
                    thumbnailAspectRatio={thumbnailAspectRatio}
                    libraryViewMode={libraryViewMode}
                    isAndroid={isAndroid}
                    setThumbnailSize={setThumbnailSize}
                    setThumbnailAspectRatio={setThumbnailAspectRatio}
                    setLibraryViewMode={setLibraryViewMode}
                    handleClearSelection={handleClearSelection}
                    handleLibraryImageSingleClick={handleLibraryImageSingleClick}
                    handleImageSelect={handleImageSelect}
                    handleRate={handleRate}
                    handleSetFlag={handleSetFlag}
                    handleSetColorLabel={handleSetColorLabel}
                    handleDeleteRejected={handleDeleteRejected}
                    handleThumbnailContextMenu={handleThumbnailContextMenu}
                    handleMainLibraryContextMenu={handleMainLibraryContextMenu}
                    handleContinueSession={handleContinueSession}
                    handleGoHome={handleGoHome}
                    handleOpenFolder={handleOpenFolder}
                    handleImportClick={handleImportClick}
                    handleLibraryRefresh={handleLibraryRefresh}
                    handleCopyAdjustments={handleCopyAdjustments}
                    handlePasteAdjustments={handlePasteAdjustments}
                    requestThumbnails={requestThumbnails}
                  />
                )}
              </div>
              {isSettingsOpen && appSettings && hasRoots && (
                <div className="absolute inset-0 z-50 flex bg-bg-secondary rounded-lg">
                  <div className="w-full h-full flex flex-col p-4 lg:p-8 overflow-y-auto custom-scrollbar">
                    <SettingsPanel
                      appSettings={appSettings}
                      onBack={() => setUI({ isSettingsOpen: false })}
                      onLibraryRefresh={handleLibraryRefresh}
                      onSettingsChange={handleSettingsChange}
                      rootPaths={rootPaths}
                    />
                  </div>
                </div>
              )}
            </div>
            {libraryRightPanel && (
              <Resizer
                direction={Orientation.Vertical}
                onMouseDown={createResizeHandler('right', rightPanelWidth)}
                onDoubleClick={createResizeResetHandler('right')}
              />
            )}
            <div
              className={clsx(
                'shrink-0 overflow-hidden',
                !isResizing && !isInstantTransition && 'transition-all duration-300 ease-in-out',
              )}
              style={{ width: libraryRightPanel && !isFullScreen ? `${rightPanelWidth}px` : '0px' }}
            >
              {libraryRightPanel === 'metadata' && (
                <div className="h-full bg-bg-secondary rounded-lg">
                  <MetadataPanel onClose={() => toggleLibraryPanel('metadata')} onGoToPhoto={handleGoToPhoto} />
                </div>
              )}
              {libraryRightPanel === 'tagging' && (
                <div className="h-full bg-bg-secondary rounded-lg">
                  <TaggingPanel onClose={() => toggleLibraryPanel('tagging')} />
                </div>
              )}
              {/* Kept mounted so the export settings survive switching panels. */}
              <div className={clsx('h-full', libraryRightPanel !== 'export' && 'hidden')}>
                <ExportPanel
                  album={exportAlbum}
                  canPublishAlbum={!exportSmartAlbum}
                  exportState={exportState}
                  multiSelectedPaths={multiSelectedPaths}
                  selectedImage={null}
                  setExportState={setExportState}
                  appSettings={appSettings}
                  onSettingsChange={handleSettingsChange}
                  rootPaths={rootPaths}
                  isVisible={libraryRightPanel === 'export'}
                  onClose={() => setUI({ isLibraryExportPanelVisible: false })}
                />
              </div>
            </div>
          </div>
        </div>
        <LightsOutVeil />
        <AppModals
          handleImageSelect={handleImageSelect}
          handleMergeCreateStackChange={handleMergeCreateStackChange}
          handleMergeSettingsChange={handleMergeSettingsChange}
          handleSaveMerge={handleSaveMerge}
          handleStartMerge={handleStartMerge}
          refreshImageList={handleLibraryRefresh}
          handleApplyDenoise={handleApplyDenoise}
          handleBatchDenoise={handleBatchDenoise}
          handleSaveDenoisedImage={handleSaveDenoisedImage}
          handleCreateFolder={handleCreateFolder}
          handleRenameFolder={handleRenameFolder}
          handleSaveRename={handleSaveRename}
          handleStartImport={handleStartImport}
          handleSelectFolder={(path) => handleSelectSubfolder(path)}
          handleSetColorLabel={handleSetColorLabel}
          handleRate={handleRate}
          executeDelete={executeDelete}
          handleSaveCollage={handleSaveCollage}
          handleCreateAlbumItem={handleCreateAlbumItem}
          handleRenameAlbumItem={handleRenameAlbumItem}
        />
        <PublishDialogs />
        <LibraryChooser />
        <NewLibraryModal />
        <ToastContainer
          position="bottom-right"
          autoClose={5000}
          hideProgressBar={false}
          newestOnTop
          closeOnClick
          rtl={false}
          pauseOnFocusLoss
          draggable={false}
          pauseOnHover
          theme={isLightTheme ? 'light' : 'dark'}
          transition={Slide}
          toastClassName={TOAST_CLASS}
          progressClassName={TOAST_PROGRESS_CLASS}
        />
      </div>
    </>
  );
}

const AppWrapper = () => (
  <ClerkProvider publishableKey={CLERK_PUBLISHABLE_KEY} routerPush={(to) => {}} routerReplace={(to) => {}}>
    <ContextMenuProvider>
      <App />
      <GlobalTooltip />
    </ContextMenuProvider>
  </ClerkProvider>
);

export default AppWrapper;
