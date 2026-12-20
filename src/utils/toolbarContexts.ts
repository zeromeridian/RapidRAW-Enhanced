import type { CompareView } from '../components/ui/AppProperties';
import { LibraryDisplayMode, Panel } from '../components/ui/AppProperties';
import type { ColorLabelSlot } from './colorLabels';

/**
 * The context-aware bottom toolbar (Plan item 158, `CONTEXT_TOOLBAR_PLAN.md`): with the setting on, each
 * view and tool keeps its own toolbar layout. The context follows the view and the open tool, never the
 * selection, so the bar never rearranges while photos are rated and flagged. Off, one layout serves every
 * view, as before.
 */

export const PRODUCTIVITY_TOOLBAR_IDS = [
  'applyPreset',
  'autoAdjust',
  'autoStraighten',
  'convertNegative',
  'stitchPanorama',
  'mergeHdr',
  'frameImage',
  'cullImage',
] as const;
export const COPY_TOOLBAR_IDS = ['physicalCopy', 'virtualCopy'] as const;
export const STACK_TOOLBAR_IDS = [
  'stackSelected',
  'toggleStack',
  'setStackCover',
  'unstack',
  'autoStack',
  'stackByName',
] as const;
const FLAG_IDS = ['flagRejected', 'flagSelected', 'flagDeferred', 'flagUnflagged'] as const;
const PAIR_KEEP_IDS = ['keepRawOnly', 'keepRenderedOnly'] as const;
export const FLAG_TOOLBAR_IDS = [...FLAG_IDS, ...PAIR_KEEP_IDS, 'deleteRejected'] as const;
export const COLOR_TOOLBAR_IDS = [
  'colorRed',
  'colorYellow',
  'colorGreen',
  'colorBlue',
  'colorPurple',
  'colorNone',
] as const;
/** The toolbar button of each colour label slot. */
export const COLOR_TOOLBAR_ID_OF_SLOT: Record<ColorLabelSlot, (typeof COLOR_TOOLBAR_IDS)[number]> = {
  red: 'colorRed',
  yellow: 'colorYellow',
  green: 'colorGreen',
  blue: 'colorBlue',
  purple: 'colorPurple',
};
export const SETTINGS_TOOLBAR_IDS = ['copySettings', 'pasteSettings', 'copyPasteSettings'] as const;
export const FILTER_TOOLBAR_IDS = ['quickFilter', 'selectBy'] as const;
const SIDE_PANEL_TOOLBAR_IDS = ['library', 'develop', 'lutStudio', 'metadata', 'tagging', 'export'] as const;

/** Items the title bar shows when there is one: they keep one setting there, whatever the context. */
export const TITLE_BAR_TOOLBAR_IDS: readonly string[] = [...FILTER_TOOLBAR_IDS, ...SIDE_PANEL_TOOLBAR_IDS];

/** Items shown only once ticked, also in settings saved before they existed (Plan item 157). */
const OPT_IN_TOOLBAR_IDS: readonly string[] = PAIR_KEEP_IDS;

/** Whether `id` shows in the one shared layout (`bottomToolbarVisibility`): shown unless unticked. */
export const isSharedToolbarItemShown = (visibility: Record<string, boolean> | undefined, id: string): boolean =>
  visibility?.[id] ?? !OPT_IN_TOOLBAR_IDS.includes(id);

export const TOOLBAR_CONTEXTS = [
  'libraryGrid',
  'libraryCull',
  'develop',
  'developCrop',
  'developMasks',
  'developCompare',
] as const;
export type ToolbarContext = (typeof TOOLBAR_CONTEXTS)[number];
export type ToolbarProfiles = Partial<Record<ToolbarContext, Record<string, boolean>>>;

export interface ToolbarContextInput {
  isLibraryView: boolean;
  libraryDisplayMode: LibraryDisplayMode;
  activeRightPanel: Panel | null;
  compareView: CompareView;
}

/** The context of the bar: the first rule that matches, Compare before the open Develop tool. */
export function getToolbarContext({
  isLibraryView,
  libraryDisplayMode,
  activeRightPanel,
  compareView,
}: ToolbarContextInput): ToolbarContext {
  if (isLibraryView) return libraryDisplayMode === LibraryDisplayMode.Cull ? 'libraryCull' : 'libraryGrid';
  if (compareView !== 'off') return 'developCompare';
  if (activeRightPanel === Panel.Crop) return 'developCrop';
  if (activeRightPanel === Panel.Masks || activeRightPanel === Panel.Ai) return 'developMasks';
  return 'develop';
}

const layout = (...rows: Array<[readonly string[], boolean]>): Record<string, boolean> =>
  Object.fromEntries(rows.flatMap(([ids, isOn]) => ids.map((id) => [id, isOn])));

/**
 * The items each context offers, each with whether it is on by default (the plan's table, owner
 * 2026-12-19). An item missing from a context is not offered there and is left out of its Customize list.
 */
