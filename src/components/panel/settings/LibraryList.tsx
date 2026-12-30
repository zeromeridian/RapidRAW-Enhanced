import { useEffect, useState } from 'react';
import { FolderOpen, type LucideIcon, Pencil, Plus, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { type KnownLibrary, useLibrariesStore } from '../../../store/useLibrariesStore';
import { TextColors, TextVariants } from '../../../types/typography';
import {
  newLibrary,
  openLibrary,
  refreshLibraries,
  removeLibrary,
  renameLibrary,
  showLibraryFolder,
  switchLibrary,
} from '../../../utils/libraries';
import RenameFolderModal from '../../modals/RenameFolderModal';
import Button from '../../ui/Button';
import Text from '../../ui/Text';

const SECONDARY_BUTTON = 'bg-surface text-text-primary border border-border-color';

interface IconButtonProps {
  icon: LucideIcon;
  label: string;
  onClick(): void;
}

const IconButton = ({ icon: Icon, label, onClick }: IconButtonProps) => (
  <button
    aria-label={label}
    className="p-2 rounded-md text-text-secondary transition-colors hover:bg-surface hover:text-text-primary"
    data-tooltip={label}
    onClick={onClick}
    type="button"
  >
    <Icon size={16} />
  </button>
);

/** Settings → Library: the known libraries, with Open, Rename, Show and Remove from List (Plan item 171). */
export default function LibraryList() {
  const { t } = useTranslation();
  const libraries = useLibrariesStore((state) => state.libraries);
  const [renamed, setRenamed] = useState<KnownLibrary | null>(null);

  // Drives come and go, and folders are added.
  useEffect(() => {
    refreshLibraries().catch((error) => console.error('Failed to read the list of libraries:', error));
  }, []);

  return (
    <div className="space-y-3">
      <ul className="space-y-2">
        {libraries.map((library) => (
          <li
            className="flex items-center gap-2 rounded-md border border-border-color bg-bg-primary px-3 py-2"
            key={library.id}
          >
            <div className="flex-1 min-w-0">
              <Text variant={TextVariants.label} color={TextColors.primary} as="div" className="truncate">
                {library.name}
              </Text>
              <Text variant={TextVariants.small} className="break-all">
                {library.folder}
              </Text>
              {!library.isAvailable && (
                <Text variant={TextVariants.small} color={TextColors.error}>
                  {t('libraries.unavailable')}
                </Text>
              )}
              {library.sharesFoldersWith.length > 0 && (
                <Text variant={TextVariants.small}>
                  {t('libraries.sharesFolders', { libraries: library.sharesFoldersWith.join(', ') })}
                </Text>
              )}
            </div>
            {library.isOpen ? (
              <Text variant={TextVariants.small} color={TextColors.accent} className="px-2">
                {t('libraries.open')}
              </Text>
            ) : (
              <Button
                className={SECONDARY_BUTTON}
                disabled={!library.isAvailable}
                onClick={() => void switchLibrary(library.id)}
                type="button"
              >
                {t('libraries.openButton')}
              </Button>
            )}
            {library.isAvailable && (
              <>
                <IconButton icon={Pencil} label={t('libraries.rename')} onClick={() => setRenamed(library)} />
                <IconButton
                  icon={FolderOpen}
                  label={t('contextMenus.thumbnail.showExplorer')}
                  onClick={() => void showLibraryFolder(library.folder)}
                />
              </>
            )}
            {!library.isOpen && !library.isFirst && (
              <IconButton icon={X} label={t('libraries.remove')} onClick={() => void removeLibrary(library.id)} />
            )}
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap gap-2">
        <Button onClick={newLibrary} type="button">
          <Plus size={16} />
          {t('menuBar.items.newLibrary')}
        </Button>
        <Button className={SECONDARY_BUTTON} onClick={() => void openLibrary()} type="button">
          <FolderOpen size={16} />
          {t('menuBar.items.openLibrary')}
        </Button>
      </div>
      <RenameFolderModal
        currentName={renamed?.name ?? ''}
        isOpen={renamed !== null}
        onClose={() => setRenamed(null)}
        onSave={(name) => renamed && void renameLibrary(renamed.id, name)}
        placeholder={t('libraries.new.name')}
        title={t('libraries.renameTitle')}
      />
    </div>
  );
}
