import { useState, useEffect, useRef, useMemo, useCallback } from 'react';
import { save, open } from '@tauri-apps/plugin-dialog';
import { invoke } from '@tauri-apps/api/core';
import {
  FileInput,
  CheckCircle,
  XCircle,
  Loader,
  Ban,
  ChevronDown,
  ChevronRight,
  Settings,
  Upload,
  X,
} from 'lucide-react';
import { motion, AnimatePresence } from 'framer-motion';
import { useTranslation } from 'react-i18next';
import debounce from 'lodash.debounce';
import Switch from '../../ui/Switch';
import Button from '../../ui/Button';
import Dropdown from '../../ui/Dropdown';
import Slider from '../../ui/Slider';
import ImagePicker from '../../ui/ImagePicker';
import ColorField, { normalizeHexColor, ParsedTextField, useParsedTextField } from '../../ui/ColorField';
import {
  BorderBasis,
  ExportConflict,
  ExportConflictResolution,
  ExportPreset,
  ExportSettings,
  FileFormat,
  FILE_FORMATS,
  isUniqueFilenameTemplate,
  Status,
  ExportState,
  FileFormats,
  MAX_EXPORT_DPI,
  TiffBitDepth,
  WatermarkAnchor,
} from '../../ui/ExportImportProperties';
import { Album, Invokes, SelectedImage, AppSettings } from '../../ui/AppProperties';
import ExportPresetBar from './ExportPresetBar';
import FilenameTemplateEditor from '../../ui/FilenameTemplateEditor';
import {
  FilenameTemplatePreview,
  useFilenameTemplatePreview,
  useFilenameTemplates,
} from '../../../hooks/useFilenameTemplates';
import { textsForTemplate } from '../../../utils/filenameTemplates';
import ExportConflictModal from '../../modals/ExportConflictModal';
import AlbumPublishSection from './AlbumPublishSection';
import ExportScopeSwitch from './ExportScopeSwitch';
import { useAlbumPublishing } from '../../../hooks/useAlbumPublishing';
import { useExportSettings } from '../../../hooks/useExportSettings';
import {
  LAST_USED_EXPORT_PRESET_ID,
  differsFromPreset,
  exportSettingsOfPreset,
  useExportStore,
} from '../../../store/useExportStore';
import { useOsPlatform } from '../../../hooks/useOsPlatform';
import Text from '../../ui/Text';
import PanelHeader from '../../ui/PanelHeader';
import { TextColors, TextVariants, TextWeights } from '../../../types/typography';
import { useEditorStore } from '../../../store/useEditorStore';
import { getEnabledExportSuffix } from '../../../utils/outputNaming';
import { formatBytes } from '../../../utils/formatBytes';

/** Formats whose exports carry the source photo's EXIF (TIFF writes it while encoding). */
const carriesSourceExif = (format: string) =>
  [FileFormats.Jpeg, FileFormats.Tiff, FileFormats.Jxl, FileFormats.Webp].includes(format as FileFormats);

interface ExportPanelProps {
  /** Export Album… (Plan item 76): the album's photos instead of the selection, with Copy Originals. */
  album?: Album | null;
  /** False for a smart album, which is exported but not published (Plan item 78). */
  canPublishAlbum?: boolean;
  exportState: ExportState;
  multiSelectedPaths: Array<string>;
  selectedImage: SelectedImage | null;
  setExportState(state: any): void;
  appSettings: AppSettings | null;
  onSettingsChange: (settings: AppSettings) => void;
  rootPaths: string[];
  isVisible?: boolean;
  onClose?: () => void;
}

/** The Destination choices: the folder picked at export, a saved folder, or beside each source. */
type DestinationMode = 'ask' | 'folder' | 'source';

interface ConflictAnswer {
  resolution: ExportConflictResolution;
  applyToAll: boolean;
}

const MAX_PAD_RATIO = 1000;

function parseRatio(value: string): number | null {
  const parsed = Number(value.trim().replace(',', '.'));
  return Number.isFinite(parsed) && parsed > 0 && parsed <= MAX_PAD_RATIO ? parsed : null;
}

const MAX_BORDER_PERCENT = 100;

function parsePercent(value: string): number | null {
  const parsed = Number(value.trim().replace(',', '.'));
  return Number.isFinite(parsed) && parsed >= 0 && parsed <= MAX_BORDER_PERCENT ? parsed : null;
}

function parseDpi(value: string): number | null {
  const parsed = Number(value.trim());
  return Number.isInteger(parsed) && parsed > 0 && parsed <= MAX_EXPORT_DPI ? parsed : null;
}

interface ValidatedNumberInputProps {
  ariaLabel: string;
  disabled: boolean;
  field: ParsedTextField<number>;
  max?: number;
}

function ValidatedNumberInput({ ariaLabel, disabled, field, max }: ValidatedNumberInputProps) {
  return (
    <input
      aria-label={ariaLabel}
      className={`w-20 bg-surface text-center rounded-md p-2 border focus:ring-accent text-text-secondary focus:text-text-primary ${
        field.parsed === null ? 'border-red-500' : 'border-surface focus:border-accent'
      }`}
      disabled={disabled}
      max={max}
      min="0"
      onChange={(e) => field.handleChange(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
      }}
      step="any"
      type="number"
      value={field.text}
    />
  );
}

interface SectionProps {
  children: any;
  title: string;
}

function Section({ title, children }: SectionProps) {
  return (
    <div>
      <Text variant={TextVariants.heading} className="mb-2 compact:text-sm">
        {title}
      </Text>
      <div className="space-y-2">{children}</div>
    </div>
  );
}

