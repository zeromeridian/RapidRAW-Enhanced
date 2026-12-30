import { createContext, ReactNode, useContext, useLayoutEffect } from 'react';
import { Star } from 'lucide-react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import type { ParseKeys } from 'i18next';
import Text from '../ui/Text';
import { TextColors, TextVariants, TextWeights } from '../../types/typography';
import { useSettingsStore } from '../../store/useSettingsStore';
import { ADJUSTMENT_TOOLS_BY_ID, getAdjustmentToolOrder } from '../../utils/adjustments';
import { favoriteKey, getFavoriteKeys, SINGLE_SLIDER_TOOLS, withFavoriteToggled } from '../../utils/adjustmentControls';

interface AdjustmentPanelContextValue {
  /** Sections, tools and sliders show a Favorites star (the photo's panels; masks have none). */
  canFavorite: boolean;
  /** Only these tool blocks are shown (a section's share of a component, a tool in Favorites). */
  tools?: ReadonlyArray<string>;
  /** Tool blocks whose eye is off inside a section whose eye is partly on; they show dimmed. */
  hiddenTools?: ReadonlyArray<string>;
  /** The tools are shown in Favorites, away from their section's heading. */
  isInFavorites?: boolean;
  /** A section's shown blocks register here, so all but the first get a divider above them. */
  registerTool?: (id: string, order: number) => () => void;
  /** The shown block that comes first in the Customize Panels order. */
  firstTool?: string;
}

export const AdjustmentPanelContext = createContext<AdjustmentPanelContextValue>({ canFavorite: false });

/** `data-favorite` marks what a right-click inside it can add to Favorites. */
export const FAVORITE_DATA_ATTRIBUTE = 'data-favorite';

interface FavoriteStarProps {
  favorite: string;
}

/** A star that adds the item to Favorites or removes it; hidden until its `group/favorite` is hovered. */
export function FavoriteStar({ favorite }: FavoriteStarProps) {
  const { t } = useTranslation();
  const { canFavorite } = useContext(AdjustmentPanelContext);
  const isFavorite = useSettingsStore((state) =>
    getFavoriteKeys(state.appSettings?.adjustmentLayout).includes(favorite),
  );
  if (!canFavorite) return null;

  return (
    <button
      aria-pressed={isFavorite}
      className={clsx(
        'p-0.5 rounded-sm shrink-0 transition-opacity duration-200 focus-visible:opacity-100',
        isFavorite
          ? 'text-accent'
          : 'text-text-secondary hover:text-text-primary opacity-0 group-hover/favorite:opacity-100',
      )}
      onClick={(e) => {
        e.stopPropagation();
        const { appSettings, handleSettingsChange } = useSettingsStore.getState();
        if (appSettings) handleSettingsChange(withFavoriteToggled(appSettings, favorite));
      }}
      data-tooltip={isFavorite ? t('editor.favorites.remove') : t('editor.favorites.add')}
    >
      <Star size={12} fill={isFavorite ? 'currentColor' : 'none'} />
    </button>
  );
}

interface AdjustmentToolProps {
  actions?: ReactNode;
  children: ReactNode;
  id: string;
  /** Overrides the heading's default label (e.g. AI Super Resolution (2x)). */
  title?: string;
  titleClassName?: string;
  /** No heading: the block is one labelled control (Black & White) and the star sits after it. */
  isUntitled?: boolean;
  /** The section has the tool's name (Color Grading), so the title shows only in Favorites. */
  isSectionNamesake?: boolean;
}

/**
 * One tool block of an adjustment section: its heading with the Favorites star, placed in the
 * Customize Panels order (the section's container must be a flex column). A one-slider tool
 * (`SINGLE_SLIDER_TOOLS`) is just its slider, which has the tool's name and star.
 */
export default function AdjustmentTool({
  actions,
  children,
  id,
  title,
  titleClassName = 'mb-2 compact:mb-1',
  isUntitled = false,
  isSectionNamesake = false,
}: AdjustmentToolProps) {
  const { t } = useTranslation();
  const { tools, hiddenTools, isInFavorites, registerTool, firstTool } = useContext(AdjustmentPanelContext);
  const tool = ADJUSTMENT_TOOLS_BY_ID[id];
  const order = useSettingsStore((state) =>
    getAdjustmentToolOrder(tool.section, state.appSettings?.adjustmentLayout?.toolOrder).indexOf(id),
  );
  const isShown = !tools || tools.includes(id);
  useLayoutEffect(() => (isShown ? registerTool?.(id, order) : undefined), [isShown, registerTool, id, order]);
  if (!isShown) return null;
  const favorite = favoriteKey('tool', id);
  const isSingleSlider = id in SINGLE_SLIDER_TOOLS;
  const showsTitle = !isUntitled && !isSingleSlider && (!isSectionNamesake || isInFavorites);
  const blockProps = {
    className: clsx(
      'p-2 compact:p-1.5 bg-bg-tertiary rounded-md transition-opacity duration-300',
      // In Compact a shown heading is a band across the top of the block (Plan item 106).
      showsTitle && 'compact:pt-0',
      hiddenTools?.includes(id) && 'opacity-30',
      firstTool !== undefined && firstTool !== id && 'divider-above',
    ),
    style: { order },
    [FAVORITE_DATA_ATTRIBUTE]: isSingleSlider ? undefined : favorite,
  };

  if (isSingleSlider) return <div {...blockProps}>{children}</div>;

  if (isUntitled) {
    return (
      <div {...blockProps}>
        <div className="group/favorite flex items-center gap-1">
          <div className="grow min-w-0">{children}</div>
          <FavoriteStar favorite={favorite} />
        </div>
      </div>
    );
  }

  return (
    <div {...blockProps}>
      <div
        className={clsx(
          'group/favorite flex justify-between items-center',
          showsTitle && 'compact:-mx-1.5 compact:px-1.5 compact:py-1 compact:min-h-7 compact:bg-subband',
          titleClassName,
        )}
      >
        <div className="flex items-center gap-1 min-w-0">
          {showsTitle && (
            <Text
              as="h3"
              variant={TextVariants.label}
              weight={TextWeights.semibold}
              color={TextColors.primary}
              className="uppercase tracking-wide truncate"
            >
              {title ?? t(tool.label as ParseKeys)}
            </Text>
          )}
          <FavoriteStar favorite={favorite} />
        </div>
        {actions}
      </div>
      {children}
    </div>
  );
}
