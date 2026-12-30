import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { homeDir, join, pictureDir } from '@tauri-apps/api/path';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { FolderOpen } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useUIStore } from '../../store/useUIStore';
import { TextColors, TextVariants } from '../../types/typography';
import { Invokes } from '../ui/AppProperties';
import Button from '../ui/Button';
import Text from '../ui/Text';
import CreateFolderModal from './CreateFolderModal';

/** The folder new libraries are made in unless the user chooses another. */
const LIBRARIES_FOLDER = 'ThisIsRAW';

const defaultLocation = async () => join(await pictureDir().catch(homeDir), LIBRARIES_FOLDER);

/**
 * Asks for a new library's name and place (`newLibraryRequest`): New Library… and a restored backup of a library that
 * is not open (Plan item 171). The library gets a folder of its name there.
 */
export default function NewLibraryModal() {
  const { t } = useTranslation();
  const request = useUIStore((state) => state.newLibraryRequest);
  const setUI = useUIStore((state) => state.setUI);
  // Its texts stay while the dialog fades out.
  const shownRef = useRef(request);
  if (request) shownRef.current = request;
  const shown = shownRef.current;
  const [location, setLocation] = useState('');
  const [isOnNetwork, setIsOnNetwork] = useState(false);

  useEffect(() => {
    defaultLocation()
      .then(setLocation)
      .catch((error) => console.error('Failed to find the pictures folder:', error));
  }, []);

  useEffect(() => {
    if (!location) return;
    let isCurrent = true;
    invoke<boolean>(Invokes.IsNetworkFolder, { folder: location })
      .then((isNetwork) => isCurrent && setIsOnNetwork(isNetwork))
      .catch((error) => console.error('Failed to check the drive:', error));
    return () => {
      isCurrent = false;
    };
  }, [location]);

  const chooseLocation = async () => {
    const selected = await openDialog({ directory: true, multiple: false, title: t('libraries.new.location') });
    if (typeof selected === 'string') setLocation(selected);
  };

  return (
    <CreateFolderModal
      buttonText={shown?.confirmText}
      initialName={shown?.name}
      isOpen={request !== null}
      onClose={() => setUI({ newLibraryRequest: null })}
      onSave={(name) => request?.onConfirm(name, location)}
      placeholder={t('libraries.new.name')}
      title={shown?.title}
    >
      <Text className="mt-4">{shown?.description}</Text>
      <Text variant={TextVariants.label} color={TextColors.primary} as="div" className="mt-4 mb-1">
        {t('libraries.new.location')}
      </Text>
      <div className="flex items-center gap-3">
        <Text variant={TextVariants.small} className="flex-1 min-w-0 break-all">
          {location}
        </Text>
        <Button
          className="shrink-0 bg-surface text-text-primary border border-border-color"
          onClick={() => void chooseLocation()}
          type="button"
        >
          <FolderOpen size={16} />
          {t('libraries.new.choose')}
        </Button>
      </div>
      {isOnNetwork && (
        <Text variant={TextVariants.small} color={TextColors.error} className="mt-2">
          {t('libraries.new.networkDrive')}
        </Text>
      )}
    </CreateFolderModal>
  );
}
