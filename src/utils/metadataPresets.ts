/**
 * Metadata presets (Plan item 148, decision 3), like Lightroom Classic's: named sets of the Metadata panel's IPTC
 * fields, kept in the app settings (`metadataPresets`). A preset covers the groups picked when it was saved and holds
 * their filled-in fields; applying it (in the panel or at import) writes those and leaves every other field as it is.
 * Rust `app_settings::metadata_preset_for` makes presets of this shape from Import's old Author and Copyright.
 */
import { IPTC_GROUPS, IptcGroup, metadataFieldText } from './iptcFields';
import { NamedPreset, presetIdentities } from './namedPresets';

export interface MetadataPreset extends NamedPreset {
  groups: Array<IptcGroup>;
  /** The filled-in fields of `groups`, keyed as in the photo's `exif` map. */
  fields: Record<string, string>;
}

const IPTC_GROUP_IDS = IPTC_GROUPS.map(({ group }) => group);

/** The groups a new preset covers until others are picked: the ones that stay the same from photo to photo. */
export const DEFAULT_METADATA_PRESET_GROUPS: Array<IptcGroup> = [IptcGroup.Contact, IptcGroup.Copyright];

/** The filled-in fields of `groups` in `values` (a photo's `exif` map or a preset's fields). */
const metadataFieldsOf = (values: Record<string, unknown> | null | undefined, groups: Array<IptcGroup>) => {
  const fields: Record<string, string> = {};
  for (const { group, fields: groupFields } of IPTC_GROUPS) {
    if (!groups.includes(group)) continue;
    for (const { key } of groupFields) {
      const value = metadataFieldText(values, key);
      if (value) fields[key] = value;
    }
  }
  return fields;
};

const withFields = (
  { id, name }: NamedPreset,
  groups: Array<IptcGroup>,
  values: Record<string, unknown> | null | undefined,
): MetadataPreset => {
  const covered = IPTC_GROUP_IDS.filter((group) => groups.includes(group));
  return { id, name, groups: covered, fields: metadataFieldsOf(values, covered) };
};

/** A new preset of the fields of `groups` that the photo's `exif` holds. */
export const createMetadataPreset = (
  name: string,
  groups: Array<IptcGroup>,
  exif: Record<string, unknown> | null | undefined,
): MetadataPreset => withFields({ id: crypto.randomUUID(), name: name.trim() }, groups, exif);

/** `preset` with the photo's fields of the groups it covers, keeping its id and name. */
export const updateMetadataPreset = (preset: MetadataPreset, exif: Record<string, unknown> | null | undefined) =>
  withFields(preset, preset.groups, exif);

/** Whether the photo's fields of the groups `preset` covers differ from it, so Update would change it. */
export const isMetadataPresetDirty = (preset: MetadataPreset, exif: Record<string, unknown> | null | undefined) => {
  const current = metadataFieldsOf(exif, preset.groups);
  const keys = new Set([...Object.keys(current), ...Object.keys(preset.fields)]);
  return [...keys].some((key) => current[key] !== preset.fields[key]);
};

/** Whether the photo holds every field `preset` fills in, as applying it would leave them (an empty preset never). */
export const holdsMetadataPreset = (preset: MetadataPreset, exif: Record<string, unknown> | null | undefined) => {
  const fields = Object.entries(preset.fields);
  return fields.length > 0 && fields.every(([key, value]) => metadataFieldText(exif, key) === value);
};

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null;

/**
 * Presets from untrusted data (settings or a file): unknown groups and fields dropped, those without a name dropped;
 * ids and names made unique against `existing`.
 */
export const sanitizeMetadataPresets = (
  values: unknown,
  existing: Array<MetadataPreset> = [],
): Array<MetadataPreset> => {
  const identity = presetIdentities(existing);
  const presets: Array<MetadataPreset> = [];
  for (const candidate of Array.isArray(values) ? values : []) {
    if (!isRecord(candidate) || typeof candidate.name !== 'string' || !candidate.name.trim()) continue;
    const groups = Array.isArray(candidate.groups)
      ? IPTC_GROUP_IDS.filter((group) => (candidate.groups as Array<unknown>).includes(group))
      : [];
    presets.push(
      withFields(identity(candidate.id, candidate.name), groups, isRecord(candidate.fields) ? candidate.fields : null),
    );
  }
  return presets;
};
