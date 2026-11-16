export type ToastKind = 'success' | 'error' | 'info' | 'warn';
export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
  action?: { label: string; run: () => void };
}

let seq = 0;
class Toasts {
  items = $state<Toast[]>([]);
  timers = new Map<number, ReturnType<typeof setTimeout>>();

  push(kind: ToastKind, message: string, action?: Toast['action']) {
    const t: Toast = { id: ++seq, kind, message, action };
    this.items = [...this.items, t].slice(-3);
    if (kind !== 'error') this.arm(t.id);
    return t.id;
  }
  success(m: string, action?: Toast['action']) {
    return this.push('success', m, action);
  }
  error(m: string, action?: Toast['action']) {
    return this.push('error', m, action);
  }
  info(m: string, action?: Toast['action']) {
    return this.push('info', m, action);
  }
  arm(id: number) {
    this.timers.set(id, setTimeout(() => this.dismiss(id), 5000));
  }
  pause(id: number) {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
  }
  resume(id: number) {
    const t = this.items.find((x) => x.id === id);
    if (t && t.kind !== 'error' && !this.timers.has(id)) this.arm(id);
  }
  dismiss(id: number) {
    this.pause(id);
    this.items = this.items.filter((x) => x.id !== id);
  }
}
export const toasts = new Toasts();
