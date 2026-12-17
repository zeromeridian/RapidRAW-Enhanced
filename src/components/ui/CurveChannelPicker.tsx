import { useTranslation } from 'react-i18next';
import { Theme } from './AppProperties';
import Text from './Text';
import { ActiveChannel } from '../../utils/adjustments';
import { TextColors, TextVariants, TextWeights } from '../../types/typography';

/** Each curve channel's colour: its button tint, its adjusted dot and its curve. */
export const CURVE_CHANNEL_COLORS: Record<ActiveChannel, string> = {
  [ActiveChannel.Luma]: 'var(--color-accent)',
  [ActiveChannel.Red]: '#FF6B6B',
  [ActiveChannel.Green]: '#6BCB77',
  [ActiveChannel.Blue]: '#4D96FF',
};

/**
 * The colour a colour channel's curve adds above the diagonal, and its
 * complement below, tinted behind the graph as in Lightroom Classic.
 */
const CURVE_CHANNEL_TINTS: Partial<Record<ActiveChannel, { raise: string; lower: string }>> = {
  [ActiveChannel.Red]: { raise: '#FF4D4D', lower: '#2EC4C4' },
  [ActiveChannel.Green]: { raise: '#4CC45A', lower: '#D04CD0' },
  [ActiveChannel.Blue]: { raise: '#4D7DFF', lower: '#E0C23A' },
};

export interface CurveTint {
  raise: string;
  lower: string;
  /** The tint's strength in the graph's corners, fading to none at the diagonal. */
  opacity: number;
}

/** A colour channel's background tint in the theme (none for RGB). */
export function curveTint(channel: ActiveChannel, theme: string | undefined): CurveTint | undefined {
  const tint = CURVE_CHANNEL_TINTS[channel];
  return tint && { ...tint, opacity: theme === Theme.Light || theme === Theme.Arctic ? 0.35 : 0.3 };
}

const CHANNELS = [ActiveChannel.Luma, ActiveChannel.Red, ActiveChannel.Green, ActiveChannel.Blue] as const;

interface CurveChannelPickerProps {
  value: ActiveChannel;
  onChange(channel: ActiveChannel): void;
  /** Whether a channel's curve is changed, shown as a dot under its button. */
  isAdjusted(channel: ActiveChannel): boolean;
}

/** The round RGB / R / G / B buttons above a tone curve (Develop's Curves, LUT Studio's Grade curves). */
export default function CurveChannelPicker({ value, onChange, isAdjusted }: CurveChannelPickerProps) {
  const { t } = useTranslation();
  return (
    <div className="flex items-center gap-1 shrink-0">
      {CHANNELS.map((channel) => {
        const selected = value === channel;
        const channelLabel = t(`adjustments.curves.channels.${channel}`);
        const adjusted = isAdjusted(channel);
        return (
          <div key={channel} className="flex flex-col items-center gap-1.5">
            <button
              className={`w-7 h-7 rounded-full flex items-center justify-center transition-all ${
                selected ? 'ring-2 ring-offset-2 ring-offset-surface ring-accent' : 'bg-surface-secondary'
              } ${channel === ActiveChannel.Luma ? 'text-text-primary' : ''}`}
              onClick={() => onChange(channel)}
              type="button"
              style={{
                backgroundColor:
                  channel !== ActiveChannel.Luma && !selected ? CURVE_CHANNEL_COLORS[channel] + '40' : undefined,
              }}
              title={t(adjusted ? 'adjustments.curves.channelTitleAdjusted' : 'adjustments.curves.channelTitle', {
                channel: channelLabel,
              })}
            >
              <Text variant={TextVariants.small} color={TextColors.primary} weight={TextWeights.bold}>
                {channelLabel.charAt(0).toUpperCase()}
              </Text>
            </button>
            <span
              aria-hidden="true"
              className={`w-1 h-1 rounded-full transition-opacity ${adjusted ? 'opacity-100' : 'opacity-0'}`}
              style={{ backgroundColor: CURVE_CHANNEL_COLORS[channel] }}
            />
          </div>
        );
      })}
    </div>
  );
}
