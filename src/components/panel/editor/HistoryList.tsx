import { useEffect, useRef } from 'react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import Text from '../../ui/Text';
import { TextColors, TextVariants, TextWeights } from '../../../types/typography';
import { useEditorStore } from '../../../store/useEditorStore';
import { historyLabelText } from '../../../utils/editHistory';

/** A row of the History tab's lists (history steps, snapshots). */
export const HISTORY_ROW_CLASS = 'text-left px-3 py-2 transition-colors mx-1 my-0.5 rounded-md';

/** Whether the open photo has history to list: more than one step, or a named first one (a copy's "Created from …"). */
export const hasHistoryToList = (labels: string[]) => labels.length > 1 || Boolean(labels[0]);

interface HistoryListProps {
  /**
   * The list scrolls to the shown step whenever it changes (the dropdown and the History tab). In
   * Develop's left panel it does not, so an edit never moves the column away from the looks.
   */
  followsCurrentStep?: boolean;
}

/**
 * The open photo's history steps, newest first as in Lightroom Classic (owner decision 11 of Plan
 * item 49), the shown one highlighted and the redo steps dimmed; a click goes to that step. The
 * History tab or section and the Undo/Redo dropdown show it.
 */
const HistoryList = ({ followsCurrentStep = true }: HistoryListProps) => {
  const { t } = useTranslation();
  const labels = useEditorStore((s) => s.historyLabels);
  const historyIndex = useEditorStore((s) => s.historyIndex);
  const goToHistoryIndex = useEditorStore((s) => s.goToHistoryIndex);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!followsCurrentStep) return;
    // Waits a moment, so the dropdown's opening animation has placed the list.
    const timer = setTimeout(() => {
      listRef.current?.querySelector('[data-active="true"]')?.scrollIntoView({ block: 'nearest', behavior: 'auto' });
    }, 10);
    return () => clearTimeout(timer);
  }, [followsCurrentStep, historyIndex]);

  // Keys go to the editor's shortcuts, not to the clicked step.
  const handleKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    if (e.key === 'Tab') return;
    e.currentTarget.blur();
  };

  return (
    <div ref={listRef} className="flex flex-col">
      {labels.map((_, row) => {
        const i = labels.length - 1 - row;
        const recordedLabel = labels[i];
        const label = historyLabelText(recordedLabel, t);
        const isCurrent = i === historyIndex;
        const isFuture = i > historyIndex;

        const textColor = isCurrent ? TextColors.button : isFuture ? TextColors.secondary : TextColors.primary;
        const textWeight = isCurrent ? TextWeights.medium : TextWeights.normal;

        return (
          <button
            key={i}
            data-active={isCurrent}
            onClick={() => goToHistoryIndex(i)}
            onKeyDown={handleKeyDown}
            data-tooltip={recordedLabel ? label : undefined}
            className={clsx(
              HISTORY_ROW_CLASS,
              isCurrent
                ? 'bg-accent'
                : isFuture
                  ? 'opacity-50 hover:bg-bg-primary hover:opacity-100'
                  : 'hover:bg-bg-primary',
            )}
          >
            <div className="flex justify-between items-center gap-2">
              <Text as="span" color={textColor} weight={textWeight} className="flex-1 line-clamp-2 wrap-break-word">
                {label}
              </Text>
              <Text
                as="span"
                variant={TextVariants.small}
                color={textColor}
                weight={textWeight}
                className="opacity-50 shrink-0"
              >
                {i === 0 ? '' : i}
              </Text>
            </div>
          </button>
        );
      })}
    </div>
  );
};

export default HistoryList;
