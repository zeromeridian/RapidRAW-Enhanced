// Checks pair culling (src/utils/pairs.ts, Plan item 157): which tiles stand for one shot, how a flag
// on them spreads, Keep RAW Only / Keep JPEG/HEIF Only with their toggle and stack tops, the pair badge
// and the Delete Rejected breakdown. Needs Node 22.18+ (it runs the TypeScript directly).
// Run: node scripts/check-pairs.mjs
import { registerHooks } from 'node:module';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// The app's modules import each other without an extension, as Vite resolves them; Node needs the `.ts`
// added. `AppProperties.tsx` holds JSX Node cannot run: the helpers need only its file-type enum, and
// the type names they import, so a stand-in module gives those.
const APP_PROPERTIES_STUB = 'stub:app-properties';
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.endsWith('/AppProperties')) return { url: APP_PROPERTIES_STUB, shortCircuit: true };
    try {
      return nextResolve(specifier, context);
    } catch (error) {
      if (!specifier.startsWith('.') || /\.[cm]?[jt]s$/.test(specifier)) throw error;
      return nextResolve(`${specifier}.ts`, context);
    }
  },
  load(url, context, nextLoad) {
    if (url !== APP_PROPERTIES_STUB) return nextLoad(url, context);
    const source = `
      export const ImageFileType = { Raw: 'raw', Dng: 'dng', Jpeg: 'jpeg', Heif: 'heif', Tiff: 'tiff' };
      export const GroupPreference = undefined, ImageFile = undefined, ImageStack = undefined, StackTopRule = undefined;
    `;
    return { format: 'module', source, shortCircuit: true };
  },
});

const repositoryRoot = resolve(fileURLToPath(new URL('..', import.meta.url)));
const pairs = await import(resolve(repositoryRoot, 'src', 'utils', 'pairs.ts'));
const { buildImageGroups } = await import(resolve(repositoryRoot, 'src', 'utils', 'imageGrouping.ts'));
const { expandPathsToShots, getPairBadgeParts, getRejectedBreakdown, getShotTiles, planKeep } = pairs;

const failures = [];
const check = (condition, message) => condition || failures.push(message);
const same = (actual, expected) => JSON.stringify([...actual].sort()) === JSON.stringify([...expected].sort());

const RAW = new Set(['raf', 'cr3', 'dng']);
const photo = (name, flag) => {
  const path = `/shoot/${name}`;
  const extension = name.split('.').pop().toLowerCase();
  return {
    path,
    is_raw: RAW.has(extension),
    is_virtual_copy: name.includes('?vc='),
    is_edited: false,
    group_id: `/shoot/\u0000${name.split('.')[0]}`,
    tags: flag ? [`flag:${flag}`] : null,
  };
};
const paths = (...names) => names.map((name) => `/shoot/${name}`);
const stack = (id, names, collapsed = true) => ({
  id,
  paths: paths(...names),
  coverPath: paths(names[0])[0],
  collapsed,
});

// Shot tiles: a collapsed one-pair stack, a one-name stack with a TIFF, a burst, an expanded stack.
{
  const images = [
    'A.RAF',
    'A.HIF',
    'B.RAF',
    'B.JPG',
    'B.tif',
    'C.RAF',
    'C.HIF',
    'D.RAF',
    'D.HIF',
    'E.RAF',
    'E.HIF',
  ].map((name) => photo(name));
  const stacks = [
    stack('one-pair', ['A.RAF', 'A.HIF']),
    stack('one-name', ['B.RAF', 'B.JPG', 'B.tif']),
    stack('burst', ['C.RAF', 'C.HIF', 'D.RAF', 'D.HIF']),
    stack('open', ['E.RAF', 'E.HIF'], false),
  ];
  const display = ['A.RAF', 'B.RAF', 'C.RAF', 'E.RAF', 'E.HIF'].map((name) =>
    images.find((i) => i.path.endsWith(name)),
  );
  const tiles = getShotTiles(display, images, stacks, { groups: null, preference: 'raw' });
  check(same(tiles.get(paths('A.RAF')[0])?.map((f) => f.path) ?? [], paths('A.RAF', 'A.HIF')), 'one-pair stack');
  check(
    same(tiles.get(paths('B.RAF')[0])?.map((f) => f.path) ?? [], paths('B.RAF', 'B.JPG', 'B.tif')),
    'one-name stack',
  );
  check(!tiles.has(paths('C.RAF')[0]), 'a burst stack is no shot tile');
  check(!tiles.has(paths('E.RAF')[0]) && !tiles.has(paths('E.HIF')[0]), 'an expanded stack shows single files');
  check(
    same(expandPathsToShots(paths('A.RAF', 'C.RAF'), tiles), paths('A.RAF', 'A.HIF', 'C.RAF')),
    'a flag reaches both files of a pair and only the top of a burst',
  );
}

