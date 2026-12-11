import { useTranslation } from 'react-i18next';
import SegmentedSwitch from '../../ui/SegmentedSwitch';
import { useLibraryStore } from '../../../store/useLibraryStore';
import { useUIStore } from '../../../store/useUIStore';
import { getAlbumToExport } from '../../../utils/albums';

type ExportScope = 'album' | 'selection';

/**
 * The Library Export panel's Album | Selection (N) switch inside an album (Plan item 123, owner 2026-12-10): the
 * panel opens on the album (its Publish, or an album export); Selection exports only the selected photos instead.
 * Shown only while the open album has photos to export.
 */
export default function ExportScopeSwitch({ disabled }: { disabled: boolean }) {
  const { t } = useTranslation();
  const albumToExport = useLibraryStore((state) => getAlbumToExport(state));
  const selectionCount = useLibraryStore((state) => state.multiSelectedPaths.length);
  const exportAlbumId = useUIStore((state) => state.exportAlbumId);
  const setUI = useUIStore((state) => state.setUI);

  if (!albumToExport) return null;

  return (
    <div className={disabled ? 'opacity-50 pointer-events-none' : undefined}>
      <SegmentedSwitch<ExportScope>
        onChange={(scope) => setUI({ exportAlbumId: scope === 'album' ? albumToExport : null })}
        options={[
          { value: 'album', label: t('export.scope.album') },
          {
            value: 'selection',
            label: t('export.scope.selection', { count: selectionCount }),
            disabled: selectionCount === 0,
          },
        ]}
        value={exportAlbumId === albumToExport ? 'album' : 'selection'}
      />
    </div>
  );
}
