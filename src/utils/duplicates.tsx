import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import i18n from 'i18next';
import { ImageFile, Invokes } from '../components/ui/AppProperties';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { toast as notify } from 'react-toastify';
import { useShallow } from 'zustand/react/shallow';
import { showActionToast } from '../components/ui/ActionToast';
import { saveFlags, setFlagInLibrary, setTagInLibrary } from '../hooks/useLibraryActions';
import { computeSortedLibrary } from '../hooks/useSortedLibrary';
import { refreshAlbumTree } from './albums';
import {
  DUPLICATE_MARK_KEYWORDS,
  DuplicateOptions,
  DuplicateScope,
  hasLikelyAnchor,
  KeeperRule,
  readDuplicateOptions,
  rememberDuplicateOptions,
} from './duplicateOptions';
import { type DuplicateDecision, duplicateDecision, type DuplicateRole, pathsWithRole } from './duplicateRoles';
import { getImageFlag, ImageFlag } from './imageFlags';
import { DUPLICATES_VIEW, type LibrarySection } from './libraryViews';
import { showProgressToast } from './progressToast';

/** The duplicate finder (Plan item 151, `duplicate_finder.rs`): its search and its result (options: `duplicateOptions.ts`). */

export type DuplicateReason = 'sameData' | 'sameShot' | 'likely';

export interface DuplicateGroup {
  reason: DuplicateReason;
  /** A likely group's confidence in percent (its weakest pair's); absent for exact groups. */
  confidence?: number;
  /** The suggested keeper first, then the others by path. */
  paths: string[];
  /** The suggested keeper; null once it was deleted. */
  keeper: string | null;
  /** The rule that chose the keeper; null when no rule told the photos apart. */
  keeperRule: KeeperRule | null;
  /** The photos the user chose to keep; absent when none (`duplicateRoles.ts`). */
  kept?: string[];
}

type KeywordMarks = Array<{ tag: string; paths: string[] }>;

/** What the finder marked, or cleared (`Marks` in `marks.rs`). */
export interface DuplicateMarks {
  rejected: string[];
  /** Each keyword as stored, with the photos the finder gave it. */
  keywords: KeywordMarks;
  /** The ids of the album folders the finder made. */
  albumFolders: string[];
}

interface FindDuplicatesOutcome {
  /** Null when the search was cancelled. */
  groups: DuplicateGroup[] | null;
  isIndexScanning: boolean;
  unreadable: number;
  marked: DuplicateMarks | null;
  markError: string | null;
}

interface DuplicateProgress {
  stage: 'reading' | 'confirming';
  done: number;
  total: number;
}

const PROGRESS_EVENT = 'duplicate-finder-progress';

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
  const { isOn, criteria, ...likely } = options.likely;
  return {
    pool: scopePaths(options.scope),
    sameStacks: options.skipSameStacks ? stacks.map((stack) => filePaths(stack.paths)) : [],
    skipKeywords: options.skipKeywords,
    keeperRules: options.keeperOrder.filter((rule) => !options.keeperOff.includes(rule)),
    likely:
      isOn && hasLikelyAnchor(options.likely)
        ? {
            ...likely,
            criteria: Object.entries(criteria).map(([criterion, importance]) => ({ criterion, importance })),
          }
        : null,
    marks: markRequest(options),
  };
};

/**
 * What the search marks (owner decision 10): the keywords named in Settings → Tagging (or the defaults) and an
 * album folder named after now; null on a dry run or when nothing is ticked.
 */
const markRequest = ({ marks }: DuplicateOptions) => {
  if (marks.includes('dryRun')) return null;
  const settings = useSettingsStore.getState().appSettings;
  const keyword = (mark: keyof typeof DUPLICATE_MARK_KEYWORDS) =>
    marks.includes(mark) ? settings?.[mark]?.trim() || DUPLICATE_MARK_KEYWORDS[mark] : null;
  const date = new Date().toLocaleString(i18n.language, { dateStyle: 'medium', timeStyle: 'short' });
  const request = {
    duplicateKeyword: keyword('duplicateKeyword'),
    keeperKeyword: keyword('keeperKeyword'),
    albumFolder: marks.includes('albums') ? i18n.t('library.duplicates.marks.albumFolder', { date }) : null,
  };
  return Object.values(request).some(Boolean) ? request : null;
};

