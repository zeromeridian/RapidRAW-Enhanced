import { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
import { convertFileSrc } from '@tauri-apps/api/core';
import { invoke } from '@tauri-apps/api/core';
import { AlbumPublished, AlbumUploadProgress, ImportReport, Status } from '../components/ui/ExportImportProperties';
import { Invokes, LibraryViewMode } from '../components/ui/AppProperties';
import type { ImageEditState, ImageFile, Progress, XmpStackMetadata } from '../components/ui/AppProperties';
import { useProcessStore } from '../store/useProcessStore';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { usePublishStore } from '../store/usePublishStore';
import { toast } from 'react-toastify';
import { refreshPreviousImport } from '../utils/albums';
import { autoStackCreatedImages } from '../utils/autoStacking';
import { BackgroundAiProgress, finishBackgroundAiProgress, showBackgroundAiProgress } from '../utils/backgroundAiToast';
import { mergeXmpImageStacks } from '../utils/imageStacks';
import { globalImageCache } from '../utils/ImageLRUCache';
import { isCollectionView, isPathWithin } from '../utils/libraryViews';
import { applyKeywordOperationToSets, applyKeywordOperationToTag, getKeywordSets } from '../utils/keywords';
import i18n from 'i18next';

interface KeywordJobProgress {
  done: number;
  total: number;
  updated: Array<[string, string[] | null]>;
}

interface KeywordJobFinished {
  done: number;
  failed: number;
  cancelled: boolean;
}

interface TauriListenerProps {
  refreshAllFolderTrees: () => void;
  handleSelectSubfolder: (path: string, isNewRoot?: boolean, preloadedImages?: any[], expandParents?: boolean) => void;
  handleSelectPreviousImport: (preserveEditor?: boolean) => Promise<void>;
  refreshPreviousImportView: (rereadShown: boolean) => Promise<void>;
  refreshImageList: () => void;
  markGenerated: (path: string) => void;
  resetGenerated: () => void;
}

const EVENT_BATCH_INTERVAL_MS = 200;

/** Payload of the backend's `editor-round-trip-saved` event. */
interface EditorRoundTripSaved {
  sourcePath: string;
  outputPath: string;
  /** The first save of this copy, which the Library has not listed yet. */
  isNew: boolean;
}

/** Payload of the backend's `editor-round-trip-failed` event: the editor quit right after starting. */
interface EditorRoundTripFailed {
  sourcePath: string;
  message: string;
}

/** Whether `path` belongs in the open folder view, flat or recursive. */
const isShownInLibrary = (path: string) => {
  const folder = useLibraryStore.getState().currentFolderPath;
  if (!folder || isCollectionView(folder)) return false;
  const parent = path.slice(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')));
  if (parent === folder) return true;
  return (
    useSettingsStore.getState().appSettings?.libraryViewMode === LibraryViewMode.Recursive &&
    (path.startsWith(`${folder}/`) || path.startsWith(`${folder}\\`))
  );
};

export function useTauriListeners({
  refreshAllFolderTrees,
  handleSelectSubfolder,
  handleSelectPreviousImport,
  refreshPreviousImportView,
  refreshImageList,
  markGenerated,
  resetGenerated,
}: TauriListenerProps) {
  const refs = useRef({
    refreshAllFolderTrees,
    handleSelectSubfolder,
    handleSelectPreviousImport,
    refreshPreviousImportView,
    refreshImageList,
    markGenerated,
    resetGenerated,
  });

  useEffect(() => {
    refs.current = {
      refreshAllFolderTrees,
      handleSelectSubfolder,
      handleSelectPreviousImport,
      refreshPreviousImportView,
      refreshImageList,
      markGenerated,
      resetGenerated,
    };
  });

  const thumbnailBuffer = useRef<Record<string, string>>({});
  const ratingBuffer = useRef<Record<string, number>>({});
  const editStatusBuffer = useRef<Record<string, ImageEditState>>({});
  const metadataBuffer = useRef<
    Record<string, ImageEditState & { rating: number; tags: string[] | null; xmpStack: XmpStackMetadata | null }>
  >({});
  const flushHandle = useRef<number | null>(null);

  useEffect(() => {
    let isEffectActive = true;

    const flushThumbnailBatch = () => {
      flushHandle.current = null;
      if (!isEffectActive) return;

      const pendingThumbs = thumbnailBuffer.current;
      const pendingRatings = ratingBuffer.current;
      const pendingEdits = editStatusBuffer.current;
      let pendingMetadata = metadataBuffer.current;

      thumbnailBuffer.current = {};
      ratingBuffer.current = {};
      editStatusBuffer.current = {};
      metadataBuffer.current = {};

      if (Object.keys(pendingThumbs).length > 0) {
        useProcessStore.getState().setProcess((state) => {
          // A thumbnail replaces the camera preview its cell showed meanwhile.
          const cameraPreviewPaths = { ...state.cameraPreviewPaths };
          Object.keys(pendingThumbs).forEach((path) => delete cameraPreviewPaths[path]);
          return { thumbnails: { ...state.thumbnails, ...pendingThumbs }, cameraPreviewPaths };
        });
      }

      const metadataPaths = Object.keys(pendingMetadata);
      const activePaths = new Set(useLibraryStore.getState().imageList.map((image) => image.path));
      Object.entries(pendingRatings).forEach(([path, rating]) => {
        if (!activePaths.has(path)) delete pendingRatings[path];
      });
      Object.keys(pendingEdits).forEach((path) => {
        if (!activePaths.has(path)) delete pendingEdits[path];
      });
      metadataPaths.forEach((path) => {
        const metadata = pendingMetadata[path];
        if (activePaths.has(path)) pendingRatings[path] = metadata.rating;
      });

      if (Object.keys(pendingRatings).length > 0 || Object.keys(pendingEdits).length > 0 || metadataPaths.length > 0) {
        useLibraryStore.getState().setLibrary((state) => ({
          imageRatings: { ...state.imageRatings, ...pendingRatings },
          imageList: state.imageList.map((img) => {
            const metadata = pendingMetadata[img.path];
            const thumbnailEdit = pendingEdits[img.path];
            if (!metadata && thumbnailEdit === undefined) return img;
            const edit = metadata ?? thumbnailEdit;
            return {
              ...img,
              is_edited: edit.is_edited,
              is_upscaled: edit.is_upscaled,
              lut: edit.lut,
              tags: metadata?.tags ?? img.tags,
              rating: metadata?.rating ?? img.rating,
              xmpStack: metadata ? metadata.xmpStack : img.xmpStack,
              metadataPending: metadata ? false : img.metadataPending,
            };
          }),
        }));

        if (metadataPaths.some((path) => pendingMetadata[path].xmpStack)) {
          const settingsState = useSettingsStore.getState();
          if (settingsState.appSettings) {
            const imageList = useLibraryStore.getState().imageList;
            const imageStacks = mergeXmpImageStacks(settingsState.appSettings.imageStacks || [], imageList);
            if (JSON.stringify(imageStacks) !== JSON.stringify(settingsState.appSettings.imageStacks || [])) {
              settingsState.setAppSettings({ ...settingsState.appSettings, imageStacks });
            }
          }
        }
      }
    };

    const scheduleFlush = () => {
      if (flushHandle.current !== null) return;
      // Metadata workers can finish thousands of small sidecar reads per second.
      // Coalesce their events so React does not repeatedly scan a very large
      // image list once per animation frame while the user is interacting.
      flushHandle.current = window.setTimeout(flushThumbnailBatch, EVENT_BATCH_INTERVAL_MS);
    };

    // Photos an import adds to Previous Import are listed in batches, not one read each.
    let previousImportRefresh: number | null = null;
    const schedulePreviousImportRefresh = () => {
      if (previousImportRefresh !== null) return;
      previousImportRefresh = window.setTimeout(() => {
        previousImportRefresh = null;
        if (isEffectActive) void refs.current.refreshPreviousImportView(false);
      }, EVENT_BATCH_INTERVAL_MS);
    };

    /** The progress, ready, error and cancelled events of an AI result that replaces the base image. */
    const listenToAiBaseStage = (
      eventPrefix: string,
      progressKey: 'aiDenoiseProgress' | 'aiUpscaleProgress',
      enabledKey: 'aiDenoiseEnabled' | 'aiUpscaleEnabled',
      failureLabel: string,
    ) => {
      /** Ends `path`'s run without a result: its progress goes and the effect is switched off. */
      const endWithoutResult = (path: string) =>
        useEditorStore.getState().setEditor((state) => {
          const { [path]: _, ...progress } = state[progressKey];
          return {
            [progressKey]: progress,
            ...(state.selectedImage?.path === path
              ? { adjustments: { ...state.adjustments, [enabledKey]: false } }
              : {}),
          };
        });

      return [
        listen<{ path: string; progress: number }>(`${eventPrefix}-progress`, (event) => {
          if (!isEffectActive) return;
          const { path, progress } = event.payload;
          useEditorStore
            .getState()
            .setEditor((state) => ({ [progressKey]: { ...state[progressKey], [path]: progress } }));
        }),
        listen<string>(`${eventPrefix}-ready`, (event) => {
          if (!isEffectActive) return;
          useEditorStore.getState().setEditor((state) => {
            const { [event.payload]: _, ...progress } = state[progressKey];
            return {
              [progressKey]: progress,
              ...(state.selectedImage?.path === event.payload ? { adjustments: { ...state.adjustments } } : {}),
            };
          });
        }),
        listen<{ path: string; error: string }>(`${eventPrefix}-error`, (event) => {
          if (!isEffectActive) return;
          const { path, error } = event.payload;
          toast.error(`${failureLabel} failed: ${error}`);
          endWithoutResult(path);
        }),
        listen<string>(`${eventPrefix}-cancelled`, (event) => {
          if (isEffectActive) endWithoutResult(event.payload);
        }),
      ];
    };

    const listeners = [
      ...listenToAiBaseStage('ai-denoise', 'aiDenoiseProgress', 'aiDenoiseEnabled', 'AI denoise'),
      ...listenToAiBaseStage('ai-upscale', 'aiUpscaleProgress', 'aiUpscaleEnabled', 'AI super resolution'),
      listen<BackgroundAiProgress>('ai-background-progress', (event) => {
        if (isEffectActive) showBackgroundAiProgress(event.payload);
      }),
      listen<BackgroundAiProgress>('ai-background-finished', (event) => {
        if (isEffectActive) finishBackgroundAiProgress(event.payload);
      }),
      listen('preview-update-uncropped', (event: any) => {
        if (isEffectActive) useEditorStore.getState().setEditor({ uncroppedAdjustedPreviewUrl: event.payload });
      }),
      listen('analytics-update', (event: any) => {
        if (isEffectActive && event.payload.path === useEditorStore.getState().selectedImage?.path) {
          const update: { histogram?: any; waveform?: any } = {};
          if (event.payload.histogram != null) update.histogram = event.payload.histogram;
          if (event.payload.waveform != null) update.waveform = event.payload.waveform;
          useEditorStore.getState().setEditor(update);
        }
      }),
      listen('open-with-file', (event: any) => {
        if (isEffectActive) useProcessStore.getState().setProcess({ initialFileToOpen: event.payload as string });
      }),
      listen('external-edit-session', (event: any) => {
        if (isEffectActive) useProcessStore.getState().setProcess({ externalEditSession: event.payload });
      }),
      listen('thumbnail-progress', (event: any) => {
        if (isEffectActive)
          useProcessStore
            .getState()
            .setProcess({ thumbnailProgress: { current: event.payload.current, total: event.payload.total } });
      }),
      listen<Progress>('folder-thumbnail-progress', (event) => {
        if (isEffectActive) useProcessStore.getState().setProcess({ folderThumbnailProgress: event.payload });
      }),
      listen('thumbnail-generation-complete', () => {
        if (isEffectActive) useProcessStore.getState().setProcess({ thumbnailProgress: { current: 0, total: 0 } });
      }),
      listen('thumbnail-generated', (event: any) => {
        if (!isEffectActive) return;
        const { path, thumbnailPath, version, rating, is_edited, is_upscaled, lut, data } = event.payload;

        if (thumbnailPath) {
          const url = convertFileSrc(thumbnailPath.replace(/\\/g, '/'));
          // A thumbnail rendered again under the same file name needs a new URL, or the
          // webview keeps showing the image it already loaded for it.
          thumbnailBuffer.current[path] = version ? `${url}?v=${version}` : url;
          refs.current.markGenerated(path);
        } else if (data) {
          thumbnailBuffer.current[path] = data;
          refs.current.markGenerated(path);
        }
        if (rating !== undefined) {
          ratingBuffer.current[path] = rating;
        }
        if (is_edited !== undefined) {
          editStatusBuffer.current[path] = { is_edited, is_upscaled, lut };
        }
        if (thumbnailPath || data || rating !== undefined || is_edited !== undefined) {
          scheduleFlush();
        }
      }),
      listen<{ path: string; data: string }>('thumbnail-camera-preview', (event) => {
        if (!isEffectActive) return;
        const { path, data } = event.payload;
        // Only an empty cell takes it: an older thumbnail is closer to the edit.
        if (thumbnailBuffer.current[path] || useProcessStore.getState().thumbnails[path]) return;
        useProcessStore.getState().setProcess((state) => ({
          thumbnails: { ...state.thumbnails, [path]: data },
          cameraPreviewPaths: { ...state.cameraPreviewPaths, [path]: true },
        }));
      }),
      listen<{ cleared: boolean }>('thumbnails-invalidated', (event) => {
        if (!isEffectActive) return;
        if (event.payload.cleared) {
          // The cache files are gone: show empty cells until the new thumbnails arrive.
          thumbnailBuffer.current = {};
          useProcessStore.getState().setProcess({ thumbnails: {}, cameraPreviewPaths: {} });
        }
        refs.current.resetGenerated();
      }),
      listen('preset-batch-image-applied', (event: any) => {
        if (isEffectActive && event.payload?.path) {
          globalImageCache.delete(event.payload.path);
        }
      }),
      listen('image-metadata-loaded', (event: any) => {
        if (!isEffectActive) return;
        const { path, rating, is_edited, is_upscaled, lut, tags, xmpStack } = event.payload;
        metadataBuffer.current[path] = { rating, is_edited, is_upscaled, lut, tags, xmpStack };
        scheduleFlush();
      }),
      listen('ai-model-download-start', (event: any) => {
        if (isEffectActive) useProcessStore.getState().setProcess({ aiModelDownloadStatus: event.payload });
      }),
      listen('ai-model-download-finish', () => {
        if (isEffectActive) useProcessStore.getState().setProcess({ aiModelDownloadStatus: null });
      }),
      listen<{ path: string; folders: string[] }>('listing-unreadable-folders', (event) => {
        if (!isEffectActive) return;
        const { path, folders } = event.payload;
        const shown = folders.slice(0, 3).join(', ') + (folders.length > 3 ? ', …' : '');
        // One toast per folder: a refresh of the same listing does not stack another.
        toast.warning(i18n.t('library.folders.unreadable', { count: folders.length, folders: shown }), {
          toastId: `unreadable-${path}`,
        });
      }),
      listen<{ path: string }>('noise-reduction-failed', (event) => {
        if (!isEffectActive) return;
        // Every preview render reports it: one toast per photo.
        toast.warning(i18n.t('adjustments.details.noiseReductionFailed'), {
          toastId: `noise-reduction-failed-${event.payload.path}`,
        });
      }),
      listen('indexing-started', (event: any) => {
        if (isEffectActive)
          useProcessStore.getState().setProcess({
            isIndexing: true,
            indexingFolderPath: event.payload?.folderPath ?? null,
            indexingJobId: event.payload?.jobId ?? null,
            indexingProgress: { current: 0, total: 0 },
          });
      }),
      listen('indexing-progress', (event: any) => {
        const process = useProcessStore.getState();
        if (isEffectActive && (event.payload?.jobId == null || event.payload.jobId === process.indexingJobId)) {
          process.setProcess({ indexingProgress: event.payload });
        }
      }),
      listen('indexing-finished', (event: any) => {
        if (isEffectActive) {
          const process = useProcessStore.getState();
          if (event.payload?.jobId != null && event.payload.jobId !== process.indexingJobId) return;
          const indexedPath = event.payload?.folderPath ?? process.indexingFolderPath;
          process.setProcess({
            isIndexing: false,
            indexingFolderPath: null,
            indexingJobId: null,
            indexingProgress: { current: 0, total: 0 },
          });
          // Reload only when indexing wrote new tags; a no-op run (AI tagging off) would list the folder twice.
          const currentPath = useLibraryStore.getState().currentFolderPath;
          if (event.payload?.changedCount > 0 && currentPath && (!indexedPath || currentPath === indexedPath)) {
            refs.current.refreshImageList();
          }
        }
      }),
      listen('indexing-error', (event: any) => {
        if (!isEffectActive) return;
        const process = useProcessStore.getState();
        if (event.payload?.jobId != null && event.payload.jobId !== process.indexingJobId) return;
        process.setProcess({
          isIndexing: false,
          indexingFolderPath: null,
          indexingJobId: null,
          indexingProgress: { current: 0, total: 0 },
        });
        console.error('Background indexing failed:', event.payload?.error ?? event.payload);
      }),
      listen('batch-export-progress', (event: any) => {
        if (isEffectActive) useProcessStore.getState().setExportState({ progress: event.payload });
      }),
      listen('export-complete', async (event: any) => {
        if (isEffectActive) {
          useProcessStore.getState().setExportState({ status: Status.Success });
          const exports = Array.isArray(event.payload?.exports) ? event.payload.exports : [];
          await autoStackCreatedImages(exports, true);
          // Untracked exports (external-edit renders, `--edit` sessions) add nothing to the Library.
          if (exports.length > 0 && useLibraryStore.getState().currentFolderPath) {
            await refs.current.refreshImageList();
          }
        }
      }),
      listen<EditorRoundTripSaved>('editor-round-trip-saved', async (event) => {
        if (!isEffectActive) return;
        const { sourcePath, outputPath, isNew } = event.payload;
        if (!isNew) {
          globalImageCache.delete(outputPath);
          invoke<number>(Invokes.RegenerateThumbnails, { paths: [outputPath] }).catch((reason) =>
            console.error('Failed to regenerate the external-edit thumbnail:', reason),
          );
          return;
        }
        if (isShownInLibrary(outputPath)) {
          // Add only the new copy; rescanning the folder would reread every image's EXIF.
          const [image] = await invoke<ImageFile[]>(Invokes.GetAlbumImages, { paths: [outputPath] });
          if (image) {
            useLibraryStore
              .getState()
              .setLibrary((state) =>
                state.imageList.some((listed) => listed.path === image.path)
                  ? {}
                  : { imageList: [...state.imageList, image] },
              );
          }
        }
        await autoStackCreatedImages([{ sourcePath, outputPath }]);
      }),
      listen<EditorRoundTripFailed>('editor-round-trip-failed', (event) => {
        if (isEffectActive) toast.error(event.payload.message);
      }),
      listen<AlbumUploadProgress>('album-upload-progress', (event) => {
        if (!isEffectActive) return;
        const { current, total } = event.payload;
        useProcessStore
          .getState()
          .setExportState({ status: Status.Exporting, isUploading: true, progress: { current, total } });
      }),
      listen<AlbumPublished>('album-published', (event) => {
        if (!isEffectActive) return;
        const { albumId, written, deleted, error } = event.payload;
        if (usePublishStore.getState().publishingAlbumId === albumId) {
          usePublishStore.setState({ publishingAlbumId: null });
        }
        // An SFTP Publish ends here, after its upload; a folder Publish ended with its export.
        const process = useProcessStore.getState();
        if (process.exportState.isUploading) {
          process.setExportState({
            status: error ? Status.Error : Status.Success,
            errorMessage: error ?? '',
            isUploading: false,
          });
        }
        if (error) toast.error(i18n.t('export.publish.failed', { error }));
        else toast.success(i18n.t('export.publish.done', { written, deleted }));
      }),
      listen('export-error', (event: any) => {
        if (isEffectActive) {
          const message = typeof event.payload === 'string' ? event.payload : 'Unknown error';
          useProcessStore.getState().setExportState({
            status: Status.Error,
            errorMessage: message,
          });
        }
      }),
      listen('export-cancelling', () => {
        if (isEffectActive) useProcessStore.getState().setExportState({ status: Status.Cancelling });
      }),
      listen('export-cancelled', () => {
        if (isEffectActive) useProcessStore.getState().setExportState({ status: Status.Cancelled, isUploading: false });
      }),
      listen('import-start', (event: any) => {
        if (!isEffectActive) return;
        useProcessStore.getState().setImportState({
          errorMessage: '',
          path: '',
          progress: { current: 0, total: event.payload.total },
          status: Status.Importing,
        });
        // The Library shows Previous Import as it fills (Lightroom Classic); an open editor stays open.
        const isLibraryGridShown =
          useUIStore.getState().activeView === 'library' && !useEditorStore.getState().selectedImage;
        void refs.current
          .handleSelectPreviousImport(!isLibraryGridShown)
          // Photos added while it opened.
          .then(() => refs.current.refreshPreviousImportView(false));
      }),
      listen<string>('previous-import-added', (event) => {
        if (!isEffectActive) return;
        useLibraryStore.getState().setLibrary((state) => ({
          previousImportPaths: state.previousImportPaths?.includes(event.payload)
            ? state.previousImportPaths
            : [...(state.previousImportPaths ?? []), event.payload],
        }));
        schedulePreviousImportRefresh();
      }),
      listen('import-progress', (event: any) => {
        if (isEffectActive)
          useProcessStore.getState().setImportState({
            path: event.payload.path,
            progress: { current: event.payload.current, total: event.payload.total },
          });
      }),
      listen<ImportReport>('import-complete', (event) => {
        if (isEffectActive) {
          const report = event.payload;
          useProcessStore
            .getState()
            .setImportState({ status: report.cancelled ? Status.Cancelled : Status.Success, report });
          // A destination outside the Library joins it (owner 2026-11-19).
          const { rootPaths, setLibrary } = useLibraryStore.getState();
          if (report.imported.length > 0 && !rootPaths.some((root) => isPathWithin(report.destination, root))) {
            const newRootPaths = [...rootPaths, report.destination];
            setLibrary({ rootPaths: newRootPaths });
            const { appSettings, handleSettingsChange } = useSettingsStore.getState();
            if (appSettings) handleSettingsChange({ ...appSettings, rootFolders: newRootPaths });
          }
          refs.current.refreshAllFolderTrees();
          const currentPath = useLibraryStore.getState().currentFolderPath;
          if (currentPath && !isCollectionView(currentPath)) {
            refs.current.handleSelectSubfolder(currentPath, false);
          }
          // Read again with the keywords and metadata the import gave its photos at the end.
          void refreshPreviousImport().then(() => refs.current.refreshPreviousImportView(true));
        }
      }),
      listen('import-error', (event: any) => {
        if (isEffectActive)
          useProcessStore.getState().setImportState({
            status: Status.Error,
            errorMessage: typeof event.payload === 'string' ? event.payload : 'Unknown error',
          });
      }),
      listen<KeywordJobProgress>('keyword-job-progress', (event) => {
        if (!isEffectActive) return;
        const { done, total, updated } = event.payload;
        useProcessStore
          .getState()
          .setProcess((state) => ({ keywordJob: state.keywordJob && { ...state.keywordJob, done, total } }));
        const newTags = new Map(updated);
        useLibraryStore.getState().setLibrary((state) => ({
          imageList: state.imageList.map((image) =>
            newTags.has(image.path) ? { ...image, tags: newTags.get(image.path) ?? null } : image,
          ),
        }));
      }),
      listen<KeywordJobFinished>('keyword-job-finished', (event) => {
        if (!isEffectActive) return;
        const { done, failed, cancelled } = event.payload;
        const operation = useProcessStore.getState().keywordJob?.operation;
        useProcessStore.getState().setProcess({ keywordJob: null });
        if (failed > 0) toast.error(i18n.t('editor.tagging.keywordJobFailed', { count: failed }));
        else if (cancelled) toast.info(i18n.t('editor.tagging.keywordJobCancelled', { count: done }));
        else toast.success(i18n.t('editor.tagging.keywordJobDone', { count: done }));
        if (!operation) return;

        const { appSettings, handleSettingsChange } = useSettingsStore.getState();
        if (appSettings && !cancelled) {
          void handleSettingsChange({
            ...appSettings,
            keywordSets: applyKeywordOperationToSets(getKeywordSets(appSettings), operation),
          });
        }
        // A renamed or moved keyword of the keyword view is followed; a deleted one is dropped.
        const { activeKeywords } = useLibraryStore.getState();
        const nextKeywords = activeKeywords.map((tag) => applyKeywordOperationToTag(tag, operation));
        if (nextKeywords.some((tag, index) => tag !== activeKeywords[index])) {
          const remaining = nextKeywords.filter((tag): tag is string => !!tag);
          if (remaining.length > 0) useUIStore.getState().keywordSelectHandler?.(remaining);
          else refs.current.refreshImageList();
        }
      }),
      listen('denoise-progress', (event: any) => {
        if (isEffectActive)
          useUIStore.getState().setUI((state) => ({
            denoiseModalState: { ...state.denoiseModalState, progressMessage: event.payload as string },
          }));
      }),
      listen('denoise-complete', (event: any) => {
        if (isEffectActive) {
          const payload = event.payload;
          const isObject = typeof payload === 'object' && payload !== null;
          useUIStore.getState().setUI((state) => ({
            denoiseModalState: {
              ...state.denoiseModalState,
              isProcessing: false,
              previewBase64: isObject ? payload.denoised : payload,
              originalBase64: isObject ? payload.original : null,
              progressMessage: null,
            },
          }));
        }
      }),
      listen('denoise-error', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            denoiseModalState: {
              ...state.denoiseModalState,
              isProcessing: false,
              error: String(event.payload),
              progressMessage: null,
            },
          }));
        }
      }),
      listen('wgpu-frame-ready', (event: any) => {
        if (isEffectActive && event.payload?.path === useEditorStore.getState().selectedImage?.path) {
          useEditorStore.getState().setEditor({ hasRenderedFirstFrame: true });
        }
      }),
      listen('panorama-progress', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => {
            if (state.panoramaModalState.finalImageBase64 || state.panoramaModalState.error) return state;
            return { panoramaModalState: { ...state.panoramaModalState, progressMessage: event.payload } };
          });
        }
      }),
      listen('panorama-complete', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            panoramaModalState: {
              ...state.panoramaModalState,
              error: null,
              finalImageBase64: event.payload.base64,
              isProcessing: false,
              progressMessage: null,
            },
          }));
        }
      }),
      listen('panorama-error', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            panoramaModalState: {
              ...state.panoramaModalState,
              error: String(event.payload),
              finalImageBase64: null,
              isProcessing: false,
              progressMessage: null,
            },
          }));
        }
      }),
      listen('hdr-progress', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            hdrModalState: {
              ...state.hdrModalState,
              error: null,
              finalImageBase64: null,
              isOpen: true,
              progressMessage: event.payload,
            },
          }));
        }
      }),
      listen('hdr-complete', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            hdrModalState: {
              ...state.hdrModalState,
              error: null,
              finalImageBase64: event.payload.base64,
              isProcessing: false,
              progressMessage: 'Hdr Ready',
            },
          }));
        }
      }),
      listen('hdr-error', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            hdrModalState: {
              ...state.hdrModalState,
              error: String(event.payload),
              finalImageBase64: null,
              isProcessing: false,
              progressMessage: 'An error occurred.',
            },
          }));
        }
      }),
      listen('culling-start', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            cullingModalState: {
              ...state.cullingModalState,
              isOpen: true,
              progress: { current: 0, total: event.payload, stage: 'Initializing...' },
              suggestions: null,
              error: null,
            },
          }));
        }
      }),
      listen('culling-progress', (event: any) => {
        if (isEffectActive) {
          useUIStore
            .getState()
            .setUI((state) => ({ cullingModalState: { ...state.cullingModalState, progress: event.payload } }));
        }
      }),
      listen('culling-complete', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            cullingModalState: { ...state.cullingModalState, progress: null, suggestions: event.payload },
          }));
        }
      }),
      listen('culling-error', (event: any) => {
        if (isEffectActive) {
          useUIStore.getState().setUI((state) => ({
            cullingModalState: { ...state.cullingModalState, progress: null, error: String(event.payload) },
          }));
        }
      }),
    ];

    return () => {
      isEffectActive = false;
      if (flushHandle.current !== null) {
        window.clearTimeout(flushHandle.current);
        flushHandle.current = null;
      }
      if (previousImportRefresh !== null) window.clearTimeout(previousImportRefresh);
      thumbnailBuffer.current = {};
      ratingBuffer.current = {};
      listeners.forEach((p) => p.then((unlisten) => unlisten()));
    };
  }, []);
}
