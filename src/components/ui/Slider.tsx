import React, { useState, useEffect, useRef, useCallback, RefObject } from 'react';
import { useTranslation } from 'react-i18next';
import { GLOBAL_KEYS } from './AppProperties';
import { useEditorStore } from '../../store/useEditorStore';
import { useIsAltHeld } from '../../hooks/useIsAltHeld';
import { SPEED_EDIT_ADJUSTMENTS, SliderPreview } from '../../utils/adjustments';

export type SliderChangeEvent =
  | React.ChangeEvent<HTMLInputElement>
  | {
      target: {
        value: number | string;
      };
    };

/** How a slider whose track runs on other units than it shows writes and reads its value text. */
export interface SliderScale {
  format(value: number): string;
  /** The value for typed text, or null when the text is no number. */
  parse(text: string): number | null;
}

export interface SliderProps {
  defaultValue?: number;
  disabled?: boolean;
  label: React.ReactNode;
  /** Shown after the label, outside its click-to-reset area (e.g. a Favorites star). */
  labelAddon?: React.ReactNode;
  max: number;
  min: number;
  onChange(event: SliderChangeEvent): void;
  onDragStateChange?(state: boolean): void;
  /** Called instead of `onChange(defaultValue)` when the slider is reset (double-click). */
  onReset?(): void;
  speedEditId?: string;
  step: number;
  value: number;
  trackClassName?: string;
  fillOrigin?: 'min' | 'default';
  suffix?: string;
  /** Ease the thumb to a value set from outside (default); off while the photo itself drives it. */
  animateValueChanges?: boolean;
  /**
   * Where the photo's value really is when the Orbit Blend Pad adds to the slider: a tick on the
   * track and the value in brackets.
   */
  ghostValue?: number;
  /** What the preview shows while the slider is dragged with Alt/Option held, as in Lightroom Classic. */
  altPreview?: SliderPreview;
  /** Shows and reads the value in other units (the Kelvin Temperature slider runs on mired positions). */
  scale?: SliderScale;
}

/** The last-used slider, which Speed Edit drives from the canvas and keyboard. */
export interface SpeedEditTarget {
  label: string | null;
  value: number;
  defaultValue: number;
  min: number;
  max: number;
  step: number;
  format(value: number): string;
  snap(value: number): number;
  onChange(value: number): void;
  /** Resets the slider as a double-click on it does. */
  reset(): void;
  onDragStateChange(isDragging: boolean): void;
}

const DOUBLE_CLICK_THRESHOLD_MS = 300;
export const FINE_ADJUSTMENT_MULTIPLIER = 0.2;
const TOUCH_DRAG_THRESHOLD_PX = 10;
const TOUCH_THUMB_HIT_RADIUS_PX = 24;

const speedEditTargets = new WeakMap<Element, RefObject<SpeedEditTarget | null>>();

export const getSpeedEditTarget = (element: Element) => speedEditTargets.get(element) ?? null;

/** Shift moves a drag finely; Alt/Option is the slider preview (`altPreview`), as in Lightroom Classic. */
export const hasFineAdjustmentModifier = (event: MouseEvent | TouchEvent | React.MouseEvent | React.TouchEvent) =>
  'shiftKey' in event && event.shiftKey;

/** Shows `preview` on the photo, or the photo itself for null. */
const setSliderPreview = (preview: SliderPreview | null) => {
  const { sliderPreview, setEditor } = useEditorStore.getState();
  if (sliderPreview !== preview) setEditor({ sliderPreview: preview });
};

