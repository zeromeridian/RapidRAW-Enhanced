import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import { Invokes } from '../../ui/AppProperties';
import NamedPresetBar from '../right/NamedPresetBar';
import { useLibraryStore } from '../../../store/useLibraryStore';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { useUIStore } from '../../../store/useUIStore';
import {
  LibraryFilterPreset,
  LibraryFilterSetup,
  createLibraryFilterPreset,
  isLibraryFilterPresetDirty,
  libraryFilterPresetsFromSettings,
  sanitizeLibraryFilterPresets,
  updateLibraryFilterPreset,
} from '../../../utils/libraryFilterPresets';
import { shownMetadataColumns } from '../../../utils/metadataFilter';

/**
 * Saved Library filters (Plan item 70) in the Library header, on the shared `NamedPresetBar`: loading one sets the
 * Quick Filter, the metadata bar's picks and columns, and shows or hides the bar.
 */
export default function LibraryFilterPresetBar() {
  const { t } = useTranslation();
  const { filterCriteria, filterPresetId, setFilterCriteria, setLibrary } = useLibraryStore(
    useShallow((state) => ({
      filterCriteria: state.filterCriteria,
      filterPresetId: state.filterPresetId,
      setFilterCriteria: state.setFilterCriteria,
      setLibrary: state.setLibrary,
    })),
  );
  const isMetadataBarOpen = useUIStore((state) => Boolean(state.uiVisibility.metadataFilterBar));
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({ appSettings: state.appSettings, handleSettingsChange: state.handleSettingsChange })),
  );

  const presets = useMemo(
    () =>
      libraryFilterPresetsFromSettings(appSettings?.libraryFilterPresets, {
        filtersOff: t('library.filterPresets.defaults.filtersOff'),
        flagged: t('library.filterPresets.defaults.flagged'),
        rated: t('library.filterPresets.defaults.rated'),
        unrated: t('library.filterPresets.defaults.unrated'),
        edited: t('library.filterPresets.defaults.edited'),
        unedited: t('library.filterPresets.defaults.unedited'),
      }),
    [appSettings?.libraryFilterPresets, t],
  );
  const selected = presets.find((preset) => preset.id === filterPresetId) ?? null;
  const setup: LibraryFilterSetup = {
    filter: filterCriteria,
    metadataColumns: shownMetadataColumns(appSettings?.libraryFilterColumns),
    isMetadataBarOpen,
  };

  const handleLoad = (preset: LibraryFilterPreset) => {
    setFilterCriteria(() => preset.filter);
    setLibrary({ filterPresetId: preset.id });
    useUIStore
      .getState()
      .setUI((state) => ({ uiVisibility: { ...state.uiVisibility, metadataFilterBar: preset.isMetadataBarOpen } }));
    const columns = shownMetadataColumns(appSettings?.libraryFilterColumns);
    if (appSettings && columns.join() !== preset.metadataColumns.join()) {
      void handleSettingsChange({ ...appSettings, libraryFilterColumns: preset.metadataColumns });
    }
  };

  return (
    <div className="grow min-w-0">
      <NamedPresetBar
        create={(name) => createLibraryFilterPreset(name, setup)}
        exportCommand={Invokes.ExportLibraryFilterPresets}
        importCommand={Invokes.ImportLibraryFilterPresets}
        isDirty={!!selected && isLibraryFilterPresetDirty(selected, setup)}
        labels={{
          placeholder: t('library.filterPresets.placeholder'),
          save: t('library.filterPresets.save'),
          saveTitle: t('library.filterPresets.saveTitle'),
          renameTitle: t('library.filterPresets.renameTitle'),
          deleteTitle: t('library.filterPresets.deleteTitle'),
          deleteMessage: (name) => t('library.filterPresets.deleteMessage', { name }),
          nameConflict: t('library.filterPresets.nameConflict'),
          fileName: t('library.filterPresets.fileName'),
          importNone: t('library.filterPresets.importNone'),
          imported: (count) => t('library.filterPresets.imported', { count }),
        }}
        onLoad={handleLoad}
        onPresetsChange={(next) => {
          if (appSettings) void handleSettingsChange({ ...appSettings, libraryFilterPresets: next });
        }}
        onSaved={(preset) => setLibrary({ filterPresetId: preset.id })}
        presets={presets}
        sanitize={sanitizeLibraryFilterPresets}
        selected={selected}
        update={(preset) => updateLibraryFilterPreset(preset, setup)}
        variant="header"
      />
    </div>
  );
}
