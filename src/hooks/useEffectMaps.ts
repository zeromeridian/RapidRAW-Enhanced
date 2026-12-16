import { RefObject, useCallback, useEffect, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'react-toastify';
import { Adjustments, EFFECT_MAPS, EffectMapKey } from '../utils/adjustments';
import { useEditorStore } from '../store/useEditorStore';
import { useEditorActions } from './useEditorActions';

const setGenerating = (mapKey: EffectMapKey, isGenerating: boolean) =>
  useEditorStore
    .getState()
    .setEditor((state) => ({ generatingEffectMaps: { ...state.generatingEffectMaps, [mapKey]: isGenerating } }));

/**
 * Makes an effect map (`EFFECT_MAPS`) for the photo open in Develop and puts it into its edit.
 * A map that arrives after another photo opened is dropped, so it never lands on the wrong photo.
 * When the map cannot be made, the error shows and the photo's effect switch goes off. Resolves
 * whether the map was stored.
 */
export function useGenerateEffectMap() {
  const { setAdjustments } = useEditorActions();
  return useCallback(
    async (mapKey: EffectMapKey): Promise<boolean> => {
      const { command, enabledKey, errorLabel } = EFFECT_MAPS[mapKey];
      const path = useEditorStore.getState().selectedImage?.path;
      const isStillOpen = () => useEditorStore.getState().selectedImage?.path === path;
      setGenerating(mapKey, true);
      try {
        const map: string = await invoke(command);
        if (!isStillOpen()) return false;
        setAdjustments((prev: Adjustments) => ({ ...prev, [mapKey]: map }));
        return true;
      } catch (e) {
        if (isStillOpen()) {
          toast.error(`Failed to generate ${errorLabel}: ${e}`);
          setAdjustments((prev: Adjustments) => ({ ...prev, [enabledKey]: false }));
        }
        return false;
      } finally {
        setGenerating(mapKey, false);
      }
    },
    [setAdjustments],
  );
}

/**
 * A photo opened in Develop whose depth effect is on without its map, e.g. after Auto Sync or a
 * paste turned it on, makes the map by itself, as AI Denoise does (Plan item 142, decision 4).
 * Once per photo and map while it stays open; the effect's Generate button tries again.
 * `prevAdjustmentsRef` names the photo whose edit the editor holds, so a photo whose edit is still
 * loading is not judged by the last photo's.
 */
export function useMissingEffectMaps(prevAdjustmentsRef: RefObject<{ path: string } | null>) {
  const path = useEditorStore((state) => (state.selectedImage?.isReady ? state.selectedImage.path : null));
  const adjustments = useEditorStore((state) => state.adjustments);
  const isGenerating = useEditorStore((state) => Object.values(state.generatingEffectMaps).some(Boolean));
  const generateEffectMap = useGenerateEffectMap();
  const tried = useRef<{ path: string | null; maps: Set<EffectMapKey> }>({ path: null, maps: new Set() });

  useEffect(() => {
    if (!path || isGenerating || prevAdjustmentsRef.current?.path !== path) return;
    if (tried.current.path !== path) tried.current = { path, maps: new Set() };
    const missing = (Object.keys(EFFECT_MAPS) as EffectMapKey[]).find(
      (mapKey) => !adjustments[mapKey] && EFFECT_MAPS[mapKey].isUsed(adjustments) && !tried.current.maps.has(mapKey),
    );
    if (!missing) return;
    tried.current.maps.add(missing);
    void generateEffectMap(missing);
  }, [path, adjustments, isGenerating, generateEffectMap, prevAdjustmentsRef]);
}
