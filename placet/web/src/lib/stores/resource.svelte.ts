import { reason } from '../api/client';

/**
 * Small async-resource helper giving every screen the same four states:
 * loading (first load), error, success (data), and empty is decided by the screen.
 */
export class Resource<T> {
  data = $state<T | null>(null);
  error = $state<string | null>(null);
  loading = $state(false);
  private seq = 0;

  constructor(private fetcher: () => Promise<T>) {}

  async load(): Promise<void> {
    const my = ++this.seq;
    this.loading = true;
    this.error = null;
    try {
      const d = await this.fetcher();
      if (my === this.seq) this.data = d;
    } catch (e) {
      if (my === this.seq) this.error = reason(e);
    } finally {
      if (my === this.seq) this.loading = false;
    }
  }
  set(d: T) {
    this.data = d;
  }
}
