// LUT Studio's small panel buttons and notes, shared by its panels.

export const BUTTON_CLASS =
  'px-2.5 py-1 rounded-md text-xs bg-surface text-text-primary hover:bg-card-active disabled:opacity-50 disabled:pointer-events-none transition-colors';

export const PRIMARY_BUTTON_CLASS =
  'px-2.5 py-1 rounded-md text-xs bg-accent text-button-text hover:opacity-90 disabled:opacity-50 disabled:pointer-events-none transition-opacity';

/** A small button that turns a view on and off (Show where it applies, the point tools). */
export const toggleButtonClass = (isOn: boolean) =>
  `px-2.5 py-1 rounded-md text-xs transition-colors disabled:opacity-50 disabled:pointer-events-none ${
    isOn ? 'bg-accent text-button-text' : 'bg-surface text-text-primary hover:bg-card-active'
  }`;

/** A note that needs attention: a missing base, a cube that can't be turned into sliders. */
export const NOTE_CLASS = 'rounded-md bg-surface px-2.5 py-2';
