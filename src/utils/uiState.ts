import { useSettingsStore } from '../store/useSettingsStore';
import { BRUSH_FEATHER_MAX, BRUSH_SIZE_MAX, BRUSH_SIZE_MIN } from '../components/ui/AppProperties';

const BRUSH_SIZE_RANGE = { min: BRUSH_SIZE_MIN, max: BRUSH_SIZE_MAX } as const;
const BRUSH_FEATHER_RANGE = { min: 0, max: BRUSH_FEATHER_MAX } as const;

/**
 * The remembered interface state of this computer (Plan item 94): window layout and brush
 * settings (Plan item 111), in one `AppSettings.uiState` object kept apart from presets and other
 * content. Every entry is a number with its allowed range; add new entries here.
 */
export const UI_STATE_RANGES = {
  leftPanelWidth: { min: 200, max: 500 },
  rightPanelWidth: { min: 280, max: 600 },
  filmstripHeight: { min: 100, max: 400 },
  maskBrushSize: BRUSH_SIZE_RANGE,
  maskBrushFeather: BRUSH_FEATHER_RANGE,
  /** The Opacity a new Brush or Flow component of a mask starts at. */
  maskBrushOpacity: { min: 0, max: 100 },
  aiBrushSize: BRUSH_SIZE_RANGE,
  aiBrushFeather: BRUSH_FEATHER_RANGE,
} as const;

export type UiStateKey = keyof typeof UI_STATE_RANGES;
export type UiState = Partial<Record<UiStateKey, number>>;

/** Saves wait this long for further changes, so a burst of changes is written once. */
const SAVE_DELAY_MS = 300;

/** `value` rounded and kept within `key`'s range. */
export const clampUiState = (key: UiStateKey, value: number): number => {
  const { min, max } = UI_STATE_RANGES[key];
  return Math.round(Math.max(min, Math.min(value, max)));
};

/** `key`'s value in a saved `uiState`, or undefined when it is missing or not a number. */
export const readUiState = (uiState: unknown, key: UiStateKey): number | undefined => {
  const value = uiState && typeof uiState === 'object' ? (uiState as Record<string, unknown>)[key] : undefined;
  return typeof value === 'number' && Number.isFinite(value) ? clampUiState(key, value) : undefined;
};

let pendingChanges: UiState = {};
let saveTimer: ReturnType<typeof setTimeout> | null = null;

/** `key`'s latest remembered value, including a change not yet saved, or undefined. */
export const currentUiState = (key: UiStateKey): number | undefined =>
  pendingChanges[key] ?? readUiState(useSettingsStore.getState().appSettings?.uiState, key);

const savePendingChanges = () => {
  saveTimer = null;
  const changes = pendingChanges;
  pendingChanges = {};
  const { appSettings, handleSettingsChange } = useSettingsStore.getState();
  if (!appSettings) return;

  const saved = appSettings.uiState;
  const changed = (Object.keys(changes) as Array<UiStateKey>).some((key) => readUiState(saved, key) !== changes[key]);
  if (changed) void handleSettingsChange({ ...appSettings, uiState: { ...saved, ...changes } });
};

/** Remembers `changes` (each kept within its range); saved together after a short pause. */
export const rememberUiState = (changes: UiState) => {
  for (const key of Object.keys(changes) as Array<UiStateKey>) {
    const value = changes[key];
    if (value !== undefined) pendingChanges[key] = clampUiState(key, value);
  }
  if (saveTimer !== null) clearTimeout(saveTimer);
  saveTimer = setTimeout(savePendingChanges, SAVE_DELAY_MS);
};
