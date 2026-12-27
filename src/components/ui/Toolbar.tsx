import clsx from 'clsx';

/**
 * The look shared by the title bar, Develop's photo row and the bottom bar (Plan item 106): one icon
 * size, square tile buttons whose active state is a lighter tile (like the right panel's tool
 * switcher), and the dark-over-light divider pair between groups.
 */
export const TOOLBAR_ICON_SIZE = 16;

export const toolbarButtonClass = (isActive = false) =>
  clsx(
    'p-1.5 rounded-md transition-colors disabled:opacity-40 disabled:cursor-not-allowed',
    isActive
      ? 'bg-surface text-text-primary'
      : 'text-text-secondary hover:bg-surface hover:text-text-primary disabled:hover:bg-transparent',
  );

/**
 * The small accent dot in a tool button's top-right corner that marks something in effect (a filter, masks);
 * `isTight` sits it closer to the corner of a small button; `isRed` colours it red, as Develop's tool
 * buttons mark a tool that changes the photo (owner, 2026-12-26).
 */
export function ToolbarIndicatorDot({ isTight = false, isRed = false }: { isTight?: boolean; isRed?: boolean }) {
  return (
    <span
      aria-hidden="true"
      className={clsx(
        'absolute h-1.5 w-1.5 rounded-full',
        isRed ? 'bg-red-500' : 'bg-accent',
        isTight ? 'right-0.5 top-0.5' : 'right-1 top-1',
      )}
    />
  );
}

export function ToolbarDivider({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={clsx('w-px h-5 shrink-0 bg-divider-dark shadow-[1px_0_0_var(--color-divider-light)]', className)}
    />
  );
}
