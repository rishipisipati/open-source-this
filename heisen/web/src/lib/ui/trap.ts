// Focus trap + Esc for dialogs. Returns focus to the element focused before opening.
const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export function trap(node: HTMLElement, opts: { onclose: () => void; returnTo?: HTMLElement | null }) {
  const previous = opts.returnTo ?? (document.activeElement as HTMLElement | null);
  let onclose = opts.onclose;
  queueMicrotask(() => {
    const auto =
      node.querySelector<HTMLElement>('[data-autofocus]') ?? node.querySelector<HTMLElement>(FOCUSABLE);
    (auto ?? node).focus();
  });
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    if (e.key !== 'Tab') return;
    const items = [...node.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.offsetParent !== null);
    if (items.length === 0) return;
    const first = items[0];
    const last = items[items.length - 1];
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
    update(o: { onclose: () => void }) {
      onclose = o.onclose;
    },
    destroy() {
      node.removeEventListener('keydown', onKey);
      if (previous && document.contains(previous)) previous.focus();
    },
  };
}
