import { create } from 'zustand';
import {
  BorderBasis,
  DEFAULT_EXPORT_DPI,
  ExportPreset,
  ExportSettings,
  FILE_FORMATS,
  TiffBitDepth,
  WatermarkAnchor,
} from '../components/ui/ExportImportProperties';
import { DEFAULT_EXPORT_TEMPLATE } from '../utils/filenameTemplates';
import { presetIdentities } from '../utils/namedPresets';

/** The hidden entry of `exportPresets` that keeps the last export's settings and folder. */
export const LAST_USED_EXPORT_PRESET_ID = '__last_used__';

/** The presets the app ships with (`default-hq`, `default-fast`), which can be loaded but not changed. */
export const isBuiltInExportPreset = (preset: ExportPreset) => preset.id.startsWith('default-');

const hasReservedId = (preset: ExportPreset) =>
  preset.id === LAST_USED_EXPORT_PRESET_ID || isBuiltInExportPreset(preset);

/**
 * Export presets from a file (already checked to be complete by `import_export_presets`), unique against
 * `existing`; one with a reserved id gets a new one, so it can be edited.
 */
export const sanitizeExportPresets = (values: unknown, existing: Array<ExportPreset>): Array<ExportPreset> => {
  const identity = presetIdentities(existing);
  return (Array.isArray(values) ? (values as Array<ExportPreset>) : [])
    .filter((preset) => preset.name.trim() !== '')
    .map((preset) => ({ ...preset, ...identity(hasReservedId(preset) ? null : preset.id, preset.name) }));
};

/** The panel settings a preset gives: its own values, with defaults for fields older presets lack. */
export const exportSettingsOfPreset = (preset: ExportPreset) => ({
  fileFormat: preset.fileFormat,
  jpegQuality: preset.jpegQuality,
  tiffBitDepth: preset.tiffBitDepth ?? (16 as TiffBitDepth),
  dpi: preset.dpi ?? DEFAULT_EXPORT_DPI,
  enableResize: preset.enableResize,
  resizeMode: preset.resizeMode,
  resizeValue: preset.resizeValue,
  dontEnlarge: preset.dontEnlarge,
  enablePad: preset.enablePad ?? false,
  padRatioWidth: preset.padRatioWidth ?? 1,
  padRatioHeight: preset.padRatioHeight ?? 1,
  padColor: preset.padColor ?? '#ffffff',
  enableBorder: preset.enableBorder ?? false,
  borderBasis: (preset.borderBasis as BorderBasis) ?? BorderBasis.LongEdge,
  borderHorizontalPercent: preset.borderHorizontalPercent ?? 2,
  borderVerticalPercent: preset.borderVerticalPercent ?? 2,
  borderColor: preset.borderColor ?? '#ffffff',
  keepMetadata: preset.keepMetadata,
  preserveTimestamps: preset.preserveTimestamps ?? false,
  stripGps: preset.stripGps,
  exportMasks: preset.exportMasks ?? false,
  preserveFolders: preset.preserveFolders ?? false,
  exportToSourceFolder: preset.exportToSourceFolder ?? false,
  subfolder: preset.subfolder ?? '',
  destinationFolder: preset.destinationFolder ?? '',
  filenameTemplate: preset.filenameTemplate,
  enableWatermark: preset.enableWatermark,
  watermarkPath: preset.watermarkPath,
  watermarkAnchor: preset.watermarkAnchor as WatermarkAnchor,
  watermarkScale: preset.watermarkScale,
  watermarkSpacing: preset.watermarkSpacing,
  watermarkOpacity: preset.watermarkOpacity,
});

/** What the Export panel is set to, in Develop and the Library alike. */
export type ExportPanelSettings = ReturnType<typeof exportSettingsOfPreset>;

/**
 * The panel settings an export is made with (a published album's saved settings, `outputFormat` its extension).
 * A resize, pad, border or watermark it does not use is only switched off, keeping the panel's values for it.
 */
