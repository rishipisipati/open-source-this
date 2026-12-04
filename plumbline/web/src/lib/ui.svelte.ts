import { untrack } from 'svelte';

/** Shared UI state: open overlays (to mute page shortcuts) and a polite live region. */
class Ui {
  overlays = $state(0);
  message = $state('');
  assertive = $state('');
  shortcutsOpen = $state(false);
}
export const ui = new Ui();

export function pushOverlay(): () => void {
  // untrack: callers run this inside $effect; reading `overlays` there would make the
  // effect depend on the counter it writes and loop forever.
  untrack(() => ui.overlays++);
  let done = false;
  return () => {
    if (!done) untrack(() => ui.overlays--);
    done = true;
  };
}

let clearTimer: ReturnType<typeof setTimeout> | undefined;
export function announce(msg: string, assertive = false): void {
  // Clear then set so repeated messages are re-read.
  if (assertive) ui.assertive = '';
  else ui.message = '';
  queueMicrotask(() => {
    if (assertive) ui.assertive = msg;
    else ui.message = msg;
  });
  clearTimeout(clearTimer);
  clearTimer = setTimeout(() => {
    ui.message = '';
    ui.assertive = '';
  }, 6000);
}

/** True when the key event comes from a text-entry control (shortcuts must stay off). */
export function isTyping(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  if (t.isContentEditable) return true;
  if (t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement) return true;
  if (t instanceof HTMLInputElement) {
    return !['checkbox', 'radio', 'button', 'submit', 'range'].includes(t.type);
  }
  return false;
}

/** Page shortcut gate: no overlay open, not typing, no ctrl/meta/alt. */
export function pageKey(e: KeyboardEvent): boolean {
  return !e.defaultPrevented && ui.overlays === 0 && !isTyping(e) && !e.ctrlKey && !e.metaKey && !e.altKey;
}

export const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);
export const modKey = isMac ? '⌘' : 'Ctrl';

export function prefersReducedMotion(): boolean {
  return typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}