export const CONTEXT_LAYOUTS: Record<ToolbarContext, Record<string, boolean>> = {
  libraryGrid: layout(
    [['rating', 'deleteRejected', 'applyPreset', 'autoAdjust', 'cullImage', 'imageCount', 'thumbnailSize'], true],
    [COLOR_TOOLBAR_IDS, true],
    [FLAG_IDS, true],
    [PAIR_KEEP_IDS, true],
    [SETTINGS_TOOLBAR_IDS, true],
    [STACK_TOOLBAR_IDS, true],
    [FILTER_TOOLBAR_IDS, true],
    [SIDE_PANEL_TOOLBAR_IDS, true],
    [['autoStraighten', 'convertNegative', 'stitchPanorama', 'mergeHdr', 'frameImage', ...COPY_TOOLBAR_IDS], false],
  ),
  libraryCull: layout(
    [['rating', 'deleteRejected', 'imageCount'], true],
    [COLOR_TOOLBAR_IDS, true],
    [FLAG_IDS, true],
    [PAIR_KEEP_IDS, true],
    [FILTER_TOOLBAR_IDS, true],
    [SIDE_PANEL_TOOLBAR_IDS, true],
    [[...SETTINGS_TOOLBAR_IDS, 'cullImage'], false],
  ),
  develop: layout(
    [['rating', 'resetSettings', 'applyPreset', 'autoAdjust', 'virtualCopy', 'imageCount', 'zoom', 'filmstrip'], true],
    [COLOR_TOOLBAR_IDS, true],
    [FLAG_IDS, true],
    [SETTINGS_TOOLBAR_IDS, true],
    [
      [
        ...PAIR_KEEP_IDS,
        'deleteRejected',
        'autoStraighten',
        'convertNegative',
        'stitchPanorama',
        'mergeHdr',
        'frameImage',
        'cullImage',
        'physicalCopy',
        ...STACK_TOOLBAR_IDS,
        ...FILTER_TOOLBAR_IDS,
      ],
      false,
    ],
  ),
  developCrop: layout(
    [['rating', 'autoStraighten', 'zoom', 'filmstrip'], true],
    [[...COLOR_TOOLBAR_IDS, ...FLAG_IDS, ...SETTINGS_TOOLBAR_IDS, 'resetSettings', 'imageCount'], false],
  ),
  developMasks: layout(
    [['rating', 'zoom', 'filmstrip'], true],
    [[...COLOR_TOOLBAR_IDS, ...FLAG_IDS, ...SETTINGS_TOOLBAR_IDS, 'resetSettings', 'imageCount'], false],
  ),
  developCompare: layout(
    [['rating', 'imageCount', 'zoom', 'filmstrip'], true],
    [COLOR_TOOLBAR_IDS, true],
    [FLAG_IDS, true],
    [[...PAIR_KEEP_IDS, ...SETTINGS_TOOLBAR_IDS, 'resetSettings', 'applyPreset', 'autoAdjust', 'virtualCopy'], false],
  ),
};

/**
 * Library Grid and Develop start from the shared layout, so turning the setting on leaves both bars as they
 * were (plan section 6); the other contexts start from their defaults.
 */
const CONTEXTS_FROM_SHARED_LAYOUT: readonly ToolbarContext[] = ['libraryGrid', 'develop'];

/**
 * Items new to the toolbar whose context defaults apply also where the shared layout is inherited, unless
 * the shared layout already holds a choice for them: the pair keep buttons and Stack by Name.
 */
const CONTEXT_DEFAULT_IDS: readonly string[] = [...PAIR_KEEP_IDS, 'stackByName'];

export interface ToolbarLayoutSettings {
  bottomToolbarVisibility?: Record<string, boolean>;
  bottomToolbarProfiles?: ToolbarProfiles;
}

/** Whether `id` is ticked in `context`: offered there, then its own choice, the shared one or the default. */
export function isContextToolbarItemShown(
  { bottomToolbarVisibility, bottomToolbarProfiles }: ToolbarLayoutSettings,
  context: ToolbarContext,
  id: string,
): boolean {
  const defaults = CONTEXT_LAYOUTS[context];
  if (!(id in defaults)) return false;
  const ticked = bottomToolbarProfiles?.[context]?.[id];
  if (ticked !== undefined) return ticked;
  if (CONTEXTS_FROM_SHARED_LAYOUT.includes(context)) {
    const shared = bottomToolbarVisibility?.[id];
    if (shared !== undefined) return shared;
    if (!CONTEXT_DEFAULT_IDS.includes(id)) return true;
  }
  return defaults[id];
}

/** "Use this layout everywhere": every other context takes `context`'s ticks for the items both offer. */
export function copyLayoutToAllContexts(settings: ToolbarLayoutSettings, context: ToolbarContext): ToolbarProfiles {
  const profiles: ToolbarProfiles = { ...settings.bottomToolbarProfiles };
  const sourceIds = Object.keys(CONTEXT_LAYOUTS[context]);
  for (const target of TOOLBAR_CONTEXTS) {
    if (target === context) continue;
    const sharedIds = sourceIds.filter((id) => id in CONTEXT_LAYOUTS[target]);
    profiles[target] = {
      ...profiles[target],
      ...Object.fromEntries(sharedIds.map((id) => [id, isContextToolbarItemShown(settings, context, id)])),
    };
  }
  return profiles;
}

/** "Reset this layout": `context` back to its defaults; the other contexts keep theirs. */
export const resetContextLayout = (
  profiles: ToolbarProfiles | undefined,
  context: ToolbarContext,
): ToolbarProfiles => ({
  ...profiles,
  [context]: { ...CONTEXT_LAYOUTS[context] },
});
