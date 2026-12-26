// Parts shared by the Masks and AI panels. Each panel passes its own labels, translated with
// literal `t()` keys so the i18n extractor still finds them; text both panels share (the component
// modes) is translated here.
import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import clsx from 'clsx';
import { motion, AnimatePresence } from 'framer-motion';
import { useDraggable, useDroppable } from '@dnd-kit/core';
import {
  Check,
  Circle,
  ClipboardPaste,
  Copy,
  Eye,
  EyeOff,
  FileEdit,
  Loader2,
  Minus,
  Plus,
  PlusSquare,
  RotateCcw,
  SquaresIntersect,
  Trash2,
} from 'lucide-react';

import Slider from '../../ui/Slider';
import Text from '../../ui/Text';
import {
  Mask,
  MASK_ICON_MAP,
  MaskType,
  SubMask,
  SubMaskMode,
  ToolType,
  formatMaskTypeName,
  getSubMaskName,
} from './Masks';
import { useContextMenu } from '../../../context/ContextMenuContext';
import { useEditorStore } from '../../../store/useEditorStore';
import {
  BRUSH_FEATHER_MAX,
  BRUSH_SIZE_MAX,
  BRUSH_SIZE_MIN,
  BrushSettings,
  OPTION_SEPARATOR,
} from '../../ui/AppProperties';
import { TextColors, TextVariants, TextWeights } from '../../../types/typography';

export interface BrushToolsLabels {
  size: string;
  feather: string;
  flow: string;
  density: string;
  brush: string;
  eraser: string;
}

export const BrushTools = ({
  settings,
  onSettingsChange,
  onDragStateChange,
  labels,
}: {
  settings: BrushSettings;
  onSettingsChange(updater: (settings: BrushSettings) => BrushSettings): void;
  onDragStateChange?: (isDragging: boolean) => void;
  labels: BrushToolsLabels;
}) => (
  <div>
    <Slider
      defaultValue={100}
      label={labels.size}
      max={BRUSH_SIZE_MAX}
      min={BRUSH_SIZE_MIN}
      onChange={(e) => onSettingsChange((s) => ({ ...s, size: Number(e.target.value) }))}
      step={1}
      value={settings.size}
      fillOrigin="min"
      onDragStateChange={onDragStateChange}
    />
    <Slider
      defaultValue={50}
      label={labels.feather}
      max={BRUSH_FEATHER_MAX}
      min={0}
      onChange={(e) => onSettingsChange((s) => ({ ...s, feather: Number(e.target.value) }))}
      step={1}
      value={settings.feather}
      fillOrigin="min"
      onDragStateChange={onDragStateChange}
    />
    {/* Lightroom Classic's Flow and Density (Plan item 167): what a stroke adds, and the most strokes build up to. */}
    <Slider
      defaultValue={100}
      label={labels.flow}
      max={100}
      min={0}
      onChange={(e) => onSettingsChange((s) => ({ ...s, flow: Number(e.target.value) }))}
      step={1}
      value={settings.flow}
      fillOrigin="min"
      onDragStateChange={onDragStateChange}
    />
    <Slider
      defaultValue={100}
      label={labels.density}
      max={100}
      min={0}
      onChange={(e) => onSettingsChange((s) => ({ ...s, density: Number(e.target.value) }))}
      step={1}
      value={settings.density}
      fillOrigin="min"
      onDragStateChange={onDragStateChange}
    />
    <div className="grid grid-cols-2 gap-2 pt-2">
      <button
        className={`p-2 rounded-md text-sm font-medium transition-colors flex items-center justify-center gap-2 ${settings.tool === ToolType.Brush ? 'text-primary bg-surface' : 'bg-surface text-text-secondary hover:bg-card-active'}`}
        onClick={() => onSettingsChange((s) => ({ ...s, tool: ToolType.Brush }))}
      >
        {labels.brush}
      </button>
      <button
        className={`p-2 rounded-md text-sm font-medium transition-colors flex items-center justify-center gap-2 ${settings.tool === ToolType.Eraser ? 'text-primary bg-surface' : 'bg-surface text-text-secondary hover:bg-card-active'}`}
        onClick={() => onSettingsChange((s) => ({ ...s, tool: ToolType.Eraser }))}
      >
        {labels.eraser}
      </button>
    </div>
  </div>
);

