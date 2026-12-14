import { useTranslation } from 'react-i18next';
import Input from '../ui/Input';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Slider from '../ui/Slider';
import Text from '../ui/Text';
import { HEADING_CLASS } from './styles';
import { editLutProject, sealLutHistory } from '../../store/useLutStudioStore';
import { EXPORT_SIZES, type Project } from '../../utils/lutStudio/api';
import { TextVariants } from '../../types/typography';

type ExportSize = `${(typeof EXPORT_SIZES)[number]}`;

/** The project's own settings under the layers: name, intensity, export size and the cube's title. */
export default function ProjectSettings({ project }: { project: Project }) {
  const { t } = useTranslation();
  const setField = (change: (project: Project) => Project, key: string) => editLutProject(change, `project:${key}`);

  return (
    <div className="flex flex-col gap-2 p-3 border-t border-surface">
      <Text variant={TextVariants.heading} className={HEADING_CLASS}>
        {t('lutStudio.project.title')}
      </Text>
      <label className="flex flex-col gap-1">
        <Text as="span" variant={TextVariants.label}>
          {t('lutStudio.project.name')}
        </Text>
        <Input
          value={project.name}
          onChange={(event: React.ChangeEvent<HTMLInputElement>) =>
            setField((p) => ({ ...p, name: event.target.value }), 'name')
          }
          onBlur={sealLutHistory}
          className="h-8"
        />
      </label>
      <Slider
        label={t('lutStudio.project.intensity')}
        value={Math.round(project.intensity * 100)}
        defaultValue={100}
        min={0}
        max={100}
        step={1}
        suffix="%"
        onChange={(event) => {
          const intensity = Math.min(100, Math.max(0, Number(event.target.value))) / 100;
          setField((p) => ({ ...p, intensity }), 'intensity');
        }}
        onDragStateChange={(isDragging) => {
          if (!isDragging) sealLutHistory();
        }}
      />
      <div className="flex flex-col gap-1">
        <Text as="span" variant={TextVariants.label}>
          {t('lutStudio.project.exportSize')}
        </Text>
        <SegmentedSwitch<ExportSize>
          value={String(project.export.size) as ExportSize}
          onChange={(size) => setField((p) => ({ ...p, export: { ...p.export, size: Number(size) } }), 'size')}
          options={EXPORT_SIZES.map((size) => ({ value: String(size) as ExportSize, label: `${size}³` }))}
        />
      </div>
      <label className="flex flex-col gap-1">
        <Text as="span" variant={TextVariants.label}>
          {t('lutStudio.project.cubeTitle')}
        </Text>
        <Input
          value={project.export.title}
          placeholder={project.name || t('lutStudio.project.cubeTitlePlaceholder')}
          onChange={(event: React.ChangeEvent<HTMLInputElement>) =>
            setField((p) => ({ ...p, export: { ...p.export, title: event.target.value } }), 'title')
          }
          onBlur={sealLutHistory}
          className="h-8"
        />
      </label>
    </div>
  );
}
