import React, { useState, useEffect, useRef, useCallback, useMemo, memo } from 'react';
import { Image as ImageIcon } from 'lucide-react';
import clsx from 'clsx';
import { Grid, useGridCallbackRef } from 'react-window';
import { useTranslation } from 'react-i18next';
import { ImageFile, ThumbnailAspectRatio, GroupingMode } from '../ui/AppProperties';
import Text from '../ui/Text';
import { TextColors, TextVariants, TextWeights } from '../../types/typography';
import { useProcessStore } from '../../store/useProcessStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import { useLibraryStore } from '../../store/useLibraryStore';
import { GroupBadgeInfo, PairBadgePart } from '../../utils/imageGrouping';
import { getTilePairParts } from '../../utils/pairs';
import { getImageFlag } from '../../utils/imageFlags';
import ImageFlagBadge from '../ui/ImageFlagBadge';
import {
  CameraPreviewMark,
  CellFooter,
  PhotoFrame,
  RejectedDim,
  SCROLLBAR_WIDTH,
  StackCornerMark,
  StackGrips,
  ThumbnailBadges,
  shadedCell,
} from '../ui/ThumbnailCell';
import { useColorLabels } from '../../hooks/useColorLabels';
import { useCtrlClickMenuGuard } from '../../hooks/useCtrlClickMenuGuard';

// A cell's parts around the photo in pixels: its padding, the line that parts cells, and the rating under the photo.
const CELL_PADDING = 6;
const CELL_LINE = 1;
const CELL_FOOTER_HEIGHT = 14;

/** A cell's width for a photo of `ratio` (width / height), in whole pixels so the lines between cells stay even. */
const getCellWidth = (cellHeight: number, ratio: number) => {
  const photoHeight = Math.max(1, cellHeight - 2 * CELL_PADDING - CELL_LINE - CELL_FOOTER_HEIGHT);
  return Math.round(photoHeight * ratio) + 2 * CELL_PADDING + CELL_LINE;
};

interface ImageLayer {
  id: string;
  url: string;
  opacity: number;
}

interface ItemData {
  imageList: ImageFile[];
  imageRatings: any;
  selectedPath: string | undefined;
  multiSelectedPaths: string[];
  thumbnailAspectRatio: ThumbnailAspectRatio;
  onRequestThumbnails?: (paths: string[]) => void;
  onContextMenu?: (event: any, path: string) => void;
  onImageSelect?: (path: string, event: any) => void;
  itemHeight: number;
  setRatio: (index: number, ratio: number) => void;
  groupBadgeInfo?: Map<string, GroupBadgeInfo> | null;
}

