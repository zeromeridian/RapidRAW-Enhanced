// Turning a base cube into sliders: the report shown before the cube is replaced, and the values of the locked
// leftover layer. Adapted from Huebend's `ui/src/decompose.tsx` (`src-tauri/crates/lut_studio/SOURCE.md`):
// ThisIsRAW's components and strings, the words from the core's codes, and the leftover's name, opacity and
// delete in the inspector's head like every layer's. Every number comes from the core.

import type { ParseKeys } from 'i18next';
import { useTranslation } from 'react-i18next';
import Text from '../ui/Text';
import { BUTTON_CLASS, NOTE_CLASS, PRIMARY_BUTTON_CLASS } from './styles';
import { Readout } from './ToneRange';
import { applyLutDecomposition, keepLutBase } from '../../store/useLutStudioStore';
import type { DecomposeView, Difference, Layer, Project } from '../../utils/lutStudio/api';
import { leftoverSize, tiedTo } from '../../utils/lutStudio/model';
import { TextColors, TextVariants } from '../../types/typography';

type Fits = Extract<DecomposeView, { kind: 'fits' }>;

function Fact({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex justify-between gap-3 py-0.5">
      <Text as="span" variant={TextVariants.small}>
        {label}
      </Text>
      <span className="text-right">{children}</span>
    </div>
  );
}

const useDifference = () => {
  const { t } = useTranslation();
  return (difference: Difference) => t(`lutStudio.decompose.difference.${difference}` as ParseKeys);
};

/** Why a cube is kept as it is, in words or numbers. */
export function DoesNotFit({ view }: { view: Extract<DecomposeView, { kind: 'doesNotFit' }> }) {
  const { t } = useTranslation();
  return (
    <div className={NOTE_CLASS}>
      <Readout
        words={t('lutStudio.decompose.doesNotFit.words')}
        numbers={t('lutStudio.decompose.doesNotFit.numbers', {
          size: view.size,
          max: view.max.toFixed(2),
          limit: view.limit,
        })}
      />
    </div>
  );
}

/** What the sliders explain, before the cube is replaced; the preview shows the cube and the sliders alone. */
export function DecomposeReport({ view }: { view: Fits }) {
  const { t } = useTranslation();
  const difference = useDifference();
  const mean = view.grade_mean.toFixed(2);
  const max = view.grade_max.toFixed(1);
  const chain = view.chain_max.toFixed(2);
  return (
    <div className="flex flex-col gap-3">
      <Text variant={TextVariants.heading}>{t('lutStudio.decompose.ready')}</Text>
      <div className="flex flex-col gap-1">
        <Text variant={TextVariants.small}>{t('lutStudio.decompose.howMuch')}</Text>
        <div className="h-1.5 rounded-full bg-surface overflow-hidden">
          <div className="h-full bg-accent" style={{ width: `${Math.round(view.share * 100)}%` }} />
        </div>
        <Readout
          words={t(`lutStudio.decompose.explained.${view.explained}` as ParseKeys)}
          numbers={t('lutStudio.decompose.explainedNumbers', { mean, max, chain })}
          className="text-text-primary"
        />
      </div>
      <div>
        <Fact label={t('lutStudio.decompose.alone')}>
          <Readout
            words={t('lutStudio.decompose.onAverage', { difference: difference(view.alone) })}
            numbers={t('lutStudio.decompose.aloneNumbers', { mean, max })}
          />
        </Fact>
        <Fact label={t('lutStudio.decompose.withLeftover')}>
          <Readout words={difference(view.chain)} numbers={t('lutStudio.decompose.chainNumbers', { max: chain })} />
        </Fact>
        <Fact label={t('lutStudio.decompose.lattice')}>
          <Text as="span" variant={TextVariants.small}>{`${view.residual_size}³`}</Text>
        </Fact>
      </div>
      {view.nonlinear && (
        <Text variant={TextVariants.small} color={TextColors.error} className={NOTE_CLASS}>
          {t('lutStudio.decompose.nonlinear')}
        </Text>
      )}
      <Text variant={TextVariants.small}>{t('lutStudio.decompose.previewNote')}</Text>
      <div className="flex gap-1.5">
        <button type="button" autoFocus onClick={applyLutDecomposition} className={`grow ${PRIMARY_BUTTON_CLASS}`}>
          {t('lutStudio.decompose.replace')}
        </button>
        <button type="button" onClick={keepLutBase} className={BUTTON_CLASS}>
          {t('lutStudio.decompose.keep')}
        </button>
      </div>
    </div>
  );
}

/** A decomposed cube's leftover: what it is, the Grade it belongs to and its lattice. */
export function LeftoverValues({ project, layer }: { project: Project; layer: Layer }) {
  const { t } = useTranslation();
  const owner = tiedTo(project, layer);
  const size = leftoverSize(layer);
  return (
    <div className="flex flex-col gap-2 mt-3">
      <Text variant={TextVariants.small}>{t('lutStudio.leftover.about')}</Text>
      <div>
        <Fact label={t('lutStudio.leftover.tiedTo')}>
          <Text as="span" variant={TextVariants.small} color={TextColors.primary}>
            {owner ? owner.name || t('lutStudio.layers.unnamed') : t('lutStudio.leftover.missingOwner')}
          </Text>
        </Fact>
        <Fact label={t('lutStudio.decompose.lattice')}>
          <Text as="span" variant={TextVariants.small} color={TextColors.primary}>
            {size ? `${size}³` : t('lutStudio.leftover.unknownSize')}
          </Text>
        </Fact>
      </div>
      {!owner && (
        <Text variant={TextVariants.small} color={TextColors.error} className={NOTE_CLASS}>
          {t('lutStudio.leftover.ownerGone')}
        </Text>
      )}
      <Text variant={TextVariants.small}>{t('lutStudio.leftover.movesWith')}</Text>
    </div>
  );
}
