import { Focus, GalleryHorizontalEnd, Images, SquaresUnite, Waves } from 'lucide-react';
import type { AppSettings } from '../components/ui/AppProperties';
import { useSettingsStore } from '../store/useSettingsStore';

/**
 * Photo Merge (Plan item 108): the kinds, their options and the preview, as Rust `merge/`
 * (de)serialises them. Upstream's `types/library.ts`; each kind joins in its own step.
 */
type PanoramaProjection = 'perspective' | 'cylindrical' | 'spherical';

export type PanoramaProjectionMode = 'auto' | PanoramaProjection;

export type FocusStackMethod = 'detail' | 'smooth';

export type MergeKind = 'hdr' | 'panorama' | 'focusStack' | 'burstDenoise' | 'longExposure';

/**
 * Each kind's texts, from its own translated section (upstream moved the shared buttons to
 * `modals.merge`).
 */
export const MERGE_KIND_TEXT = {
  burstDenoise: {
    cancel: 'modals.burstDenoise.cancel',
    close: 'modals.burstDenoise.close',
    description: 'modals.burstDenoise.description',
    failed: 'modals.burstDenoise.failed',
    icon: GalleryHorizontalEnd,
    initializing: 'modals.burstDenoise.initializing',
    progress: 'modals.burstDenoise.merging',
    save: 'modals.burstDenoise.save',
    speedNotice: 'modals.burstDenoise.speedNotice',
    title: 'modals.burstDenoise.title',
  },
  focusStack: {
    cancel: 'modals.focusStack.cancel',
    close: 'modals.focusStack.close',
    description: 'modals.focusStack.description',
    failed: 'modals.focusStack.failed',
    icon: Focus,
    initializing: 'modals.focusStack.initializing',
    progress: 'modals.focusStack.stacking',
    save: 'modals.focusStack.save',
    speedNotice: 'modals.focusStack.speedNotice',
    title: 'modals.focusStack.title',
  },
  hdr: {
    cancel: 'modals.hdr.cancel',
    close: 'modals.hdr.close',
    description: 'modals.hdr.descriptionWithCount',
    failed: 'modals.hdr.failed',
    icon: Images,
    initializing: 'modals.hdr.initializing',
    progress: 'modals.hdr.merging',
    save: 'modals.hdr.save',
    speedNotice: 'modals.hdr.speedNotice',
    title: 'modals.hdr.title',
  },
  longExposure: {
    cancel: 'modals.longExposure.cancel',
    close: 'modals.longExposure.close',
    description: 'modals.longExposure.description',
    failed: 'modals.longExposure.failed',
    icon: Waves,
    initializing: 'modals.longExposure.initializing',
    progress: 'modals.longExposure.blending',
    save: 'modals.longExposure.save',
    speedNotice: 'modals.longExposure.speedNotice',
    title: 'modals.longExposure.title',
  },
  panorama: {
    cancel: 'modals.panorama.cancel',
    close: 'modals.panorama.close',
    description: 'modals.panorama.descCount',
    failed: 'modals.panorama.failed',
    icon: SquaresUnite,
    initializing: 'modals.panorama.initializing',
    progress: 'modals.panorama.stitchingProgress',
    save: 'modals.panorama.save',
    speedNotice: 'modals.panorama.speedNotice',
    title: 'modals.panorama.title',
  },
} as const satisfies Record<MergeKind, unknown>;

/** How many photos each kind merges (inclusive). */
const MERGE_PHOTO_LIMITS: Record<MergeKind, { min: number; max: number }> = {
  hdr: { min: 2, max: 9 },
  panorama: { min: 2, max: 30 },
  focusStack: { min: 2, max: 100 },
  burstDenoise: { min: 2, max: 100 },
  longExposure: { min: 2, max: 100 },
};

export const canMergePhotos = (kind: MergeKind, count: number) =>
  count >= MERGE_PHOTO_LIMITS[kind].min && count <= MERGE_PHOTO_LIMITS[kind].max;

/** Rust `merge::panorama::compositor::StitchSettings`. */
export interface PanoramaSettings {
  autoCrop: boolean;
  boundaryWarp: number;
  exposureCompensation: boolean;
  projection: PanoramaProjectionMode;
}

/** Rust `merge::hdr::Deghost`. */
export type DeghostAmount = 'none' | 'low' | 'medium' | 'high';

