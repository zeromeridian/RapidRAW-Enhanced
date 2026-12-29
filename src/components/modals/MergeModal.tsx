import { useState, useEffect, useCallback, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Cylinder,
  Focus,
  GalleryHorizontalEnd,
  Globe,
  Images,
  Loader2,
  Save,
  Square,
  SquaresUnite,
  TriangleAlert,
  WandSparkles,
  Waves,
  XCircle,
} from 'lucide-react';
import { AnimatePresence, motion } from 'framer-motion';
import clsx from 'clsx';
import Button from '../ui/Button';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Slider from '../ui/Slider';
import Switch from '../ui/Switch';
import Text from '../ui/Text';
import { TextColors, TextVariants } from '../../types/typography';
import {
  FocusStackMethod,
  FocusStackSettings,
  LongExposureSettings,
  MergeKind,
  MergeSettings,
  PanoramaProjectionMode,
  PanoramaSettings,
} from '../../utils/photoMerge';
import { MergeModalState } from '../../store/useUIStore';

const SETTINGS_COMMIT_DELAY_MS = 250;

type PreviewView = 'result' | 'depthMap';

const PROJECTION_OPTIONS = [
  { id: 'auto', label: 'modals.panorama.projectionAuto', icon: WandSparkles },
  { id: 'spherical', label: 'modals.panorama.projectionSpherical', icon: Globe },
  { id: 'cylindrical', label: 'modals.panorama.projectionCylindrical', icon: Cylinder },
  { id: 'perspective', label: 'modals.panorama.projectionPerspective', icon: Square },
] as const;

const FOCUS_METHODS = {
  detail: { label: 'modals.focusStack.methodDetail', hint: 'modals.focusStack.methodDetailHint' },
  smooth: { label: 'modals.focusStack.methodSmooth', hint: 'modals.focusStack.methodSmoothHint' },
} as const satisfies Record<FocusStackMethod, unknown>;

/**
 * Each kind's texts, from its own translated section (upstream moved the shared buttons to
 * `modals.merge`).
 */
const KIND_TEXT = {
  burstDenoise: {
    cancel: 'modals.burstDenoise.cancel',
    close: 'modals.burstDenoise.close',
    description: 'modals.burstDenoise.description',
    failed: 'modals.burstDenoise.failed',
    icon: GalleryHorizontalEnd,
    initializing: 'modals.burstDenoise.initializing',
    progress: 'modals.burstDenoise.merging',
    save: 'modals.burstDenoise.save',
    speedNotice: 'modals.burstDenoise.speedNotice',
    title: 'modals.burstDenoise.title',
  },
  focusStack: {
    cancel: 'modals.focusStack.cancel',
    close: 'modals.focusStack.close',
    description: 'modals.focusStack.description',
    failed: 'modals.focusStack.failed',
    icon: Focus,
    initializing: 'modals.focusStack.initializing',
    progress: 'modals.focusStack.stacking',
    save: 'modals.focusStack.save',
    speedNotice: 'modals.focusStack.speedNotice',
    title: 'modals.focusStack.title',
  },
  hdr: {
    cancel: 'modals.hdr.cancel',
    close: 'modals.hdr.close',
    description: 'modals.hdr.descriptionWithCount',
    failed: 'modals.hdr.failed',
    icon: Images,
    initializing: 'modals.hdr.initializing',
    progress: 'modals.hdr.merging',
    save: 'modals.hdr.save',
    speedNotice: 'modals.hdr.speedNotice',
    title: 'modals.hdr.title',
  },
  longExposure: {
    cancel: 'modals.longExposure.cancel',
    close: 'modals.longExposure.close',
    description: 'modals.longExposure.description',
    failed: 'modals.longExposure.failed',
    icon: Waves,
    initializing: 'modals.longExposure.initializing',
    progress: 'modals.longExposure.blending',
    save: 'modals.longExposure.save',
    speedNotice: 'modals.longExposure.speedNotice',
    title: 'modals.longExposure.title',
  },
  panorama: {
    cancel: 'modals.panorama.cancel',
    close: 'modals.panorama.close',
    description: 'modals.panorama.descCount',
    failed: 'modals.panorama.failed',
    icon: SquaresUnite,
    initializing: 'modals.panorama.initializing',
    progress: 'modals.panorama.stitchingProgress',
    save: 'modals.panorama.save',
    speedNotice: 'modals.panorama.speedNotice',
    title: 'modals.panorama.title',
  },
} as const satisfies Record<MergeKind, unknown>;