/**
 * Shows or hides the overlay of what is painted or masked (the `O` shortcut): the Masks panel's mask overlay and
 * Relight's Remove Brush overlay (Plan item 169).
 */
export function OverlayToggleButton({ tooltip }: { tooltip: string }) {
  const isVisible = useEditorStore((state) => state.maskOverlayVisible);
  const setEditor = useEditorStore((state) => state.setEditor);
  return (
    <button
      className={clsx(
        'p-2 rounded-full transition-colors',
        isVisible
          ? 'bg-green-500/20 text-green-400 hover:bg-green-500/30'
          : 'text-text-secondary opacity-60 hover:opacity-100 hover:bg-surface',
      )}
      onClick={() => setEditor({ maskOverlayVisible: !isVisible })}
      data-tooltip={tooltip}
      aria-pressed={isVisible}
      type="button"
    >
      {isVisible ? <Eye size={18} /> : <EyeOff size={18} />}
    </button>
  );
}

export function NewMaskDropZone({ isOver, text }: { isOver: boolean; text: string }) {
  return (
    <motion.div
      layout
      initial={{ opacity: 0, height: 0, marginTop: 0 }}
      animate={{ opacity: 1, height: 'auto', marginTop: '4px' }}
      exit={{ opacity: 0, height: 0, marginTop: 0 }}
      transition={{ duration: 0.2, ease: 'easeOut' }}
      className={`p-4 compact:p-2.5 rounded-lg text-center ${isOver ? 'border border-accent/80 bg-bg-tertiary/50' : ''}`}
    >
      <Text weight={TextWeights.medium}>{text}</Text>
    </motion.div>
  );
}

/** Drag data of a mask tool, from the empty panel's tiles or the tool strip. */
export const creationDragData = (type: Mask) => ({ type: 'Creation' as const, maskType: type });

/**
 * The mode of a component added with the Add button or by dropping a tool on a mask or component:
 * Alt/Option gives Subtract, as in Lightroom Classic.
 */
export const addMode = (isAltHeld: boolean) => (isAltHeld ? SubMaskMode.Subtractive : SubMaskMode.Additive);

/** What a dragged mask tool looks like under the pointer; − while Alt/Option makes it a Subtract. */
export function CreationDragPreview({ maskType, isSubtract }: { maskType: MaskType | undefined; isSubtract: boolean }) {
  const Icon = maskType?.icon || Circle;
  return (
    <Text
      as="div"
      variant={TextVariants.small}
      color={TextColors.primary}
      className="relative bg-surface rounded-lg gap-2 p-2 flex flex-col items-center justify-center aspect-square w-20 shadow-xl opacity-90"
    >
      {isSubtract && <Minus size={14} strokeWidth={3} className="absolute top-1.5 left-1.5" />}
      <Icon size={24} />
      <span className="text-center">{maskType ? formatMaskTypeName(maskType.type) : 'Mask'}</span>
    </Text>
  );
}

function MaskToolStripButton({
  maskType,
  idPrefix,
  tooltip,
  isDisabled,
  onClick,
  onRightClick,
}: {
  maskType: MaskType;
  idPrefix: string;
  tooltip: string;
  isDisabled: boolean;
  onClick(): void;
  onRightClick?(): void;
}) {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id: `${idPrefix}-${maskType.type}`,
    data: creationDragData(maskType.type),
    disabled: isDisabled,
  });
  return (
    <button
      type="button"
      ref={setNodeRef}
      {...listeners}
      {...attributes}
      aria-label={tooltip}
      data-tooltip={tooltip}
      disabled={isDisabled}
      onClick={onClick}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
      onMouseDown={(e) => {
        if (e.button === 2 && !isDisabled) onRightClick?.();
      }}
      className={`w-full h-10 compact:h-8 rounded-md bg-surface text-text-primary flex items-center justify-center transition-colors
        ${isDisabled ? 'opacity-50 cursor-not-allowed' : 'hover:bg-card-active active:bg-accent/20'}
        ${isDragging ? 'opacity-50' : ''}`}
    >
      <maskType.icon size={22} className="compact:size-5" />
    </button>
  );
}

/**
 * The mask tools as icon buttons above the list once it has entries (the empty panel shows the
 * named tiles instead). Each can be clicked, or dragged onto empty space, a container or a
 * component, like a tile. Six to a row across the panel's width, each group starting a new row,
 * so the layout does not change with the panel's width.
 */
