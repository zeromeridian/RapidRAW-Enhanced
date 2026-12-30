import { ReactNode, useRef, useEffect } from 'react';
import { ChevronDown, Eye, EyeOff } from 'lucide-react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import Text from './Text';
import { TextVariants } from '../../types/typography';

interface CollapsibleSectionProps {
  canToggleVisibility?: boolean;
  children: any;
  isContentVisible: boolean;
  /** Only some of the content is switched off (its own blocks show that); the eye turns it all on. */
  isPartlyVisible?: boolean;
  isOpen: boolean;
  onContextMenu?: any;
  onToggle: any;
  onToggleVisibility?: any;
  title: string;
  /** Shown after the title (e.g. a Favorites star, which shows when the header is hovered). */
  titleAddon?: ReactNode;
  /** Shown before the title (the mask icon of a mask's sections). */
  titleIcon?: ReactNode;
  /** A faint accent tint on the header: the section edits a mask, not the whole photo. */
  isTinted?: boolean;
  /** Buttons at the header's right, before the chevron; their clicks do not open or close the section. */
  headerActions?: ReactNode;
  /** A press on the header (not on its buttons), e.g. to start dragging the section into a new place. */
  onHeaderPointerDown?(event: React.PointerEvent): void;
  /** The content sets its own padding (a Looks browser in Develop's left panel). */
  isFlush?: boolean;
}

export default function CollapsibleSection({
  canToggleVisibility = true,
  children,
  isContentVisible,
  isPartlyVisible = false,
  isOpen,
  onContextMenu,
  onToggle,
  onToggleVisibility = () => {},
  title,
  titleAddon,
  titleIcon,
  isTinted = false,
  headerActions,
  onHeaderPointerDown,
  isFlush = false,
}: CollapsibleSectionProps) {
  const { t } = useTranslation();
  const contentRef = useRef<HTMLDivElement | null>(null);
  const wrapperRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const wrapper = wrapperRef.current;
    const content = contentRef.current;
    if (!wrapper || !content) {
      return;
    }

    const updateMaxHeight = () => {
      if (isOpen) {
        const contentHeight = content.scrollHeight;
        wrapper.style.maxHeight = `${contentHeight}px`;
      } else {
        wrapper.style.maxHeight = '0px';
      }
    };

    updateMaxHeight();

    const resizeObserver = new ResizeObserver(updateMaxHeight);
    resizeObserver.observe(content);

    return () => resizeObserver.disconnect();
  }, [isOpen]);

  const handleVisibilityClick = (e: any) => {
    e.stopPropagation();
    onToggleVisibility();
  };

  return (
    // The title sits on the panel's own ground and the content on a lighter box, where the theme sets the
    // two apart (Dark and Graphite, as in Lightroom Classic).
    <div className="bg-section-title section-box overflow-hidden shrink-0" onContextMenu={onContextMenu}>
      <div
        className={clsx(
          'group/favorite w-full px-4 py-3 compact:px-3 compact:py-1 flex min-h-10 compact:min-h-7 items-center justify-between text-left hover:bg-card-active transition-colors duration-200',
          isTinted && 'bg-accent/10',
        )}
        onClick={onToggle}
        onPointerDown={
          onHeaderPointerDown &&
          ((event) => {
            if (!(event.target as Element).closest('button')) onHeaderPointerDown(event);
          })
        }
      >
        <div className="flex items-center gap-2 min-w-0">
          {canToggleVisibility && (
            // Always shown at the left edge, as in Lightroom Classic: dimmed while on, lit when off (Plan item 106).
            <button
              className={clsx(
                '-ml-1 w-6 h-6 compact:w-5 compact:h-5 flex shrink-0 items-center justify-center rounded-full hover:bg-bg-primary transition-opacity duration-300',
                isPartlyVisible
                  ? 'text-accent'
                  : isContentVisible
                    ? 'text-text-secondary opacity-50 hover:opacity-100'
                    : 'text-text-primary',
              )}
              onClick={handleVisibilityClick}
              data-tooltip={
                isPartlyVisible
                  ? t('ui.collapsibleSection.enablePartlyHiddenSection')
                  : isContentVisible
                    ? t('ui.collapsibleSection.disableSection')
                    : t('ui.collapsibleSection.enableSection')
              }
            >
              {isContentVisible ? (
                <Eye size={16} className="compact:size-3.5" />
              ) : (
                <EyeOff size={16} className="compact:size-3.5" />
              )}
            </button>
          )}
          {titleIcon}
          <Text as="h2" variant={TextVariants.heading} className="text-shadow-shiny">
            {title}
          </Text>
          {titleAddon}
        </div>
        <div className="flex items-center gap-1 shrink-0">
          {headerActions && (
            <div className="-my-2 flex items-center" onClick={(event) => event.stopPropagation()}>
              {headerActions}
            </div>
          )}
          <ChevronDown
            className={clsx('text-accent transition-transform duration-300 compact:size-4', { 'rotate-180': isOpen })}
            size={20}
          />
        </div>
      </div>
      <div ref={wrapperRef} className="bg-surface overflow-hidden transition-all duration-300 ease-in-out">
        <div
          className={clsx(
            'transition-opacity duration-300',
            !isFlush && 'px-4 pt-2 pb-4 compact:px-3 compact:pt-1.5 compact:pb-2.5',
            !isContentVisible && 'opacity-30 pointer-events-none',
          )}
          ref={contentRef}
        >
          {children}
        </div>
      </div>
    </div>
  );
}
