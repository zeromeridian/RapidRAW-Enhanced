import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Eye,
  EyeOff,
  FileInput,
  FilePlus,
  Hash,
  ImagePlus,
  Images,
  Loader2,
  ScanEye,
  SquareSplitHorizontal,
  Trash2,
  Type,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import Filmstrip from '../panel/Filmstrip';
import { TOOLBAR_ROW } from '../panel/editor/EditorToolbar';
import Text from '../ui/Text';
import { TOOLBAR_ICON_SIZE, ToolbarDivider, toolbarButtonClass } from '../ui/Toolbar';
import { ImageFile, Invokes, ThumbnailAspectRatio } from '../ui/AppProperties';
import ExportLutModal from './ExportLutModal';
import LayerInspector from './LayerInspector';
import LayerList from './LayerList';
import LutPreview from './LutPreview';
import MatchPanel from './MatchPanel';
import PointOverlay from './PointOverlay';
import PointTools from './PointTools';
import ProjectSettings from './ProjectSettings';
import TestChartTile from './TestChartTile';
import { Readout } from './ToneRange';
import { BAR_BUTTON, SECONDARY_BUTTON } from './styles';
import Button from '../ui/Button';
import { useContextMenu } from '../../context/ContextMenuContext';
import { useLibraryStore } from '../../store/useLibraryStore';
import {
  type ReadoutMode,
  TEST_CHART,
  activeLutEdit,
  isLutStudioDirty,
  newLutProject,
  pickPreviewPhotos,
  refreshLutBaseStatus,
  removePreviewPhoto,
  sealLutHistory,
  selectedLutPoints,
  setLutReadouts,
  shownLutPoint,
  shownPreviewPhoto,
  toggleLutMatching,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { useUIStore } from '../../store/useUIStore';
import {
  type DecomposeView,
  type Lattice,
  type LayerDefaults,
  type MatchView,
  type Photo,
  type Project,
  bake,
  bakeArea,
  bakeRange,
  checkTargets,
  colourNames,
  layerDefaults,
  renderPhoto,
  testChart,
} from '../../utils/lutStudio/api';
import { compare } from '../../utils/lutStudio/check';
import { BASE_ID, addSuggestion, editLayer, findLayer } from '../../utils/lutStudio/model';
import type { CompareMode, PreviewRenderer } from '../../utils/lutStudio/renderer';
import { type ReadoutText, accuracy } from '../../utils/lutStudio/words';
import { TextColors, TextVariants } from '../../types/typography';

/** While a control moves, the preview bakes this coarse lattice for speed (Huebend's `FAST`)… */
const LIVE_LATTICE_SIZE = 33;
/** …and this long after the last change, the export size, so it shows exactly the cube that is exported. */
const SETTLE_MS = 180;

/** The preview's views, as toolbar tiles (Before shows the photo without the look, as Develop's Show Original). */
const COMPARE_MODES: ReadonlyArray<{ mode: CompareMode; Icon: LucideIcon }> = [
  { mode: 'before', Icon: EyeOff },
  { mode: 'split', Icon: SquareSplitHorizontal },
  { mode: 'after', Icon: Eye },
];
/** How readouts read: a short description or numbers. */
const READOUT_MODES: ReadonlyArray<{ mode: ReadoutMode; Icon: LucideIcon }> = [
  { mode: 'words', Icon: Type },
  { mode: 'numbers', Icon: Hash },
];

/** The core's param defaults, fetched once. */
let defaultsRequest: Promise<LayerDefaults> | null = null;

function useLayerDefaults() {
  const [defaults, setDefaults] = useState<LayerDefaults | null>(null);
  useEffect(() => {
    defaultsRequest ??= layerDefaults();
    defaultsRequest.then(setDefaults).catch((err) => console.error('Failed to read layer defaults:', err));
  }, []);
  return defaults;
}

/** A value that follows `load` for the latest `key`; earlier loads that finish later are dropped. */
function useLatest<K, V>(key: K | null, load: (key: K) => Promise<V>) {
  const [state, setState] = useState<{ value: V | null; error: string | null; isLoading: boolean }>({
    value: null,
    error: null,
    isLoading: false,
  });
  useEffect(() => {
    if (key === null) {
      setState({ value: null, error: null, isLoading: false });
      return;
    }
    let isActive = true;
    setState((old) => ({ ...old, isLoading: true }));
    load(key)
      .then((value) => isActive && setState({ value, error: null, isLoading: false }))
      .catch((err) => isActive && setState({ value: null, error: String(err), isLoading: false }));
    return () => {
      isActive = false;
    };
  }, [key, load]);
  return state;
}

/** Develop's edit of `path` when it is the photo open there (it may not be saved yet), else null. */
const activeAdjustmentsOf = (path: string) => {
  const { activePath, activeAdjustments } = activeLutEdit();
  return activePath === path ? activeAdjustments : null;
};

const renderShownPhoto = (path: string): Promise<Photo> =>
  path === TEST_CHART ? testChart() : renderPhoto(path, activeAdjustmentsOf(path));

type DecomposedView = Extract<DecomposeView, { kind: 'fits' }>;

/** A Turn into sliders result's Grade without its leftover, at the export size: "Sliders alone". */
const bakeSlidersAlone = (view: DecomposedView) => {
  const alone = editLayer(view.project, view.residual_id, (layer) => ({ ...layer, enabled: false }));
  return bake(alone, alone.export.size);
};

/** The result whose report is shown: the base is selected and its Turn into sliders result fits. */
const shownDecomposition = (state: ReturnType<typeof useLutStudioStore.getState>) => {
  const { decomposition } = state;
  return state.selectedId === BASE_ID &&
    decomposition !== null &&
    decomposition !== 'running' &&
    decomposition.kind === 'fits'
    ? decomposition
    : null;
};

/** A match's suggestion and the project it would join, while matching and before it is added as a layer. */
type Suggestion = { project: Project; view: MatchView };

/** The project with the suggestion added, at the export size: "With Suggestion". */
const bakeWithSuggestion = ({ project, view }: Suggestion) => {
  const suggested = addSuggestion(project, view.group, view.params).project;
  return bake(suggested, suggested.export.size);
};

/** The shown match's view, while matching and before its suggestion is added. */
const shownMatchView = (state: ReturnType<typeof useLutStudioStore.getState>) => {
  const { match } = state;
  return state.isMatching && !state.isMatchAdded && match !== null && match !== 'running' && match.kind === 'matched'
    ? match
    : null;
};

/** What the preview shows instead of the look: a layer's tone range ("Show where it applies"), or the look
 *  with what a point leaves alone dimmed (Show area). */
type LatticeView = { kind: 'range'; layerId: string } | { kind: 'area'; layerId: string; index: number };

const bakeView = (project: Project, view: LatticeView | null, size: number) =>
  view?.kind === 'range'
    ? bakeRange(project, view.layerId, size)
    : view?.kind === 'area'
      ? bakeArea(project, view.layerId, view.index, size)
      : bake(project, size);

/**
 * The project's look as a lattice: each change bakes coarse at once and at the export size once changes
 * settle. One bake runs at a time; changes meanwhile are baked next, at the larger size asked for. With
 * `view` it bakes that instead of the look.
 */
function useLookLattice(project: Project | null, view: LatticeView | null) {
  const [lattice, setLattice] = useState<Lattice | null>(null);
  const [error, setError] = useState<string | null>(null);
  const latest = useRef({ project, view });
  latest.current = { project, view };
  const queue = useRef<{ isRunning: boolean; nextSize: number | null }>({ isRunning: false, nextSize: null });

  const request = useCallback((size: number) => {
    const state = queue.current;
    if (state.isRunning) {
      state.nextSize = Math.max(state.nextSize ?? 0, size);
      return;
    }
    const { project: current, view: currentView } = latest.current;
    if (!current) return;
    state.isRunning = true;
    bakeView(current, currentView, size)
      .then((next) => {
        setLattice(next);
        setError(null);
      })
      .catch((err) => setError(String(err)))
      .finally(() => {
        state.isRunning = false;
        const next = state.nextSize;
        state.nextSize = null;
        if (next !== null) request(next);
      });
  }, []);

  useEffect(() => {
    if (!project) return;
    const full = project.export.size;
    request(Math.min(LIVE_LATTICE_SIZE, full));
    const timer = setTimeout(() => request(full), SETTLE_MS);
    return () => clearTimeout(timer);
  }, [project, view, request]);

  return { lattice, error };
}

/** The view the preview bakes: "Show where it applies" for the selected layer, or Show area for its
 *  selected point; the same object while they stay the same, so it bakes only when they change. */
function useLatticeView(): LatticeView | null {
  const rangeLayerId = useLutStudioStore((state) =>
    state.isShowingRange && state.project ? (findLayer(state.project, state.selectedId)?.id ?? null) : null,
  );
  const areaLayerId = useLutStudioStore((state) =>
    state.isShowingArea && shownLutPoint(state) !== null ? state.selectedId : null,
  );
  const areaIndex = useLutStudioStore(shownLutPoint);
  return useMemo(
    () =>
      areaLayerId !== null && areaIndex !== null
        ? { kind: 'area', layerId: areaLayerId, index: areaIndex }
        : rangeLayerId !== null
          ? { kind: 'range', layerId: rangeLayerId }
          : null,
    [rangeLayerId, areaLayerId, areaIndex],
  );
}

/** Check Accuracy: runs test colours through the preview's shader on the GPU and compares them with the cube
 *  that would be exported. Its result is for the project it checked, so it goes when the project changes. */
function useAccuracyCheck(project: Project | null) {
  const { t } = useTranslation();
  const measureRef = useRef<PreviewRenderer['measure'] | null>(null);
  const [result, setResult] = useState<{ readout: ReadoutText; isOk: boolean } | 'checking' | null>(null);
  useEffect(() => setResult(null), [project]);

  const run = async () => {
    const measure = measureRef.current;
    if (!project) return;
    if (!measure) {
      const notShowing = t('lutStudio.accuracy.notShowing');
      setResult({ readout: { words: notShowing, numbers: notShowing }, isOk: false });
      return;
    }
    setResult('checking');
    try {
      const [targets, exported] = await Promise.all([checkTargets(project), bake(project, project.export.size)]);
      const compared = compare(
        targets.inputs,
        targets.expected,
        measure(targets.inputs, targets.width, targets.height, exported),
      );
      const [worst] = compared.pass ? [null] : await colourNames([compared.worst]);
      if (useLutStudioStore.getState().project === project) {
        setResult({ readout: accuracy(compared, targets.size, worst), isOk: compared.pass });
      }
    } catch (err) {
      const failed = t('lutStudio.accuracy.failed', { error: String(err) });
      setResult({ readout: { words: failed, numbers: failed }, isOk: false });
    }
  };
  return { measureRef, result, run };
}

interface LutStudioViewProps {
  requestThumbnails(paths: string[]): void;
  thumbnailAspectRatio: ThumbnailAspectRatio;
}

/**
 * LUT Studio (Plan item 140): the layer list, the preview photos through the project's look with a
 * before/after split, the preview photos' filmstrip and the selected layer's values.
 */
export default function LutStudioView({ requestThumbnails, thumbnailAspectRatio }: LutStudioViewProps) {
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  const project = useLutStudioStore((state) => state.project);
  const path = useLutStudioStore((state) => state.path);
  const unknownKeys = useLutStudioStore((state) => state.unknownKeys);
  const isDirty = useLutStudioStore(isLutStudioDirty);
  const shownPath = useLutStudioStore(shownPreviewPhoto);
  const compareMode = useLutStudioStore((state) => state.compareMode);
  const split = useLutStudioStore((state) => state.split);
  const leftPanelWidth = useUIStore((state) => state.leftPanelWidth);
  const rightPanelWidth = useUIStore((state) => state.rightPanelWidth);
  const filmstripHeight = useUIStore((state) => state.bottomPanelHeight);
  const imageRatings = useLibraryStore((state) => state.imageRatings);
  const defaults = useLayerDefaults();
  const readouts = useLutStudioStore((state) => state.readouts);
  const rangeLayer = useLutStudioStore((state) =>
    state.isShowingRange && state.project ? findLayer(state.project, state.selectedId) : null,
  );
  const points = useLutStudioStore(selectedLutPoints);
  const selectedPoint = useLutStudioStore(shownLutPoint);
  const selectedId = useLutStudioStore((state) => state.selectedId);
  const isMatching = useLutStudioStore((state) => state.isMatching);
  const matchView = useLutStudioStore(shownMatchView);

  const latticeView = useLatticeView();
  const lattice = useLookLattice(project, latticeView);
  const photo = useLatest(shownPath, renderShownPhoto);
  // While a Turn into sliders report is shown, the split shows the cube against the sliders alone; while a
  // match's suggestion is shown, the project now against the project with the suggestion.
  const slidersAlone = useLatest(useLutStudioStore(shownDecomposition), bakeSlidersAlone);
  const suggestion = useMemo(() => (project && matchView ? { project, view: matchView } : null), [project, matchView]);
  const withSuggestion = useLatest(suggestion, bakeWithSuggestion);
  const side = withSuggestion.value
    ? {
        lattice: withSuggestion.value,
        labels: [t('lutStudio.match.column.now'), t('lutStudio.match.withSuggestion')] as [string, string],
      }
    : slidersAlone.value
      ? {
          lattice: slidersAlone.value,
          labels: [t('lutStudio.decompose.theCube'), t('lutStudio.decompose.alone')] as [string, string],
        }
      : null;
  const sideLattice = side?.lattice ?? null;
  const accuracyCheck = useAccuracyCheck(project);

  // The base is checked when it changes and when the window regains focus (its file may have changed).
  const base = project?.base;
  useEffect(() => {
    void refreshLutBaseStatus();
  }, [base]);
  useEffect(() => {
    const onFocus = () => void refreshLutBaseStatus();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, []);

  // A drag of one control is one undo step: it ends when the pointer is released or a field is left.
  useEffect(() => {
    window.addEventListener('pointerup', sealLutHistory);
    window.addEventListener('focusout', sealLutHistory);
    return () => {
      window.removeEventListener('pointerup', sealLutHistory);
      window.removeEventListener('focusout', sealLutHistory);
    };
  }, []);

  const images = useMemo(() => project?.preview.images ?? [], [project]);
  const [imageFiles, setImageFiles] = useState<ImageFile[]>([]);
  useEffect(() => {
    let isActive = true;
    invoke<ImageFile[]>(Invokes.GetAlbumImages, { paths: images })
      .then((files) => {
        if (!isActive) return;
        // Kept in the project's order; a photo whose file is gone is left out.
        const byPath = new Map(files.map((file) => [file.path, file]));
        setImageFiles(images.flatMap((image) => byPath.get(image) ?? []));
      })
      .catch((err) => console.error('Failed to list the preview photos:', err));
    return () => {
      isActive = false;
    };
  }, [images]);

  if (!project) return null;

  const handlePhotoContextMenu = (event: React.MouseEvent, photoPath: string) => {
    event.preventDefault();
    event.stopPropagation();
    showContextMenu(event.clientX, event.clientY, [
      {
        icon: Trash2,
        label: t('lutStudio.photos.remove'),
        onClick: () => removePreviewPhoto(photoPath),
      },
    ]);
  };

  const message = lattice.error ?? photo.error ?? slidersAlone.error ?? withSuggestion.error;
  const isChartShown = shownPath === TEST_CHART;
  const isBaking = lattice.lattice === null && !lattice.error;

  return (
    <div className="flex-1 flex flex-row min-h-0 gap-2">
      <aside className="shrink-0 flex flex-col min-h-0 bg-bg-secondary rounded-lg" style={{ width: leftPanelWidth }}>
        <div className="flex items-start gap-2 px-3 pt-3 pb-2 border-b border-surface">
          <div className="min-w-0 flex-1" data-tooltip={path ?? undefined}>
            <Text variant={TextVariants.heading} className="truncate">
              {project.name}
              {isDirty && <span className="text-text-secondary"> •</span>}
            </Text>
            <Text variant={TextVariants.small} className="truncate">
              {path ?? t('lutStudio.notSaved')}
            </Text>
            {unknownKeys.length > 0 && (
              <Text variant={TextVariants.small} className="mt-1">
                {t('lutStudio.unknownKeys', { keys: unknownKeys.join(', ') })}
              </Text>
            )}
          </div>
          <button
            type="button"
            aria-label={t('lutStudio.menu.new')}
            data-tooltip={t('lutStudio.menu.new')}
            onClick={newLutProject}
            className="shrink-0 p-1 rounded text-text-secondary hover:text-text-primary hover:bg-card-active"
          >
            <FilePlus size={16} />
          </button>
        </div>
        <LayerList project={project} />
        <ProjectSettings project={project} />
      </aside>

      <main className="flex-1 flex flex-col min-w-0 min-h-0 gap-2">
        <div className="flex-1 flex flex-col min-h-0 bg-bg-secondary rounded-lg">
          <div className={clsx('shrink-0 flex items-center justify-between gap-4 compact:gap-2', TOOLBAR_ROW)}>
            <div className="flex items-center gap-2 min-w-0">
              {COMPARE_MODES.map(({ mode, Icon }) => (
                <button
                  type="button"
                  key={mode}
                  aria-label={t(`lutStudio.preview.${mode}`)}
                  aria-pressed={compareMode === mode}
                  onClick={() => useLutStudioStore.setState({ compareMode: mode })}
                  data-tooltip={t(`lutStudio.preview.${mode}`)}
                  className={toolbarButtonClass(compareMode === mode)}
                >
                  <Icon size={TOOLBAR_ICON_SIZE} />
                </button>
              ))}
              {points && !sideLattice && !isMatching && <PointTools />}
            </div>
            <div className="flex items-center gap-2 shrink-0">
              {(photo.isLoading || isBaking || withSuggestion.isLoading) && (
                <Loader2
                  size={TOOLBAR_ICON_SIZE}
                  className="text-text-secondary animate-spin"
                  aria-label={t('lutStudio.preview.rendering')}
                />
              )}
              <Button onClick={pickPreviewPhotos} className={`${SECONDARY_BUTTON} ${BAR_BUTTON}`}>
                <ImagePlus size={16} />
                {t('lutStudio.photos.add')}
              </Button>
              <Button
                onClick={() => useLutStudioStore.setState({ isExportDialogOpen: true })}
                className={`${SECONDARY_BUTTON} ${BAR_BUTTON}`}
              >
                <FileInput size={16} />
                {t('lutStudio.menu.export')}
              </Button>
              <ToolbarDivider />
              <button
                type="button"
                aria-label={t('lutStudio.accuracy.check')}
                onClick={() => void accuracyCheck.run()}
                disabled={accuracyCheck.result === 'checking'}
                data-tooltip={`${t('lutStudio.accuracy.check')}: ${t('lutStudio.accuracy.tooltip')}`}
                className={toolbarButtonClass()}
              >
                <ScanEye size={TOOLBAR_ICON_SIZE} />
              </button>
              <button
                type="button"
                aria-label={t('lutStudio.match.toolbar')}
                aria-pressed={isMatching}
                onClick={toggleLutMatching}
                data-tooltip={`${t('lutStudio.match.toolbar')}: ${t('lutStudio.match.toolbarHelp')}`}
                className={toolbarButtonClass(isMatching)}
              >
                <Images size={TOOLBAR_ICON_SIZE} />
              </button>
              <ToolbarDivider />
              {READOUT_MODES.map(({ mode, Icon }) => (
                <button
                  type="button"
                  key={mode}
                  aria-label={t(`lutStudio.readouts.${mode}`)}
                  aria-pressed={readouts === mode}
                  onClick={() => setLutReadouts(mode)}
                  data-tooltip={t(`lutStudio.readouts.${mode}`)}
                  className={toolbarButtonClass(readouts === mode)}
                >
                  <Icon size={TOOLBAR_ICON_SIZE} />
                </button>
              ))}
            </div>
          </div>
          {rangeLayer && (
            <div className="flex items-center justify-between gap-3 mx-2 mb-2 px-4 py-2 bg-bg-secondary border border-surface rounded-lg">
              <Text color={TextColors.primary}>{t('lutStudio.range.showing', { name: rangeLayer.name })}</Text>
              <Button onClick={() => useLutStudioStore.setState({ isShowingRange: false })} className={BAR_BUTTON}>
                {t('lutStudio.range.done')}
              </Button>
            </div>
          )}
          <div className="relative flex-1 min-h-0">
            <LutPreview
              photo={photo.value}
              lattice={sideLattice ?? lattice.lattice}
              beforeLattice={sideLattice ? lattice.lattice : null}
              labels={side?.labels}
              mode={sideLattice ? 'split' : latticeView?.kind === 'area' ? 'after' : compareMode}
              split={split}
              onSplit={(next) => useLutStudioStore.setState({ split: next })}
              showsStepsAfterLut={latticeView === null}
              measureRef={accuracyCheck.measureRef}
              overlay={
                points && selectedId && !sideLattice && !isMatching
                  ? (rect) => (
                      <PointOverlay
                        rect={rect}
                        photo={photo.value}
                        image={shownPath}
                        project={project}
                        layerId={selectedId}
                        points={points}
                        selected={selectedPoint}
                      />
                    )
                  : undefined
              }
            />
          </div>
          {message && (
            <Text variant={TextVariants.small} color={TextColors.error} className="px-3 py-2">
              {message}
            </Text>
          )}
          {accuracyCheck.result && (
            <div className="px-3 py-2">
              {accuracyCheck.result === 'checking' ? (
                <Text variant={TextVariants.small}>{t('lutStudio.accuracy.checking')}</Text>
              ) : (
                <Readout
                  words={accuracyCheck.result.readout.words}
                  numbers={accuracyCheck.result.readout.numbers}
                  className={accuracyCheck.result.isOk ? undefined : 'text-amber-400'}
                />
              )}
            </div>
          )}
        </div>

        <div className="shrink-0 flex flex-col gap-1 p-2 bg-cell-ground rounded-lg" style={{ height: filmstripHeight }}>
          <Text variant={TextVariants.small}>{t('lutStudio.photos.title', { count: images.length })}</Text>
          <div className="flex-1 min-h-0 flex gap-2">
            <div className="flex-1 min-w-0">
              {images.length > 0 ? (
                <Filmstrip
                  imageList={imageFiles}
                  imageRatings={imageRatings}
                  isLoading={false}
                  multiSelectedPaths={isChartShown ? [] : [shownPath]}
                  onContextMenu={handlePhotoContextMenu}
                  onImageSelect={(photoPath) => useLutStudioStore.setState({ activePhoto: photoPath })}
                  onRequestThumbnails={requestThumbnails}
                  selectedPath={isChartShown ? undefined : shownPath}
                  thumbnailAspectRatio={thumbnailAspectRatio}
                />
              ) : (
                <div className="h-full flex items-center px-2">
                  <Text variant={TextVariants.small}>{t('lutStudio.photos.none')}</Text>
                </div>
              )}
            </div>
            <TestChartTile
              isSelected={isChartShown}
              onSelect={() => useLutStudioStore.setState({ activePhoto: TEST_CHART })}
            />
          </div>
        </div>
      </main>

      <aside className="shrink-0 flex flex-col min-h-0 bg-bg-secondary rounded-lg" style={{ width: rightPanelWidth }}>
        {isMatching ? <MatchPanel /> : <LayerInspector project={project} defaults={defaults} />}
      </aside>
      <ExportLutModal />
    </div>
  );
}
