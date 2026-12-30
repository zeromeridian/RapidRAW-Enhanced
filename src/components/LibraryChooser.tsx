import { FolderOpen, RotateCcw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useLibrariesStore } from '../store/useLibrariesStore';
import { useUIStore } from '../store/useUIStore';
import { TextColors, TextVariants } from '../types/typography';
import { openLibrary, switchLibrary } from '../utils/libraries';
import { relaunchApp } from '../utils/relaunch';
import { confirmWithAppModal, restoreSettings } from '../utils/settingsBackup';
import Button from './ui/Button';
import Text from './ui/Text';

const SECONDARY_BUTTON = 'bg-surface text-text-primary border border-border-color';

/**
 * Shown over the app when its library could not be opened at launch, an unplugged drive say (Plan item 171). The app
 * never opens an empty library in its place: the user tries again or opens another one.
 */
export default function LibraryChooser() {
  const { t } = useTranslation();
  const problem = useUIStore((state) => state.libraryProblem);
  const libraries = useLibrariesStore((state) => state.libraries);
  if (!problem) return null;

  const available = libraries.filter((library) => library.isAvailable);

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-bg-primary p-8" role="dialog">
      <div className="w-full max-w-lg max-h-full overflow-y-auto rounded-lg bg-surface p-6 shadow-xl">
        <Text variant={TextVariants.title} className="mb-4">
          {t('libraries.chooser.title')}
        </Text>
        <Text>{t('libraries.chooser.message')}</Text>
        <Text variant={TextVariants.small} color={TextColors.error} className="mt-3 break-words">
          {problem}
        </Text>
        <div className="mt-5 flex flex-wrap gap-3">
          <Button onClick={() => void relaunchApp(async () => {}, t('libraries.openFailed'))} type="button">
            <RotateCcw size={16} />
            {t('libraries.chooser.tryAgain')}
          </Button>
          <Button className={SECONDARY_BUTTON} onClick={() => void openLibrary()} type="button">
            <FolderOpen size={16} />
            {t('libraries.chooser.openAnother')}
          </Button>
          <Button
            className={SECONDARY_BUTTON}
            onClick={() => void restoreSettings(t, confirmWithAppModal)}
            type="button"
          >
            {t('libraries.chooser.restore')}
          </Button>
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
                    className="w-full rounded-md border border-border-color px-3 py-2 text-left transition-colors hover:bg-card-active"
                    onClick={() => void switchLibrary(library.id)}
                    type="button"
                  >
                    <Text variant={TextVariants.label} color={TextColors.primary} as="span" className="block truncate">
                      {library.name}
                    </Text>
                    <Text variant={TextVariants.small} as="span" className="block break-all">
                      {library.folder}
                    </Text>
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
