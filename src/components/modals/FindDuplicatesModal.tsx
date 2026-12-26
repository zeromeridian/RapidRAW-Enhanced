import { useCallback, useEffect, useState } from 'react';
import { Reorder, useDragControls } from 'framer-motion';
import { GripVertical } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import Button from '../ui/Button';
import Input from '../ui/Input';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Switch from '../ui/Switch';
import Text from '../ui/Text';
import TickBox from '../ui/TickBox';
import { TextColors, TextVariants } from '../../types/typography';
import { useReorderableList } from '../../hooks/useReorderableList';
import {
  availableDuplicateScopes,
  DuplicateOptions,
  DuplicateScope,
  findDuplicates,
  KeeperRule,
  readDuplicateOptions,
} from '../../utils/duplicates';

interface FindDuplicatesModalProps {
  isOpen: boolean;
  onClose(): void;
}

const SCOPES: DuplicateScope[] = ['library', 'source', 'selection'];
/** As many skip keywords as `uiState` keeps. */
const MAX_SKIP_KEYWORDS = 20;

const parseKeywords = (text: string) =>
  [
    ...new Set(
      text
        .split(',')
        .map((keyword) => keyword.trim())
        .filter(Boolean),
    ),
  ].slice(0, MAX_SKIP_KEYWORDS);

interface KeeperRuleRowProps {
  isOn: boolean;
  onDragEnd(): void;
  onToggle(): void;
  rule: KeeperRule;
}

function KeeperRuleRow({ isOn, onDragEnd, onToggle, rule }: KeeperRuleRowProps) {
  const { t } = useTranslation();
  const dragControls = useDragControls();
  const label = t(`library.duplicates.keeperRule.${rule}`);
  return (
    <Reorder.Item
      as="div"
      className="flex items-center gap-2 pl-2 pr-1 rounded-md bg-bg-primary/40 hover:bg-bg-primary transition-colors"
      dragControls={dragControls}
      dragListener={false}
      layout="position"
      onDragEnd={onDragEnd}
      transition={{ duration: 0 }}
      value={rule}
    >
      <button
        aria-label={label}
        aria-pressed={isOn}
        className="flex items-center py-1.5 cursor-pointer"
        onClick={onToggle}
        type="button"
      >
        <TickBox state={isOn ? 'all' : 'none'} />
      </button>
      <div
        className="flex items-center gap-2 grow min-w-0 py-1.5 cursor-grab active:cursor-grabbing touch-none select-none"
        onPointerDown={(event) => dragControls.start(event)}
      >
        <Text className="truncate" color={isOn ? TextColors.primary : TextColors.secondary}>
          {label}
        </Text>
        <GripVertical size={16} className="ml-auto shrink-0 text-text-secondary" />
      </div>
    </Reorder.Item>
  );
}

/**
 * Library → Find Duplicates… (Plan item 151, `DUPLICATE_FINDER_PLAN.md`): what to search, what to leave out and
 * which photo of a group to suggest keeping; the search itself runs with a progress toast and opens the
 * Duplicates view.
 */
