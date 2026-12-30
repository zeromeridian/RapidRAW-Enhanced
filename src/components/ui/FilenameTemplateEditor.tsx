import { useRef, useState } from 'react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import Text from './Text';
import { TextVariants } from '../../types/typography';
import { Invokes } from './AppProperties';
import NamedPresetBar from '../panel/right/NamedPresetBar';
import { useFilenameTemplates } from '../../hooks/useFilenameTemplates';
import {
  FILENAME_TOKEN_GROUPS,
  TemplateError,
  createFilenameTemplate,
  customTextSlots,
  isFilenameTemplateDirty,
  normalizeCustomTexts,
  sanitizeFilenameTemplates,
  shownFilenameTemplate,
  withTemplate,
} from '../../utils/filenameTemplates';

interface FilenameTemplateEditorProps {
  /** Keeps the label for screen readers only, where the section's heading already names the field. */
  hideLabel?: boolean;
  label: string;
  template: string;
  onTemplateChange(template: string): void;
  /** One per `{text}`, `{text2}`, `{text3}`. */
  customTexts: Array<string>;
  onCustomTextsChange(texts: Array<string>): void;
  /**
   * The saved template picked from the bar, when the caller keeps it (an Import Preset holds it);
   * without it the editor keeps its own.
   */
  selectedTemplateId?: string | null;
  onSelectedTemplateChange?(id: string | null): void;
  /** The template's problems, from a preview. */
  errors?: Array<TemplateError>;
  /** Group labels above their chips, for the narrow Export panel. */
  isNarrow?: boolean;
  autoFocus?: boolean;
  disabled?: boolean;
}

/**
 * The file-name template editor of rename, export and import (Lightroom's Filename Template
 * Editor): saved templates, the template field with its errors, grouped token chips, and a
 * Custom Text field for each of `{text}`, `{text2}`, `{text3}` the template uses.
 */
export default function FilenameTemplateEditor({
  hideLabel = false,
  label,
  template,
  onTemplateChange,
  customTexts,
  onCustomTextsChange,
  selectedTemplateId,
  onSelectedTemplateChange,
  errors,
  isNarrow = false,
  autoFocus = false,
  disabled = false,
}: FilenameTemplateEditorProps) {
  const { t } = useTranslation();
  const { templates, saveTemplates } = useFilenameTemplates();
  const [ownSelectedId, setOwnSelectedId] = useState<string | null>(null);
  const isSelectionKept = selectedTemplateId !== undefined;
  const selectedId = isSelectionKept ? selectedTemplateId : ownSelectedId;
  const setSelectedId = (id: string | null) =>
    isSelectionKept ? onSelectedTemplateChange?.(id) : setOwnSelectedId(id);
  const inputRef = useRef<HTMLInputElement>(null);
  const trimmed = template.trim();
  // Shown as changed once edited.
  const selected = shownFilenameTemplate(templates, selectedId, trimmed);

  const insertToken = (token: string) => {
    const input = inputRef.current;
    if (!input) return;
    const start = input.selectionStart ?? input.value.length;
    const end = input.selectionEnd ?? start;
    onTemplateChange(input.value.substring(0, start) + token + input.value.substring(end));
    setTimeout(() => {
      input.focus();
      input.setSelectionRange(start + token.length, start + token.length);
    }, 0);
  };

  const fieldClass =
    'w-full bg-bg-primary border border-surface rounded-md p-2 text-sm text-text-primary focus:ring-accent focus:border-accent disabled:opacity-50';

  return (
    <div className={clsx('space-y-4', disabled && 'pointer-events-none opacity-60')}>
      <NamedPresetBar
        create={(name) => createFilenameTemplate(name, trimmed, customTexts)}
        exportCommand={Invokes.ExportFilenameTemplates}
        importCommand={Invokes.ImportFilenameTemplates}
        isDirty={!!selected && isFilenameTemplateDirty(selected, trimmed, customTexts)}
        labels={{
          placeholder: t('modals.renameFile.templates.placeholder'),
          save: t('modals.renameFile.templates.save'),
          saveTitle: t('modals.renameFile.templates.saveTitle'),
          renameTitle: t('modals.renameFile.templates.renameTitle'),
          deleteTitle: t('modals.renameFile.templates.deleteTitle'),
          deleteMessage: (name) => t('modals.renameFile.templates.deleteMessage', { name }),
          nameConflict: t('modals.renameFile.templates.nameConflict'),
          fileName: t('modals.renameFile.templates.fileName'),
          importNone: t('modals.renameFile.templates.importNone'),
          imported: (count) => t('modals.renameFile.templates.imported', { count }),
        }}
        onLoad={(loaded) => {
          onTemplateChange(loaded.template);
          if (loaded.texts !== undefined) onCustomTextsChange(normalizeCustomTexts(loaded.texts));
          setSelectedId(loaded.id);
        }}
        onPresetsChange={saveTemplates}
        onSaved={(saved) => setSelectedId(saved.id)}
        presets={templates}
        sanitize={sanitizeFilenameTemplates}
        selected={selected}
        update={(preset) => withTemplate(preset, trimmed, customTexts)}
      />

      <div>
        {!hideLabel && (
          <Text variant={TextVariants.heading} className="block mb-2">
            {label}
          </Text>
        )}
        <input
          aria-label={label}
          autoFocus={autoFocus}
          className={clsx(fieldClass, 'font-mono')}
          disabled={disabled}
          onChange={(e) => onTemplateChange(e.target.value)}
          ref={inputRef}
          spellCheck={false}
          type="text"
          value={template}
        />
        {errors?.map((error) => (
          <Text key={`${error.position}-${error.kind}`} variant={TextVariants.small} className="mt-1 text-red-400">
            {t(`modals.renameFile.errors.${error.kind}`, { text: error.text, column: error.position + 1 })}
          </Text>
        ))}
      </div>

      <div className="space-y-2">
        {FILENAME_TOKEN_GROUPS.map((group) => (
          <div className={clsx('flex gap-2', isNarrow ? 'flex-col gap-1' : 'items-start')} key={group.id}>
            <Text variant={TextVariants.small} className={clsx('shrink-0', !isNarrow && 'w-20 pt-1')}>
              {t(`modals.renameFile.groups.${group.id}`)}
            </Text>
            <div className="flex flex-wrap gap-1.5">
              {group.tokens.map((token: string) => (
                <button
                  className="px-2 py-1 bg-bg-primary text-text-secondary text-xs font-mono rounded-md hover:bg-card-active transition-colors"
                  disabled={disabled}
                  key={token}
                  onClick={() => insertToken(token)}
                  type="button"
                >
                  {token}
                </button>
              ))}
            </div>
          </div>
        ))}
        <Text variant={TextVariants.small}>{t('modals.renameFile.filtersHint')}</Text>
      </div>

      {customTextSlots(trimmed).map((slot) => (
        <div key={slot}>
          <Text variant={TextVariants.heading} className="block mb-2">
            {slot === 0
              ? t('modals.renameFile.customText')
              : t('modals.renameFile.customTextNumbered', { number: slot + 1 })}
          </Text>
          <input
            className={fieldClass}
            disabled={disabled}
            onChange={(e) => {
              const next = normalizeCustomTexts(customTexts);
              next[slot] = e.target.value;
              onCustomTextsChange(next);
            }}
            type="text"
            value={customTexts[slot] ?? ''}
          />
        </div>
      ))}
    </div>
  );
}
