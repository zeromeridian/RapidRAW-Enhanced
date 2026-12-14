// The Grade and TIR recipe layers' controls, adapted from Huebend's `ui/src/panels.tsx` (`SOURCE.md`), on
// TIR's own sliders. Ranges, steps and defaults are Huebend's (its docs/REFERENCE.md, "Grade" and "TIR
// recipe"); every default comes from the core (`lut_studio_layer_defaults`).

import { useState } from 'react';
import clsx from 'clsx';
import type { ParseKeys } from 'i18next';
import { ChevronDown, ChevronRight } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import CurveChannelPicker, { CURVE_CHANNEL_COLORS } from '../ui/CurveChannelPicker';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Slider from '../ui/Slider';
import Text from '../ui/Text';
import { CurveEditor, LutWheel } from './controls';
import { HEADING_CLASS } from './styles';
import { sealLutHistory, setLutParam } from '../../store/useLutStudioStore';
import { ActiveChannel } from '../../utils/adjustments';
import type { Layer, LayerDefaults } from '../../utils/lutStudio/api';
import { type Path, getIn, isDefault, param } from '../../utils/lutStudio/model';
import { TextVariants } from '../../types/typography';

export interface PanelProps {
  layer: Layer;
  defaults: LayerDefaults;
}

interface SliderOptions {
  step?: number;
  suffix?: string;
}

/** The layer's params as numbers, and a TIR slider for one of them; a drag is one undo step. */
function useParams({ layer, defaults }: PanelProps) {
  const own = defaults[layer.type as keyof LayerDefaults];
  const num = (path: Path) => Number(param(layer, defaults, path));
  const set = (path: Path, value: unknown) => setLutParam(defaults, layer.id, path, value);
  const slider = (label: string, path: Path, min: number, max: number, { step = 1, suffix }: SliderOptions = {}) => (
    <Slider
      key={path.join('.')}
      label={label}
      value={num(path)}
      defaultValue={Number(getIn(own, path))}
      min={min}
      max={max}
      step={step}
      suffix={suffix}
      onChange={(event) => set(path, Math.min(max, Math.max(min, Number(event.target.value))))}
      onDragStateChange={(isDragging) => {
        if (!isDragging) sealLutHistory();
      }}
    />
  );
  return { num, set, slider };
}

/** A section of a LUT Studio panel; its title is a TIR section heading, as Export's sections. */
export function Section({ title, aside, children }: { title: string; aside?: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-1.5 pt-3 mt-3 border-t border-surface">
      <div className="flex items-baseline justify-between gap-2">
        <Text variant={TextVariants.heading} className={HEADING_CLASS}>
          {title}
        </Text>
        {aside && <Text variant={TextVariants.small}>{aside}</Text>}
      </div>
      {children}
    </section>
  );
}

function Collapsible({ title, aside, children }: { title: string; aside?: string; children: React.ReactNode }) {
  const [isOpen, setIsOpen] = useState(false);
  const Chevron = isOpen ? ChevronDown : ChevronRight;
  return (
    <section className="flex flex-col gap-1.5 pt-3 mt-3 border-t border-surface">
      <button
        type="button"
        aria-expanded={isOpen}
        onClick={() => setIsOpen(!isOpen)}
        className="flex items-center justify-between gap-2 text-left"
      >
        <Text as="span" variant={TextVariants.heading} className={HEADING_CLASS}>
          {title}
        </Text>
        <span className="flex items-center gap-1">
          {aside && <Text variant={TextVariants.small}>{aside}</Text>}
          <Chevron size={14} className="text-text-secondary" />
        </span>
      </button>
      {isOpen && children}
    </section>
  );
}

/** The Grade's curves, with Develop's channel buttons and colours. */
function Curves(props: PanelProps) {
  const [channel, setChannel] = useState(ActiveChannel.Luma);
  const { set } = useParams(props);
  const points = param(props.layer, props.defaults, ['curves', channel]) as [number, number][];
  return (
    <div className="flex flex-col gap-1.5">
      <CurveChannelPicker
        value={channel}
        onChange={setChannel}
        isAdjusted={(c) => !isDefault(props.layer, props.defaults, ['curves', c])}
      />
      <CurveEditor
        points={points}
        colour={CURVE_CHANNEL_COLORS[channel]}
        onChange={(next) => set(['curves', channel], next)}
      />
    </div>
  );
}

