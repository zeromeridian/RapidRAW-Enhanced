import { NamedPreset, presetIdentities } from './namedPresets';
import { clampUiState, currentUiState, rememberUiState, UI_STATE_CHOICES, UiStateRangeKey } from './uiState';

/**
 * Find Duplicates' options (Plan item 151, `DUPLICATE_FINDER_PLAN.md`): the scope, what to leave out, the keeper
 * rules and the "Likely duplicates" setup (owner decision 8), remembered for the next search, and the saved presets
 * that hold all of them but the scope.
 */

/** Every keeper rule (`KeeperRule` in Rust), in the order a first search lists them. */
export const KEEPER_RULES = [
  'edited',
  'notRejected',
  'raw',
  'lossless',
  'resolution',
  'rating',
  'colorLabel',
  'oldestFile',
  'cameraRawOverDng',
  'dngOverCameraRaw',
  'newestFile',
  'largerFile',
  'olderCapture',
  'newerCapture',
] as const;
export type KeeperRule = (typeof KEEPER_RULES)[number];

/** The rules switched on until the user changes them (owner decision 9). */
const DEFAULT_KEEPER_RULES: ReadonlySet<KeeperRule> = new Set([
  'edited',
  'notRejected',
  'raw',
  'lossless',
  'resolution',
  'rating',
  'colorLabel',
  'oldestFile',
]);

/** The likely mode's criteria (`Criterion` in `likely.rs`), in the order the dialog lists them. */
export const LIKELY_CRITERIA = [
  'baseName',
  'fileName',
  'originalName',
  'captureTime',
  'fileSize',
  'dimensions',
  'gps',
  'fileType',
  'make',
  'model',
  'serial',
  'lens',
  'focalLength',
  'aperture',
  'shutterSpeed',
  'iso',
] as const;
export type LikelyCriterion = (typeof LIKELY_CRITERIA)[number];

/** Criteria that can tell a copy from a different photo (`is_anchor` in `likely.rs`); a search needs one. */
export const ANCHOR_CRITERIA: ReadonlySet<LikelyCriterion> = new Set([
  'baseName',
  'fileName',
  'originalName',
  'captureTime',
  'fileSize',
  'dimensions',
  'gps',
]);

export const IMPORTANCES = ['required', 'strong', 'medium', 'weak'] as const;
export type Importance = (typeof IMPORTANCES)[number];

export interface LikelySetup {
  /** Also looks for likely duplicates among the photos no exact group holds. */
  isOn: boolean;
  /** The lowest confidence, in percent, that links two photos. */
  threshold: number;
  /** The criteria switched on, with their importance. */
  criteria: Partial<Record<LikelyCriterion, Importance>>;
  captureTimeSeconds: number;
  gpsMeters: number;
  fileSizePercent: number;
}

export type DuplicateScope = (typeof UI_STATE_CHOICES)['duplicateScope'][number];

export interface DuplicateOptions {
  scope: DuplicateScope;
  /** Leaves out copies inside one stack (owner decision 5; on by default). */
  skipSameStacks: boolean;
  /** Photos with one of these keywords are left out. */
  skipKeywords: string[];
  /** Every keeper rule, in the user's order. */
  keeperOrder: KeeperRule[];
  /** The rules switched off. */
  keeperOff: KeeperRule[];
  likely: LikelySetup;
  /** What the search marks, of `MARK_OPTIONS`. */
  marks: MarkOption[];
}

/**
 * What a search may mark (owner decision 10): a keyword on the photos not kept and on those kept, an album folder
 * with an album per group; a dry run marks nothing whatever else is ticked.
 */
export const MARK_OPTIONS = ['duplicateKeyword', 'keeperKeyword', 'albums', 'dryRun'] as const;
export type MarkOption = (typeof MARK_OPTIONS)[number];

/** The keywords while Settings → Tagging leaves them empty. */
export const DUPLICATE_MARK_KEYWORDS = { duplicateKeyword: 'Duplicate', keeperKeyword: 'Keeper' } as const;

/** What a preset holds: every option but the scope, which depends on what is shown when searching. */
export type DuplicateSetup = Omit<DuplicateOptions, 'scope'>;

export interface DuplicateFinderPreset extends NamedPreset, DuplicateSetup {}

/** As many skip keywords as `uiState` keeps. */
export const MAX_SKIP_KEYWORDS = 20;

/** The likely setup's numbers and the `uiState` range that bounds each. */
export const LIKELY_RANGES = {
  threshold: 'duplicateThreshold',
  captureTimeSeconds: 'duplicateTimeTolerance',
  gpsMeters: 'duplicateGpsTolerance',
  fileSizePercent: 'duplicateSizeTolerance',
} as const satisfies Record<string, UiStateRangeKey>;

