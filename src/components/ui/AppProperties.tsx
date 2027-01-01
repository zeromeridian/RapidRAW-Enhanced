import { ExportPreset } from './ExportImportProperties';
import { Adjustments, CopyPasteSettings } from '../../utils/adjustments';
import { ToneCurvePreset } from '../../utils/toneCurvePresets';
import { KeywordSet } from '../../utils/keywords';
import type { ColorLabelSet } from '../../utils/colorLabels';
import type { InpaintMode } from '../../utils/inpaintMode';
import type { MetadataField, MetadataPicks } from '../../utils/metadataFilter';
import type { LibraryRuleSet } from '../../utils/libraryRules';
import { ToolType } from '../panel/right/Masks';
import type { TemperatureTint } from '../../utils/whiteBalance';

export const GLOBAL_KEYS = [
  ' ',
  'ArrowUp',
  'ArrowDown',
  'ArrowLeft',
  'ArrowRight',
  'f',
  'b',
  'a',
  's',
  'd',
  'r',
  'm',
  'k',
  'p',
  'i',
  'e',
  '0',
  '1',
  '2',
  '3',
  '4',
  '5',
  'Enter',
  'Escape',
];
export const OPTION_SEPARATOR = 'separator';

export enum Invokes {
  AddTagForPaths = 'add_tag_for_paths',
  ApplyAdjustments = 'apply_adjustments',
  ApplyAdjustmentsToPaths = 'apply_adjustments_to_paths',
  ApplyPresetBatch = 'apply_preset_batch',
  ApplyAutoAdjustmentsToPaths = 'apply_auto_adjustments_to_paths',
  ApplyAutoLensCorrectionToPaths = 'apply_auto_lens_correction_to_paths',
  ApplyAutoStraightenToPaths = 'apply_auto_straighten_to_paths',
  UpgradeDehazeForPaths = 'upgrade_dehaze_for_paths',
  UpgradeLensCorrectionForPaths = 'upgrade_lens_correction_for_paths',
  UpgradeWhiteBalanceForPaths = 'upgrade_white_balance_for_paths',
  ApplyDenoising = 'apply_denoising',
  ApplyApprovedLightroomXmpEdits = 'apply_approved_lightroom_xmp_edits',
  CalculateAutoAdjustments = 'calculate_auto_adjustments',
  CalculateAutoStraighten = 'calculate_auto_straighten',
  CancelAiDenoise = 'cancel_ai_denoise',
  CancelAiUpscale = 'cancel_ai_upscale',
  CancelBackgroundAi = 'cancel_background_ai',
  CancelBackgroundTask = 'cancel_background_task',
  RestartBackgroundTask = 'restart_background_task',
  GetBackgroundActivity = 'get_background_activity',
  CancelExport = 'cancel_export',
  CancelFindDuplicates = 'cancel_find_duplicates',
  CancelImport = 'cancel_import',
  CancelPresetBatch = 'cancel_preset_batch',
  CancelSidecarScan = 'cancel_sidecar_scan',
  CleanUpSidecars = 'clean_up_sidecars',
  ScanUnusedSidecars = 'scan_unused_sidecars',
  CheckAIConnectorStatus = 'check_ai_connector_status',
  ClearAllSidecars = 'clear_all_sidecars',
  ImportRapidRawSidecars = 'import_rapidraw_sidecars',
  ClearAiTags = 'clear_ai_tags',
  ClearAllTags = 'clear_all_tags',
  ClearAiDenoiseCache = 'clear_ai_denoise_cache',
  ClearAiUpscaleCache = 'clear_ai_upscale_cache',
  ClearThumbnailCache = 'clear_thumbnail_cache',
  PrepareFolderThumbnails = 'prepare_folder_thumbnails',
  CopyFiles = 'copy_files',
  CopyFolders = 'copy_folders',
  CreateCustomProfile = 'create_custom_profile',
  DeleteCustomProfile = 'delete_custom_profile',
  ListCustomProfiles = 'list_custom_profiles',
  LoadCustomProfile = 'load_custom_profile',
  RenameCustomProfile = 'rename_custom_profile',
  MoveCustomProfilesToGroup = 'move_custom_profiles_to_group',
  UpdateCustomProfile = 'update_custom_profile',
  SaveEmbeddedCustomProfile = 'save_embedded_custom_profile',
  ImportCustomProfiles = 'import_custom_profiles',
  ExportCustomProfile = 'export_custom_profile',
  GenerateProfilePreviews = 'generate_profile_previews',
  SaveSettingsAsLut = 'save_settings_as_lut',
  ListLuts = 'list_luts',
  ImportLuts = 'import_luts',
  RemoveLut = 'remove_lut',
  MoveLutsToGroup = 'move_luts_to_group',
  GenerateLutPreviews = 'generate_lut_previews',
  ListLutFingerprints = 'list_lut_fingerprints',
  EmbeddedLutFingerprint = 'embedded_lut_fingerprint',
  SaveEmbeddedLut = 'save_embedded_lut',
  LutStudioNewProject = 'lut_studio_new_project',
  LutStudioOpenProject = 'lut_studio_open_project',
  LutStudioSaveProject = 'lut_studio_save_project',
  LutStudioExportLut = 'lut_studio_export_lut',
  LutStudioBake = 'lut_studio_bake',
  LutStudioBakeRange = 'lut_studio_bake_range',
  LutStudioRangeCurve = 'lut_studio_range_curve',
  LutStudioCurveSamples = 'lut_studio_curve_samples',
  LutStudioWheelRing = 'lut_studio_wheel_ring',
  LutStudioBaseStatus = 'lut_studio_base_status',
  LutStudioReadBaseCube = 'lut_studio_read_base_cube',
  LutStudioDecomposeBase = 'lut_studio_decompose_base',
  LutStudioSiblingProject = 'lut_studio_sibling_project',
  LutStudioLayerDefaults = 'lut_studio_layer_defaults',
  LutStudioRenderPhoto = 'lut_studio_render_photo',
  LutStudioRenderReference = 'lut_studio_render_reference',
  LutStudioMatchReferences = 'lut_studio_match_references',
  LutStudioCancelMatch = 'lut_studio_cancel_match',
  LutStudioMatchStrip = 'lut_studio_match_strip',
  LutStudioPointPick = 'lut_studio_point_pick',
  LutStudioPointInfo = 'lut_studio_point_info',
  LutStudioBakeArea = 'lut_studio_bake_area',
  LutStudioBandingCheck = 'lut_studio_banding_check',
  LutStudioCheckTargets = 'lut_studio_check_targets',
  LutStudioColourNames = 'lut_studio_colour_names',
  LutStudioTestChart = 'lut_studio_test_chart',
  LutStudioSetUnsaved = 'lut_studio_set_unsaved',
  CreateFolder = 'create_folder',
  CreateVirtualCopy = 'create_virtual_copy',
  CullImages = 'cull_images',
  DeleteFolder = 'delete_folder',
  DuplicateFile = 'duplicate_file',
  EstimateExportSizes = 'estimate_export_sizes',
  CopyOriginals = 'copy_originals',
  ExportImages = 'export_images',
  FindExportConflicts = 'find_export_conflicts',
  GetAlbumPublishing = 'get_album_publishing',
  SetAlbumPublishing = 'set_album_publishing',
  PlanAlbumPublish = 'plan_album_publish',
  MarkAlbumPhotosUpToDate = 'mark_album_photos_up_to_date',
  ListPublishedAlbums = 'list_published_albums',
  PublishAlbum = 'publish_album',
  GetSftpServers = 'get_sftp_servers',
  SaveSftpServer = 'save_sftp_server',
  RemoveSftpServer = 'remove_sftp_server',
  ForgetSftpSecret = 'forget_sftp_secret',
  CanRememberSftpSecrets = 'can_remember_sftp_secrets',
  TrustSftpHost = 'trust_sftp_host',
  ForgetSftpHost = 'forget_sftp_host',
  TestSftpServer = 'test_sftp_server',
  StartEditorRoundTrip = 'start_editor_round_trip',
  StartLayeredRoundTrip = 'start_layered_round_trip',
  StartEditingOriginal = 'start_editing_original',
  GetGuidedPerspectiveFrame = 'get_guided_perspective_frame',
  GetFocusAreas = 'get_focus_areas',
  WarpPhotoPoints = 'warp_photo_points',
  DetectExternalEditors = 'detect_external_editors',
  GetAiDenoiseCacheSize = 'get_ai_denoise_cache_size',
  GetAiUpscaleCacheSize = 'get_ai_upscale_cache_size',
  GetDepthPreview = 'get_depth_preview',
  SampleAdjustmentProbe = 'sample_adjustment_probe',
  PickWhiteBalance = 'pick_white_balance',
  EstimateAutoWhiteBalance = 'estimate_auto_white_balance',
  FitWhiteBalance = 'fit_white_balance',
  UpgradeWhiteBalance = 'upgrade_white_balance',
  SampleMaskLuminance = 'sample_mask_luminance',
  FrontendLog = 'frontend_log',
  GenerateAiForegroundMask = 'generate_ai_foreground_mask',
  GenerateAiSkyMask = 'generate_ai_sky_mask',
  GenerateAiTextMask = 'generate_ai_text_mask',
  GenerateAiSubjectMask = 'generate_ai_subject_mask',
  GenerateFullscreenPreview = 'generate_fullscreen_preview',
  GeneratePreviewForPath = 'generate_preview_for_path',
  GenerateMaskOverlay = 'generate_mask_overlay',
  GenerateZoneTintOverlay = 'generate_zone_tint_overlay',
  GeneratePresetPreview = 'generate_preset_preview',
  GenerateThumbnailsProgressive = 'generate_thumbnails_progressive',
  GenerateUncroppedPreview = 'generate_uncropped_preview',
  GetFolderTree = 'get_folder_tree',
  GetFolderChildren = 'get_folder_children',
  GetLogFilePath = 'get_log_file_path',
  GetOrCreateInternalLibraryRoot = 'get_or_create_internal_library_root',
  GetPinnedFolderTrees = 'get_pinned_folder_trees',
  GetSupportedFileTypes = 'get_supported_file_types',
  GetBlendPadParameters = 'get_blend_pad_parameters',
  ExportBlendPadPresets = 'export_blend_pad_presets',
  ImportBlendPadPresets = 'import_blend_pad_presets',
  ExportZoneTintPresets = 'export_zone_tint_presets',
  ImportZoneTintPresets = 'import_zone_tint_presets',
  ExportLibraryFilterPresets = 'export_library_filter_presets',
  ImportLibraryFilterPresets = 'import_library_filter_presets',
  ExportMetadataPresets = 'export_metadata_presets',
  ImportMetadataPresets = 'import_metadata_presets',
  ExportDuplicateFinderPresets = 'export_duplicate_finder_presets',
  ImportDuplicateFinderPresets = 'import_duplicate_finder_presets',
  ExportExportPresets = 'export_export_presets',
  ImportExportPresets = 'import_export_presets',
  ExportColorLabelSets = 'export_color_label_sets',
  ImportColorLabelSets = 'import_color_label_sets',
  ExportFilenameTemplates = 'export_filename_templates',
  ImportFilenameTemplates = 'import_filename_templates',
  ExportImportPresets = 'export_import_presets',
  ImportImportPresets = 'import_import_presets',
  HandleExportPresetsToFile = 'handle_export_presets_to_file',
  HandleImportPresetsFromFile = 'handle_import_presets_from_file',
  HandleImportPresetsFromFiles = 'handle_import_presets_from_files',
  HandleImportLegacyPresetsFromFile = 'handle_import_legacy_presets_from_file',
  ImportFiles = 'import_files',
  InvokeGenerativeReplace = 'invoke_generative_replace',
  InvokeGenerativeReplaseWithMaskDef = 'invoke_generative_replace_with_mask_def',
  CancelGenerativeReplace = 'cancel_generative_replace',
  ListImagesInDir = 'list_images_in_dir',
  ListImagesRecursive = 'list_images_recursive',
  LoadCatalogFolder = 'load_catalog_folder',
  LoadCatalogFolderTrees = 'load_catalog_folder_trees',
  GetLibraries = 'get_libraries',
  CreateLibrary = 'create_library',
  AddLibrary = 'add_library',
  SwitchLibrary = 'switch_library',
  RenameLibrary = 'rename_library',
  RemoveLibrary = 'remove_library',
  GetLibrariesSharingFolder = 'get_libraries_sharing_folder',
  IsNetworkFolder = 'is_network_folder',
  GetUnfinishedJob = 'get_unfinished_job',
  GetCatalogLocation = 'get_catalog_location',
  MoveLibraryCatalog = 'move_library_catalog',
  GetModelsLocation = 'get_models_location',
  MoveModelsFolder = 'move_models_folder',
  BackUpSettings = 'back_up_settings',
  InspectSettingsBackup = 'inspect_settings_backup',
  RestoreSettings = 'restore_settings',
  LoadImage = 'load_image',
  PreloadImages = 'preload_images',
  LoadHistoryState = 'load_history_state',
  ClearHistory = 'clear_history',
  ChangeSnapshots = 'change_snapshots',
  LoadSnapshotState = 'load_snapshot_state',
  LoadMetadata = 'load_metadata',
  LoadMergeSources = 'load_merge_sources',
  LoadPresets = 'load_presets',
  LoadSettings = 'load_settings',
  MoveFiles = 'move_files',
  MoveFolders = 'move_folders',
  ReadExifForPaths = 'read_exif_for_paths',
  ReadXmpFromFolder = 'read_xmp_from_folder',
  PreviewLightroomXmpEdits = 'preview_lightroom_xmp_edits',
  RegenerateThumbnails = 'regenerate_thumbnails',
  RefreshFolderPhotoCounts = 'refresh_folder_photo_counts',
  RefreshFolderThumbnails = 'refresh_folder_thumbnails',
  RemoveTagForPaths = 'remove_tag_for_paths',
  PreviewFilenameTemplate = 'preview_filename_template',
  PreviewImportFolder = 'preview_import_folder',
  ScanImportSource = 'scan_import_source',
  ListImportVolumes = 'list_import_volumes',
  GenerateImportThumbnail = 'generate_import_thumbnail',
  FindSuspectedDuplicates = 'find_suspected_duplicates',
  FindDuplicates = 'find_duplicates',
  GetDuplicateMarks = 'get_duplicate_marks',
  DecideDuplicates = 'decide_duplicates',
  ClearDuplicateMarks = 'clear_duplicate_marks',
  GetDuplicateResult = 'get_duplicate_result',
  PreviewRename = 'preview_rename',
  RenameFiles = 'rename_files',
  RenameFolder = 'rename_folder',
  ResetAdjustmentsForPaths = 'reset_adjustments_for_paths',
  SaveMetadataAndUpdateThumbnail = 'save_metadata_and_update_thumbnail',
  SaveCollage = 'save_collage',
  SaveDenoisedImage = 'save_denoised_image',
  SaveMerge = 'save_merge',
  SavePresets = 'save_presets',
  SaveSettings = 'save_settings',
  SetColorLabelForPaths = 'set_color_label_for_paths',
  CheckColorLabels = 'check_color_labels',
  UpdateXmpLabels = 'update_xmp_labels',
  SetFlagForPaths = 'set_flag_for_paths',
  SetLightsOutCover = 'set_lights_out_cover',
  SetRatingForPaths = 'set_rating_for_paths',
  SyncImageStacksToXmp = 'sync_image_stacks_to_xmp',
  ShowInFinder = 'show_in_finder',
  StartBackgroundIndexing = 'start_background_indexing',
  SuggestAiKeywords = 'suggest_ai_keywords',
  RefreshKeywordIndex = 'refresh_keyword_index',
  GetKeywordIndex = 'get_keyword_index',
  GetKeywordImagePaths = 'get_keyword_image_paths',
  StartKeywordJob = 'start_keyword_job',
  CancelKeywordJob = 'cancel_keyword_job',
  StartMerge = 'start_merge',
  UpdateMergePreview = 'update_merge_preview',
  DiscardMerge = 'discard_merge',
  IsShiftHeld = 'is_shift_held',
  TestAIConnectorConnection = 'test_ai_connector_connection',
  UpdateWgpuTransform = 'update_wgpu_transform',
  RenderOriginalPreview = 'render_original_preview',
  ReleaseOriginalPreview = 'release_original_preview',
  UpdateExifFields = 'update_exif_fields',
  FetchCommunityPresets = 'fetch_community_presets',
  GenerateAllCommunityPreviews = 'generate_all_community_previews',
  SaveCommunityPreset = 'save_community_preset',
  SaveTempFile = 'save_temp_file',
  GetAlbums = 'get_albums',
  SaveAlbums = 'save_albums',
  GetSmartAlbums = 'get_smart_albums',
  SaveSmartAlbums = 'save_smart_albums',
  GetLibraryIndexPhotos = 'get_library_index_photos',
  AddToAlbum = 'add_to_album',
  ListImagesInFolders = 'list_images_in_folders',
  GetAlbumImages = 'get_album_images',
  GetPreviousImport = 'get_previous_import',
}

