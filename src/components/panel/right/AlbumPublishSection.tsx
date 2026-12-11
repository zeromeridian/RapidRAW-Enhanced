import { useEffect, useState } from 'react';
import type { MouseEvent } from 'react';
import { CircleStop, MoreHorizontal, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import SftpDestinationModal from '../../modals/SftpDestinationModal';
import PublishDestinationIcon from '../../ui/PublishDestinationIcon';
import Text from '../../ui/Text';
import { TextColors, TextVariants } from '../../../types/typography';
import type { AlbumPublishing } from '../../../hooks/useAlbumPublishing';
import { useContextMenu } from '../../../context/ContextMenuContext';
import { useUIStore } from '../../../store/useUIStore';
import { publishStatusText } from '../../../utils/albums';

interface AlbumPublishSectionProps {
  publishing: AlbumPublishing;
  isExporting: boolean;
  /** Why the panel's settings cannot be published (`null`: they can). */
  settingsProblem: string | null;
}

/**
 * The export panel's Publish block for an album, on top of the panel (Plan item 123): Set Up Publishing… (to a
 * folder or an SFTP server), or the published album's destination with Change…, its state ("3 waiting · 45
 * published") and a … menu with Republish All and Stop Publishing…. The panel's settings below are the published
 * album's own. Publish itself is the panel's main button.
 */
export default function AlbumPublishSection({ publishing, isExporting, settingsProblem }: AlbumPublishSectionProps) {
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  const { albumId, settings, plan } = publishing;
  // Set Up Publishing… asks where to: a folder or an SFTP server.
  const [isChoosingKind, setIsChoosingKind] = useState(false);
  const [isSftpDialogOpen, setIsSftpDialogOpen] = useState(false);

  // The album menu's Set Up Publishing… opens the panel on that choice.
  const publishSetupAlbumId = useUIStore((state) => state.publishSetupAlbumId);
  useEffect(() => {
    if (!albumId || publishSetupAlbumId !== albumId) return;
    useUIStore.getState().setUI({ publishSetupAlbumId: null });
    if (!settings) setIsChoosingKind(true);
  }, [albumId, publishSetupAlbumId, settings]);

  const sectionButton = (label: string, onClick: () => void, disabled = isExporting) => (
    <button
      className="shrink-0 px-2 py-1 rounded-md bg-surface hover:bg-card-active disabled:opacity-50"
      disabled={disabled}
      onClick={onClick}
    >
      <Text variant={TextVariants.small}>{label}</Text>
    </button>
  );

  const openMoreMenu = (event: MouseEvent<HTMLButtonElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    showContextMenu(rect.left, rect.bottom, [
      {
        label: t('export.publish.republishAll'),
        icon: RefreshCw,
        onClick: () => void publishing.publish(true),
      },
      {
        label: t('export.publish.stopPublishing'),
        icon: CircleStop,
        isDestructive: true,
        onClick: () => void publishing.stopPublishing(),
      },
    ]);
  };

  return (
    <>
      {settings ? (
        <div className="space-y-2">
          <div className="flex items-center gap-2">
            <PublishDestinationIcon isSftp={Boolean(settings.sftp)} className="shrink-0 text-text-secondary" />
            <Text
              variant={TextVariants.small}
              className="flex-1 min-w-0 truncate font-mono"
              title={publishing.destinationLabel}
            >
              {publishing.destinationLabel}
            </Text>
            {settings.sftp
              ? sectionButton(t('export.publish.sftp.changeServer'), () => setIsSftpDialogOpen(true))
              : sectionButton(t('export.publish.changeFolder'), () => void publishing.chooseDestination())}
            <button
              className="shrink-0 p-1 rounded-md bg-surface hover:bg-card-active disabled:opacity-50"
              data-tooltip={t('export.publish.more')}
              disabled={isExporting}
              onClick={openMoreMenu}
              type="button"
            >
              <MoreHorizontal size={16} />
            </button>
          </div>
          {plan && (
            <Text variant={TextVariants.small} color={TextColors.secondary}>
              {publishStatusText(t, plan)}
            </Text>
          )}
          <Text variant={TextVariants.small} color={TextColors.secondary}>
            {settingsProblem ?? t('export.publish.albumSettingsHint')}
          </Text>
        </div>
      ) : (
        <div className="space-y-2">
          <Text variant={TextVariants.small} color={TextColors.secondary}>
            {settingsProblem ?? (isChoosingKind ? t('export.publish.chooseKind') : t('export.publish.setUpHint'))}
          </Text>
          {isChoosingKind ? (
            <div className="flex flex-wrap gap-2">
              {sectionButton(t('export.publish.toFolder'), () => {
                setIsChoosingKind(false);
                void publishing.chooseDestination();
              })}
              {sectionButton(t('export.publish.toSftp'), () => {
                setIsChoosingKind(false);
                setIsSftpDialogOpen(true);
              })}
              {sectionButton(t('modals.confirm.cancel'), () => setIsChoosingKind(false))}
            </div>
          ) : (
            sectionButton(
              t('export.publish.setUp'),
              () => setIsChoosingKind(true),
              isExporting || settingsProblem !== null,
            )
          )}
        </div>
      )}
      <SftpDestinationModal
        isOpen={isSftpDialogOpen}
        initial={settings?.sftp ?? null}
        onChoose={(destination) => {
          setIsSftpDialogOpen(false);
          void publishing.chooseSftpDestination(destination);
        }}
        onClose={() => {
          setIsSftpDialogOpen(false);
          // A server renamed or changed in the dialog shows at once.
          void publishing.refresh();
        }}
      />
    </>
  );
}
