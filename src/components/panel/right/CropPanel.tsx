import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  FlipHorizontal,
  FlipVertical,
  Grid3x3,
  Loader2,
  RectangleHorizontal,
  RectangleVertical,
  RotateCcw,
  RotateCw,
  Ruler,
  Save,
  Wand2,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import { Adjustments, INITIAL_ADJUSTMENTS, SPEED_EDIT_ROTATION } from '../../../utils/adjustments';
import clsx from 'clsx';
import { CustomAspectRatio, Orientation } from '../../ui/AppProperties';
import { motion } from 'framer-motion';
import Text from '../../ui/Text';
import PanelHeader from '../../ui/PanelHeader';
import Slider from '../../ui/Slider';
import { TEXT_COLOR_KEYS, TextColors, TextVariants, TextWeights } from '../../../types/typography';
import { useEditorStore } from '../../../store/useEditorStore';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { useEditorActions } from '../../../hooks/useEditorActions';
import { calculateAreaPreservingCrop, calculateCenteredCrop, MAX_FINE_ROTATION } from '../../../utils/cropUtils';
import { Crop } from 'react-image-crop';

const BASE_RATIO = 1.618;
const ORIGINAL_RATIO = 0;
const RATIO_TOLERANCE = 0.01;

export type OverlayMode =
  'none' | 'thirds' | 'goldenTriangle' | 'goldenSpiral' | 'phiGrid' | 'armature' | 'diagonal' | 'center';

interface CropPreset {
  name: string;
  value: number | null;
  tooltip: string;
}

interface OverlayOption {
  id: OverlayMode;
  name: string;
  tooltip: string;
}

const greatestCommonDivisor = (a: number, b: number): number => (b === 0 ? a : greatestCommonDivisor(b, a % b));

const formatRatioLabel = (width: number, height: number): string => {
  if (Number.isInteger(width) && Number.isInteger(height)) {
    const divisor = greatestCommonDivisor(width, height);
    const reducedWidth = width / divisor;
    const reducedHeight = height / divisor;
    if (reducedWidth <= 99 && reducedHeight <= 99) {
      return `${reducedWidth}:${reducedHeight}`;
    }
  }
  return `${Number((width / height).toFixed(2))}:1`;
};

