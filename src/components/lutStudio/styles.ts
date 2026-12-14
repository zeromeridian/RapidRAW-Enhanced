// LUT Studio's classes on TIR's own components (`ui/Button`, `Text`), and its notes, shared by its panels.

/** `ui/Button`'s second look, for every action but a panel's main one (as Lens Correction's Upgrade). */
export const SECONDARY_BUTTON = 'bg-surface text-text-primary';

/** `ui/Button` in a bar over the preview or the Library, lower, as the external editor's Done. */
export const BAR_BUTTON = 'py-1.5';

/** With `TextVariants.heading`, a panel section's title, smaller in compact mode, as Export's section titles. */
export const HEADING_CLASS = 'compact:text-sm';

/** A note that needs attention: a missing base, a cube that can't be turned into sliders. Outlined, not filled,
 *  so a `SECONDARY_BUTTON` inside it stands out. */
export const NOTE_CLASS = 'rounded-md border border-surface px-2.5 py-2';
