import { type PointerEvent as ReactPointerEvent, useEffect, useRef, useState } from 'react';
import { Reorder, useDragControls } from 'framer-motion';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import { ChevronRight, RotateCcw } from 'lucide-react';
import clsx from 'clsx';
import CollapsibleSection from '../ui/CollapsibleSection';
import Resizer from '../ui/Resizer';
import { LooksFrame, LooksFrameContext } from '../ui/LooksBrowser/LooksFrame';
import PresetsPanel from './right/PresetsPanel';
import ProfilesBrowser from './right/ProfilesBrowser';
import LutsBrowser from './right/LutsBrowser';
import { focusModeMenuOption } from './right/AdjustmentSectionsSubMenu';
import { DevelopSection, Orientation } from '../ui/AppProperties';
import { useContextMenu } from '../../context/ContextMenuContext';
import { useReorderableList } from '../../hooks/useReorderableList';
import { useUIStore } from '../../store/useUIStore';
import {
  DEVELOP_SECTIONS,
  isDevelopSectionOpen,
  rememberDevelopSectionOrder,
  setDevelopSectionOpen,
  useDevelopSectionOrder,
} from '../../utils/developLeftPanel';

interface DevelopLeftPanelProps {
  isResizing: boolean;
  createResizeHandler: (stateKey: string, startSize: number) => (e: ReactPointerEvent<HTMLDivElement>) => void;
  createResizeResetHandler: (stateKey: string) => () => void;
  onNavigateToCommunity(): void;
}

interface SectionItemProps {
  section: DevelopSection;
  /** The panel is shown (not collapsed to its strip, nor hidden by full screen). */
  isPanelShown: boolean;
  isDefaultOrder: boolean;
  onDragEnd(): void;
  onNavigateToCommunity(): void;
}

/** One section: a look browser under a header that opens it, holds its buttons and drags it to a new place. */
function SectionItem({ section, isPanelShown, isDefaultOrder, onDragEnd, onNavigateToCommunity }: SectionItemProps) {
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  const dragControls = useDragControls();
  const { isOpen, revealRequest } = useUIStore(
    useShallow((state) => ({
      isOpen: isDevelopSectionOpen(state.uiVisibility, section),
      revealRequest: state.developSectionReveals[section] ?? 0,
    })),
  );
  const ref = useRef<HTMLDivElement>(null);
  // A drag that ends over the header would also click it; that click must not open or close the section.
  const wasDraggedRef = useRef(false);

  // P, the Tools menu and Basic → Profile's name scroll the column to the section they open.
  const [revealAtMount] = useState(revealRequest);
  useEffect(() => {
    if (revealRequest !== revealAtMount) ref.current?.scrollIntoView({ block: 'start' });
  }, [revealAtMount, revealRequest]);

  const handleToggle = () => {
    if (wasDraggedRef.current) {
      wasDraggedRef.current = false;
      return;
    }
    setDevelopSectionOpen(section, !isOpen);
  };

  const handleHeaderPointerDown = (event: React.PointerEvent) => {
    wasDraggedRef.current = false;
    dragControls.start(event);
  };

  // A menu of the browser inside (a preset, a group, the presets' background) has handled it already.
  const handleContextMenu = (event: React.MouseEvent) => {
    if (event.defaultPrevented) return;
    event.preventDefault();
    event.stopPropagation();
    showContextMenu(event.clientX, event.clientY, [
      focusModeMenuOption(t('settings.general.focusMode')),
      {
        icon: RotateCcw,
        label: t('editor.leftPanel.resetOrder'),
        disabled: isDefaultOrder,
        onClick: () => rememberDevelopSectionOrder(DEVELOP_SECTIONS),
      },
    ]);
  };

  const frame: LooksFrame = {
    isOpen: isOpen && isPanelShown,
    scrolls: false,
    revealRequest,
    render: (actions, content) => (
      <CollapsibleSection
        canToggleVisibility={false}
        headerActions={isOpen ? actions : undefined}
        isContentVisible
        isFlush
        isOpen={isOpen}
        onContextMenu={handleContextMenu}
        onHeaderPointerDown={handleHeaderPointerDown}
        onToggle={handleToggle}
        title={t(`editor.looks.kinds.${section}`)}
      >
        {content}
      </CollapsibleSection>
    ),
  };

  return (
    <Reorder.Item
      as="div"
      dragControls={dragControls}
      dragListener={false}
      layout="position"
      onDragEnd={onDragEnd}
      onDragStart={() => {
        wasDraggedRef.current = true;
      }}
      ref={ref}
      transition={{ duration: 0 }}
      value={section}
    >
      <LooksFrameContext.Provider value={frame}>
        {section === 'presets' && <PresetsPanel onNavigateToCommunity={onNavigateToCommunity} />}
        {section === 'profiles' && <ProfilesBrowser />}
        {section === 'luts' && <LutsBrowser />}
      </LooksFrameContext.Provider>
    </Reorder.Item>
  );
}

