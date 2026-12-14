import type { ParseKeys } from 'i18next';
import { useTranslation } from 'react-i18next';
import Button from '../ui/Button';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Text from '../ui/Text';
import { DecomposeReport, DoesNotFit } from './Decompose';
import { Section } from './LayerPanels';
import { NOTE_CLASS, SECONDARY_BUTTON } from './styles';
import {
  acceptChangedLutBase,
  decomposeLutBase,
  importLutBase,
  isLutBaseUnusable,
  locateLutBase,
  removeLutBase,
  setLutBaseEmbedded,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { EXPORT_SIZES, type Project } from '../../utils/lutStudio/api';
import { TextColors, TextVariants } from '../../types/typography';

type Storage = 'link' | 'embed';

/** The size of an embedded `n³` cube in the project: base64 of float32 RGB, 12 bytes a point, 4/3 for base64. */
const embeddedMegabytes = (n: number) => (n * n * n * 16) / 1e6;

/**
 * The base cube: its file and size, linked or embedded, whether it is there and unchanged, and Turn into
 * sliders. Adapted from Huebend's base cube panel (`ui/src/App.tsx`, `SOURCE.md`) with ThisIsRAW's components
 * and strings.
 */
export default function BasePanel({ project }: { project: Project }) {
  const { t } = useTranslation();
  const status = useLutStudioStore((state) => state.baseStatus);
  const decomposition = useLutStudioStore((state) => state.decomposition);
  const isUnusable = isLutBaseUnusable(status);
  const isRunning = decomposition === 'running';
  const result = decomposition === 'running' ? null : decomposition;
  const isEmbedded = project.base.embedded != null;
  const size = status?.size ?? null;
  const exportSize = project.export.size;

  if (result?.kind === 'fits') return <DecomposeReport view={result} />;

  const embeddedSize = (() => {
    if (!size) return null;
    const mb = embeddedMegabytes(size);
    return mb < 1
      ? t('lutStudio.base.kilobytes', { value: Math.round(mb * 1000) })
      : t('lutStudio.base.megabytes', { value: mb.toFixed(1) });
  })();

  return (
    <div className="flex flex-col">
      <Text variant={TextVariants.heading} className="truncate">
        {t('lutStudio.base.title')}
      </Text>
      {isUnusable && status && (
        <div className={`flex flex-col gap-2 mt-2 ${NOTE_CLASS}`}>
          <Text variant={TextVariants.small} color={TextColors.error}>
            {status.message}
          </Text>
          {status.state === 'changed' ? (
            <Button className={SECONDARY_BUTTON} onClick={acceptChangedLutBase}>
              {t('lutStudio.base.useChanged')}
            </Button>
          ) : (
            <Button className={SECONDARY_BUTTON} onClick={locateLutBase}>
              {t('lutStudio.base.locate')}
            </Button>
          )}
        </div>
      )}
      <div className="grid grid-cols-2 gap-2 mt-2">
        <Button className={SECONDARY_BUTTON} onClick={importLutBase}>
          {t('lutStudio.base.replace')}
        </Button>
        <Button className={SECONDARY_BUTTON} onClick={removeLutBase}>
          {t('lutStudio.base.remove')}
        </Button>
      </div>

      <Section title={t('lutStudio.base.file')}>
        <Text variant={TextVariants.small} color={TextColors.primary} className="break-all">
          {project.base.path ?? t('lutStudio.base.noFile')}
        </Text>
        <Text variant={TextVariants.small}>
          {[
            size ? `${size}³` : t('lutStudio.base.sizeUnknown'),
            status?.title && t('lutStudio.base.cubeTitle', { title: status.title }),
          ]
            .filter(Boolean)
            .join(' · ')}
        </Text>
        {size && size !== exportSize && (exportSize - 1) % (size - 1) !== 0 && (
          <Text variant={TextVariants.small}>
            {t('lutStudio.base.resamples', { exportSize, size })}
            {(EXPORT_SIZES as ReadonlyArray<number>).includes(size) && ` ${t('lutStudio.base.keepExact', { size })}`}
          </Text>
        )}
      </Section>

      <Section title={t('lutStudio.base.stored')}>
        <SegmentedSwitch<Storage>
          value={isEmbedded ? 'embed' : 'link'}
          onChange={(storage) => setLutBaseEmbedded(storage === 'embed')}
          options={[
            // With no file to link, linking would drop the cube.
            { value: 'link', label: t('lutStudio.base.linked'), disabled: !project.base.path },
            { value: 'embed', label: t('lutStudio.base.embedded') },
          ]}
        />
        <Text variant={TextVariants.small}>
          {isEmbedded
            ? t(`lutStudio.base.embeddedHelp${embeddedSize ? 'Size' : ''}` as ParseKeys, { size: embeddedSize })
            : t('lutStudio.base.linkedHelp')}
        </Text>
      </Section>

      <Section title={t('lutStudio.decompose.title')}>
        <Text variant={TextVariants.small}>{t('lutStudio.decompose.help')}</Text>
        <Button onClick={decomposeLutBase} disabled={isRunning || isUnusable}>
          {t(
            isRunning
              ? 'lutStudio.decompose.running'
              : result?.kind === 'doesNotFit'
                ? 'lutStudio.decompose.again'
                : 'lutStudio.decompose.start',
          )}
        </Button>
        {isRunning && <Text variant={TextVariants.small}>{t('lutStudio.decompose.runningHelp')}</Text>}
        {result?.kind === 'doesNotFit' && <DoesNotFit view={result} />}
      </Section>

      <Text variant={TextVariants.small} className="mt-3">
        {t('lutStudio.base.order')}
      </Text>
    </div>
  );
}
