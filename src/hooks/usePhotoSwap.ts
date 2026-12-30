import { useEffect, useRef, useState } from 'react';

import { useEditorStore } from '../store/useEditorStore';

/** How long the previous photo may stay when the next one is not rendered yet; a prepared one is quicker than this. */
const STAND_IN_DELAY_MS = 150;

/** A photo's place on screen, in pixels relative to the image container. */
export interface PhotoRect {
  height: number;
  left: number;
  top: number;
  width: number;
}

/**
 * Drives the photo swap when another photo is opened: the previous photo stays on the native display until the next
 * one is rendered and then gives way to it directly. When that takes longer than `STAND_IN_DELAY_MS`, the next
 * photo's thumbnail stands in for it. `isPhotoShown` is whether the native display shows the current photo's final
 * render and `photoRect` where it is. `canHold` is false when nothing can be held: without the native display, or
 * while the crop view replaces it. Returns whether the previous photo is held and where it is.
 */
export const usePhotoSwap = (
  photoPath: string | null,
  isPhotoShown: boolean,
  canHold: boolean,
  hasStandIn: boolean,
  photoRect: PhotoRect | null,
) => {
  const isPhotoHeld = useEditorStore((s) => s.isPhotoHeld);
  const setEditor = useEditorStore((s) => s.setEditor);
  const [heldRect, setHeldRect] = useState<PhotoRect | null>(null);
  const shownRef = useRef<{ path: string; rect: PhotoRect } | null>(null);

  useEffect(() => {
    if (!isPhotoShown || isPhotoHeld) return;
    shownRef.current = photoPath && photoRect ? { path: photoPath, rect: photoRect } : null;
  }, [isPhotoShown, isPhotoHeld, photoPath, photoRect]);

  useEffect(() => {
    if (!photoPath || !canHold) {
      shownRef.current = null;
      if (isPhotoHeld) setEditor({ isPhotoHeld: false });
    } else if (isPhotoShown) {
      if (isPhotoHeld) setEditor({ isPhotoHeld: false });
    } else if (!isPhotoHeld && shownRef.current && shownRef.current.path !== photoPath) {
      setHeldRect(shownRef.current.rect);
      setEditor({ isPhotoHeld: true });
    }
  }, [canHold, isPhotoShown, isPhotoHeld, photoPath, setEditor]);

  // Counted from when the hold began, so stepping on quickly cannot keep the old photo on screen.
  useEffect(() => {
    if (!isPhotoHeld || !hasStandIn) return;
    const timeout = window.setTimeout(() => {
      shownRef.current = null;
      setEditor({ isPhotoHeld: false });
    }, STAND_IN_DELAY_MS);
    return () => window.clearTimeout(timeout);
  }, [isPhotoHeld, hasStandIn, setEditor]);

  useEffect(() => () => setEditor({ isPhotoHeld: false }), [setEditor]);

  return { heldRect, isPhotoHeld };
};
