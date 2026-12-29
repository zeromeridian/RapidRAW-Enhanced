// Checks the context-aware bottom toolbar (src/utils/toolbarContexts.ts, Plan item 158): which context a
// view and tool give, what each context shows after an update and on a fresh install, and the two
// Customize actions. Needs Node 22.18+.
// Run: node scripts/check-toolbar.mjs
import { importUtil } from './register-ts-hooks.mjs';

const {
  CONTEXT_LAYOUTS,
  copyLayoutToAllContexts,
  getToolbarContext,
  isContextToolbarItemShown,
  isSharedToolbarItemShown,
  resetContextLayout,
} = await importUtil('toolbarContexts');

const failures = [];
const check = (condition, message) => condition || failures.push(message);

// Contexts come from view and tool (plan tests 3–5): Compare wins over Crop; Grid and List share one.
{
  const develop = (activeRightPanel, compareView = 'off') =>
    getToolbarContext({ isLibraryView: false, libraryDisplayMode: 'grid', activeRightPanel, compareView });
  const panels = ['adjustments', 'crop', 'masks', 'ai', 'presets'].map((panel) => develop(panel));
  check(
    panels.join() === 'develop,developCrop,developMasks,developMasks,develop',
    `Develop panels give ${panels.join()}`,
  );
  check(develop('crop', 'sideBySide') === 'developCompare', 'Compare wins over Crop');
  check(develop(null) === 'develop', 'no panel open is Develop');
  const library = ['grid', 'cull', 'list'].map((libraryDisplayMode) =>
    getToolbarContext({ isLibraryView: true, libraryDisplayMode, activeRightPanel: 'crop', compareView: 'off' }),
  );
  check(library.join() === 'libraryGrid,libraryCull,libraryGrid', `Library views give ${library.join()}`);
}

// After an update (plan test 1): Grid and Develop keep the shared layout; new items take their defaults.
{
  const settings = { bottomToolbarVisibility: { autoStraighten: false, applyPreset: true, keepRenderedOnly: false } };
  const shown = (context, id) => isContextToolbarItemShown(settings, context, id);
  check(!shown('libraryGrid', 'autoStraighten') && shown('libraryGrid', 'applyPreset'), 'Grid keeps the saved ticks');
  check(shown('libraryGrid', 'convertNegative'), 'an item shown before stays shown in Grid');
  check(shown('libraryGrid', 'keepRawOnly'), 'the pair keep buttons turn on in Grid');
  check(!shown('libraryGrid', 'keepRenderedOnly'), 'a keep button turned off stays off');
  check(!shown('develop', 'keepRawOnly'), 'the pair keep buttons stay opt-in in Develop');
  check(shown('develop', 'convertNegative'), 'Develop keeps the shared layout too');
  check(!shown('developCrop', 'colorRed') && shown('developCrop', 'autoStraighten'), 'Crop starts from its defaults');
  check(!shown('libraryCull', 'thumbnailSize'), 'Cull offers no thumbnail size');
  check(!shown('libraryGrid', 'denoise'), 'Denoise is in no context');
}

// Fresh install: every context matches the table (plan test 2).
{
  for (const [context, defaults] of Object.entries(CONTEXT_LAYOUTS)) {
    for (const [id, isOn] of Object.entries(defaults)) {
      if (context === 'libraryGrid' || context === 'develop') continue;
      check(isContextToolbarItemShown({}, context, id) === isOn, `${context}: ${id} default`);
    }
  }
  check(!isSharedToolbarItemShown({}, 'keepRawOnly'), 'the shared layout keeps the keep buttons opt-in');
  check(isSharedToolbarItemShown({}, 'stacking'), 'the shared layout shows Stacking');
}

// The Stacking menu takes over the ticks of the six buttons it replaced (Plan item 175).
{
  const formerIds = ['stackSelected', 'toggleStack', 'setStackCover', 'unstack', 'autoStack'];
  const allOff = Object.fromEntries(formerIds.map((id) => [id, false]));
  check(!isSharedToolbarItemShown(allOff, 'stacking'), 'hidden when every stack button was off');
  check(isSharedToolbarItemShown({ ...allOff, unstack: true }, 'stacking'), 'shown when one stack button was on');
  check(isSharedToolbarItemShown({ ...allOff, stackByName: true }, 'stacking'), 'shown when Stack by Name was on');
  check(isSharedToolbarItemShown({ toggleStack: false }, 'stacking'), 'shown when only some buttons were turned off');
  check(!isSharedToolbarItemShown({ unstack: true, stacking: false }, 'stacking'), 'its own tick wins');
  const inGrid = (settings) => isContextToolbarItemShown(settings, 'libraryGrid', 'stacking');
  check(!inGrid({ bottomToolbarVisibility: allOff }), 'Grid inherits the hidden buttons');
  check(
    inGrid({ bottomToolbarVisibility: allOff, bottomToolbarProfiles: { libraryGrid: { autoStack: true } } }),
    "Grid's own former tick wins over the shared layout",
  );
}

// A tick changes one context; the two Customize actions (plan tests 7–9).
{
  const settings = { bottomToolbarProfiles: { developCrop: { rating: false } } };
  check(!isContextToolbarItemShown(settings, 'developCrop', 'rating'), 'Crop without Rating');
  check(isContextToolbarItemShown(settings, 'develop', 'rating'), 'Develop keeps Rating');

  const grid = { bottomToolbarProfiles: { libraryGrid: { rating: false, applyPreset: false } } };
  const everywhere = { bottomToolbarProfiles: copyLayoutToAllContexts(grid, 'libraryGrid') };
  check(!isContextToolbarItemShown(everywhere, 'develop', 'applyPreset'), 'Develop takes the Grid ticks');
  check(!isContextToolbarItemShown(everywhere, 'developMasks', 'rating'), 'Masks takes the Grid ticks');
  check(isContextToolbarItemShown(everywhere, 'develop', 'zoom'), 'zoom stays on in Develop');
  check(!isContextToolbarItemShown(everywhere, 'develop', 'thumbnailSize'), 'no thumbnail size in Develop');

  const reset = resetContextLayout(settings.bottomToolbarProfiles, 'developMasks');
  check(reset.developCrop.rating === false, 'Reset leaves the other contexts alone');
  check(reset.developMasks.rating === true, 'Reset gives the context its defaults');
}

if (failures.length > 0) {
  console.error(failures.join('\n'));
  process.exit(1);
}
console.log('Context toolbar: contexts, update and fresh layouts, ticks and Customize actions all check out.');