export default function FindDuplicatesModal({ isOpen, onClose }: FindDuplicatesModalProps) {
  const { t } = useTranslation();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const [options, setOptions] = useState<DuplicateOptions>(readDuplicateOptions);
  const [keywordText, setKeywordText] = useState('');
  const [scopes, setScopes] = useState(availableDuplicateScopes);

  useEffect(() => {
    if (isOpen) {
      setIsMounted(true);
      const timer = setTimeout(() => setShow(true), 10);
      return () => clearTimeout(timer);
    }
    setShow(false);
    const timer = setTimeout(() => setIsMounted(false), 300);
    return () => clearTimeout(timer);
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen) return;
    const saved = readDuplicateOptions();
    const available = availableDuplicateScopes();
    setScopes(available);
    setOptions({ ...saved, scope: available[saved.scope] ? saved.scope : 'library' });
    setKeywordText(saved.skipKeywords.join(', '));
  }, [isOpen]);

  const handleKeyDown = useCallback((e: KeyboardEvent) => e.key === 'Escape' && onClose(), [onClose]);

  useEffect(() => {
    if (!isOpen) return;
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isOpen, handleKeyDown]);

  const keeperRules = useReorderableList(options.keeperOrder, (order) =>
    setOptions((previous) => ({ ...previous, keeperOrder: order as KeeperRule[] })),
  );

  const toggleRule = (rule: KeeperRule) =>
    setOptions((previous) => ({
      ...previous,
      keeperOff: previous.keeperOff.includes(rule)
        ? previous.keeperOff.filter((other) => other !== rule)
        : [...previous.keeperOff, rule],
    }));

  const handleFind = () => {
    onClose();
    void findDuplicates({ ...options, skipKeywords: parseKeywords(keywordText) });
  };

  if (!isMounted) return null;

  return (
    <div
      className={`fixed inset-0 flex items-center justify-center z-50 bg-black/30 backdrop-blur-xs transition-opacity duration-300 ease-in-out ${
        show ? 'opacity-100' : 'opacity-0'
      }`}
      onClick={onClose}
      role="dialog"
    >
      <div
        className={`bg-surface rounded-lg shadow-xl p-6 w-full max-w-lg max-h-[85vh] flex flex-col transform transition-all duration-300 ease-out ${
          show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4'
        }`}
        onClick={(e) => e.stopPropagation()}
      >
        <Text variant={TextVariants.title} className="mb-2">
          {t('library.duplicates.title')}
        </Text>
        <Text variant={TextVariants.small} className="mb-4">
          {t('library.duplicates.description')}
        </Text>
        <div className="flex flex-col gap-5 overflow-y-auto min-h-0 pr-1">
          <section className="flex flex-col gap-2">
            <Text variant={TextVariants.heading}>{t('library.duplicates.scopeTitle')}</Text>
            <SegmentedSwitch<DuplicateScope>
              onChange={(scope) => setOptions((previous) => ({ ...previous, scope }))}
              options={SCOPES.map((scope) => ({
                value: scope,
                label: t(`library.duplicates.scope.${scope}`),
                disabled: !scopes[scope],
              }))}
              value={options.scope}
            />
            <Text variant={TextVariants.small}>{t(`library.duplicates.scopeHint.${options.scope}`)}</Text>
          </section>
          <section className="flex flex-col gap-2">
            <Text variant={TextVariants.heading}>{t('library.duplicates.leaveOutTitle')}</Text>
            <Switch
              checked={options.skipSameStacks}
              label={t('library.duplicates.skipSameStacks')}
              onChange={(skipSameStacks) => setOptions((previous) => ({ ...previous, skipSameStacks }))}
              tooltip={t('library.duplicates.skipSameStacksTooltip')}
            />
            <Text variant={TextVariants.small}>{t('library.duplicates.skipKeywords')}</Text>
            <Input
              onChange={(event) => setKeywordText(event.target.value)}
              placeholder={t('library.duplicates.skipKeywordsPlaceholder')}
              value={keywordText}
            />
            <Text variant={TextVariants.small}>{t('library.duplicates.alwaysLeftOut')}</Text>
          </section>
          <section className="flex flex-col gap-2">
            <Text variant={TextVariants.heading}>{t('library.duplicates.keeperTitle')}</Text>
            <Text variant={TextVariants.small}>{t('library.duplicates.keeperDescription')}</Text>
            <Reorder.Group
              as="div"
              axis="y"
              className="flex flex-col gap-1"
              onReorder={keeperRules.handleReorder}
              values={keeperRules.order}
            >
              {(keeperRules.order as KeeperRule[]).map((rule) => (
                <KeeperRuleRow
                  isOn={!options.keeperOff.includes(rule)}
                  key={rule}
                  onDragEnd={keeperRules.handleDragEnd}
                  onToggle={() => toggleRule(rule)}
                  rule={rule}
                />
              ))}
            </Reorder.Group>
          </section>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface">
          <Button variant="ghost" onClick={onClose}>
            {t('modals.confirm.cancel')}
          </Button>
          <Button onClick={handleFind}>{t('library.duplicates.find')}</Button>
        </div>
      </div>
    </div>
  );
}
