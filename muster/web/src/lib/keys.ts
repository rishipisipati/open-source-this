import { isTypingTarget } from './format';
import { layers } from './stores/layers.svelte';

/** g-prefix state shared by the shell and the screens so `g a` never also acknowledges. */
let gAt = 0;
const handled = new WeakSet<Event>();

export function markHandled(e: Event) {
  handled.add(e);
}
export function setGPending(v: boolean) {
  gAt = v ? Date.now() : 0;
}
export function gPending() {
  return Date.now() - gAt < 1000;
}

/** true when a screen-level single-key shortcut must not run */
export function pageKeysBlocked(e: KeyboardEvent): boolean {
  return (
    handled.has(e) ||
    e.defaultPrevented ||
    isTypingTarget(e) ||
    layers.modalOpen ||
    e.metaKey ||
    e.ctrlKey ||
    e.altKey ||
    e.key === 'g' ||
    gPending()
  );
}
