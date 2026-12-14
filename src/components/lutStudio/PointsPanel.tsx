// A points layer's controls: the points list and the selected point's sliders, reach and move used. Swatches
// and the reach limit come from the core (`lut_studio_point_info`). Adapted from Huebend's `PointsPanel` in
// `ui/src/points.tsx` (`SOURCE.md`), on ThisIsRAW's sliders, with i18next strings.

import { useEffect, useState } from 'react';
import clsx from 'clsx';
import type { ParseKeys } from 'i18next';
import { Eye, EyeOff, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import Button from '../ui/Button';
import Slider from '../ui/Slider';
import Text from '../ui/Text';
import { Section } from './LayerPanels';
import { NOTE_CLASS, SECONDARY_BUTTON } from './styles';
import { Readout } from './ToneRange';
import {
  TEST_CHART,
  deleteLutPoint,
  editLutPoint,
  pickLutPointAgain,
  sealLutHistory,
  selectLutPoint,
  shownLutPoint,
  shownPreviewPhoto,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { type Layer, type Point, type PointView, type Project, pointInfo } from '../../utils/lutStudio/api';
import { fileStem, pointSliders, pointsOf, setPointSlider } from '../../utils/lutStudio/model';
import { moveUsed, pointMove, reach } from '../../utils/lutStudio/words';
import { TextColors, TextVariants } from '../../types/typography';

/** The selected point's sliders, in slider units (Huebend's ranges and defaults). */
const SLIDERS = [
  { key: 'hue', min: -180, max: 180, defaultValue: 0, suffix: '°' },
  { key: 'colour', min: -100, max: 100, defaultValue: 0 },
  { key: 'light', min: -100, max: 100, defaultValue: 0 },
  { key: 'radius', min: 2, max: 50, defaultValue: 10 },
] as const;

/** The picked colour and its result, as the core computes them (blank until it has). */
function Swatches({ view, isBig }: { view: PointView | undefined; isBig?: boolean }) {
  const swatch = (colour: string | undefined) => (
    <span
      className={clsx(isBig ? 'w-6 h-6' : 'w-3.5 h-3.5', 'rounded-sm bg-surface')}
      style={colour ? { background: colour } : undefined}
    />
  );
  return (
    <span className="flex shrink-0 gap-0.5" aria-hidden="true">
      {swatch(view?.src_hex)}
      {swatch(view?.result_hex)}
    </span>
  );
}

/** The core's swatches and reach for every point, refreshed when the points change. */
function usePointViews(project: Project, layer: Layer) {
  const [views, setViews] = useState<PointView[] | null>(null);
  const key = JSON.stringify(pointsOf(layer));
  useEffect(() => {
    let isActive = true;
    pointInfo(project, layer.id)
      .then((next) => isActive && setViews(next))
      .catch((err) => console.error('Failed to describe the points:', err));
    return () => {
      isActive = false;
    };
    // Only the layer's points change what the core reports, not other edits of the project.
  }, [key, layer.id]);
  return views;
}

/** "Move used": how much of what the radius allows the move takes, with Set Radius when it is cut short. */
function MoveUsed({ index, view }: { index: number; view: PointView }) {
  const { t } = useTranslation();
  const isCapped = view.used > 1 + 1e-9;
  const pct = Math.round(Math.min(view.used, 1) * 100);
  const used = moveUsed(view.used);
  const fitting = Math.round(view.fitting_radius * 100);
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-baseline justify-between gap-2">
        <Text variant={TextVariants.small}>{t('lutStudio.points.used.title')}</Text>
        <Readout words={used.words} numbers={used.numbers} />
      </div>
      <div className="h-1.5 rounded-sm bg-surface overflow-hidden" aria-hidden="true">
        <div className={clsx('h-full', isCapped ? 'bg-amber-400' : 'bg-accent')} style={{ width: `${pct}%` }} />
      </div>
      {isCapped && (
        <div className={clsx(NOTE_CLASS, 'flex flex-col items-start gap-1.5')}>
          <Text variant={TextVariants.small} color={TextColors.primary}>
            {t('lutStudio.points.needsRadius')}
          </Text>
          <Button
            className={SECONDARY_BUTTON}
            onClick={() => editLutPoint(index, (point) => ({ ...point, radius: view.fitting_radius }))}
          >
            {t('lutStudio.points.setRadius', { radius: fitting })}
          </Button>
        </div>
      )}
    </div>
  );
}

function SelectedPoint({ index, point, view }: { index: number; point: Point; view: PointView | undefined }) {
  const { t } = useTranslation();
  const sliders = pointSliders(point);
  const pointReach = reach(sliders.radius * 2);
  return (
    <Section title={t('lutStudio.points.point', { number: index + 1 })}>
      <div className="flex items-center gap-2">
        <Swatches view={view} isBig />
        <div className="flex flex-col items-start min-w-0">
          {view && (
            <Text variant={TextVariants.small} className="tabular-nums">
              {t('lutStudio.points.picked', {
                rgb: t('lutStudio.colour.rgb', { r: view.src8[0], g: view.src8[1], b: view.src8[2] }),
              })}
            </Text>
          )}
          <button
            type="button"
            className="text-xs text-accent hover:underline"
            onClick={() => pickLutPointAgain(index)}
          >
            {t('lutStudio.points.pickAgain')}
          </button>
        </div>
      </div>
      {SLIDERS.map(({ key, min, max, defaultValue, ...rest }) => (
        <Slider
          key={key}
          label={t(`lutStudio.points.slider.${key}` as ParseKeys)}
          value={Math.round(sliders[key] * 10) / 10}
          defaultValue={defaultValue}
          min={min}
          max={max}
          step={1}
          suffix={'suffix' in rest ? rest.suffix : undefined}
          onChange={(event) =>
            editLutPoint(index, (q) => setPointSlider(q, key, Number(event.target.value)), `point:${index}:${key}`)
          }
          onDragStateChange={(isDragging) => {
            if (!isDragging) sealLutHistory();
          }}
        />
      ))}
      <Readout words={pointReach.words} numbers={pointReach.numbers} />
      {view && <MoveUsed index={index} view={view} />}
    </Section>
  );
}

/** A points layer's list of points and the selected point's controls. */
export default function PointsPanel({ project, layer }: { project: Project; layer: Layer }) {
  const { t } = useTranslation();
  const selected = useLutStudioStore(shownLutPoint);
  const shownImage = useLutStudioStore(shownPreviewPhoto);
  const points = pointsOf(layer);
  const views = usePointViews(project, layer);
  const photoName = (image: string) => (image === TEST_CHART ? t('lutStudio.points.testChart') : fileStem(image));

  return (
    <>
      <Section title={t('lutStudio.points.title')} aside={t('lutStudio.points.subtitle')}>
        {points.length === 0 ? (
          <div className="flex flex-col gap-1">
            <Text variant={TextVariants.small} color={TextColors.primary}>
              {t('lutStudio.points.none')}
            </Text>
            <Text variant={TextVariants.small}>{t('lutStudio.points.noneHelp')}</Text>
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {points.map((point, i) => {
              const move = pointMove(pointSliders(point));
              const isElsewhere = point.at !== undefined && point.at.image !== shownImage;
              const label = t('lutStudio.points.point', { number: i + 1 });
              return (
                <div
                  key={i}
                  className={clsx(
                    'flex items-center gap-1 rounded-md pr-1',
                    i === selected ? 'bg-card-active' : 'hover:bg-surface',
                  )}
                >
                  <button
                    type="button"
                    aria-pressed={i === selected}
                    onClick={() => selectLutPoint(i)}
                    className="flex flex-1 items-center gap-2 min-w-0 px-2 py-1 text-left"
                  >
                    <Text as="span" variant={TextVariants.small} className="w-4 shrink-0 tabular-nums">
                      {i + 1}
                    </Text>
                    <Swatches view={views?.[i]} />
                    <span className="flex flex-col min-w-0">
                      {point.enabled ? (
                        <Readout words={move.words} numbers={move.numbers} className="truncate" />
                      ) : (
                        <Text variant={TextVariants.small}>{t('lutStudio.inspector.off')}</Text>
                      )}
                      {isElsewhere && (
                        <Text variant={TextVariants.small} className="truncate">
                          {t('lutStudio.points.on', { photo: photoName(point.at!.image) })}
                        </Text>
                      )}
                    </span>
                  </button>
                  <button
                    type="button"
                    aria-pressed={point.enabled}
                    aria-label={t(point.enabled ? 'lutStudio.layers.turnOff' : 'lutStudio.layers.turnOn', {
                      name: label,
                    })}
                    data-tooltip={t(point.enabled ? 'lutStudio.layers.turnOff' : 'lutStudio.layers.turnOn', {
                      name: label,
                    })}
                    onClick={() => editLutPoint(i, (q) => ({ ...q, enabled: !q.enabled }))}
                    className="p-1 rounded text-text-secondary hover:text-text-primary"
                  >
                    {point.enabled ? <Eye size={14} /> : <EyeOff size={14} />}
                  </button>
                  <button
                    type="button"
                    aria-label={t('lutStudio.points.delete', { name: label })}
                    data-tooltip={t('lutStudio.points.delete', { name: label })}
                    onClick={() => deleteLutPoint(i)}
                    className="p-1 rounded text-text-secondary hover:text-text-primary"
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </Section>
      {selected !== null && <SelectedPoint index={selected} point={points[selected]} view={views?.[selected]} />}
    </>
  );
}
