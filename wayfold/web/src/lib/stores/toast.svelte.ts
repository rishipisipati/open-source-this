export type ToastKind = 'success' | 'info' | 'warn' | 'error';
export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
  action?: { label: string; run: () => void };
}

let seq = 0;
class Toasts {
  items = $state<Toast[]>([]);
  push(kind: ToastKind, message: string, action?: Toast['action']): number {
    const id = ++seq;
    this.items = [...this.items, { id, kind, message, action }].slice(-3);
    if (kind !== 'error') setTimeout(() => this.dismiss(id), 5000);
    return id;
  }
  success = (m: string, a?: Toast['action']) => this.push('success', m, a);
  info = (m: string, a?: Toast['action']) => this.push('info', m, a);
  warn = (m: string, a?: Toast['action']) => this.push('warn', m, a);
  error = (m: string, a?: Toast['action']) => this.push('error', m, a);
  dismiss(id: number) {
    this.items = this.items.filter((t) => t.id !== id);
  }
}
export const toasts = new Toasts();