export enum ExifOverlay {
  Off = 'off',
  Hover = 'hover',
  Always = 'always',
}

export enum PanelDensity {
  Comfortable = 'comfortable',
  Compact = 'compact',
}

export const DEFAULT_PANEL_DENSITY = PanelDensity.Compact;

/** Fill of the screen around the photograph in full Lights Out. */
export enum LightsOutScreenColor {
  Black = 'black',
  DarkGray = 'darkGray',
  MediumGray = 'mediumGray',
  LightGray = 'lightGray',
  White = 'white',
}

export const DEFAULT_LIGHTS_OUT_SCREEN_COLOR = LightsOutScreenColor.Black;

/** The colour View → Show Focus Point draws the AF area in (Settings → Interface). */
export enum FocusPointColor {
  White = 'white',
  Red = 'red',
  Yellow = 'yellow',
  Green = 'green',
  Cyan = 'cyan',
  Magenta = 'magenta',
}

export const DEFAULT_FOCUS_POINT_COLOR = FocusPointColor.White;

/** How strongly Lights Dim darkens the interface, in percent. */
export const LIGHTS_OUT_DIM_LEVELS = [50, 70, 80, 90] as const;
export type LightsOutDimLevel = (typeof LIGHTS_OUT_DIM_LEVELS)[number];
export const DEFAULT_LIGHTS_OUT_DIM_LEVEL: LightsOutDimLevel = 80;

