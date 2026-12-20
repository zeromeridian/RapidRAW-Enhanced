import { toast } from 'react-toastify';

/** The time an action toast stays, long enough to reach its button. */
const ACTION_TOAST_MS = 8000;

interface ToastAction {
  label: string;
  onAction(): void;
}

/** A toast's button: pressing it closes the toast and runs its action. */
const ToastActionButton = ({ action, closeToast }: { action: ToastAction; closeToast(): void }) => (
  <button
    className="shrink-0 font-semibold text-accent hover:underline"
    onClick={() => {
      closeToast();
      action.onAction();
    }}
    type="button"
  >
    {action.label}
  </button>
);

/** A toast with one button beside its message, such as Undo; pressing it closes the toast and runs `onAction`. */
export const showActionToast = (message: string, actionLabel: string, onAction: () => void) =>
  toast.success(
    ({ closeToast }) => (
      <div className="flex items-center justify-between gap-3">
        <span>{message}</span>
        <ToastActionButton action={{ label: actionLabel, onAction }} closeToast={closeToast} />
      </div>
    ),
    { autoClose: ACTION_TOAST_MS, closeOnClick: false },
  );

/** A question as a toast, its answers as buttons below it; it stays until one is pressed or it is closed. */
export const showChoiceToast = (message: string, actions: ToastAction[]) =>
  toast.info(
    ({ closeToast }) => (
      <div className="flex flex-col gap-2">
        <span>{message}</span>
        <div className="flex flex-wrap gap-x-4 gap-y-1">
          {actions.map((action) => (
            <ToastActionButton action={action} closeToast={closeToast} key={action.label} />
          ))}
        </div>
      </div>
    ),
    { autoClose: false, closeOnClick: false },
  );
