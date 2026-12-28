import type { AppSettings } from '../components/ui/AppProperties';
import { useSettingsStore } from '../store/useSettingsStore';

/**
 * Photo Merge (Plan item 108): the kinds, their options and the preview, as Rust `merge/`
 * (de)serialises them. Upstream's `types/library.ts`; each kind joins in its own step.
 */
type PanoramaProjection = 'perspective' | 'cylindrical' | 'spherical';

export type PanoramaProjectionMode = 'auto' | PanoramaProjection;

export type MergeKind = 'panorama';

/** Rust `merge::panorama::compositor::StitchSettings`. */
export interface PanoramaSettings {
  autoCrop: boolean;
  boundaryWarp: number;
  exposureCompensation: boolean;
  projection: PanoramaProjectionMode;
}

export interface MergeSettingsByKind {
  panorama: PanoramaSettings;
}

export type MergeSettings = MergeSettingsByKind[MergeKind];

export const DEFAULT_MERGE_SETTINGS: MergeSettingsByKind = {
  panorama: {
    autoCrop: true,
    boundaryWarp: 0,
    exposureCompensation: true,
    projection: 'auto',
  },
};

/** Rust `merge::output::MergePreview`. */
export interface MergePreview {
  base64: string;
  excludedCount: number;
  height: number;
  imageCount: number;
  overlayBase64: string | null;
  projection: PanoramaProjection | null;
  unalignedCount: number;
  width: number;
}

const PROJECTION_MODES: ReadonlyArray<PanoramaProjectionMode> = ['auto', 'perspective', 'cylindrical', 'spherical'];

const asRecord = (value: unknown): Record<string, unknown> =>
  value && typeof value === 'object' ? (value as Record<string, unknown>) : {};

/** `AppSettings.lastMergeSettings` as saved, with every missing or broken option at its default. */
export const readLastMergeSettings = (value: unknown): MergeSettingsByKind => {
  const panorama = asRecord(asRecord(value).panorama);
  const defaults = DEFAULT_MERGE_SETTINGS.panorama;
  const boundaryWarp = Number(panorama.boundaryWarp);
  return {
    panorama: {
      autoCrop: typeof panorama.autoCrop === 'boolean' ? panorama.autoCrop : defaults.autoCrop,
      boundaryWarp: Number.isFinite(boundaryWarp) ? Math.min(100, Math.max(0, boundaryWarp)) : defaults.boundaryWarp,
      exposureCompensation:
        typeof panorama.exposureCompensation === 'boolean'
          ? panorama.exposureCompensation
          : defaults.exposureCompensation,
      projection: PROJECTION_MODES.includes(panorama.projection as PanoramaProjectionMode)
        ? (panorama.projection as PanoramaProjectionMode)
        : defaults.projection,
    },
  };
};

/**
 * Whether Create Stack starts on: as last saved for any kind, else as "Auto-stack created images"
 * (on unless turned off), which stacks the fork's other created photos.
 */
export const readMergeCreateStack = (appSettings: AppSettings | null): boolean => {
  const saved = asRecord(appSettings?.lastMergeSettings).createStack;
  return typeof saved === 'boolean' ? saved : appSettings?.autoStackCreatedImages !== false;
};

/**
 * Remembers a saved merge's options as its kind's next starting point, and Create Stack for every
 * kind (app settings, not XMP).
 */
export const rememberMergeSettings = (kind: MergeKind, settings: MergeSettings, createStack: boolean) => {
  const { appSettings, handleSettingsChange } = useSettingsStore.getState();
  if (!appSettings) return;
  handleSettingsChange({
    ...appSettings,
    lastMergeSettings: { ...readLastMergeSettings(appSettings.lastMergeSettings), [kind]: settings, createStack },
  });
};
