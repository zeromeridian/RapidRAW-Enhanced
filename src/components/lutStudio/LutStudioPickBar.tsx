import { useTranslation } from 'react-i18next';
import Text from '../ui/Text';
import { getActionPaths } from '../../hooks/useLibraryActions';
import { useLibraryStore } from '../../store/useLibraryStore';
import { enterLutStudio, shownMatchGroup, useLutStudioStore } from '../../store/useLutStudioStore';

/**
 * LUT Studio's Add Photos… (decision 5) and Add from Library…: the Library, with all its folders, albums and
 * filters, chooses the photos; this bar above it adds the selected ones to the preview photos or the shown
 * reference group, or goes back without them.
 */
export default function LutStudioPickBar() {
  const { t } = useTranslation();
  const message = useLutStudioStore((state) =>
    state.photoPick === 'references'
      ? t('lutStudio.pick.referencesMessage', { group: shownMatchGroup(state) })
      : t('lutStudio.pick.message', { name: state.project?.name ?? '' }),
  );
  const count = useLibraryStore((state) => state.multiSelectedPaths.length || (state.libraryActivePath ? 1 : 0));

  return (
    <div className="flex items-center justify-between gap-3 mb-2 px-3 py-2 bg-surface rounded-lg">
      <Text>{message}</Text>
      <div className="flex items-center gap-2 shrink-0">
        <button
          type="button"
          className="px-3 py-1.5 rounded-md text-text-secondary hover:bg-bg-primary transition-colors"
          onClick={() => void enterLutStudio([])}
        >
          {t('modals.configurePreset.cancel')}
        </button>
        <button
          type="button"
          disabled={count === 0}
          className="px-3 py-1.5 rounded-md bg-accent text-button-text font-semibold hover:bg-accent-hover disabled:bg-gray-500 disabled:text-white disabled:cursor-not-allowed transition-colors"
          onClick={() => void enterLutStudio(getActionPaths())}
        >
          {t('lutStudio.pick.add', { count })}
        </button>
      </div>
    </div>
  );
}
