import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import { Album, Invokes } from '../components/ui/AppProperties';
import {
  ExportSettings,
  ExportState,
  PublishPlan,
  PublishSettings,
  SftpDestination,
  SftpServer,
  Status,
} from '../components/ui/ExportImportProperties';
import { pickExportSettings, panelSettingsOfExport, useExportStore } from '../store/useExportStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { refreshAlbumPublishStatus } from './useAlbumPublishStatus';
import { errorText, NO_ACCESS, SftpAccess, useSftpAccess } from './useSftpAccess';

/** How many file names a confirmation lists before "and N more". */
const LISTED_FILES = 8;

/** A question a Publish asks before it writes or deletes anything. */
export interface PublishQuestion {
  title: string;
  message: string;
  confirmText: string;
  cancelText: string;
  confirmVariant?: string;
  answer(confirmed: boolean): void;
}

interface UseAlbumPublishingOptions {
  /** The album of the export panel; `null` when it exports a selection (nothing to publish). */
  album: Album | null;
  rootPaths: string[];
  /** The panel's settings, as an album would publish with them. */
  currentSettings(): { exportSettings: ExportSettings; outputFormat: string };
  /** Whether the panel is shown: only then are its controls the published album's settings. */
  isShown: boolean;
  /** Whether the panel's settings can be published (a rendered format, valid values). */
  canSaveSettings: boolean;
  setExportState(state: Partial<ExportState>): void;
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
 * Publish (Plan item 77, like LrC's publish services): an album bound to a destination folder and
 * its own export settings. Publish writes only new and changed photos and, once confirmed,
 * deletes the files of photos that left the album; Republish All writes every photo again.
 * The album's setup and summary come from `useAlbumPublishStatus`, shared with the Library's sections.
 */
export function useAlbumPublishing({
  album,
  rootPaths,
  currentSettings,
  isShown,
  canSaveSettings,
  setExportState,
}: UseAlbumPublishingOptions) {
  const { t } = useTranslation();
  const albumId = album?.id ?? null;
  // The panel's album is the open album, or none for a selection export.
  const status = useLibraryStore((state) =>
    state.albumPublishStatus?.albumId === albumId ? state.albumPublishStatus : null,
  );
  const settings = status?.settings ?? null;
  const plan = status?.plan ?? null;
  // Kept after an answer, so the closing dialog still shows its text.
  const [question, setQuestion] = useState<PublishQuestion | null>(null);
  const [isAsking, setIsAsking] = useState(false);
  const [servers, setServers] = useState<SftpServer[]>([]);

  const isSftp = Boolean(settings?.sftp);
  const refreshServers = useCallback(async () => {
    try {
      setServers(await invoke<SftpServer[]>(Invokes.GetSftpServers));
    } catch (error) {
      toast.error(String(error));
    }
  }, []);

  useEffect(() => {
    if (isSftp) void refreshServers();
  }, [isSftp, refreshServers]);

  /** Reads the album's setup and summary again, and its SFTP servers (renamed or changed in the dialog). */
  const refresh = async () => {
    await refreshAlbumPublishStatus();
    if (isSftp) await refreshServers();
  };

  const ask = (request: Omit<PublishQuestion, 'answer'>) =>
    new Promise<boolean>((resolve) => {
      let answered = false;
      setIsAsking(true);
      setQuestion({
        ...request,
        answer: (confirmed) => {
          // The modal closes after a confirm too; the first answer counts.
          if (answered) return;
          answered = true;
          setIsAsking(false);
          resolve(confirmed);
        },
      });
    });

  const sftp = useSftpAccess(ask);
  const server = settings?.sftp ? (servers.find((known) => known.id === settings.sftp?.serverId) ?? null) : null;

  /** Where the album publishes, as the panel shows it. */
  const destinationLabel = settings?.sftp
    ? t('export.publish.sftp.destination', {
        server: server?.name ?? t('export.publish.sftp.missingServer'),
        folder: settings.sftp.folder || '~',
      })
    : (settings?.destination ?? '');

  const fileList = (files: Array<string>) =>
    [
      ...files.slice(0, LISTED_FILES),
      ...(files.length > LISTED_FILES ? [t('export.publish.andMore', { count: files.length - LISTED_FILES })] : []),
    ].join('\n');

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
    return () => clearTimeout(timer);
  }, [hasUnsavedSettings, panelSettingsKey]);

