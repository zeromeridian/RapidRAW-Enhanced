import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { confirmDiscardLutProject, isLutStudioDirty, useLutStudioStore } from '../store/useLutStudioStore';
import { setUnsaved } from '../utils/lutStudio/api';

/** Sent by the core when macOS Quit waits for unsaved changes to be decided on (`quit.rs`). */
const QUIT_REQUESTED_EVENT = 'lut-studio-quit-requested';

/**
 * Asks before the window closes or the app quits with unsaved changes in LUT Studio's project, from any module
 * (the project stays open while the others are shown). macOS's Quit (Cmd+Q, the app menu, the Dock) does not
 * close the window: the core holds it back while the project has unsaved changes, which it is told here, and
 * asks through `QUIT_REQUESTED_EVENT`. Either way, agreeing closes the window, which quits.
 */
export function useLutStudioCloseGuard() {
  useEffect(() => {
    const appWindow = getCurrentWindow();
    const quitAfterAsking = () => confirmDiscardLutProject(() => void appWindow.destroy());
    const unlistenClose = appWindow.onCloseRequested((event) => {
      if (!isLutStudioDirty(useLutStudioStore.getState())) return;
      event.preventDefault();
      quitAfterAsking();
    });
    const unlistenQuit = listen(QUIT_REQUESTED_EVENT, quitAfterAsking);

    let wasDirty = false;
    const report = (isDirty: boolean) => {
      wasDirty = isDirty;
      setUnsaved(isDirty).catch((err) => console.error('Failed to report unsaved LUT Studio changes:', err));
    };
    report(isLutStudioDirty(useLutStudioStore.getState()));
    const unsubscribe = useLutStudioStore.subscribe((state) => {
      const isDirty = isLutStudioDirty(state);
      if (isDirty !== wasDirty) report(isDirty);
    });

    return () => {
      unsubscribe();
      void unlistenClose.then((stop) => stop());
      void unlistenQuit.then((stop) => stop());
    };
  }, []);
}
