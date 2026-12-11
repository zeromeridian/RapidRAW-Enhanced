import { useTranslation } from 'react-i18next';
import Text from './Text';
import { PublishPlan } from './ExportImportProperties';
import { TextColors, TextVariants } from '../../types/typography';
import { showMissingOriginals } from '../../utils/albumPublish';

interface PublishStatusLineProps {
  albumId: string;
  plan: PublishPlan;
  className?: string;
}

/**
 * A published album's state in one line, "3 waiting · 45 published", plus files to delete and missing originals
 * when there are any. The Publish bar and the Export panel's Publish block show the same facts (Plan items 123,
 * 133); "N originals missing" lists those photos, which the album's grid cannot show.
 */
export default function PublishStatusLine({ albumId, plan, className }: PublishStatusLineProps) {
  const { t } = useTranslation();
  const facts = [
    t('export.publish.waiting', { count: plan.new.length + plan.changed.length }),
    t('export.publish.publishedCount', { count: plan.unchanged }),
    ...(plan.toDelete.length > 0 ? [t('export.publish.toDelete', { count: plan.toDelete.length })] : []),
  ];

  return (
    <Text variant={TextVariants.small} color={TextColors.secondary} className={className}>
      {facts.join(' · ')}
      {plan.missing.length > 0 && (
        <>
          {' · '}
          <button
            className="underline hover:text-text-primary"
            onClick={() => void showMissingOriginals(albumId, plan.missing)}
            type="button"
          >
            {t('export.publish.missingCount', { count: plan.missing.length })}
          </button>
        </>
      )}
    </Text>
  );
}
