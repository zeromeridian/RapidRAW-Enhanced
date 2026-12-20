/**
 * Colour labels (Plan item 155, `LABELS_PLAN.md`): five fixed slots, and label sets that name them.
 *
 * A photo's label is its `color:` tag: a slot (`color:red`) or, when the label matched no slot, a Custom label kept
 * exactly as read (`color:To Print`). Switching or renaming a set changes no photo data, only the names shown and the
 * text the next XMP write gives `xmp:Label` (`color_labels.rs`).
 */
import { NamedPreset, normalizePresetName, presetIdentities } from './namedPresets';

export const COLOR_LABEL_PREFIX = 'color:';

/** The colour slots, in label order (Shift+1…5); `SLOTS` in `color_labels.rs`. */
export const COLOR_LABEL_SLOTS = ['red', 'yellow', 'green', 'blue', 'purple'] as const;
export type ColorLabelSlot = (typeof COLOR_LABEL_SLOTS)[number];

export interface Color {
  color: string;
  name: string;
}

/** The slots with their swatch colours. */
export const COLOR_LABELS: Array<Color & { name: ColorLabelSlot }> = [
  { name: 'red', color: '#ef4444' },
  { name: 'yellow', color: '#facc15' },
  { name: 'green', color: '#4ade80' },
  { name: 'blue', color: '#60a5fa' },
  { name: 'purple', color: '#a78bfa' },
];

/** The swatch of a Custom label: white, as in Lightroom Classic. */
export const CUSTOM_LABEL_COLOR = '#f5f5f5';

/**
 * "Any Custom label" in filters, presets and smart album rules, next to the slots (and the Quick Filter's `none`). A
 * Custom label whose text is "custom" falls under it too, which is right: it is a Custom label.
 */
export const CUSTOM_LABEL_VALUE = 'custom';

/** What `check_color_labels` reports of the library or a folder (`color_label_check.rs`). */
export interface ColorLabelCheck {
  /** Each Custom label text with its photos. */
  custom: Array<{ text: string; paths: string[] }>;
  /** Each text that named more than one colour: the slot picked, then the other colours it names. */
  ambiguous: Array<{ text: string; slot: ColorLabelSlot; candidates: ColorLabelSlot[]; paths: string[] }>;
  /** The photos whose own XMP holds another label name than the active set gives them. */
  outdatedXmp: string[];
  /** A set naming more of the photos' colours as their XMP does than the active set. */
  suggestedSet: { id: string; count: number } | null;
  isScanning: boolean;
}

/** A label set: a name for each slot in `COLOR_LABEL_SLOTS` order; an empty name shows the colour's own name. */
export interface ColorLabelSet extends NamedPreset {
  names: string[];
}

export const DEFAULT_COLOR_LABEL_SET_ID = 'default';

/**
 * The read-only sets, as `BUILT_IN_SETS` in `color_labels.rs`. Default's names are left empty, so they show the
 * colours' names in the app's language; the XMP still gets the English ones.
 */
const BUILT_IN_COLOR_LABEL_SETS: Array<{ id: string; names: string[] }> = [
  { id: DEFAULT_COLOR_LABEL_SET_ID, names: ['', '', '', '', ''] },
  {
    id: 'lightroom-review-status',
    names: ['To Delete', 'Color Correction Needed', 'Good to Use', 'Retouching Needed', 'To Print'],
  },
  { id: 'bridge-default', names: ['Select', 'Second', 'Approved', 'Review', 'To Do'] },
];

const BUILT_IN_IDS = new Set(BUILT_IN_COLOR_LABEL_SETS.map((set) => set.id));

export const isBuiltInColorLabelSet = (set: NamedPreset) => BUILT_IN_IDS.has(set.id);

/** The names of the built-in sets, in the app's language. */
export type BuiltInSetNames = Record<string, string>;

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null;

/** Five trimmed names from untrusted data; anything else is an empty name. */
const cleanNames = (names: unknown) =>
  COLOR_LABEL_SLOTS.map((_, index) => {
    const name = Array.isArray(names) ? names[index] : undefined;
    return typeof name === 'string' ? name.trim() : '';
  });

/**
 * User sets from untrusted data (settings or a file): names cleaned to five, sets without a name dropped, ids and
 * names made unique against `existing` (built-in ids are never taken).
 */
export const sanitizeColorLabelSets = (values: unknown, existing: ColorLabelSet[] = []): ColorLabelSet[] => {
  const identity = presetIdentities([...existing, ...BUILT_IN_COLOR_LABEL_SETS.map(({ id }) => ({ id, name: '' }))]);
  const sets: ColorLabelSet[] = [];
  for (const candidate of Array.isArray(values) ? values : []) {
    if (!isRecord(candidate) || typeof candidate.name !== 'string' || !candidate.name.trim()) continue;
    sets.push({ ...identity(candidate.id, candidate.name), names: cleanNames(candidate.names) });
  }
  return sets;
};

/** The built-in sets (named in the app's language) followed by the user's sets from the settings. */
export const colorLabelSetsFromSettings = (userSets: unknown, builtInNames: BuiltInSetNames): ColorLabelSet[] => [
  ...BUILT_IN_COLOR_LABEL_SETS.map(({ id, names }) => ({ id, name: builtInNames[id] ?? id, names })),
  ...sanitizeColorLabelSets(userSets),
];

/** The set in use: the chosen one, or the default set when it no longer exists (as `active_id` in Rust). */
export const activeColorLabelSet = (sets: ColorLabelSet[], activeId?: string | null) =>
  sets.find((set) => set.id === activeId) ?? sets.find((set) => set.id === DEFAULT_COLOR_LABEL_SET_ID) ?? sets[0];

export const isColorLabelSlot = (value: string): value is ColorLabelSlot =>
  (COLOR_LABEL_SLOTS as readonly string[]).includes(value);

/** The stored text of a photo's label: its first `color:` tag without the prefix. */
export const storedColorLabel = (tags?: string[] | null) =>
  tags?.find((tag) => tag.startsWith(COLOR_LABEL_PREFIX))?.slice(COLOR_LABEL_PREFIX.length) || null;

/** The text of a photo's Custom label, or null when it has a colour label or none. */
export const customLabelText = (tags?: string[] | null) => {
  const label = storedColorLabel(tags);
  return label && !isColorLabelSlot(label) ? label : null;
};

/**
 * Problems with a set's names (decision 15): a name used twice (case ignored) blocks saving; a slot named after
 * another colour only warns. `colorNames` are the colours' names to check against (English and the app's language).
 */
export const checkColorLabelNames = (names: string[], colorNames: (slot: ColorLabelSlot) => string[]) => {
  const normalized = names.map(normalizePresetName);
  const duplicate = normalized.find((name, index) => name && normalized.indexOf(name) !== index);
  const misnamed = COLOR_LABEL_SLOTS.flatMap((slot, index) => {
    const name = normalized[index];
    const other = COLOR_LABEL_SLOTS.find(
      (candidate) =>
        candidate !== slot && colorNames(candidate).some((colorName) => normalizePresetName(colorName) === name),
    );
    return name && other ? [{ slot, other }] : [];
  });
  return { duplicate: duplicate ?? null, misnamed };
};