  const stopPublishing = async () => {
    const confirmed = await ask({
      title: t('export.publish.stopTitle'),
      message: t('export.publish.stopMessage', { folder: destinationLabel }),
      confirmText: t('export.publish.stop'),
      cancelText: t('modals.confirm.cancel'),
      confirmVariant: 'destructive',
    });
    if (!confirmed) return;
    try {
      await invoke(Invokes.SetAlbumPublishing, { albumId, settings: null });
      await refresh();
    } catch (error) {
      toast.error(String(error));
    }
  };

  /** Runs a command that may connect to the album's SFTP server; `null` when the user stopped. */
  const reachDestination = async <T>(command: (access: SftpAccess) => Promise<T>, access = NO_ACCESS) => {
    if (!settings?.sftp) return { result: await command(NO_ACCESS), access: NO_ACCESS };
    if (!server) throw new Error(t('export.publish.sftp.missingServer'));
    return sftp.withAccess(server, command, access);
  };

  const publish = async (republishAll: boolean) => {
    try {
      // A change made just before is saved first, so Publish writes with what the panel shows.
      if (hasUnsavedSettings) await saveSettings();
      // An SFTP album connects here, to find files in the way (and ask for a password once).
      const planned = await reachDestination((access) =>
        invoke<PublishPlan>(Invokes.PlanAlbumPublish, {
          albumId,
          baseOriginFolders: rootPaths,
          republishAll,
          checkDestination: true,
          ...access,
        }),
      );
      if (!planned) return;
      const next = planned.result;
      const writes = next.new.length + next.changed.length;
      if (writes === 0 && next.toDelete.length === 0) {
        toast.info(t('export.publish.upToDate'));
        void refreshAlbumPublishStatus();
        return;
      }
      const deleteFiles =
        next.toDelete.length > 0 &&
        (await ask({
          title: t('export.publish.deleteTitle', { count: next.toDelete.length }),
          message: `${t('export.publish.deleteMessage', { count: next.toDelete.length })}\n\n${fileList(next.toDelete)}`,
          confirmText: t('export.publish.delete'),
          cancelText: t('export.publish.keep'),
          confirmVariant: 'destructive',
        }))
          ? next.toDelete
          : [];
      const replaceConflicts =
        next.conflicts.length > 0 &&
        (await ask({
          title: t('export.publish.conflictsTitle', { count: next.conflicts.length }),
          message: `${t('export.publish.conflictsMessage', { count: next.conflicts.length })}\n\n${fileList(next.conflicts)}`,
          confirmText: t('export.publish.replace'),
          cancelText: t('export.publish.skip'),
        }));
      const written = writes - (replaceConflicts ? 0 : next.conflicts.length);
      if (written > 0) {
        setExportState({ status: Status.Exporting, progress: { current: 0, total: written }, errorMessage: '' });
      }
      const started = await reachDestination(
        (access) =>
          invoke(Invokes.PublishAlbum, {
            albumId,
            baseOriginFolders: rootPaths,
            republishAll,
            replaceConflicts,
            deleteFiles,
            ...access,
          }),
        planned.access,
      );
      if (!started && written > 0) setExportState({ status: Status.Cancelled });
    } catch (error) {
      setExportState({ status: Status.Error, errorMessage: errorText(error) });
    }
  };

  return {
    settings,
    plan,
    question,
    isAsking,
    ask,
    sftp,
    destinationLabel,
    refresh,
    publish,
    chooseDestination,
    chooseSftpDestination,
    stopPublishing,
  };
}
