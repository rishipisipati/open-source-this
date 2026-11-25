import { api, unwrap } from '../api/client';
import type { Matter } from '../api/types';

// Active matter (one per deployment in the UI; the API resolves it server-side).
class ActiveMatter {
  value = $state<Matter | null>(null);
  private started = false;
  load() {
    if (this.started) return;
    this.started = true;
    unwrap(api.GET('/api/matter'))
      .then((m) => (this.value = m))
      .catch(() => (this.started = false));
  }
  get generated(): boolean {
    return this.value?.corpus_kind === 'generated';
  }
}
export const matter = new ActiveMatter();

/** Shortcut sheet visibility (opened with `?`). */
class Sheet {
  open = $state(false);
}
export const sheet = new Sheet();
