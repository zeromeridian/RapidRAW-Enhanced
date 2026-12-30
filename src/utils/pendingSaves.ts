/**
 * Saves that wait for a pause in the user's changes (the open photo's edit, presets, the interface state). The app
 * ends at once when it starts again (`relaunch.ts`), so whoever delays a save registers here how to do it now.
 */
const flushes = new Set<() => unknown>();

/** An edit reaches its delayed save with the render it caused, one step after the change. */
const LAST_CHANGE_MS = 50;

/** Registers `flush`, which does a delayed save now and returns it, to wait for it. Returns how to unregister it. */
export const registerPendingSave = (flush: () => unknown) => {
  flushes.add(flush);
  return () => {
    flushes.delete(flush);
  };
};

/** Does every delayed save now and waits for them. */
export const flushPendingSaves = async () => {
  await new Promise((resolve) => setTimeout(resolve, LAST_CHANGE_MS));
  await Promise.all([...flushes].map((flush) => flush()));
};
