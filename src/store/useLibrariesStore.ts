import { create } from 'zustand';

/** A library in the list (`library::known::KnownLibrary`), the most recently opened first. */
export interface KnownLibrary {
  id: string;
  name: string;
  folder: string;
  isOpen: boolean;
  /** Lives in the app's data folder, and so stays in the list. */
  isFirst: boolean;
  /** Its folder can be reached and holds it. */
  isAvailable: boolean;
  /** The names of the libraries that hold some of the same folders. */
  sharesFoldersWith: string[];
}

/** The known libraries (Plan item 171); `refreshLibraries` reads them. */
export const useLibrariesStore = create<{ libraries: KnownLibrary[] }>(() => ({ libraries: [] }));