/** Shows marks the finder added (`isAdded`) or cleared in the loaded photos and the album tree. */
const showMarks = async ({ rejected, keywords, albumFolders }: DuplicateMarks, isAdded: boolean) => {
  if (!isAdded) setFlagInLibrary(ImageFlag.Unflagged, rejected);
  keywords.forEach(({ tag, paths }) => setTagInLibrary(tag, paths, isAdded));
  if (albumFolders.length > 0) await refreshAlbumTree();
};

/** A group's identity while the photos of its result stay where they are. */
const groupId = (group: DuplicateGroup) => group.paths[0];

// The rejected photos of an image list, read once per list: every cell of the Duplicates view asks for them.
const rejectedByList = new WeakMap<ImageFile[], ReadonlySet<string>>();
const rejectedPathsOf = (imageList: ImageFile[]): ReadonlySet<string> => {
  const known = rejectedByList.get(imageList);
  if (known) return known;
  const rejected = new Set(
    imageList.filter((image) => getImageFlag(image.tags) === ImageFlag.Rejected).map((image) => image.path),
  );
  rejectedByList.set(imageList, rejected);
  return rejected;
};

/** Whether `path` of `group` shows Keep or Cull, and whether the user chose it. */
export const useDuplicateDecision = (group: DuplicateGroup, path: string): DuplicateDecision =>
  useLibraryStore(useShallow((state) => duplicateDecision(group, path, rejectedPathsOf(state.imageList))));

/**
 * Gives photos of the shown duplicate groups new roles: Cull rejects, Keep takes the reject back and is remembered.
 * The finder's keywords follow when Find Duplicates has them switched on. Resolves to a function that restores what
 * was there before, or null when the flags could not be saved.
 */
const decideDuplicates = async (roles: Map<string, DuplicateRole>): Promise<(() => Promise<void>) | null> => {
  const { imageList, duplicateGroups } = useLibraryStore.getState();
  const groupsBefore = (duplicateGroups ?? []).filter((group) => group.paths.some((path) => roles.has(path)));
  const flagOf = new Map(imageList.map((image) => [image.path, getImageFlag(image.tags)]));
  const isRejected = (path: string) => flagOf.get(path) === ImageFlag.Rejected;
  const decided = [...roles.keys()].filter((path) => flagOf.has(path));
  const rejected = decided.filter((path) => roles.get(path) === 'cull' && !isRejected(path));
  const unrejected = decided.filter((path) => roles.get(path) === 'keep' && isRejected(path));

  /** Saves the flags, then `groups` with their kept photos and the finder's marks. */
  const save = async (
    flags: Array<[ImageFlag, string[]]>,
    groups: DuplicateGroup[],
    marks: { rejected: string[]; unrejected: string[] },
  ) => {
    if (!(await saveFlags(...flags))) return false;
    const changed = new Map(groups.map((group) => [groupId(group), group]));
    useLibraryStore.getState().setLibrary((state) => ({
      duplicateGroups: state.duplicateGroups?.map((group) => changed.get(groupId(group)) ?? group) ?? null,
    }));
    const nowRejected = rejectedPathsOf(useLibraryStore.getState().imageList);
    try {
      const { added, removed } = await invoke<{ added: KeywordMarks; removed: KeywordMarks }>(
        Invokes.DecideDuplicates,
        {
          decisions: {
            keep: groups.flatMap((group) => pathsWithRole(group, 'keep', nowRejected)),
            cull: groups.flatMap((group) => pathsWithRole(group, 'cull', nowRejected)),
            kept: groups.flatMap((group) => group.kept ?? []),
            ...marks,
            keywords: markRequest(readDuplicateOptions()),
          },
        },
      );
      removed.forEach(({ tag, paths }) => setTagInLibrary(tag, paths, false));
      added.forEach(({ tag, paths }) => setTagInLibrary(tag, paths, true));
    } catch (error) {
      notify.error(i18n.t('library.duplicates.decideFailed', { error: String(error) }));
    }
    return true;
  };

  const groupsAfter = groupsBefore.map((group) => ({
    ...group,
    kept: group.paths.filter((path) => (roles.get(path) ?? (group.kept?.includes(path) ? 'keep' : null)) === 'keep'),
  }));
  const isSaved = await save(
    [
      [ImageFlag.Rejected, rejected],
      [ImageFlag.Unflagged, unrejected],
    ],
    groupsAfter,
    { rejected, unrejected },
  );
  if (!isSaved) return null;

  const flagsBefore = new Map<ImageFlag, string[]>();
  [...rejected, ...unrejected].forEach((path) => {
    const flag = flagOf.get(path)!;
    flagsBefore.set(flag, [...(flagsBefore.get(flag) ?? []), path]);
  });
  return async () => {
    await save([...flagsBefore], groupsBefore, { rejected: [], unrejected: rejected });
  };
};

