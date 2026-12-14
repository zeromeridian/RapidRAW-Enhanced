// The test chart's tile at the end of the preview photos' filmstrip (from Huebend's filmstrip in
// `ui/src/App.tsx`, `SOURCE.md`): the chart unprocessed, cropped to fill.

import { useEffect, useState } from 'react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import PhotoThumb from './PhotoThumb';
import { type Photo, testChart } from '../../utils/lutStudio/api';

export default function TestChartTile({ isSelected, onSelect }: { isSelected: boolean; onSelect(): void }) {
  const { t } = useTranslation();
  const [chart, setChart] = useState<Photo | null>(null);

  useEffect(() => {
    let isActive = true;
    testChart()
      .then((loaded) => isActive && setChart(loaded))
      .catch((err) => console.error('Failed to load the test chart:', err));
    return () => {
      isActive = false;
    };
  }, []);

  return (
    <button
      type="button"
      onClick={onSelect}
      aria-pressed={isSelected}
      aria-label={t('lutStudio.photos.testChart')}
      data-tooltip={t('lutStudio.photos.testChartTooltip')}
      className={clsx(
        'shrink-0 h-full aspect-[3/2] rounded-md overflow-hidden ring-2 transition-shadow',
        isSelected ? 'ring-accent' : 'ring-transparent hover:ring-surface',
      )}
    >
      <PhotoThumb photo={chart} width={192} height={128} className="block w-full h-full" />
    </button>
  );
}
