import { useEffect, useRef, useState } from 'react';
import { cancelPreviews, queuePreviews } from './previewQueue';

/** How many preview states (photo, list revision, edit) each browser keeps. */
const CACHE_SIZE = 8;
const caches = new Map<string, Map<string, Record<string, string | null>>>();

/** `owner`'s previews for `context`, kept while the user moves between photos and back. */
function cachedPreviews(owner: string, context: string) {
  let states = caches.get(owner);
  if (!states) {
    states = new Map();
    caches.set(owner, states);
  }
  let previews = states.get(context);
  if (!previews) {
    if (states.size >= CACHE_SIZE) states.clear();
    previews = {};
    states.set(context, previews);
  }
  return previews;
}

/**
 * The previews of `items` (the items of a browser's open sections) for `context`: those already
 * rendered come from the cache, the rest through the shared preview queue, one at a time. A
 * change of context or of the items drops what was still waiting; `null` renders nothing.
 */
export function usePreviews<T>(
  owner: string,
  items: ReadonlyArray<T>,
  getKey: (item: T) => string,
  render: (item: T) => Promise<string | null>,
  context: string | null,
): Record<string, string | null> {
  const [previews, setPreviews] = useState<Record<string, string | null>>({});
  const renderRef = useRef(render);
  useEffect(() => {
    renderRef.current = render;
  });

  useEffect(() => {
    if (context === null) {
      setPreviews({});
      return;
    }
    const cached = cachedPreviews(owner, context);
    setPreviews({ ...cached });
    let isActive = true;
    queuePreviews(
      owner,
      items
        .filter((item) => !(getKey(item) in cached))
        .map((item) => {
          const key = getKey(item);
          return {
            key,
            run: async () => {
              if (!isActive) return;
              const preview = await renderRef.current(item).catch((error) => {
                console.error(`Failed to render the ${owner} preview ${key}:`, error);
                return null;
              });
              cached[key] = preview;
              if (isActive) setPreviews((previous) => ({ ...previous, [key]: preview }));
            },
          };
        }),
    );
    return () => {
      isActive = false;
      cancelPreviews(owner);
    };
  }, [owner, items, getKey, context]);

  return previews;
}
