import { EditedStatus, FilterCriteria, ImageFile } from '../components/ui/AppProperties';
import { customLabelText } from './colorLabels';
import { hasKeywordOrChild, isAiTag, isSameKeyword } from './keywords';
import { isPathWithin } from './libraryViews';
import { getMetadataValues, isExifField, matchesPick, MetadataField, UNKNOWN_VALUE } from './metadataFilter';
import { getDisplayFilename } from './outputNaming';

/**
 * Library rules (Plan items 70 and 78): Lightroom Classic-style rule rows under Match all / any / none, with nested
 * groups. One format and one evaluator serve smart albums, saved filter presets and the Library filter itself (a
 * filter is turned into rules by `filterCriteriaToRules`), so a rule and the filter it comes from always match the
 * same photos. Values are read by the metadata filter bar's `getMetadataValues`.
 */

export const LIBRARY_RULES_VERSION = 1;

/**
 * The rule fields: the metadata bar's fields and seven more. Keyword is user keywords only, as in the bar. Label Text
 * reads Custom labels only (decision 14 of Plan item 155), so a label set switch never changes what a rule finds.
 */
export const RuleField = {
  ...MetadataField,
  LabelText: 'labelText',
  AiTag: 'aiTag',
  FileName: 'fileName',
  Edited: 'edited',
  Stacked: 'stacked',
  Album: 'album',
  Folder: 'folder',
} as const;

export type RuleField = (typeof RuleField)[keyof typeof RuleField];

export const RuleOperator = {
  /** One of the values; a Date value may be a year (`2026`), a month (`2026-11`) or a day. */
  Is: 'is',
  IsNot: 'isNot',
  AtLeast: 'atLeast',
  AtMost: 'atMost',
  /** Between two values, both included. */
  InRange: 'inRange',
  /**
   * File name, folder, Custom label, camera, lens or IPTC text containing the value; keywords: has one of the values or
   * a child of it.
   */
  Contains: 'contains',
  ContainsAll: 'containsAll',
  DoesNotContain: 'doesNotContain',
  StartsWith: 'startsWith',
  EndsWith: 'endsWith',
  /** The photo has no value (no lens, no label, no keyword, no capture date). */
  IsEmpty: 'isEmpty',
  Before: 'before',
  After: 'after',
  /** Values `[count, unit]`: captured in the last `count` days, weeks, months or years. */
  InLast: 'inLast',
} as const;

export type RuleOperator = (typeof RuleOperator)[keyof typeof RuleOperator];

export type RuleMatch = 'all' | 'any' | 'none';

export const DATE_UNITS = ['days', 'weeks', 'months', 'years'] as const;
export type DateUnit = (typeof DATE_UNITS)[number];

/**
 * A rule row. Every value is a string: ratings and EXIF numbers as in `getMetadataValues` (shutter speed in
 * seconds; Is on Megapixels or Dimensions names a range by its lower end), dates as `YYYY-MM-DD`, Edited and Stacked as `true` or `false`, albums by id, folders as paths; the empty
 * string is the unknown value (a photo without a label, say).
 */
export interface LibraryRule {
  field: RuleField;
  operator: RuleOperator;
  values: string[];
}

export interface LibraryRuleGroup {
  match: RuleMatch;
  rules: LibraryRuleNode[];
}

export type LibraryRuleNode = LibraryRule | LibraryRuleGroup;

/** A saved rule tree. */
export interface LibraryRuleSet extends LibraryRuleGroup {
  version: number;
}

const { Is, IsNot, AtLeast, AtMost, InRange, Contains, ContainsAll, DoesNotContain, StartsWith, EndsWith } =
  RuleOperator;
const { IsEmpty, Before, After, InLast } = RuleOperator;

const NUMBER_OPERATORS: RuleOperator[] = [Is, AtLeast, AtMost, InRange, IsEmpty];
const TEXT_OPERATORS: RuleOperator[] = [Is, IsNot, Contains, IsEmpty];

