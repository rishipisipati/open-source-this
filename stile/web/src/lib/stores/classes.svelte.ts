import { api, unwrap, reason } from '../api/client';
import type { ClassSummary } from '../api/types';

const KEY = 'stile.class';

/** Teacher's classes and the selected one, shared by Class live and Skills report (remembered per browser). */
class Classes {
  list = $state<ClassSummary[]>([]);
  selected = $state<number | null>(null);
  error = $state<string | null>(null);
  loaded = $state(false);
  private pending: Promise<void> | null = null;

  load(): Promise<void> {
    if (this.loaded && !this.error) return Promise.resolve();
    this.pending ??= this.fetch().finally(() => (this.pending = null));
    return this.pending;
  }
  private async fetch() {
    this.error = null;
    try {
      this.list = await unwrap(api.GET('/api/classes'));
      let saved: number | null = null;
      try {
        saved = Number(localStorage.getItem(KEY)) || null;
      } catch {
        /* storage unavailable */
      }
      const keep = this.list.find((c) => c.id === (this.selected ?? saved));
      this.selected = keep?.id ?? this.list[0]?.id ?? null;
      this.loaded = true;
    } catch (e) {
      this.error = reason(e);
    }
  }
  select(id: number) {
    this.selected = id;
    try {
      localStorage.setItem(KEY, String(id));
    } catch {
      /* storage unavailable */
    }
  }
  get current(): ClassSummary | undefined {
    return this.list.find((c) => c.id === this.selected);
  }
}
export const classes = new Classes();
