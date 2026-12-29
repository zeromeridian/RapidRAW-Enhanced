import type { ReactNode } from 'react';

interface CancelableProgressProps {
  cancelLabel: string;
  detail: ReactNode;
  isCancelling: boolean;
  onCancel(): void;
  title: ReactNode;
}

/** A progress toast's text (`showProgressToast`) with a Cancel button: the import, a merge without its dialog. */
export default function CancelableProgress({
  cancelLabel,
  detail,
  isCancelling,
  onCancel,
  title,
}: CancelableProgressProps) {
  return (
    <div className="flex items-center justify-between gap-3 min-w-0">
      <div className="flex flex-col min-w-0">
        <span className="tabular-nums">{title}</span>
        <span className="truncate text-xs text-text-secondary">{detail}</span>
      </div>
      <button
        className="shrink-0 rounded-md border border-border-color px-3 py-1 text-text-primary transition-colors hover:bg-surface disabled:opacity-50"
        disabled={isCancelling}
        onClick={(event) => {
          // The toast stays to show the cancelling.
          event.stopPropagation();
          onCancel();
        }}
        type="button"
      >
        {cancelLabel}
      </button>
    </div>
  );
}
