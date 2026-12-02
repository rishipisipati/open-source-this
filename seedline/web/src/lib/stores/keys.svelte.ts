// Keyboard layer stack. Screens/modals register maps; the top-most layer that handles a key wins.
// Key names: lowercase key, with "shift+", "alt+", "mod+" (Cmd or Ctrl) prefixes, e.g. "j", "shift+x", "alt+arrowup", "mod+enter".
import { navigate, type RouteName } from './router.svelte';

export type KeyHandler = (e: KeyboardEvent) => void | boolean;
interface Layer {
  id: number;
  map: () => Record<string, KeyHandler>;
  modal: boolean;
}

const layers: Layer[] = [];
let layerSeq = 0;
export const chord = $state({ pending: false });
let chordTimer: ReturnType<typeof setTimeout> | undefined;

const CHORDS: Record<string, RouteName> = { o: 'overview', r: 'requests', u: 'rules', c: 'creators', m: 'outreach' };
/** Keys that still fire while focus is in a text field. */
const WHILE_TYPING = new Set(['escape', 'mod+enter', 'mod+s', 'alt+arrowup', 'alt+arrowdown', 'f2']);
/** Enter/Space on these elements keep their native activation. */
const NATIVE_ACTIVATE = 'button, a[href], summary, select, [role="button"], [role="radio"], [role="checkbox"], [role="option"], [role="tab"]';

export function keyName(e: KeyboardEvent): string {
  let k = e.key.toLowerCase();
  if (k === ' ') k = 'space';
  const parts: string[] = [];
  if (e.metaKey || e.ctrlKey) parts.push('mod');
  if (e.altKey) parts.push('alt');
  if (e.shiftKey && k.length > 1) parts.push('shift');
  if (e.shiftKey && k.length === 1 && /[a-z]/.test(k)) parts.push('shift');
  parts.push(k);
  return parts.join('+');
}

export function isTyping(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  if (el.isContentEditable) return true;
  const tag = el.tagName;
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (tag === 'INPUT') {
    const type = (el as HTMLInputElement).type;
    return !['checkbox', 'radio', 'button', 'submit'].includes(type);
  }
  return false;
}

/** Register a layer for the lifetime of the calling component. `modal` blocks layers beneath it. */
export function useKeys(map: () => Record<string, KeyHandler>, opts: { modal?: boolean } = {}): void {
  $effect(() => {
    const layer: Layer = { id: ++layerSeq, map, modal: !!opts.modal };
    layers.push(layer);
    return () => {
      const i = layers.findIndex((l) => l.id === layer.id);
      if (i >= 0) layers.splice(i, 1);
    };
  });
}

export function hasModal(): boolean {
  return layers.some((l) => l.modal);
}

export function onGlobalKeydown(e: KeyboardEvent): void {
  if (e.defaultPrevented) return;
  const name = keyName(e);
  const typing = isTyping(e.target);
  if (typing && !WHILE_TYPING.has(name)) return;
  if ((name === 'enter' || name === 'space') && e.target instanceof Element && e.target.closest(NATIVE_ACTIVATE)) return;

  if (chord.pending) {
    clearTimeout(chordTimer);
    chord.pending = false;
    const dest = CHORDS[name];
    if (dest && !hasModal()) {
      e.preventDefault();
      navigate(dest);
      return;
    }
  }

  for (let i = layers.length - 1; i >= 0; i--) {
    const layer = layers[i]!;
    const handler = layer.map()[name];
    if (handler) {
      const result = handler(e);
      if (result !== false) {
        e.preventDefault();
        return;
      }
    }
    if (layer.modal) return;
  }

  if (name === 'g' && !typing) {
    chord.pending = true;
    chordTimer = setTimeout(() => (chord.pending = false), 1000);
  }
}
