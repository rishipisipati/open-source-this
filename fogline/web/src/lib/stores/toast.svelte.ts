export type ToastKind = 'success' | 'info' | 'warn' | 'error';
export interface Toast {
  id: number;
  kind: ToastKind;
  text: string;
  action?: { label: string; run: () => void };
}

let seq = 0;
class Toasts {
  items = $state<Toast[]>([]);
  show(kind: ToastKind, text: string, action?: Toast['action']) {
    const t: Toast = { id: ++seq, kind, text, action };
    this.items = [...this.items, t].slice(-3);
    if (kind !== 'error') setTimeout(() => this.dismiss(t.id), 5000);
    return t.id;
  }
  dismiss(id: number) {
    this.items = this.items.filter((t) => t.id !== id);
  }
}
export const toasts = new Toasts();
