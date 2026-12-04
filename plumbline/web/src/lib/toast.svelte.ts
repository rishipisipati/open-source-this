export type ToastKind = 'success' | 'info' | 'warning' | 'error';
export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
  action?: { label: string; run: () => void };
}
let seq = 0;
class Toasts {
  items = $state<Toast[]>([]);
  push(kind: ToastKind, message: string, action?: Toast['action'], ms = 5000): number {
    const id = ++seq;
    this.items = [...this.items, { id, kind, message, action }].slice(-3);
    if (kind !== 'error') setTimeout(() => this.dismiss(id), ms);
    return id;
  }
  dismiss(id: number) {
    this.items = this.items.filter((t) => t.id !== id);
  }
}
export const toasts = new Toasts();
export const toast = {
  success: (m: string, a?: Toast['action']) => toasts.push('success', m, a),
  info: (m: string, a?: Toast['action']) => toasts.push('info', m, a),
  warning: (m: string, a?: Toast['action']) => toasts.push('warning', m, a, 8000),
  error: (m: string, a?: Toast['action']) => toasts.push('error', m, a),
};
