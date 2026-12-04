import { CompareMode } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { currentUiState, rememberUiState } from './uiState';

/**
 * Develop's Compare (Plan item 19a): the Before photo beside the edit or split from it by a
 * movable line. The layout last chosen and the line's place are remembered in `uiState`.
 */
const DEFAULT_COMPARE_MODE: CompareMode = 'sideBySide';
const DEFAULT_SPLIT_PERCENT = 50;

/** Shows Compare in `mode`, or turns it off when `mode` already shows. */
export const toggleCompareMode = (mode: CompareMode) => {
  const { compareView, setEditor } = useEditorStore.getState();
  if (compareView === mode) {
    setEditor({ compareView: 'off' });
    return;
  }
  rememberUiState({ compareMode: mode });
  setEditor({
    compareView: mode,
    showOriginal: false,
    splitPosition: (currentUiState('compareSplit') ?? DEFAULT_SPLIT_PERCENT) / 100,
  });
};

/** Shows Compare in `mode`; nothing happens when `mode` already shows. */
export const showCompareMode = (mode: CompareMode) => {
  if (useEditorStore.getState().compareView !== mode) toggleCompareMode(mode);
};

/** Show Original (B): the Before photo in place of the edit, which closes Compare. */
export const toggleShowOriginal = () => {
  const { showOriginal, setEditor } = useEditorStore.getState();
  setEditor(showOriginal ? { showOriginal: false } : { showOriginal: true, compareView: 'off' });
};

/** Turns Compare on in the layout last chosen, or off. */
export const toggleCompare = () => {
  const { compareView, setEditor } = useEditorStore.getState();
  if (compareView === 'off') toggleCompareMode(currentUiState('compareMode') ?? DEFAULT_COMPARE_MODE);
  else setEditor({ compareView: 'off' });
};

/**
 * Y: Compare in the layout last chosen when it is off; from a split, Side by Side (so a key always
 * leads back to it, Shift+Y and Alt+Y toggling only their own split); from Side by Side, off.
 */
export const cycleCompareKey = () => {
  const { compareView } = useEditorStore.getState();
  if (compareView === 'vertical' || compareView === 'horizontal') showCompareMode('sideBySide');
  else toggleCompare();
};

/** Moves the split line to `position` (0–1 across the photo) and remembers it. */
export const moveCompareSplit = (position: number) => {
  useEditorStore.getState().setEditor({ splitPosition: position });
  rememberUiState({ compareSplit: position * 100 });
};