const DEFAULT_TOLERANCES = { captureTimeSeconds: 0, gpsMeters: 5, fileSizePercent: 0 };

/** The owner's LrC plugin's presets: their thresholds and criteria. */
const LIKELY_PRESETS = {
  conservative: {
    threshold: 85,
    criteria: {
      baseName: 'required',
      captureTime: 'required',
      model: 'strong',
      dimensions: 'strong',
      fileSize: 'medium',
    },
  },
  balanced: {
    threshold: 60,
    criteria: { baseName: 'weak', captureTime: 'strong', model: 'strong', dimensions: 'medium', fileSize: 'weak' },
  },
  aggressive: {
    threshold: 40,
    criteria: {
      baseName: 'strong',
      captureTime: 'strong',
      model: 'medium',
      lens: 'medium',
      dimensions: 'medium',
      fileSize: 'weak',
      iso: 'weak',
      aperture: 'weak',
    },
  },
} as const satisfies Record<string, Pick<LikelySetup, 'threshold' | 'criteria'>>;
export type BuiltInDuplicatePreset = keyof typeof LIKELY_PRESETS;
const BUILT_IN_PRESET_PREFIX = 'duplicates-';

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null;
const isKeeperRule = (name: unknown): name is KeeperRule => (KEEPER_RULES as ReadonlyArray<unknown>).includes(name);
const isImportance = (name: unknown): name is Importance => (IMPORTANCES as ReadonlyArray<unknown>).includes(name);

const cleanNumber = (key: UiStateRangeKey, value: unknown, fallback: number) =>
  clampUiState(key, typeof value === 'number' && Number.isFinite(value) ? value : fallback);

const cleanLikely = (value: unknown): LikelySetup => {
  const likely = isRecord(value) ? value : {};
  const criteria = isRecord(likely.criteria) ? likely.criteria : LIKELY_PRESETS.balanced.criteria;
  const fallback: Record<keyof typeof LIKELY_RANGES, number> = {
    threshold: LIKELY_PRESETS.balanced.threshold,
    ...DEFAULT_TOLERANCES,
  };
  return {
    isOn: likely.isOn === true,
    criteria: Object.fromEntries(
      LIKELY_CRITERIA.flatMap((criterion) => {
        const importance = (criteria as Record<string, unknown>)[criterion];
        return isImportance(importance) ? [[criterion, importance]] : [];
      }),
    ),
    ...(Object.fromEntries(
      (Object.keys(LIKELY_RANGES) as Array<keyof typeof LIKELY_RANGES>).map((field) => [
        field,
        cleanNumber(LIKELY_RANGES[field], likely[field], fallback[field]),
      ]),
    ) as Record<keyof typeof LIKELY_RANGES, number>),
  };
};

/** Options in one canonical form, so two equal setups compare equal as text however they were made. */
const cleanSetup = (value: Record<string, unknown>): DuplicateSetup => {
  const order = Array.isArray(value.keeperOrder) ? value.keeperOrder.filter(isKeeperRule) : [];
  const keywords = Array.isArray(value.skipKeywords)
    ? value.skipKeywords.filter((keyword): keyword is string => typeof keyword === 'string')
    : [];
  return {
    skipSameStacks: value.skipSameStacks !== false,
    skipKeywords: [...new Set(keywords.map((keyword) => keyword.trim()).filter(Boolean))].slice(0, MAX_SKIP_KEYWORDS),
    // Rules added after the order was saved join at its end.
    keeperOrder: [...new Set([...order, ...KEEPER_RULES])],
    keeperOff: Array.isArray(value.keeperOff)
      ? KEEPER_RULES.filter((rule) => (value.keeperOff as unknown[]).includes(rule))
      : KEEPER_RULES.filter((rule) => !DEFAULT_KEEPER_RULES.has(rule)),
    likely: cleanLikely(value.likely),
    marks: Array.isArray(value.marks) ? MARK_OPTIONS.filter((mark) => (value.marks as unknown[]).includes(mark)) : [],
  };
};

/** Whether the likely setup can search: at least one anchor criterion switched on. */
export const hasLikelyAnchor = (likely: LikelySetup) =>
  Object.keys(likely.criteria).some((criterion) => ANCHOR_CRITERIA.has(criterion as LikelyCriterion));

/** The `uiState` form of the criteria: `criterion:importance`. */
const criteriaList = (criteria: LikelySetup['criteria']) =>
  Object.entries(criteria).map(([criterion, importance]) => `${criterion}:${importance}`);

const criteriaFromList = (list: string[] | undefined) =>
  list && Object.fromEntries(list.map((entry) => entry.split(':')).filter((parts) => parts.length === 2));

