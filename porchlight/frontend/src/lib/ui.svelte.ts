import type { Reservation } from './types';

export interface DrawerState {
  mode: 'new' | 'edit';
  id?: string;
  prefill?: Partial<Reservation>;
}

class Ui {
  drawer = $state<DrawerState | null>(null);
  selected = $state<string | null>(null);
  help = $state(false);

  openNew(prefill: Partial<Reservation> = {}) {
    this.drawer = { mode: 'new', prefill };
  }
  openEdit(id: string) {
    this.selected = id;
    this.drawer = { mode: 'edit', id };
  }
  close() {
    this.drawer = null;
  }
}

export const ui = new Ui();

/** True when the keyboard event originated in a text-entry element. */
export function typing(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  return t.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName);
}
