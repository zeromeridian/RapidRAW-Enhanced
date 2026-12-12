import { invoke } from '@tauri-apps/api/core';
import type { TFunction } from 'i18next';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import { Invokes } from '../components/ui/AppProperties';
import { PublishPlan, PublishSettings, SftpServer, Status } from '../components/ui/ExportImportProperties';
import { refreshAlbumPublishStatus } from '../hooks/useAlbumPublishStatus';
import { useLibraryStore } from '../store/useLibraryStore';
import { useProcessStore } from '../store/useProcessStore';
import { askPublishQuestion, SftpAccess, usePublishStore } from '../store/usePublishStore';
import { removePhotosFromAlbum } from './albums';
import { errorText, NO_ACCESS, withSftpAccess } from './sftpAccess';

/**
 * Publish (Plan item 77, like LrC's publish services) for any album, wherever it is started: the Export panel, the
 * Publish bar above a published album's grid (Plan item 133) or the album right-click menu (Plan item 123). Its
 * questions and password prompts show in `PublishDialogs`; its progress is the export state's.
 */

/** How many file names a confirmation lists before "and N more". */
const LISTED_FILES = 8;

/** Reads the saved SFTP servers again (they name SFTP destinations). */
export const refreshSftpServers = async () => {
  try {
    usePublishStore.setState({ servers: await invoke<SftpServer[]>(Invokes.GetSftpServers) });
  } catch (error) {
    toast.error(String(error));
  }
};

/** Where an album publishes, as the panel and the bar name it: a folder, or "server: folder". */
export const publishDestinationLabel = (t: TFunction, settings: PublishSettings, servers: SftpServer[]) =>
  settings.sftp
    ? t('export.publish.sftp.destination', {
        server:
          servers.find((server) => server.id === settings.sftp?.serverId)?.name ??
          t('export.publish.sftp.missingServer'),
        folder: settings.sftp.folder || '~',
      })
    : settings.destination;

const fileList = (files: string[]) =>
  [
    ...files.slice(0, LISTED_FILES),
    ...(files.length > LISTED_FILES ? [i18n.t('export.publish.andMore', { count: files.length - LISTED_FILES })] : []),
  ].join('\n');

/** Runs a command that may connect to the album's SFTP server; `null` when the user stopped. */
const reachDestination = async <T>(
  settings: PublishSettings,
  command: (access: SftpAccess) => Promise<T>,
  access = NO_ACCESS,
) => {
  if (!settings.sftp) return { result: await command(NO_ACCESS), access: NO_ACCESS };
  const server = usePublishStore.getState().servers.find((known) => known.id === settings.sftp?.serverId);
  if (!server) throw new Error(i18n.t('export.publish.sftp.missingServer'));
  return withSftpAccess(server, command, access);
};

/** An album's publish settings (`null`: it does not publish), with the SFTP servers that name its destination. */
export const readPublishing = async (albumId: string) => {
  const settings = await invoke<PublishSettings | null>(Invokes.GetAlbumPublishing, { albumId });
  if (settings?.sftp) await refreshSftpServers();
  return settings;
};

/** Whether an export or a Publish runs, so no other Publish can start. */
export const isPublishBusy = () =>
  usePublishStore.getState().publishingAlbumId !== null ||
  [Status.Exporting, Status.Cancelling].includes(useProcessStore.getState().exportState.status);

/**
 * Publishes an album: writes its new and changed photos (every photo with `republishAll`), after asking about
 * files to delete and files in the way. Does nothing while another export or Publish runs.
 */
