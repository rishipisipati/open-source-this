const SEL =
  'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export function focusables(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(SEL)].filter((el) => el.offsetParent !== null || el === document.activeElement);
}

/** Svelte action: trap Tab inside node, focus initial element, restore focus on destroy. */
export function trap(node: HTMLElement, opts: { initial?: string } = {}) {
  const prev = document.activeElement as HTMLElement | null;
  queueMicrotask(() => {
    const target = (opts.initial && node.querySelector<HTMLElement>(opts.initial)) || focusables(node)[0] || node;
    target.focus();
  });
  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Tab') return;
    const f = focusables(node);
    if (!f.length) {
      e.preventDefault();
      return;
    }
    const first = f[0]!;
    const last = f[f.length - 1]!;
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
      if (prev && document.contains(prev)) setTimeout(() => prev.focus(), 0);
    },
  };
}
