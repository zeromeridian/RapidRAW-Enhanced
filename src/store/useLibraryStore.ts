import { create } from 'zustand';
import {
  FilterCriteria,
  ImageFile,
  SortCriteria,
  SortDirection,
  AlbumItem,
  SmartAlbum,
} from '../components/ui/AppProperties';
import type { AlbumPublishStatus } from '../components/ui/ExportImportProperties';
import { Adjustments, INITIAL_ADJUSTMENTS } from '../utils/adjustments';
import type { LibraryIndex } from '../utils/smartAlbums';
import type { DuplicateGroup } from '../utils/duplicates';
import { ColumnWidths } from '../components/panel/MainLibrary';

export interface NavHistoryItem {
  /** A smart album's `path` is its id. */
  type: 'folder' | 'folders' | 'album' | 'smartAlbum' | 'keyword' | 'previousImport' | 'duplicates';
  path: string;
  albumName?: string;
  images?: string[];
  /** A keyword view's tags; its `path` joins them, so the same view is not added twice. */
  keywords?: string[];
  /** The folders of a view of several; its `path` joins them. */
  folders?: string[];
  /** Where the grid was scrolled when this view was left, restored by Back and Forward. */
  scrollTop?: number;
}

export interface SearchCriteria {
  tags: string[];
  text: string;
  mode: 'AND' | 'OR';
}

export interface LibraryState {
  // Paths & Trees
  rootPaths: string[];
  currentFolderPath: string | null;
  pendingFolderPath: string | null;
  expandedFolders: Set<string>;
  folderTrees: any[];
  pinnedFolderTrees: any[];

  // Albums
  albumTree: AlbumItem[];
  activeAlbumId: string | null;
  expandedAlbumGroups: Set<string>;
  smartAlbums: SmartAlbum[];
  activeSmartAlbumId: string | null;
  /** Every indexed photo, read while there are smart albums (`useLibraryIndex`); null until read. */
  libraryIndex: LibraryIndex | null;
  /** The last album whose Publish state was read (`useAlbumPublishStatus`); read it through `getOpenAlbumPublishStatus`. */
  albumPublishStatus: AlbumPublishStatus | null;
  /** The photos of the last import, in import order (Plan item 138); null before the first import. */
  previousImportPaths: string[] | null;
  /** The last duplicate search's groups (Plan item 151); null before the first search. */
  duplicateGroups: DuplicateGroup[] | null;

  // Keyword view: the stored tags whose images are listed (all or any, by the search's AND/OR); empty outside it
  activeKeywords: string[];

  // Several folders shown together; empty outside that view
  activeFolderPaths: string[];

  // Images & Selection
  imageList: Array<ImageFile>;
  imageRatings: Record<string, number>;
  multiSelectedPaths: Array<string>;
  selectedFolderPaths: Array<string>;
  selectionAnchorPath: string | null;
  libraryActivePath: string | null;
  libraryActiveAdjustments: Adjustments;

  // Sorting & Filtering
  sortCriteria: SortCriteria;
  filterCriteria: FilterCriteria;
  /** The Library filter preset the filter came from (`LibraryFilterPresetBar`), or null. */
  filterPresetId: string | null;
  searchCriteria: SearchCriteria;

  // UI State specific to the Library View
  isTreeLoading: boolean;
  isViewLoading: boolean;
  libraryScrollTop: number;
  listColumnWidths: ColumnWidths;
  libraryGridRows: Array<Array<{ path: string; center: number }>>;

  // Navigation History
  navHistory: NavHistoryItem[];
  navIndex: number;

  // Actions
  setLibrary: (updater: Partial<LibraryState> | ((state: LibraryState) => Partial<LibraryState>)) => void;
  clearSelection: () => void;
  setFilterCriteria: (criteria: Partial<FilterCriteria> | ((prev: FilterCriteria) => FilterCriteria)) => void;
  setSearchCriteria: (criteria: Partial<SearchCriteria> | ((prev: SearchCriteria) => SearchCriteria)) => void;
  setSortCriteria: (criteria: Partial<SortCriteria> | ((prev: SortCriteria) => SortCriteria)) => void;
  pushNavHistory: (item: NavHistoryItem) => void;
  /** Steps to another history entry (Back, Forward), remembering the scroll of the one left. */
  moveNavHistory: (index: number) => void;
}

/** The history with the grid's scroll kept in the entry being left. */
const withCurrentScroll = (state: LibraryState) =>
  state.navHistory.map((item, i) => (i === state.navIndex ? { ...item, scrollTop: state.libraryScrollTop } : item));

export const useLibraryStore = create<LibraryState>((set) => ({
  rootPaths: [],
  currentFolderPath: null,
  pendingFolderPath: null,
  expandedFolders: new Set<string>(),
  folderTrees: [],
  pinnedFolderTrees: [],

  albumTree: [],
  activeAlbumId: null,
  expandedAlbumGroups: new Set<string>(),
  smartAlbums: [],
  activeSmartAlbumId: null,
  libraryIndex: null,
  albumPublishStatus: null,
  previousImportPaths: null,
  duplicateGroups: null,

  activeKeywords: [],
  activeFolderPaths: [],

  imageList: [],
  imageRatings: {},
  multiSelectedPaths: [],
  selectedFolderPaths: [],
  selectionAnchorPath: null,
  libraryActivePath: null,
  libraryActiveAdjustments: INITIAL_ADJUSTMENTS,

  sortCriteria: { key: 'name', order: SortDirection.Ascending },
  filterCriteria: { colors: [], flags: [], rating: 0, ratingComparison: 'atLeast', fileTypes: [] },
  filterPresetId: null,
  searchCriteria: { tags: [], text: '', mode: 'OR' },

  isTreeLoading: false,
  isViewLoading: false,
  libraryScrollTop: 0,
  libraryGridRows: [],
  navHistory: [],
  navIndex: -1,
  listColumnWidths: {
    thumbnail: 4,
    name: 20,
    date: 15,
    rating: 8,
    color: 8,
    shutter: 10,
    aperture: 10,
    iso: 10,
    focal: 15,
  },

  setLibrary: (updater) => set((state) => (typeof updater === 'function' ? updater(state) : updater)),

  clearSelection: () => set({ multiSelectedPaths: [], selectedFolderPaths: [], libraryActivePath: null }),

  setFilterCriteria: (criteria) =>
    set((state) => ({
      filterCriteria:
        typeof criteria === 'function' ? criteria(state.filterCriteria) : { ...state.filterCriteria, ...criteria },
    })),

  setSearchCriteria: (criteria) =>
    set((state) => ({
      searchCriteria:
        typeof criteria === 'function' ? criteria(state.searchCriteria) : { ...state.searchCriteria, ...criteria },
    })),

  setSortCriteria: (criteria) =>
    set((state) => ({
      sortCriteria:
        typeof criteria === 'function' ? criteria(state.sortCriteria) : { ...state.sortCriteria, ...criteria },
    })),

  pushNavHistory: (item) =>
    set((state) => {
      const current = state.navHistory[state.navIndex];
      if (current && current.path === item.path && current.type === item.type) return state;

      const newHistory = withCurrentScroll(state).slice(0, state.navIndex + 1);
      newHistory.push(item);
      return { navHistory: newHistory, navIndex: newHistory.length - 1 };
    }),

  moveNavHistory: (index) => set((state) => ({ navHistory: withCurrentScroll(state), navIndex: index })),
}));
