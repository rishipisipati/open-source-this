/**
 * Roving-row keyboard grid for interactive tables (flows F0.4): one Tab stop, j/k and ↑/↓ move,
 * Home/End, Enter/o open, x toggles selection, → / ← move between explainable cells, e explains.
 */
export interface GridOptions {
  onopen?: (row: HTMLElement) => void;
  ontoggle?: (row: HTMLElement) => void;
}

export function grid(node: HTMLElement, opts: GridOptions = {}) {
  let o = opts;
  const rows = () => [...node.querySelectorAll<HTMLElement>('tbody tr[data-row]')];
  function ensureStop() {
    const rs = rows();
    if (rs.length && !rs.some((r) => r.tabIndex === 0)) {
      rs.forEach((r, i) => (r.tabIndex = i === 0 ? 0 : -1));
    }
  }
  function focusRow(r: HTMLElement | undefined) {
    if (!r) return;
    rows().forEach((x) => (x.tabIndex = -1));
    r.tabIndex = 0;
    r.focus();
    r.scrollIntoView({ block: 'nearest' });
  }
  function onkey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    const row = t.closest<HTMLElement>('tr[data-row]');
    if (!row || e.metaKey || e.ctrlKey || e.altKey) return;
    const rs = rows();
    const i = rs.indexOf(row);
    const cells = [...row.querySelectorAll<HTMLElement>('.explainable, a[href]')];
    switch (e.key) {
      case 'j':
      case 'ArrowDown':
        e.preventDefault();
        focusRow(rs[Math.min(rs.length - 1, i + 1)]);
        break;
      case 'k':
      case 'ArrowUp':
        e.preventDefault();
        focusRow(rs[Math.max(0, i - 1)]);
        break;
      case 'Home':
        if (t !== row) return;
        e.preventDefault();
        focusRow(rs[0]);
        break;
      case 'End':
        if (t !== row) return;
        e.preventDefault();
        focusRow(rs[rs.length - 1]);
        break;
      case 'Enter':
      case 'o':
        if (t !== row) return;
        e.preventDefault();
        o.onopen?.(row);
        break;
      case 'x':
        e.preventDefault();
        o.ontoggle?.(row);
        break;
      case 'ArrowRight': {
        e.preventDefault();
        const ci = cells.indexOf(t);
        cells[Math.min(cells.length - 1, ci + 1)]?.focus();
        break;
      }
      case 'ArrowLeft': {
        e.preventDefault();
        const ci = cells.indexOf(t);
        if (ci <= 0) row.focus();
        else cells[ci - 1]?.focus();
        break;
      }
      case 'e':
        if (t === row) {
          e.preventDefault();
          (row.querySelector<HTMLElement>('[data-primary] .explainable') ?? cells.find((c) => c.classList.contains('explainable')))?.click();
        }
        break;
    }
  }
  function onfocusin(e: FocusEvent) {
    const row = (e.target as HTMLElement).closest<HTMLElement>('tr[data-row]');
    if (row) {
      rows().forEach((x) => (x.tabIndex = -1));
      row.tabIndex = 0;
    }
  }
  const mo = new MutationObserver(ensureStop);
  mo.observe(node, { childList: true, subtree: true });
  ensureStop();
  node.addEventListener('keydown', onkey);
  node.addEventListener('focusin', onfocusin);
  return {
    update(n: GridOptions) {
      o = n;
    },
    destroy() {
      mo.disconnect();
      node.removeEventListener('keydown', onkey);
      node.removeEventListener('focusin', onfocusin);
    },
  };
}
