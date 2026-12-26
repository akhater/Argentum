export interface KeybindDefinition {
  action: string;
  description: string;
  defaultCombo: string[];
  macDefaultCombo?: string[];
  section: 'library' | 'view' | 'rating' | 'panels' | 'editing' | 'sliderKeys';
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
  { id: 'panels', label: 'settings.keybinds.sections.panels' },
  { id: 'sliderKeys', label: 'ag:sliderKeysSection' },
];

export const KEYBIND_DEFINITIONS: KeybindDefinition[] = [
  {
    action: 'open_image',
    description: 'settings.keybinds.actions.open_image',
    defaultCombo: ['Enter'],
    section: 'library',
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
    action: 'delete_selected',
    description: 'settings.keybinds.actions.delete_selected',
    defaultCombo: ['Delete'],
    section: 'library',
  },
  {
    action: 'delete_rejected',
    description: 'settings.keybinds.actions.delete_rejected',
    defaultCombo: ['ctrl', 'Backspace'],
    macDefaultCombo: ['alt', 'Delete'],
    section: 'library',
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
    action: 'show_original',
    description: 'settings.keybinds.actions.show_original',
    defaultCombo: ['KeyB'],
    section: 'view',
  },
  // Argentum: the camera's focus points over the photo (argentum/focusSwitch.ts).
  {
    action: 'toggle_focus_points',
    description: 'ag:keyFocusPoints',
    defaultCombo: ['shift', 'KeyF'],
    section: 'view',
  },
  // Argentum: the selected mask's red overlay, O as in Lightroom (argentum/maskOverlay.ts).
  {
    action: 'toggle_mask_overlay',
    description: 'ag:keyMaskOverlay',
    defaultCombo: ['KeyO'],
    section: 'view',
  },
  { action: 'rate_0', description: 'settings.keybinds.actions.rate_0', defaultCombo: ['Digit0'], section: 'rating' },
  { action: 'rate_1', description: 'settings.keybinds.actions.rate_1', defaultCombo: ['Digit1'], section: 'rating' },
  { action: 'rate_2', description: 'settings.keybinds.actions.rate_2', defaultCombo: ['Digit2'], section: 'rating' },
  { action: 'rate_3', description: 'settings.keybinds.actions.rate_3', defaultCombo: ['Digit3'], section: 'rating' },
  { action: 'rate_4', description: 'settings.keybinds.actions.rate_4', defaultCombo: ['Digit4'], section: 'rating' },
  { action: 'rate_5', description: 'settings.keybinds.actions.rate_5', defaultCombo: ['Digit5'], section: 'rating' },
  {
    action: 'toggle_pick',
    description: 'settings.keybinds.actions.toggle_pick',
    defaultCombo: ['shift', 'KeyP'],
    section: 'rating',
  },
  {
    action: 'toggle_reject',
    description: 'settings.keybinds.actions.toggle_reject',
    defaultCombo: ['KeyX'],
    section: 'rating',
  },
  {
    action: 'unflag',
    description: 'settings.keybinds.actions.unflag',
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
  {
    action: 'toggle_adjustments',
    description: 'settings.keybinds.actions.toggle_adjustments',
    defaultCombo: ['KeyD'],
    section: 'panels',
  },
  {
    action: 'edit_page_basic',
    description: 'ag:editPageKeyBasic',
    defaultCombo: ['alt', 'Digit1'],
    section: 'panels',
  },
  {
    action: 'edit_page_color',
    description: 'ag:editPageKeyColor',
    defaultCombo: ['alt', 'Digit2'],
    section: 'panels',
  },
  {
    action: 'edit_page_detail',
    description: 'ag:editPageKeyDetail',
    defaultCombo: ['alt', 'Digit3'],
    section: 'panels',
  },
  {
    action: 'edit_page_effects',
    description: 'ag:editPageKeyEffects',
    defaultCombo: ['alt', 'Digit4'],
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
    action: 'toggle_metadata',
    description: 'settings.keybinds.actions.toggle_metadata',
    defaultCombo: ['KeyI'],
    section: 'panels',
  },
  {
    action: 'toggle_folder_tree',
    description: 'settings.keybinds.actions.toggle_folder_tree',
    defaultCombo: ['KeyL'],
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
    action: 'toggle_left_panel',
    description: 'settings.keybinds.actions.toggle_left_panel',
    defaultCombo: ['ctrl', 'shift', 'KeyB'],
    section: 'panels',
  },
  {
    action: 'toggle_right_panel',
    description: 'settings.keybinds.actions.toggle_right_panel',
    defaultCombo: ['ctrl', 'KeyB'],
    section: 'panels',
  },
  {
    action: 'toggle_bottom_panel',
    description: 'settings.keybinds.actions.toggle_bottom_panel',
    defaultCombo: ['ctrl', 'KeyJ'],
    section: 'panels',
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
    action: 'focus_search',
    description: 'settings.keybinds.actions.focus_search',
    defaultCombo: ['ctrl', 'KeyF'],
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
    action: 'rotate_left',
    description: 'settings.keybinds.actions.rotate_left',
    defaultCombo: ['BracketLeft'],
    section: 'editing',
  },
  {
    action: 'rotate_right',
    description: 'settings.keybinds.actions.rotate_right',
    defaultCombo: ['BracketRight'],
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
    defaultCombo: ['shift', 'KeyS'],
    section: 'editing',
  },
  {
    action: 'brush_size_up',
    description: 'settings.keybinds.actions.brush_size_up',
    defaultCombo: ['ctrl', 'ArrowUp'],
    section: 'editing',
  },
  {
    action: 'brush_size_down',
    description: 'settings.keybinds.actions.brush_size_down',
    defaultCombo: ['ctrl', 'ArrowDown'],
    section: 'editing',
  },
  {
    action: 'toggle_slider_keys',
    description: 'ag:toggle_slider_keys',
    defaultCombo: ['shift', 'KeyK'],
    section: 'editing',
  },
  {
    action: 'slider_key_exposure',
    description: 'ag:slider_key_exposure',
    defaultCombo: ['KeyE'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_contrast',
    description: 'ag:slider_key_contrast',
    defaultCombo: ['KeyC'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_highlights',
    description: 'ag:slider_key_highlights',
    defaultCombo: ['KeyH'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_shadows',
    description: 'ag:slider_key_shadows',
    defaultCombo: ['KeyS'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_whites',
    description: 'ag:slider_key_whites',
    defaultCombo: ['KeyW'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_blacks',
    description: 'ag:slider_key_blacks',
    defaultCombo: ['KeyB'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_temp',
    description: 'ag:slider_key_temp',
    defaultCombo: ['KeyT'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_tint',
    description: 'ag:slider_key_tint',
    defaultCombo: ['KeyG'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_structure',
    description: 'ag:slider_key_structure',
    defaultCombo: ['KeyX'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_clarity',
    description: 'ag:slider_key_clarity',
    defaultCombo: ['KeyL'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_dehaze',
    description: 'ag:slider_key_dehaze',
    defaultCombo: ['KeyD'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_vibrance',
    description: 'ag:slider_key_vibrance',
    defaultCombo: ['KeyV'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_saturation',
    description: 'ag:slider_key_saturation',
    defaultCombo: ['KeyA'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_muted_colours',
    description: 'ag:slider_key_muted_colours',
    defaultCombo: ['KeyN'],
    section: 'sliderKeys',
  },
  {
    action: 'slider_key_vivid_colours',
    description: 'ag:slider_key_vivid_colours',
    defaultCombo: ['KeyJ'],
    section: 'sliderKeys',
  },
];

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

export function getDefaultCombo(def: KeybindDefinition, osPlatform?: string): string[] {
  return (osPlatform === 'macos' && def.macDefaultCombo) || def.defaultCombo;
}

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

// RapidRAW 8e84c0aa3: src/utils/keyboardUtils.ts `plusCombo`, `comboCandidates`.
// "+" sits on a different key per layout: Shift+= on US, its own key (BracketRight) on German, the
// Minus key on Nordic layouts, so its combo alone missed Ctrl+"+" (and on Nordic read it as Ctrl+-).
// A press that types "+" is also tried as the "=" key without Shift, which is how the zoom-in
// shortcut is stored, before the combo of the key itself.
const plusCombo = (combo: string[]) => [...combo.slice(0, -1).filter((part) => part !== 'shift'), 'Equal'];

/** The combos a key press may mean, the most likely first. */
export function comboCandidates(event: KeyboardEvent, osPlatform?: string): string[][] {
  const combo = normalizeCombo(event, osPlatform);
  if (event.key !== '+' || combo.length === 0) return combo.length ? [combo] : [];
  const plus = plusCombo(combo);
  return plus.join('+') === combo.join('+') ? [combo] : [plus, combo];
}

function codeToDisplayLabel(code: string): string | null {
  if (/^Key[A-Z]$/.test(code) || /^Digit[0-9]$/.test(code)) {
    return code[code.length - 1].toUpperCase();
  }
  if (/^Numpad[0-9]$/.test(code)) {
    return `Numpad ${code.slice(-1)}`;
  }
  return symMap[code] ?? null;
}

function isValidShortcutKey(code: string): boolean {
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

/**
 * The keys of the shortcuts, with the user's own over the defaults: key combination to action. The
 * window's shortcuts read the commands' (useKeyboardShortcuts); Slider Keys' letters are a layer
 * of their own, read first and only while the mode is on, from `keyMap(..., 'sliderKeys')`. Left
 * out of the commands' map, they take no letter from the commands that have it.
 */
export function keyMap(
  userKeybinds: Record<string, string[]> | undefined,
  osPlatform?: string,
  layer: 'commands' | 'sliderKeys' = 'commands',
): Map<string, string> {
  const combos = new Map<string, string>();
  for (const def of KEYBIND_DEFINITIONS) {
    if ((def.section === 'sliderKeys') !== (layer === 'sliderKeys')) continue;
    const user = userKeybinds?.[def.action];
    const effective = user && user.length > 0 ? user : getDefaultCombo(def, osPlatform);
    if (effective) combos.set(effective.join('+'), def.action);
  }
  return combos;
}

/** The action of `layer` a key press is bound to. */
export function actionOfKey(
  event: KeyboardEvent,
  userKeybinds: Record<string, string[]> | undefined,
  osPlatform?: string,
  layer: 'commands' | 'sliderKeys' = 'commands',
): string | undefined {
  const combos = keyMap(userKeybinds, osPlatform, layer);
  return comboCandidates(event, osPlatform)
    .map((combo) => combos.get(combo.join('+')))
    .find((found) => found !== undefined);
}
