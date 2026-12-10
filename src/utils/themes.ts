import { Theme } from '../components/ui/AppProperties';

export interface ThemeProps {
  cssVariables: any;
  id: Theme;
  name: string;
  splashImage: string;
}

/**
 * Thumbnail cell colours (`ThumbnailCell.tsx`) shared by every theme: the cell behind a photo and
 * the dimming of a rejected photo. Each theme sets its own active and selected cell shading
 * (`--app-cell-active`, `--app-cell-selected`), Lightroom Classic style: bright behind the active
 * photo, mid-grey behind the selected ones (Plan item 113).
 */
const CELL_COLORS = {
  '--app-cell': 'var(--app-surface)',
  '--app-cell-rejected': 'rgb(0 0 0 / 0.6)',
};

export const THEMES: Array<ThemeProps> = [
  {
    id: Theme.Dark,
    name: 'settings.themes.dark',
    splashImage: '/splash-dark.jpg',
    cssVariables: {
      ...CELL_COLORS,
      // Lightroom Classic's measured active (196) and selected (120) cells.
      '--app-cell-active': 'rgb(196, 196, 196)',
      '--app-cell-selected': 'rgb(120, 120, 120)',
      '--app-bg-primary': 'rgb(24, 24, 24)',
      '--app-bg-secondary': 'rgb(35, 35, 35)',
      '--app-surface': 'rgb(28, 28, 28)',
      '--app-card-active': 'rgb(43, 43, 43)',
      '--app-button-text': 'rgb(0, 0, 0)',
      '--app-text-primary': 'rgb(232, 234, 237)',
      '--app-text-secondary': 'rgb(158, 158, 158)',
      '--app-accent': 'rgb(255, 255, 255)',
      '--app-border-color': 'rgb(45, 45, 45)',
      '--app-hover-color': 'rgb(255, 255, 255)',
      '--app-subband': 'rgb(23, 23, 23)',
      '--app-divider-dark': 'rgb(18, 18, 18)',
      '--app-divider-light': 'rgb(38, 38, 38)',
    },
  },
  {
    // Plan item 106: separation by close grey levels, after Lightroom Classic's measured panel (44),
    // group (70) and cell greys. Labels stay at 190 rather than LrC's 162, which fails 4.5:1 on 70.
    id: Theme.Graphite,
    name: 'settings.themes.graphite',
    splashImage: '/splash-dark.jpg',
    cssVariables: {
      ...CELL_COLORS,
      '--app-cell-active': 'rgb(196, 196, 196)',
      '--app-cell-selected': 'rgb(128, 128, 128)',
      '--app-bg-primary': 'rgb(22, 22, 22)',
      '--app-bg-secondary': 'rgb(44, 44, 44)',
      '--app-surface': 'rgb(70, 70, 70)',
      // Also the slider track: light enough to read on the 70 group boxes (the mockup's track is 105).
      '--app-card-active': 'rgb(98, 98, 98)',
      '--app-button-text': 'rgb(0, 0, 0)',
      '--app-text-primary': 'rgb(222, 222, 222)',
      '--app-text-secondary': 'rgb(190, 190, 190)',
      '--app-accent': 'rgb(230, 230, 230)',
      '--app-border-color': 'rgb(40, 40, 40)',
      '--app-hover-color': 'rgb(255, 255, 255)',
      '--app-subband': 'rgb(61, 61, 61)',
      '--app-divider-dark': 'rgb(48, 48, 48)',
      '--app-divider-light': 'rgb(80, 80, 80)',
    },
  },
  {
    id: Theme.Light,
    name: 'settings.themes.light',
    splashImage: '/splash-light.jpg',
    cssVariables: {
      ...CELL_COLORS,
      // Darker than the light panels, so the active cell stands out the way a bright one does on dark.
      '--app-cell-active': 'rgb(150, 150, 150)',
      '--app-cell-selected': 'rgb(205, 205, 205)',
      '--app-bg-primary': 'rgb(245, 245, 245)',
      '--app-bg-secondary': 'rgb(255, 255, 255)',
      '--app-surface': 'rgb(241, 241, 241)',
      '--app-card-active': 'rgb(250, 250, 250)',
      '--app-button-text': 'rgb(255, 255, 255)',
      '--app-text-primary': 'rgb(20, 20, 20)',
      '--app-text-secondary': 'rgb(108, 108, 108)',
      '--app-accent': 'rgb(198, 142, 110)',
      '--app-border-color': 'rgb(224, 224, 224)',
      '--app-hover-color': 'rgb(198, 142, 110)',
      '--app-subband': 'rgb(232, 232, 232)',
      '--app-divider-dark': 'rgb(214, 214, 214)',
      '--app-divider-light': 'rgb(255, 255, 255)',
    },
  },
  {
    id: Theme.Grey,
    name: 'settings.themes.grey',
    splashImage: '/splash-grey.jpg',
    cssVariables: {
      ...CELL_COLORS,
      '--app-cell-active': 'rgb(215, 215, 215)',
      '--app-cell-selected': 'rgb(150, 150, 150)',
      '--app-bg-primary': 'rgb(112, 112, 112)',
      '--app-bg-secondary': 'rgb(118, 118, 118)',
      '--app-surface': 'rgb(108, 108, 108)',
      '--app-card-active': 'rgb(133, 133, 133)',
      '--app-button-text': 'rgb(45, 45, 45)',
      '--app-text-primary': 'rgb(240, 240, 240)',
      '--app-text-secondary': 'rgb(180, 180, 180)',
      '--app-accent': 'rgb(220, 220, 220)',
      '--app-border-color': 'rgb(138, 138, 138)',
      '--app-hover-color': 'rgb(220, 220, 220)',
      '--app-subband': 'rgb(100, 100, 100)',
      '--app-divider-dark': 'rgb(88, 88, 88)',
      '--app-divider-light': 'rgb(126, 126, 126)',
    },
  },
];

export const DEFAULT_THEME_ID = Theme.Dark;
