import { useCallback, useEffect, useMemo, useState } from 'react';
import { Reorder, useDragControls } from 'framer-motion';
import { ChevronDown, ChevronRight, GripVertical } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import Button from '../ui/Button';
import Dropdown from '../ui/Dropdown';
import Input from '../ui/Input';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Slider from '../ui/Slider';
import Switch from '../ui/Switch';
import Text from '../ui/Text';
import TickBox from '../ui/TickBox';
import { Invokes } from '../ui/AppProperties';
import NamedPresetBar from '../panel/right/NamedPresetBar';
import { TextColors, TextVariants } from '../../types/typography';
import { useReorderableList } from '../../hooks/useReorderableList';
import { useSettingsStore } from '../../store/useSettingsStore';
import {
  availableDuplicateScopes,
  clearDuplicateMarks,
  countDuplicateMarks,
  DuplicateMarks,
  findDuplicates,
  getDuplicateMarks,
  hasDuplicateMarks,
} from '../../utils/duplicates';
import {
  createDuplicatePreset,
  DUPLICATE_MARK_KEYWORDS,
  DuplicateFinderPreset,
  DuplicateOptions,
  DuplicateScope,
  duplicatePresetsFromSettings,
  duplicateSetup,
  hasLikelyAnchor,
  IMPORTANCES,
  isBuiltInDuplicatePreset,
  isDuplicatePresetDirty,
  KeeperRule,
  LIKELY_CRITERIA,
  LIKELY_RANGES,
  LikelyCriterion,
  LikelySetup,
  MARK_OPTIONS,
  MarkOption,
  readDuplicateOptions,
  sanitizeDuplicatePresets,
  updateDuplicatePreset,
} from '../../utils/duplicateOptions';
import { currentUiState, rememberUiState, UI_STATE_RANGES } from '../../utils/uiState';

interface FindDuplicatesModalProps {
  isOpen: boolean;
  onClose(): void;
}

const SCOPES: DuplicateScope[] = ['library', 'source', 'selection'];
/** A criterion's choices in the dialog: off, or switched on with an importance. */
const IMPORTANCE_CHOICES = ['off', ...IMPORTANCES] as const;
type ImportanceChoice = (typeof IMPORTANCE_CHOICES)[number];

/** The likely setup's sliders, in the order Advanced lists them, with their units. */
const LIKELY_SLIDERS: Array<{ field: keyof typeof LIKELY_RANGES; suffix: string }> = [
  { field: 'threshold', suffix: '%' },
  { field: 'captureTimeSeconds', suffix: ' s' },
  { field: 'gpsMeters', suffix: ' m' },
  { field: 'fileSizePercent', suffix: '%' },
];

interface LikelyProps {
  likely: LikelySetup;
  onChange(likely: LikelySetup): void;
}

interface LikelySectionProps extends LikelyProps {
  isAdvancedOpen: boolean;
  onToggleAdvanced(): void;
}

/** "Likely duplicates" (owner decision 8): the switch, and the button that opens `LikelyAdvanced`. */
function LikelySection({ isAdvancedOpen, likely, onChange, onToggleAdvanced }: LikelySectionProps) {
  const { t } = useTranslation();
  const AdvancedIcon = isAdvancedOpen ? ChevronDown : ChevronRight;

  return (
    <section className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <Text variant={TextVariants.heading}>{t('library.duplicates.likely.title')}</Text>
        <Switch
          checked={likely.isOn}
          className="relative shrink-0"
          hideLabel
          label={t('library.duplicates.likely.switch')}
          onChange={(isOn) => onChange({ ...likely, isOn })}
          tooltip={t('library.duplicates.likely.switchTooltip')}
        />
      </div>
      <Text variant={TextVariants.small}>{t('library.duplicates.likely.description')}</Text>
      {likely.isOn && !hasLikelyAnchor(likely) && (
        <Text variant={TextVariants.small} color={TextColors.error}>
          {t('library.duplicates.likely.needsAnchor')}
        </Text>
      )}
      <button
        aria-expanded={isAdvancedOpen}
        className="flex items-center gap-1 self-start text-text-secondary hover:text-text-primary transition-colors"
        onClick={onToggleAdvanced}
        type="button"
      >
        <AdvancedIcon size={16} />
        <Text as="span">{t('library.duplicates.likely.advanced')}</Text>
      </button>
    </section>
  );
}