/** Rust `merge::hdr::HdrSettings`. */
export interface HdrSettings {
  autoCrop: boolean;
  deghost: DeghostAmount;
}

/** Rust `merge::focus::FocusSettings`. */
export interface FocusStackSettings {
  autoCrop: boolean;
  method: FocusStackMethod;
}

/** Burst Denoise has no options: the merge follows the noise it measures. */
type BurstDenoiseSettings = Record<string, never>;

/** Rust `merge::burst::BurstSettings`. */
export interface LongExposureSettings {
  autoCrop: boolean;
  smoothMotion: boolean;
}

export interface MergeSettingsByKind {
  burstDenoise: BurstDenoiseSettings;
  focusStack: FocusStackSettings;
  hdr: HdrSettings;
  longExposure: LongExposureSettings;
  panorama: PanoramaSettings;
}

export type MergeSettings = MergeSettingsByKind[MergeKind];

export const DEFAULT_MERGE_SETTINGS: MergeSettingsByKind = {
  burstDenoise: {},
  focusStack: {
    autoCrop: true,
    method: 'detail',
  },
  hdr: {
    autoCrop: true,
    deghost: 'none',
  },
  longExposure: {
    autoCrop: true,
    smoothMotion: true,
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
  /** Whether the merge offers Deghost Amount: HDR merges of RAW photos do. */
  canDeghost: boolean;
  excludedCount: number;
  height: number;
  imageCount: number;
  /**
   * A second picture of the merge, shown instead of the result on request: a focus stack's depth
   * map, or an HDR merge with the deghosted areas in red.
   */
  overlayBase64: string | null;
  projection: PanoramaProjection | null;
  unalignedCount: number;
  width: number;
}

/** Rust `file_management::MergeSource`: a photo the shown one was merged from. */
export interface MergeSource {
  isMissing: boolean;
  path: string;
}

const PROJECTION_MODES: ReadonlyArray<PanoramaProjectionMode> = ['auto', 'perspective', 'cylindrical', 'spherical'];
const DEGHOST_AMOUNTS: ReadonlyArray<DeghostAmount> = ['none', 'low', 'medium', 'high'];
const FOCUS_STACK_METHODS: ReadonlyArray<FocusStackMethod> = ['detail', 'smooth'];

const asRecord = (value: unknown): Record<string, unknown> =>
  value && typeof value === 'object' ? (value as Record<string, unknown>) : {};

const readBoolean = (value: unknown, fallback: boolean) => (typeof value === 'boolean' ? value : fallback);

const readChoice = <T extends string>(value: unknown, choices: ReadonlyArray<T>, fallback: T): T =>
  choices.find((choice) => choice === value) ?? fallback;

/** `AppSettings.lastMergeSettings` as saved, with every missing or broken option at its default. */
export const readLastMergeSettings = (value: unknown): MergeSettingsByKind => {
  const saved = asRecord(value);
  const focusStack = asRecord(saved.focusStack);
  const hdr = asRecord(saved.hdr);
  const longExposure = asRecord(saved.longExposure);
  const panorama = asRecord(saved.panorama);
  const defaults = DEFAULT_MERGE_SETTINGS;
  const boundaryWarp = Number(panorama.boundaryWarp);
  return {
    burstDenoise: defaults.burstDenoise,
    focusStack: {
      autoCrop: readBoolean(focusStack.autoCrop, defaults.focusStack.autoCrop),
      method: readChoice(focusStack.method, FOCUS_STACK_METHODS, defaults.focusStack.method),
    },
    hdr: {
      autoCrop: readBoolean(hdr.autoCrop, defaults.hdr.autoCrop),
      deghost: readChoice(hdr.deghost, DEGHOST_AMOUNTS, defaults.hdr.deghost),
    },
    longExposure: {
      autoCrop: readBoolean(longExposure.autoCrop, defaults.longExposure.autoCrop),
      smoothMotion: readBoolean(longExposure.smoothMotion, defaults.longExposure.smoothMotion),
    },
    panorama: {
      autoCrop: readBoolean(panorama.autoCrop, defaults.panorama.autoCrop),
      boundaryWarp: Number.isFinite(boundaryWarp)
        ? Math.min(100, Math.max(0, boundaryWarp))
        : defaults.panorama.boundaryWarp,
      exposureCompensation: readBoolean(panorama.exposureCompensation, defaults.panorama.exposureCompensation),
      projection: readChoice(panorama.projection, PROJECTION_MODES, defaults.panorama.projection),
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