/** The options Find Duplicates opens with: the last ones used, else the defaults. */
export const readDuplicateOptions = (): DuplicateOptions => ({
  scope: currentUiState('duplicateScope') ?? 'library',
  ...cleanSetup({
    skipSameStacks: currentUiState('duplicateSameStacks') !== 'include',
    skipKeywords: currentUiState('duplicateSkipKeywords'),
    keeperOrder: currentUiState('duplicateKeeperOrder'),
    keeperOff: currentUiState('duplicateKeeperOff'),
    marks: currentUiState('duplicateMarks'),
    likely: {
      isOn: currentUiState('duplicateLikely') === 'on',
      criteria: criteriaFromList(currentUiState('duplicateLikelyCriteria')),
      ...Object.fromEntries(
        (Object.keys(LIKELY_RANGES) as Array<keyof typeof LIKELY_RANGES>).map((field) => [
          field,
          currentUiState(LIKELY_RANGES[field]),
        ]),
      ),
    },
  }),
});

export const rememberDuplicateOptions = (options: DuplicateOptions) =>
  rememberUiState({
    duplicateScope: options.scope,
    duplicateSameStacks: options.skipSameStacks ? 'skip' : 'include',
    duplicateSkipKeywords: options.skipKeywords,
    duplicateKeeperOrder: options.keeperOrder,
    duplicateKeeperOff: options.keeperOff,
    duplicateMarks: options.marks,
    duplicateLikely: options.likely.isOn ? 'on' : 'off',
    duplicateLikelyCriteria: criteriaList(options.likely.criteria),
    duplicateThreshold: options.likely.threshold,
    duplicateTimeTolerance: options.likely.captureTimeSeconds,
    duplicateGpsTolerance: options.likely.gpsMeters,
    duplicateSizeTolerance: options.likely.fileSizePercent,
  });

/** The options' setup without the scope, as a preset holds it. */
export const duplicateSetup = ({ scope: _scope, ...setup }: DuplicateOptions): DuplicateSetup =>
  cleanSetup({ ...setup });

export const createDuplicatePreset = (name: string, setup: DuplicateSetup): DuplicateFinderPreset => ({
  id: crypto.randomUUID(),
  name: name.trim(),
  ...cleanSetup({ ...setup }),
});

/** Overwrites a preset with the current setup, keeping its id and name. */
export const updateDuplicatePreset = (preset: DuplicateFinderPreset, setup: DuplicateSetup): DuplicateFinderPreset => ({
  ...preset,
  ...cleanSetup({ ...setup }),
});

const setupKey = (setup: DuplicateSetup) => JSON.stringify(cleanSetup({ ...setup }));

export const isDuplicatePresetDirty = (preset: DuplicateFinderPreset, setup: DuplicateSetup) =>
  setupKey(preset) !== setupKey(setup);

const isBuiltInId = (id: string) => id.startsWith(BUILT_IN_PRESET_PREFIX);

export const isBuiltInDuplicatePreset = (preset: NamedPreset) => isBuiltInId(preset.id);

/**
 * The read-only presets: the plugin's three, each the default options with likely duplicates on and its criteria
 * (Claude 2026-12-25, from decision 8).
 */
const builtInDuplicatePresets = (names: Record<BuiltInDuplicatePreset, string>): DuplicateFinderPreset[] =>
  (Object.keys(LIKELY_PRESETS) as BuiltInDuplicatePreset[]).map((key) => ({
    id: `${BUILT_IN_PRESET_PREFIX}${key}`,
    name: names[key],
    ...cleanSetup({ likely: { isOn: true, ...DEFAULT_TOLERANCES, ...LIKELY_PRESETS[key] } }),
  }));

/**
 * Presets from untrusted data (settings or a file): each setup cleaned; those without a name dropped; ids and names
 * made unique against `existing` and the built-in ones.
 */
export const sanitizeDuplicatePresets = (
  values: unknown,
  existing: DuplicateFinderPreset[] = [],
): DuplicateFinderPreset[] => {
  const identity = presetIdentities(existing);
  const presets: DuplicateFinderPreset[] = [];
  for (const candidate of Array.isArray(values) ? values : []) {
    if (!isRecord(candidate) || typeof candidate.name !== 'string' || !candidate.name.trim()) continue;
    // A built-in preset's id in a file gets a new one, so the copy can be edited.
    const id = typeof candidate.id === 'string' && !isBuiltInId(candidate.id) ? candidate.id : null;
    presets.push({ ...identity(id, candidate.name), ...cleanSetup(candidate) });
  }
  return presets;
};

/** The built-in presets, then the user's from the app settings. */
export const duplicatePresetsFromSettings = (
  value: unknown,
  names: Record<BuiltInDuplicatePreset, string>,
): DuplicateFinderPreset[] => {
  const builtIn = builtInDuplicatePresets(names);
  return [...builtIn, ...sanitizeDuplicatePresets(value, builtIn)];
};
