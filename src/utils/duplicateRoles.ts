import type { DuplicateGroup } from './duplicates';

/**
 * Keep and Cull in the Duplicates view (Plan item 175). A rejected photo is culled, one in its group's `kept` is
 * kept; every other photo shows what the search suggests until the user chooses.
 */

export type DuplicateRole = 'keep' | 'cull';

export interface DuplicateDecision {
  role: DuplicateRole;
  /** False while the role is only suggested. */
  isChosen: boolean;
}

type GroupChoices = Pick<DuplicateGroup, 'paths' | 'keeper' | 'kept'>;

/**
 * The role of `path` in `group`. The suggestion is to keep the group's keeper and cull the rest; with the keeper
 * culled or deleted and nothing kept in its place, all that is left is to keep, so no group is suggested away.
 */
export const duplicateDecision = (
  group: GroupChoices,
  path: string,
  rejected: ReadonlySet<string>,
): DuplicateDecision => {
  if (rejected.has(path)) return { role: 'cull', isChosen: true };
  if (group.kept?.includes(path)) return { role: 'keep', isChosen: true };
  const isKept = (kept: string) => group.paths.includes(kept) && !rejected.has(kept);
  const hasKeeper = [group.keeper, ...(group.kept ?? [])].some((kept) => kept !== null && isKept(kept));
  return { role: path === group.keeper || !hasKeeper ? 'keep' : 'cull', isChosen: false };
};

/** The photos of `group` with `role`, chosen or suggested. */
export const pathsWithRole = (group: GroupChoices, role: DuplicateRole, rejected: ReadonlySet<string>) =>
  group.paths.filter((path) => duplicateDecision(group, path, rejected).role === role);
