import { useMemo } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { ParseKeys, TFunction } from 'i18next';
import {
  Clock,
  FileStack,
  Focus,
  GalleryHorizontalEnd,
  Images,
  Layers,
  ListCollapse,
  Maximize2,
  Sparkles,
  SquaresUnite,
  Star,
  Ungroup,
  Waves,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import { AlbumItem, Invokes, type Option } from '../components/ui/AppProperties';
import { type SnapshotSummary, useEditorStore } from '../store/useEditorStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { openMergeModal, useUIStore } from '../store/useUIStore';
import {
  addPhotosToAlbum,
  findAlbum,
  getTargetAlbum,
  refreshAlbumTree,
  removePhotosFromAlbum,
  toastAddedToAlbum,
} from '../utils/albums';
import { autoStackCreatedImages } from '../utils/autoStacking';
import { canMoveImagesToTopOfStacks, findToggleTargetStack, unstackImagePaths } from '../utils/imageStacks';
import { getEnabledCopySuffix } from '../utils/outputNaming';
import { createdFromHistoryLabel } from '../utils/editHistory';
import { mergeWithoutDialog } from '../utils/mergeWithoutDialog';
import { isPhotoDirectlyIn } from '../utils/libraryViews';
import { canMergePhotos, type MergeKind } from '../utils/photoMerge';
import { showProgressToast } from '../utils/progressToast';
import { applyBatchEditToPaths, debouncedSave, useEditorActions } from './useEditorActions';
import {
  getStackTargetPath,
  keepPairSide,
  moveImagesToStackTop,
  openCaptureTimeStackModal,
  openStackByNameModal,
  saveImageStacks,
  stackImages,
  toggleStacksOfPaths,
} from './useLibraryActions';

/**
 * The photo commands shared by the right-click menus and the menu bar (Plan item 69): each tells whether it
 * applies to `paths` and runs on them, so both offer the same commands with the same limits.
 */
export type PhotoCommand =
  | 'aiDenoiseOff'
  | 'aiDenoiseOn'
  | 'applyPreset'
  | 'autoAdjust'
  | 'autoLensCorrection'
  | 'autoStack'
  | 'autoStraighten'
  | 'burstDenoise'
  | 'collage'
  | 'convertNegative'
  | 'createVirtualCopy'
  | 'cullSimilar'
  | 'denoise'
  | 'duplicateFile'
  | 'focusStack'
  | 'goToFolder'
  | 'hdr'
  | 'importLightroomEdits'
  | 'keepRawOnly'
  | 'keepRenderedOnly'
  | 'longExposure'
  | 'panorama'
  | 'removeFromAlbum'
  | 'stackByName'
  | 'superResolutionOff'
  | 'superResolutionOn'
  | 'toggleTargetAlbum'
  | 'unstack'
  | 'upgradeDehaze'
  | 'upgradeLensCorrection'
  | 'upgradeWhiteBalance';

export interface PathCommand {
  canRun(paths: string[]): boolean;
  run(paths: string[]): void;
  /** What the entry or its key does with Shift held, where that differs. */
  runWithShift?(paths: string[]): void;
}

/** The AI tools a menu switches on or off for whole photos: AI Denoise and Super Resolution. */
export const aiBaseTools = (t: TFunction) =>
  [
    {
      key: 'aiDenoiseEnabled',
      icon: Sparkles,
      label: t('adjustments.details.aiDenoise'),
      removeLabel: t('contextMenus.editor.removeAiDenoise'),
      enable: 'aiDenoiseOn',
      remove: 'aiDenoiseOff',
    },
    {
      key: 'aiUpscaleEnabled',
      icon: Maximize2,
      label: t('contextMenus.editor.superResolution'),
      removeLabel: t('contextMenus.editor.removeSuperResolution'),
      enable: 'superResolutionOn',
      remove: 'superResolutionOff',
    },
  ] as const satisfies readonly ({ enable: PhotoCommand; remove: PhotoCommand } & Record<string, unknown>)[];

type AiToolCommand = ReturnType<typeof aiBaseTools>[number]['enable' | 'remove'];

/** The entries of every Photo Merge menu (right-click, bottom toolbar); each is also a photo command. */
export const photoMergeTools = (t: TFunction) =>
  [
    { kind: 'hdr', icon: Images, label: t('contextMenus.editor.mergeHdr') },
    { kind: 'panorama', icon: SquaresUnite, label: t('contextMenus.editor.stitchPanorama') },
    { kind: 'focusStack', icon: Focus, label: t('contextMenus.editor.focusStack') },
    { kind: 'burstDenoise', icon: GalleryHorizontalEnd, label: t('contextMenus.editor.burstDenoise') },
    { kind: 'longExposure', icon: Waves, label: t('contextMenus.editor.longExposure') },
  ] as const satisfies readonly ({ kind: MergeKind } & Record<string, unknown>)[];

/** Merges `paths` through the dialog, or without it with Shift. */
export const mergeCommand = (kind: MergeKind, refreshImageList: () => Promise<void>) =>
  ({
    canRun: (paths) => canMergePhotos(kind, paths.length),
    run: (sourcePaths) => openMergeModal(kind, sourcePaths),
    runWithShift: (sourcePaths) => void mergeWithoutDialog(kind, sourcePaths, refreshImageList),
  }) satisfies PathCommand;

const getImageStacks = () => useSettingsStore.getState().appSettings?.imageStacks || [];

const unstackCommand: PathCommand = {
  canRun: (paths) => getImageStacks().some((stack) => stack.paths.some((stackPath) => paths.includes(stackPath))),
  run: (paths) => saveImageStacks((stacks) => unstackImagePaths(stacks, paths)),
};

/** The entries of every Stacking menu (right-click, bottom toolbar), on `paths` with `targetPath` as the stack's top. */
export const stackingOptions = (t: TFunction, paths: string[], targetPath = getStackTargetPath(paths)): Option[] => {
  const imageStacks = getImageStacks();
  const toggleTarget = findToggleTargetStack(imageStacks, paths, targetPath);
  return [
    {
      label: t('contextMenus.thumbnail.stackSelected', { count: paths.length }),
      icon: Layers,
      disabled: paths.length < 2,
      onClick: () => targetPath && stackImages(paths, targetPath),
    },
    {
      label: toggleTarget?.collapsed
        ? t('contextMenus.thumbnail.expandStack')
        : t('contextMenus.thumbnail.collapseStack'),
      icon: ListCollapse,
      disabled: !toggleTarget,
      onClick: () => toggleStacksOfPaths(paths, targetPath),
    },
    {
      label: t('contextMenus.thumbnail.moveToTopOfStack'),
      icon: Star,
      disabled: !canMoveImagesToTopOfStacks(imageStacks, paths),
      onClick: () => moveImagesToStackTop(paths, targetPath),
    },
    {
      label: t('contextMenus.thumbnail.unstack'),
      icon: Ungroup,
      disabled: !unstackCommand.canRun(paths),
      onClick: () => unstackCommand.run(paths),
    },
    {
      label: t('contextMenus.thumbnail.autoStackByCaptureTime'),
      icon: Clock,
      onClick: () => openCaptureTimeStackModal(paths),
    },
    {
      label: t('contextMenus.thumbnail.stackByName'),
      icon: FileStack,
      onClick: () => openStackByNameModal(paths),
    },
  ];
};

/** A collage frames up to this many photos. */
const MAX_COLLAGE_PHOTOS = 9;

const hasPhotos = (paths: string[]) => paths.length > 0;
const isSinglePhoto = (paths: string[]) => paths.length === 1;

/** Whether `paths` is only the photo open in Develop: its own tools then act on the live edit. */
const isEditedPhotoOnly = (paths: string[]) =>
  isSinglePhoto(paths) && useEditorStore.getState().selectedImage?.path === paths[0];

/** Edit commands wait until the photo open in Develop has loaded. */
const canEdit = (paths: string[]) =>
  hasPhotos(paths) && (!isEditedPhotoOnly(paths) || !!useEditorStore.getState().selectedImage?.isReady);

export function usePhotoCommands({
  handleGoToFolder,
  refreshImageList,
}: {
  handleGoToFolder(path: string): Promise<void>;
  refreshImageList(): Promise<void>;
}) {
  const { t } = useTranslation();
  const { handleAutoAdjustments, handleAutoStraighten, applyAdjustmentsToPaths } = useEditorActions();

  return useMemo(() => {
    const setUI = useUIStore.getState().setUI;

    const runBatchEdit = (
      command: Parameters<typeof applyBatchEditToPaths>[0],
      paths: string[],
      failedKey: ParseKeys,
      logMessage: string,
    ) =>
      applyBatchEditToPaths(command, paths).catch((err) => {
        console.error(logMessage, err);
        toast.error(t(failedKey, { err }));
      });

    // A new copy beside the photo, added to the open album and stacked with its source when that is
    // on; a virtual copy made from a snapshot takes that snapshot's edit.
    const createCopy = async (
      command: Invokes,
      pathArg: 'path' | 'sourceVirtualPath',
      sourcePath: string,
      snapshot?: SnapshotSummary,
    ) => {
      const { activeAlbumId } = useLibraryStore.getState();
      const outputPath = await invoke<string>(command, {
        [pathArg]: sourcePath,
        targetAlbumId: activeAlbumId || null,
        copyNameSuffix: getEnabledCopySuffix(useSettingsStore.getState().appSettings),
        historyLabel: createdFromHistoryLabel(sourcePath, t, snapshot?.label),
        snapshotId: snapshot?.id ?? null,
      });
      await autoStackCreatedImages([{ sourcePath, outputPath }]);
      if (activeAlbumId) await refreshAlbumTree();
      await refreshImageList();
    };

    // Keeps the open album's view in step after photos left it.
    const showOnlyAlbumPhotos = (albumTree: AlbumItem[], albumId: string) => {
      const { activeAlbumId, setLibrary } = useLibraryStore.getState();
      const savedAlbum = activeAlbumId === albumId ? findAlbum(albumTree, albumId) : null;
      if (savedAlbum) {
        setLibrary((state) => ({
          imageList: state.imageList.filter((image) => savedAlbum.images.includes(image.path)),
        }));
      }
    };

    const removeFromAlbum = async (paths: string[]) => {
      const { activeAlbumId } = useLibraryStore.getState();
      if (!activeAlbumId) return;
      try {
        showOnlyAlbumPhotos(await removePhotosFromAlbum(activeAlbumId, paths), activeAlbumId);
      } catch (err) {
        toast.error(t('contextMenus.toasts.failedRemoveImages', { err }));
      }
    };

    // Lightroom Classic's B: adds the photos to the target album, or takes them out when all are in it.
    const toggleTargetAlbum = async (paths: string[]) => {
      const target = getTargetAlbum();
      if (!target) {
        toast.info(t('library.albums.noTargetAlbum'));
        return;
      }
      try {
        if (paths.every((path) => target.images.includes(path))) {
          showOnlyAlbumPhotos(await removePhotosFromAlbum(target.id, paths), target.id);
          toast.info(t('library.albums.removedFromAlbum', { count: paths.length, album: target.name }));
        } else {
          toastAddedToAlbum(t, await addPhotosToAlbum(target.id, paths), target.name);
        }
      } catch (err) {
        toast.error(t('contextMenus.toasts.failedAddToAlbum', { err }));
      }
    };

    const setAiTool = (key: string, enabled: boolean, label: string): PathCommand => ({
      canRun: canEdit,
      run: (paths) => applyAdjustmentsToPaths(paths, { [key]: enabled }, label),
    });
    const aiToolCommands = Object.fromEntries(
      aiBaseTools(t).flatMap(({ key, label, removeLabel, enable, remove }) => [
        [enable, setAiTool(key, true, label)],
        [remove, setAiTool(key, false, removeLabel)],
      ]),
    ) as Record<AiToolCommand, PathCommand>;

    const commands: Record<PhotoCommand, PathCommand> = {
      ...aiToolCommands,
      applyPreset: {
        canRun: hasPhotos,
        run: (imagePaths) =>
          setUI({
            presetBatchModalState: { isOpen: true, target: { imagePaths, folderPaths: [], includeSubfolders: false } },
          }),
      },
      autoAdjust: {
        canRun: canEdit,
        run: (paths) => {
          if (isEditedPhotoOnly(paths)) handleAutoAdjustments();
          else
            void runBatchEdit(
              Invokes.ApplyAutoAdjustmentsToPaths,
              paths,
              'contextMenus.toasts.failedApplyAuto',
              'Failed to apply auto adjustments to paths:',
            );
        },
      },
      autoLensCorrection: {
        canRun: canEdit,
        run: (paths) =>
          void runBatchEdit(
            Invokes.ApplyAutoLensCorrectionToPaths,
            paths,
            'contextMenus.toasts.failedApplyAutoLensCorrection',
            'Failed to apply auto lens correction to paths:',
          ),
      },
      autoStack: { canRun: () => true, run: (paths) => openCaptureTimeStackModal(paths) },
      // The photo open in Develop is levelled live in its Crop panel; the others in the background.
      autoStraighten: {
        canRun: canEdit,
        run: (paths) => {
          const openPath = useEditorStore.getState().selectedImage?.path;
          const others = paths.filter((path) => path !== openPath);
          if (others.length < paths.length) void handleAutoStraighten();
          if (others.length > 0)
            void runBatchEdit(
              Invokes.ApplyAutoStraightenToPaths,
              others,
              'contextMenus.toasts.failedAutoStraighten',
              'Failed to auto straighten paths:',
            );
        },
      },
      collage: {
        canRun: (paths) => hasPhotos(paths) && paths.length <= MAX_COLLAGE_PHOTOS,
        run: (paths) =>
          setUI({
            collageModalState: {
              isOpen: true,
              sourceImages: useLibraryStore.getState().imageList.filter((image) => paths.includes(image.path)),
            },
          }),
      },
      convertNegative: {
        canRun: hasPhotos,
        run: (targetPaths) => setUI({ negativeModalState: { isOpen: true, targetPaths } }),
      },
      createVirtualCopy: {
        canRun: isSinglePhoto,
        run: ([sourcePath]) =>
          void createCopy(Invokes.CreateVirtualCopy, 'sourceVirtualPath', sourcePath).catch((err) =>
            toast.error(t('contextMenus.toasts.failedCreateVirtualCopy', { err })),
          ),
      },
      cullSimilar: {
        canRun: (paths) => paths.length >= 2,
        run: (pathsToCull) =>
          setUI({ cullingModalState: { isOpen: true, progress: null, suggestions: null, error: null, pathsToCull } }),
      },
      denoise: {
        canRun: hasPhotos,
        run: (targetPaths) =>
          setUI({
            denoiseModalState: {
              isOpen: true,
              isProcessing: false,
              previewBase64: null,
              error: null,
              targetPaths,
              progressMessage: null,
              isRaw: useEditorStore.getState().selectedImage?.isRaw || false,
            },
          }),
      },
      duplicateFile: {
        canRun: isSinglePhoto,
        run: ([sourcePath]) =>
          void createCopy(Invokes.DuplicateFile, 'path', sourcePath).catch((err) => {
            console.error('Failed to duplicate file:', err);
            toast.error(t('contextMenus.toasts.failedDuplicate', { err }));
          }),
      },
      focusStack: mergeCommand('focusStack', refreshImageList),
      burstDenoise: mergeCommand('burstDenoise', refreshImageList),
      longExposure: mergeCommand('longExposure', refreshImageList),
      // Show in Library Folder (Plan items 136, 175), wherever the photo's folder is not the open one: the active
      // photo among `paths`, so a right-click passes the clicked photo and the menu bar and key the active one.
      goToFolder: {
        canRun: (paths) => {
          const path = getStackTargetPath(paths);
          const { currentFolderPath } = useLibraryStore.getState();
          return !!path && !!currentFolderPath && !isPhotoDirectlyIn(path, currentFolderPath);
        },
        run: (paths) => {
          const path = getStackTargetPath(paths);
          if (path) void handleGoToFolder(path);
        },
      },
      hdr: mergeCommand('hdr', refreshImageList),
      importLightroomEdits: {
        canRun: hasPhotos,
        run: (targetPaths) => {
          debouncedSave.flush();
          setUI({ lightroomImportModalState: { isOpen: true, targetPaths } });
        },
      },
      // Pair culling (Plan item 157): runs on any selection and says so when it holds no pair.
      keepRawOnly: { canRun: hasPhotos, run: (paths) => void keepPairSide('raw', paths) },
      keepRenderedOnly: { canRun: hasPhotos, run: (paths) => void keepPairSide('rendered', paths) },
      panorama: mergeCommand('panorama', refreshImageList),
      removeFromAlbum: {
        canRun: (paths) => hasPhotos(paths) && !!useLibraryStore.getState().activeAlbumId,
        run: (paths) => void removeFromAlbum(paths),
      },
      stackByName: { canRun: () => true, run: (paths) => openStackByNameModal(paths) },
      // Runs without a target too, so the key can say how to set one.
      toggleTargetAlbum: { canRun: hasPhotos, run: (paths) => void toggleTargetAlbum(paths) },
      unstack: unstackCommand,
      upgradeDehaze: {
        canRun: hasPhotos,
        run: (paths) =>
          void runBatchEdit(
            Invokes.UpgradeDehazeForPaths,
            paths,
            'contextMenus.toasts.failedUpgradeDehaze',
            'Failed to update the Dehaze of paths:',
          ),
      },
      upgradeLensCorrection: {
        canRun: hasPhotos,
        run: (paths) =>
          void runBatchEdit(
            Invokes.UpgradeLensCorrectionForPaths,
            paths,
            'contextMenus.toasts.failedUpgradeLensCorrection',
            'Failed to update the lens correction of paths:',
          ),
      },
      upgradeWhiteBalance: {
        canRun: hasPhotos,
        run: (paths) =>
          void runBatchEdit(
            Invokes.UpgradeWhiteBalanceForPaths,
            paths,
            'contextMenus.toasts.failedUpgradeWhiteBalance',
            'Failed to upgrade the white balance of paths:',
          ),
      },
    };

    /**
     * Reads the XMP files of a folder into the library (the folder menu's Read XMP from Folder), with a
     * progress bar. A photo whose edit is newer than its XMP's keeps it (`apply_xmp_adjustments`, Plan item 92).
     */
    const readXmpFromFolder = async (folderPath: string) => {
      const progress = showProgressToast(t('contextMenus.folders.readXmpReading'));
      const unlisten = await listen<{ current: number; total: number }>('xmp-read-progress', ({ payload }) => {
        const { current, total } = payload;
        progress.update(t('contextMenus.folders.readXmpProgress', { current, total }), current, total);
      });
      try {
        const { read, keptEdits } = await invoke<{ read: number; keptEdits: number }>(Invokes.ReadXmpFromFolder, {
          path: folderPath,
        });
        if (folderPath === useLibraryStore.getState().currentFolderPath) await refreshImageList();
        const summary = t('contextMenus.folders.readXmpSuccess', { count: read });
        progress.done(
          keptEdits > 0 ? `${summary}. ${t('contextMenus.folders.readXmpKeptEdits', { count: keptEdits })}` : summary,
        );
      } catch (err) {
        progress.fail(t('contextMenus.folders.readXmpFailed', { err }));
      } finally {
        unlisten();
      }
    };

    /** Create Virtual Copy from a snapshot of the photo open in Develop (History tab). */
    const createSnapshotCopy = (snapshot: SnapshotSummary) => {
      const sourcePath = useEditorStore.getState().selectedImage?.path;
      if (!sourcePath) return;
      void createCopy(Invokes.CreateVirtualCopy, 'sourceVirtualPath', sourcePath, snapshot).catch((err) =>
        toast.error(t('contextMenus.toasts.failedCreateVirtualCopy', { err })),
      );
    };

    return { commands, readXmpFromFolder, createSnapshotCopy };
  }, [applyAdjustmentsToPaths, handleAutoAdjustments, handleAutoStraighten, handleGoToFolder, refreshImageList, t]);
}
