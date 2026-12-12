import { ListX } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import PanelHeader from '../../ui/PanelHeader';
import HistoryList from '../editor/HistoryList';
import { canClearHistory, useEditorStore } from '../../../store/useEditorStore';
import { clearHistory } from '../../../hooks/useEditorActions';

/** Develop's History tab: the open photo's recorded history steps, and Clear History. */
const HistoryPanel = () => {
  const { t } = useTranslation();
  const canClear = useEditorStore(canClearHistory);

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
      <div className="grow overflow-y-auto p-4 compact:p-3">
        <HistoryList />
      </div>
    </div>
  );
};

export default HistoryPanel;
