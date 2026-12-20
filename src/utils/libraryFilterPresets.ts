import {
  EditedStatus,
  FilterCriteria,
  IMAGE_FILE_TYPES,
  ImageFileType,
  RATING_COMPARISONS,
  RatingComparison,
} from '../components/ui/AppProperties';
import { COLOR_LABEL_SLOTS, CUSTOM_LABEL_VALUE } from './colorLabels';
import { IMAGE_FLAG_FILTER_OPTIONS, ImageFlag } from './imageFlags';
import {
  DEFAULT_METADATA_COLUMNS,
  MAX_METADATA_COLUMNS,
  METADATA_FIELDS,
  MetadataField,
  MetadataPicks,
} from './metadataFilter';
import { NamedPreset, presetIdentities } from './namedPresets';

/**
 * Saved Library filters (Plan item 70), like Lightroom Classic's Library Filter presets: the Quick Filter and the
 * metadata bar (its picks, columns and whether it is shown), not the search (owner 2026-12-08, S3). A preset keeps
 * the bar's own settings; as rules it is `filterCriteriaToRules(preset.filter)` (owner 2026-12-09, S8).
 */
export interface LibraryFilterSetup {
  filter: FilterCriteria;
  metadataColumns: MetadataField[];
  isMetadataBarOpen: boolean;
}

export interface LibraryFilterPreset extends NamedPreset, LibraryFilterSetup {}

/** The Library with no filter: what Clear does in the Quick Filter. */
export const NO_LIBRARY_FILTER: FilterCriteria = {
  colors: [],
  flags: [],
  rating: 0,
  ratingComparison: 'atLeast',
  fileTypes: [],
  editedStatus: EditedStatus.All,
  stacked: false,
  metadata: {},
};

const EDITED_STATUSES: string[] = Object.values(EditedStatus);
const COLOR_FILTER_NAMES = [...COLOR_LABEL_SLOTS, CUSTOM_LABEL_VALUE, 'none'];

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null;

/** The members of `value` found in `allowed`, once each, in `allowed`'s order. */
const pickFrom = <T extends string>(value: unknown, allowed: readonly T[]): T[] =>
  Array.isArray(value) ? allowed.filter((item) => value.includes(item)) : [];

const cleanPicks = (value: unknown): MetadataPicks => {
  const picks: MetadataPicks = {};
  if (!isRecord(value)) return picks;
  for (const field of METADATA_FIELDS) {
    const values = value[field];
    if (!Array.isArray(values)) continue;
    const strings = [...new Set(values.filter((item): item is string => typeof item === 'string'))].sort();
    if (strings.length > 0) picks[field] = strings;
  }
  return picks;
};

/**
 * A filter in one canonical form, so two equal filters compare equal as text however they were made: every field
 * present, lists in a fixed order, columns without picks dropped.
 */
export const cleanFilterCriteria = (value: unknown): FilterCriteria => {
  const criteria = isRecord(value) ? value : {};
  const rating = typeof criteria.rating === 'number' && Number.isInteger(criteria.rating) ? criteria.rating : 0;
  const comparison = RATING_COMPARISONS.find((candidate) => candidate === criteria.ratingComparison);
  const editedStatus = EDITED_STATUSES.includes(criteria.editedStatus as string)
    ? (criteria.editedStatus as EditedStatus)
    : EditedStatus.All;
  return {
    colors: pickFrom(criteria.colors, COLOR_FILTER_NAMES),
    flags: pickFrom<ImageFlag>(criteria.flags, IMAGE_FLAG_FILTER_OPTIONS),
    rating: Math.min(5, Math.max(-1, rating)),
    ratingComparison: comparison ?? ('atLeast' as RatingComparison),
    fileTypes: pickFrom<ImageFileType>(criteria.fileTypes, IMAGE_FILE_TYPES),
    editedStatus,
    stacked: criteria.stacked === true,
    metadata: cleanPicks(criteria.metadata),
  };
};

