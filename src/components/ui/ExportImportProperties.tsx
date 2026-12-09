import { Progress } from './AppProperties';

export const EXPORT_TIMEOUT = 4000;
export const IMPORT_TIMEOUT = 5000;

export enum FileFormats {
  Jpeg = 'jpeg',
  Png = 'png',
  Tiff = 'tiff',
  Webp = 'webp',
  Jxl = 'jxl',
  Avif = 'avif',
  Cube = 'cube',
  /** No render: each original file is copied unchanged (Lightroom Classic's "Original"). */
  Original = 'original',
}

export const FILE_FORMATS: Array<FileFormat> = [
  { id: FileFormats.Jpeg, name: 'JPEG', extensions: ['jpg', 'jpeg'] },
  { id: FileFormats.Png, name: 'PNG', extensions: ['png'] },
  { id: FileFormats.Tiff, name: 'TIFF', extensions: ['tiff'] },
  { id: FileFormats.Webp, name: 'WebP', extensions: ['webp'] },
  { id: FileFormats.Jxl, name: 'JPEG XL', extensions: ['jxl'] },
  { id: FileFormats.Avif, name: 'AVIF', extensions: ['avif'] },
  { id: FileFormats.Cube, name: 'CUBE LUT', extensions: ['cube'] },
  // Each copy keeps its original's extension.
  { id: FileFormats.Original, name: 'Original', extensions: [] },
];

// A token that differs per photo, with or without a format, filters or a
// fallback (`{seq:4}`, `{original_filename|lower}`; see `naming.rs`).
const UNIQUE_FILENAME_TOKEN = /\{(?:filename|original_filename|original_filename_number|sequence|seq)[:|?}]/;

export const isUniqueFilenameTemplate = (template: string): boolean => UNIQUE_FILENAME_TOKEN.test(template);

export type TiffBitDepth = 8 | 16;

export const DEFAULT_EXPORT_DPI = 300;
export const MAX_EXPORT_DPI = 65535;

export interface ExportSettings {
  filenameTemplate: string | null;
  /** The Custom Texts for `{text}`, `{text2}`, `{text3}`. */
  filenameTexts?: Array<string>;
  filenameSuffix?: string | null;
  jpegQuality: number;
  tiffBitDepth: TiffBitDepth;
  keepMetadata: boolean;
  inheritAllExif?: boolean;
  preserveTimestamps: boolean;
  resize: {
    mode: string;
    value: number;
    dontEnlarge: boolean;
  } | null;
  border: {
    basis: BorderBasis;
    horizontalPercent: number;
    verticalPercent: number;
    color: string;
  } | null;
  pad: {
    ratioWidth: number;
    ratioHeight: number;
    color: string;
  } | null;
  stripGps: boolean;
  watermark: WatermarkSettings | null;
  exportMasks?: boolean;
  preserveFolders?: boolean;
  exportToSourceFolder?: boolean;
  subfolder?: string;
  dpi?: number;
}

export enum BorderBasis {
  LongEdge = 'longEdge',
  ShortEdge = 'shortEdge',
  EachEdge = 'eachEdge',
}

export enum WatermarkAnchor {
  TopLeft = 'topLeft',
  TopCenter = 'topCenter',
  TopRight = 'topRight',
  CenterLeft = 'centerLeft',
  Center = 'center',
  CenterRight = 'centerRight',
  BottomLeft = 'bottomLeft',
  BottomCenter = 'bottomCenter',
  BottomRight = 'bottomRight',
}

export interface WatermarkSettings {
  path: string;
  anchor: WatermarkAnchor;
  scale: number;
  spacing: number;
  opacity: number;
}

export interface ExportState {
  errorMessage: string;
  progress: Progress;
  status: Status;
}

/** What to do with an export whose file already exists (Rust `ExportConflictResolution`). */
export enum ExportConflictResolution {
  Overwrite = 'overwrite',
  Skip = 'skip',
  Rename = 'rename',
}

/** An existing file a planned export would replace (Rust `ExportConflict`). */
export interface ExportConflict {
  sourcePath: string;
  outputPath: string;
}

/** Rust `PublishSettings`: where and how a published album writes (Plan item 77). */
export interface PublishSettings {
  destination: string;
  exportSettings: ExportSettings;
  outputFormat: string;
}

