import { useState, useMemo, useEffect } from 'react';
import type { ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Check,
  ChevronDown,
  ChevronRight,
  ClipboardList,
  Copyright,
  FileText,
  Info,
  MapPin,
  Plus,
  Star,
  Tag,
  X,
  User,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { motion, AnimatePresence } from 'framer-motion';
import { useTranslation } from 'react-i18next';
import clsx from 'clsx';
import { Invokes, SelectedImage } from '../../ui/AppProperties';
import Text from '../../ui/Text';
import CustomLabelChip from '../../ui/CustomLabelChip';
import Dropdown from '../../ui/Dropdown';
import PanelHeader from '../../ui/PanelHeader';
import KeywordChipLabel from '../../ui/KeywordChipLabel';
import MetadataPresetBar from './MetadataPresetBar';
import { TextColors, TextVariants, TextWeights } from '../../../types/typography';
import { IconAperture, IconShutter, IconIso, IconFocalLength, IconLens, IconCamera } from '../editor/ExifIcons';
import { useEditorStore } from '../../../store/useEditorStore';
import { useLibraryStore } from '../../../store/useLibraryStore';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { useProcessStore } from '../../../store/useProcessStore';
import { useLibraryActions } from '../../../hooks/useLibraryActions';
import { useColorLabels } from '../../../hooks/useColorLabels';
import { isLutNotSaved, useLutFingerprints } from '../../../hooks/useLuts';
import { getDisplayFilename } from '../../../utils/outputNaming';
import { getImageDimensions } from '../../../utils/imageDimensions';
import { isImageFlagTag } from '../../../utils/imageFlags';
import { exifFocalLength, exifIsoSpeed, exifText, formatCameraName } from '../../../utils/exifValues';
import { formatBytes } from '../../../utils/formatBytes';
import {
  COPYRIGHT_STATUSES,
  CopyrightStatus,
  IPTC_FIELD_KEYS,
  IPTC_GROUPS,
  IptcGroup,
  metadataFieldText,
} from '../../../utils/iptcFields';
import {
  USER_TAG_PREFIX,
  formatKeyword,
  getActiveKeywordSet,
  isSameKeyword,
  parseKeywordPath,
} from '../../../utils/keywords';

interface CameraSetting {
  format?(value: number): string | number;
  label: string;
}

interface CameraSettings {
  [index: string]: CameraSetting;
  ExposureTime: CameraSetting;
  FNumber: CameraSetting;
  FocalLengthIn35mmFilm: CameraSetting;
  LensModel: CameraSetting;
  PhotographicSensitivity: CameraSetting;
}

interface GPSData {
  altitude: number | null;
  lat: number | null;
  lon: number | null;
}

interface MetaDataItemProps {
  label: string;
  value: any;
}

function formatExifTag(str: string) {
  if (!str) return '';
  return str.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/([A-Z])([A-Z][a-z])/g, '$1 $2');
}

function parseDms(dmsString: string) {
  if (!dmsString) return null;
  const parts = dmsString.match(/(\d+\.?\d*)\s+deg\s+(\d+\.?\d*)\s+min\s+(\d+\.?\d*)\s+sec/);
  if (!parts) return null;
  const degrees = parseFloat(parts[1]);
  const minutes = parseFloat(parts[2]);
  const seconds = parseFloat(parts[3]);
  return degrees + minutes / 60 + seconds / 3600;
}

const CAMERA_ICONS: Record<string, React.FC> = {
  FNumber: IconAperture,
  ExposureTime: IconShutter,
  PhotographicSensitivity: IconIso,
  FocalLengthIn35mmFilm: IconFocalLength,
};

interface CameraDetailRowProps {
  icon: React.FC;
  label: string;
  value: string;
}

function CameraDetailRow({ icon: Icon, label, value }: CameraDetailRowProps) {
  return (
    <div
      className="flex items-center gap-2 bg-surface border border-surface px-3 py-2 rounded-xl cursor-default"
      data-tooltip={label}
    >
      <span className="text-text-secondary opacity-90 flex items-center justify-center shrink-0">
        <Icon />
      </span>
      <Text
        as="span"
        variant={TextVariants.small}
        weight={TextWeights.medium}
        color={TextColors.primary}
        className="truncate"
      >
        {value}
      </Text>
    </div>
  );
}

