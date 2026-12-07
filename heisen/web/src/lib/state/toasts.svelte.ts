export interface Toast {
  id: number;
  message: string;
  kind: 'info' | 'error';
  undo?: () => void | Promise<void>;
}

class Toasts {
  items = $state<Toast[]>([]);
  private seq = 0;

  push(message: string, opts: { kind?: 'info' | 'error'; undo?: Toast['undo'] } = {}): void {
    const t: Toast = { id: ++this.seq, message, kind: opts.kind ?? 'info', undo: opts.undo };
    this.items = [...this.items.slice(-3), t];
    if (t.kind !== 'error') setTimeout(() => this.dismiss(t.id), 5000);
  }
  error(message: string): void {
    this.push(message, { kind: 'error' });
  }
  dismiss(id: number): void {
    this.items = this.items.filter((t) => t.id !== id);
  }
}

export const toasts = new Toasts();
