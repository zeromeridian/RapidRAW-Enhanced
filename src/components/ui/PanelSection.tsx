import { ReactNode } from 'react';
import Text from './Text';
import { TextVariants } from '../../types/typography';

interface PanelSectionProps {
  children: ReactNode;
  title: string;
}

/** A headed group of controls in a `section-stack` panel or dialog (Export, Import). */
export default function PanelSection({ title, children }: PanelSectionProps) {
  return (
    <div>
      <Text variant={TextVariants.heading} className="mb-2 compact:text-sm">
        {title}
      </Text>
      <div className="space-y-2">{children}</div>
    </div>
  );
}
