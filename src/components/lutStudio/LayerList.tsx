import clsx from 'clsx';
import { Box, Eye, EyeOff } from 'lucide-react';
import type { ParseKeys } from 'i18next';
import { useTranslation } from 'react-i18next';
import Text from '../ui/Text';
import { useLutStudioStore } from '../../store/useLutStudioStore';
import type { Layer, Project } from '../../utils/lutStudio/api';
import { BASE_ID, blendOf, hasBase, isLeftover, presetOf, rangeOf } from '../../utils/lutStudio/model';
import { TextColors, TextVariants } from '../../types/typography';

/** A layer type's name; a type this version does not know shows as stored. */
export const layerTypeKey = (type: string) => `lutStudio.layerTypes.${type}` as ParseKeys;

/** What a row says under the name: type, then blend, tone range and opacity when not the default. */
function useLayerSummary() {
  const { t } = useTranslation();
  return (layer: Layer) => {
    const range = presetOf(rangeOf(layer));
    return [
      t(layerTypeKey(layer.type), { defaultValue: layer.type }),
      blendOf(layer) !== 'normal' && t(`lutStudio.blend.${blendOf(layer)}` as ParseKeys),
      range !== 'all' && t(`lutStudio.range.${range}` as ParseKeys),
      layer.opacity < 1 && `${Math.round(layer.opacity * 100)} %`,
    ]
      .filter(Boolean)
      .join(' · ');
  };
}

interface RowProps {
  id: string;
  name: string;
  summary: string;
  enabled: boolean;
  isIndented?: boolean;
  icon?: React.ReactNode;
}

function Row({ id, name, summary, enabled, isIndented = false, icon }: RowProps) {
  const isSelected = useLutStudioStore((state) => state.selectedId === id);
  const EnabledIcon = enabled ? Eye : EyeOff;
  return (
    <button
      type="button"
      onClick={() => useLutStudioStore.setState({ selectedId: id })}
      className={clsx(
        'w-full flex items-center gap-2 px-2 py-1.5 rounded-md text-left transition-colors',
        isIndented && 'pl-6',
        isSelected ? 'bg-surface' : 'hover:bg-surface/60',
      )}
    >
      {icon ?? <EnabledIcon size={14} className={clsx('shrink-0', enabled ? 'text-text-secondary' : 'opacity-40')} />}
      <span className="min-w-0 flex-1">
        <Text as="span" className="block truncate" color={enabled ? TextColors.primary : TextColors.secondary}>
          {name}
        </Text>
        <Text as="span" variant={TextVariants.small} className="block truncate">
          {summary}
        </Text>
      </span>
    </button>
  );
}

/** Layers in the order they apply: pre layers, the base cube, then the layers; leftovers under theirs. */
export default function LayerList({ project }: { project: Project }) {
  const { t } = useTranslation();
  const summary = useLayerSummary();
  const layerRow = (layer: Layer) => (
    <Row
      key={layer.id}
      id={layer.id}
      name={layer.name}
      summary={summary(layer)}
      enabled={layer.enabled !== false}
      isIndented={isLeftover(layer)}
    />
  );
  const isEmpty = !hasBase(project) && project.layers.length === 0;

  return (
    <div className="flex flex-col gap-0.5 p-2 overflow-y-auto custom-scrollbar">
      {(project.pre ?? []).map(layerRow)}
      {hasBase(project) && (
        <Row
          id={BASE_ID}
          name={t('lutStudio.base.title')}
          summary={project.base.embedded != null ? t('lutStudio.base.embedded') : (project.base.path ?? '')}
          enabled
          icon={<Box size={14} className="shrink-0 text-text-secondary" />}
        />
      )}
      {project.layers.map(layerRow)}
      {isEmpty && (
        <Text variant={TextVariants.small} className="p-2">
          {t('lutStudio.layers.empty')}
        </Text>
      )}
    </div>
  );
}