/**
 * Develop's left panel (Plan item 49): Presets, Profiles and LUTs as sections of one scrolling column,
 * in the user's order, with its own width; F7 collapses it to a strip, full screen hides it. Collapsed,
 * the sections stay mounted (search text, previews) but render nothing new.
 */
export default function DevelopLeftPanel({
  isResizing,
  createResizeHandler,
  createResizeResetHandler,
  onNavigateToCommunity,
}: DevelopLeftPanelProps) {
  const { t } = useTranslation();
  const { isFullScreen, isInstantTransition, isVisible, width, setUI } = useUIStore(
    useShallow((state) => ({
      isFullScreen: state.isFullScreen,
      isInstantTransition: state.isInstantTransition,
      isVisible: state.uiVisibility.developLeftPanel ?? true,
      width: state.developLeftPanelWidth,
      setUI: state.setUI,
    })),
  );
  const savedOrder = useDevelopSectionOrder();
  const sections = useReorderableList(savedOrder, (order) => rememberDevelopSectionOrder(order as DevelopSection[]));
  const isDefaultOrder = savedOrder.join() === DEVELOP_SECTIONS.join();

  return (
    <div
      className={clsx(
        'flex h-full overflow-hidden shrink-0',
        !isResizing && !isInstantTransition && 'transition-all duration-300 ease-in-out',
      )}
      style={{ maxWidth: isFullScreen ? '0px' : '1000px', opacity: isFullScreen ? 0 : 1 }}
    >
      <div
        className={clsx(
          'compact-sidebar relative bg-bg-secondary rounded-lg shrink-0 h-full',
          !isResizing && 'transition-[width] duration-300 ease-in-out',
        )}
        style={{ width: isVisible ? `${width}px` : '32px' }}
      >
        {!isVisible && (
          <button
            className="absolute top-1/2 -translate-y-1/2 right-1 w-6 h-10 hover:bg-card-active rounded-md flex items-center justify-center z-30"
            onClick={() => setUI((state) => ({ uiVisibility: { ...state.uiVisibility, developLeftPanel: true } }))}
            data-tooltip={t('editor.leftPanel.expand')}
          >
            <ChevronRight size={16} />
          </button>
        )}
        <div className={clsx('h-full overflow-y-auto p-2', !isVisible && 'hidden')} inert={!isVisible}>
          <Reorder.Group
            as="div"
            axis="y"
            className="flex flex-col gap-2"
            onReorder={sections.handleReorder}
            values={sections.order}
          >
            {(sections.order as DevelopSection[]).map((section) => (
              <SectionItem
                isDefaultOrder={isDefaultOrder}
                isPanelShown={isVisible && !isFullScreen}
                key={section}
                onDragEnd={sections.handleDragEnd}
                onNavigateToCommunity={onNavigateToCommunity}
                section={section}
              />
            ))}
          </Reorder.Group>
        </div>
      </div>
      <Resizer
        direction={Orientation.Vertical}
        onMouseDown={createResizeHandler('developLeft', width)}
        onDoubleClick={createResizeResetHandler('developLeft')}
      />
    </div>
  );
}