export function MaskToolStrip({
  groups,
  idPrefix,
  getTooltip,
  isDisabled = () => false,
  onClick,
  onRightClick,
}: {
  groups: MaskType[][];
  idPrefix: string;
  getTooltip(maskType: MaskType): string;
  isDisabled?(maskType: MaskType): boolean;
  onClick(type: Mask): void;
  onRightClick?(type: Mask): void;
}) {
  return (
    <div className="flex flex-col gap-1.5 compact:gap-1 mb-3 compact:mb-2" onClick={(e) => e.stopPropagation()}>
      {groups.map((types, groupIndex) => (
        <div key={groupIndex} className="grid grid-cols-6 gap-1.5 compact:gap-1">
          {types.map((maskType) => (
            <MaskToolStripButton
              key={maskType.type}
              maskType={maskType}
              idPrefix={idPrefix}
              tooltip={getTooltip(maskType)}
              isDisabled={!!maskType.disabled || isDisabled(maskType)}
              onClick={() => onClick(maskType.type)}
              onRightClick={onRightClick && (() => onRightClick(maskType.type))}
            />
          ))}
        </div>
      ))}
    </div>
  );
}

export interface SubMaskRowLabels {
  rename: string;
  duplicate: string;
  duplicateAndInvert: string;
  copy: string;
  paste: string;
  delete: string;
  deleteTooltip: string;
}

const MASK_HIGHLIGHT_DELAY_MS = 150;

/**
 * While the pointer rests on a mask, AI edit or component row, the photo shows that item's area
 * alone (`hoveredMaskItemId`), even with the overlay off; the short delay keeps a quick pass over
 * the list from rendering every row's area. Cleared on leave and unmount.
 */
export function useMaskHoverHighlight(itemId: string) {
  const timeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const clearHighlight = useCallback(() => {
    if (timeoutRef.current) {
      clearTimeout(timeoutRef.current);
      timeoutRef.current = null;
    }
    const { hoveredMaskItemId, setEditor } = useEditorStore.getState();
    if (hoveredMaskItemId === itemId) setEditor({ hoveredMaskItemId: null });
  }, [itemId]);
  const startHighlight = useCallback(() => {
    if (timeoutRef.current) return;
    timeoutRef.current = setTimeout(() => {
      timeoutRef.current = null;
      useEditorStore.getState().setEditor({ hoveredMaskItemId: itemId });
    }, MASK_HIGHLIGHT_DELAY_MS);
  }, [itemId]);
  useEffect(() => clearHighlight, [clearHighlight]);
  return { startHighlight, clearHighlight };
}

const SUB_MASK_MODE_ICONS = {
  [SubMaskMode.Additive]: Plus,
  [SubMaskMode.Subtractive]: Minus,
  [SubMaskMode.Intersect]: SquaresIntersect,
};

/** A component's mode in front of its name; a click opens the mode menu. */
function SubMaskModeBadge({
  mode,
  label,
  onOpenMenu,
}: {
  mode: SubMaskMode;
  label: string;
  onOpenMenu(x: number, y: number): void;
}) {
  const ModeIcon = SUB_MASK_MODE_ICONS[mode] ?? Plus;
  return (
    <button
      type="button"
      aria-label={label}
      data-tooltip={label}
      className="w-6 h-6 -mx-1 shrink-0 rounded-md text-text-primary hover:bg-bg-primary hover:text-accent flex items-center justify-center"
      onClick={(e) => {
        e.stopPropagation();
        const rect = e.currentTarget.getBoundingClientRect();
        onOpenMenu(rect.left, rect.bottom + 4);
      }}
    >
      <ModeIcon size={14} strokeWidth={2.5} />
    </button>
  );
}

/** The Masks panel's show/hide button; the AI panel has none. */
export interface SubMaskVisibilityToggle {
  hideLabel: string;
  showLabel: string;
  onHoverChange(isHovered: boolean): void;
}