interface MergeModalProps {
  loadingImageUrl: string | null;
  onClose(): void;
  onCreateStackChange(createStack: boolean): void;
  /** Saves the merge and closes the dialog with the merged photo selected. */
  onSave(): Promise<void>;
  onSettingsChange(settings: MergeSettings): void;
  /** `previewSize`: the preview area's long side in device pixels. */
  onStart(previewSize: number): void;
  state: MergeModalState;
}

/**
 * Photo Merge's dialog (Plan item 108): upstream's `MergeModal` laid out like Lightroom Classic's
 * Merge Preview (owner 2026-12-28): a near full-window dialog, the preview filling the left at the
 * screen's resolution, the options in a column on the right, the merge starting as it opens and
 * the dialog closing once it is saved. Every kind of merge shares it.
 */
export default function MergeModal({
  loadingImageUrl,
  onClose,
  onCreateStackChange,
  onSave,
  onSettingsChange,
  onStart,
  state,
}: MergeModalProps) {
  const { t } = useTranslation();
  const {
    createStack,
    error,
    isOpen,
    isProcessing,
    isUpdatingPreview,
    kind,
    preview,
    progressMessage,
    settings,
    sourcePaths,
  } = state;
  const text = KIND_TEXT[kind];
  const ProgressIcon = text.icon;
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [previewView, setPreviewView] = useState<PreviewView>('result');
  const [draftSettings, setDraftSettings] = useState<MergeSettings>(settings);

  const mouseDownTarget = useRef<EventTarget | null>(null);
  const previewArea = useRef<HTMLDivElement>(null);
  const commitTimer = useRef<number | null>(null);
  const pendingSettings = useRef<MergeSettings | null>(null);
  const projectionNote = useRef<string | null>(null);
  const hasStarted = useRef(false);

  useEffect(() => {
    setDraftSettings(settings);
  }, [settings]);

  useEffect(() => {
    if (isOpen) {
      setIsMounted(true);
      const timer = setTimeout(() => setShow(true), 10);
      return () => clearTimeout(timer);
    }
    hasStarted.current = false;
    setShow(false);
    const timer = setTimeout(() => {
      setIsMounted(false);
      setIsSaving(false);
      setPreviewView('result');
    }, 300);
    return () => clearTimeout(timer);
  }, [isOpen]);

  // Starts once the preview area is laid out; its layout size ignores the opening zoom animation.
  useEffect(() => {
    const area = previewArea.current;
    if (!isOpen || !isMounted || !area || hasStarted.current) return;
    hasStarted.current = true;
    onStart(Math.round(Math.max(area.offsetWidth, area.offsetHeight) * window.devicePixelRatio));
  }, [isOpen, isMounted, onStart]);

  useEffect(
    () => () => {
      if (commitTimer.current !== null) {
        window.clearTimeout(commitTimer.current);
      }
    },
    [],
  );

  const flushSettings = useCallback(() => {
    if (commitTimer.current !== null) {
      window.clearTimeout(commitTimer.current);
      commitTimer.current = null;
    }
    if (pendingSettings.current) {
      onSettingsChange(pendingSettings.current);
      pendingSettings.current = null;
    }
  }, [onSettingsChange]);

  const updateSettings = (patch: Partial<PanoramaSettings & FocusStackSettings & LongExposureSettings>) => {
    const next = { ...draftSettings, ...patch } as MergeSettings;
    setDraftSettings(next);
    pendingSettings.current = next;
    if (commitTimer.current !== null) {
      window.clearTimeout(commitTimer.current);
    }
    commitTimer.current = window.setTimeout(flushSettings, SETTINGS_COMMIT_DELAY_MS);
  };

  const handleClose = useCallback(() => {
    if (isSaving) return;
    if (commitTimer.current !== null) {
      window.clearTimeout(commitTimer.current);
      commitTimer.current = null;
    }
    pendingSettings.current = null;
    onClose();
  }, [onClose, isSaving]);

  const handleBackdropMouseDown = (e: React.MouseEvent) => {
    mouseDownTarget.current = e.target;
  };

  const handleBackdropClick = (e: React.MouseEvent) => {
    if (e.target === e.currentTarget && mouseDownTarget.current === e.currentTarget) {
      handleClose();
    }
    mouseDownTarget.current = null;
  };

  const handleSave = async () => {
    flushSettings();
    setIsSaving(true);
    try {
      await onSave();
    } catch (e) {
      console.error(e);
      setIsSaving(false);
    }
  };

  const projectionLabel = (value: PanoramaProjectionMode) =>
    t(PROJECTION_OPTIONS.find((option) => option.id === value)?.label ?? 'modals.panorama.projectionAuto');

  if (kind === 'panorama' && !isUpdatingPreview) {
    const requested = (settings as PanoramaSettings).projection;
    let note = null;
    if (preview?.projection && requested === 'auto') {
      note = t('modals.panorama.autoProjectionUsed', { projection: projectionLabel(preview.projection) });
    } else if (preview?.projection && requested !== preview.projection) {
      note = t('modals.panorama.projectionFallback', {
        requested: projectionLabel(requested),
        projection: projectionLabel(preview.projection),
      });
    }
    projectionNote.current = note;
  }

  const renderProgress = () => (
    <div className="absolute inset-0 flex items-center justify-center">
      {loadingImageUrl && (
        <img src={loadingImageUrl} alt="" className="absolute inset-0 w-full h-full object-cover opacity-20 blur-sm" />
      )}
      <motion.div
        initial={{ opacity: 0, y: 20 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ delay: 0.1, duration: 0.4 }}
        className="relative flex flex-col items-center px-12"
      >
        <ProgressIcon className="w-10 h-10 text-accent mb-4" />
        <Text variant={TextVariants.title} className="mb-2 text-center">
          {t(text.progress)}
        </Text>
        <Text className="text-center font-mono h-6 flex justify-center items-center">
          {progressMessage || t(text.initializing)}
        </Text>
        <div className="mt-8 w-64 h-1 bg-surface rounded-full overflow-hidden relative shadow-xs">
          <motion.div
            className="absolute inset-y-0 w-[80%] bg-linear-to-r from-transparent via-accent to-transparent mix-blend-screen"
            style={{ filter: 'blur(3px)' }}
            animate={{ x: ['-150%', '150%'] }}
            transition={{ repeat: Infinity, duration: 1.5, ease: [0.4, 0, 0.2, 1] }}
          />
          <motion.div
            className="absolute inset-y-0 w-[40%] bg-linear-to-r from-transparent via-white/90 to-transparent"
            style={{ filter: 'blur(1px)' }}
            animate={{ x: ['-250%', '250%'] }}
            transition={{ repeat: Infinity, duration: 1.5, ease: [0.4, 0, 0.2, 1] }}
          />
        </div>
        <Text variant={TextVariants.small} className="mt-6 text-center max-w-xs opacity-60">
          {t(text.speedNotice)}
        </Text>
      </motion.div>
    </div>
  );

  const renderPreviewArea = () => {
    if (error) {
      return (
        <div className="absolute inset-0 flex flex-col items-center justify-center px-8">
          <XCircle className="w-12 h-12 text-red-500 mb-6" />
          <Text variant={TextVariants.title} className="mb-2 text-center">
            {t(text.failed)}
          </Text>
          <Text className="text-center p-4 rounded-lg bg-bg-primary max-w-md mt-2 leading-relaxed">
            {String(error)}
          </Text>
        </div>
      );
    }
    if (isProcessing || !preview) return renderProgress();
    return (
      <>
        <img
          src={(previewView === 'depthMap' && preview.overlayBase64) || preview.base64}
          alt={t(text.title)}
          className="absolute inset-0 w-full h-full object-contain"
          draggable={false}
        />
        {preview.overlayBase64 && (
          <SegmentedSwitch<PreviewView>
            className="absolute bottom-3 left-1/2 -translate-x-1/2 w-56 p-1 rounded-lg bg-surface/90 shadow-lg"
            options={[
              { value: 'result', label: t('modals.focusStack.result') },
              { value: 'depthMap', label: t('modals.focusStack.depthMap') },
            ]}
            value={previewView}
            onChange={setPreviewView}
          />
        )}
        <AnimatePresence>
          {isUpdatingPreview && (
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.15 }}
              className="absolute inset-0 flex items-center justify-center bg-black/30"
            >
              <Loader2 className="w-8 h-8 animate-spin text-white" />
            </motion.div>
          )}
        </AnimatePresence>
      </>
    );
  };

  const renderStatus = () => {
    if (!preview || isProcessing || error) return null;
    return (
      <div className="flex flex-wrap items-center justify-between gap-2 mt-2 min-h-5">
        <Text variant={TextVariants.small}>
          {isSaving && progressMessage
            ? progressMessage
            : t('modals.merge.outputInfo', {
                images: preview.imageCount,
                width: preview.width,
                height: preview.height,
              })}
        </Text>
        {(preview.excludedCount > 0 || preview.unalignedCount > 0) && (
          <Text as="div" variant={TextVariants.small} color={TextColors.accent} className="flex items-center gap-1.5">
            <TriangleAlert size={14} />
            {preview.excludedCount > 0
              ? t('modals.merge.excludedImages', { count: preview.excludedCount })
              : t('modals.merge.unalignedImages', { count: preview.unalignedCount })}
          </Text>
        )}
      </div>
    );
  };

  const renderPanoramaOptions = (panorama: PanoramaSettings) => (
    <>
      <div>
        <Text variant={TextVariants.heading} className="mb-2">
          {t('modals.panorama.projection')}
        </Text>
        <div className="flex flex-col gap-1" role="radiogroup">
          {PROJECTION_OPTIONS.map(({ id, label, icon: Icon }) => (
            <button
              aria-checked={panorama.projection === id}
              className={clsx(
                'flex items-center gap-2 px-3 py-1.5 rounded-md text-sm text-left transition-colors',
                panorama.projection === id
                  ? 'bg-accent text-button-text shadow-sm'
                  : 'bg-bg-primary text-text-secondary hover:bg-card-active hover:text-text-primary',
              )}
              key={id}
              onClick={() => updateSettings({ projection: id })}
              role="radio"
            >
              <Icon size={14} />
              {t(label)}
            </button>
          ))}
        </div>
        <Text variant={TextVariants.small} className="mt-2 min-h-8">
          {projectionNote.current}
        </Text>
      </div>
      <Slider
        label={t('modals.panorama.boundaryWarp')}
        min={0}
        max={100}
        step={1}
        defaultValue={0}
        value={panorama.boundaryWarp}
        onChange={(e) => updateSettings({ boundaryWarp: Number(e.target.value) })}
        fillOrigin="min"
      />
    </>
  );

  const renderFocusStackOptions = ({ method }: FocusStackSettings) => (
    <div>
      <Text variant={TextVariants.heading} className="mb-2">
        {t('modals.focusStack.method')}
      </Text>
      <SegmentedSwitch
        className="p-1 rounded-md bg-bg-primary"
        options={(['detail', 'smooth'] as const).map((value) => ({ value, label: t(FOCUS_METHODS[value].label) }))}
        value={method}
        onChange={(next) => updateSettings({ method: next })}
      />
      <Text variant={TextVariants.small} className="mt-2 min-h-8">
        {t(FOCUS_METHODS[method].hint)}
      </Text>
    </div>
  );

  const renderOptions = () => {
    const isLocked = !preview || isProcessing || isSaving || !!error;
    return (
      <div className={clsx('flex flex-col gap-6', isLocked && 'opacity-50 pointer-events-none')}>
        {kind === 'panorama' && renderPanoramaOptions(draftSettings as PanoramaSettings)}
        {kind === 'focusStack' && renderFocusStackOptions(draftSettings as FocusStackSettings)}
        <div className="space-y-3">
          {'autoCrop' in draftSettings && (
            <Switch
              label={t('modals.merge.autoCrop')}
              checked={draftSettings.autoCrop}
              onChange={(autoCrop) => updateSettings({ autoCrop })}
              tooltip={t('modals.merge.autoCropHint')}
            />
          )}
          {kind === 'longExposure' && (
            <Switch
              label={t('modals.longExposure.smoothMotion')}
              checked={(draftSettings as LongExposureSettings).smoothMotion}
              onChange={(smoothMotion) => updateSettings({ smoothMotion })}
              tooltip={t('modals.longExposure.smoothMotionHint')}
            />
          )}
          {kind === 'panorama' && (
            <Switch
              label={t('modals.panorama.exposureCompensation')}
              checked={(draftSettings as PanoramaSettings).exposureCompensation}
              onChange={(exposureCompensation) => updateSettings({ exposureCompensation })}
              tooltip={t('modals.panorama.exposureCompensationHint')}
            />
          )}
          <Switch
            label={t('modals.merge.createStack')}
            checked={createStack}
            onChange={onCreateStackChange}
            tooltip={t('modals.merge.createStackHint')}
          />
        </div>
      </div>
    );
  };

  const renderButtons = () => (
    <div className={clsx('flex justify-end gap-2', isSaving && 'opacity-50 pointer-events-none')}>
      <button
        onClick={handleClose}
        className="px-4 py-2 rounded-md text-text-secondary hover:bg-card-active transition-colors text-sm"
      >
        {preview || error ? t(text.close) : t(text.cancel)}
      </button>
      {!error && (
        <Button onClick={handleSave} disabled={!preview || isSaving || isProcessing || isUpdatingPreview}>
          {isSaving ? <Loader2 className="animate-spin mr-2" size={16} /> : <Save className="mr-2" size={16} />}
          {isSaving ? t('modals.merge.saving') : t(text.save)}
        </Button>
      )}
    </div>
  );

  if (!isMounted) return null;

  return (
    <div
      className={clsx(
        'fixed inset-0 flex items-center justify-center z-50 bg-black/40 backdrop-blur-xs transition-opacity duration-300 ease-in-out',
        show ? 'opacity-100' : 'opacity-0',
      )}
      onMouseDown={handleBackdropMouseDown}
      onClick={handleBackdropClick}
    >
      <div
        className={clsx(
          'bg-surface rounded-xl shadow-2xl p-5 w-[94vw] h-[90vh] flex gap-5 transform transition-all duration-300 ease-out',
          show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4',
        )}
        onClick={(e) => e.stopPropagation()}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="flex-1 min-w-0 flex flex-col">
          <div
            ref={previewArea}
            className="relative flex-1 min-h-0 bg-[#111] rounded-lg overflow-hidden border border-surface select-none"
          >
            {renderPreviewArea()}
          </div>
          {renderStatus()}
        </div>
        <div className="w-72 shrink-0 flex flex-col">
          <Text variant={TextVariants.title}>{t(text.title)}</Text>
          <Text variant={TextVariants.small} className="mt-1 mb-6 text-text-secondary">
            {t(text.description, { count: sourcePaths.length })}
          </Text>
          <div className="flex-1 min-h-0 overflow-y-auto">{renderOptions()}</div>
          <div className="pt-4 mt-4 border-t border-surface/50">{renderButtons()}</div>
        </div>
      </div>
    </div>
  );
}
