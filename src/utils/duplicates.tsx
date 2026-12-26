import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import i18n from 'i18next';
import { ImageFile, Invokes } from '../components/ui/AppProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import type { LibrarySection } from './libraryViews';
import { showProgressToast } from './progressToast';
import { currentUiState, rememberUiState, UI_STATE_CHOICES } from './uiState';

/** The duplicate finder (Plan item 151, `duplicate_finder.rs`): its options, its search and its result. */

export type DuplicateReason = 'sameData' | 'sameShot';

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

export interface DuplicateGroup {
  reason: DuplicateReason;
  /** The suggested keeper first, then the others by path. */
  paths: string[];
  /** The suggested keeper; null once it was deleted. */
  keeper: string | null;
  /** The rule that chose the keeper; null when no rule told the photos apart. */
  keeperRule: KeeperRule | null;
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
}

interface FindDuplicatesOutcome {
  /** Null when the search was cancelled. */
  groups: DuplicateGroup[] | null;
  isIndexScanning: boolean;
  unreadable: number;
}

interface DuplicateProgress {
  stage: 'reading' | 'confirming';
  done: number;
  total: number;
}

const PROGRESS_EVENT = 'duplicate-finder-progress';

const isKeeperRule = (name: string): name is KeeperRule => (KEEPER_RULES as ReadonlyArray<string>).includes(name);

/** The options Find Duplicates opens with: the last ones used, else the defaults. */
export const readDuplicateOptions = (): DuplicateOptions => {
  const savedOrder = (currentUiState('duplicateKeeperOrder') ?? []).filter(isKeeperRule);
  // Rules added after the order was saved join at its end.
  const keeperOrder = [...new Set([...savedOrder, ...KEEPER_RULES])];
  const savedOff = currentUiState('duplicateKeeperOff');
  return {
    scope: currentUiState('duplicateScope') ?? 'library',
    skipSameStacks: currentUiState('duplicateSameStacks') !== 'include',
    skipKeywords: currentUiState('duplicateSkipKeywords') ?? [],
    keeperOrder,
    keeperOff: savedOff
      ? savedOff.filter(isKeeperRule)
      : KEEPER_RULES.filter((rule) => !DEFAULT_KEEPER_RULES.has(rule)),
  };
};

export const rememberDuplicateOptions = (options: DuplicateOptions) =>
  rememberUiState({
    duplicateScope: options.scope,
    duplicateSameStacks: options.skipSameStacks ? 'skip' : 'include',
    duplicateSkipKeywords: options.skipKeywords,
    duplicateKeeperOrder: options.keeperOrder,
    duplicateKeeperOff: options.keeperOff,
  });

/** A photo's file: a virtual copy shares its master's. */
const filePath = (path: string) => path.split('?vc=')[0];
const filePaths = (paths: string[]) => [...new Set(paths.map(filePath))];

/**
 * The photos a scope compares with each other (owner 2026-12-25, revising decisions 2 and 11): all Library photos
 * (null), the photos of the folder or album shown (its subfolders' too with Show Subfolders), or the selection.
 */
const scopePaths = (scope: DuplicateScope): string[] | null => {
  const { imageList, multiSelectedPaths } = useLibraryStore.getState();
  if (scope === 'library') return null;
  return filePaths(scope === 'source' ? imageList.map((image) => image.path) : multiSelectedPaths);
};

/** Which scopes can search now: the current source and the selection need two photos (files) to compare. */
export const availableDuplicateScopes = (): Record<DuplicateScope, boolean> => ({
  library: true,
  source: (scopePaths('source')?.length ?? 0) > 1,
  selection: (scopePaths('selection')?.length ?? 0) > 1,
});

const buildRequest = (options: DuplicateOptions) => {
  const stacks = useSettingsStore.getState().appSettings?.imageStacks ?? [];
  return {
    pool: scopePaths(options.scope),
    sameStacks: options.skipSameStacks ? stacks.map((stack) => filePaths(stack.paths)) : [],
    skipKeywords: options.skipKeywords,
    keeperRules: options.keeperOrder.filter((rule) => !options.keeperOff.includes(rule)),
  };
};