/** The likely mode's Advanced settings, across the dialog's width: the sliders, then each criterion's importance. */
function LikelyAdvanced({ likely, onChange }: LikelyProps) {
  const { t } = useTranslation();
  const importanceOptions = IMPORTANCE_CHOICES.map((value) => ({
    value,
    label: t(`library.duplicates.likely.importance.${value}`),
  }));
  const setImportance = (criterion: LikelyCriterion, choice: ImportanceChoice) => {
    const others = { ...likely.criteria };
    delete others[criterion];
    onChange({ ...likely, criteria: choice === 'off' ? others : { ...others, [criterion]: choice } });
  };

  return (
    <section className="flex flex-col gap-3">
      <Text variant={TextVariants.heading}>{t('library.duplicates.likely.advancedTitle')}</Text>
      <div className="grid grid-cols-1 md:grid-cols-2 gap-x-8 gap-y-3">
        {LIKELY_SLIDERS.map(({ field, suffix }) => (
          <Slider
            fillOrigin="min"
            key={field}
            label={t(`library.duplicates.likely.${field}`)}
            max={UI_STATE_RANGES[LIKELY_RANGES[field]].max}
            min={UI_STATE_RANGES[LIKELY_RANGES[field]].min}
            onChange={(event) => onChange({ ...likely, [field]: Number(event.target.value) })}
            step={1}
            suffix={suffix}
            value={likely[field]}
          />
        ))}
      </div>
      <Text variant={TextVariants.small}>{t('library.duplicates.likely.criteriaDescription')}</Text>
      <div className="grid grid-cols-1 md:grid-cols-2 gap-x-8 gap-y-1">
        {LIKELY_CRITERIA.map((criterion) => (
          <div className="flex items-center gap-3" key={criterion}>
            <Text
              className="grow min-w-0 truncate"
              color={likely.criteria[criterion] ? TextColors.primary : TextColors.secondary}
            >
              {t(`library.duplicates.likely.criterion.${criterion}`)}
            </Text>
            <Dropdown<ImportanceChoice>
              className="w-36 shrink-0"
              onChange={(choice) => setImportance(criterion, choice)}
              options={importanceOptions}
              value={likely.criteria[criterion] ?? 'off'}
            />
          </div>
        ))}
      </div>
    </section>
  );
}

interface MarkSectionProps {
  /** The finder's marks from earlier searches, still to clear; null while unknown. */
  earlier: DuplicateMarks | null;
  isClearingFirst: boolean;
  marks: MarkOption[];
  onChange(marks: MarkOption[]): void;
  onClearFirstChange(isClearingFirst: boolean): void;
  onClearNow(): void;
}