/** The operators each field offers, in the order the rule editor lists them. */
export const RULE_FIELD_OPERATORS: Record<RuleField, RuleOperator[]> = {
  [RuleField.Rating]: [Is, IsNot, AtLeast, AtMost],
  [RuleField.Flag]: [Is, IsNot],
  [RuleField.Label]: [Is, IsNot, IsEmpty],
  [RuleField.LabelText]: [Contains, Is],
  [RuleField.Keyword]: [Contains, ContainsAll, DoesNotContain, IsEmpty],
  [RuleField.AiTag]: [Contains, ContainsAll, DoesNotContain, IsEmpty],
  [RuleField.FileName]: [Contains, StartsWith, EndsWith, Is],
  [RuleField.FileType]: [Is, IsNot],
  [RuleField.Edited]: [Is],
  [RuleField.Stacked]: [Is],
  [RuleField.Album]: [Is, IsNot],
  [RuleField.Folder]: [Contains, DoesNotContain, Is],
  [RuleField.Date]: [Is, Before, After, InRange, InLast, IsEmpty],
  [RuleField.Camera]: TEXT_OPERATORS,
  [RuleField.Lens]: TEXT_OPERATORS,
  [RuleField.FocalLength]: NUMBER_OPERATORS,
  [RuleField.Iso]: NUMBER_OPERATORS,
  [RuleField.Shutter]: NUMBER_OPERATORS,
  [RuleField.Aperture]: NUMBER_OPERATORS,
  // Is picks ranges, as the metadata bar does; the other operators compare the exact value.
  [RuleField.Megapixels]: NUMBER_OPERATORS,
  [RuleField.Dimensions]: NUMBER_OPERATORS,
  [RuleField.Creator]: TEXT_OPERATORS,
  [RuleField.Country]: TEXT_OPERATORS,
  [RuleField.State]: TEXT_OPERATORS,
  [RuleField.City]: TEXT_OPERATORS,
  [RuleField.Location]: TEXT_OPERATORS,
  [RuleField.CopyrightStatus]: [Is, IsNot],
  [RuleField.Job]: TEXT_OPERATORS,
};

/** What rules read besides the photo itself. */
export interface RuleContext {
  imageRatings: Record<string, number>;
  /** The photos of each plain album, by album id; In album rules match nothing without it. */
  albumPaths?: ReadonlyMap<string, ReadonlySet<string>>;
  /** The photos in a stack (`stackedPathsOf`); without it Stacked rules see every photo as unstacked. */
  stackedPaths?: ReadonlySet<string>;
  /** The day "in the last" counts back from; today when absent. */
  today?: Date;
}

export const isRuleGroup = (node: LibraryRuleNode): node is LibraryRuleGroup => 'rules' in node;

export const isMetadataField = (field: RuleField): field is MetadataField =>
  (Object.values(MetadataField) as string[]).includes(field);

