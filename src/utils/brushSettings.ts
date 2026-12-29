import { BrushKind, BrushSettings, Panel } from '../components/ui/AppProperties';
import { Mask, ToolType } from '../components/panel/right/Masks';
import { useEditorStore } from '../store/useEditorStore';
import { UiState, UiStateRangeKey, currentUiState, readUiState, rememberUiState } from './uiState';

type RememberedBrushSetting = 'size' | 'feather' | 'flow' | 'density';

/**
 * Where each brush's size, feather, flow and density are remembered across photos and relaunches
 * (Plan items 111, 167, 169). Brush or Eraser is not remembered: every launch starts with the brush.
 */
const BRUSH_UI_STATE_KEYS: Record<BrushKind, Record<RememberedBrushSetting, UiStateRangeKey>> = {
  [BrushKind.Mask]: {
    size: 'maskBrushSize',
    feather: 'maskBrushFeather',
    flow: 'maskBrushFlow',
    density: 'maskBrushDensity',
  },
  [BrushKind.Ai]: { size: 'aiBrushSize', feather: 'aiBrushFeather', flow: 'aiBrushFlow', density: 'aiBrushDensity' },
  [BrushKind.Relight]: {
    size: 'relightBrushSize',
    feather: 'relightBrushFeather',
    flow: 'relightBrushFlow',
    density: 'relightBrushDensity',
  },
};

const REMEMBERED_BRUSH_SETTINGS = Object.keys(BRUSH_UI_STATE_KEYS[BrushKind.Mask]) as RememberedBrushSetting[];

/** The brush the open right panel paints with, or null when it has none; in Adjustments, Relight's Remove Brush while on. */
export const brushKindForPanel = (panel: Panel | null, isRelightBrushOn = false): BrushKind | null => {
  if (panel === Panel.Masks) return BrushKind.Mask;
  if (panel === Panel.Ai) return BrushKind.Ai;
  return panel === Panel.Adjustments && isRelightBrushOn ? BrushKind.Relight : null;
};

/** Gives every brush the settings saved in `uiState`, where present. */
export const restoreBrushSettings = (uiState: unknown) => {
  const { brushSettings, setEditor } = useEditorStore.getState();
  const restored = { ...brushSettings };
  for (const kind of Object.values(BrushKind)) {
    const next = { ...brushSettings[kind] };
    for (const setting of REMEMBERED_BRUSH_SETTINGS) {
      next[setting] = readUiState(uiState, BRUSH_UI_STATE_KEYS[kind][setting]) ?? next[setting];
    }
    restored[kind] = next;
  }
  restored[BrushKind.Mask].smart = readUiState(uiState, 'maskBrushSmart') === 'on';
  setEditor({ brushSettings: restored });
};

/** Changes `kind`'s brush settings and remembers them. */
export const updateBrushSettings = (kind: BrushKind, updater: (settings: BrushSettings) => BrushSettings) => {
  const { brushSettings, setEditor } = useEditorStore.getState();
  const next = updater(brushSettings[kind]);
  setEditor({ brushSettings: { ...brushSettings, [kind]: next } });
  const keys = BRUSH_UI_STATE_KEYS[kind];
  rememberUiState(
    Object.fromEntries(REMEMBERED_BRUSH_SETTINGS.map((setting) => [keys[setting], next[setting]])) as UiState,
  );
};

/** A new brush component starts painting, not erasing. */
export const selectBrushTool = (kind: BrushKind) =>
  updateBrushSettings(kind, (settings) => ({ ...settings, tool: ToolType.Brush }));

/** A mask component painted with the Masks panel's brush; a new one starts at the last Opacity used. */
export const isBrushSubMaskType = (type: string) => type === Mask.Brush;

/** The Opacity a new Brush mask component starts at: the last one set on such a component. */
export const rememberedBrushOpacity = () => currentUiState('maskBrushOpacity') ?? 100;

export const rememberBrushOpacity = (opacity: number) => rememberUiState({ maskBrushOpacity: opacity });

export const DEFAULT_SMART_BRUSH_TOLERANCE = 30;

/** Turns the Masks panel's smart strokes on or off, and remembers it. */
export const setSmartBrush = (isOn: boolean) => {
  updateBrushSettings(BrushKind.Mask, (settings) => ({ ...settings, smart: isOn }));
  rememberUiState({ maskBrushSmart: isOn ? 'on' : 'off' });
};

/** A Brush component's Tolerance for its smart strokes; one without any starts at the last one set. */
export const smartBrushTolerance = (parameters: { tolerance?: number } | undefined) =>
  parameters?.tolerance ?? currentUiState('maskBrushTolerance') ?? DEFAULT_SMART_BRUSH_TOLERANCE;

export const rememberSmartBrushTolerance = (tolerance: number) => rememberUiState({ maskBrushTolerance: tolerance });

/** Whether a Brush component has smart strokes, which its Tolerance shapes. */
export const hasSmartStrokes = (parameters: { lines?: Array<{ smart?: boolean }> } | undefined) =>
  !!parameters?.lines?.some((line) => line.smart);