/** Width in pixels of the border drawn around the photograph in full Lights Out; 0 draws none. */
export const LIGHTS_OUT_BORDER_WIDTHS = [0, 1, 2, 4, 8, 16, 32, 48, 64, 96, 128] as const;
export type LightsOutBorderWidth = (typeof LIGHTS_OUT_BORDER_WIDTHS)[number];
export const DEFAULT_LIGHTS_OUT_BORDER_WIDTH: LightsOutBorderWidth = 0;
export const DEFAULT_LIGHTS_OUT_BORDER_COLOR = LightsOutScreenColor.White;

export enum Panel {
  Adjustments = 'adjustments',
  Ai = 'ai',
  BlendPad = 'blendPad',
  Crop = 'crop',
  Export = 'export',
  History = 'history',
  LensGeometry = 'lensGeometry',
  Masks = 'masks',
  Metadata = 'metadata',
  Presets = 'presets',
  Tagging = 'tagging',
  ZoneTint = 'zoneTint',
}

/** What the Looks tab (`Panel.Presets`) shows: presets, custom profiles or LUTs. */
export type LooksKind = 'presets' | 'profiles' | 'luts';

/** A section of Develop's left panel (Plan item 49): each look kind, Snapshots and History. */
export type DevelopSection = LooksKind | 'snapshots' | 'history';

