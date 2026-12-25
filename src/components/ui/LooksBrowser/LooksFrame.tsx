import { ReactNode, createContext, useContext } from 'react';
import LooksHeader from '../../panel/right/LooksHeader';

/**
 * Where a Looks browser (presets, profiles, LUTs) is shown: the Looks tab of the compact layout, or a
 * section of Develop's left panel (Plan item 49). The browsers are the same in both.
 */
export interface LooksFrame {
  /** Whether the browser can be seen; a closed section renders no previews. */
  isOpen: boolean;
  /** Whether the list scrolls on its own (the tab) or with the column around it (the left panel). */
  scrolls: boolean;
  /**
   * The selected item scrolls into view when this changes; `null` scrolls to it once as the browser
   * appears (the tab opening on the current profile).
   */
  revealRequest: number | null;
  /** Draws the browser's header buttons (import, ＋) and its content. */
  render(actions: ReactNode, content: ReactNode): ReactNode;
}

const TAB_FRAME: LooksFrame = {
  isOpen: true,
  scrolls: true,
  revealRequest: null,
  render: (actions, content) => (
    <>
      <LooksHeader actions={actions} />
      {content}
    </>
  ),
};

export const LooksFrameContext = createContext<LooksFrame>(TAB_FRAME);

export const useLooksFrame = () => useContext(LooksFrameContext);
