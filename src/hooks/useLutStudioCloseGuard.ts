import { useEffect } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { confirmDiscardLutProject, isLutStudioDirty, useLutStudioStore } from '../store/useLutStudioStore';

/**
 * Asks before the window closes with unsaved changes in LUT Studio's project, from any module (the project
 * stays open while the others are shown). macOS's Quit ends the app without a close request, so it is not
 * asked about.
 */
export function useLutStudioCloseGuard() {
  useEffect(() => {
    const appWindow = getCurrentWindow();
    const unlisten = appWindow.onCloseRequested((event) => {
      if (!isLutStudioDirty(useLutStudioStore.getState())) return;
      event.preventDefault();
      confirmDiscardLutProject(() => void appWindow.destroy());
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);
}
