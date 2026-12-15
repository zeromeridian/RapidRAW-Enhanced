import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import { create } from 'zustand';
import { Invokes, LutMark } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useEditorActions } from './useEditorActions';
import { Adjustments } from '../utils/adjustments';

/** A LUT file in `luts/` (Rust `LutEntry`). */
export interface LutEntry {
  name: string;
  path: string;
  /** Its group: the subfolder of `luts/` it is in; empty for none. */
  group: string;
  /** Its path inside `luts/`, which favourites keep. */
  id: string;
}

interface MovedLuts {
  entries: LutEntry[];
  /** `[from, to]` paths. */
  moved: Array<[string, string]>;
}

const SUPPORTED_LUT_EXTENSIONS = ['cube', '3dl', 'png', 'jpg', 'jpeg', 'tif', 'tiff'];

interface LutState {
  entries: LutEntry[];
  /** The LUT folder's LUTs by fingerprint (`list_lut_fingerprints`), path each; null until listed. */
  fingerprints: Record<string, string> | null;
  /** Counts LUT files rewritten in place (same path, new contents), so previews made from them are made again. */
  revision: number;
}

/** The LUT folder as Looks → LUTs and Save as LUT's group list see it. */
export const useLutStore = create<LutState>(() => ({ entries: [], fingerprints: null, revision: 0 }));

/** A LUT file was rewritten at its path (LUT Studio's Export LUT replacing one): its previews are stale. */
export const markLutFilesRewritten = () => useLutStore.setState((state) => ({ revision: state.revision + 1 }));

const refreshFingerprints = async () => {
  try {
    useLutStore.setState({ fingerprints: await invoke<Record<string, string>>(Invokes.ListLutFingerprints) });
  } catch (err) {
    console.error('Failed to list LUT fingerprints:', err);
  }
};

/** The LUT folder as listed after a change, its fingerprints listed again. */
const setEntries = (entries: LutEntry[]) => {
  useLutStore.setState({ entries });
  return refreshFingerprints();
};

/** Lists the LUT folder again (Looks → LUTs, a LUT saved from elsewhere, such as LUT Studio). */
export const refreshLutList = async () => {
  try {
    await setEntries(await invoke<LutEntry[]>(Invokes.ListLuts));
  } catch (err) {
    console.error('Failed to list LUTs:', err);
  }
};

let areFingerprintsRequested = false;

/** The LUT folder's LUTs by fingerprint, listed the first time a view asks for them. */
export function useLutFingerprints() {
  const fingerprints = useLutStore((state) => state.fingerprints);
  useEffect(() => {
    if (areFingerprintsRequested) return;
    areFingerprintsRequested = true;
    refreshFingerprints();
  }, []);
  return fingerprints;
}

/**
 * Whether the photo's LUT (`mark`) is embedded in its edit but not in this computer's LUT folder:
 * it renders, and Looks → LUTs offers to save it. False until the folder is listed.
 */
export const isLutNotSaved = (mark: LutMark | null | undefined, fingerprints: Record<string, string> | null) =>
  !!mark?.fingerprint && fingerprints !== null && fingerprints[mark.fingerprint] === undefined;

interface AppliedLut {
  /** The listed LUT the photo's is: by the table the edit embeds, else by path. */
  path: string | null;
  /** The photo embeds a LUT this computer's LUT folder does not have. */
  isNotSaved: boolean;
}

/**
 * The photo's LUT as Looks → LUTs shows it. An embedded table is matched by its contents, so a LUT file
 * rewritten since (LUT Studio's Export LUT replacing it) is not shown as the photo's: the photo keeps the old
 * table, which shows as a LUT not in the LUT folder. Until the fingerprints are known, and for an edit that
 * embeds no table, the path decides.
 */
export function useAppliedLut(entries: ReadonlyArray<LutEntry>, adjustments: Adjustments): AppliedLut {
  const fingerprints = useLutFingerprints();
  const { lutPath, lutData, lutSize } = adjustments;
  const isListed = !!lutPath && entries.some((entry) => entry.path === lutPath);
  const [embedded, setEmbedded] = useState<{ data: string; fingerprint: string | null } | null>(null);

  useEffect(() => {
    if (!lutData || !lutSize) return;
    let isActive = true;
    invoke<string | null>(Invokes.EmbeddedLutFingerprint, { data: lutData, size: lutSize })
      .then((fingerprint) => {
        if (isActive) setEmbedded({ data: lutData, fingerprint });
      })
      .catch((err) => console.error('Failed to read the embedded LUT:', err));
    return () => {
      isActive = false;
    };
  }, [lutData, lutSize]);

  const fingerprint = lutData && embedded?.data === lutData ? embedded.fingerprint : null;
  if (!fingerprint || !fingerprints) return { path: isListed ? (lutPath ?? null) : null, isNotSaved: false };
  const path = fingerprints[fingerprint] ?? null;
  return { path, isNotSaved: path === null };
}

/** The edit without a finishing LUT. */
const withoutLut = (adjustments: Adjustments): Adjustments => ({
  ...adjustments,
  lutPath: null,
  lutName: null,
  lutData: null,
  lutSize: 0,
  lutIntensity: 100,
});

