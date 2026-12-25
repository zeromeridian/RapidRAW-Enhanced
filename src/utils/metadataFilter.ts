import type { ImageFile } from '../components/ui/AppProperties';
import { COLOR_LABEL_SLOTS, CUSTOM_LABEL_VALUE, isColorLabelSlot, storedColorLabel } from './colorLabels';
import { exifText, formatCameraName, getIso, parseAperture, parseFocalLength, parseShutter } from './exifValues';
import { getImageDimensions } from './imageDimensions';
import { getImageFileType } from './imageFileTypes';
import { getImageFlag } from './imageFlags';
import { COPYRIGHT_STATUSES, CopyrightStatus, copyrightStatusOf, metadataFieldText } from './iptcFields';
import { userKeywords } from './keywordSuggestions';

/** A column of the Library's metadata filter bar (Lightroom Classic's Library Filter › Metadata). */
export enum MetadataField {
  Date = 'date',
  Camera = 'camera',
  Lens = 'lens',
  FocalLength = 'focalLength',
  Iso = 'iso',
  Shutter = 'shutter',
  Aperture = 'aperture',
  Megapixels = 'megapixels',
  /** The long edge in pixels, so a photo and its portrait twin share a value. */
  Dimensions = 'dimensions',
  Keyword = 'keyword',
  Label = 'label',
  Flag = 'flag',
  Rating = 'rating',
  FileType = 'fileType',
  /** IPTC, as Lightroom Classic's columns (Plan item 148): the Metadata panel's fields of the same names. */
  Creator = 'creator',
  Country = 'country',
  State = 'state',
  City = 'city',
  /** IPTC Sublocation. */
  Location = 'location',
  CopyrightStatus = 'copyrightStatus',
  /** IPTC Job Identifier. */
  Job = 'job',
}

export const METADATA_FIELDS = Object.values(MetadataField);

/** The IPTC text fields and the key each reads in the photo's `exif` map (`iptcFields.ts`). */
const IPTC_TEXT_FIELD_KEYS = {
  [MetadataField.Creator]: 'Artist',
  [MetadataField.Country]: 'IptcCountry',
  [MetadataField.State]: 'IptcState',
  [MetadataField.City]: 'IptcCity',
  [MetadataField.Location]: 'IptcSublocation',
  [MetadataField.Job]: 'IptcJobId',
} as const;

type IptcTextField = keyof typeof IPTC_TEXT_FIELD_KEYS;

export const IPTC_TEXT_FIELDS = Object.keys(IPTC_TEXT_FIELD_KEYS) as Array<IptcTextField>;
export const DEFAULT_METADATA_COLUMNS = [
  MetadataField.Date,
  MetadataField.Camera,
  MetadataField.Lens,
  MetadataField.FocalLength,
];
export const MAX_METADATA_COLUMNS = 8;

/** The metadata bar's columns: those set (`libraryFilterColumns`), else the default ones. */
export const shownMetadataColumns = (columns: MetadataField[] | undefined) =>
  columns?.length ? columns : DEFAULT_METADATA_COLUMNS;

/** The values picked in each column; a photo must match one value of every column with picks. */
export type MetadataPicks = Partial<Record<MetadataField, string[]>>;

/** The value of a photo that lacks the field (no date, no lens, no keyword, no label). */
export const UNKNOWN_VALUE = '';

/** Fields read from the `exif` map (EXIF and IPTC), which a photo still being scanned does not have yet. */
const EXIF_FIELDS = new Set<MetadataField>([
  MetadataField.Date,
  MetadataField.Camera,
  MetadataField.Lens,
  MetadataField.FocalLength,
  MetadataField.Iso,
  MetadataField.Shutter,
  MetadataField.Aperture,
  MetadataField.Megapixels,
  MetadataField.Dimensions,
  ...IPTC_TEXT_FIELDS,
  MetadataField.CopyrightStatus,
]);

export const isExifField = (field: MetadataField) => EXIF_FIELDS.has(field);

/** Fields whose values sort as numbers. */
const NUMERIC_FIELDS = new Set([
  MetadataField.FocalLength,
  MetadataField.Iso,
  MetadataField.Shutter,
  MetadataField.Aperture,
  MetadataField.Megapixels,
  MetadataField.Dimensions,
  MetadataField.Rating,
]);

/** Even steps a ranged field's values are grouped in, from 0 up to `top`, which also holds every larger value. */
interface ValueRanges {
  step: number;
  top: number;
}

/**
 * Fields the bar shows as ranges rather than single values: a photo's value stays exact (rules compare it), its
 * range is the step it falls in, named by the step's lower end (`20` is 20–30 MP).
 */
const RANGED_FIELDS: Partial<Record<MetadataField, ValueRanges>> = {
  [MetadataField.Megapixels]: { step: 10, top: 100 },
  [MetadataField.Dimensions]: { step: 1000, top: 10000 },
};

