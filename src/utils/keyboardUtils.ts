import { KEYWORD_SET_SIZE } from './keywords';
import type { MenuCommand } from './menuBar';

export interface KeybindDefinition {
  action: string;
  description: string;
  /** Empty: bindable, but no key until the user sets one. */
  defaultCombo: string[];
  section: 'library' | 'view' | 'rating' | 'keywords' | 'panels' | 'editing' | 'lutStudio';
  /** The menu bar command the key runs (`useMenuBar`), so its menu entry shows the key. */
  command?: MenuCommand;
}

export interface KeybindSection {
  id: KeybindDefinition['section'];
  label: string;
}

export const KEYBIND_SECTIONS: KeybindSection[] = [
  { id: 'library', label: 'settings.keybinds.sections.library' },
  { id: 'editing', label: 'settings.keybinds.sections.editing' },
  { id: 'view', label: 'settings.keybinds.sections.view' },
  { id: 'rating', label: 'settings.keybinds.sections.rating' },
  { id: 'keywords', label: 'settings.keybinds.sections.keywords' },
  { id: 'panels', label: 'settings.keybinds.sections.panels' },
  { id: 'lutStudio', label: 'settings.keybinds.sections.lutStudio' },
];

export const KEYBIND_DEFINITIONS: KeybindDefinition[] = [
  {
    action: 'open_image',
    description: 'settings.keybinds.actions.open_image',
    defaultCombo: ['Enter'],
    section: 'library',
  },
  {
    action: 'show_library_grid',
    description: 'settings.keybinds.actions.show_library_grid',
    defaultCombo: ['KeyG'],
    section: 'library',
  },
  {
    // Lightroom Classic numbers its modules (decision 7); Library and Develop keep their keys.
    action: 'open_lut_studio',
    description: 'settings.keybinds.actions.open_lut_studio',
    defaultCombo: ['ctrl', 'alt', 'Digit3'],
    section: 'library',
  },
  {
    action: 'show_library_cull',
    description: 'settings.keybinds.actions.show_library_cull',
    defaultCombo: [],
    section: 'library',
    command: 'displayCull',
  },
  {
    action: 'show_library_list',
    description: 'settings.keybinds.actions.show_library_list',
    defaultCombo: [],
    section: 'library',
    command: 'displayList',
  },
  {
    action: 'copy_files',
    description: 'settings.keybinds.actions.copy_files',
    defaultCombo: ['ctrl', 'shift', 'KeyC'],
    section: 'library',
  },
  {
    action: 'paste_files',
    description: 'settings.keybinds.actions.paste_files',
    defaultCombo: ['ctrl', 'shift', 'KeyV'],
    section: 'library',
  },
  {
    action: 'import_photos',
    description: 'settings.keybinds.actions.import_photos',
    defaultCombo: ['ctrl', 'shift', 'KeyI'],
    section: 'library',
  },
  {
    action: 'copy_image_path',
    description: 'settings.keybinds.actions.copy_image_path',
    defaultCombo: ['ctrl', 'KeyL'],
    section: 'library',
  },
  {
    action: 'select_all',
    description: 'settings.keybinds.actions.select_all',
    defaultCombo: ['ctrl', 'KeyA'],
    section: 'library',
  },
  {
    action: 'deselect_all',
    description: 'settings.keybinds.actions.deselect_all',
    defaultCombo: ['ctrl', 'KeyD'],
    section: 'library',
  },
  {
    action: 'stack_selected',
    description: 'settings.keybinds.actions.stack_selected',
    defaultCombo: ['ctrl', 'KeyG'],
    section: 'library',
  },
  {
    action: 'toggle_stack',
    description: 'settings.keybinds.actions.toggle_stack',
    defaultCombo: ['alt', 'KeyS'],
    section: 'library',
  },
  {
    action: 'move_to_top_of_stack',
    description: 'settings.keybinds.actions.move_to_top_of_stack',
    defaultCombo: ['shift', 'KeyS'],
    section: 'library',
  },
  {
    action: 'delete_selected',
    description: 'settings.keybinds.actions.delete_selected',
    defaultCombo: ['Delete'],
    section: 'library',
  },
  {
    action: 'cull_remove',
    description: 'settings.keybinds.actions.cull_remove',
    defaultCombo: ['Backspace'],
    section: 'library',
  },
  {
    action: 'rename_photos',
    description: 'settings.keybinds.actions.rename_photos',
    defaultCombo: ['F2'],
    section: 'library',
  },
  {
    action: 'refine_photos',
    description: 'settings.keybinds.actions.refine_photos',
    defaultCombo: ['ctrl', 'alt', 'KeyR'],
    section: 'library',
  },
  {
    action: 'new_album',
    description: 'settings.keybinds.actions.new_album',
    defaultCombo: ['ctrl', 'KeyN'],
    section: 'library',
  },
  {
    // Lightroom Classic's B for the target collection; plain B is Show Original here.
    action: 'toggle_target_album',
    description: 'settings.keybinds.actions.toggle_target_album',
    defaultCombo: ['shift', 'KeyB'],
    section: 'library',
  },
  // Menu commands with Lightroom Classic's key where it is free here, else unbound (Plan item 101).
  {
    action: 'show_in_finder',
    description: 'settings.keybinds.actions.show_in_finder',
    defaultCombo: ['ctrl', 'KeyR'],
    section: 'library',
    command: 'showInFinder',
  },
  {
    action: 'unstack',
    description: 'settings.keybinds.actions.unstack',
    defaultCombo: ['ctrl', 'shift', 'KeyG'],
    section: 'library',
    command: 'unstack',
  },
  {
    action: 'stack_by_name',
    description: 'settings.keybinds.actions.stack_by_name',
    defaultCombo: [],
    section: 'library',
    command: 'stackByName',
  },
  {
    action: 'go_to_folder',
    description: 'settings.keybinds.actions.go_to_folder',
    defaultCombo: [],
    section: 'library',
    command: 'goToFolder',
  },
  {
    action: 'create_virtual_copy',
    description: 'settings.keybinds.actions.create_virtual_copy',
    defaultCombo: ['ctrl', 'Quote'],
    section: 'library',
    command: 'createVirtualCopy',
  },
  {
    action: 'delete_rejected',
    description: 'settings.keybinds.actions.delete_rejected',
    defaultCombo: [],
    section: 'library',
    command: 'deleteRejected',
  },
  // Pair culling (Plan item 157, decision 5): bindable, no default key.
  {
    action: 'keep_raw_only',
    description: 'settings.keybinds.actions.keep_raw_only',
    defaultCombo: [],
    section: 'library',
    command: 'keepRawOnly',
  },
  {
    action: 'keep_rendered_only',
    description: 'settings.keybinds.actions.keep_rendered_only',
    defaultCombo: [],
    section: 'library',
    command: 'keepRenderedOnly',
  },
  {
    // Lightroom Classic's Control+M and Control+H are Cmd+M and Cmd+H here (Minimize and Hide on macOS).
    action: 'panorama',
    description: 'settings.keybinds.actions.panorama',
    defaultCombo: [],
    section: 'library',
    command: 'panorama',
  },
  {
    action: 'hdr',
    description: 'settings.keybinds.actions.hdr',
    defaultCombo: [],
    section: 'library',
    command: 'hdr',
  },
  {
    action: 'focus_stack',
    description: 'settings.keybinds.actions.focus_stack',
    defaultCombo: [],
    section: 'library',
    command: 'focusStack',
  },
  {
    action: 'burst_denoise',
    description: 'settings.keybinds.actions.burst_denoise',
    defaultCombo: [],
    section: 'library',
    command: 'burstDenoise',
  },
  {
    action: 'long_exposure',
    description: 'settings.keybinds.actions.long_exposure',
    defaultCombo: [],
    section: 'library',
    command: 'longExposure',
  },
  {
    action: 'denoise',
    description: 'settings.keybinds.actions.denoise',
    defaultCombo: [],
    section: 'library',
    command: 'denoise',
  },
  {
    action: 'preview_prev',
    description: 'settings.keybinds.actions.preview_prev',
    defaultCombo: ['ArrowLeft'],
    section: 'library',
  },
  {
    action: 'preview_next',
    description: 'settings.keybinds.actions.preview_next',
    defaultCombo: ['ArrowRight'],
    section: 'library',
  },
  {
    action: 'zoom_in_step',
    description: 'settings.keybinds.actions.zoom_in_step',
    defaultCombo: ['ArrowUp'],
    section: 'view',
  },
  {
    action: 'zoom_out_step',
    description: 'settings.keybinds.actions.zoom_out_step',
    defaultCombo: ['ArrowDown'],
    section: 'view',
  },
  {
    action: 'cycle_zoom',
    description: 'settings.keybinds.actions.cycle_zoom',
    defaultCombo: ['Space'],
    section: 'view',
  },
  {
    action: 'zoom_in',
    description: 'settings.keybinds.actions.zoom_in',
    defaultCombo: ['ctrl', 'Equal'],
    section: 'view',
  },
  {
    action: 'zoom_out',
    description: 'settings.keybinds.actions.zoom_out',
    defaultCombo: ['ctrl', 'Minus'],
    section: 'view',
  },
  {
    action: 'zoom_fit',
    description: 'settings.keybinds.actions.zoom_fit',
    defaultCombo: ['ctrl', 'Digit0'],
    section: 'view',
  },
  {
    action: 'zoom_100',
    description: 'settings.keybinds.actions.zoom_100',
    defaultCombo: ['ctrl', 'Digit1'],
    section: 'view',
  },
  {
    action: 'toggle_fullscreen',
    description: 'settings.keybinds.actions.toggle_fullscreen',
    defaultCombo: ['KeyF'],
    section: 'view',
  },
  {
    action: 'cycle_lights_out',
    description: 'settings.keybinds.actions.cycle_lights_out',
    defaultCombo: ['KeyL'],
    section: 'view',
  },
  {
    action: 'cycle_lights_out_reverse',
    description: 'settings.keybinds.actions.cycle_lights_out_reverse',
    defaultCombo: ['shift', 'KeyL'],
    section: 'view',
  },
  {
    action: 'toggle_left_panel',
    description: 'settings.keybinds.actions.toggle_left_panel',
    defaultCombo: ['F7'],
    section: 'view',
    command: 'leftPanel',
  },
  {
    action: 'toggle_filmstrip',
    description: 'settings.keybinds.actions.toggle_filmstrip',
    defaultCombo: ['F6'],
    section: 'view',
    command: 'filmstrip',
  },
  {
    action: 'toggle_toolbar',
    description: 'settings.keybinds.actions.toggle_toolbar',
    defaultCombo: ['shift', 'KeyT'],
    section: 'view',
    command: 'toolbar',
  },
  {
    action: 'toggle_clipping',
    description: 'settings.keybinds.actions.toggle_clipping',
    defaultCombo: ['KeyJ'],
    section: 'view',
  },
  {
    action: 'toggle_focus_point',
    description: 'settings.keybinds.actions.toggle_focus_point',
    defaultCombo: [],
    section: 'view',
    command: 'focusPoint',
  },
  {
    action: 'show_original',
    description: 'settings.keybinds.actions.show_original',
    defaultCombo: ['KeyB'],
    section: 'view',
  },
  {
    action: 'toggle_compare',
    description: 'settings.keybinds.actions.toggle_compare',
    defaultCombo: ['KeyY'],
    section: 'view',
  },
  {
    action: 'compare_split_vertical',
    description: 'settings.keybinds.actions.compare_split_vertical',
    defaultCombo: ['shift', 'KeyY'],
    section: 'view',
  },
  {
    action: 'compare_split_horizontal',
    description: 'settings.keybinds.actions.compare_split_horizontal',
    defaultCombo: ['alt', 'KeyY'],
    section: 'view',
  },
  { action: 'rate_0', description: 'settings.keybinds.actions.rate_0', defaultCombo: ['Digit0'], section: 'rating' },
  { action: 'rate_1', description: 'settings.keybinds.actions.rate_1', defaultCombo: ['Digit1'], section: 'rating' },
  { action: 'rate_2', description: 'settings.keybinds.actions.rate_2', defaultCombo: ['Digit2'], section: 'rating' },
  { action: 'rate_3', description: 'settings.keybinds.actions.rate_3', defaultCombo: ['Digit3'], section: 'rating' },
  { action: 'rate_4', description: 'settings.keybinds.actions.rate_4', defaultCombo: ['Digit4'], section: 'rating' },
  { action: 'rate_5', description: 'settings.keybinds.actions.rate_5', defaultCombo: ['Digit5'], section: 'rating' },
  {
    action: 'flag_rejected',
    description: 'settings.keybinds.actions.flag_rejected',
    defaultCombo: ['KeyX'],
    section: 'rating',
  },
  {
    action: 'flag_selected',
    description: 'settings.keybinds.actions.flag_selected',
    defaultCombo: ['shift', 'KeyP'],
    section: 'rating',
  },
  {
    action: 'flag_deferred',
    description: 'settings.keybinds.actions.flag_deferred',
    defaultCombo: ['shift', 'KeyD'],
    section: 'rating',
  },
  {
    action: 'flag_unflagged',
    description: 'settings.keybinds.actions.flag_unflagged',
    defaultCombo: ['KeyU'],
    section: 'rating',
  },
  {
    action: 'color_label_none',
    description: 'settings.keybinds.actions.color_label_none',
    defaultCombo: ['shift', 'Digit0'],
    section: 'rating',
  },
  {
    action: 'color_label_red',
    description: 'settings.keybinds.actions.color_label_red',
    defaultCombo: ['shift', 'Digit1'],
    section: 'rating',
  },
  {
    action: 'color_label_yellow',
    description: 'settings.keybinds.actions.color_label_yellow',
    defaultCombo: ['shift', 'Digit2'],
    section: 'rating',
  },
  {
    action: 'color_label_green',
    description: 'settings.keybinds.actions.color_label_green',
    defaultCombo: ['shift', 'Digit3'],
    section: 'rating',
  },
  {
    action: 'color_label_blue',
    description: 'settings.keybinds.actions.color_label_blue',
    defaultCombo: ['shift', 'Digit4'],
    section: 'rating',
  },
  {
    action: 'color_label_purple',
    description: 'settings.keybinds.actions.color_label_purple',
    defaultCombo: ['shift', 'Digit5'],
    section: 'rating',
  },
  ...Array.from({ length: KEYWORD_SET_SIZE }, (_, index): KeybindDefinition => ({
    action: `apply_keyword_${index + 1}`,
    description: `settings.keybinds.actions.apply_keyword_${index + 1}`,
    defaultCombo: ['alt', `Digit${index + 1}`],
    section: 'keywords',
  })),
  {
    action: 'next_keyword_set',
    description: 'settings.keybinds.actions.next_keyword_set',
    defaultCombo: ['alt', 'Digit0'],
    section: 'keywords',
  },
  {
    action: 'toggle_adjustments',
    description: 'settings.keybinds.actions.toggle_adjustments',
    defaultCombo: ['KeyD'],
    section: 'panels',
  },
  {
    action: 'toggle_crop_panel',
    description: 'settings.keybinds.actions.toggle_crop_panel',
    defaultCombo: ['KeyR'],
    section: 'panels',
  },
  {
    action: 'toggle_masks',
    description: 'settings.keybinds.actions.toggle_masks',
    defaultCombo: ['KeyM'],
    section: 'panels',
  },
  {
    action: 'toggle_mask_overlay',
    description: 'settings.keybinds.actions.toggle_mask_overlay',
    defaultCombo: ['KeyO'],
    section: 'view',
  },
  {
    action: 'toggle_ai',
    description: 'settings.keybinds.actions.toggle_ai',
    defaultCombo: ['KeyK'],
    section: 'panels',
  },
  {
    action: 'toggle_presets',
    description: 'settings.keybinds.actions.toggle_presets',
    defaultCombo: ['KeyP'],
    section: 'panels',
  },
  {
    action: 'toggle_profiles',
    description: 'settings.keybinds.actions.toggle_profiles',
    defaultCombo: [],
    section: 'panels',
  },
  {
    action: 'toggle_luts',
    description: 'settings.keybinds.actions.toggle_luts',
    defaultCombo: [],
    section: 'panels',
  },
  {
    action: 'toggle_history',
    description: 'settings.keybinds.actions.toggle_history',
    defaultCombo: ['KeyH'],
    section: 'panels',
  },
  {
    action: 'toggle_metadata',
    description: 'settings.keybinds.actions.toggle_metadata',
    defaultCombo: ['KeyI'],
    section: 'panels',
  },
  {
    action: 'toggle_analytics',
    description: 'settings.keybinds.actions.toggle_analytics',
    defaultCombo: ['KeyA'],
    section: 'panels',
  },
  {
    action: 'toggle_export',
    description: 'settings.keybinds.actions.toggle_export',
    defaultCombo: ['KeyE'],
    section: 'panels',
  },
  {
    action: 'toggle_tagging',
    description: 'settings.keybinds.actions.toggle_tagging',
    defaultCombo: ['ctrl', 'KeyK'],
    section: 'panels',
    command: 'taggingPanel',
  },
  {
    action: 'toggle_library_exif',
    description: 'settings.keybinds.actions.toggle_library_exif',
    defaultCombo: ['KeyT'],
    section: 'library',
  },
  {
    action: 'open_settings',
    description: 'settings.keybinds.actions.open_settings',
    defaultCombo: ['ctrl', 'Comma'],
    section: 'library',
  },
  {
    action: 'show_keyboard_shortcuts',
    description: 'settings.keybinds.actions.show_keyboard_shortcuts',
    defaultCombo: ['ctrl', 'Slash'],
    section: 'library',
    command: 'keyboardShortcuts',
  },
  {
    action: 'focus_search',
    description: 'settings.keybinds.actions.focus_search',
    defaultCombo: ['ctrl', 'KeyF'],
    section: 'library',
  },
  {
    action: 'toggle_metadata_filter',
    description: 'settings.keybinds.actions.toggle_metadata_filter',
    defaultCombo: ['Backslash'],
    section: 'library',
  },
  { action: 'undo', description: 'settings.keybinds.actions.undo', defaultCombo: ['ctrl', 'KeyZ'], section: 'editing' },
  { action: 'redo', description: 'settings.keybinds.actions.redo', defaultCombo: ['ctrl', 'KeyY'], section: 'editing' },
  {
    action: 'copy_adjustments',
    description: 'settings.keybinds.actions.copy_adjustments',
    defaultCombo: ['ctrl', 'KeyC'],
    section: 'editing',
  },
  {
    action: 'paste_adjustments',
    description: 'settings.keybinds.actions.paste_adjustments',
    defaultCombo: ['ctrl', 'KeyV'],
    section: 'editing',
  },
  {
    action: 'toggle_auto_sync',
    description: 'settings.keybinds.actions.toggle_auto_sync',
    defaultCombo: ['ctrl', 'shift', 'alt', 'KeyA'],
    section: 'editing',
  },
  {
    action: 'reset_adjustments',
    description: 'settings.keybinds.actions.reset_adjustments',
    defaultCombo: ['ctrl', 'shift', 'KeyR'],
    section: 'editing',
  },
  {
    action: 'clear_history',
    description: 'settings.keybinds.actions.clear_history',
    defaultCombo: [],
    section: 'editing',
  },
  {
    action: 'auto_adjust',
    description: 'settings.keybinds.actions.auto_adjust',
    defaultCombo: ['ctrl', 'KeyU'],
    section: 'editing',
    command: 'autoAdjust',
  },
  {
    action: 'toggle_black_and_white',
    description: 'settings.keybinds.actions.toggle_black_and_white',
    defaultCombo: ['KeyV'],
    section: 'editing',
  },
  {
    action: 'rotate_left',
    description: 'settings.keybinds.actions.rotate_left',
    defaultCombo: ['ctrl', 'BracketLeft'],
    section: 'editing',
  },
  {
    action: 'rotate_right',
    description: 'settings.keybinds.actions.rotate_right',
    defaultCombo: ['ctrl', 'BracketRight'],
    section: 'editing',
  },
  {
    action: 'toggle_crop',
    description: 'settings.keybinds.actions.toggle_crop',
    defaultCombo: ['KeyS'],
    section: 'editing',
  },
  {
    action: 'auto_straighten',
    description: 'settings.keybinds.actions.auto_straighten',
    defaultCombo: ['ctrl', 'shift', 'KeyS'],
    section: 'editing',
  },
  {
    action: 'brush_size_up',
    description: 'settings.keybinds.actions.brush_size_up',
    defaultCombo: ['BracketRight'],
    section: 'editing',
  },
  {
    action: 'brush_size_down',
    description: 'settings.keybinds.actions.brush_size_down',
    defaultCombo: ['BracketLeft'],
    section: 'editing',
  },
  // LUT Studio's File menu (Plan item 140); Cmd+N is New Album, so New has no key until the user sets one.
  {
    action: 'lut_studio_new',
    description: 'settings.keybinds.actions.lut_studio_new',
    defaultCombo: [],
    section: 'lutStudio',
    command: 'lutStudioNew',
  },
  {
    action: 'lut_studio_open',
    description: 'settings.keybinds.actions.lut_studio_open',
    defaultCombo: ['ctrl', 'KeyO'],
    section: 'lutStudio',
    command: 'lutStudioOpen',
  },
  {
    action: 'lut_studio_save',
    description: 'settings.keybinds.actions.lut_studio_save',
    defaultCombo: ['ctrl', 'KeyS'],
    section: 'lutStudio',
    command: 'lutStudioSave',
  },
  {
    action: 'lut_studio_save_as',
    description: 'settings.keybinds.actions.lut_studio_save_as',
    defaultCombo: [],
    section: 'lutStudio',
    command: 'lutStudioSaveAs',
  },
  {
    action: 'lut_studio_export',
    description: 'settings.keybinds.actions.lut_studio_export',
    defaultCombo: ['ctrl', 'shift', 'KeyE'],
    section: 'lutStudio',
    command: 'lutStudioExport',
  },
  // LUT Studio's point tools, while a points layer is selected. Develop's Presets, Analytics and Masks
  // panels have the same keys; they never run in the same module (`keybindModules`).
  {
    action: 'lut_studio_pick_colour',
    description: 'settings.keybinds.actions.lut_studio_pick_colour',
    defaultCombo: ['KeyP'],
    section: 'lutStudio',
  },
  {
    action: 'lut_studio_show_area',
    description: 'settings.keybinds.actions.lut_studio_show_area',
    defaultCombo: ['KeyA'],
    section: 'lutStudio',
  },
  {
    action: 'lut_studio_hide_markers',
    description: 'settings.keybinds.actions.lut_studio_hide_markers',
    defaultCombo: ['KeyM'],
    section: 'lutStudio',
  },
];

