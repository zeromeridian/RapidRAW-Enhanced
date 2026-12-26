import React, { useState, useEffect, useRef, useMemo, useCallback } from 'react';
import { motion, AnimatePresence } from 'framer-motion';
import clsx from 'clsx';
import { Search, Loader2, X, SlidersHorizontal, ChevronUp, ChevronDown, HelpCircle, Tag } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useShallow } from 'zustand/react/shallow';
import { useLibraryStore } from '../../../store/useLibraryStore';
import {
  LibraryViewMode,
  SortCriteria,
  SortDirection,
  ExifOverlay,
  GroupingMode,
  ThumbnailAspectRatio,
} from '../../ui/AppProperties';
import Text from '../../ui/Text';
import { TextColors, TextVariants, TextWeights } from '../../../types/typography';
import Button from '../../ui/Button';
import Switch from '../../ui/Switch';
import Dropdown from '../../ui/Dropdown';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { useUIStore } from '../../../store/useUIStore';
import { ADVANCED_QUERY_REGEX } from '../../../hooks/useSortedLibrary';
import { displayTag } from '../../../utils/keywords';

function DropdownMenu({ buttonContent, buttonTitle, children, contentClassName = 'w-56' }: any) {
  const [isOpen, setIsOpen] = useState(false);
  const dropdownRef = useRef<any>(null);

  useEffect(() => {
    const handleClickOutside = (event: any) => {
      if (dropdownRef.current && !dropdownRef.current.contains(event.target)) {
        setIsOpen(false);
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, []);

  return (
    <div className="relative" ref={dropdownRef}>
      <Button
        aria-expanded={isOpen}
        aria-haspopup="true"
        className="h-12 compact:h-9 w-12 bg-surface text-text-primary shadow-none p-0 flex items-center justify-center"
        onClick={() => setIsOpen(!isOpen)}
        data-tooltip={buttonTitle}
      >
        {buttonContent}
      </Button>
      <AnimatePresence>
        {isOpen && (
          <motion.div
            className={`absolute right-0 mt-2 ${contentClassName} origin-top-right z-20`}
            initial={{ opacity: 0, scale: 0.95 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.95 }}
            transition={{ duration: 0.1, ease: 'easeOut' }}
          >
            <div
              className="bg-surface/90 backdrop-blur-md rounded-lg shadow-xl"
              role="menu"
              aria-orientation="vertical"
            >
              {children}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

interface SegmentedSwitchProps {
  options: { id: string | number; label: string }[];
  value: string | number;
  onChange: (id: any) => void;
}

const SegmentedSwitch = ({ options, value, onChange }: SegmentedSwitchProps) => {
  const [bubbleStyle, setBubbleStyle] = useState({});
  const isInitialAnimation = useRef(true);

  const selectedIndex = options.findIndex((m) => m.id === value);
  const hasSelection = selectedIndex >= 0;

  useEffect(() => {
    const safeIndex = hasSelection ? selectedIndex : 0;
    const widthPercent = 100 / options.length;
    const targetX = `${safeIndex * 100}%`;
    const targetWidth = `${widthPercent}%`;

    if (isInitialAnimation.current) {
      setBubbleStyle({ x: targetX, width: targetWidth, opacity: hasSelection ? 1 : 0 });
      isInitialAnimation.current = false;
    } else {
      setBubbleStyle({ x: targetX, width: targetWidth, opacity: hasSelection ? 1 : 0 });
    }
  }, [value, options, hasSelection]);

  return (
    <div className="w-full bg-bg-primary p-1 rounded-md">
      <div className="relative flex w-full">
        <motion.div
          className="absolute top-0 bottom-0 left-0 z-0 bg-card-active shadow-xs"
          style={{ borderRadius: 'var(--radius-md)' }}
          animate={bubbleStyle}
          initial={false}
          transition={{ type: 'spring', bounce: 0.2, duration: 0.6 }}
        />
        {options.map((option) => (
          <button
            key={option.id}
            onClick={() => onChange(option.id)}
            className={clsx(
              'relative flex-1 flex items-center justify-center px-2 py-1.5 text-xs font-medium rounded-md transition-colors truncate',
              {
                'text-text-secondary hover:text-text-primary': value !== option.id,
                'text-text-primary font-semibold': value === option.id,
              },
            )}
            style={{ WebkitTapHighlightColor: 'transparent' }}
          >
            <span className="relative z-10">{option.label}</span>
          </button>
        ))}
      </div>
    </div>
  );
};

/**
 * The library search: a magnifier until it is used (Plan item 166, owner 2026-12-26), then a field
 * as wide as the header allows. A click on the magnifier or Find (Ctrl/Cmd+F) opens it; it stays
 * open while it holds text, tags or keywords and closes again when left empty. In a keyword view
 * its keywords lead as chips: removing one shows the rest, removing the last returns to the folder.
 */
export function SearchInput({ indexingProgress, isIndexing }: any) {
  const { t } = useTranslation();
  const { searchCriteria, setSearchCriteria, activeKeywords } = useLibraryStore(
    useShallow((state) => ({
      searchCriteria: state.searchCriteria,
      setSearchCriteria: state.setSearchCriteria,
      activeKeywords: state.activeKeywords,
    })),
  );
  const keywordSelectHandler = useUIStore((state) => state.keywordSelectHandler);
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const { tags, text, mode } = searchCriteria;
  const searchFocusRequest = useUIStore((state) => state.searchFocusRequest);
  const lastSearchFocusRequest = useRef(searchFocusRequest);
  const [isExpanded, setIsExpanded] = useState(false);
  const hasSearch = tags.length > 0 || !!text || activeKeywords.length > 0;
  const isOpen = isExpanded || hasSearch;

  const openSearch = useCallback(() => {
    setIsExpanded(true);
    // The field mounts with this render; focus it once it is there.
    requestAnimationFrame(() => inputRef.current?.focus());
  }, []);

  useEffect(() => {
    if (searchFocusRequest === lastSearchFocusRequest.current) return;
    lastSearchFocusRequest.current = searchFocusRequest;
    openSearch();
  }, [searchFocusRequest, openSearch]);

  // An empty field closes when the user turns elsewhere (also while indexing, when it cannot take focus).
  useEffect(() => {
    if (!isOpen || hasSearch) return;
    const handleMouseDown = (event: MouseEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) setIsExpanded(false);
    };
    document.addEventListener('mousedown', handleMouseDown);
    return () => document.removeEventListener('mousedown', handleMouseDown);
  }, [isOpen, hasSearch]);

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    setSearchCriteria((prev) => ({ ...prev, text: e.target.value }));
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') {
      e.currentTarget.blur();
    } else if ((e.key === ',' || e.key === 'Enter') && text.trim()) {
      e.preventDefault();
      setSearchCriteria((prev) => ({
        ...prev,
        tags: [...prev.tags, text.trim()],
        text: '',
      }));
    } else if (e.key === 'Backspace' && !text && tags.length > 0) {
      e.preventDefault();
      const lastTag = tags[tags.length - 1];
      setSearchCriteria((prev) => ({
        ...prev,
        tags: prev.tags.slice(0, -1),
        text: lastTag,
      }));
    }
  };

  const removeTag = (tagToRemove: string) => {
    setSearchCriteria((prev) => ({
      ...prev,
      tags: prev.tags.filter((tag) => tag !== tagToRemove),
    }));
  };

  const clearSearch = () => {
    setSearchCriteria({ tags: [], text: '', mode: 'OR' });
    if (activeKeywords.length > 0) keywordSelectHandler?.([]);
    setIsExpanded(false);
  };

  const toggleMode = () => {
    setSearchCriteria((prev) => ({
      ...prev,
      mode: prev.mode === 'AND' ? 'OR' : 'AND',
    }));
    // The switch also combines the keyword view's keywords, so their photos load again.
    if (activeKeywords.length > 1) keywordSelectHandler?.(activeKeywords);
  };

  const placeholderText =
    isIndexing && indexingProgress.total > 0
      ? t('library.header.search.indexingProgress', {
          current: indexingProgress.current,
          total: indexingProgress.total,
        })
      : isIndexing
        ? t('library.header.search.indexingImages')
        : tags.length > 0 || activeKeywords.length > 0
          ? t('library.header.search.addFilterOrSearch')
          : t('library.header.search.searchOrQuery');

  if (!isOpen) {
    return (
      <Button
        className="h-12 compact:h-9 w-12 bg-transparent text-text-primary shadow-none p-0 flex items-center justify-center"
        onClick={openSearch}
        data-tooltip={t('library.header.search.tooltipSearchFilter')}
      >
        <Search className="w-5 h-5" />
      </Button>
    );
  }

  return (
    // The header is the size container: the field takes up to 40% of it, within limits.
    <div
      className="relative flex items-center bg-surface rounded-md h-12 compact:h-9 overflow-hidden w-[clamp(16rem,40cqw,42.5rem)] compact:w-[clamp(14rem,35cqw,36rem)]"
      onClick={() => inputRef.current?.focus()}
      ref={containerRef}
    >
      <div
        className="h-12 compact:h-9 w-12 compact:w-9 flex items-center justify-center text-text-primary shrink-0"
        data-tooltip={t('library.header.search.tooltipSearchFilter')}
      >
        <Search className="w-4 h-4" />
      </div>
      <div className="flex-1 min-w-0 h-full overflow-x-auto [scrollbar-width:none] flex items-center">
        <div className="flex items-center gap-2 h-full flex-nowrap grow pr-2">
          {activeKeywords.map((tag) => (
            <motion.div
              key={`keyword:${tag}`}
              layout
              initial={{ opacity: 0, scale: 0.5 }}
              animate={{ opacity: 1, scale: 1 }}
              className="flex items-center gap-1 bg-accent/20 px-2 py-1 rounded-sm group cursor-pointer shrink-0"
              data-tooltip={t('library.header.search.removeKeyword')}
              onClick={(e) => {
                e.stopPropagation();
                keywordSelectHandler?.(activeKeywords.filter((shown) => shown !== tag));
              }}
            >
              <Tag size={12} className="text-accent" />
              <Text variant={TextVariants.small} color={TextColors.primary} weight={TextWeights.medium}>
                {displayTag(tag)}
              </Text>
              <span className="rounded-full group-hover:bg-black/20 p-0.5 transition-colors">
                <X size={12} />
              </span>
            </motion.div>
          ))}
          {tags.map((tag) => {
            const match = tag.match(ADVANCED_QUERY_REGEX);
            const isQuery = !!match;

            return (
              <motion.div
                key={tag}
                layout
                initial={{ opacity: 0, scale: 0.5 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.5 }}
                className="flex items-center gap-1 bg-bg-primary px-2 py-1 rounded-sm group cursor-pointer shrink-0"
                onClick={(e) => {
                  e.stopPropagation();
                  removeTag(tag);
                }}
              >
                <Text variant={TextVariants.small} color={TextColors.primary} weight={TextWeights.medium}>
                  {isQuery ? (
                    <span className="flex gap-0.5">
                      <span className="uppercase opacity-70">{match[1]}</span>
                      <span>{match[2] || ':'}</span>
                      <span>{match[3]}</span>
                    </span>
                  ) : (
                    tag
                  )}
                </Text>
                <span className="rounded-full group-hover:bg-black/20 p-0.5 transition-colors">
                  <X size={12} />
                </span>
              </motion.div>
            );
          })}
          <input
            className="grow w-full h-full bg-transparent text-text-primary placeholder-text-secondary border-none focus:outline-hidden min-w-[150px]"
            disabled={isIndexing}
            onBlur={() => !hasSearch && setIsExpanded(false)}
            onChange={handleInputChange}
            onKeyDown={handleKeyDown}
            placeholder={placeholderText}
            ref={inputRef}
            type="text"
            value={text}
          />
        </div>
      </div>
      <div className="shrink-0 flex items-center gap-1 pr-2 bg-surface z-10">
        {(tags.length > 0 || activeKeywords.length > 1) && (
          <button
            onMouseDown={(e) => e.preventDefault()}
            onClick={toggleMode}
            className="p-1.5 rounded-md hover:bg-bg-primary w-10 shrink-0 flex items-center justify-center outline-hidden"
            data-tooltip={mode === 'AND' ? t('library.header.search.matchAll') : t('library.header.search.matchAny')}
          >
            <Text variant={TextVariants.small} color={TextColors.primary} weight={TextWeights.semibold}>
              {mode}
            </Text>
          </button>
        )}
        <div
          className="p-1.5 rounded-md text-text-secondary hover:text-text-primary transition-colors cursor-help shrink-0 outline-hidden"
          data-tooltip={t('library.header.search.tooltipAdvancedQueries')}
        >
          <HelpCircle size={16} />
        </div>
        {hasSearch && !isIndexing && (
          <button
            onMouseDown={(e) => e.preventDefault()}
            onClick={clearSearch}
            className="p-1.5 rounded-md text-text-secondary hover:text-text-primary hover:bg-bg-primary shrink-0 outline-hidden"
            data-tooltip={t('library.header.search.tooltipClearSearch')}
          >
            <X className="h-5 w-5" />
          </button>
        )}
        {isIndexing && (
          <div className="flex items-center pr-1 pointer-events-none shrink-0">
            <Loader2 className="h-5 w-5 text-text-secondary animate-spin" />
          </div>
        )}
      </div>
    </div>
  );
}

const groupingOptionKeys = [
  { key: 'off' as GroupingMode, labelKey: 'library.header.viewOptions.groupOff' as const },
  { key: 'raw' as GroupingMode, labelKey: 'library.header.viewOptions.groupPreferRaw' as const },
  { key: 'jpeg' as GroupingMode, labelKey: 'library.header.viewOptions.groupPreferJpeg' as const },
];

interface ViewOptionsDropdownProps {
  libraryViewMode: LibraryViewMode;
  onSelectAspectRatio: (id: ThumbnailAspectRatio) => void;
  onLibraryRefresh?: () => void;
  setLibraryViewMode: (mode: LibraryViewMode) => void;
  thumbnailAspectRatio: ThumbnailAspectRatio;
  thumbnailAspectRatioOptions: Array<{ id: ThumbnailAspectRatio; label: string }>;
  sortOptions: Array<{ key: string; label: string; disabled?: boolean }>;
}

export function ViewOptionsDropdown({
  libraryViewMode,
  onSelectAspectRatio,
  onLibraryRefresh,
  setLibraryViewMode,
  thumbnailAspectRatio,
  thumbnailAspectRatioOptions,
  sortOptions,
}: ViewOptionsDropdownProps) {
  const { t } = useTranslation();
  const { sortCriteria, setSortCriteria } = useLibraryStore(
    useShallow((state) => ({
      sortCriteria: state.sortCriteria,
      setSortCriteria: state.setSortCriteria,
    })),
  );

  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const groupingMode: GroupingMode = appSettings?.grouping ?? 'off';
  const requireMatchingExif = appSettings?.requireMatchingExif ?? false;

  const metadataOptions = useMemo(
    () => [
      { id: ExifOverlay.Off, label: t('library.header.viewOptions.metadataOff') },
      { id: ExifOverlay.Hover, label: t('library.header.viewOptions.metadataHover') },
      { id: ExifOverlay.Always, label: t('library.header.viewOptions.metadataAlways') },
    ],
    [t],
  );

  return (
    <DropdownMenu
      buttonContent={<SlidersHorizontal className="w-8 h-8 compact:w-5 compact:h-5" />}
      buttonTitle={t('library.header.viewOptions.title')}
      contentClassName="library-view-options-menu w-[380px]"
    >
      <div className="library-view-options-content">
        <div className="library-view-options-section py-4 px-2 section-stack">
          <div>
            <div className="px-3 py-1 relative flex items-center">
              <Text as="div" variant={TextVariants.small} weight={TextWeights.semibold} className="uppercase">
                {t('library.header.viewOptions.sortBy')}
              </Text>
              <button
                onClick={() =>
                  setSortCriteria((prev: SortCriteria) => ({
                    ...prev,
                    order: prev.order === SortDirection.Ascending ? SortDirection.Descending : SortDirection.Ascending,
                  }))
                }
                data-tooltip={
                  sortCriteria.order === SortDirection.Ascending
                    ? t('library.header.viewOptions.sortDescending')
                    : t('library.header.viewOptions.sortAscending')
                }
                className="absolute top-1/2 right-3 -translate-y-1/2 p-1 bg-transparent border-none text-text-secondary hover:text-text-primary rounded-sm transition-colors"
              >
                {sortCriteria.order === SortDirection.Ascending ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
              </button>
            </div>
            <div className="px-3 mt-1">
              <Dropdown
                options={sortOptions.map((opt) => ({ value: opt.key, label: opt.label, disabled: opt.disabled }))}
                value={sortCriteria.key}
                onChange={(val) => setSortCriteria((prev: SortCriteria) => ({ ...prev, key: val }))}
                triggerClassName="bg-bg-primary w-full"
              />
            </div>
          </div>

          <div>
            <Text as="div" variant={TextVariants.small} weight={TextWeights.semibold} className="px-3 py-1 uppercase">
              {t('library.header.viewOptions.thumbnailFit')}
            </Text>
            <div className="px-3 mt-1">
              <SegmentedSwitch
                options={thumbnailAspectRatioOptions}
                value={thumbnailAspectRatio}
                onChange={onSelectAspectRatio}
              />
            </div>
          </div>

          <div>
            <Text as="div" variant={TextVariants.small} weight={TextWeights.semibold} className="px-3 py-1 uppercase">
              {t('library.header.viewOptions.displayMode')}
            </Text>
            <div className="px-3 mt-1">
              <SegmentedSwitch
                options={[
                  { id: LibraryViewMode.Flat, label: t('library.header.viewOptions.currentFolder') },
                  { id: LibraryViewMode.Recursive, label: t('library.header.viewOptions.recursive') },
                ]}
                value={libraryViewMode}
                onChange={setLibraryViewMode}
              />
              <AnimatePresence initial={false}>
                {libraryViewMode === LibraryViewMode.Recursive && (
                  <motion.div
                    initial={{ opacity: 0, height: 0 }}
                    animate={{ opacity: 1, height: 'auto' }}
                    exit={{ opacity: 0, height: 0 }}
                    transition={{ duration: 0.2, ease: 'easeInOut' }}
                    className="overflow-hidden"
                  >
                    <div className="pt-2 px-1">
                      <Switch
                        checked={appSettings?.groupRecursiveByFolder ?? true}
                        id="group-recursive-by-folder-toggle"
                        label={t('library.header.viewOptions.groupByFolder')}
                        onChange={(checked) => {
                          if (appSettings) handleSettingsChange({ ...appSettings, groupRecursiveByFolder: checked });
                        }}
                      />
                    </div>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          </div>

          <div>
            <Text as="div" variant={TextVariants.small} weight={TextWeights.semibold} className="px-3 py-1 uppercase">
              {t('library.header.viewOptions.showMetadata')}
            </Text>
            <div className="px-3 mt-1">
              <SegmentedSwitch
                options={metadataOptions}
                value={appSettings?.exifOverlay || ExifOverlay.Off}
                onChange={(val) => handleSettingsChange({ ...appSettings!, exifOverlay: val as ExifOverlay })}
              />
            </div>
          </div>

          <div>
            <Text as="div" variant={TextVariants.small} weight={TextWeights.semibold} className="px-3 py-1 uppercase">
              {t('library.header.viewOptions.groupRawJpeg')}
            </Text>
            <div className="px-3 mt-1">
              <SegmentedSwitch
                options={groupingOptionKeys.map((o) => ({ id: o.key, label: t(o.labelKey) }))}
                value={groupingMode}
                onChange={async (val) => {
                  if (appSettings) {
                    await handleSettingsChange({ ...appSettings, grouping: val as GroupingMode });
                  }
                }}
              />
              <AnimatePresence initial={false}>
                {groupingMode !== 'off' && (
                  <motion.div
                    initial={{ opacity: 0, height: 0 }}
                    animate={{ opacity: 1, height: 'auto' }}
                    exit={{ opacity: 0, height: 0 }}
                    transition={{ duration: 0.2, ease: 'easeInOut' }}
                    className="overflow-hidden"
                  >
                    <div className="pt-2 space-y-2 px-1">
                      <Switch
                        checked={!requireMatchingExif}
                        id="group-ignore-metadata-toggle"
                        label={t('library.header.viewOptions.groupIgnoreMetadata')}
                        onChange={async (checked) => {
                          if (appSettings) {
                            await handleSettingsChange({ ...appSettings, requireMatchingExif: !checked });
                            onLibraryRefresh?.();
                          }
                        }}
                      />
                      <Switch
                        checked={appSettings?.groupEditedFiles ?? true}
                        id="group-edited-files-toggle"
                        label={t('library.header.viewOptions.groupEditedFiles')}
                        onChange={async (checked) => {
                          if (appSettings) {
                            await handleSettingsChange({ ...appSettings, groupEditedFiles: checked });
                            onLibraryRefresh?.();
                          }
                        }}
                      />
                    </div>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          </div>
        </div>
      </div>
    </DropdownMenu>
  );
}
