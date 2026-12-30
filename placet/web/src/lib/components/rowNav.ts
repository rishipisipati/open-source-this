/**
 * Roving-tabindex keyboard navigation for table rows (`tr[data-row]`).
 * Up/Down (and j/k) move focus, Home/End jump, Enter calls onEnter(index).
 */
export function rowNav(node: HTMLElement, opts: { onEnter: (i: number) => void; onFocus?: (i: number) => void }) {
  let o = opts;
  const rows = () => Array.from(node.querySelectorAll<HTMLElement>('tr[data-row]'));
  // After rows change (load, sort, filter) and focus is not on a row, Tab lands on the first row.
  function ensureOne() {
    const r = rows();
    if (!r.length || r.some((x) => x === document.activeElement)) return;
    r.forEach((x, i) => (x.tabIndex = i === 0 ? 0 : -1));
  }
  function focusRow(i: number) {
    const r = rows();
    const t = r[Math.max(0, Math.min(r.length - 1, i))];
    if (!t) return;
    r.forEach((x) => (x.tabIndex = -1));
    t.tabIndex = 0;
    t.focus();
    o.onFocus?.(r.indexOf(t));
  }
  function onkeydown(e: KeyboardEvent) {
    const r = rows();
    const i = r.indexOf(e.target as HTMLElement);
    if (i < 0) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === 'ArrowDown' || e.key === 'j') { e.preventDefault(); focusRow(i + 1); }
    else if (e.key === 'ArrowUp' || e.key === 'k') { e.preventDefault(); focusRow(i - 1); }
    else if (e.key === 'Home') { e.preventDefault(); focusRow(0); }
    else if (e.key === 'End') { e.preventDefault(); focusRow(r.length - 1); }
    else if (e.key === 'Enter') { e.preventDefault(); o.onEnter(i); }
  }
  function onfocusin(e: FocusEvent) {
    const r = rows();
    const i = r.indexOf(e.target as HTMLElement);
    if (i >= 0) {
      r.forEach((x) => (x.tabIndex = -1));
      r[i]!.tabIndex = 0;
      o.onFocus?.(i);
    }
  }
  const mo = new MutationObserver(ensureOne);
  mo.observe(node, { childList: true, subtree: true });
  ensureOne();
  node.addEventListener('keydown', onkeydown);
  node.addEventListener('focusin', onfocusin);
  return {
    update(n: typeof opts) { o = n; },
    destroy() {
      mo.disconnect();
      node.removeEventListener('keydown', onkeydown);
      node.removeEventListener('focusin', onfocusin);
    },
  };
}

/** True when a keyboard shortcut should be ignored because the user is typing. */
export function isTyping(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  return t.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName);
}
