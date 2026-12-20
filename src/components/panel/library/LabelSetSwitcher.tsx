import { useTranslation } from 'react-i18next';
import Dropdown from '../../ui/Dropdown';
import { saveColorLabelSettings, useColorLabels } from '../../../hooks/useColorLabels';
import { isBuiltInColorLabelSet } from '../../../utils/colorLabels';
import { presetDropdownOptions, sortPresetsByName } from '../../../utils/namedPresets';

/**
 * The Library header's quick switch between colour label sets (Plan item 155, decision 8); Metadata → Label Sets…
 * edits them.
 */
export default function LabelSetSwitcher() {
  const { t } = useTranslation();
  const { sets, active } = useColorLabels();

  return (
    <div className="grow min-w-0" data-tooltip={t('colorLabels.switcher')}>
      <Dropdown
        onChange={(id: string) => saveColorLabelSettings({ activeColorLabelSet: id })}
        options={presetDropdownOptions(sortPresetsByName(sets, isBuiltInColorLabelSet), isBuiltInColorLabelSet)}
        triggerClassName="h-12 compact:h-9 bg-surface"
        value={active.id}
      />
    </div>
  );
}
