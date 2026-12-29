import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import { ChevronDown, ChevronRight, ImageOff, Loader2 } from 'lucide-react';
import clsx from 'clsx';
import { Invokes } from '../ui/AppProperties';
import { ImportCandidate } from '../ui/ExportImportProperties';
import Text from '../ui/Text';
import TickBox, { getTickState } from '../ui/TickBox';
import { TextColors, TextVariants } from '../../types/typography';

/** Previews made at once; the rest wait, so a card of thousands does not swamp the backend. */
const MAX_THUMBNAIL_LOADS = 4;
let activeThumbnailLoads = 0;
const waitingThumbnailLoads: Array<() => void> = [];

/**
 * A preview's object URL, or null when its tile went away (the dialog closed) while it waited: a
 * camera then has its one connection free for the import.
 */
const loadThumbnail = async (path: string, isWanted: () => boolean): Promise<string | null> => {
  if (activeThumbnailLoads >= MAX_THUMBNAIL_LOADS) {
    await new Promise<void>((resolve) => waitingThumbnailLoads.push(resolve));
  }
  if (!isWanted()) {
    waitingThumbnailLoads.shift()?.();
    return null;
  }
  activeThumbnailLoads += 1;
  try {
    const bytes = await invoke<Uint8Array>(Invokes.GenerateImportThumbnail, { path });
    return URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: 'image/jpeg' }));
  } finally {
    activeThumbnailLoads -= 1;
    waitingThumbnailLoads.shift()?.();
  }
};

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/**
 * One photo's tile; its preview loads once the tile scrolls into view. A suspected duplicate is left
 * out of the import and cannot be ticked.
 */
function ImportTile({
  candidate,
  isChecked,
  isDuplicate,
  onToggle,
}: {
  candidate: ImportCandidate;
  isChecked: boolean;
  isDuplicate: boolean;
  onToggle(isRange: boolean): void;
}) {
  const { t } = useTranslation();
  const tileRef = useRef<HTMLButtonElement>(null);
  const [url, setUrl] = useState<string | null>(null);
  const [hasFailed, setHasFailed] = useState(false);

  useEffect(() => {
    const tile = tileRef.current;
    if (!tile) return;
    let isCurrent = true;
    let loadedUrl: string | null = null;
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      observer.disconnect();
      loadThumbnail(candidate.path, () => isCurrent)
        .then((objectUrl) => {
          if (!objectUrl) return;
          loadedUrl = objectUrl;
          if (isCurrent) setUrl(objectUrl);
          else URL.revokeObjectURL(objectUrl);
        })
        .catch(() => isCurrent && setHasFailed(true));
    });
    observer.observe(tile);
    return () => {
      isCurrent = false;
      observer.disconnect();
      if (loadedUrl) URL.revokeObjectURL(loadedUrl);
    };
  }, [candidate.path]);

  return (
    <button
      className={clsx(
        'relative aspect-square rounded-md overflow-hidden bg-cell transition-opacity',
        isDuplicate ? 'opacity-40 cursor-default' : isChecked ? 'ring-2 ring-accent' : 'opacity-50 hover:opacity-80',
      )}
      data-tooltip={
        isDuplicate
          ? `${fileName(candidate.path)}: ${t('modals.importSettings.duplicateTooltip')}`
          : fileName(candidate.path)
      }
      disabled={isDuplicate}
      onClick={(event) => onToggle(event.shiftKey)}
      // Shift-click would otherwise select the dialog's text.
      onMouseDown={(event) => event.shiftKey && event.preventDefault()}
      ref={tileRef}
      type="button"
    >
      {url ? (
        <img alt="" className="w-full h-full object-contain" draggable={false} src={url} />
      ) : (
        <span className="flex w-full h-full items-center justify-center text-text-secondary">
          {hasFailed ? <ImageOff size={18} /> : <Loader2 className="animate-spin" size={16} />}
        </span>
      )}
      <span className="absolute top-1 left-1">
        <TickBox state={isChecked && !isDuplicate ? 'all' : 'none'} />
      </span>
      {isDuplicate && (
        <span className="absolute bottom-1 left-1 rounded px-1.5 py-0.5 bg-bg-primary/80 text-xs text-text-primary">
          {t('modals.importSettings.duplicateBadge')}
        </span>
      )}
    </button>
  );
}

interface ImportSourceGridProps {
  candidates: Array<ImportCandidate>;
  checked: ReadonlySet<string>;
  /** Suspected duplicates, left out of the import. */
  duplicates: ReadonlySet<string>;
  onCheckedChange(checked: Set<string>): void;
  isScanning: boolean;
}

/**
 * The photos of an import source by capture day, each day with its own tick (Lightroom Classic's grid) and
 * collapsible; a collapsed day keeps its ticks and is imported all the same.
 */
