import { Fragment, ReactNode, useEffect, useRef, useState } from 'react';
import { ImageOff, Star } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import clsx from 'clsx';
import { Panel } from '../AppProperties';
import { useUIStore } from '../../../store/useUIStore';
import { useLooksFrame } from './LooksFrame';

/** Columns of the grid layout. */
const GRID_COLUMNS = 3;

export interface BrowserItemProps {
  name: string;
  /** The open photo with the item applied: a URL, `null` when it failed, `undefined` while pending. */
  preview: string | null | undefined;
  isSelected: boolean;
  isFavorite: boolean;
  onToggleFavorite(): void;
  onClick(): void;
  /** The pointer rested on the item with no button held (a drag across it does not count). */
  onHover?(): void;
  onContextMenu?(event: React.MouseEvent): void;
  /** Small marks such as B&W or a preset's masks and crop: on the preview in the grid, after the name in the list. */
  badges?: ReactNode;
  /** The list's second line, e.g. a preset's settings count. */
  details?: ReactNode;
  tooltip?: string;
}

/** How long a left panel section takes to open (`CollapsibleSection`), before its item can be scrolled to. */
const SECTION_OPEN_MS = 300;

/** How long the pointer rests on an item before its hover preview, so moving across the list shows none. */
const HOVER_PREVIEW_DELAY_MS = 500;

/**
 * An item's mouse handlers for a hover preview, which starts once the pointer has rested on it. It is
 * skipped while a button is held (dragging a slider or a mask's handle across the browser must not show
 * the item on the photo) and while Crop is open, whose render leaves hover previews out (owner decision 8
 * of Plan item 49). A press ends the wait: the click applies the item or opens its menu.
 */
function useHoverPreview(onHover: (() => void) | undefined) {
  const timerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const onHoverRef = useRef(onHover);
  useEffect(() => {
    onHoverRef.current = onHover;
  }, [onHover]);
  useEffect(() => () => clearTimeout(timerRef.current), []);

  const cancel = () => clearTimeout(timerRef.current);
  const handleMouseEnter = (event: React.MouseEvent) => {
    cancel();
    if (event.buttons !== 0) return;
    timerRef.current = setTimeout(() => {
      if (useUIStore.getState().activeRightPanel !== Panel.Crop) onHoverRef.current?.();
    }, HOVER_PREVIEW_DELAY_MS);
  };
  return { onMouseEnter: handleMouseEnter, onMouseLeave: cancel, onMouseDown: cancel };
}

/**
 * Scrolls the selected item into view as the Looks tab opens (the current profile), or in the left
 * panel when its section is revealed (Basic → Profile's name), once the section has opened.
 */
function useRevealWhenSelected(isSelected: boolean) {
  const { revealRequest } = useLooksFrame();
  const ref = useRef<HTMLDivElement>(null);
  const isSelectedRef = useRef(isSelected);
  const [requestAtMount] = useState(revealRequest);
  useEffect(() => {
    isSelectedRef.current = isSelected;
  }, [isSelected]);
  useEffect(() => {
    if (!isSelectedRef.current || (revealRequest !== null && revealRequest === requestAtMount)) return;
    if (revealRequest === null) {
      ref.current?.scrollIntoView({ block: 'nearest' });
      return;
    }
    const timer = setTimeout(() => ref.current?.scrollIntoView({ block: 'nearest' }), SECTION_OPEN_MS);
    return () => clearTimeout(timer);
  }, [requestAtMount, revealRequest]);
  return ref;
}

function Preview({ name, preview }: Pick<BrowserItemProps, 'name' | 'preview'>) {
  if (preview === undefined) return <div className="w-full h-full animate-pulse bg-surface" />;
  if (preview === null) {
    return (
      <div className="w-full h-full flex items-center justify-center text-text-secondary">
        <ImageOff size={18} />
      </div>
    );
  }
  return <img src={preview} alt={name} className="w-full h-full object-cover pointer-events-none" draggable={false} />;
}

function FavoriteStar({
  isFavorite,
  onToggle,
  isOnPreview,
}: {
  isFavorite: boolean;
  onToggle(): void;
  isOnPreview: boolean;
}) {
  const { t } = useTranslation();
  return (
    <button
      aria-pressed={isFavorite}
      className={clsx(
        'p-0.5 rounded-sm transition-opacity shrink-0',
        isOnPreview && 'absolute top-1 right-1 bg-black/40',
        isFavorite
          ? 'text-accent'
          : 'opacity-0 group-hover/look:opacity-100 hover:text-text-primary ' +
              (isOnPreview ? 'text-white' : 'text-text-secondary'),
      )}
      data-tooltip={isFavorite ? t('editor.favorites.remove') : t('editor.favorites.add')}
      onClick={(event) => {
        event.stopPropagation();
        onToggle();
      }}
      onPointerDown={(event) => event.stopPropagation()}
    >
      <Star size={12} fill={isFavorite ? 'currentColor' : 'none'} />
    </button>
  );
}

