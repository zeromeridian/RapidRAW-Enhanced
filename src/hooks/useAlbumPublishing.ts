import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import { Album, Invokes } from '../components/ui/AppProperties';
import {
  AlbumPublished,
  ExportSettings,
  ExportState,
  PublishPlan,
  PublishSettings,
  SftpDestination,
  SftpServer,
  Status,
} from '../components/ui/ExportImportProperties';
import { errorText, NO_ACCESS, SftpAccess, useSftpAccess } from './useSftpAccess';

/** How many file names a confirmation lists before "and N more". */
const LISTED_FILES = 8;

/** Rust `EDITS_SAVED_EVENT`: the photos of each batch of saved edits. */
const EDITS_SAVED_EVENT = 'edits-saved';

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
  setExportState(state: Partial<ExportState>): void;
}

export type AlbumPublishing = ReturnType<typeof useAlbumPublishing>;

/**
 * Publish (Plan item 77, like LrC's publish services): an album bound to a destination folder and
 * the panel's settings at setup. Publish writes only new and changed photos and, once confirmed,
 * deletes the files of photos that left the album; Republish All writes every photo again.
 */
export function useAlbumPublishing({ album, rootPaths, currentSettings, setExportState }: UseAlbumPublishingOptions) {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<PublishSettings | null>(null);
  const [plan, setPlan] = useState<PublishPlan | null>(null);
  // Kept after an answer, so the closing dialog still shows its text.
  const [question, setQuestion] = useState<PublishQuestion | null>(null);
  const [isAsking, setIsAsking] = useState(false);
  const [servers, setServers] = useState<SftpServer[]>([]);
  const refreshId = useRef(0);
  const albumId = album?.id ?? null;

  const refresh = useCallback(async () => {
    const id = ++refreshId.current;
    try {
      const published = albumId ? await invoke<PublishSettings | null>(Invokes.GetAlbumPublishing, { albumId }) : null;
      // The panel's summary: an SFTP album is not connected to for it.
      const nextPlan = published
        ? await invoke<PublishPlan>(Invokes.PlanAlbumPublish, {
            albumId,
            baseOriginFolders: rootPaths,
            republishAll: false,
            checkDestination: false,
            ...NO_ACCESS,
          })
        : null;
      const nextServers = published?.sftp ? await invoke<SftpServer[]>(Invokes.GetSftpServers) : null;
      if (id !== refreshId.current) return;
      setSettings(published);
      setPlan(nextPlan);
      if (nextServers) setServers(nextServers);
    } catch (error) {
      if (id === refreshId.current) toast.error(String(error));
    }
  }, [albumId, rootPaths]);

  useEffect(() => {
    void refresh();
  }, [refresh, album?.images]);

  useEffect(() => {
    if (!albumId) return;
    const unlisten = listen<AlbumPublished>('album-published', (event) => {
      if (event.payload.albumId === albumId) void refresh();
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, [albumId, refresh]);

  // An edit of one of the album's photos changes what Publish would write (the backend sends saves in batches).
  const albumPhotos = album?.images;
  const isPublished = settings !== null;
  useEffect(() => {
    if (!isPublished || !albumPhotos) return;
    const photos = new Set(albumPhotos);
    const unlisten = listen<string[]>(EDITS_SAVED_EVENT, (event) => {
      if (event.payload.some((path) => photos.has(path))) void refresh();
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, [albumPhotos, isPublished, refresh]);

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

  const adoptCurrentSettings = async () => {
    if (settings) await savePublishing(settings.sftp ?? settings.destination);
  };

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
        setPlan(next);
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
    adoptCurrentSettings,
    stopPublishing,
  };
}
