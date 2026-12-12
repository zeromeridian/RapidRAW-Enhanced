import { useState } from 'react';
import { Copy, ListX, Pencil, Plus, RefreshCw, Trash2 } from 'lucide-react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import PanelHeader from '../../ui/PanelHeader';
import Input from '../../ui/Input';
import Text from '../../ui/Text';
import { TextColors, TextVariants, TextWeights } from '../../../types/typography';
import HistoryList, { HISTORY_ROW_CLASS } from '../editor/HistoryList';
import { type SnapshotSummary, canClearHistory, useEditorStore } from '../../../store/useEditorStore';
import { changeSnapshots, clearHistory, useEditorActions } from '../../../hooks/useEditorActions';
import { useContextMenu } from '../../../context/ContextMenuContext';
import { OPTION_SEPARATOR } from '../../ui/AppProperties';

interface HistoryPanelProps {
  /** Create Virtual Copy from the snapshot (`usePhotoCommands`). */
  onCreateSnapshotCopy(snapshot: SnapshotSummary): void;
}

const SectionTitle = ({ children }: { children: string }) => (
  <Text variant={TextVariants.small} color={TextColors.secondary} weight={TextWeights.medium} className="uppercase">
    {children}
  </Text>
);

/**
 * Develop's History tab, as Lightroom Classic's Snapshots and History panels: the open photo's
 * snapshots (+ saves one; click to show it; right-click to rename, update, copy or delete), then its
 * history steps, and Clear History.
 */
const HistoryPanel = ({ onCreateSnapshotCopy }: HistoryPanelProps) => {
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  const { applySnapshot } = useEditorActions();
  const canClear = useEditorStore(canClearHistory);
  const snapshots = useEditorStore((s) => s.snapshots);
  const hasPhoto = useEditorStore((s) => Boolean(s.selectedImage));
  const [renaming, setRenaming] = useState<{ id: string; name: string } | null>(null);

  // Named after the moment it is taken, as in Lightroom Classic, and ready to be renamed.
  const createSnapshot = async () => {
    const created = (await changeSnapshots({ kind: 'create', name: new Date().toLocaleString() }))?.at(-1);
    if (created) setRenaming({ id: created.id, name: created.label });
  };

  const finishRename = () => {
    if (!renaming) return;
    const name = renaming.name.trim();
    const current = snapshots.find((snapshot) => snapshot.id === renaming.id);
    setRenaming(null);
    if (name && current && name !== current.label) void changeSnapshots({ kind: 'rename', id: renaming.id, name });
  };

  // Keys typed into the name stay out of the editor's shortcuts.
  const handleRenameKeyDown = (event: React.KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Enter') {
      event.preventDefault();
      finishRename();
    } else if (event.key === 'Escape') {
      setRenaming(null);
    }
    event.stopPropagation();
  };

  const showSnapshotMenu = (event: React.MouseEvent, snapshot: SnapshotSummary) => {
    event.preventDefault();
    showContextMenu(event.clientX, event.clientY, [
      {
        label: t('editor.snapshots.rename'),
        icon: Pencil,
        onClick: () => setRenaming({ id: snapshot.id, name: snapshot.label }),
      },
      {
        label: t('editor.snapshots.update'),
        icon: RefreshCw,
        onClick: () => void changeSnapshots({ kind: 'update', id: snapshot.id }),
      },
      {
        label: t('menuBar.items.createVirtualCopy'),
        icon: Copy,
        onClick: () => onCreateSnapshotCopy(snapshot),
      },
      { type: OPTION_SEPARATOR },
      {
        label: t('editor.snapshots.delete'),
        icon: Trash2,
        isDestructive: true,
        onClick: () => void changeSnapshots({ kind: 'delete', id: snapshot.id }),
      },
    ]);
  };

  return (
    <div className="flex flex-col h-full">
      <PanelHeader
        title={t('editor.history.title')}
        actions={
          <button
            className="p-2 rounded-full hover:bg-surface transition-colors disabled:opacity-40 disabled:hover:bg-transparent"
            data-tooltip={t('editor.history.clear')}
            disabled={!canClear}
            onClick={clearHistory}
          >
            <ListX size={18} />
          </button>
        }
      />
      <div className="grow overflow-y-auto p-4 compact:p-3 flex flex-col gap-4 compact:gap-3">
        <section className="flex flex-col gap-1">
          <div className="flex items-center justify-between pl-1">
            <SectionTitle>{t('editor.snapshots.title')}</SectionTitle>
            <button
              className="p-1.5 rounded-full hover:bg-surface transition-colors disabled:opacity-40 disabled:hover:bg-transparent"
              data-tooltip={t('editor.snapshots.create')}
              disabled={!hasPhoto}
              onClick={() => void createSnapshot()}
            >
              <Plus size={16} />
            </button>
          </div>
          {snapshots.length === 0 && (
            <Text variant={TextVariants.small} color={TextColors.secondary} className="px-1">
              {t('editor.snapshots.empty')}
            </Text>
          )}
          {snapshots.map((snapshot) =>
            renaming?.id === snapshot.id ? (
              <Input
                autoFocus
                bgClassName="bg-bg-primary"
                className="h-9 compact:h-7"
                key={snapshot.id}
                onBlur={finishRename}
                onChange={(event) => setRenaming({ ...renaming, name: event.target.value })}
                onKeyDown={handleRenameKeyDown}
                value={renaming.name}
              />
            ) : (
              <button
                className={clsx(HISTORY_ROW_CLASS, 'hover:bg-bg-primary')}
                data-tooltip={snapshot.label}
                key={snapshot.id}
                onClick={() => void applySnapshot(snapshot)}
                onContextMenu={(event) => showSnapshotMenu(event, snapshot)}
              >
                <Text as="span" color={TextColors.primary} className="line-clamp-2 wrap-break-word">
                  {snapshot.label}
                </Text>
              </button>
            ),
          )}
        </section>
        {/* A thin rule keeps the two lists apart. */}
        <section className="flex flex-col gap-1 border-t border-text-secondary/10 pt-4 compact:pt-3">
          <div className="pl-1">
            <SectionTitle>{t('editor.history.title')}</SectionTitle>
          </div>
          <HistoryList />
        </section>
      </div>
    </div>
  );
};

export default HistoryPanel;
