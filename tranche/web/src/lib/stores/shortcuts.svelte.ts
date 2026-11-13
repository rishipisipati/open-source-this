/** Page-scoped single-key shortcuts (`n`, `f`, `v`, `[`, `]`, `x`…), registered by the active screen. */
type Handler = (e: KeyboardEvent) => void;

class Shortcuts {
  private stack: Map<string, Handler>[] = [];

  /** Call from a component's init; returns a disposer for `$effect` cleanup. */
  register(map: Record<string, Handler>): () => void {
    const m = new Map(Object.entries(map));
    this.stack.push(m);
    return () => {
      this.stack = this.stack.filter((x) => x !== m);
    };
  }

  handle(key: string, e: KeyboardEvent): boolean {
    for (let i = this.stack.length - 1; i >= 0; i--) {
      const h = this.stack[i]?.get(key);
      if (h) {
        h(e);
        return true;
      }
    }
    return false;
  }
}

export const shortcuts = new Shortcuts();

export function isEditable(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  if (el.isContentEditable) return true;
  const tag = el.tagName;
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (tag === 'INPUT') {
    const t = (el as HTMLInputElement).type;
    return !['checkbox', 'radio', 'button', 'submit', 'range'].includes(t);
  }
  return false;
}

export const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
export const modKey = isMac ? '⌘' : 'Ctrl\u2009';
