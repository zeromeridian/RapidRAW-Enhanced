import { useCallback, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'react-toastify';
import { closeMergeModal, MergeModalState, useUIStore } from '../store/useUIStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { Invokes } from '../components/ui/AppProperties';
import { MergePreview, MergeSettings, rememberMergeSettings } from '../utils/photoMerge';
import { stackImagesUnder } from './useLibraryActions';

export function useProductivityActions(refreshImageList: () => Promise<void>) {
  const setUI = useUIStore((state) => state.setUI);
  const mergeRequest = useRef(0);

  const updateMerge = useCallback(
    (patch: Partial<MergeModalState>) => {
      setUI((state) => ({ mergeModalState: { ...state.mergeModalState, ...patch } }));
    },
    [setUI],
  );

  const handleStartMerge = useCallback(
    async (previewSize: number) => {
      const request = ++mergeRequest.current;
      const { kind, settings, sourcePaths } = useUIStore.getState().mergeModalState;
      updateMerge({
        error: null,
        isProcessing: true,
        isUpdatingPreview: false,
        preview: null,
        previewSize,
        progressMessage: null,
      });
      try {
        const preview: MergePreview = await invoke(Invokes.StartMerge, {
          kind,
          paths: sourcePaths,
          previewSize,
          settings,
        });
        if (request !== mergeRequest.current || !useUIStore.getState().mergeModalState.isOpen) return;
        updateMerge({ isProcessing: false, preview, progressMessage: null });
      } catch (err) {
        if (request !== mergeRequest.current || !useUIStore.getState().mergeModalState.isOpen) return;
        updateMerge({ error: String(err), isProcessing: false, progressMessage: null });
      }
    },
    [updateMerge],
  );

  const handleMergeSettingsChange = useCallback(
    async (settings: MergeSettings) => {
      const request = ++mergeRequest.current;
      const previousSettings = useUIStore.getState().mergeModalState.settings;
      updateMerge({ isUpdatingPreview: true, settings });
      try {
        const { previewSize } = useUIStore.getState().mergeModalState;
        const preview: MergePreview = await invoke(Invokes.UpdateMergePreview, { previewSize, settings });
        if (request !== mergeRequest.current) return;
        updateMerge({ isUpdatingPreview: false, preview });
      } catch (err) {
        if (request !== mergeRequest.current) return;
        console.error('Failed to update the merge preview:', err);
        toast.error(String(err));
        updateMerge({ isUpdatingPreview: false, settings: previousSettings });
      }
    },
    [updateMerge],
  );

  const handleMergeCreateStackChange = useCallback(
    (createStack: boolean) => updateMerge({ createStack }),
    [updateMerge],
  );

  /** Saves the merge, stacks it on its sources if asked, then closes the dialog with it selected, as LrC. */
  const handleSaveMerge = useCallback(async () => {
    const { createStack, kind, settings, sourcePaths } = useUIStore.getState().mergeModalState;
    try {
      const savedPath: string = await invoke(Invokes.SaveMerge, { settings });
      rememberMergeSettings(kind, settings, createStack);
      if (createStack) stackImagesUnder(savedPath, sourcePaths);
      await refreshImageList();
      useLibraryStore.getState().setLibrary({
        libraryActivePath: savedPath,
        multiSelectedPaths: [savedPath],
        selectionAnchorPath: savedPath,
      });
      closeMergeModal();
    } catch (err) {
      console.error('Failed to save the merged image:', err);
      updateMerge({ error: String(err) });
      throw err;
    }
  }, [refreshImageList, updateMerge]);

  const handleStartHdr = useCallback(
    (paths: string[]) => {
      setUI((state) => ({
        hdrModalState: {
          ...state.hdrModalState,
          isProcessing: true,
          error: null,
          finalImageBase64: null,
          progressMessage: 'Starting HDR process...',
        },
      }));
      invoke(Invokes.MergeHdr, { paths }).catch((err) => {
        setUI((state) => ({ hdrModalState: { ...state.hdrModalState, isProcessing: false, error: String(err) } }));
      });
    },
    [setUI],
  );

  const handleSaveHdr = useCallback(async (): Promise<string> => {
    const { hdrModalState } = useUIStore.getState();
    if (hdrModalState.stitchingSourcePaths.length === 0) {
      const err = 'Source paths for HDR not found.';
      setUI((state) => ({ hdrModalState: { ...state.hdrModalState, error: err } }));
      throw new Error(err);
    }
    try {
      const savedPath: string = await invoke(Invokes.SaveHdr, { firstPathStr: hdrModalState.stitchingSourcePaths[0] });
      await refreshImageList();
      return savedPath;
    } catch (err) {
      console.error('Failed to save HDR image:', err);
      setUI((state) => ({ hdrModalState: { ...state.hdrModalState, error: String(err) } }));
      throw err;
    }
  }, [refreshImageList, setUI]);

  const handleApplyDenoise = useCallback(
    async (intensity: number, method: 'ai' | 'bm3d') => {
      const { denoiseModalState } = useUIStore.getState();
      if (denoiseModalState.targetPaths.length === 0) return;

      setUI((state) => ({
        denoiseModalState: {
          ...state.denoiseModalState,
          isProcessing: true,
          error: null,
          progressMessage: 'Starting engine...',
        },
      }));

      try {
        await invoke(Invokes.ApplyDenoising, {
          path: denoiseModalState.targetPaths[0],
          intensity: intensity,
          method: method,
        });
      } catch (err) {
        setUI((state) => ({
          denoiseModalState: { ...state.denoiseModalState, isProcessing: false, error: String(err) },
        }));
      }
    },
    [setUI],
  );

  const handleBatchDenoise = useCallback(
    async (intensity: number, method: 'ai' | 'bm3d', paths: string[]) => {
      try {
        const savedPaths: string[] = await invoke('batch_denoise_images', { paths, intensity, method });
        await refreshImageList();
        return savedPaths;
      } catch (err) {
        setUI((state) => ({ denoiseModalState: { ...state.denoiseModalState, error: String(err) } }));
        throw err;
      }
    },
    [refreshImageList, setUI],
  );

  const handleSaveDenoisedImage = useCallback(async (): Promise<string> => {
    const { denoiseModalState } = useUIStore.getState();
    if (denoiseModalState.targetPaths.length === 0) throw new Error('No target path');
    const savedPath = await invoke<string>(Invokes.SaveDenoisedImage, {
      originalPathStr: denoiseModalState.targetPaths[0],
    });
    await refreshImageList();
    return savedPath;
  }, [refreshImageList]);

  const handleSaveCollage = useCallback(
    async (base64Data: string, firstPath: string): Promise<string> => {
      try {
        const savedPath: string = await invoke(Invokes.SaveCollage, { base64Data, firstPathStr: firstPath });
        await refreshImageList();
        return savedPath;
      } catch (err) {
        console.error('Failed to save collage:', err);
        throw err;
      }
    },
    [refreshImageList],
  );

  return {
    handleMergeSettingsChange,
    handleMergeCreateStackChange,
    handleSaveMerge,
    handleStartMerge,
    handleStartHdr,
    handleSaveHdr,
    handleApplyDenoise,
    handleBatchDenoise,
    handleSaveDenoisedImage,
    handleSaveCollage,
  };
}