/** Keys of the other sections that LUT Studio runs too: its own Undo, Redo and Delete, the keys that leave it
 *  for the Library or Develop (`useKeyboardShortcuts`), and the keys every module shares. */
/**
 * Lightroom Classic's colour label keys, 6 red to 9 blue (purple has none): a preset in Settings → Keyboard (Plan
 * item 155); the default keys stay Shift+1…5.
 */
export const LRC_COLOR_LABEL_KEYS: Record<string, string[]> = {
  color_label_red: ['Digit6'],
  color_label_yellow: ['Digit7'],
  color_label_green: ['Digit8'],
  color_label_blue: ['Digit9'],
};

export const LUT_STUDIO_REROUTED_ACTIONS = new Set([
  'undo',
  'redo',
  'delete_selected',
  'cull_remove',
  'show_library_grid',
  'open_image',
]);
export const LUT_STUDIO_SHARED_ACTIONS = new Set(['open_settings', 'show_keyboard_shortcuts']);

/** Where a key runs: LUT Studio, or the Library and Develop. */
export type KeybindModules = 'lutStudio' | 'libraryAndDevelop';

/** The modules a key runs in. Two keys clash only when they share a combo and a module. */
export function keybindModules(definition: KeybindDefinition): KeybindModules[] {
  if (definition.section === 'lutStudio') return ['lutStudio'];
  const isInLutStudio =
    LUT_STUDIO_REROUTED_ACTIONS.has(definition.action) || LUT_STUDIO_SHARED_ACTIONS.has(definition.action);
  return isInLutStudio ? ['lutStudio', 'libraryAndDevelop'] : ['libraryAndDevelop'];
}

