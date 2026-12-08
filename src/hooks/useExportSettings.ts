import { useShallow } from 'zustand/react/shallow';
import { EXPORT_SETTING_KEYS, ExportPanelSettings, useExportStore } from '../store/useExportStore';

/** A stable setter for one export setting. */
const setterFor =
  <K extends keyof ExportPanelSettings>(key: K) =>
  (value: ExportPanelSettings[K]) =>
    useExportStore.getState().setExportSettings({ [key]: value } as Pick<ExportPanelSettings, K>);

const SETTERS = {
  setFileFormat: setterFor('fileFormat'),
  setJpegQuality: setterFor('jpegQuality'),
  setTiffBitDepth: setterFor('tiffBitDepth'),
  setDpi: setterFor('dpi'),
  setEnableResize: setterFor('enableResize'),
  setResizeMode: setterFor('resizeMode'),
  setResizeValue: setterFor('resizeValue'),
  setDontEnlarge: setterFor('dontEnlarge'),
  setEnablePad: setterFor('enablePad'),
  setPadRatioWidth: setterFor('padRatioWidth'),
  setPadRatioHeight: setterFor('padRatioHeight'),
  setPadColor: setterFor('padColor'),
  setEnableBorder: setterFor('enableBorder'),
  setBorderBasis: setterFor('borderBasis'),
  setBorderHorizontalPercent: setterFor('borderHorizontalPercent'),
  setBorderVerticalPercent: setterFor('borderVerticalPercent'),
  setBorderColor: setterFor('borderColor'),
  setKeepMetadata: setterFor('keepMetadata'),
  setPreserveTimestamps: setterFor('preserveTimestamps'),
  setStripGps: setterFor('stripGps'),
  setExportMasks: setterFor('exportMasks'),
  setPreserveFolders: setterFor('preserveFolders'),
  setExportToSourceFolder: setterFor('exportToSourceFolder'),
  setSubfolder: setterFor('subfolder'),
  setDestinationFolder: setterFor('destinationFolder'),
  setFilenameTemplate: setterFor('filenameTemplate'),
  setEnableWatermark: setterFor('enableWatermark'),
  setWatermarkPath: setterFor('watermarkPath'),
  setWatermarkAnchor: setterFor('watermarkAnchor'),
  setWatermarkScale: setterFor('watermarkScale'),
  setWatermarkSpacing: setterFor('watermarkSpacing'),
  setWatermarkOpacity: setterFor('watermarkOpacity'),
};

const pickSettings = (state: ExportPanelSettings) =>
  Object.fromEntries(EXPORT_SETTING_KEYS.map((key) => [key, state[key]])) as ExportPanelSettings;

/** The shared export settings (`useExportStore`), each with its setter, as the Export panel uses them. */
export function useExportSettings() {
  const currentSettingsObject = useExportStore(useShallow(pickSettings));
  const handleApplyPreset = useExportStore((state) => state.applyPreset);
  return { ...currentSettingsObject, ...SETTERS, handleApplyPreset, currentSettingsObject };
}
