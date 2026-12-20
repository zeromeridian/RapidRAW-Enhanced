import { useTranslation } from 'react-i18next';
import Dropdown from '../../ui/Dropdown';
import { saveColorLabelSettings, useColorLabels } from '../../../hooks/useColorLabels';
import { isBuiltInColorLabelSet } from '../../../utils/colorLabels';
import { presetDropdownOptions, sortPresetsByName } from '../../../utils/namedPresets';

/**
 * The Library header's quick switch between colour label sets (Plan item 155, decision 8); Metadata → Label Sets…
 * edits them. A "Labels" tag before the set's name tells it apart from the saved filters beside it.
 */
export default function LabelSetSwitcher() {
  const { t } = useTranslation();
  const { sets, active } = useColorLabels();

  return (
    <div className="grow min-w-0" data-tooltip={t('colorLabels.switcher')}>
      <Dropdown
        onChange={(id: string) => saveColorLabelSettings({ activeColorLabelSet: id })}
        options={presetDropdownOptions(sortPresetsByName(sets, isBuiltInColorLabelSet), isBuiltInColorLabelSet)}
        selectedPrefix={
          <span className="shrink-0 mr-1 rounded px-1.5 py-0.5 bg-bg-primary text-xs text-text-secondary">
            {t('colorLabels.switcherTag')}
          </span>
        }
        triggerClassName="h-12 compact:h-9 bg-surface"
        value={active.id}
      />
    </div>
  );
}
