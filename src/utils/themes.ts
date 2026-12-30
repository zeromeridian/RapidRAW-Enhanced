import { Theme } from '../components/ui/AppProperties';

export interface ThemeProps {
  cssVariables: any;
  id: Theme;
  name: string;
  splashImage: string;
}

/**
 * Thumbnail cell colours (`ThumbnailCell.tsx`) shared by every theme: the ground behind the Library
 * grid's and the filmstrip's cells, the cell behind a photo and the dimming of a rejected photo. A
 * theme may set its own ground and cell. Each theme sets its own active and selected cell shading
 * (`--app-cell-active`, `--app-cell-selected`), Lightroom Classic style: bright behind the active
 * photo, mid-grey behind the selected ones (Plan item 113; the active cell brighter than LrC's 196,
 * owner 2026-12-15, so the active photo stands out), and the shading of an expanded stack's
 * cells (`--app-cell-stack`), `STACK_CELL_STEP` levels from its cell towards its text, so a stack
 * reads as one unit equally clearly in every theme (Plan item 106). The selected cell is
 * `selectedCell`, midway between the stack cell and the active cell (owner, 2026-12-16: LrC's
 * selected grey was barely visible beside the stack shading). A stacked photo's frame
 * (`--app-cell-stack-frame`, Plan item 160) is `STACK_FRAME_STEP` levels from the cell towards the
 * text, clearly apart from the stack shading yet below the selected and active cells.
 */
const CELL_COLORS = {
  '--app-cell-ground': 'var(--app-bg-secondary)',
  '--app-cell': 'var(--app-surface)',
  '--app-cell-rejected': 'rgb(0 0 0 / 0.6)',
};

/**
 * Grey levels between a theme's cell and its stack cell (owner, 2026-12-10: the same gap in every theme,
 * clearly visible).
 */
const STACK_CELL_STEP = 24;
/** Grey levels between a theme's cell and the frame of its stacked photos (owner, 2026-12-19). */
const STACK_FRAME_STEP = 60;
const grey = (level: number) => `rgb(${level}, ${level}, ${level})`;

/**
 * The selected cell, midway between a theme's stack cell and its active cell, so a selected photo stands
 * clearly apart from both, also inside an expanded stack.
 */
const selectedCell = (stackLevel: number, activeLevel: number) => grey(Math.round((stackLevel + activeLevel) / 2));

export const THEMES: Array<ThemeProps> = [
  {
    id: Theme.Dark,
    name: 'settings.themes.dark',
    splashImage: '/splash-dark.jpg',
    // Separation by grey levels as in Graphite, about halfway to it but still dark (Plan item 175, owner
    // 2026-12-29). Labels at 178 keep 4.5:1 on the controls' 68.
    cssVariables: {
      ...CELL_COLORS,
      // The active cell is brighter than Lightroom Classic's 196.
      '--app-cell-active': grey(235),
      '--app-cell-selected': selectedCell(48 + STACK_CELL_STEP, 235),
      '--app-cell-stack': grey(48 + STACK_CELL_STEP), // from the cell, `--app-surface` 48
      '--app-cell-stack-frame': grey(48 + STACK_FRAME_STEP),
      '--app-bg-primary': 'rgb(18, 18, 18)',
      '--app-bg-secondary': 'rgb(32, 32, 32)',
      '--app-surface': 'rgb(48, 48, 48)',
      '--app-card-active': 'rgb(68, 68, 68)',
      '--app-button-text': 'rgb(0, 0, 0)',
      '--app-text-primary': 'rgb(232, 234, 237)',
      '--app-text-secondary': 'rgb(178, 178, 178)',
      '--app-accent': 'rgb(255, 255, 255)',
      '--app-border-color': 'rgb(58, 58, 58)',
      '--app-hover-color': 'rgb(255, 255, 255)',
      '--app-section-title': 'rgb(32, 32, 32)', // the panel, `--app-bg-secondary`
      '--app-subband': 'rgb(41, 41, 41)',
      '--app-divider-dark': 'rgb(24, 24, 24)',
      '--app-divider-light': 'rgb(62, 62, 62)',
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
      // Lightroom Classic's measured filmstrip ground (95), with cells a step lighter.
      '--app-cell-ground': 'rgb(95, 95, 95)',
      '--app-cell': grey(103),
      '--app-cell-stack': grey(103 + STACK_CELL_STEP),
      '--app-cell-stack-frame': grey(103 + STACK_FRAME_STEP),
      '--app-cell-active': grey(235),
      '--app-cell-selected': selectedCell(103 + STACK_CELL_STEP, 235),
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
      '--app-section-title': 'rgb(44, 44, 44)', // the panel, `--app-bg-secondary`
      '--app-subband': 'rgb(61, 61, 61)',
      '--app-divider-dark': 'rgb(40, 40, 40)',
      '--app-divider-light': 'rgb(86, 86, 86)',
    },
  },
  {
    id: Theme.Light,
    name: 'settings.themes.light',
    splashImage: '/splash-light.jpg',
    cssVariables: {
      ...CELL_COLORS,
      // Darker than the light panels, so the active cell stands out the way a bright one does on dark.
      '--app-cell-active': grey(115),
      '--app-cell-selected': selectedCell(241 - STACK_CELL_STEP, 115),
      '--app-cell-stack': grey(241 - STACK_CELL_STEP), // from the cell, `--app-surface` 241
      '--app-cell-stack-frame': grey(241 - STACK_FRAME_STEP),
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
      '--app-section-title': 'rgb(241, 241, 241)', // one box with the content, `--app-surface`
      '--app-subband': 'rgb(232, 232, 232)',
      '--app-divider-dark': 'rgb(204, 204, 204)',
      '--app-divider-light': 'rgb(255, 255, 255)',
    },
  },
  {
    id: Theme.Grey,
    name: 'settings.themes.grey',
    splashImage: '/splash-grey.jpg',
    cssVariables: {
      ...CELL_COLORS,
      '--app-cell-active': grey(245),
      '--app-cell-selected': selectedCell(108 + STACK_CELL_STEP, 245),
      '--app-cell-stack': grey(108 + STACK_CELL_STEP), // from the cell, `--app-surface` 108
      '--app-cell-stack-frame': grey(108 + STACK_FRAME_STEP),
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
      '--app-section-title': 'rgb(108, 108, 108)', // one box with the content, `--app-surface`
      '--app-subband': 'rgb(100, 100, 100)',
      '--app-divider-dark': 'rgb(80, 80, 80)',
      '--app-divider-light': 'rgb(132, 132, 132)',
    },
  },
];

/** The theme of new installs (Plan item 106); existing settings keep the theme they saved. */
export const DEFAULT_THEME_ID = Theme.Graphite;
