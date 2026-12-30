import { useEffect, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import { Album, Invokes } from '../components/ui/AppProperties';
import { ExportSettings, PublishSettings, SftpDestination } from '../components/ui/ExportImportProperties';
import { pickExportSettings, panelSettingsOfExport, useExportStore } from '../store/useExportStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { usePublishStore } from '../store/usePublishStore';
import { publishAlbum, publishDestinationLabel, refreshSftpServers, stopPublishing } from '../utils/albumPublish';
import { registerPendingSave } from '../utils/pendingSaves';
import { refreshAlbumPublishStatus } from './useAlbumPublishStatus';

interface UseAlbumPublishingOptions {
  /** The album of the export panel; `null` when it exports a selection (nothing to publish). */
  album: Album | null;
  /** The panel's settings, as an album would publish with them. */
  currentSettings(): { exportSettings: ExportSettings; outputFormat: string };
  /** Whether the panel is shown: only then are its controls the published album's settings. */
  isShown: boolean;
  /** Whether the panel's settings can be published (a rendered format, valid values). */
  canSaveSettings: boolean;
}

/** How long the panel's settings stay unchanged before they are saved to the published album. */
const SETTINGS_SAVE_DELAY_MS = 500;

/** The part of an album's publish settings the panel shows, comparable between the panel and the album's record. */
const publishedSettingsKey = ({
  exportSettings,
  outputFormat,
}: Pick<PublishSettings, 'exportSettings' | 'outputFormat'>) =>
  JSON.stringify({
    ...panelSettingsOfExport(exportSettings, outputFormat),
    filenameTexts: exportSettings.filenameTexts ?? [],
    filenameSuffix: exportSettings.filenameSuffix ?? null,
  });

export type AlbumPublishing = ReturnType<typeof useAlbumPublishing>;

/**
 * The Export panel's side of Publish (Plan item 77, like LrC's publish services): an album bound to a destination
 * and its own export settings, set up and changed here. The album's setup and summary come from
 * `useAlbumPublishStatus`; Publish, Republish All and Stop Publishing run in `utils/albumPublish`, shared with the
 * Publish bar and the album right-click menu.
 */
export function useAlbumPublishing({ album, currentSettings, isShown, canSaveSettings }: UseAlbumPublishingOptions) {
  const { t } = useTranslation();
  const albumId = album?.id ?? null;
  // The panel's album is the open album, or none for a selection export.
  const status = useLibraryStore((state) =>
    state.albumPublishStatus?.albumId === albumId ? state.albumPublishStatus : null,
  );
  const settings = status?.settings ?? null;
  const plan = status?.plan ?? null;
  const servers = usePublishStore((state) => state.servers);

  const isSftp = Boolean(settings?.sftp);
  useEffect(() => {
    if (isSftp) void refreshSftpServers();
  }, [isSftp]);

  /** Reads the album's setup and summary again, and its SFTP servers (renamed or changed in the dialog). */
  const refresh = async () => {
    await refreshAlbumPublishStatus();
    if (isSftp) await refreshSftpServers();
  };

  /** Where the album publishes, as the panel shows it. */
  const destinationLabel = settings ? publishDestinationLabel(t, settings, servers) : '';

  const chooseFolder = async () =>
    (await open({
      title: t('export.publish.chooseFolderTitle', { album: album?.name }),
      directory: true,
      defaultPath: settings?.destination,
    })) as string | null;

  /** Saves where the album publishes (a folder, or an SFTP server's folder) with the panel's settings. */
  const savePublishing = async (destination: string | SftpDestination) => {
    const target = typeof destination === 'string' ? { destination } : { destination: '', sftp: destination };
    try {
      await invoke(Invokes.SetAlbumPublishing, { albumId, settings: { ...target, ...currentSettings() } });
      await refresh();
    } catch (error) {
      toast.error(String(error));
    }
  };

  /** Set Up Publishing… to a folder, or Change Folder… for an album published to one. */
  const chooseDestination = async () => {
    const destination = await chooseFolder();
    if (destination && destination !== settings?.destination) await savePublishing(destination);
  };

  /** The SFTP setup dialog's choice: the album publishes to that server's folder. */
  const chooseSftpDestination = async (destination: SftpDestination) => {
    const current = settings?.sftp;
    if (current?.serverId === destination.serverId && current.folder === destination.folder) return;
    await savePublishing(destination);
  };

  /** Saves the panel's settings as the album's, keeping where it publishes. */
  const saveSettings = async () => {
    if (settings) await savePublishing(settings.sftp ?? settings.destination);
  };

  // While the panel shows a published album, its controls are the album's own settings (Plan item 132): they are
  // loaded into the shared export settings, each change is saved to the album, and the panel's previous settings
  // come back once it closes or leaves the album (Develop's Export tab shares them).
  const shownAlbumId = isShown && settings ? albumId : null;
  useEffect(() => {
    if (!shownAlbumId) return;
    const exportStore = useExportStore.getState();
    const previous = {
      settings: pickExportSettings(exportStore),
      customTexts: exportStore.customTexts,
      selectedPresetId: exportStore.selectedPresetId,
    };
    const saved = useLibraryStore.getState().albumPublishStatus?.settings;
    if (saved) {
      exportStore.setExportSettings(panelSettingsOfExport(saved.exportSettings, saved.outputFormat));
      exportStore.setCustomTexts(saved.exportSettings.filenameTexts ?? null);
      exportStore.setSelectedPresetId('');
    }
    return () => {
      const { setExportSettings, setCustomTexts, setSelectedPresetId } = useExportStore.getState();
      setExportSettings(previous.settings);
      setCustomTexts(previous.customTexts);
      setSelectedPresetId(previous.selectedPresetId);
    };
  }, [shownAlbumId]);

  const panelSettingsKey = shownAlbumId && canSaveSettings ? publishedSettingsKey(currentSettings()) : null;
  const hasUnsavedSettings =
    panelSettingsKey !== null && settings !== null && panelSettingsKey !== publishedSettingsKey(settings);
  const saveSettingsRef = useRef(saveSettings);
  useEffect(() => {
    saveSettingsRef.current = saveSettings;
  });
  useEffect(() => {
    if (!hasUnsavedSettings) return;
    const timer = setTimeout(() => void saveSettingsRef.current(), SETTINGS_SAVE_DELAY_MS);
    const unregister = registerPendingSave(() => saveSettingsRef.current());
    return () => {
      clearTimeout(timer);
      unregister();
    };
  }, [hasUnsavedSettings, panelSettingsKey]);

  /** Publish from the panel: a change made just before is saved first, so Publish writes with what it shows. */
  const publish = async (republishAll: boolean) => {
    if (!albumId) return;
    if (hasUnsavedSettings) await saveSettings();
    await publishAlbum(albumId, republishAll);
  };

  return {
    albumId,
    settings,
    plan,
    destinationLabel,
    refresh,
    publish,
    stopPublishing: () => albumId && stopPublishing(albumId),
    chooseDestination,
    chooseSftpDestination,
  };
}
