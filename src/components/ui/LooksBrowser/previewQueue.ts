import { isPhotoOnScreen, useEditorStore } from '../../../store/useEditorStore';

/** One preview to render: `run` renders it and stores the result itself. */
export interface PreviewJob {
  /** The item it previews, unique within its browser. */
  key: string;
  run(): Promise<void>;
}

/** The browser a job was queued by: presets, profiles or LUTs. */
type Owner = string;

let jobs: Array<PreviewJob & { owner: Owner }> = [];
let isRunning = false;

type EditorState = ReturnType<typeof useEditorStore.getState>;

/** Previews wait until the open photo is ready and drawn, so they never delay the photo itself. */
const isPhotoShown = (state: EditorState) => Boolean(state.selectedImage?.isReady) && isPhotoOnScreen(state);

const whenPhotoShown = () =>
  new Promise<void>((resolve) => {
    if (isPhotoShown(useEditorStore.getState())) {
      resolve();
      return;
    }
    const unsubscribe = useEditorStore.subscribe((state) => {
      if (!isPhotoShown(state)) return;
      unsubscribe();
      resolve();
    });
  });

// Another photo drops every waiting job; each browser queues its own again for the new one.
useEditorStore.subscribe((state, previous) => {
  if (state.selectedImage?.path !== previous.selectedImage?.path) jobs = [];
});

async function runJobs() {
  if (isRunning) return;
  isRunning = true;
  try {
    while (jobs.length > 0) {
      await whenPhotoShown();
      const job = jobs.shift();
      if (!job) break;
      try {
        await job.run();
      } catch (error) {
        console.error(`Failed to render the ${job.owner} preview ${job.key}:`, error);
      }
    }
  } finally {
    isRunning = false;
  }
}

/**
 * Replaces the previews `owner` waits for with `wanted`, in their order. Presets, profiles and
 * LUTs share this one queue, which renders one preview at a time and only once the open photo is
 * on screen (`DEVELOP_LEFT_PANEL_PLAN.md`, problem 2).
 */
export function queuePreviews(owner: Owner, wanted: Array<PreviewJob>) {
  jobs = [...jobs.filter((job) => job.owner !== owner), ...wanted.map((job) => ({ ...job, owner }))];
  if (jobs.length > 0) void runJobs();
}

/** Drops the previews `owner` still waits for; one already rendering finishes. */
export const cancelPreviews = (owner: Owner) => queuePreviews(owner, []);
