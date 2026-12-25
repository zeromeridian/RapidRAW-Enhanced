import { useCallback, useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { ParseKeys } from 'i18next';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'react-toastify';
import clsx from 'clsx';
import { Loader2, Minus, Plus } from 'lucide-react';
import Button from '../ui/Button';
import Dropdown from '../ui/Dropdown';
import Text from '../ui/Text';
import { TextColors, TextVariants } from '../../types/typography';
import { AlbumItem, IMAGE_FILE_TYPES, Invokes } from '../ui/AppProperties';
import { useLibraryStore } from '../../store/useLibraryStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import type { SmartAlbumEditorState } from '../../store/useUIStore';
import { useMetadataFilterLabels } from '../panel/library/MetadataFilterBar';
import {
  COLOR_LABELS,
  COLOR_LABEL_SLOTS,
  CUSTOM_LABEL_COLOR,
  CUSTOM_LABEL_VALUE,
  isColorLabelSlot,
} from '../../utils/colorLabels';
import { useColorLabels } from '../../hooks/useColorLabels';
import { formatShutter, parseShutter } from '../../utils/exifValues';
import { IMAGE_FLAG_FILTER_OPTIONS, ImageFlag } from '../../utils/imageFlags';
import { isAiTag } from '../../utils/keywords';
import {
  DATE_UNITS,
  LibraryRule,
  LibraryRuleGroup,
  LibraryRuleNode,
  LibraryRuleSet,
  RULE_FIELD_OPERATORS,
  RULE_MATCHES,
  RuleField,
  RuleMatch,
  RuleOperator,
  isMetadataField,
  isRuleGroup,
  toDay,
} from '../../utils/libraryRules';
import { CopyrightStatus } from '../../utils/iptcFields';
import {
  IPTC_TEXT_FIELDS,
  MetadataField,
  UNKNOWN_VALUE,
  isRangedField,
  listMetadataValues,
  listRanges,
  rangeOf,
} from '../../utils/metadataFilter';
import {
  LibraryIndex,
  findSmartAlbum,
  libraryIndexContext,
  listLibraryFolders,
  matchRules,
  newSmartAlbumRules,
  saveSmartAlbums,
} from '../../utils/smartAlbums';

const { Is, IsNot, AtLeast, AtMost, InRange, Contains, IsEmpty, Before, After, InLast } = RuleOperator;

const RULE_FIELDS = Object.keys(RULE_FIELD_OPERATORS) as RuleField[];
const NUMBER_FIELDS: RuleField[] = [
  RuleField.FocalLength,
  RuleField.Iso,
  RuleField.Shutter,
  RuleField.Aperture,
  RuleField.Megapixels,
  RuleField.Dimensions,
];
/** Fields whose values are picked from a short list rather than typed. */
const CHOICE_FIELDS: RuleField[] = [
  RuleField.Rating,
  RuleField.Flag,
  RuleField.Label,
  RuleField.FileType,
  RuleField.CopyrightStatus,
];
/** Copyright Status chips, Unknown last as in the metadata bar. */
const COPYRIGHT_STATUS_OPTIONS = [CopyrightStatus.Copyrighted, CopyrightStatus.PublicDomain, CopyrightStatus.Unknown];

/** Rows that pick ranges as the metadata bar does (Is on Megapixels or Dimensions) rather than typing a value. */
const isRangeRow = (field: RuleField, operator: RuleOperator) =>
  operator === Is && isMetadataField(field) && isRangedField(field);
/** Fields whose typed rows hold one text, not a list (a comma may be part of a file or folder name). */
const SINGLE_TEXT_FIELDS: RuleField[] = [RuleField.FileName, RuleField.Folder, RuleField.LabelText];
const DEFAULT_IN_LAST = ['30', 'days'];

const today = () => toDay(new Date());

/** Whether a row's values are typed as a comma-separated list (one of several keywords, cameras, dates…). */
const isListRow = ({ field, operator }: LibraryRule) =>
  !SINGLE_TEXT_FIELDS.includes(field) &&
  !CHOICE_FIELDS.includes(field) &&
  (operator === Is ||
    operator === IsNot ||
    operator === Contains ||
    field === RuleField.Keyword ||
    field === RuleField.AiTag);

function defaultValues(field: RuleField, operator: RuleOperator): string[] {
  if (operator === IsEmpty) return [];
  if (operator === InLast) return DEFAULT_IN_LAST;
  if (field === RuleField.Date) return operator === InRange ? [today(), today()] : [today()];
  if (operator === InRange) return ['', ''];
  if (isRangeRow(field, operator)) return [listRanges(field as MetadataField)[0]];
  switch (field) {
    case RuleField.Rating:
      return ['1'];
    case RuleField.Flag:
      return [ImageFlag.Selected];
    case RuleField.Label:
      return [COLOR_LABEL_SLOTS[0]];
    case RuleField.FileType:
      return [IMAGE_FILE_TYPES[0]];
    case RuleField.CopyrightStatus:
      return [COPYRIGHT_STATUS_OPTIONS[0]];
    case RuleField.Edited:
    case RuleField.Stacked:
      return ['true'];
    default:
      return [''];
  }
}

/** The values kept when a row changes operator: the first value carries over where it still makes sense. */
function valuesForOperator(rule: LibraryRule, operator: RuleOperator): string[] {
  if (operator === IsEmpty || operator === InLast || rule.operator === IsEmpty || rule.operator === InLast) {
    return defaultValues(rule.field, operator);
  }
  // A typed part of a folder path is no folder to pick (the other way, the picked path becomes the text).
  if (rule.field === RuleField.Folder && operator === Is) return defaultValues(rule.field, operator);
  const [first = '', second] = rule.values;
  if (operator === InRange) return [first, second ?? first];
  if (operator === AtLeast || operator === AtMost || operator === Before || operator === After) return [first];
  if (isRangeRow(rule.field, operator)) {
    // A typed number becomes the range it falls in; none typed yet picks the first range.
    const ranges = [
      ...new Set(rule.values.filter(Boolean).map((value) => rangeOf(rule.field as MetadataField, value))),
    ];
    return ranges.length > 0 ? ranges : defaultValues(rule.field, operator);
  }
  return rule.operator === InRange ? [first] : rule.values;
}

const newRule = (field: RuleField = RuleField.Rating): LibraryRule => {
  const operator = RULE_FIELD_OPERATORS[field][0];
  return { field, operator, values: defaultValues(field, operator) };
};

/** Shutter values are saved in seconds and typed as photographers write them (`1/250`). */
const mapShutterValues = (node: LibraryRuleNode, map: (value: string) => string): LibraryRuleNode => {
  if (isRuleGroup(node)) return { ...node, rules: node.rules.map((child) => mapShutterValues(child, map)) };
  if (node.field !== RuleField.Shutter) return node;
  return { ...node, values: node.values.map(map) };
};

const toDraftRules = (rules: LibraryRuleSet): LibraryRuleSet => ({
  ...rules,
  rules: rules.rules.map((node) =>
    mapShutterValues(node, (value) => (value && Number(value) > 0 ? formatShutter(Number(value)) : value)),
  ),
});

/** The rules as saved: values trimmed, lists without empty items, shutter speeds in seconds. */
function cleanNode(node: LibraryRuleNode): LibraryRuleNode {
  if (isRuleGroup(node)) return { ...node, rules: node.rules.map(cleanNode) };
  let values = node.values.map((value) => value.trim());
  if (isListRow(node)) values = values.filter(Boolean);
  if (node.field === RuleField.Shutter) values = values.map((value) => (value ? String(parseShutter(value)) : value));
  return { ...node, values };
}

const cleanRules = (rules: LibraryRuleSet): LibraryRuleSet => ({ ...rules, rules: rules.rules.map(cleanNode) });

/** Plain albums by id with their group path, for In Album rows. */
const listAlbums = (nodes: AlbumItem[], prefix = ''): Array<{ value: string; label: string }> =>
  nodes.flatMap((node) =>
    node.type === 'album'
      ? [{ value: node.id, label: `${prefix}${node.name}` }]
      : listAlbums(node.children, `${prefix}${node.name} › `),
  );

const inputClass =
  'h-9 compact:h-7 min-w-0 rounded-md border border-border-color bg-bg-primary px-2 text-sm text-text-primary placeholder:text-text-secondary focus:outline-hidden focus:ring-2 focus:ring-accent';

interface RuleChoices {
  suggestions: Partial<Record<RuleField, string[]>>;
  albums: Array<{ value: string; label: string }>;
  folders: string[];
}

interface SmartAlbumModalProps {
  editor: SmartAlbumEditorState | null;
  onClose(): void;
}

/**
 * New / Edit Smart Album (Plan item 78), as Lightroom Classic's smart collection dialog: a name and "Match all / any /
 * none of the following rules", rows of field, operator and value; "+" adds a row and Alt/Option-click "+" a nested
 * group with its own all / any / none. The count of matching photos follows every change.
 */
export default function SmartAlbumModal({ editor, onClose }: SmartAlbumModalProps) {
  const { t } = useTranslation();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const [name, setName] = useState('');
  const [draft, setDraft] = useState<LibraryRuleSet>(newSmartAlbumRules);
  const [ownIndex, setOwnIndex] = useState<LibraryIndex | null>(null);
  const storeIndex = useLibraryStore((state) => state.libraryIndex);
  const albumTree = useLibraryStore((state) => state.albumTree);
  const rootPaths = useLibraryStore((state) => state.rootPaths);
  const index = storeIndex ?? ownIndex;
  const isOpen = editor !== null;

  useEffect(() => {
    if (!editor) {
      setShow(false);
      const timer = setTimeout(() => setIsMounted(false), 300);
      return () => clearTimeout(timer);
    }
    const smartAlbum = editor.smartAlbumId
      ? findSmartAlbum(useLibraryStore.getState().smartAlbums, editor.smartAlbumId)
      : null;
    setName(smartAlbum?.name ?? '');
    setDraft(toDraftRules(smartAlbum?.rules ?? editor.rules ?? newSmartAlbumRules()));
    setIsMounted(true);
    const timer = setTimeout(() => setShow(true), 10);
    return () => clearTimeout(timer);
  }, [editor]);

  // Before the first smart album the library index is not kept loaded: the dialog reads it once for its count.
  useEffect(() => {
    if (!isOpen || storeIndex) return;
    let isActive = true;
    invoke<LibraryIndex>(Invokes.GetLibraryIndexPhotos)
      .then((loaded) => isActive && setOwnIndex(loaded))
      .catch((error) => console.error('Failed to load the library index:', error));
    return () => {
      isActive = false;
    };
  }, [isOpen, storeIndex]);

  const rules = useMemo(() => cleanRules(draft), [draft]);
  const imageStacks = useSettingsStore((state) => state.appSettings?.imageStacks);
  const context = useMemo(
    () => (index ? libraryIndexContext(index.photos, albumTree, imageStacks) : null),
    [albumTree, imageStacks, index],
  );
  const matchCount = useMemo(
    () => (index && context ? matchRules(rules, index.photos, context).length : null),
    [context, index, rules],
  );

  const choices = useMemo<RuleChoices>(() => {
    const photos = index?.photos ?? [];
    const ratings = context?.imageRatings ?? {};
    const known = (field: MetadataField) =>
      listMetadataValues(photos, field, ratings)
        .map(({ value }) => value)
        .filter((value) => value !== UNKNOWN_VALUE);
    const aiTags = new Set(photos.flatMap((photo) => (photo.tags || []).filter(isAiTag)));
    return {
      suggestions: {
        [RuleField.Camera]: known(MetadataField.Camera),
        [RuleField.Lens]: known(MetadataField.Lens),
        [RuleField.Keyword]: known(MetadataField.Keyword),
        [RuleField.LabelText]: known(MetadataField.Label).filter(
          (value) => value !== CUSTOM_LABEL_VALUE && !isColorLabelSlot(value),
        ),
        [RuleField.AiTag]: [...aiTags].sort((left, right) => left.localeCompare(right)),
        ...Object.fromEntries(IPTC_TEXT_FIELDS.map((field) => [field, known(field)])),
      },
      albums: listAlbums(albumTree),
      folders: listLibraryFolders(photos, rootPaths),
    };
  }, [albumTree, context, index, rootPaths]);

  const handleSave = useCallback(async () => {
    const trimmedName = name.trim();
    if (!editor || !trimmedName) return;
    const { smartAlbums } = useLibraryStore.getState();
    const next = editor.smartAlbumId
      ? smartAlbums.map((smartAlbum) =>
          smartAlbum.id === editor.smartAlbumId ? { ...smartAlbum, name: trimmedName, rules } : smartAlbum,
        )
      : [
          ...smartAlbums,
          {
            id: crypto.randomUUID(),
            name: trimmedName,
            ...(editor.parentId ? { parentId: editor.parentId } : {}),
            rules,
          },
        ];
    try {
      await saveSmartAlbums(next);
      onClose();
    } catch (err) {
      toast.error(t('modals.smartAlbum.saveFailed', { err }));
    }
  }, [editor, name, onClose, rules, t]);

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    onClose();
  };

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
        className={`bg-surface rounded-lg shadow-xl p-6 w-full max-w-3xl max-h-[85vh] flex flex-col transform transition-all duration-300 ease-out ${
          show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4'
        }`}
        onClick={(event) => event.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        <Text variant={TextVariants.title} className="mb-4">
          {editor?.smartAlbumId ? t('modals.smartAlbum.editTitle') : t('contextMenus.albums.newSmartAlbum')}
        </Text>
        <input
          autoFocus
          aria-label={t('modals.smartAlbum.name')}
          className={clsx(inputClass, 'w-full mb-4')}
          onChange={(event) => setName(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== 'Enter') return;
            event.preventDefault();
            void handleSave();
          }}
          placeholder={t('modals.smartAlbum.name')}
          type="text"
          value={name}
        />
        <div className="min-h-0 flex-1 overflow-y-auto pr-1">
          <RuleGroupEditor
            choices={choices}
            group={draft}
            isTopLevel
            onChange={(group) => setDraft({ ...draft, ...group })}
          />
        </div>
        <div className="flex items-center justify-between gap-3 mt-5">
          <Text color={TextColors.secondary} className="flex items-center gap-1.5">
            {matchCount !== null && t('modals.smartAlbum.matchCount', { count: matchCount })}
            {(!index || index.isScanning) && (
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
            <Button disabled={!name.trim()} onClick={() => void handleSave()}>
              {editor?.smartAlbumId ? t('modals.smartAlbum.save') : t('modals.createFolder.create')}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

interface RuleGroupEditorProps {
  choices: RuleChoices;
  group: LibraryRuleGroup;
  isTopLevel?: boolean;
  onChange(group: LibraryRuleGroup): void;
  onRemove?(): void;
  onAdd?(event: React.MouseEvent): void;
}

/** "Match all / any / none of the following" with its rows; a nested group has its own − and +. */
function RuleGroupEditor({ choices, group, isTopLevel = false, onChange, onRemove, onAdd }: RuleGroupEditorProps) {
  const { t } = useTranslation();
  const setNode = (index: number, node: LibraryRuleNode) =>
    onChange({ ...group, rules: group.rules.map((current, at) => (at === index ? node : current)) });
  // A nested group goes with its last row.
  const removeNode = (index: number) => {
    const rules = group.rules.filter((_, at) => at !== index);
    if (rules.length === 0 && onRemove) onRemove();
    else onChange({ ...group, rules });
  };
  // "+" adds a row after `index`; with Alt/Option a group of one row, as in Lightroom Classic.
  const addAfter = (index: number, event: React.MouseEvent) => {
    const added: LibraryRuleNode = event.altKey ? { match: 'all', rules: [newRule()] } : newRule();
    onChange({ ...group, rules: [...group.rules.slice(0, index + 1), added, ...group.rules.slice(index + 1)] });
  };

  return (
    <div className={clsx(!isTopLevel && 'rounded-md border border-border-color p-2')}>
      <div className="flex items-center gap-2 mb-2">
        <Text>{t('modals.smartAlbum.match')}</Text>
        <Dropdown
          className="w-24"
          onChange={(match: RuleMatch) => onChange({ ...group, match })}
          options={RULE_MATCHES.map((match) => ({ value: match, label: t(`modals.smartAlbum.matches.${match}`) }))}
          triggerClassName="bg-bg-primary"
          value={group.match}
        />
        <Text className="flex-1">
          {isTopLevel ? t('modals.smartAlbum.ofTheseRules') : t('modals.smartAlbum.ofTheseAreTrue')}
        </Text>
        {onRemove && onAdd && <RowButtons onAdd={onAdd} onRemove={onRemove} />}
        {isTopLevel && group.rules.length === 0 && <RowButtons onAdd={(event) => addAfter(-1, event)} />}
      </div>
      <div className={clsx('flex flex-col gap-2', !isTopLevel && 'pl-4')}>
        {group.rules.map((node, index) =>
          isRuleGroup(node) ? (
            <RuleGroupEditor
              choices={choices}
              group={node}
              key={index}
              onAdd={(event) => addAfter(index, event)}
              onChange={(next) => setNode(index, next)}
              onRemove={() => removeNode(index)}
            />
          ) : (
            <RuleRow
              choices={choices}
              key={index}
              onAdd={(event) => addAfter(index, event)}
              onChange={(next) => setNode(index, next)}
              onRemove={() => removeNode(index)}
              rule={node}
            />
          ),
        )}
      </div>
    </div>
  );
}

function RowButtons({ onAdd, onRemove }: { onAdd(event: React.MouseEvent): void; onRemove?(): void }) {
  const { t } = useTranslation();
  const buttonClass =
    'shrink-0 rounded-md p-1.5 text-text-secondary transition-colors hover:bg-bg-primary hover:text-text-primary';
  return (
    <div className="flex shrink-0 gap-1">
      {onRemove && (
        <button aria-label={t('modals.smartAlbum.removeRule')} className={buttonClass} onClick={onRemove} type="button">
          <Minus size={14} />
        </button>
      )}
      <button
        aria-label={t('modals.smartAlbum.addRule')}
        className={buttonClass}
        data-tooltip={t('modals.smartAlbum.addRuleTooltip')}
        onClick={onAdd}
        type="button"
      >
        <Plus size={14} />
      </button>
    </div>
  );
}

interface RuleRowProps {
  choices: RuleChoices;
  rule: LibraryRule;
  onChange(rule: LibraryRule): void;
  onRemove(): void;
  onAdd(event: React.MouseEvent): void;
}

function RuleRow({ choices, rule, onChange, onRemove, onAdd }: RuleRowProps) {
  const { t } = useTranslation();
  const { fieldLabel } = useMetadataFilterLabels();
  const labelOf = (field: RuleField) =>
    isMetadataField(field) ? fieldLabel(field) : t(`modals.smartAlbum.fields.${field}` as ParseKeys);

  return (
    <div className="flex items-center gap-2">
      <Dropdown
        className="w-40 shrink-0"
        onChange={(field: RuleField) => onChange(newRule(field))}
        options={RULE_FIELDS.map((field) => ({ value: field, label: labelOf(field) }))}
        triggerClassName="bg-bg-primary"
        value={rule.field}
      />
      <Dropdown
        className="w-40 shrink-0"
        onChange={(operator: RuleOperator) =>
          onChange({ ...rule, operator, values: valuesForOperator(rule, operator) })
        }
        options={RULE_FIELD_OPERATORS[rule.field].map((operator) => ({
          value: operator,
          label: t(`modals.smartAlbum.operators.${operator}`),
        }))}
        triggerClassName="bg-bg-primary"
        value={rule.operator}
      />
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <RuleValues choices={choices} onChange={(values) => onChange({ ...rule, values })} rule={rule} />
      </div>
      <RowButtons onAdd={onAdd} onRemove={onRemove} />
    </div>
  );
}

function RuleValues({
  choices,
  rule,
  onChange,
}: {
  choices: RuleChoices;
  rule: LibraryRule;
  onChange(values: string[]): void;
}) {
  const { t } = useTranslation();
  const { valueLabel } = useMetadataFilterLabels();
  const { colorName, slotName } = useColorLabels();
  const { field, operator, values } = rule;
  const [first = '', second = ''] = values;
  const isNumber = NUMBER_FIELDS.includes(field);
  const isDate = field === RuleField.Date;
  const valueInputType = isDate ? 'date' : 'text';

  if (operator === IsEmpty) return null;

  if (CHOICE_FIELDS.includes(field) || isRangeRow(field, operator)) {
    const metadataField = field as MetadataField;
    const options =
      field === RuleField.Rating
        ? operator === Is || operator === IsNot
          ? ['0', '1', '2', '3', '4', '5']
          : ['1', '2', '3', '4', '5']
        : field === RuleField.Flag
          ? IMAGE_FLAG_FILTER_OPTIONS
          : field === RuleField.Label
            ? [...COLOR_LABEL_SLOTS, CUSTOM_LABEL_VALUE, UNKNOWN_VALUE]
            : field === RuleField.FileType
              ? IMAGE_FILE_TYPES
              : field === RuleField.CopyrightStatus
                ? COPYRIGHT_STATUS_OPTIONS
                : listRanges(metadataField);
    // Is and Is not take one or more values; at least / at most one.
    const isMulti = operator === Is || operator === IsNot;
    const toggle = (option: string) => {
      if (!isMulti) return onChange([option]);
      const next = values.includes(option) ? values.filter((value) => value !== option) : [...values, option];
      onChange(next.length > 0 ? next : [option]);
    };
    // Label chips show the colour and its own name, so a rule reads the same under every set; the set's name is in
    // the tooltip. Custom gets the white swatch; No Label stays text.
    const isLabel = field === RuleField.Label;
    return (
      <div className="flex flex-wrap gap-1">
        {options.map((option) => {
          const slot = isLabel && isColorLabelSlot(option) ? option : null;
          const color = slot
            ? COLOR_LABELS[COLOR_LABEL_SLOTS.indexOf(slot)].color
            : isLabel && option === CUSTOM_LABEL_VALUE
              ? CUSTOM_LABEL_COLOR
              : null;
          return (
            <button
              className={clsx(
                'flex items-center gap-1.5 rounded-md px-2 py-1 text-xs transition-colors',
                values.includes(option)
                  ? 'bg-accent text-button-text'
                  : 'bg-bg-primary text-text-secondary hover:text-text-primary',
              )}
              data-tooltip={slot ? slotName(slot) : undefined}
              key={option}
              onClick={() => toggle(option)}
              type="button"
            >
              {color && <span className="w-2.5 h-2.5 rounded-full shrink-0" style={{ backgroundColor: color }} />}
              {slot ? colorName(slot) : valueLabel(metadataField, option)}
            </button>
          );
        })}
      </div>
    );
  }

  if (field === RuleField.Edited || field === RuleField.Stacked) {
    return (
      <Dropdown
        className="w-32"
        onChange={(value: string) => onChange([value])}
        options={[
          { value: 'true', label: t('modals.smartAlbum.yes') },
          { value: 'false', label: t('modals.smartAlbum.no') },
        ]}
        triggerClassName="bg-bg-primary"
        value={first}
      />
    );
  }

  if (field === RuleField.Album || (field === RuleField.Folder && operator === Is)) {
    const isFolder = field === RuleField.Folder;
    const options = isFolder ? choices.folders.map((folder) => ({ value: folder, label: folder })) : choices.albums;
    return (
      <Dropdown
        className="min-w-0 flex-1"
        onChange={(value: string) => onChange([value])}
        options={options}
        placeholder={t(isFolder ? 'modals.smartAlbum.pickFolder' : 'modals.smartAlbum.pickAlbum')}
        triggerClassName="bg-bg-primary"
        value={first || null}
        wrapLabels={isFolder}
      />
    );
  }

  if (operator === InLast) {
    return (
      <>
        <input
          aria-label={t('modals.smartAlbum.operators.inLast')}
          className={clsx(inputClass, 'w-20')}
          min={1}
          onChange={(event) => onChange([event.target.value, second])}
          type="number"
          value={first}
        />
        <Dropdown
          className="w-32"
          onChange={(unit: string) => onChange([first, unit])}
          options={DATE_UNITS.map((unit) => ({ value: unit, label: t(`modals.smartAlbum.units.${unit}`) }))}
          triggerClassName="bg-bg-primary"
          value={second}
        />
      </>
    );
  }

  if (operator === InRange) {
    const type = isNumber && field !== RuleField.Shutter ? 'number' : valueInputType;
    return (
      <>
        <input
          className={clsx(inputClass, 'w-0 flex-1')}
          onChange={(event) => onChange([event.target.value, second])}
          type={type}
          value={first}
        />
        <Text color={TextColors.secondary}>{t('modals.smartAlbum.rangeTo')}</Text>
        <input
          className={clsx(inputClass, 'w-0 flex-1')}
          onChange={(event) => onChange([first, event.target.value])}
          type={type}
          value={second}
        />
      </>
    );
  }

  if (operator === Before || operator === After || operator === AtLeast || operator === AtMost) {
    return (
      <input
        className={clsx(inputClass, 'w-0 flex-1')}
        onChange={(event) => onChange([event.target.value])}
        type={isNumber && field !== RuleField.Shutter ? 'number' : valueInputType}
        value={first}
      />
    );
  }

  // Typed values: one of several (comma-separated) or, for File Name and Folder, one text; known values are suggested.
  const isList = isListRow(rule);
  const isFolder = field === RuleField.Folder;
  const suggestions = choices.suggestions[field];
  const listId = suggestions ? `smart-album-${field}` : undefined;
  return (
    <>
      <input
        className={clsx(inputClass, 'w-0 flex-1')}
        data-tooltip={isFolder && first ? first : undefined}
        list={listId}
        onChange={(event) => onChange(isList ? event.target.value.split(',') : [event.target.value])}
        placeholder={t(
          isDate
            ? 'modals.smartAlbum.datePlaceholder'
            : isFolder
              ? 'modals.smartAlbum.folderPlaceholder'
              : isList
                ? 'modals.smartAlbum.listPlaceholder'
                : 'modals.smartAlbum.textPlaceholder',
        )}
        type="text"
        value={isList ? values.join(',') : first}
      />
      {suggestions && (
        <datalist id={listId}>
          {suggestions.map((value) => (
            <option key={value} value={value} />
          ))}
        </datalist>
      )}
    </>
  );
}