/**
 * The file types the Library's Quick Filter and Select By tell apart. Other
 * formats (PNG, WebP, …) have none and show only while no type is chosen.
 */
/** A photo's file type in the Library's filters; RAW and DNG are apart, as in Lightroom Classic. */
export enum ImageFileType {
  Raw = 'raw',
  Dng = 'dng',
  Jpeg = 'jpeg',
  Heif = 'heif',
  Tiff = 'tiff',
}

export const IMAGE_FILE_TYPES: ImageFileType[] = [
  ImageFileType.Raw,
  ImageFileType.Dng,
  ImageFileType.Jpeg,
  ImageFileType.Heif,
  ImageFileType.Tiff,
];

/** Short button labels, untranslated like the other filter pills (EDIT, ORIG). */
export const IMAGE_FILE_TYPE_LABELS: Record<ImageFileType, string> = {
  [ImageFileType.Raw]: 'RAW',
  [ImageFileType.Dng]: 'DNG',
  [ImageFileType.Jpeg]: 'JPEG',
  [ImageFileType.Heif]: 'HEIF',
  [ImageFileType.Tiff]: 'TIFF',
};

export enum SortDirection {
  Ascending = 'asc',
  Descending = 'desc',
}

export type FolderSortKey = 'name' | 'modified' | 'created' | 'imageCount';

export interface FolderTreeSort {
  key: FolderSortKey;
  order: SortDirection;
}

export enum Theme {
  Arctic = 'arctic',
  Blue = 'blue',
  Dark = 'dark',
  Graphite = 'graphite',
  Grey = 'grey',
  Light = 'light',
  MutedGreen = 'muted-green',
  Sepia = 'sepia',
  Snow = 'snow',
}

export enum ThumbnailAspectRatio {
  Cover = 'cover',
  Contain = 'contain',
}

export interface CustomAspectRatio {
  width: number;
  height: number;
}

