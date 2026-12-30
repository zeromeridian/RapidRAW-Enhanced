import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import { Activity } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import { useProcessStore } from '../../store/useProcessStore';
import { useUIStore } from '../../store/useUIStore';
import { TextColors, TextVariants } from '../../types/typography';
import { type BackgroundTask, cancelBackgroundTask, restartBackgroundTask } from '../../utils/backgroundActivity';
import { LOADING_TOAST_DELAY_MS } from '../../utils/progressToast';
import { Invokes } from '../ui/AppProperties';
import Text from '../ui/Text';
import { TOOLBAR_ICON_SIZE, toolbarButtonClass, ToolbarIndicatorDot } from '../ui/Toolbar';

/** Gap between the button and the list. */
const LIST_GAP = 8;

interface ActivityRowProps {
  label: string;
  status: BackgroundTask['status'];
  current: number;
  total: number;
  onCancel?(): void;
  onRestart?(): void;
}

function ActivityRow({ label, status, current, total, onCancel, onRestart }: ActivityRowProps) {
  const { t } = useTranslation();
  const count = total > 0 ? t('library.activity.count', { current, total }) : null;
  const state = status === 'running' ? (count ?? t('library.activity.starting')) : t(`library.activity.${status}`);
  const isCancelled = status === 'cancelled';
  const action = isCancelled ? onRestart : onCancel;

  return (
    <li className="flex items-center gap-3">
      <div className="flex-1 min-w-0">
        <Text variant={TextVariants.label} color={TextColors.primary} className="truncate">
          {label}
        </Text>
        <Text variant={TextVariants.small} className="tabular-nums">
          {status !== 'running' && count ? `${state} · ${count}` : state}
        </Text>
        {total > 0 && (
          <div className="mt-1 h-1 rounded-full bg-bg-primary overflow-hidden">
            <div
              className={isCancelled ? 'h-full bg-text-secondary' : 'h-full bg-accent'}
              style={{ width: `${(current / total) * 100}%` }}
            />
          </div>
        )}
      </div>
      {action && (
        <button
          className="shrink-0 rounded-md border border-border-color px-2.5 py-1 text-xs text-text-primary transition-colors hover:bg-card-active"
          onClick={(event) => {
            // Lets go of the focus, so shortcut keys reach the app.
            event.currentTarget.blur();
            action();
          }}
          type="button"
        >
          {isCancelled ? t('library.activity.restart') : t('library.activity.cancel')}
        </button>
      )}
    </li>
  );
}

/**
 * The top bar's Background Activity (Plan item 177): an icon while a background task runs or was cancelled, which
 * opens the list of all of them with Cancel and Restart. The activity toast opens the same list.
 */
export function BackgroundActivityButton() {
  const { t } = useTranslation();
  const { tasks, aiResults } = useProcessStore(
    useShallow((state) => ({ tasks: state.backgroundTasks, aiResults: state.backgroundAiProgress })),
  );
  const isOpen = useUIStore((state) => state.isBackgroundActivityOpen);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ top: number; right: number } | null>(null);

  // Tasks that end within a moment, as a folder with nothing to do, do not flash the icon.
  const hasTasks = tasks.length > 0 || aiResults !== null;
  const [isLasting, setIsLasting] = useState(false);
  useEffect(() => {
    if (!hasTasks) return;
    const timer = window.setTimeout(() => setIsLasting(true), LOADING_TOAST_DELAY_MS);
    return () => {
      window.clearTimeout(timer);
      setIsLasting(false);
    };
  }, [hasTasks]);

  useLayoutEffect(() => {
    if (!isOpen) return;
    const update = () => {
      const bounds = buttonRef.current?.getBoundingClientRect();
      if (bounds) setPosition({ top: bounds.bottom + LIST_GAP, right: window.innerWidth - bounds.right });
    };
    update();
    window.addEventListener('resize', update);
    return () => window.removeEventListener('resize', update);
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen) return;
    const close = () => useUIStore.getState().setUI({ isBackgroundActivityOpen: false });
    const handleMouseDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (!buttonRef.current?.contains(target) && !listRef.current?.contains(target)) close();
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.stopPropagation();
      close();
    };
    document.addEventListener('mousedown', handleMouseDown);
    window.addEventListener('keydown', handleKeyDown, true);
    return () => {
      document.removeEventListener('mousedown', handleMouseDown);
      window.removeEventListener('keydown', handleKeyDown, true);
    };
  }, [isOpen]);

  if (!isLasting && !isOpen) return null;

  const isAnyActive = aiResults !== null || tasks.some((task) => task.status !== 'cancelled');
  return (
    <>
      <button
        ref={buttonRef}
        aria-expanded={isOpen}
        aria-haspopup="dialog"
        aria-label={t('library.activity.title')}
        className={`relative ${toolbarButtonClass(isOpen)}`}
        data-tooltip={t('library.activity.title')}
        onClick={(event) => {
          event.currentTarget.blur();
          useUIStore.getState().setUI({ isBackgroundActivityOpen: !isOpen });
        }}
        type="button"
      >
        <Activity size={TOOLBAR_ICON_SIZE} />
        {isAnyActive && <ToolbarIndicatorDot isTight />}
      </button>
      {isOpen &&
        position &&
        createPortal(
          <div
            ref={listRef}
            aria-label={t('library.activity.title')}
            className="fixed z-[60] w-80 max-w-[calc(100vw-1rem)] bg-surface/95 backdrop-blur-md rounded-lg shadow-xl p-4"
            role="dialog"
            style={position}
          >
            <Text variant={TextVariants.heading} className="mb-3">
              {t('library.activity.title')}
            </Text>
            {hasTasks ? (
              <ul className="flex flex-col gap-3">
                {tasks.map(({ kind, status, current, total, canCancel }) => (
                  <ActivityRow
                    key={kind}
                    label={t(`library.activity.tasks.${kind}`)}
                    status={status}
                    current={current}
                    total={total}
                    onCancel={canCancel ? () => void cancelBackgroundTask(kind) : undefined}
                    onRestart={() => void restartBackgroundTask(kind)}
                  />
                ))}
                {aiResults && (
                  <ActivityRow
                    label={t('library.activity.tasks.aiResults')}
                    status="running"
                    current={aiResults.done}
                    total={aiResults.total}
                    onCancel={() => void invoke(Invokes.CancelBackgroundAi)}
                  />
                )}
              </ul>
            ) : (
              <Text variant={TextVariants.small}>{t('library.activity.empty')}</Text>
            )}
          </div>,
          document.body,
        )}
    </>
  );
}
