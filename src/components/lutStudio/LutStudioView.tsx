import { useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ImagePlus, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import Filmstrip from '../panel/Filmstrip';
import Text from '../ui/Text';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import { ImageFile, Invokes, ThumbnailAspectRatio } from '../ui/AppProperties';
import ExportLutModal from './ExportLutModal';
import LayerInspector from './LayerInspector';
import LayerList from './LayerList';
import LutPreview from './LutPreview';
import { useContextMenu } from '../../context/ContextMenuContext';
import { useEditorStore } from '../../store/useEditorStore';
import { useLibraryStore } from '../../store/useLibraryStore';
import {
  isLutStudioDirty,
  pickPreviewPhotos,
  removePreviewPhoto,
  shownPreviewPhoto,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { useUIStore } from '../../store/useUIStore';
import {
  type Lattice,
  type LayerDefaults,
  type Photo,
  type Project,
  bake,
  layerDefaults,
  renderPhoto,
} from '../../utils/lutStudio/api';
import type { CompareMode } from '../../utils/lutStudio/renderer';
import { TextColors, TextVariants } from '../../types/typography';

/** The lattice the preview bakes once a change settles (plan step 3; drags bake 33³ from phase 2). */
const SETTLED_LATTICE_SIZE = 65;

const COMPARE_MODES: ReadonlyArray<CompareMode> = ['before', 'split', 'after'];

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
  const editor = useEditorStore.getState();
  return editor.selectedImage?.path === path ? editor.adjustments : null;
};

const renderShownPhoto = (path: string): Promise<Photo> => renderPhoto(path, activeAdjustmentsOf(path));
const bakeSettled = (project: Project): Promise<Lattice> => bake(project, SETTLED_LATTICE_SIZE);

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

  const lattice = useLatest(project, bakeSettled);
  const photo = useLatest(shownPath, renderShownPhoto);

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

  const message = lattice.error ?? photo.error;

  return (
    <div className="flex-1 flex flex-row min-h-0 gap-2">
      <aside className="shrink-0 flex flex-col min-h-0 bg-bg-secondary rounded-lg" style={{ width: leftPanelWidth }}>
        <div className="px-3 pt-3 pb-2 border-b border-surface" data-tooltip={path ?? undefined}>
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
        <LayerList project={project} />
      </aside>

      <main className="flex-1 flex flex-col min-w-0 min-h-0 gap-2">
        <div className="flex-1 flex flex-col min-h-0 bg-bg-secondary rounded-lg">
          <div className="flex items-center justify-between gap-2 p-2">
            <SegmentedSwitch
              onChange={(mode) => useLutStudioStore.setState({ compareMode: mode })}
              options={COMPARE_MODES.map((mode) => ({ value: mode, label: t(`lutStudio.preview.${mode}`) }))}
              value={compareMode}
            />
            {(photo.isLoading || lattice.isLoading) && (
              <Text variant={TextVariants.small}>{t('lutStudio.preview.rendering')}</Text>
            )}
          </div>
          <div className="relative flex-1 min-h-0">
            {shownPath ? (
              <LutPreview
                photo={photo.value}
                lattice={lattice.value}
                mode={compareMode}
                split={split}
                onSplit={(next) => useLutStudioStore.setState({ split: next })}
              />
            ) : (
              <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 p-6 text-center">
                <Text>{t('lutStudio.photos.none')}</Text>
                <button
                  type="button"
                  onClick={pickPreviewPhotos}
                  className="flex items-center gap-2 px-3 py-1.5 rounded-md bg-surface text-text-primary hover:bg-card-active transition-colors"
                >
                  <ImagePlus size={16} />
                  {t('lutStudio.photos.add')}
                </button>
              </div>
            )}
          </div>
          {(message || photo.value?.usesStepsAfterLut) && (
            <Text
              variant={TextVariants.small}
              color={message ? TextColors.error : TextColors.secondary}
              className="px-3 py-2"
            >
              {message ?? t('lutStudio.preview.stepsAfterLut')}
            </Text>
          )}
        </div>

        <div className="shrink-0 flex flex-col gap-1 p-2 bg-cell-ground rounded-lg" style={{ height: filmstripHeight }}>
          <div className="flex items-center justify-between">
            <Text variant={TextVariants.small}>{t('lutStudio.photos.title', { count: images.length })}</Text>
            <button
              type="button"
              onClick={pickPreviewPhotos}
              className="flex items-center gap-1.5 px-2 py-0.5 rounded-md text-xs text-text-secondary hover:bg-surface hover:text-text-primary transition-colors"
            >
              <ImagePlus size={14} />
              {t('lutStudio.photos.add')}
            </button>
          </div>
          <div className="flex-1 min-h-0">
            <Filmstrip
              imageList={imageFiles}
              imageRatings={imageRatings}
              isLoading={false}
              multiSelectedPaths={shownPath ? [shownPath] : []}
              onContextMenu={handlePhotoContextMenu}
              onImageSelect={(photoPath) => useLutStudioStore.setState({ activePhoto: photoPath })}
              onRequestThumbnails={requestThumbnails}
              selectedPath={shownPath ?? undefined}
              thumbnailAspectRatio={thumbnailAspectRatio}
            />
          </div>
        </div>
      </main>

      <aside className="shrink-0 flex flex-col min-h-0 bg-bg-secondary rounded-lg" style={{ width: rightPanelWidth }}>
        <LayerInspector project={project} defaults={defaults} />
      </aside>
      <ExportLutModal />
    </div>
  );
}
