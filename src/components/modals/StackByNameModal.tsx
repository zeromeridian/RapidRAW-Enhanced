import { useCallback, useEffect, useMemo, useState } from 'react';
import { ChevronDown, ChevronUp } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import Button from '../ui/Button';
import Dropdown from '../ui/Dropdown';
import Text from '../ui/Text';
import StackTopDropdown from '../ui/StackTopDropdown';
import { StackTopRule } from '../ui/AppProperties';
import { TextColors, TextVariants } from '../../types/typography';
import { useLibraryStore } from '../../store/useLibraryStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import { saveImageStacks } from '../../hooks/useLibraryActions';
import {
  NAME_ROOT_RULES,
  NameRootRule,
  addNameStacks,
  planNameStacks,
  selectStackTopPath,
} from '../../utils/imageStacks';
import { currentUiState, rememberUiState, UI_STATE_RANGES } from '../../utils/uiState';

const DEFAULT_ROOT_RULE: NameRootRule = 'firstNumber';
const DEFAULT_ROOT_CHARACTERS = 8;
const DEFAULT_ROOT_SEPARATOR = 1;
const MAX_ROOT_CHARACTERS = UI_STATE_RANGES.stackByNameCharacters.max;
const MAX_ROOT_SEPARATOR = UI_STATE_RANGES.stackByNameSeparator.max;

interface CountFieldProps {
  decreaseLabel: string;
  increaseLabel: string;
  label: string;
  max: number;
  onChange(count: number): void;
  value: number;
}

