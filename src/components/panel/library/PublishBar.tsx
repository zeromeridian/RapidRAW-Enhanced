import { useEffect } from 'react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import PublishDestinationIcon from '../../ui/PublishDestinationIcon';
import Text from '../../ui/Text';
import { Status } from '../../ui/ExportImportProperties';
import { TextColors, TextVariants } from '../../../types/typography';
import { useLibraryStore } from '../../../store/useLibraryStore';
import { useProcessStore } from '../../../store/useProcessStore';
import { usePublishStore } from '../../../store/usePublishStore';
import { getOpenAlbumPublishStatus, openAlbumExport, publishStatusText } from '../../../utils/albums';
import { publishAlbum, publishDestinationLabel, refreshSftpServers } from '../../../utils/albumPublish';

const BAR_BUTTON = 'shrink-0 px-3 py-1 rounded-md transition-colors disabled:opacity-50 disabled:pointer-events-none';

/**
 * The bar above a published album's grid (Plan item 133, owner 2026-12-11), so opening the album shows its
 * publishing without opening Export: where it publishes, "3 waiting · 45 published", Publish N Photos, and
 * Settings…, which opens the Export panel on the album. Library only; the panel's Publish block shows the same facts.
 */
export default function PublishBar() {
  const { t } = useTranslation();
  const status = useLibraryStore((state) => getOpenAlbumPublishStatus(state));
  const servers = usePublishStore((state) => state.servers);
  const publishingAlbumId = usePublishStore((state) => state.publishingAlbumId);
  const { status: exportStatus, progress, isUploading } = useProcessStore((state) => state.exportState);

  const isSftp = Boolean(status?.settings.sftp);
  useEffect(() => {
    if (isSftp) void refreshSftpServers();
  }, [isSftp]);

  if (!status) return null;

  const { albumId, settings, plan } = status;
  const waiting = plan.new.length + plan.changed.length;
  // Files of photos that left the album also wait for a Publish (it asks before deleting them).
  const hasWork = waiting > 0 || plan.toDelete.length > 0;
  const isBusy = publishingAlbumId !== null || [Status.Exporting, Status.Cancelling].includes(exportStatus);
  const isPublishingHere = publishingAlbumId === albumId && exportStatus === Status.Exporting;
  const destination = publishDestinationLabel(t, settings, servers);

  return (
    <div className="shrink-0 flex items-center gap-3 border-b border-surface px-4 py-2 compact:px-3">
      <PublishDestinationIcon isSftp={isSftp} className="shrink-0 text-text-secondary" />
      <Text variant={TextVariants.small} className="min-w-0 max-w-[40%] truncate font-mono" title={destination}>
        {destination}
      </Text>
      <Text variant={TextVariants.small} color={TextColors.secondary} className="min-w-0 flex-1 truncate">
        {publishStatusText(t, plan)}
      </Text>
      <button
        className={clsx(BAR_BUTTON, 'bg-accent hover:bg-accent/90')}
        disabled={isBusy || !hasWork}
        onClick={() => void publishAlbum(albumId, false)}
        type="button"
      >
        <Text variant={TextVariants.small} color={TextColors.button}>
          {isPublishingHere
            ? t(isUploading ? 'export.publish.uploadingProgress' : 'export.publish.publishingProgress', {
                current: progress.current,
                total: progress.total,
              })
            : waiting > 0
              ? t('export.publish.publishCount', { count: waiting })
              : hasWork
                ? t('export.publish.publish')
                : t('export.publish.published')}
        </Text>
      </button>
      <button
        className={clsx(BAR_BUTTON, 'bg-surface hover:bg-card-active')}
        onClick={() => openAlbumExport(albumId)}
        type="button"
      >
        <Text variant={TextVariants.small}>{t('export.publish.settings')}</Text>
      </button>
    </div>
  );
}
