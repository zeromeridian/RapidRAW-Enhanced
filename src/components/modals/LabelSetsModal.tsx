import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import Button from '../ui/Button';
import ConfirmModal from './ConfirmModal';
import Input from '../ui/Input';
import Text from '../ui/Text';
import NamedPresetBar from '../panel/right/NamedPresetBar';
import { Invokes } from '../ui/AppProperties';
import { TextVariants } from '../../types/typography';
import { saveColorLabelSettings, useColorLabels, useLibraryColorLabelCheck } from '../../hooks/useColorLabels';
import {
  COLOR_LABEL_SLOTS,
  ColorLabelSet,
  DEFAULT_COLOR_LABEL_SET_ID,
  checkColorLabelNames,
  isBuiltInColorLabelSet,
  sanitizeColorLabelSets,
} from '../../utils/colorLabels';

interface LabelSetsModalProps {
  isOpen: boolean;
  onClose(): void;
}

/**
 * Metadata → Color Label Set → Edit Label Sets… (Plan item 155, `LABELS_PLAN.md`): pick the set in use, edit the five
 * names and keep them as a set. The built-in sets are read-only; changes to one are saved as a new set.
 */
export default function LabelSetsModal({ isOpen, onClose }: LabelSetsModalProps) {
  const { t } = useTranslation();
  const { sets, active, slots, colorName } = useColorLabels();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const [draft, setDraft] = useState<string[]>(active.names);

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

  // The names being edited follow the set in use: on opening and whenever another set is chosen.
  useEffect(() => {
    if (isOpen) setDraft(active.names);
  }, [isOpen, active]);

  const isDirty = draft.some((name, index) => name.trim() !== active.names[index]);
  const [isDiscardOpen, setIsDiscardOpen] = useState(false);
  // Names not yet saved to the set are never used, so closing asks before dropping them.
  const requestClose = useCallback(() => (isDirty ? setIsDiscardOpen(true) : onClose()), [isDirty, onClose]);

  const handleKeyDown = useCallback(
    (e: KeyboardEvent) => {
      // A dialog of its own (save name, delete, discard) handles its Escape first.
      if (e.key === 'Escape' && !e.defaultPrevented) requestClose();
    },
    [requestClose],
  );

  useEffect(() => {
    if (!isOpen) return;
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isOpen, handleKeyDown]);

  const handleSetsChange = (next: ColorLabelSet[]) => {
    const userSets = next.filter((set) => !isBuiltInColorLabelSet(set));
    // Deleting the set in use switches to Default (decision 15).
    const isActiveKept = next.some((set) => set.id === active.id);
    saveColorLabelSettings({
      colorLabelSets: userSets,
      ...(isActiveKept ? {} : { activeColorLabelSet: DEFAULT_COLOR_LABEL_SET_ID }),
    });
  };

  // Update XMP labels (decision 12): the photos whose XMP was written under another name than the active set's.
  const outdated = useLibraryColorLabelCheck(isOpen)?.outdatedXmp ?? [];
  const [isUpdatingXmp, setIsUpdatingXmp] = useState(false);
  const handleUpdateXmp = async () => {
    setIsUpdatingXmp(true);
    try {
      await invoke(Invokes.UpdateXmpLabels, { paths: outdated });
      toast.success(t('colorLabels.dialog.xmpUpdated', { count: outdated.length }));
    } catch (error) {
      toast.error(t('colorLabels.dialog.xmpUpdateFailed', { error: String(error) }));
    } finally {
      setIsUpdatingXmp(false);
    }
  };

  const { duplicate, misnamed } = checkColorLabelNames(draft, (slot) => [slot, colorName(slot)]);
  const names = () => draft.map((name) => name.trim());

  if (!isMounted) return null;

  return (
    <div
      className={`fixed inset-0 flex items-center justify-center z-50 bg-black/30 backdrop-blur-xs transition-opacity duration-300 ease-in-out ${
        show ? 'opacity-100' : 'opacity-0'
      }`}
      onClick={requestClose}
      role="dialog"
    >
      <div
        className={`bg-surface rounded-lg shadow-xl p-6 w-full max-w-md flex flex-col transform transition-all duration-300 ease-out ${
          show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4'
        }`}
        onClick={(e) => e.stopPropagation()}
      >
        <Text variant={TextVariants.title} className="mb-2">
          {t('colorLabels.dialog.title')}
        </Text>
        <Text variant={TextVariants.small} className="mb-4">
          {t('colorLabels.dialog.description')}
        </Text>
        <NamedPresetBar<ColorLabelSet>
          canSave={duplicate === null}
          create={(name) => ({ id: crypto.randomUUID(), name: name.trim(), names: names() })}
          exportCommand={Invokes.ExportColorLabelSets}
          importCommand={Invokes.ImportColorLabelSets}
          isDirty={isDirty}
          isReadOnly={isBuiltInColorLabelSet}
          labels={{
            placeholder: t('colorLabels.dialog.placeholder'),
            save: t('colorLabels.dialog.save'),
            saveTitle: t('colorLabels.dialog.saveTitle'),
            renameTitle: t('colorLabels.dialog.renameTitle'),
            deleteTitle: t('colorLabels.dialog.deleteTitle'),
            deleteMessage: (name) => t('colorLabels.dialog.deleteMessage', { name }),
            nameConflict: t('colorLabels.dialog.nameConflict'),
            fileName: t('colorLabels.dialog.fileName'),
            importNone: t('colorLabels.dialog.importNone'),
            imported: (count) => t('colorLabels.dialog.imported', { count }),
          }}
          onLoad={(set) => saveColorLabelSettings({ activeColorLabelSet: set.id })}
          onPresetsChange={handleSetsChange}
          onSaved={(set) => saveColorLabelSettings({ activeColorLabelSet: set.id })}
          presets={sets}
          sanitize={sanitizeColorLabelSets}
          selected={active}
          update={(set) => ({ ...set, names: names() })}
        />
        <div className="flex flex-col gap-2 mt-4">
          {slots.map(({ slot, color }, index) => (
            <label className="flex items-center gap-3" key={slot}>
              <span className="w-4 h-4 rounded-full shrink-0" style={{ backgroundColor: color }} />
              <Input
                onChange={(e) =>
                  setDraft((previous) => previous.map((name, at) => (at === index ? e.target.value : name)))
                }
                placeholder={colorName(slot)}
                value={draft[index]}
              />
            </label>
          ))}
        </div>
        {duplicate !== null && (
          <Text variant={TextVariants.small} color="error" className="mt-3">
            {t('colorLabels.dialog.duplicate', { name: draft.find((name) => name.trim().toLowerCase() === duplicate) })}
          </Text>
        )}
        {misnamed.map(({ slot, other }) => (
          <Text variant={TextVariants.small} className="mt-3 text-amber-400" key={slot}>
            {t('colorLabels.dialog.misnamed', {
              name: draft[COLOR_LABEL_SLOTS.indexOf(slot)].trim(),
              color: colorName(slot),
              other: colorName(other),
            })}
          </Text>
        ))}
        {outdated.length > 0 && (
          <div className="flex items-center justify-between gap-3 mt-4">
            <Text variant={TextVariants.small}>{t('colorLabels.dialog.outdatedXmp', { count: outdated.length })}</Text>
            <Button className="shrink-0" disabled={isUpdatingXmp} onClick={() => void handleUpdateXmp()}>
              {t('colorLabels.dialog.updateXmp')}
            </Button>
          </div>
        )}
        <div className="flex justify-end mt-6 pt-4 border-t border-surface">
          <Button onClick={requestClose}>{t('colorLabels.dialog.done')}</Button>
        </div>
      </div>
      <ConfirmModal
        cancelText={t('colorLabels.dialog.keepEditing')}
        confirmOnEnter={false}
        confirmText={t('colorLabels.dialog.discard')}
        confirmVariant="danger"
        isOpen={isDiscardOpen}
        message={t('colorLabels.dialog.unsavedMessage', { name: active.name })}
        onClose={() => setIsDiscardOpen(false)}
        onConfirm={onClose}
        title={t('colorLabels.dialog.unsavedTitle')}
      />
    </div>
  );
}
