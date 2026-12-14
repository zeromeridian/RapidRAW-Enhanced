// Match References' panel, in the inspector's place: the group, Lock tone, Match and Cancel, then the report
// and the suggestion's actions. From Huebend's `MatchPanel`, `Report`, `Score` and `MatchStrip` in
// `ui/src/matching.tsx` (`SOURCE.md`), on ThisIsRAW's controls and worded with i18next; the core measures,
// fits and names, this only lays it out.

import { useEffect, useState } from 'react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import PhotoThumb from './PhotoThumb';
import { Section } from './LayerPanels';
import { Readout } from './ToneRange';
import { BUTTON_CLASS, NOTE_CLASS, PRIMARY_BUTTON_CLASS } from './styles';
import Input from '../ui/Input';
import Switch from '../ui/Switch';
import Text from '../ui/Text';
import {
  activeLutEdit,
  addLutMatchLayer,
  clearLutMatch,
  lutMatchGroups,
  matchLutReferences,
  pickPreviewPhotos,
  renameLutMatchGroup,
  setLutLockTone,
  shownMatchGroup,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { type MatchRow, type MatchView, type Photo, matchStrip } from '../../utils/lutStudio/api';
import { type ReadoutText, bandColour, matchScore, matchTime, tint, tone } from '../../utils/lutStudio/words';
import { TextColors, TextVariants } from '../../types/typography';

/** A row's label and its values as readouts. */
interface ReportLine {
  label: string;
  row: MatchRow<unknown>;
  target: ReadoutText;
  before: ReadoutText;
  after: ReadoutText;
}

function ReportTable({
  title,
  note,
  column,
  lines,
}: {
  title: string;
  note?: string;
  column: string;
  lines: ReportLine[];
}) {
  const { t } = useTranslation();
  const mode = useLutStudioStore((state) => state.readouts);
  if (lines.length === 0) return null;
  const head = (text: string) => (
    <Text as="span" variant={TextVariants.small}>
      {text}
    </Text>
  );
  return (
    <Section title={title} aside={mode === 'numbers' ? note : undefined}>
      <div className="grid grid-cols-[minmax(0,1.3fr)_repeat(3,minmax(0,1fr))] gap-x-2 gap-y-1 items-baseline">
        {head(column)}
        {head(t('lutStudio.match.column.references'))}
        {head(t('lutStudio.match.column.now'))}
        {head(t('lutStudio.match.column.after'))}
        {lines.map(({ label, row, target, before, after }) => {
          // A row the match left alone (tone when locked, all but tints without photos) is dimmed.
          const cell = row.fitted ? undefined : 'opacity-50';
          return (
            <div key={label} className="contents">
              <Text
                as="span"
                variant={TextVariants.small}
                color={TextColors.primary}
                className={clsx('truncate', cell)}
                data-tooltip={row.fitted ? undefined : t('lutStudio.match.notMatched')}
              >
                {label}
              </Text>
              <span className={cell} data-tooltip={row.low_confidence ? t('lutStudio.match.lowConfidence') : undefined}>
                <Readout {...target} />
                {row.low_confidence && (
                  <Text as="span" variant={TextVariants.small}>
                    {' ◐'}
                  </Text>
                )}
              </span>
              <span className={cell}>
                <Readout {...before} />
              </span>
              <span className={cell}>
                <Readout {...after} />
                {mode === 'words' && row.close !== null && (
                  <Text
                    as="span"
                    variant={TextVariants.small}
                    className={row.close ? 'text-green-400' : 'text-amber-400'}
                  >
                    {' '}
                    {t(row.close ? 'lutStudio.match.verdict.close' : 'lutStudio.match.verdict.stillOff')}
                  </Text>
                )}
              </span>
            </div>
          );
        })}
      </div>
    </Section>
  );
}

/** The difference to the references, before (grey) and after (accent), on a track from "matches" to "far off". */
function Score({ before, after }: { before: number; after: number }) {
  const { t } = useTranslation();
  const top = Math.max(2.4, before * 1.2, after * 1.2);
  const at = (v: number) => `${Math.min(100, (v / top) * 100)}%`;
  const [b, a] = [matchScore(before), matchScore(after)];
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-baseline justify-between gap-2">
        <Text variant={TextVariants.small}>{t('lutStudio.match.score.label')}</Text>
        <Readout
          words={t('lutStudio.match.score.change', { before: b.words, after: a.words })}
          numbers={t('lutStudio.match.score.change', { before: b.numbers, after: a.numbers })}
          className="text-text-primary"
        />
      </div>
      <div className="relative h-2 rounded-full bg-surface" aria-hidden="true">
        <div
          className="absolute top-0 h-full rounded-full bg-accent/40"
          style={{ left: at(after), width: `calc(${at(before)} - ${at(after)})` }}
        />
        <div
          className="absolute top-1/2 w-2.5 h-2.5 -mt-[5px] -ml-[5px] rounded-full bg-text-secondary"
          style={{ left: at(before) }}
        />
        <div
          className="absolute top-1/2 w-2.5 h-2.5 -mt-[5px] -ml-[5px] rounded-full bg-accent"
          style={{ left: at(after) }}
        />
      </div>
      <div className="flex justify-between">
        <Text variant={TextVariants.small}>{t('lutStudio.match.score.matches')}</Text>
        <Text variant={TextVariants.small}>{t('lutStudio.match.score.farOff')}</Text>
      </div>
    </div>
  );
}