export const isRangedField = (field: MetadataField) => field in RANGED_FIELDS;

/** The range a value of a ranged field falls in (its lower end); other fields' values are their own. */
export function rangeOf(field: MetadataField, value: string): string {
  const ranges = RANGED_FIELDS[field];
  const number = parseFloat(value);
  if (!ranges || value === UNKNOWN_VALUE || !Number.isFinite(number)) return value;
  return String(Math.min(Math.floor(number / ranges.step) * ranges.step, ranges.top));
}

/** Every range of a ranged field, lowest first. */
export function listRanges(field: MetadataField): string[] {
  const ranges = RANGED_FIELDS[field];
  if (!ranges) return [];
  return Array.from({ length: ranges.top / ranges.step + 1 }, (_, index) => String(index * ranges.step));
}

/** The upper end of a range (the next range's lower end), or `null` for the open top range. */
export function rangeUpperEnd(field: MetadataField, range: string): number | null {
  const ranges = RANGED_FIELDS[field];
  const lower = parseFloat(range);
  return ranges && lower < ranges.top ? lower + ranges.step : null;
}

const positive = (value: number) => (value > 0 ? String(value) : UNKNOWN_VALUE);

/** Label values in label order: the slots, any Custom label, then each Custom text. */
const labelRank = (value: string) =>
  isColorLabelSlot(value)
    ? COLOR_LABEL_SLOTS.indexOf(value)
    : COLOR_LABEL_SLOTS.length + (value === CUSTOM_LABEL_VALUE ? 0 : 1);

/** A photo's values for one field: one each, except Keyword (every keyword it has) and a Custom label (two). */
export function getMetadataValues(
  image: ImageFile,
  field: MetadataField,
  imageRatings: Record<string, number>,
): string[] {
  const exif = image.exif;
  switch (field) {
    case MetadataField.Date: {
      const match = exif?.DateTimeOriginal?.match(/^(\d{4})[-:](\d{2})[-:](\d{2})/);
      return [match ? `${match[1]}-${match[2]}-${match[3]}` : UNKNOWN_VALUE];
    }
    case MetadataField.Camera:
      return [formatCameraName(exifText(exif?.Make), exifText(exif?.Model))];
    case MetadataField.Lens:
      return [exifText(exif?.LensModel || exif?.Lens)];
    case MetadataField.FocalLength:
      return [positive(Math.round(parseFocalLength(exif?.FocalLength) * 10) / 10)];
    case MetadataField.Iso:
      return [positive(getIso(exif))];
    case MetadataField.Shutter:
      return [positive(parseShutter(exif?.ExposureTime))];
    case MetadataField.Aperture:
      return [positive(Math.round(parseAperture(exif?.FNumber) * 10) / 10)];
    case MetadataField.Megapixels: {
      const size = getImageDimensions(exif);
      return [size ? positive(Math.round((size.width * size.height) / 100_000) / 10) : UNKNOWN_VALUE];
    }
    case MetadataField.Dimensions: {
      const size = getImageDimensions(exif);
      return [size ? String(Math.max(size.width, size.height)) : UNKNOWN_VALUE];
    }
    case MetadataField.Keyword: {
      const keywords = userKeywords(image);
      return keywords.length > 0 ? keywords : [UNKNOWN_VALUE];
    }
    case MetadataField.Label: {
      // A Custom label is both "any Custom label" and its own text (decision 18).
      const label = storedColorLabel(image.tags);
      if (!label) return [UNKNOWN_VALUE];
      return isColorLabelSlot(label) ? [label] : [CUSTOM_LABEL_VALUE, label];
    }
    case MetadataField.Flag:
      return [getImageFlag(image.tags)];
    case MetadataField.Rating:
      return [String(imageRatings[image.path] || 0)];
    case MetadataField.FileType:
      return [getImageFileType(image) ?? UNKNOWN_VALUE];
    case MetadataField.Creator:
    case MetadataField.Country:
    case MetadataField.State:
    case MetadataField.City:
    case MetadataField.Location:
    case MetadataField.Job:
      return [metadataFieldText(exif, IPTC_TEXT_FIELD_KEYS[field])];
    case MetadataField.CopyrightStatus:
      // Unknown is the empty status, which is also the unknown value.
      return [copyrightStatusOf(exif)];
  }
}

/**
 * Text fields whose values are one value apart from case and spacing: cameras and lenses are
 * written differently by different files ("FUJIFILM" in a RAF, "Fujifilm" in a JPEG; doubled
 * spaces in some lens names), keywords match apart from case (`isSameKeyword`), and typed IPTC
 * text ("Bern", "bern") is one place or person.
 */
const LOOSE_TEXT_FIELDS = new Set<MetadataField>([
  MetadataField.Camera,
  MetadataField.Lens,
  MetadataField.Keyword,
  ...IPTC_TEXT_FIELDS,
]);

