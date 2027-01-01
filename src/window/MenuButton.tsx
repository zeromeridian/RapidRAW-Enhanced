import { useRef } from 'react';
import { Menu } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { TOOLBAR_ICON_SIZE, toolbarButtonClass } from '../components/ui/Toolbar';
import { useContextMenu } from '../context/ContextMenuContext';
import type { BuildMenuOptions } from '../hooks/useMenuBar';

/** Gap between the button and its open list. */
const MENU_OFFSET = 4;

/**
 * The Windows and Linux menus (Plan item 69) behind one title bar button, so they leave the row to the
 * toolbar: it lists the menus in the app's own menu (`ContextMenuContext`), each with its entries as a
 * submenu.
 */
export function MenuButton({ buildMenuOptions }: { buildMenuOptions: BuildMenuOptions }) {
  const { t } = useTranslation();
  const { showContextMenu, hideContextMenu, menuState, menuId } = useContextMenu();
  // The menu id `showContextMenu` gives the list this button opens.
  const openMenuIdRef = useRef<number | null>(null);
  const wasOpenOnPressRef = useRef(false);
  const isOpen = menuState.isVisible && openMenuIdRef.current === menuId;

  return (
    <button
      type="button"
      aria-expanded={isOpen}
      aria-haspopup="menu"
      aria-label={t('menuBar.openMenu')}
      className={toolbarButtonClass(isOpen)}
      data-tooltip={t('menuBar.openMenu')}
      // A press on the button closes its open list (the menu closes on any press outside it), so the
      // click that follows must not open it again.
      onMouseDown={() => {
        wasOpenOnPressRef.current = isOpen;
      }}
      onClick={(event) => {
        event.currentTarget.blur();
        const wasOpen = wasOpenOnPressRef.current;
        wasOpenOnPressRef.current = false;
        if (wasOpen) {
          hideContextMenu();
          return;
        }
        const bounds = event.currentTarget.getBoundingClientRect();
        openMenuIdRef.current = menuId + 1;
        showContextMenu(bounds.left, bounds.bottom + MENU_OFFSET, buildMenuOptions());
      }}
    >
      <Menu size={TOOLBAR_ICON_SIZE} />
    </button>
  );
}