export type GroupPreference = 'jpeg' | 'raw';
export type GroupingMode = 'off' | GroupPreference;

/** Which photo tops a stack the stacking dialogs make (Plan item 103); `order` keeps the grid's order. */
export const STACK_TOP_RULES = ['order', 'raw', 'jpeg', 'heif', 'tiff', 'rating', 'fileSize', 'imageSize'] as const;
export type StackTopRule = (typeof STACK_TOP_RULES)[number];

/** Develop's Compare layouts (Plan item 19a): Before beside After, or split by a movable line. */
export const COMPARE_MODES = ['sideBySide', 'vertical', 'horizontal'] as const;
export type CompareMode = (typeof COMPARE_MODES)[number];
export type CompareView = 'off' | CompareMode;

export interface ImageStack {
  id: string;
  paths: string[];
  coverPath: string;
  collapsed: boolean;
  /** Members kept out of the XMP stack sync, so no sidecar is written beside them (exports). */
  localPaths?: string[];
  /**
   * How the stack was made, where Stack by Name may replace it: `name` by Stack by Name, `created` for an
   * edit or export with its source. Unset for the others (time, manual, older or read from XMP). Not in XMP.
   */
  origin?: 'name' | 'created';
}

export interface XmpStackMetadata {
  id: string;
  order: number;
  isCover: boolean;
  collapsed: boolean;
}

export interface CollapsibleSectionsState {
  light: boolean;
  curves: boolean;
  color: boolean;
  look: boolean;
  lightAtmosphere: boolean;
  blur: boolean;
  detail: boolean;
  finish: boolean;
}

/** How the Develop adjustment panels are arranged (Customize Panels and Favorites). */
export interface AdjustmentLayout {
  sectionOrder?: string[];
  toolOrder?: Record<string, string[]>;
  openSections?: Partial<CollapsibleSectionsState>;
  /** Starred items (`section:…`, `tool:…`, `control:…`) in the Favorites panel's order. */
  favorites?: string[];
  /** Set by the settings migration once the layout uses the sections above (Rust `ADJUSTMENT_LAYOUT_VERSION`). */
  version?: number;
}

