// Checks selecting several folders in the tree and the label of their view (src/utils/libraryViews.ts, Plan item 175).
// Needs Node 22.18+.
// Run: node scripts/check-folder-selection.mjs
import { importUtil } from './register-ts-hooks.mjs';

const { folderSelectionAfterClick, foldersViewLabel, isCollectionView, openFoldersOf } =
  await importUtil('libraryViews');

const failures = [];
const check = (name, actual, expected) => {
  if (actual !== expected) failures.push(`${name}: ${actual}, expected ${expected}`);
};

const shown = [['p'], ['a', 'b', 'c', 'd']];
const click = (selected, path, modifiers = {}) =>
  folderSelectionAfterClick(selected, path, { isRange: false, isToggle: false, ...modifiers }, shown).join('');
const range = { isRange: true };
const toggle = { isToggle: true };

check('a plain click', click(['a', 'b'], 'c'), 'c');
check('adding a folder', click(['a'], 'c', toggle), 'ac');
check('removing a folder', click(['a', 'c'], 'a', toggle), 'c');
check('the last folder stays', click(['a'], 'a', toggle), 'a');
check('a range down', click(['b'], 'd', range), 'bcd');
check('a range up keeps its anchor first', click(['c'], 'a', range), 'cba');
check('a range from the same anchor', click(['c', 'b', 'a'], 'd', range), 'cd');
check('a range with nothing selected', click([], 'b', range), 'b');
check('a range across sections', click(['p'], 'b', range), 'b');

check('siblings', foldersViewLabel(['/x/2026/05', '/x/2026/06']), 'Folders: 05, 06 (/x/2026)');
check('a folder and its subfolder', foldersViewLabel(['/x/a', '/x/a/raw']), 'Folders: a, a/raw (/x)');
check('two drives', foldersViewLabel(['C:\\a', 'D:\\b']), 'Folders: C:\\a, D:\\b');

const several = foldersViewLabel(['/x/a', '/x/b']);
check('a view of several folders', isCollectionView(several), true);
check(
  'its folders',
  openFoldersOf({ currentFolderPath: several, activeFolderPaths: ['/x/a', '/x/b'] }).join(),
  '/x/a,/x/b',
);
check('one folder', openFoldersOf({ currentFolderPath: '/x/a', activeFolderPaths: [] }).join(), '/x/a');
check('an album', openFoldersOf({ currentFolderPath: 'Album: Best', activeFolderPaths: [] }).join(), '');

if (failures.length > 0) {
  console.error(failures.join('\n'));
  process.exit(1);
}
console.log('Folder selection: clicks, ranges and view labels all check out.');
