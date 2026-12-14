// The point tools in the preview's toolbar while a points layer is selected: Pick colour, Show area and the
// markers, with their keys, and a hint for what the photo does now. From Huebend's point tools bar in
// `ui/src/App.tsx` (`SOURCE.md`); the keys are ThisIsRAW keybinds (Settings → Shortcuts → LUT Studio), and the
// buttons are the app's toolbar tiles, as in Develop's photo row.

import { Focus, MapPin, MapPinOff, Pipette } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import Text from '../ui/Text';
import { TOOLBAR_ICON_SIZE, ToolbarDivider, toolbarButtonClass } from '../ui/Toolbar';
import {
  shownLutPoint,
  toggleLutArea,
  toggleLutMarkers,
  toggleLutPicking,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import { formatActionCombo } from '../../utils/keyboardUtils';
import { TextVariants } from '../../types/typography';

export default function PointTools() {
  const { t } = useTranslation();
  const isPicking = useLutStudioStore((state) => state.picking !== null);
  const isShowingArea = useLutStudioStore((state) => state.isShowingArea);
  const showMarkers = useLutStudioStore((state) => state.showMarkers);
  const hasPoint = useLutStudioStore((state) => shownLutPoint(state) !== null);
  const keybinds = useSettingsStore((state) => state.appSettings?.keybinds);
  const osPlatform = useSettingsStore((state) => state.osPlatform);

  /** A tool's toggle; its tooltip names it, says what it does (`help`) and gives its key. */
  const tool = (
    action: string,
    Icon: LucideIcon,
    label: string,
    help: string,
    isOn: boolean,
    onClick: () => void,
    disabled = false,
  ) => {
    const combo = formatActionCombo(action, keybinds, osPlatform);
    const tooltip = `${label}: ${help}`;
    return (
      <button
        type="button"
        aria-label={label}
        aria-pressed={isOn}
        disabled={disabled}
        onClick={onClick}
        data-tooltip={combo ? t('lutStudio.points.tools.withKey', { help: tooltip, key: combo }) : tooltip}
        className={toolbarButtonClass(isOn)}
      >
        <Icon size={TOOLBAR_ICON_SIZE} />
      </button>
    );
  };

  return (
    <div className="flex items-center gap-2 min-w-0">
      <ToolbarDivider />
      {tool(
        'lut_studio_pick_colour',
        Pipette,
        t('lutStudio.points.tools.pick'),
        t('lutStudio.points.tools.pickHelp'),
        isPicking,
        toggleLutPicking,
      )}
      {tool(
        'lut_studio_show_area',
        Focus,
        t('lutStudio.points.tools.area'),
        t('lutStudio.points.tools.areaHelp'),
        isShowingArea,
        toggleLutArea,
        !hasPoint,
      )}
      {tool(
        'lut_studio_hide_markers',
        showMarkers ? MapPin : MapPinOff,
        t('lutStudio.points.tools.markers'),
        t('lutStudio.points.tools.markersHelp'),
        showMarkers,
        toggleLutMarkers,
      )}
      <Text variant={TextVariants.small} className="truncate">
        {t(isPicking ? 'lutStudio.points.tools.pickHint' : 'lutStudio.points.tools.dragHint')}
      </Text>
    </div>
  );
}
