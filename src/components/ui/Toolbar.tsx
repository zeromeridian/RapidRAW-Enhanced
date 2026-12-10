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

export function ToolbarDivider({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={clsx('w-px h-5 shrink-0 bg-divider-dark shadow-[1px_0_0_var(--color-divider-light)]', className)}
    />
  );
}