export interface AppSettings {
  catalogDirectory?: string;
  /** The chosen AI models folder; absent uses the default. */
  modelsDirectory?: string;
  /** Whether Back Up Settings includes the library catalog; absent means on. */
  backupIncludeCatalog?: boolean;
  aiConnectorAddress?: string;
  aiGpuAcceleration?: boolean;
  /** How AI edits fill their area, as chosen last; absent until a choice. */
  aiInpaintMode?: InpaintMode;
  aiProvider?: string;
  decorations?: any;
  editorPreviewResolution?: number;
  enableZoomHifi?: boolean;
  useFullDpiRendering?: boolean;
  highResZoomMultiplier?: number;
  enableLivePreviews?: boolean;
  livePreviewQuality?: string;
  enableAiTagging?: boolean;
  aiTagCount?: number;
  customAiTags?: string[];
  filterCriteria?: FilterCriteria;
  lastFolderState?: any;
  pinnedFolders?: any;
  lastRootPath: string | null;
  rootFolders?: string[];
  libraryViewMode?: LibraryViewMode;
  /** Whether the Recursive view shows a header per subfolder; absent means on. */
  groupRecursiveByFolder?: boolean;
  /** Starred custom profiles by id, listed first in the Profile browser. */
  favoriteProfiles?: string[];
  /** Whether the Profile browser shows a grid of previews (absent: yes) or a list. */
  profileBrowserGrid?: boolean;
  /** Starred presets by id, listed first in Looks → Presets. */
  favoritePresets?: string[];
  /** Whether Looks → Presets shows a grid of previews or a list (absent: list). */
  presetBrowserGrid?: boolean;
  /** Starred LUTs by their path inside `luts/` (`LutEntry.id`), listed first in Looks → LUTs. */
  favoriteLuts?: string[];
  /** Whether Looks → LUTs shows a grid of previews (absent: yes) or a list. */
  lutBrowserGrid?: boolean;
  /** The kind the Looks tab shows (absent: presets). */
  looksKind?: LooksKind;
  /** Open state of the Looks browser sections the user has toggled, keyed `kind:section`. */
  looksSections?: Record<string, boolean>;
  sortCriteria?: SortCriteria;
  theme: Theme;
  thumbnailSize?: string;
  thumbnailAspectRatio?: ThumbnailAspectRatio;
  uiVisibility?: UiVisibility;
  adjustmentVisibility?: { [key: string]: boolean };
  adjustmentLayout?: AdjustmentLayout;
  rawHighlightCompression?: number;
  rawPreprocessingColorNr?: number;
  captureSharpening?: number;
  applyPreprocessingToNonRaws?: boolean;
  removeHotPixels?: boolean;
  thumbnailResolution?: number;
  thumbnailWorkerThreads?: number;
  imageCacheSize?: number;
  /** A batch command makes the AI Denoise / Super Resolution it turns on at once, in the background (Plan item 142). */
  finishAiInBackground?: boolean;
  /** The AI Denoise and Super Resolution disk caches' sizes in GB; absent: `AI_CACHE_DEFAULT_GB`. */
  aiDenoiseCacheGb?: number;
  aiUpscaleCacheGb?: number;
  processingBackend?: string;
  linuxGpuOptimization?: boolean;
  exportPresets?: ExportPreset[];
  myLenses?: any;
  autoApplyLensProfile?: boolean;
  customAspectRatios?: CustomAspectRatio[];
  enableFolderImageCounts?: boolean;
  /** Folder and album counts stay shown, not only while the sidebar is hovered. */
  alwaysShowFolderImageCounts?: boolean;
  /** With several libraries, a launch asks which one to open. */
  askForLibraryAtLaunch?: boolean;
  hideEmptyFolders?: boolean;
  /** The start screen asks GitHub for the latest release; off makes no request. Default on. */
  checkForUpdates?: boolean;
  displayEditIcon?: boolean;
  enableXmpSync?: boolean;
  createXmpIfMissing?: boolean;
  isWaveformVisible?: boolean;
  waveformHeight?: number;
  activeWaveformChannel?: string;
  useWgpuRenderer?: boolean;
  editorNeutralGreyBg?: boolean;
  canvasInputMode?: 'mouse' | 'trackpad';
  zoomSpeedMultiplier?: number;
  zoomPhotoToPixelClick?: boolean;
  keybinds?: { [action: string]: string[] };
  speedEditAdjustments?: string[];
  tonemapperOverrideEnabled?: boolean;
  defaultRawTonemapper?: string;
  defaultNonRawTonemapper?: string;
  copyPasteSettings?: CopyPasteSettings;
  enableFocusMode?: boolean;
  openTreeSections?: string[];
  folderIcons?: Record<string, string>;
  exifOverlay?: ExifOverlay;
  language?: string;
  fontFamily?: string;
  panelDensity?: PanelDensity;
  folderTreeSort?: FolderTreeSort;
  keywordSets?: KeywordSet[];
  activeKeywordSet?: string | null;
  /** The user's colour label sets (Plan item 155); the built-in ones are not stored. `utils/colorLabels.ts`. */
  colorLabelSets?: ColorLabelSet[];
  /** The id of the colour label set in use; unset or unknown is the default set. */
  activeColorLabelSet?: string | null;
  /** The label sets a folder's "other set found" offer no longer suggests (Don't Ask Again). */
  ignoredColorLabelSetOffers?: string[];
  libraryDisplayMode?: LibraryDisplayMode;
  /** The metadata filter bar's columns, left to right; absent gives `DEFAULT_METADATA_COLUMNS`. */
  libraryFilterColumns?: MetadataField[];
  /** The target album (Lightroom Classic's target collection, Plan item 75); `utils/albums.ts`. */
  targetAlbumId?: string | null;
  grouping?: GroupingMode;
  requireMatchingExif?: boolean;
  groupEditedFiles?: boolean;
  groupPreferredType?: GroupPreference; // legacy
  alwaysDecodeRawThumbnails?: boolean;
  /** Make the open folder's missing thumbnails in the background (Plan item 159); on when unset. */
  prepareFolderThumbnails?: boolean;
  bottomToolbarVisibility?: Record<string, boolean>;
  /** One bottom toolbar layout per view and tool (Plan item 158, `utils/toolbarContexts.ts`; absent = off). */
  contextToolbar?: boolean;
  /** Each context's own toolbar ticks, by `ToolbarContext`; a missing tick uses the context's default. */
  bottomToolbarProfiles?: Partial<Record<string, Record<string, boolean>>>;
  /** Toolbar buttons that cannot act on the selection are hidden instead of greyed out (absent = off). */
  toolbarHidesUnavailable?: boolean;
  imageStacks?: ImageStack[];
  autoStackCreatedImages?: boolean;
  expandAutoCreatedStacks?: boolean;
  /** A pick, reject, rating or label on a collapsed RAW+JPEG/HEIF pair reaches both files (absent = on). */
  pairActsOnBoth?: boolean;
  stackTopRule?: StackTopRule;
  skipSplashScreen?: boolean;
  exportFileSuffixEnabled?: boolean;
  exportFileSuffix?: string;
  copyNameSuffixEnabled?: boolean;
  copyNameSuffix?: string;
  toneCurvePresets?: ToneCurvePreset[];
  /** Orbit Blend Pad presets as saved; read them through `sanitizeBlendPadPresets`. */
  blendPadPresets?: Array<unknown>;
  /** Zone Color Grading presets; absent until first changed, which offers the starter presets. */
  zoneTintPresets?: Array<unknown> | null;
  /** Library filter presets; absent until first changed, which offers the default presets. */
  libraryFilterPresets?: Array<unknown> | null;
  /** Whether Zone Color Grading shows its Advanced controls; a view switch, not part of an edit. */
  zoneTintAdvanced?: boolean;
  /** File-name templates shared by rename, export and import; absent until first changed, which offers the starters. */
  filenameTemplates?: Array<unknown> | null;
  /** The Custom Texts last used in rename, export or import, offered when no saved template brings its own. */
  filenameCustomTexts?: Array<string> | null;
  /** The Import dialog's last choices as saved; read them through `readLastImportSettings`. */
  lastImportSettings?: unknown;
  /** Photo Merge's last saved options per kind; read them through `readLastMergeSettings`. */
  lastMergeSettings?: unknown;
  /** Import Presets as saved; read them through `sanitizeImportPresets`. */
  importPresets?: Array<unknown>;
  /** Metadata presets as saved; read them through `sanitizeMetadataPresets`. */
  metadataPresets?: Array<unknown>;
  /** Find Duplicates presets as saved; read them through `duplicatePresetsFromSettings`. */
  duplicateFinderPresets?: Array<unknown>;
  /** The keywords Find Duplicates may add to the photos not kept and to those kept; empty means the defaults. */
  duplicateKeyword?: string | null;
  keeperKeyword?: string | null;
  /** Whether picking an Import Preset clears the fields it leaves empty; absent means on. */
  importPresetClearsEmpty?: boolean;
  /** Whether connecting a memory card or camera drive opens the Import dialog; absent means on. */
  importOnCardConnect?: boolean;
  /** Whether the Adjustments panel shows the Favorites instead of every section (its All / Favorites switch). */
  showFavoriteAdjustments?: boolean;
  /** Remembered window layout as saved; read and write it through `utils/uiState.ts`. */
  uiState?: Record<string, unknown>;
  lightsOutDimLevel?: LightsOutDimLevel;
  lightsOutScreenColor?: LightsOutScreenColor;
  lightsOutBorderWidth?: LightsOutBorderWidth;
  lightsOutBorderColor?: LightsOutScreenColor;
  /** Whether full Lights Out writes the photo's file name under it in Develop; absent means off. */
  lightsOutShowFileName?: boolean;
  focusPointColor?: FocusPointColor;
  externalEditors?: ExternalEditor[];
}