/** What the search marks (owner decision 10), and the earlier searches' marks to clear. */
function MarkSection({ earlier, isClearingFirst, marks, onChange, onClearFirstChange, onClearNow }: MarkSectionProps) {
  const { t } = useTranslation();
  const appSettings = useSettingsStore((state) => state.appSettings);
  const isDryRun = marks.includes('dryRun');
  const toggle = (mark: MarkOption, isOn: boolean) =>
    onChange(isOn ? [...marks, mark] : marks.filter((other) => other !== mark));
  const keyword = (mark: keyof typeof DUPLICATE_MARK_KEYWORDS) =>
    appSettings?.[mark]?.trim() || DUPLICATE_MARK_KEYWORDS[mark];
  const hasEarlier = hasDuplicateMarks(earlier);

  return (
    <section className="flex flex-col gap-2">
      <Text variant={TextVariants.heading}>{t('library.duplicates.marks.title')}</Text>
      {MARK_OPTIONS.map((mark) => (
        <Switch
          checked={marks.includes(mark)}
          disabled={isDryRun && mark !== 'dryRun'}
          key={mark}
          label={t(`library.duplicates.marks.${mark}`, {
            keyword: mark === 'duplicateKeyword' || mark === 'keeperKeyword' ? keyword(mark) : undefined,
          })}
          onChange={(isOn) => toggle(mark, isOn)}
          tooltip={t(`library.duplicates.marks.${mark}Tooltip`)}
        />
      ))}
      <div className="flex flex-col gap-2 mt-1">
        <Text variant={TextVariants.small}>
          {earlier && hasEarlier
            ? t('library.duplicates.marks.earlier', countDuplicateMarks(earlier))
            : t('library.duplicates.marks.noEarlier')}
        </Text>
        {/* A standing choice, so it can be set before there is anything to clear. */}
        <Switch
          checked={isClearingFirst}
          label={t('library.duplicates.marks.clearFirst')}
          onChange={onClearFirstChange}
          tooltip={t('library.duplicates.marks.clearTooltip')}
        />
        <Button className="self-start" disabled={!hasEarlier} onClick={onClearNow}>
          {t('library.duplicates.marks.clearNow')}
        </Button>
      </div>
    </section>
  );
}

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
  const [presetId, setPresetId] = useState<string | null>(null);
  const [isAdvancedOpen, setIsAdvancedOpen] = useState(false);
  const [earlierMarks, setEarlierMarks] = useState<DuplicateMarks | null>(null);
  const [isClearingFirst, setIsClearingFirst] = useState(false);
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({ appSettings: state.appSettings, handleSettingsChange: state.handleSettingsChange })),
  );
  const presets = useMemo(
    () =>
      duplicatePresetsFromSettings(appSettings?.duplicateFinderPresets, {
        conservative: t('library.duplicates.presets.builtIn.conservative'),
        balanced: t('library.duplicates.presets.builtIn.balanced'),
        aggressive: t('library.duplicates.presets.builtIn.aggressive'),
      }),
    [appSettings?.duplicateFinderPresets, t],
  );
  // The options as searched and saved: the keywords typed so far, cleaned.
  const setup = duplicateSetup({ ...options, skipKeywords: keywordText.split(',') });
  // The preset loaded last, else one the options match (the last search's preset, when unchanged).
  const selectedPreset =
    presets.find((preset) => preset.id === presetId) ??
    presets.find((preset) => !isDuplicatePresetDirty(preset, setup)) ??
    null;

  // A preset the options match is held, so later changes mark it as changed instead of dropping it.
  useEffect(() => {
    if (presetId === null && selectedPreset) setPresetId(selectedPreset.id);
  }, [presetId, selectedPreset]);

  const loadPreset = (preset: DuplicateFinderPreset) => {
    const { id: _id, name: _name, ...presetSetup } = preset;
    setPresetId(preset.id);
    setOptions((previous) => ({ ...presetSetup, scope: previous.scope }));
    setKeywordText(preset.skipKeywords.join(', '));
  };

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
    setPresetId(null);
    setIsClearingFirst(currentUiState('duplicateClearFirst') === 'on');
    setEarlierMarks(null);
    getDuplicateMarks()
      .then(setEarlierMarks)
      .catch((error) => console.error('Could not read the duplicate finder marks:', error));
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

  const canFind = !options.likely.isOn || hasLikelyAnchor(options.likely);

  const handleClearFirstChange = (isOn: boolean) => {
    setIsClearingFirst(isOn);
    rememberUiState({ duplicateClearFirst: isOn ? 'on' : 'off' });
  };

  const handleFind = async () => {
    onClose();
    if (isClearingFirst && hasDuplicateMarks(earlierMarks)) await clearDuplicateMarks();
    await findDuplicates({ ...setup, scope: options.scope });
  };

  const handleClearNow = async () => {
    await clearDuplicateMarks();
    setEarlierMarks(await getDuplicateMarks().catch(() => null));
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
        className={`bg-surface rounded-lg shadow-xl p-6 w-full max-w-5xl max-h-[90vh] flex flex-col transform transition-all duration-300 ease-out ${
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
        <div className="grid grid-cols-1 md:grid-cols-2 gap-x-8 gap-y-5 overflow-y-auto min-h-0 pr-1">
          <section className="flex flex-col gap-2">
            <Text variant={TextVariants.heading}>{t('library.duplicates.presets.title')}</Text>
            <NamedPresetBar<DuplicateFinderPreset>
              create={(name) => createDuplicatePreset(name, setup)}
              exportCommand={Invokes.ExportDuplicateFinderPresets}
              importCommand={Invokes.ImportDuplicateFinderPresets}
              isDirty={!!selectedPreset && isDuplicatePresetDirty(selectedPreset, setup)}
              isReadOnly={isBuiltInDuplicatePreset}
              labels={{
                placeholder: t('library.duplicates.presets.placeholder'),
                save: t('library.duplicates.presets.save'),
                saveTitle: t('library.duplicates.presets.saveTitle'),
                renameTitle: t('library.duplicates.presets.renameTitle'),
                deleteTitle: t('library.duplicates.presets.deleteTitle'),
                deleteMessage: (name) => t('library.duplicates.presets.deleteMessage', { name }),
                nameConflict: t('library.duplicates.presets.nameConflict'),
                fileName: t('library.duplicates.presets.fileName'),
                importNone: t('library.duplicates.presets.importNone'),
                imported: (count) => t('library.duplicates.presets.imported', { count }),
              }}
              onLoad={loadPreset}
              onPresetsChange={(next) => {
                const userPresets = next.filter((preset) => !isBuiltInDuplicatePreset(preset));
                if (appSettings) void handleSettingsChange({ ...appSettings, duplicateFinderPresets: userPresets });
              }}
              onSaved={(preset) => setPresetId(preset.id)}
              presets={presets}
              sanitize={sanitizeDuplicatePresets}
              selected={selectedPreset}
              update={(preset) => updateDuplicatePreset(preset, setup)}
            />
            <Text variant={TextVariants.small}>{t('library.duplicates.presets.hint')}</Text>
          </section>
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
          <div className="flex flex-col gap-5">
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
            <LikelySection
              isAdvancedOpen={isAdvancedOpen}
              likely={options.likely}
              onChange={(likely) => setOptions((previous) => ({ ...previous, likely }))}
              onToggleAdvanced={() => setIsAdvancedOpen((open) => !open)}
            />
            <MarkSection
              earlier={earlierMarks}
              isClearingFirst={isClearingFirst}
              marks={options.marks}
              onChange={(marks) => setOptions((previous) => ({ ...previous, marks }))}
              onClearFirstChange={handleClearFirstChange}
              onClearNow={() => void handleClearNow()}
            />
          </div>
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
          {isAdvancedOpen && (
            <div className="md:col-span-2">
              <LikelyAdvanced
                likely={options.likely}
                onChange={(likely) => setOptions((previous) => ({ ...previous, likely }))}
              />
            </div>
          )}
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface">
          <Button variant="ghost" onClick={onClose}>
            {t('modals.confirm.cancel')}
          </Button>
          <Button disabled={!canFind} onClick={() => void handleFind()}>
            {t('library.duplicates.find')}
          </Button>
        </div>
      </div>
    </div>
  );
}
