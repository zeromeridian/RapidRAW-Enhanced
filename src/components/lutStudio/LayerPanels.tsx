// The Grade and TIR recipe layers' controls, adapted from Huebend's `ui/src/panels.tsx` (`SOURCE.md`), on
// TIR's own sliders. Ranges, steps and defaults are Huebend's (its docs/REFERENCE.md, "Grade" and "TIR
// recipe"); every default comes from the core (`lut_studio_layer_defaults`).

import { useState } from 'react';
import clsx from 'clsx';
import type { ParseKeys } from 'i18next';
import { ChevronDown, ChevronRight, RotateCcw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import CurveChannelPicker, { CURVE_CHANNEL_COLORS, curveTint } from '../ui/CurveChannelPicker';
import { ColorSwatch } from '../ui/ColorSwatch';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Slider from '../ui/Slider';
import Text from '../ui/Text';
import { CurveEditor, LutWheel } from './controls';
import { HEADING_CLASS } from './styles';
import { useContextMenu } from '../../context/ContextMenuContext';
import { editLutProject, sealLutHistory, setLutParam } from '../../store/useLutStudioStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import { ActiveChannel } from '../../utils/adjustments';
import type { Layer, LayerDefaults } from '../../utils/lutStudio/api';
import { type Path, getIn, isDefault, param, setParam } from '../../utils/lutStudio/model';
import { TextVariants } from '../../types/typography';

export interface PanelProps {
  layer: Layer;
  defaults: LayerDefaults;
}

interface SliderOptions {
  step?: number;
  suffix?: string;
  /** Develop's coloured track for the colour the slider changes (`styles.css`, e.g. `hue-slider-reds`). */
  trackClassName?: string;
  /** Shows and sets the param's opposite (a ThisIsRAW deviation; the stored value keeps Huebend's meaning). */
  inverted?: boolean;
}

/**
 * The layer's params as numbers, a TIR slider for one of them (a drag is one undo step), and whether a group of
 * params is changed, with its reset to the core's defaults as one undo step.
 */
function useParams({ layer, defaults }: PanelProps) {
  const own = defaults[layer.type as keyof LayerDefaults];
  const num = (path: Path) => Number(param(layer, defaults, path));
  const set = (path: Path, value: unknown) => setLutParam(defaults, layer.id, path, value);
  const isChanged = (paths: Path[]) => paths.some((path) => !isDefault(layer, defaults, path));
  const reset = (paths: Path[]) =>
    editLutProject((project) =>
      paths.reduce((next, path) => setParam(next, defaults, layer.id, path, getIn(own, path)), project),
    );
  const slider = (
    label: string,
    path: Path,
    min: number,
    max: number,
    { step = 1, suffix, trackClassName, inverted = false }: SliderOptions = {},
  ) => {
    // `0 - value` keeps an inverted 0 from showing as −0.
    const shown = (value: number) => (inverted ? 0 - value : value);
    return (
      <Slider
        key={path.join('.')}
        label={label}
        value={shown(num(path))}
        defaultValue={shown(Number(getIn(own, path)))}
        min={min}
        max={max}
        step={step}
        suffix={suffix}
        trackClassName={trackClassName}
        onChange={(event) => set(path, shown(Math.min(max, Math.max(min, Number(event.target.value)))))}
        onDragStateChange={(isDragging) => {
          if (!isDragging) sealLutHistory();
        }}
      />
    );
  };
  /** A section's reset: shown while any of `paths` is changed (Develop resets a section from its header). */
  const resetOf = (paths: Path[]) => (isChanged(paths) ? () => reset(paths) : undefined);
  return { num, set, slider, isChanged, reset, resetOf };
}

interface SectionProps {
  title: string;
  aside?: string;
  /** Resets the section's params; the reset button shows only while it is given. */
  onReset?(): void;
  children: React.ReactNode;
}

/** The reset button in a section's title row. */
function SectionReset({ title, onReset }: { title: string; onReset(): void }) {
  const { t } = useTranslation();
  return (
    <button
      type="button"
      onClick={(event) => {
        event.stopPropagation();
        onReset();
      }}
      className="p-0.5 rounded-sm text-text-secondary hover:text-text-primary hover:bg-surface"
      data-tooltip={t('editor.adjustments.actions.resetSectionSettings', { section: title })}
    >
      <RotateCcw size={13} />
    </button>
  );
}

/** A section of a LUT Studio panel; its title is a TIR section heading, as Export's sections. */
export function Section({ title, aside, onReset, children }: SectionProps) {
  return (
    <section className="flex flex-col gap-1.5 pt-3 mt-3 border-t border-surface">
      <div className="flex items-center justify-between gap-2 min-h-5">
        <Text variant={TextVariants.heading} className={HEADING_CLASS}>
          {title}
        </Text>
        <span className="flex items-center gap-1">
          {aside && <Text variant={TextVariants.small}>{aside}</Text>}
          {onReset && <SectionReset title={title} onReset={onReset} />}
        </span>
      </div>
      {children}
    </section>
  );
}

function Collapsible({ title, aside, onReset, children }: SectionProps) {
  const [isOpen, setIsOpen] = useState(false);
  const Chevron = isOpen ? ChevronDown : ChevronRight;
  return (
    <section className="flex flex-col gap-1.5 pt-3 mt-3 border-t border-surface">
      <div
        role="button"
        tabIndex={0}
        aria-expanded={isOpen}
        onClick={() => setIsOpen(!isOpen)}
        onKeyDown={(event) => {
          if (event.key !== 'Enter' && event.key !== ' ') return;
          event.preventDefault();
          setIsOpen(!isOpen);
        }}
        className="flex items-center justify-between gap-2 min-h-5 text-left cursor-pointer"
      >
        <Text as="span" variant={TextVariants.heading} className={HEADING_CLASS}>
          {title}
        </Text>
        <span className="flex items-center gap-1">
          {aside && <Text variant={TextVariants.small}>{aside}</Text>}
          {onReset && <SectionReset title={title} onReset={onReset} />}
          <Chevron size={14} className="text-text-secondary" />
        </span>
      </div>
      {isOpen && children}
    </section>
  );
}

const CURVE_CHANNELS = [ActiveChannel.Luma, ActiveChannel.Red, ActiveChannel.Green, ActiveChannel.Blue];

/**
 * The Grade's curves, with Develop's channel buttons and colours; right-click resets the shown curve or all four,
 * as on Develop's point curve.
 */
function Curves(props: PanelProps) {
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  const [channel, setChannel] = useState(ActiveChannel.Luma);
  const theme = useSettingsStore((state) => state.appSettings?.theme);
  const { set, isChanged, reset } = useParams(props);
  const points = param(props.layer, props.defaults, ['curves', channel]) as [number, number][];
  const pathOf = (c: ActiveChannel): Path => ['curves', c];
  const others = CURVE_CHANNELS.filter((c) => c !== channel).map(pathOf);

  const showResetMenu = (event: React.MouseEvent) => {
    event.preventDefault();
    const channelLabel = t(`adjustments.curves.channels.${channel}`);
    showContextMenu(event.clientX, event.clientY, [
      {
        label: t('adjustments.curves.resetPoint', { channel: channelLabel }),
        icon: RotateCcw,
        disabled: !isChanged([pathOf(channel)]),
        onClick: () => reset([pathOf(channel)]),
      },
      ...(isChanged(others)
        ? [
            {
              label: t('adjustments.curves.resetAllPoint'),
              icon: RotateCcw,
              onClick: () => reset(CURVE_CHANNELS.map(pathOf)),
            },
          ]
        : []),
    ]);
  };

  return (
    <div className="flex flex-col gap-1.5">
      <CurveChannelPicker value={channel} onChange={setChannel} isAdjusted={(c) => isChanged([pathOf(c)])} />
      <div onContextMenu={showResetMenu}>
        <CurveEditor
          points={points}
          colour={CURVE_CHANNEL_COLORS[channel]}
          tint={curveTint(channel, theme)}
          onChange={(next) => set(pathOf(channel), next)}
        />
      </div>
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

/** The calibration primaries, in Develop's swatch colours (`Color.tsx` Color Calibration). */
const PRIMARIES = [
  ['red', '#f87171'],
  ['green', '#4ade80'],
  ['blue', '#60a5fa'],
] as const;
type Primary = (typeof PRIMARIES)[number][0];

export function GradePanel(props: PanelProps) {
  const { t } = useTranslation();
  const { num, set, slider, isChanged, resetOf } = useParams(props);
  const [band, setBand] = useState<Band>('red');
  const [primary, setPrimary] = useState<Primary>('red');
  const isBandChanged = (b: Band) => isChanged([['hsl', b]]);
  const wheelLabel = (zone: (typeof WHEELS)[number]) => t(`lutStudio.grade.${zone}` as ParseKeys);
  // Develop's colour mixer and calibration tracks are named by the colour in the plural (`hue-slider-reds`).
  const bandTrack = (kind: 'hue' | 'sat' | 'lum') => `${kind}-slider-${band}s`;
  const primaryTrack = (kind: 'hue' | 'sat') => `${kind}-slider-${primary}s`;

  return (
    <div className="flex flex-col">
      <Section title={t('lutStudio.grade.wheels')} aside="OKLab" onReset={resetOf([['wheels']])}>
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
        {/* Right gives the highlights more of the image, as Lightroom's Color Grading Balance does (owner,
            2026-12-25); Huebend's stored balance moves the zone borders up, toward the shadows. */}
        {slider(t('lutStudio.grade.balance'), ['wheels', 'balance'], -100, 100, { inverted: true })}
      </Section>

      <Section title={t('lutStudio.grade.tone')} onReset={resetOf([['contrast'], ['curves']])}>
        {slider(t('lutStudio.grade.contrast'), ['contrast'], -100, 100)}
        <Curves {...props} />
      </Section>

      <Section title={t('lutStudio.grade.bands')} aside="HSL" onReset={resetOf([['hsl']])}>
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
        {slider(t('lutStudio.grade.hue'), ['hsl', band, 'hue'], -100, 100, { trackClassName: bandTrack('hue') })}
        {slider(t('lutStudio.grade.saturation'), ['hsl', band, 'saturation'], -100, 100, {
          trackClassName: bandTrack('sat'),
        })}
        {slider(t('lutStudio.grade.lightness'), ['hsl', band, 'lightness'], -100, 100, {
          trackClassName: bandTrack('lum'),
        })}
      </Section>

      <Section title={t('lutStudio.grade.saturation')} onReset={resetOf([['saturation']])}>
        {slider(t('lutStudio.grade.saturation'), ['saturation'], -100, 100)}
      </Section>

      <Collapsible
        title={t('lutStudio.grade.calibration')}
        aside={isChanged([['calibration']]) ? t('lutStudio.grade.edited') : undefined}
        onReset={resetOf([['calibration']])}
      >
        <div className="flex justify-center gap-6 py-1" role="group" aria-label={t('lutStudio.grade.calibration')}>
          {PRIMARIES.map(([key, colour]) => (
            <ColorSwatch
              key={key}
              name={key}
              color={colour}
              isActive={primary === key}
              onClick={() => setPrimary(key)}
              ariaLabel={t(`lutStudio.grade.primary.${key}` as ParseKeys)}
            />
          ))}
        </div>
        {slider(t('lutStudio.grade.hue'), ['calibration', primary, 'hue'], -100, 100, {
          trackClassName: primaryTrack('hue'),
        })}
        {slider(t('lutStudio.grade.saturation'), ['calibration', primary, 'saturation'], -100, 100, {
          trackClassName: primaryTrack('sat'),
        })}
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
  const { slider, set, resetOf } = useParams(props);
  const triple = (title: string, key: string, min: number, max: number, step: number) => (
    <Section title={title} onReset={resetOf([[key]])}>
      {RGB.map((c, i) => slider(c, [key, i], min, max, { step }))}
    </Section>
  );
  const isMonochrome = Boolean(param(props.layer, props.defaults, ['monochrome', 'enabled']));
  return (
    <div className="flex flex-col">
      <Text variant={TextVariants.small} className="mt-3">
        {t('lutStudio.recipe.note')}
      </Text>
      <Section title={t('lutStudio.recipe.monochrome')} onReset={resetOf([['monochrome']])}>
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
      <Section title={t('lutStudio.recipe.light')} onReset={resetOf([['exposure'], ['contrast']])}>
        {slider(t('lutStudio.recipe.exposure'), ['exposure'], -5, 5, { step: 0.01 })}
        {slider(t('lutStudio.grade.contrast'), ['contrast'], -100, 100)}
      </Section>
      {triple(t('lutStudio.recipe.gain'), 'gain', 0, 2, 0.01)}
      {triple(t('lutStudio.recipe.lift'), 'lift', -0.5, 0.5, 0.005)}
      {triple(t('lutStudio.recipe.gamma'), 'gamma', 0.2, 5, 0.01)}
      {triple(t('lutStudio.recipe.wheelGain'), 'wheelGain', 0, 2, 0.01)}
      <Section title={t('lutStudio.recipe.color')} onReset={resetOf([['saturation']])}>
        {slider(t('lutStudio.grade.saturation'), ['saturation'], -100, 100)}
      </Section>
      <Section title={t('lutStudio.recipe.splitTone')} onReset={resetOf([['splitTone']])}>
        {slider(t('lutStudio.recipe.shadowHue'), ['splitTone', 'shadowHue'], 0, 360, { suffix: '°' })}
        {slider(t('lutStudio.recipe.shadowAmount'), ['splitTone', 'shadowStrength'], 0, 100)}
        {slider(t('lutStudio.recipe.highlightHue'), ['splitTone', 'highlightHue'], 0, 360, { suffix: '°' })}
        {slider(t('lutStudio.recipe.highlightAmount'), ['splitTone', 'highlightStrength'], 0, 100)}
        {slider(t('lutStudio.grade.balance'), ['splitTone', 'balance'], -100, 100)}
      </Section>
      <Section title={t('lutStudio.recipe.curves')} onReset={resetOf([['curves']])}>
        <Curves {...props} />
      </Section>
    </div>
  );
}