function MetadataItem({ label, value }: MetaDataItemProps) {
  const { t } = useTranslation();
  const [isHovered, setIsHovered] = useState(false);
  const [copied, setCopied] = useState(false);

  const strValue = String(value);

  const handleCopy = async (e: React.MouseEvent) => {
    e.stopPropagation();
    try {
      await navigator.clipboard.writeText(strValue);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (err) {
      console.error('Failed to copy', err);
    }
  };

  return (
    <div className="flex justify-between items-start gap-4 compact:gap-2 py-1.5 px-2 rounded-md hover:bg-card-active transition-colors cursor-default">
      <Text
        variant={TextVariants.small}
        color={TextColors.secondary}
        weight={TextWeights.medium}
        className="shrink-0 mt-0.5"
      >
        {label}
      </Text>
      <div
        className="grid cursor-pointer text-right min-w-0 flex-1"
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => {
          setIsHovered(false);
          setCopied(false);
        }}
        onClick={handleCopy}
        data-tooltip={strValue.length > 500 ? strValue.slice(0, 500) + '...' : strValue}
      >
        <Text
          variant={TextVariants.small}
          color={TextColors.primary}
          className={clsx(
            'col-start-1 row-start-1 break-words min-w-0 text-right line-clamp-3 transition-opacity duration-200 ease-in-out select-none',
            isHovered ? 'opacity-0' : 'opacity-100',
          )}
        >
          {strValue}
        </Text>
        <span
          aria-hidden={!isHovered}
          className={clsx(
            'col-start-1 row-start-1 text-xs font-medium text-text-primary select-none transition-opacity duration-200 ease-in-out pointer-events-none flex items-center justify-end h-full',
            isHovered ? 'opacity-100' : 'opacity-0',
          )}
        >
          {copied ? t('editor.metadata.copied') : t('editor.metadata.copy')}
        </span>
      </div>
    </div>
  );
}

interface EditableMetadataItemProps {
  label: string;
  value: string;
  /** Several lines: Enter saves, Shift+Enter starts a new line. */
  multiline?: boolean;
  onSave: (val: string) => void;
}

const FIELD_INPUT_CLASS =
  'bg-bg-secondary border border-accent rounded-sm px-2 py-0.5 text-xs text-text-primary text-right outline-hidden w-full shadow-sm focus:ring-1 focus:ring-accent/30';

function EditableMetadataItem({ label, value, multiline = false, onSave }: EditableMetadataItemProps) {
  const { t } = useTranslation();
  const [isEditing, setIsEditing] = useState(false);
  const [localValue, setLocalValue] = useState(value || '');

  useEffect(() => {
    setLocalValue(value || '');
    setIsEditing(false);
  }, [value]);

  const handleSave = () => {
    setIsEditing(false);
    const trimmedLocal = localValue.trim();
    const trimmedProp = (value || '').trim();
    if (trimmedLocal !== trimmedProp) {
      onSave(trimmedLocal);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement | HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !(multiline && e.shiftKey)) {
      e.preventDefault();
      handleSave();
    }
    if (e.key === 'Escape') {
      setLocalValue(value || '');
      setIsEditing(false);
    }
  };

  const inputProps = {
    autoFocus: true,
    value: localValue,
    onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setLocalValue(e.target.value),
    onBlur: handleSave,
    onKeyDown: handleKeyDown,
  };

  return (
    <div
      className={clsx(
        'flex justify-between gap-4 compact:gap-2 py-1 px-2 rounded-md',
        multiline ? 'items-start' : 'items-center',
      )}
    >
      <Text
        variant={TextVariants.small}
        color={TextColors.secondary}
        weight={TextWeights.medium}
        className={clsx('shrink-0 truncate', multiline && 'mt-1')}
      >
        {label}
      </Text>

      <div className="w-[55%] shrink-0">
        {isEditing ? (
          multiline ? (
            <textarea {...inputProps} className={clsx(FIELD_INPUT_CLASS, 'resize-none')} rows={4} />
          ) : (
            <input {...inputProps} type="text" className={FIELD_INPUT_CLASS} />
          )
        ) : (
          <div
            onClick={() => setIsEditing(true)}
            className={clsx(
              'text-xs px-2 py-0.5 min-h-[24px] flex items-center justify-end rounded-sm cursor-text border transition-colors text-right w-full text-text-primary bg-bg-secondary/40 border-surface/50 hover:bg-bg-secondary/80 hover:border-text-tertiary/40',
              multiline ? 'whitespace-pre-line line-clamp-4 wrap-anywhere' : 'truncate',
            )}
            data-tooltip={value ? t('editor.metadata.clickToEdit') : t('editor.metadata.emptyClickToAdd')}
          >
            {value}
          </div>
        )}
      </div>
    </div>
  );
}

interface CopyrightStatusItemProps {
  label: string;
  value: string;
  onSave: (val: string) => void;
}