/** Rust `PublishPlan`: photos are album paths, files are relative to the destination. */
export interface PublishPlan {
  new: Array<string>;
  changed: Array<string>;
  unchanged: number;
  toDelete: Array<string>;
  conflicts: Array<string>;
  missing: Array<string>;
}

/** Rust `AlbumPublished`, sent once a Publish has updated its record. */
export interface AlbumPublished {
  albumId: string;
  written: number;
  deleted: number;
  error: string | null;
}

export interface FileFormat {
  extensions: Array<string>;
  id: string;
  name: string;
}

/** Rust `ImportNameClash`: what happens to a photo whose new name is taken. */
export enum ImportNameClash {
  AddSuffix = 'addSuffix',
  Skip = 'skip',
}

/** Rust `ImportSettings`. */
export interface ImportSettings {
  filenameTemplate: string;
  /** The Custom Texts for `{text}`, `{text2}`, `{text3}`. */
  filenameTexts?: Array<string>;
  organizeByDate: boolean;
  /** The date subfolders (`YYYY`, `MM`, `MMMM`, `DD`, `/`); Rust `date_subfolder`. */
  dateFolderFormat: string;
  /** Move: the sources go to the Trash once copied. */
  deleteAfterImport: boolean;
  nameClash?: ImportNameClash;
  /** January to December in the app's language, for `MMMM`. */
  monthNames?: Array<string>;
  /** Keywords for every imported photo, as stored tags (`user:Places|Berlin`). */
  keywords?: Array<string>;
  /** Creator and copyright for every imported photo; empty keeps the photo's own. */
  creator?: string;
  copyright?: string;
}

/** Rust `ImportCandidate`: a photo an import source holds. */
export interface ImportCandidate {
  path: string;
  /** `YYYY-MM-DDTHH:MM:SS` as the camera recorded it (else the file's time). */
  captureTime: string;
}

/** Rust `ImportVolume`: a memory card or camera mounted as a drive. */
export interface ImportVolume {
  name: string;
  /** Its `DCIM` folder. */
  path: string;
}

/** Rust `ImportIssueKind`. */
export enum ImportIssueKind {
  NameTaken = 'nameTaken',
  Failed = 'failed',
  SourceKept = 'sourceKept',
  MetadataNotApplied = 'metadataNotApplied',
}

/** Rust `ImportReport`, sent with `import-complete`. */
export interface ImportReport {
  destination: string;
  total: number;
  imported: Array<{ source: string; destination: string; suffixed: boolean }>;
  issues: Array<{ source: string; kind: ImportIssueKind; message: string | null }>;
  notStarted: number;
  cancelled: boolean;
  moved: boolean;
  /** The keywords given to the imported photos (stored tags). */
  keywords: Array<string>;
  folders: Array<string>;
  elapsedMs: number;
}

export interface ImportState {
  errorMessage: string;
  path?: string;
  progress?: Progress;
  status: Status;
  /** The last finished import, shown in the summary until it is closed. */
  report?: ImportReport | null;
}

export enum Status {
  Cancelled = 'cancelled',
  Cancelling = 'cancelling',
  Exporting = 'exporting',
  Error = 'error',
  Idle = 'idle',
  Importing = 'importing',
  Success = 'success',
}

export interface ExportPreset {
  id: string;
  name: string;
  fileFormat: string;
  jpegQuality: number;
  tiffBitDepth?: TiffBitDepth;
  dpi?: number;
  enableResize: boolean;
  resizeMode: string;
  resizeValue: number;
  dontEnlarge: boolean;
  enablePad?: boolean;
  padRatioWidth?: number;
  padRatioHeight?: number;
  padColor?: string;
  enableBorder?: boolean;
  borderBasis?: string;
  borderHorizontalPercent?: number;
  borderVerticalPercent?: number;
  borderColor?: string;
  keepMetadata: boolean;
  preserveTimestamps: boolean;
  stripGps: boolean;
  exportMasks?: boolean;
  preserveFolders?: boolean;
  exportToSourceFolder?: boolean;
  subfolder?: string;
  filenameTemplate: string;
  enableWatermark: boolean;
  watermarkPath: string | null;
  watermarkAnchor: string;
  watermarkScale: number;
  watermarkSpacing: number;
  watermarkOpacity: number;
  lastExportPath?: string;
  /** The folder every export of this preset goes to; empty chooses it at export. */
  destinationFolder?: string;
}