const symMap: Record<string, string> = {
  Space: 'Space',
  Backspace: '⌫',
  Enter: 'Enter',
  Delete: 'Delete',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  BracketLeft: '[',
  BracketRight: ']',
  Minus: '-',
  Equal: '+',
  Comma: ',',
  Period: '.',
  Slash: '/',
  Semicolon: ';',
  Quote: "'",
  Backquote: '`',
  Backslash: '\\',
  Tab: 'Tab',
  Escape: 'Esc',
  PageUp: 'Page Up',
  PageDown: 'Page Down',
  Home: 'Home',
  End: 'End',
  Insert: 'Insert',
  NumpadAdd: 'Numpad +',
  NumpadMultiply: 'Numpad *',
  NumpadDivide: 'Numpad /',
  NumpadSubtract: 'Numpad -',
  NumpadDecimal: 'Numpad .',
  NumpadComma: 'Numpad ,',
  NumpadEnter: 'Numpad Enter',
  NumpadEqual: 'Numpad =',
  CapsLock: 'Caps Lock',
  PrintScreen: 'PrtSc',
};

/** The user's combo for a shortcut, or its default when none is set; empty when the user cleared it. */
export function getEffectiveCombo(definition: KeybindDefinition, keybinds?: Record<string, string[]>): string[] {
  return keybinds?.[definition.action] ?? definition.defaultCombo;
}