const cleanColumns = (value: unknown): MetadataField[] => {
  const columns = Array.isArray(value)
    ? [...new Set(value.filter((field): field is MetadataField => METADATA_FIELDS.includes(field)))]
    : [];
  return columns.length > 0 ? columns.slice(0, MAX_METADATA_COLUMNS) : DEFAULT_METADATA_COLUMNS;
};

const cleanSetup = (value: Record<string, unknown>): LibraryFilterSetup => ({
  filter: cleanFilterCriteria(value.filter),
  metadataColumns: cleanColumns(value.metadataColumns),
  isMetadataBarOpen: value.isMetadataBarOpen === true,
});

export const createLibraryFilterPreset = (name: string, setup: LibraryFilterSetup): LibraryFilterPreset => ({
  id: crypto.randomUUID(),
  name: name.trim(),
  ...cleanSetup({ ...setup }),
});

/** Overwrites a preset with the current setup, keeping its id and name. */
export const updateLibraryFilterPreset = (
  preset: LibraryFilterPreset,
  setup: LibraryFilterSetup,
): LibraryFilterPreset => ({ ...preset, ...cleanSetup({ ...setup }) });

const setupKey = (setup: LibraryFilterSetup) => JSON.stringify(cleanSetup({ ...setup }));

export const isLibraryFilterPresetDirty = (preset: LibraryFilterPreset, setup: LibraryFilterSetup) =>
  setupKey(preset) !== setupKey(setup);

/**
 * Presets from untrusted data (settings or a file): each setup cleaned; those without a name dropped; ids and names
 * made unique against `existing`.
 */
export const sanitizeLibraryFilterPresets = (
  values: unknown,
  existing: LibraryFilterPreset[] = [],
): LibraryFilterPreset[] => {
  const identity = presetIdentities(existing);
  const presets: LibraryFilterPreset[] = [];
  for (const candidate of Array.isArray(values) ? values : []) {
    if (!isRecord(candidate) || typeof candidate.name !== 'string' || !candidate.name.trim()) continue;
    presets.push({ ...identity(candidate.id, candidate.name), ...cleanSetup(candidate) });
  }
  return presets;
};

/** The names of the default presets, in the app's language. */
export interface LibraryFilterDefaultNames {
  filtersOff: string;
  flagged: string;
  rated: string;
  unrated: string;
  edited: string;
  unedited: string;
}

/**
 * The default presets (owner 2026-12-08, S7: seeded once, editable and deletable like any preset), each with the
 * metadata bar closed and its usual columns.
 */
const defaultLibraryFilterPresets = (names: LibraryFilterDefaultNames): LibraryFilterPreset[] => {
  const preset = (id: string, name: string, filter: Partial<FilterCriteria>): LibraryFilterPreset => ({
    id: `library-filter-${id}`,
    name,
    filter: cleanFilterCriteria({ ...NO_LIBRARY_FILTER, ...filter }),
    metadataColumns: DEFAULT_METADATA_COLUMNS,
    isMetadataBarOpen: false,
  });
  return [
    preset('off', names.filtersOff, {}),
    preset('flagged', names.flagged, { flags: [ImageFlag.Selected] }),
    preset('rated', names.rated, { rating: 1, ratingComparison: 'atLeast' }),
    preset('unrated', names.unrated, { rating: -1 }),
    preset('edited', names.edited, { editedStatus: EditedStatus.EditedOnly }),
    preset('unedited', names.unedited, { editedStatus: EditedStatus.UneditedOnly }),
  ];
};

/**
 * The presets in the app settings, or the default presets while the setting was never written (`null`/absent); once
 * the list is changed, even emptied, the defaults are not offered again.
 */
export const libraryFilterPresetsFromSettings = (
  value: unknown,
  names: LibraryFilterDefaultNames,
): LibraryFilterPreset[] => (value == null ? defaultLibraryFilterPresets(names) : sanitizeLibraryFilterPresets(value));
