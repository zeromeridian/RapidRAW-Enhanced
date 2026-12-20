import clsx from 'clsx';

import type { ShownColorLabel } from '../../hooks/useColorLabels';

/**
 * A Custom label (Plan item 155): text no label set names, shown beside the colour buttons as a white chip with the
 * text in its tooltip. It marks the photo's label; choosing a colour replaces it.
 */
export default function CustomLabelChip({ label, className }: { label: ShownColorLabel; className: string }) {
  return (
    <span
      aria-label={label.name}
      className={clsx('inline-block rounded-full shrink-0', className)}
      data-tooltip={label.name}
      style={{ backgroundColor: label.color }}
    />
  );
}