/** The form two values of a field are compared in; a ranged field's values compare by their range. */
const valueKey = (field: MetadataField, value: string) =>
  LOOSE_TEXT_FIELDS.has(field) ? value.toLowerCase().replace(/\s+/g, ' ').trim() : rangeOf(field, value);

/** Whether two values of a field are the same value (a pick and a listed value, say; a ranged field: one range). */
export const isSameMetadataValue = (field: MetadataField, left: string, right: string) =>
  valueKey(field, left) === valueKey(field, right);

/**
 * Whether a photo's value matches a pick (a metadata bar pick, a rule's value); a Date pick may be a year (`2026`)
 * or month (`2026-11`). Photos are matched against picks by `libraryRules.ts`.
 */
export const matchesPick = (field: MetadataField, value: string, pick: string) =>
  isSameMetadataValue(field, value, pick) ||
  (field === MetadataField.Date && pick !== UNKNOWN_VALUE && value.startsWith(`${pick}-`));

export const hasMetadataPicks = (picks: MetadataPicks | undefined) =>
  Object.values(picks ?? {}).some((values) => values && values.length > 0);

export interface MetadataValueCount {
  value: string;
  count: number;
}

/**
 * The values of one column with how many `images` have each, in display order: dates newest
 * first, numbers ascending, labels and copyright statuses in their own order, text alphabetically; the unknown value
 * last. Text values differing only in case or spacing (`LOOSE_TEXT_FIELDS`) are one row, shown in their most common
 * spelling. Ranged fields list their
 * ranges. Photos still being scanned are left out of EXIF columns.
 */
export function listMetadataValues(
  images: ImageFile[],
  field: MetadataField,
  imageRatings: Record<string, number>,
): MetadataValueCount[] {
  // Per value key: the photo count, and how many photos use each spelling.
  const counts = new Map<string, number>();
  const spellings = new Map<string, Map<string, number>>();
  for (const image of images) {
    if (image.metadataPending && EXIF_FIELDS.has(field)) continue;
    const photoValues = new Map(
      getMetadataValues(image, field, imageRatings).map((v) => [valueKey(field, v), rangeOf(field, v)]),
    );
    for (const [key, value] of photoValues) {
      counts.set(key, (counts.get(key) ?? 0) + 1);
      const forKey = spellings.get(key) ?? new Map<string, number>();
      forKey.set(value, (forKey.get(value) ?? 0) + 1);
      spellings.set(key, forKey);
    }
  }
  const mostCommonSpelling = (key: string) =>
    [...(spellings.get(key) ?? [])].reduce((best, entry) => (entry[1] > best[1] ? entry : best), [key, 0])[0];
  const compare = (a: string, b: string) => {
    if (a === UNKNOWN_VALUE || b === UNKNOWN_VALUE) return a === UNKNOWN_VALUE ? 1 : -1;
    if (field === MetadataField.Date) return b.localeCompare(a);
    if (NUMERIC_FIELDS.has(field)) return parseFloat(a) - parseFloat(b);
    if (field === MetadataField.Label && labelRank(a) !== labelRank(b)) return labelRank(a) - labelRank(b);
    if (field === MetadataField.CopyrightStatus) {
      return COPYRIGHT_STATUSES.indexOf(a as CopyrightStatus) - COPYRIGHT_STATUSES.indexOf(b as CopyrightStatus);
    }
    return a.localeCompare(b, undefined, { numeric: true, sensitivity: 'base' });
  };
  return [...counts]
    .map(([key, count]) => ({ value: mostCommonSpelling(key), count }))
    .sort((left, right) => compare(left.value, right.value));
}

export interface DateNode extends MetadataValueCount {
  /** `2026`, `2026-11` or `2026-11-20`; the unknown date has no children. */
  children: DateNode[];
}

/** Capture days (`YYYY-MM-DD`, newest first) as a Year › Month › Day tree with summed counts. */
export function buildDateTree(days: MetadataValueCount[]): DateNode[] {
  const years: DateNode[] = [];
  for (const day of days) {
    if (day.value === UNKNOWN_VALUE) {
      years.push({ ...day, children: [] });
      continue;
    }
    const yearKey = day.value.slice(0, 4);
    const monthKey = day.value.slice(0, 7);
    let year = years.find((node) => node.value === yearKey);
    if (!year) {
      year = { value: yearKey, count: 0, children: [] };
      years.push(year);
    }
    let month = year.children.find((node) => node.value === monthKey);
    if (!month) {
      month = { value: monthKey, count: 0, children: [] };
      year.children.push(month);
    }
    year.count += day.count;
    month.count += day.count;
    month.children.push({ ...day, children: [] });
  }
  return years;
}

/** How many photos are still waiting for their EXIF. */
export const countPendingMetadata = (images: ImageFile[]) => images.filter((image) => image.metadataPending).length;
