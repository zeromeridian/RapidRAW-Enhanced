import { useEffect, useRef } from 'react';

/**
 * Reports a canvas shape's hover through `onHoverChange`, and reports its end when the shape goes away
 * or stops taking the pointer while hovered (`isActive` false): no mouse leave fires then, which left
 * the move cursor and blocked panning behind (upstream `c4f50e44`). Returns the setter for the shape's
 * mouse enter and leave.
 */
export const useCanvasHover = (onHoverChange: (isHovered: boolean) => void, isActive = true) => {
  const isHoveredRef = useRef(false);
  const onHoverChangeRef = useRef(onHoverChange);
  onHoverChangeRef.current = onHoverChange;

  useEffect(
    () => () => {
      if (isHoveredRef.current) onHoverChangeRef.current(false);
    },
    [],
  );

  useEffect(() => {
    if (!isActive && isHoveredRef.current) {
      isHoveredRef.current = false;
      onHoverChangeRef.current(false);
    }
  }, [isActive]);

  return (isHovered: boolean) => {
    isHoveredRef.current = isHovered;
    onHoverChangeRef.current(isHovered);
  };
};