export const panelSettingsOfExport = (settings: ExportSettings, outputFormat: string): Partial<ExportPanelSettings> => {
  const { resize, pad, border, watermark } = settings;
  const format = FILE_FORMATS.find((candidate) => candidate.extensions.includes(outputFormat));
  return {
    ...(format && { fileFormat: format.id }),
    jpegQuality: settings.jpegQuality,
    tiffBitDepth: settings.tiffBitDepth,
    dpi: settings.dpi ?? DEFAULT_EXPORT_DPI,
    keepMetadata: settings.keepMetadata,
    preserveTimestamps: settings.preserveTimestamps,
    stripGps: settings.stripGps,
    preserveFolders: settings.preserveFolders ?? false,
    filenameTemplate: settings.filenameTemplate ?? DEFAULT_EXPORT_TEMPLATE,
    enableResize: resize !== null,
    ...(resize && { resizeMode: resize.mode, resizeValue: resize.value, dontEnlarge: resize.dontEnlarge }),
    enablePad: pad !== null,
    ...(pad && { padRatioWidth: pad.ratioWidth, padRatioHeight: pad.ratioHeight, padColor: pad.color }),
    enableBorder: border !== null,
    ...(border && {
      borderBasis: border.basis,
      borderHorizontalPercent: border.horizontalPercent,
      borderVerticalPercent: border.verticalPercent,
      borderColor: border.color,
    }),
    enableWatermark: watermark !== null,
    ...(watermark && {
      watermarkPath: watermark.path,
      watermarkAnchor: watermark.anchor,
      watermarkScale: watermark.scale,
      watermarkSpacing: watermark.spacing,
      watermarkOpacity: watermark.opacity,
    }),
  };
};

/** Whether the panel's settings differ from what the preset gives (its unsaved changes). */
export const differsFromPreset = (current: ExportPanelSettings, preset: ExportPreset) => {
  const saved = exportSettingsOfPreset(preset);
  return (Object.keys(saved) as Array<keyof ExportPanelSettings>).some((key) => saved[key] !== current[key]);
};

const DEFAULT_EXPORT_SETTINGS: ExportPanelSettings = {
  fileFormat: 'jpeg',
  jpegQuality: 90,
  tiffBitDepth: 16,
  dpi: DEFAULT_EXPORT_DPI,
  enableResize: false,
  resizeMode: 'longEdge',
  resizeValue: 2048,
  dontEnlarge: true,
  enablePad: false,
  padRatioWidth: 1,
  padRatioHeight: 1,
  padColor: '#ffffff',
  enableBorder: false,
  borderBasis: BorderBasis.LongEdge,
  borderHorizontalPercent: 2,
  borderVerticalPercent: 2,
  borderColor: '#ffffff',
  keepMetadata: true,
  preserveTimestamps: false,
  stripGps: true,
  exportMasks: false,
  preserveFolders: false,
  exportToSourceFolder: false,
  subfolder: '',
  destinationFolder: '',
  filenameTemplate: DEFAULT_EXPORT_TEMPLATE,
  enableWatermark: false,
  watermarkPath: null,
  watermarkAnchor: WatermarkAnchor.BottomRight,
  watermarkScale: 10,
  watermarkSpacing: 5,
  watermarkOpacity: 75,
};

const EXPORT_SETTING_KEYS = Object.keys(DEFAULT_EXPORT_SETTINGS) as Array<keyof ExportPanelSettings>;

/** The export settings out of the store's state. */
export const pickExportSettings = (state: ExportPanelSettings) =>
  Object.fromEntries(EXPORT_SETTING_KEYS.map((key) => [key, state[key]])) as ExportPanelSettings;

interface ExportStoreState extends ExportPanelSettings {
  /** The export preset picked in the panel, whose unsaved changes show as a red *; '' for none. */
  selectedPresetId: string;
  /** Whether the last-used settings were restored this session (once, by the first panel shown). */
  hasRestoredLastUsed: boolean;
  /** The File Naming custom texts as typed; null until typed (then the template's saved texts show). */
  customTexts: Array<string> | null;
  setExportSettings(settings: Partial<ExportPanelSettings>): void;
  setCustomTexts(customTexts: Array<string> | null): void;
  applyPreset(preset: ExportPreset): void;
  setSelectedPresetId(id: string): void;
  markLastUsedRestored(): void;
}

/**
 * One set of export settings for every Export panel (Plan item 76, owner 2026-12-07): Develop's
 * Export tab and the Library's export panel show and change the same settings; only what they
 * export follows the place (the open photo, or the selection or album).
 */
export const useExportStore = create<ExportStoreState>((set) => ({
  ...DEFAULT_EXPORT_SETTINGS,
  selectedPresetId: '',
  hasRestoredLastUsed: false,
  customTexts: null,
  setExportSettings: (settings) => set(settings),
  setCustomTexts: (customTexts) => set({ customTexts }),
  applyPreset: (preset) => set(exportSettingsOfPreset(preset)),
  setSelectedPresetId: (selectedPresetId) => set({ selectedPresetId }),
  markLastUsedRestored: () => set({ hasRestoredLastUsed: true }),
}));
