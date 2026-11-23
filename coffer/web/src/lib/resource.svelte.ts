import { ApiError, isAbort } from './api/client';

/** Loading / error / ready state for one API read, aborting the previous load on reload. */
export class Resource<T> {
  status = $state<'idle' | 'loading' | 'ready' | 'error'>('idle');
  data = $state.raw<T | null>(null);
  error = $state.raw<ApiError | null>(null);
  private ctrl: AbortController | null = null;

  async load(fn: (signal: AbortSignal) => Promise<T>, opts: { quiet?: boolean } = {}): Promise<void> {
    this.ctrl?.abort();
    const ctrl = new AbortController();
    this.ctrl = ctrl;
    if (!opts.quiet || this.status !== 'ready') this.status = 'loading';
    try {
      const d = await fn(ctrl.signal);
      if (ctrl.signal.aborted) return;
      this.data = d;
      this.error = null;
      this.status = 'ready';
    } catch (e) {
      if (isAbort(e) || ctrl.signal.aborted) return;
      this.error = e instanceof ApiError ? e : new ApiError(0, null, e instanceof Error ? e.message : 'Request failed');
      this.status = 'error';
    }
  }

  set(d: T): void {
    this.data = d;
    this.status = 'ready';
  }

  abort(): void {
    this.ctrl?.abort();
  }
}