// Grouping on: the group primary is a shot tile; a filtered-out RAW leaves the JPEG on its own.
{
  const images = ['F.RAF', 'F.JPG', 'G.JPG'].map((name) => photo(name));
  const { groups } = buildImageGroups(images, 'raw');
  const tiles = getShotTiles([images[0], images[2]], images, [], { groups, preference: 'raw' });
  check(same(tiles.get(paths('F.RAF')[0])?.map((f) => f.path) ?? [], paths('F.RAF', 'F.JPG')), 'group primary');
  check(!tiles.has(paths('G.JPG')[0]), 'a single photo is no shot tile');
  const jpegShown = getShotTiles([images[1]], images, [], { groups, preference: 'raw' });
  check(!jpegShown.has(paths('F.JPG')[0]), 'the JPEG shown alone (its RAW filtered out) acts on itself');
}

// Keep RAW Only, its toggle back, and the stack top (decisions 2, 9, 10).
{
  const images = ['A.RAF', 'A.HIF', 'B.RAF', 'B.JPG', 'B.HIF', 'C.JPG', 'D.tif'].map((name) => photo(name));
  const stacks = [{ ...stack('s', ['A.HIF', 'A.RAF']) }];
  const plan = planKeep(paths('A.HIF', 'B.RAF', 'C.JPG', 'D.tif'), 'raw', images, stacks);
  check(plan && !plan.restores && plan.pairCount === 2, 'Keep RAW Only reaches the two pairs');
  check(
    plan && same(plan.flagChanges.find(([flag]) => flag === 'rejected')?.[1] ?? [], paths('A.HIF', 'B.JPG', 'B.HIF')),
    'every JPEG/HEIF of the reached pairs is rejected, no lone or TIFF file',
  );
  check(
    plan?.coverMoves.length === 1 && plan.coverMoves[0].path === paths('A.RAF')[0],
    'the kept RAW goes on top of the stack whose HEIF top it rejected',
  );
  check(plan && same(plan.previousFlags[0][1], paths('A.HIF', 'B.JPG', 'B.HIF')), 'Undo knows the old flags');

  const reduced = images.map((image) =>
    ['A.HIF', 'B.JPG', 'B.HIF'].some((name) => image.path.endsWith(name))
      ? { ...image, tags: ['flag:rejected'] }
      : image,
  );
  const picked = reduced.map((image) => (image.path.endsWith('A.RAF') ? { ...image, tags: ['flag:selected'] } : image));
  const back = planKeep(paths('A.RAF', 'B.RAF'), 'raw', picked, stacks);
  check(back?.restores === true, 'the same command again gives back both files');
  check(
    back && same(back.flagChanges.find(([flag]) => flag === 'selected')?.[1] ?? [], paths('A.HIF')),
    'the dropped side takes the kept side flag',
  );
  check(back?.coverMoves.length === 0, 'giving back moves no stack top');
  check(planKeep(paths('C.JPG', 'D.tif'), 'raw', images, stacks) === null, 'no pair in the selection');
  const shotRejected = images.map((image) =>
    image.path.includes('/A.') ? { ...image, tags: ['flag:rejected'] } : image,
  );
  check(planKeep(paths('A.RAF'), 'raw', shotRejected, []) === null, 'a rejected shot is left alone');
}

// Keep RAW Only on a collapsed burst rejects every JPEG/HEIF in it (decision 9).
{
  const images = ['C.RAF', 'C.HIF', 'D.RAF', 'D.HIF'].map((name) => photo(name));
  const plan = planKeep(paths('C.RAF'), 'raw', images, [stack('burst', ['C.RAF', 'C.HIF', 'D.RAF', 'D.HIF'])]);
  check(plan && same(plan.flagChanges[0][1], paths('C.HIF', 'D.HIF')), 'a burst stack reaches all its pairs');
}

// Badge and Delete Rejected breakdown.
{
  const parts = getPairBadgeParts([photo('A.RAF'), photo('A.HIF', 'rejected')]);
  check(JSON.stringify(parts) === '[{"label":"RAF","dropped":false},{"label":"HIF","dropped":true}]', 'pair badge');
  check(getPairBadgeParts([photo('A.RAF', 'rejected'), photo('A.HIF', 'rejected')]) === undefined, 'whole shot');
  const images = ['A.RAF', 'A.HIF', 'B.RAF', 'B.JPG', 'C.RAF', 'C.HIF', 'D.JPG', 'E.RAF', 'E.JPG', 'E.tif'].map((n) =>
    photo(n),
  );
  const breakdown = getRejectedBreakdown(paths('A.RAF', 'A.HIF', 'B.JPG', 'C.RAF', 'D.JPG', 'E.tif'), images);
  check(
    JSON.stringify(breakdown) === '{"wholePairs":1,"renderedOnly":1,"rawOnly":1,"others":2}',
    `breakdown ${JSON.stringify(breakdown)}`,
  );
}

if (failures.length > 0) {
  console.error(failures.join('\n'));
  process.exit(1);
}
console.log('Pair culling: shot tiles, flag spread, Keep commands, badge and Delete Rejected breakdown all check out.');
