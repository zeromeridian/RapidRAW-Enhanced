import { ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Aperture,
  Check,
  ChevronDown,
  ChevronsRight,
  ChevronUp,
  ClipboardPaste,
  Clock,
  Copy,
  CopyPlus,
  FileImage,
  FileStack,
  Film,
  Images,
  LayoutTemplate,
  Layers,
  PencilSparkles,
  ListCollapse,
  RotateCcw,
  Settings,
  SlidersHorizontal,
  SquaresUnite,
  Star,
  Trash2,
  Ungroup,
  Users,
  SwatchBook,
  Wand2,
} from 'lucide-react';
import clsx from 'clsx';
import { motion, AnimatePresence } from 'framer-motion';
import { useShallow } from 'zustand/react/shallow';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';

import Filmstrip from './Filmstrip';
import {
  AlbumItem,
  GLOBAL_KEYS,
  ImageFile,
  Invokes,
  LibraryDisplayMode,
  MAX_THUMBNAIL_SIZE,
  MIN_THUMBNAIL_SIZE,
  SelectedImage,
  THUMBNAIL_SIZE_STEP,
  ThumbnailAspectRatio,
} from '../ui/AppProperties';
import Text from '../ui/Text';
import { getZoomPixelSize, useEditorStore } from '../../store/useEditorStore';
import { useLibraryStore } from '../../store/useLibraryStore';
import { useUIStore } from '../../store/useUIStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import { storedColorLabel } from '../../utils/colorLabels';
import { useColorLabels } from '../../hooks/useColorLabels';
import CustomLabelChip from '../ui/CustomLabelChip';
import { applyBatchEditToPaths } from '../../hooks/useEditorActions';
import { runShortcutAction } from '../../hooks/useKeyboardShortcuts';
import { findImageStack, findToggleTargetStack, unstackImagePaths } from '../../utils/imageStacks';
import {
  getStackTargetPath,
  keepPairSide,
  moveImageToStackTop,
  openCaptureTimeStackModal,
  openStackByNameModal,
  saveImageStacks,
  stackImages,
  toggleStacksOfPaths,
} from '../../hooks/useLibraryActions';
import { autoStackCreatedImages } from '../../utils/autoStacking';
import { getEnabledCopySuffix } from '../../utils/outputNaming';
import { createdFromHistoryLabel } from '../../utils/editHistory';
import { GroupBadgeInfo } from '../../utils/imageGrouping';
import { getImageFlag, getRejectedPathsForLoadedFolder, ImageFlag } from '../../utils/imageFlags';
import { ImageFlagIcon } from '../ui/ImageFlagBadge';
import { TOOLBAR_ICON_SIZE, ToolbarDivider } from '../ui/Toolbar';
import { LibraryFilterControls } from './LibraryFilterControls';
import { SidePanelToggles } from './SidePanelToggles';
import { useIsTitleBarShown } from '../../window/TitleBar';
import {
  COLOR_TOOLBAR_IDS,
  COLOR_TOOLBAR_ID_OF_SLOT,
  CONTEXT_LAYOUTS,
  COPY_TOOLBAR_IDS,
  FILTER_TOOLBAR_IDS,
  FLAG_TOOLBAR_IDS,
  PRODUCTIVITY_TOOLBAR_IDS,
  SETTINGS_TOOLBAR_IDS,
  STACK_TOOLBAR_IDS,
  TITLE_BAR_TOOLBAR_IDS,
  copyLayoutToAllContexts,
  getToolbarContext,
  isContextToolbarItemShown,
  isSharedToolbarItemShown,
  resetContextLayout,
} from '../../utils/toolbarContexts';

interface BottomBarProps {
  filmstripHeight?: number;
  imageList?: Array<ImageFile>;
  imageRatings?: Record<string, number> | null;
  isCopied: boolean;
  isCopyDisabled: boolean;
  isFilmstripVisible?: boolean;
  isLibraryView?: boolean;
  isLoading?: boolean;
  isPasted: boolean;
  isPasteDisabled: boolean;
  isRatingDisabled?: boolean;
  isResetDisabled?: boolean;
  isResizing?: boolean;
  multiSelectedPaths?: Array<string>;
  onClearSelection?(): void;
  onContextMenu?(event: any, path: string): void;
  onCopy(): void;
  onDeleteRejected?(): void;
  onFlag(flag: ImageFlag): void;
  onSetColorLabel(color: string | null, paths?: string[]): Promise<void>;
  onImageSelect?(path: string, event: any): void;
  onLibraryRefresh?(): Promise<void>;
  onOpenCopyPasteSettings?(): void;
  onRequestThumbnails?(paths: string[]): void;
  onThumbnailSizeChange?(size: number): void;
  onPaste(): void;
  onRate(rate: number): void;
  onReset?(): void;
  onZoomChange?(zoomValue: number, fitToWindow?: boolean): void;
  rating: number;
  selectedImage?: SelectedImage;
  setIsFilmstripVisible?(isVisible: boolean): void;
  showFilmstrip?: boolean;
  showZoomControls?: boolean;
  thumbnailAspectRatio: ThumbnailAspectRatio;
  thumbnailSize?: number;
  totalImages?: number;
  groupBadgeInfo?: Map<string, GroupBadgeInfo> | null;
}

interface StarRatingProps {
  disabled: boolean;
  onRate(rate: number): void;
  rating: number;
}

/** One group of the bar's left side; groups of one cluster sit closer together around their divider. */
interface ToolbarGroup {
  cluster?: 'actions';
  id: string;
  node: ReactNode;
}

const StarRating = ({ rating, onRate, disabled }: StarRatingProps) => {
  const { t } = useTranslation();

  return (
    <div className={clsx('flex items-center gap-1', disabled && 'cursor-not-allowed')}>
      {[...Array(5)].map((_, index: number) => {
        const starValue = index + 1;
        return (
          <button
            className="disabled:cursor-not-allowed"
            disabled={disabled}
            key={starValue}
            onClick={() => !disabled && onRate(starValue === rating ? 0 : starValue)}
            data-tooltip={
              disabled
                ? t('ui.bottomBar.tooltips.selectToRate')
                : t('ui.bottomBar.tooltips.rateStars', { count: starValue })
            }
          >
            <Star
              size={TOOLBAR_ICON_SIZE}
              className={clsx(
                'transition-colors duration-150',
                disabled
                  ? 'text-text-secondary opacity-40'
                  : starValue <= rating
                    ? 'fill-accent text-accent'
                    : 'text-text-secondary hover:text-accent',
              )}
            />
          </button>
        );
      })}
    </div>
  );
};

