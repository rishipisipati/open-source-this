const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** Svelte action: trap Tab inside node, Esc calls onEscape, restore focus on destroy. */
export function focustrap(node: HTMLElement, onEscape: () => void) {
  const previous = document.activeElement as HTMLElement | null;
  let escape = onEscape;
  const items = () => Array.from(node.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => el.offsetParent !== null || el === document.activeElement);
  queueMicrotask(() => {
    const target = node.querySelector<HTMLElement>('[data-autofocus]') ?? items()[0] ?? node;
    target.focus();
  });
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      e.preventDefault();
      escape();
      return;
    }
    if (e.key !== 'Tab') return;
    const list = items();
    if (list.length === 0) {
      e.preventDefault();
      return;
    }
    const first = list[0] as HTMLElement;
    const last = list[list.length - 1] as HTMLElement;
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
  node.addEventListener('keydown', onkeydown);
  return {
    update(fn: () => void) {
      escape = fn;
    },
    destroy() {
      node.removeEventListener('keydown', onkeydown);
      if (previous && document.contains(previous)) previous.focus();
    },
  };
}
