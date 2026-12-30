import { useCallback, useRef } from 'react';
import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { dirname, homeDir } from '@tauri-apps/api/path';
import { toast } from 'react-toastify';
import i18n from 'i18next';
import { NavHistoryItem, useLibraryStore } from '../store/useLibraryStore';
import { canvasToolState, useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { useProcessStore } from '../store/useProcessStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { Invokes, LibraryViewMode, ImageFile } from '../components/ui/AppProperties';
import { INITIAL_ADJUSTMENTS, normalizeLoadedAdjustments } from '../utils/adjustments';
import { globalImageCache } from '../utils/ImageLRUCache';
import { debouncedSave, debouncedSetHistory } from './useEditorActions';
import { notifyDecodeNotice } from './useImageLoader';
import { clearLibrarySelection, saveImageStacks } from './useLibraryActions';
import { computeSortedLibrary } from './useSortedLibrary';
import { findImageStack, mergeXmpImageStacks, toggleImageStacks } from '../utils/imageStacks';
import { createProvisionalFolderTrees, mergeRefreshedFolderTrees } from '../utils/folderTreeCache';
import { displayTag } from '../utils/keywords';
import { findAlbum, refreshPreviousImport } from '../utils/albums';
import { refreshDuplicateResult } from '../utils/duplicates';
import { warnAboutSharedFolder } from '../utils/libraries';
import { ratingsOf } from '../utils/libraryFilters';
import {
  ALBUM_VIEW_PREFIX,
  DUPLICATES_VIEW,
  FOLDERS_VIEW_PREFIX,
  KEYWORD_VIEW_PREFIX,
  PREVIOUS_IMPORT_VIEW,
  SMART_ALBUM_VIEW_PREFIX,
  foldersViewLabel,
  isPathWithin,
} from '../utils/libraryViews';
import { findSmartAlbum, getSmartAlbumPaths, refreshSmartAlbums } from '../utils/smartAlbums';

interface CatalogFolderSnapshot {
  images: ImageFile[];
  thumbnails: Record<string, string>;
  updatedAt: number;
}

const FOLDER_LISTING_CACHE_MAX_ENTRIES = 12;
const FOLDER_LISTING_CACHE_MAX_IMAGES = 100_000;
// A clicked folder with nothing cached shows its loading state after this delay rather than
// leaving the previous folder's photos on screen; the catalog usually answers sooner.
const FOLDER_LOADING_VIEW_DELAY_MS = 150;

/** The last image list shown for each recently visited folder, newest last. */
type FolderListingCache = Map<string, ImageFile[]>;

/** The folder listing currently shown in the Library, if it is a folder (not an album or keyword view). */
interface CommittedListing {
  key: string;
  path: string;
  recursive: boolean;
}

const getFolderListingCacheKey = (path: string, libraryViewMode: LibraryViewMode | undefined, xmpSync: boolean) =>
  `${libraryViewMode ?? LibraryViewMode.Flat}|${xmpSync ? 'xmp' : 'sidecar'}|${path}`;

const storeFolderListing = (cache: FolderListingCache, key: string, images: ImageFile[]) => {
  cache.delete(key);
  cache.set(key, images);
  let cachedImageCount = Array.from(cache.values()).reduce((count, entry) => count + entry.length, 0);
  while (cache.size > FOLDER_LISTING_CACHE_MAX_ENTRIES || cachedImageCount > FOLDER_LISTING_CACHE_MAX_IMAGES) {
    const oldestKey = cache.keys().next().value;
    if (oldestKey === undefined) return;
    cachedImageCount -= cache.get(oldestKey)?.length ?? 0;
    cache.delete(oldestKey);
  }
};

const takeFolderListing = (cache: FolderListingCache, key: string) => {
  const images = cache.get(key);
  if (!images) return null;
  storeFolderListing(cache, key, images);
  return images;
};

/** Which album, smart album, keywords or several folders a view lists; the view of one folder lists none. */
interface ViewCollection {
  activeAlbumId: string | null;
  activeSmartAlbumId: string | null;
  activeKeywords: string[];
  activeFolderPaths: string[];
}

const NO_COLLECTION: ViewCollection = {
  activeAlbumId: null,
  activeSmartAlbumId: null,
  activeKeywords: [],
  activeFolderPaths: [],
};

/** Lists the photos at `paths`, wherever they are. */
const listPhotos = (paths: string[]) => invoke<ImageFile[]>(Invokes.GetAlbumImages, { paths });

/** The images with ratings changed since listing (kept in `imageRatings`) written back. */
const withRatings = (images: ImageFile[], ratings: Record<string, number>) =>
  images.map((image) => {
    const rating = ratings[image.path];
    return rating === undefined || rating === image.rating ? image : { ...image, rating };
  });

/**
 * Keeps what is already known about each image where a fresh listing has only placeholders:
 * EXIF (listings never read it) and, while the metadata workers are still resolving an image,
 * its rating, edit state, tags, and stack.
 */
const mergeKnownImageState = (files: ImageFile[], known: ImageFile[]) => {
  if (known.length === 0) return files;
  const knownByPath = new Map(known.map((image) => [image.path, image]));
  return files.map((file) => {
    const previous = knownByPath.get(file.path);
    if (!previous) return file;
    const exif = file.exif ?? previous.exif;
    if (!file.metadataPending) return exif === file.exif ? file : { ...file, exif };
    return {
      ...file,
      exif,
      rating: previous.rating,
      is_edited: previous.is_edited,
      is_upscaled: previous.is_upscaled,
      lut: previous.lut,
      tags: previous.tags,
      xmpStack: previous.xmpStack,
      metadataPending: previous.metadataPending,
    };
  });
};

const mergeImportedXmpStacks = (images: ImageFile[]) => {
  const settingsState = useSettingsStore.getState();
  if (!settingsState.appSettings) return;
  const imageStacks = mergeXmpImageStacks(settingsState.appSettings.imageStacks || [], images);
  if (JSON.stringify(imageStacks) !== JSON.stringify(settingsState.appSettings.imageStacks || [])) {
    settingsState.setAppSettings({ ...settingsState.appSettings, imageStacks });
  }
};

/** Expands the collapsed stack that hides the photo at `path`, if any. */
const expandStackHiding = (path: string) =>
  saveImageStacks((stacks) =>
    findImageStack(stacks, path)?.collapsed ? toggleImageStacks(stacks, [path], path) : stacks,
  );

/** Paths read per call and photos updated per store write while EXIF is read in the background. */
const EXIF_READ_BATCH = 200;
const EXIF_STATE_BATCH = 1_000;

/**
 * Reads the EXIF of the listed photos that have none, in batches while the app is idle, and adds it
 * to the shown list (the metadata bar, EXIF sorting and the Info panel read it). Stops when
 * `isCurrent` says the view changed.
 */
const readMissingExifInBackground = async (paths: string[], isCurrent: () => boolean) => {
  let pendingExifData: Record<string, Record<string, string>> = {};
  for (let offset = 0; offset < paths.length; offset += EXIF_READ_BATCH) {
    if (!isCurrent()) return;
    try {
      await new Promise<void>((resolve) => {
        if ('requestIdleCallback' in window) {
          window.requestIdleCallback(() => resolve(), { timeout: 250 });
        } else {
          setTimeout(resolve, 32);
        }
      });
      const exifDataMap: Record<string, Record<string, string>> = await invoke(Invokes.ReadExifForPaths, {
        paths: paths.slice(offset, offset + EXIF_READ_BATCH),
      });
      if (!isCurrent()) return;
      Object.assign(pendingExifData, exifDataMap);

      const isLastBatch = offset + EXIF_READ_BATCH >= paths.length;
      if (Object.keys(pendingExifData).length >= EXIF_STATE_BATCH || isLastBatch) {
        const exifUpdates = pendingExifData;
        pendingExifData = {};
        useLibraryStore.getState().setLibrary((state) => ({
          imageList: state.imageList.map((image) =>
            exifUpdates[image.path] ? { ...image, exif: exifUpdates[image.path] } : image,
          ),
        }));
      }
    } catch (err) {
      console.error('Failed to read EXIF data in background:', err);
      return;
    }
  }
};

/** The paths of listed photos whose EXIF is not known yet. */
const pathsWithoutExif = (images: ImageFile[]) => images.filter((image) => !image.exif).map((image) => image.path);

export interface AppNavigationProps {
  refs: {
    transformWrapperRef: React.RefObject<any>;
    preloadedDataRef: React.RefObject<any>;
    cachedEditStateRef: React.RefObject<any>;
    selectedImagePathRef: React.RefObject<string | null>;
    isBackendReadyRef: React.RefObject<boolean>;
    latestRenderedJobIdRef: React.RefObject<number>;
    previewJobIdRef: React.RefObject<number>;
    currentResRef: React.RefObject<number>;
    prevAdjustmentsRef: React.RefObject<any>;
  };
}

/** The scroll a view opens at, taken once: the one Back or Forward restores, else the top. */
function takeOpeningScrollTop(restoredScrollTopRef: React.RefObject<number>) {
  const scrollTop = restoredScrollTopRef.current;
  restoredScrollTopRef.current = 0;
  return scrollTop;
}

export function useAppNavigation({ refs }: AppNavigationProps) {
  const folderLoadGenerationRef = useRef(0);
  const folderListingCacheRef = useRef<FolderListingCache>(new Map());
  const committedListingRef = useRef<CommittedListing | null>(null);
  const collectionRefreshRef = useRef(0);
  // The grid scroll the view Back or Forward is opening had when it was left.
  const restoredScrollTopRef = useRef(0);
  const {
    transformWrapperRef,
    preloadedDataRef,
    cachedEditStateRef,
    selectedImagePathRef,
    isBackendReadyRef,
    latestRenderedJobIdRef,
    previewJobIdRef,
    currentResRef,
    prevAdjustmentsRef,
  } = refs;

  /** Remembers the folder being left, with everything learned while it was shown. */
  const rememberCommittedListing = useCallback(() => {
    const committed = committedListingRef.current;
    const { imageList, imageRatings } = useLibraryStore.getState();
    if (committed && imageList.length > 0) {
      storeFolderListing(folderListingCacheRef.current, committed.key, withRatings(imageList, imageRatings));
    }
  }, []);

  const handleGoHome = useCallback(() => {
    // A folder or collection still loading must not take over once Home is shown.
    ++folderLoadGenerationRef.current;
    rememberCommittedListing();
    committedListingRef.current = null;
    useLibraryStore.getState().setLibrary({
      isViewLoading: false,
      rootPaths: [],
      currentFolderPath: null,
      pendingFolderPath: null,
      ...NO_COLLECTION,
      imageList: [],
      imageRatings: {},
      folderTrees: [],
      multiSelectedPaths: [],
      libraryActivePath: null,
      expandedFolders: new Set(),
    });
    useUIStore.getState().setUI({ isLibraryExportPanelVisible: false });
  }, [rememberCommittedListing]);

  // Every way out of Develop resets its view, so the next photo opens fitted.
  const resetEditorView = useCallback(() => {
    transformWrapperRef.current?.resetTransform(0);
    useEditorStore.getState().setEditor({ zoom: 1, showOriginal: false, previewOverride: null });
  }, [transformWrapperRef]);

  const handleBackToLibrary = useCallback(() => {
    const { selectedImage, resetHistory, setEditor } = useEditorStore.getState();
    const { setLibrary } = useLibraryStore.getState();
    const { setUI } = useUIStore.getState();

    if (selectedImage?.path && cachedEditStateRef.current) {
      globalImageCache.set(selectedImage.path, cachedEditStateRef.current);
    }
    resetEditorView();

    debouncedSave.flush();
    debouncedSetHistory.cancel();

    const lastActivePath = selectedImage?.path ?? null;

    setEditor({
      hasRenderedFirstFrame: false,
      selectedImage: null,
      finalPreviewUrl: null,
      uncroppedAdjustedPreviewUrl: null,
      histogram: null,
      waveform: null,
      activeMaskId: null,
      activeMaskContainerId: null,
      activeAiPatchContainerId: null,
      ...canvasToolState(),
      activeRelightLightId: null,
      activeAiSubMaskId: null,
      originalPreview: null,
    });

    selectedImagePathRef.current = null;

    const isStillVisible =
      lastActivePath !== null &&
      computeSortedLibrary(useLibraryStore.getState(), useSettingsStore.getState()).some(
        (img) => img.path === lastActivePath,
      );
    if (isStillVisible) {
      setLibrary({ libraryActivePath: lastActivePath });
    } else {
      clearLibrarySelection();
    }
    setUI({ slideDirection: 1 });

    setEditor({ adjustments: INITIAL_ADJUSTMENTS });
    resetHistory(INITIAL_ADJUSTMENTS);
    useEditorStore.getState().patchesSentToBackend.clear();

    isBackendReadyRef.current = true;
    setEditor((state) => {
      if (state.interactivePatch?.url) URL.revokeObjectURL(state.interactivePatch.url);
      return { interactivePatch: null };
    });
  }, [refs, resetEditorView]);

  const handleImageSelect = useCallback(
    async (path: string) => {
      const { selectedImage, isSliderDragging, resetHistory, setEditor } = useEditorStore.getState();
      const { setLibrary, multiSelectedPaths } = useLibraryStore.getState();
      const { setUI } = useUIStore.getState();

      if (selectedImage?.path === path) return;

      setEditor({ hasRenderedFirstFrame: false });

      useEditorStore.getState().patchesSentToBackend.clear();
      debouncedSave.flush();
      debouncedSetHistory.cancel();

      if (selectedImage?.path && cachedEditStateRef.current) {
        globalImageCache.set(selectedImage.path, cachedEditStateRef.current);
      }

      const cached = globalImageCache.get(path);
      // The native display keeps no picture of a photo, so there a visited photo loads like any other.
      const isFrontendCached = Boolean(cached?.selectedImage?.isReady && cached.finalPreviewUrl);

      selectedImagePathRef.current = path;

      const newMultiSelectedPaths = multiSelectedPaths.includes(path) ? multiSelectedPaths : [path];

      setLibrary({
        multiSelectedPaths: newMultiSelectedPaths,
        libraryActivePath: null,
        selectionAnchorPath: path,
      });

      setEditor({
        showOriginal: false,
        activeMaskId: null,
        activeMaskContainerId: null,
        activeAiPatchContainerId: null,
        activeAiSubMaskId: null,
        ...canvasToolState(),
        activeRelightLightId: null,
        originalPreview: null,
        // The zones stay selected, but a grade belongs to the photo it was selected on.
        zoneTintSelection: { ...useEditorStore.getState().zoneTintSelection, gradeId: null },
        zoneTintHover: null,
      });

      setUI({
        isLibraryExportPanelVisible: false,
        compactEditorPanelHeightOverride: null,
      });

      if (isFrontendCached && cached) {
        setEditor({
          selectedImage: {
            ...cached.selectedImage,
            thumbnailUrl: useProcessStore.getState().thumbnails[path] || cached.selectedImage.thumbnailUrl,
          },
          originalSize: cached.originalSize,
          previewSize: cached.previewSize,
          histogram: cached.histogram,
          waveform: cached.waveform,
          finalPreviewUrl: cached.finalPreviewUrl,
          uncroppedAdjustedPreviewUrl: cached.uncroppedPreviewUrl,
        });

        setEditor({ adjustments: cached.adjustments });
        resetHistory(cached.adjustments);
        prevAdjustmentsRef.current = { path, adjustments: cached.adjustments };

        setLibrary({ isViewLoading: false });

        latestRenderedJobIdRef.current = previewJobIdRef.current;
        isBackendReadyRef.current = false;
        currentResRef.current = Infinity;

        invoke(Invokes.LoadImage, { path })
          .then((_result: any) => {
            if (selectedImagePathRef.current !== path) return;
            notifyDecodeNotice(_result);
            isBackendReadyRef.current = true;
            currentResRef.current = 0;
            setEditor({ originalSize: { width: _result.width, height: _result.height } });
          })
          .catch((err: any) => {
            if (String(err).includes('cancelled')) return;
            console.error('Background load_image failed on cache hit:', err);
            isBackendReadyRef.current = true;
            currentResRef.current = 0;
          });

        invoke(Invokes.LoadMetadata, { path })
          .then((metadata: any) => {
            if (selectedImagePathRef.current !== path) return;
            let freshAdjustments: any;
            if (metadata.adjustments && !metadata.adjustments.is_null) {
              freshAdjustments = normalizeLoadedAdjustments(metadata.adjustments);
            } else {
              freshAdjustments = { ...INITIAL_ADJUSTMENTS };
            }
            if (!isSliderDragging && JSON.stringify(cached.adjustments) !== JSON.stringify(freshAdjustments)) {
              setEditor({ adjustments: freshAdjustments });
              resetHistory(freshAdjustments, metadata.edit_history);
              prevAdjustmentsRef.current = { path, adjustments: freshAdjustments };
              globalImageCache.set(path, { ...cached, adjustments: freshAdjustments });
            } else {
              // The cached edit is still the saved one: take the photo's recorded history unless
              // an edit was made meanwhile.
              const { history, adjustments: current } = useEditorStore.getState();
              if (history.length === 1 && current === history[0]) resetHistory(current, metadata.edit_history);
              else setEditor({ snapshots: metadata.edit_history.snapshots });
            }
          })
          .catch((err) => console.error('Failed background metadata sync on cache hit:', err));

        return;
      }

      isBackendReadyRef.current = true;
      // No baseline yet: the first render of the loaded edit is not a change (see useImageProcessing).
      prevAdjustmentsRef.current = null;

      const imageFile = useLibraryStore.getState().imageList.find((img) => img.path === path);
      setEditor({
        selectedImage: {
          exif: null,
          group_id: imageFile?.group_id ?? null,
          height: 0,
          isRaw: false,
          isReady: false,
          metadata: null,
          originalUrl: null,
          path,
          thumbnailUrl: useProcessStore.getState().thumbnails[path] || cached?.selectedImage?.thumbnailUrl,
          width: 0,
        },
        originalSize: { width: 0, height: 0 },
        previewSize: { width: 0, height: 0 },
        histogram: cached?.histogram ?? null,
        waveform: cached?.waveform ?? null,
        uncroppedAdjustedPreviewUrl: null,
      });

      setLibrary({ isViewLoading: true });

      setEditor((state) => {
        const prev = state.finalPreviewUrl;
        if (prev?.startsWith('blob:') && !globalImageCache.isProtected(prev)) {
          setTimeout(() => {
            if (!globalImageCache.isProtected(prev)) {
              URL.revokeObjectURL(prev);
            }
          }, 250);
        }
        return { finalPreviewUrl: null };
      });

      setEditor((state) => {
        if (state.interactivePatch?.url) URL.revokeObjectURL(state.interactivePatch.url);
        return { interactivePatch: null };
      });
    },
    [refs],
  );

  const handleSelectSubfolder = useCallback(
    async (
      path: string | null,
      isNewRoot = false,
      preloadedImages?: ImageFile[],
      expandParents = true,
      preserveEditor = false,
      skipHistory = false,
      // Lists only the folder itself, even in Recursive view mode.
      flatOnly = false,
    ) => {
      if (!skipHistory && path) {
        useLibraryStore.getState().pushNavHistory({ type: 'folder', path });
      }
      const openingScrollTop = takeOpeningScrollTop(restoredScrollTopRef);
      const folderLoadGeneration = ++folderLoadGenerationRef.current;
      const isCurrentLoad = () => folderLoadGenerationRef.current === folderLoadGeneration;
      const { appSettings, handleSettingsChange } = useSettingsStore.getState();
      const { pinnedFolders } = appSettings || { pinnedFolders: [] };
      const { setLibrary, sortCriteria } = useLibraryStore.getState();
      const { setUI } = useUIStore.getState();
      const { selectedImage, resetHistory, setEditor } = useEditorStore.getState();
      const libraryViewMode = flatOnly ? LibraryViewMode.Flat : appSettings?.libraryViewMode;
      const isRecursive = libraryViewMode === LibraryViewMode.Recursive;
      const destination: CommittedListing | null = path
        ? {
            key: getFolderListingCacheKey(path, libraryViewMode, appSettings?.enableXmpSync ?? false),
            path,
            recursive: isRecursive,
          }
        : null;

      rememberCommittedListing();
      const previousListing = committedListingRef.current;
      const isRefresh = Boolean(destination && previousListing?.key === destination.key);

      setLibrary({ isViewLoading: true, pendingFolderPath: path });
      if (!preserveEditor) {
        setUI({ activeView: 'library' });
      }

      let loadingViewTimer: number | undefined;
      try {
        const { rootPaths, expandedFolders: currentExpandedFolders } = useLibraryStore.getState();
        let newExpandedFolders = new Set(currentExpandedFolders);

        if (isNewRoot && path) {
          newExpandedFolders = new Set([path]);
          if (appSettings) {
            handleSettingsChange({ ...appSettings, lastRootPath: path } as any);
          }
        } else if (path && expandParents) {
          const allRoots = [...(rootPaths || []), ...(pinnedFolders || [])].filter(Boolean) as string[];
          const relevantRoot = allRoots
            .filter((root) => isPathWithin(path, root))
            .reduce<string | undefined>((best, r) => (!best || r.length > best.length ? r : best), undefined);

          if (relevantRoot) {
            const separator = path.includes('/') ? '/' : '\\';
            const parentSeparatorIndex = path.lastIndexOf(separator);

            if (parentSeparatorIndex > -1 && path.length > relevantRoot.length) {
              let current = path.substring(0, parentSeparatorIndex);
              while (current && current.length >= relevantRoot.length) {
                newExpandedFolders.add(current);
                const nextParentIndex = current.lastIndexOf(separator);
                if (nextParentIndex === -1 || current === relevantRoot) break;
                current = current.substring(0, nextParentIndex);
              }
            }
            newExpandedFolders.add(relevantRoot);
          }
        }

        setLibrary({
          expandedFolders: newExpandedFolders,
        });

        // A refresh keeps the shown list, scroll, and selection until the new listing arrives.
        let destinationCommitted = isRefresh;
        const commitImages = (
          imageList: ImageFile[],
          ratings: Record<string, number>,
          { stillLoading = false }: { stillLoading?: boolean } = {},
        ) => {
          if (!preserveEditor && !destinationCommitted) {
            useLibraryStore.getState().setSearchCriteria({ tags: [], text: '', mode: 'OR' });
          }
          setLibrary({
            currentFolderPath: path,
            pendingFolderPath: stillLoading ? path : null,
            imageList,
            imageRatings: ratings,
            ...NO_COLLECTION,
            isViewLoading: stillLoading,
            ...(destinationCommitted
              ? {}
              : {
                  libraryScrollTop: openingScrollTop,
                  ...(preserveEditor ? {} : { multiSelectedPaths: [], libraryActivePath: null }),
                }),
          });
          committedListingRef.current = destination;
          destinationCommitted = true;
        };

        if (destination && !preloadedImages && !isRefresh) {
          // Show the destination at once from what is already known: its last listing this
          // session, or, in Recursive mode, its part of an ancestor's listing.
          const knownImages =
            takeFolderListing(folderListingCacheRef.current, destination.key) ??
            (isRecursive && previousListing?.recursive && isPathWithin(destination.path, previousListing.path)
              ? (folderListingCacheRef.current.get(previousListing.key) ?? []).filter((image) =>
                  isPathWithin(image.path, destination.path),
                )
              : null);

          if (knownImages) {
            commitImages(knownImages, ratingsOf(knownImages), { stillLoading: true });
          } else {
            loadingViewTimer = window.setTimeout(() => {
              if (isCurrentLoad() && !destinationCommitted) commitImages([], {}, { stillLoading: true });
            }, FOLDER_LOADING_VIEW_DELAY_MS);

            const snapshot = await invoke<CatalogFolderSnapshot | null>(Invokes.LoadCatalogFolder, {
              path,
              recursive: isRecursive,
              xmpSync: appSettings?.enableXmpSync ?? false,
            }).catch((error) => {
              console.warn('Library catalog could not be read; using filesystem scan:', error);
              return null;
            });
            if (!isCurrentLoad()) return;
            if (snapshot) {
              mergeImportedXmpStacks(snapshot.images);
              const restoredThumbnails = Object.fromEntries(
                Object.entries(snapshot.thumbnails).map(([imagePath, thumbnailPath]) => [
                  imagePath,
                  convertFileSrc(thumbnailPath.replace(/\\/g, '/')),
                ]),
              );
              if (Object.keys(restoredThumbnails).length > 0) {
                useProcessStore.getState().setProcess((state) => ({
                  thumbnails: { ...state.thumbnails, ...restoredThumbnails },
                }));
              }
              commitImages(snapshot.images, ratingsOf(snapshot.images), { stillLoading: true });
            }
          }
        }

        if (!preserveEditor && selectedImage) {
          resetEditorView();
          debouncedSave.flush();
          debouncedSetHistory.cancel();
          setEditor({ selectedImage: null, finalPreviewUrl: null, uncroppedAdjustedPreviewUrl: null, histogram: null });
          setEditor({ adjustments: INITIAL_ADJUSTMENTS });
          resetHistory(INITIAL_ADJUSTMENTS);
          useEditorStore.getState().patchesSentToBackend.clear();
        }

        const command = isRecursive ? Invokes.ListImagesRecursive : Invokes.ListImagesInDir;

        let files: ImageFile[];
        if (preloadedImages) {
          files = preloadedImages;
        } else {
          files = await invoke(command, { path });
        }
        if (!isCurrentLoad()) return;
        mergeImportedXmpStacks(files);
        if (destinationCommitted) {
          const { imageList, imageRatings } = useLibraryStore.getState();
          files = mergeKnownImageState(files, withRatings(imageList, imageRatings));
        }

        const initialRatings = ratingsOf(files);
        const exifSortKeys = ['date_taken', 'iso', 'shutter_speed', 'aperture', 'focal_length'];
        const isExifSortActive = exifSortKeys.includes(sortCriteria.key);
        // EXIF already known (from this session or the catalog) is not read again.
        const missingExif = pathsWithoutExif(files);

        if (missingExif.length > 0) {
          if (isExifSortActive) {
            commitImages(files, initialRatings, { stillLoading: true });
            const exifDataMap: Record<string, any> = await invoke(Invokes.ReadExifForPaths, {
              paths: missingExif,
            });
            if (!isCurrentLoad() || useLibraryStore.getState().currentFolderPath !== path) {
              return;
            }
            const finalImageList = files.map((image) => ({
              ...image,
              exif: exifDataMap[image.path] || image.exif || null,
            }));
            commitImages(finalImageList, initialRatings);
          } else {
            commitImages(files, initialRatings);
            window.setTimeout(
              () =>
                void readMissingExifInBackground(
                  missingExif,
                  () => isCurrentLoad() && useLibraryStore.getState().currentFolderPath === path,
                ),
              1200,
            );
          }
        } else {
          commitImages(files, initialRatings);
        }

        if (!preserveEditor) {
          invoke(Invokes.StartBackgroundIndexing, { folderPath: path }).catch((err) => {
            console.error('Failed to start background indexing:', err);
          });
        }
      } catch (err) {
        // A newer navigation supersedes this one (the backend then also stops this listing).
        if (!isCurrentLoad()) return;
        console.error('Failed to load folder contents:', err);
        toast.error('Failed to load images from the selected folder.');
        setLibrary({ pendingFolderPath: null });
      } finally {
        window.clearTimeout(loadingViewTimer);
        if (isCurrentLoad()) {
          useLibraryStore.getState().setLibrary({ isViewLoading: false, pendingFolderPath: null });
        }
      }
    },
    [refs, rememberCommittedListing, resetEditorView],
  );

  // Lists images from anywhere in the library, for album, smart album, keyword and several-folders views.
  const loadImageCollection = useCallback(
    async (
      viewPath: string,
      listImages: () => Promise<ImageFile[]>,
      collection: ViewCollection,
      preserveEditor: boolean,
      keepSearch = false,
    ) => {
      const openingScrollTop = takeOpeningScrollTop(restoredScrollTopRef);
      const folderLoadGeneration = ++folderLoadGenerationRef.current;
      const { setLibrary } = useLibraryStore.getState();
      const { setUI } = useUIStore.getState();
      rememberCommittedListing();

      if (!preserveEditor) {
        globalImageCache.clear();
        setUI({ activeView: 'library' });
      }

      setLibrary({
        isViewLoading: true,
        pendingFolderPath: viewPath,
      });

      try {
        let files = await listImages();
        if (folderLoadGenerationRef.current !== folderLoadGeneration) return;
        mergeImportedXmpStacks(files);
        const { currentFolderPath, imageList, imageRatings } = useLibraryStore.getState();
        if (currentFolderPath === viewPath) files = mergeKnownImageState(files, withRatings(imageList, imageRatings));

        committedListingRef.current = null;
        setLibrary({
          imageList: files,
          imageRatings: ratingsOf(files),
          currentFolderPath: viewPath,
          pendingFolderPath: null,
          ...collection,
          libraryScrollTop: openingScrollTop,
          ...(preserveEditor ? {} : { multiSelectedPaths: [], libraryActivePath: null }),
        });
        if (!preserveEditor && !keepSearch) {
          useLibraryStore.getState().setSearchCriteria({ tags: [], text: '', mode: 'OR' });
        }
        void readMissingExifInBackground(
          pathsWithoutExif(files),
          () =>
            folderLoadGenerationRef.current === folderLoadGeneration &&
            useLibraryStore.getState().currentFolderPath === viewPath,
        );
      } catch (err) {
        if (folderLoadGenerationRef.current !== folderLoadGeneration) return;
        console.error(`Failed to load ${viewPath}:`, err);
        toast.error(`Failed to load ${viewPath}: ${err}`);
      } finally {
        if (folderLoadGenerationRef.current === folderLoadGeneration) {
          setLibrary({ isViewLoading: false, pendingFolderPath: null });
        }
      }
    },
    [rememberCommittedListing],
  );

  const handleSelectAlbum = useCallback(
    async (albumId: string, albumName: string, imagePaths: string[], preserveEditor = false, skipHistory = false) => {
      if (!skipHistory) {
        useLibraryStore.getState().pushNavHistory({ type: 'album', path: albumId, albumName, images: imagePaths });
      }
      await loadImageCollection(
        `${ALBUM_VIEW_PREFIX}${albumName}`,
        () => listPhotos(imagePaths),
        { ...NO_COLLECTION, activeAlbumId: albumId },
        preserveEditor,
      );
    },
    [loadImageCollection],
  );

  /** Shows a smart album's photos, found by its rules in the library index (Plan item 78). */
  const handleSelectSmartAlbum = useCallback(
    async (smartAlbumId: string, preserveEditor = false, skipHistory = false) => {
      const { smartAlbums, pushNavHistory } = useLibraryStore.getState();
      const smartAlbum = findSmartAlbum(smartAlbums, smartAlbumId);
      if (!smartAlbum) return;
      if (!skipHistory) pushNavHistory({ type: 'smartAlbum', path: smartAlbumId });
      await loadImageCollection(
        `${SMART_ALBUM_VIEW_PREFIX}${smartAlbum.name}`,
        () => listPhotos(getSmartAlbumPaths(smartAlbum) ?? []),
        { ...NO_COLLECTION, activeSmartAlbumId: smartAlbumId },
        preserveEditor,
      );
    },
    [loadImageCollection],
  );

  /**
   * Lists `paths` in place in the open collection view `viewPath`, keeping the scroll position and the rest of the
   * selection: photos that joined are read and listed, photos that left are dropped. `rereadShown` reads the photos
   * already listed again too; otherwise they stay as listed.
   */
  const relistCollectionView = useCallback(async (viewPath: string, paths: string[], rereadShown: boolean) => {
    const { setLibrary } = useLibraryStore.getState();
    const shownPaths = new Set(useLibraryStore.getState().imageList.map((image) => image.path));
    const folderLoadGeneration = folderLoadGenerationRef.current;
    // Only the newest refresh applies: an earlier, slower read must not replace a later one.
    const refresh = ++collectionRefreshRef.current;
    const files = await listPhotos(rereadShown ? paths : paths.filter((path) => !shownPaths.has(path)));
    if (folderLoadGenerationRef.current !== folderLoadGeneration || collectionRefreshRef.current !== refresh) return;
    mergeImportedXmpStacks(files);
    const kept = new Set(paths);
    const { imageList } = useLibraryStore.getState();
    const listedPaths = new Set(imageList.map((image) => image.path));
    // Photos still listed keep the EXIF already read; only joining photos are read.
    const listed = rereadShown
      ? mergeKnownImageState(files, imageList)
      : [...imageList.filter((image) => kept.has(image.path)), ...files.filter((file) => !listedPaths.has(file.path))];
    setLibrary((state) => ({
      imageList: listed,
      imageRatings: ratingsOf(listed),
      currentFolderPath: viewPath,
      multiSelectedPaths: state.multiSelectedPaths.filter((path) => kept.has(path)),
      libraryActivePath: state.libraryActivePath && kept.has(state.libraryActivePath) ? state.libraryActivePath : null,
    }));
    void readMissingExifInBackground(
      pathsWithoutExif(rereadShown ? listed : files),
      () =>
        folderLoadGenerationRef.current === folderLoadGeneration &&
        useLibraryStore.getState().currentFolderPath === viewPath,
    );
  }, []);

  /** Keeps an open smart album current as the library index, its rules or the albums change. */
  const refreshSmartAlbumView = useCallback(async () => {
    const { activeSmartAlbumId, smartAlbums, imageList, currentFolderPath, setLibrary } = useLibraryStore.getState();
    const smartAlbum = activeSmartAlbumId ? findSmartAlbum(smartAlbums, activeSmartAlbumId) : null;
    const paths = smartAlbum ? getSmartAlbumPaths(smartAlbum) : null;
    if (!smartAlbum || !paths || !currentFolderPath?.startsWith(SMART_ALBUM_VIEW_PREFIX)) return;

    const viewPath = `${SMART_ALBUM_VIEW_PREFIX}${smartAlbum.name}`;
    const shownPaths = new Set(imageList.map((image) => image.path));
    if (paths.length === shownPaths.size && paths.every((path) => shownPaths.has(path))) {
      if (currentFolderPath !== viewPath) setLibrary({ currentFolderPath: viewPath });
      return;
    }
    await relistCollectionView(viewPath, paths, true);
  }, [relistCollectionView]);

  /** Shows the photos of the last import (Plan item 138), read again from the backend. */
  const handleSelectPreviousImport = useCallback(
    async (preserveEditor = false, skipHistory = false) => {
      if (!skipHistory) {
        useLibraryStore.getState().pushNavHistory({ type: 'previousImport', path: PREVIOUS_IMPORT_VIEW });
      }
      await loadImageCollection(
        PREVIOUS_IMPORT_VIEW,
        async () => listPhotos(await refreshPreviousImport()),
        NO_COLLECTION,
        preserveEditor,
      );
    },
    [loadImageCollection],
  );

  /** Shows the last duplicate search's groups (Plan item 151), read again from the backend. */
  const handleSelectDuplicates = useCallback(
    async (preserveEditor = false, skipHistory = false) => {
      if (!skipHistory) {
        useLibraryStore.getState().pushNavHistory({ type: 'duplicates', path: DUPLICATES_VIEW });
      }
      await loadImageCollection(
        DUPLICATES_VIEW,
        async () => listPhotos(await refreshDuplicateResult()),
        NO_COLLECTION,
        preserveEditor,
      );
    },
    [loadImageCollection],
  );

  /**
   * Shows the photos of the folders selected in the tree together (Plan item 175), with their subfolders in Recursive
   * view mode; one folder opens as usual. A folder that can no longer be read leaves the view.
   */
  const handleSelectFolders = useCallback(
    async (paths: string[], preserveEditor = false, skipHistory = false) => {
      if (paths.length === 1) {
        await handleSelectSubfolder(paths[0], false, undefined, !preserveEditor, preserveEditor, skipHistory);
        return;
      }
      if (!skipHistory) {
        useLibraryStore.getState().pushNavHistory({ type: 'folders', path: paths.join('\n'), folders: paths });
      }
      const recursive = useSettingsStore.getState().appSettings?.libraryViewMode === LibraryViewMode.Recursive;
      const collection = { ...NO_COLLECTION, activeFolderPaths: paths };
      await loadImageCollection(
        foldersViewLabel(paths),
        async () => {
          const { images, unavailable } = await invoke<{ images: ImageFile[]; unavailable: string[] }>(
            Invokes.ListImagesInFolders,
            { paths, recursive },
          );
          if (unavailable.length > 0) {
            collection.activeFolderPaths = paths.filter((path) => !unavailable.includes(path));
            // A refresh follows folders deleted or moved in the app, which needs no message.
            if (!preserveEditor) {
              toast.warning(i18n.t('library.folders.unavailable', { folders: unavailable.join(', ') }));
            }
          }
          return images;
        },
        collection,
        preserveEditor,
      );
    },
    [handleSelectSubfolder, loadImageCollection],
  );

  /**
   * Keeps an open Previous Import current: while an import runs only its new photos are read; once it ends
   * (`rereadShown`) all are, with the keywords and metadata the import gave them.
   */
  const refreshPreviousImportView = useCallback(
    async (rereadShown: boolean) => {
      const { currentFolderPath, previousImportPaths } = useLibraryStore.getState();
      if (currentFolderPath !== PREVIOUS_IMPORT_VIEW) return;
      await relistCollectionView(PREVIOUS_IMPORT_VIEW, previousImportPaths ?? [], rereadShown);
    },
    [relistCollectionView],
  );

  /**
   * Shows every library image carrying the stored tags: all of them with the search's AND, any with OR. A
   * user keyword includes its child keywords. Changing the tags of a keyword view keeps the search.
   */
  const handleSelectKeyword = useCallback(
    async (tags: string[], preserveEditor = false, skipHistory = false, keepSearch?: boolean) => {
      const { activeKeywords, searchCriteria, pushNavHistory } = useLibraryStore.getState();
      if (!skipHistory) pushNavHistory({ type: 'keyword', path: tags.join('\n'), keywords: tags });
      const keep = keepSearch ?? activeKeywords.length > 0;
      // A new keyword view starts with a cleared search, so with OR.
      const matchAll = keep && searchCriteria.mode === 'AND';
      const label = tags.map(displayTag).join(', ');
      await loadImageCollection(
        `${KEYWORD_VIEW_PREFIX}${label}`,
        async () => {
          const [first = [], ...rest] = await Promise.all(
            tags.map((tag) => invoke<string[]>(Invokes.GetKeywordImagePaths, { tag })),
          );
          if (!matchAll) return listPhotos([...new Set([first, ...rest].flat())]);
          const restSets = rest.map((paths) => new Set(paths));
          return listPhotos(first.filter((path) => restSets.every((paths) => paths.has(path))));
        },
        { ...NO_COLLECTION, activeKeywords: tags },
        preserveEditor,
        keep,
      );
    },
    [loadImageCollection],
  );

  const handleNavStep = useCallback(
    (step: 1 | -1) => {
      const { navHistory, navIndex, albumTree, smartAlbums, moveNavHistory } = useLibraryStore.getState();
      let targetIndex = navIndex + step;
      // Deleted albums and smart albums are passed over.
      const isDeleted = (item: NavHistoryItem | undefined) =>
        (item?.type === 'album' && !findAlbum(albumTree, item.path)) ||
        (item?.type === 'smartAlbum' && !findSmartAlbum(smartAlbums, item.path));
      while (isDeleted(navHistory[targetIndex])) {
        targetIndex += step;
      }
      const target = navHistory[targetIndex];
      if (!target) return;

      moveNavHistory(targetIndex);
      restoredScrollTopRef.current = target.scrollTop ?? 0;
      // The tree marks the view being opened, not the folders last clicked.
      useLibraryStore.getState().setLibrary({ selectedFolderPaths: [] });
      if (target.type === 'folder') {
        handleSelectSubfolder(target.path, false, undefined, true, false, true);
      } else if (target.type === 'folders') {
        handleSelectFolders(target.folders!, false, true);
      } else if (target.type === 'keyword') {
        handleSelectKeyword(target.keywords!, false, true);
      } else if (target.type === 'smartAlbum') {
        handleSelectSmartAlbum(target.path, false, true);
      } else if (target.type === 'previousImport') {
        handleSelectPreviousImport(false, true);
      } else if (target.type === 'duplicates') {
        handleSelectDuplicates(false, true);
      } else {
        handleSelectAlbum(target.path, target.albumName!, target.images!, false, true);
      }
    },
    [
      handleSelectSubfolder,
      handleSelectFolders,
      handleSelectAlbum,
      handleSelectSmartAlbum,
      handleSelectKeyword,
      handleSelectPreviousImport,
      handleSelectDuplicates,
    ],
  );

  /** Leaves an album, keyword or several-folders view for the folder shown before it, or the first library folder. */
  const handleLeaveCollectionView = useCallback(() => {
    const { navHistory, navIndex, rootPaths, setLibrary } = useLibraryStore.getState();
    setLibrary({ selectedFolderPaths: [] });
    const previousFolder =
      navHistory
        .slice(0, Math.max(navIndex, 0))
        .reverse()
        .find((item) => item.type === 'folder')?.path ?? rootPaths[0];
    if (previousFolder) void handleSelectSubfolder(previousFolder);
  }, [handleSelectSubfolder]);

  const handleNavBack = useCallback(() => handleNavStep(-1), [handleNavStep]);
  const handleNavForward = useCallback(() => handleNavStep(1), [handleNavStep]);

  /**
   * Shows the folder of a photo opened from the OS in the filmstrip, keeping the photo open.
   * Only that folder is listed, and it is not added to the library.
   */
  const handleOpenContainingFolder = useCallback(
    async (filePath: string) => {
      const folderPath = await dirname(filePath);
      if (!folderPath || useLibraryStore.getState().currentFolderPath === folderPath) return;
      await handleSelectSubfolder(folderPath, false, undefined, true, true, false, true);
    },
    [handleSelectSubfolder],
  );

  /**
   * Show in Library Folder (Plan item 136, Lightroom Classic's Go to Folder in Library): leaves the open view for the
   * photo's folder, listed in the current view mode, and selects the photo there (a virtual copy is in its
   * original's folder), with the stack that hides it expanded. In Develop the photo stays open and the filmstrip
   * lists the folder. Back returns to the view.
   */
  const handleGoToFolder = useCallback(
    async (path: string) => {
      const folderPath = await dirname(path.split('?vc=')[0]);
      if (!folderPath) return;
      expandStackHiding(path);
      const isEditing = !!useEditorStore.getState().selectedImage;
      await handleSelectSubfolder(folderPath, false, undefined, true, isEditing);
      const { currentFolderPath, imageList, setLibrary } = useLibraryStore.getState();
      if (currentFolderPath === folderPath && imageList.some((image) => image.path === path)) {
        setLibrary({ multiSelectedPaths: [path], libraryActivePath: path });
      }
    },
    [handleSelectSubfolder],
  );

  /**
   * Shows the photo at `path` (the Metadata panel's Merged from): selected in the open view, or in its folder when
   * the view does not hold it, with the stack that hides it expanded. In Develop the photo opens.
   */
  const handleGoToPhoto = useCallback(
    async (path: string) => {
      expandStackHiding(path);
      const isEditing = !!useEditorStore.getState().selectedImage;
      const { imageList, setLibrary } = useLibraryStore.getState();
      if (!imageList.some((image) => image.path === path)) await handleGoToFolder(path);
      else if (!isEditing) setLibrary({ multiSelectedPaths: [path], libraryActivePath: path });
      if (isEditing) await handleImageSelect(path);
    },
    [handleGoToFolder, handleImageSelect],
  );

  const handleOpenFolder = async () => {
    const { osPlatform, appSettings, handleSettingsChange } = useSettingsStore.getState();
    const { rootPaths, setLibrary } = useLibraryStore.getState();
    const isAndroid = osPlatform === 'android';

    try {
      let selectedPath = '';
      if (isAndroid) {
        selectedPath = await invoke<string>(Invokes.GetOrCreateInternalLibraryRoot);
      } else {
        const selected = await open({ directory: true, multiple: false, defaultPath: await homeDir() });
        if (typeof selected === 'string') {
          selectedPath = selected;
        }
      }

      if (selectedPath) {
        let shouldRefineTree = false;
        if (!rootPaths.includes(selectedPath)) {
          const newRootPaths = [...rootPaths, selectedPath];
          setLibrary({ rootPaths: newRootPaths });

          if (appSettings) {
            handleSettingsChange({ ...appSettings, rootFolders: newRootPaths } as any);
          }
          if (!isAndroid) void warnAboutSharedFolder(selectedPath);

          setLibrary({ isTreeLoading: true });
          try {
            const newTree = await invoke(Invokes.GetFolderTree, {
              path: selectedPath,
              expandedFolders: [selectedPath],
              showImageCounts: false,
              hideEmptyFolders: false,
            });
            setLibrary((state) => ({ folderTrees: [...state.folderTrees, newTree] }));

            shouldRefineTree = Boolean(
              appSettings?.enableFolderImageCounts ||
              appSettings?.folderTreeSort?.key === 'imageCount' ||
              appSettings?.hideEmptyFolders,
            );
          } catch (e) {
            toast.error(`Failed to load folder tree: ${e}`);
          } finally {
            setLibrary({ isTreeLoading: false });
          }
        }
        await handleSelectSubfolder(selectedPath, true);
        if (shouldRefineTree && useLibraryStore.getState().rootPaths.includes(selectedPath)) {
          invoke(Invokes.GetFolderTree, {
            path: selectedPath,
            expandedFolders: [selectedPath],
            showImageCounts: appSettings?.enableFolderImageCounts || appSettings?.folderTreeSort?.key === 'imageCount',
            hideEmptyFolders: appSettings?.hideEmptyFolders ?? false,
          })
            .then((detailedTree) => {
              if (!useLibraryStore.getState().rootPaths.includes(selectedPath)) return;
              setLibrary((state) => ({
                folderTrees: state.folderTrees.map((tree) => (tree.path === selectedPath ? detailedTree : tree)),
              }));
            })
            .catch((error) => console.error('Failed to refine folder tree:', error));
        }
      }
    } catch (err) {
      console.error(isAndroid ? 'Failed to open Android library root:' : 'Failed to open directory dialog:', err);
      toast.error(isAndroid ? 'Failed to open library.' : 'Failed to open folder selection dialog.');
    }
  };

  const handleContinueSession = () => {
    const restore = async () => {
      const { appSettings } = useSettingsStore.getState();
      const { setLibrary } = useLibraryStore.getState();

      const rootFolders = appSettings?.rootFolders?.length
        ? appSettings.rootFolders
        : appSettings?.lastRootPath
          ? [appSettings.lastRootPath]
          : [];

      if (rootFolders.length === 0) return;

      const folderState = appSettings?.lastFolderState;
      const pathToSelect = folderState?.currentFolderPath || rootFolders[0];

      setLibrary((state) => ({
        rootPaths: rootFolders,
        folderTrees: mergeRefreshedFolderTrees(
          rootFolders,
          createProvisionalFolderTrees(rootFolders),
          state.folderTrees,
        ),
      }));

      if (folderState?.expandedFolders) {
        const newExpandedFolders = new Set<string>(folderState.expandedFolders);
        setLibrary({ expandedFolders: newExpandedFolders });
      } else {
        setLibrary({ expandedFolders: new Set(rootFolders) });
      }

      setLibrary({ isTreeLoading: true });
      void (async () => {
        try {
          const hasMatchingPreload = preloadedDataRef.current?.rootPaths?.join() === rootFolders.join();
          if (hasMatchingPreload && preloadedDataRef.current.cachedTrees) {
            const cachedTrees = await preloadedDataRef.current.cachedTrees.catch((error: unknown) => {
              console.warn('Failed to restore cached folder trees:', error);
              return [];
            });
            preloadedDataRef.current.cachedTrees = undefined;
            if (cachedTrees.length > 0) {
              setLibrary((state) => ({
                folderTrees: mergeRefreshedFolderTrees(rootFolders, state.folderTrees, cachedTrees),
              }));
            }
          }

          let treesData;
          if (hasMatchingPreload && preloadedDataRef.current.trees) {
            treesData = await preloadedDataRef.current.trees;
            preloadedDataRef.current.trees = undefined;
          } else {
            const expandedArr = folderState?.expandedFolders
              ? Array.from(new Set(folderState.expandedFolders))
              : rootFolders;
            treesData = await invoke(Invokes.GetPinnedFolderTrees, {
              paths: rootFolders,
              expandedFolders: expandedArr,
              showImageCounts:
                appSettings?.enableFolderImageCounts || appSettings?.folderTreeSort?.key === 'imageCount',
              hideEmptyFolders: appSettings?.hideEmptyFolders ?? false,
            });
          }
          setLibrary((state) => ({
            folderTrees: mergeRefreshedFolderTrees(rootFolders, state.folderTrees, treesData),
          }));
        } catch (err) {
          console.error('Failed to restore folder trees:', err);
        } finally {
          setLibrary({ isTreeLoading: false });
        }
      })();

      if (pathToSelect && pathToSelect.startsWith(ALBUM_VIEW_PREFIX)) {
        const activeAlbumId = folderState?.activeAlbumId;
        if (activeAlbumId) {
          try {
            const albumTree: any = await invoke(Invokes.GetAlbums);
            setLibrary({ albumTree });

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
            if (album) {
              await handleSelectAlbum(album.id, album.name, album.images);
            } else {
              await handleSelectSubfolder(rootFolders[0], false, undefined, false);
            }
          } catch (e) {
            console.error('Failed to restore album session:', e);
            await handleSelectSubfolder(rootFolders[0], false, undefined, false);
          }
        } else {
          await handleSelectSubfolder(rootFolders[0], false, undefined, false);
        }
      } else if (pathToSelect && pathToSelect.startsWith(SMART_ALBUM_VIEW_PREFIX)) {
        // The photos follow once the library index is read (`refreshSmartAlbumView`).
        const smartAlbumId = folderState?.activeSmartAlbumId;
        const smartAlbums = await refreshSmartAlbums().catch(() => []);
        if (smartAlbumId && findSmartAlbum(smartAlbums, smartAlbumId)) {
          await handleSelectSmartAlbum(smartAlbumId);
        } else {
          await handleSelectSubfolder(rootFolders[0], false, undefined, false);
        }
      } else if (pathToSelect === PREVIOUS_IMPORT_VIEW) {
        await handleSelectPreviousImport();
      } else if (pathToSelect === DUPLICATES_VIEW) {
        await handleSelectDuplicates();
      } else if (pathToSelect && pathToSelect.startsWith(FOLDERS_VIEW_PREFIX)) {
        const folders: string[] = folderState?.activeFolderPaths ?? [];
        if (folders.length > 0) await handleSelectFolders(folders);
        else await handleSelectSubfolder(rootFolders[0], false, undefined, false);
      } else if (pathToSelect && pathToSelect.startsWith(KEYWORD_VIEW_PREFIX)) {
        // Settings saved before several keywords hold one `activeKeyword`.
        const keywords: string[] = folderState?.activeKeywords?.length
          ? folderState.activeKeywords
          : folderState?.activeKeyword
            ? [folderState.activeKeyword]
            : [];
        if (keywords.length > 0) {
          const matchAll = !!folderState?.keywordMatchAll;
          useLibraryStore.getState().setSearchCriteria({ tags: [], text: '', mode: matchAll ? 'AND' : 'OR' });
          await handleSelectKeyword(keywords, false, false, true);
        } else {
          await handleSelectSubfolder(rootFolders[0], false, undefined, false);
        }
      } else {
        await handleSelectSubfolder(pathToSelect, false, undefined, false);
      }
    };

    restore().catch((err) => {
      console.error('Failed to restore session:', err);
      toast.error('Failed to restore session. A folder may have been moved or deleted.');
      handleGoHome();
      useLibraryStore.getState().setLibrary({ isTreeLoading: false });
    });
  };

  return {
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
  };
}
