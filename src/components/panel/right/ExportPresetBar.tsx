import { useTranslation } from 'react-i18next';
import { AppSettings, Invokes } from '../../ui/AppProperties';
import { ExportPreset } from '../../ui/ExportImportProperties';
import Text from '../../ui/Text';
import NamedPresetBar from './NamedPresetBar';
import {
  ExportPanelSettings,
  LAST_USED_EXPORT_PRESET_ID,
  differsFromPreset,
  isBuiltInExportPreset,
  sanitizeExportPresets,
  useExportStore,
} from '../../../store/useExportStore';
import { TextVariants } from '../../../types/typography';

interface ExportPresetBarProps {
  appSettings: AppSettings | null;
  currentSettings: ExportPanelSettings;
  onApplyPreset(preset: ExportPreset): void;
  onSettingsChange(settings: AppSettings): void;
}

/**
 * The Export panel's presets on the shared `NamedPresetBar`; the presets the app ships with load but stay
 * unchanged, and the hidden last-used entry is kept out of the list.
 */
export default function ExportPresetBar({
  appSettings,
  currentSettings,
  onApplyPreset,
  onSettingsChange,
}: ExportPresetBarProps) {
  const { t } = useTranslation();
  // Shared by every Export panel, as the settings are.
  const selectedPresetId = useExportStore((state) => state.selectedPresetId);
  const setSelectedPresetId = useExportStore((state) => state.setSelectedPresetId);
  const allPresets = appSettings?.exportPresets ?? [];
  const presets = allPresets.filter((preset) => preset.id !== LAST_USED_EXPORT_PRESET_ID);
  const selected = presets.find((preset) => preset.id === selectedPresetId) ?? null;

  return (
    <div className="mb-8">
      <Text variant={TextVariants.heading} className="mb-2">
        {t('ui.exportPresets.heading')}
      </Text>
      <NamedPresetBar
        create={(name) => ({ ...currentSettings, id: crypto.randomUUID(), name })}
        exportCommand={Invokes.ExportExportPresets}
        importCommand={Invokes.ImportExportPresets}
        isDirty={!!selected && differsFromPreset(currentSettings, selected)}
        isReadOnly={isBuiltInExportPreset}
        labels={{
          placeholder: t('ui.exportPresets.placeholder'),
          save: t('ui.exportPresets.save'),
          saveTitle: t('ui.exportPresets.saveTitle'),
          renameTitle: t('ui.exportPresets.renameTitle'),
          deleteTitle: t('ui.exportPresets.deleteTitle'),
          deleteMessage: (name) => t('ui.exportPresets.deleteMessage', { name }),
          nameConflict: t('ui.exportPresets.nameConflict'),
          fileName: t('ui.exportPresets.fileName'),
          importNone: t('ui.exportPresets.importNone'),
          imported: (count) => t('ui.exportPresets.imported', { count }),
        }}
        onLoad={(preset) => {
          setSelectedPresetId(preset.id);
          onApplyPreset(preset);
        }}
        onPresetsChange={(next) => {
          if (!appSettings) return;
          const lastUsed = allPresets.filter((preset) => preset.id === LAST_USED_EXPORT_PRESET_ID);
          onSettingsChange({ ...appSettings, exportPresets: [...next, ...lastUsed] });
        }}
        onSaved={(preset) => setSelectedPresetId(preset.id)}
        presets={presets}
        sanitize={sanitizeExportPresets}
        selected={selected}
        update={(preset) => ({ ...preset, ...currentSettings })}
      />
    </div>
  );
}