export default function BottomBar({
  filmstripHeight,
  imageList = [],
  imageRatings,
  isCopied,
  isCopyDisabled,
  isFilmstripVisible,
  isLibraryView = false,
  isLoading = false,
  isPasted,
  isPasteDisabled,
  isRatingDisabled = false,
  isResetDisabled = false,
  isResizing,
  multiSelectedPaths = [],
  onClearSelection,
  onContextMenu,
  onCopy,
  onDeleteRejected,
  onFlag,
  onSetColorLabel,
  onImageSelect,
  onLibraryRefresh,
  onOpenCopyPasteSettings,
  onRequestThumbnails,
  onThumbnailSizeChange,
  onPaste,
  onRate,
  onReset,
  onZoomChange = () => {},
  rating,
  selectedImage,
  setIsFilmstripVisible,
  showFilmstrip = true,
  showZoomControls = true,
  thumbnailAspectRatio,
  thumbnailSize,
  totalImages,
  groupBadgeInfo,
}: BottomBarProps) {
  const { t } = useTranslation();
  const colorLabels = useColorLabels();
  const { displaySize, zoomPixelWidth } = useEditorStore(
    useShallow((state) => ({
      displaySize: state.displaySize,
      zoomPixelWidth: getZoomPixelSize(state).width,
    })),
  );

  const [isEditingPercent, setIsEditingPercent] = useState(false);
  const [percentInputValue, setPercentInputValue] = useState('');
  const isDraggingSlider = useRef(false);
  const [isZoomActive, setIsZoomActive] = useState(false);

  const percentInputRef = useRef<HTMLInputElement>(null);
  const [isZoomLabelHovered, setIsZoomLabelHovered] = useState(false);
  const isZoomReady = !isLoading && zoomPixelWidth > 0 && displaySize && displaySize.width > 0;

  const currentOriginalPercent = isZoomReady
    ? (displaySize.width * (typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1)) / zoomPixelWidth
    : 1.0;

  const [latchedSliderValue, setLatchedSliderValue] = useState(1.0);
  const [latchedDisplayPercent, setLatchedDisplayPercent] = useState(100);

  const numSelected = multiSelectedPaths.length;
  const total = totalImages ?? 0;
  const showSelectionCounter = numSelected > 1;

  const [isCustomizeOpen, setIsCustomizeOpen] = useState(false);
  const customizeRef = useRef<HTMLDivElement>(null);
  const [isMoreOpen, setIsMoreOpen] = useState(false);
  const moreRef = useRef<HTMLDivElement>(null);
  const groupsRef = useRef<HTMLDivElement>(null);
  const [overflowGroupIds, setOverflowGroupIds] = useState<string[]>([]);

  // A group that has wrapped below the first row does not fit the bar.
  const measureOverflow = useCallback(() => {
    const container = groupsRef.current;
    if (!container) return;
    const groups = Array.from(container.children) as HTMLElement[];
    const firstRowTop = groups[0]?.offsetTop ?? 0;
    const ids = groups.filter((group) => group.offsetTop > firstRowTop).map((group) => group.dataset.groupId ?? '');
    setOverflowGroupIds((previous) => (previous.join() === ids.join() ? previous : ids));
    if (ids.length === 0) setIsMoreOpen(false);
  }, []);

  // After every render (groups shown or hidden, counts changed) and whenever the bar's width changes.
  useLayoutEffect(measureOverflow);
  useLayoutEffect(() => {
    const container = groupsRef.current;
    if (!container) return;
    const observer = new ResizeObserver(measureOverflow);
    observer.observe(container);
    return () => observer.disconnect();
  }, [measureOverflow]);
  const { libraryActivePath, allLibraryImages, currentFolderPath, selectedFolderPaths, setLibrary } = useLibraryStore(
    useShallow((state) => ({
      libraryActivePath: state.libraryActivePath,
      allLibraryImages: state.imageList,
      currentFolderPath: state.currentFolderPath,
      selectedFolderPaths: state.selectedFolderPaths,
      setLibrary: state.setLibrary,
    })),
  );
  const setUI = useUIStore((state) => state.setUI);
  const isToolbarShown = useUIStore((state) => state.uiVisibility.bottomToolbar);
  const isTitleBarShown = useIsTitleBarShown();
  const rootRef = useRef<HTMLDivElement>(null);

  // Publish where the main pane sits so the title bar can align Quick Filter and Select by with it.
  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const publishInset = () => {
      const { left, right } = root.getBoundingClientRect();
      setUI({ mainPaneBounds: { left, right } });
    };
    publishInset();
    const observer = new ResizeObserver(publishInset);
    observer.observe(root);
    window.addEventListener('resize', publishInset);
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', publishInset);
      setUI({ mainPaneBounds: null });
    };
  }, [setUI]);
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const activeRightPanel = useUIStore((state) => state.activeRightPanel);
  const compareView = useEditorStore((state) => state.compareView);
  const toolbarVisibility = appSettings?.bottomToolbarVisibility;
  const toolbarProfiles = appSettings?.bottomToolbarProfiles;
  const isContextToolbar = appSettings?.contextToolbar ?? false;
  const toolbarContext = getToolbarContext({
    isLibraryView,
    libraryDisplayMode: appSettings?.libraryDisplayMode ?? LibraryDisplayMode.Grid,
    activeRightPanel,
    compareView,
  });
  // With a title bar, Quick Filter, Select by and the panel switches sit there under one setting.
  const isContextItem = (id: string) => isContextToolbar && !(isTitleBarShown && TITLE_BAR_TOOLBAR_IDS.includes(id));
  const isToolbarItemTicked = (id: string) =>
    isContextItem(id)
      ? isContextToolbarItemShown(
          { bottomToolbarVisibility: toolbarVisibility, bottomToolbarProfiles: toolbarProfiles },
          toolbarContext,
          id,
        )
      : isSharedToolbarItemShown(toolbarVisibility, id);
  const toggleToolbarItem = (id: string) => {
    if (!appSettings) return;
    const isShown = !isToolbarItemTicked(id);
    handleSettingsChange(
      isContextItem(id)
        ? {
            ...appSettings,
            bottomToolbarProfiles: {
              ...toolbarProfiles,
              [toolbarContext]: { ...toolbarProfiles?.[toolbarContext], [id]: isShown },
            },
          }
        : { ...appSettings, bottomToolbarVisibility: { ...toolbarVisibility, [id]: isShown } },
    );
  };
  const saveToolbarProfiles = (bottomToolbarProfiles: typeof toolbarProfiles) => {
    if (appSettings) handleSettingsChange({ ...appSettings, bottomToolbarProfiles });
  };
  const productivityPaths =
    selectedFolderPaths.length > 0
      ? []
      : multiSelectedPaths.length > 0
        ? multiSelectedPaths
        : selectedImage?.path
          ? [selectedImage.path]
          : libraryActivePath
            ? [libraryActivePath]
            : [];
  const productivityCount = productivityPaths.length;
  const firstProductivityImage =
    imageList.find((image) => image.path === productivityPaths[0]) ||
    allLibraryImages.find((image) => image.path === productivityPaths[0]);
  const selectedColors = productivityPaths.map((path) => {
    const image =
      imageList.find((candidate) => candidate.path === path) ||
      allLibraryImages.find((candidate) => candidate.path === path);
    return storedColorLabel(image?.tags);
  });
  const activeColor: string | null | undefined =
    selectedColors.length > 0 && selectedColors.every((color) => color === selectedColors[0])
      ? selectedColors[0]
      : undefined;
  // A Custom label every selected photo shares shows as a white chip beside the colours.
  const activeCustomLabel = activeColor ? colorLabels.labelOf(firstProductivityImage?.tags) : null;
  const activeFlag = getImageFlag(firstProductivityImage?.tags);
  const rejectedInCurrentFolder = getRejectedPathsForLoadedFolder(allLibraryImages, currentFolderPath);
  const imageStacks = appSettings?.imageStacks || [];
  const stackTargetPath = getStackTargetPath(productivityPaths);
  const targetStack = stackTargetPath ? findImageStack(imageStacks, stackTargetPath) : undefined;
  const toggleTargetStack = findToggleTargetStack(imageStacks, productivityPaths, stackTargetPath);
  const hasSelectedStacks = imageStacks.some((stack) =>
    stack.paths.some((stackPath) => productivityPaths.includes(stackPath)),
  );
  // Items that cannot act now: greyed out, or hidden with "Hide unavailable buttons" (Plan item 158).
  const isNothingSelected = productivityCount === 0;
  const unavailableItems: Record<string, boolean> = {
    ...Object.fromEntries([...COLOR_TOOLBAR_IDS, ...FLAG_TOOLBAR_IDS].map((id) => [id, isNothingSelected])),
    rating: isRatingDisabled,
    deleteRejected: !onDeleteRejected || rejectedInCurrentFolder.length === 0,
    copySettings: isCopyDisabled,
    pasteSettings: isPasteDisabled,
    resetSettings: isResetDisabled,
    applyPreset: isNothingSelected && selectedFolderPaths.length === 0,
    autoAdjust: isNothingSelected,
    autoStraighten: isNothingSelected,
    convertNegative: isNothingSelected,
    stitchPanorama: productivityCount < 2 || productivityCount > 30,
    mergeHdr: productivityCount < 2 || productivityCount > 9,
    frameImage: isNothingSelected || productivityCount > 9,
    cullImage: productivityCount < 2,
    physicalCopy: productivityCount !== 1,
    virtualCopy: productivityCount !== 1,
    stackSelected: productivityCount < 2,
    toggleStack: !toggleTargetStack,
    setStackCover: !targetStack || !stackTargetPath || targetStack.coverPath === stackTargetPath,
    unstack: !hasSelectedStacks,
  };
  const isToolbarItemVisible = (id: string) =>
    isToolbarItemTicked(id) && !(appSettings?.toolbarHidesUnavailable && unavailableItems[id]);
  const isToolbarGroupVisible = (ids: readonly string[]) => ids.some(isToolbarItemVisible);
  const hasProductivityActions = isToolbarGroupVisible(PRODUCTIVITY_TOOLBAR_IDS);
  const hasCopyActions = isToolbarGroupVisible(COPY_TOOLBAR_IDS);
  const hasStackActions = isToolbarGroupVisible(STACK_TOOLBAR_IDS);
  const hasFlagActions = isToolbarGroupVisible(FLAG_TOOLBAR_IDS);
  const hasColorActions = isToolbarGroupVisible(COLOR_TOOLBAR_IDS);
  const hasSettingsActions =
    isToolbarGroupVisible(SETTINGS_TOOLBAR_IDS) || (!!onReset && isToolbarItemVisible('resetSettings'));
  const toolbarItems = [
    { id: 'rating', label: t('contextMenus.editor.rating') },
    ...colorLabels.slots.map(({ slot, name }) => ({ id: COLOR_TOOLBAR_ID_OF_SLOT[slot], label: name })),
    { id: 'colorNone', label: t('editor.metadata.organization.none') },
    { id: 'flagRejected', label: t('flags.rejected') },
    { id: 'flagSelected', label: t('flags.selected') },
    { id: 'flagDeferred', label: t('flags.deferred') },
    { id: 'flagUnflagged', label: t('flags.unflagged') },
    { id: 'keepRawOnly', label: t('pairs.keepRawOnly') },
    { id: 'keepRenderedOnly', label: t('pairs.keepRenderedOnly') },
    { id: 'deleteRejected', label: t('flags.deleteRejected') },
    { id: 'copySettings', label: t('ui.bottomBar.tooltips.copySettings') },
    { id: 'pasteSettings', label: t('ui.bottomBar.tooltips.pasteSettings') },
    { id: 'copyPasteSettings', label: t('ui.bottomBar.tooltips.copyPasteSettings') },
    { id: 'resetSettings', label: t('contextMenus.editor.resetAdjustments') },
    { id: 'applyPreset', label: t('presetBatch.applyPreset') },
    { id: 'autoAdjust', label: t('contextMenus.thumbnail.autoAdjust', { count: 1 }) },
    { id: 'autoStraighten', label: t('contextMenus.thumbnail.autoStraighten', { count: 1 }) },
    { id: 'convertNegative', label: t('contextMenus.thumbnail.convertNegative', { count: 1 }) },
    { id: 'stitchPanorama', label: t('contextMenus.editor.stitchPanorama') },
    { id: 'mergeHdr', label: t('contextMenus.editor.mergeHdr') },
    { id: 'frameImage', label: t('contextMenus.thumbnail.collage', { count: 1 }) },
    { id: 'cullImage', label: t('contextMenus.thumbnail.cullImage', { count: 2 }) },
    { id: 'physicalCopy', label: t('contextMenus.thumbnail.physicalCopy') },
    { id: 'virtualCopy', label: t('contextMenus.thumbnail.virtualCopy') },
    { id: 'stackSelected', label: t('ui.bottomBar.tooltips.stackSelected') },
    { id: 'toggleStack', label: t('ui.bottomBar.tooltips.toggleStack') },
    { id: 'setStackCover', label: t('contextMenus.thumbnail.moveToTopOfStack') },
    { id: 'unstack', label: t('contextMenus.thumbnail.unstack') },
    { id: 'autoStack', label: t('contextMenus.thumbnail.autoStackByCaptureTime') },
    { id: 'stackByName', label: t('contextMenus.thumbnail.stackByName') },
    { id: 'quickFilter', label: t('ui.bottomBar.tooltips.quickFilter') },
    { id: 'selectBy', label: t('ui.bottomBar.selectBy.title', 'Select by') },
    { id: 'metadata', label: t('editor.switcher.tooltips.info') },
    { id: 'tagging', label: t('editor.switcher.tooltips.tagging') },
    { id: 'export', label: t('editor.switcher.tooltips.export') },
    { id: 'library', label: t('menuBar.items.libraryModule') },
    { id: 'develop', label: t('editor.switcher.tooltips.develop') },
    { id: 'imageCount', label: t('ui.bottomBar.imageCount') },
    { id: 'thumbnailSize', label: t('library.header.viewOptions.thumbnailSize') },
    { id: 'zoom', label: t('ui.bottomBar.zoomLabel') },
    { id: 'filmstrip', label: t('ui.bottomBar.tooltips.collapseFilmstrip') },
  ];
  // With layouts per context, Customize lists only what the current context offers.
  const customizeItems = toolbarItems.filter(
    (item) => !isContextItem(item.id) || item.id in CONTEXT_LAYOUTS[toolbarContext],
  );
  const productivityButtonClass =
    'w-8 h-8 flex items-center justify-center rounded-md text-text-secondary hover:bg-surface hover:text-text-primary transition-colors disabled:opacity-40 disabled:hover:bg-transparent disabled:cursor-not-allowed';

  const handleAutoAdjust = () => {
    applyBatchEditToPaths(Invokes.ApplyAutoAdjustmentsToPaths, productivityPaths).catch((err) => {
      console.error('Failed to apply auto adjustments to paths:', err);
      toast.error(t('contextMenus.toasts.failedApplyAuto', { err }));
    });
  };

  const openPanorama = () =>
    setUI({
      panoramaModalState: {
        error: null,
        finalImageBase64: null,
        isOpen: true,
        isProcessing: false,
        progressMessage: null,
        stitchingSourcePaths: productivityPaths,
      },
    });

  const openHdr = () =>
    setUI({
      hdrModalState: {
        error: null,
        finalImageBase64: null,
        isOpen: true,
        isProcessing: false,
        progressMessage: null,
        stitchingSourcePaths: productivityPaths,
      },
    });

  const refreshAfterDuplicate = async () => {
    const { activeAlbumId } = useLibraryStore.getState();
    if (activeAlbumId) {
      const albumTree = await invoke<AlbumItem[]>(Invokes.GetAlbums);
      setLibrary({ albumTree });
    }
    await onLibraryRefresh?.();
  };

  const handlePhysicalCopy = async () => {
    if (productivityCount !== 1) return;
    try {
      const outputPath = await invoke<string>(Invokes.DuplicateFile, {
        path: productivityPaths[0],
        targetAlbumId: useLibraryStore.getState().activeAlbumId || null,
        copyNameSuffix: getEnabledCopySuffix(appSettings),
        historyLabel: createdFromHistoryLabel(productivityPaths[0], t),
      });
      autoStackCreatedImages([{ sourcePath: productivityPaths[0], outputPath }]);
      await refreshAfterDuplicate();
    } catch (err) {
      console.error('Failed to duplicate file:', err);
      toast.error(t('contextMenus.toasts.failedDuplicate', { err }));
    }
  };

  const handleVirtualCopy = async () => {
    if (productivityCount !== 1) return;
    try {
      const outputPath = await invoke<string>(Invokes.CreateVirtualCopy, {
        sourceVirtualPath: productivityPaths[0],
        targetAlbumId: useLibraryStore.getState().activeAlbumId || null,
        copyNameSuffix: getEnabledCopySuffix(appSettings),
        historyLabel: createdFromHistoryLabel(productivityPaths[0], t),
      });
      autoStackCreatedImages([{ sourcePath: productivityPaths[0], outputPath }]);
      await refreshAfterDuplicate();
    } catch (err) {
      console.error('Failed to create virtual copy:', err);
      toast.error(t('contextMenus.toasts.failedCreateVirtualCopy', { err }));
    }
  };

  const handleStackSelected = () => {
    if (productivityCount < 2 || !stackTargetPath) return;
    stackImages(productivityPaths, stackTargetPath);
  };

  const handleToggleStack = () => toggleStacksOfPaths(productivityPaths);

  const handleMoveToTopOfStack = () => {
    if (!stackTargetPath) return;
    moveImageToStackTop(stackTargetPath);
  };

  const handleUnstack = () => {
    if (!hasSelectedStacks) return;
    saveImageStacks((stacks) => unstackImagePaths(stacks, productivityPaths));
  };

  useEffect(() => {
    const handleClickOutside = (event: MouseEvent) => {
      if (customizeRef.current && !customizeRef.current.contains(event.target as Node)) {
        setIsCustomizeOpen(false);
      }
      if (moreRef.current && !moreRef.current.contains(event.target as Node)) {
        setIsMoreOpen(false);
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, []);

  useEffect(() => {
    if (isZoomReady && !isDraggingSlider.current) {
      setLatchedSliderValue(currentOriginalPercent);
      setLatchedDisplayPercent(Math.round(currentOriginalPercent * 100));
    }
  }, [currentOriginalPercent, isZoomReady]);

  useEffect(() => {
    const handleDragEndGlobal = () => {
      if (isZoomActive) {
        setIsZoomActive(false);
        isDraggingSlider.current = false;
        if (isZoomReady) {
          setLatchedDisplayPercent(Math.round(currentOriginalPercent * 100));
        }
      }
    };

    if (isZoomActive) {
      window.addEventListener('mouseup', handleDragEndGlobal);
      window.addEventListener('touchend', handleDragEndGlobal);
    }

    return () => {
      window.removeEventListener('mouseup', handleDragEndGlobal);
      window.removeEventListener('touchend', handleDragEndGlobal);
    };
  }, [isZoomActive, isZoomReady, currentOriginalPercent]);

  const handleSliderChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const newZoom = parseFloat(e.target.value);
    setLatchedSliderValue(newZoom);
    setLatchedDisplayPercent(Math.round(newZoom * 100));
    onZoomChange(newZoom);
  };

  const handleMouseDown = () => {
    isDraggingSlider.current = true;
    setIsZoomActive(true);
  };

  const handleMouseUp = () => {
    isDraggingSlider.current = false;
    setIsZoomActive(false);
    if (isZoomReady) {
      setLatchedDisplayPercent(Math.round(currentOriginalPercent * 100));
    }
  };

  const handleZoomKeyDown = (e: React.KeyboardEvent) => {
    if ((e.ctrlKey || e.metaKey) && ['z', 'y'].includes(e.key.toLowerCase())) {
      (e.target as HTMLElement).blur();
      return;
    }
    if (GLOBAL_KEYS.includes(e.key)) {
      (e.target as HTMLElement).blur();
    }
  };

  const handleResetZoom = () => {
    onZoomChange(0, true);
  };

  const handlePercentClick = () => {
    if (!isZoomReady) return;
    setIsEditingPercent(true);
    setPercentInputValue(latchedDisplayPercent.toString());
    setTimeout(() => {
      percentInputRef.current?.focus();
      percentInputRef.current?.select();
    }, 0);
  };

  const handlePercentSubmit = () => {
    const value = parseFloat(percentInputValue);
    if (!isNaN(value)) {
      const originalPercent = value / 100;
      const clampedPercent = Math.max(0.1, Math.min(2.0, originalPercent));
      onZoomChange(clampedPercent);
    }
    setIsEditingPercent(false);
    setPercentInputValue('');
  };

  const handlePercentKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') handlePercentSubmit();
    else if (e.key === 'Escape') {
      setIsEditingPercent(false);
      setPercentInputValue('');
    }
    e.stopPropagation();
  };

  // The bar's left side, left to right; when the bar is too narrow, groups give way from the end.
  const toolbarGroupSlots: Array<ToolbarGroup | false> = [
    isToolbarItemVisible('rating') && {
      id: 'rating',
      node: <StarRating rating={rating} onRate={onRate} disabled={unavailableItems.rating} />,
    },
    hasColorActions && {
      id: 'colors',
      node: (
        <div className="flex items-center gap-1.5">
          {colorLabels.slots.map(({ slot, color, name }) => {
            const itemId = COLOR_TOOLBAR_ID_OF_SLOT[slot];
            if (!isToolbarItemVisible(itemId)) return null;
            return (
              <button
                key={slot}
                className={clsx(
                  'w-4 h-4 rounded-full transition-transform hover:scale-110 disabled:cursor-not-allowed disabled:opacity-40',
                  activeColor === slot && 'ring-2 ring-white ring-offset-1 ring-offset-bg-primary',
                )}
                disabled={unavailableItems[itemId]}
                onClick={() => void onSetColorLabel(slot, productivityPaths)}
                style={{ backgroundColor: color }}
                data-tooltip={name}
              />
            );
          })}
          {activeCustomLabel?.slot === null && (
            <CustomLabelChip
              label={activeCustomLabel}
              className="w-4 h-4 ring-2 ring-white ring-offset-1 ring-offset-bg-primary"
            />
          )}
          {isToolbarItemVisible('colorNone') && (
            <button
              className={clsx(
                'w-4 h-4 rounded-full border border-text-secondary/60 flex items-center justify-center text-text-secondary transition-transform hover:scale-110 disabled:cursor-not-allowed disabled:opacity-40',
                activeColor === null && 'ring-2 ring-text-secondary ring-offset-1 ring-offset-bg-primary',
              )}
              disabled={unavailableItems.colorNone}
              onClick={() => void onSetColorLabel(null, productivityPaths)}
              data-tooltip={t('editor.metadata.organization.none')}
            >
              <Check size={9} className={activeColor === null ? 'opacity-100' : 'opacity-0'} />
            </button>
          )}
        </div>
      ),
    },
    hasFlagActions && {
      id: 'flags',
      node: (
        <div className="flex items-center gap-1">
          {isToolbarItemVisible('flagRejected') && (
            <button
              className={clsx(
                productivityButtonClass,
                activeFlag === ImageFlag.Rejected && 'bg-surface text-text-primary',
              )}
              disabled={unavailableItems.flagRejected}
              onClick={() => onFlag(ImageFlag.Rejected)}
              data-tooltip={t('flags.rejectedShortcut')}
            >
              <ImageFlagIcon flag={ImageFlag.Rejected} size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('flagSelected') && (
            <button
              className={clsx(
                productivityButtonClass,
                activeFlag === ImageFlag.Selected && 'bg-surface text-text-primary',
              )}
              disabled={unavailableItems.flagSelected}
              onClick={() => onFlag(ImageFlag.Selected)}
              data-tooltip={t('flags.selectedShortcut')}
            >
              <ImageFlagIcon flag={ImageFlag.Selected} size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('flagDeferred') && (
            <button
              className={clsx(
                productivityButtonClass,
                activeFlag === ImageFlag.Deferred && 'bg-surface text-text-primary',
              )}
              disabled={unavailableItems.flagDeferred}
              onClick={() => onFlag(ImageFlag.Deferred)}
              data-tooltip={t('flags.deferredShortcut')}
            >
              <ImageFlagIcon flag={ImageFlag.Deferred} size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('flagUnflagged') && (
            <button
              className={clsx(productivityButtonClass, activeFlag === ImageFlag.Unflagged && 'bg-surface')}
              disabled={unavailableItems.flagUnflagged}
              onClick={() => onFlag(ImageFlag.Unflagged)}
              data-tooltip={t('flags.unflaggedShortcut')}
            >
              <ImageFlagIcon flag={ImageFlag.Unflagged} size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('keepRawOnly') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.keepRawOnly}
              onClick={() => void keepPairSide('raw', productivityPaths)}
              data-tooltip={t('pairs.keepRawOnly')}
            >
              <Aperture size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('keepRenderedOnly') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.keepRenderedOnly}
              onClick={() => void keepPairSide('rendered', productivityPaths)}
              data-tooltip={t('pairs.keepRenderedOnly')}
            >
              <FileImage size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('deleteRejected') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.deleteRejected}
              onClick={onDeleteRejected}
              data-tooltip={t('flags.deleteRejectedCount', { count: rejectedInCurrentFolder.length })}
            >
              <Trash2 size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
        </div>
      ),
    },
    hasSettingsActions && {
      id: 'settings',
      node: (
        <div className="flex items-center gap-2">
          {isToolbarItemVisible('copySettings') && (
            <button
              className="relative w-8 h-8 flex items-center justify-center rounded-md text-text-secondary hover:bg-surface hover:text-text-primary transition-colors disabled:opacity-40 disabled:hover:bg-transparent disabled:cursor-not-allowed"
              disabled={unavailableItems.copySettings}
              onClick={onCopy}
              data-tooltip={t('ui.bottomBar.tooltips.copySettings')}
            >
              <AnimatePresence mode="wait" initial={false}>
                {isCopied ? (
                  <motion.div
                    key="copied"
                    initial={{ opacity: 0, scale: 0.5 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.5 }}
                    transition={{ duration: 0.15 }}
                    className="absolute"
                  >
                    <Check size={TOOLBAR_ICON_SIZE} className="text-green-500" />
                  </motion.div>
                ) : (
                  <motion.div
                    key="copy"
                    initial={{ opacity: 0, scale: 0.5 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.5 }}
                    transition={{ duration: 0.15 }}
                    className="absolute"
                  >
                    <Copy size={TOOLBAR_ICON_SIZE} />
                  </motion.div>
                )}
              </AnimatePresence>
            </button>
          )}

          {isToolbarItemVisible('pasteSettings') && (
            <button
              className="relative w-8 h-8 flex items-center justify-center rounded-md text-text-secondary hover:bg-surface hover:text-text-primary transition-colors disabled:opacity-40 disabled:hover:bg-transparent disabled:cursor-not-allowed"
              disabled={unavailableItems.pasteSettings}
              onClick={onPaste}
              data-tooltip={t('ui.bottomBar.tooltips.pasteSettings')}
            >
              <AnimatePresence mode="wait" initial={false}>
                {isPasted ? (
                  <motion.div
                    key="pasted"
                    initial={{ opacity: 0, scale: 0.5 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.5 }}
                    transition={{ duration: 0.15 }}
                    className="absolute"
                  >
                    <Check size={TOOLBAR_ICON_SIZE} className="text-green-500" />
                  </motion.div>
                ) : (
                  <motion.div
                    key="paste"
                    initial={{ opacity: 0, scale: 0.5 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.5 }}
                    transition={{ duration: 0.15 }}
                    className="absolute"
                  >
                    <ClipboardPaste size={TOOLBAR_ICON_SIZE} />
                  </motion.div>
                )}
              </AnimatePresence>
            </button>
          )}

          {isToolbarItemVisible('copyPasteSettings') && (
            <button
              className="w-8 h-8 flex items-center justify-center rounded-md text-text-secondary hover:bg-surface hover:text-text-primary transition-colors"
              onClick={onOpenCopyPasteSettings}
              data-tooltip={t('ui.bottomBar.tooltips.copyPasteSettings')}
            >
              <Settings size={TOOLBAR_ICON_SIZE} />
            </button>
          )}

          {onReset && isToolbarItemVisible('resetSettings') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.resetSettings}
              onClick={onReset}
              data-tooltip={t('contextMenus.editor.resetAdjustments')}
            >
              <RotateCcw size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
        </div>
      ),
    },
    hasProductivityActions && {
      id: 'tools',
      cluster: 'actions',
      node: (
        <div className="flex items-center gap-1">
          {isToolbarItemVisible('applyPreset') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.applyPreset}
              onClick={() =>
                setUI({
                  presetBatchModalState: {
                    isOpen: true,
                    target: {
                      imagePaths: productivityPaths,
                      folderPaths: productivityPaths.length > 0 ? [] : selectedFolderPaths,
                      includeSubfolders: false,
                    },
                  },
                })
              }
              data-tooltip={t('presetBatch.applyPreset')}
            >
              <SwatchBook size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('autoAdjust') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.autoAdjust}
              onClick={handleAutoAdjust}
              data-tooltip={t('contextMenus.thumbnail.autoAdjust', { count: productivityCount })}
            >
              <PencilSparkles size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('autoStraighten') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.autoStraighten}
              // The shortcut's command: the photo open in Develop is levelled live in its Crop panel.
              onClick={() => runShortcutAction('auto_straighten')}
              data-tooltip={t('contextMenus.thumbnail.autoStraighten', { count: productivityCount })}
            >
              <Wand2 size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('convertNegative') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.convertNegative}
              onClick={() => setUI({ negativeModalState: { isOpen: true, targetPaths: productivityPaths } })}
              data-tooltip={t('contextMenus.thumbnail.convertNegative', { count: productivityCount })}
            >
              <Film size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('stitchPanorama') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.stitchPanorama}
              onClick={openPanorama}
              data-tooltip={t('contextMenus.editor.stitchPanorama')}
            >
              <SquaresUnite size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('mergeHdr') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.mergeHdr}
              onClick={openHdr}
              data-tooltip={t('contextMenus.editor.mergeHdr')}
            >
              <Images size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('frameImage') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.frameImage}
              onClick={() =>
                setUI({
                  collageModalState: {
                    isOpen: true,
                    sourceImages: imageList.filter((image) => productivityPaths.includes(image.path)),
                  },
                })
              }
              data-tooltip={t('contextMenus.thumbnail.collage', { count: productivityCount })}
            >
              <LayoutTemplate size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('cullImage') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.cullImage}
              onClick={() =>
                setUI({
                  cullingModalState: {
                    isOpen: true,
                    progress: null,
                    suggestions: null,
                    error: null,
                    pathsToCull: productivityPaths,
                  },
                })
              }
              data-tooltip={t('contextMenus.thumbnail.cullImage', { count: productivityCount })}
            >
              <Users size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
        </div>
      ),
    },
    hasCopyActions && {
      id: 'copies',
      cluster: 'actions',
      node: (
        <div className="flex items-center gap-1">
          {isToolbarItemVisible('physicalCopy') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.physicalCopy}
              onClick={handlePhysicalCopy}
              data-tooltip={t('contextMenus.thumbnail.physicalCopy')}
            >
              <Copy size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('virtualCopy') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.virtualCopy}
              onClick={handleVirtualCopy}
              data-tooltip={t('contextMenus.thumbnail.virtualCopy')}
            >
              <CopyPlus size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
        </div>
      ),
    },
    hasStackActions && {
      id: 'stacks',
      cluster: 'actions',
      node: (
        <div className="flex items-center gap-1">
          {isToolbarItemVisible('stackSelected') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.stackSelected}
              onClick={handleStackSelected}
              data-tooltip={t('contextMenus.thumbnail.stackSelected', { count: productivityCount })}
            >
              <Layers size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('toggleStack') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.toggleStack}
              onClick={handleToggleStack}
              data-tooltip={
                toggleTargetStack?.collapsed
                  ? t('contextMenus.thumbnail.expandStack')
                  : t('contextMenus.thumbnail.collapseStack')
              }
            >
              <ListCollapse size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('setStackCover') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.setStackCover}
              onClick={handleMoveToTopOfStack}
              data-tooltip={t('contextMenus.thumbnail.moveToTopOfStack')}
            >
              <Star size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('unstack') && (
            <button
              className={productivityButtonClass}
              disabled={unavailableItems.unstack}
              onClick={handleUnstack}
              data-tooltip={t('contextMenus.thumbnail.unstack')}
            >
              <Ungroup size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('autoStack') && (
            <button
              className={productivityButtonClass}
              onClick={() => openCaptureTimeStackModal(productivityPaths)}
              data-tooltip={t('contextMenus.thumbnail.autoStackByCaptureTime')}
            >
              <Clock size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
          {isToolbarItemVisible('stackByName') && (
            <button
              className={productivityButtonClass}
              onClick={() => openStackByNameModal(productivityPaths)}
              data-tooltip={t('contextMenus.thumbnail.stackByName')}
            >
              <FileStack size={TOOLBAR_ICON_SIZE} />
            </button>
          )}
        </div>
      ),
    },
    // Quick Filter and Select by live in the title bar; only without one do they stay here.
    !isTitleBarShown &&
      isToolbarGroupVisible(FILTER_TOOLBAR_IDS) && {
        id: 'filters',
        node: <LibraryFilterControls isItemVisible={isToolbarItemVisible} />,
      },
    isToolbarItemVisible('imageCount') && {
      id: 'count',
      node: (
        <Text as="span" className="whitespace-nowrap">
          {showSelectionCounter
            ? t('ui.bottomBar.imagesSelected', { current: numSelected, total })
            : t('ui.bottomBar.imagesInView', { count: total })}
        </Text>
      ),
    },
  ];
  const toolbarGroups = toolbarGroupSlots.filter((group): group is ToolbarGroup => Boolean(group));
  const overflowGroups = toolbarGroups.filter((group) => overflowGroupIds.includes(group.id));

  return (
    <div ref={rootRef} className="shrink-0 bg-bg-secondary rounded-lg flex flex-col">
      {/* In Develop the toolbar sits between the photo and the filmstrip, as in Lightroom Classic
          (Plan item 106); Shift+T hides it. */}
      <div
        className={clsx(
          'shrink-0 h-10 flex items-center px-3',
          !isToolbarShown && 'hidden',
          !isLibraryView && 'border-b',
          !isLibraryView && showFilmstrip && isFilmstripVisible ? 'border-surface' : 'border-transparent',
        )}
      >
        {/* Groups that do not fit wrap onto a clipped second row, stay invisible there and are offered
            in the » menu instead. */}
        <div ref={groupsRef} className="flex-1 min-w-0 h-10 pr-4 flex flex-wrap content-start overflow-hidden">
          {toolbarGroups.map((group, index) => {
            const isJoined =
              index > 0 && group.cluster !== undefined && group.cluster === toolbarGroups[index - 1].cluster;
            return (
              <div
                key={group.id}
                data-group-id={group.id}
                className={clsx(
                  'h-10 shrink-0 flex items-center',
                  index > 0 && (isJoined ? 'gap-2 pl-2' : 'gap-4 pl-4'),
                  overflowGroupIds.includes(group.id) && 'invisible',
                )}
              >
                {index > 0 && <ToolbarDivider />}
                {group.node}
              </div>
            );
          })}
        </div>
        {overflowGroups.length > 0 && (
          <div className="relative mr-4" ref={moreRef}>
            <button
              className={clsx(productivityButtonClass, isMoreOpen && 'bg-surface text-text-primary')}
              onClick={() => setIsMoreOpen((open) => !open)}
              data-tooltip={t('ui.bottomBar.tooltips.moreTools')}
              aria-expanded={isMoreOpen}
              aria-haspopup="true"
            >
              <ChevronsRight size={TOOLBAR_ICON_SIZE} />
            </button>
            <AnimatePresence>
              {isMoreOpen && (
                <motion.div
                  className="absolute left-0 bottom-10 z-50 origin-bottom-left flex flex-col gap-1 bg-bg-secondary border border-surface rounded-lg shadow-xl p-2"
                  initial={{ opacity: 0, scale: 0.95 }}
                  animate={{ opacity: 1, scale: 1 }}
                  exit={{ opacity: 0, scale: 0.95 }}
                  transition={{ duration: 0.1, ease: 'easeOut' }}
                >
                  {overflowGroups.map((group) => (
                    <div key={group.id} className="h-8 px-1 flex items-center whitespace-nowrap">
                      {group.node}
                    </div>
                  ))}
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        )}
        {isLibraryView ? (
          <div className="flex items-center gap-2">
            {onThumbnailSizeChange && isToolbarItemVisible('thumbnailSize') && (
              <div
                className="flex items-center gap-2 w-40"
                data-tooltip={t('library.header.viewOptions.thumbnailSize')}
              >
                <Images size={TOOLBAR_ICON_SIZE} className="text-text-secondary shrink-0" />
                <div className="relative flex-1 h-5">
                  <div className="absolute top-1/2 left-0 w-full h-1.5 -translate-y-1/2 bg-surface rounded-full pointer-events-none" />
                  <input
                    type="range"
                    min={MIN_THUMBNAIL_SIZE}
                    max={MAX_THUMBNAIL_SIZE}
                    step={THUMBNAIL_SIZE_STEP}
                    value={thumbnailSize ?? 240}
                    onChange={(e) => onThumbnailSizeChange(Number(e.target.value))}
                    className="absolute top-1/2 left-0 w-full h-1.5 mt-[-1.5px] appearance-none bg-transparent cursor-pointer p-0 slider-input z-10"
                  />
                </div>
              </div>
            )}
            {/* Shown in the top bar when there is one (everywhere but Android). */}
            {!isTitleBarShown && <SidePanelToggles isItemVisible={isToolbarItemVisible} />}
          </div>
        ) : showZoomControls ? (
          <div className="flex items-center gap-4">
            {isToolbarItemVisible('zoom') && (
              <div className="flex items-center gap-2 w-56">
                <div
                  className="relative w-12 h-full flex items-center justify-end cursor-pointer"
                  onClick={handleResetZoom}
                  onMouseEnter={() => setIsZoomLabelHovered(true)}
                  onMouseLeave={() => setIsZoomLabelHovered(false)}
                  data-tooltip={t('ui.bottomBar.tooltips.resetZoom')}
                >
                  <span className="absolute right-0 text-xs text-text-secondary select-none text-right w-max transition-colors hover:text-text-primary">
                    {isZoomLabelHovered ? t('ui.bottomBar.zoomLabelReset') : t('ui.bottomBar.zoomLabel')}
                  </span>
                </div>

                <div className="relative flex-1 h-5">
                  <div className="absolute top-1/2 left-0 w-full h-1.5 -translate-y-1/2 bg-surface rounded-full pointer-events-none" />
                  <input
                    type="range"
                    min={0.1}
                    max={2.0}
                    step="0.05"
                    value={latchedSliderValue}
                    onChange={handleSliderChange}
                    onKeyDown={handleZoomKeyDown}
                    onMouseDown={handleMouseDown}
                    onMouseUp={handleMouseUp}
                    onTouchStart={handleMouseDown}
                    onTouchEnd={handleMouseUp}
                    onDoubleClick={handleResetZoom}
                    className={`absolute top-1/2 left-0 w-full h-1.5 mt-[-1.5px] appearance-none bg-transparent cursor-pointer p-0 slider-input z-10 ${
                      isZoomActive ? 'slider-thumb-active' : ''
                    }`}
                  />
                </div>

                <div className="relative text-xs text-text-secondary w-6 text-right flex items-center justify-end h-5 gap-1">
                  {isEditingPercent ? (
                    <input
                      ref={percentInputRef}
                      type="text"
                      value={percentInputValue}
                      onChange={(e) => setPercentInputValue(e.target.value)}
                      onKeyDown={handlePercentKeyDown}
                      onBlur={handlePercentSubmit}
                      className="w-full text-xs text-text-primary bg-bg-primary border border-border-color rounded-sm px-1 text-right"
                      style={{ fontSize: '12px', height: '18px' }}
                    />
                  ) : (
                    <span
                      onClick={handlePercentClick}
                      className="cursor-pointer hover:text-text-primary transition-colors select-none"
                      data-tooltip={t('ui.bottomBar.tooltips.customZoom')}
                    >
                      {latchedDisplayPercent}%
                    </span>
                  )}
                </div>
              </div>
            )}
            {showFilmstrip && isToolbarItemVisible('filmstrip') && (
              <>
                <ToolbarDivider />
                <button
                  className="p-1.5 rounded-md text-text-secondary hover:bg-surface hover:text-text-primary transition-colors"
                  onClick={() => setIsFilmstripVisible?.(!isFilmstripVisible)}
                  data-tooltip={
                    isFilmstripVisible
                      ? t('ui.bottomBar.tooltips.collapseFilmstrip')
                      : t('ui.bottomBar.tooltips.expandFilmstrip')
                  }
                >
                  {isFilmstripVisible ? (
                    <ChevronDown size={TOOLBAR_ICON_SIZE} />
                  ) : (
                    <ChevronUp size={TOOLBAR_ICON_SIZE} />
                  )}
                </button>
              </>
            )}
          </div>
        ) : null}
        <div className="relative ml-2" ref={customizeRef}>
          <button
            className="w-8 h-8 flex items-center justify-center rounded-md text-text-secondary hover:bg-surface hover:text-text-primary transition-colors"
            onClick={() => setIsCustomizeOpen((open) => !open)}
            data-tooltip={t('ui.bottomBar.tooltips.customizeToolbar')}
            aria-expanded={isCustomizeOpen}
            aria-haspopup="menu"
          >
            <SlidersHorizontal size={TOOLBAR_ICON_SIZE} />
          </button>
          <AnimatePresence>
            {isCustomizeOpen && (
              <motion.div
                className="absolute right-0 bottom-10 z-50 w-64 origin-bottom-right bg-surface/95 backdrop-blur-md rounded-lg shadow-xl p-2"
                initial={{ opacity: 0, scale: 0.95 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.95 }}
                transition={{ duration: 0.1, ease: 'easeOut' }}
                role="menu"
              >
                <div className="px-3 py-2 text-xs font-semibold text-text-secondary uppercase tracking-wide">
                  {t('ui.bottomBar.customizeToolbar')}
                  {isContextToolbar && (
                    <span className="block normal-case tracking-normal font-normal">
                      {t(`ui.bottomBar.contexts.${toolbarContext}`)}
                    </span>
                  )}
                </div>
                <div className="max-h-96 overflow-y-auto custom-scrollbar">
                  {customizeItems.map((item) => (
                    <button
                      key={item.id}
                      className="w-full px-3 py-2 text-sm rounded-md flex items-center gap-3 text-left text-text-primary hover:bg-bg-primary transition-colors"
                      onClick={() => toggleToolbarItem(item.id)}
                      role="menuitemcheckbox"
                      aria-checked={isToolbarItemTicked(item.id)}
                    >
                      <span className="w-4 h-4 rounded border border-text-secondary/50 flex items-center justify-center shrink-0">
                        {isToolbarItemTicked(item.id) && <Check size={12} />}
                      </span>
                      <span>{item.label}</span>
                    </button>
                  ))}
                </div>
                {isContextToolbar && (
                  <div className="mt-1 pt-1 divider-above">
                    {[
                      {
                        label: t('ui.bottomBar.useLayoutEverywhere'),
                        onClick: () =>
                          saveToolbarProfiles(
                            copyLayoutToAllContexts(
                              { bottomToolbarVisibility: toolbarVisibility, bottomToolbarProfiles: toolbarProfiles },
                              toolbarContext,
                            ),
                          ),
                      },
                      {
                        label: t('ui.bottomBar.resetLayout'),
                        onClick: () => saveToolbarProfiles(resetContextLayout(toolbarProfiles, toolbarContext)),
                      },
                    ].map(({ label, onClick }) => (
                      <button
                        key={label}
                        className="w-full px-3 py-2 text-sm rounded-md text-left text-text-primary hover:bg-bg-primary transition-colors"
                        onClick={onClick}
                        role="menuitem"
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                )}
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </div>

      {!isLibraryView && showFilmstrip && (
        <div
          className={clsx('overflow-hidden', !isResizing && 'transition-all duration-300 ease-in-out')}
          style={{ height: isFilmstripVisible ? `${filmstripHeight}px` : '0px' }}
        >
          <div
            className={clsx('w-full p-2 bg-cell-ground', isToolbarShown ? 'rounded-b-lg' : 'rounded-lg')}
            style={{ height: `${filmstripHeight}px` }}
          >
            <Filmstrip
              imageList={imageList}
              imageRatings={imageRatings}
              isLoading={isLoading}
              multiSelectedPaths={multiSelectedPaths}
              onClearSelection={onClearSelection}
              onContextMenu={onContextMenu}
              onImageSelect={onImageSelect}
              onRequestThumbnails={onRequestThumbnails}
              selectedPath={selectedImage?.path}
              thumbnailAspectRatio={thumbnailAspectRatio}
              groupBadgeInfo={groupBadgeInfo}
            />
          </div>
        </div>
      )}
    </div>
  );
}
