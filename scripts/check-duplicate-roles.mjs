// Checks which photos of a duplicate group show Keep and which Cull (src/utils/duplicateRoles.ts, Plan item 175).
// Needs Node 22.18+.
// Run: node scripts/check-duplicate-roles.mjs
import { importUtil } from './register-ts-hooks.mjs';

const { duplicateDecision, pathsWithRole } = await importUtil('duplicateRoles');

const failures = [];
const paths = ['a', 'b', 'c'];

/** `expected`: one letter per photo, K or C for a chosen role, k or c for a suggested one. */
const check = (name, { keeper = 'a', kept, rejected = [] }, expected) => {
  const group = { paths, keeper, kept };
  const shown = paths
    .map((path) => {
      const { role, isChosen } = duplicateDecision(group, path, new Set(rejected));
      return isChosen ? role[0].toUpperCase() : role[0];
    })
    .join('');
  if (shown !== expected) failures.push(`${name}: ${shown}, expected ${expected}`);
};

check('the suggestion', {}, 'kcc');
check('a second keeper', { kept: ['b'] }, 'kKc');
check('a culled photo', { rejected: ['b'] }, 'kCc');
check('the keeper replaced', { kept: ['b'], rejected: ['a'] }, 'CKc');
check('the keeper culled, nothing kept', { rejected: ['a'] }, 'Ckk');
check('all culled', { rejected: ['a', 'b', 'c'] }, 'CCC');
check('rejected after it was kept', { kept: ['b'], rejected: ['a', 'b'] }, 'CCk');
check('the keeper deleted', { keeper: null }, 'kkk');
check('the keeper deleted, one kept', { keeper: null, kept: ['c'] }, 'ccK');

const culled = pathsWithRole({ paths, keeper: 'a', kept: ['c'] }, 'cull', new Set());
if (culled.join() !== 'b') failures.push(`culled paths: ${culled.join()}, expected b`);

if (failures.length > 0) {
  console.error(failures.join('\n'));
  process.exit(1);
}
console.log('Duplicate roles: suggestions, choices and replaced keepers all check out.');