export type ExternalEditFormat = 'tiff' | 'jpeg';
export const EXTERNAL_EDIT_FORMATS: ExternalEditFormat[] = ['tiff', 'jpeg'];
export const EXTERNAL_EDIT_FORMAT_LABELS: Record<ExternalEditFormat, string> = { tiff: 'TIFF', jpeg: 'JPEG' };

/** A user-approved application that can receive rendered TIFF/JPEG derivatives. */
export interface ExternalEditor {
  id: string;
  name: string;
  path: string;
  /** The copy to render for this editor; missing asks each time. */
  format?: ExternalEditFormat;
}

/** An editor found in its standard install location (`detect_external_editors`). */
export interface DetectedEditor {
  name: string;
  path: string;
  format: ExternalEditFormat;
}

/**
 * A brush's settings. Flow (what each stroke adds) and Density (the most strokes build up to) are
 * Lightroom Classic's, in percent; every stroke keeps the values it was painted with (Plan item 167).
 */
export interface BrushSettings {
  density: number;
  feather: number;
  flow: number;
  size: number;
  /** Paint only what looks like the photo under the brush; the Masks panel's brush only (Plan item 176). */
  smart: boolean;
  tool: ToolType;
}

/**
 * The Masks panel's brush, the AI panel's brush (Plan item 111) and Relight's Remove Brush (Plan item 169),
 * each with its own settings.
 */
export enum BrushKind {
  Mask = 'mask',
  Ai = 'ai',
  Relight = 'relight',
}

export const DEFAULT_BRUSH_SETTINGS: BrushSettings = {
  size: 50,
  feather: 50,
  flow: 100,
  density: 100,
  smart: false,
  tool: ToolType.Brush,
};

export const BRUSH_SIZE_MIN = 1;
export const BRUSH_SIZE_MAX = 1000;
export const BRUSH_FEATHER_MAX = 100;

export const stepBrushSize = (size: number, direction: 1 | -1) => {
  const step = Math.max(1, Math.round(size * 0.1));
  return Math.min(BRUSH_SIZE_MAX, Math.max(BRUSH_SIZE_MIN, size + direction * step));
};

export enum LibraryViewMode {
  Flat = 'flat',
  Recursive = 'recursive',
}

export const EditedStatus = {
  All: 'all',
  EditedOnly: 'editedOnly',
  UneditedOnly: 'uneditedOnly',
} as const;

export type EditedStatus = (typeof EditedStatus)[keyof typeof EditedStatus];

export type RatingComparison = 'atMost' | 'exactly' | 'atLeast';

export const RATING_COMPARISONS: Array<RatingComparison> = ['atMost', 'exactly', 'atLeast'];

export const RATING_COMPARISON_SYMBOLS: Record<RatingComparison, string> = {
  atMost: '≤',
  exactly: '=',
  atLeast: '≥',
};

export interface FilterCriteria {
  colors: Array<string>;
  flags?: Array<'rejected' | 'selected' | 'deferred' | 'unflagged'>;
  rating: number;
  ratingComparison?: RatingComparison;
  /** The file types shown; empty shows every type. */
  fileTypes: ImageFileType[];
  editedStatus?: EditedStatus;
  /** Only photos in a stack (a collapsed stack shows as its top photo); absent or false filters nothing. */
  stacked?: boolean;
  /** The metadata filter bar's picks per column; absent or empty filters nothing. */
  metadata?: MetadataPicks;
}

export interface Folder {
  children: any;
  id?: string | undefined;
  name?: string | undefined;
  imageCount?: number;
}

/** A photo's finishing LUT as the Library shows it (Rust `LutMark`). */
export interface LutMark {
  name: string;
  /** The fingerprint of the table the edit embeds; absent when the edit names only the LUT's file. */
  fingerprint?: string;
}

/** What the Library shows about a photo's edit (Rust `EditState`); `is_upscaled` and `lut` are absent when off. */
export interface ImageEditState {
  is_edited: boolean;
  is_upscaled?: boolean;
  lut?: LutMark | null;
}

export interface ImageFile extends ImageEditState {
  modified: number;
  path: string;
  /** The source file's size in bytes; missing in catalog snapshots saved before `1.127.1`. */
  size?: number;
  rating: number;
  tags: Array<string> | null;
  exif: { [key: string]: string } | null;
  is_virtual_copy: boolean;
  is_cloud_placeholder: boolean;
  is_raw: boolean;
  group_id: string | null;
  xmpStack?: XmpStackMetadata | null;
  /** Rating, edit state, tags, and stack are placeholders until `image-metadata-loaded` arrives. */
  metadataPending?: boolean;
}

