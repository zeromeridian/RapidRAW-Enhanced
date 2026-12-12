import { DEFAULT_FOCUS_POINT_COLOR, FocusPointColor } from '../components/ui/AppProperties';

/** The line colour of each focus point colour choice; the overlay's dark halo keeps each visible. */
export const FOCUS_POINT_COLORS: Record<FocusPointColor, string> = {
  [FocusPointColor.White]: '#ffffff',
  [FocusPointColor.Red]: '#ff3b30',
  [FocusPointColor.Yellow]: '#ffd60a',
  [FocusPointColor.Green]: '#30d158',
  [FocusPointColor.Cyan]: '#40c8e0',
  [FocusPointColor.Magenta]: '#ff2dd1',
};

export const normalizeFocusPointColor = (value?: string | null): FocusPointColor =>
  Object.values(FocusPointColor).find((color) => color === value) ?? DEFAULT_FOCUS_POINT_COLOR;
