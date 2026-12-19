// Lets the check scripts import the app's TypeScript helpers directly. Needs Node 22.18+.
// The app's modules import each other without an extension, as Vite resolves them; Node needs the `.ts`
// added. `AppProperties.tsx` holds JSX Node cannot run: the helpers need only a few of its enums, and
// the type names they import, so a stand-in module gives those.
import { registerHooks } from 'node:module';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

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
      export const LibraryDisplayMode = { Grid: 'grid', Cull: 'cull', List: 'list' };
      export const Panel = { Adjustments: 'adjustments', Ai: 'ai', Crop: 'crop', Masks: 'masks', Presets: 'presets' };
      export const GroupPreference = undefined, ImageFile = undefined, ImageStack = undefined, StackTopRule = undefined;
    `;
    return { format: 'module', source, shortCircuit: true };
  },
});

const repositoryRoot = resolve(fileURLToPath(new URL('..', import.meta.url)));

/** Imports `src/utils/<name>.ts`. */
export const importUtil = (name) => import(resolve(repositoryRoot, 'src', 'utils', `${name}.ts`));