export default function ImportSourceGrid({
  candidates,
  checked,
  duplicates,
  onCheckedChange,
  isScanning,
}: ImportSourceGridProps) {
  const { t, i18n } = useTranslation();
  const [collapsedDays, setCollapsedDays] = useState<ReadonlySet<string>>(new Set());

  const toggleDay = (day: string) =>
    setCollapsedDays((previous) => {
      const next = new Set(previous);
      if (!next.delete(day)) next.add(day);
      return next;
    });

  const days = useMemo(() => {
    const groups = new Map<string, Array<ImportCandidate>>();
    for (const candidate of candidates) {
      const day = candidate.captureTime.slice(0, 10);
      groups.set(day, [...(groups.get(day) ?? []), candidate]);
    }
    return Array.from(groups, ([day, photos]) => ({ day, photos }));
  }, [candidates]);

  const dayFormat = useMemo(() => new Intl.DateTimeFormat(i18n.language, { dateStyle: 'full' }), [i18n.language]);

  // The tile clicked last, where a Shift-click range starts.
  const anchorPathRef = useRef<string | null>(null);

  const setPaths = (paths: Array<string>, isOn: boolean) => {
    const next = new Set(checked);
    for (const path of paths) {
      if (isOn) next.add(path);
      else next.delete(path);
    }
    onCheckedChange(next);
  };

  /**
   * Ticks or unticks a photo; with Shift, every photo from the tile clicked last to this one (across
   * days, suspected duplicates left out) takes this photo's new state.
   */
  const togglePhoto = (path: string, isRange: boolean) => {
    const isOn = !checked.has(path);
    const order = days.flatMap(({ photos }) => photos.map((photo) => photo.path));
    const anchor = isRange && anchorPathRef.current ? order.indexOf(anchorPathRef.current) : -1;
    const clicked = order.indexOf(path);
    anchorPathRef.current = path;
    if (anchor < 0) {
      setPaths([path], isOn);
      return;
    }
    const range = order.slice(Math.min(anchor, clicked), Math.max(anchor, clicked) + 1);
    setPaths(
      range.filter((rangePath) => !duplicates.has(rangePath)),
      isOn,
    );
  };

  if (isScanning) {
    return (
      <div className="flex-1 flex items-center justify-center gap-2 text-text-secondary">
        <Loader2 className="animate-spin" size={18} />
        <Text>{t('modals.importSettings.scanning')}</Text>
      </div>
    );
  }
  if (candidates.length === 0) {
    return null;
  }

  return (
    // The padding keeps each tile's selection ring inside the scrolling area, which clips.
    <div className="flex-1 overflow-y-auto p-1 pr-2 space-y-4">
      {days.map(({ day, photos }) => {
        // A day's tick and count cover only the photos that can be imported.
        const importable = photos.filter((photo) => !duplicates.has(photo.path));
        const tickedCount = importable.filter((photo) => checked.has(photo.path)).length;
        const state = getTickState(tickedCount, importable.length);
        // `YYYY-MM-DD` read as a local date, so the day shown is the camera's day.
        const [year, month, date] = day.split('-').map(Number);
        const isCollapsed = collapsedDays.has(day);
        const ToggleIcon = isCollapsed ? ChevronRight : ChevronDown;
        const toggleLabel = t(isCollapsed ? 'library.items.expandSection' : 'library.items.collapseSection');
        return (
          <section key={day}>
            <div className="flex items-center gap-1 mb-2">
              <button
                aria-expanded={!isCollapsed}
                aria-label={toggleLabel}
                className="p-0.5 rounded text-text-secondary hover:text-text-primary transition-colors"
                data-tooltip={toggleLabel}
                onClick={() => toggleDay(day)}
                type="button"
              >
                <ToggleIcon size={16} />
              </button>
              <button
                className="flex items-center gap-2 text-left"
                onClick={() =>
                  setPaths(
                    importable.map((photo) => photo.path),
                    state !== 'all',
                  )
                }
                type="button"
              >
                <TickBox state={state} />
                <Text as="span" variant={TextVariants.label} color={TextColors.primary}>
                  {dayFormat.format(new Date(year, month - 1, date))}
                </Text>
                <Text as="span" variant={TextVariants.small}>
                  {t('modals.importSettings.selectedCount', { selected: tickedCount, total: importable.length })}
                </Text>
              </button>
            </div>
            {!isCollapsed && (
              <div className="grid gap-2" style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(186px, 1fr))' }}>
                {photos.map((photo) => (
                  <ImportTile
                    candidate={photo}
                    isChecked={checked.has(photo.path)}
                    isDuplicate={duplicates.has(photo.path)}
                    key={photo.path}
                    onToggle={(isRange) => togglePhoto(photo.path, isRange)}
                  />
                ))}
              </div>
            )}
          </section>
        );
      })}
    </div>
  );
}
