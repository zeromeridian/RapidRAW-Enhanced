import { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Loader2 } from 'lucide-react';
import Button from '../ui/Button';
import Switch from '../ui/Switch';
import Text from '../ui/Text';
import { TextVariants } from '../../types/typography';
import { useProcessStore } from '../../store/useProcessStore';
import AdjustmentTool from './AdjustmentTool';

interface AiEffectSectionProps {
  /** Its `ADJUSTMENT_SECTION_TOOLS` id. */
  toolId: string;
  title: string;
  enabled: boolean;
  onEnabledChange(enabled: boolean): void;
  isGenerating: boolean;
  generatingLabel: string;
  generationProgress?: number;
  /** Stops the running generation; given, switching the effect off while it runs calls it too. */
  onCancel?(): void;
  isMapMissing?: boolean;
  mapMissingLabel?: string;
  generateMapLabel?: string;
  onGenerateMap?(): void;
  children: ReactNode;
}

type EffectMapStatusProps = Pick<
  AiEffectSectionProps,
  | 'enabled'
  | 'isGenerating'
  | 'generatingLabel'
  | 'generationProgress'
  | 'onCancel'
  | 'isMapMissing'
  | 'mapMissingLabel'
  | 'generateMapLabel'
  | 'onGenerateMap'
  | 'children'
>;

/**
 * The controls of an effect that needs an AI map: a progress line while the map is generated
 * (with a bar and Cancel when the run reports progress and can stop), a prompt to generate it
 * when the effect is on without one (e.g. after a paste), else `children`.
 */
export function EffectMapStatus({
  enabled,
  isGenerating,
  generatingLabel,
  generationProgress,
  onCancel,
  isMapMissing = false,
  mapMissingLabel,
  generateMapLabel,
  onGenerateMap,
  children,
}: EffectMapStatusProps) {
  const { t } = useTranslation();
  const aiModelDownloadStatus = useProcessStore((state) => state.aiModelDownloadStatus);
  const progressDetail =
    aiModelDownloadStatus || (generationProgress !== undefined ? `${Math.round(generationProgress * 100)}%` : null);
  const showBar = !aiModelDownloadStatus && generationProgress !== undefined;

  if (isGenerating) {
    return (
      <div className="flex flex-col items-center justify-center gap-1 p-4 text-text-secondary text-center">
        <div className="flex items-center gap-2">
          <Loader2 size={16} className="animate-spin shrink-0" />
          <Text variant={TextVariants.label}>
            {aiModelDownloadStatus ? t('editor.masks.settings.aiModelDownloading') : generatingLabel}
          </Text>
        </div>
        {showBar && (
          <div className="w-full h-1.5 rounded-full bg-bg-primary overflow-hidden">
            <div
              className="h-full bg-accent transition-[width] duration-200"
              style={{ width: `${Math.min(100, (generationProgress ?? 0) * 100)}%` }}
            />
          </div>
        )}
        {progressDetail && (
          <Text variant={TextVariants.small} className="text-accent">
            {progressDetail}
          </Text>
        )}
        {onCancel && (
          <Button
            className="bg-surface text-text-primary border border-border-color hover:bg-card-active mt-1"
            onClick={onCancel}
          >
            {t('editor.ai.cancel')}
          </Button>
        )}
      </div>
    );
  }

  return (
    <>
      {enabled && isMapMissing && onGenerateMap && (
        <div className="flex flex-col gap-2 p-3 rounded-md bg-bg-primary">
          <Text variant={TextVariants.small} className="text-text-secondary">
            {mapMissingLabel}
          </Text>
          <Button className="bg-surface text-text-primary" onClick={onGenerateMap}>
            {generateMapLabel}
          </Button>
        </div>
      )}
      {children}
    </>
  );
}

/** A tool whose result depends on an AI model run; its switch sits in the heading, which names it. */
export default function AiEffectSection({
  toolId,
  title,
  enabled,
  onEnabledChange,
  isGenerating,
  generatingLabel,
  generationProgress,
  onCancel,
  isMapMissing = false,
  mapMissingLabel,
  generateMapLabel,
  onGenerateMap,
  children,
}: AiEffectSectionProps) {
  // Cancelling and switching off are one action: either stops the run and leaves the effect off.
  const handleEnabledChange = (next: boolean) => {
    if (!next && isGenerating) onCancel?.();
    onEnabledChange(next);
  };

  return (
    <AdjustmentTool
      id={toolId}
      title={title}
      titleClassName=""
      actions={
        <Switch
          className="relative shrink-0"
          label={title}
          hideLabel
          checked={enabled}
          onChange={handleEnabledChange}
        />
      }
    >
      <div
        className={`grid transition-all duration-300 ease-in-out ${
          enabled ? 'grid-rows-[1fr] opacity-100' : 'grid-rows-[0fr] opacity-0'
        }`}
      >
        <div className="overflow-hidden">
          <div className="space-y-4 compact:space-y-2 pt-4 compact:pt-2 pb-1">
            <EffectMapStatus
              enabled={enabled}
              isGenerating={isGenerating}
              generatingLabel={generatingLabel}
              generationProgress={generationProgress}
              onCancel={onCancel && (() => handleEnabledChange(false))}
              isMapMissing={isMapMissing}
              mapMissingLabel={mapMissingLabel}
              generateMapLabel={generateMapLabel}
              onGenerateMap={onGenerateMap}
            >
              {children}
            </EffectMapStatus>
          </div>
        </div>
      </div>
    </AdjustmentTool>
  );
}
