import clsx from 'clsx';
import { Check, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { TextColors, TextVariants } from '../../../types/typography';
import type { DuplicateRole } from '../../../utils/duplicateRoles';
import { decideDuplicate, type DuplicateGroup, useDuplicateDecision } from '../../../utils/duplicates';
import { getDisplayFilename } from '../../../utils/outputNaming';
import Text from '../../ui/Text';

const ROLES = [
  { role: 'keep', Icon: Check, chosenClass: 'bg-green-600 text-white' },
  { role: 'cull', Icon: X, chosenClass: 'bg-red-600 text-white' },
] as const satisfies ReadonlyArray<{ role: DuplicateRole } & Record<string, unknown>>;

/**
 * Keep and Cull on a photo of the Duplicates view (Plan item 175): the chosen one is filled, a role the search only
 * suggests is outlined.
 */
export function DuplicateRoleControl({
  group,
  path,
  className,
}: {
  group: DuplicateGroup;
  path: string;
  className: string;
}) {
  const { t } = useTranslation();
  const decision = useDuplicateDecision(group, path);

  return (
    <div
      className={clsx('flex shrink-0 gap-0.5 rounded-md bg-black/65 p-0.5 shadow-md', className)}
      onDoubleClick={(event) => event.stopPropagation()}
    >
      {ROLES.map(({ role, Icon, chosenClass }) => {
        const isShown = decision.role === role;
        const isChosen = isShown && decision.isChosen;
        return (
          <button
            key={role}
            type="button"
            className={clsx(
              'flex h-5 w-5 cursor-pointer items-center justify-center rounded-sm transition-colors',
              isChosen && chosenClass,
              isShown && !isChosen && 'text-white ring-1 ring-inset ring-white/70 hover:bg-white/20',
              !isShown && 'text-white/50 hover:bg-white/20 hover:text-white',
            )}
            onClick={(event) => {
              event.stopPropagation();
              if (!isChosen) decideDuplicate(path, role);
            }}
            aria-pressed={isChosen}
            aria-label={t(`library.duplicates.role.${role}`)}
            data-tooltip={t(
              isShown && !isChosen
                ? `library.duplicates.role.${role}Suggested`
                : `library.duplicates.role.${role}Tooltip`,
            )}
          >
            <Icon size={13} />
          </button>
        );
      })}
    </div>
  );
}

/** The suggested keeper in a group's header, with the rule that chose it; gone once it is culled. */
export function DuplicateKeeperNote({ group, keeper }: { group: DuplicateGroup; keeper: string }) {
  const { t } = useTranslation();
  if (useDuplicateDecision(group, keeper).role === 'cull') return null;
  return (
    <Text variant={TextVariants.small} color={TextColors.secondary} className="truncate">
      {t(group.keeperRule ? 'library.duplicates.keepBecause' : 'library.duplicates.keep', {
        name: getDisplayFilename(keeper).baseName,
        reason: group.keeperRule && t(`library.duplicates.keeperRule.${group.keeperRule}`),
      })}
    </Text>
  );
}
