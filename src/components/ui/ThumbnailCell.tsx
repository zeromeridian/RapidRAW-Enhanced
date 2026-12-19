import { Blend, Hourglass, Layers, Maximize2, SlidersHorizontal, Star } from 'lucide-react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import { COLOR_LABELS, Color } from '../../utils/adjustments';
import { ImageFlag } from '../../utils/imageFlags';
import { PairBadgePart, StackMemberPosition, StackVisualInfo } from '../../utils/imageGrouping';
import { toggleStacksOfPaths } from '../../hooks/useLibraryActions';
import { useProcessStore } from '../../store/useProcessStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import { TextColors, TextVariants } from '../../types/typography';
import Text from './Text';

/**
 * The parts every thumbnail cell shares (Plan item 117): Library grid, list, filmstrip and culling
 * draw their states, rejected dimming, badges and stack marks from here, in the theme's named cell
 * colours (`--app-cell*`, `themes.ts`).
 */

export interface ThumbnailState {
  isActive: boolean;
  isSelected: boolean;
  /** Draws the hover ring without the pointer, e.g. while a context menu is open on the cell. */
  isForcedHover?: boolean;
  /** A photo of an expanded stack: a `shaded` cell takes the stack shading while not selected. */
  isInStack?: boolean;
}

/** Whether a photo is shown as part of an expanded stack (`StackBand`, the stack cell shading). */
export const isInExpandedStack = (info?: StackVisualInfo): info is StackVisualInfo => !!info && !info.collapsed;

/**
 * Where a cell draws its state:
 * - `shaded`: Lightroom Classic's cell shading (Plan item 113) on a thumbnail's frame, the cell
 *   itself with padding around its content (grid, filmstrip); hover draws an outline in the frame,
 *   and an idle cell is `bg-cell`, or `bg-cell-stack` in an expanded stack. The active cell also
 *   draws a dark hairline around its content, between the bright frame and the photo (owner,
 *   2026-12-15: the active photo must stand out), so the content goes last in the cell.
 *   Keep `RejectedDim` inside the content, so a rejected photo keeps its shaded frame.
 * - `inset`: an outline on an overlay inside a large preview (culling).
 * - `row`: an outline on an overlay inside a list row (the row tints its own background).
 * Overlays go last in the cell, above `RejectedDim`, so a dimmed photo keeps a clear mark.
 */
export type ThumbnailStatePlacement = 'shaded' | 'inset' | 'row';

const STATE_CLASSES: Record<
  ThumbnailStatePlacement,
  { active: string; selected: string; forcedHover: string; idle: string }
> = {
  shaded: {
    active: 'bg-cell-active [&>:last-child]:ring-1 [&>:last-child]:ring-black/60',
    selected: 'bg-cell-selected',
    forcedHover: 'ring-2 ring-inset ring-hover-color',
    idle: 'hover:ring-2 hover:ring-inset hover:ring-hover-color',
  },
  inset: {
    active: 'ring-2 ring-inset ring-cell-active',
    selected: 'ring-2 ring-inset ring-cell-selected',
    forcedHover: 'ring-2 ring-inset ring-hover-color',
    idle: 'group-hover:ring-2 group-hover:ring-inset group-hover:ring-hover-color',
  },
  row: {
    active: 'ring-1 ring-inset ring-cell-active',
    selected: 'ring-1 ring-inset ring-cell-selected',
    forcedHover: '',
    idle: '',
  },
};

export function thumbnailStateClass(
  { isActive, isSelected, isForcedHover = false, isInStack = false }: ThumbnailState,
  placement: ThumbnailStatePlacement,
): string {
  const classes = STATE_CLASSES[placement];
  if (isActive) return classes.active;
  if (isSelected) return classes.selected;
  const idle = isForcedHover ? classes.forcedHover : classes.idle;
  return placement === 'shaded' ? clsx(isInStack ? 'bg-cell-stack' : 'bg-cell', idle) : idle;
}

/**
 * Dims a rejected photo with everything on it (number, text and badges), Lightroom Classic style,
 * in the theme's `--app-cell-rejected`. Place it over the cell's content and before its state
 * overlay; `className` gives its stacking layer.
 */
