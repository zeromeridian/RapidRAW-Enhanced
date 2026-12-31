import { type CSSProperties, useCallback, useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { ChevronDown, ChevronRight, Loader2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import { List } from 'react-window';
import Button from '../ui/Button';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Text from '../ui/Text';
import TickBox, { getTickState } from '../ui/TickBox';
import { Invokes } from '../ui/AppProperties';
import { TextColors, TextVariants } from '../../types/typography';
import { useLibraryStore } from '../../store/useLibraryStore';
import { formatBytes } from '../../utils/formatBytes';
import { openFoldersOf } from '../../utils/libraryViews';

/** The groups of the list, in its order (`CleanupKind` in `sidecar_cleanup.rs`). */
const KINDS = ['photoGone', 'redundant', 'otherProgram', 'keptCopy', 'rapidRaw'] as const;
type CleanupKind = (typeof KINDS)[number];

/** Only ThisIsRAW's own files that are certainly not needed start ticked (owner, 2026-12-31). */
const TICKED_KIND: CleanupKind = 'redundant';

/** Where "Move to Folder" puts the files, at the root of each scanned folder (`CLEANED_UP_DIR` in the backend). */
const CLEANED_UP_DIR = '_Deleted_Sidecars';

const SCOPES = ['folder', 'library'] as const;
type CleanupScope = (typeof SCOPES)[number];

const PROGRESS_EVENT = 'sidecar-cleanup-progress';
const HEADER_HEIGHT = 64;
const FILE_HEIGHT = 44;

interface CleanupFile {
  path: string;
  kind: CleanupKind;
  size: number;
  modified: number;
}

interface CleanupScan {
  /** Null when cancelled. */
  files: CleanupFile[] | null;
  unreadable: string[];
}

interface CleanupOutcome {
  moved: string[];
  stayed: string[];
}

interface CleanupGroup {
  kind: CleanupKind;
  files: CleanupFile[];
}

type ListRow = CleanupGroup | CleanupFile;

interface RowData {
  collapsed: ReadonlySet<CleanupKind>;
  isBusy: boolean;
  onCollapse(kind: CleanupKind): void;
  onToggle(files: CleanupFile[]): void;
  rows: ListRow[];
  ticked: ReadonlySet<string>;
}

const splitPath = (path: string) => {
  const at = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return { folder: path.slice(0, at), name: path.slice(at + 1) };
};

const countTicked = (files: CleanupFile[], ticked: ReadonlySet<string>) =>
  files.filter((file) => ticked.has(file.path)).length;

const totalSize = (files: CleanupFile[]) => files.reduce((size, file) => size + file.size, 0);

const rowHeight = (index: number, { rows }: RowData) => ('files' in rows[index] ? HEADER_HEIGHT : FILE_HEIGHT);

/** A group's heading: the box ticks all of its files, the rest shows or hides them. */
function GroupRow({ collapsed, group, isBusy, onCollapse, onToggle, ticked }: RowData & { group: CleanupGroup }) {
  const { t } = useTranslation();
  const { files, kind } = group;
  const state = getTickState(countTicked(files, ticked), files.length);
  const isCollapsed = collapsed.has(kind);
  const ToggleIcon = isCollapsed ? ChevronRight : ChevronDown;
  const title = t(`library.sidecarCleanup.kind.${kind}.title`, { count: files.length });
  const description = t(`library.sidecarCleanup.kind.${kind}.description`);

  return (
    <div className="flex h-full rounded-md hover:bg-bg-primary/40 transition-colors">
      <button
        aria-label={title}
        aria-pressed={state === 'all'}
        className="flex shrink-0 items-center px-2 disabled:opacity-50"
        disabled={isBusy}
        onClick={() => onToggle(files)}
        type="button"
      >
        <TickBox state={state} />
      </button>
      <button
        aria-expanded={!isCollapsed}
        className="flex flex-1 min-w-0 items-center gap-2 pr-2 text-left"
        data-tooltip={description}
        onClick={() => onCollapse(kind)}
        type="button"
      >
        <ToggleIcon className="shrink-0 text-text-secondary" size={16} />
        <span className="flex-1 min-w-0">
          <Text as="span" className="block truncate" variant={TextVariants.heading}>
            {title}
          </Text>
          <Text
            as="span"
            className="block truncate"
            color={kind === 'photoGone' ? TextColors.error : undefined}
            variant={TextVariants.small}
          >
            {description}
          </Text>
        </span>
      </button>
    </div>
  );
}

function FileRow({ file, isBusy, onToggle, ticked }: RowData & { file: CleanupFile }) {
  const { t } = useTranslation();
  const isTicked = ticked.has(file.path);
  const { folder, name } = splitPath(file.path);

  return (
    <button
      aria-pressed={isTicked}
      className="flex w-full h-full items-center gap-3 px-2 text-left rounded-md hover:bg-bg-primary/40 transition-colors disabled:opacity-50"
      disabled={isBusy}
      onClick={() => onToggle([file])}
      type="button"
    >
      <TickBox state={getTickState(isTicked ? 1 : 0, 1)} />
      <span className="flex-1 min-w-0" data-tooltip={file.path}>
        <Text as="span" className="block truncate">
          {name}
        </Text>
        <Text as="span" className="block truncate" variant={TextVariants.small}>
          {folder}
        </Text>
      </span>
      <Text as="span" className="shrink-0 tabular-nums" variant={TextVariants.small}>
        {new Date(file.modified).toLocaleDateString()}
      </Text>
      <Text as="span" className="w-20 shrink-0 text-right tabular-nums" variant={TextVariants.small}>
        {formatBytes(file.size, t, 1)}
      </Text>
    </button>
  );
}

function Row({ index, style, ...data }: RowData & { index: number; style: CSSProperties }) {
  const row = data.rows[index];
  return (
    <div style={style}>{'files' in row ? <GroupRow {...data} group={row} /> : <FileRow {...data} file={row} />}</div>
  );
}

interface SidecarCleanupModalProps {
  isOpen: boolean;
  onClose(): void;
}

/**
 * Library → Clean Up Sidecars… (Plan item 180, `SIDECAR_CLEANUP_PLAN.md`): scans folders for sidecar files no photo
 * uses, lists them and moves the ticked ones to the Trash or `CLEANED_UP_DIR`.
 */
export default function SidecarCleanupModal({ isOpen, onClose }: SidecarCleanupModalProps) {
  const { t } = useTranslation();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const [scope, setScope] = useState<CleanupScope>('folder');
  const [openFolders, setOpenFolders] = useState<string[]>([]);
  /** The folders the shown list was scanned from. */
  const [scannedFolders, setScannedFolders] = useState<string[]>([]);
  const [scan, setScan] = useState<CleanupScan | null>(null);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [collapsed, setCollapsed] = useState<ReadonlySet<CleanupKind>>(new Set());
  const [foldersDone, setFoldersDone] = useState(0);
  const [isScanning, setIsScanning] = useState(false);
  const [isMoving, setIsMoving] = useState(false);

  useEffect(() => {
    if (isOpen) {
      setIsMounted(true);
      const timer = setTimeout(() => setShow(true), 10);
      return () => clearTimeout(timer);
    }
    setShow(false);
    const timer = setTimeout(() => setIsMounted(false), 300);
    return () => clearTimeout(timer);
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen) return;
    const folders = openFoldersOf(useLibraryStore.getState());
    setOpenFolders(folders);
    setScope(folders.length > 0 ? 'folder' : 'library');
    setScan(null);
    // Closing the dialog ends its scan.
    return () => void invoke(Invokes.CancelSidecarScan);
  }, [isOpen]);

  const handleKeyDown = useCallback((e: KeyboardEvent) => e.key === 'Escape' && onClose(), [onClose]);

  useEffect(() => {
    if (!isOpen) return;
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isOpen, handleKeyDown]);

  const files = useMemo(() => scan?.files ?? [], [scan]);
  const rows = useMemo<ListRow[]>(
    () =>
      KINDS.flatMap((kind) => {
        const ofKind = files.filter((file) => file.kind === kind);
        return ofKind.length > 0 ? [{ kind, files: ofKind }, ...(collapsed.has(kind) ? [] : ofKind)] : [];
      }),
    [collapsed, files],
  );
  const chosen = files.filter((file) => ticked.has(file.path));

  const handleToggle = useCallback((toggled: CleanupFile[]) => {
    setTicked((previous) => {
      const next = new Set(previous);
      const isOn = countTicked(toggled, previous) < toggled.length;
      toggled.forEach(({ path }) => (isOn ? next.add(path) : next.delete(path)));
      return next;
    });
  }, []);

  const handleCollapse = useCallback((kind: CleanupKind) => {
    setCollapsed((previous) => {
      const next = new Set(previous);
      if (!next.delete(kind)) next.add(kind);
      return next;
    });
  }, []);

  const handleScopeChange = (next: CleanupScope) => {
    setScope(next);
    setScan(null);
  };

  const handleScan = async () => {
    const folders = scope === 'folder' ? openFolders : useLibraryStore.getState().rootPaths;
    setIsScanning(true);
    setScan(null);
    setFoldersDone(0);
    const unlisten = await listen<number>(PROGRESS_EVENT, ({ payload }) => setFoldersDone(payload));
    try {
      const result = await invoke<CleanupScan>(Invokes.ScanUnusedSidecars, { folders });
      if (!result.files) return;
      setScannedFolders(folders);
      setScan(result);
      setCollapsed(new Set());
      setTicked(new Set(result.files.filter((file) => file.kind === TICKED_KIND).map((file) => file.path)));
    } catch (error) {
      toast.error(t('library.sidecarCleanup.scanFailed', { error: String(error) }));
    } finally {
      unlisten();
      setIsScanning(false);
    }
  };

  const moveChosen = async (toFolder: boolean) => {
    setIsMoving(true);
    try {
      const { moved, stayed } = await invoke<CleanupOutcome>(Invokes.CleanUpSidecars, {
        files: chosen.map(({ path, kind }) => ({ path, kind })),
        folders: scannedFolders,
        toFolder,
      });
      const gone = new Set(moved);
      setScan(
        (previous) => previous && { ...previous, files: (previous.files ?? []).filter((file) => !gone.has(file.path)) },
      );
      setTicked(new Set());
      if (moved.length > 0) {
        toast.success(
          t(toFolder ? 'library.sidecarCleanup.movedToFolder' : 'library.sidecarCleanup.moved', {
            count: moved.length,
            folder: CLEANED_UP_DIR,
          }),
        );
      }
      if (stayed.length > 0) toast.warning(t('library.sidecarCleanup.stayed', { count: stayed.length }));
    } catch (error) {
      toast.error(t('library.sidecarCleanup.moveFailed', { error: String(error) }));
    } finally {
      setIsMoving(false);
    }
  };

  if (!isMounted) return null;

  const isBusy = isScanning || isMoving;

  return (
    <div
      className={`fixed inset-0 flex items-center justify-center z-50 bg-black/30 backdrop-blur-xs transition-opacity duration-300 ease-in-out ${
        show ? 'opacity-100' : 'opacity-0'
      }`}
      onClick={onClose}
      role="dialog"
    >
      <div
        className={`bg-surface rounded-lg shadow-xl p-6 w-full max-w-3xl max-h-[90vh] flex flex-col transform transition-all duration-300 ease-out ${
          show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4'
        }`}
        onClick={(e) => e.stopPropagation()}
      >
        <Text variant={TextVariants.title} className="mb-2">
          {t('library.sidecarCleanup.title')}
        </Text>
        <Text variant={TextVariants.small} className="mb-4">
          {t('library.sidecarCleanup.description', { folder: CLEANED_UP_DIR })}
        </Text>
        <SegmentedSwitch<CleanupScope>
          onChange={handleScopeChange}
          options={SCOPES.map((value) => ({
            value,
            label: t(`library.sidecarCleanup.scope.${value}`),
            disabled: isBusy || (value === 'folder' && openFolders.length === 0),
          }))}
          value={scope}
        />
        <Text variant={TextVariants.small} className="mt-2 truncate">
          {scope === 'folder' ? openFolders.join(', ') : t('library.sidecarCleanup.libraryHint')}
        </Text>
        {isScanning && (
          <Text color={TextColors.secondary} className="flex items-center gap-1.5 mt-4">
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
            {t('library.sidecarCleanup.scanning', { count: foldersDone })}
          </Text>
        )}
        {scan && rows.length === 0 && <Text className="mt-4">{t('library.sidecarCleanup.nothing')}</Text>}
        {rows.length > 0 && (
          <div className="mt-4 h-[50vh] min-h-0">
            <List
              className="custom-scrollbar"
              rowComponent={Row}
              rowCount={rows.length}
              rowHeight={rowHeight}
              rowProps={{ collapsed, isBusy, onCollapse: handleCollapse, onToggle: handleToggle, rows, ticked }}
            />
          </div>
        )}
        {scan && scan.unreadable.length > 0 && (
          <Text
            className="mt-2"
            color={TextColors.error}
            data-tooltip={scan.unreadable.join('\n')}
            variant={TextVariants.small}
          >
            {t('library.sidecarCleanup.unreadable', { count: scan.unreadable.length })}
          </Text>
        )}
        <div className="flex items-center justify-between gap-3 mt-6 pt-4 border-t border-surface">
          <Text color={TextColors.secondary}>
            {rows.length > 0 &&
              t('library.sidecarCleanup.chosen', { count: chosen.length, size: formatBytes(totalSize(chosen), t, 1) })}
          </Text>
          <div className="flex gap-3">
            <Button variant="ghost" onClick={isScanning ? () => void invoke(Invokes.CancelSidecarScan) : onClose}>
              {t(isScanning ? 'library.sidecarCleanup.cancelScan' : 'library.sidecarCleanup.close')}
            </Button>
            {rows.length > 0 ? (
              <>
                <Button disabled={chosen.length === 0 || isBusy} onClick={() => void moveChosen(true)}>
                  {t('library.sidecarCleanup.moveToFolder', { folder: CLEANED_UP_DIR })}
                </Button>
                <Button disabled={chosen.length === 0 || isBusy} onClick={() => void moveChosen(false)}>
                  {t('library.sidecarCleanup.moveToTrash')}
                </Button>
              </>
            ) : (
              <Button disabled={isBusy} onClick={() => void handleScan()}>
                {t('library.sidecarCleanup.scan')}
              </Button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