/** The keybind action that runs a menu bar command, if it has one. */
export const findCommandKeybind = (command: MenuCommand) =>
  KEYBIND_DEFINITIONS.find((definition) => definition.command === command)?.action;

const NON_TEXT_INPUT_TYPES = new Set(['checkbox', 'radio', 'range', 'button', 'submit', 'reset', 'color', 'file']);

/** Whether keys sent to `target` are typed into a text field rather than meant as shortcuts. */
export const isTextEntryTarget = (target: EventTarget | null) =>
  target instanceof HTMLTextAreaElement ||
  (target instanceof HTMLInputElement && !NON_TEXT_INPUT_TYPES.has(target.type));

/** Whether Ctrl or Cmd is held, as tracked from key events by the editor canvas. */
export const isCtrlKeyDown = () => (window as Window & { ctrlKeyDown?: boolean }).ctrlKeyDown === true;

// Canonical identifiers keep stored shortcuts compatible while the symbol
// comes from the active keyboard layout rather than a physical QWERTY key.
const punctuationCodes: Record<string, string> = {
  '[': 'BracketLeft',
  ']': 'BracketRight',
  '-': 'Minus',
  '=': 'Equal',
  ',': 'Comma',
  '.': 'Period',
  '/': 'Slash',
  ';': 'Semicolon',
  "'": 'Quote',
  '`': 'Backquote',
  '\\': 'Backslash',
};

