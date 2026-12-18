import { Sparkles } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { formatKeyword } from '../../utils/keywords';

/**
 * A keyword chip's text. A keyword AI tagging added starts with a sparkle, is dimmed and names
 * itself on hover, so it reads apart from the user's own keywords wherever both are listed
 * together (Plan item 156, owner 2026-12-18).
 */
export default function KeywordChipLabel({ tag, isAi }: { tag: string; isAi: boolean }) {
  const { t } = useTranslation();
  if (!isAi) return <>{formatKeyword(tag)}</>;
  return (
    <span className="inline-flex items-center gap-1 opacity-70" data-tooltip={t('editor.tagging.aiKeywordTooltip')}>
      <Sparkles size={10} className="shrink-0" />
      {formatKeyword(tag)}
    </span>
  );
}