export interface Option {
  /** An on/off entry: a check mark shows while it is on. */
  checked?: boolean;
  color?: string;
  disabled?: boolean;
  icon?: any;
  isDestructive?: boolean;
  label?: string;
  onClick?(): void;
  onRightClick?(): void;
  /** What a click with Shift held does instead of `onClick`. */
  onShiftClick?(): void;
  /** The bound key, shown at the right edge (menu bar entries). */
  shortcut?: string;
  submenu?: any;
  type?: string;
}

export enum Orientation {
  Horizontal = 'horizontal',
  Vertical = 'vertical',
}

export interface Preset {
  adjustments: Partial<Adjustments>;
  folder?: Folder;
  id: string;
  name: string;
  includeMasks?: boolean;
  includeCropTransform?: boolean;
  presetType?: 'tool' | 'style';
}

export interface Progress {
  completed?: number;
  current?: number;
  total: number;
}

export interface SelectedImage {
  /** The white the camera balanced for, for a RAW with Kelvin white balance (`load_image`'s `as_shot_white`). */
  asShotWhite?: TemperatureTint | null;
  exif: any;
  group_id?: string | null;
  height: number;
  isRaw: boolean;
  isReady: boolean;
  metadata?: any;
  original_base64?: string;
  originalUrl: string | null;
  path: string;
  thumbnailUrl: string;
  width: number;
}

export interface SortCriteria {
  key: string;
  label?: string;
  order: string;
}

export interface SupportedTypes {
  nonRaw: Array<string>;
  raw: Array<string>;
}

export enum LibraryDisplayMode {
  Grid = 'grid',
  Cull = 'cull',
  List = 'list',
}

export type ThumbnailSize = number;

export const MIN_THUMBNAIL_SIZE = 100;
export const MAX_THUMBNAIL_SIZE = 480;
export const THUMBNAIL_SIZE_STEP = 10;
export const THUMBNAIL_SIZE_WHEEL_STEP = 20;

const LEGACY_THUMBNAIL_SIZES: Record<string, number> = {
  small: 160,
  medium: 240,
  large: 320,
};

export function clampThumbnailSize(size: number): number {
  return Math.max(MIN_THUMBNAIL_SIZE, Math.min(MAX_THUMBNAIL_SIZE, size));
}

export function parseThumbnailSize(raw: unknown, fallback: number): number {
  if (typeof raw === 'string' && raw in LEGACY_THUMBNAIL_SIZES) {
    return LEGACY_THUMBNAIL_SIZES[raw];
  }
  const parsed = Number(raw);
  return isNaN(parsed) ? fallback : clampThumbnailSize(parsed);
}

export interface TransformState {
  positionX: number;
  positionY: number;
  scale: number;
}

export interface UiVisibility {
  folderTree: boolean;
  filmstrip: boolean;
  /** The bottom toolbar row (rating, flags, Productivity, zoom); Shift+T by default. */
  bottomToolbar: boolean;
  quickFilter?: boolean;
  editorExif?: boolean;
  // The Metadata or Tagging panel next to the library grid (at most one is set)
  libraryMetadata?: boolean;
  libraryTagging?: boolean;
  /** The metadata filter bar above the Library grid. */
  metadataFilterBar?: boolean;
  /** View → Show Focus Point: the camera's AF area over the photo in Develop. */
  focusPoint?: boolean;
  /** Develop's left panel (Plan item 49), shown or collapsed to its strip; F7 in Develop. */
  developLeftPanel?: boolean;
  // Its sections, open or closed (`utils/developLeftPanel.ts`)
  developPresets?: boolean;
  developProfiles?: boolean;
  developLuts?: boolean;
  developSnapshots?: boolean;
  developHistory?: boolean;
}

export interface WaveformData {
  blue: string;
  green: string;
  height: number;
  luma: string;
  red: string;
  rgb: string;
  parade: string;
  vectorscope: string;
  width: number;
}

export interface CullingSettings {
  similarityThreshold: number;
  blurThreshold: number;
  groupSimilar: boolean;
  filterBlurry: boolean;
}

export interface ImageAnalysisResult {
  path: string;
  qualityScore: number;
  sharpnessMetric: number;
  centerFocusMetric: number;
  exposureMetric: number;
  width: number;
  height: number;
}

export interface CullGroup {
  representative: ImageAnalysisResult;
  duplicates: ImageAnalysisResult[];
}

export interface CullingSuggestions {
  similarGroups: CullGroup[];
  blurryImages: ImageAnalysisResult[];
  failedPaths: string[];
}

export interface KeybindHandler {
  shouldFire?: () => boolean;
  execute: (event: KeyboardEvent) => void;
}

export type AlbumItem = Album | AlbumGroup;

export interface Album {
  type: 'album';
  id: string;
  name: string;
  icon?: string;
  images: string[];
}

export interface AlbumGroup {
  type: 'group';
  id: string;
  name: string;
  icon?: string;
  children: AlbumItem[];
}

/**
 * A smart album (Plan item 78): its photos are found by `rules` across the library. Saved apart from the album tree
 * (`smart_albums.json`); `parentId` names its group, and one whose group is gone shows at the top level.
 */
export interface SmartAlbum {
  id: string;
  name: string;
  icon?: string;
  parentId?: string;
  rules: LibraryRuleSet;
}
