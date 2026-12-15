import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import Button from '../ui/Button';
import Text from '../ui/Text';
import GroupPicker, {
  GroupChoice,
  NO_GROUP,
  groupChoiceOf,
  isGroupChoiceValid,
  namedGroupOf,
  namedGroupsOf,
} from '../ui/LooksBrowser/GroupPicker';
import { Readout } from './ToneRange';
import { NOTE_CLASS, SECONDARY_BUTTON } from './styles';
import { type LutEntry, markLutFilesRewritten, refreshLutList, useLutStore } from '../../hooks/useLuts';
import { type ExportTarget, TEST_CHART, useLutStudioStore } from '../../store/useLutStudioStore';
import { type BandingView, bandingCheck, exportLut } from '../../utils/lutStudio/api';
import { fileStem } from '../../utils/lutStudio/model';
import { banding as bandingWords } from '../../utils/lutStudio/words';
import { TextColors, TextVariants } from '../../types/typography';

const withoutExtension = (path: string) => path.replace(/\.[^.\\/]+$/, '');

/**
 * The LUT whose cube Export LUT saved `projectPath` beside (`<stem>.cube` next to `<stem>.lutproj`), as Edit in
 * LUT Studio opens it; null for a project kept anywhere else.
 */
function lutBeside(projectPath: string | null, entries: ReadonlyArray<LutEntry>): ExportTarget | null {
  if (!projectPath) return null;
  const stem = withoutExtension(projectPath);
  const entry = entries.find((e) => /\.cube$/i.test(e.path) && withoutExtension(e.path) === stem);
  return entry ? { name: fileStem(entry.path), group: entry.group } : null;
}

/**
 * Export LUT (decision 2): the project's cube into a group of the LUT folder, with the project saved beside
 * it under the same name, so Looks → LUTs lists it and it can be opened again for editing. It suggests the LUT
 * the project was exported as or opened from with Edit in LUT Studio, else the cube its file sits beside, so
 * exporting again offers to replace that LUT. Each time it opens, the banding check looks for places where smooth gradients would step;
 * it never blocks the export, and shows nothing if the check itself fails.
 */
