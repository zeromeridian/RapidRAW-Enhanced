// The test chart's tile at the end of the preview photos' filmstrip (from Huebend's filmstrip and `Thumb` in
// `ui/src/App.tsx` and `ui/src/preview/Preview.tsx`, `SOURCE.md`): the chart unprocessed, cropped to fill.

import { useEffect, useRef } from 'react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import { testChart } from '../../utils/lutStudio/api';

const WIDTH = 192;
const HEIGHT = 128;

export default function TestChartTile({ isSelected, onSelect }: { isSelected: boolean; onSelect(): void }) {
  const { t } = useTranslation();
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    let isActive = true;
    testChart()
      .then((chart) => {
        const ctx = canvas.current?.getContext('2d');
        if (!isActive || !ctx) return;
        const bytes = new Uint8ClampedArray(chart.pixels.length);
        for (let i = 0; i < bytes.length; i++) bytes[i] = Math.round(chart.pixels[i] * 255);
        const full = new OffscreenCanvas(chart.width, chart.height);
        full.getContext('2d')!.putImageData(new ImageData(bytes, chart.width, chart.height), 0, 0);
        const scale = Math.max(WIDTH / chart.width, HEIGHT / chart.height);
        const w = chart.width * scale;
        const h = chart.height * scale;
        ctx.drawImage(full, (WIDTH - w) / 2, (HEIGHT - h) / 2, w, h);
      })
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
      <canvas ref={canvas} width={WIDTH} height={HEIGHT} className="block w-full h-full" />
    </button>
  );
}
