export type ToastKind = 'success' | 'info' | 'warn' | 'error';
export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
  action?: { label: string; run: () => void };
}

export const toasts = $state<Toast[]>([]);
let seq = 0;
const timers = new Map<number, ReturnType<typeof setTimeout>>();

export function toast(message: string, kind: ToastKind = 'success', action?: Toast['action']): number {
  const id = ++seq;
  toasts.push({ id, kind, message, action });
  while (toasts.length > 3) dismiss(toasts[0]!.id);
  if (kind !== 'error') {
    timers.set(id, setTimeout(() => dismiss(id), action ? 8000 : 5000));
  }
  return id;
}

export function dismiss(id: number): void {
  const t = timers.get(id);
  if (t) clearTimeout(t);
  timers.delete(id);
  const i = toasts.findIndex((x) => x.id === id);
  if (i >= 0) toasts.splice(i, 1);
}