export function normalizeCombo(event: KeyboardEvent, osPlatform?: string): string[] {
  if (event.isComposing || event.key === 'Dead' || event.key === 'Process') return [];
  const isMacDelete = osPlatform === 'macos' && event.code === 'Backspace' && (event.ctrlKey || event.metaKey);
  const parts: string[] = [];
  if ((event.ctrlKey || event.metaKey) && !isMacDelete) parts.push('ctrl');
  if (event.shiftKey) parts.push('shift');
  if (event.altKey) parts.push('alt');
  let code = isMacDelete ? 'Delete' : event.code;
  if (event.key && /^[a-zA-Z]$/.test(event.key)) {
    code = `Key${event.key.toUpperCase()}`;
  } else if (/^Numpad[0-9]$/.test(code)) {
    code = `Digit${code.slice(-1)}`;
  } else if (code === 'NumpadAdd') {
    code = 'Equal';
  } else if (code === 'NumpadSubtract') {
    code = 'Minus';
  } else if (
    !code.startsWith('Numpad') &&
    // Keep the physical number row for ratings on layouts (e.g. French AZERTY)
    // whose unshifted digit keys type punctuation.
    !(/^Digit[0-9]$/.test(code) && !event.ctrlKey && !event.metaKey && !event.altKey) &&
    punctuationCodes[event.key]
  ) {
    code = punctuationCodes[event.key];
  }
  if (isValidShortcutKey(code)) {
    parts.push(code);
  }
  return parts;
}

