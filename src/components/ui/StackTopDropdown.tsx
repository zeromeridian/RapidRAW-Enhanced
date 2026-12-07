import { useTranslation } from 'react-i18next';
import Dropdown from './Dropdown';
import { STACK_TOP_RULES, StackTopRule } from './AppProperties';

interface StackTopDropdownProps {
  className?: string;
  onChange(rule: StackTopRule): void;
  value: StackTopRule;
}

/** Which photo tops a stack the stacking dialogs make: the setting and each dialog's own choice (Plan item 103). */
export default function StackTopDropdown({ className, onChange, value }: StackTopDropdownProps) {
  const { t } = useTranslation();
  return (
    <Dropdown
      className={className}
      onChange={onChange}
      options={STACK_TOP_RULES.map((rule) => ({ value: rule, label: t(`modals.stackTop.${rule}`) }))}
      triggerClassName="bg-bg-primary"
      value={value}
    />
  );
}
