/** True when a key event happens in a text field (global single-key shortcuts must not fire). */
export function inTextField(e: Event): boolean {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  if (t.isContentEditable) return true;
  const tag = t.tagName;
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (tag === 'INPUT') {
    const type = (t as HTMLInputElement).type;
    return !['checkbox', 'radio', 'button', 'submit', 'reset', 'file'].includes(type);
  }
  return false;
}

export const isMod = (e: KeyboardEvent): boolean => e.metaKey || e.ctrlKey;

/** Screen-level key handlers; the newest registered runs first, returning true stops the chain. */
type Handler = (e: KeyboardEvent) => boolean;
const handlers: Handler[] = [];
export function onKeys(h: Handler): () => void {
  handlers.unshift(h);
  return () => {
    const i = handlers.indexOf(h);
    if (i >= 0) handlers.splice(i, 1);
  };
}
export function dispatchKeys(e: KeyboardEvent): boolean {
  for (const h of handlers) if (h(e)) return true;
  return false;
}

let announcer: HTMLElement | null = null;
/** Polite live-region announcement for screen readers. */
export function announce(msg: string): void {
  if (!announcer) announcer = document.getElementById('live-announcer');
  if (!announcer) return;
  announcer.textContent = '';
  setTimeout(() => {
    if (announcer) announcer.textContent = msg;
  }, 30);
}
