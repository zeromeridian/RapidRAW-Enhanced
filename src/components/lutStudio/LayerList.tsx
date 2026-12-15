import { useRef, useState } from 'react';
import clsx from 'clsx';
import { ArrowDown, ArrowUp, Box, Eye, EyeOff, Lock, Plus, Trash2 } from 'lucide-react';
import type { ParseKeys } from 'i18next';
import { useTranslation } from 'react-i18next';
import Button from '../ui/Button';
import Text from '../ui/Text';
import { OPTION_SEPARATOR } from '../ui/AppProperties';
import { HEADING_CLASS, SECONDARY_BUTTON } from './styles';
import { useContextMenu } from '../../context/ContextMenuContext';
import {
  addLutLayer,
  deleteLutLayer,
  editLutLayer,
  importLutBase,
  isLutBaseUnusable,
  moveLutLayer,
  reorderLutLayer,
  selectLutRow,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import type { Layer, Project } from '../../utils/lutStudio/api';
import {
  BASE_ID,
  blendOf,
  blockOf,
  canMove,
  fileStem,
  hasBase,
  isLeftover,
  presetOf,
  rangeOf,
  tiedTo,
} from '../../utils/lutStudio/model';
import { TextColors, TextVariants } from '../../types/typography';

/** A layer type's name; a type this version does not know shows as stored. */
export const layerTypeKey = (type: string) => `lutStudio.layerTypes.${type}` as ParseKeys;

/** A press on a row becomes a drag after moving this many pixels. */
const DRAG_START_PX = 4;

/** What a row says under the name: type, then blend and tone range when not the default. */
function useLayerSummary(project: Project) {
  const { t } = useTranslation();
  return (layer: Layer) => {
    if (isLeftover(layer)) {
      const owner = tiedTo(project, layer);
      return owner ? t('lutStudio.layers.tiedTo', { name: owner.name }) : t('lutStudio.layers.tiedToMissing');
    }
    const range = presetOf(rangeOf(layer));
    return [
      t(layerTypeKey(layer.type), { defaultValue: layer.type }),
      blendOf(layer) !== 'normal' && t(`lutStudio.blend.${blendOf(layer)}` as ParseKeys),
      range !== 'all' && t(`lutStudio.range.${range}` as ParseKeys),
    ]
      .filter(Boolean)
      .join(' · ');
  };
}

interface DragState {
  id: string;
  /** The rows that move: the layer and its leftover. */
  rows: string[];
  /** The row the layer lands before; null past the last row. */
  before: string | null;
}

interface RowProps {
  id: string;
  name: string;
  summary: string;
  isDraggable: boolean;
  dropClass: string;
  onPointerDown?(event: React.PointerEvent): void;
  leading: React.ReactNode;
  trailing?: React.ReactNode;
  isIndented?: boolean;
  isOff?: boolean;
  summaryColor?: (typeof TextColors)[keyof typeof TextColors];
}

function Row({
  id,
  name,
  summary,
  isDraggable,
  dropClass,
  onPointerDown,
  leading,
  trailing,
  isIndented = false,
  isOff = false,
  summaryColor,
}: RowProps) {
  const { t } = useTranslation();
  const isSelected = useLutStudioStore((state) => state.selectedId === id);
  return (
    <div
      data-row={id}
      className={clsx(
        'group relative flex items-center gap-1.5 px-1.5 py-1 rounded-md transition-colors',
        isIndented && 'pl-5',
        isSelected ? 'bg-surface' : 'hover:bg-surface/60',
        dropClass,
      )}
    >
      {leading}
      <button
        type="button"
        onClick={() => selectLutRow(id)}
        onPointerDown={onPointerDown}
        data-tooltip={isDraggable ? t('lutStudio.layers.dragTooltip') : undefined}
        className="min-w-0 flex-1 text-left"
      >
        <Text as="span" className="block truncate" color={isOff ? TextColors.secondary : TextColors.primary}>
          {name || t('lutStudio.layers.unnamed')}
        </Text>
        <Text as="span" variant={TextVariants.small} color={summaryColor} className="block truncate">
          {summary}
        </Text>
      </button>
      {trailing}
    </div>
  );
}

function RowAction({
  label,
  onClick,
  disabled,
  children,
}: {
  label: string;
  onClick(): void;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      data-tooltip={label}
      disabled={disabled}
      onClick={onClick}
      className="p-1 rounded text-text-secondary hover:text-text-primary hover:bg-card-active disabled:opacity-30 disabled:pointer-events-none"
    >
      {children}
    </button>
  );
}

/**
 * Layers top to bottom in the order they apply: pre layers, the base cube, then the layers, each leftover under
 * its Grade. Rows drag by their name to reorder (pointer events, not HTML drag and drop, which the webview's
 * file drop can swallow); a layer moves with its leftover, and one drag is one undo step.
 */
export default function LayerList({ project }: { project: Project }) {
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  const summary = useLayerSummary(project);
  const selectedId = useLutStudioStore((state) => state.selectedId);
  const baseStatus = useLutStudioStore((state) => state.baseStatus);
  const list = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<DragState | null>(null);

  const rowElements = (moving: string[]) =>
    [...(list.current?.querySelectorAll<HTMLElement>('[data-row]') ?? [])].filter(
      (row) => !moving.includes(row.dataset.row ?? ''),
    );

  const startDrag = (event: React.PointerEvent, id: string) => {
    if (event.button !== 0) return;
    const moving = blockOf(project, id);
    const startY = event.clientY;
    let isActive = false;
    let to = -1;
    const target = (y: number) => {
      const rows = rowElements(moving);
      const index = rows.filter((row) => {
        const box = row.getBoundingClientRect();
        return box.top + box.height / 2 < y;
      }).length;
      return { to: index, before: rows[index]?.dataset.row ?? null };
    };
    const move = (moveEvent: PointerEvent) => {
      if (!isActive && Math.abs(moveEvent.clientY - startY) < DRAG_START_PX) return;
      isActive = true;
      const next = target(moveEvent.clientY);
      to = next.to;
      setDrag({ id, rows: moving, before: next.before });
    };
    const stop = (commit: boolean) => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', cancel);
      window.removeEventListener('keydown', key, true);
      setDrag(null);
      if (commit && isActive && to >= 0) reorderLutLayer(id, to);
    };
    const up = () => stop(true);
    const cancel = () => stop(false);
    const key = (keyEvent: KeyboardEvent) => {
      if (keyEvent.key !== 'Escape') return;
      keyEvent.stopPropagation();
      stop(false);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', cancel);
    window.addEventListener('keydown', key, true);
  };

  const dropClass = (id: string) => {
    if (!drag) return '';
    if (drag.rows.includes(id)) return 'opacity-40';
    if (drag.before === id) return 'shadow-[inset_0_2px_0_var(--color-accent)]';
    if (drag.before === null && rowElements(drag.rows).at(-1)?.dataset.row === id) {
      return 'shadow-[inset_0_-2px_0_var(--color-accent)]';
    }
    return '';
  };

  const layerRow = (layer: Layer) => {
    const isOff = layer.enabled === false;
    const EnabledIcon = isOff ? EyeOff : Eye;
    const leftover = isLeftover(layer);
    const isFocused = layer.id === selectedId;
    return (
      <Row
        key={layer.id}
        id={layer.id}
        name={layer.name}
        summary={summary(layer)}
        isDraggable={!leftover}
        isIndented={leftover}
        isOff={isOff}
        dropClass={dropClass(layer.id)}
        onPointerDown={leftover ? undefined : (event) => startDrag(event, layer.id)}
        leading={
          <>
            {leftover && <Lock size={12} className="shrink-0 text-text-secondary" />}
            <RowAction
              label={t(isOff ? 'lutStudio.layers.turnOn' : 'lutStudio.layers.turnOff', { name: layer.name })}
              onClick={() => editLutLayer(layer.id, (l) => ({ ...l, enabled: l.enabled === false }))}
            >
              <EnabledIcon size={14} className={clsx(isOff && 'opacity-50')} />
            </RowAction>
          </>
        }
        trailing={
          <>
            <Text
              as="span"
              variant={TextVariants.small}
              className={clsx(
                'shrink-0 tabular-nums',
                isFocused ? 'hidden' : 'group-hover:hidden group-focus-within:hidden',
              )}
            >
              {Math.round(layer.opacity * 100)}%
            </Text>
            <span
              className={clsx(
                'shrink-0 items-center',
                isFocused ? 'flex' : 'hidden group-hover:flex group-focus-within:flex',
              )}
            >
              {!leftover && (
                <>
                  <RowAction
                    label={t('lutStudio.layers.moveUp')}
                    disabled={!canMove(project, layer.id, -1)}
                    onClick={() => moveLutLayer(layer.id, -1)}
                  >
                    <ArrowUp size={14} />
                  </RowAction>
                  <RowAction
                    label={t('lutStudio.layers.moveDown')}
                    disabled={!canMove(project, layer.id, 1)}
                    onClick={() => moveLutLayer(layer.id, 1)}
                  >
                    <ArrowDown size={14} />
                  </RowAction>
                </>
              )}
              <RowAction label={t('lutStudio.layers.delete')} onClick={() => deleteLutLayer(layer.id)}>
                <Trash2 size={14} />
              </RowAction>
            </span>
          </>
        }
      />
    );
  };

  const openAddMenu = (event: React.MouseEvent) => {
    const box = event.currentTarget.getBoundingClientRect();
    showContextMenu(box.left, box.bottom, [
      { label: t('lutStudio.layers.addGrade'), onClick: () => addLutLayer('grade') },
      { label: t('lutStudio.layers.addRecipe'), onClick: () => addLutLayer('tirRecipe') },
      { label: t('lutStudio.layers.addPoints'), onClick: () => addLutLayer('points') },
      { type: OPTION_SEPARATOR },
      {
        label: t(hasBase(project) ? 'lutStudio.base.replace' : 'lutStudio.base.import'),
        onClick: importLutBase,
      },
    ]);
  };

  const isEmpty = !hasBase(project) && project.layers.length === 0;
  const baseSummary = isLutBaseUnusable(baseStatus)
    ? t(`lutStudio.base.state.${baseStatus?.state}` as ParseKeys)
    : [
        baseStatus?.size && `${baseStatus.size}³`,
        project.base.embedded != null ? t('lutStudio.base.embedded') : fileStem(project.base.path ?? ''),
      ]
        .filter(Boolean)
        .join(' · ');

  return (
    <div className="flex flex-col min-h-0 flex-1">
      <div className="flex items-center justify-between px-3 pt-2">
        <Text variant={TextVariants.heading} className={HEADING_CLASS}>
          {t('lutStudio.layers.title')}
        </Text>
        <button
          type="button"
          aria-label={t('lutStudio.layers.add')}
          data-tooltip={t('lutStudio.layers.add')}
          onClick={openAddMenu}
          className="p-1 rounded text-text-secondary hover:text-text-primary hover:bg-card-active"
        >
          <Plus size={16} />
        </button>
      </div>
      <Text variant={TextVariants.small} className="px-3">
        {t('lutStudio.layers.order')}
      </Text>
      <div ref={list} className="flex flex-col gap-0.5 p-2 min-h-0 overflow-y-auto custom-scrollbar">
        {isEmpty && (
          <Text variant={TextVariants.small} className="p-2">
            {t('lutStudio.layers.empty')}
          </Text>
        )}
        {(project.pre ?? []).map(layerRow)}
        {hasBase(project) && (
          <Row
            id={BASE_ID}
            name={t('lutStudio.base.title')}
            summary={baseSummary}
            isDraggable={false}
            dropClass={dropClass(BASE_ID)}
            leading={<Box size={14} className="shrink-0 mx-1 text-text-secondary" />}
          />
        )}
        {project.layers.map(layerRow)}
      </div>
      {/* Under the rows and outside their scroll, so the add buttons stay in view however many layers there are. */}
      <div className="shrink-0 flex flex-col gap-2 mx-2 px-2 pt-3 pb-2 border-t border-surface">
        <Button className={SECONDARY_BUTTON} onClick={() => addLutLayer('grade')}>
          {t('lutStudio.layers.addGrade')}
        </Button>
        <Button className={SECONDARY_BUTTON} onClick={() => addLutLayer('tirRecipe')}>
          {t('lutStudio.layers.addRecipe')}
        </Button>
        <Button className={SECONDARY_BUTTON} onClick={() => addLutLayer('points')}>
          {t('lutStudio.layers.addPoints')}
        </Button>
        <Button className={SECONDARY_BUTTON} onClick={importLutBase}>
          {t(hasBase(project) ? 'lutStudio.base.replace' : 'lutStudio.layers.addBase')}
        </Button>
      </div>
    </div>
  );
}
