// Match References' group and its stills, at the top of the Match panel (owner, 2026-12-14: the matching
// controls in one place, on TIR's controls): the group dropdown with New Group…, the group's name, its stills
// as a grid, each as a match measures it, which opens large, and adding stills from the Library or as files.
// From Huebend's `ReferencesBar` and `PhotoViewer` in `ui/src/matching.tsx` (`SOURCE.md`).

import { useEffect, useRef, useState } from 'react';
import { FilePlus, ImagePlus, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import PhotoThumb from './PhotoThumb';
import { SECONDARY_BUTTON } from './styles';
import Button from '../ui/Button';
import Dropdown from '../ui/Dropdown';
import Input from '../ui/Input';
import Text from '../ui/Text';
import {
  lutMatchGroups,
  newLutMatchGroup,
  pickLutMatchGroup,
  pickLutReferenceFiles,
  pickLutReferencesFromLibrary,
  removeLutReference,
  renameLutMatchGroup,
  shownMatchGroup,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { type Photo, renderReference } from '../../utils/lutStudio/api';
import { referencesIn } from '../../utils/lutStudio/model';
import { TextColors, TextVariants } from '../../types/typography';

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** The dropdown's last entry, which starts a new group. */
const NEW_GROUP = '\u0000new';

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

/** The group's name; a new group's name is selected, ready to be typed over. */
function GroupName({ group }: { group: string }) {
  const { t } = useTranslation();
  const [name, setName] = useState(group);
  const ref = useRef<HTMLInputElement>(null);
  const isNew = useLutStudioStore((state) => state.extraGroup === group);
  useEffect(() => setName(group), [group]);
  useEffect(() => {
    if (isNew) ref.current?.select();
  }, [isNew, group]);

  return (
    <Input
      ref={ref}
      aria-label={t('lutStudio.match.groupName')}
      placeholder={t('lutStudio.match.groupName')}
      value={name}
      onChange={(event: React.ChangeEvent<HTMLInputElement>) => setName(event.target.value)}
      onBlur={() => (name.trim() ? renameLutMatchGroup(name) : setName(group))}
      onKeyDown={(event: React.KeyboardEvent<HTMLInputElement>) => {
        if (event.key === 'Enter') event.currentTarget.blur();
        if (event.key === 'Escape') setName(group);
      }}
      className="h-8"
    />
  );
}

export default function ReferenceStills() {
  const { t } = useTranslation();
  const groups = useLutStudioStore(lutMatchGroups);
  const group = useLutStudioStore(shownMatchGroup);
  const paths = useLutStudioStore(
    useShallow((state) => (state.project ? referencesIn(state.project, group).map((reference) => reference.path) : [])),
  );
  const renders = useReferenceRenders(paths);
  const [viewing, setViewing] = useState<string | null>(null);
  const readable = paths.filter((path) => renders[path]);
  const options = [
    ...groups.map((g) => ({
      label: t('lutStudio.match.groupOption', { name: g.name, count: g.count }),
      value: g.name,
    })),
    { label: t('editor.looks.newGroup'), value: NEW_GROUP, dividerAbove: groups.length > 0 },
  ];

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center gap-3">
        <Text variant={TextVariants.label} className="shrink-0">
          {t('editor.looks.group')}
        </Text>
        <Dropdown
          className="flex-1 min-w-0"
          options={options}
          value={group}
          onChange={(next) => (next === NEW_GROUP ? newLutMatchGroup() : pickLutMatchGroup(next))}
        />
      </div>
      <GroupName group={group} />
      <Text variant={TextVariants.small}>
        {paths.length > 0 ? t('lutStudio.match.stills', { count: paths.length }) : t('lutStudio.references.empty')}
      </Text>
      {paths.length > 0 && (
        <div className="grid grid-cols-3 gap-1.5">
          {paths.map((path) => (
            <div key={path} className="group relative aspect-[3/2] rounded-md overflow-hidden bg-surface">
              <button
                type="button"
                disabled={!renders[path]}
                onClick={() => setViewing(path)}
                data-tooltip={path}
                className="block w-full h-full"
              >
                {renders[path] === null ? (
                  <Text variant={TextVariants.small} color={TextColors.error} className="p-1.5">
                    {t('lutStudio.references.unreadable')}
                  </Text>
                ) : (
                  <PhotoThumb photo={renders[path] ?? null} width={192} height={128} className="block w-full h-full" />
                )}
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
      )}
      <div className="grid grid-cols-2 gap-2">
        <Button className={SECONDARY_BUTTON} onClick={pickLutReferencesFromLibrary}>
          <ImagePlus size={16} />
          {t('lutStudio.references.addFromLibrary')}
        </Button>
        <Button className={SECONDARY_BUTTON} onClick={() => void pickLutReferenceFiles()}>
          <FilePlus size={16} />
          {t('lutStudio.references.addFiles')}
        </Button>
      </div>
      {viewing && renders[viewing] && (
        <ReferenceViewer path={viewing} photo={renders[viewing]} paths={readable} onShow={setViewing} />
      )}
    </div>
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
