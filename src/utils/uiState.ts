import { useSettingsStore } from '../store/useSettingsStore';
import {
  BRUSH_FEATHER_MAX,
  BRUSH_SIZE_MAX,
  BRUSH_SIZE_MIN,
  COMPARE_MODES,
  STACK_TOP_RULES,
} from '../components/ui/AppProperties';
import { NAME_ROOT_RULES } from './imageStacks';
import { registerPendingSave } from './pendingSaves';

const BRUSH_SIZE_RANGE = { min: BRUSH_SIZE_MIN, max: BRUSH_SIZE_MAX } as const;
const BRUSH_FEATHER_RANGE = { min: 0, max: BRUSH_FEATHER_MAX } as const;
/** A brush's Flow and Density, in percent (Plan item 167). */
const BRUSH_PERCENT_RANGE = { min: 0, max: 100 } as const;

/**
 * The remembered interface state of this computer (Plan item 94): window layout, brush settings
 * (Plan item 111) and Compare (Plan item 19a), in one `AppSettings.uiState` object kept apart from
 * presets and other content. A number entry has its allowed range here; add new entries here.
 */
export const UI_STATE_RANGES = {
  leftPanelWidth: { min: 200, max: 500 },
  /** Develop's left panel (Presets, Profiles, LUTs; Plan item 49), apart from the Library's folder tree. */
  developLeftPanelWidth: { min: 240, max: 500 },
  rightPanelWidth: { min: 280, max: 600 },
  filmstripHeight: { min: 100, max: 400 },
  maskBrushSize: BRUSH_SIZE_RANGE,
  maskBrushFeather: BRUSH_FEATHER_RANGE,
  maskBrushFlow: BRUSH_PERCENT_RANGE,
  maskBrushDensity: BRUSH_PERCENT_RANGE,
  /** The Opacity a new Brush component of a mask starts at. */
  maskBrushOpacity: BRUSH_PERCENT_RANGE,
  /** The Tolerance a Brush component's first smart stroke gives it (Plan item 176). */
  maskBrushTolerance: { min: 1, max: 100 },
  aiBrushSize: BRUSH_SIZE_RANGE,
  aiBrushFeather: BRUSH_FEATHER_RANGE,
  aiBrushFlow: BRUSH_PERCENT_RANGE,
  aiBrushDensity: BRUSH_PERCENT_RANGE,
  relightBrushSize: BRUSH_SIZE_RANGE,
  relightBrushFeather: BRUSH_FEATHER_RANGE,
  relightBrushFlow: BRUSH_PERCENT_RANGE,
  relightBrushDensity: BRUSH_PERCENT_RANGE,
  /** Where Compare's split line sits across the photo, in percent. */
  compareSplit: { min: 0, max: 100 },
  /** How many selected photos the Culling view shows side by side (Plan item 124). */
  cullingSlots: { min: 1, max: 12 },
  /** Stack by Name's last choices (Plan item 103): how many characters, or which separator, ends the root. */
  stackByNameCharacters: { min: 1, max: 64 },
  stackByNameSeparator: { min: 1, max: 9 },
  /** Stack by Capture Time's last time between stacks, in seconds. */
  captureTimeStackGap: { min: 1, max: 3600 },
  /**
   * Find Duplicates' likely mode (Plan item 151): the lowest confidence in percent, and how far apart capture times
   * (seconds), locations (metres) and file sizes (percent) may be; presets are kept within these too.
   */
  duplicateThreshold: { min: 1, max: 100 },
  duplicateTimeTolerance: { min: 0, max: 600 },
  duplicateGpsTolerance: { min: 0, max: 1000 },
  duplicateSizeTolerance: { min: 0, max: 50 },
} as const;

/** Entries that hold one of a fixed list of names; add new ones here. */
export const UI_STATE_CHOICES = {
  /** The layout Compare opens in. */
  compareMode: COMPARE_MODES,
  /** Looks → Presets: A–Z (the default) or the user's own drag order (Plan item 135). */
  presetOrder: ['name', 'custom'],
  /** Whether the Masks panel's brush paints smart strokes (Plan item 176). */
  maskBrushSmart: ['off', 'on'],
  /** LUT Studio's readouts in words (the default) or numbers (Plan item 140). */
  lutStudioReadouts: ['words', 'numbers'],
  /** The stacking dialogs' last choices; Settings → Library's Stack top rule is used until a dialog is. */
  stackByNameRule: NAME_ROOT_RULES,
  stackByNameTopRule: STACK_TOP_RULES,
  captureTimeStackTopRule: STACK_TOP_RULES,
  /** Find Duplicates' last choices (Plan item 151): what to search, and whether copies in one stack count. */
  duplicateScope: ['library', 'source', 'selection'],
  duplicateSameStacks: ['skip', 'include'],
  /** Whether Find Duplicates also looks for likely duplicates. */
  duplicateLikely: ['off', 'on'],
  /** Whether Find Duplicates clears the finder's earlier marks before searching. */
  duplicateClearFirst: ['off', 'on'],
} as const;

