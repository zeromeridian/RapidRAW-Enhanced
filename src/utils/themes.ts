import { Theme } from '../components/ui/AppProperties';

export interface ThemeProps {
  cssVariables: any;
  id: Theme;
  name: string;
  splashImage: string;
}

const grey = (level: number) => `rgb(${level}, ${level}, ${level})`;

/**
 * A theme's thumbnail cell colours (`ThumbnailCell.tsx`), as grey levels after Lightroom Classic (owner,
 * 2027-01-01: few shades, nothing but a thin line between cells). `cell` is every photo's cell and the empty
 * area around the cells, `stack` the clearly darker cell of a stacked photo, `line` the line between cells,
 * `stackEnd` that line after a stack's last cell, a subtle step beyond both cell greys (owner, 2027-01-01).
 * `active` stands out most (Plan item 113; brighter than LrC's 196 on dark themes, owner 2026-12-15). The
 * selected cell lies midway between it and the nearer of the two others, so it is apart from all three.
 */
const cellColors = ({
  cell,
  stack,
  line,
  stackEnd,
  active,
}: Record<'cell' | 'stack' | 'line' | 'stackEnd' | 'active', number>) => {
  const nearest = Math.abs(active - cell) < Math.abs(active - stack) ? cell : stack;
  return {
    '--app-cell': grey(cell),
    '--app-cell-stack': grey(stack),
    '--app-cell-line': grey(line),
    '--app-cell-stack-end': grey(stackEnd),
    '--app-cell-active': grey(active),
    '--app-cell-active-text': grey(active > 127 ? 0 : 255),
    '--app-cell-selected': grey(Math.round((nearest + active) / 2)),
    '--app-cell-rejected': 'rgb(0 0 0 / 0.6)',
  };
};

export const THEMES: Array<ThemeProps> = [
  {
    id: Theme.Dark,
    name: 'settings.themes.dark',
    splashImage: '/splash-dark.jpg',
    // Separation by grey levels as in Graphite, about halfway to it but still dark (Plan item 175, owner
    // 2026-12-29). Labels at 178 keep 4.5:1 on the controls' 68.
    cssVariables: {
      ...cellColors({ cell: 48, stack: 20, line: 8, stackEnd: 96, active: 235 }),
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
      // The cell is Lightroom Classic's measured filmstrip ground (95).
      ...cellColors({ cell: 95, stack: 54, line: 36, stackEnd: 140, active: 235 }),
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
      // The active cell is darker than the light panels, standing out the way a bright one does on dark.
      ...cellColors({ cell: 241, stack: 196, line: 172, stackEnd: 120, active: 115 }),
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
      ...cellColors({ cell: 108, stack: 62, line: 42, stackEnd: 152, active: 245 }),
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
