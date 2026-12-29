import {
  Folder,
  FolderOpen,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  ChevronDown,
  Search,
  X,
  Album as AlbumIcon,
  ListFilter as SmartAlbumIcon,
  Plus,
  Plane,
  Mountain,
  Sun,
  Camera,
  Map,
  Heart,
  Star,
  Users,
  User,
  Car,
  Briefcase,
  ArrowUpDown,
  ArrowLeft,
  ArrowRight,
  Check,
  History as PreviousImportIcon,
  Files as DuplicatesIcon,
  type LucideIcon,
} from 'lucide-react';
import clsx from 'clsx';
import { motion, AnimatePresence, LayoutGroup } from 'framer-motion';
import { useState, useMemo, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import Text from '../ui/Text';
import { TEXT_COLOR_KEYS, TextColors, TextVariants, TextWeights } from '../../types/typography';
import { useShallow } from 'zustand/react/shallow';
import { useLibraryStore } from '../../store/useLibraryStore';
import { usePublishStore } from '../../store/usePublishStore';
import { toggleOpenSection, useOpenSections, useSettingsStore } from '../../store/useSettingsStore';
import { AlbumItem, Invokes, FolderTreeSort, SortDirection } from '../ui/AppProperties';
import PublishDestinationIcon from '../ui/PublishDestinationIcon';
import { toast } from 'react-toastify';
import { addPhotosToAlbum, forgetMissingAlbums, refreshPreviousImport, toastAddedToAlbum } from '../../utils/albums';
import {
  DUPLICATES_VIEW,
  PREVIOUS_IMPORT_VIEW,
  folderSelectionAfterClick,
  openFoldersOf,
} from '../../utils/libraryViews';
import { refreshDuplicateResult } from '../../utils/duplicates';
import { AlbumTreeItem, countSmartAlbums, mergeSmartAlbums } from '../../utils/smartAlbums';
import {
  isLibraryFilesDrag,
  mayContainLibraryDragPayload,
  readLibraryDragPayload,
  writeLibraryDragPayload,
} from '../../utils/libraryDragDrop';

export interface FolderTree {
  children: FolderTree[];
  isDir: boolean;
  name: string;
  path: string;
  imageCount?: number;
  containsImages?: boolean;
  hasSubdirs?: boolean;
  modified?: number;
  created?: number;
}

interface FolderTreeProps {
  isResizing: boolean;
  isVisible: boolean;
  onContextMenu(event: any, path: string | null, isPinned?: boolean): void;
  onAlbumContextMenu(event: any, item: AlbumTreeItem | null): void;
  onFoldersSelect(folders: string[]): void;
  onSelectAlbum(albumId: string, albumName: string, images: string[]): void;
  onSelectSmartAlbum(smartAlbumId: string): void;
  onSelectPreviousImport(): void;
  onSelectDuplicates(): void;
  onToggleFolder(folder: string): void;
  onOpenFolder(): void;
  onNavBack(): void;
  onNavForward(): void;
  onDropFiles(sourcePaths: string[], destinationFolder: string): void;
  onDropFolders(sourcePaths: string[], destinationFolder: string, copy: boolean): void;
  setIsVisible(visible: boolean): void;
  style: any;
  isInstantTransition: boolean;
}

interface TreeNodeProps {
  expandedFolders: Set<string>;
  isExpanded: boolean;
  node: FolderTree;
  onContextMenu(event: any, path: string, isPinned?: boolean): void;
  onFolderClick(folder: string, event: React.MouseEvent): void;
  onToggle(path: string): void;
  /** The folders marked in the tree: the selected ones, else those the open view lists. */
  markedFolderPaths: string[];
  pinnedFolders: string[];
  showImageCounts: boolean;
  isInstantTransition: boolean;
  folderIcons: Record<string, string>;
  onDropFiles(sourcePaths: string[], destinationFolder: string): void;
  onDropFolders(sourcePaths: string[], destinationFolder: string, copy: boolean): void;
}

interface VisibleProps {
  index: number;
  total: number;
}

const ALBUM_ICONS: Record<string, React.ElementType> = {
  plane: Plane,
  mountain: Mountain,
  sun: Sun,
  camera: Camera,
  map: Map,
  heart: Heart,
  star: Star,
  users: Users,
  user: User,
  car: Car,
  briefcase: Briefcase,
};

/** The folders of the rows shown in a section of the tree, top to bottom. */
const shownFolderPaths = (trees: FolderTree[], expandedFolders: Set<string>): string[] =>
  trees.flatMap((tree) => [
    tree.path,
    ...(expandedFolders.has(tree.path) ? shownFolderPaths(tree.children ?? [], expandedFolders) : []),
  ]);

const filterTree = (node: FolderTree | null, query: string): FolderTree | null => {
  if (!node) {
    return null;
  }

  const lowerCaseQuery = query.toLowerCase();
  const isMatch = node.name.toLowerCase().includes(lowerCaseQuery);

  if (!node.children || node.children.length === 0) {
    return isMatch ? node : null;
  }

  const filteredChildren = node.children
    .map((child: FolderTree) => filterTree(child, query))
    .filter((child: FolderTree | null): child is FolderTree => child !== null);

  if (isMatch || filteredChildren.length > 0) {
    return { ...node, children: filteredChildren };
  }

  return null;
};

const filterEmptyFolders = (node: FolderTree, preserveNode = false): FolderTree | null => {
  const children = (node.children || [])
    .map((child) => filterEmptyFolders(child))
    .filter((child): child is FolderTree => child !== null);

  if (!preserveNode && !node.containsImages && children.length === 0) return null;
  return { ...node, children };
};

const getAutoExpandedPaths = (node: FolderTree, paths: Set<string>) => {
  if (node.children && node.children.length > 0) {
    paths.add(node.path);
    node.children.forEach((child: FolderTree) => getAutoExpandedPaths(child, paths));
  }
};

const filterAlbumTree = (node: AlbumTreeItem, query: string): AlbumTreeItem | null => {
  const isMatch = node.name.toLowerCase().includes(query.toLowerCase());
  if (node.type !== 'group') return isMatch ? node : null;

  const filteredChildren = node.children
    .map((child) => filterAlbumTree(child, query))
    .filter((child): child is AlbumTreeItem => child !== null);
  return isMatch || filteredChildren.length > 0 ? { ...node, children: filteredChildren } : null;
};

const getAutoExpandedAlbumGroups = (node: AlbumTreeItem, groups: Set<string>) => {
  if (node.type === 'group' && node.children.length > 0) {
    groups.add(node.id);
    node.children.forEach((child) => getAutoExpandedAlbumGroups(child, groups));
  }
};

const sortFolderTree = (nodes: FolderTree[], sort: FolderTreeSort): FolderTree[] => {
  if (!nodes) return [];
  const sorted = [...nodes].sort((a, b) => {
    let comparison = 0;
    if (sort.key === 'name') comparison = a.name.localeCompare(b.name);
    else if (sort.key === 'modified') comparison = (a.modified || 0) - (b.modified || 0);
    else if (sort.key === 'created') comparison = (a.created || 0) - (b.created || 0);
    else if (sort.key === 'imageCount') comparison = (a.imageCount || 0) - (b.imageCount || 0);
    return sort.order === SortDirection.Ascending ? comparison : -comparison;
  });
  return sorted.map((node) => ({
    ...node,
    children: node.children && node.children.length > 0 ? sortFolderTree(node.children, sort) : node.children,
  }));
};

function FolderSortMenu({
  sort,
  onChange,
  isOpen,
  setIsOpen,
}: {
  sort: FolderTreeSort;
  onChange: (s: FolderTreeSort) => void;
  isOpen: boolean;
  setIsOpen: (open: boolean) => void;
}) {
  const menuRef = useRef<HTMLDivElement>(null);
  const { t } = useTranslation();

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) setIsOpen(false);
    };
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [setIsOpen]);

  const options = [
    { key: 'name', label: t('library.folders.sort.name') },
    { key: 'created', label: t('library.folders.sort.created') },
    { key: 'modified', label: t('library.folders.sort.modified') },
    { key: 'imageCount', label: t('library.folders.sort.imageCount') },
  ];

  return (
    <div className="relative" ref={menuRef}>
      <button
        className={clsx(
          'bg-surface rounded-md hover:bg-card-active flex items-center justify-center shrink-0 overflow-hidden transition-colors w-9 h-9 compact:w-7 compact:h-7',
          isOpen && 'bg-card-active',
        )}
        onClick={() => setIsOpen(!isOpen)}
        data-tooltip={t('library.folders.tooltips.sortFolders')}
      >
        <ArrowUpDown size={16} className="text-text-secondary" />
      </button>
      <AnimatePresence>
        {isOpen && (
          <motion.div
            initial={{ opacity: 0, scale: 0.95 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.95 }}
            transition={{ duration: 0.1, ease: 'easeOut' }}
            className="absolute right-0 top-full mt-2 w-48 origin-top-right z-50"
          >
            <div className="bg-surface/90 backdrop-blur-md border border-border-color/50 rounded-lg shadow-xl p-2 flex flex-col">
              <div className="px-3 py-2 relative flex items-center">
                <Text as="div" variant={TextVariants.small} weight={TextWeights.semibold} className="uppercase">
                  {t('library.header.viewOptions.sortBy')}
                </Text>
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    onChange({
                      ...sort,
                      order:
                        sort.order === SortDirection.Ascending ? SortDirection.Descending : SortDirection.Ascending,
                    });
                  }}
                  data-tooltip={
                    sort.order === SortDirection.Ascending
                      ? t('library.header.viewOptions.sortDescending')
                      : t('library.header.viewOptions.sortAscending')
                  }
                  className="absolute top-1/2 right-3 -translate-y-1/2 p-1 bg-transparent border-none text-text-secondary hover:text-text-primary rounded-sm transition-colors"
                >
                  {sort.order === SortDirection.Ascending ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
                </button>
              </div>

              {options.map((opt) => {
                const isSelected = sort.key === opt.key;
                return (
                  <button
                    key={opt.key}
                    className={clsx(
                      'w-full text-left px-3 py-2 rounded-md flex items-center justify-between transition-colors duration-150',
                      isSelected ? 'bg-card-active' : 'hover:bg-bg-primary',
                    )}
                    onClick={() => {
                      if (sort.key !== opt.key) {
                        onChange({ key: opt.key as any, order: sort.order });
                      }
                      setIsOpen(false);
                    }}
                  >
                    <Text
                      variant={TextVariants.label}
                      color={TextColors.primary}
                      weight={isSelected ? TextWeights.semibold : TextWeights.normal}
                    >
                      {opt.label}
                    </Text>
                    {isSelected && <Check size={16} className={TEXT_COLOR_KEYS[TextColors.primary]} />}
                  </button>
                );
              })}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function SectionHeader({
  title,
  isOpen,
  onToggle,
  addAction,
}: {
  title: string;
  isOpen: boolean;
  onToggle: () => void;
  /** A "+" shown while the pointer is over the header, as Lightroom Classic's panel headers have. */
  addAction?: { tooltip: string; onClick: (event: React.MouseEvent) => void };
}) {
  const { t } = useTranslation();

  return (
    <Text
      as="div"
      variant={TextVariants.small}
      weight={TextWeights.bold}
      className="flex items-center w-full px-1 py-1.5 compact:py-1 cursor-pointer group"
      onClick={onToggle}
      data-tooltip={
        isOpen
          ? t('library.folders.collapseSection', { section: title })
          : t('library.folders.expandSection', { section: title })
      }
    >
      <div className="p-0.5 rounded-md transition-colors">
        {isOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
      </div>
      <span className="ml-1 uppercase tracking-wider select-none">{title}</span>
      {addAction && (
        <button
          className="ml-auto p-0.5 rounded-md text-text-secondary opacity-0 group-hover:opacity-100 focus-visible:opacity-100 hover:bg-card-active hover:text-text-primary transition-opacity"
          onClick={(event) => {
            event.stopPropagation();
            addAction.onClick(event);
          }}
          data-tooltip={addAction.tooltip}
        >
          <Plus size={14} />
        </button>
      )}
    </Text>
  );
}

/** A plain album's photos, or those of a group's plain albums; smart albums are counted on their own row only. */
const getAlbumImageCount = (item: AlbumTreeItem): number => {
  if (item.type === 'album') return item.images.length;
  if (item.type === 'group') return item.children.reduce((sum, child) => sum + getAlbumImageCount(child), 0);
  return 0;
};

function AlbumTreeNode({
  item,
  expandedGroups,
  onToggle,
  onSelectAlbum,
  onSelectSmartAlbum,
  onContextMenu,
  selectedAlbumId,
  targetAlbumId,
  smartAlbumCounts,
  showImageCounts,
}: {
  item: AlbumTreeItem;
  expandedGroups: Set<string>;
  onToggle: (id: string) => void;
  onSelectAlbum: (id: string, name: string, images: string[]) => void;
  onSelectSmartAlbum: (id: string) => void;
  onContextMenu: (e: any, item: AlbumTreeItem) => void;
  selectedAlbumId: string | null;
  targetAlbumId: string | null;
  /** Each smart album's photo count; null until the library index is read. */
  smartAlbumCounts: ReadonlyMap<string, number> | null;
  showImageCounts: boolean;
}) {
  const { t } = useTranslation();
  const isGroup = item.type === 'group';
  const isSmart = item.type === 'smart';
  const isExpanded = expandedGroups.has(item.id);
  const isSelected = item.id === selectedAlbumId;
  const imageCount = isSmart ? (smartAlbumCounts?.get(item.id) ?? 0) : getAlbumImageCount(item);
  const published = usePublishStore((state) => state.publishedAlbums.get(item.id));
  const [isDropTarget, setIsDropTarget] = useState(false);
  // Photos dropped on an album join it; groups, smart albums and folder drags are refused, so no drop mark shows.
  const acceptsDrag = (dataTransfer: DataTransfer) => item.type === 'album' && isLibraryFilesDrag(dataTransfer);

  let ItemIcon: React.ElementType = isGroup ? (isExpanded ? FolderOpen : Folder) : isSmart ? SmartAlbumIcon : AlbumIcon;
  if (item.icon && ALBUM_ICONS[item.icon]) {
    ItemIcon = ALBUM_ICONS[item.icon];
  }
  const iconKey = item.icon || (isGroup ? (isExpanded ? 'group-open' : 'group-closed') : item.type);
  const handleClick = () => {
    if (item.type === 'group') onToggle(item.id);
    else if (item.type === 'smart') onSelectSmartAlbum(item.id);
    else onSelectAlbum(item.id, item.name, item.images);
  };

  return (
    <Text as="div" color={TextColors.primary} weight={TextWeights.medium}>
      <div
        className={clsx(
          'flex items-center gap-2 p-1.5 compact:py-0.5 compact:text-xs rounded-md transition-colors cursor-pointer',
          {
            'bg-surface': isSelected,
            'hover:bg-card-active': !isSelected,
            'ring-1 ring-inset ring-accent bg-accent/10': isDropTarget,
          },
        )}
        data-nav-id={item.id}
        onClick={handleClick}
        onContextMenu={(e) => onContextMenu(e, item)}
        onDragEnter={(event) => {
          if (acceptsDrag(event.dataTransfer)) event.preventDefault();
        }}
        onDragOver={(event) => {
          if (!acceptsDrag(event.dataTransfer)) return;
          event.preventDefault();
          event.dataTransfer.dropEffect = 'copy';
          setIsDropTarget(true);
        }}
        onDragLeave={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setIsDropTarget(false);
        }}
        onDrop={(event) => {
          event.preventDefault();
          event.stopPropagation();
          setIsDropTarget(false);
          const payload = readLibraryDragPayload(event.dataTransfer);
          if (item.type !== 'album' || payload?.kind !== 'files') return;
          void addPhotosToAlbum(item.id, payload.paths)
            .then((added) => toastAddedToAlbum(t, added, item.name))
            .catch((err) => toast.error(t('contextMenus.toasts.failedAddToAlbum', { err })));
        }}
      >
        <div className="relative w-5 h-5 flex items-center justify-center p-0.5 rounded-sm text-text-secondary shrink-0">
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={iconKey}
              initial={{ opacity: 0, scale: 0.5 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.5 }}
              transition={{ duration: 0.15 }}
              className="absolute"
            >
              <ItemIcon size={16} />
            </motion.div>
          </AnimatePresence>
        </div>

        <span onDoubleClick={() => isGroup && onToggle(item.id)} className="truncate flex-1 select-none">
          <span className="truncate">{item.name}</span>
          {imageCount > 0 && (
            <Text
              as="span"
              variant={TextVariants.small}
              color={TextColors.secondary}
              className={clsx(
                'inline-block ml-1 transition-all ease-in-out duration-300',
                showImageCounts ? 'opacity-100 translate-x-0' : 'opacity-0 translate-x-2',
              )}
            >
              ({imageCount})
            </Text>
          )}
        </span>

        {published && (
          <span
            className="flex items-center gap-1 text-text-secondary shrink-0"
            data-tooltip={
              published.waiting
                ? `${t('library.albums.published')} · ${t('export.publish.waiting', { count: published.waiting })}`
                : t('library.albums.published')
            }
          >
            {!!published.waiting && (
              <Text as="span" variant={TextVariants.small} color={TextColors.accent}>
                {published.waiting}
              </Text>
            )}
            <PublishDestinationIcon isSftp={published.isSftp} size={14} />
          </span>
        )}

        {item.id === targetAlbumId && (
          <span className="text-text-secondary shrink-0" data-tooltip={t('library.albums.targetAlbum')}>
            <Plus size={14} />
          </span>
        )}

        {isGroup && (
          <div
            className="text-text-secondary p-0.5 rounded-sm hover:bg-surface/50"
            onClick={(e) => {
              e.stopPropagation();
              onToggle(item.id);
            }}
          >
            {isExpanded ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
          </div>
        )}
      </div>

      <AnimatePresence>
        {item.type === 'group' && isExpanded && item.children.length > 0 && (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            className="pl-1 border-l-[1.5px] border-border-color/50 ml-3.75 overflow-hidden"
          >
            <div className="py-1">
              <AnimatePresence>
                {item.children.map((child) => (
                  <motion.div
                    key={child.id}
                    initial={{ opacity: 0, height: 0, x: -10 }}
                    animate={{ opacity: 1, height: 'auto', x: 0 }}
                    exit={{ opacity: 0, height: 0, x: -10, overflow: 'hidden' }}
                    transition={{ duration: 0.2 }}
                  >
                    <AlbumTreeNode
                      item={child}
                      expandedGroups={expandedGroups}
                      onToggle={onToggle}
                      onSelectAlbum={onSelectAlbum}
                      onSelectSmartAlbum={onSelectSmartAlbum}
                      onContextMenu={onContextMenu}
                      selectedAlbumId={selectedAlbumId}
                      targetAlbumId={targetAlbumId}
                      smartAlbumCounts={smartAlbumCounts}
                      showImageCounts={showImageCounts}
                    />
                  </motion.div>
                ))}
              </AnimatePresence>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </Text>
  );
}

/**
 * A view the app fills, above the albums: the photos of the last import (Plan item 138) or the last duplicate
 * search's groups (Plan item 151). It takes no drops, and right-clicking it shows the Albums section's menu.
 */
function CollectionViewNode({
  icon: Icon,
  imageCount,
  isSelected,
  label,
  onSelect,
  showImageCounts,
  tooltip,
  viewPath,
}: {
  icon: LucideIcon;
  imageCount: number;
  isSelected: boolean;
  label: string;
  onSelect(): void;
  showImageCounts: boolean;
  tooltip: string;
  viewPath: string;
}) {
  return (
    <Text as="div" color={TextColors.primary} weight={TextWeights.medium}>
      <div
        className={clsx(
          'flex items-center gap-2 p-1.5 compact:py-0.5 compact:text-xs rounded-md transition-colors cursor-pointer',
          isSelected ? 'bg-surface' : 'hover:bg-card-active',
        )}
        data-nav-id={viewPath}
        data-tooltip={tooltip}
        onClick={onSelect}
      >
        <div className="w-5 h-5 flex items-center justify-center p-0.5 text-text-secondary shrink-0">
          <Icon size={16} />
        </div>
        <span className="truncate flex-1 select-none">
          <span className="truncate">{label}</span>
          {imageCount > 0 && (
            <Text
              as="span"
              variant={TextVariants.small}
              color={TextColors.secondary}
              className={clsx(
                'inline-block ml-1 transition-all ease-in-out duration-300',
                showImageCounts ? 'opacity-100 translate-x-0' : 'opacity-0 translate-x-2',
              )}
            >
              ({imageCount})
            </Text>
          )}
        </span>
      </div>
    </Text>
  );
}

function TreeNode({
  expandedFolders,
  isExpanded,
  node,
  onContextMenu,
  onFolderClick,
  onToggle,
  markedFolderPaths,
  pinnedFolders,
  showImageCounts,
  isInstantTransition,
  folderIcons,
  onDropFiles,
  onDropFolders,
}: TreeNodeProps) {
  const hasChildren = node.hasSubdirs || (node.children && node.children.length > 0);
  const isSelected = markedFolderPaths.includes(node.path);
  const isPinned = pinnedFolders.includes(node.path);
  const [isDropTarget, setIsDropTarget] = useState(false);

  const handleFolderIconClick = (e: any) => {
    e.stopPropagation();
    if (hasChildren) {
      onToggle(node.path);
    }
  };

  const handleNameDoubleClick = () => {
    if (hasChildren) {
      onToggle(node.path);
    }
  };

  const containerVariants: any = {
    closed: { height: 0, opacity: 0, transition: { duration: 0.2, ease: 'easeInOut' } },
    open: { height: 'auto', opacity: 1, transition: { duration: 0.25, ease: 'easeInOut' } },
  };

  const itemVariants = {
    hidden: { opacity: 0, x: -15 },
    visible: ({ index, total }: VisibleProps) => ({
      opacity: 1,
      x: 0,
      transition: {
        duration: 0.25,
        delay: total < 8 ? index * 0.05 : 0,
      },
    }),
    exit: { opacity: 0, x: -15, transition: { duration: 0.2 } },
  };

  const currentFolderIconKey = folderIcons[node.path];
  let ResolvedIcon = isExpanded ? FolderOpen : Folder;
  if (currentFolderIconKey && ALBUM_ICONS[currentFolderIconKey]) {
    ResolvedIcon = ALBUM_ICONS[currentFolderIconKey];
  }
  const iconKey = currentFolderIconKey || (isExpanded ? 'folder-open' : 'folder-closed');

  return (
    <Text as="div" color={TextColors.primary} weight={TextWeights.medium}>
      <div
        className={clsx(
          'flex items-center gap-2 p-1.5 compact:py-0.5 compact:text-xs rounded-md transition-colors cursor-pointer',
          {
            'bg-surface': isSelected,
            'hover:bg-card-active': !isSelected,
            'ring-1 ring-inset ring-accent bg-accent/10': isDropTarget,
          },
        )}
        draggable
        onDragStart={(event) => writeLibraryDragPayload(event.dataTransfer, { kind: 'folders', paths: [node.path] })}
        onDragEnter={(event) => {
          if (mayContainLibraryDragPayload(event.dataTransfer)) event.preventDefault();
        }}
        onDragOver={(event) => {
          if (!mayContainLibraryDragPayload(event.dataTransfer)) return;
          event.preventDefault();
          event.dataTransfer.dropEffect = event.metaKey || event.ctrlKey ? 'copy' : 'move';
          setIsDropTarget(true);
        }}
        onDragLeave={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setIsDropTarget(false);
        }}
        onDrop={(event) => {
          event.preventDefault();
          event.stopPropagation();
          setIsDropTarget(false);
          const payload = readLibraryDragPayload(event.dataTransfer);
          if (!payload) return;
          if (payload.kind === 'folders') {
            onDropFolders(payload.paths, node.path, event.metaKey || event.ctrlKey);
          } else {
            onDropFiles(payload.paths, node.path);
          }
        }}
        data-nav-id={node.path}
        onClick={(event) => onFolderClick(node.path, event)}
        onContextMenu={(e: any) => onContextMenu(e, node.path, isPinned)}
      >
        <div
          className={clsx(
            'relative w-5 h-5 flex items-center justify-center p-0.5 rounded-sm transition-colors shrink-0',
            {
              [TEXT_COLOR_KEYS[TextColors.secondary]]: !isExpanded,
              'hover:bg-surface-hover': !isSelected && hasChildren,
            },
          )}
          onClick={handleFolderIconClick}
        >
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={iconKey}
              initial={{ opacity: 0, scale: 0.5 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.5 }}
              transition={{ duration: 0.15 }}
              className="absolute"
            >
              <ResolvedIcon size={16} />
            </motion.div>
          </AnimatePresence>
        </div>

        <span onDoubleClick={handleNameDoubleClick} className="truncate select-none flex-1">
          <span className="truncate">{node.name}</span>
          {typeof node.imageCount === 'number' && node.imageCount > 0 && (
            <Text
              as="span"
              variant={TextVariants.small}
              color={TextColors.secondary}
              className={clsx(
                'inline-block ml-1 transition-all ease-in-out duration-300',
                showImageCounts ? 'opacity-100 translate-x-0' : 'opacity-0 translate-x-2',
              )}
            >
              ({node.imageCount})
            </Text>
          )}
        </span>

        {hasChildren && (
          <Text
            as="div"
            color={TextColors.secondary}
            className="p-0.5 rounded-sm hover:bg-surface/50"
            onClick={handleFolderIconClick}
          >
            {isExpanded ? <ChevronUp size={16} className="shrink-0" /> : <ChevronDown size={16} className="shrink-0" />}
          </Text>
        )}
      </div>

      <AnimatePresence initial={false}>
        {hasChildren && isExpanded && node.children && node.children.length > 0 && (
          <motion.div
            animate="open"
            className="pl-1 border-l-[1.5px] border-border-color/50 ml-3.75 overflow-hidden"
            exit="closed"
            initial={isInstantTransition ? 'open' : 'closed'}
            key="children-container"
            variants={containerVariants}
          >
            <div className="py-1">
              <AnimatePresence>
                {node?.children?.map((childNode: any, index: number) => (
                  <motion.div
                    animate="visible"
                    custom={{ index, total: node.children.length }}
                    exit="exit"
                    initial={isInstantTransition ? 'visible' : 'hidden'}
                    key={childNode.path}
                    layout={isInstantTransition ? false : 'position'}
                    variants={itemVariants}
                  >
                    <TreeNode
                      expandedFolders={expandedFolders}
                      isExpanded={expandedFolders.has(childNode.path)}
                      node={childNode}
                      onContextMenu={onContextMenu}
                      onFolderClick={onFolderClick}
                      onToggle={onToggle}
                      markedFolderPaths={markedFolderPaths}
                      pinnedFolders={pinnedFolders}
                      showImageCounts={showImageCounts}
                      isInstantTransition={isInstantTransition}
                      folderIcons={folderIcons}
                      onDropFiles={onDropFiles}
                      onDropFolders={onDropFolders}
                    />
                  </motion.div>
                ))}
              </AnimatePresence>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </Text>
  );
}

export default function FolderTree({
  isResizing,
  isVisible,
  onContextMenu,
  onAlbumContextMenu,
  onFoldersSelect,
  onSelectAlbum,
  onSelectSmartAlbum,
  onSelectPreviousImport,
  onSelectDuplicates,
  onToggleFolder,
  onOpenFolder,
  onNavBack,
  onNavForward,
  setIsVisible,
  style,
  isInstantTransition,
  onDropFiles,
  onDropFolders,
}: FolderTreeProps) {
  const { t } = useTranslation();
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );
  const {
    folderTrees,
    pinnedFolderTrees,
    currentFolderPath: selectedPath,
    expandedFolders,
    isTreeLoading: isLoading,
    albumTree,
    smartAlbums,
    libraryIndex,
    openAlbumId,
    previousImportPaths,
    duplicateGroups,
    expandedAlbumGroups,
    activeFolderPaths,
    selectedFolderPaths,
    navHistory,
    navIndex,
  } = useLibraryStore(
    useShallow((state) => ({
      folderTrees: state.folderTrees,
      pinnedFolderTrees: state.pinnedFolderTrees,
      // The folder being opened is selected at once, before its images are listed.
      currentFolderPath: state.pendingFolderPath ?? state.currentFolderPath,
      expandedFolders: state.expandedFolders,
      isTreeLoading: state.isTreeLoading,
      albumTree: state.albumTree,
      smartAlbums: state.smartAlbums,
      libraryIndex: state.libraryIndex,
      // Album and smart album ids are unique across both.
      openAlbumId: state.activeAlbumId ?? state.activeSmartAlbumId,
      previousImportPaths: state.previousImportPaths,
      duplicateGroups: state.duplicateGroups,
      expandedAlbumGroups: state.expandedAlbumGroups,
      activeFolderPaths: state.activeFolderPaths,
      selectedFolderPaths: state.selectedFolderPaths,
      navHistory: state.navHistory,
      navIndex: state.navIndex,
    })),
  );

  const [searchQuery, setSearchQuery] = useState('');
  const [isHovering, setIsHovering] = useState(false);
  const [isSortMenuOpen, setIsSortMenuOpen] = useState(false);
  const pinnedFolders = appSettings?.pinnedFolders || [];
  const openSections = useOpenSections();
  // Shown while the sidebar is hovered, or all the time when the user asks for it (Plan item 106).
  const areImageCountsShown =
    !!appSettings?.enableFolderImageCounts && (isHovering || !!appSettings?.alwaysShowFolderImageCounts);
  const hideEmptyFolders = appSettings?.hideEmptyFolders ?? false;
  const folderIcons = appSettings?.folderIcons || {};
  const folderTreeSort: FolderTreeSort = appSettings?.folderTreeSort || { key: 'name', order: SortDirection.Ascending };
  const showHeaderButtons = isHovering || isSortMenuOpen;

  useEffect(() => {
    invoke<AlbumItem[]>(Invokes.GetAlbums).then((albumTree) => {
      useLibraryStore.getState().setLibrary({ albumTree });
      forgetMissingAlbums(albumTree);
    });
    void refreshPreviousImport();
    void refreshDuplicateResult();
  }, []);

  const handleEmptyAreaContextMenu = (e: any) => {
    if (e.target === e.currentTarget) {
      onContextMenu(e, null, false);
    }
  };

  const toggleAlbumGroup = (id: string) => {
    useLibraryStore.getState().setLibrary((state) => {
      const next = new Set(state.expandedAlbumGroups);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return { expandedAlbumGroups: next };
    });
  };

  const trimmedQuery = searchQuery.trim();
  const isSearching = trimmedQuery.length > 1;

  // The tree scrolls to the folder or album shown (Back, Forward, Go to Folder, a cleared search),
  // as upstream `eb68590b`, `5179ff29`; once at launch without animation.
  const scrollRef = useRef<HTMLDivElement>(null);
  const hasRevealedRef = useRef(false);
  const currentNavId = openAlbumId ?? selectedPath;
  useEffect(() => {
    const container = scrollRef.current;
    if (!container || !currentNavId || isSearching) return;
    const selector = `[data-nav-id="${CSS.escape(currentNavId)}"]`;

    const reveal = () => {
      const view = container.getBoundingClientRect();
      const rects = [...container.querySelectorAll(selector)].map((row) => row.getBoundingClientRect());
      if (rects.length === 0) return false;
      if (rects.some((rect) => rect.top >= view.top && rect.bottom <= view.bottom)) {
        hasRevealedRef.current = true;
        return true;
      }

      const rect = rects[0];
      const top = container.scrollTop + rect.top - view.top;
      if (top + rect.height > container.scrollHeight) return false;

      const isPartlyVisible = rect.bottom > view.top && rect.top < view.bottom;
      const target = !isPartlyVisible
        ? top - (container.clientHeight - rect.height) / 2
        : rect.top < view.top
          ? top
          : top + rect.height - container.clientHeight;
      container.scrollTo({ top: target, behavior: hasRevealedRef.current ? 'smooth' : 'instant' });
      hasRevealedRef.current = true;
      return true;
    };

    if (reveal()) return;

    // The row may appear only once its parents have expanded: try again as the tree grows, until
    // the user scrolls the tree.
    const observer = new ResizeObserver(() => {
      if (reveal()) stop();
    });
    const stop = () => {
      observer.disconnect();
      container.removeEventListener('wheel', stop);
      container.removeEventListener('pointerdown', stop);
    };
    [...container.children].forEach((child) => observer.observe(child));
    container.addEventListener('wheel', stop, { passive: true });
    container.addEventListener('pointerdown', stop);
    return stop;
  }, [currentNavId, isSearching]);

  const filteredTrees = useMemo(() => {
    let base = hideEmptyFolders
      ? folderTrees.map((tree) => filterEmptyFolders(tree, true)).filter((tree): tree is FolderTree => tree !== null)
      : folderTrees;
    if (isSearching) {
      base = base.map((tree: any) => filterTree(tree, trimmedQuery)).filter((t: any) => t !== null);
    }
    return sortFolderTree(base, folderTreeSort);
  }, [folderTrees, trimmedQuery, isSearching, folderTreeSort, hideEmptyFolders]);

  const filteredPinnedTrees = useMemo(() => {
    let base = hideEmptyFolders
      ? pinnedFolderTrees
          .map((tree) => filterEmptyFolders(tree, true))
          .filter((tree): tree is FolderTree => tree !== null)
      : pinnedFolderTrees;
    if (isSearching) {
      base = base.map((pinnedTree) => filterTree(pinnedTree, trimmedQuery)).filter((t): t is FolderTree => t !== null);
    }
    return sortFolderTree(base, folderTreeSort);
  }, [pinnedFolderTrees, trimmedQuery, isSearching, folderTreeSort, hideEmptyFolders]);

  const searchAutoExpandedFolders = useMemo(() => {
    if (!isSearching) return new Set<string>();
    const newExpanded = new Set<string>();
    filteredTrees.forEach((t: any) => getAutoExpandedPaths(t, newExpanded));
    filteredPinnedTrees.forEach((pinned) => getAutoExpandedPaths(pinned, newExpanded));
    return newExpanded;
  }, [isSearching, filteredTrees, filteredPinnedTrees]);

  const effectiveExpandedFolders = useMemo(() => {
    return new Set([...expandedFolders, ...searchAutoExpandedFolders]);
  }, [expandedFolders, searchAutoExpandedFolders]);

  const markedFolderPaths = useMemo(
    () =>
      selectedFolderPaths.length > 0
        ? selectedFolderPaths
        : openFoldersOf({ currentFolderPath: selectedPath, activeFolderPaths }),
    [activeFolderPaths, selectedFolderPaths, selectedPath],
  );

  // Shift and Cmd/Ctrl build on the marked folders and show them all together (Plan item 175).
  const handleFolderClick = (path: string, event: React.MouseEvent) => {
    const shownFolders = [filteredPinnedTrees, filteredTrees].map((trees) =>
      shownFolderPaths(trees, effectiveExpandedFolders),
    );
    const folders = folderSelectionAfterClick(
      markedFolderPaths,
      path,
      { isRange: event.shiftKey, isToggle: event.metaKey || event.ctrlKey },
      shownFolders,
    );
    useLibraryStore.getState().setLibrary({ selectedFolderPaths: folders, multiSelectedPaths: [] });
    onFoldersSelect(folders);
  };

  const shownAlbumTree = useMemo(() => mergeSmartAlbums(albumTree, smartAlbums), [albumTree, smartAlbums]);
  const smartAlbumCounts = useMemo(
    () => (libraryIndex ? countSmartAlbums(smartAlbums, libraryIndex, albumTree, appSettings?.imageStacks) : null),
    [albumTree, appSettings?.imageStacks, libraryIndex, smartAlbums],
  );

  const filteredAlbumTree = useMemo(() => {
    if (!isSearching) return shownAlbumTree;
    return shownAlbumTree
      .map((item) => filterAlbumTree(item, trimmedQuery))
      .filter((item): item is AlbumTreeItem => item !== null);
  }, [shownAlbumTree, trimmedQuery, isSearching]);

  const searchAutoExpandedAlbumGroups = useMemo(() => {
    if (!isSearching) return new Set<string>();
    const newExpanded = new Set<string>();
    filteredAlbumTree.forEach((t: any) => getAutoExpandedAlbumGroups(t, newExpanded));
    return newExpanded;
  }, [isSearching, filteredAlbumTree]);

  const effectiveExpandedAlbumGroups = useMemo(() => {
    return new Set([...expandedAlbumGroups, ...searchAutoExpandedAlbumGroups]);
  }, [expandedAlbumGroups, searchAutoExpandedAlbumGroups]);

  useEffect(() => {
    if (isSearching && appSettings) {
      const hasPinnedResults = filteredPinnedTrees && filteredPinnedTrees.length > 0;
      const hasBaseResults = filteredTrees && filteredTrees.length > 0;
      const hasAlbumResults = filteredAlbumTree && filteredAlbumTree.length > 0;

      let newSections = [...openSections];
      let changed = false;

      if (hasPinnedResults && !newSections.includes('pinned')) {
        newSections.push('pinned');
        changed = true;
      }
      if (hasBaseResults && !newSections.includes('current')) {
        newSections.push('current');
        changed = true;
      }
      if (hasAlbumResults && !newSections.includes('albums')) {
        newSections.push('albums');
        changed = true;
      }

      if (changed) {
        handleSettingsChange({ ...appSettings, openTreeSections: newSections });
      }
    }
  }, [
    isSearching,
    filteredTrees,
    filteredPinnedTrees,
    filteredAlbumTree,
    openSections,
    handleSettingsChange,
    appSettings,
  ]);

  const isPinnedOpen = openSections.includes('pinned');
  const isCurrentOpen = openSections.includes('current');
  const isAlbumsOpen = openSections.includes('albums');

  const hasVisiblePinnedTrees = filteredPinnedTrees && filteredPinnedTrees.length > 0;
  const hasVisibleAlbums = filteredAlbumTree && filteredAlbumTree.length > 0;
  // Previous Import heads the albums once there was an import (Plan item 138); a search shows only matches.
  const showPreviousImport = previousImportPaths !== null && !isSearching;
  // Duplicates follows once a search was run (Plan item 151), until the next search replaces its groups.
  const showDuplicates = duplicateGroups !== null && !isSearching;
  const showAlbumsSection =
    hasVisibleAlbums || showPreviousImport || showDuplicates || (!isSearching && shownAlbumTree.length === 0);
  const duplicateCount = duplicateGroups?.reduce((count, group) => count + group.paths.length, 0) ?? 0;

  return (
    <div
      className={clsx(
        'compact-sidebar relative bg-bg-secondary rounded-lg shrink-0',
        !isResizing && 'transition-[width] duration-300 ease-in-out',
      )}
      style={style}
      onMouseEnter={() => setIsHovering(true)}
      onMouseLeave={() => setIsHovering(false)}
    >
      {!isVisible && (
        <button
          className="absolute top-1/2 -translate-y-1/2 right-1 w-6 h-10 hover:bg-card-active rounded-md flex items-center justify-center z-30"
          onClick={() => setIsVisible(true)}
          data-tooltip={t('library.folders.tooltips.expand')}
        >
          <ChevronRight size={16} />
        </button>
      )}

      {isVisible && (
        <div className="p-2 flex flex-col h-full">
          <div className="pt-1 pb-2">
            <div className="flex items-center">
              <AnimatePresence>
                {showHeaderButtons && (
                  <motion.div
                    initial={{ width: 0, opacity: 0, marginRight: 0 }}
                    animate={{ width: 'auto', opacity: 1, marginRight: 4 }}
                    exit={{ width: 0, opacity: 0, marginRight: 0 }}
                    transition={{ duration: 0.2, ease: 'easeInOut' }}
                    className="flex items-center shrink-0 overflow-hidden"
                  >
                    <button
                      className="bg-surface rounded-md hover:bg-card-active flex items-center justify-center shrink-0 transition-colors w-9 h-9 compact:w-7 compact:h-7"
                      onClick={() => setIsVisible(false)}
                      data-tooltip={t('library.folders.tooltips.collapse')}
                    >
                      <ChevronLeft size={17.5} className="text-text-secondary" />
                    </button>
                  </motion.div>
                )}
              </AnimatePresence>

              <div className="relative flex-1 min-w-0">
                <Search size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-text-secondary" />
                <input
                  type="text"
                  placeholder={t('library.folders.searchPlaceholder')}
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  className="w-full bg-surface border border-transparent rounded-md pl-9 pr-8 py-2 compact:py-1 text-sm compact:text-xs focus:outline-hidden truncate"
                />
                {searchQuery && (
                  <button
                    onClick={() => setSearchQuery('')}
                    className="absolute right-2 top-1/2 -translate-y-1/2 p-1 rounded-full hover:bg-card-active"
                    data-tooltip={t('library.folders.tooltips.clearSearch')}
                  >
                    <X size={16} className="text-text-secondary" />
                  </button>
                )}
              </div>

              <AnimatePresence>
                {showHeaderButtons && (
                  <motion.div
                    initial={{ width: 0, opacity: 0, marginLeft: 0 }}
                    animate={{ width: 'auto', opacity: 1, marginLeft: 4 }}
                    exit={{ width: 0, opacity: 0, marginLeft: 0 }}
                    transition={{ duration: 0.2, ease: 'easeInOut' }}
                    className={clsx(
                      'flex items-center shrink-0',
                      isSortMenuOpen ? 'overflow-visible' : 'overflow-hidden',
                    )}
                  >
                    <button
                      className="bg-surface rounded-md hover:bg-card-active flex items-center justify-center shrink-0 transition-colors w-9 h-9 compact:w-7 compact:h-7 mr-1 disabled:opacity-50 disabled:cursor-not-allowed"
                      disabled={navIndex <= 0}
                      onClick={onNavBack}
                      data-tooltip={t('library.folders.tooltips.navBack')}
                    >
                      <ArrowLeft size={16} className="text-text-secondary" />
                    </button>
                    <button
                      className="bg-surface rounded-md hover:bg-card-active flex items-center justify-center shrink-0 transition-colors w-9 h-9 compact:w-7 compact:h-7 mr-1 disabled:opacity-50 disabled:cursor-not-allowed"
                      disabled={navIndex >= navHistory.length - 1}
                      onClick={onNavForward}
                      data-tooltip={t('library.folders.tooltips.navForward')}
                    >
                      <ArrowRight size={16} className="text-text-secondary" />
                    </button>
                    <FolderSortMenu
                      sort={folderTreeSort}
                      onChange={(newSort) => {
                        if (appSettings) handleSettingsChange({ ...appSettings, folderTreeSort: newSort });
                      }}
                      isOpen={isSortMenuOpen}
                      setIsOpen={setIsSortMenuOpen}
                    />
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
            <Text
              as="button"
              weight={TextWeights.medium}
              className="mt-2 flex items-center gap-2 w-full bg-surface rounded-md px-3 py-2 compact:py-1 text-sm compact:text-xs hover:bg-card-active hover:text-text-primary transition-colors"
              onClick={onOpenFolder}
            >
              <Plus size={16} className="shrink-0" />
              <span className="select-none truncate">{t('library.folders.addFolder')}</span>
            </Text>
          </div>

          <LayoutGroup id="folder-tree">
            <div ref={scrollRef} className="flex-1 overflow-y-auto" onContextMenu={handleEmptyAreaContextMenu}>
              {hasVisiblePinnedTrees && (
                <>
                  <div>
                    <SectionHeader
                      title={t('library.folders.sections.pinned')}
                      isOpen={isPinnedOpen}
                      onToggle={() => toggleOpenSection('pinned')}
                    />
                  </div>
                  <AnimatePresence initial={false}>
                    {isPinnedOpen && (
                      <motion.div
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: 'auto', opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        transition={{ duration: 0.2, ease: 'easeInOut' }}
                        className="overflow-hidden"
                      >
                        <div className="pt-1 pb-2">
                          <AnimatePresence>
                            {filteredPinnedTrees.map((pinnedTree, index) => (
                              <motion.div
                                key={pinnedTree.path}
                                animate="visible"
                                custom={{ index, total: filteredPinnedTrees.length }}
                                exit="exit"
                                initial={isInstantTransition ? 'visible' : 'hidden'}
                                layout={isInstantTransition ? false : 'position'}
                                variants={{
                                  hidden: { opacity: 0, x: -15 },
                                  visible: ({ index, total }: VisibleProps) => ({
                                    opacity: 1,
                                    x: 0,
                                    transition: { duration: 0.25, delay: total < 8 ? index * 0.05 : 0 },
                                  }),
                                  exit: { opacity: 0, x: -15, transition: { duration: 0.2 } },
                                }}
                              >
                                <TreeNode
                                  expandedFolders={effectiveExpandedFolders}
                                  isExpanded={effectiveExpandedFolders.has(pinnedTree.path)}
                                  node={pinnedTree}
                                  onContextMenu={onContextMenu}
                                  onFolderClick={handleFolderClick}
                                  onToggle={onToggleFolder}
                                  markedFolderPaths={markedFolderPaths}
                                  pinnedFolders={pinnedFolders}
                                  showImageCounts={areImageCountsShown}
                                  isInstantTransition={isInstantTransition}
                                  folderIcons={folderIcons}
                                  onDropFiles={onDropFiles}
                                  onDropFolders={onDropFolders}
                                />
                              </motion.div>
                            ))}
                          </AnimatePresence>
                        </div>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </>
              )}

              {showAlbumsSection && (
                <>
                  <div>
                    <SectionHeader
                      title={t('library.folders.sections.albums')}
                      isOpen={isAlbumsOpen}
                      onToggle={() => toggleOpenSection('albums')}
                      addAction={{
                        tooltip: t('library.folders.tooltips.newAlbum'),
                        onClick: (event) => onAlbumContextMenu(event, null),
                      }}
                    />
                  </div>
                  <AnimatePresence>
                    {isAlbumsOpen && (
                      <motion.div
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: 'auto', opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        className="overflow-hidden"
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          onAlbumContextMenu(e, null);
                        }}
                      >
                        <div className="pt-1 pb-2">
                          {showPreviousImport && (
                            <CollectionViewNode
                              icon={PreviousImportIcon}
                              imageCount={previousImportPaths.length}
                              isSelected={selectedPath === PREVIOUS_IMPORT_VIEW}
                              label={t('library.albums.previousImport')}
                              onSelect={onSelectPreviousImport}
                              showImageCounts={areImageCountsShown}
                              tooltip={t('library.albums.previousImportTooltip')}
                              viewPath={PREVIOUS_IMPORT_VIEW}
                            />
                          )}
                          {showDuplicates && (
                            <CollectionViewNode
                              icon={DuplicatesIcon}
                              imageCount={duplicateCount}
                              isSelected={selectedPath === DUPLICATES_VIEW}
                              label={t('library.duplicates.view')}
                              onSelect={onSelectDuplicates}
                              showImageCounts={areImageCountsShown}
                              tooltip={t('library.duplicates.viewTooltip')}
                              viewPath={DUPLICATES_VIEW}
                            />
                          )}
                          <AnimatePresence>
                            {filteredAlbumTree.map((item) => (
                              <motion.div
                                key={item.id}
                                initial={{ opacity: 0, height: 0, x: -15 }}
                                animate={{ opacity: 1, height: 'auto', x: 0 }}
                                exit={{ opacity: 0, height: 0, x: -15, overflow: 'hidden' }}
                                transition={{ duration: 0.2 }}
                                layout="position"
                              >
                                <AlbumTreeNode
                                  item={item}
                                  expandedGroups={effectiveExpandedAlbumGroups}
                                  onToggle={toggleAlbumGroup}
                                  onSelectAlbum={onSelectAlbum}
                                  onSelectSmartAlbum={onSelectSmartAlbum}
                                  onContextMenu={onAlbumContextMenu}
                                  selectedAlbumId={openAlbumId}
                                  targetAlbumId={appSettings?.targetAlbumId ?? null}
                                  smartAlbumCounts={smartAlbumCounts}
                                  showImageCounts={areImageCountsShown}
                                />
                              </motion.div>
                            ))}
                          </AnimatePresence>
                          {shownAlbumTree.length === 0 && !isSearching && (
                            <motion.div layout="position">
                              <Text variant={TextVariants.small} className="p-2 text-center">
                                {t('library.folders.albumsEmpty')}
                              </Text>
                            </motion.div>
                          )}
                        </div>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </>
              )}

              {filteredTrees && filteredTrees.length > 0 && (
                <>
                  <div>
                    <SectionHeader
                      title={t('library.folders.sections.folders')}
                      isOpen={isCurrentOpen}
                      onToggle={() => toggleOpenSection('current')}
                    />
                  </div>
                  <AnimatePresence initial={false}>
                    {isCurrentOpen && (
                      <motion.div
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: 'auto', opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        transition={{ duration: 0.2, ease: 'easeInOut' }}
                        className="overflow-hidden"
                      >
                        <div className="pt-1">
                          <AnimatePresence>
                            {filteredTrees.map((tree: any, index: number) => (
                              <motion.div
                                key={tree.path}
                                animate="visible"
                                custom={{ index, total: filteredTrees.length }}
                                exit="exit"
                                initial={isInstantTransition ? 'visible' : 'hidden'}
                                layout={isInstantTransition ? false : 'position'}
                                variants={{
                                  hidden: { opacity: 0, x: -15 },
                                  visible: ({ index, total }: VisibleProps) => ({
                                    opacity: 1,
                                    x: 0,
                                    transition: { duration: 0.25, delay: total < 8 ? index * 0.05 : 0 },
                                  }),
                                  exit: { opacity: 0, x: -15, transition: { duration: 0.2 } },
                                }}
                              >
                                <TreeNode
                                  expandedFolders={effectiveExpandedFolders}
                                  isExpanded={effectiveExpandedFolders.has(tree.path)}
                                  node={tree}
                                  onContextMenu={onContextMenu}
                                  onFolderClick={handleFolderClick}
                                  onToggle={onToggleFolder}
                                  markedFolderPaths={markedFolderPaths}
                                  pinnedFolders={pinnedFolders}
                                  showImageCounts={areImageCountsShown}
                                  isInstantTransition={isInstantTransition}
                                  folderIcons={folderIcons}
                                  onDropFiles={onDropFiles}
                                  onDropFolders={onDropFolders}
                                />
                              </motion.div>
                            ))}
                          </AnimatePresence>
                        </div>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </>
              )}

              {!filteredTrees?.length && !hasVisiblePinnedTrees && !hasVisibleAlbums && isSearching && (
                <Text className="p-2 text-center">{t('library.folders.noFoldersFound')}</Text>
              )}

              {folderTrees.length === 0 && pinnedFolderTrees.length === 0 && !isSearching && (
                <div className="pt-1">
                  {isLoading ? (
                    <Text className="animate-pulse p-2">{t('library.folders.loading')}</Text>
                  ) : (
                    <Text className="p-2">{t('library.folders.openFolderInstruction')}</Text>
                  )}
                </div>
              )}
            </div>
          </LayoutGroup>
        </div>
      )}
    </div>
  );
}