/** Lightroom's Copyright Status: Unknown (no value), Copyrighted or Public Domain. */
function CopyrightStatusItem({ label, value, onSave }: CopyrightStatusItemProps) {
  const { t } = useTranslation();
  const current = COPYRIGHT_STATUSES.find((status) => status === value) ?? CopyrightStatus.Unknown;
  const statusLabels: Record<CopyrightStatus, string> = {
    [CopyrightStatus.Unknown]: t('editor.metadata.copyrightStatus.unknown'),
    [CopyrightStatus.Copyrighted]: t('editor.metadata.copyrightStatus.copyrighted'),
    [CopyrightStatus.PublicDomain]: t('editor.metadata.copyrightStatus.publicDomain'),
  };

  return (
    <div className="flex justify-between items-center gap-4 compact:gap-2 py-1 px-2 rounded-md">
      <Text
        variant={TextVariants.small}
        color={TextColors.secondary}
        weight={TextWeights.medium}
        className="shrink-0 truncate"
      >
        {label}
      </Text>
      <Dropdown
        className="w-[55%] shrink-0"
        triggerClassName="bg-bg-secondary/40 h-7 compact:h-6 px-2"
        onChange={(status) => status !== current && onSave(status)}
        options={COPYRIGHT_STATUSES.map((status) => ({ label: statusLabels[status], value: status }))}
        value={current}
      />
    </div>
  );
}

interface MetadataCardProps {
  icon: ReactNode;
  title: string;
  isExpanded: boolean;
  onToggle(): void;
  bodyClassName: string;
  children: ReactNode;
}

