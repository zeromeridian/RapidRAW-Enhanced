import type { CSSProperties } from 'react';
import { Blend, Hourglass, Layers, Maximize2, SlidersHorizontal, Star } from 'lucide-react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import { ImageFlag } from '../../utils/imageFlags';
import { PairBadgePart, StackMemberPosition, StackVisualInfo } from '../../utils/imageGrouping';
import type { ShownColorLabel } from '../../hooks/useColorLabels';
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

/** The width of the app's scroll bars in pixels (`::-webkit-scrollbar` in `styles.css`), kept free of cells. */
export const SCROLLBAR_WIDTH = 10;

export interface ThumbnailState {
  isActive: boolean;
  isSelected: boolean;
  /** Draws the hover ring without the pointer, e.g. while a context menu is open on the cell. */
  isForcedHover?: boolean;
}

/** Whether a photo is shown as part of an expanded stack. */
export const isInExpandedStack = (info?: StackVisualInfo): info is StackVisualInfo => !!info && !info.collapsed;

const startsStack = (position: StackMemberPosition) => position === 'first' || position === 'only';
const endsStack = (position: StackMemberPosition) => position === 'last' || position === 'only';

/** How much of a label's colour its cell takes; the rest is grey, so the photos beside it keep their look. */
const LABEL_TINT = '55%';
/** The greys under a label's colour, the same in every theme so the text on it stays readable (4.2:1 or more). */
const LABEL_TINT_GREYS = { plain: 'rgb(95 95 95)', stacked: 'rgb(54 54 54)' };

const hasCellTint = (label: ShownColorLabel | null): label is ShownColorLabel => label !== null && label.slot !== null;

/**
 * The shading and text colour of a whole grid or filmstrip cell, Lightroom Classic style (Plan items 113 and 181):
 * bright for the active photo, mid-grey for selected ones, else the label's colour, else the cell's grey; a
 * stacked photo's cell is clearly darker. Only a thin line parts neighbouring cells, in a shade of its own after
 * a stack's last cell, so two stacks side by side stay apart. An active or selected photo shows its label's
 * colour in `PhotoFrame` instead. A Custom label has no colour and shows its swatch only.
 */
export function shadedCell({
  isActive,
  isSelected,
  isForcedHover = false,
  stack,
  label,
}: ThumbnailState & { stack?: StackVisualInfo; label: ShownColorLabel | null }): {
  className: string;
  style?: CSSProperties;
} {
  const base = clsx(
    'border-r border-b border-b-cell-line',
    stack && endsStack(stack.position) ? 'border-r-cell-stack-end' : 'border-r-cell-line',
  );
  if (isActive) return { className: clsx(base, 'bg-cell-active text-cell-active-text') };
  if (isSelected) return { className: clsx(base, 'bg-cell-selected text-black') };
  const hover = isForcedHover
    ? 'ring-2 ring-inset ring-hover-color'
    : 'hover:ring-2 hover:ring-inset hover:ring-hover-color';
  if (hasCellTint(label)) {
    const grey = stack ? LABEL_TINT_GREYS.stacked : LABEL_TINT_GREYS.plain;
    return {
      // Red is the one label colour too dark for black text.
      className: clsx(base, hover, label.slot === 'red' ? 'text-white' : 'text-black'),
      style: { backgroundColor: `color-mix(in srgb, ${label.color} ${LABEL_TINT}, ${grey})` },
    };
  }
  return { className: clsx(base, hover, stack ? 'bg-cell-stack' : 'bg-cell', 'text-text-primary') };
}

/**
 * An overlay exactly over a photo. `ratio` (width / height) fits it to a photo shown whole inside the `relative`
 * photo area; without one it fills the area. `className` gives its stacking layer.
 */
const PhotoOverlay = ({
  ratio,
  className,
  style,
}: {
  ratio?: number | null;
  className: string;
  style: CSSProperties;
}) => (
  <div
    className={clsx(
      'absolute inset-0 flex items-center justify-center pointer-events-none [container-type:size]',
      className,
    )}
  >
    <div
      style={{
        ...style,
        width: ratio ? `min(100cqw, ${ratio} * 100cqh)` : '100%',
        height: ratio ? `min(100cqh, 100cqw / ${ratio})` : '100%',
      }}
    />
  </div>
);

/**
 * The line around an active or selected photo: its label's colour, or a dark hairline that parts the active photo
 * from its bright cell (owner, 2026-12-15). Place it in the `relative` photo area, over the photo.
 */
export const PhotoFrame = ({
  isActive,
  isSelected,
  label,
  ratio,
}: ThumbnailState & { label: ShownColorLabel | null; ratio?: number | null }) => {
  const isMarked = isActive || isSelected;
  const labelColor = isMarked && hasCellTint(label) ? label.color : null;
  if (!labelColor && !isActive) return null;
  return (
    <PhotoOverlay
      ratio={ratio}
      className="z-10"
      style={{ boxShadow: labelColor ? `inset 0 0 0 3px ${labelColor}` : 'inset 0 0 0 1px rgb(0 0 0 / 0.6)' }}
    />
  );
};

const MAX_RATING = 5;