const FilmstripThumbnail = memo(
  ({
    imageFile,
    imageRatings,
    isActive,
    isSelected,
    onContextMenu,
    onImageSelect,
    thumbnailAspectRatio,
    index,
    setRatio,
    stackBadge,
    pairParts,
  }: {
    imageFile: ImageFile;
    imageRatings: any;
    isActive: boolean;
    isSelected: boolean;
    onContextMenu?: (event: any, path: string) => void;
    onImageSelect?: (path: string, event: any) => void;
    thumbnailAspectRatio: ThumbnailAspectRatio;
    index: number;
    setRatio: (index: number, ratio: number) => void;
    stackBadge?: GroupBadgeInfo;
    pairParts?: PairBadgePart[];
  }) => {
    const { t } = useTranslation();
    const thumbData = useProcessStore((s) => s.thumbnails[imageFile.path]);

    const [layers, setLayers] = useState<ImageLayer[]>([]);
    const [photoRatio, setPhotoRatio] = useState<number | null>(null);

    const [currentPath, setCurrentPath] = useState(imageFile.path);
    if (currentPath !== imageFile.path) {
      setCurrentPath(imageFile.path);
      setLayers([]);
      setPhotoRatio(null);
    }

    const pathRef = useRef(imageFile.path);
    const hadDataOnPathChange = useRef(!!thumbData);

    if (pathRef.current !== imageFile.path) {
      pathRef.current = imageFile.path;
      hadDataOnPathChange.current = !!thumbData;
    }

    const isInitialLoad = useRef(true);

    const { path, tags, is_edited: isEdited } = imageFile;
    const rating = imageRatings?.[path] || 0;
    const imageFlag = getImageFlag(tags);
    const colorLabel = useColorLabels().labelOf(tags);
    const stackVisual = stackBadge?.stackVisual;
    const cell = shadedCell({ isActive, isSelected, isStacked: !!stackVisual, label: colorLabel });
    // A photo filling its area (Cover) needs no ratio for the frame and dimming over it.
    const shownRatio = thumbnailAspectRatio === ThumbnailAspectRatio.Contain ? photoRatio : null;
    const isVirtualCopy = path.includes('?vc=');

    const cleanPath = path.split('?')[0];
    const filename = cleanPath.split(/[\\/]/).pop() || '';

    const truncatedTitle =
      filename.length > 40 ? filename.substring(0, 20) + '...' + filename.substring(filename.length - 17) : filename;
    const ctrlClickMenuGuard = useCtrlClickMenuGuard((e) => onImageSelect?.(path, e));

    useEffect(() => {
      if (thumbnailAspectRatio === ThumbnailAspectRatio.Contain && thumbData) {
        const img = new Image();
        img.onload = () => {
          const ratio = img.naturalWidth / img.naturalHeight;
          setRatio(index, ratio);
          setPhotoRatio(ratio);

          if (isInitialLoad.current) {
            setTimeout(() => {
              isInitialLoad.current = false;
            }, 50);
          }
        };
        img.src = thumbData;
      }
    }, [thumbData, thumbnailAspectRatio, index, setRatio]);

    useEffect(() => {
      if (!thumbData) {
        setLayers([]);
        return;
      }

      setLayers((prev) => {
        if (prev.some((l) => l.id === thumbData)) return prev;

        if (prev.length === 0) {
          if (hadDataOnPathChange.current) {
            return [{ id: thumbData, url: thumbData, opacity: 1 }];
          } else {
            return [{ id: thumbData, url: thumbData, opacity: 0 }];
          }
        }

        return [...prev, { id: thumbData, url: thumbData, opacity: 0 }];
      });
    }, [thumbData, imageFile.path]);

    useEffect(() => {
      const layerToFadeIn = layers.find((l) => l.opacity === 0);
      if (layerToFadeIn) {
        const frame = requestAnimationFrame(() => {
          setLayers((prev) => prev.map((l) => (l.id === layerToFadeIn.id ? { ...l, opacity: 1 } : l)));
        });
        return () => cancelAnimationFrame(frame);
      }
    }, [layers]);

    const handleTransitionEnd = useCallback((finishedId: string) => {
      setLayers((prev) => {
        const finishedIndex = prev.findIndex((l) => l.id === finishedId);
        if (finishedIndex < 0 || prev.length <= 1) return prev;
        return prev.slice(finishedIndex);
      });
    }, []);

    const imageClasses = `w-full h-full group-hover:scale-[1.02] transition-transform duration-300`;

    return (
      <div
        className={clsx(
          'h-full w-full flex flex-col cursor-pointer shrink-0 group relative transition-colors duration-150',
          cell.className,
        )}
        style={{ ...cell.style, padding: CELL_PADDING }}
        {...ctrlClickMenuGuard}
        onClick={(e: any) => {
          e.stopPropagation();
          onImageSelect?.(path, e);
        }}
        onContextMenu={(e: any) => onContextMenu?.(e, path)}
        data-tooltip={truncatedTitle}
      >
        <StackGrips info={stackVisual} path={path} />
        {/* The active photo is a little smaller, so its bright cell reads as a clear border (owner, 2026-12-15). */}
        <div className={clsx('relative flex-1 min-h-0 overflow-hidden', isActive && 'm-1')}>
          <CameraPreviewMark path={path} compact />
          <ImageFlagBadge flag={imageFlag} className="absolute bottom-1 left-2 z-30 pointer-events-none" />
          {layers.length > 0 ? (
            <div className="absolute inset-0 w-full h-full">
              {layers.map((layer) => (
                <div
                  key={layer.id}
                  className="absolute inset-0 w-full h-full"
                  style={{
                    opacity: layer.opacity,
                    transition: 'opacity 150ms ease-in-out',
                    willChange: 'opacity',
                  }}
                  onTransitionEnd={() => handleTransitionEnd(layer.id)}
                >
                  <img
                    alt={truncatedTitle}
                    className={`${imageClasses} ${
                      thumbnailAspectRatio === ThumbnailAspectRatio.Contain ? 'object-contain' : 'object-cover'
                    } relative`}
                    loading="lazy"
                    decoding="async"
                    src={layer.url}
                  />
                </div>
              ))}
            </div>
          ) : (
            <div className="w-full h-full flex items-center justify-center">
              <ImageIcon size={24} className="opacity-60 animate-pulse" />
            </div>
          )}

          {/* Every photo but the active one is dimmed, so the active photo stands out however bright
              it is (owner, 2026-12-15). Over the photo only: the number and badges stay readable. */}
          <div
            className={clsx(
              'absolute inset-0 bg-black/30 pointer-events-none transition-opacity duration-150',
              isActive ? 'opacity-0' : 'opacity-100',
            )}
          />
          {layers.length > 0 && (
            <PhotoFrame isActive={isActive} isSelected={isSelected} label={colorLabel} ratio={shownRatio} />
          )}

          {/* The stack mark, then Lightroom Classic's filmstrip number (the photo's place in the list,
              bold), side by side in the corner so the number is never covered (owner, 2026-12-15). */}
          <div className="absolute top-0.5 left-0.5 z-20 flex items-center gap-1 pointer-events-none">
            <StackCornerMark
              info={stackVisual}
              count={stackBadge?.count}
              label={stackBadge?.label}
              path={path}
              compact
            />
            <span className="first:pl-1 text-sm font-bold leading-none tabular-nums text-white/70 [text-shadow:0_1px_3px_rgb(0_0_0/0.6)] select-none">
              {index + 1}
            </span>
          </div>

          <ThumbnailBadges
            isEdited={isEdited}
            // A stack shows its own marks (`StackMarks`); the pill keeps the RAW+JPEG grouping badge.
            groupBadge={
              stackBadge?.label && !stackVisual ? { label: stackBadge.label, count: stackBadge.count } : undefined
            }
            pairParts={pairParts}
            compact
          />

          {isVirtualCopy && (
            <>
              <div className="absolute bottom-0 right-0 w-1/2 h-1/2 bg-linear-to-tl from-black/30 via-black/0 to-transparent pointer-events-none z-0" />

              <div className="absolute bottom-1 right-1 z-10">
                <Text
                  as="div"
                  variant={TextVariants.small}
                  color={TextColors.white}
                  weight={TextWeights.bold}
                  className="shadow-md text-[10px] px-1 py-0.5 rounded-full bg-black/30"
                  data-tooltip={t('ui.filmstrip.tooltips.virtualCopy')}
                >
                  {t('ui.filmstrip.virtualCopyAbbreviation')}
                </Text>
              </div>
            </>
          )}

          <RejectedDim flag={imageFlag} ratio={shownRatio} className="z-30" />
        </div>
        <CellFooter rating={rating} label={colorLabel} height={CELL_FOOTER_HEIGHT} compact />
      </div>
    );
  },
);