export function RejectedDim({ flag, className }: { flag: ImageFlag; className: string }) {
  if (flag !== ImageFlag.Rejected) return null;
  return <div className={clsx('absolute inset-0 bg-cell-rejected pointer-events-none', className)} />;
}

const badgeSlotClass = (shown: boolean, maxWidth: 'max-w-3' | 'max-w-7' | 'max-w-10', spaced: boolean) =>
  clsx(
    'flex items-center transition-all duration-200 ease-out overflow-hidden',
    shown ? `${maxWidth} opacity-100 scale-100` : 'max-w-0 opacity-0 scale-75 pointer-events-none',
    shown && spaced ? 'ml-1.5' : 'ml-0',
  );

/**
 * The badge pill in a thumbnail's top right corner (edited, AI upscaled, LUT not saved, colour
 * label, rating, RAW+JPEG group), over a soft shade that keeps it readable on bright photos.
 * `compact` is the filmstrip's size.
 */
export function ThumbnailBadges({
  tags,
  rating,
  isEdited,
  isUpscaled = false,
  unsavedLutName,
  groupBadge,
  pairParts,
  compact = false,
}: {
  tags?: string[] | null;
  rating: number;
  isEdited: boolean;
  isUpscaled?: boolean;
  /** The name of a LUT the photo carries that this computer's LUT folder does not have. */
  unsavedLutName?: string;
  /** A RAW+JPEG group; a stack shows `StackMarks` instead, so leave it out for stacks. */
  groupBadge?: { label: string; count?: number };
  /** The file types of a pair with one side dropped by a Keep command (Plan item 157), for groups and stacks. */
  pairParts?: PairBadgePart[];
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const displayEditIcon = useSettingsStore((s) => s.appSettings?.displayEditIcon ?? true);

  const colorTag = tags?.find((tag) => tag.startsWith('color:'))?.substring(6);
  const colorLabel = COLOR_LABELS.find((c: Color) => c.name === colorTag);

  const hasEditIcon = isEdited && displayEditIcon;
  const hasLutIcon = unsavedLutName !== undefined;
  const hasIconBefore = hasEditIcon || isUpscaled || hasLutIcon;
  const hasColorLabel = !!colorLabel;
  const hasRating = rating > 0;
  const hasGroupBadge = !!groupBadge;
  const hasPairParts = !!pairParts?.length;
  const hasAnyBadge = hasIconBefore || hasColorLabel || hasRating || hasGroupBadge || hasPairParts;

  return (
    <>
      <div
        className={clsx(
          'absolute top-0 right-0 bg-linear-to-bl via-black/0 to-transparent pointer-events-none z-0 transition-opacity duration-200 ease-in-out',
          compact ? 'w-3/4 h-3/4 from-black/25' : 'w-1/2 h-1/2 from-black/20',
          hasAnyBadge ? 'opacity-100' : 'opacity-0',
        )}
      />

      <div
        className={clsx(
          'absolute flex items-center justify-end z-10 pointer-events-none',
          compact ? 'top-1 right-1' : 'top-1.5 right-1.5',
        )}
      >
        <div
          className={clsx(
            'rounded-full h-5 px-1.5 flex items-center justify-center gap-0 pointer-events-auto transition-all duration-200 ease-out origin-top-right bg-black/30 shadow-md',
            hasAnyBadge ? 'opacity-100 scale-100' : 'opacity-0 scale-90 pointer-events-none',
          )}
        >
          <div className={clsx('text-white', badgeSlotClass(hasEditIcon, 'max-w-3', false))}>
            <SlidersHorizontal size={12} />
          </div>

          <div
            className={clsx('text-white', badgeSlotClass(isUpscaled, 'max-w-3', hasEditIcon))}
            data-tooltip={isUpscaled ? t('adjustments.details.aiUpscale') : undefined}
          >
            <Maximize2 size={12} />
          </div>

          <div
            className={clsx('text-white', badgeSlotClass(hasLutIcon, 'max-w-3', hasEditIcon || isUpscaled))}
            data-tooltip={hasLutIcon ? t('ui.lut.notSavedMark', { name: unsavedLutName }) : undefined}
          >
            <Blend size={12} />
          </div>

          <div className={clsx('justify-center shrink-0', badgeSlotClass(hasColorLabel, 'max-w-3', hasIconBefore))}>
            <div
              className="w-3 h-3 rounded-full transition-colors duration-200"
              style={{ backgroundColor: colorLabel ? colorLabel.color : 'transparent' }}
            />
          </div>

          <div
            className={clsx('gap-0.5 shrink-0', badgeSlotClass(hasRating, 'max-w-7', hasIconBefore || hasColorLabel))}
          >
            <Text variant={TextVariants.small} color={TextColors.white}>
              {rating}
            </Text>
            <Star size={12} className="text-white fill-white" />
          </div>

          <div
            className={clsx(
              'shrink-0 rounded-sm',
              badgeSlotClass(hasGroupBadge, 'max-w-10', hasIconBefore || hasColorLabel || hasRating),
            )}
            data-tooltip={groupBadge?.label}
          >
            <Layers size={12} className="text-white" />
            {!!groupBadge?.count && (
              <Text variant={TextVariants.small} color={TextColors.white} className="ml-0.5">
                {groupBadge.count}
              </Text>
            )}
          </div>

          {pairParts && hasPairParts && (
            <div
              className={clsx(
                'flex items-center gap-1 shrink-0 text-[10px] font-semibold leading-none',
                (hasIconBefore || hasColorLabel || hasRating || hasGroupBadge) && 'ml-1.5',
              )}
            >
              {pairParts.map(({ label, dropped }) =>
                dropped ? (
                  <s key={label} className="text-white/55" data-tooltip={t('pairs.droppedSide', { type: label })}>
                    {label}
                  </s>
                ) : (
                  <span key={label} className="text-white">
                    {label}
                  </span>
                ),
              )}
            </div>
          )}
        </div>
      </div>
    </>
  );
}

/** Collapses or expands the stack `path` belongs to (its count square and grip bars, as in Lightroom Classic). */
const toggleStackOfPath = (path: string) => toggleStacksOfPaths([path]);

const startsStack = (position: StackMemberPosition) => position === 'first' || position === 'only';
const endsStack = (position: StackMemberPosition) => position === 'last' || position === 'only';

/**
 * Behind each photo of an expanded stack, Lightroom Classic style (Plan item 82): one band in the
 * stack's cell shading joins the stack's cells across the `gap` between them, exactly as tall as the
 * cells and ending at the stack's first and last cells, so neighbouring stacks and rows stay apart.
 * Grip bars in the gap before and after the stack collapse it. Place it first in a `relative` cell
 * wrapper.
 */
export const StackBand = ({ info, gap, path }: { info?: StackVisualInfo; gap: number; path: string }) => {
  const { t } = useTranslation();
  if (!isInExpandedStack(info)) return null;
  const half = gap / 2;
  const starts = startsStack(info.position);
  const ends = endsStack(info.position);
  const grip = (side: 'left' | 'right') => (
    <button
      type="button"
      className="absolute top-0 bottom-0 flex items-center justify-center gap-px pointer-events-auto cursor-pointer opacity-60 hover:opacity-100"
      style={{ [side]: -half, width: half }}
      data-tooltip={t('ui.bottomBar.tooltips.toggleStack')}
      onClick={(event) => {
        event.stopPropagation();
        toggleStackOfPath(path);
      }}
    >
      <span className="w-px h-6 max-h-[40%] bg-text-secondary" />
      <span className="w-px h-6 max-h-[40%] bg-text-secondary" />
    </button>
  );
  return (
    <div
      className={clsx(
        'absolute top-0 bottom-0 pointer-events-none bg-cell-stack',
        starts && 'rounded-l-md',
        ends && 'rounded-r-md',
      )}
      style={{ left: starts ? 0 : -half, right: ends ? 0 : -half }}
    >
      {starts && grip('left')}
      {ends && grip('right')}
    </div>
  );
};

interface StackMarkProps {
  info?: StackVisualInfo;
  count?: number;
  label?: string;
  path: string;
  compact?: boolean;
}

/**
 * The stack mark in a photo's corner (Plan item 82): the top of the stack shows Lightroom Classic's
 * count square, which collapses or expands the stack; the other photos a small stack icon. It has
 * no position of its own: `StackMarks` places it, or a corner row that shares it with more marks.
 */
export const StackCornerMark = ({ info, count, label, path, compact = false }: StackMarkProps) => {
  if (!info) return null;
  if (!info.isCover) {
    return (
      <div className="rounded-sm bg-black/55 text-white p-0.5 pointer-events-none" data-tooltip={label}>
        <Layers size={compact ? 9 : 11} />
      </div>
    );
  }
  return (
    <button
      type="button"
      className={clsx(
        'rounded-sm bg-white text-black font-semibold leading-none tabular-nums cursor-pointer pointer-events-auto shadow-[0_1px_3px_rgba(0,0,0,0.6)] hover:bg-white/80',
        compact ? 'min-w-3.5 h-3.5 px-0.5 text-[9px]' : 'min-w-4 h-4 px-1 text-[10px]',
      )}
      data-tooltip={label}
      onClick={(event) => {
        event.stopPropagation();
        toggleStackOfPath(path);
      }}
    >
      {count}
    </button>
  );
};

/**
 * Marks a cell that shows the camera's embedded preview while the photo's thumbnail is made (Plan
 * item 159), in the bottom right corner. Place it in the `relative` image area.
 */
export const CameraPreviewMark = ({ path, compact = false }: { path: string; compact?: boolean }) => {
  const { t } = useTranslation();
  const isCameraPreview = useProcessStore((state) => Boolean(state.cameraPreviewPaths[path]));
  if (!isCameraPreview) return null;
  return (
    <div
      className={clsx(
        'absolute z-20 rounded-sm bg-black/55 text-white p-0.5 pointer-events-auto',
        compact ? 'bottom-0.5 right-0.5' : 'bottom-1.5 right-1.5',
      )}
      data-tooltip={t('library.items.cameraPreview')}
    >
      <Hourglass size={compact ? 9 : 11} />
    </div>
  );
};

/**
 * The frame of a stack's top photo, collapsed or expanded (Plan item 160): an inset line in
 * `--app-cell-stack-frame` around the image area, 2 px (`compact`, the filmstrip's: 1 px). The other
 * photos of an expanded stack get none (owner, 2026-12-19): drawn smaller by
 * `thumbnailPaddingClass`, the stack band around them is their frame. A collapsed stack has no band,
 * so its tile always gets the frame, also when a filter makes another photo stand in for the top.
 * Grid and filmstrip only (not the list). Place it in the `relative` image area.
 */
export const StackFrame = ({ info, compact = false }: { info?: StackVisualInfo; compact?: boolean }) =>
  info && (info.isCover || info.collapsed) ? (
    <div
      className={clsx(
        'absolute inset-0 z-20 ring-inset ring-cell-stack-frame pointer-events-none',
        compact ? 'ring-1' : 'ring-2',
      )}
    />
  ) : null;

/** `StackCornerMark` in a photo's top left corner. Place it in the `relative` image area. */
export const StackMarks = (props: StackMarkProps) => {
  if (!props.info) return null;
  return (
    <div className={clsx('absolute z-20 pointer-events-none', props.compact ? 'top-0.5 left-0.5' : 'top-1.5 left-1.5')}>
      <StackCornerMark {...props} />
    </div>
  );
};

/** A `shaded` cell's padding: the grid's, the filmstrip's, and the active filmstrip photo's wider one. */
export type ThumbnailPadding = 'grid' | 'filmstrip' | 'filmstripActive';

/** Each padding, and the same grown by 4 % of the cell on every side for a stacked photo. */
const PADDING_CLASSES: Record<ThumbnailPadding, { plain: string; stacked: string }> = {
  grid: { plain: 'p-1.5', stacked: 'p-[calc(0.375rem_+_4%)]' },
  filmstrip: { plain: 'p-1', stacked: 'p-[calc(0.25rem_+_4%)]' },
  filmstripActive: { plain: 'p-2', stacked: 'p-[calc(0.5rem_+_4%)]' },
};

/**
 * The padding of a `shaded` cell (grid, filmstrip): every stacked photo is drawn about 8 % smaller
 * (Plan item 160), so the top photo's `StackFrame`, or the stack band around the others, reads as a
 * frame set in from the cell.
 */
export const thumbnailPaddingClass = (padding: ThumbnailPadding, stackVisual?: StackVisualInfo): string =>
  stackVisual ? PADDING_CLASSES[padding].stacked : PADDING_CLASSES[padding].plain;
