import clsx from 'clsx';
import { FileInput, Info, LayoutGrid, SlidersHorizontal, Tag } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import { useEditorStore } from '../../store/useEditorStore';
import { useLibraryStore } from '../../store/useLibraryStore';
import {
  canToggleLibraryPanel,
  DEVELOP_PANEL_BY_LIBRARY_PANEL,
  getLibraryPanel,
  LibraryPanel,
  useUIStore,
} from '../../store/useUIStore';
import { getAlbumToExport } from '../../utils/albums';
import { runShortcutAction } from '../../hooks/useKeyboardShortcuts';
import { TOOLBAR_ICON_SIZE } from '../ui/Toolbar';

type SidePanelToggle = LibraryPanel | 'library' | 'develop';

/** The module switch (Library, Develop) or the side panel switches (Info, Tagging, Export). */
type SidePanelToggleGroup = 'modules' | 'panels';

const SIDE_PANEL_TOGGLES = [
  { id: 'library', group: 'modules', Icon: LayoutGrid, labelKey: 'menuBar.items.libraryModule' },
  { id: 'develop', group: 'modules', Icon: SlidersHorizontal, labelKey: 'editor.switcher.tooltips.develop' },
  { id: 'metadata', group: 'panels', Icon: Info, labelKey: 'editor.switcher.tooltips.info' },
  { id: 'tagging', group: 'panels', Icon: Tag, labelKey: 'editor.switcher.tooltips.tagging' },
  { id: 'export', group: 'panels', Icon: FileInput, labelKey: 'editor.switcher.tooltips.export' },
] as const satisfies readonly {
  id: SidePanelToggle;
  group: SidePanelToggleGroup;
  Icon: typeof Info;
  labelKey: string;
}[];

/**
 * The top bar's labelled switches for the right sidebar, in Library and Develop; the shown panel's switch is
 * highlighted. In Develop, Info, Tagging, and Export show that panel for the photo being edited and Develop
 * returns to the last editing tool; in the Library, Develop opens the active photo like a double-click.
 * Library and Develop together are the module switch (Plan item 106), shown on its own at the left of the
 * top bar when `group` is `modules`: Library is highlighted in the Library while no side panel is shown, and
 * does what Window → Library does (`show_library_grid`), closing an open side panel when already in the
 * Library. Without a `group`, every switch shows in one row.
 */
export function SidePanelToggles({
  group,
  isItemVisible,
}: {
  group?: SidePanelToggleGroup;
  isItemVisible(id: string): boolean;
}) {
  const { t } = useTranslation();
  const isEditing = useEditorStore((state) => Boolean(state.selectedImage));
  const { libraryActivePath, hasPhotosToExport } = useLibraryStore(
    useShallow((state) => ({
      libraryActivePath: state.libraryActivePath,
      hasPhotosToExport: state.multiSelectedPaths.length > 0 || getAlbumToExport(state) !== null,
    })),
  );
  const { libraryPanel, activeRightPanel, lastEditingPanel, arePanelsHidden } = useUIStore(
    useShallow((state) => ({
      libraryPanel: getLibraryPanel(state, true),
      activeRightPanel: state.activeRightPanel,
      lastEditingPanel: state.lastEditingPanel,
      arePanelsHidden: state.isFullScreen,
    })),
  );

  const developPanelToggle = (Object.keys(DEVELOP_PANEL_BY_LIBRARY_PANEL) as LibraryPanel[]).find(
    (panel) => DEVELOP_PANEL_BY_LIBRARY_PANEL[panel] === activeRightPanel,
  );
  const shownToggle: SidePanelToggle | null = isEditing
    ? activeRightPanel && (developPanelToggle ?? 'develop')
    : (libraryPanel ?? 'library');

  const select = (toggle: SidePanelToggle) => {
    const ui = useUIStore.getState();
    // While Develop's panels are hidden, a switch brings them back instead of closing the one it shows.
    if (arePanelsHidden) {
      ui.setUI({ isFullScreen: false });
      if (toggle === shownToggle) return;
    }
    if (toggle === 'library') {
      if (!isEditing && libraryPanel) ui.toggleLibraryPanel(libraryPanel, getAlbumToExport());
      runShortcutAction('show_library_grid');
    } else if (toggle === 'develop') {
      if (isEditing) ui.setRightPanel(lastEditingPanel);
      else if (libraryActivePath) ui.imageSelectHandler?.(libraryActivePath);
    } else if (isEditing) {
      ui.setRightPanel(DEVELOP_PANEL_BY_LIBRARY_PANEL[toggle]);
    } else {
      ui.toggleLibraryPanel(toggle, getAlbumToExport());
    }
  };

  const isDisabled = (toggle: SidePanelToggle) => {
    if (isEditing || toggle === shownToggle || toggle === 'library') return false;
    // In the Library, Develop needs a photo to open; the panels follow `canToggleLibraryPanel`.
    if (toggle === 'develop') return !libraryActivePath;
    return !canToggleLibraryPanel(useUIStore.getState(), toggle, hasPhotosToExport);
  };

  const toggles = SIDE_PANEL_TOGGLES.filter((toggle) => (!group || toggle.group === group) && isItemVisible(toggle.id));
  if (toggles.length === 0) return null;

  return (
    <div className="flex items-center gap-1 bg-bg-primary p-1 rounded-lg">
      {toggles.map(({ id, Icon, labelKey }) => {
        const isShown = shownToggle === id;
        return (
          <button
            key={id}
            type="button"
            aria-pressed={isShown}
            disabled={isDisabled(id)}
            onClick={() => select(id)}
            // `bench/replay.js` leaves Develop through this switch.
            data-bench-id={id === 'library' ? 'back-to-library' : undefined}
            className={clsx(
              'h-7 px-2.5 flex items-center gap-1.5 rounded-md text-xs font-semibold whitespace-nowrap transition-colors',
              'disabled:opacity-40 disabled:cursor-not-allowed',
              isShown
                ? 'bg-surface text-text-primary'
                : 'text-text-secondary hover:bg-surface hover:text-text-primary disabled:hover:bg-transparent',
            )}
          >
            <Icon size={TOOLBAR_ICON_SIZE} className="shrink-0" />
            {t(labelKey)}
          </button>
        );
      })}
    </div>
  );
}