function WatermarkPreview({
  anchor,
  scale,
  spacing,
  opacity,
  watermarkPath,
  imageAspectRatio,
  watermarkImageAspectRatio,
}: {
  anchor: WatermarkAnchor;
  scale: number;
  spacing: number;
  opacity: number;
  watermarkPath: string | null;
  imageAspectRatio: number;
  watermarkImageAspectRatio: number;
}) {
  const { t } = useTranslation();

  const getPositionStyles = () => {
    const minDimPercent = imageAspectRatio > 1 ? 100 / imageAspectRatio : 100;
    const watermarkSizePercent = minDimPercent * (scale / 100);
    const spacingPercent = minDimPercent * (spacing / 100);

    const styles: React.CSSProperties = {
      width: `${watermarkSizePercent}%`,
      opacity: opacity / 100,
      position: 'absolute',
    };

    const spacingString = `${spacingPercent}%`;

    switch (anchor) {
      case WatermarkAnchor.TopLeft:
        styles.top = spacingString;
        styles.left = spacingString;
        break;
      case WatermarkAnchor.TopCenter:
        styles.top = spacingString;
        styles.left = '50%';
        styles.transform = 'translateX(-50%)';
        break;
      case WatermarkAnchor.TopRight:
        styles.top = spacingString;
        styles.right = spacingString;
        break;
      case WatermarkAnchor.CenterLeft:
        styles.top = '50%';
        styles.left = spacingString;
        styles.transform = 'translateY(-50%)';
        break;
      case WatermarkAnchor.Center:
        styles.top = '50%';
        styles.left = '50%';
        styles.transform = 'translate(-50%, -50%)';
        break;
      case WatermarkAnchor.CenterRight:
        styles.top = '50%';
        styles.right = spacingString;
        styles.transform = 'translateY(-50%)';
        break;
      case WatermarkAnchor.BottomLeft:
        styles.bottom = spacingString;
        styles.left = spacingString;
        break;
      case WatermarkAnchor.BottomCenter:
        styles.bottom = spacingString;
        styles.left = '50%';
        styles.transform = 'translateX(-50%)';
        break;
      case WatermarkAnchor.BottomRight:
        styles.bottom = spacingString;
        styles.right = spacingString;
        break;
    }
    return styles;
  };

  return (
    <div
      className="w-full bg-surface rounded-md relative overflow-hidden border border-surface"
      style={{ aspectRatio: imageAspectRatio }}
    >
      <div className="absolute inset-0 flex items-center justify-center">
        <Text variant={TextVariants.label}>{t('export.watermark.previewText')}</Text>
      </div>
      {watermarkPath && (
        <div style={getPositionStyles()}>
          <div
            className="w-full bg-accent/50 border-2 border-dashed border-accent rounded-xs flex items-center justify-center"
            style={{ aspectRatio: watermarkImageAspectRatio }}
          >
            <span className="text-white text-[8px] font-bold">{t('export.watermark.logoText')}</span>
          </div>
        </div>
      )}
    </div>
  );
}