/** Each preview photo now and with the suggestion, rendered once per match, until the suggestion is added. */
function MatchStrip({ view }: { view: MatchView }) {
  const { t } = useTranslation();
  const [pairs, setPairs] = useState<[Photo, Photo][]>([]);
  useEffect(() => {
    const { project } = useLutStudioStore.getState();
    if (!project) return;
    let isActive = true;
    matchStrip(project, view.params, activeLutEdit()).then(
      (loaded) => isActive && setPairs(loaded),
      (err) => console.error('Failed to render the match strip:', err),
    );
    return () => {
      isActive = false;
    };
  }, [view]);
  if (pairs.length === 0) return null;
  return (
    <Section title={t('lutStudio.match.strip')} aside={t('lutStudio.match.stripNote')}>
      <div className="flex flex-col gap-1.5">
        {pairs.map(([now, then], i) => (
          <div key={i} className="grid grid-cols-2 gap-1.5">
            <PhotoThumb
              photo={now}
              width={200}
              height={133}
              fit="contain"
              className="w-full rounded-sm bg-bg-primary"
            />
            <PhotoThumb
              photo={then}
              width={200}
              height={133}
              fit="contain"
              className="w-full rounded-sm bg-bg-primary"
            />
          </div>
        ))}
      </div>
    </Section>
  );
}

function MatchResult({ view }: { view: MatchView }) {
  const { t } = useTranslation();
  const lockTone = useLutStudioStore((state) => state.lockTone);
  const isAdded = useLutStudioStore((state) => state.isMatchAdded);
  const { tints, bands, overall } = view.report;
  const all: MatchRow<unknown>[] = [...tints, ...bands, ...overall];
  const stills = t('lutStudio.match.stills', { count: view.references });
  const time = matchTime(view.millis);
  const summary = (when: string) =>
    view.photos
      ? t('lutStudio.match.summaryWithPhotos', {
          stills,
          photos: t('lutStudio.match.photos', { count: view.photos }),
          time: when,
        })
      : t('lutStudio.match.summary', { stills, time: when });

  return (
    <div className="flex flex-col gap-2">
      {view.neutral_source && (
        <div className={clsx(NOTE_CLASS, 'flex flex-col gap-1.5')}>
          <Text variant={TextVariants.small} className="text-amber-400">
            {t('lutStudio.match.neutralSource')}
          </Text>
          <button type="button" onClick={pickPreviewPhotos} className={clsx(BUTTON_CLASS, 'self-start')}>
            {t('lutStudio.photos.add')}
          </button>
        </div>
      )}
      {view.skipped.length > 0 && (
        <Text variant={TextVariants.small} className={clsx(NOTE_CLASS, 'text-amber-400')}>
          {t('lutStudio.match.skipped', { names: view.skipped.join(', ') })}
        </Text>
      )}
      <Score before={view.score_before} after={view.score_after} />
      <ReportTable
        title={t('lutStudio.match.report.tints')}
        column={t('lutStudio.match.column.zone')}
        lines={tints.map((row) => ({
          label: t(`lutStudio.match.zone.${row.label}` as 'lutStudio.match.zone.shadows'),
          row,
          target: tint(row.target),
          before: tint(row.before),
          after: tint(row.after),
        }))}
      />
      <ReportTable
        title={t('lutStudio.match.report.bands')}
        note={t('lutStudio.match.report.bandsNote')}
        column={t('lutStudio.match.column.band')}
        lines={bands.map((row) => ({
          label: t(`lutStudio.match.bandName.${row.label}` as 'lutStudio.match.bandName.red'),
          row,
          target: bandColour(row.label, row.target),
          before: bandColour(row.label, row.before),
          after: bandColour(row.label, row.after),
        }))}
      />
      <ReportTable
        title={t('lutStudio.match.report.overall')}
        column={t('lutStudio.match.column.measure')}
        lines={overall.map((row) => ({
          label: t(`lutStudio.match.measure.${row.label}` as 'lutStudio.match.measure.black'),
          row,
          target: tone(row.label, row.target),
          before: tone(row.label, row.before),
          after: tone(row.label, row.after),
        }))}
      />
      <Text variant={TextVariants.small}>
        {all.some((row) => row.low_confidence) && `◐ ${t('lutStudio.match.lowConfidenceNote')} `}
        {t(lockTone ? 'lutStudio.match.toneLocked' : 'lutStudio.match.toneLeast')}
      </Text>
      <Readout words={summary(time.words)} numbers={summary(time.numbers)} />
      <div className="flex gap-2">
        <button
          type="button"
          disabled={isAdded}
          onClick={addLutMatchLayer}
          className={clsx(PRIMARY_BUTTON_CLASS, 'grow')}
        >
          {t(isAdded ? 'lutStudio.match.added' : 'lutStudio.match.addLayer')}
        </button>
        <button type="button" onClick={clearLutMatch} className={BUTTON_CLASS}>
          {t(isAdded ? 'lutStudio.match.close' : 'lutStudio.match.discard')}
        </button>
      </div>
      {isAdded ? (
        <Text variant={TextVariants.small}>{t('lutStudio.match.addedNote')}</Text>
      ) : (
        <MatchStrip view={view} />
      )}
    </div>
  );
}