/** A card of the panel that folds open from its title row. */
function MetadataCard({ icon, title, isExpanded, onToggle, bodyClassName, children }: MetadataCardProps) {
  return (
    <div className="bg-surface rounded-xl overflow-hidden">
      <button
        onClick={onToggle}
        className="w-full flex items-center justify-between p-3 compact:p-2 hover:bg-card-active transition-colors"
      >
        <Text as="span" variant={TextVariants.label} color={TextColors.primary} className="flex items-center gap-2">
          {icon} {title}
        </Text>
        <Text color={TextColors.secondary}>{isExpanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}</Text>
      </button>

      <AnimatePresence initial={false}>
        {isExpanded && (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.25, ease: [0.4, 0, 0.2, 1] }}
            className="overflow-hidden"
          >
            <div className={clsx('pt-2 border-t border-surface/50 flex flex-col', bodyClassName)}>{children}</div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

const IPTC_GROUP_ICONS: Record<IptcGroup, LucideIcon> = {
  [IptcGroup.Content]: FileText,
  [IptcGroup.Contact]: User,
  [IptcGroup.Image]: MapPin,
  [IptcGroup.Status]: ClipboardList,
  [IptcGroup.Copyright]: Copyright,
};

const KEY_CAMERA_SETTINGS_MAP: CameraSettings = {
  FNumber: {
    format: (value: number) => {
      const fStr = String(value);
      return fStr.toLowerCase().startsWith('f') ? fStr : `f/${fStr}`;
    },
    label: 'Aperture',
  },
  ExposureTime: {
    format: (value: number) => (String(value).endsWith('s') ? value : `${value}s`),
    label: 'Shutter Speed',
  },
  PhotographicSensitivity: {
    format: (value: number) => `${value}`,
    label: 'ISO',
  },
  FocalLengthIn35mmFilm: {
    format: (value: number) => (String(value).endsWith('mm') ? value : `${value} mm`),
    label: 'Focal Length',
  },
  LensModel: {
    format: (value: number) => String(value).replace(/"/g, ''),
    label: 'Lens',
  },
};

// The photo whose metadata is shown; a Library photo has no loaded preview, so its thumbnail is optional.
type MetadataImage = Pick<SelectedImage, 'exif' | 'height' | 'path' | 'width'> & { thumbnailUrl?: string };

interface MetadataPanelProps {
  onClose?(): void;
}

export default function MetadataPanel({ onClose }: MetadataPanelProps) {
  const { t } = useTranslation();
  const [isOrganizationExpanded, setIsOrganizationExpanded] = useState(false);
  const [expandedIptcGroups, setExpandedIptcGroups] = useState<ReadonlySet<IptcGroup>>(new Set());
  const [tagInputValue, setTagInputValue] = useState('');
  const [isTagInputFocused, setIsTagInputFocused] = useState(false);
  const editorImage = useEditorStore((s) => s.selectedImage);
  const libraryActivePath = useLibraryStore((s) => s.libraryActivePath);
  const multiSelectedPaths = useLibraryStore((s) => s.multiSelectedPaths);
  const imageList = useLibraryStore((s) => s.imageList);
  const imageRatings = useLibraryStore((s) => s.imageRatings);
  const appSettings = useSettingsStore((s) => s.appSettings);
  const thumbnails = useProcessStore((s) => s.thumbnails);
  const lutFingerprints = useLutFingerprints();

  const { handleRate, handleSetColorLabel, handleTagsChanged, handleUpdateExif } = useLibraryActions();

  // In Develop the photo being edited; next to the Library grid the active photo, sized from its EXIF.
  const selectedImage = useMemo((): MetadataImage | null => {
    if (editorImage) return editorImage;
    const image = imageList.find((img) => img.path === libraryActivePath);
    if (!image) return null;
    const dimensions = getImageDimensions(image.exif);
    return { path: image.path, exif: image.exif, width: dimensions?.width ?? 0, height: dimensions?.height ?? 0 };
  }, [editorImage, imageList, libraryActivePath]);

  const rating = selectedImage ? imageRatings[selectedImage.path] || 0 : 0;
  const listedImage = selectedImage ? imageList.find((img) => img.path === selectedImage.path) : undefined;
  const tags = listedImage?.tags || [];
  const lutMark = listedImage?.lut ?? null;
  const isLutMissing = isLutNotSaved(lutMark, lutFingerprints);
  const liveThumbnailUrl = selectedImage ? thumbnails[selectedImage.path] : undefined;

  // Develop changes only the photo being edited; the Library changes its whole selection.
  const targetPaths = editorImage
    ? [editorImage.path]
    : multiSelectedPaths?.length > 0
      ? multiSelectedPaths
      : selectedImage
        ? [selectedImage.path]
        : [];

  const { cameraGridSettings, cameraName, lensSetting, gpsData, otherExifEntries } = useMemo(() => {
    const exif = selectedImage?.exif || {};

    const cameraGridKeys = ['ExposureTime', 'FNumber', 'PhotographicSensitivity', 'FocalLengthIn35mmFilm'];
    const cameraGridSettings = cameraGridKeys.map((key) => {
      const value =
        key === 'FocalLengthIn35mmFilm'
          ? exifFocalLength(exif)
          : key === 'PhotographicSensitivity'
            ? exifIsoSpeed(exif)
            : exif[key];
      const hasValue = value !== undefined && value !== null && value !== '';

      const translatedLabel =
        key === 'FNumber'
          ? t('editor.metadata.camera.aperture')
          : key === 'ExposureTime'
            ? t('editor.metadata.camera.shutterSpeed')
            : key === 'PhotographicSensitivity'
              ? t('editor.metadata.camera.iso')
              : key === 'FocalLengthIn35mmFilm'
                ? t('editor.metadata.camera.focalLength')
                : '';

      return {
        key: key,
        label: translatedLabel,
        value:
          hasValue && KEY_CAMERA_SETTINGS_MAP[key].format
            ? KEY_CAMERA_SETTINGS_MAP[key].format!(value as number)
            : hasValue
              ? value
              : '-',
      };
    });

    const lensValue = exif['LensModel'];
    const hasLensValue = lensValue !== undefined && lensValue !== null && lensValue !== '';
    const lensSetting = {
      key: 'LensModel',
      label: t('editor.metadata.camera.lens'),
      value:
        hasLensValue && KEY_CAMERA_SETTINGS_MAP['LensModel'].format
          ? KEY_CAMERA_SETTINGS_MAP['LensModel'].format(lensValue as number)
          : hasLensValue
            ? lensValue
            : '-',
    };

    const cameraName = formatCameraName(exifText(exif.Make), exifText(exif.Model)) || '-';

    const latStr = exif.GPSLatitude;
    const latRef = exif.GPSLatitudeRef;
    const lonStr = exif.GPSLongitude;
    const lonRef = exif.GPSLongitudeRef;

    const gpsData: GPSData = { lat: null, lon: null, altitude: exif.GPSAltitude || null };
    if (latStr && latRef && lonStr && lonRef) {
      const parsedLat = parseDms(latStr);
      const parsedLon = parseDms(lonStr);
      if (parsedLat !== null && parsedLon !== null) {
        gpsData.lat = latRef.toUpperCase() === 'S' ? -parsedLat : parsedLat;
        gpsData.lon = lonRef.toUpperCase() === 'W' ? -parsedLon : parsedLon;
      }
    }

    const handledKeys = [...cameraGridKeys, 'Make', 'Model', 'LensModel', ...IPTC_FIELD_KEYS];
    const otherExifEntries = Object.entries(exif)
      .filter(([key]) => !handledKeys.includes(key))
      .sort(([keyA], [keyB]) => keyA.localeCompare(keyB));

    return { cameraGridSettings, cameraName, lensSetting, gpsData, otherExifEntries };
  }, [selectedImage?.exif, t]);

  const colorLabels = useColorLabels();
  const colorLabel = colorLabels.labelOf(tags);

  const currentTags = useMemo(() => {
    return tags
      .filter((t) => !t.startsWith('color:') && !isImageFlagTag(t))
      .map((t) => ({
        tag: t.startsWith(USER_TAG_PREFIX) ? t.substring(USER_TAG_PREFIX.length) : t,
        isUser: t.startsWith(USER_TAG_PREFIX),
      }))
      .sort((a, b) => a.tag.localeCompare(b.tag));
  }, [tags]);

  const hasGps = gpsData.lat !== null && gpsData.lon !== null;
  const fullPath = selectedImage?.path || '';
  const { baseName: fileName, isVirtualCopy } = getDisplayFilename(fullPath);
  const fileExtension = fileName.split('.').pop()?.toUpperCase() || 'FILE';
  const megapixels =
    selectedImage?.width && selectedImage?.height
      ? ((selectedImage.width * selectedImage.height) / 1000000).toFixed(1)
      : null;

  const keywordSetShortcuts = getActiveKeywordSet(appSettings)?.keywords.filter(Boolean) ?? [];

  const handleAddTag = async (tagToAdd: string) => {
    const newTagValue = parseKeywordPath(tagToAdd);
    if (newTagValue && !currentTags.some((t) => t.isUser && isSameKeyword(t.tag, newTagValue))) {
      try {
        const storedTag = await invoke<string>(Invokes.AddTagForPaths, {
          paths: targetPaths,
          tag: `${USER_TAG_PREFIX}${newTagValue}`,
        });

        const newTags = [...currentTags, { tag: storedTag.slice(USER_TAG_PREFIX.length), isUser: true }];
        handleTagsChanged(targetPaths, newTags);
        setTagInputValue('');
      } catch (err) {
        console.error(`Failed to add tag: ${err}`);
      }
    }
  };

  const handleRemoveTag = async (tagToRemove: { tag: string; isUser: boolean }) => {
    try {
      const prefixedTag = tagToRemove.isUser ? `${USER_TAG_PREFIX}${tagToRemove.tag}` : tagToRemove.tag;
      await invoke(Invokes.RemoveTagForPaths, { paths: targetPaths, tag: prefixedTag });

      const newTags = currentTags.filter((t) => t.tag !== tagToRemove.tag);
      handleTagsChanged(targetPaths, newTags);
    } catch (err) {
      console.error(`Failed to remove tag: ${err}`);
    }
  };

  const handleTagInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      handleAddTag(tagInputValue);
    }
    e.stopPropagation();
  };

  return (
    <div className="flex flex-col h-full">
      <PanelHeader
        icon={onClose && <Info size={18} />}
        title={t('editor.metadata.title')}
        actions={
          onClose && (
            <button
              className="p-1 rounded-md text-text-secondary hover:text-text-primary hover:bg-surface transition-colors"
              onClick={onClose}
              type="button"
            >
              <X size={18} />
            </button>
          )
        }
      />
      <div className="grow overflow-y-auto p-4 compact:p-2.5 custom-scrollbar">
        {selectedImage ? (
          <div className="flex flex-col section-stack">
            <div>
              <Text variant={TextVariants.heading} className="mb-3 compact:mb-1.5 compact:text-sm">
                {t('editor.metadata.fileInfo.title')}
              </Text>
              <div className="bg-surface border border-surface rounded-xl p-3.5 compact:p-2 flex flex-col gap-2 cursor-default relative min-h-[5.5rem] overflow-hidden">
                {(liveThumbnailUrl || selectedImage?.thumbnailUrl) && (
                  <div
                    className="absolute inset-y-0 right-0 w-2/3 pointer-events-none opacity-20"
                    style={{
                      backgroundImage: `url(${liveThumbnailUrl || selectedImage.thumbnailUrl})`,
                      backgroundPosition: 'right center',
                      backgroundSize: 'cover',
                      filter: 'grayscale(100%)',
                      maskImage: 'linear-gradient(to right, transparent 5%, black 80%)',
                      WebkitMaskImage: 'linear-gradient(to right, transparent 5%, black 80%)',
                    }}
                  />
                )}

                <div className="flex justify-between items-start gap-4 compact:gap-2 relative z-10">
                  <Text weight={TextWeights.semibold} color={TextColors.primary} className="truncate drop-shadow-sm">
                    {fileName || '-'}
                  </Text>
                  <div className="flex items-center gap-1.5 shrink-0">
                    {isVirtualCopy && (
                      <div
                        className="bg-bg-primary/80 backdrop-blur-md text-text-secondary font-bold text-[10px] rounded-md px-2 py-1 tracking-wider uppercase shadow-sm border border-surface/50"
                        data-tooltip={t('editor.metadata.fileInfo.virtualCopy')}
                      >
                        VC
                      </div>
                    )}
                    <div className="bg-bg-primary/80 backdrop-blur-md text-text-secondary font-bold text-[10px] rounded-md px-2 py-1 tracking-wider uppercase shadow-sm border border-surface/50">
                      {fileExtension}
                    </div>
                  </div>
                </div>

                <div className="flex flex-col gap-0.5 relative z-10">
                  <Text variant={TextVariants.small} color={TextColors.secondary} className="truncate drop-shadow-sm">
                    {selectedImage.width && selectedImage.height
                      ? t('editor.metadata.fileInfo.dimensions', {
                          width: selectedImage.width,
                          height: selectedImage.height,
                          megapixels,
                        })
                      : t('editor.metadata.fileInfo.emptyDimensions')}
                  </Text>
                  {listedImage?.size !== undefined && (
                    <Text variant={TextVariants.small} color={TextColors.secondary} className="truncate drop-shadow-sm">
                      {formatBytes(listedImage.size, t, 1)}
                    </Text>
                  )}
                  <Text variant={TextVariants.small} color={TextColors.secondary} className="truncate drop-shadow-sm">
                    {selectedImage.exif?.DateTimeOriginal || '-'}
                  </Text>
                  {lutMark && (
                    <Text
                      variant={TextVariants.small}
                      color={TextColors.secondary}
                      className="truncate drop-shadow-sm"
                      data-tooltip={isLutMissing ? t('ui.lut.notSaved') : undefined}
                    >
                      {t('editor.metadata.fileInfo.lut', { name: lutMark.name })}
                      {isLutMissing && (
                        <span className="text-accent"> · {t('editor.metadata.fileInfo.lutNotSaved')}</span>
                      )}
                    </Text>
                  )}
                </div>
              </div>
            </div>

            <div>
              <Text variant={TextVariants.heading} className="mb-3 compact:mb-1.5 compact:text-sm">
                {t('editor.metadata.camera.title')}
              </Text>
              <div className="flex flex-col gap-2">
                <div className="grid grid-cols-2 gap-2">
                  {cameraGridSettings.map((item: any) => {
                    const Icon = CAMERA_ICONS[item.key];
                    return (
                      <div
                        key={item.key}
                        className="flex items-center gap-2 bg-surface border border-surface px-3 py-2 rounded-xl cursor-default"
                        data-tooltip={item.label}
                      >
                        {Icon && (
                          <span className="text-text-secondary opacity-90 flex items-center justify-center shrink-0">
                            <Icon />
                          </span>
                        )}
                        <Text
                          as="span"
                          variant={TextVariants.small}
                          color={TextColors.primary}
                          weight={TextWeights.medium}
                          className="truncate"
                        >
                          {item.value}
                        </Text>
                      </div>
                    );
                  })}
                </div>

                <CameraDetailRow icon={IconCamera} label={t('editor.metadata.camera.model')} value={cameraName} />
                <CameraDetailRow icon={IconLens} label={lensSetting.label} value={String(lensSetting.value)} />
              </div>
            </div>

            <div>
              <Text variant={TextVariants.heading} className="mb-3 compact:mb-1.5 compact:text-sm">
                {t('editor.metadata.iptc.title')}
              </Text>
              <div className="flex flex-col gap-2">
                <MetadataPresetBar
                  path={selectedImage.path}
                  exif={selectedImage.exif}
                  onApply={(fields) => handleUpdateExif(targetPaths, fields)}
                />
                {IPTC_GROUPS.map(({ group, fields }) => {
                  const GroupIcon = IPTC_GROUP_ICONS[group];
                  return (
                    <MetadataCard
                      key={group}
                      icon={<GroupIcon size={16} />}
                      title={t(`editor.metadata.iptc.groups.${group}`)}
                      isExpanded={expandedIptcGroups.has(group)}
                      onToggle={() =>
                        setExpandedIptcGroups((expanded) => {
                          const next = new Set(expanded);
                          if (!next.delete(group)) next.add(group);
                          return next;
                        })
                      }
                      bodyClassName="px-2 pb-3 gap-0.5"
                    >
                      {fields.map((field) => {
                        const label = t(`editor.metadata.fields.${field.label}`);
                        const value = metadataFieldText(selectedImage.exif, field.key);
                        const onSave = (newValue: string) => handleUpdateExif(targetPaths, { [field.key]: newValue });
                        return field.input === 'copyrightStatus' ? (
                          <CopyrightStatusItem key={field.key} label={label} value={value} onSave={onSave} />
                        ) : (
                          <EditableMetadataItem
                            key={field.key}
                            label={label}
                            multiline={field.input === 'lines'}
                            value={value}
                            onSave={onSave}
                          />
                        );
                      })}
                    </MetadataCard>
                  );
                })}
              </div>
            </div>

            <div>
              <Text variant={TextVariants.heading} className="mb-3 compact:mb-1.5 compact:text-sm">
                {t('editor.metadata.organization.title')}
              </Text>
              <MetadataCard
                icon={<Tag size={16} />}
                title={t('editor.metadata.organization.ratingLabels')}
                isExpanded={isOrganizationExpanded}
                onToggle={() => setIsOrganizationExpanded(!isOrganizationExpanded)}
                bodyClassName="px-4 compact:px-3 pb-4 compact:pb-2.5 gap-4 compact:gap-2"
              >
                <div>
                  <Text
                    variant={TextVariants.small}
                    color={TextColors.primary}
                    weight={TextWeights.semibold}
                    className="uppercase tracking-wider mb-2 block"
                  >
                    {t('editor.metadata.organization.rating')}
                  </Text>
                  <div className="flex items-center gap-2">
                    {[1, 2, 3, 4, 5].map((star) => (
                      <button
                        key={star}
                        onClick={() => handleRate(star, targetPaths)}
                        className="focus:outline-hidden transition-transform active:scale-95 hover:scale-110"
                      >
                        <Star
                          size={20}
                          className={clsx(
                            'transition-colors duration-200',
                            star <= rating
                              ? 'fill-accent text-accent'
                              : 'fill-transparent text-text-secondary hover:text-text-primary',
                          )}
                        />
                      </button>
                    ))}
                  </div>
                </div>
                <div>
                  <Text
                    variant={TextVariants.small}
                    color={TextColors.primary}
                    weight={TextWeights.semibold}
                    className="uppercase tracking-wider mb-2 block"
                  >
                    {t('editor.metadata.organization.colorLabel')}
                  </Text>
                  <div className="flex flex-wrap gap-2">
                    <button
                      onClick={() => handleSetColorLabel(null, targetPaths)}
                      className={clsx(
                        'w-5 h-5 rounded-full flex items-center justify-center transition-all hover:scale-110',
                        colorLabel === null
                          ? 'ring-2 ring-text-secondary ring-offset-1 ring-offset-bg-primary'
                          : 'opacity-50 hover:opacity-100 hover:ring-2 hover:ring-text-secondary/20',
                      )}
                      data-tooltip={t('editor.metadata.organization.none')}
                    >
                      <X size={12} className="text-text-tertiary" />
                    </button>
                    {colorLabels.slots.map(({ slot, color, name }) => (
                      <button
                        key={slot}
                        onClick={() => handleSetColorLabel(slot, targetPaths)}
                        className={clsx(
                          'w-5 h-5 rounded-full transition-all hover:scale-110',
                          colorLabel?.slot === slot
                            ? 'ring-2 ring-white ring-offset-1 ring-offset-bg-primary'
                            : 'hover:ring-2 hover:ring-white/20',
                        )}
                        style={{ backgroundColor: color }}
                        data-tooltip={name}
                      >
                        {colorLabel?.slot === slot && <Check size={12} className="text-black/50 mx-auto" />}
                      </button>
                    ))}
                    {colorLabel && colorLabel.slot === null && (
                      <CustomLabelChip
                        label={colorLabel}
                        className="w-5 h-5 ring-2 ring-white ring-offset-1 ring-offset-bg-primary"
                      />
                    )}
                  </div>
                </div>
                <div>
                  <Text
                    variant={TextVariants.small}
                    color={TextColors.primary}
                    weight={TextWeights.semibold}
                    className="uppercase tracking-wider mb-2 block"
                  >
                    {t('editor.metadata.organization.tags')}
                  </Text>
                  <div className="flex flex-wrap gap-1 mb-2">
                    <AnimatePresence>
                      {currentTags.length > 0 ? (
                        currentTags.map((tagItem) => (
                          <motion.div
                            key={tagItem.tag}
                            layout
                            initial={{ opacity: 0, scale: 0.8 }}
                            animate={{ opacity: 1, scale: 1 }}
                            exit={{ opacity: 0, scale: 0.8 }}
                            className="flex items-center gap-1 bg-bg-primary px-2 py-1 rounded-md group cursor-pointer border border-surface hover:border-text-tertiary/50 transition-colors"
                            onClick={() => handleRemoveTag(tagItem)}
                          >
                            <Text
                              as="span"
                              variant={TextVariants.small}
                              color={TextColors.primary}
                              weight={TextWeights.medium}
                            >
                              <KeywordChipLabel tag={tagItem.tag} isAi={!tagItem.isUser} />
                            </Text>
                            <X size={10} className="opacity-50 group-hover:opacity-100" />
                          </motion.div>
                        ))
                      ) : (
                        <Text variant={TextVariants.small} className="italic text-text-secondary">
                          {t('editor.metadata.organization.noTags')}
                        </Text>
                      )}
                    </AnimatePresence>
                  </div>

                  <div
                    className={clsx(
                      'flex items-center bg-bg-primary border rounded-md px-2 py-1.5 transition-colors',
                      isTagInputFocused ? 'border-accent' : 'border-surface',
                    )}
                  >
                    <input
                      type="text"
                      value={tagInputValue}
                      onChange={(e) => setTagInputValue(e.target.value)}
                      onKeyDown={handleTagInputKeyDown}
                      onFocus={() => setIsTagInputFocused(true)}
                      onBlur={() => setIsTagInputFocused(false)}
                      placeholder={t('editor.metadata.organization.addTagPlaceholder')}
                      className="bg-transparent border-none outline-hidden text-xs w-full text-text-primary placeholder-text-tertiary"
                    />
                    <button
                      onClick={() => handleAddTag(tagInputValue)}
                      disabled={!tagInputValue.trim()}
                      className="text-text-secondary hover:text-accent disabled:opacity-30 transition-colors"
                    >
                      <Plus size={14} />
                    </button>
                  </div>
                  {keywordSetShortcuts.length > 0 && (
                    <div className="mt-2 flex flex-wrap gap-1">
                      {keywordSetShortcuts.map((shortcut) => (
                        <button
                          key={shortcut}
                          onClick={() => handleAddTag(shortcut)}
                          className="text-xs font-medium bg-bg-secondary hover:bg-card-active text-text-secondary px-1.5 py-0.5 rounded-sm border border-transparent hover:border-border-color transition-all"
                        >
                          {formatKeyword(shortcut)}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </MetadataCard>
            </div>

            {hasGps && gpsData?.lat && gpsData?.lon && (
              <div>
                <Text variant={TextVariants.heading} className="mb-3 compact:mb-1.5 compact:text-sm">
                  {t('editor.metadata.gps.title')}
                </Text>
                <div className="bg-surface border border-surface rounded-xl p-3 compact:p-2 flex flex-col gap-3 compact:gap-2">
                  <div className="relative rounded-md overflow-hidden shadow-sm">
                    <iframe
                      className="pointer-events-none"
                      frameBorder="0"
                      height="180"
                      loading="lazy"
                      marginHeight={0}
                      marginWidth={0}
                      scrolling="no"
                      src={`https://www.openstreetmap.org/export/embed.html?bbox=${gpsData.lon - 0.01}%2C${
                        gpsData.lat - 0.01
                      }%2C${gpsData.lon + 0.01}%2C${gpsData.lat + 0.01}&layer=mapnik&marker=${gpsData.lat}%2C${
                        gpsData.lon
                      }`}
                      width="100%"
                    ></iframe>
                    <a
                      className="absolute inset-0 cursor-pointer hover:bg-black/10 transition-colors"
                      href={`https://www.openstreetmap.org/?mlat=${gpsData.lat}&mlon=${gpsData.lon}#map=15/${gpsData.lat}/${gpsData.lon}`}
                      rel="noopener noreferrer"
                      target="_blank"
                      data-tooltip={t('editor.metadata.gps.clickToOpenTooltip')}
                    ></a>
                  </div>
                  <div className="flex flex-col gap-0.5">
                    <MetadataItem label={t('editor.metadata.gps.latitude')} value={gpsData.lat?.toFixed(6)} />
                    <MetadataItem label={t('editor.metadata.gps.longitude')} value={gpsData.lon?.toFixed(6)} />
                    {gpsData.altitude && (
                      <MetadataItem label={t('editor.metadata.gps.altitude')} value={`${gpsData.altitude} m`} />
                    )}
                  </div>
                </div>
              </div>
            )}

            {otherExifEntries.length > 0 && (
              <div>
                <Text variant={TextVariants.heading} className="mb-3 compact:mb-1.5 compact:text-sm">
                  {t('editor.metadata.extendedExif.title')}
                </Text>
                <div className="bg-surface border border-surface rounded-xl p-3 compact:p-2 flex flex-col gap-0.5 overflow-hidden">
                  {otherExifEntries.map(([tag, value]) => (
                    <MetadataItem key={tag} label={formatExifTag(tag)} value={value} />
                  ))}
                </div>
              </div>
            )}
          </div>
        ) : (
          <Text
            variant={TextVariants.heading}
            color={TextColors.secondary}
            weight={TextWeights.normal}
            className="text-center mt-4"
          >
            {t('editor.ai.noImageSelected')}
          </Text>
        )}
      </div>
    </div>
  );
}
