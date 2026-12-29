import { useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import { useTranslation } from 'react-i18next';
import { useLibraryStore } from '../store/useLibraryStore';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { useProcessStore } from '../store/useProcessStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { Invokes, LibraryViewMode } from '../components/ui/AppProperties';
import { ImportSettings, Status } from '../components/ui/ExportImportProperties';
import { isCollectionView, isPathWithin, openFoldersOf } from '../utils/libraryViews';
import { getRejectedPathsForLoadedFolder } from '../utils/imageFlags';
import { getRejectedBreakdown } from '../utils/pairs';
import { debouncedSave } from './useEditorActions';
import { DEFAULT_IMPORT_TEMPLATE } from '../utils/filenameTemplates';
import { DEFAULT_DATE_FOLDER_FORMAT, pickImportFiles } from '../utils/importSettings';
import { showLoadingToastAfterDelay } from '../utils/progressToast';

/**
 * Asks before deleting for good the `count` items the Trash did not take (on a network drive,
 * say); `deleteForGood` runs only on the user's yes. Enter does not confirm it.
 */
export const confirmPermanentDelete = (message: string, count: number, deleteForGood: () => Promise<unknown>) =>
  useUIStore.getState().setUI({
    confirmModalState: {
      cancelText: i18n.t('library.delete.keep', { count }),
      confirmOnEnter: false,
      confirmText: i18n.t('library.delete.deleteForGood'),
      confirmVariant: 'destructive',
      isOpen: true,
      message,
      onConfirm: () => void deleteForGood(),
      title: i18n.t('library.delete.trashFailedTitle'),
    },
  });

export function useFileOperations(
  refreshImageList: () => Promise<void>,
  refreshAllFolderTrees: () => Promise<void>,
  handleImageSelect: (path: string) => void,
  handleBackToLibrary: () => void,
  sortedImageList: any[],
) {
  const { t } = useTranslation();

  const getParentDir = (filePath: string): string => {
    const separator = filePath.includes('/') ? '/' : '\\';
    const lastSeparatorIndex = filePath.lastIndexOf(separator);
    if (lastSeparatorIndex === -1) return '';
    return filePath.substring(0, lastSeparatorIndex);
  };

  const executeDelete = useCallback(
    async (pathsToDelete: Array<string>, options = { includeAssociated: false }) => {
      if (!pathsToDelete || pathsToDelete.length === 0) return;

      const { libraryActivePath, setLibrary } = useLibraryStore.getState();
      const { selectedImage } = useEditorStore.getState();

      const activePath = selectedImage ? selectedImage.path : libraryActivePath;
      let nextImagePath: string | null = null;

      if (activePath) {
        const physicalPath = activePath.split('?vc=')[0];
        const isActiveImageDeleted = pathsToDelete.some((p) => p === activePath || p === physicalPath);

        if (isActiveImageDeleted) {
          // Deleting an image also deletes its virtual copies.
          const isDeleted = (path: string) =>
            pathsToDelete.includes(path) || pathsToDelete.includes(path.split('?vc=')[0]);
          const currentIndex = sortedImageList.findIndex((img) => img.path === activePath);
          if (currentIndex !== -1) {
            const nextCandidate = sortedImageList.slice(currentIndex + 1).find((img) => !isDeleted(img.path));

            if (nextCandidate) {
              nextImagePath = nextCandidate.path;
            } else {
              const prevCandidate = sortedImageList
                .slice(0, currentIndex)
                .reverse()
                .find((img) => !isDeleted(img.path));

              if (prevCandidate) {
                nextImagePath = prevCandidate.path;
              }
            }
          }
        } else {
          nextImagePath = activePath;
        }
      }

      const hideDeletingNote = showLoadingToastAfterDelay(
        t('library.status.deleting', { count: pathsToDelete.length }),
      );
      try {
        const command = options.includeAssociated ? 'delete_files_with_associated' : 'delete_files_from_disk';
        const notTrashed = await invoke<string[]>(command, { paths: pathsToDelete, permanently: false });
        // The folder tree too, so its photo counts follow (Plan item 66).
        const refreshLibrary = () => Promise.all([refreshImageList(), refreshAllFolderTrees()]);
        await refreshLibrary();

        if (notTrashed.length > 0) {
          const count = notTrashed.length;
          confirmPermanentDelete(t('library.delete.trashFailedMessage', { count }), count, async () => {
            try {
              await invoke(command, { paths: notTrashed, permanently: true });
            } catch (err) {
              console.error('Failed to delete files:', err);
              toast.error(`Failed to delete files: ${err}`);
            }
            await refreshLibrary();
          });
        }

        if (selectedImage) {
          const physicalPath = selectedImage.path.split('?vc=')[0];
          const isFileBeingEditedDeleted = pathsToDelete.some((p) => p === selectedImage.path || p === physicalPath);

          if (isFileBeingEditedDeleted) {
            if (nextImagePath) {
              handleImageSelect(nextImagePath);
            } else {
              handleBackToLibrary();
            }
          }
        } else {
          if (nextImagePath) {
            setLibrary({ multiSelectedPaths: [nextImagePath], libraryActivePath: nextImagePath });
          } else {
            setLibrary({ multiSelectedPaths: [], libraryActivePath: null });
          }
        }
      } catch (err) {
        console.error('Failed to delete files:', err);
        toast.error(`Failed to delete files: ${err}`);
      } finally {
        hideDeletingNote();
      }
    },
    [refreshImageList, refreshAllFolderTrees, handleBackToLibrary, sortedImageList, handleImageSelect, t],
  );

  const handleDeleteSelected = useCallback(() => {
    const { multiSelectedPaths, imageList } = useLibraryStore.getState();
    const { setUI } = useUIStore.getState();

    const pathsToDelete = multiSelectedPaths;
    if (pathsToDelete.length === 0) {
      return;
    }

    const isSingle = pathsToDelete.length === 1;

    const selectionHasVirtualCopies =
      isSingle &&
      !pathsToDelete[0].includes('?vc=') &&
      imageList.some((image) => image.path.startsWith(`${pathsToDelete[0]}?vc=`));

    let modalTitle = 'Confirm Delete';
    let modalMessage = '';
    let confirmText = 'Delete';

    if (selectionHasVirtualCopies) {
      modalTitle = 'Delete Image and All Virtual Copies?';
      modalMessage = t('library.delete.messageVirtualCopies');
      confirmText = 'Delete All';
    } else {
      modalMessage = t('library.delete.message', { count: pathsToDelete.length });
      confirmText = 'Delete Selected Only';
    }

    setUI({
      confirmModalState: {
        confirmText,
        confirmVariant: 'destructive',
        isOpen: true,
        message: modalMessage,
        onConfirm: () => executeDelete(pathsToDelete, { includeAssociated: false }),
        title: modalTitle,
      },
    });
  }, [executeDelete, t]);

  // Bottom bar button and context menus: every Rejected photo of the loaded folder (none in collections).
  const handleDeleteRejected = useCallback(() => {
    const { imageList, currentFolderPath } = useLibraryStore.getState();
    const rejectedPaths = getRejectedPathsForLoadedFolder(imageList, currentFolderPath);
    if (rejectedPaths.length === 0) return;
    // What is left of each RAW+JPEG/HEIF shot (Plan item 157), when any rejected file belongs to a pair.
    const { wholePairs, renderedOnly, rawOnly, others } = getRejectedBreakdown(rejectedPaths, imageList);
    const breakdown =
      wholePairs + renderedOnly + rawOnly > 0
        ? [
            t('pairs.breakdownWholePairs', { count: wholePairs }),
            t('pairs.breakdownRenderedOnly', { count: renderedOnly }),
            t('pairs.breakdownRawOnly', { count: rawOnly }),
            ...(others > 0 ? [t('pairs.breakdownOthers', { count: others })] : []),
          ]
        : [];

    useUIStore.getState().setUI({
      confirmModalState: {
        confirmText: t('flags.deleteRejectedConfirm'),
        confirmVariant: 'destructive',
        isOpen: true,
        message: [t('flags.deleteRejectedMessage', { count: rejectedPaths.length }), breakdown.join('\n')]
          .filter(Boolean)
          .join('\n\n'),
        onConfirm: () => executeDelete(rejectedPaths, { includeAssociated: false }),
        title: t('flags.deleteRejected'),
      },
    });
  }, [executeDelete, t]);

  const handleCreateFolder = useCallback(
    async (folderName: string) => {
      const { folderActionTarget } = useUIStore.getState();

      if (folderName && folderName.trim() !== '' && folderActionTarget) {
        try {
          await invoke(Invokes.CreateFolder, { path: `${folderActionTarget}/${folderName.trim()}` });
          await refreshAllFolderTrees();
        } catch (err) {
          toast.error(`Failed to create folder: ${err}`);
        }
      }
    },
    [refreshAllFolderTrees],
  );

  const handleRenameFolder = useCallback(
    async (newName: string) => {
      const { folderActionTarget } = useUIStore.getState();
      const { rootPaths, currentFolderPath, activeFolderPaths, setLibrary } = useLibraryStore.getState();
      const { appSettings, handleSettingsChange } = useSettingsStore.getState();

      if (newName && newName.trim() !== '' && folderActionTarget) {
        try {
          const oldPath = folderActionTarget;
          const trimmedNewName = newName.trim();

          await invoke(Invokes.RenameFolder, { path: oldPath, newName: trimmedNewName });

          const parentDir = getParentDir(oldPath);
          const separator = oldPath.includes('/') ? '/' : '\\';
          const newPath = parentDir ? `${parentDir}${separator}${trimmedNewName}` : trimmedNewName;

          const isInRenamedFolder = (p: string) =>
            p === oldPath || p.startsWith(`${oldPath}/`) || p.startsWith(`${oldPath}\\`);
          const renamePath = (p: string) => (isInRenamedFolder(p) ? newPath + p.slice(oldPath.length) : p);

          const newAppSettings = { ...appSettings } as any;
          let settingsChanged = false;

          if (rootPaths.some(isInRenamedFolder)) {
            const newRoots = rootPaths.map(renamePath);
            setLibrary({ rootPaths: newRoots });
            newAppSettings.rootFolders = newRoots;
            settingsChanged = true;
          }
          if (currentFolderPath && isInRenamedFolder(currentFolderPath)) {
            setLibrary({ currentFolderPath: renamePath(currentFolderPath) });
          } else if (
            activeFolderPaths.some(isInRenamedFolder) ||
            (openFoldersOf({ currentFolderPath, activeFolderPaths }).some((folder) => isPathWithin(oldPath, folder)) &&
              appSettings?.libraryViewMode === LibraryViewMode.Recursive)
          ) {
            // A view of several folders, or the recursive view of a parent folder, still lists the old paths.
            setLibrary((state) => ({
              activeFolderPaths: activeFolderPaths.map(renamePath),
              selectedFolderPaths: state.selectedFolderPaths.map(renamePath),
            }));
            await refreshImageList();
          }

          const currentPins = appSettings?.pinnedFolders || [];
          if (currentPins.some(isInRenamedFolder)) {
            const newPins = currentPins.map(renamePath).sort((a: string, b: string) => a.localeCompare(b));
            newAppSettings.pinnedFolders = newPins;
            settingsChanged = true;
          }

          if (settingsChanged) {
            handleSettingsChange(newAppSettings);
          }

          await refreshAllFolderTrees();
        } catch (err) {
          toast.error(`Failed to rename folder: ${err}`);
        }
      }
    },
    [refreshAllFolderTrees, refreshImageList],
  );

  const handleSaveRename = useCallback(
    async (nameTemplate: string, texts: Array<string> | null) => {
      const { renameTargetPaths, setUI } = useUIStore.getState();
      const { selectedImage } = useEditorStore.getState();
      const { libraryActivePath, setLibrary } = useLibraryStore.getState();

      if (renameTargetPaths.length > 0 && nameTemplate) {
        try {
          // A pending edit must reach the old name's sidecar before it moves,
          // or it would write a new sidecar under the old name afterwards.
          debouncedSave.flush();
          const newPaths: Array<string> = await invoke(Invokes.RenameFiles, {
            nameTemplate,
            paths: renameTargetPaths,
            texts,
          });

          await refreshImageList();

          if (selectedImage && renameTargetPaths.includes(selectedImage.path)) {
            const oldPathIndex = renameTargetPaths.indexOf(selectedImage.path);
            if (newPaths[oldPathIndex]) {
              handleImageSelect(newPaths[oldPathIndex]);
            } else {
              handleBackToLibrary();
            }
          }

          if (libraryActivePath && renameTargetPaths.includes(libraryActivePath)) {
            const oldPathIndex = renameTargetPaths.indexOf(libraryActivePath);
            if (newPaths[oldPathIndex]) {
              setLibrary({ libraryActivePath: newPaths[oldPathIndex] });
            } else {
              setLibrary({ libraryActivePath: null });
            }
          }

          setLibrary({ multiSelectedPaths: newPaths });
        } catch (err) {
          toast.error(`Failed to rename files: ${err}`);
        }
      }
      setUI({ renameTargetPaths: [] });
    },
    [refreshImageList, handleImageSelect, handleBackToLibrary],
  );

  // Sequence numbers follow the grid's order, as in Lightroom Classic, not the order the
  // photos were selected in; photos the grid does not show keep their order at the end.
  const handleRenameFiles = useCallback(
    (paths: Array<string>) => {
      if (paths && paths.length > 0) {
        const gridIndex = new Map(sortedImageList.map((image, index) => [image.path, index]));
        const ordered = [...paths].sort(
          (a, b) =>
            (gridIndex.get(a) ?? Infinity) - (gridIndex.get(b) ?? Infinity) || paths.indexOf(a) - paths.indexOf(b),
        );
        useUIStore.getState().setUI({ renameTargetPaths: ordered, isRenameFileModalOpen: true });
      }
    },
    [sortedImageList],
  );

  const startImportFiles = useCallback(
    async (sourcePaths: string[], destinationFolder: string, settings: ImportSettings) => {
      if (sourcePaths.length === 0 || !destinationFolder) return;

      try {
        await invoke(Invokes.ImportFiles, { destinationFolder, settings, sourcePaths });
      } catch (err) {
        console.error('Failed to start import:', err);
        useProcessStore
          .getState()
          .setImportState({ status: Status.Error, errorMessage: `Failed to start import: ${err}` });
      }
    },
    [],
  );

  const handleStartImport = useCallback(
    async (settings: ImportSettings, destination: string, sourcePaths: Array<string>) => {
      await startImportFiles(sourcePaths, destination, settings);
    },
    [startImportFiles],
  );

  /**
   * Opens the Import dialog, which picks its own source; `targetPath` is the folder it was
   * started on. Android has no dialog: the photos picked import into that folder at once.
   */
  const handleImportClick = useCallback(
    async (targetPath: string | null = null) => {
      if (useSettingsStore.getState().osPlatform !== 'android') {
        useUIStore.getState().setUI({ importSourcePaths: [], importTargetFolder: targetPath, isImportModalOpen: true });
        return;
      }
      const files = await pickImportFiles();
      const androidTarget = targetPath ?? useLibraryStore.getState().currentFolderPath;
      if (!files || !androidTarget) return;
      await startImportFiles(files, androidTarget, {
        filenameTemplate: DEFAULT_IMPORT_TEMPLATE,
        organizeByDate: false,
        dateFolderFormat: DEFAULT_DATE_FOLDER_FORMAT,
        deleteAfterImport: false,
      });
    },
    [startImportFiles],
  );

  const handlePasteFiles = useCallback(
    async (mode = 'copy') => {
      const { copiedFilePaths, setProcess } = useProcessStore.getState();
      const { currentFolderPath, setLibrary } = useLibraryStore.getState();

      if (copiedFilePaths.length === 0 || !currentFolderPath || isCollectionView(currentFolderPath)) return;

      try {
        if (mode === 'copy') {
          await invoke(Invokes.CopyFiles, { sourcePaths: copiedFilePaths, destinationFolder: currentFolderPath });
        } else {
          await invoke(Invokes.MoveFiles, { sourcePaths: copiedFilePaths, destinationFolder: currentFolderPath });
          setProcess({ copiedFilePaths: [] });
          setLibrary({ multiSelectedPaths: [] });
          await refreshAllFolderTrees();
        }
        await refreshImageList();
      } catch (err) {
        toast.error(`Failed to ${mode} files: ${err}`);
      }
    },
    [refreshImageList, refreshAllFolderTrees],
  );

  return {
    executeDelete,
    handleDeleteSelected,
    handleDeleteRejected,
    handleCreateFolder,
    handleRenameFolder,
    handleSaveRename,
    handleRenameFiles,
    handleStartImport,
    startImportFiles,
    handleImportClick,
    handlePasteFiles,
  };
}
