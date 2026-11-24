// Keyboard shortcut plumbing shared by the shell (App.svelte) and screens.
// App owns the "g then <key>" chord; screens must not act on the second key of a chord.
import { isTyping } from './components/rowNav';

export const chord = { pending: false };
/** Events App.svelte consumed (route chord); screens skip them whatever the listener order. */
export const consumed = new WeakSet<Event>();

/** True when a single-key screen shortcut may run for this event. */
export function shortcutOk(e: KeyboardEvent): boolean {
  if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return false;
  if (chord.pending || consumed.has(e)) return false;
  if (isTyping(e)) return false;
  if (document.querySelector('[aria-modal="true"]')) return false;
  return true;
}

/** Focus is on something that handles Space/Enter itself (buttons, links, radios, fields). */
export function onControl(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  return isTyping(e) || !!t.closest('button, a[href], [role="radio"], [role="button"], summary, [role="row"], tr[data-row]');
}
