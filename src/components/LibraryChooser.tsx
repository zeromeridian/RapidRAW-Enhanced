import { FolderOpen, Plus, RotateCcw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { type KnownLibrary, useLibrariesStore } from '../store/useLibrariesStore';
import { useUIStore } from '../store/useUIStore';
import { TextColors, TextVariants } from '../types/typography';
import { newLibrary, openLibrary, switchLibrary } from '../utils/libraries';
import { relaunchApp } from '../utils/relaunch';
import { confirmWithAppModal, restoreSettings } from '../utils/settingsBackup';
import Button from './ui/Button';
import Text from './ui/Text';

const SECONDARY_BUTTON = 'bg-surface text-text-primary border border-border-color';

/** The open library needs no restart: the app behind the chooser already shows it. */
const chooseLibrary = (library: KnownLibrary) => {
  if (library.isOpen) useUIStore.getState().setUI({ isChoosingLibrary: false });
  else void switchLibrary(library.id);
};

/**
 * Covers the app at launch (Plan item 171) when its library could not be opened, an unplugged drive say, or when the
 * user wants to be asked which library to open. The app never opens an empty library in place of a missing one: the
 * user tries again or opens another one.
 */
export default function LibraryChooser() {
  const { t } = useTranslation();
  const problem = useUIStore((state) => state.libraryProblem);
  const isChoosing = useUIStore((state) => state.isChoosingLibrary);
  const libraries = useLibrariesStore((state) => state.libraries);
  if (!problem && !isChoosing) return null;

  const available = libraries.filter((library) => library.isAvailable);

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-bg-primary p-8" role="dialog">
      <div className="w-full max-w-lg max-h-full overflow-y-auto rounded-lg bg-surface p-6 shadow-xl">
        <Text variant={TextVariants.title} className="mb-4">
          {problem ? t('libraries.chooser.title') : t('libraries.chooser.chooseTitle')}
        </Text>
        <Text>{problem ? t('libraries.chooser.message') : t('libraries.chooser.chooseMessage')}</Text>
        {problem && (
          <Text variant={TextVariants.small} color={TextColors.error} className="mt-3 break-words">
            {problem}
          </Text>
        )}
        <div className="mt-5 flex flex-wrap gap-3">
          {problem ? (
            <Button onClick={() => void relaunchApp(async () => {}, t('libraries.openFailed'))} type="button">
              <RotateCcw size={16} />
              {t('libraries.chooser.tryAgain')}
            </Button>
          ) : (
            <Button className={SECONDARY_BUTTON} onClick={newLibrary} type="button">
              <Plus size={16} />
              {t('menuBar.items.newLibrary')}
            </Button>
          )}
          <Button className={SECONDARY_BUTTON} onClick={() => void openLibrary()} type="button">
            <FolderOpen size={16} />
            {t('libraries.chooser.openAnother')}
          </Button>
          {problem && (
            <Button
              className={SECONDARY_BUTTON}
              onClick={() => void restoreSettings(t, confirmWithAppModal)}
              type="button"
            >
              {t('libraries.chooser.restore')}
            </Button>
          )}
        </div>
        {available.length > 0 && (
          <>
            <Text variant={TextVariants.label} color={TextColors.primary} as="div" className="mt-6 mb-2">
              {t('libraries.chooser.known')}
            </Text>
            <ul className="space-y-2">
              {available.map((library) => (
                <li key={library.id}>
                  <button
                    // Return opens the library used last.
                    autoFocus={isChoosing && library.isOpen}
                    className="w-full rounded-md border border-border-color px-3 py-2 text-left transition-colors hover:bg-card-active"
                    onClick={() => chooseLibrary(library)}
                    type="button"
                  >
                    <Text variant={TextVariants.label} color={TextColors.primary} as="span" className="block truncate">
                      {library.name}
                    </Text>
                    <Text variant={TextVariants.small} as="span" className="block break-all">
                      {library.folder}
                    </Text>
                    {library.isOpen && (
                      <Text variant={TextVariants.small} color={TextColors.accent} as="span" className="block">
                        {t('libraries.chooser.lastUsed')}
                      </Text>
                    )}
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </div>
  );
}