const FilmstripCell = ({
  columnIndex,
  style,
  imageList,
  imageRatings,
  selectedPath,
  multiSelectedPaths,
  thumbnailAspectRatio,
  onContextMenu,
  onImageSelect,
  itemHeight,
  setRatio,
  groupBadgeInfo,
}: any) => {
  const imageFile = imageList[columnIndex];

  return (
    <div style={{ ...style, height: itemHeight }}>
      <FilmstripThumbnail
        imageFile={imageFile}
        imageRatings={imageRatings}
        isActive={selectedPath === imageFile.path}
        isSelected={multiSelectedPaths.includes(imageFile.path)}
        onContextMenu={onContextMenu}
        onImageSelect={onImageSelect}
        thumbnailAspectRatio={thumbnailAspectRatio}
        index={columnIndex}
        setRatio={setRatio}
        stackBadge={groupBadgeInfo?.get(imageFile.path)}
        pairParts={getTilePairParts(groupBadgeInfo, imageFile)}
      />
    </div>
  );
};

const FilmstripList = ({
  height,
  width,
  data,
}: {
  height: number;
  width: number;
  data: Omit<ItemData, 'itemHeight' | 'setRatio'> & { clickTriggeredScroll: React.RefObject<boolean> };
}) => {
  const [gridHandle, setGridHandle] = useGridCallbackRef();
  const ratioMapRef = useRef<Record<number, number>>({});
  const [ratioMapVersion, setRatioMapVersion] = useState(0);
  const visibleRange = useRef({ start: 0, stop: 0 });
  const renderedRange = useRef<{ start: number; stop: number } | null>(null);
  const prevSelectedPath = useRef<string | null>(null);
  const isReadyForSmooth = useRef(false);
  const resizeEndTimer = useRef<number | null>(null);
  const currentDataRef = useRef(data);
  currentDataRef.current = data;
  const pendingResizeRef = useRef<number | null>(null);
  const lowestPendingIndexRef = useRef<number>(Infinity);
  const isAnimatingScroll = useRef(false);
  const scrollAnimationTimeout = useRef<any>(null);
  const pendingScrollTarget = useRef<number | null>(null);
  const hasCompletedInitialScroll = useRef(false);
  // While the strip opens its layout keeps settling (thumbnail ratios, the folder tree folding away, the
  // item height), so the opening photo is kept centred until the user scrolls or picks another photo.
  const followsOpeningPhoto = useRef(true);

  // Cells fill the strip, above the scroll bar when they need one.
  const itemHeight = useMemo(() => {
    let totalWidth = 0;
    for (let i = 0; i < data.imageList.length; i++) {
      const ratio = data.thumbnailAspectRatio === ThumbnailAspectRatio.Cover ? 1 : ratioMapRef.current[i] || 1.5;
      totalWidth += getCellWidth(height, ratio);
    }
    return totalWidth <= width ? height : height - SCROLLBAR_WIDTH;
  }, [data.imageList.length, data.thumbnailAspectRatio, height, width, ratioMapVersion]);

  const getColumnWidth = useCallback(
    (index: number) => {
      const ratio = data.thumbnailAspectRatio === ThumbnailAspectRatio.Cover ? 1 : ratioMapRef.current[index] || 1.5;
      return getCellWidth(itemHeight, ratio);
    },
    [data.thumbnailAspectRatio, itemHeight, ratioMapVersion],
  );

  useEffect(() => {
    isReadyForSmooth.current = false;
    const timer = setTimeout(() => {
      isReadyForSmooth.current = true;
    }, 500);
    return () => clearTimeout(timer);
  }, []);

  useEffect(() => {
    if (!isReadyForSmooth.current) {
      return;
    }

    if (resizeEndTimer.current) clearTimeout(resizeEndTimer.current);

    resizeEndTimer.current = window.setTimeout(() => {
      const { selectedPath, imageList, multiSelectedPaths } = currentDataRef.current;

      if (selectedPath && gridHandle && multiSelectedPaths.length <= 1) {
        const index = imageList.findIndex((img) => img.path === selectedPath);
        if (index !== -1) {
          gridHandle.scrollToColumn({ index, align: 'center', behavior: 'smooth' });
        }
      }
    }, 500);

    return () => {
      if (resizeEndTimer.current) clearTimeout(resizeEndTimer.current);
    };
  }, [height, width, gridHandle]);

  useEffect(() => {
    return () => {
      if (pendingResizeRef.current !== null) {
        cancelAnimationFrame(pendingResizeRef.current);
      }
      if (scrollAnimationTimeout.current) {
        clearTimeout(scrollAnimationTimeout.current);
      }
    };
  }, []);

  useEffect(() => {
    ratioMapRef.current = {};
    setRatioMapVersion((v) => v + 1);
  }, [data.thumbnailAspectRatio]);

  // Requests the missing thumbnails of every rendered cell (upstream `7af29d6f`).
  const requestRenderedThumbnails = useCallback(() => {
    const { onRequestThumbnails, imageList } = currentDataRef.current;
    const range = renderedRange.current;
    if (!onRequestThumbnails || !range) return;

    const cached = useProcessStore.getState().thumbnails;
    const pathsToRequest: string[] = [];

    for (let i = range.start; i <= range.stop; i++) {
      const img = imageList[i];
      if (img && !cached[img.path]) {
        pathsToRequest.push(img.path);
      }
    }

    if (pathsToRequest.length > 0) {
      onRequestThumbnails(pathsToRequest);
    }
  }, []);

  const onCellsRendered = useCallback(
    (
      visibleCells: { columnStartIndex: number; columnStopIndex: number; rowStartIndex: number; rowStopIndex: number },
      allCells: { columnStartIndex: number; columnStopIndex: number; rowStartIndex: number; rowStopIndex: number },
    ) => {
      visibleRange.current = {
        start: visibleCells.columnStartIndex,
        stop: visibleCells.columnStopIndex,
      };
      renderedRange.current = {
        start: allCells.columnStartIndex,
        stop: allCells.columnStopIndex,
      };
      requestRenderedThumbnails();
    },
    [requestRenderedThumbnails],
  );

  // A photo added inside the rendered range (a new virtual copy, say) leaves that range unchanged,
  // so `onCellsRendered` does not run for it: request its thumbnail when the list changes.
  useEffect(() => {
    requestRenderedThumbnails();
  }, [data.imageList, requestRenderedThumbnails]);

  const isItemVisible = useCallback((index: number) => {
    const { start, stop } = visibleRange.current;
    return index > start && index < stop;
  }, []);

  const performSafeScroll = useCallback(
    (index: number, bypassLock = false) => {
      if (!gridHandle) return;

      if (!bypassLock && isAnimatingScroll.current) {
        pendingScrollTarget.current = index;
        return;
      }

      isAnimatingScroll.current = true;
      pendingScrollTarget.current = null;

      gridHandle.scrollToColumn({
        index,
        align: 'center',
        behavior: isReadyForSmooth.current ? 'smooth' : 'instant',
      });

      if (scrollAnimationTimeout.current) clearTimeout(scrollAnimationTimeout.current);

      scrollAnimationTimeout.current = setTimeout(() => {
        isAnimatingScroll.current = false;

        if (pendingScrollTarget.current !== null && pendingScrollTarget.current !== index) {
          const nextTarget = pendingScrollTarget.current;
          if (!isItemVisible(nextTarget)) {
            performSafeScroll(nextTarget);
          } else {
            pendingScrollTarget.current = null;
          }
        }
      }, 250);
    },
    [gridHandle, isItemVisible],
  );

  useEffect(() => {
    const currentPath = data.selectedPath;

    if (currentPath && gridHandle) {
      const index = data.imageList.findIndex((img) => img.path === currentPath);

      if (index !== -1) {
        if (currentPath !== prevSelectedPath.current) {
          if (prevSelectedPath.current !== null) followsOpeningPhoto.current = false;
          const isVisible = isItemVisible(index);

          if (data.clickTriggeredScroll.current) {
            data.clickTriggeredScroll.current = false;
            performSafeScroll(index, true);
          } else if (!isVisible) {
            performSafeScroll(index);
          }
          prevSelectedPath.current = currentPath;
        } else {
          if (!hasCompletedInitialScroll.current && !isItemVisible(index)) {
            performSafeScroll(index, true);
          }
          hasCompletedInitialScroll.current = true;
        }
      }
    }
  }, [data.selectedPath, data.imageList, isItemVisible, data.clickTriggeredScroll, performSafeScroll, gridHandle]);

  useEffect(() => {
    if (!followsOpeningPhoto.current || !gridHandle) return;
    const { selectedPath, imageList, multiSelectedPaths } = currentDataRef.current;
    if (!selectedPath || multiSelectedPaths.length > 1) return;
    const index = imageList.findIndex((img) => img.path === selectedPath);
    if (index !== -1) gridHandle.scrollToColumn({ index, align: 'center', behavior: 'instant' });
  }, [gridHandle, width, height, itemHeight, ratioMapVersion]);

  const setRatio = useCallback(
    (index: number, ratio: number) => {
      if (Math.abs((ratioMapRef.current[index] || 0) - ratio) > 0.01) {
        ratioMapRef.current[index] = ratio;

        if (index < lowestPendingIndexRef.current) {
          lowestPendingIndexRef.current = index;
        }

        if (pendingResizeRef.current === null) {
          pendingResizeRef.current = requestAnimationFrame(() => {
            if (gridHandle && typeof (gridHandle as any).resetAfterColumnIndex === 'function') {
              (gridHandle as any).resetAfterColumnIndex(lowestPendingIndexRef.current);
            }
            setRatioMapVersion((v) => v + 1);
            lowestPendingIndexRef.current = Infinity;
            pendingResizeRef.current = null;
          });
        }
      }
    },
    [gridHandle],
  );

  const cellProps = useMemo(
    () => ({
      ...data,
      itemHeight,
      setRatio,
    }),
    [data, itemHeight, setRatio],
  );

  return (
    <div
      style={{ height, width }}
      onPointerDown={() => {
        followsOpeningPhoto.current = false;
      }}
    >
      <Grid
        gridRef={setGridHandle}
        defaultWidth={width}
        rowCount={1}
        rowHeight={height}
        columnCount={data.imageList.length}
        columnWidth={getColumnWidth}
        cellComponent={FilmstripCell}
        cellProps={cellProps}
        className="custom-scrollbar"
        style={{ overflowY: 'hidden' }}
        onWheel={(e: React.WheelEvent<HTMLDivElement>) => {
          followsOpeningPhoto.current = false;
          if (e.deltaY !== 0 && Math.abs(e.deltaX) < Math.abs(e.deltaY)) {
            e.currentTarget.scrollLeft += e.deltaY;
            e.preventDefault();
          }
        }}
        onCellsRendered={onCellsRendered}
        overscanCount={16}
      />
    </div>
  );
};

