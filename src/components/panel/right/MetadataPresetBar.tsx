import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import Switch from '../../ui/Switch';
import Text from '../../ui/Text';
import { Invokes } from '../../ui/AppProperties';
import { TextVariants } from '../../../types/typography';
import NamedPresetBar from './NamedPresetBar';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { IPTC_GROUPS, IptcGroup } from '../../../utils/iptcFields';
import {
  DEFAULT_METADATA_PRESET_GROUPS,
  MetadataPreset,
  createMetadataPreset,
  holdsMetadataPreset,
  isMetadataPresetDirty,
  sanitizeMetadataPresets,
  updateMetadataPreset,
} from '../../../utils/metadataPresets';

interface MetadataPresetBarProps {
  /** The photo the panel shows. */
  path: string;
  /** Its EXIF: saved into a preset and compared with it. */
  exif: Record<string, unknown> | null | undefined;
  /** Writes a picked preset's fields to the photos the panel edits. */
  onApply(fields: Record<string, string>): void;
}

/**
 * Metadata presets (Plan item 148) at the top of the panel's IPTC section, on the shared `NamedPresetBar`, as in
 * Lightroom Classic: picking one writes its fields to the photos; saving keeps the shown photo's fields of the groups
 * picked in the save dialog. The bar shows the preset picked or saved on the shown photo (marked once its fields are
 * edited); on any other photo, the first preset whose filled-in fields it all holds.
 */
export default function MetadataPresetBar({ path, exif, onApply }: MetadataPresetBarProps) {
  const { t } = useTranslation();
  const appSettings = useSettingsStore((state) => state.appSettings);
  const handleSettingsChange = useSettingsStore((state) => state.handleSettingsChange);
  const [picked, setPicked] = useState<{ id: string; path: string } | null>(null);
  const [groups, setGroups] = useState<Array<IptcGroup>>(DEFAULT_METADATA_PRESET_GROUPS);

  const presets = useMemo(() => sanitizeMetadataPresets(appSettings?.metadataPresets), [appSettings?.metadataPresets]);
  const pickedHere = picked?.path === path ? presets.find((preset) => preset.id === picked.id) : undefined;
  const selected = pickedHere ?? presets.find((preset) => holdsMetadataPreset(preset, exif)) ?? null;

  const handleLoad = (preset: MetadataPreset) => {
    setPicked({ id: preset.id, path });
    if (Object.keys(preset.fields).length > 0) onApply(preset.fields);
  };

  return (
    <NamedPresetBar
      canSave={groups.length > 0}
      create={(name) => createMetadataPreset(name, groups, exif)}
      exportCommand={Invokes.ExportMetadataPresets}
      importCommand={Invokes.ImportMetadataPresets}
      isDirty={!!selected && isMetadataPresetDirty(selected, exif)}
      labels={{
        placeholder: t('editor.metadata.presets.placeholder'),
        save: t('editor.metadata.presets.save'),
        saveTitle: t('editor.metadata.presets.saveTitle'),
        renameTitle: t('editor.metadata.presets.renameTitle'),
        deleteTitle: t('editor.metadata.presets.deleteTitle'),
        deleteMessage: (name) => t('editor.metadata.presets.deleteMessage', { name }),
        nameConflict: t('editor.metadata.presets.nameConflict'),
        fileName: t('editor.metadata.presets.fileName'),
        importNone: t('editor.metadata.presets.importNone'),
        imported: (count) => t('editor.metadata.presets.imported', { count }),
      }}
      onLoad={handleLoad}
      onPresetsChange={(next) => {
        if (appSettings) void handleSettingsChange({ ...appSettings, metadataPresets: next });
      }}
      onSaved={(preset) => setPicked({ id: preset.id, path })}
      presets={presets}
      sanitize={sanitizeMetadataPresets}
      saveOptions={
        <div className="flex flex-col gap-2">
          <Text variant={TextVariants.small}>{t('editor.metadata.presets.includeGroups')}</Text>
          {IPTC_GROUPS.map(({ group }) => (
            <Switch
              checked={groups.includes(group)}
              key={group}
              label={t(`editor.metadata.iptc.groups.${group}`)}
              onChange={(isIncluded) =>
                setGroups((current) =>
                  isIncluded ? [...current, group] : current.filter((included) => included !== group),
                )
              }
            />
          ))}
        </div>
      }
      selected={selected}
      update={(preset) => updateMetadataPreset(preset, exif)}
    />
  );
}