const WHEELS = ['shadows', 'midtones', 'highlights'] as const;

/** The colour bands, centred on the OKLCh hues of these sRGB colours (REFERENCE.md "Grade"). */
const BANDS = [
  ['red', '#ff4d4d'],
  ['orange', '#ff9a3d'],
  ['yellow', '#ffe14d'],
  ['green', '#4dd66b'],
  ['aqua', '#4dd9e6'],
  ['blue', '#4d7dff'],
  ['purple', '#9a5cff'],
  ['magenta', '#ff4dd2'],
] as const;
type Band = (typeof BANDS)[number][0];

const PRIMARIES = ['red', 'green', 'blue'] as const;

export function GradePanel(props: PanelProps) {
  const { t } = useTranslation();
  const { num, set, slider } = useParams(props);
  const [band, setBand] = useState<Band>('red');
  const isBandChanged = (b: Band) => ['hue', 'saturation', 'lightness'].some((k) => num(['hsl', b, k]) !== 0);
  const isCalibrationChanged = PRIMARIES.some(
    (p) => num(['calibration', p, 'hue']) !== 0 || num(['calibration', p, 'saturation']) !== 0,
  );
  const wheelLabel = (zone: (typeof WHEELS)[number]) => t(`lutStudio.grade.${zone}` as ParseKeys);

  return (
    <div className="flex flex-col">
      <Section title={t('lutStudio.grade.wheels')} aside="OKLab">
        <div className="grid grid-cols-3 gap-2">
          {WHEELS.map((zone) => (
            <LutWheel
              key={zone}
              label={wheelLabel(zone)}
              hue={num(['wheels', zone, 'hue'])}
              strength={num(['wheels', zone, 'strength'])}
              onChange={(hue, strength) => set(['wheels', zone], { ...wheelOf(num, zone), hue, strength })}
              onReset={() => set(['wheels', zone], { ...wheelOf(num, zone), hue: 0, strength: 0 })}
            />
          ))}
        </div>
        {WHEELS.map((zone) =>
          slider(
            t('lutStudio.grade.zoneLightness', { zone: wheelLabel(zone) }),
            ['wheels', zone, 'lightness'],
            -100,
            100,
          ),
        )}
        {slider(t('lutStudio.grade.balance'), ['wheels', 'balance'], -100, 100)}
      </Section>

      <Section title={t('lutStudio.grade.tone')}>
        {slider(t('lutStudio.grade.contrast'), ['contrast'], -100, 100)}
        <Curves {...props} />
      </Section>

      <Section title={t('lutStudio.grade.bands')} aside="HSL">
        <div className="flex gap-1" role="group" aria-label={t('lutStudio.grade.bands')}>
          {BANDS.map(([key, colour]) => (
            <button
              key={key}
              type="button"
              aria-label={t(`lutStudio.grade.band.${key}` as ParseKeys)}
              aria-pressed={band === key}
              data-tooltip={t(`lutStudio.grade.band.${key}` as ParseKeys)}
              onClick={() => setBand(key)}
              className={clsx(
                'relative flex-1 h-5 rounded-sm transition-shadow',
                band === key ? 'ring-2 ring-text-primary ring-offset-1 ring-offset-bg-secondary' : 'opacity-80',
              )}
              style={{ background: colour }}
            >
              {isBandChanged(key) && (
                <span className="absolute -top-1 -right-1 w-2 h-2 rounded-full bg-text-primary border border-bg-secondary" />
              )}
            </button>
          ))}
        </div>
        {slider(t('lutStudio.grade.hue'), ['hsl', band, 'hue'], -100, 100)}
        {slider(t('lutStudio.grade.saturation'), ['hsl', band, 'saturation'], -100, 100)}
        {slider(t('lutStudio.grade.lightness'), ['hsl', band, 'lightness'], -100, 100)}
      </Section>

      <Section title={t('lutStudio.grade.saturation')}>
        {slider(t('lutStudio.grade.saturation'), ['saturation'], -100, 100)}
      </Section>

      <Collapsible
        title={t('lutStudio.grade.calibration')}
        aside={isCalibrationChanged ? t('lutStudio.grade.edited') : undefined}
      >
        {PRIMARIES.map((primary) => (
          <div key={primary} className="flex flex-col gap-1.5">
            <Text variant={TextVariants.label}>{t(`lutStudio.grade.primary.${primary}` as ParseKeys)}</Text>
            {slider(t('lutStudio.grade.hue'), ['calibration', primary, 'hue'], -100, 100)}
            {slider(t('lutStudio.grade.saturation'), ['calibration', primary, 'saturation'], -100, 100)}
          </div>
        ))}
      </Collapsible>
    </div>
  );
}