/** Entries that hold a short list of names (recent files, an order), with their longest length; add new ones here. */
export const UI_STATE_LISTS = {
  /** LUT Studio's File → Open Recent: project paths (Plan item 140). */
  lutStudioRecent: { max: 10 },
  /** The order of Develop's left panel sections, as dragged (Plan item 49); read with `developSectionOrder`. */
  developSectionOrder: { max: 10 },
  /** Find Duplicates' keeper rules (Plan item 151): all of them in their order, and those switched off. */
  duplicateKeeperOrder: { max: 20 },
  duplicateKeeperOff: { max: 20 },
  /** Find Duplicates' keywords whose photos are left out. */
  duplicateSkipKeywords: { max: 20 },
  /** The likely mode's criteria switched on, each as `criterion:importance`. */
  duplicateLikelyCriteria: { max: 16 },
  /** What Find Duplicates marks (keywords, albums) and whether it is a dry run. */
  duplicateMarks: { max: 4 },
} as const;

export type UiStateRangeKey = keyof typeof UI_STATE_RANGES;
type UiStateChoiceKey = keyof typeof UI_STATE_CHOICES;
type UiStateListKey = keyof typeof UI_STATE_LISTS;
export type UiStateKey = UiStateRangeKey | UiStateChoiceKey | UiStateListKey;
export type UiState = Partial<Record<UiStateRangeKey, number>> &
  Partial<Record<UiStateListKey, string[]>> & {
    [K in UiStateChoiceKey]?: (typeof UI_STATE_CHOICES)[K][number];
  };
type UiStateValue<K extends UiStateKey> = NonNullable<UiState[K]>;

/** Saves wait this long for further changes, so a burst of changes is written once. */
const SAVE_DELAY_MS = 300;

/** `value` rounded and kept within `key`'s range. */
export const clampUiState = (key: UiStateRangeKey, value: number): number => {
  const { min, max } = UI_STATE_RANGES[key];
  return Math.round(Math.max(min, Math.min(value, max)));
};

const isChoiceKey = (key: UiStateKey): key is UiStateChoiceKey => key in UI_STATE_CHOICES;
const isListKey = (key: UiStateKey): key is UiStateListKey => key in UI_STATE_LISTS;

/**
 * `value` as `key` may hold it (a number kept within its range, one of its names, or a list of names cut to
 * its length), or undefined.
 */
const validUiState = <K extends UiStateKey>(key: K, value: unknown): UiStateValue<K> | undefined => {
  if (isListKey(key)) {
    return Array.isArray(value) && value.every((item) => typeof item === 'string')
      ? (value.slice(0, UI_STATE_LISTS[key].max) as UiStateValue<K>)
      : undefined;
  }
  if (isChoiceKey(key)) {
    const choices: ReadonlyArray<unknown> = UI_STATE_CHOICES[key];
    return choices.includes(value) ? (value as UiStateValue<K>) : undefined;
  }
  return typeof value === 'number' && Number.isFinite(value)
    ? (clampUiState(key as UiStateRangeKey, value) as UiStateValue<K>)
    : undefined;
};

/** `key`'s value in a saved `uiState`, or undefined when it is missing or not valid. */
export const readUiState = <K extends UiStateKey>(uiState: unknown, key: K): UiStateValue<K> | undefined =>
  validUiState(key, uiState && typeof uiState === 'object' ? (uiState as Record<string, unknown>)[key] : undefined);

let pendingChanges: UiState = {};
let saveTimer: ReturnType<typeof setTimeout> | null = null;

/** `key`'s latest remembered value, including a change not yet saved, or undefined. */
export const currentUiState = <K extends UiStateKey>(key: K): UiStateValue<K> | undefined =>
  (pendingChanges[key] as UiStateValue<K> | undefined) ??
  readUiState(useSettingsStore.getState().appSettings?.uiState, key);

const savePendingChanges = () => {
  saveTimer = null;
  const changes = pendingChanges;
  pendingChanges = {};
  const { appSettings, handleSettingsChange } = useSettingsStore.getState();
  if (!appSettings) return;

  const saved = appSettings.uiState;
  // JSON compares the lists by their names; numbers and names compare as themselves.
  const changed = (Object.keys(changes) as Array<UiStateKey>).some(
    (key) => JSON.stringify(readUiState(saved, key)) !== JSON.stringify(changes[key]),
  );
  if (changed) void handleSettingsChange({ ...appSettings, uiState: { ...saved, ...changes } });
};

/** Remembers `changes` (each kept valid for its entry); saved together after a short pause. */
export const rememberUiState = (changes: UiState) => {
  for (const key of Object.keys(changes) as Array<UiStateKey>) {
    const value = validUiState(key, changes[key]);
    if (value !== undefined) Object.assign(pendingChanges, { [key]: value });
  }
  if (saveTimer !== null) clearTimeout(saveTimer);
  saveTimer = setTimeout(savePendingChanges, SAVE_DELAY_MS);
};

registerPendingSave(() => {
  if (saveTimer === null) return;
  clearTimeout(saveTimer);
  savePendingChanges();
});