/** An item of the grid layout: a square preview with the name below it. */
export function BrowserTile({
  name,
  preview,
  isSelected,
  isFavorite,
  onToggleFavorite,
  onClick,
  onHover,
  onContextMenu,
  badges,
  tooltip,
}: BrowserItemProps) {
  const ref = useRevealWhenSelected(isSelected);
  const hoverHandlers = useHoverPreview(onHover);
  return (
    <div
      ref={ref}
      className={clsx(
        'group/look relative aspect-square rounded-md overflow-hidden bg-bg-primary border-2 cursor-pointer transition-colors',
        isSelected ? 'border-accent' : 'border-transparent hover:border-surface',
      )}
      data-tooltip={tooltip ?? name}
      onClick={onClick}
      onContextMenu={onContextMenu}
      {...hoverHandlers}
      role="button"
    >
      <Preview name={name} preview={preview} />
      {badges && <div className="absolute top-1 left-1 flex items-center gap-1 pointer-events-none">{badges}</div>}
      <span className="absolute inset-x-0 bottom-0 px-1 py-0.5 text-[10px] text-white bg-black/50 truncate text-left">
        {name}
      </span>
      <FavoriteStar isFavorite={isFavorite} onToggle={onToggleFavorite} isOnPreview />
    </div>
  );
}

/** An item of the list layout: a small preview, the name and its details. */
export function BrowserRow({
  name,
  preview,
  isSelected,
  isFavorite,
  onToggleFavorite,
  onClick,
  onHover,
  onContextMenu,
  badges,
  details,
  tooltip,
}: BrowserItemProps) {
  const ref = useRevealWhenSelected(isSelected);
  const hoverHandlers = useHoverPreview(onHover);
  return (
    <div
      ref={ref}
      className={clsx(
        'group/look flex items-center gap-3 compact:gap-2 p-1.5 rounded-lg border-2 cursor-pointer transition-colors',
        isSelected ? 'border-accent bg-surface' : 'border-transparent bg-surface hover:bg-card-active',
      )}
      data-tooltip={tooltip}
      onClick={onClick}
      onContextMenu={onContextMenu}
      {...hoverHandlers}
      role="button"
    >
      <div className="w-20 h-14 compact:w-16 compact:h-11 rounded-md overflow-hidden bg-bg-tertiary shrink-0">
        <Preview name={name} preview={preview} />
      </div>
      <div className="grow min-w-0">
        <div className="flex items-center gap-1.5 min-w-0">
          <span className="truncate text-sm compact:text-xs font-medium text-text-primary">{name}</span>
          {badges}
        </div>
        {details}
      </div>
      <FavoriteStar isFavorite={isFavorite} onToggle={onToggleFavorite} isOnPreview={false} />
    </div>
  );
}

interface BrowserItemsProps<T> {
  isGrid: boolean;
  items: ReadonlyArray<T>;
  getKey(item: T): string;
  renderItem(item: T): ReactNode;
  /** The applied item, whose `activeContent` (its strength slider) shows under it, or under its row in the grid. */
  activeKey?: string | null;
  activeContent?: ReactNode;
}

/** A section's items in the grid or list layout. */
export function BrowserItems<T>({ isGrid, items, getKey, renderItem, activeKey, activeContent }: BrowserItemsProps<T>) {
  const activeIndex = activeContent ? items.findIndex((item) => getKey(item) === activeKey) : -1;
  // In the grid the slider takes a full row after the active item's row.
  const contentAfter =
    activeIndex < 0
      ? -1
      : isGrid
        ? Math.min(Math.ceil((activeIndex + 1) / GRID_COLUMNS) * GRID_COLUMNS, items.length) - 1
        : activeIndex;
  return (
    <div className={isGrid ? 'grid grid-cols-3 gap-2' : 'flex flex-col gap-1.5 compact:gap-1'}>
      {items.map((item, index) => (
        <Fragment key={getKey(item)}>
          {renderItem(item)}
          {index === contentAfter && <div className={clsx(isGrid && 'col-span-3')}>{activeContent}</div>}
        </Fragment>
      ))}
    </div>
  );
}