export async function publishAlbum(albumId: string, republishAll: boolean) {
  const t = i18n.t.bind(i18n);
  const { setExportState } = useProcessStore.getState();
  if (isPublishBusy()) return;
  const baseOriginFolders = useLibraryStore.getState().rootPaths;
  // Taken at once, so a second click does nothing while this run asks or works.
  usePublishStore.setState({ publishingAlbumId: albumId });
  let started = false;
  try {
    const settings = await readPublishing(albumId);
    if (!settings) return;
    // An SFTP album connects here, to find files in the way (and ask for a password once).
    const planned = await reachDestination(settings, (access) =>
      invoke<PublishPlan>(Invokes.PlanAlbumPublish, {
        albumId,
        baseOriginFolders,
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
      (await askPublishQuestion({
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
      (await askPublishQuestion({
        title: t('export.publish.conflictsTitle', { count: next.conflicts.length }),
        message: `${t('export.publish.conflictsMessage', { count: next.conflicts.length })}\n\n${fileList(next.conflicts)}`,
        confirmText: t('export.publish.replace'),
        cancelText: t('export.publish.skip'),
      }));
    const written = writes - (replaceConflicts ? 0 : next.conflicts.length);
    if (written > 0) {
      setExportState({ status: Status.Exporting, progress: { current: 0, total: written }, errorMessage: '' });
    }
    const result = await reachDestination(
      settings,
      (access) =>
        invoke(Invokes.PublishAlbum, {
          albumId,
          baseOriginFolders,
          republishAll,
          replaceConflicts,
          deleteFiles,
          ...access,
        }),
      planned.access,
    );
    // Once started, the run ends with `album-published`, which frees `publishingAlbumId`.
    started = result !== null;
    if (!started && written > 0) setExportState({ status: Status.Cancelled });
  } catch (error) {
    setExportState({ status: Status.Error, errorMessage: errorText(error) });
  } finally {
    if (!started) usePublishStore.setState({ publishingAlbumId: null });
  }
}

/** Stop Publishing…: after a confirmation the album is no longer published; its files stay where they are. */
export async function stopPublishing(albumId: string) {
  const t = i18n.t.bind(i18n);
  try {
    const settings = await readPublishing(albumId);
    if (!settings) return;
    const confirmed = await askPublishQuestion({
      title: t('export.publish.stopTitle'),
      message: t('export.publish.stopMessage', {
        folder: publishDestinationLabel(t, settings, usePublishStore.getState().servers),
      }),
      confirmText: t('export.publish.stop'),
      cancelText: t('modals.confirm.cancel'),
      confirmVariant: 'destructive',
    });
    if (!confirmed) return;
    await invoke(Invokes.SetAlbumPublishing, { albumId, settings: null });
    await refreshAlbumPublishStatus();
  } catch (error) {
    toast.error(String(error));
  }
}

/**
 * Lists a published album's photos whose original is missing (owner 2026-12-11: the album's grid cannot show them,
 * having no file) and offers to remove them from the album; the next Publish then offers to delete their files.
 */
export async function showMissingOriginals(albumId: string, missing: string[]) {
  const t = i18n.t.bind(i18n);
  // A virtual copy's original is the file that is missing.
  const originals = [...new Set(missing.map((path) => path.split('?vc=')[0]))];
  const remove = await askPublishQuestion({
    title: t('export.publish.missingTitle', { count: missing.length }),
    message: `${t('export.publish.missingMessage', { count: missing.length })}\n\n${fileList(originals)}`,
    confirmText: t('export.publish.removeMissing', { count: missing.length }),
    cancelText: t('export.publish.close'),
    confirmVariant: 'destructive',
  });
  if (!remove) return;
  try {
    await removePhotosFromAlbum(albumId, missing);
  } catch (error) {
    toast.error(String(error));
  }
}

/**
 * Mark as Up-to-Date (LrC, owner 2026-12-11): the open published album's modified photos among `paths` count as
 * published as they are now, without writing anything. A renamed photo still needs a Publish.
 */
export async function markPhotosUpToDate(albumId: string, paths: string[]) {
  const t = i18n.t.bind(i18n);
  try {
    const marked = await invoke<number>(Invokes.MarkAlbumPhotosUpToDate, {
      albumId,
      paths,
      baseOriginFolders: useLibraryStore.getState().rootPaths,
    });
    await refreshAlbumPublishStatus();
    if (marked > 0) toast.success(t('export.publish.markedUpToDate', { count: marked }));
    if (marked < paths.length) toast.info(t('export.publish.notMarkedUpToDate', { count: paths.length - marked }));
  } catch (error) {
    toast.error(String(error));
  }
}