export default function ExportLutModal() {
  const { t } = useTranslation();
  const isOpen = useLutStudioStore((state) => state.isExportDialogOpen);
  const project = useLutStudioStore((state) => state.project);
  const lutEntries = useLutStore((state) => state.entries);
  const [name, setName] = useState('');
  const [group, setGroup] = useState<GroupChoice>(NO_GROUP);
  /** The cube a LUT of the chosen name already has, which Replace overwrites. */
  const [existingPath, setExistingPath] = useState<string | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const [banding, setBanding] = useState<BandingView | 'checking' | null>(null);

  // The fields start from the project once, as the dialog opens, and the banding check runs.
  useEffect(() => {
    const { project: opened, path, exportedAs } = useLutStudioStore.getState();
    if (!isOpen || !opened) return;
    let isActive = true;
    const suggest = (target: ExportTarget | null) => {
      setName(target?.name ?? (opened.export.title || opened.name));
      setGroup(groupChoiceOf(target?.group));
    };
    const known = exportedAs ?? lutBeside(path, useLutStore.getState().entries);
    suggest(known);
    setExistingPath(null);
    // The groups are listed even when Looks → LUTs has not been opened yet; then the cube beside the project
    // may only be known afterwards.
    void refreshLutList().then(() => {
      const beside = known ? null : lutBeside(path, useLutStore.getState().entries);
      if (isActive && beside) suggest(beside);
    });
    setBanding('checking');
    bandingCheck(opened)
      .then((view) => isActive && setBanding(view))
      .catch(() => isActive && setBanding(null));
    return () => {
      isActive = false;
    };
  }, [isOpen]);

  if (!isOpen || !project) return null;

  const close = () => useLutStudioStore.setState({ isExportDialogOpen: false });
  const canExport = !isBusy && name.trim() !== '' && isGroupChoiceValid(group);

  const runExport = async (overwrite: boolean) => {
    if (!canExport) return;
    setIsBusy(true);
    try {
      const outcome = await exportLut(project, name.trim(), namedGroupOf(group), overwrite);
      if (outcome.status === 'exists') {
        setExistingPath(outcome.path);
        return;
      }
      if (overwrite) markLutFilesRewritten();
      useLutStudioStore.setState({ exportedAs: { name: name.trim(), group: namedGroupOf(group) } });
      await refreshLutList();
      toast.success(t('lutStudio.export.done', { name: name.trim() }));
      outcome.warnings.forEach((warning) => toast.warning(warning));
      close();
    } catch (err) {
      toast.error(t('lutStudio.export.failed', { error: String(err) }));
    } finally {
      setIsBusy(false);
    }
  };

  const changeName = (next: string) => {
    setName(next);
    setExistingPath(null);
  };
  const changeGroup = (next: GroupChoice) => {
    setGroup(next);
    setExistingPath(null);
  };
  const showTestChart = () => {
    useLutStudioStore.setState({ activePhoto: TEST_CHART });
    close();
  };
  const hasBanding = banding !== null && banding !== 'checking' && banding.spikes > 0;
  const bandingReadout = hasBanding ? bandingWords(banding.spikes, banding.path, banding.at8, banding.at_name) : null;

  return createPortal(
    <div
      className="fixed inset-0 flex items-center justify-center z-50 bg-black/30 backdrop-blur-xs"
      onClick={close}
      role="dialog"
      aria-modal="true"
    >
      <div className="bg-surface rounded-lg shadow-xl p-6 w-full max-w-md mx-4" onClick={(e) => e.stopPropagation()}>
        <Text variant={TextVariants.title} className="mb-4">
          {t('lutStudio.export.title')}
        </Text>
        <input
          autoFocus
          className="w-full bg-bg-primary text-text-primary border border-border rounded-md px-3 py-2 focus:outline-none focus:ring-2 focus:ring-accent"
          onChange={(e) => changeName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void runExport(existingPath !== null);
            else if (e.key === 'Escape') close();
          }}
          placeholder={t('modals.createProfile.lutNamePlaceholder')}
          type="text"
          value={name}
        />
        <div className="mt-3">
          <GroupPicker groups={namedGroupsOf(lutEntries)} value={group} onChange={changeGroup} />
        </div>
        <Text variant={TextVariants.small} className="mt-3">
          {t('lutStudio.export.hint')}
        </Text>
        {banding === 'checking' && (
          <Text variant={TextVariants.small} className="mt-3">
            {t('lutStudio.banding.checking')}
          </Text>
        )}
        {bandingReadout && (
          <div className={`${NOTE_CLASS} mt-3 flex flex-col items-start gap-1.5`}>
            <Readout words={bandingReadout.words} numbers={bandingReadout.numbers} className="text-text-primary" />
            <Button className={SECONDARY_BUTTON} onClick={showTestChart}>
              {t('lutStudio.banding.showChart')}
            </Button>
          </div>
        )}
        {existingPath && (
          <Text variant={TextVariants.small} color={TextColors.error} className="mt-3">
            {t('lutStudio.export.exists', { name: name.trim() })}
          </Text>
        )}
        <div className="flex justify-end gap-3 mt-6">
          <button
            className="px-4 py-2 rounded-md text-text-secondary hover:bg-surface transition-colors"
            onClick={close}
          >
            {t('modals.configurePreset.cancel')}
          </button>
          <button
            className="px-4 py-2 rounded-md bg-accent text-button-text font-semibold hover:bg-accent-hover disabled:bg-gray-500 disabled:text-white disabled:cursor-not-allowed transition-colors"
            disabled={!canExport}
            onClick={() => void runExport(existingPath !== null)}
          >
            {t(
              existingPath
                ? 'lutStudio.export.replace'
                : hasBanding
                  ? 'lutStudio.export.submitAnyway'
                  : 'lutStudio.export.submit',
            )}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
