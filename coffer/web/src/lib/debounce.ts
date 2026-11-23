/**
 * Debounced, cancellable async runner for live previews: each `run` aborts the in-flight request
 * and waits `ms` before calling. Results from superseded calls are dropped.
 */
export class Debounced<A extends unknown[]> {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private ctrl: AbortController | null = null;
  constructor(
    private readonly fn: (signal: AbortSignal, ...args: A) => Promise<void>,
    private readonly ms = 150,
  ) {}

  run(...args: A): void {
    this.cancel();
    this.timer = setTimeout(() => {
      this.timer = null;
      const ctrl = new AbortController();
      this.ctrl = ctrl;
      void this.fn(ctrl.signal, ...args).finally(() => {
        if (this.ctrl === ctrl) this.ctrl = null;
      });
    }, this.ms);
  }

  cancel(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    this.ctrl?.abort();
    this.ctrl = null;
  }
}
