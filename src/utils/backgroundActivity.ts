import { invoke } from '@tauri-apps/api/core';
import { Invokes } from '../components/ui/AppProperties';
import { useUIStore } from '../store/useUIStore';

/** The backend's background tasks (`background_activity.rs`, Plan item 177), in the order they take turns. */
export type BackgroundTaskKind =
  'photoInfo' | 'editThumbnails' | 'folderThumbnails' | 'refreshThumbnails' | 'keywordScan' | 'aiTagging';

export interface BackgroundTask {
  kind: BackgroundTaskKind;
  status: 'waiting' | 'running' | 'cancelled';
  current: number;
  /** 0 until the task knows its photos. */
  total: number;
  canCancel: boolean;
}

/** The background AI job's progress (`ai_background.rs`, Plan item 142). */
export interface BackgroundAiProgress {
  done: number;
  total: number;
  cancelled: boolean;
}

/** Sent with every background task whenever one changes. */
export const BACKGROUND_ACTIVITY_EVENT = 'background-activity';

/** Opens the top bar's list of background tasks (`BackgroundActivityButton`). */
export const openBackgroundActivity = () => useUIStore.getState().setUI({ isBackgroundActivityOpen: true });

export const cancelBackgroundTask = (kind: BackgroundTaskKind) =>
  invoke(Invokes.CancelBackgroundTask, { kind }).catch((error) =>
    console.error(`Failed to cancel the background task ${kind}:`, error),
  );

export const restartBackgroundTask = (kind: BackgroundTaskKind) =>
  invoke(Invokes.RestartBackgroundTask, { kind }).catch((error) =>
    console.error(`Failed to restart the background task ${kind}:`, error),
  );