/** A local day as rules write it, `YYYY-MM-DD`. */
export const toDay = (date: Date) =>
  `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;

/** The first day "in the last `count` `unit`" includes, counted back from `today` (today is day one). */
const firstDayInLast = (count: number, unit: DateUnit, today: Date) => {
  const date = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  if (unit === 'days') date.setDate(date.getDate() - count + 1);
  else if (unit === 'weeks') date.setDate(date.getDate() - count * 7 + 1);
  else if (unit === 'months') date.setMonth(date.getMonth() - count);
  else date.setFullYear(date.getFullYear() - count);
  return toDay(date);
};

const lower = (text: string) => text.toLowerCase();

function matchesMetadataRule(image: ImageFile, rule: LibraryRule, field: MetadataField, context: RuleContext) {
  const { operator, values } = rule;
  const photoValues = getMetadataValues(image, field, context.imageRatings);
  const isOneOf = () => photoValues.some((value) => values.some((pick) => matchesPick(field, value, pick)));
  const known = photoValues.filter((value) => value !== UNKNOWN_VALUE);
  const number = parseFloat(known[0] ?? '');
  const [first = '', second = ''] = values;

  switch (operator) {
    case Is:
      return isOneOf();
    case IsNot:
      return !isOneOf();
    case IsEmpty:
      return known.length === 0;
    case AtLeast:
      return number >= parseFloat(first);
    case AtMost:
      // As the Quick Filter always did: a rating of at most N leaves out unrated photos.
      return number <= parseFloat(first) && (field !== MetadataField.Rating || number > 0);
    case InRange:
      return field === MetadataField.Date
        ? known.some((day) => day >= first && day <= second)
        : number >= parseFloat(first) && number <= parseFloat(second);
    case Before:
      return known.some((day) => day < first);
    case After:
      return known.some((day) => day > first);
    case InLast: {
      const unit = DATE_UNITS.find((name) => name === second);
      const count = parseInt(first, 10);
      if (!unit || !(count > 0)) return false;
      const from = firstDayInLast(count, unit, context.today ?? new Date());
      return known.some((day) => day >= from);
    }
    case Contains:
      if (field === MetadataField.Keyword) return values.some((keyword) => hasKeywordOrChild(image.tags, keyword));
      return known.some((value) => values.some((part) => part && lower(value).includes(lower(part))));
    case ContainsAll:
      return values.every((keyword) => hasKeywordOrChild(image.tags, keyword));
    case DoesNotContain:
      return !values.some((keyword) => hasKeywordOrChild(image.tags, keyword));
    default:
      return false;
  }
}

/** A text (a file name, a Custom label) against typed values, apart from case; an empty value matches nothing. */
function matchesText(text: string, operator: RuleOperator, values: string[]) {
  const name = lower(text);
  return values.some((value) => {
    const part = lower(value);
    if (!part) return false;
    if (operator === Is) return name === part;
    if (operator === StartsWith) return name.startsWith(part);
    if (operator === EndsWith) return name.endsWith(part);
    return operator === Contains && name.includes(part);
  });
}

/** Lower case with `/` separators, so a typed part of a folder path matches on every platform. */
const folderText = (path: string) => lower(path).replace(/\\/g, '/');

/**
 * Is: the folder or one inside it. Contains / does not contain: one typed text against the folder the photo lies in
 * (its path without the file name), apart from case; an empty text is in no folder.
 */
function matchesFolder(image: ImageFile, operator: RuleOperator, values: string[]) {
  if (operator === Is) return values.some((folder) => !!folder && isPathWithin(image.path, folder));
  const file = image.path.split('?vc=')[0];
  const folder = folderText(file.slice(0, Math.max(file.lastIndexOf('/'), file.lastIndexOf('\\'))));
  const contains = values.some((part) => !!part && folder.includes(folderText(part)));
  return operator === DoesNotContain ? !contains : contains;
}

/** AI tags are single words: a value matches a tag apart from case. */
function matchesAiTags(image: ImageFile, operator: RuleOperator, values: string[]) {
  const aiTags = (image.tags || []).filter(isAiTag);
  const has = (value: string) => aiTags.some((tag) => isSameKeyword(tag, value));
  if (operator === IsEmpty) return aiTags.length === 0;
  if (operator === ContainsAll) return values.every(has);
  if (operator === DoesNotContain) return !values.some(has);
  return operator === Contains && values.some(has);
}

export function matchesRule(image: ImageFile, rule: LibraryRule, context: RuleContext): boolean {
  const { field, operator, values } = rule;
  if (isMetadataField(field)) {
    // A photo still waiting for its EXIF matches no EXIF rule, as in the metadata bar.
    if (image.metadataPending && isExifField(field)) return false;
    return matchesMetadataRule(image, rule, field, context);
  }
  switch (field) {
    case RuleField.AiTag:
      return matchesAiTags(image, operator, values);
    case RuleField.FileName:
      return matchesText(getDisplayFilename(image.path).baseName, operator, values);
    case RuleField.LabelText: {
      const text = customLabelText(image.tags);
      return text !== null && matchesText(text, operator, values);
    }
    case RuleField.Edited:
      return values.includes(String(Boolean(image.is_edited)));
    case RuleField.Stacked:
      return values.includes(String(Boolean(context.stackedPaths?.has(image.path))));
    case RuleField.Folder:
      return matchesFolder(image, operator, values);
    case RuleField.Album: {
      const isInAlbum = values.some((albumId) => context.albumPaths?.get(albumId)?.has(image.path));
      return operator === IsNot ? !isInAlbum : isInAlbum;
    }
  }
}

export function matchesRuleGroup(image: ImageFile, group: LibraryRuleGroup, context: RuleContext): boolean {
  const matches = (node: LibraryRuleNode) =>
    isRuleGroup(node) ? matchesRuleGroup(image, node, context) : matchesRule(image, node, context);
  if (group.match === 'none') return !group.rules.some(matches);
  if (group.match === 'any') return group.rules.length === 0 || group.rules.some(matches);
  return group.rules.every(matches);
}

/** The Library filter as rules: a flat Match all, one row per Quick Filter control and metadata bar column in use. */
export function filterCriteriaToRules(criteria: FilterCriteria): LibraryRuleSet {
  const rules: LibraryRule[] = [];
  const add = (field: RuleField, operator: RuleOperator, values: string[]) => rules.push({ field, operator, values });

  if (criteria.rating === -1) add(RuleField.Rating, Is, ['0']);
  if (criteria.rating > 0) {
    const comparison = criteria.ratingComparison ?? 'atLeast';
    add(RuleField.Rating, comparison === 'exactly' ? Is : comparison, [String(criteria.rating)]);
  }
  if (criteria.fileTypes?.length) add(RuleField.FileType, Is, criteria.fileTypes);
  if (criteria.editedStatus === EditedStatus.EditedOnly) add(RuleField.Edited, Is, ['true']);
  if (criteria.editedStatus === EditedStatus.UneditedOnly) add(RuleField.Edited, Is, ['false']);
  if (criteria.stacked) add(RuleField.Stacked, Is, ['true']);
  // The Quick Filter names "no label" `none`; rules use the unknown value.
  if (criteria.colors?.length) {
    add(
      RuleField.Label,
      Is,
      criteria.colors.map((color) => (color === 'none' ? UNKNOWN_VALUE : color)),
    );
  }
  for (const [field, picks] of Object.entries(criteria.metadata ?? {}) as Array<[MetadataField, string[]]>) {
    if (picks?.length) add(field, Is, picks);
  }
  if (criteria.flags?.length) add(RuleField.Flag, Is, criteria.flags);
  return { version: LIBRARY_RULES_VERSION, match: 'all', rules };
}

/** A test of photos against rules, made once for many photos (`createSearchMatcher`'s pattern). */
export const createRuleMatcher = (group: LibraryRuleGroup, context: RuleContext) => (image: ImageFile) =>
  matchesRuleGroup(image, group, context);

export const RULE_MATCHES: RuleMatch[] = ['all', 'any', 'none'];

function sanitizeNode(value: unknown): LibraryRuleNode | null {
  if (!value || typeof value !== 'object') return null;
  const node = value as Record<string, unknown>;
  if (Array.isArray(node.rules)) {
    if (!RULE_MATCHES.includes(node.match as RuleMatch)) return null;
    const rules = node.rules.map(sanitizeNode).filter((rule): rule is LibraryRuleNode => rule !== null);
    return { match: node.match as RuleMatch, rules };
  }
  const field = node.field as RuleField;
  const operators = RULE_FIELD_OPERATORS[field];
  if (!operators?.includes(node.operator as RuleOperator)) return null;
  if (!Array.isArray(node.values) || !node.values.every((item) => typeof item === 'string')) return null;
  return { field, operator: node.operator as RuleOperator, values: node.values as string[] };
}

/**
 * A rule tree read from a file, or null when it is not one. Rows a newer build added (an unknown field or operator)
 * are dropped, so the rest still applies.
 */
export function sanitizeRuleSet(value: unknown): LibraryRuleSet | null {
  const group = sanitizeNode(value);
  if (!group || !isRuleGroup(group)) return null;
  const version = (value as { version?: unknown }).version;
  return { ...group, version: typeof version === 'number' ? version : LIBRARY_RULES_VERSION };
}
