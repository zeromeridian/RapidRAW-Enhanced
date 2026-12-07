import { useCallback, useEffect, useMemo, useState } from 'react';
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

const DEFAULT_ROOT_CHARACTERS = 8;
const MAX_ROOT_CHARACTERS = 64;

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
  const [rootRule, setRootRule] = useState<NameRootRule>('firstNumber');
  const [rootCharacters, setRootCharacters] = useState(DEFAULT_ROOT_CHARACTERS);
  const imageList = useLibraryStore((state) => state.imageList);
  const imageStacks = useSettingsStore((state) => state.appSettings?.imageStacks);
  const defaultTopRule = useSettingsStore((state) => state.appSettings?.stackTopRule ?? 'order');
  const [topRule, setTopRule] = useState<StackTopRule>(defaultTopRule);

  // Each opening starts from the setting; a change here is for this run only.
  useEffect(() => {
    if (isOpen) setTopRule(defaultTopRule);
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
  const groups = useMemo(
    () => planNameStacks(paths, imageStacks || [], rootRule, rootCharacters),
    [imageStacks, paths, rootCharacters, rootRule],
  );
  const stackedPhotoCount = groups.reduce((total, group) => total + group.paths.length, 0);

  const handleStack = useCallback(() => {
    if (groups.length === 0) return;
    saveImageStacks((stacks) =>
      addNameStacks(
        stacks,
        planNameStacks(paths, stacks, rootRule, rootCharacters).map((group) => group.paths),
        (groupPaths) => selectStackTopPath(groupPaths, imagesByPath, topRule),
      ),
    );
    onClose();
  }, [groups.length, imagesByPath, onClose, paths, rootCharacters, rootRule, topRule]);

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
          <div className="flex items-center justify-between gap-4 mb-3">
            <Text>{t('modals.stackByName.characters')}</Text>
            <input
              aria-label={t('modals.stackByName.characters')}
              className="w-20 bg-bg-primary rounded-md px-2 py-1.5 text-sm text-text-primary text-right focus:outline-hidden focus:ring-1 focus:ring-accent"
              max={MAX_ROOT_CHARACTERS}
              min={1}
              onChange={(event) =>
                setRootCharacters(Math.min(MAX_ROOT_CHARACTERS, Math.max(1, Number(event.target.value) || 1)))
              }
              type="number"
              value={rootCharacters}
            />
          </div>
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
