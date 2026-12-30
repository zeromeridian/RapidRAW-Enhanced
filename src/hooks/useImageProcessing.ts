import React, { useCallback, useEffect, useRef, useMemo } from 'react';
import { invoke } from '@tauri-apps/api/core';
import debounce from 'lodash.debounce';
import { historyStepToSave, useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useLibraryStore } from '../store/useLibraryStore';
import {
  Adjustments,
  COPYABLE_ADJUSTMENT_KEYS,
  getAdjustmentChanges,
  getBeforeAdjustments,
  getUpscaleFactor,
} from '../utils/adjustments';
import { Invokes, Panel } from '../components/ui/AppProperties';
import { debouncedSave } from './useEditorActions';
import { globalImageCache } from '../utils/ImageLRUCache';
import { stripSentMaskData, withMasks, withoutAiBitmaps } from '../utils/maskUtils';
import { describeHistoryChange } from '../utils/editHistory';
import { registerPendingSave } from '../utils/pendingSaves';

const INTERACTIVE_ANALYTICS_MIN_INTERVAL_MS = 250;
const INTERACTIVE_ANALYTICS_MAX_INTERVAL_MS = 1000;
const INTERACTIVE_ANALYTICS_RENDER_COST_MULTIPLIER = 4;
/**
 * While a mask shape is dragged (on the photo or by its sliders) or a mask is painted, frames are
 * drawn at half the width of other drags, as Lightroom Classic does: the photo keeps up with the
 * pointer, and the release renders it sharp again.
 */
const MASK_DRAG_SCALE = 0.5;

/**
 * The adjustments last rendered for a photo; seeded with the loaded edit, so only later changes
 * are saved (`prevAdjustmentsRef`).
 */
export interface AdjustmentsBaseline {
  path: string;
  adjustments: Adjustments;
}

/** The backend drew the frame on the WGPU display instead of returning an image. */
const isWgpuRender = (buffer: ArrayBuffer) => new TextDecoder().decode(buffer.slice(0, 11)) === 'WGPU_RENDER';

/** Preview sizes go in steps, so a slightly different size on screen reuses the same render. */
const roundUpRes = (res: number) => Math.ceil(res / 256) * 256;

/** A failed preview render that only means a newer request replaced it. */
const SUPERSEDED_ERROR = 'Superseded or worker failed';

