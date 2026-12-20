import { useCallback, useEffect, useState } from 'react';
import { Loader2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import Button from '../ui/Button';
import Dropdown, { OptionItem } from '../ui/Dropdown';
import Text from '../ui/Text';
import { TextColors, TextVariants } from '../../types/typography';
import { useColorLabels, useLibraryColorLabelCheck } from '../../hooks/useColorLabels';
import { saveColorLabel } from '../../hooks/useLibraryActions';
import { COLOR_LABEL_SLOTS, ColorLabelSlot } from '../../utils/colorLabels';

interface MapLabelsModalProps {
  isOpen: boolean;
  onClose(): void;
}

/** A row's choice: a slot, or no change. */
type Choice = ColorLabelSlot | typeof NO_CHANGE;
const NO_CHANGE = '';

/** A row: the photos of one Custom text, or of one ambiguous text and the slot it picked. */
interface Row {
  key: string;
  text: string;
  paths: string[];
  options: Array<OptionItem<Choice>>;
}

/**
 * Library → Map Labels… (Plan item 155, `LABELS_PLAN.md`): gives the library's Custom label texts a colour, and
 * confirms or changes the colour picked for a text that named two. Applying sets the labels as by hand, `.tirdata`
 * and XMP together (decision 10).
 */
export default function MapLabelsModal({ isOpen, onClose }: MapLabelsModalProps) {
  const { t } = useTranslation();
  const { slots, colorName } = useColorLabels();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const check = useLibraryColorLabelCheck(isOpen);
  const [choices, setChoices] = useState<Record<string, Choice>>({});
  const [isApplying, setIsApplying] = useState(false);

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
    if (isOpen) setChoices({});
  }, [isOpen]);

  const handleKeyDown = useCallback((e: KeyboardEvent) => e.key === 'Escape' && onClose(), [onClose]);

  useEffect(() => {
    if (!isOpen) return;
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isOpen, handleKeyDown]);

  /** A slot as a choice: the set's name, with the colour's own name when they differ. */
  const slotOption = (slot: ColorLabelSlot, label?: string): OptionItem<Choice> => {
    const name = slots[COLOR_LABEL_SLOTS.indexOf(slot)].name;
    const shown = name === colorName(slot) ? name : `${name} (${colorName(slot)})`;
    return { value: slot, label: label ?? shown };
  };

  const customRows: Row[] = (check?.custom ?? []).map(({ text, paths }) => ({
    key: `custom:${text}`,
    text,
    paths,
    options: [
      { value: NO_CHANGE, label: t('colorLabels.map.keepCustom') },
      ...COLOR_LABEL_SLOTS.map((slot) => slotOption(slot)),
    ],
  }));
  const ambiguousRows: Row[] = (check?.ambiguous ?? []).map(({ text, slot, candidates, paths }) => {
    const others = COLOR_LABEL_SLOTS.filter((other) => !candidates.includes(other));
    const [picked, ...alternatives] = candidates.length > 0 ? candidates : [slot];
    return {
      key: `ambiguous:${slot}:${text}`,
      text,
      paths,
      options: [
        { value: NO_CHANGE, label: t('colorLabels.map.decideLater', { name: slotOption(picked).label }) },
        slotOption(picked, t('colorLabels.map.confirm', { name: slotOption(picked).label })),
        ...alternatives.map((alternative) => slotOption(alternative)),
        ...others.map((other) => ({ ...slotOption(other), dividerAbove: other === others[0] })),
      ],
    };
  });

  const chosen = [...customRows, ...ambiguousRows].flatMap((row) => {
    const choice = choices[row.key] ?? NO_CHANGE;
    return choice === NO_CHANGE ? [] : [{ slot: choice, paths: row.paths }];
  });
  const chosenCount = chosen.reduce((count, { paths }) => count + paths.length, 0);

  const handleApply = async () => {
    setIsApplying(true);
    try {
      for (const slot of COLOR_LABEL_SLOTS) {
        const paths = chosen.filter((change) => change.slot === slot).flatMap((change) => change.paths);
        if (paths.length > 0) await saveColorLabel(slot, paths);
      }
      toast.success(t('colorLabels.map.applied', { count: chosenCount }));
      onClose();
    } catch (error) {
      toast.error(t('colorLabels.map.applyFailed', { error: String(error) }));
    } finally {
      setIsApplying(false);
    }
  };

  const renderRows = (title: string, description: string, rows: Row[]) =>
    rows.length > 0 && (
      <section className="flex flex-col gap-2">
        <Text variant={TextVariants.heading}>{title}</Text>
        <Text variant={TextVariants.small}>{description}</Text>
        {rows.map((row) => (
          <div className="flex items-center gap-3" key={row.key}>
            <div className="flex-1 min-w-0">
              <Text className="truncate" data-tooltip={row.text}>
                {row.text}
              </Text>
              <Text variant={TextVariants.small}>{t('colorLabels.map.photoCount', { count: row.paths.length })}</Text>
            </div>
            <Dropdown<Choice>
              className="w-56 shrink-0"
              onChange={(choice) => setChoices((previous) => ({ ...previous, [row.key]: choice }))}
              options={row.options}
              value={choices[row.key] ?? NO_CHANGE}
            />
          </div>
        ))}
      </section>
    );

  if (!isMounted) return null;

  const isEmpty = check !== null && customRows.length === 0 && ambiguousRows.length === 0;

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
          {t('colorLabels.map.title')}
        </Text>
        <div className="flex flex-col gap-5 overflow-y-auto min-h-0 pr-1">
          {isEmpty && <Text>{t('colorLabels.map.nothing')}</Text>}
          {renderRows(t('colorLabels.map.customTitle'), t('colorLabels.map.customDescription'), customRows)}
          {renderRows(t('colorLabels.map.ambiguousTitle'), t('colorLabels.map.ambiguousDescription'), ambiguousRows)}
        </div>
        <div className="flex items-center justify-between gap-3 mt-6 pt-4 border-t border-surface">
          <Text color={TextColors.secondary} className="flex items-center gap-1.5">
            {(!check || check.isScanning) && (
              <>
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                {t('modals.smartAlbum.readingLibrary')}
              </>
            )}
          </Text>
          <div className="flex gap-3">
            <Button variant="ghost" onClick={onClose}>
              {t('modals.confirm.cancel')}
            </Button>
            <Button disabled={chosenCount === 0 || isApplying} onClick={() => void handleApply()}>
              {t('colorLabels.map.apply')}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