/** The line under a photo: its rating in stars (dots up to five), and its label's swatch with the label's name. */
export const CellFooter = ({
  rating,
  label,
  height,
  compact = false,
}: {
  rating: number;
  label: ShownColorLabel | null;
  height: number;
  compact?: boolean;
}) => (
  <div className="relative flex shrink-0 items-center justify-center" style={{ height }}>
    {rating > 0 && (
      <div className={clsx('flex items-center', compact ? 'gap-px' : 'gap-0.5')}>
        {Array.from({ length: MAX_RATING }, (_, index) =>
          index < rating ? (
            <Star key={index} size={compact ? 9 : 12} className="fill-current" />
          ) : (
            <span key={index} className={clsx('flex justify-center', compact ? 'w-[9px]' : 'w-3')}>
              <span className="h-0.5 w-0.5 rounded-full bg-current opacity-70" />
            </span>
          ),
        )}
      </div>
    )}
    {label && (
      <span
        className={clsx('absolute right-0.5 rounded-full ring-1 ring-black/40', compact ? 'h-2 w-2' : 'h-2.5 w-2.5')}
        style={{ backgroundColor: label.color }}
        data-tooltip={label.name}
      />
    )}
  </div>
);

/**
 * Where an outline marks the state of a photo without a cell of its own; on an overlay that goes last, above
 * `RejectedDim`, so a dimmed photo keeps a clear mark:
 * - `inset`: inside a large preview (culling).
 * - `row`: inside a list row (the row tints its own background).
 */
export type ThumbnailStatePlacement = 'inset' | 'row';

const STATE_CLASSES: Record<
  ThumbnailStatePlacement,
  { active: string; selected: string; forcedHover: string; idle: string }
> = {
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
  { isActive, isSelected, isForcedHover = false }: ThumbnailState,
  placement: ThumbnailStatePlacement,
): string {
  const classes = STATE_CLASSES[placement];
  if (isActive) return classes.active;
  if (isSelected) return classes.selected;
  return isForcedHover ? classes.forcedHover : classes.idle;
}

/**
 * Dims a rejected photo with the marks on it, Lightroom Classic style, in the theme's
 * `--app-cell-rejected`. Place it over the photo (`ratio` as in `PhotoOverlay`) or over a whole list
 * row, before its state overlay.
 */
export function RejectedDim({ flag, ratio, className }: { flag: ImageFlag; ratio?: number | null; className: string }) {
  if (flag !== ImageFlag.Rejected) return null;
  return <PhotoOverlay ratio={ratio} className={className} style={{ backgroundColor: 'var(--color-cell-rejected)' }} />;
}

const badgeSlotClass = (shown: boolean, maxWidth: 'max-w-3' | 'max-w-10', spaced: boolean) =>
  clsx(
    'flex items-center transition-all duration-200 ease-out overflow-hidden',
    shown ? `${maxWidth} opacity-100 scale-100` : 'max-w-0 opacity-0 scale-75 pointer-events-none',
    shown && spaced ? 'ml-1.5' : 'ml-0',
  );

/**
 * The badge pill in a thumbnail's top right corner (edited, AI upscaled, LUT not saved, RAW+JPEG
 * group). The rating and the colour label are shown by the cell (`CellFooter`, `shadedCell`).
 * `compact` is the filmstrip's size.
 */
export function ThumbnailBadges({
  isEdited,
  isUpscaled = false,
  unsavedLutName,
  groupBadge,
  pairParts,
  compact = false,
}: {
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

  const hasEditIcon = isEdited && displayEditIcon;
  const hasLutIcon = unsavedLutName !== undefined;
  const hasIconBefore = hasEditIcon || isUpscaled || hasLutIcon;
  const hasGroupBadge = !!groupBadge;
  const hasPairParts = !!pairParts?.length;
  const hasAnyBadge = hasIconBefore || hasGroupBadge || hasPairParts;

  return (
    <div
      className={clsx(
        'absolute flex items-center justify-end z-10 pointer-events-none',
        compact ? 'top-1 right-1' : 'top-1.5 right-1.5',
      )}
    >
      <div
        className={clsx(
          'rounded-full h-5 px-1.5 flex items-center justify-center gap-0 pointer-events-auto transition-all duration-200 ease-out origin-top-right bg-black/45',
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

        <div
          className={clsx('shrink-0 rounded-sm', badgeSlotClass(hasGroupBadge, 'max-w-10', hasIconBefore))}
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
              (hasIconBefore || hasGroupBadge) && 'ml-1.5',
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
  );
}

/** Collapses or expands the stack `path` belongs to (its count square and grip bars, as in Lightroom Classic). */
const toggleStackOfPath = (path: string) => toggleStacksOfPaths([path]);

/**
 * Lightroom Classic's grip bars (Plan item 82) at the left edge of a stack's first cell and the right edge of its
 * last, both on a collapsed stack's one cell; a click collapses or expands the stack. They lie in the cell's
 * padding, so they never cover the photo. Place them in the `relative` cell.
 */
export const StackGrips = ({ info, path }: { info?: StackVisualInfo; path: string }) => {
  const { t } = useTranslation();
  if (!info) return null;
  const grip = (edgeClass: 'left-0' | 'right-0') => (
    <button
      type="button"
      className={clsx(
        'absolute inset-y-0 z-30 flex w-1.5 items-center justify-center gap-px cursor-pointer opacity-60 hover:opacity-100',
        edgeClass,
      )}
      data-tooltip={t('ui.bottomBar.tooltips.toggleStack')}
      onClick={(event) => {
        event.stopPropagation();
        toggleStackOfPath(path);
      }}
    >
      <span className="w-px h-6 max-h-[40%] bg-current" />
      <span className="w-px h-6 max-h-[40%] bg-current" />
    </button>
  );
  return (
    <>
      {startsStack(info.position) && grip('left-0')}
      {endsStack(info.position) && grip('right-0')}
    </>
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

/** `StackCornerMark` in a photo's top left corner. Place it in the `relative` image area. */
export const StackMarks = (props: StackMarkProps) => {
  if (!props.info) return null;
  return (
    <div className={clsx('absolute z-20 pointer-events-none', props.compact ? 'top-0.5 left-0.5' : 'top-1.5 left-1.5')}>
      <StackCornerMark {...props} />
    </div>
  );
};
