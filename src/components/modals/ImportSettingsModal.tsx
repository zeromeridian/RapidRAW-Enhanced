import { useState, useEffect, useCallback, useMemo, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { Camera, Files, FolderOpen, HardDrive, ImageOff, X } from 'lucide-react';
import clsx from 'clsx';
import Dropdown from '../ui/Dropdown';
import PanelHeader from '../ui/PanelHeader';
import PanelSection from '../ui/PanelSection';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Switch from '../ui/Switch';
import FilenameTemplateEditor from '../ui/FilenameTemplateEditor';
import NamedPresetBar from '../panel/right/NamedPresetBar';
import ImportSourceGrid from './ImportSourceGrid';
import ImportKeywordField from './ImportKeywordField';
import {
  ImportCandidate,
  ImportNameClash,
  ImportSettings,
  ImportVolume,
  isUniqueFilenameTemplate,
} from '../ui/ExportImportProperties';
import { Invokes } from '../ui/AppProperties';
import Text from '../ui/Text';
import { TextVariants } from '../../types/typography';
import { useFilenameTemplatePreview, useFilenameTemplates } from '../../hooks/useFilenameTemplates';
import { shownFilenameTemplate, textsForTemplate } from '../../utils/filenameTemplates';
import {
  ImportPreset,
  ImportPresetFields,
  applyImportPreset,
  createImportPreset,
  isImportPresetDirty,
  sanitizeImportPresets,
  updateImportPreset,
} from '../../utils/importPresets';
import {
  DATE_FOLDER_FORMATS,
  DEFAULT_DATE_FOLDER_FORMAT,
  monthNames,
  pickImportFiles,
  readLastImportSettings,
} from '../../utils/importSettings';
import { isPathWithin } from '../../utils/libraryViews';
import { sanitizeMetadataPresets } from '../../utils/metadataPresets';
import { presetDropdownOptions, sortPresetsByName } from '../../utils/namedPresets';
import { useSettingsStore } from '../../store/useSettingsStore';
import { useLibraryStore } from '../../store/useLibraryStore';

/** The subfolder dropdown's own choices besides `DATE_FOLDER_FORMATS`. */
const INTO_ONE_FOLDER = 'intoOneFolder';
const CUSTOM_FORMAT = 'custom';

enum ImportMode {
  Copy = 'copy',
  Move = 'move',
}

/** Where the photos come from: folders (a card's `DCIM` too) or single files. */
interface ImportSource {
  paths: Array<string>;
  isFiles: boolean;
}

const fileName = (path: string) =>
  path
    .replace(/[\\/]+$/, '')
    .split(/[\\/]/)
    .pop() ?? path;

/** A button on the dialog's panel ground, as Export's (`bg-surface`); the chosen card is lit. */
const panelButtonClass = (isActive = false) =>
  clsx(
    'flex items-center gap-2 px-3 py-1.5 rounded-md text-sm transition-colors shrink-0',
    isActive ? 'bg-accent text-button-text' : 'bg-surface hover:bg-card-active text-text-primary',
  );

const FIELD_CLASS =
  'w-full bg-bg-primary border border-surface rounded-md p-2 text-sm text-text-primary focus:ring-accent focus:border-accent';

interface ImportSettingsModalProps {
  /** Folders or files to start from (a card that was just connected); empty: pick one in the dialog. */
  sourcePaths: Array<string>;
  /** The folder the import was started on (folder right-click); else the last destination. */
  targetFolder: string | null;
  isOpen: boolean;
  onClose(): void;
  /** Imports `sourcePaths` (the ticked photos, in capture order) into `destination`. */
  onSave(settings: ImportSettings, destination: string, sourcePaths: Array<string>): void;
}

export default function ImportSettingsModal({
  sourcePaths,
  targetFolder,
  isOpen,
  onClose,
  onSave,
}: ImportSettingsModalProps) {
  const { t, i18n } = useTranslation();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const dialogRef = useRef<HTMLDivElement>(null);
  const { templates, defaultCustomTexts, rememberCustomTexts } = useFilenameTemplates();

  const [source, setSource] = useState<ImportSource | null>(null);
  const [includeSubfolders, setIncludeSubfolders] = useState(true);
  const [volumes, setVolumes] = useState<Array<ImportVolume>>([]);
  const [candidates, setCandidates] = useState<Array<ImportCandidate>>([]);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [isScanning, setIsScanning] = useState(false);

  const [mode, setMode] = useState(ImportMode.Copy);
  const [destination, setDestination] = useState('');
  const [folderChoice, setFolderChoice] = useState<string>(INTO_ONE_FOLDER);
  const [customFormat, setCustomFormat] = useState('');
  const [filenameTemplate, setFilenameTemplate] = useState('');
  // The saved file name template picked, kept here so Import Presets and the next opening show it by name.
  const [templateId, setTemplateId] = useState<string | null>(null);
  // Null until typed or loaded: then the template's saved texts, else the last ones used.
  const [customTexts, setCustomTexts] = useState<Array<string> | null>(null);
  const [nameClash, setNameClash] = useState(ImportNameClash.AddSuffix);
  const [keywords, setKeywords] = useState<Array<string>>([]);
  const [metadataPresetId, setMetadataPresetId] = useState<string | null>(null);
  const [presetId, setPresetId] = useState<string | null>(null);
  const [exampleFolder, setExampleFolder] = useState('');
  const [skipDuplicates, setSkipDuplicates] = useState(false);
  // The listed photos the Library already holds, while the switch is on; they are left out.
  const [duplicates, setDuplicates] = useState<ReadonlySet<string>>(new Set());
  const [isCheckingDuplicates, setIsCheckingDuplicates] = useState(false);
  const [isLibraryIndexing, setIsLibraryIndexing] = useState(false);

  const savedPresets = useSettingsStore((state) => state.appSettings?.importPresets);
  const presets = useMemo(() => sanitizeImportPresets(savedPresets), [savedPresets]);
  const clearsEmpty = useSettingsStore((state) => state.appSettings?.importPresetClearsEmpty !== false);
  const selectedPreset = presets.find((preset) => preset.id === presetId) ?? null;
  const savedMetadataPresets = useSettingsStore((state) => state.appSettings?.metadataPresets);
  const metadataPresets = useMemo(() => sanitizeMetadataPresets(savedMetadataPresets), [savedMetadataPresets]);
  // A deleted metadata preset gives nothing, as None does.
  const metadataPreset = metadataPresets.find((preset) => preset.id === metadataPresetId) ?? null;

  // `checked` keeps the ticks a left-out duplicate had, so turning the switch off brings them back.
  const selectedPaths = useMemo(
    () =>
      candidates
        .filter((candidate) => checked.has(candidate.path) && !duplicates.has(candidate.path))
        .map((candidate) => candidate.path),
    [candidates, checked, duplicates],
  );
  const fileCount = selectedPaths.length;
  const template = filenameTemplate.trim();
  const shownTexts = customTexts ?? defaultCustomTexts(template);
  const filenameTexts = textsForTemplate(template, shownTexts);
  // The Rename preset as the bar shows it, also when only its text matches, so a preset saves the one shown.
  const shownTemplateId = (id: string | null | undefined, text: string) =>
    shownFilenameTemplate(templates, id, text)?.id ?? null;
  const presetFields: ImportPresetFields = {
    keywords,
    metadataPresetId: metadataPreset?.id ?? null,
    template,
    texts: shownTexts,
    skipDuplicates,
    templateId: shownTemplateId(templateId, template),
  };
  const examplePath = selectedPaths[0];
  const preview = useFilenameTemplatePreview(isOpen ? (examplePath ?? null) : null, template, filenameTexts);
  const exampleExtension = examplePath?.includes('.') ? examplePath.substring(examplePath.lastIndexOf('.')) : '';
  const organizeByDate = folderChoice !== INTO_ONE_FOLDER;
  const dateFolderFormat = folderChoice === CUSTOM_FORMAT ? customFormat.trim() : folderChoice;
  const months = useMemo(() => monthNames(i18n.language), [i18n.language]);
  const rootPaths = useLibraryStore((state) => state.rootPaths);
  const isOutsideLibrary = !!destination && !rootPaths.some((root) => isPathWithin(destination, root));
  const activeVolume =
    source && !source.isFiles && source.paths.length === 1
      ? volumes.find((volume) => volume.path === source.paths[0])
      : undefined;
  // Nothing on a camera connected over PTP is changed: it always imports as a Copy.
  const isCameraSource = !!activeVolume?.isCamera;
  const importMode = isCameraSource ? ImportMode.Copy : mode;
  // A camera hides the subfolder switch and lists all its folders (on Linux a GVfs `DCIM` path).
  const scansSubfolders = includeSubfolders || isCameraSource;

  useEffect(() => {
    if (isOpen) {
      // Every opening starts from the last choices, always as a Copy (owner 2026-11-19), and
      // the last Import Preset used, loaded again (decision 20).
      const { appSettings } = useSettingsStore.getState();
      const last = readLastImportSettings(appSettings?.lastImportSettings);
      const lastPreset = sanitizeImportPresets(appSettings?.importPresets).find(({ id }) => id === last.presetId);
      // Keywords start empty without a preset, so one shoot's never land on the next (decision 9).
      // A kept `noTexts` means the template's own or the last texts, as without a preset.
      const noTexts: Array<string> = [];
      const opened: ImportPresetFields = {
        keywords: [],
        metadataPresetId: last.metadataPresetId,
        template: last.filenameTemplate,
        texts: noTexts,
        skipDuplicates: last.skipDuplicates,
        templateId: last.filenameTemplateId,
      };
      const fields = lastPreset
        ? applyImportPreset(lastPreset, opened, appSettings?.importPresetClearsEmpty !== false)
        : opened;
      const isListedFormat = (DATE_FOLDER_FORMATS as ReadonlyArray<string>).includes(last.dateFolderFormat);
      setSource(sourcePaths.length > 0 ? { paths: sourcePaths, isFiles: false } : null);
      setIncludeSubfolders(last.includeSubfolders);
      setCandidates([]);
      setChecked(new Set());
      setMode(ImportMode.Copy);
      setDestination(targetFolder ?? last.destination ?? useLibraryStore.getState().currentFolderPath ?? '');
      setFolderChoice(!last.organizeByDate ? INTO_ONE_FOLDER : isListedFormat ? last.dateFolderFormat : CUSTOM_FORMAT);
      setCustomFormat(isListedFormat ? '' : last.dateFolderFormat);
      setNameClash(last.nameClash);
      setFilenameTemplate(fields.template);
      setTemplateId(fields.templateId);
      setCustomTexts(fields.texts === noTexts ? null : fields.texts);
      setKeywords(fields.keywords);
      setMetadataPresetId(fields.metadataPresetId);
      setSkipDuplicates(fields.skipDuplicates);
      setPresetId(lastPreset?.id ?? null);
      setIsMounted(true);
      invoke<Array<ImportVolume>>(Invokes.ListImportVolumes)
        .then(setVolumes)
        .catch(() => setVolumes([]));
      const timer = setTimeout(() => setShow(true), 10);
      return () => clearTimeout(timer);
    } else {
      setShow(false);
      const timer = setTimeout(() => {
        setIsMounted(false);
      }, 300);
      return () => clearTimeout(timer);
    }
  }, [isOpen, sourcePaths, targetFolder]);

  // A new source (or the subfolder switch) lists its photos again, all ticked.
  useEffect(() => {
    if (!isOpen || !source) {
      setCandidates([]);
      setChecked(new Set());
      return;
    }
    let isCurrent = true;
    setIsScanning(true);
    invoke<Array<ImportCandidate>>(Invokes.ScanImportSource, { paths: source.paths, recursive: scansSubfolders })
      .then((found) => {
        if (!isCurrent) return;
        setCandidates(found);
        setChecked(new Set(found.map((candidate) => candidate.path)));
      })
      .catch((error) => {
        console.error('Failed to list the photos to import:', error);
        if (isCurrent) setCandidates([]);
      })
      .finally(() => isCurrent && setIsScanning(false));
    return () => {
      isCurrent = false;
    };
  }, [isOpen, source, scansSubfolders]);

  // With the switch on, the listed photos are compared with the Library (Rust `import_duplicates`).
  useEffect(() => {
    setDuplicates(new Set());
    setIsLibraryIndexing(false);
    if (!isOpen || !skipDuplicates || isScanning || candidates.length === 0) return;
    let isCurrent = true;
    setIsCheckingDuplicates(true);
    invoke<{ paths: Array<string>; isScanning: boolean }>(Invokes.FindSuspectedDuplicates, {
      paths: candidates.map((candidate) => candidate.path),
    })
      .then((found) => {
        if (!isCurrent) return;
        setDuplicates(new Set(found.paths));
        setIsLibraryIndexing(found.isScanning);
      })
      .catch((error) => console.error('Failed to look for suspected duplicates:', error))
      .finally(() => isCurrent && setIsCheckingDuplicates(false));
    return () => {
      isCurrent = false;
      setIsCheckingDuplicates(false);
    };
  }, [isOpen, skipDuplicates, isScanning, candidates]);

  useEffect(() => {
    if (!isOpen || !organizeByDate || !dateFolderFormat || !examplePath) {
      setExampleFolder('');
      return;
    }
    let isCurrent = true;
    invoke<string>(Invokes.PreviewImportFolder, { path: examplePath, pattern: dateFolderFormat, monthNames: months })
      .then((folder) => isCurrent && setExampleFolder(folder))
      .catch(() => isCurrent && setExampleFolder(''));
    return () => {
      isCurrent = false;
    };
  }, [isOpen, organizeByDate, dateFolderFormat, examplePath, months]);

  const handleChooseSourceFolder = useCallback(async () => {
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected === 'string') setSource({ paths: [selected], isFiles: false });
  }, []);

  const handleChooseSourceFiles = useCallback(async () => {
    const files = await pickImportFiles();
    if (files) setSource({ paths: files, isFiles: true });
  }, []);

  const handleChooseDestination = useCallback(async () => {
    const selected = await open({ directory: true, multiple: false, defaultPath: destination || undefined });
    if (typeof selected === 'string') setDestination(selected);
  }, [destination]);

  const canImport =
    fileCount > 0 && !!template && !!destination && (!organizeByDate || !!dateFolderFormat) && !isCheckingDuplicates;

  const handleSave = useCallback(() => {
    if (!canImport) return;
    rememberCustomTexts(filenameTexts);
    const { appSettings, handleSettingsChange } = useSettingsStore.getState();
    if (appSettings) {
      handleSettingsChange({
        ...appSettings,
        lastImportSettings: {
          destination,
          organizeByDate,
          dateFolderFormat: dateFolderFormat || DEFAULT_DATE_FOLDER_FORMAT,
          filenameTemplate: template,
          filenameTemplateId: templateId,
          nameClash,
          includeSubfolders,
          skipDuplicates,
          metadataPresetId: metadataPreset?.id ?? null,
          presetId: selectedPreset?.id ?? null,
        },
      });
    }
    onSave(
      {
        filenameTemplate: template,
        filenameTexts: filenameTexts ?? [],
        organizeByDate,
        dateFolderFormat,
        deleteAfterImport: importMode === ImportMode.Move,
        nameClash,
        monthNames: months,
        keywords,
        metadata: metadataPreset?.fields ?? {},
      },
      destination,
      selectedPaths,
    );
    onClose();
  }, [
    keywords,
    metadataPreset,
    canImport,
    onSave,
    onClose,
    template,
    filenameTexts,
    rememberCustomTexts,
    organizeByDate,
    dateFolderFormat,
    destination,
    importMode,
    nameClash,
    includeSubfolders,
    skipDuplicates,
    months,
    selectedPaths,
    selectedPreset,
    templateId,
  ]);

  const setPresetFields = (fields: ImportPresetFields) => {
    setKeywords(fields.keywords);
    setMetadataPresetId(fields.metadataPresetId);
    setFilenameTemplate(fields.template);
    setTemplateId(fields.templateId);
    setCustomTexts(fields.texts);
    setSkipDuplicates(fields.skipDuplicates);
  };

  const savePresets = (next: Array<ImportPreset>) => {
    const { appSettings, handleSettingsChange } = useSettingsStore.getState();
    if (appSettings) void handleSettingsChange({ ...appSettings, importPresets: next });
  };

  const setClearsEmpty = (value: boolean) => {
    const { appSettings, handleSettingsChange } = useSettingsStore.getState();
    if (appSettings) void handleSettingsChange({ ...appSettings, importPresetClearsEmpty: value });
  };

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      // The template bar's own dialogs sit inside this one; their keys are theirs.
      const target = e.target as HTMLElement;
      if (target.closest('[role="dialog"]') !== dialogRef.current) return;
      if (e.key === 'Enter') {
        // A focused button (a dropdown, a source, Copy / Move, a tile) keeps Enter for itself.
        if (target.closest('button')) return;
        handleSave();
      } else if (e.key === 'Escape') {
        onClose();
      }
    },
    [handleSave, onClose],
  );

  if (!isMounted) {
    return null;
  }

  const separator = destination.includes('\\') && !destination.includes('/') ? '\\' : '/';
  const exampleDestination = [destination, exampleFolder, `${preview?.stem ?? ''}${exampleExtension}`]
    .filter(Boolean)
    .join(separator);
  const example = preview?.stem && destination ? `${t('modals.importSettings.example')}: ${exampleDestination}` : '';
  const sourceLabel = !source
    ? ''
    : activeVolume
      ? activeVolume.name
      : source.isFiles
        ? t('modals.importSettings.fileCount', { count: source.paths.length })
        : source.paths.map(fileName).join(', ');

  return (
    <div
      aria-modal="true"
      className={`fixed inset-0 flex items-center justify-center z-50 bg-black/30 backdrop-blur-xs transition-opacity duration-300 ease-in-out ${
        show ? 'opacity-100' : 'opacity-0'
      }`}
      onClick={onClose}
      ref={dialogRef}
      role="dialog"
    >
      {/* The Export panel's look on a larger scale: a panel with a title bar, the photos on the Library grid's
          ground, the settings in headed sections beside them, and the actions in a bar at the bottom. */}
      <div
        className={`bg-bg-secondary rounded-lg shadow-xl border border-border-color/25 overflow-hidden w-[96vw] max-w-[2200px] h-[92vh] flex flex-col transform transition-all duration-300 ease-out ${
          show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4'
        }`}
        onClick={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        <PanelHeader
          title={t('modals.importSettings.title')}
          actions={
            <button
              className="p-1 rounded-md text-text-secondary hover:bg-surface hover:text-text-primary"
              data-tooltip={t('modals.importSettings.cancel')}
              onClick={onClose}
              type="button"
            >
              <X size={18} />
            </button>
          }
        />

        <div className="flex-1 min-h-0 flex text-sm">
          <div className="flex-1 min-w-0 flex flex-col">
            <div className="shrink-0 flex flex-col gap-2 px-4 py-3 border-b border-surface">
              <div className="flex flex-wrap items-center gap-2">
                <Text variant={TextVariants.heading} className="mr-2">
                  {t('modals.importSettings.source')}
                </Text>
                {volumes.map((volume) => (
                  <button
                    className={panelButtonClass(activeVolume?.path === volume.path)}
                    data-tooltip={volume.isCamera ? t('modals.importSettings.cameraSource') : volume.path}
                    key={volume.path}
                    onClick={() => setSource({ paths: [volume.path], isFiles: false })}
                    type="button"
                  >
                    {volume.isCamera ? <Camera size={16} /> : <HardDrive size={16} />}
                    {volume.name}
                  </button>
                ))}
                <button className={panelButtonClass()} onClick={handleChooseSourceFolder} type="button">
                  <FolderOpen size={16} />
                  {t('modals.importSettings.sourceFolder')}
                </button>
                <button className={panelButtonClass()} onClick={handleChooseSourceFiles} type="button">
                  <Files size={16} />
                  {t('modals.importSettings.sourceFiles')}
                </button>
                {/* A camera always lists the photos of all its folders. */}
                {source && !source.isFiles && !isCameraSource && (
                  <div className="ml-auto">
                    <Switch
                      checked={includeSubfolders}
                      label={t('modals.importSettings.includeSubfolders')}
                      onChange={setIncludeSubfolders}
                    />
                  </div>
                )}
              </div>

              {source && (
                <div className="flex items-center gap-3 min-h-8">
                  <Text
                    as="div"
                    variant={TextVariants.small}
                    className="min-w-0 flex-1 truncate font-mono"
                    data-tooltip={isCameraSource ? t('modals.importSettings.cameraSource') : source.paths.join('\n')}
                  >
                    {sourceLabel}
                  </Text>
                  {candidates.length > 0 && !isScanning && (
                    <>
                      <Text variant={TextVariants.small} className="shrink-0">
                        {t('modals.importSettings.selectedCount', {
                          selected: fileCount,
                          total: candidates.length - duplicates.size,
                        })}
                      </Text>
                      <button
                        className={panelButtonClass()}
                        onClick={() => setChecked(new Set(candidates.map((candidate) => candidate.path)))}
                        type="button"
                      >
                        {t('modals.importSettings.checkAll')}
                      </button>
                      <button className={panelButtonClass()} onClick={() => setChecked(new Set())} type="button">
                        {t('modals.importSettings.uncheckAll')}
                      </button>
                    </>
                  )}
                </div>
              )}
            </div>

            <div className="flex-1 min-h-0 flex flex-col bg-cell-ground px-3 py-2">
              <ImportSourceGrid
                candidates={candidates}
                checked={checked}
                duplicates={duplicates}
                isScanning={isScanning}
                onCheckedChange={setChecked}
              />
              {!isScanning && candidates.length === 0 && (
                <div className="flex-1 flex flex-col items-center justify-center gap-3 text-center text-text-secondary">
                  {source ? <ImageOff size={40} strokeWidth={1.25} /> : <FolderOpen size={40} strokeWidth={1.25} />}
                  <Text>{t(source ? 'modals.importSettings.noPhotos' : 'modals.importSettings.noSource')}</Text>
                </div>
              )}
            </div>
          </div>

          <div className="w-[26rem] shrink-0 overflow-y-auto p-4 border-l border-surface">
            <div className="section-stack">
              <PanelSection title={t('modals.importSettings.presets.heading')}>
                <NamedPresetBar
                  create={(name) => createImportPreset(name, presetFields)}
                  exportCommand={Invokes.ExportImportPresets}
                  importCommand={Invokes.ImportImportPresets}
                  isDirty={
                    !!selectedPreset &&
                    isImportPresetDirty(
                      // A preset saved without its Rename preset is compared with the one its text shows.
                      {
                        ...selectedPreset,
                        templateId: shownTemplateId(selectedPreset.templateId, selectedPreset.template) ?? undefined,
                      },
                      presetFields,
                      clearsEmpty,
                    )
                  }
                  labels={{
                    placeholder: t('modals.importSettings.presets.placeholder'),
                    save: t('modals.importSettings.presets.save'),
                    saveTitle: t('modals.importSettings.presets.saveTitle'),
                    renameTitle: t('modals.importSettings.presets.renameTitle'),
                    deleteTitle: t('modals.importSettings.presets.deleteTitle'),
                    deleteMessage: (name) => t('modals.importSettings.presets.deleteMessage', { name }),
                    nameConflict: t('modals.importSettings.presets.nameConflict'),
                    fileName: t('modals.importSettings.presets.fileName'),
                    importNone: t('modals.importSettings.presets.importNone'),
                    imported: (count) => t('modals.importSettings.presets.imported', { count }),
                  }}
                  onLoad={(preset) => {
                    setPresetFields(applyImportPreset(preset, presetFields, clearsEmpty));
                    setPresetId(preset.id);
                  }}
                  onPresetsChange={savePresets}
                  onSaved={(preset) => setPresetId(preset.id)}
                  presets={presets}
                  sanitize={sanitizeImportPresets}
                  selected={selectedPreset}
                  update={(preset) => updateImportPreset(preset, presetFields)}
                />
                <Switch
                  checked={clearsEmpty}
                  label={t('modals.importSettings.presets.clearsEmpty')}
                  onChange={setClearsEmpty}
                  tooltip={t('modals.importSettings.presets.clearsEmptyTooltip')}
                />
              </PanelSection>

              <PanelSection title={t('modals.importSettings.destination')}>
                <SegmentedSwitch<ImportMode>
                  onChange={setMode}
                  options={[
                    { value: ImportMode.Copy, label: t('modals.importSettings.modeCopy') },
                    {
                      value: ImportMode.Move,
                      label: t('modals.importSettings.modeMove'),
                      disabled: isCameraSource,
                    },
                  ]}
                  value={importMode}
                />
                {importMode === ImportMode.Move && (
                  <Text variant={TextVariants.small}>{t('modals.importSettings.deleteWarning')}</Text>
                )}
                {isCameraSource && (
                  <Text variant={TextVariants.small}>{t('modals.importSettings.cameraCopyOnly')}</Text>
                )}
                <Switch
                  checked={skipDuplicates}
                  label={t('modals.importSettings.skipDuplicates')}
                  onChange={setSkipDuplicates}
                  tooltip={t('modals.importSettings.skipDuplicatesTooltip')}
                />
                {skipDuplicates && candidates.length > 0 && (
                  <Text variant={TextVariants.small}>
                    {isCheckingDuplicates
                      ? t('modals.importSettings.checkingDuplicates')
                      : t('modals.importSettings.duplicatesFound', { count: duplicates.size })}
                    {isLibraryIndexing && ` ${t('modals.importSettings.duplicatesIndexing')}`}
                  </Text>
                )}
                <div className="flex items-center gap-2">
                  <Text as="div" className="flex-1 min-w-0 break-all font-mono bg-bg-primary rounded-md px-3 py-2">
                    {destination || t('modals.importSettings.noDestination')}
                  </Text>
                  <button className={panelButtonClass()} onClick={handleChooseDestination} type="button">
                    <FolderOpen size={16} />
                    {t('modals.importSettings.chooseDestination')}
                  </button>
                </div>
                {isOutsideLibrary && (
                  <Text variant={TextVariants.small}>{t('modals.importSettings.destinationOutsideLibrary')}</Text>
                )}
                <Text variant={TextVariants.label} className="block pt-1">
                  {t('modals.importSettings.subfolders')}
                </Text>
                <Dropdown
                  onChange={setFolderChoice}
                  options={[
                    { value: INTO_ONE_FOLDER, label: t('modals.importSettings.intoOneFolder') },
                    ...DATE_FOLDER_FORMATS.map((format) => ({ value: format, label: format })),
                    { value: CUSTOM_FORMAT, label: t('modals.importSettings.customFormat') },
                  ]}
                  value={folderChoice}
                />
                {folderChoice === CUSTOM_FORMAT && (
                  <>
                    <input
                      className={clsx(FIELD_CLASS, 'font-mono')}
                      onChange={(e) => setCustomFormat(e.target.value)}
                      placeholder={t('modals.importSettings.dateFormatPlaceholder')}
                      type="text"
                      value={customFormat}
                    />
                    <Text variant={TextVariants.small}>{t('modals.importSettings.customFormatHelp')}</Text>
                  </>
                )}
              </PanelSection>

              <PanelSection title={t('modals.importSettings.fileNaming')}>
                <FilenameTemplateEditor
                  customTexts={shownTexts}
                  errors={preview?.errors}
                  hideLabel
                  label={t('modals.renameFile.fileNamingTemplate')}
                  onCustomTextsChange={setCustomTexts}
                  onSelectedTemplateChange={setTemplateId}
                  onTemplateChange={setFilenameTemplate}
                  selectedTemplateId={templateId}
                  template={filenameTemplate}
                />
                {fileCount > 1 && !isUniqueFilenameTemplate(template) && (
                  <Text variant={TextVariants.small}>{t('modals.importSettings.notUniqueWarning')}</Text>
                )}
                <Text variant={TextVariants.label} className="block pt-1">
                  {t('modals.importSettings.nameClash')}
                </Text>
                <Dropdown
                  onChange={setNameClash}
                  options={[
                    { value: ImportNameClash.AddSuffix, label: t('modals.importSettings.nameClashAddSuffix') },
                    { value: ImportNameClash.Skip, label: t('modals.importSettings.nameClashSkip') },
                  ]}
                  value={nameClash}
                />
              </PanelSection>

              <PanelSection title={t('modals.importSettings.metadata')}>
                <div>
                  <Text variant={TextVariants.label} className="block mb-1">
                    {t('modals.importSettings.keywords')}
                  </Text>
                  <ImportKeywordField keywords={keywords} onChange={setKeywords} />
                </div>
                <div>
                  <Text variant={TextVariants.label} className="block mb-1">
                    {t('modals.importSettings.metadataPreset')}
                  </Text>
                  <Dropdown<string>
                    onChange={(id) => setMetadataPresetId(id || null)}
                    options={[
                      { value: '', label: t('modals.importSettings.metadataPresetNone') },
                      ...presetDropdownOptions(sortPresetsByName(metadataPresets)),
                    ]}
                    value={metadataPreset?.id ?? ''}
                  />
                </div>
                <Text variant={TextVariants.small}>{t('modals.importSettings.metadataHelp')}</Text>
              </PanelSection>
            </div>
          </div>
        </div>

        <div className="shrink-0 flex items-center gap-3 px-4 py-3 border-t border-surface">
          <Text
            as="div"
            variant={TextVariants.small}
            className="flex-1 min-w-0 truncate font-mono"
            data-tooltip={example || undefined}
          >
            {example}
          </Text>
          <button
            className="px-4 py-2 rounded-md text-text-secondary hover:bg-surface hover:text-text-primary transition-colors"
            onClick={onClose}
            type="button"
          >
            {t('modals.importSettings.cancel')}
          </button>
          <button
            className="px-4 py-2 rounded-md bg-accent shadow-shiny text-button-text font-semibold hover:bg-accent-hover transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
            disabled={!canImport}
            onClick={handleSave}
            type="button"
          >
            {t('modals.importSettings.startImport')}
          </button>
        </div>
      </div>
    </div>
  );
}
