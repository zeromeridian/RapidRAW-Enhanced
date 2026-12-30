import { useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Invokes } from '../components/ui/AppProperties';
import { useProcessStore } from '../store/useProcessStore';
import { BACKGROUND_ACTIVITY_EVENT, type BackgroundTask } from '../utils/backgroundActivity';

/** Keeps `backgroundTasks` as the backend reports them, starting with what already runs. */
export function useBackgroundActivity() {
  useEffect(() => {
    let isActive = true;
    let hasReport = false;
    const show = (backgroundTasks: BackgroundTask[]) => useProcessStore.getState().setProcess({ backgroundTasks });

    const unlisten = listen<BackgroundTask[]>(BACKGROUND_ACTIVITY_EVENT, (event) => {
      if (!isActive) return;
      hasReport = true;
      show(event.payload);
    });
    unlisten
      .then(() => invoke<BackgroundTask[]>(Invokes.GetBackgroundActivity))
      // A report heard meanwhile is newer.
      .then((tasks) => isActive && !hasReport && show(tasks))
      .catch((error) => console.error('Failed to read the background activity:', error));
    return () => {
      isActive = false;
      void unlisten.then((stop) => stop());
    };
  }, []);
}
