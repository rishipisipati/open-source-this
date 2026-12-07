// Global keyboard layer. Screens register their own keys; global keys (g x, ?, t, /) live in App.

export type KeyHandler = (e: KeyboardEvent) => boolean | void;
const stack: KeyHandler[] = [];

/** Register a screen-level handler; returns the unregister function (use in $effect). */
export function onKeys(h: KeyHandler): () => void {
  stack.push(h);
  return () => {
    const i = stack.indexOf(h);
    if (i >= 0) stack.splice(i, 1);
  };
}

export function isTyping(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  const tag = t.tagName;
  if (tag === 'TEXTAREA' || tag === 'SELECT' || t.isContentEditable) return true;
  if (tag === 'INPUT') {
    const type = (t as HTMLInputElement).type;
    return !['checkbox', 'radio', 'range', 'button', 'submit'].includes(type);
  }
  return false;
}

/** Dispatch to screen handlers, newest first. Returns true when handled. */
export function dispatchScreenKeys(e: KeyboardEvent): boolean {
  for (let i = stack.length - 1; i >= 0; i--) {
    if (stack[i](e) === true) return true;
  }
  return false;
}

/** True when a modal surface (drawer, modal, sheet) is open: screen keys pause. */
export function overlayOpen(): boolean {
  return document.querySelector('[aria-modal="true"]') !== null;
}
