import { useEffect, useState } from 'react';
import type { ParseKeys } from 'i18next';
import { ArrowDown, ArrowUp, Copy, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import Dropdown from '../ui/Dropdown';
import Input from '../ui/Input';
import Slider from '../ui/Slider';
import Text from '../ui/Text';
import { GradePanel, RecipePanel } from './LayerPanels';
import { layerTypeKey } from './LayerList';
import ToneRange from './ToneRange';
import {
  deleteLutLayer,
  duplicateLutLayer,
  editLutLayer,
  editLutProject,
  moveLutLayer,
  sealLutHistory,
  useLutStudioStore,
} from '../../store/useLutStudioStore';
import { type BaseStatus, type Layer, type LayerDefaults, type Project, baseStatus } from '../../utils/lutStudio/api';
import {
  BASE_ID,
  BLENDS,
  type BlendMode,
  blendOf,
  blockOf,
  canMove,
  findLayer,
  isLeftover,
  leftoverSize,
  pointsOf,
  setBlend,
  setRange,
} from '../../utils/lutStudio/model';
import { TextColors, TextVariants } from '../../types/typography';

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

function IconButton({
  label,
  onClick,
  disabled,
  children,
}: {
  label: string;
  onClick(): void;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      data-tooltip={label}
      disabled={disabled}
      onClick={onClick}
      className="p-1.5 rounded-md text-text-secondary hover:bg-surface hover:text-text-primary disabled:opacity-40 disabled:pointer-events-none transition-colors"
    >
      {children}
    </button>
  );
}

/** What every layer has: name, opacity, blend, tone range, and the actions on it. */
function LayerHead({ project, layer }: { project: Project; layer: Layer }) {
  const { t } = useTranslation();
  const blendHint = blendOf(layer) === 'normal' ? null : t(`lutStudio.blendHint.${blendOf(layer)}` as ParseKeys);
  const isPre = (project.pre ?? []).some((l) => l.id === layer.id);
  const hasLeftover = blockOf(project, layer.id).length > 1;

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <Input
          placeholder={t('lutStudio.inspector.name')}
          value={layer.name}
          onChange={(event: React.ChangeEvent<HTMLInputElement>) =>
            editLutLayer(layer.id, (l) => ({ ...l, name: event.target.value }), `${layer.id}:name`)
          }
          onBlur={sealLutHistory}
          className="h-8"
        />
        <Text as="span" variant={TextVariants.small} className="shrink-0 px-1.5 py-0.5 rounded bg-surface">
          {t(layerTypeKey(layer.type), { defaultValue: layer.type })}
        </Text>
      </div>
      <Slider
        label={t('lutStudio.inspector.opacity')}
        value={Math.round(layer.opacity * 100)}
        defaultValue={100}
        min={0}
        max={100}
        step={1}
        suffix="%"
        onChange={(event) => {
          const opacity = Math.min(100, Math.max(0, Number(event.target.value))) / 100;
          editLutLayer(layer.id, (l) => ({ ...l, opacity }), `${layer.id}:opacity`);
        }}
        onDragStateChange={(isDragging) => {
          if (!isDragging) sealLutHistory();
        }}
      />
      {!isLeftover(layer) && (
        <>
          <div className="flex items-center justify-between gap-2">
            <Text variant={TextVariants.label}>{t('lutStudio.inspector.blend')}</Text>
            <Dropdown<BlendMode>
              className="w-40"
              value={blendOf(layer)}
              onChange={(blend) => editLutProject((p) => setBlend(p, layer.id, blend))}
              options={BLENDS.map((b) => ({ value: b.value, label: t(`lutStudio.blend.${b.value}` as ParseKeys) }))}
            />
          </div>
          {blendHint && <Text variant={TextVariants.small}>{blendHint}</Text>}
          <ToneRange
            layer={layer}
            onChange={(range, isLive) =>
              editLutProject((p) => setRange(p, layer.id, range), isLive ? `${layer.id}:range` : undefined)
            }
          />
        </>
      )}
      {isPre && <Text variant={TextVariants.small}>{t('lutStudio.inspector.beforeBase')}</Text>}
      {hasLeftover && <Text variant={TextVariants.small}>{t('lutStudio.inspector.withLeftover')}</Text>}
      <div className="flex items-center gap-1">
        {!isLeftover(layer) && (
          <>
            <IconButton
              label={t('lutStudio.layers.moveUp')}
              disabled={!canMove(project, layer.id, -1)}
              onClick={() => moveLutLayer(layer.id, -1)}
            >
              <ArrowUp size={16} />
            </IconButton>
            <IconButton
              label={t('lutStudio.layers.moveDown')}
              disabled={!canMove(project, layer.id, 1)}
              onClick={() => moveLutLayer(layer.id, 1)}
            >
              <ArrowDown size={16} />
            </IconButton>
            <IconButton label={t('lutStudio.layers.duplicate')} onClick={() => duplicateLutLayer(layer.id)}>
              <Copy size={16} />
            </IconButton>
          </>
        )}
        <IconButton label={t('lutStudio.layers.delete')} onClick={() => deleteLutLayer(layer.id)}>
          <Trash2 size={16} />
        </IconButton>
      </div>
    </div>
  );
}

/** The controls of a layer type phase 2 does not edit yet: point edits and leftovers (phases 3–4). */
function OtherLayerValues({ layer }: { layer: Layer }) {
  const { t } = useTranslation();
  const size = layer.type === 'residual' ? leftoverSize(layer) : null;
  if (layer.type === 'points') {
    return <Readout label={t('lutStudio.inspector.pointEdits')} value={String(pointsOf(layer).length)} />;
  }
  if (size !== null) return <Readout label={t('lutStudio.inspector.size')} value={`${size}³`} />;
  if (layer.type !== 'residual') {
    return <Text variant={TextVariants.small}>{t('lutStudio.inspector.unknownType', { type: layer.type })}</Text>;
  }
  return null;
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
  }, [project.base]);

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

/** The right panel: the selected layer's controls, or the base cube's values. */
export default function LayerInspector({ project, defaults }: { project: Project; defaults: LayerDefaults | null }) {
  const { t } = useTranslation();
  const selectedId = useLutStudioStore((state) => state.selectedId);
  const layer = selectedId === BASE_ID ? null : findLayer(project, selectedId);

  return (
    <div className="flex flex-col p-3 overflow-y-auto custom-scrollbar">
      {selectedId === BASE_ID ? (
        <>
          <Text variant={TextVariants.heading} className="mb-2 truncate">
            {t('lutStudio.base.title')}
          </Text>
          <BaseValues project={project} />
        </>
      ) : layer ? (
        <>
          <LayerHead project={project} layer={layer} />
          {defaults && layer.type === 'grade' && <GradePanel layer={layer} defaults={defaults} />}
          {defaults && layer.type === 'tirRecipe' && <RecipePanel layer={layer} defaults={defaults} />}
          {layer.type !== 'grade' && layer.type !== 'tirRecipe' && <OtherLayerValues layer={layer} />}
        </>
      ) : (
        <Text variant={TextVariants.small}>{t('lutStudio.inspector.none')}</Text>
      )}
    </div>
  );
}
