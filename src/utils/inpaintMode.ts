import { arch, platform } from '@tauri-apps/plugin-os';
import { AppSettings } from '../components/ui/AppProperties';
import { useSettingsStore } from '../store/useSettingsStore';

/** How an AI edit fills its area (Rust `InpaintMode`). */
export type InpaintMode = 'fast' | 'object' | 'generative';

/** Whether this system can run AI Object Removal: Apple Silicon and Linux (Rust `removal_models::webgpu`). */
export function supportsObjectRemoval(): boolean {
  try {
    return platform() === 'linux' || (platform() === 'macos' && arch() === 'aarch64');
  } catch (_error) {
    return false;
  }
}

/** Whether AI Object Removal can run now: it is offered only with GPU acceleration, since a CPU is far slower. */
export const canRemoveObjects = (settings: AppSettings | null): boolean =>
  supportsObjectRemoval() && (settings?.aiGpuAcceleration ?? true);

/**
 * The mode chosen last, or Fast where this system or setup has no such mode. Object stays chosen with GPU
 * acceleration off (see `canRemoveObjects`), so the user is told instead of getting another kind of fill.
 */
export function getInpaintMode(settings: AppSettings | null, isGenerativeAvailable: boolean): InpaintMode {
  const mode = settings?.aiInpaintMode ?? 'generative';
  if (mode === 'object' && supportsObjectRemoval()) return mode;
  return mode === 'generative' && isGenerativeAvailable ? mode : 'fast';
}

/** The Quick Eraser's mode: the one chosen last, and Fast for Generative, which needs a prompt. */
export const getQuickEraserMode = (settings: AppSettings | null): InpaintMode => getInpaintMode(settings, false);

export function saveInpaintMode(aiInpaintMode: InpaintMode) {
  const { appSettings, handleSettingsChange } = useSettingsStore.getState();
  if (appSettings && appSettings.aiInpaintMode !== aiInpaintMode) {
    void handleSettingsChange({ ...appSettings, aiInpaintMode });
  }
}