/** A labelled whole number from 1 to `max`, typed or stepped with the arrows. */
function CountField({ decreaseLabel, increaseLabel, label, max, onChange, value }: CountFieldProps) {
  const setClamped = (count: number) => onChange(Math.min(max, Math.max(1, count)));
  return (
    <div className="flex items-center justify-between gap-4 mb-3">
      <Text>{label}</Text>
      <div className="flex items-stretch bg-bg-primary rounded-md focus-within:ring-1 focus-within:ring-accent">
        <input
          aria-label={label}
          className="w-14 bg-transparent px-2 py-1.5 text-sm text-text-primary text-right focus:outline-hidden [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
          max={max}
          min={1}
          onChange={(event) => setClamped(Number(event.target.value) || 1)}
          type="number"
          value={value}
        />
        <div className="flex flex-col justify-center pr-1">
          {[
            { icon: ChevronUp, step: 1, label: increaseLabel },
            { icon: ChevronDown, step: -1, label: decreaseLabel },
          ].map(({ icon: Icon, step, label: stepLabel }) => (
            <button
              aria-label={stepLabel}
              className="text-text-secondary hover:text-text-primary disabled:opacity-40 leading-none"
              disabled={value + step < 1 || value + step > max}
              key={step}
              onClick={() => setClamped(value + step)}
              type="button"
            >
              <Icon size={14} />
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

interface StackByNameModalProps {
  isOpen: boolean;
  onClose(): void;
  targetPaths: string[];
}

/** Stack by Name (Plan item 103): stacks photos whose file names share a root, after a preview of the stacks. */
export default function StackByNameModal({ isOpen, onClose, targetPaths }: StackByNameModalProps) {
  const { t } = useTranslation();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const [rootRule, setRootRule] = useState<NameRootRule>(DEFAULT_ROOT_RULE);
  const [rootCharacters, setRootCharacters] = useState(DEFAULT_ROOT_CHARACTERS);
  const [rootSeparator, setRootSeparator] = useState(DEFAULT_ROOT_SEPARATOR);
  const rootCount = rootRule === 'separator' ? rootSeparator : rootCharacters;
  const imageList = useLibraryStore((state) => state.imageList);
  const imageStacks = useSettingsStore((state) => state.appSettings?.imageStacks);
  const defaultTopRule = useSettingsStore((state) => state.appSettings?.stackTopRule ?? 'order');
  const [topRule, setTopRule] = useState<StackTopRule>(defaultTopRule);

  // Each opening starts from the choices last stacked with; the top rule from the setting until then.
  useEffect(() => {
    if (!isOpen) return;
    setRootRule(currentUiState('stackByNameRule') ?? DEFAULT_ROOT_RULE);
    setRootCharacters(currentUiState('stackByNameCharacters') ?? DEFAULT_ROOT_CHARACTERS);
    setRootSeparator(currentUiState('stackByNameSeparator') ?? DEFAULT_ROOT_SEPARATOR);
    setTopRule(currentUiState('stackByNameTopRule') ?? defaultTopRule);
  }, [defaultTopRule, isOpen]);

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

  const imagesByPath = useMemo(() => {
    const paths = new Set(targetPaths);
    return new Map(imageList.filter((image) => paths.has(image.path)).map((image) => [image.path, image]));
  }, [imageList, targetPaths]);
  // Grid order, without photos that left the view since the dialog opened.
  const paths = useMemo(() => targetPaths.filter((path) => imagesByPath.has(path)), [imagesByPath, targetPaths]);
  const { groups, replacedCount } = useMemo(
    () => planNameStacks(paths, imageStacks || [], rootRule, rootCount),
    [imageStacks, paths, rootCount, rootRule],
  );
  const stackedPhotoCount = groups.reduce((total, group) => total + group.paths.length, 0);

  const handleStack = useCallback(() => {
    if (groups.length === 0) return;
    saveImageStacks((stacks) =>
      addNameStacks(
        stacks,
        planNameStacks(paths, stacks, rootRule, rootCount).groups.map((group) => group.paths),
        (groupPaths) => selectStackTopPath(groupPaths, imagesByPath, topRule),
      ),
    );
    rememberUiState({
      stackByNameRule: rootRule,
      stackByNameCharacters: rootCharacters,
      stackByNameSeparator: rootSeparator,
      stackByNameTopRule: topRule,
    });
    onClose();
  }, [groups.length, imagesByPath, onClose, paths, rootCharacters, rootCount, rootRule, rootSeparator, topRule]);

  const handleKeyDown = useCallback(
    (event: React.KeyboardEvent<HTMLDivElement>) => {
      if (event.key === 'Enter') {
        event.preventDefault();
        event.stopPropagation();
        handleStack();
      } else if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }
    },
    [handleStack, onClose],
  );

  if (!isMounted) return null;

  return (
    <div
      aria-modal="true"
      className={`fixed inset-0 flex items-center justify-center z-50 bg-black/30 backdrop-blur-xs transition-opacity duration-300 ease-in-out ${
        show ? 'opacity-100' : 'opacity-0'
      }`}
      onClick={onClose}
      role="dialog"
    >
      <div
        // Focused on opening, so Enter stacks and Esc closes.
        autoFocus
        className={`bg-surface rounded-lg shadow-xl p-6 w-full max-w-md outline-hidden transform transition-all duration-300 ease-out ${
          show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4'
        }`}
        onClick={(event) => event.stopPropagation()}
        onKeyDown={handleKeyDown}
        tabIndex={-1}
      >
        <Text variant={TextVariants.title} className="mb-2">
          {t('modals.stackByName.title')}
        </Text>
        <Text color={TextColors.secondary} className="mb-5">
          {t('modals.stackByName.scope', { count: paths.length })}
        </Text>
        <div className="flex items-center justify-between gap-4 mb-3">
          <Text>{t('modals.stackByName.nameRoot')}</Text>
          <Dropdown
            className="w-56"
            onChange={setRootRule}
            options={NAME_ROOT_RULES.map((rule) => ({ value: rule, label: t(`modals.stackByName.rules.${rule}`) }))}
            triggerClassName="bg-bg-primary"
            value={rootRule}
          />
        </div>
        {rootRule === 'characters' && (
          <CountField
            decreaseLabel={t('modals.stackByName.fewerCharacters')}
            increaseLabel={t('modals.stackByName.moreCharacters')}
            label={t('modals.stackByName.characters')}
            max={MAX_ROOT_CHARACTERS}
            onChange={setRootCharacters}
            value={rootCharacters}
          />
        )}
        {rootRule === 'separator' && (
          <CountField
            decreaseLabel={t('modals.stackByName.earlierSeparator')}
            increaseLabel={t('modals.stackByName.laterSeparator')}
            label={t('modals.stackByName.separatorNumber')}
            max={MAX_ROOT_SEPARATOR}
            onChange={setRootSeparator}
            value={rootSeparator}
          />
        )}
        <div className="flex items-center justify-between gap-4 mb-4">
          <Text>{t('modals.stackTop.label')}</Text>
          <StackTopDropdown className="w-56" onChange={setTopRule} value={topRule} />
        </div>
        <div className="bg-bg-primary rounded-md max-h-48 overflow-y-auto py-1 mb-3">
          {groups.length === 0 ? (
            <Text color={TextColors.secondary} className="px-3 py-1.5">
              {t('modals.stackByName.noStacks')}
            </Text>
          ) : (
            groups.map((group) => (
              <div key={group.paths[0]} className="flex items-center justify-between gap-3 px-3 py-1">
                <Text className="truncate">{group.root}</Text>
                <Text variant={TextVariants.small} color={TextColors.secondary} className="shrink-0">
                  {t('modals.stackByName.photos', { count: group.paths.length })}
                </Text>
              </div>
            ))
          )}
        </div>
        <Text>{t('modals.stackByName.result', { count: groups.length, photos: stackedPhotoCount })}</Text>
        <Text variant={TextVariants.small} color={TextColors.secondary} className="min-h-5 mt-1">
          {replacedCount > 0 ? t('modals.stackByName.replaces', { count: replacedCount }) : ''}
        </Text>
        <div className="flex justify-end gap-3 mt-4">
          <Button variant="ghost" onClick={onClose}>
            {t('modals.confirm.cancel')}
          </Button>
          <Button disabled={groups.length === 0} onClick={handleStack}>
            {t('modals.captureTimeStack.stack')}
          </Button>
        </div>
      </div>
    </div>
  );
}
