import type { ColorToken } from './api/types';

export const COLOR_TOKENS: ColorToken[] = ['code-1', 'code-2', 'code-3', 'code-4', 'code-5', 'code-6', 'code-7', 'code-8', 'code-9', 'code-10'];
export const COLOR_NAMES: Record<ColorToken, string> = {
  'code-1': 'Blue', 'code-2': 'Orange', 'code-3': 'Green', 'code-4': 'Yellow', 'code-5': 'Purple',
  'code-6': 'Pink', 'code-7': 'Teal', 'code-8': 'Lime', 'code-9': 'Tan', 'code-10': 'Grey',
};
/** Inline style for `.h-code` / `.h-code-outline`: the token's CSS variable. */
export function cvar(t: string): string {
  return `--c: var(--u-${t})`;
}

/** Hotkey string ("S", "Shift+1") of a keyboard event, or null when it can't be a code hotkey. */
export function hotkeyOf(e: KeyboardEvent): string | null {
  if (e.ctrlKey || e.metaKey || e.altKey) return null;
  let k: string | null = null;
  if (/^Key[A-Z]$/.test(e.code)) k = e.code.slice(3);
  else if (/^Digit[0-9]$/.test(e.code)) k = e.code.slice(5);
  if (!k) return null;
  return e.shiftKey ? `Shift+${k}` : k;
}
export const RESERVED_KEYS = ['J', 'K', 'L'];