/** Keep or Cull on one photo of the Duplicates view. */
export const decideDuplicate = (path: string, role: DuplicateRole) => void decideDuplicates(new Map([[path, role]]));

/**
 * Reject the others (Plan item 151, owner decision 4): culls every photo of `groups` the grid shows that is suggested
 * for it, so the suggested keeper and the photos the user keeps stay; nothing is deleted. An Undo toast restores the
 * flags they had.
 */
export const rejectDuplicateOthers = async (groups: DuplicateGroup[]) => {
  const libraryState = useLibraryStore.getState();
  const shown = new Set(computeSortedLibrary(libraryState, useSettingsStore.getState()).map((image) => image.path));
  const rejected = rejectedPathsOf(libraryState.imageList);
  const others = groups.flatMap((group) =>
    pathsWithRole(group, 'cull', rejected).filter((path) => shown.has(path) && !rejected.has(path)),
  );
  if (others.length === 0) {
    notify.info(i18n.t('library.duplicates.nothingToReject'));
    return;
  }
  const undo = await decideDuplicates(new Map(others.map((path) => [path, 'cull'])));
  if (!undo) return;
  showActionToast(
    i18n.t('library.duplicates.rejected', { count: others.length }),
    i18n.t('pairs.undo'),
    () => void undo(),
  );
};

/** Library → Reject Suggested Duplicates: Reject the others for every group the Duplicates view shows. */
export const rejectAllDuplicateOthers = () => {
  const { currentFolderPath, duplicateGroups } = useLibraryStore.getState();
  if (currentFolderPath === DUPLICATES_VIEW && duplicateGroups) void rejectDuplicateOthers(duplicateGroups);
};

/** The finder's marks still to clear. */
export const getDuplicateMarks = () => invoke<DuplicateMarks>(Invokes.GetDuplicateMarks);

/** How many photos and album folders `marks` hold, for a message. */
export const countDuplicateMarks = ({ rejected, keywords, albumFolders }: DuplicateMarks) => ({
  rejected: rejected.length,
  keywords: keywords.reduce((count, { paths }) => count + paths.length, 0),
  albums: albumFolders.length,
});

/** Whether the finder has marks to clear. */
export const hasDuplicateMarks = (marks: DuplicateMarks | null) =>
  !!marks && Object.values(countDuplicateMarks(marks)).some((count) => count > 0);

/**
 * Clears the finder's marks: its keywords where the photos still hold them, its rejects where the photos are still
 * rejected, and its album folders; the user's own keywords and rejects stay.
 */
export const clearDuplicateMarks = async () => {
  try {
    const cleared = await invoke<DuplicateMarks>(Invokes.ClearDuplicateMarks);
    await showMarks(cleared, false);
    notify.success(i18n.t('library.duplicates.marks.cleared', countDuplicateMarks(cleared)));
  } catch (error) {
    notify.error(i18n.t('library.duplicates.marks.clearFailed', { error: String(error) }));
  }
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
    if (outcome.marked) await showMarks(outcome.marked, true);
    if (outcome.markError) notify.error(i18n.t('library.duplicates.marks.failed', { error: outcome.markError }));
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
