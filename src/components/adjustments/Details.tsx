import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { Info } from 'lucide-react';
import Slider, { SliderChangeEvent } from '../ui/Slider';
import Text from '../ui/Text';
import Button from '../ui/Button';
import { TextVariants } from '../../types/typography';
import { Adjustments, DEHAZE_VERSION, DetailsAdjustment } from '../../utils/adjustments';
import { AppSettings, Invokes } from '../ui/AppProperties';
import AiEffectSection from './AiEffectSection';
import AdjustmentSlider from './AdjustmentSlider';
import AdjustmentTool from './AdjustmentTool';
import { useEditorStore } from '../../store/useEditorStore';

interface DetailsPanelProps {
  adjustments: Adjustments;
  setAdjustments(adjustments: Partial<Adjustments>): any;
  appSettings: AppSettings | null;
  isForMask?: boolean;
  onDragStateChange?: (isDragging: boolean) => void;
}

export default function DetailsPanel({
  adjustments,
  setAdjustments,
  appSettings,
  isForMask = false,
  onDragStateChange,
}: DetailsPanelProps) {
  const { t } = useTranslation();
  const aiDenoiseProgress = useEditorStore((state) =>
    state.selectedImage ? state.aiDenoiseProgress[state.selectedImage.path] : undefined,
  );
  const aiUpscaleProgress = useEditorStore((state) =>
    state.selectedImage ? state.aiUpscaleProgress[state.selectedImage.path] : undefined,
  );

  const cancelGeneration = (command: Invokes.CancelAiDenoise | Invokes.CancelAiUpscale) => {
    const path = useEditorStore.getState().selectedImage?.path;
    if (!path) return;
    invoke(command, { path }).catch((error) => console.error('Failed to cancel the AI run:', error));
  };

  const handleAdjustmentChange = (key: string, value: string) => {
    const numericValue = parseInt(value, 10);
    setAdjustments((prev: Partial<Adjustments>) => ({ ...prev, [key]: numericValue }));
  };

  const sliderProps = { adjustments, setAdjustments, isForMask, onDragStateChange };
  const adjustmentVisibility = appSettings?.adjustmentVisibility || {};

  return (
    <div className="contents">
      {adjustmentVisibility.sharpening !== false && (
        <AdjustmentTool id="sharpening">
          <AdjustmentSlider control={DetailsAdjustment.Sharpness} {...sliderProps} />
          <AdjustmentSlider control={DetailsAdjustment.SharpnessThreshold} {...sliderProps} />
        </AdjustmentTool>
      )}

      {adjustmentVisibility.presence !== false && (
        <AdjustmentTool id="presence">
          <AdjustmentSlider control={DetailsAdjustment.Clarity} {...sliderProps} />
          <AdjustmentSlider control={DetailsAdjustment.Dehaze} {...sliderProps} />
          {!isForMask && adjustments.dehazeVersion < DEHAZE_VERSION && (
            <div className="mb-2 p-3 bg-surface rounded-md border border-surface flex flex-col gap-2">
              <Text as="div" variant={TextVariants.small} className="flex items-center gap-2">
                <Info size={16} className="shrink-0" />
                {t('adjustments.details.previousDehaze')}
              </Text>
              <Button
                className="bg-surface text-text-primary w-full"
                onClick={() =>
                  setAdjustments((prev: Partial<Adjustments>) => ({ ...prev, dehazeVersion: DEHAZE_VERSION }))
                }
              >
                {t('adjustments.details.useUpdatedDehaze')}
              </Button>
            </div>
          )}
          <AdjustmentSlider control={DetailsAdjustment.Structure} {...sliderProps} />
          {!isForMask && <AdjustmentSlider control={DetailsAdjustment.Centré} {...sliderProps} />}
        </AdjustmentTool>
      )}

      {adjustmentVisibility.noiseReduction !== false && (
        <AdjustmentTool id="noiseReduction">
          <AdjustmentSlider control={DetailsAdjustment.LumaNoiseReduction} {...sliderProps} />
          <AdjustmentSlider control={DetailsAdjustment.ColorNoiseReduction} {...sliderProps} />
        </AdjustmentTool>
      )}

      {!isForMask && adjustmentVisibility.noiseReduction !== false && (
        <AiEffectSection
          toolId="aiDenoise"
          title={t('adjustments.details.aiDenoise')}
          enabled={!!adjustments.aiDenoiseEnabled}
          onEnabledChange={(enabled: boolean) =>
            setAdjustments((prev: Partial<Adjustments>) => ({ ...prev, aiDenoiseEnabled: enabled }))
          }
          isGenerating={aiDenoiseProgress !== undefined}
          generatingLabel={t('editor.ai.denoising')}
          generationProgress={aiDenoiseProgress}
          onCancel={() => cancelGeneration(Invokes.CancelAiDenoise)}
        >
          <Slider
            label={t('adjustments.effects.amount')}
            max={100}
            min={0}
            defaultValue={100}
            onChange={(e: SliderChangeEvent) =>
              handleAdjustmentChange(DetailsAdjustment.AiDenoiseAmount, String(e.target.value))
            }
            step={1}
            value={adjustments.aiDenoiseAmount ?? 100}
            onDragStateChange={onDragStateChange}
            fillOrigin="min"
          />
          <Slider
            label={t('adjustments.details.aiDenoiseDetail')}
            max={100}
            min={0}
            onChange={(e: SliderChangeEvent) =>
              handleAdjustmentChange(DetailsAdjustment.AiDenoiseDetail, String(e.target.value))
            }
            step={1}
            value={adjustments.aiDenoiseDetail ?? 0}
            onDragStateChange={onDragStateChange}
          />
        </AiEffectSection>
      )}

      {!isForMask && (
        <AiEffectSection
          toolId="superResolution"
          title={t('adjustments.details.aiUpscale')}
          enabled={!!adjustments.aiUpscaleEnabled}
          onEnabledChange={(enabled: boolean) =>
            setAdjustments((prev: Partial<Adjustments>) => ({ ...prev, aiUpscaleEnabled: enabled }))
          }
          isGenerating={aiUpscaleProgress !== undefined}
          generatingLabel={t('editor.ai.upscaling')}
          generationProgress={aiUpscaleProgress}
          onCancel={() => cancelGeneration(Invokes.CancelAiUpscale)}
        >
          <Slider
            label={t('adjustments.details.aiUpscaleDetail')}
            max={100}
            min={0}
            defaultValue={30}
            onChange={(e: SliderChangeEvent) =>
              handleAdjustmentChange(DetailsAdjustment.AiUpscaleDetail, String(e.target.value))
            }
            step={1}
            value={adjustments.aiUpscaleDetail ?? 30}
            onDragStateChange={onDragStateChange}
            fillOrigin="min"
          />
        </AiEffectSection>
      )}
    </div>
  );
}
