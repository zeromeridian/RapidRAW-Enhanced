import { invoke } from '@tauri-apps/api/core';
import { join } from '@tauri-apps/api/path';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import i18n from 'i18next';
import { toast } from 'react-toastify';
import { Invokes } from '../components/ui/AppProperties';
import { type KnownLibrary, useLibrariesStore } from '../store/useLibrariesStore';
import { useUIStore } from '../store/useUIStore';
import { relaunchApp } from './relaunch';

/**
 * Several libraries, one open at a time (Plan item 171). Opening another one starts the app again, so nothing of the
 * old library stays in memory.
 */

/** `library::known::Libraries` */
interface Libraries {
  libraries: KnownLibrary[];
  /** Why the current library could not be opened at launch. */
  error: string | null;
  /** This launch should ask which library to open. */
  chooseAtLaunch: boolean;
}

/** Reads the list again. */
export const refreshLibraries = async (): Promise<Omit<Libraries, 'libraries'>> => {
  const { libraries, ...launch } = await invoke<Libraries>(Invokes.GetLibraries);
  useLibrariesStore.setState({ libraries });
  return launch;
};

/** Opens the library whose id `getId` returns, once the app is ready to start again. */
const relaunchInto = (getId: () => Promise<string>) =>
  relaunchApp(async () => {
    try {
      await invoke(Invokes.SwitchLibrary, { id: await getId() });
    } catch (error) {
      // The library may have been added to the list, or its drive unplugged, before this failed.
      await refreshLibraries();
      throw error;
    }
  }, i18n.t('libraries.openFailed'));

/** Opens a known library. */
export const switchLibrary = (id: string) => relaunchInto(async () => id);

/** Open Library…: asks for a library's folder and opens it. */
export async function openLibrary() {
  const folder = await openDialog({ directory: true, multiple: false, title: i18n.t('libraries.openTitle') });
  if (typeof folder !== 'string') return;
  if (useLibrariesStore.getState().libraries.some((library) => library.isOpen && library.folder === folder)) {
    toast.info(i18n.t('libraries.alreadyOpen'));
    return;
  }
  await relaunchInto(() => invoke<string>(Invokes.AddLibrary, { folder }));
}

/** New Library…: asks for a name and a place, and opens the new, empty library. */
export const newLibrary = () =>
  useUIStore.getState().setUI({
    newLibraryRequest: {
      title: i18n.t('libraries.new.title'),
      description: i18n.t('libraries.new.description'),
      confirmText: i18n.t('libraries.new.create'),
      onConfirm: (name, location) => void relaunchInto(() => invoke<string>(Invokes.CreateLibrary, { name, location })),
    },
  });

/** Runs a change of the list, then shows the list as it is. */
const changeList = async (command: Invokes, args: Record<string, unknown>) => {
  try {
    await invoke(command, args);
    await refreshLibraries();
  } catch (error) {
    toast.error(String(error));
  }
};

export const renameLibrary = (id: string, name: string) => changeList(Invokes.RenameLibrary, { id, name });

/** Remove from List: the library's files stay where they are. */
export const removeLibrary = (id: string) => changeList(Invokes.RemoveLibrary, { id });

/** Shows a library's folder in the system's file manager, opened at its `library.json`. */
export const showLibraryFolder = async (folder: string) => {
  try {
    await invoke(Invokes.ShowInFinder, { path: await join(folder, 'library.json') });
  } catch (err) {
    toast.error(i18n.t('contextMenus.toasts.couldNotShowExplorer', { err }));
  }
};

/** Tells the user when a folder just added is in another library too: its photos' edits are the same in both. */
export const warnAboutSharedFolder = async (folder: string) => {
  try {
    const names = await invoke<string[]>(Invokes.GetLibrariesSharingFolder, { folder });
    if (names.length > 0) {
      toast.warning(i18n.t('libraries.sharedFolder', { libraries: names.join(', ') }), { autoClose: 12000 });
    }
  } catch (error) {
    console.error('Failed to look for the folder in other libraries:', error);
  }
};