export default function ExportPanel({
  album = null,
  canPublishAlbum = true,
  exportState,
  multiSelectedPaths,
  selectedImage,
  setExportState,
  appSettings,
  onSettingsChange,
  rootPaths,
  isVisible = true,
  onClose,
}: ExportPanelProps) {
  const { t } = useTranslation();

  const resizeModeOptions = useMemo(
    () => [
      { label: t('export.resize.modes.longEdge'), value: 'longEdge' },
      { label: t('export.resize.modes.shortEdge'), value: 'shortEdge' },
      { label: t('export.resize.modes.width'), value: 'width' },
      { label: t('export.resize.modes.height'), value: 'height' },
    ],
    [t],
  );

  const borderBasisOptions = useMemo(
    () => [
      { label: t('export.border.bases.longEdge'), value: BorderBasis.LongEdge },
      { label: t('export.border.bases.shortEdge'), value: BorderBasis.ShortEdge },
      { label: t('export.border.bases.eachEdge'), value: BorderBasis.EachEdge },
    ],
    [t],
  );

  const tiffBitDepthOptions = useMemo(
    () => [
      { label: t('export.file.tiffBitDepth8'), value: '8' },
      { label: t('export.file.tiffBitDepth16'), value: '16' },
    ],
    [t],
  );

  const {
    fileFormat,
    setFileFormat,
    jpegQuality,
    setJpegQuality,
    tiffBitDepth,
    setTiffBitDepth,
    dpi,
    setDpi,
    enableResize,
    setEnableResize,
    resizeMode,
    setResizeMode,
    resizeValue,
    setResizeValue,
    dontEnlarge,
    setDontEnlarge,
    enablePad,
    setEnablePad,
    padRatioWidth,
    setPadRatioWidth,
    padRatioHeight,
    setPadRatioHeight,
    padColor,
    setPadColor,
    enableBorder,
    setEnableBorder,
    borderBasis,
    setBorderBasis,
    borderHorizontalPercent,
    setBorderHorizontalPercent,
    borderVerticalPercent,
    setBorderVerticalPercent,
    borderColor,
    setBorderColor,
    keepMetadata,
    setKeepMetadata,
    preserveTimestamps,
    setPreserveTimestamps,
    stripGps,
    setStripGps,
    exportMasks,
    setExportMasks,
    filenameTemplate,
    setFilenameTemplate,
    enableWatermark,
    setEnableWatermark,
    watermarkPath,
    setWatermarkPath,
    watermarkAnchor,
    setWatermarkAnchor,
    watermarkScale,
    setWatermarkScale,
    watermarkSpacing,
    setWatermarkSpacing,
    watermarkOpacity,
    setWatermarkOpacity,
    preserveFolders,
    setPreserveFolders,
    exportToSourceFolder,
    setExportToSourceFolder,
    subfolder,
    setSubfolder,
    destinationFolder,
    setDestinationFolder,
    handleApplyPreset,
    currentSettingsObject,
  } = useExportSettings();

  const adjustmentsRef = useRef(useEditorStore.getState().adjustments);

  const [isAdvancedExpanded, setIsAdvancedExpanded] = useState(false);

  // The settings are shared by every Export panel: the first one shown restores the last used.
  useEffect(() => {
    const { hasRestoredLastUsed, markLastUsedRestored, setSelectedPresetId } = useExportStore.getState();
    if (hasRestoredLastUsed || appSettings === null || !isVisible) return;
    markLastUsedRestored();
    const presets = appSettings.exportPresets ?? [];
    const lastUsed = presets.find((p) => p.id === LAST_USED_EXPORT_PRESET_ID);
    if (lastUsed) {
      handleApplyPreset(lastUsed);
      // Names the saved preset the restored settings equal, so it shows as loaded.
      const restored = exportSettingsOfPreset(lastUsed);
      const matching = presets.find((p) => p.id !== LAST_USED_EXPORT_PRESET_ID && !differsFromPreset(restored, p));
      if (matching) setSelectedPresetId(matching.id);
    }
  }, [appSettings, handleApplyPreset, isVisible]);

  const saveLastUsedPreset = useCallback(
    (exportPath: string) => {
      if (!appSettings) return;
      const lastUsedPreset: ExportPreset = {
        ...currentSettingsObject,
        id: LAST_USED_EXPORT_PRESET_ID,
        name: LAST_USED_EXPORT_PRESET_ID,
        lastExportPath: exportPath,
      };
      const updatedPresets = [
        ...(appSettings.exportPresets ?? []).filter((p) => p.id !== LAST_USED_EXPORT_PRESET_ID),
        lastUsedPreset,
      ];
      onSettingsChange({ ...appSettings, exportPresets: updatedPresets });
    },
    [appSettings, currentSettingsObject, onSettingsChange],
  );

  const padRatioWidthField = useParsedTextField(padRatioWidth, setPadRatioWidth, parseRatio);
  const padRatioHeightField = useParsedTextField(padRatioHeight, setPadRatioHeight, parseRatio);
  const padColorField = useParsedTextField(padColor, setPadColor, normalizeHexColor);

  const padRatioWidthValue = padRatioWidthField.parsed;
  const padRatioHeightValue = padRatioHeightField.parsed;
  const isPadValid = !enablePad || (padRatioWidthValue !== null && padRatioHeightValue !== null);
  const padSettings =
    enablePad && padRatioWidthValue !== null && padRatioHeightValue !== null
      ? { ratioWidth: padRatioWidthValue, ratioHeight: padRatioHeightValue, color: padColor }
      : null;

  const dpiField = useParsedTextField(dpi, setDpi, parseDpi);

  const borderHorizontalField = useParsedTextField(borderHorizontalPercent, setBorderHorizontalPercent, parsePercent);
  const borderVerticalField = useParsedTextField(borderVerticalPercent, setBorderVerticalPercent, parsePercent);
  const borderColorField = useParsedTextField(borderColor, setBorderColor, normalizeHexColor);

  const borderHorizontalValue = borderHorizontalField.parsed;
  const borderVerticalValue = borderVerticalField.parsed;
  const isBorderValid = !enableBorder || (borderHorizontalValue !== null && borderVerticalValue !== null);
  const borderSettings =
    enableBorder && borderHorizontalValue !== null && borderVerticalValue !== null
      ? {
          basis: borderBasis,
          horizontalPercent: borderHorizontalValue,
          verticalPercent: borderVerticalValue,
          color: borderColor,
        }
      : null;

  const [estimatedSize, setEstimatedSize] = useState<number | null>(null);
  const [isEstimating, setIsEstimating] = useState<boolean>(false);
  const [watermarkImageAspectRatio, setWatermarkImageAspectRatio] = useState(1);
  const [imageAspectRatio, setImageAspectRatio] = useState(16 / 9);
  const { defaultCustomTexts, rememberCustomTexts } = useFilenameTemplates();
  // Null until typed or loaded: then the template's saved texts, else the last ones used.
  const customTexts = useExportStore((state) => state.customTexts);
  const setCustomTexts = useExportStore((state) => state.setCustomTexts);
  const [conflictPrompt, setConflictPrompt] = useState<{ conflict: ExportConflict; remainingAfter: number } | null>(
    null,
  );
  const conflictAnswerRef = useRef<((answer: ConflictAnswer | null) => void) | null>(null);
  const osPlatform = useOsPlatform();
  const isAndroid = osPlatform === 'android';
  // Android always exports to Downloads, so a saved folder applies elsewhere only.
  const savedDestination = isAndroid ? '' : destinationFolder;

  const { status, progress, errorMessage, isUploading } = exportState;
  const isExporting = [Status.Exporting, Status.Cancelling].includes(status);
  const isCancelling = status === Status.Cancelling;
  const isLibraryContext = !!onClose;

  // The Original format copies files instead of rendering them (not on Android, which saves renders
  // to Downloads).
  const isCopyingOriginals = fileFormat === FileFormats.Original && !isAndroid;

  // Develop exports only the photo being edited; the Library exports its selection or an album.
  const sourcePaths = useMemo(() => {
    if (album) return album.images;
    if (isLibraryContext) return multiSelectedPaths;
    return selectedImage ? [selectedImage.path] : [];
  }, [album, isLibraryContext, multiSelectedPaths, selectedImage]);
  // Original copies each original once, so it skips virtual copies.
  const pathsToExport = useMemo(
    () => (isCopyingOriginals ? sourcePaths.filter((path) => !path.includes('?vc=')) : sourcePaths),
    [isCopyingOriginals, sourcePaths],
  );
  const numImages = pathsToExport.length;
  const skippedVirtualCopies = sourcePaths.length - numImages;
  const shownCustomTexts = customTexts ?? defaultCustomTexts(filenameTemplate);
  const filenameTexts = textsForTemplate(filenameTemplate, shownCustomTexts);
  const filenamePreview = useFilenameTemplatePreview(
    isVisible ? (pathsToExport[0] ?? null) : null,
    filenameTemplate,
    filenameTexts,
  );

  useEffect(() => {
    const fetchDims = async () => {
      if (!enableWatermark || numImages === 0 || !isVisible) return;
      if (!isLibraryContext && selectedImage && selectedImage.width && selectedImage.height) {
        setImageAspectRatio(selectedImage.width / selectedImage.height);
        return;
      }
      try {
        const dims: any = await invoke('get_image_dimensions', { path: pathsToExport[0] });
        if (dims.width > 0 && dims.height > 0) setImageAspectRatio(dims.width / dims.height);
      } catch {
        setImageAspectRatio(3 / 2);
      }
    };
    fetchDims();
  }, [pathsToExport, isLibraryContext, selectedImage, enableWatermark, numImages, isVisible]);

  useEffect(() => {
    const fetchWatermarkDimensions = async () => {
      if (!watermarkPath) {
        setWatermarkImageAspectRatio(1);
        return;
      }
      try {
        const dimensions: { width: number; height: number } = await invoke('get_image_dimensions', {
          path: watermarkPath,
        });
        setWatermarkImageAspectRatio(dimensions.height > 0 ? dimensions.width / dimensions.height : 1);
      } catch (error) {
        setWatermarkImageAspectRatio(1);
      }
    };
    fetchWatermarkDimensions();
  }, [watermarkPath]);

  const anchorOptions = useMemo(
    () => [
      { label: t('export.watermark.anchors.topLeft'), value: WatermarkAnchor.TopLeft },
      { label: t('export.watermark.anchors.topCenter'), value: WatermarkAnchor.TopCenter },
      { label: t('export.watermark.anchors.topRight'), value: WatermarkAnchor.TopRight },
      { label: t('export.watermark.anchors.centerLeft'), value: WatermarkAnchor.CenterLeft },
      { label: t('export.watermark.anchors.center'), value: WatermarkAnchor.Center },
      { label: t('export.watermark.anchors.centerRight'), value: WatermarkAnchor.CenterRight },
      { label: t('export.watermark.anchors.bottomLeft'), value: WatermarkAnchor.BottomLeft },
      { label: t('export.watermark.anchors.bottomCenter'), value: WatermarkAnchor.BottomCenter },
      { label: t('export.watermark.anchors.bottomRight'), value: WatermarkAnchor.BottomRight },
    ],
    [t],
  );

  const debouncedEstimateSize = useMemo(
    () =>
      debounce(async (paths, currentAdj, currentPath, exportSettings, format) => {
        if (paths.length === 0 || !isVisible) {
          setEstimatedSize(null);
          return;
        }
        setIsEstimating(true);
        try {
          const size: number = await invoke(Invokes.EstimateExportSizes, {
            paths,
            exportSettings,
            outputFormat: format,
            currentEditPath: currentPath || null,
            currentEditAdjustments: currentAdj || null,
          });
          setEstimatedSize(size);
        } catch (err) {
          setEstimatedSize(null);
        } finally {
          setIsEstimating(false);
        }
      }, 500),
    [isVisible],
  );

  useEffect(() => {
    const exportSettings: ExportSettings = {
      filenameTemplate,
      jpegQuality,
      tiffBitDepth,
      keepMetadata,
      inheritAllExif: keepMetadata && carriesSourceExif(fileFormat),
      preserveTimestamps,
      preserveFolders,
      exportToSourceFolder,
      subfolder,
      resize: enableResize ? { mode: resizeMode, value: resizeValue, dontEnlarge } : null,
      border: borderSettings,
      pad: padSettings,
      stripGps,
      exportMasks: !isLibraryContext ? exportMasks : undefined,
      watermark:
        enableWatermark && watermarkPath
          ? {
              path: watermarkPath,
              anchor: watermarkAnchor,
              scale: watermarkScale,
              spacing: watermarkSpacing,
              opacity: watermarkOpacity,
            }
          : null,
      dpi,
    };
    const format = FILE_FORMATS.find((f: FileFormat) => f.id === fileFormat)?.extensions[0] || 'jpeg';
    // Copies are not rendered, so there is nothing to estimate.
    const pathsToEstimate = isCopyingOriginals ? [] : pathsToExport;
    const runEstimate = () =>
      debouncedEstimateSize(pathsToEstimate, adjustmentsRef.current, selectedImage?.path, exportSettings, format);

    runEstimate();
    const unsubscribe = useEditorStore.subscribe((state) => {
      adjustmentsRef.current = state.adjustments;
      runEstimate();
    });

    return () => {
      unsubscribe();
      debouncedEstimateSize.cancel();
    };
  }, [
    pathsToExport,
    isCopyingOriginals,
    selectedImage?.path,
    fileFormat,
    jpegQuality,
    tiffBitDepth,
    enableResize,
    resizeMode,
    resizeValue,
    dontEnlarge,
    enablePad,
    padRatioWidthField.text,
    padRatioHeightField.text,
    padColor,
    enableBorder,
    borderBasis,
    borderHorizontalField.text,
    borderVerticalField.text,
    borderColor,
    dpi,
    keepMetadata,
    preserveTimestamps,
    stripGps,
    filenameTemplate,
    enableWatermark,
    watermarkPath,
    watermarkAnchor,
    watermarkScale,
    watermarkSpacing,
    watermarkOpacity,
    debouncedEstimateSize,
    exportMasks,
    preserveFolders,
    exportToSourceFolder,
    subfolder,
    isLibraryContext,
  ]);

  const answerConflict = (answer: ConflictAnswer | null) => {
    const resolve = conflictAnswerRef.current;
    conflictAnswerRef.current = null;
    resolve?.(answer);
  };

  /** Asks about each existing file in turn; `null` when the user cancels the export. */
  const resolveExportConflicts = async (
    conflicts: ExportConflict[],
  ): Promise<Record<string, ExportConflictResolution> | null> => {
    const resolutions: Record<string, ExportConflictResolution> = {};
    try {
      for (let index = 0; index < conflicts.length; index++) {
        const answer = await new Promise<ConflictAnswer | null>((resolve) => {
          conflictAnswerRef.current = resolve;
          setConflictPrompt({ conflict: conflicts[index], remainingAfter: conflicts.length - index - 1 });
        });
        if (!answer) return null;
        const decided = answer.applyToAll ? conflicts.slice(index) : [conflicts[index]];
        decided.forEach((conflict) => (resolutions[conflict.outputPath] = answer.resolution));
        if (answer.applyToAll) break;
      }
      return resolutions;
    } finally {
      setConflictPrompt(null);
    }
  };

  /** Copy Originals: each original file unchanged into a chosen folder, named and placed as an export. */
  const copyOriginals = async (exportSettings: ExportSettings, lastExportPath: string | undefined) => {
    const outputFolder =
      savedDestination ||
      ((await open({
        title: t('export.original.selectFolderTitle', { count: numImages }),
        directory: true,
        defaultPath: lastExportPath ?? undefined,
      })) as string | null);
    if (!outputFolder) return;
    saveLastUsedPreset(outputFolder);

    const destination = {
      paths: pathsToExport,
      outputFolderOrFile: outputFolder,
      isExplicitFilePath: false,
      baseOriginFolders: rootPaths,
      exportSettings,
      outputFormat: null,
    };
    const conflicts = await invoke<ExportConflict[]>(Invokes.FindExportConflicts, destination);
    const conflictResolutions = conflicts.length > 0 ? await resolveExportConflicts(conflicts) : {};
    if (!conflictResolutions) return;

    setExportState({ status: Status.Exporting, progress: { current: 0, total: numImages }, errorMessage: '' });
    await invoke(Invokes.CopyOriginals, {
      paths: pathsToExport,
      outputFolder,
      baseOriginFolders: rootPaths,
      exportSettings,
      conflictResolutions,
    });
  };

  /** The settings an export (or a published album) writes with, named by `template`. */
  const buildExportSettings = (template: string): ExportSettings => ({
    filenameTemplate: template,
    filenameTexts: filenameTexts ?? [],
    filenameSuffix: getEnabledExportSuffix(appSettings),
    jpegQuality,
    tiffBitDepth,
    keepMetadata,
    inheritAllExif: keepMetadata && carriesSourceExif(fileFormat),
    preserveTimestamps,
    preserveFolders,
    exportToSourceFolder,
    subfolder,
    resize: enableResize ? { mode: resizeMode, value: resizeValue, dontEnlarge } : null,
    border: borderSettings,
    pad: padSettings,
    stripGps,
    exportMasks: !isLibraryContext ? exportMasks : undefined,
    watermark:
      enableWatermark && watermarkPath
        ? {
            path: watermarkPath,
            anchor: watermarkAnchor,
            scale: watermarkScale,
            spacing: watermarkSpacing,
            opacity: watermarkOpacity,
          }
        : null,
    dpi,
  });

  const publishedAlbum = album && canPublishAlbum && !isAndroid ? album : null;
  const isLut = fileFormat === FileFormats.Cube;
  // A photo is rendered (sizing, watermark, metadata, masks apply); a LUT or an Original is not.
  const rendersImage = !isLut && fileFormat !== FileFormats.Original;
  // Why the panel's settings cannot be published, or `null`.
  const publishSettingsProblem = !rendersImage
    ? t('export.publish.needsRenderedFormat')
    : !isPadValid || !isBorderValid
      ? t('export.publish.invalidSettings')
      : null;
  const publishing = useAlbumPublishing({
    album: publishedAlbum,
    rootPaths,
    currentSettings: () => ({
      exportSettings: buildExportSettings(filenameTemplate.trim()),
      outputFormat: FILE_FORMATS.find((format) => format.id === fileFormat)?.extensions[0] ?? 'jpeg',
    }),
    isShown: isVisible,
    canSaveSettings: publishSettingsProblem === null,
    setExportState,
  });
  // A published album's main button publishes it (one-off exports go through a selection, as in LrC).
  const isPublishedAlbum = publishing.settings !== null;
  const photosToPublish = publishing.plan ? publishing.plan.new.length + publishing.plan.changed.length : 0;

  const handleExport = async () => {
    if (numImages === 0 || isExporting) return;

    let finalFilenameTemplate = filenameTemplate.trim();
    if (numImages > 1 && !isUniqueFilenameTemplate(finalFilenameTemplate)) {
      finalFilenameTemplate = `${finalFilenameTemplate}_{sequence}`;
      setFilenameTemplate(finalFilenameTemplate);
    }
    rememberCustomTexts(filenameTexts);
    const filenameSuffix = getEnabledExportSuffix(appSettings);
    const exportSettings = buildExportSettings(finalFilenameTemplate);
    const lastExportPath = appSettings?.exportPresets?.find((p) => p.id === LAST_USED_EXPORT_PRESET_ID)?.lastExportPath;

    try {
      if (isCopyingOriginals) {
        await copyOriginals({ ...exportSettings, exportToSourceFolder: false }, lastExportPath);
        return;
      }
      const selectedFormat: any = FILE_FORMATS.find((f) => f.id === fileFormat);

      let outputFolderOrFile = '';
      const shouldChooseOutputFile = !exportToSourceFolder && !savedDestination && numImages === 1 && !preserveFolders;
      if (exportToSourceFolder) {
        outputFolderOrFile = '';
      } else if (savedDestination) {
        outputFolderOrFile = savedDestination;
      } else if (shouldChooseOutputFile) {
        // The name the template gives the photo, as a batch export would (`naming.rs`).
        const { stem } = await invoke<FilenameTemplatePreview>(Invokes.PreviewFilenameTemplate, {
          path: pathsToExport[0],
          template: finalFilenameTemplate,
          texts: filenameTexts,
        });
        // A virtual copy exported on its own is the first copy, as in a batch (Rust `virtual_copy_numbers`).
        const copySuffix = pathsToExport[0].includes('?vc=') ? '_VC01' : '';
        const suggestedName = `${stem}${copySuffix}${filenameSuffix || ''}`;
        const outputFileName = `${suggestedName}.${selectedFormat.extensions[0]}`;

        outputFolderOrFile = isAndroid
          ? outputFileName
          : ((await save({
              title: t('export.dialog.saveEditedImageTitle'),
              defaultPath: lastExportPath ? `${lastExportPath}/${outputFileName}` : outputFileName,
              filters: [
                { name: selectedFormat.name, extensions: selectedFormat.extensions },
                ...FILE_FORMATS.filter((f: FileFormat) => f.id !== fileFormat && f.extensions.length > 0).map(
                  (f: FileFormat) => ({ name: f.name, extensions: f.extensions }),
                ),
              ],
            })) as string);
      } else {
        outputFolderOrFile = isAndroid
          ? ''
          : ((await open({
              title: t('export.dialog.selectFolderTitle', { count: numImages }),
              directory: true,
              defaultPath: lastExportPath ?? undefined,
            })) as string);
      }

      if (isAndroid || exportToSourceFolder || outputFolderOrFile) {
        if (!isAndroid && !exportToSourceFolder) {
          const dir = shouldChooseOutputFile
            ? outputFolderOrFile.substring(
                0,
                Math.max(outputFolderOrFile.lastIndexOf('/'), outputFolderOrFile.lastIndexOf('\\')),
              )
            : outputFolderOrFile;
          if (dir) saveLastUsedPreset(dir);
        }

        const destination = {
          paths: pathsToExport,
          outputFolderOrFile: outputFolderOrFile,
          isExplicitFilePath: shouldChooseOutputFile,
          baseOriginFolders: rootPaths,
          exportSettings,
          outputFormat: selectedFormat.extensions[0],
        };
        // The save dialog already asked about a chosen file; a folder export asks here, before writing anything.
        const conflicts = shouldChooseOutputFile
          ? []
          : await invoke<ExportConflict[]>(Invokes.FindExportConflicts, destination);
        const conflictResolutions = conflicts.length > 0 ? await resolveExportConflicts(conflicts) : {};
        if (!conflictResolutions) return;

        setExportState({ status: Status.Exporting, progress: { current: 0, total: numImages }, errorMessage: '' });
        await invoke(Invokes.ExportImages, {
          ...destination,
          trackCreatedImages: true,
          currentEditPath: selectedImage?.path || null,
          currentEditAdjustments: adjustmentsRef.current || null,
          conflictResolutions,
        });
      }
    } catch (error) {
      setExportState({
        errorMessage: typeof error === 'string' ? error : t('export.status.failed'),
        progress,
        status: Status.Error,
      });
    }
  };

  const handleCancel = async () => {
    setExportState((current: ExportState) =>
      current.status === Status.Exporting ? { status: Status.Cancelling } : {},
    );
    try {
      await invoke(Invokes.CancelExport);
    } catch (error) {
      console.error('Failed to cancel:', error);
      setExportState((current: ExportState) =>
        current.status === Status.Cancelling ? { status: Status.Exporting } : {},
      );
    }
  };

  // Android offers no Original (a preset from another device may still set it).
  const isFormatAvailable = fileFormat !== FileFormats.Original || !isAndroid;
  const canExport = numImages > 0 && isFormatAvailable && (isCopyingOriginals || (isPadValid && isBorderValid));
  const formatChoices = isAndroid ? FILE_FORMATS.filter((format) => format.id !== FileFormats.Original) : FILE_FORMATS;
  const itemLabel = isLut ? t('export.labels.lut') : t('export.labels.image');
  const itemLabelPlural = isLut ? t('export.labels.lut_plural') : t('export.labels.image_plural');
  // A copy keeps its original's extension as written (Rust `planned_output_paths`).
  const previewExtension = isCopyingOriginals
    ? (pathsToExport[0]?.split('?')[0].split('.').pop() ?? '')
    : (FILE_FORMATS.find((format) => format.id === fileFormat)?.extensions[0] ?? fileFormat);

  // Where files go, like LrC's Export To. Copies are never written beside their originals.
  const destinationMode: DestinationMode =
    exportToSourceFolder && !isCopyingOriginals ? 'source' : savedDestination ? 'folder' : 'ask';
  const destinationOptions: Array<{ label: string; value: DestinationMode }> = [
    // Android writes to Downloads; there is no folder to choose.
    ...(isAndroid
      ? [{ label: t('export.destination.downloads'), value: 'ask' as DestinationMode }]
      : [
          { label: t('export.destination.chooseAtExport'), value: 'ask' as DestinationMode },
          { label: t('export.destination.specificFolder'), value: 'folder' as DestinationMode },
        ]),
    ...(isCopyingOriginals
      ? []
      : [{ label: t('export.advanced.exportToSourceFolder'), value: 'source' as DestinationMode }]),
  ];

  const chooseDestinationFolder = async () => {
    const lastExportPath = appSettings?.exportPresets?.find((p) => p.id === LAST_USED_EXPORT_PRESET_ID)?.lastExportPath;
    const folder = (await open({
      title: t('export.destination.chooseFolderTitle'),
      directory: true,
      defaultPath: destinationFolder || lastExportPath || undefined,
    })) as string | null;
    if (!folder) return;
    setDestinationFolder(folder);
    setExportToSourceFolder(false);
  };

  const handleDestinationModeChange = (mode: DestinationMode) => {
    if (mode === 'folder') {
      void chooseDestinationFolder();
      return;
    }
    setDestinationFolder('');
    setExportToSourceFolder(mode === 'source');
    if (mode === 'source') setPreserveFolders(false);
  };

  const destinationSection = (
    <Section title={t('export.sections.destination')}>
      <Dropdown
        options={destinationOptions}
        value={destinationMode}
        onChange={handleDestinationModeChange}
        disabled={isExporting}
        className="w-full"
      />
      {destinationMode === 'folder' && (
        <div className="flex items-center gap-2">
          <Text variant={TextVariants.small} className="flex-1 min-w-0 truncate font-mono" title={destinationFolder}>
            {destinationFolder}
          </Text>
          <button
            className="shrink-0 px-2 py-1 rounded-md bg-surface hover:bg-card-active disabled:opacity-50"
            disabled={isExporting}
            onClick={() => void chooseDestinationFolder()}
          >
            <Text variant={TextVariants.small}>{t('export.destination.choose')}</Text>
          </button>
        </div>
      )}
      {destinationMode === 'source' && (
        <div className="flex items-center gap-3 compact:gap-2 pl-2 border-l-2 border-surface">
          <Text variant={TextVariants.label} className="whitespace-nowrap min-w-[70px]">
            {t('export.destination.subfolder')}
          </Text>
          <input
            className="w-full bg-surface border border-transparent rounded-md px-3 py-2 text-sm text-text-primary focus:outline-hidden truncate"
            disabled={isExporting}
            onChange={(e) => setSubfolder(e.target.value)}
            type="text"
            value={subfolder}
            placeholder={t('export.destination.subfolderPlaceholder')}
          />
        </div>
      )}
    </Section>
  );

  const fileNamingEditor = (
    <>
      <FilenameTemplateEditor
        customTexts={shownCustomTexts}
        disabled={isExporting}
        errors={filenamePreview?.errors}
        isNarrow
        label={t('modals.renameFile.fileNamingTemplate')}
        onCustomTextsChange={setCustomTexts}
        onTemplateChange={setFilenameTemplate}
        template={filenameTemplate}
      />
      {filenamePreview?.stem && (
        <Text variant={TextVariants.small} className="mt-2 font-mono break-all">
          {`${t('modals.renameFile.preview')}: ${filenamePreview.stem}${getEnabledExportSuffix(appSettings) ?? ''}.${previewExtension}`}
        </Text>
      )}
    </>
  );

  return (
    <div className={onClose ? 'h-full bg-bg-secondary rounded-lg flex flex-col' : 'flex flex-col h-full'}>
      <PanelHeader
        title={album ? t('export.album.title', { album: album.name }) : t('export.title')}
        actions={
          onClose && (
            <button
              onClick={onClose}
              className="p-1 rounded-md text-text-secondary hover:bg-surface hover:text-text-primary"
            >
              <X size={20} />
            </button>
          )
        }
      />
      <div className="grow overflow-y-auto p-4 compact:p-2.5 section-stack">
        {sourcePaths.length > 0 ? (
          <>
            {isLibraryContext && <ExportScopeSwitch disabled={isExporting} />}

            {publishedAlbum && (
              <Section title={t('export.publish.title')}>
                <AlbumPublishSection
                  publishing={publishing}
                  isExporting={isExporting}
                  settingsProblem={publishSettingsProblem}
                />
              </Section>
            )}

            <div className={isExporting ? 'opacity-50 pointer-events-none' : ''}>
              <ExportPresetBar
                appSettings={appSettings}
                onSettingsChange={onSettingsChange}
                currentSettings={currentSettingsObject}
                onApplyPreset={handleApplyPreset}
              />
            </div>

            {/* A published album goes where its Publish block says; Destination is for one-off exports. */}
            {!isPublishedAlbum && destinationSection}

            <Section title={t('export.sections.fileSettings')}>
              <div className="grid grid-cols-3 gap-2">
                {formatChoices.map((format: FileFormat) => (
                  <button
                    className={`px-2 py-1.5 rounded-md transition-colors ${fileFormat === format.id ? 'bg-accent' : 'bg-surface hover:bg-card-active'} disabled:opacity-50`}
                    disabled={isExporting}
                    key={format.id}
                    onClick={() => setFileFormat(format.id)}
                  >
                    <Text color={fileFormat === format.id ? TextColors.button : TextColors.secondary}>
                      {format.name}
                    </Text>
                  </button>
                ))}
              </div>
              {[FileFormats.Jpeg, FileFormats.Webp, FileFormats.Jxl].includes(fileFormat as FileFormats) && (
                <div className={isExporting ? 'opacity-50 pointer-events-none' : ''}>
                  <Slider
                    defaultValue={90}
                    label={
                      fileFormat === FileFormats.Jxl && jpegQuality === 100
                        ? t('export.file.qualityLossless')
                        : t('export.file.quality')
                    }
                    max={100}
                    min={1}
                    onChange={(e) => setJpegQuality(Number(e.target.value))}
                    step={1}
                    value={jpegQuality}
                    fillOrigin="min"
                  />
                </div>
              )}
              {fileFormat === FileFormats.Tiff && (
                <div className={isExporting ? 'opacity-50 pointer-events-none' : ''}>
                  <Text variant={TextVariants.label} className="mb-1">
                    {t('export.file.tiffBitDepth')}
                  </Text>
                  <Dropdown
                    options={tiffBitDepthOptions}
                    value={String(tiffBitDepth)}
                    onChange={(value) => setTiffBitDepth(Number(value) as TiffBitDepth)}
                    disabled={isExporting}
                    className="w-full"
                  />
                </div>
              )}
              {isCopyingOriginals && skippedVirtualCopies > 0 && (
                <Text variant={TextVariants.small}>
                  {t('export.original.skippedVirtualCopies', { count: skippedVirtualCopies })}
                </Text>
              )}
            </Section>

            <Section title={t('export.sections.fileNaming')}>{fileNamingEditor}</Section>

            {rendersImage && (
              <>
                <Section title={t('export.sections.imageSizing')}>
                  <Switch
                    label={t('export.border.addBorder')}
                    checked={enableBorder}
                    onChange={setEnableBorder}
                    disabled={isExporting}
                    trackClassName="bg-surface"
                  />
                  {enableBorder && (
                    <div className="space-y-4 compact:space-y-2 pl-2 border-l-2 border-surface">
                      <div>
                        <Text variant={TextVariants.label} className="mb-2 block">
                          {t('export.border.basis')}
                        </Text>
                        <Dropdown
                          options={borderBasisOptions}
                          value={borderBasis}
                          onChange={setBorderBasis}
                          disabled={isExporting}
                          className="w-full"
                        />
                      </div>
                      <div className="flex items-center gap-2">
                        <Text variant={TextVariants.label} className="flex-1">
                          {t('export.border.leftRight')}
                        </Text>
                        <ValidatedNumberInput
                          ariaLabel={t('export.border.leftRight')}
                          disabled={isExporting}
                          field={borderHorizontalField}
                          max={MAX_BORDER_PERCENT}
                        />
                        <Text variant={TextVariants.label}>{t('export.border.percent')}</Text>
                      </div>
                      <div className="flex items-center gap-2">
                        <Text variant={TextVariants.label} className="flex-1">
                          {t('export.border.topBottom')}
                        </Text>
                        <ValidatedNumberInput
                          ariaLabel={t('export.border.topBottom')}
                          disabled={isExporting}
                          field={borderVerticalField}
                          max={MAX_BORDER_PERCENT}
                        />
                        <Text variant={TextVariants.label}>{t('export.border.percent')}</Text>
                      </div>
                      {!isBorderValid && (
                        <Text variant={TextVariants.label} className="text-red-500">
                          {t('export.border.invalidPercent')}
                        </Text>
                      )}
                      <ColorField
                        color={borderColor}
                        disabled={isExporting}
                        field={borderColorField}
                        label={t('export.border.color')}
                        onColorChange={setBorderColor}
                      />
                    </div>
                  )}
                  <Switch
                    label={t('export.pad.padToAspectRatio')}
                    checked={enablePad}
                    onChange={setEnablePad}
                    disabled={isExporting}
                    trackClassName="bg-surface"
                  />
                  {enablePad && (
                    <div className="space-y-4 compact:space-y-2 pl-2 border-l-2 border-surface">
                      <div className="flex items-center gap-2">
                        <Text variant={TextVariants.label} className="flex-1">
                          {t('export.pad.aspectRatio')}
                        </Text>
                        <ValidatedNumberInput
                          ariaLabel={t('export.pad.ratioWidth')}
                          disabled={isExporting}
                          field={padRatioWidthField}
                        />
                        <Text variant={TextVariants.label}>:</Text>
                        <ValidatedNumberInput
                          ariaLabel={t('export.pad.ratioHeight')}
                          disabled={isExporting}
                          field={padRatioHeightField}
                        />
                      </div>
                      {!isPadValid && (
                        <Text variant={TextVariants.label} className="text-red-500">
                          {t('export.pad.invalidRatio')}
                        </Text>
                      )}
                      <ColorField
                        color={padColor}
                        disabled={isExporting}
                        field={padColorField}
                        label={t('export.pad.backgroundColor')}
                        onColorChange={setPadColor}
                      />
                    </div>
                  )}
                  <Switch
                    label={t('export.resize.resizeToFit')}
                    checked={enableResize}
                    onChange={setEnableResize}
                    disabled={isExporting}
                    trackClassName="bg-surface"
                  />
                  {enableResize && (
                    <div className="space-y-4 compact:space-y-2 pl-2 border-l-2 border-surface">
                      <div className="flex items-center gap-2">
                        <Dropdown
                          options={resizeModeOptions}
                          value={resizeMode}
                          onChange={setResizeMode}
                          disabled={isExporting}
                          className="w-full"
                        />
                        <input
                          className="w-24 bg-surface text-center rounded-md p-2 border border-surface focus:border-accent focus:ring-accent text-text-secondary focus:text-text-primary"
                          disabled={isExporting}
                          min="1"
                          onChange={(e) => setResizeValue(parseInt(e?.target?.value))}
                          type="number"
                          value={resizeValue}
                        />
                        <Text variant={TextVariants.label}>{t('export.resize.pixels')}</Text>
                      </div>
                      <Switch
                        checked={dontEnlarge}
                        disabled={isExporting}
                        label={t('export.resize.dontEnlarge')}
                        onChange={setDontEnlarge}
                        trackClassName="bg-surface"
                      />
                    </div>
                  )}
                </Section>

                <Section title={t('export.sections.watermark')}>
                  <Switch
                    label={t('export.watermark.addWatermark')}
                    checked={enableWatermark}
                    onChange={setEnableWatermark}
                    disabled={isExporting}
                    trackClassName="bg-surface"
                  />
                  {enableWatermark && (
                    <div className="space-y-4 compact:space-y-2 pl-2 border-l-2 border-surface">
                      <div className={isExporting ? 'opacity-50 pointer-events-none' : ''}>
                        <ImagePicker
                          label={t('export.watermark.watermarkImage')}
                          imageName={watermarkPath ? watermarkPath.split(/[\\/]/).pop() || null : null}
                          onImageSelect={setWatermarkPath}
                          onClear={() => setWatermarkPath(null)}
                        />
                      </div>
                      {watermarkPath && (
                        <>
                          <Dropdown
                            options={anchorOptions}
                            value={watermarkAnchor}
                            onChange={(val) => setWatermarkAnchor(val as WatermarkAnchor)}
                            disabled={isExporting}
                            className="w-full"
                          />
                          <div>
                            <Slider
                              label={t('export.watermark.scale')}
                              min={1}
                              max={50}
                              step={1}
                              value={watermarkScale}
                              onChange={(e) => setWatermarkScale(Number(e.target.value))}
                              disabled={isExporting}
                              defaultValue={10}
                            />
                            <Slider
                              label={t('export.watermark.spacing')}
                              min={0}
                              max={25}
                              step={1}
                              value={watermarkSpacing}
                              onChange={(e) => setWatermarkSpacing(Number(e.target.value))}
                              disabled={isExporting}
                              defaultValue={5}
                            />
                            <Slider
                              label={t('export.watermark.opacity')}
                              min={0}
                              max={100}
                              step={1}
                              value={watermarkOpacity}
                              onChange={(e) => setWatermarkOpacity(Number(e.target.value))}
                              disabled={isExporting}
                              defaultValue={75}
                            />
                          </div>
                          <WatermarkPreview
                            imageAspectRatio={imageAspectRatio}
                            watermarkImageAspectRatio={watermarkImageAspectRatio}
                            watermarkPath={watermarkPath}
                            anchor={watermarkAnchor as WatermarkAnchor}
                            scale={watermarkScale}
                            spacing={watermarkSpacing}
                            opacity={watermarkOpacity}
                          />
                        </>
                      )}
                    </div>
                  )}
                </Section>
              </>
            )}

            <div>
              <Text variant={TextVariants.heading} className="mb-2 compact:text-sm">
                {t('export.sections.advanced')}
              </Text>
              <div className="bg-surface rounded-xl overflow-hidden">
                <button
                  onClick={() => setIsAdvancedExpanded(!isAdvancedExpanded)}
                  disabled={isExporting}
                  className="w-full flex items-center justify-between p-3.5 compact:p-2 hover:bg-card-active transition-colors"
                >
                  <Text
                    as="span"
                    variant={TextVariants.label}
                    color={TextColors.primary}
                    className="flex items-center gap-2"
                  >
                    <Settings size={16} /> {t('export.advanced.title')}
                  </Text>
                  <Text color={TextColors.secondary}>
                    {isAdvancedExpanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
                  </Text>
                </button>
                <AnimatePresence initial={false}>
                  {isAdvancedExpanded && (
                    <motion.div
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: 'auto', opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={{ duration: 0.25, ease: [0.4, 0, 0.2, 1] }}
                      className="overflow-hidden"
                    >
                      <div className="px-4 compact:px-3 pb-4 compact:pb-2.5 pt-2 border-t border-surface/50 flex flex-col gap-4 compact:gap-2">
                        <Switch
                          label={t('export.advanced.preserveFolders')}
                          checked={preserveFolders}
                          onChange={setPreserveFolders}
                          disabled={isExporting || destinationMode === 'source'}
                          trackClassName="bg-surface"
                        />
                        {fileFormat !== FileFormats.Cube && (
                          <>
                            {carriesSourceExif(fileFormat) && (
                              <>
                                <Switch
                                  checked={keepMetadata}
                                  disabled={isExporting}
                                  label={t('export.advanced.includeExifMetadata')}
                                  onChange={setKeepMetadata}
                                  trackClassName="bg-surface"
                                />
                                {keepMetadata && (
                                  <div className="pl-2 border-l-2 border-surface">
                                    <Switch
                                      checked={stripGps}
                                      disabled={isExporting}
                                      label={t('export.metadata.removeGps')}
                                      onChange={setStripGps}
                                      trackClassName="bg-surface"
                                    />
                                  </div>
                                )}
                              </>
                            )}
                            <Switch
                              checked={preserveTimestamps}
                              disabled={isExporting}
                              label={t('export.advanced.preserveTimestamps')}
                              onChange={setPreserveTimestamps}
                              trackClassName="bg-surface"
                            />
                            {!isLibraryContext && rendersImage && (
                              <Switch
                                label={t('export.advanced.exportMasks')}
                                checked={exportMasks}
                                onChange={setExportMasks}
                                disabled={isExporting}
                                trackClassName="bg-surface"
                              />
                            )}
                          </>
                        )}
                        {[FileFormats.Jpeg, FileFormats.Png, FileFormats.Tiff].includes(fileFormat as FileFormats) && (
                          <div className="flex items-center gap-2">
                            <Text variant={TextVariants.label} className="flex-1">
                              {t('export.file.resolution')}
                            </Text>
                            <ValidatedNumberInput
                              ariaLabel={t('export.file.resolution')}
                              disabled={isExporting}
                              field={dpiField}
                              max={MAX_EXPORT_DPI}
                            />
                            <Text variant={TextVariants.label}>{t('export.file.dpi')}</Text>
                          </div>
                        )}
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            </div>
          </>
        ) : (
          <Text
            variant={TextVariants.heading}
            color={TextColors.secondary}
            weight={TextWeights.normal}
            className="text-center mt-4"
          >
            {isLibraryContext ? t('export.status.noImagesSelected') : t('export.status.noImageSelected')}
          </Text>
        )}
      </div>

      <div className="p-4 compact:p-2.5 border-t border-surface shrink-0 space-y-2">
        <Text as="div" variant={TextVariants.small} color={TextColors.primary} className="text-center">
          {isPublishedAlbum ? null : isEstimating ? (
            <span className="italic">{t('export.status.estimatingSize')}</span>
          ) : estimatedSize !== null ? (
            <span>
              {numImages > 1
                ? t('export.status.estimatedTotalSize', { size: formatBytes(estimatedSize, t) }) ||
                  t('export.status.estimatedSize', { size: formatBytes(estimatedSize, t) })
                : t('export.status.estimatedSize', { size: formatBytes(estimatedSize, t) })}
              {numImages > 1 && ` (~${formatBytes(estimatedSize / numImages, t)})`}
            </span>
          ) : null}
        </Text>
        <Button
          className={`group rounded-md h-11 w-full flex items-center text-md font-bold! justify-center ${
            status === Status.Exporting
              ? 'bg-red-600/80 hover:bg-red-600 text-white'
              : status === Status.Cancelling
                ? 'bg-yellow-500/20 text-yellow-400 shadow-none'
                : status === Status.Success
                  ? 'bg-green-500/70 text-white shadow-none'
                  : status === Status.Error
                    ? 'bg-red-500/20 text-red-400 shadow-none'
                    : status === Status.Cancelled
                      ? 'bg-yellow-500/20 text-yellow-400 shadow-none'
                      : ''
          }`}
          disabled={isCancelling || (status !== Status.Exporting && !(isPublishedAlbum || canExport))}
          onClick={
            status === Status.Exporting
              ? handleCancel
              : isPublishedAlbum
                ? () => void publishing.publish(false)
                : handleExport
          }
          size="lg"
        >
          {status === Status.Exporting ? (
            <>
              <span className="flex items-center group-hover:hidden">
                <Loader size={18} className="animate-spin mr-2" />
                {isUploading
                  ? t('export.publish.uploadingProgress', { current: progress.current, total: progress.total })
                  : isPublishedAlbum
                    ? t('export.publish.publishingProgress', { current: progress.current, total: progress.total })
                    : isCopyingOriginals
                      ? t('export.original.copyingProgress', { current: progress.current, total: progress.total })
                      : progress.total > 1
                        ? t('export.status.exportingProgress', { current: progress.current, total: progress.total })
                        : t('export.status.exporting')}
              </span>
              <span className="hidden items-center group-hover:flex">
                <Ban size={18} className="mr-2" />
                {t('export.status.cancelExport')}
              </span>
            </>
          ) : status === Status.Cancelling ? (
            <>
              <Loader size={18} className="animate-spin mr-2" /> {t('export.status.cancelling')}
            </>
          ) : status === Status.Success ? (
            <>
              <CheckCircle size={18} className="mr-2" />{' '}
              {isPublishedAlbum ? t('export.publish.published') : t('export.status.success')}
            </>
          ) : status === Status.Error ? (
            <>
              <XCircle size={18} className="mr-2" /> {errorMessage || t('export.status.failed')}
            </>
          ) : status === Status.Cancelled ? (
            <>
              <Ban size={18} className="mr-2" /> {t('export.status.cancelled')}
            </>
          ) : isPublishedAlbum ? (
            <>
              <Upload size={18} className="mr-2" />{' '}
              {photosToPublish > 0
                ? t('export.publish.publishCount', { count: photosToPublish })
                : t('export.publish.publish')}
            </>
          ) : (
            <>
              <FileInput size={18} className="mr-2" />{' '}
              {isCopyingOriginals
                ? t('export.original.copyOriginals', { count: numImages })
                : numImages > 1
                  ? t('export.status.exportMultiple', { count: numImages, label: itemLabelPlural })
                  : t('export.status.exportSingle', { label: itemLabel })}
            </>
          )}
        </Button>
      </div>
      <ExportConflictModal
        conflict={conflictPrompt?.conflict ?? null}
        remainingAfter={conflictPrompt?.remainingAfter ?? 0}
        onCancel={() => answerConflict(null)}
        onChoose={(resolution, applyToAll) => answerConflict({ resolution, applyToAll })}
      />
    </div>
  );
}
