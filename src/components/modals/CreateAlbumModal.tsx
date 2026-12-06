import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import Switch from '../ui/Switch';
import CreateFolderModal from './CreateFolderModal';
import { getActionPaths } from '../../hooks/useLibraryActions';
import { addPhotosToAlbum, setTargetAlbumId } from '../../utils/albums';

interface CreateAlbumModalProps {
  isOpen: boolean;
  onClose(): void;
  /** Saves the album; resolves to its id, or `null` when it could not be saved. */
  onCreate(name: string): Promise<string | null>;
}

/** New Album, with Lightroom Classic's options to fill it with the selected photos and make it the target. */
export default function CreateAlbumModal({ isOpen, onClose, onCreate }: CreateAlbumModalProps) {
  const { t } = useTranslation();
  // The selection when the dialog opened: it is what the switch names.
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [includeSelected, setIncludeSelected] = useState(true);
  const [setAsTarget, setSetAsTarget] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setSelectedPaths(getActionPaths());
    setIncludeSelected(true);
    setSetAsTarget(false);
  }, [isOpen]);

  const handleSave = async (name: string) => {
    const albumId = await onCreate(name);
    if (!albumId) return;
    if (setAsTarget) setTargetAlbumId(albumId);
    if (includeSelected && selectedPaths.length > 0) {
      await addPhotosToAlbum(albumId, selectedPaths).catch((err) =>
        toast.error(t('contextMenus.toasts.failedAddToAlbum', { err })),
      );
    }
  };

  return (
    <CreateFolderModal
      isOpen={isOpen}
      onClose={onClose}
      onSave={(name) => void handleSave(name)}
      title={t('contextMenus.albums.newAlbum')}
      placeholder={t('modals.createAlbum.placeholder')}
      buttonText={t('modals.createFolder.create')}
    >
      <div className="flex flex-col gap-3 mt-4">
        {selectedPaths.length > 0 && (
          <Switch
            checked={includeSelected}
            label={t('modals.createAlbum.includeSelected', { count: selectedPaths.length })}
            onChange={setIncludeSelected}
          />
        )}
        <Switch checked={setAsTarget} label={t('modals.createAlbum.setAsTarget')} onChange={setSetAsTarget} />
      </div>
    </CreateFolderModal>
  );
}
