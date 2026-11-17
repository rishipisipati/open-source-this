export interface Toast {
  id: number;
  message: string;
  kind: 'info' | 'error';
  undo?: () => void;
}

class Toasts {
  queue = $state<Toast[]>([]);
  current = $derived(this.queue[0] ?? null);
}
export const toasts = new Toasts();
let seq = 0;
let timer: ReturnType<typeof setTimeout> | null = null;

function schedule(): void {
  if (timer) clearTimeout(timer);
  timer = null;
  const t = toasts.queue[0];
  if (t && t.kind !== 'error') timer = setTimeout(() => dismiss(t.id), 5000);
}

export function toast(message: string, opts: { kind?: 'info' | 'error'; undo?: () => void } = {}): void {
  toasts.queue.push({ id: ++seq, message, kind: opts.kind ?? 'info', undo: opts.undo });
  if (toasts.queue.length === 1) schedule();
}

export function dismiss(id: number): void {
  const wasFirst = toasts.queue[0]?.id === id;
  toasts.queue = toasts.queue.filter((t) => t.id !== id);
  if (wasFirst) schedule();
}
