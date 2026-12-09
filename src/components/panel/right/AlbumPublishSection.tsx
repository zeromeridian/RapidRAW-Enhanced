import { useTranslation } from 'react-i18next';
import ConfirmModal from '../../modals/ConfirmModal';
import Text from '../../ui/Text';
import { TextColors, TextVariants } from '../../../types/typography';
import type { AlbumPublishing } from '../../../hooks/useAlbumPublishing';

interface AlbumPublishSectionProps {
  publishing: AlbumPublishing;
  isExporting: boolean;
  /** Why the panel's settings cannot be published (`null`: they can). */
  settingsProblem: string | null;
}

/**
 * The export panel's Publish section for an album: Set Up Publishing…, or the published album's
 * folder, what a Publish would do, and Republish All and its settings. Publish itself is the
 * panel's main button.
 */
export default function AlbumPublishSection({ publishing, isExporting, settingsProblem }: AlbumPublishSectionProps) {
  const { t } = useTranslation();
  const { settings, plan, question, isAsking } = publishing;

  const sectionButton = (label: string, onClick: () => void, disabled = isExporting) => (
    <button
      className="px-2 py-1 rounded-md bg-surface hover:bg-card-active disabled:opacity-50"
      disabled={disabled}
      onClick={onClick}
    >
      <Text variant={TextVariants.small}>{label}</Text>
    </button>
  );

  const summary = plan
    ? plan.new.length + plan.changed.length + plan.toDelete.length === 0
      ? t('export.publish.upToDate')
      : t('export.publish.summary', {
          new: plan.new.length,
          changed: plan.changed.length,
          toDelete: plan.toDelete.length,
        })
    : '';

  return (
    <>
      {settings ? (
        <div className="space-y-2">
          <Text variant={TextVariants.small} className="truncate font-mono" title={settings.destination}>
            {settings.destination}
          </Text>
          <Text variant={TextVariants.small} color={TextColors.secondary}>
            {summary}
            {plan && plan.missing.length > 0 && ` ${t('export.publish.missing', { count: plan.missing.length })}`}
          </Text>
          <div className="flex flex-wrap gap-2">
            {sectionButton(t('export.publish.republishAll'), () => void publishing.publish(true))}
            {sectionButton(
              t('export.publish.useCurrentSettings'),
              () => void publishing.adoptCurrentSettings(),
              isExporting || settingsProblem !== null,
            )}
            {sectionButton(t('export.publish.changeFolder'), () => void publishing.chooseDestination())}
            {sectionButton(t('export.publish.stop'), () => void publishing.stopPublishing())}
          </div>
        </div>
      ) : (
        <div className="space-y-2">
          <Text variant={TextVariants.small} color={TextColors.secondary}>
            {settingsProblem ?? t('export.publish.setUpHint')}
          </Text>
          {sectionButton(
            t('export.publish.setUp'),
            () => void publishing.chooseDestination(),
            isExporting || settingsProblem !== null,
          )}
        </div>
      )}
      <ConfirmModal
        isOpen={isAsking}
        title={question?.title}
        message={question?.message}
        confirmText={question?.confirmText}
        cancelText={question?.cancelText}
        confirmVariant={question?.confirmVariant}
        onConfirm={() => question?.answer(true)}
        onClose={() => question?.answer(false)}
      />
    </>
  );
}
