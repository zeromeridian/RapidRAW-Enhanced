import { ReactNode } from 'react';
import Text from './Text';
import { TextVariants } from '../../types/typography';

interface PanelSectionProps {
  /** At the heading's right end, such as the switch of the feature it names. */
  actions?: ReactNode;
  children: ReactNode;
  title: string;
}

/** A headed group of controls in a `section-stack` panel or dialog (Export, Import). */
export default function PanelSection({ actions, title, children }: PanelSectionProps) {
  return (
    <div>
      <div className="mb-2 flex items-center justify-between gap-2">
        <Text variant={TextVariants.heading} className="compact:text-sm">
          {title}
        </Text>
        {actions}
      </div>
      <div className="space-y-2">{children}</div>
    </div>
  );
}
