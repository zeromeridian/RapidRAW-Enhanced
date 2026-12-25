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
  /** An SFTP Publish uploading what it rendered (Status stays Exporting until it is done). */
  isUploading?: boolean;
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
  /** A folder path, or for SFTP `sftp://<server id>/<folder>` (set by the backend). */
  destination: string;
  exportSettings: ExportSettings;
  outputFormat: string;
  sftp?: SftpDestination;
}

/** Rust `SftpDestination`: an album publishing over SFTP. `folder` empty is the account's home. */
export interface SftpDestination {
  serverId: string;
  folder: string;
}

/** Rust `SignIn`: how an SFTP server signs in. Passwords and passphrases are never saved here. */
export type SftpSignIn =
  /** As `ssh` does: the keys in ssh-agent, then `~/.ssh/id_ed25519`, `id_ecdsa`, `id_rsa`. */
  { method: 'sshKeys' } | { method: 'keyFile'; path: string } | { method: 'password' };

/** Rust `SftpServer`: set up once, picked by published albums. */
export interface SftpServer {
  id: string;
  name: string;
  host: string;
  port: number;
  user: string;
  signIn: SftpSignIn;
  /** Whether a password or passphrase is kept in the OS credential store. */
  remembersSecret: boolean;
}

/** Rust `SftpProblem`: why a connection stopped short, so the UI can ask the user. */
export type SftpProblem =
  | { sftp: 'unknownHost'; serverId: string; host: string; fingerprint: string; key: string }
  | { sftp: 'hostKeyChanged'; host: string }
  | { sftp: 'hostKeyRevoked'; host: string }
  | { sftp: 'needsSecret'; serverId: string }
  | { sftp: 'signInFailed'; serverId: string; remembered: boolean }
  | { sftp: 'failed'; message: string };

/** Rust `ForgottenHost`: what Forget Host Key did (the user's own known_hosts is never edited). */
export interface ForgottenHost {
  removed: number;
  inUserKnownHosts: boolean;
}

/** Rust `AlbumUploadProgress`: an SFTP Publish uploading its rendered photos. */
export interface AlbumUploadProgress {
  albumId: string;
  current: number;
  total: number;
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

/**
 * The open album's Publish setup and what a Publish would do now (`useAlbumPublishStatus`): the one
 * source for the Library's publish sections and the Export panel's Publish.
 */
export interface AlbumPublishStatus {
  albumId: string;
  settings: PublishSettings;
  plan: PublishPlan;
}

/** Rust `PublishedAlbum`: a published album as the album list shows it, read from its record alone. */
export interface PublishedAlbum {
  albumId: string;
  isSftp: boolean;
  /** The photos a Publish would write, as last known (Plan item 123 step 4); `null` until the album is opened. */
  waiting: number | null;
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
  /** The picked metadata preset's fields for every imported photo; an empty one keeps the photo's own. */
  metadata?: Record<string, string>;
}

/** Rust `ImportCandidate`: a photo an import source holds. */
export interface ImportCandidate {
  path: string;
  /** `YYYY-MM-DDTHH:MM:SS` as the camera recorded it (else the file's time). */
  captureTime: string;
}

/** Rust `ImportVolume`: a memory card or camera mounted as a drive, or a camera connected over PTP. */
export interface ImportVolume {
  name: string;
  /** Its `DCIM` folder, or the camera's `camera://` id. */
  path: string;
  /** A camera connected over PTP: nothing on it is changed, so it imports as a Copy. */
  isCamera: boolean;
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
