export type ToastKind = 'info' | 'ok' | 'warn' | 'crit';
export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
  action?: { label: string; run: () => void };
}

let next = 1;
class Toasts {
  items = $state<Toast[]>([]);
  timers = new Map<number, ReturnType<typeof setTimeout>>();

  show(message: string, opts: { kind?: ToastKind; action?: Toast['action'] } = {}) {
    const t: Toast = { id: next++, kind: opts.kind ?? 'ok', message, action: opts.action };
    this.items = [...this.items, t].slice(-3);
    if (t.kind !== 'crit') this.timers.set(t.id, setTimeout(() => this.dismiss(t.id), 5000));
    return t.id;
  }
  error(message: string) {
    return this.show(message, { kind: 'crit' });
  }
  dismiss(id: number) {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    this.items = this.items.filter((t) => t.id !== id);
  }
}
export const toasts = new Toasts();