interface SubMaskRowProps {
  subMask: SubMask;
  /** 1-based position in its container. */
  index: number;
  totalCount: number;
  containerId: string;
  isActive: boolean;
  parentVisible?: boolean;
  onSelect(): void;
  updateSubMask(id: string, data: Partial<SubMask>): void;
  handleDelete(): void;
  handleDuplicate(): void;
  handleDuplicateAndInvert(): void;
  handlePaste(): void;
  handleCopy(): void;
  hasCopiedSubMask: boolean;
  activeDragItem: { type: string } | null;
  analyzingSubMaskId?: string | null;
  renamingId: string | null;
  setRenamingId(id: string | null): void;
  tempName: string;
  setTempName(name: string): void;
  labels: SubMaskRowLabels;
  visibilityToggle?: SubMaskVisibilityToggle;
  isParentLoading?: boolean;
}

export function SubMaskRow({
  subMask,
  index,
  totalCount,
  containerId,
  isActive,
  parentVisible,
  onSelect,
  updateSubMask,
  handleDelete,
  handleDuplicate,
  handleDuplicateAndInvert,
  handlePaste,
  handleCopy,
  hasCopiedSubMask,
  activeDragItem,
  analyzingSubMaskId,
  renamingId,
  setRenamingId,
  tempName,
  setTempName,
  labels,
  visibilityToggle,
  isParentLoading,
}: SubMaskRowProps) {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id: subMask.id,
    data: { type: 'SubMask', item: subMask, parentId: containerId },
  });
  const { setNodeRef: setDroppableRef, isOver } = useDroppable({
    id: subMask.id,
    data: { type: 'SubMask', item: subMask, parentId: containerId },
  });
  const setCombinedRef = (node: HTMLElement | null) => {
    setNodeRef(node);
    setDroppableRef(node);
  };
  const MaskIcon = MASK_ICON_MAP[subMask.type] || Circle;
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  // The first component is the base: the renderer ignores its mode, so it shows none.
  const isBase = index === 1;
  const modeLabels = {
    [SubMaskMode.Additive]: t('editor.masks.modes.add'),
    [SubMaskMode.Subtractive]: t('editor.masks.modes.subtract'),
    [SubMaskMode.Intersect]: t('editor.masks.modes.intersect'),
  };
  const modeOptions = () =>
    Object.values(SubMaskMode).map((mode) => ({
      label: modeLabels[mode],
      icon: subMask.mode === mode ? Check : undefined,
      onClick: () => {
        if (subMask.mode !== mode) updateSubMask(subMask.id, { mode });
      },
    }));
  const [isHovered, setIsHovered] = useState(false);
  const hoverTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const isDraggingContainer = activeDragItem?.type === 'Container';
  // An AI patch shows its Quick Eraser as busy while the patch itself is generated.
  const isAnalyzing = subMask.id === analyzingSubMaskId || (isParentLoading && subMask.type === Mask.QuickEraser);

  const { startHighlight, clearHighlight } = useMaskHoverHighlight(subMask.id);

  const handleMouseEnter = () => {
    if (hoverTimeoutRef.current) {
      clearTimeout(hoverTimeoutRef.current);
      hoverTimeoutRef.current = null;
    }
    setIsHovered(true);
    if (!activeDragItem) startHighlight();
  };

  const handleMouseLeave = () => {
    hoverTimeoutRef.current = setTimeout(() => setIsHovered(false), 1000);
    clearHighlight();
  };

  useEffect(() => {
    return () => {
      if (hoverTimeoutRef.current) clearTimeout(hoverTimeoutRef.current);
    };
  }, []);

  const handleRenameSubmit = () => {
    if (tempName.trim()) {
      const newName = tempName.trim();
      updateSubMask(subMask.id, { name: newName });
    }
    setRenamingId(null);
  };

  const onContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    showContextMenu(e.clientX, e.clientY, [
      {
        label: labels.rename,
        icon: FileEdit,
        onClick: () => {
          setRenamingId(subMask.id);
          setTempName(getSubMaskName(subMask));
        },
      },
      { label: labels.duplicate, icon: PlusSquare, onClick: handleDuplicate },
      { label: labels.duplicateAndInvert, icon: RotateCcw, onClick: handleDuplicateAndInvert },
      { label: labels.copy, icon: Copy, onClick: handleCopy },
      {
        label: labels.paste,
        icon: ClipboardPaste,
        disabled: !hasCopiedSubMask,
        onClick: handlePaste,
      },
      { type: OPTION_SEPARATOR },
      ...(isBase ? [] : [...modeOptions(), { type: OPTION_SEPARATOR }]),
      { label: labels.delete, icon: Trash2, isDestructive: true, onClick: handleDelete },
    ]);
  };

  const showNumber = isHovered && totalCount > 1;
  const isSubtractTinted = !isBase && !isActive && subMask.mode === SubMaskMode.Subtractive;

  return (
    <motion.div
      layout="position"
      initial={{ opacity: 0, x: -15 }}
      animate={{ opacity: 1, x: 0, scale: 1 }}
      exit={{ opacity: 0, x: -15, scale: 0.95, transition: { duration: 0.2 } }}
      ref={setCombinedRef}
      {...attributes}
      {...listeners}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      className={`flex items-center gap-2 p-2 compact:py-1 rounded-md transition-colors group cursor-pointer
            ${isActive ? 'bg-surface' : 'hover:bg-card-active'}
            ${isSubtractTinted ? 'bg-text-primary/5' : ''}
            ${isOver && !isDraggingContainer ? 'border-t-2 border-accent' : ''}
            ${isDragging ? 'opacity-40 z-50' : ''}
            ${parentVisible === false ? 'opacity-50' : ''}
            ${isDraggingContainer ? 'opacity-30 pointer-events-none' : ''}
            transition-opacity duration-300`}
      onClick={(e) => {
        e.stopPropagation();
        onSelect();
      }}
      onContextMenu={onContextMenu}
    >
      <Text
        as="div"
        variant={TextVariants.small}
        weight={TextWeights.bold}
        className="relative w-4 h-4 ml-1 shrink-0 flex items-center justify-center"
        data-tooltip={isBase ? t('editor.masks.modes.base') : undefined}
      >
        <AnimatePresence mode="wait" initial={false}>
          {isAnalyzing ? (
            <motion.div
              key="analyzing"
              initial={{ opacity: 0, scale: 0.5 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.5 }}
              transition={{ duration: 0.15 }}
              className="absolute"
            >
              <Loader2 size={16} className="animate-spin" />
            </motion.div>
          ) : showNumber ? (
            <motion.span
              key="number"
              initial={{ opacity: 0, scale: 0.5 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.5 }}
              transition={{ duration: 0.15 }}
              className="absolute"
            >
              {index}
            </motion.span>
          ) : (
            <motion.div
              key="icon"
              initial={{ opacity: 0, scale: 0.5 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.5 }}
              transition={{ duration: 0.15 }}
              className="absolute"
            >
              <MaskIcon size={16} />
            </motion.div>
          )}
        </AnimatePresence>
      </Text>
      {isBase ? (
        // Keeps the base's name in line with the names after a badge.
        <span className="w-4 shrink-0" aria-hidden />
      ) : (
        <SubMaskModeBadge
          mode={subMask.mode}
          label={modeLabels[subMask.mode]}
          onOpenMenu={(x, y) => showContextMenu(x, y, modeOptions())}
        />
      )}
      {renamingId === subMask.id ? (
        <input
          autoFocus
          className="bg-bg-primary text-sm w-full rounded px-1 outline-none border border-accent"
          value={tempName}
          onChange={(e) => setTempName(e.target.value)}
          onBlur={handleRenameSubmit}
          onKeyDown={(e) => e.key === 'Enter' && handleRenameSubmit()}
          onClick={(e) => e.stopPropagation()}
        />
      ) : (
        <Text color={TextColors.primary} className="flex-1 truncate select-none">
          {getSubMaskName(subMask)}
        </Text>
      )}
      <div className="flex opacity-0 group-hover:opacity-100 transition-opacity">
        {visibilityToggle && (
          <button
            className="p-1 hover:text-text-primary text-text-secondary"
            data-tooltip={subMask.visible ? visibilityToggle.hideLabel : visibilityToggle.showLabel}
            onMouseEnter={() => visibilityToggle.onHoverChange(true)}
            onMouseLeave={() => visibilityToggle.onHoverChange(false)}
            onClick={(e) => {
              e.stopPropagation();
              updateSubMask(subMask.id, { visible: !subMask.visible });
            }}
          >
            {subMask.visible ? <Eye size={16} /> : <EyeOff size={16} />}
          </button>
        )}
        <button
          className="p-1 hover:text-red-500 text-text-secondary"
          data-tooltip={labels.deleteTooltip}
          onClick={(e) => {
            e.stopPropagation();
            handleDelete();
          }}
        >
          <Trash2 size={16} />
        </button>
      </div>
    </motion.div>
  );
}