export function useImageProcessing(
  transformWrapperRef: any,
  prevAdjustmentsRef: React.RefObject<any>,
  renderRefs: {
    previewJobIdRef: React.RefObject<number>;
    latestRenderedJobIdRef: React.RefObject<number>;
    currentResRef: React.RefObject<number>;
  },
) {
  const { previewJobIdRef, latestRenderedJobIdRef, currentResRef } = renderRefs;

  const selectedImage = useEditorStore((state) => state.selectedImage);
  const storedAdjustments = useEditorStore((state) => state.adjustments);
  const isGuidedPerspectiveActive = useEditorStore((state) => state.isGuidedPerspectiveActive);
  const visualizedPointColorId = useEditorStore((state) =>
    state.isPointColorRangeVisualized ? state.activePointColorId : null,
  );
  const sliderPreview = useEditorStore((state) => state.sliderPreview);
  // While guides are drawn, the preview shows the whole warped frame: uncropped and
  // unstraightened. Visualize Range shows one Point Color's range (`pointColorVisualize`) and
  // an Alt/Option slider drag what the slider affects (`sliderPreview`), both read only by the
  // preview. Saving always uses the stored adjustments.
  const adjustments = useMemo(() => {
    const rendered = isGuidedPerspectiveActive ? { ...storedAdjustments, crop: null, rotation: 0 } : storedAdjustments;
    const visualized = (storedAdjustments.pointColors ?? []).findIndex((point) => point.id === visualizedPointColorId);
    const views = {
      ...(visualized >= 0 && { pointColorVisualize: visualized }),
      ...(sliderPreview && { sliderPreview }),
    };
    return Object.keys(views).length === 0 ? rendered : { ...rendered, ...views };
  }, [isGuidedPerspectiveActive, storedAdjustments, visualizedPointColorId, sliderPreview]);
  const previewOverride = useEditorStore((state) => state.previewOverride);
  const isWaveformVisible = useEditorStore((state) => state.isWaveformVisible);
  const activeWaveformChannel = useEditorStore((state) => state.activeWaveformChannel);
  const displaySize = useEditorStore((state) => state.displaySize);
  const baseRenderSize = useEditorStore((state) => state.baseRenderSize);
  const originalSize = useEditorStore((state) => state.originalSize);
  const showOriginal = useEditorStore((state) => state.showOriginal);
  const compareView = useEditorStore((state) => state.compareView);
  const hasOriginalPreview = useEditorStore((state) => state.originalPreview !== null);
  const originalPreviewUrl = useEditorStore((state) => state.originalPreview?.url ?? null);
  const isSliderDragging = useEditorStore((state) => state.isSliderDragging);
  const setEditor = useEditorStore((state) => state.setEditor);

  const activeRightPanel = useUIStore((state) => state.activeRightPanel);
  const appSettings = useSettingsStore((state) => state.appSettings);
  const multiSelectedPaths = useLibraryStore((state) => state.multiSelectedPaths);

  const isApplyInFlightRef = useRef(false);
  const pendingApplyRef = useRef<{
    adjustments: Adjustments;
    dragging: boolean;
    targetRes?: number;
  } | null>(null);
  /** The Before photo last requested: its adjustments and path (`beforeKey`) and its size. */
  const originalRenderRef = useRef<{ key: string; targetRes: number } | null>(null);
  /** The open photo, once its first frame was asked for. */
  const renderedPathRef = useRef<string | null>(null);
  const dragIdleTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const autoSyncQueueRef = useRef<Promise<unknown>>(Promise.resolve());
  useEffect(() => registerPendingSave(() => autoSyncQueueRef.current), []);
  const lastInteractiveAnalyticsAtRef = useRef(0);
  const lastInteractiveRenderDurationRef = useRef(0);
  const wasSliderDraggingRef = useRef(false);
  const activeWaveformChannelRef = useRef(activeWaveformChannel);
  activeWaveformChannelRef.current = activeWaveformChannel;

  const selectedImagePathRef = useRef<string | null>(null);
  useEffect(() => {
    selectedImagePathRef.current = selectedImage?.path ?? null;
    lastInteractiveAnalyticsAtRef.current = 0;
    lastInteractiveRenderDurationRef.current = 0;
  }, [selectedImage?.path]);

  useEffect(() => {
    if (isSliderDragging && !wasSliderDraggingRef.current) {
      lastInteractiveAnalyticsAtRef.current = performance.now();
    }
    wasSliderDraggingRef.current = isSliderDragging;
  }, [isSliderDragging]);

  const calculateROI = useCallback(() => {
    if (!transformWrapperRef.current) return null;
    const state = transformWrapperRef.current.instance.transformState;
    if (!state) return null;

    if (!baseRenderSize) return null;

    const { scale, positionX, positionY } = state;
    const { width: baseW, height: baseH, offsetX, offsetY, containerWidth, containerHeight } = baseRenderSize;

    if (!baseW || !baseH || !containerWidth || !containerHeight) return null;
    if (scale <= 1.01) return null;

    const paddingPixels = 2.0;
    const paddingX = paddingPixels / baseW;
    const paddingY = paddingPixels / baseH;

    const visibleLeft = -positionX / scale;
    const visibleTop = -positionY / scale;
    const visibleRight = visibleLeft + containerWidth / scale;
    const visibleBottom = visibleTop + containerHeight / scale;

    const imgLeft = offsetX;
    const imgTop = offsetY;
    const imgRight = offsetX + baseW;
    const imgBottom = offsetY + baseH;

    const intersectLeft = Math.max(visibleLeft, imgLeft);
    const intersectTop = Math.max(visibleTop, imgTop);
    const intersectRight = Math.min(visibleRight, imgRight);
    const intersectBottom = Math.min(visibleBottom, imgBottom);

    if (intersectLeft >= intersectRight || intersectTop >= intersectBottom) {
      return null;
    }

    let roiX = (intersectLeft - imgLeft) / baseW;
    let roiY = (intersectTop - imgTop) / baseH;
    let roiW = (intersectRight - intersectLeft) / baseW;
    let roiH = (intersectBottom - intersectTop) / baseH;

    const newRoiX = roiX - paddingX;
    const newRoiY = roiY - paddingY;
    const newRoiW = roiW + paddingX * 2;
    const newRoiH = roiH + paddingY * 2;

    const clampedX = Math.max(0, newRoiX);
    const clampedY = Math.max(0, newRoiY);
    const clampedW = Math.min(1 - clampedX, newRoiW);
    const clampedH = Math.min(1 - clampedY, newRoiH);

    if (clampedW > 0.999 && clampedH > 0.999) return null;

    return [clampedX, clampedY, clampedW, clampedH] as [number, number, number, number];
  }, [baseRenderSize, transformWrapperRef]);

  const executeApplyAdjustments = useCallback(
    async (
      currentAdjustments: Adjustments,
      dragging: boolean = false,
      targetRes?: number,
      computeInteractiveAnalytics: boolean = false,
    ) => {
      const currentPath = selectedImage?.path;
      if (!currentPath) return;
      const renderStartedAt = performance.now();

      const { patchesSentToBackend, isMaskShapeDragging, isMaskBrushPainting } = useEditorStore.getState();
      const newlySentPatches = new Set<string>();
      const payload = stripSentMaskData(currentAdjustments, patchesSentToBackend, newlySentPatches);

      const jobId = ++previewJobIdRef.current;
      const roi = calculateROI();

      try {
        const buffer: ArrayBuffer = await invoke(Invokes.ApplyAdjustments, {
          jsAdjustments: payload,
          isInteractive: dragging,
          interactiveScale: dragging && (isMaskShapeDragging || isMaskBrushPainting) ? MASK_DRAG_SCALE : null,
          targetResolution: targetRes || null,
          roi: roi || null,
          analyticsOptions: {
            computeAnalytics: computeInteractiveAnalytics,
            computeWaveform: !!isWaveformVisible,
            activeWaveformChannel: activeWaveformChannelRef.current || null,
          },
        });

        if (newlySentPatches.size > 0) {
          newlySentPatches.forEach((id) => patchesSentToBackend.add(id));
        }

        if (currentPath !== selectedImagePathRef.current) return;

        if (buffer && buffer.byteLength > 0 && jobId >= latestRenderedJobIdRef.current) {
          latestRenderedJobIdRef.current = jobId;

          if (isWgpuRender(buffer)) {
            setEditor((state) => {
              if (state.interactivePatch && state.interactivePatch.url) URL.revokeObjectURL(state.interactivePatch.url);
              return { interactivePatch: null };
            });
            return;
          }

          if (dragging) {
            const view = new DataView(buffer);
            const patchX = view.getUint32(0, true);
            const patchY = view.getUint32(4, true);
            const patchW = view.getUint32(8, true);
            const patchH = view.getUint32(12, true);
            const fullW = view.getUint32(16, true);
            const fullH = view.getUint32(20, true);

            const imageBuffer = buffer.slice(24);
            const blob = new Blob([imageBuffer], { type: 'image/jpeg' });
            const url = URL.createObjectURL(blob);

            setEditor((state) => {
              if (state.interactivePatch && state.interactivePatch.url)
                setTimeout(() => URL.revokeObjectURL(state.interactivePatch.url), 100);
              return {
                interactivePatch: {
                  url,
                  normX: patchX / fullW,
                  normY: patchY / fullH,
                  normW: patchW / fullW,
                  normH: patchH / fullH,
                },
              };
            });
          } else {
            const blob = new Blob([buffer], { type: 'image/jpeg' });
            const url = URL.createObjectURL(blob);

            if (currentPath !== selectedImagePathRef.current || jobId < latestRenderedJobIdRef.current) {
              URL.revokeObjectURL(url);
              return;
            }

            setEditor((state) => {
              const prevUrl = state.finalPreviewUrl;
              if (prevUrl && prevUrl.startsWith('blob:') && !globalImageCache.isProtected(prevUrl)) {
                setTimeout(() => {
                  if (!globalImageCache.isProtected(prevUrl)) {
                    URL.revokeObjectURL(prevUrl);
                  }
                }, 250);
              }
              if (state.interactivePatch && state.interactivePatch.url) {
                setTimeout(() => URL.revokeObjectURL(state.interactivePatch.url), 500);
              }
              return { finalPreviewUrl: url, interactivePatch: null };
            });
          }
        }
      } catch (err) {
        if (err !== SUPERSEDED_ERROR) {
          console.error('Failed to apply adjustments:', err);
        }
        if (!dragging) {
          setEditor((state) => {
            if (state.interactivePatch && state.interactivePatch.url) URL.revokeObjectURL(state.interactivePatch.url);
            return { interactivePatch: null };
          });
        }
      } finally {
        if (dragging) {
          lastInteractiveRenderDurationRef.current = performance.now() - renderStartedAt;
        }
      }
    },
    [selectedImage?.path, calculateROI, isWaveformVisible, setEditor, previewJobIdRef, latestRenderedJobIdRef],
  );

  const flushPipeline = useCallback(() => {
    if (isApplyInFlightRef.current) return;
    if (!pendingApplyRef.current) return;

    const { adjustments, dragging, targetRes } = pendingApplyRef.current;
    pendingApplyRef.current = null;

    isApplyInFlightRef.current = true;

    const now = performance.now();
    const analyticsInterval = Math.min(
      INTERACTIVE_ANALYTICS_MAX_INTERVAL_MS,
      Math.max(
        INTERACTIVE_ANALYTICS_MIN_INTERVAL_MS,
        lastInteractiveRenderDurationRef.current * INTERACTIVE_ANALYTICS_RENDER_COST_MULTIPLIER,
      ),
    );
    const computeInteractiveAnalytics = dragging && now - lastInteractiveAnalyticsAtRef.current >= analyticsInterval;
    if (computeInteractiveAnalytics) {
      lastInteractiveAnalyticsAtRef.current = now;
    }

    executeApplyAdjustments(adjustments, dragging, targetRes, computeInteractiveAnalytics).finally(() => {
      isApplyInFlightRef.current = false;
      if (pendingApplyRef.current) {
        requestAnimationFrame(() => flushPipeline());
      }
    });
  }, [executeApplyAdjustments]);

  const applyAdjustments = useCallback(
    (currentAdjustments: Adjustments, dragging: boolean = false, targetRes?: number) => {
      if (!selectedImage?.isReady) return;

      pendingApplyRef.current = { adjustments: currentAdjustments, dragging, targetRes };
      flushPipeline();
    },
    [selectedImage?.isReady, flushPipeline, executeApplyAdjustments],
  );

  const generateUncroppedPreview = useCallback(
    (currentAdjustments: Adjustments) => {
      if (!selectedImage?.isReady) return;
      invoke(Invokes.GenerateUncroppedPreview, { jsAdjustments: currentAdjustments }).catch((err) =>
        console.error('Failed to generate uncropped preview:', err),
      );
    },
    [selectedImage?.isReady],
  );

  const upscaleFactor = getUpscaleFactor(adjustments);
  const usesDisplaySize = (appSettings?.enableZoomHifi ?? true) && displaySize.width > 0;
  /** What the photo's size on screen asks for, however large the photo is. */
  const displayRes = useMemo(() => {
    if (!usesDisplaySize) return appSettings?.editorPreviewResolution || 1920;

    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    const sharpnessFactor = 1.25;
    const zoomMultiplier = appSettings?.highResZoomMultiplier || 1.0;
    const effectiveDpr = appSettings?.useFullDpiRendering ? dpr : 1;

    return Math.max(
      Math.max(displaySize.width, displaySize.height) * effectiveDpr * sharpnessFactor * zoomMultiplier,
      512,
    );
  }, [
    usesDisplaySize,
    appSettings?.editorPreviewResolution,
    appSettings?.highResZoomMultiplier,
    appSettings?.useFullDpiRendering,
    displaySize.width,
    displaySize.height,
  ]);
  const calculateTargetRes = useCallback(() => {
    if (!usesDisplaySize) return displayRes;
    let targetRes = displayRes;

    // Super Resolution renders from a base twice the photo's size, so zooming in can use it.
    const origMax = originalSize ? Math.max(originalSize.width, originalSize.height) * upscaleFactor : 0;
    if (origMax > 0) {
      targetRes = Math.min(targetRes, origMax);
      if (targetRes >= origMax * 0.8) {
        targetRes = origMax;
      }
    }

    if (originalSize && targetRes !== origMax) {
      targetRes = roundUpRes(targetRes);
    }

    return Math.round(targetRes);
  }, [upscaleFactor, usesDisplaySize, displayRes, originalSize]);

  // Remembers the largest size the Fit view asked for in the present stage (`fitPreviewDim`).
  const fitStageRef = useRef('');
  useEffect(() => {
    const isFit = baseRenderSize.width > 0 && displaySize.width <= baseRenderSize.width * 1.01;
    if (!selectedImage?.isReady || displaySize.width === 0 || !isFit) return;
    const fitRes = usesDisplaySize ? roundUpRes(displayRes) : displayRes;
    const stage = [
      baseRenderSize.containerWidth,
      baseRenderSize.containerHeight,
      usesDisplaySize,
      appSettings?.editorPreviewResolution,
      appSettings?.highResZoomMultiplier,
      appSettings?.useFullDpiRendering,
    ].join(':');
    const known = fitStageRef.current === stage ? (useEditorStore.getState().fitPreviewDim ?? 0) : 0;
    fitStageRef.current = stage;
    if (fitRes !== known) setEditor({ fitPreviewDim: Math.max(known, fitRes) });
  }, [
    selectedImage?.isReady,
    baseRenderSize,
    displaySize.width,
    usesDisplaySize,
    displayRes,
    appSettings?.editorPreviewResolution,
    appSettings?.highResZoomMultiplier,
    appSettings?.useFullDpiRendering,
    setEditor,
  ]);

  const requestHiFiZoom = useMemo(
    () =>
      debounce((currentAdjustments: Adjustments, targetRes: number) => {
        if (targetRes > currentResRef.current) {
          currentResRef.current = targetRes;
          applyAdjustments(currentAdjustments, false, targetRes);
        }
      }, 50),
    [applyAdjustments, currentResRef],
  );

  /**
   * Renders the Before photo for `path` unless the same one was already asked for at this size
   * or larger (zooming in asks for a sharper one).
   */
  const renderOriginal = useMemo(
    () =>
      debounce(async (path: string, beforeAdjustments: Adjustments, key: string, targetRes: number) => {
        const last = originalRenderRef.current;
        if (last?.key === key && targetRes <= last.targetRes) return;
        const request = { key, targetRes };
        originalRenderRef.current = request;
        try {
          const buffer: ArrayBuffer = await invoke(Invokes.RenderOriginalPreview, {
            jsAdjustments: beforeAdjustments,
            targetResolution: targetRes,
          });
          if (originalRenderRef.current !== request || path !== selectedImagePathRef.current) return;
          if (!buffer || buffer.byteLength === 0) return;
          const url = isWgpuRender(buffer) ? null : URL.createObjectURL(new Blob([buffer], { type: 'image/jpeg' }));
          setEditor({ originalPreview: { path, url } });
        } catch (err) {
          if (originalRenderRef.current === request) originalRenderRef.current = null;
          if (err !== SUPERSEDED_ERROR) console.error('Failed to render the Before photo:', err);
        }
      }, 100),
    [setEditor],
  );

  useEffect(() => {
    if (activeRightPanel === Panel.Crop && selectedImage?.isReady) {
      generateUncroppedPreview(adjustments);
    }
  }, [adjustments, activeRightPanel, selectedImage?.isReady, generateUncroppedPreview]);

  useEffect(() => {
    if (selectedImage?.isReady && displaySize.width > 0 && !isSliderDragging) {
      const finalRes = calculateTargetRes();

      if (finalRes > currentResRef.current) {
        requestHiFiZoom(adjustments, finalRes);
      }
    }
    return () => {
      requestHiFiZoom.cancel();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    displaySize.width,
    displaySize.height,
    calculateTargetRes,
    selectedImage?.isReady,
    isSliderDragging,
    requestHiFiZoom,
  ]);

  useEffect(() => {
    if (!selectedImage?.isReady) return;

    if (dragIdleTimer.current) clearTimeout(dragIdleTimer.current);

    // The photo's own size on screen is not known before its first frame, which therefore renders
    // at the size photos are prepared for.
    const isFirstRender = renderedPathRef.current !== selectedImage.path;
    const targetRes = Math.max(
      calculateTargetRes(),
      isFirstRender ? (useEditorStore.getState().fitPreviewDim ?? 0) : 0,
    );
    const renderAdjustments = previewOverride ?? adjustments;

    if (isSliderDragging) {
      if (appSettings?.enableLivePreviews !== false) {
        applyAdjustments(renderAdjustments, true, targetRes);
      }
    } else {
      dragIdleTimer.current = setTimeout(() => {
        currentResRef.current = targetRes;
        renderedPathRef.current = selectedImage.path;

        applyAdjustments(renderAdjustments, false, targetRes);

        if (previewOverride) return;

        // Save only what changed while the photo is open: its first render after loading is not a
        // change, so merely viewing a photo writes no sidecar or XMP.
        const prev = prevAdjustmentsRef.current;
        const isSamePhoto = prev?.path === selectedImage.path;
        if (isSamePhoto && prev.adjustments !== storedAdjustments) {
          debouncedSave(
            selectedImage.path,
            storedAdjustments,
            historyStepToSave(useEditorStore.getState(), storedAdjustments),
          );
        }

        const otherPaths = multiSelectedPaths.filter((p) => p !== selectedImage.path);
        if (appSettings?.copyPasteSettings?.autoSync && otherPaths.length > 0) {
          if (isSamePhoto) {
            const includedKeys = appSettings?.copyPasteSettings?.includedAdjustments || COPYABLE_ADJUSTMENT_KEYS;
            const sync = getAdjustmentChanges(prev.adjustments, storedAdjustments, includedKeys);
            if (sync) {
              otherPaths.forEach((p) => globalImageCache.delete(p));
              // Apply updates in order so a later change to the same control always wins.
              // Synced masks keep their ids, so each photo keeps the AI parts it made for itself
              // and makes the new ones (Plan item 90).
              autoSyncQueueRef.current = autoSyncQueueRef.current
                .then(() =>
                  invoke(Invokes.ApplyAdjustmentsToPaths, {
                    paths: otherPaths,
                    adjustments: withMasks(sync.complete, withoutAiBitmaps),
                    changes: withMasks(sync.changes, withoutAiBitmaps),
                    // Background AI results count and make the open photo's too (Plan item 142).
                    syncSource: selectedImage.path,
                    // Each synced photo names the step as the open photo's history does.
                    historyLabel: describeHistoryChange(prev.adjustments, storedAdjustments),
                  }),
                )
                .catch((err) => {
                  console.error('Failed to apply adjustments to multi-selection:', err);
                });
            }
          }
        }
        prevAdjustmentsRef.current = { path: selectedImage.path, adjustments: storedAdjustments };
      }, 0);
    }

    return () => {
      if (dragIdleTimer.current) clearTimeout(dragIdleTimer.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    adjustments,
    previewOverride,
    selectedImage?.path,
    selectedImage?.isReady,
    isSliderDragging,
    multiSelectedPaths,
    appSettings?.enableLivePreviews,
    appSettings?.copyPasteSettings?.includedAdjustments,
    appSettings?.copyPasteSettings?.autoSync,
    isWaveformVisible,
  ]);

  // The Before photo (Compare, Show Original) is rendered while one of them shows it, except in
  // Crop and while guides are drawn, where the edit shows its whole frame. It is kept while the
  // photo stays open, so showing it again is instant.
  const isBeforeShown =
    (showOriginal || compareView !== 'off') &&
    !!selectedImage?.isReady &&
    activeRightPanel !== Panel.Crop &&
    !isGuidedPerspectiveActive;
  const isBeforeShownRef = useRef(isBeforeShown);
  isBeforeShownRef.current = isBeforeShown;
  const beforeKey = useMemo(
    () =>
      selectedImage
        ? JSON.stringify([
            selectedImage.path,
            appSettings?.useWgpuRenderer,
            getBeforeAdjustments(storedAdjustments, selectedImage.isRaw),
          ])
        : '',
    [selectedImage?.path, selectedImage?.isRaw, appSettings?.useWgpuRenderer, storedAdjustments],
  );

  useEffect(() => {
    if (!isBeforeShown || isSliderDragging || displaySize.width === 0 || !selectedImage) return;
    const beforeAdjustments = getBeforeAdjustments(useEditorStore.getState().adjustments, selectedImage.isRaw);
    renderOriginal(selectedImage.path, beforeAdjustments, beforeKey, calculateTargetRes());
    return () => renderOriginal.cancel();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isBeforeShown, beforeKey, isSliderDragging, displaySize.width, calculateTargetRes, renderOriginal]);

  // A hidden Before photo no longer framed like the edit is dropped; a shown one stays until
  // its replacement arrives.
  useEffect(() => {
    if (!isBeforeShownRef.current) setEditor({ originalPreview: null });
  }, [beforeKey, setEditor]);

  // Without a Before photo (another photo opened, the framing changed) the backend frees its own.
  useEffect(() => {
    if (!hasOriginalPreview) return;
    return () => {
      originalRenderRef.current = null;
      invoke(Invokes.ReleaseOriginalPreview).catch((err) => console.error('Failed to release the Before photo:', err));
    };
  }, [hasOriginalPreview]);

  useEffect(() => {
    if (!originalPreviewUrl) return;
    return () => URL.revokeObjectURL(originalPreviewUrl);
  }, [originalPreviewUrl]);

  return {
    applyAdjustments,
    executeApplyAdjustments,
  };
}