/** The LUT folder and the photo's finishing LUT (Look → LUT, Looks → LUTs). */
export function useLuts() {
  const { t } = useTranslation();
  const { setAdjustments, handleLutSelect, setLutPreviewOverride } = useEditorActions();

  const clearLut = useCallback(() => setAdjustments(withoutLut, t('ui.lut.historyRemove')), [setAdjustments, t]);

  /** Chooses `entry` as the photo's LUT, or removes it when it is the photo's LUT (`isApplied`). */
  const selectLut = (entry: LutEntry, isApplied: boolean) => {
    setLutPreviewOverride(null);
    if (isApplied) clearLut();
    else handleLutSelect(entry.path);
  };

  /**
   * Save to my LUTs: the photo's embedded LUT into `group`'s folder as a `.cube` file named after
   * it. The edit stays as it is; Looks → LUTs then finds the new file by its table.
   */
  const saveEmbeddedLut = async (group: string) => {
    const { lutName, lutData, lutSize } = useEditorStore.getState().adjustments;
    if (!lutData || !lutSize) return;
    const name = lutName || 'LUT';
    try {
      await invoke<string>(Invokes.SaveEmbeddedLut, { name, data: lutData, size: lutSize, group });
      await refreshLutList();
      toast.success(t('ui.lut.embeddedSaved', { name }));
    } catch (err) {
      toast.error(t('ui.lut.embeddedSaveFailed', { error: String(err) }));
    }
  };

  /** Copies LUT files into `luts/`, or into `group`. */
  const importLuts = async (group?: string) => {
    try {
      const isAndroid = useSettingsStore.getState().osPlatform === 'android';
      const selected = await open({
        multiple: true,
        filters: isAndroid
          ? []
          : [
              {
                name: t('ui.lut.filterLabel'),
                extensions: [...SUPPORTED_LUT_EXTENSIONS, ...SUPPORTED_LUT_EXTENSIONS.map((ext) => ext.toUpperCase())],
              },
            ],
      });
      let sourcePaths = Array.isArray(selected) ? selected : selected ? [selected] : [];
      if (sourcePaths.length === 0) return;

      if (isAndroid) {
        const names = await Promise.all(
          sourcePaths.map((path) =>
            invoke<string>('resolve_android_content_uri_name', { uriStr: path }).catch(() => path),
          ),
        );
        sourcePaths = sourcePaths.filter((_, index) =>
          SUPPORTED_LUT_EXTENSIONS.includes(names[index].split('.').pop()?.toLowerCase() ?? ''),
        );
        if (sourcePaths.length === 0) {
          toast.error(t('ui.lut.importFailed'));
          return;
        }
      }

      await setEntries(await invoke<LutEntry[]>(Invokes.ImportLuts, { sourcePaths, group }));
    } catch (err) {
      console.error('Failed to import LUTs:', err);
      toast.error(t('ui.lut.importFailed'));
    }
  };

  const removeLut = async (entry: LutEntry) => {
    try {
      await setEntries(await invoke<LutEntry[]>(Invokes.RemoveLut, { path: entry.path }));
      if (useEditorStore.getState().adjustments.lutPath === entry.path) clearLut();
    } catch (err) {
      console.error('Failed to remove LUT:', err);
    }
  };

  /**
   * Move to Group, Rename Group and Delete Group (`group` empty: no group). The photo's LUT and
   * favourites follow a moved file.
   */
  const moveToGroup = async (entries: ReadonlyArray<LutEntry>, group: string) => {
    try {
      const result = await invoke<MovedLuts>(Invokes.MoveLutsToGroup, {
        paths: entries.map((entry) => entry.path),
        group,
      });
      setEntries(result.entries);
      const newPathOf = new Map(result.moved);
      const lutPath = useEditorStore.getState().adjustments.lutPath;
      const newLutPath = lutPath ? newPathOf.get(lutPath) : undefined;
      if (newLutPath) {
        setAdjustments((prev: Adjustments) => ({ ...prev, lutPath: newLutPath }));
      }
      const idOfPath = new Map(result.entries.map((entry) => [entry.path, entry.id]));
      const movedIds = new Map(
        entries.flatMap((entry) => {
          const newId = idOfPath.get(newPathOf.get(entry.path) ?? '');
          return newId ? [[entry.id, newId] as const] : [];
        }),
      );
      const { appSettings, handleSettingsChange } = useSettingsStore.getState();
      const favorites = appSettings?.favoriteLuts ?? [];
      if (appSettings && favorites.some((id) => movedIds.has(id))) {
        handleSettingsChange({ ...appSettings, favoriteLuts: favorites.map((id) => movedIds.get(id) ?? id) });
      }
    } catch (err) {
      toast.error(t('ui.lut.moveFailed', { error: String(err) }));
    }
  };

  // Stable, so a browser ending the preview when it closes does not end it on every render.
  const startPreview = useCallback((entry: LutEntry) => setLutPreviewOverride(entry.path), [setLutPreviewOverride]);
  const endPreview = useCallback(() => setLutPreviewOverride(null), [setLutPreviewOverride]);

  return {
    refreshList: refreshLutList,
    selectLut,
    clearLut,
    saveEmbeddedLut,
    importLuts,
    removeLut,
    moveToGroup,
    startPreview,
    endPreview,
  };
}
