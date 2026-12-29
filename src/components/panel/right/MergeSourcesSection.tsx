import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { Invokes } from '../../ui/AppProperties';
import Text from '../../ui/Text';
import { TextColors, TextVariants } from '../../../types/typography';
import { getDisplayFilename } from '../../../utils/outputNaming';
import type { MergeSource } from '../../../utils/photoMerge';

interface MergeSourcesSectionProps {
  onGoToPhoto(path: string): Promise<void>;
  path: string;
}

/** Merged from: the photos a Photo Merge made this one of, each a way to it; nothing for any other photo. */
export default function MergeSourcesSection({ onGoToPhoto, path }: MergeSourcesSectionProps) {
  const { t } = useTranslation();
  const [sources, setSources] = useState<MergeSource[]>([]);

  useEffect(() => {
    let isCurrent = true;
    setSources([]);
    invoke<MergeSource[]>(Invokes.LoadMergeSources, { path })
      .then((loaded) => {
        if (isCurrent) setSources(loaded);
      })
      .catch((err) => console.error('Failed to load the merge sources:', err));
    return () => {
      isCurrent = false;
    };
  }, [path]);

  if (sources.length === 0) return null;

  return (
    <div>
      <Text variant={TextVariants.heading} className="mb-3 compact:mb-1.5 compact:text-sm">
        {t('editor.metadata.mergeSources.title')}
      </Text>
      <div className="bg-surface border border-surface rounded-xl p-3 compact:p-2 flex flex-col gap-0.5 max-h-60 overflow-y-auto custom-scrollbar">
        {sources.map((source) => (
          <button
            key={source.path}
            className="shrink-0 py-1.5 px-2 rounded-md text-left hover:bg-card-active transition-colors disabled:opacity-50 disabled:hover:bg-transparent disabled:cursor-not-allowed"
            data-tooltip={
              source.isMissing ? t('editor.metadata.mergeSources.missing', { path: source.path }) : source.path
            }
            disabled={source.isMissing}
            onClick={() => void onGoToPhoto(source.path)}
          >
            <Text variant={TextVariants.small} color={TextColors.primary} className="truncate">
              {getDisplayFilename(source.path).baseName}
            </Text>
          </button>
        ))}
      </div>
    </div>
  );
}