export function codeToDisplayLabel(code: string): string | null {
  if (/^Key[A-Z]$/.test(code) || /^Digit[0-9]$/.test(code)) {
    return code[code.length - 1].toUpperCase();
  }
  if (/^Numpad[0-9]$/.test(code)) {
    return `Numpad ${code.slice(-1)}`;
  }
  return symMap[code] ?? null;
}

export function isValidShortcutKey(code: string): boolean {
  if (code.startsWith('Key') || code.startsWith('Digit')) return true;
  if (code.startsWith('F') && /^\d+$/.test(code.slice(1))) return true;
  if (/^Numpad[0-9]$/.test(code)) return true;
  return code in symMap;
}

export function formatKeyCode(key: string, osPlatform: string): string {
  if (key === 'ctrl') return osPlatform === 'macos' ? '⌘' : 'Ctrl';
  if (key === 'shift') return 'Shift';
  if (key === 'alt') return osPlatform === 'macos' ? '⌥' : 'Alt';
  if (key === 'Delete' && osPlatform === 'macos') return 'Delete / ⌘+⌫';
  const label = codeToDisplayLabel(key);
  return label || key;
}

/** A keybind action's bound combo as shown beside it, e.g. `Ctrl+Shift+I` (or `⌘⇧I`-style on macOS). */
export function formatActionCombo(
  actionId: string,
  keybinds: Record<string, string[]> | undefined,
  osPlatform: string,
): string {
  const definition = KEYBIND_DEFINITIONS.find((item) => item.action === actionId);
  if (!definition) return '';
  return getEffectiveCombo(definition, keybinds)
    .map((key) => formatKeyCode(key, osPlatform))
    .join(osPlatform === 'macos' ? '' : '+');
}

export function arraysEqual(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}
