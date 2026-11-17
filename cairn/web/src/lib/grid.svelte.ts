/**
 * Roving-tabindex row navigation for role="grid" tables.
 * Rows carry data-row={index}; j/↓ next, k/↑ prev, Home/End, Enter opens.
 */
export class RowNav {
  active = $state(0);
  container: HTMLElement | null = null;
  constructor(
    private count: () => number,
    private open: (i: number) => void,
  ) {}

  focusRow(i: number): void {
    const n = this.count();
    if (n === 0) return;
    this.active = Math.max(0, Math.min(n - 1, i));
    this.container?.querySelector<HTMLElement>(`[data-row="${this.active}"]`)?.focus();
  }

  /** keydown on a row (or anywhere inside the grid body). */
  onkeydown = (e: KeyboardEvent): void => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const t = e.target as HTMLElement;
    const onRow = t.dataset.row !== undefined;
    switch (e.key) {
      case 'j':
      case 'ArrowDown':
        e.preventDefault();
        this.focusRow(this.active + 1);
        break;
      case 'k':
      case 'ArrowUp':
        e.preventDefault();
        this.focusRow(this.active - 1);
        break;
      case 'Home':
        e.preventDefault();
        this.focusRow(0);
        break;
      case 'End':
        e.preventDefault();
        this.focusRow(this.count() - 1);
        break;
      case 'Enter':
        if (onRow) {
          e.preventDefault();
          this.open(this.active);
        }
        break;
    }
  };

  /** Page-level j/k when focus is outside the grid: move into it. */
  enterFromPage(e: KeyboardEvent): boolean {
    if (e.key !== 'j' && e.key !== 'k') return false;
    if (this.container?.contains(document.activeElement)) return false;
    e.preventDefault();
    this.focusRow(this.active);
    return true;
  }
}
