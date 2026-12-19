// Checks the stacking dialogs' rules (src/utils/imageStacks.ts, Plan item 103): which photo a "Top of
// stack" rule puts on top, and the name root Stack by Name finds. Needs Node 22.18+.
// Run: node scripts/check-stacks.mjs
import { importUtil } from './register-ts-hooks.mjs';

const { getNameRoot, selectStackTopPath } = await importUtil('imageStacks');

const failures = [];
const check = (condition, message) => condition || failures.push(message);

// Top of stack: each file type rule picks that file; a stack without one keeps the grid's order.
{
  const names = ['A.RAF', 'A.JPG', 'A.HIF', 'A.tif'];
  const paths = names.map((name) => `/shoot/${name}`);
  const images = new Map(
    paths.map((path) => [path, { path, is_raw: path.endsWith('.RAF'), rating: 0, size: 0, exif: null }]),
  );
  for (const [rule, expected] of [
    ['order', 'A.RAF'],
    ['raw', 'A.RAF'],
    ['jpeg', 'A.JPG'],
    ['heif', 'A.HIF'],
    ['tiff', 'A.tif'],
  ]) {
    check(selectStackTopPath(paths, images, rule) === `/shoot/${expected}`, `${rule} puts ${expected} on top`);
  }
  const noTiff = paths.slice(1, 3);
  check(selectStackTopPath(noTiff, images, 'tiff') === noTiff[0], 'no TIFF in the stack keeps the grid order');
}

// Name root: the first, second or third -, _ or space, all counted alike.
{
  const stem = 'IMG_1234-Edit_v2';
  for (const [count, expected] of [
    [1, 'IMG'],
    [2, 'IMG_1234'],
    [3, 'IMG_1234-Edit'],
    [4, stem],
  ]) {
    check(getNameRoot(stem, 'separator', count) === expected, `separator ${count} gives ${expected}`);
  }
  check(getNameRoot('DSCF 2101 v2', 'separator', 2) === 'DSCF 2101', 'a space counts as a separator');
  check(getNameRoot('_IMG', 'separator', 1) === '_IMG', 'a leading separator leaves no root: the name is its own');
  check(getNameRoot('IMG_1234-Edit', 'firstNumber', 1) === 'IMG_1234', 'first number');
  check(getNameRoot('IMG_1234', 'characters', 3) === 'IMG', 'first characters');
}

if (failures.length > 0) {
  console.error(failures.join('\n'));
  process.exit(1);
}
console.log('Stacking rules: file type tops and name roots by separator all check out.');