export default function CropPanel() {
  const { t } = useTranslation();
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );
  const selectedImage = useEditorStore((s) => s.selectedImage);
  const adjustments = useEditorStore((s) => s.adjustments);
  const isStraightenActive = useEditorStore((s) => s.isStraightenActive);
  const isAutoStraightening = useEditorStore((s) => s.isAutoStraightening);
  const activeOverlay = useEditorStore((s) => s.overlayMode);
  const setEditor = useEditorStore((s) => s.setEditor);
  const { setAdjustments, handleAutoStraighten } = useEditorActions();
  const [customW, setCustomW] = useState('');
  const [customH, setCustomH] = useState('');
  const [isRotationActive, setIsRotationActive] = useState(false);
  const [preferPortrait, setPreferPortrait] = useState(false);
  const [isEditingCustom, setIsEditingCustom] = useState(false);
  const [isCustomMode, setIsCustomMode] = useState(false);

  // The live angle while the slider or a crop corner is dragged (shared through the store).
  const liveRotation = useEditorStore((s) => s.liveRotation);
  const localRotationRef = useRef<number | null>(null);

  const PRESETS = useMemo<Array<CropPreset>>(
    () => [
      { name: t('editor.crop.presets.free.name'), value: null, tooltip: t('editor.crop.presets.free.desc') },
      {
        name: t('editor.crop.presets.original.name'),
        value: ORIGINAL_RATIO,
        tooltip: t('editor.crop.presets.original.desc'),
      },
      { name: t('editor.crop.presets.sq.name'), value: 1, tooltip: t('editor.crop.presets.sq.desc') },
      { name: t('editor.crop.presets.r54.name'), value: 5 / 4, tooltip: t('editor.crop.presets.r54.desc') },
      { name: t('editor.crop.presets.r43.name'), value: 4 / 3, tooltip: t('editor.crop.presets.r43.desc') },
      { name: t('editor.crop.presets.r32.name'), value: 3 / 2, tooltip: t('editor.crop.presets.r32.desc') },
      { name: t('editor.crop.presets.r169.name'), value: 16 / 9, tooltip: t('editor.crop.presets.r169.desc') },
      { name: t('editor.crop.presets.r219.name'), value: 21 / 9, tooltip: t('editor.crop.presets.r219.desc') },
      { name: t('editor.crop.presets.r6524.name'), value: 65 / 24, tooltip: t('editor.crop.presets.r6524.desc') },
    ],
    [t],
  );

  const savedAspectRatios = useMemo<Array<CustomAspectRatio>>(
    () =>
      (appSettings?.customAspectRatios ?? []).filter((ratio: CustomAspectRatio) => ratio.width > 0 && ratio.height > 0),
    [appSettings?.customAspectRatios],
  );

  const SAVED_PRESETS = useMemo<Array<CropPreset>>(
    () =>
      savedAspectRatios.map((ratio: CustomAspectRatio) => ({
        name: formatRatioLabel(ratio.width, ratio.height),
        value: ratio.width / ratio.height,
        tooltip: t('editor.crop.custom.savedTooltip', { ratio: `${ratio.width}:${ratio.height}` }),
      })),
    [savedAspectRatios, t],
  );

  const ALL_PRESETS = useMemo<Array<CropPreset>>(() => [...PRESETS, ...SAVED_PRESETS], [PRESETS, SAVED_PRESETS]);

  const OVERLAYS = useMemo<Array<OverlayOption>>(
    () => [
      { id: 'none', name: t('editor.crop.overlays.none.name'), tooltip: t('editor.crop.overlays.none.desc') },
      { id: 'thirds', name: t('editor.crop.overlays.thirds.name'), tooltip: t('editor.crop.overlays.thirds.desc') },
      {
        id: 'diagonal',
        name: t('editor.crop.overlays.diagonal.name'),
        tooltip: t('editor.crop.overlays.diagonal.desc'),
      },
      {
        id: 'goldenTriangle',
        name: t('editor.crop.overlays.triangle.name'),
        tooltip: t('editor.crop.overlays.triangle.desc'),
      },
      {
        id: 'goldenSpiral',
        name: t('editor.crop.overlays.spiral.name'),
        tooltip: t('editor.crop.overlays.spiral.desc'),
      },
      { id: 'phiGrid', name: t('editor.crop.overlays.phiGrid.name'), tooltip: t('editor.crop.overlays.phiGrid.desc') },
      {
        id: 'armature',
        name: t('editor.crop.overlays.armature.name'),
        tooltip: t('editor.crop.overlays.armature.desc'),
      },
      { id: 'center', name: t('editor.crop.overlays.center.name'), tooltip: t('editor.crop.overlays.center.desc') },
    ],
    [t],
  );

  const updateLocalRotation = useCallback(
    (val: number | null) => {
      localRotationRef.current = val;
      setEditor({ liveRotation: val });
    },
    [setEditor],
  );

  const setOverlay = useCallback((mode: OverlayMode) => setEditor({ overlayMode: mode }), [setEditor]);

  const setOverlayRotation = useCallback(
    (updater: React.SetStateAction<number>) => {
      setEditor((state) => ({
        overlayRotation: typeof updater === 'function' ? updater(state.overlayRotation) : updater,
      }));
    },
    [setEditor],
  );

  const lastSyncedRatio = useRef<number | null>(null);

  const { aspectRatio, rotation = 0, flipHorizontal = false, flipVertical = false, orientationSteps = 0 } = adjustments;

  useEffect(() => {
    if (isStraightenActive) {
      updateLocalRotation(null);
      setAdjustments((prev: Adjustments) => ({ ...prev, rotation: 0 }));
    }
  }, [isStraightenActive, setAdjustments, updateLocalRotation]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const activeTag = document.activeElement?.tagName.toLowerCase();
      if (activeTag === 'input' || activeTag === 'textarea') return;

      if (e.ctrlKey || e.metaKey) return;

      if (e.key.toLowerCase() === 'o') {
        e.preventDefault();

        if (e.shiftKey) {
          setOverlayRotation((prev) => (prev + 1) % 4);
        } else {
          const currentIndex = OVERLAYS.findIndex((o) => o.id === activeOverlay);
          const nextIndex = (currentIndex + 1) % OVERLAYS.length;
          setOverlay(OVERLAYS[nextIndex].id);
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [activeOverlay, setOverlay, setOverlayRotation, OVERLAYS]);

  useEffect(() => {
    return () => {
      setEditor({ liveRotation: null });
    };
  }, [setEditor]);

  const getEffectiveOriginalRatio = useCallback(() => {
    if (!selectedImage?.width || !selectedImage?.height) {
      return null;
    }
    const isSwapped = orientationSteps === 1 || orientationSteps === 3;
    const W = isSwapped ? selectedImage.height : selectedImage.width;
    const H = isSwapped ? selectedImage.width : selectedImage.height;
    return W > 0 && H > 0 ? W / H : null;
  }, [selectedImage, orientationSteps]);

  const activePreset = useMemo(() => {
    if (aspectRatio === null) {
      return PRESETS.find((p: CropPreset) => p.value === null);
    }

    const numericPresetMatch = ALL_PRESETS.find(
      (p: CropPreset) =>
        p.value &&
        p.value !== ORIGINAL_RATIO &&
        (Math.abs(aspectRatio - p.value) < RATIO_TOLERANCE || Math.abs(aspectRatio - 1 / p.value) < RATIO_TOLERANCE),
    );

    if (numericPresetMatch) {
      return numericPresetMatch;
    }

    const originalRatio = getEffectiveOriginalRatio();
    if (originalRatio && Math.abs(aspectRatio - originalRatio) < RATIO_TOLERANCE) {
      return PRESETS.find((p: CropPreset) => p.value === ORIGINAL_RATIO);
    }

    return null;
  }, [aspectRatio, getEffectiveOriginalRatio, PRESETS, ALL_PRESETS]);

  let orientation = Orientation.Horizontal;
  if (activePreset && activePreset.value && activePreset.value !== 1) {
    let baseRatio: number | null = activePreset.value;
    if (activePreset.value === ORIGINAL_RATIO) {
      baseRatio = getEffectiveOriginalRatio();
    }
    if (baseRatio && aspectRatio && Math.abs(aspectRatio - baseRatio) > RATIO_TOLERANCE) {
      orientation = Orientation.Vertical;
    }
  }

  const isCustomActive = aspectRatio !== null && (isCustomMode || !activePreset);
  const selectedPreset = isCustomActive ? null : activePreset;

  useEffect(() => {
    setIsCustomMode(false);
  }, [selectedImage?.path]);

  useEffect(() => {
    if (aspectRatio && aspectRatio !== 1) {
      setPreferPortrait(aspectRatio < 1);
    }
  }, [aspectRatio]);

  useEffect(() => {
    if (isCustomActive && aspectRatio && !isEditingCustom) {
      if (lastSyncedRatio.current === null || Math.abs(lastSyncedRatio.current - aspectRatio) > RATIO_TOLERANCE) {
        const h = 100;
        const w = aspectRatio * h;
        setCustomW(w.toFixed(1).replace(/\.0$/, ''));
        setCustomH(h.toString());
        lastSyncedRatio.current = aspectRatio;
      }
    } else if (!isCustomActive) {
      setCustomW('');
      setCustomH('');
      lastSyncedRatio.current = null;
    }
  }, [isCustomActive, aspectRatio, isEditingCustom]);

  const applyAspectRatio = useCallback(
    (newAspectRatio: number | null) => {
      if (newAspectRatio === null) {
        setAdjustments((prev: Adjustments) => ({ ...prev, aspectRatio: null }));
        return;
      }
      let newCrop: Crop | null = null;
      if (selectedImage?.width && selectedImage?.height) {
        newCrop =
          calculateAreaPreservingCrop(
            selectedImage.width,
            selectedImage.height,
            orientationSteps,
            newAspectRatio,
            rotation,
            adjustments.crop,
          ) ??
          calculateCenteredCrop(selectedImage.width, selectedImage.height, orientationSteps, newAspectRatio, rotation);
      }
      setAdjustments((prev: Adjustments) => ({ ...prev, aspectRatio: newAspectRatio, crop: newCrop }));
    },
    [selectedImage, orientationSteps, rotation, adjustments.crop, setAdjustments],
  );

  useEffect(() => {
    if (selectedPreset?.value === ORIGINAL_RATIO) {
      const newOriginalRatio = getEffectiveOriginalRatio();
      if (newOriginalRatio !== null && aspectRatio && Math.abs(aspectRatio - newOriginalRatio) > RATIO_TOLERANCE) {
        applyAspectRatio(newOriginalRatio);
      }
    }
  }, [orientationSteps, selectedPreset, aspectRatio, getEffectiveOriginalRatio, applyAspectRatio]);

  const handleCustomInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const { name, value } = e.target;
    if (name === 'customW') {
      setCustomW(value);
    } else if (name === 'customH') {
      setCustomH(value);
    }
  };

  const handleCustomInputFocus = () => {
    setIsEditingCustom(true);
  };

  const handleApplyCustomRatio = () => {
    setIsEditingCustom(false);
    const numW = parseFloat(customW);
    const numH = parseFloat(customH);

    if (numW > 0 && numH > 0) {
      const newAspectRatio = numW / numH;
      lastSyncedRatio.current = newAspectRatio;
      if (!adjustments?.aspectRatio || Math.abs(adjustments.aspectRatio - newAspectRatio) > RATIO_TOLERANCE) {
        applyAspectRatio(newAspectRatio);
      }
    }
  };

  const handleCustomInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      handleApplyCustomRatio();
      (e.target as HTMLInputElement).blur();
    } else if (e.key === 'Escape') {
      setIsEditingCustom(false);
      if (aspectRatio) {
        const h = 100;
        const w = aspectRatio * h;
        setCustomW(w.toFixed(1).replace(/\.0$/, ''));
        setCustomH(h.toString());
      }
      (e.target as HTMLInputElement).blur();
    }
  };

  const customRatioToSave = useMemo(() => {
    const numW = parseFloat(customW);
    const numH = parseFloat(customH);
    if (!(numW > 0) || !(numH > 0)) {
      return null;
    }

    const width = Math.max(numW, numH);
    const height = Math.min(numW, numH);
    const ratio = width / height;
    const isDuplicate = ALL_PRESETS.some(
      (p: CropPreset) => p.value && p.value !== ORIGINAL_RATIO && Math.abs(ratio - p.value) < RATIO_TOLERANCE,
    );

    return isDuplicate ? null : { width, height };
  }, [customW, customH, ALL_PRESETS]);

  const handleSaveCustomRatio = () => {
    if (!appSettings || !customRatioToSave) {
      return;
    }
    handleSettingsChange({ ...appSettings, customAspectRatios: [...savedAspectRatios, customRatioToSave] });
  };

  const handleRemoveSavedRatio = (index: number) => {
    if (!appSettings) {
      return;
    }
    handleSettingsChange({
      ...appSettings,
      customAspectRatios: savedAspectRatios.filter((_: CustomAspectRatio, i: number) => i !== index),
    });
  };

  const handlePresetClick = (preset: CropPreset) => {
    setIsCustomMode(false);

    if (preset.value === ORIGINAL_RATIO) {
      applyAspectRatio(getEffectiveOriginalRatio());
      return;
    }

    const targetRatio = preset.value;
    if (selectedPreset === preset && targetRatio && targetRatio !== 1) {
      const newRatio = 1 / (adjustments.aspectRatio ? adjustments.aspectRatio : 1);
      setPreferPortrait(newRatio < 1);
      applyAspectRatio(newRatio);
      return;
    }

    let newAspectRatio = targetRatio;
    if (targetRatio && targetRatio !== 1) {
      if (preferPortrait) {
        newAspectRatio = targetRatio > 1 ? 1 / targetRatio : targetRatio;
      } else {
        newAspectRatio = targetRatio > 1 ? targetRatio : targetRatio;
      }
    }

    applyAspectRatio(newAspectRatio);
  };

  const handleOrientationToggle = useCallback(() => {
    if (aspectRatio && aspectRatio !== 1) {
      const newRatio = 1 / aspectRatio;
      setPreferPortrait(newRatio < 1);
      applyAspectRatio(newRatio);
    }
  }, [aspectRatio, applyAspectRatio]);

  const handleReset = () => {
    setPreferPortrait(false);
    setIsEditingCustom(false);
    setIsCustomMode(false);
    lastSyncedRatio.current = null;
    updateLocalRotation(null);

    setOverlay('thirds');

    setAdjustments((prev: Adjustments) => ({
      ...prev,
      aspectRatio: INITIAL_ADJUSTMENTS.aspectRatio,
      crop: INITIAL_ADJUSTMENTS.crop,
      flipHorizontal: INITIAL_ADJUSTMENTS.flipHorizontal ?? false,
      flipVertical: INITIAL_ADJUSTMENTS.flipVertical ?? false,
      orientationSteps: INITIAL_ADJUSTMENTS.orientationSteps ?? 0,
      rotation: INITIAL_ADJUSTMENTS.rotation ?? 0,
    }));
  };

  const isPresetActive = (preset: CropPreset) => preset === selectedPreset;
  const isOrientationToggleDisabled = !aspectRatio || aspectRatio === 1 || selectedPreset?.value === ORIGINAL_RATIO;

  const fineRotation = useMemo(() => {
    return rotation || 0;
  }, [rotation]);

  const displayRotation = liveRotation ?? fineRotation;

  const handleFineRotationChange = (e: { target: { value: number | string } }) => {
    const newFineRotation = parseFloat(String(e.target.value));
    if (isRotationActive) {
      updateLocalRotation(newFineRotation);
    } else {
      setAdjustments((prev: Adjustments) => ({ ...prev, rotation: newFineRotation }));
    }
  };

  const handleStepRotate = (degrees: number) => {
    const increment = degrees > 0 ? 1 : 3;
    setAdjustments((prev: Adjustments) => {
      const newAspectRatio = prev.aspectRatio && prev.aspectRatio !== 0 ? 1 / prev.aspectRatio : null;
      const newOrientationSteps = ((prev.orientationSteps || 0) + increment) % 4;
      const newCrop =
        selectedImage?.width && selectedImage?.height
          ? calculateCenteredCrop(selectedImage.width, selectedImage.height, newOrientationSteps, newAspectRatio, 0)
          : null;
      return {
        ...prev,
        aspectRatio: newAspectRatio,
        orientationSteps: newOrientationSteps,
        rotation: 0,
        crop: newCrop,
      };
    });
  };

  const resetFineRotation = () => {
    updateLocalRotation(null);
    setAdjustments((prev: Partial<Adjustments>) => ({ ...prev, rotation: 0 }));
  };

  const handleOverlayCycle = () => {
    const currentIndex = OVERLAYS.findIndex((o) => o.id === activeOverlay);
    const nextIndex = (currentIndex + 1) % OVERLAYS.length;
    setOverlay(OVERLAYS[nextIndex].id);
  };

  const getOverlayTooltip = () => {
    const current = OVERLAYS.find((o) => o.id === activeOverlay);
    if (!current) return t('editor.crop.tooltips.compositionOverlay');
    const isRotatable = ['goldenSpiral', 'goldenTriangle'].includes(activeOverlay);
    const rotateHint = isRotatable ? t('editor.crop.tooltips.rotateHint') : '';
    return t('editor.crop.tooltips.overlayDetails', { name: current.name, rotateHint });
  };

  const getOrientationTooltip = () => {
    if (isOrientationToggleDisabled) {
      return t('editor.crop.tooltips.switchOrientation');
    }
    return orientation === Orientation.Vertical
      ? t('editor.crop.tooltips.switchToLandscape')
      : t('editor.crop.tooltips.switchToPortrait');
  };

  const handleDragStateChange = useCallback(
    (isDragging: boolean) => {
      if (isDragging) {
        setIsRotationActive(true);
        setEditor({ isRotationActive: true });
      } else {
        setIsRotationActive(false);
        setEditor({ isRotationActive: false });
        if (localRotationRef.current !== null) {
          const finalRot = localRotationRef.current;
          updateLocalRotation(null);
          setAdjustments((prev: Adjustments) => ({ ...prev, rotation: finalRot }));
        }
      }
    },
    [setEditor, updateLocalRotation, setAdjustments],
  );

  return (
    <div className="flex flex-col h-full">
      <PanelHeader
        title={t('editor.crop.title')}
        actions={
          <button
            className="p-2 rounded-full hover:bg-surface transition-colors"
            onClick={handleReset}
            data-tooltip={t('editor.crop.resetTooltip')}
          >
            <RotateCcw size={18} />
          </button>
        }
      />

      <div className="grow overflow-y-auto p-4 compact:p-2.5 space-y-8 compact:space-y-4">
        {selectedImage ? (
          <>
            <div className="space-y-4 compact:space-y-2">
              <Text variant={TextVariants.heading} className="mb-2 flex items-center justify-between compact:text-sm">
                {t('editor.crop.aspectRatioHeading')}
                <div className="flex items-center gap-2">
                  <button
                    className="p-1.5 rounded-md hover:bg-surface transition-colors"
                    onClick={handleOverlayCycle}
                    data-tooltip={getOverlayTooltip()}
                  >
                    <Grid3x3 size={16} />
                  </button>
                  <button
                    className="p-1.5 rounded-md hover:bg-surface disabled:opacity-50 disabled:cursor-not-allowed"
                    disabled={isOrientationToggleDisabled}
                    onClick={handleOrientationToggle}
                    data-tooltip={getOrientationTooltip()}
                  >
                    {orientation === Orientation.Vertical ? (
                      <RectangleVertical size={16} />
                    ) : (
                      <RectangleHorizontal size={16} />
                    )}
                  </button>
                </div>
              </Text>
              <div className="grid grid-cols-3 gap-2">
                {ALL_PRESETS.map((preset: CropPreset, index: number) => {
                  const savedIndex = index - PRESETS.length;
                  return (
                    <motion.div
                      className={clsx(
                        'relative group px-2 py-1.5 rounded-md transition-colors text-center cursor-pointer',
                        isPresetActive(preset) ? 'bg-accent' : 'bg-surface hover:bg-card-active',
                      )}
                      key={savedIndex < 0 ? preset.name : `saved-${savedIndex}`}
                      onClick={() => handlePresetClick(preset)}
                      data-tooltip={preset.tooltip}
                      whileTap={{ scale: 0.98 }}
                      transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                    >
                      <Text color={isPresetActive(preset) ? TextColors.button : TextColors.secondary}>
                        {preset.name}
                      </Text>
                      {savedIndex >= 0 && (
                        <button
                          className="absolute -top-1 -right-1 z-10 p-0.5 rounded-full bg-card-active text-text-secondary opacity-0 group-hover:opacity-100 hover:bg-red-500/20 hover:text-red-500 transition-all"
                          onClick={(e: React.MouseEvent) => {
                            e.stopPropagation();
                            handleRemoveSavedRatio(savedIndex);
                          }}
                          data-tooltip={t('editor.crop.custom.removeTooltip')}
                        >
                          <X size={10} />
                        </button>
                      )}
                    </motion.div>
                  );
                })}
              </div>
              <div>
                <motion.div
                  className={clsx(
                    'w-full px-2 py-1.5 rounded-md transition-colors cursor-pointer text-center',
                    isCustomActive ? 'bg-accent' : 'bg-surface hover:bg-card-active',
                  )}
                  onClick={() => {
                    const imageRatio = getEffectiveOriginalRatio();
                    let newAspectRatio = BASE_RATIO;
                    if (preferPortrait || (imageRatio && imageRatio < 1)) {
                      newAspectRatio = 1 / BASE_RATIO;
                    }
                    setIsCustomMode(true);
                    applyAspectRatio(newAspectRatio);
                  }}
                  data-tooltip={t('editor.crop.presets.custom.tooltip')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <Text color={isCustomActive ? TextColors.button : TextColors.secondary}>
                    {t('editor.crop.presets.custom.name')}
                  </Text>
                </motion.div>
                <div
                  className={clsx(
                    'mt-2 bg-surface p-2 rounded-md transition-opacity',
                    isCustomActive ? 'opacity-100' : 'opacity-50 pointer-events-none',
                  )}
                >
                  <div className="flex items-center justify-center gap-2">
                    <input
                      className="w-full bg-bg-primary text-center rounded-md p-1 border border-surface focus:border-accent focus:ring-accent text-text-secondary focus:text-text-primary"
                      min="0"
                      name="customW"
                      onBlur={handleApplyCustomRatio}
                      onChange={handleCustomInputChange}
                      onFocus={handleCustomInputFocus}
                      onKeyDown={handleCustomInputKeyDown}
                      placeholder={t('editor.crop.custom.wPlaceholder')}
                      data-tooltip={t('editor.crop.custom.wTooltip')}
                      type="number"
                      value={customW}
                    />
                    <X size={16} className={`shrink-0 ${TEXT_COLOR_KEYS[TextColors.secondary]}`} />
                    <input
                      className="w-full bg-bg-primary text-center rounded-md p-1 border border-surface focus:border-accent focus:ring-accent text-text-secondary focus:text-text-primary"
                      min="0"
                      name="customH"
                      onBlur={handleApplyCustomRatio}
                      onChange={handleCustomInputChange}
                      onFocus={handleCustomInputFocus}
                      onKeyDown={handleCustomInputKeyDown}
                      placeholder={t('editor.crop.custom.hPlaceholder')}
                      data-tooltip={t('editor.crop.custom.hTooltip')}
                      type="number"
                      value={customH}
                    />
                    <button
                      className="shrink-0 p-1.5 rounded-md text-text-secondary hover:bg-card-active hover:text-text-primary disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
                      disabled={!appSettings || !customRatioToSave}
                      onClick={handleSaveCustomRatio}
                      data-tooltip={t('editor.crop.custom.saveTooltip')}
                    >
                      <Save size={16} />
                    </button>
                  </div>
                </div>
              </div>
            </div>

            <div className="space-y-4 compact:space-y-2">
              <Text variant={TextVariants.heading} className="mb-2 compact:text-sm">
                {t('editor.crop.rotationHeading')}
              </Text>
              <div className="bg-surface px-4 compact:px-3 pt-3 compact:pt-2 pb-4 compact:pb-2.5 rounded-lg">
                <Slider
                  label={
                    <div className="flex items-center gap-2">
                      <button
                        onClick={() => {
                          setEditor((state) => {
                            const willBeActive = !state.isStraightenActive;
                            if (willBeActive) {
                              updateLocalRotation(null);
                              setAdjustments((prev: Adjustments) => ({ ...prev, rotation: 0 }));
                            }
                            return { isStraightenActive: willBeActive };
                          });
                        }}
                        className={clsx(
                          'p-1.5 rounded-md transition-colors',
                          isStraightenActive
                            ? 'bg-accent text-button-text'
                            : 'text-text-secondary hover:bg-card-active hover:text-text-primary',
                        )}
                        data-tooltip={t('editor.crop.tooltips.straighten')}
                      >
                        <Ruler size={14} />
                      </button>
                      <button
                        className="p-1.5 rounded-md text-text-secondary transition-colors cursor-pointer hover:bg-card-active hover:text-text-primary disabled:cursor-wait"
                        onClick={() => void handleAutoStraighten()}
                        data-tooltip={t('editor.crop.tooltips.autoStraighten')}
                        disabled={isAutoStraightening || !selectedImage?.isReady}
                      >
                        {isAutoStraightening ? <Loader2 size={14} className="animate-spin" /> : <Wand2 size={14} />}
                      </button>
                      <button
                        className="p-1.5 rounded-md text-text-secondary transition-colors cursor-pointer hover:bg-card-active hover:text-text-primary"
                        onClick={resetFineRotation}
                        data-tooltip={t('editor.crop.tooltips.resetFineRotation')}
                        disabled={displayRotation === 0}
                      >
                        <RotateCcw size={14} />
                      </button>
                    </div>
                  }
                  min={-MAX_FINE_ROTATION}
                  max={MAX_FINE_ROTATION}
                  step={0.1}
                  value={displayRotation}
                  defaultValue={0}
                  suffix="°"
                  onChange={handleFineRotationChange}
                  speedEditId={SPEED_EDIT_ROTATION}
                  onDragStateChange={handleDragStateChange}
                />
              </div>
            </div>

            <div className="space-y-4 compact:space-y-2">
              <Text variant={TextVariants.heading} className="mb-2 compact:text-sm">
                {t('editor.crop.orientationHeading')}
              </Text>
              <div className="grid grid-cols-2 gap-2">
                <motion.div
                  className="flex flex-col items-center justify-center p-3 compact:p-2 cursor-pointer rounded-lg transition-colors bg-surface text-text-secondary hover:bg-card-active hover:text-text-primary"
                  onClick={() => handleStepRotate(-90)}
                  data-tooltip={t('editor.crop.tooltips.rotateLeft')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <RotateCcw size={20} className="transition-none" />
                  <span className="text-xs mt-2 transition-none">{t('editor.crop.labels.rotateLeft')}</span>
                </motion.div>
                <motion.div
                  className="flex flex-col items-center justify-center p-3 compact:p-2 cursor-pointer rounded-lg transition-colors bg-surface text-text-secondary hover:bg-card-active hover:text-text-primary"
                  onClick={() => handleStepRotate(90)}
                  data-tooltip={t('editor.crop.tooltips.rotateRight')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <RotateCw size={20} className="transition-none" />
                  <span className="text-xs mt-2 transition-none">{t('editor.crop.labels.rotateRight')}</span>
                </motion.div>
                <motion.div
                  className={clsx(
                    'flex flex-col items-center justify-center p-3 compact:p-2 cursor-pointer rounded-lg transition-colors',
                    flipHorizontal
                      ? 'bg-accent text-button-text'
                      : 'bg-surface text-text-secondary hover:bg-card-active hover:text-text-primary',
                  )}
                  onClick={() =>
                    setAdjustments((prev: Adjustments) => ({
                      ...prev,
                      flipHorizontal: !prev.flipHorizontal,
                    }))
                  }
                  data-tooltip={t('editor.crop.tooltips.flipHoriz')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <FlipHorizontal size={20} className="transition-none" />
                  <span className="text-xs mt-2 transition-none">{t('editor.crop.labels.flipHoriz')}</span>
                </motion.div>
                <motion.div
                  className={clsx(
                    'flex flex-col items-center justify-center p-3 compact:p-2 cursor-pointer rounded-lg transition-colors',
                    flipVertical
                      ? 'bg-accent text-button-text'
                      : 'bg-surface text-text-secondary hover:bg-card-active hover:text-text-primary',
                  )}
                  onClick={() => setAdjustments((prev: Adjustments) => ({ ...prev, flipVertical: !prev.flipVertical }))}
                  data-tooltip={t('editor.crop.tooltips.flipVert')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <FlipVertical size={20} className="transition-none" />
                  <span className="text-xs mt-2 transition-none">{t('editor.crop.labels.flipVert')}</span>
                </motion.div>
              </div>
            </div>
          </>
        ) : (
          <Text
            variant={TextVariants.heading}
            color={TextColors.secondary}
            weight={TextWeights.normal}
            className="text-center mt-4"
          >
            {t('editor.ai.noImageSelected')}
          </Text>
        )}
      </div>
    </div>
  );
}
