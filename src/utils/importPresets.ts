/**
 * Import Presets (Plan item 64 phase 4, `docs/IMPORT_PLAN.md` decisions 19 and 20): named sets of
 * the Import dialog's keywords, metadata preset, file name template with its Custom Texts and
 * "Don't import suspected duplicates" switch, kept in the app settings (`importPresets`). The
 * template part is a `FilenameTemplate`'s, stored as text, so the template helpers apply to it
 * unchanged. Their Author and Copyright of before Plan item 148 became metadata presets (Rust
 * `app_settings::migrate_import_metadata`).
 */
import { presetIdentities } from './namedPresets';
import { FilenameTemplate, isFilenameTemplateDirty, normalizeCustomTexts, withTemplate } from './filenameTemplates';
import { USER_TAG_PREFIX, isSameKeyword } from './keywords';

export interface ImportPreset extends FilenameTemplate {
  /** Stored tags (`user:Places|Berlin`). */
  keywords: Array<string>;
  /** The metadata preset (`MetadataPreset`) given to the imported photos; absent for none. */
  metadataPresetId?: string;
  /** Absent in presets saved before the switch existed, which then leave the dialog's as it is. */
  skipDuplicates?: boolean;
  /**
   * The saved file name template the preset's template was picked from, so loading the preset shows
   * that template by name; absent when none was (or in presets saved before it was kept).
   */
  templateId?: string;
}

/** The Import dialog's fields a preset holds. */
export interface ImportPresetFields {
  keywords: Array<string>;
  /** The metadata preset picked, or null. */
  metadataPresetId: string | null;
  template: string;
  /** One per `{text}`, `{text2}`, `{text3}`. */
  texts: Array<string>;
  skipDuplicates: boolean;
  /** The saved file name template picked in the editor, or null. */
  templateId: string | null;
}

/** A preset with this id and name holding `fields`; `skipDuplicates` and `templateId` only when known. */
const withFields = (
  { id, name }: { id: string; name: string },
  fields: Omit<ImportPresetFields, 'skipDuplicates'> & { skipDuplicates?: boolean },
): ImportPreset => ({
  ...withTemplate({ id, name }, fields.template.trim(), fields.texts),
  keywords: [...fields.keywords],
  ...(fields.metadataPresetId ? { metadataPresetId: fields.metadataPresetId } : {}),
  ...(fields.skipDuplicates === undefined ? {} : { skipDuplicates: fields.skipDuplicates }),
  ...(fields.templateId ? { templateId: fields.templateId } : {}),
});

export const createImportPreset = (name: string, fields: ImportPresetFields): ImportPreset =>
  withFields({ id: crypto.randomUUID(), name: name.trim() }, fields);

/** `preset` overwritten with `fields`, keeping its id and name. */
export const updateImportPreset = (preset: ImportPreset, fields: ImportPresetFields): ImportPreset =>
  withFields(preset, fields);

/**
 * The dialog's fields after picking `preset`. With `clearsEmpty`, a field the preset leaves empty
 * empties the dialog's too; else the dialog keeps what it holds (decision 20). An empty template
 * always keeps the dialog's, since an import needs one.
 */
export const applyImportPreset = (
  preset: ImportPreset,
  current: ImportPresetFields,
  clearsEmpty: boolean,
): ImportPresetFields => {
  const pick = <T>(value: T, isEmpty: boolean, kept: T) => (clearsEmpty || !isEmpty ? value : kept);
  const hasTemplate = preset.template.trim() !== '';
  return {
    keywords: pick(preset.keywords, preset.keywords.length === 0, current.keywords),
    metadataPresetId: pick(preset.metadataPresetId ?? null, !preset.metadataPresetId, current.metadataPresetId),
    template: hasTemplate ? preset.template : current.template,
    // Like picking a saved template: its own texts when it has some, else the dialog's.
    texts: hasTemplate && preset.texts !== undefined ? normalizeCustomTexts(preset.texts) : current.texts,
    // A switch is never empty, so "clears empty" does not apply to it.
    skipDuplicates: preset.skipDuplicates ?? current.skipDuplicates,
    templateId: hasTemplate ? (preset.templateId ?? null) : current.templateId,
  };
};

const sameKeywords = (left: Array<string>, right: Array<string>) =>
  left.length === right.length && left.every((tag) => right.some((other) => isSameKeyword(tag, other)));

/** Whether the dialog's fields differ from what picking `preset` would give them. */
export const isImportPresetDirty = (preset: ImportPreset, current: ImportPresetFields, clearsEmpty: boolean) => {
  const applied = applyImportPreset(preset, current, clearsEmpty);
  return (
    !sameKeywords(applied.keywords, current.keywords) ||
    applied.metadataPresetId !== current.metadataPresetId ||
    // Another Rename preset is a change, even with the same template text.
    applied.templateId !== current.templateId ||
    applied.skipDuplicates !== current.skipDuplicates ||
    isFilenameTemplateDirty(
      { id: preset.id, name: preset.name, template: applied.template.trim(), texts: applied.texts },
      current.template.trim(),
      current.texts,
    )
  );
};

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null;

/** Stored user tags from untrusted data, each once (ignoring case). */
const sanitizeKeywords = (values: unknown): Array<string> => {
  const keywords: Array<string> = [];
  for (const value of Array.isArray(values) ? values : []) {
    if (typeof value !== 'string' || !value.startsWith(USER_TAG_PREFIX)) continue;
    if (value.length === USER_TAG_PREFIX.length) continue;
    if (!keywords.some((kept) => isSameKeyword(kept, value))) keywords.push(value);
  }
  return keywords;
};

const text = (value: unknown) => (typeof value === 'string' ? value : '');

/**
 * Presets from untrusted data (settings or a file): those without a name dropped, missing fields
 * empty; ids and names made unique against `existing`.
 */
export const sanitizeImportPresets = (values: unknown, existing: Array<ImportPreset> = []): Array<ImportPreset> => {
  const identity = presetIdentities(existing);
  const presets: Array<ImportPreset> = [];
  for (const candidate of Array.isArray(values) ? values : []) {
    if (!isRecord(candidate) || typeof candidate.name !== 'string' || !candidate.name.trim()) continue;
    presets.push(
      withFields(identity(candidate.id, candidate.name), {
        keywords: sanitizeKeywords(candidate.keywords),
        metadataPresetId: text(candidate.metadataPresetId) || null,
        template: text(candidate.template),
        texts: normalizeCustomTexts(candidate.texts),
        skipDuplicates: typeof candidate.skipDuplicates === 'boolean' ? candidate.skipDuplicates : undefined,
        templateId: text(candidate.templateId) || null,
      }),
    );
  }
  return presets;
};
