import { BrushKind, BrushSettings, Panel } from '../components/ui/AppProperties';
import { Mask, ToolType } from '../components/panel/right/Masks';
import { useEditorStore } from '../store/useEditorStore';
import { UiState, UiStateRangeKey, currentUiState, readUiState, rememberUiState } from './uiState';

/**
 * Where each brush's size and feather are remembered across photos and relaunches (Plan item 111).
 * Brush or Eraser is not remembered: every launch starts with the brush.
 */
const BRUSH_UI_STATE_KEYS: Record<BrushKind, { size: UiStateRangeKey; feather: UiStateRangeKey }> = {
  [BrushKind.Mask]: { size: 'maskBrushSize', feather: 'maskBrushFeather' },
  [BrushKind.Ai]: { size: 'aiBrushSize', feather: 'aiBrushFeather' },
};

/** Mask components painted with the Masks panel's brush; a new one starts at the last Opacity used. */
const BRUSH_SUB_MASK_TYPES: ReadonlySet<string> = new Set([Mask.Brush, Mask.Flow]);

/** The brush the open right panel paints with, or null when it has none. */
export const brushKindForPanel = (panel: Panel | null): BrushKind | null =>
  panel === Panel.Masks ? BrushKind.Mask : panel === Panel.Ai ? BrushKind.Ai : null;

/** Gives every brush the size and feather saved in `uiState`, where present. */
export const restoreBrushSettings = (uiState: unknown) => {
  const { brushSettings, setEditor } = useEditorStore.getState();
  const restored = { ...brushSettings };
  for (const kind of Object.values(BrushKind)) {
    const keys = BRUSH_UI_STATE_KEYS[kind];
    restored[kind] = {
      ...brushSettings[kind],
      size: readUiState(uiState, keys.size) ?? brushSettings[kind].size,
      feather: readUiState(uiState, keys.feather) ?? brushSettings[kind].feather,
    };
  }
  setEditor({ brushSettings: restored });
};

/** Changes `kind`'s brush settings and remembers its size and feather. */
export const updateBrushSettings = (kind: BrushKind, updater: (settings: BrushSettings) => BrushSettings) => {
  const { brushSettings, setEditor } = useEditorStore.getState();
  const next = updater(brushSettings[kind]);
  setEditor({ brushSettings: { ...brushSettings, [kind]: next } });
  const keys = BRUSH_UI_STATE_KEYS[kind];
  rememberUiState({ [keys.size]: next.size, [keys.feather]: next.feather } as UiState);
};

/** A new brush component starts painting, not erasing. */
export const selectBrushTool = (kind: BrushKind) =>
  updateBrushSettings(kind, (settings) => ({ ...settings, tool: ToolType.Brush }));

export const isBrushSubMaskType = (type: string) => BRUSH_SUB_MASK_TYPES.has(type);

/** The Opacity a new Brush or Flow mask component starts at: the last one set on such a component. */
export const rememberedBrushOpacity = () => currentUiState('maskBrushOpacity') ?? 100;

export const rememberBrushOpacity = (opacity: number) => rememberUiState({ maskBrushOpacity: opacity });
