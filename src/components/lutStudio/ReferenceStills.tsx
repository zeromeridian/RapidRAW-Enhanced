// Match References' stills, in the filmstrip's place (owner, 2026-12-14): the groups, adding stills from the
// Library or as files, and each still as a match measures it, which opens large. From Huebend's
// `ReferencesBar` and `PhotoViewer` in `ui/src/matching.tsx` (`SOURCE.md`).

import { useEffect, useState } from 'react';
import { FilePlus, FolderPlus, ImagePlus, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import PhotoThumb from './PhotoThumb';
import { stripButtonClass } from './styles';
import Text from '../ui/Text';
import {
  lutMatchGroups,
  newLutMatchGroup,
  pickLutMatchGroup,
  pickLutReferenceFiles,
  pickLutReferencesFromLibrary,
  removeLutReference,
  shownMatchGroup,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { type Photo, renderReference } from '../../utils/lutStudio/api';
import { referencesIn } from '../../utils/lutStudio/model';
import { TextColors, TextVariants } from '../../types/typography';

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** A still's render: loading (undefined), or null when it can't be read. */
type Render = Photo | null | undefined;

/** Each path's render, loaded as the paths come. */
function useReferenceRenders(paths: string[]) {
  const [renders, setRenders] = useState<Record<string, Render>>({});
  const key = paths.join('\n');
  useEffect(() => {
    let isActive = true;
    for (const path of key ? key.split('\n') : []) {
      renderReference(path).then(
        (photo) => isActive && setRenders((all) => ({ ...all, [path]: photo })),
        (err) => {
          console.error(`Failed to render the reference ${path}:`, err);
          if (isActive) setRenders((all) => ({ ...all, [path]: null }));
        },
      );
    }
    return () => {
      isActive = false;
    };
  }, [key]);
  return renders;
}

export default function ReferenceStrip() {
  const { t } = useTranslation();
  const groups = useLutStudioStore(lutMatchGroups);
  const group = useLutStudioStore(shownMatchGroup);
  const paths = useLutStudioStore(
    useShallow((state) => (state.project ? referencesIn(state.project, group).map((reference) => reference.path) : [])),
  );
  const renders = useReferenceRenders(paths);
  const [viewing, setViewing] = useState<string | null>(null);
  const readable = paths.filter((path) => renders[path]);

  return (
    <>
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1 min-w-0 overflow-x-auto">
          {groups.map((g) => (
            <button
              type="button"
              key={g.name}
              aria-pressed={g.name === group}
              onClick={() => pickLutMatchGroup(g.name)}
              className={stripButtonClass(g.name === group)}
            >
              {g.name}
              <span className="opacity-60">{g.count}</span>
            </button>
          ))}
          <button
            type="button"
            onClick={newLutMatchGroup}
            data-tooltip={t('lutStudio.references.hint')}
            className={stripButtonClass()}
          >
            <FolderPlus size={14} />
            {t('lutStudio.references.newGroup')}
          </button>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          <button type="button" onClick={pickLutReferencesFromLibrary} className={stripButtonClass()}>
            <ImagePlus size={14} />
            {t('lutStudio.references.addFromLibrary')}
          </button>
          <button type="button" onClick={() => void pickLutReferenceFiles()} className={stripButtonClass()}>
            <FilePlus size={14} />
            {t('lutStudio.references.addFiles')}
          </button>
        </div>
      </div>
      <div className="flex-1 min-h-0 flex gap-2 overflow-x-auto">
        {paths.length === 0 && (
          <div className="h-full flex items-center px-2">
            <Text variant={TextVariants.small}>{t('lutStudio.references.empty')}</Text>
          </div>
        )}
        {paths.map((path) => (
          <div key={path} className="group relative shrink-0 h-full aspect-[3/2] rounded-md overflow-hidden bg-surface">
            <button
              type="button"
              disabled={!renders[path]}
              onClick={() => setViewing(path)}
              data-tooltip={path}
              className="block w-full h-full"
            >
              {renders[path] === null ? (
                <Text variant={TextVariants.small} color={TextColors.error} className="p-2">
                  {t('lutStudio.references.unreadable')}
                </Text>
              ) : (
                <PhotoThumb photo={renders[path] ?? null} width={192} height={128} className="block w-full h-full" />
              )}
              <span className="absolute inset-x-0 bottom-0 px-1.5 py-0.5 bg-black/50 text-[10px] text-white truncate text-left">
                {fileName(path)}
              </span>
            </button>
            <button
              type="button"
              onClick={() => removeLutReference(path)}
              aria-label={t('lutStudio.references.remove', { name: fileName(path), group })}
              data-tooltip={t('lutStudio.references.remove', { name: fileName(path), group })}
              className="absolute top-1 right-1 p-0.5 rounded-sm bg-black/50 text-white opacity-0 group-hover:opacity-100 focus:opacity-100 transition-opacity"
            >
              <X size={12} />
            </button>
          </div>
        ))}
      </div>
      {viewing && renders[viewing] && (
        <ReferenceViewer path={viewing} photo={renders[viewing]} paths={readable} onShow={setViewing} />
      )}
    </>
  );
}

/** A reference still, large, over the window. ← → step through `paths`; Esc or a click outside closes. */
function ReferenceViewer({
  path,
  photo,
  paths,
  onShow,
}: {
  path: string;
  photo: Photo;
  paths: string[];
  onShow(path: string | null): void;
}) {
  const { t } = useTranslation();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
      if (e.key === 'Escape') onShow(null);
      else if (step && paths.length > 1) onShow(paths[(paths.indexOf(path) + step + paths.length) % paths.length]);
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [path, paths, onShow]);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70" onClick={() => onShow(null)}>
      <div
        role="dialog"
        aria-modal="true"
        aria-label={fileName(path)}
        className="flex flex-col gap-2 p-3 rounded-lg bg-bg-secondary shadow-xl max-w-[90vw] max-h-[90vh]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-3">
          <Text className="truncate">{fileName(path)}</Text>
          {paths.length > 1 && (
            <Text variant={TextVariants.small} className="shrink-0">
              {t('lutStudio.references.of', { index: paths.indexOf(path) + 1, count: paths.length })}
            </Text>
          )}
          <button
            type="button"
            onClick={() => onShow(null)}
            aria-label={t('lutStudio.match.close')}
            className="ml-auto p-1 rounded-md text-text-secondary hover:bg-surface hover:text-text-primary"
          >
            <X size={16} />
          </button>
        </div>
        <PhotoThumb
          photo={photo}
          width={photo.width}
          height={photo.height}
          fit="contain"
          className="min-h-0 max-w-full max-h-[80vh] object-contain"
        />
      </div>
    </div>
  );
}