const Slider = ({
  defaultValue = 0,
  disabled = false,
  label,
  labelAddon,
  max,
  min,
  onChange,
  onDragStateChange = () => {},
  onReset,
  speedEditId,
  step = 1,
  value,
  trackClassName,
  fillOrigin = 'default',
  suffix = '',
  animateValueChanges = true,
  ghostValue,
  altPreview,
  scale,
}: SliderProps) => {
  const { t } = useTranslation();
  // Holding Alt/Option lights up the labels of sliders with a preview, so it shows where it works.
  const isAltPreviewShown = useIsAltHeld(!!altPreview && !disabled);
  // The value as the text field shows it, and typed text back as a value (null: no number).
  const toText = useCallback((val: number) => (scale ? scale.format(val) : String(val)), [scale]);
  const parseText = (text: string) => {
    if (scale) return scale.parse(text);
    const parsed = parseFloat(text.replace(',', '.'));
    return Number.isNaN(parsed) ? null : parsed;
  };
  const [displayValue, setDisplayValue] = useState<number>(value);
  const [isDragging, setIsDragging] = useState(false);
  const animationFrameRef = useRef<number | undefined>(undefined);
  const changeFrameRef = useRef<number | undefined>(undefined);
  const pendingChangeValueRef = useRef<number | null>(null);
  const lastEmittedValueRef = useRef<number>(value);
  const [isEditing, setIsEditing] = useState(false);
  const [inputValue, setInputValue] = useState<string>(toText(value));
  const inputRef = useRef<HTMLInputElement | null>(null);
  const rangeInputRef = useRef<HTMLInputElement | null>(null);
  const [isLabelHovered, setIsLabelHovered] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const lastUpTime = useRef(0);
  const lastPointerXRef = useRef<number>(0);
  const accumulatedValueRef = useRef<number>(0);
  const pendingTouchRef = useRef<{
    startX: number;
    startY: number;
    latestX: number;
    startValue: number;
  } | null>(null);
  const suppressTouchChangeRef = useRef(false);
  const isWheelActivelyChangingRef = useRef(false);
  const wheelTimeoutRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    return () => {
      if (wheelTimeoutRef.current !== undefined) {
        window.clearTimeout(wheelTimeoutRef.current);
      }
    };
  }, []);

  // Clamped, so a value outside min..max never draws the fill past the track (Plan item 67).
  const toPercentage = (amount: number) =>
    max !== min ? ((Math.min(max, Math.max(min, amount)) - min) / (max - min)) * 100 : 0;
  const fillPercentage = toPercentage(displayValue);
  const originPercentage = fillOrigin === 'min' ? 0 : toPercentage(defaultValue);

  const stepStr = String(step);
  const decimalPlaces = stepStr.includes('.') ? stepStr.split('.')[1].length : 0;

  const snapToStep = useCallback(
    (val: number): number => {
      const snapped = Math.round((val - min) / step) * step + min;
      const clamped = Math.max(min, Math.min(max, snapped));
      return parseFloat(clamped.toFixed(decimalPlaces));
    },
    [min, max, step, decimalPlaces],
  );

  const onChangeRef = useRef(onChange);
  const onResetRef = useRef(onReset);
  const onDragStateChangeRef = useRef(onDragStateChange);
  const snapToStepRef = useRef(snapToStep);
  const rangeRef = useRef({ min, max });
  const altPreviewRef = useRef(altPreview);

  altPreviewRef.current = altPreview;
  onChangeRef.current = onChange;
  onResetRef.current = onReset;
  onDragStateChangeRef.current = onDragStateChange;
  snapToStepRef.current = snapToStep;
  rangeRef.current = { min, max };

  const numericValue = isNaN(Number(value)) ? 0 : Number(value);
  const formatValue = (val: number) =>
    scale ? scale.format(val) : decimalPlaces > 0 && val === 0 ? '0' : val.toFixed(decimalPlaces);

  const resetValue = () =>
    onResetRef.current ? onResetRef.current() : onChangeRef.current({ target: { value: defaultValue } });

  const speedEditLabel = SPEED_EDIT_ADJUSTMENTS.find((adjustment) => adjustment.id === speedEditId)?.label;
  const speedEditTargetRef = useRef<SpeedEditTarget | null>(null);
  speedEditTargetRef.current = disabled
    ? null
    : {
        label: speedEditLabel ? t(speedEditLabel) : typeof label === 'string' ? label : null,
        value: numericValue,
        defaultValue,
        min,
        max,
        step,
        format: (val) => `${formatValue(val)}${suffix}`,
        snap: snapToStep,
        onChange: (val) => onChangeRef.current({ target: { value: val } }),
        reset: resetValue,
        onDragStateChange: (isDraggingNext) => onDragStateChangeRef.current(isDraggingNext),
      };

  const claimSpeedEdit = useCallback(
    () => useEditorStore.getState().setEditor({ speedEditTarget: speedEditTargetRef }),
    [],
  );

  useEffect(() => {
    if (containerRef.current) speedEditTargets.set(containerRef.current, speedEditTargetRef);
    return () => {
      const { speedEditTarget, setEditor } = useEditorStore.getState();
      if (speedEditTarget === speedEditTargetRef) setEditor({ speedEditTarget: null });
    };
  }, []);

  const emitPendingChange = useCallback(() => {
    changeFrameRef.current = undefined;
    const pendingValue = pendingChangeValueRef.current;
    pendingChangeValueRef.current = null;
    if (pendingValue === null || pendingValue === lastEmittedValueRef.current) return;

    lastEmittedValueRef.current = pendingValue;
    onChangeRef.current({ target: { value: pendingValue } });
  }, []);

  const scheduleChange = useCallback(
    (nextValue: number) => {
      pendingChangeValueRef.current = nextValue;
      if (changeFrameRef.current === undefined) {
        changeFrameRef.current = requestAnimationFrame(emitPendingChange);
      }
    },
    [emitPendingChange],
  );

  const beginDragging = useCallback(() => {
    onDragStateChangeRef.current(true);
    setIsDragging(true);
  }, []);

  const endDragging = useCallback(() => {
    if (changeFrameRef.current !== undefined) {
      cancelAnimationFrame(changeFrameRef.current);
      changeFrameRef.current = undefined;
    }
    emitPendingChange();
    onDragStateChangeRef.current(false);
    setIsDragging(false);
  }, [emitPendingChange]);

  useEffect(() => {
    if (!disabled) return;

    pendingTouchRef.current = null;
    suppressTouchChangeRef.current = false;
    isWheelActivelyChangingRef.current = false;

    if (wheelTimeoutRef.current !== undefined) {
      window.clearTimeout(wheelTimeoutRef.current);
      wheelTimeoutRef.current = undefined;
    }
    if (animationFrameRef.current !== undefined) {
      cancelAnimationFrame(animationFrameRef.current);
      animationFrameRef.current = undefined;
    }
    if (changeFrameRef.current !== undefined) {
      cancelAnimationFrame(changeFrameRef.current);
      changeFrameRef.current = undefined;
    }
    pendingChangeValueRef.current = null;

    onDragStateChangeRef.current(false);
    setIsDragging(false);
    setIsEditing(false);
    setIsLabelHovered(false);
    setDisplayValue(value);
    setInputValue(toText(value));
  }, [disabled, value, toText]);

  useEffect(() => {
    const sliderElement = containerRef.current;
    if (!sliderElement) return;

    const handleWheel = (event: WheelEvent) => {
      if (disabled || !event.shiftKey) {
        return;
      }

      event.preventDefault();
      claimSpeedEdit();
      const direction = -Math.sign(event.deltaY || event.deltaX);
      const newValue = value + direction * step;
      const roundedNewValue = parseFloat(newValue.toFixed(decimalPlaces));

      const clampedValue = Math.max(min, Math.min(max, roundedNewValue));

      if (clampedValue !== value && !isNaN(clampedValue)) {
        isWheelActivelyChangingRef.current = true;
        setDisplayValue(clampedValue);

        if (wheelTimeoutRef.current !== undefined) {
          window.clearTimeout(wheelTimeoutRef.current);
        }
        wheelTimeoutRef.current = window.setTimeout(() => {
          isWheelActivelyChangingRef.current = false;
        }, 150);

        const syntheticEvent = {
          target: {
            value: clampedValue,
          },
        };
        onChange(syntheticEvent);
      }
    };

    sliderElement.addEventListener('wheel', handleWheel, { passive: false });

    return () => {
      sliderElement.removeEventListener('wheel', handleWheel);
    };
  }, [disabled, value, min, max, step, onChange, decimalPlaces, claimSpeedEdit]);

  // Handle Dragging
  useEffect(() => {
    if (!isDragging || disabled) return;

    const inputEl = rangeInputRef.current;
    if (!inputEl) return;
    const sliderWidth = inputEl.getBoundingClientRect().width || 1;

    // The preview follows Alt/Option during the drag: pressed or released, by key or as the pointer moves.
    const followAltKey = (e: MouseEvent | KeyboardEvent) =>
      setSliderPreview(e.altKey ? (altPreviewRef.current ?? null) : null);

    const handlePointerMove = (e: MouseEvent | TouchEvent) => {
      let clientX: number;
      let shiftKey: boolean;

      if ('touches' in e) {
        if (e.touches.length === 0) return;
        clientX = e.touches[0].clientX;
        shiftKey = hasFineAdjustmentModifier(e);
        if (e.cancelable) e.preventDefault();
      } else {
        clientX = (e as MouseEvent).clientX;
        shiftKey = hasFineAdjustmentModifier(e);
        followAltKey(e as MouseEvent);
      }

      const deltaX = clientX - lastPointerXRef.current;
      const { min: curMin, max: curMax } = rangeRef.current;

      const multiplier = shiftKey ? FINE_ADJUSTMENT_MULTIPLIER : 1;
      const deltaValue = (deltaX / sliderWidth) * (curMax - curMin) * multiplier;

      const prevAccumulated = accumulatedValueRef.current;
      accumulatedValueRef.current = Math.max(curMin, Math.min(curMax, prevAccumulated + deltaValue));

      const actualDeltaValue = accumulatedValueRef.current - prevAccumulated;
      if (deltaValue !== 0) {
        lastPointerXRef.current += deltaX * (actualDeltaValue / deltaValue);
      } else {
        lastPointerXRef.current = clientX;
      }

      const snappedValue = snapToStepRef.current(accumulatedValueRef.current);

      setDisplayValue(snappedValue);
      scheduleChange(snappedValue);
    };

    const handlePointerUp = () => {
      lastUpTime.current = Date.now();
      pendingTouchRef.current = null;
      suppressTouchChangeRef.current = false;
      endDragging();
    };

    window.addEventListener('mousemove', handlePointerMove, { passive: false });
    window.addEventListener('mouseup', handlePointerUp);
    window.addEventListener('touchmove', handlePointerMove, { passive: false });
    window.addEventListener('touchend', handlePointerUp);
    window.addEventListener('touchcancel', handlePointerUp);
    window.addEventListener('keydown', followAltKey);
    window.addEventListener('keyup', followAltKey);

    return () => {
      window.removeEventListener('mousemove', handlePointerMove);
      window.removeEventListener('mouseup', handlePointerUp);
      window.removeEventListener('touchmove', handlePointerMove);
      window.removeEventListener('touchend', handlePointerUp);
      window.removeEventListener('touchcancel', handlePointerUp);
      window.removeEventListener('keydown', followAltKey);
      window.removeEventListener('keyup', followAltKey);
      setSliderPreview(null);
    };
  }, [disabled, isDragging, scheduleChange, endDragging]);

  useEffect(() => {
    if (isDragging) {
      if (animationFrameRef.current) {
        cancelAnimationFrame(animationFrameRef.current);
      }
      return;
    }

    if (isWheelActivelyChangingRef.current || !animateValueChanges) {
      if (animationFrameRef.current) {
        cancelAnimationFrame(animationFrameRef.current);
      }
      setDisplayValue(value);
      return;
    }

    const startValue = displayValue;
    const endValue = value;
    const duration = 300;
    let startTime: number | null = null;

    const easeInOut = (t: number) => t * t * (3 - 2 * t);

    const animate = (timestamp: number) => {
      if (!startTime) {
        startTime = timestamp;
      }

      const progress = timestamp - startTime;
      const linearFraction = Math.min(progress / duration, 1);
      const easedFraction = easeInOut(linearFraction);
      const currentValue = startValue + (endValue - startValue) * easedFraction;
      setDisplayValue(currentValue);

      if (linearFraction < 1) {
        animationFrameRef.current = requestAnimationFrame(animate);
      }
    };

    animationFrameRef.current = requestAnimationFrame(animate);

    return () => {
      if (animationFrameRef.current) {
        cancelAnimationFrame(animationFrameRef.current);
      }
    };
  }, [value, isDragging, animateValueChanges]);

  useEffect(() => {
    if (!isEditing) {
      setInputValue(toText(value));
    }
  }, [value, isEditing, toText]);

  useEffect(() => {
    if (isEditing && inputRef.current) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [isEditing]);

  const handleReset = () => {
    if (!disabled) resetValue();
  };

  const handleChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    if (disabled || suppressTouchChangeRef.current) {
      return;
    }

    if (!isDragging) {
      setDisplayValue(Number(e.target.value));
      onChange(e);
    }
  };

  const handleMouseDown = (e: React.MouseEvent<HTMLInputElement>) => {
    if (disabled) return;

    if (Date.now() - lastUpTime.current < DOUBLE_CLICK_THRESHOLD_MS) {
      e.preventDefault();
      return;
    }
    e.preventDefault();

    const rect = e.currentTarget.getBoundingClientRect();
    const fraction = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const rawValue = min + fraction * (max - min);
    const snappedValue = snapToStep(rawValue);

    accumulatedValueRef.current = rawValue;
    lastPointerXRef.current = e.clientX;

    if (e.altKey && altPreview) setSliderPreview(altPreview);
    beginDragging();
    setDisplayValue(snappedValue);
    lastEmittedValueRef.current = snappedValue;
    onChangeRef.current({ target: { value: snappedValue } });
  };

  const handleTouchStart = (e: React.TouchEvent<HTMLInputElement>) => {
    if (disabled) return;

    if (e.touches.length === 0) return;

    const touch = e.touches[0];
    suppressTouchChangeRef.current = true;

    const inputEl = rangeInputRef.current;
    if (!inputEl) return;

    const rect = inputEl.getBoundingClientRect();
    const fraction = max !== min ? (displayValue - min) / (max - min) : 0;
    const thumbX = rect.left + Math.max(0, Math.min(1, fraction)) * rect.width;

    if (Math.abs(touch.clientX - thumbX) > TOUCH_THUMB_HIT_RADIUS_PX) {
      pendingTouchRef.current = null;
      return;
    }

    pendingTouchRef.current = {
      startX: touch.clientX,
      startY: touch.clientY,
      latestX: touch.clientX,
      startValue: displayValue,
    };
  };

  const handleTouchMove = (e: React.TouchEvent<HTMLInputElement>) => {
    if (disabled) return;

    if (isDragging || !pendingTouchRef.current || e.touches.length === 0) return;

    const touch = e.touches[0];
    const pendingTouch = pendingTouchRef.current;
    pendingTouch.latestX = touch.clientX;

    const deltaX = touch.clientX - pendingTouch.startX;
    const deltaY = touch.clientY - pendingTouch.startY;

    if (Math.abs(deltaY) > TOUCH_DRAG_THRESHOLD_PX && Math.abs(deltaY) > Math.abs(deltaX)) {
      pendingTouchRef.current = null;
      return;
    }

    if (Math.abs(deltaX) < TOUCH_DRAG_THRESHOLD_PX || Math.abs(deltaX) < Math.abs(deltaY)) {
      return;
    }

    const inputEl = rangeInputRef.current;
    if (!inputEl) return;

    const rect = inputEl.getBoundingClientRect();
    const multiplier = hasFineAdjustmentModifier(e) ? FINE_ADJUSTMENT_MULTIPLIER : 1;
    const rawValue = pendingTouch.startValue + (deltaX / rect.width) * (max - min) * multiplier;
    const snappedValue = snapToStep(rawValue);

    accumulatedValueRef.current = rawValue;
    lastPointerXRef.current = touch.clientX;
    pendingTouchRef.current = null;

    if (e.cancelable) {
      e.preventDefault();
    }

    beginDragging();
    setDisplayValue(snappedValue);
    lastEmittedValueRef.current = snappedValue;
    onChangeRef.current({ target: { value: snappedValue } });
  };

  const handleTouchEnd = () => {
    pendingTouchRef.current = null;
    suppressTouchChangeRef.current = false;
  };

  const handleValueClick = () => {
    if (disabled) return;

    setIsEditing(true);
  };

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    if (disabled) return;

    const textVal = e.target.value;
    if (!/^[0-9.,-]*$/.test(textVal)) {
      return;
    }
    setInputValue(textVal);
    const parsedValue = parseText(textVal);
    if (parsedValue !== null) {
      const clampedValue = Math.max(min, Math.min(max, parsedValue));
      onChange({
        target: {
          value: clampedValue,
        },
      });
    }
  };

  const handleInputCommit = () => {
    if (disabled) {
      setInputValue(toText(value));
      setIsEditing(false);
      return;
    }

    const parsedValue = parseText(inputValue);
    const newValue = parsedValue === null ? value : Math.max(min, Math.min(max, parsedValue));
    const syntheticEvent = {
      target: {
        value: newValue,
      },
    };
    onChange(syntheticEvent);
    setIsEditing(false);
  };

  const handleInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (disabled) return;

    if (e.key === 'Enter') {
      handleInputCommit();
      e.currentTarget.blur();
    } else if (e.key === 'Escape') {
      setInputValue(toText(value));
      setIsEditing(false);
      e.currentTarget.blur();
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      const currentNum = parseText(inputValue) ?? value;
      const direction = e.key === 'ArrowUp' ? 1 : -1;
      const newValue = currentNum + direction * step;
      const snappedNewValue = snapToStep(newValue);
      setInputValue(toText(snappedNewValue));
      onChange({
        target: {
          value: snappedNewValue,
        },
      });
    }
  };

  const handleRangeKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.ctrlKey || e.metaKey) {
      e.currentTarget.blur();
      return;
    }
    if (GLOBAL_KEYS.includes(e.key)) {
      e.currentTarget.blur();
    }
  };

  return (
    <div
      className={`group group/favorite mb-2 compact:mb-1 compact:grid compact:grid-cols-[minmax(0,6.5rem)_minmax(0,1fr)_3rem] compact:items-center compact:gap-x-2 ${disabled ? 'opacity-50 cursor-not-allowed' : ''}`}
      ref={containerRef}
      data-speed-edit-id={speedEditId}
      onPointerDownCapture={disabled ? undefined : claimSpeedEdit}
    >
      <div className="flex justify-between items-center mb-1 compact:contents">
        <div className="flex items-center gap-1 min-w-0 compact:col-start-1 compact:row-start-1">
          <div
            className={`grid min-w-0 ${typeof label === 'string' && !disabled ? 'cursor-pointer' : ''}`}
            onClick={typeof label === 'string' && !disabled ? handleReset : undefined}
            onDoubleClick={typeof label === 'string' && !disabled ? handleReset : undefined}
            onMouseEnter={typeof label === 'string' && !disabled ? () => setIsLabelHovered(true) : undefined}
            onMouseLeave={typeof label === 'string' && !disabled ? () => setIsLabelHovered(false) : undefined}
          >
            <span
              aria-hidden={isLabelHovered && typeof label === 'string'}
              className={`col-start-1 row-start-1 text-sm compact:text-xs compact:truncate font-medium select-none transition-[opacity,color] duration-200 ease-in-out ${
                isAltPreviewShown ? 'text-accent' : 'text-text-secondary'
              } ${isLabelHovered && typeof label === 'string' ? 'opacity-0' : 'opacity-100'}`}
            >
              {label}
            </span>
            {typeof label === 'string' && (
              <span
                aria-hidden={!isLabelHovered}
                className={`col-start-1 row-start-1 text-sm compact:text-xs compact:truncate font-medium text-text-primary select-none transition-opacity duration-200 ease-in-out pointer-events-none ${
                  isLabelHovered ? 'opacity-100' : 'opacity-0'
                }`}
              >
                {t('ui.slider.reset')}
              </span>
            )}
          </div>
          {labelAddon}
        </div>
        <div
          className={`${ghostValue === undefined ? 'w-12' : 'min-w-12 whitespace-nowrap'} text-right compact:col-start-3 compact:row-start-1 compact:w-auto`}
        >
          {isEditing ? (
            <input
              className="w-full text-sm compact:text-xs text-right bg-card-active border border-gray-500 rounded-sm px-1 py-0 outline-none focus:ring-1 focus:ring-blue-500 text-text-primary"
              disabled={disabled}
              max={max}
              min={min}
              onBlur={handleInputCommit}
              onChange={handleInputChange}
              onKeyDown={handleInputKeyDown}
              ref={inputRef}
              step={step}
              type="text"
              value={inputValue}
            />
          ) : (
            <span
              className={`text-sm compact:text-xs compact:tabular-nums text-text-primary w-full text-right select-none ${disabled ? '' : 'cursor-text'}`}
              onClick={disabled ? undefined : handleValueClick}
              onDoubleClick={disabled ? undefined : handleReset}
              data-tooltip={disabled ? undefined : t('ui.slider.clickToEdit')}
            >
              {ghostValue !== undefined && (
                <span className="text-accent mr-1" data-tooltip={t('ui.slider.withBlendPad')}>
                  [{formatValue(ghostValue)}]
                </span>
              )}
              {formatValue(numericValue)}
              {suffix && <span className="text-[10px] align-top inline-block mt-0.5 ml-0.5">{suffix}</span>}
            </span>
          )}
        </div>
      </div>

      <div className="relative w-full h-5 compact:col-start-2 compact:row-start-1">
        <div
          className={`absolute top-1/2 left-0 w-full h-1.5 compact:h-1 -translate-y-1/4 rounded-full pointer-events-none ${
            trackClassName || 'bg-card-active'
          }`}
        />
        <div
          className="absolute top-1/2 h-1.5 compact:h-1 -translate-y-1/4 rounded-full pointer-events-none bg-accent/25"
          style={{
            left: `${Math.min(fillPercentage, originPercentage)}%`,
            width: `${Math.abs(fillPercentage - originPercentage)}%`,
          }}
        />
        {ghostValue !== undefined && (
          <div
            className="absolute w-0.5 h-3 -translate-x-1/2 rounded-full pointer-events-none bg-accent"
            style={{ left: `${toPercentage(ghostValue)}%`, top: 'calc(50% - 4.5px)' }}
          />
        )}
        <input
          ref={rangeInputRef}
          className={`absolute top-1/2 left-0 w-full h-1.5 appearance-none bg-transparent cursor-pointer m-0 p-0 slider-input compact:slider-thumb-sm z-10 ${
            isDragging ? 'slider-thumb-active' : ''
          } ${disabled ? 'cursor-not-allowed' : ''}`}
          disabled={disabled}
          style={{ margin: 0, touchAction: isDragging ? 'none' : 'pan-y' }}
          max={String(max)}
          min={String(min)}
          onChange={handleChange}
          onDoubleClick={handleReset}
          onKeyDown={handleRangeKeyDown}
          onMouseDown={handleMouseDown}
          onTouchStart={handleTouchStart}
          onTouchMove={handleTouchMove}
          onTouchEnd={handleTouchEnd}
          onTouchCancel={handleTouchEnd}
          step={String(step)}
          type="range"
          value={displayValue}
        />
      </div>
    </div>
  );
};

export default Slider;
