/** Overlay helpers: portal to <body>, focus trap, inert background with a stack count. */

export function portal(node: HTMLElement): { destroy(): void } {
  document.body.appendChild(node);
  return {
    destroy() {
      node.remove();
    },
  };
}

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"]), [contenteditable="true"]';

export function focusables(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.offsetParent !== null || el === document.activeElement);
}

export function trapFocus(node: HTMLElement): { destroy(): void } {
  function onkey(e: KeyboardEvent) {
    if (e.key !== 'Tab') return;
    const f = focusables(node);
    if (f.length === 0) {
      e.preventDefault();
      return;
    }
    const first = f[0] as HTMLElement;
    const last = f[f.length - 1] as HTMLElement;
    if (e.shiftKey && (document.activeElement === first || !node.contains(document.activeElement))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
  node.addEventListener('keydown', onkey);
  return { destroy: () => node.removeEventListener('keydown', onkey) };
}

let inertCount = 0;
/** Make the app shell inert while a modal overlay is open. */
export function holdInert(): () => void {
  const app = document.getElementById('app');
  inertCount++;
  app?.setAttribute('inert', '');
  let released = false;
  return () => {
    if (released) return;
    released = true;
    inertCount = Math.max(0, inertCount - 1);
    if (inertCount === 0) app?.removeAttribute('inert');
  };
}