interface FilmStripProps {
  imageList: Array<ImageFile>;
  imageRatings: any;
  isLoading: boolean;
  multiSelectedPaths: Array<string>;
  onClearSelection?(): void;
  onContextMenu?(event: any, path: string): void;
  onImageSelect?(path: string, event: any): void;
  onRequestThumbnails?(paths: string[]): void;
  /** The photo shown: Develop's, or LUT Studio's preview photo. */
  selectedPath?: string;
  thumbnailAspectRatio: ThumbnailAspectRatio;
  totalImages?: number;
  groupBadgeInfo?: Map<string, GroupBadgeInfo> | null;
}

export default function Filmstrip({
  imageList,
  imageRatings,
  isLoading: _isLoading,
  multiSelectedPaths,
  onClearSelection,
  onContextMenu,
  onImageSelect,
  onRequestThumbnails,
  selectedPath,
  thumbnailAspectRatio,
  groupBadgeInfo,
}: FilmStripProps) {
  const clickTriggeredScroll = useRef(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ height: 0, width: 0 });

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (entry) {
        const { height, width } = entry.contentRect;
        setSize((prev) => (prev.height === height && prev.width === width ? prev : { height, width }));
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const groupingMode: GroupingMode = useSettingsStore((s) => s.appSettings?.grouping) ?? 'off';
  const fullImageList = useLibraryStore((s) => s.imageList);

  const filmstripActivePath = useMemo(() => {
    const path = selectedPath;
    if (!path || groupingMode === 'off') return path;
    if (path.includes('?vc=')) return path;
    if (imageList.some((img) => img.path === path)) return path;
    const selected = fullImageList.find((img) => img.path === path);
    if (!selected?.group_id) return path;
    const primary = imageList.find((img) => img.group_id === selected.group_id && !img.is_virtual_copy);
    return primary?.path ?? path;
  }, [selectedPath, imageList, fullImageList, groupingMode]);

  const handleImageSelect = (path: string, event: any) => {
    if (path !== selectedPath) {
      clickTriggeredScroll.current = true;
    }
    onImageSelect?.(path, event);
  };

  return (
    <div ref={containerRef} className="h-full w-full" onClick={onClearSelection}>
      {size.height > 0 && size.width > 0 && (
        <FilmstripList
          height={size.height}
          width={size.width}
          data={{
            imageList,
            imageRatings,
            selectedPath: filmstripActivePath,
            multiSelectedPaths,
            thumbnailAspectRatio,
            onContextMenu,
            onRequestThumbnails,
            onImageSelect: handleImageSelect,
            clickTriggeredScroll,
            groupBadgeInfo,
          }}
        />
      )}
    </div>
  );
}
