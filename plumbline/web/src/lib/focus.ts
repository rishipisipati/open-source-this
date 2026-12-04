const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]):not([type=hidden]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export function focusables(root: HTMLElement): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => el.offsetParent !== null || el === document.activeElement);
}

/**
 * Traps Tab inside `node`, focuses `[data-autofocus]` (or the first focusable) on mount,
 * and returns focus to the previously focused element on destroy.
 */
export function trapFocus(node: HTMLElement) {
  const opener = document.activeElement as HTMLElement | null;
  queueMicrotask(() => {
    const auto = node.querySelector<HTMLElement>('[data-autofocus]');
    (auto ?? focusables(node)[0] ?? node).focus();
  });
  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Tab') return;
    const els = focusables(node);
    if (els.length === 0) {
      e.preventDefault();
      return;
    }
    const first = els[0];
    const last = els[els.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
  node.addEventListener('keydown', onKey);
  return {
    destroy() {
      node.removeEventListener('keydown', onKey);
      if (opener && document.contains(opener)) setTimeout(() => opener.focus(), 0);
    },
  };
}
