import { useEffect, useState } from 'react';
import type { ParseKeys } from 'i18next';
import { useTranslation } from 'react-i18next';
import Text from '../ui/Text';
import { layerTypeKey } from './LayerList';
import { useLutStudioStore } from '../../store/useLutStudioStore';
import { type BaseStatus, type Layer, type LayerDefaults, type Project, baseStatus } from '../../utils/lutStudio/api';
import {
  BASE_ID,
  type Path,
  blendOf,
  findLayer,
  getIn,
  leftoverSize,
  param,
  pointsOf,
  presetOf,
  rangeOf,
} from '../../utils/lutStudio/model';
import { TextColors, TextVariants } from '../../types/typography';

const isPlainObject = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value);

/** Every leaf path of the layer's params and its type's defaults (arrays are leaves). */
function leafPaths(own: unknown, defaults: unknown, prefix: Path = []): Path[] {
  const keys = new Set([
    ...(isPlainObject(own) ? Object.keys(own) : []),
    ...(isPlainObject(defaults) ? Object.keys(defaults) : []),
  ]);
  return [...keys].flatMap((key) => {
    const ownValue = isPlainObject(own) ? own[key] : undefined;
    const defaultValue = isPlainObject(defaults) ? defaults[key] : undefined;
    return isPlainObject(ownValue) || isPlainObject(defaultValue)
      ? leafPaths(ownValue, defaultValue, [...prefix, key])
      : [[...prefix, key]];
  });
}

function Readout({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between gap-3 py-0.5">
      <Text as="span" variant={TextVariants.small} className="min-w-0 break-words">
        {label}
      </Text>
      <Text as="span" variant={TextVariants.small} color={TextColors.primary} className="text-right break-all">
        {value}
      </Text>
    </div>
  );
}

function useFormat() {
  const { t } = useTranslation();
  return (value: unknown): string => {
    if (typeof value === 'number') return String(Math.round(value * 100) / 100);
    if (typeof value === 'boolean') return t(value ? 'lutStudio.inspector.on' : 'lutStudio.inspector.off');
    if (typeof value === 'string') return value;
    if (Array.isArray(value) && value.every((item) => typeof item === 'number')) {
      return value.map((item) => String(Math.round(item * 100) / 100)).join(', ');
    }
    if (Array.isArray(value)) return t('lutStudio.inspector.points', { count: value.length });
    return JSON.stringify(value);
  };
}

/** The settings a layer changes from the core's defaults, read-only (phase 2 makes them editable). */
function LayerValues({ layer, defaults }: { layer: Layer; defaults: LayerDefaults }) {
  const { t } = useTranslation();
  const format = useFormat();
  const typeDefaults = defaults[layer.type as keyof LayerDefaults];
  const changed = leafPaths(layer.params, typeDefaults).filter(
    (path) => JSON.stringify(param(layer, defaults, path)) !== JSON.stringify(getIn(typeDefaults, path)),
  );
  const range = presetOf(rangeOf(layer));
  const size = layer.type === 'residual' ? leftoverSize(layer) : null;

  return (
    <>
      <Readout
        label={t('lutStudio.inspector.type')}
        value={t(layerTypeKey(layer.type), { defaultValue: layer.type })}
      />
      <Readout label={t('lutStudio.inspector.enabled')} value={format(layer.enabled !== false)} />
      <Readout label={t('lutStudio.inspector.opacity')} value={`${Math.round(layer.opacity * 100)} %`} />
      <Readout label={t('lutStudio.inspector.blend')} value={t(`lutStudio.blend.${blendOf(layer)}` as ParseKeys)} />
      <Readout
        label={t('lutStudio.inspector.range')}
        value={range === 'custom' ? rangeOf(layer).join(' – ') : t(`lutStudio.range.${range}` as ParseKeys)}
      />
      {layer.type === 'points' && (
        <Readout label={t('lutStudio.inspector.pointEdits')} value={String(pointsOf(layer).length)} />
      )}
      {size !== null && <Readout label={t('lutStudio.inspector.size')} value={`${size}³`} />}
      {layer.type !== 'points' && layer.type !== 'residual' && (
        <>
          <Text variant={TextVariants.label} className="mt-3 mb-1">
            {t('lutStudio.inspector.changed')}
          </Text>
          {changed.length === 0 ? (
            <Text variant={TextVariants.small}>{t('lutStudio.inspector.noChanges')}</Text>
          ) : (
            changed.map((path) => (
              <Readout key={path.join('.')} label={path.join(' › ')} value={format(param(layer, defaults, path))} />
            ))
          )}
        </>
      )}
    </>
  );
}

/** The base cube: where it is and whether it is there and unchanged. */
function BaseValues({ project }: { project: Project }) {
  const { t } = useTranslation();
  const [status, setStatus] = useState<BaseStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let isActive = true;
    baseStatus(project)
      .then((next) => {
        if (!isActive) return;
        setStatus(next);
        setError(next.state === 'ok' || next.state === 'none' ? null : next.message);
      })
      .catch((err) => {
        if (isActive) setError(String(err));
      });
    return () => {
      isActive = false;
    };
  }, [project]);

  return (
    <>
      <Readout
        label={t('lutStudio.base.stored')}
        value={project.base.embedded != null ? t('lutStudio.base.embedded') : t('lutStudio.base.linked')}
      />
      {project.base.path && <Readout label={t('lutStudio.base.file')} value={project.base.path} />}
      {status?.size != null && <Readout label={t('lutStudio.inspector.size')} value={`${status.size}³`} />}
      {status?.title && <Readout label={t('lutStudio.base.cubeTitle')} value={status.title} />}
      {error && (
        <Text variant={TextVariants.small} color={TextColors.error} className="mt-2">
          {error}
        </Text>
      )}
    </>
  );
}

/** The right panel: the selected layer's or the base cube's values. */
export default function LayerInspector({ project, defaults }: { project: Project; defaults: LayerDefaults | null }) {
  const { t } = useTranslation();
  const selectedId = useLutStudioStore((state) => state.selectedId);
  const layer = selectedId === BASE_ID ? null : findLayer(project, selectedId);

  return (
    <div className="flex flex-col p-3 overflow-y-auto custom-scrollbar">
      <Text variant={TextVariants.heading} className="mb-2 truncate">
        {selectedId === BASE_ID ? t('lutStudio.base.title') : (layer?.name ?? t('lutStudio.inspector.title'))}
      </Text>
      {selectedId === BASE_ID ? (
        <BaseValues project={project} />
      ) : layer && defaults ? (
        <LayerValues layer={layer} defaults={defaults} />
      ) : (
        <Text variant={TextVariants.small}>{t('lutStudio.inspector.none')}</Text>
      )}
    </div>
  );
}
