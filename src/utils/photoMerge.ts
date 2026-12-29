import type { AppSettings } from '../components/ui/AppProperties';
import { useSettingsStore } from '../store/useSettingsStore';

/**
 * Photo Merge (Plan item 108): the kinds, their options and the preview, as Rust `merge/`
 * (de)serialises them. Upstream's `types/library.ts`; each kind joins in its own step.
 */
type PanoramaProjection = 'perspective' | 'cylindrical' | 'spherical';

export type PanoramaProjectionMode = 'auto' | PanoramaProjection;

export type MergeKind = 'panorama' | 'hdr';

/** Rust `merge::panorama::compositor::StitchSettings`. */
export interface PanoramaSettings {
  autoCrop: boolean;
  boundaryWarp: number;
  exposureCompensation: boolean;
  projection: PanoramaProjectionMode;
}

/** Rust `merge::hdr::HdrSettings`. */
export interface HdrSettings {
  autoCrop: boolean;
}

export interface MergeSettingsByKind {
  hdr: HdrSettings;
  panorama: PanoramaSettings;
}

export type MergeSettings = MergeSettingsByKind[MergeKind];

export const DEFAULT_MERGE_SETTINGS: MergeSettingsByKind = {
  hdr: {
    autoCrop: true,
  },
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

const readBoolean = (value: unknown, fallback: boolean) => (typeof value === 'boolean' ? value : fallback);

/** `AppSettings.lastMergeSettings` as saved, with every missing or broken option at its default. */
export const readLastMergeSettings = (value: unknown): MergeSettingsByKind => {
  const saved = asRecord(value);
  const panorama = asRecord(saved.panorama);
  const hdr = asRecord(saved.hdr);
  const defaults = DEFAULT_MERGE_SETTINGS;
  const boundaryWarp = Number(panorama.boundaryWarp);
  return {
    hdr: {
      autoCrop: readBoolean(hdr.autoCrop, defaults.hdr.autoCrop),
    },
    panorama: {
      autoCrop: readBoolean(panorama.autoCrop, defaults.panorama.autoCrop),
      boundaryWarp: Number.isFinite(boundaryWarp)
        ? Math.min(100, Math.max(0, boundaryWarp))
        : defaults.panorama.boundaryWarp,
      exposureCompensation: readBoolean(panorama.exposureCompensation, defaults.panorama.exposureCompensation),
      projection: PROJECTION_MODES.includes(panorama.projection as PanoramaProjectionMode)
        ? (panorama.projection as PanoramaProjectionMode)
        : defaults.panorama.projection,
    },
  };
};

/**
 * Whether Create Stack starts on: as last saved for any kind, else as "Auto-stack created images"
 * (on unless turned off), which stacks the fork's other created photos.
 */
export const readMergeCreateStack = (appSettings: AppSettings | null): boolean => {
  return readBoolean(
    asRecord(appSettings?.lastMergeSettings).createStack,
    appSettings?.autoStackCreatedImages !== false,
  );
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
