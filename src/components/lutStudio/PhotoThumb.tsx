// A small picture of a LUT Studio photo (a 16-bit render, the test chart), drawn on a canvas: the test chart's
// tile, reference stills and the match strip. From Huebend's `Thumb` in `ui/src/preview/Preview.tsx`
// (`SOURCE.md`).

import { useEffect, useRef } from 'react';
import type { Photo } from '../../utils/lutStudio/api';

interface PhotoThumbProps {
  photo: Photo | null;
  /** The canvas's size in pixels; CSS scales it to `className`. */
  width: number;
  height: number;
  /** `cover` crops to fill the canvas, `contain` shows all of the photo. */
  fit?: 'cover' | 'contain';
  className?: string;
}

export default function PhotoThumb({ photo, width, height, fit = 'cover', className }: PhotoThumbProps) {
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const ctx = canvas.current?.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, width, height);
    if (!photo) return;
    const bytes = new Uint8ClampedArray(photo.pixels.length);
    for (let i = 0; i < bytes.length; i++) bytes[i] = Math.round(photo.pixels[i] * 255);
    const full = new OffscreenCanvas(photo.width, photo.height);
    full.getContext('2d')!.putImageData(new ImageData(bytes, photo.width, photo.height), 0, 0);
    const scaleOf = fit === 'cover' ? Math.max : Math.min;
    const scale = scaleOf(width / photo.width, height / photo.height);
    const w = photo.width * scale;
    const h = photo.height * scale;
    ctx.drawImage(full, (width - w) / 2, (height - h) / 2, w, h);
  }, [photo, width, height, fit]);

  return <canvas ref={canvas} width={width} height={height} className={className} />;
}
