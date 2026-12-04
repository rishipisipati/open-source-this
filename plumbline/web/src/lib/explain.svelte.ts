import type { ExplainTrace } from './api/client';

class ExplainState {
  open = $state(false);
  trace = $state<ExplainTrace | null>(null);
  estimated = $state(false);
  loading = $state(false);
  error = $state(false);
  private loader: (() => Promise<ExplainTrace>) | null = null;

  show(trace: ExplainTrace, estimated = false) {
    this.loader = null;
    this.trace = trace;
    this.estimated = estimated;
    this.loading = false;
    this.error = false;
    this.open = true;
  }
  /** Open the panel and load the trace lazily (skeleton while loading, retry on error). */
  load(loader: () => Promise<ExplainTrace>) {
    this.loader = loader;
    this.trace = null;
    this.open = true;
    void this.retry();
  }
  async retry() {
    if (!this.loader) return;
    const l = this.loader;
    this.loading = true;
    this.error = false;
    try {
      const t = await l();
      if (this.loader === l) this.trace = t;
    } catch {
      if (this.loader === l) this.error = true;
    } finally {
      if (this.loader === l) this.loading = false;
    }
  }
  close() {
    this.open = false;
  }
}
export const explain = new ExplainState();
