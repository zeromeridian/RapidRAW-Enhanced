import { useState, useEffect, useCallback, useMemo, useRef, ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import {
  DndContext,
  DragOverlay,
  PointerSensor,
  useDraggable,
  useDroppable,
  useSensor,
  useSensors,
} from '@dnd-kit/core';
import { useTranslation } from 'react-i18next';
import type { ParseKeys } from 'i18next';
import clsx from 'clsx';
import {
  findPresetFolderId,
  isCustomPresetOrder,
  PresetFolder,
  PresetImportFailure,
  PresetListType,
  sortPresetTree,
  usePresets,
  UserPreset,
} from '../../../hooks/usePresets';
import { comparePresetNames } from '../../../utils/namedPresets';
import { rememberUiState } from '../../../utils/uiState';
import { useContextMenu } from '../../../context/ContextMenuContext';
import {
  ArrowDownAZ,
  CopyPlus,
  Crop,
  Edit,
  FileDown,
  FileUp,
  Folder as FolderIcon,
  FolderInput,
  FolderOpen,
  FolderPlus,
  GripVertical,
  Layers,
  Loader2,
  Plus,
  Save,
  Settings2,
  SortAsc,
  Star,
  Trash2,
  Users,
} from 'lucide-react';
import CreateFolderModal from '../../modals/CreateFolderModal';
import RenameFolderModal from '../../modals/RenameFolderModal';
import Button from '../../ui/Button';
import Text from '../../ui/Text';
import Slider from '../../ui/Slider';
import BrowserSection from '../../ui/LooksBrowser/BrowserSection';
import BrowserToolbar, { matchesQuery } from '../../ui/LooksBrowser/BrowserToolbar';
import { BrowserItemProps, BrowserItems, BrowserRow, BrowserTile } from '../../ui/LooksBrowser/BrowserItem';
import { NO_GROUP } from '../../ui/LooksBrowser/GroupPicker';
import { useLooksBrowser } from '../../ui/LooksBrowser/useLooksBrowser';
import { cancelPreviews, queuePreviews } from '../../ui/LooksBrowser/previewQueue';
import { useLooksFrame } from '../../ui/LooksBrowser/LooksFrame';
import { TextColors, TextVariants, TextWeights } from '../../../types/typography';
import { Adjustments, INITIAL_ADJUSTMENTS, MaskContainer } from '../../../utils/adjustments';
import { mixPresetAdjustments } from '../../../utils/presetMix';
import { fitWhiteBalance, mixKelvinWhite } from '../../../utils/whiteBalance';
import { masksForApplying, withMasks } from '../../../utils/maskUtils';
import { presetHistoryLabel } from '../../../utils/editHistory';
import { describePresetSettings, presetHoldsSection } from '../../../utils/presetSettings';
import { Invokes, OPTION_SEPARATOR, Panel, Preset } from '../../ui/AppProperties';
import { useEditorStore } from '../../../store/useEditorStore';
import { useUIStore } from '../../../store/useUIStore';
import { applyCrop, makeAiMasksFor, openPhotoMaskSize, useEditorActions } from '../../../hooks/useEditorActions';
import { openLookDialog } from '../../../hooks/useLookDialog';

/** New Group: on its own, or for Move to Group of `presetId`. */
interface NewGroupState {
  isOpen: boolean;
  presetId: string | null;
}

interface PresetsPanelProps {
  onNavigateToCommunity(): void;
}

/** A section of the browser: Favorites, a folder (preset group), or the presets in no folder. */
interface PresetSection {
  key: string;
  title: string;
  presets: Array<Preset>;
  folder?: PresetFolder;
  /** Folders start closed, as before Looks, so their previews render only once opened. */
  defaultOpen: boolean;
}

const FAVORITES_SECTION = 'favorites';
const UNGROUPED_SECTION = 'ungrouped';

/** The presets' place in the preview queue shared with profiles and LUTs. */
const PREVIEW_OWNER = 'presets';

const revokeBlobUrl = (url: string | null | undefined) => {
  if (url && url.startsWith('blob:')) URL.revokeObjectURL(url);
};

const maskIds = (masks: Array<MaskContainer> | undefined) => (masks ?? []).map((mask) => mask.id).join('\n');

/**
 * Whether `adjustments` still hold every setting a preset wrote. Masks count as kept while the
 * same masks are there: the editor adds their AI parts' images after the preset is applied.
 */
const holdsValues = (adjustments: Adjustments, written: Partial<Adjustments>) =>
  (Object.keys(written) as Array<keyof Adjustments>).every((key) =>
    key === 'masks' ? maskIds(adjustments.masks) === maskIds(written.masks) : Object.is(adjustments[key], written[key]),
  );

/** The masks and crop marks of a preset that holds those settings. */
function presetBadges(preset: Preset): ReactNode | undefined {
  const supportsMasks = presetHoldsSection(preset, 'masks');
  const supportsGeometry = presetHoldsSection(preset, 'geometry');
  if (!supportsMasks && !supportsGeometry) return undefined;
  return (
    <span className="bg-primary rounded-full px-1.5 py-0.5 flex items-center gap-1 shadow-xs shrink-0">
      {supportsMasks && <Layers size={11} className="text-white" />}
      {supportsGeometry && <Crop size={11} className="text-white" />}
    </span>
  );
}

/** The list's second line: how many settings the preset holds, named in its tooltip. */
function PresetDetails({ preset }: { preset: Preset }) {
  const { t } = useTranslation();
  const settings = useMemo(() => describePresetSettings(preset), [preset]);
  return (
    <Text
      variant={TextVariants.small}
      color={TextColors.secondary}
      className="text-[10px] uppercase tracking-wider mt-0.5"
      data-tooltip={settings.groupLabels.map((label) => t(label as ParseKeys)).join(', ')}
    >
      {t('editor.presets.settingsCount', { count: settings.count })}
    </Text>
  );
}

/** A preset that can be dragged onto a folder or another preset. */
function DraggablePreset({ preset, children }: { preset: Preset; children: ReactNode }) {
  const {
    attributes,
    listeners,
    setNodeRef: setDraggableNodeRef,
    isDragging,
  } = useDraggable({ id: preset.id, data: { type: PresetListType.Preset, preset } });
  const { setNodeRef: setDroppableNodeRef, isOver } = useDroppable({
    id: preset.id,
    data: { type: PresetListType.Preset, preset },
  });
  const setCombinedRef = useCallback(
    (node: HTMLElement | null) => {
      setDraggableNodeRef(node);
      setDroppableNodeRef(node);
    },
    [setDraggableNodeRef, setDroppableNodeRef],
  );

  return (
    <div
      {...listeners}
      {...attributes}
      ref={setCombinedRef}
      style={{
        borderRadius: 'var(--radius-lg)',
        opacity: isDragging ? 0.4 : 1,
        outline: isOver ? '2px solid var(--color-primary)' : '2px solid transparent',
        outlineOffset: '-2px',
        touchAction: 'none',
      }}
    >
      {children}
    </div>
  );
}

interface FolderSectionProps {
  folder: PresetFolder;
  /** Groups are dragged only in the custom order; A–Z places them itself. */
  isDraggable: boolean;
  isOpen: boolean;
  onToggle(): void;
  onContextMenu(event: React.MouseEvent): void;
  children: ReactNode;
}

/** A folder's section: a drop target for presets, dragged by its folder icon. */
function FolderSection({ folder, isDraggable, isOpen, onToggle, onContextMenu, children }: FolderSectionProps) {
  const {
    attributes,
    listeners,
    setNodeRef: setDraggableNodeRef,
  } = useDraggable({ id: folder.id, data: { type: PresetListType.Folder, folder }, disabled: !isDraggable });
  const { setNodeRef: setDroppableNodeRef, isOver } = useDroppable({
    id: folder.id,
    data: { type: PresetListType.Folder, folder },
  });
  const Icon = isOpen ? FolderOpen : FolderIcon;

  return (
    <BrowserSection
      containerRef={setDroppableNodeRef}
      count={folder.children.length}
      icon={
        <span
          className={isDraggable ? 'cursor-grab' : undefined}
          ref={setDraggableNodeRef}
          {...listeners}
          {...attributes}
        >
          <Icon size={14} className={isOpen ? 'text-primary' : undefined} />
        </span>
      }
      isDropTarget={isOver}
      isOpen={isOpen}
      onContextMenu={onContextMenu}
      onToggle={onToggle}
      title={folder.name}
    >
      {children}
    </BrowserSection>
  );
}

/** Looks → Presets: the presets in their folders (groups), as a grid of previews or a list. */
export default function PresetsPanel({ onNavigateToCommunity }: PresetsPanelProps) {
  const { t } = useTranslation();
  const selectedImage = useEditorStore((s) => s.selectedImage);
  const adjustments = useEditorStore((s) => s.adjustments);
  const frame = useLooksFrame();
  const setEditor = useEditorStore((s) => s.setEditor);
  const { setAdjustments } = useEditorActions();
  const { favorites, toggleFavorite, isGrid, setGrid, isSectionOpen, toggleSection } = useLooksBrowser('presets');

  const {
    addFolder,
    deleteFolder,
    deleteItem,
    duplicatePreset,
    exportPresetsToFile,
    importPresetsFromFiles,
    isLoading,
    movePreset,
    movePresetToGroup,
    presets,
    renameItem,
    reorderItems,
    sortAllPresetsAlphabetically,
  } = usePresets(adjustments);
  const { showContextMenu } = useContextMenu();
  const [previews, setPreviews] = useState<Record<string, string | null>>({});
  const [query, setQuery] = useState('');
  const [newGroupState, setNewGroupState] = useState<NewGroupState>({ isOpen: false, presetId: null });
  const [renameFolder, setRenameFolder] = useState<PresetFolder | null>(null);
  const [activeItem, setActiveItem] = useState<any>(null);
  // A–Z by default; the custom order is the saved drag order (Plan item 135), remembered per computer.
  const [isCustomOrder, setIsCustomOrder] = useState(isCustomPresetOrder);
  const toggleCustomOrder = () => {
    const next = !isCustomOrder;
    setIsCustomOrder(next);
    rememberUiState({ presetOrder: next ? 'custom' : 'name' });
  };

  const [activePresetId, setActivePresetId] = useState<string | null>(null);
  const [presetIntensity, setPresetIntensity] = useState<number>(100);
  /** The settings the applied preset replaced, put back when it is clicked again. */
  const [replacedValues, setReplacedValues] = useState<Partial<Adjustments> | null>(null);
  /** What the applied preset (at its Amount) last wrote; a change to any of it elsewhere ends it. */
  const writtenValuesRef = useRef<Partial<Adjustments> | null>(null);
  /** The applied preset's adjustments as fitted to this photo (white balance, masks). */
  const [appliedAdjustments, setAppliedAdjustments] = useState<Partial<Adjustments> | null>(null);
  /** Counts preset applies and hovers, so a white balance fitted for an older one is dropped. */
  const fitRequest = useRef(0);

  const previewsRef = useRef(previews);
  previewsRef.current = previews;
  const currentImagePathRef = useRef<string | null>(selectedImage?.path || null);

  const handleDragStateChange = useCallback(
    (isDragging: boolean) => {
      setEditor({ isSliderDragging: isDragging });
    },
    [setEditor],
  );

  const shownPresets = useMemo(() => (isCustomOrder ? presets : sortPresetTree(presets)), [isCustomOrder, presets]);
  const folders = useMemo(
    () => shownPresets.flatMap((item: UserPreset) => (item.folder ? [item.folder] : [])),
    [shownPresets],
  );
  const rootPresets = useMemo(
    () => shownPresets.flatMap((item: UserPreset) => (item.preset ? [item.preset] : [])),
    [shownPresets],
  );
  const allPresets = useMemo(
    () => [...folders.flatMap((folder) => folder.children), ...rootPresets],
    [folders, rootPresets],
  );

  const allItemsMap = useMemo(() => {
    const map = new Map();
    presets.forEach((item: UserPreset) => {
      if (item.preset) {
        map.set(item.preset.id, { type: PresetListType.Preset, data: item.preset });
      } else if (item.folder) {
        map.set(item.folder.id, { type: PresetListType.Folder, data: item.folder });
        item.folder.children.forEach((p: Preset) => map.set(p.id, { type: PresetListType.Preset, data: p }));
      }
    });
    return map;
  }, [presets]);

  const itemParentMap = useMemo(() => {
    const map = new Map<string, string | null>();
    presets.forEach((item: UserPreset) => {
      if (item.preset) {
        map.set(item.preset.id, null);
      } else if (item.folder) {
        const folderId = item.folder.id;
        map.set(folderId, null);
        item.folder.children.forEach((p: Preset) => map.set(p.id, folderId));
      }
    });
    return map;
  }, [presets]);

  // Favorites first (a favorite also stays in its folder), then the folders, then the presets in
  // no folder. A search shows only the matches, in open sections.
  const isSearching = query.trim() !== '';
  const sections = useMemo<Array<PresetSection>>(() => {
    const matches = (preset: Preset) => matchesQuery(preset.name, query);
    const favoritePresets = allPresets.filter((preset) => favorites.has(preset.id) && matches(preset));
    // A–Z across groups too; the custom order keeps them in the order of their groups.
    if (!isCustomOrder) favoritePresets.sort((a, b) => comparePresetNames(a.name, b.name));
    const folderSections = folders
      .map((folder) => ({
        key: folder.id,
        title: folder.name,
        presets: folder.children.filter(matches),
        folder,
        defaultOpen: false,
      }))
      .filter((section) => !isSearching || section.presets.length > 0);
    const ungrouped = rootPresets.filter(matches);
    return [
      ...(favoritePresets.length > 0
        ? [
            {
              key: FAVORITES_SECTION,
              title: t('editor.looks.favorites'),
              presets: favoritePresets,
              defaultOpen: true,
            },
          ]
        : []),
      ...folderSections,
      ...(ungrouped.length > 0
        ? [{ key: UNGROUPED_SECTION, title: t('editor.looks.noGroup'), presets: ungrouped, defaultOpen: true }]
        : []),
    ];
  }, [allPresets, favorites, folders, isCustomOrder, isSearching, query, rootPresets, t]);

  const isOpen = useCallback(
    (section: PresetSection) => isSearching || isSectionOpen(section.key, section.defaultOpen),
    [isSearching, isSectionOpen],
  );

  const wantedPresets = useMemo(() => {
    const seen = new Map<string, Preset>();
    sections.filter(isOpen).forEach((section) => section.presets.forEach((preset) => seen.set(preset.id, preset)));
    return [...seen.values()];
  }, [isOpen, sections]);

  // A preset deleted or saved again (New Look's Update or Configure) loses its preview; the
  // preview queue below renders a changed one again.
  const renderedPresetsRef = useRef(new Map<string, Preset>());
  useEffect(() => {
    const current = new Map(allPresets.map((preset) => [preset.id, preset]));
    const stale = Object.keys(previewsRef.current).filter((id) => {
      const rendered = renderedPresetsRef.current.get(id);
      return !current.has(id) || (rendered !== undefined && rendered !== current.get(id));
    });
    renderedPresetsRef.current = current;
    if (stale.length > 0) {
      const remaining = { ...previewsRef.current };
      stale.forEach((id) => {
        revokeBlobUrl(remaining[id]);
        delete remaining[id];
      });
      previewsRef.current = remaining;
      setPreviews(remaining);
    }
  }, [allPresets]);

  useEffect(() => {
    return () => {
      Object.values(previewsRef.current).forEach(revokeBlobUrl);
    };
  }, []);

  const sensors = useSensors(
    useSensor(PointerSensor, {
      activationConstraint: {
        distance: 10,
      },
    }),
  );

  const { setNodeRef: setRootNodeRef, isOver: isRootOver } = useDroppable({ id: 'root' });

  /** Renders a preset's preview; one rendered for a photo no longer open is dropped. */
  const renderPresetPreview = useCallback(async (preset: Preset) => {
    if (previewsRef.current[preset.id] !== undefined) return;
    const pathAtStart = currentImagePathRef.current;
    try {
      // A preview shows the preset on the unedited photo.
      const imageData: Uint8Array = await invoke(Invokes.GeneratePresetPreview, {
        jsAdjustments: {
          ...INITIAL_ADJUSTMENTS,
          ...(await fitWhiteBalance(preset.adjustments, INITIAL_ADJUSTMENTS)),
        },
      });
      if (pathAtStart !== currentImagePathRef.current) return;

      const url = URL.createObjectURL(new Blob([new Uint8Array(imageData)], { type: 'image/jpeg' }));
      previewsRef.current = { ...previewsRef.current, [preset.id]: url };
      setPreviews((prev: Record<string, string | null>) => {
        revokeBlobUrl(prev[preset.id]);
        return { ...prev, [preset.id]: url };
      });
    } catch (error) {
      console.error(`Failed to generate preview for preset ${preset.name}:`, error);
      if (pathAtStart === currentImagePathRef.current) {
        previewsRef.current = { ...previewsRef.current, [preset.id]: null };
        setPreviews((prev: Record<string, string | null>) => ({ ...prev, [preset.id]: null }));
      }
    }
  }, []);

  const clearAppliedPreset = useCallback(() => {
    setActivePresetId(null);
    setReplacedValues(null);
    setAppliedAdjustments(null);
    writtenValuesRef.current = null;
  }, []);

  // Another photo (or one not ready yet) drops the previews and the applied preset.
  useEffect(() => {
    const isPathChanged = selectedImage?.path !== currentImagePathRef.current;
    if (isPathChanged || !selectedImage?.isReady) {
      Object.values(previewsRef.current).forEach(revokeBlobUrl);
      previewsRef.current = {};
      setPreviews({});
      clearAppliedPreset();
      fitRequest.current++;
      if (isPathChanged && selectedImage?.path) {
        currentImagePathRef.current = selectedImage.path;
      }
    }
  }, [clearAppliedPreset, selectedImage?.isReady, selectedImage?.path]);

  // The presets of open sections render one by one, through the queue shared with profiles and LUTs,
  // while the browser can be seen (the Looks tab, or an open left panel section).
  useEffect(() => {
    if (!frame.isOpen || !selectedImage?.isReady) return;
    queuePreviews(
      PREVIEW_OWNER,
      wantedPresets
        .filter((preset) => previewsRef.current[preset.id] === undefined)
        .map((preset) => ({ key: preset.id, run: () => renderPresetPreview(preset) })),
    );
    return () => cancelPreviews(PREVIEW_OWNER);
  }, [frame.isOpen, renderPresetPreview, selectedImage?.isReady, selectedImage?.path, wantedPresets]);

  // The preset stops being applied once one of its own settings changes elsewhere (a slider,
  // Undo, a history step, a snapshot); other settings may change freely (owner decision 7).
  useEffect(() => {
    const written = writtenValuesRef.current;
    if (activePresetId && written && !holdsValues(adjustments, written)) clearAppliedPreset();
  }, [activePresetId, adjustments, clearAppliedPreset]);

  const handleApplyPreset = async (preset: Preset) => {
    const request = ++fitRequest.current;
    // A preset with crop or transform leaves Crop first, keeping its crop, so Escape there cannot
    // undo the preset's crop or its removal (owner decision 8 of Plan item 49).
    if (presetHoldsSection(preset, 'geometry') && useUIStore.getState().activeRightPanel === Panel.Crop) applyCrop();
    if (activePresetId === preset.id) {
      // Clicking it again puts back only the settings it replaced.
      if (replacedValues) setAdjustments((prev: Adjustments) => ({ ...prev, ...replacedValues }));
      clearAppliedPreset();
      return;
    }

    // The preset's white balance is fitted to this photo, its masks get new ids and are fitted
    // to it; the editor makes their AI parts.
    const fitted = await fitWhiteBalance(preset.adjustments, adjustments);
    if (request !== fitRequest.current) return;
    const current = useEditorStore.getState().adjustments;
    const size = openPhotoMaskSize({ ...current, ...fitted });
    const applied = withMasks(fitted, (masks) => masksForApplying(masks, size));
    const replaced = Object.fromEntries(
      Object.keys(applied).map((key) => [key, current[key as keyof Adjustments]]),
    ) as Partial<Adjustments>;
    writtenValuesRef.current = applied;
    setReplacedValues(replaced);
    setActivePresetId(preset.id);
    setPresetIntensity(100);
    setAppliedAdjustments(applied);
    setAdjustments(
      (prevAdjustments: Adjustments) => ({
        ...prevAdjustments,
        ...applied,
      }),
      presetHistoryLabel(preset.name, t),
    );
    makeAiMasksFor(applied.masks);
  };

  const handleIntensityChange = useCallback(
    (intensity: number) => {
      if (!appliedAdjustments) return;
      setPresetIntensity(intensity);
      // Masks do not mix: they stay as applied, with the AI parts made for this photo.
      const { masks: _masks, ...mixable } = appliedAdjustments;
      const mixed = {
        ...mixPresetAdjustments(mixable, intensity, INITIAL_ADJUSTMENTS),
        ...mixKelvinWhite(mixable, intensity / 100, selectedImage?.asShotWhite),
      };
      writtenValuesRef.current = { ...writtenValuesRef.current, ...mixed };
      setAdjustments((prev: Adjustments) => ({
        ...prev,
        ...mixed,
      }));
    },
    [appliedAdjustments, selectedImage?.asShotWhite, setAdjustments],
  );

  /** Hovering a preset shows it on the photo, as profiles and LUTs do. */
  const startPreview = async (preset: Preset) => {
    const request = ++fitRequest.current;
    const fitted = await fitWhiteBalance(preset.adjustments, useEditorStore.getState().adjustments);
    if (request !== fitRequest.current) return;
    setEditor((state) => ({ previewOverride: { ...state.adjustments, ...fitted } }));
  };
  const endPreview = useCallback(() => {
    fitRequest.current++;
    setEditor({ previewOverride: null });
  }, [setEditor]);
  useEffect(() => endPreview, [endPreview]);

  const handleNewGroupSave = (name: string) => {
    if (newGroupState.presetId) {
      movePresetToGroup(newGroupState.presetId, { type: 'new', name });
    } else {
      addFolder(name);
    }
    setNewGroupState({ isOpen: false, presetId: null });
  };

  const handleRenameFolderSave = (newName: string) => {
    if (renameFolder) {
      renameItem(renameFolder.id, newName);
    }
    setRenameFolder(null);
  };

  /** Delete Group asks first; its presets stay, in no group. */
  const confirmDeleteFolder = (folder: PresetFolder) => {
    useUIStore.getState().setUI({
      confirmModalState: {
        confirmText: t('editor.looks.deleteGroup'),
        confirmVariant: 'destructive',
        isOpen: true,
        message: t('editor.looks.deleteGroupMessage', { name: folder.name, count: folder.children.length }),
        onConfirm: () => deleteFolder(folder.id),
        title: t('editor.looks.deleteGroup'),
      },
    });
  };

  /** Opens the folder a preset was dropped into, so it stays in view. */
  const openFolder = (folderId: string) => {
    if (!isSectionOpen(folderId, false)) toggleSection(folderId, false);
  };

  const handleDragStart = (event: any) => {
    setActiveItem(allItemsMap.get(event.active.id) ?? null);
  };

  const handleDragEnd = (event: any) => {
    const { active, over } = event;
    setActiveItem(null);

    const activeId = active.id;
    const activeParentId = itemParentMap.get(activeId);
    const activeType = active.data.current?.type;

    if (!over) {
      if (activeParentId !== null) {
        movePreset(activeId, null, null);
      }
      return;
    }

    if (active.id === over.id) {
      return;
    }

    const overId = over.id;
    const overParentId = itemParentMap.get(overId);
    const overType = over.data.current?.type;

    const targetFolderId = overType === PresetListType.Folder ? overId : overParentId;

    // In A–Z a drop still moves a preset into or out of a group, but does not reorder.
    if (activeType === PresetListType.Preset && targetFolderId) {
      if (activeParentId !== targetFolderId) {
        movePreset(activeId, targetFolderId);
        openFolder(targetFolderId);
      } else if (isCustomOrder) {
        reorderItems(activeId, overId);
      }
      return;
    }

    if (activeParentId !== null && !targetFolderId) {
      movePreset(activeId, null, overId);
      return;
    }

    if (activeParentId === null && !targetFolderId && isCustomOrder) {
      reorderItems(activeId, overId);
      return;
    }
  };

  const handleImportPresets = async () => {
    try {
      const selectedPaths = await openDialog({
        filters: [
          { name: t('editor.presets.dialog.allPresetFiles'), extensions: ['rrpreset', 'xmp', 'lrtemplate'] },
          { name: t('editor.presets.dialog.rapidRawPreset'), extensions: ['rrpreset'] },
          { name: t('editor.presets.dialog.legacyPreset'), extensions: ['xmp', 'lrtemplate'] },
        ],
        multiple: true,
        title: t('editor.presets.dialog.importPresetsTitle'),
      });

      if (!selectedPaths) {
        return;
      }

      const paths = Array.isArray(selectedPaths) ? selectedPaths : [selectedPaths];
      if (paths.length === 0) {
        return;
      }

      const { failures } = await importPresetsFromFiles(paths);

      failures.forEach((failure: PresetImportFailure) =>
        console.error(`Failed to import ${failure.fileName}: ${failure.error}`),
      );
    } catch (error) {
      console.error('Failed to import presets:', error);
    }
  };

  const handleExport = async (item: UserPreset) => {
    const isFolder = !!item.folder;
    const name = isFolder ? item.folder?.name : item.preset?.name;
    const itemsToExport = [item];

    try {
      const filePath = await saveDialog({
        defaultPath: `${name}.rrpreset`.replace(/[<>:"/\\|?*]/g, '_'),
        filters: [{ name: t('editor.presets.dialog.presetFile'), extensions: ['rrpreset'] }],
        title: t('editor.presets.dialog.exportTitle', {
          type: isFolder ? t('editor.presets.types.group') : t('editor.presets.types.preset'),
        }),
      });

      if (filePath) {
        await exportPresetsToFile(itemsToExport, filePath);
      }
    } catch (error) {
      console.error(`Failed to export ${isFolder ? PresetListType.Folder : PresetListType.Preset}:`, error);
    }
  };

  const handleExportAllPresets = async () => {
    if (presets.length === 0) {
      return;
    }
    try {
      const filePath = await saveDialog({
        defaultPath: 'all_presets.rrpreset',
        filters: [{ name: t('editor.presets.dialog.presetFile'), extensions: ['rrpreset'] }],
        title: t('editor.presets.dialog.exportAllTitle'),
      });

      if (filePath) {
        await exportPresetsToFile(presets, filePath);
      }
    } catch (error) {
      console.error('Failed to export all presets:', error);
    }
  };

  const handleFolderContextMenu = (event: React.MouseEvent, folder: PresetFolder) => {
    event.preventDefault();
    event.stopPropagation();
    showContextMenu(event.clientX, event.clientY, [
      {
        icon: Plus,
        label: t('editor.presets.menu.newPreset'),
        onClick: () => openLookDialog({ mode: 'new', type: 'preset', group: { type: 'existing', id: folder.id } }),
      },
      {
        icon: Edit,
        label: t('editor.looks.renameGroup'),
        onClick: () => setRenameFolder(folder),
      },
      {
        icon: FileDown,
        label: t('editor.presets.menu.exportGroup'),
        onClick: () => handleExport({ folder }),
      },
      { type: OPTION_SEPARATOR },
      {
        icon: Trash2,
        isDestructive: true,
        label: t('editor.looks.deleteGroup'),
        onClick: () => confirmDeleteFolder(folder),
      },
    ]);
  };

  const handlePresetContextMenu = (event: React.MouseEvent, preset: Preset) => {
    event.preventDefault();
    event.stopPropagation();
    const folderId = findPresetFolderId(presets, preset.id) ?? null;
    showContextMenu(event.clientX, event.clientY, [
      {
        icon: Save,
        label: t('editor.presets.menu.updateWithCurrent'),
        onClick: () => openLookDialog({ mode: 'updatePreset', preset }),
      },
      {
        icon: Settings2,
        label: t('editor.presets.menu.configurePreset'),
        onClick: () => openLookDialog({ mode: 'configurePreset', preset }),
      },
      {
        icon: FolderInput,
        label: t('editor.looks.moveToGroup'),
        submenu: [
          {
            label: t('editor.looks.noGroup'),
            checked: folderId === null,
            onClick: () => movePresetToGroup(preset.id, NO_GROUP),
          },
          ...folders.map((folder) => ({
            label: folder.name,
            checked: folderId === folder.id,
            onClick: () => movePresetToGroup(preset.id, { type: 'existing', id: folder.id }),
          })),
          { type: OPTION_SEPARATOR },
          {
            icon: FolderPlus,
            label: t('editor.looks.newGroup'),
            onClick: () => setNewGroupState({ isOpen: true, presetId: preset.id }),
          },
        ],
      },
      { type: OPTION_SEPARATOR },
      {
        icon: CopyPlus,
        label: t('editor.presets.menu.duplicatePreset'),
        onClick: () => duplicatePreset(preset.id),
      },
      {
        icon: FileDown,
        label: t('editor.presets.menu.exportPreset'),
        onClick: () => handleExport({ preset }),
      },
      { type: OPTION_SEPARATOR },
      {
        icon: Trash2,
        isDestructive: true,
        label: t('editor.presets.menu.deletePreset'),
        onClick: () => deleteItem(preset.id),
      },
    ]);
  };

  const handleBackgroundContextMenu = (event: React.MouseEvent) => {
    if (!event.currentTarget.contains(event.target as Node)) {
      return;
    }
    event.preventDefault();
    showContextMenu(event.clientX, event.clientY, [
      {
        icon: Plus,
        label: t('editor.presets.menu.newPreset'),
        onClick: () => openLookDialog({ mode: 'new', type: 'preset' }),
      },
      {
        icon: FolderPlus,
        label: t('editor.looks.newGroup'),
        onClick: () => setNewGroupState({ isOpen: true, presetId: null }),
      },
      // Saves A–Z as the custom order, so it is offered only there.
      ...(isCustomOrder
        ? [
            { type: OPTION_SEPARATOR },
            {
              disabled: presets.length === 0,
              icon: SortAsc,
              label: t('editor.presets.menu.sortAll'),
              onClick: sortAllPresetsAlphabetically,
            },
          ]
        : []),
    ]);
  };

  const supportsTooltip = (preset: Preset) => {
    const features = [];
    if (presetHoldsSection(preset, 'masks')) features.push(t('editor.presets.supports.masks'));
    if (presetHoldsSection(preset, 'geometry')) features.push(t('editor.presets.supports.cropTransform'));
    return features.length > 0 ? t('editor.presets.supports.label', { features: features.join(' + ') }) : undefined;
  };

  const renderPreset = (preset: Preset, isDraggable: boolean) => {
    const itemProps: BrowserItemProps = {
      name: preset.name,
      preview: previews[preset.id],
      isSelected: preset.id === activePresetId,
      isFavorite: favorites.has(preset.id),
      onToggleFavorite: () => toggleFavorite(preset.id),
      onClick: () => {
        endPreview();
        handleApplyPreset(preset);
      },
      onMouseEnter: () => startPreview(preset),
      onContextMenu: (event) => handlePresetContextMenu(event, preset),
      badges: presetBadges(preset),
      details: <PresetDetails preset={preset} />,
      tooltip: isGrid ? undefined : supportsTooltip(preset),
    };
    const item = isGrid ? <BrowserTile {...itemProps} /> : <BrowserRow {...itemProps} />;
    return isDraggable ? <DraggablePreset preset={preset}>{item}</DraggablePreset> : item;
  };

  const activePreset = activePresetId ? (allItemsMap.get(activePresetId)?.data as Preset | undefined) : undefined;
  // The Amount slider shows once: in the first open section that lists the applied preset.
  const activeSectionKey = activePresetId
    ? sections.find((section) => isOpen(section) && section.presets.some((preset) => preset.id === activePresetId))?.key
    : undefined;
  const activeContent = activePreset && (
    <div className="px-1 pt-1 pb-2 cursor-auto" onClick={(event) => event.stopPropagation()}>
      <Slider
        min={0}
        max={200}
        defaultValue={100}
        value={presetIntensity}
        onChange={(event: any) => handleIntensityChange(Number(event.target.value))}
        onDragStateChange={handleDragStateChange}
        label={t('editor.presets.amount')}
        step={1}
      />
    </div>
  );

  const renderSectionItems = (section: PresetSection) => (
    <BrowserItems
      isGrid={isGrid}
      items={section.presets}
      getKey={(preset) => preset.id}
      renderItem={(preset) => renderPreset(preset, section.key !== FAVORITES_SECTION)}
      activeKey={section.key === activeSectionKey ? activePresetId : null}
      activeContent={activeContent}
    />
  );

  // The presets outside folders need no header when nothing else is listed.
  const hasOnlyUngrouped = sections.length === 1 && sections[0].key === UNGROUPED_SECTION;

  return (
    <DndContext sensors={sensors} onDragStart={handleDragStart} onDragEnd={handleDragEnd}>
      <div className={clsx('flex flex-col', frame.scrolls && 'h-full')}>
        {frame.render(
          <>
            <button
              className="p-2 rounded-full hover:bg-surface transition-colors"
              onClick={toggleCustomOrder}
              data-tooltip={t(
                isCustomOrder ? 'editor.presets.tooltips.customOrder' : 'editor.presets.tooltips.sortedByName',
              )}
            >
              {isCustomOrder ? <GripVertical size={18} /> : <ArrowDownAZ size={18} />}
            </button>
            <button
              className="p-2 rounded-full hover:bg-surface transition-colors"
              onClick={onNavigateToCommunity}
              data-tooltip={t('editor.presets.tooltips.explore')}
            >
              <Users size={18} />
            </button>
            <button
              className="p-2 rounded-full hover:bg-surface transition-colors"
              disabled={isLoading}
              onClick={handleImportPresets}
              data-tooltip={t('editor.presets.tooltips.import')}
            >
              <FileUp size={18} />
            </button>
            <button
              className="p-2 rounded-full hover:bg-surface transition-colors"
              disabled={presets.length === 0 || isLoading}
              onClick={handleExportAllPresets}
              data-tooltip={t('editor.presets.tooltips.export')}
            >
              <FileDown size={18} />
            </button>
            <button
              className="p-2 rounded-full hover:bg-surface transition-colors"
              disabled={isLoading}
              onClick={() => openLookDialog({ mode: 'new', type: 'preset' })}
              data-tooltip={t('editor.presets.tooltips.saveNew')}
            >
              <Plus size={18} />
            </button>
          </>,
          <>
            {presets.length > 0 && (
              <BrowserToolbar
                query={query}
                onQueryChange={setQuery}
                placeholder={t('editor.looks.searchPresets')}
                isGrid={isGrid}
                onGridChange={setGrid}
              />
            )}

            <div
              className={clsx(
                'p-4 compact:p-2 space-y-2 compact:space-y-1 rounded-lg transition-colors',
                frame.scrolls && 'grow overflow-y-auto',
                isRootOver && 'bg-surface-hover',
              )}
              onContextMenu={handleBackgroundContextMenu}
              onMouseLeave={endPreview}
              ref={setRootNodeRef}
            >
              {isLoading && presets.length === 0 && (
                <Text
                  as="div"
                  variant={TextVariants.heading}
                  color={TextColors.secondary}
                  weight={TextWeights.normal}
                  className="text-center mt-4"
                >
                  <Loader2 size={14} className="animate-spin inline-block mr-2" /> {t('editor.presets.status.loading')}
                </Text>
              )}
              {!isLoading && presets.length === 0 ? (
                <div className="text-center text-text-secondary flex flex-col items-center gap-4 compact:gap-2 pt-4 compact:pt-2">
                  <Text className="max-w-xs">{t('editor.presets.status.empty')}</Text>
                  <Button variant="secondary" onClick={onNavigateToCommunity}>
                    <Users size={16} className="mr-2" />
                    {t('editor.presets.status.getCommunity')}
                  </Button>
                </div>
              ) : isSearching && sections.length === 0 ? (
                <Text color={TextColors.secondary} className="text-center pt-4">
                  {t('editor.looks.noMatches')}
                </Text>
              ) : hasOnlyUngrouped ? (
                renderSectionItems(sections[0])
              ) : (
                sections.map((section) => {
                  const sectionIsOpen = isOpen(section);
                  const onToggle = () => toggleSection(section.key, section.defaultOpen);
                  if (section.folder) {
                    return (
                      <FolderSection
                        key={section.key}
                        folder={section.folder}
                        isDraggable={isCustomOrder}
                        isOpen={sectionIsOpen}
                        onToggle={onToggle}
                        onContextMenu={(event) => handleFolderContextMenu(event, section.folder!)}
                      >
                        {section.presets.length > 0 ? (
                          renderSectionItems(section)
                        ) : (
                          <Text variant={TextVariants.small} color={TextColors.secondary} className="px-2">
                            {t('editor.looks.emptyGroup')}
                          </Text>
                        )}
                      </FolderSection>
                    );
                  }
                  return (
                    <BrowserSection
                      key={section.key}
                      count={section.presets.length}
                      icon={
                        section.key === FAVORITES_SECTION ? (
                          <Star size={14} className="text-accent" fill="currentColor" />
                        ) : undefined
                      }
                      isOpen={sectionIsOpen}
                      onToggle={onToggle}
                      title={section.title}
                    >
                      {renderSectionItems(section)}
                    </BrowserSection>
                  );
                })
              )}
            </div>
          </>,
        )}

        <CreateFolderModal
          isOpen={newGroupState.isOpen}
          onClose={() => setNewGroupState({ isOpen: false, presetId: null })}
          onSave={handleNewGroupSave}
          placeholder={t('editor.looks.newGroupPlaceholder')}
          title={t('editor.looks.newGroupTitle')}
        />
        <RenameFolderModal
          currentName={renameFolder?.name ?? ''}
          isOpen={renameFolder !== null}
          onClose={() => setRenameFolder(null)}
          onSave={handleRenameFolderSave}
          title={t('editor.looks.renameGroupTitle')}
        />
      </div>
      <DragOverlay>
        {activeItem ? (
          activeItem.type === PresetListType.Preset ? (
            <div className="w-64">
              <BrowserRow
                name={activeItem.data.name}
                preview={previews[activeItem.data.id]}
                isSelected={false}
                isFavorite={favorites.has(activeItem.data.id)}
                onToggleFavorite={() => undefined}
                onClick={() => undefined}
              />
            </div>
          ) : (
            <div className="flex items-center gap-2 p-2 rounded-lg bg-surface w-64">
              <FolderIcon size={16} />
              <Text color={TextColors.primary} weight={TextWeights.medium} className="grow truncate select-none">
                {activeItem.data.name}
              </Text>
            </div>
          )
        ) : null}
      </DragOverlay>
    </DndContext>
  );
}