/** A wheel's three values, so moving the puck keeps its lightness. */
const wheelOf = (num: (path: Path) => number, zone: string) => ({
  hue: num(['wheels', zone, 'hue']),
  strength: num(['wheels', zone, 'strength']),
  lightness: num(['wheels', zone, 'lightness']),
});

const RGB = ['R', 'G', 'B'];

export function RecipePanel(props: PanelProps) {
  const { t } = useTranslation();
  const { slider, set } = useParams(props);
  const triple = (title: string, key: string, min: number, max: number, step: number) => (
    <Section title={title}>{RGB.map((c, i) => slider(c, [key, i], min, max, { step }))}</Section>
  );
  const isMonochrome = Boolean(param(props.layer, props.defaults, ['monochrome', 'enabled']));
  return (
    <div className="flex flex-col">
      <Text variant={TextVariants.small} className="mt-3">
        {t('lutStudio.recipe.note')}
      </Text>
      <Section title={t('lutStudio.recipe.light')}>
        {slider(t('lutStudio.recipe.exposure'), ['exposure'], -5, 5, { step: 0.01 })}
        {slider(t('lutStudio.grade.contrast'), ['contrast'], -100, 100)}
      </Section>
      {triple(t('lutStudio.recipe.gain'), 'gain', 0, 2, 0.01)}
      {triple(t('lutStudio.recipe.lift'), 'lift', -0.5, 0.5, 0.005)}
      {triple(t('lutStudio.recipe.gamma'), 'gamma', 0.2, 5, 0.01)}
      {triple(t('lutStudio.recipe.wheelGain'), 'wheelGain', 0, 2, 0.01)}
      <Section title={t('lutStudio.recipe.color')}>
        {slider(t('lutStudio.grade.saturation'), ['saturation'], -100, 100)}
      </Section>
      <Section title={t('lutStudio.recipe.splitTone')}>
        {slider(t('lutStudio.recipe.shadowHue'), ['splitTone', 'shadowHue'], 0, 360, { suffix: '°' })}
        {slider(t('lutStudio.recipe.shadowAmount'), ['splitTone', 'shadowStrength'], 0, 100)}
        {slider(t('lutStudio.recipe.highlightHue'), ['splitTone', 'highlightHue'], 0, 360, { suffix: '°' })}
        {slider(t('lutStudio.recipe.highlightAmount'), ['splitTone', 'highlightStrength'], 0, 100)}
        {slider(t('lutStudio.grade.balance'), ['splitTone', 'balance'], -100, 100)}
      </Section>
      <Section title={t('lutStudio.recipe.monochrome')}>
        <SegmentedSwitch
          value={isMonochrome ? 'on' : 'off'}
          onChange={(value) => set(['monochrome', 'enabled'], value === 'on')}
          options={[
            { value: 'off', label: t('lutStudio.inspector.off') },
            { value: 'on', label: t('lutStudio.inspector.on') },
          ]}
        />
        {isMonochrome &&
          RGB.map((c, i) =>
            slider(t('lutStudio.recipe.weight', { channel: c }), ['monochrome', 'mix', i], 0, 1, { step: 0.01 }),
          )}
      </Section>
      <Section title={t('lutStudio.recipe.curves')}>
        <Curves {...props} />
      </Section>
    </div>
  );
}
