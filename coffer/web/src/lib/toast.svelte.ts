export interface Toast {
  id: number;
  message: string;
  kind: 'status' | 'error';
  action?: { label: string; run: () => void | Promise<void> };
}

class Toasts {
  items = $state<Toast[]>([]);
  private seq = 0;

  show(message: string, opts: { kind?: 'status' | 'error'; action?: Toast['action'] } = {}): number {
    const id = ++this.seq;
    const t: Toast = { id, message, kind: opts.kind ?? 'status', ...(opts.action ? { action: opts.action } : {}) };
    this.items = [...this.items, t].slice(-3);
    if (t.kind === 'status') setTimeout(() => this.dismiss(id), 5000);
    return id;
  }
  error(message: string): number {
    return this.show(message, { kind: 'error' });
  }
  dismiss(id: number): void {
    this.items = this.items.filter((t) => t.id !== id);
  }
}

export const toasts = new Toasts();