export default function MatchPanel() {
  const { t } = useTranslation();
  const group = useLutStudioStore(shownMatchGroup);
  const count = useLutStudioStore((state) => lutMatchGroups(state).find((g) => g.name === group)?.count ?? 0);
  const lockTone = useLutStudioStore((state) => state.lockTone);
  const match = useLutStudioStore((state) => state.match);
  const [name, setName] = useState(group);
  useEffect(() => setName(group), [group]);
  const isRunning = match === 'running';
  const result = match !== null && match !== 'running' ? match : null;

  const failure =
    result?.kind === 'noReferences'
      ? t('lutStudio.match.noReferences', { group })
      : result?.kind === 'unreadable'
        ? t('lutStudio.match.unreadable', { group, names: result.skipped.join(', ') })
        : result?.kind === 'clipped'
          ? t('lutStudio.match.clipped', { name: result.name })
          : null;

  return (
    <div className="flex flex-col gap-3 p-3 overflow-y-auto custom-scrollbar">
      <div className="flex items-center gap-2">
        <Input
          aria-label={t('lutStudio.match.groupName')}
          placeholder={t('lutStudio.match.groupName')}
          value={name}
          onChange={(event: React.ChangeEvent<HTMLInputElement>) => setName(event.target.value)}
          onBlur={() => (name.trim() ? renameLutMatchGroup(name) : setName(group))}
          onKeyDown={(event: React.KeyboardEvent<HTMLInputElement>) => {
            if (event.key === 'Enter') event.currentTarget.blur();
            if (event.key === 'Escape') setName(group);
          }}
          className="h-8"
        />
        <Text as="span" variant={TextVariants.small} className="shrink-0 px-1.5 py-0.5 rounded bg-surface">
          {t('lutStudio.match.stills', { count })}
        </Text>
      </div>
      <Switch
        label={t('lutStudio.match.lockTone')}
        tooltip={t('lutStudio.match.lockToneHelp')}
        checked={lockTone}
        onChange={setLutLockTone}
      />
      {isRunning ? (
        <div className="flex gap-2">
          <button type="button" disabled className={clsx(PRIMARY_BUTTON_CLASS, 'grow')}>
            {t('lutStudio.match.matching', { count })}
          </button>
          <button type="button" onClick={clearLutMatch} className={BUTTON_CLASS}>
            {t('lutStudio.match.cancel')}
          </button>
        </div>
      ) : (
        <button
          type="button"
          disabled={count === 0}
          onClick={() => void matchLutReferences()}
          className={result?.kind === 'matched' ? BUTTON_CLASS : PRIMARY_BUTTON_CLASS}
        >
          {t(result?.kind === 'matched' ? 'lutStudio.match.matchAgain' : 'lutStudio.match.match')}
        </button>
      )}
      {count === 0 && <Text variant={TextVariants.small}>{t('lutStudio.match.emptyGroup')}</Text>}
      {failure && (
        <Text variant={TextVariants.small} color={TextColors.error} className={NOTE_CLASS}>
          {failure}
        </Text>
      )}
      {result?.kind === 'matched' && <MatchResult view={result} />}
      {!result && !isRunning && <Text variant={TextVariants.small}>{t('lutStudio.match.intro')}</Text>}
    </div>
  );
}