const progressText = ({ stage, done, total }: DuplicateProgress) =>
  i18n.t(`library.duplicates.progress.${stage}`, { done, total });

const progressContent = (progress: DuplicateProgress) => (
  <div className="flex items-center justify-between gap-3">
    <span>{progressText(progress)}</span>
    <button
      className="shrink-0 rounded-md border border-border-color px-3 py-1 text-text-primary transition-colors hover:bg-surface"
      onClick={() => void invoke(Invokes.CancelFindDuplicates)}
      type="button"
    >
      {i18n.t('library.duplicates.cancel')}
    </button>
  </div>
);

/** What a finished search found, with what it may have missed. */
const outcomeMessage = (groups: DuplicateGroup[], { isIndexScanning, unreadable }: FindDuplicatesOutcome) => {
  const photos = groups.reduce((count, group) => count + group.paths.length, 0);
  const found =
    groups.length > 0
      ? i18n.t('library.duplicates.found', { count: groups.length, photos })
      : i18n.t('library.duplicates.noneFound');
  const notes = [
    isIndexScanning ? i18n.t('library.duplicates.indexScanning') : null,
    unreadable > 0 ? i18n.t('library.duplicates.unreadable', { count: unreadable }) : null,
  ];
  return [found, ...notes].filter(Boolean).join(' ');
};

/**
 * Searches for duplicates with `options` (remembered for the next search), showing its progress with a Cancel
 * button, then opens the Duplicates view. A cancelled search keeps the last result.
 */
export const findDuplicates = async (options: DuplicateOptions) => {
  rememberDuplicateOptions(options);
  const start: DuplicateProgress = { stage: 'reading', done: 0, total: 0 };
  const toast = showProgressToast(progressContent(start));
  const unlisten = await listen<DuplicateProgress>(PROGRESS_EVENT, ({ payload }) =>
    toast.update(progressContent(payload), payload.done, payload.total),
  );
  try {
    const outcome = await invoke<FindDuplicatesOutcome>(Invokes.FindDuplicates, { request: buildRequest(options) });
    const { groups } = outcome;
    if (!groups) {
      toast.done(i18n.t('library.duplicates.cancelled'), 'info');
      return;
    }
    useLibraryStore.getState().setLibrary({ duplicateGroups: groups });
    toast.done(outcomeMessage(groups, outcome), groups.length > 0 ? 'success' : 'info');
    useUIStore.getState().duplicatesSelectHandler?.();
  } catch (error) {
    toast.fail(i18n.t('library.duplicates.failed', { error: String(error) }));
  } finally {
    unlisten();
  }
};

/** Reads the last search's groups into the store; resolves to their photos, none before the first search. */
export const refreshDuplicateResult = async (): Promise<string[]> => {
  const duplicateGroups = await invoke<DuplicateGroup[] | null>(Invokes.GetDuplicateResult);
  useLibraryStore.getState().setLibrary({ duplicateGroups });
  return duplicateGroups?.flatMap((group) => group.paths) ?? [];
};

/**
 * Orders the Duplicates view's photos by group, the keeper first in each; a group keeps the photos the filters and
 * search let through and is left out when none are.
 */
export const orderByDuplicateGroups = (images: ImageFile[], groups: DuplicateGroup[]) => {
  const byPath = new Map(images.map((image) => [image.path, image]));
  const displayList: ImageFile[] = [];
  const sections: LibrarySection[] = [];
  groups.forEach((group) => {
    const shown = group.paths.flatMap((path) => byPath.get(path) ?? []);
    if (shown.length === 0) return;
    displayList.push(...shown);
    sections.push({ kind: 'duplicate', id: group.paths[0], count: shown.length, group });
  });
  return { displayList, sections };
};
