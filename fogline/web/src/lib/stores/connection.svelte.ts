import { api, unwrap, type S } from '../api/client';

/** Shared connection state: the nav dot, Live's chip and Setup's status read it. */
class ConnectionStore {
  value = $state<S['Connection'] | null>(null);
  private timer: ReturnType<typeof setInterval> | null = null;
  private period = 0;

  set(c: S['Connection']) {
    this.value = c;
  }
  async refresh() {
    try {
      this.value = await unwrap(api.GET('/api/setup/connection'));
    } catch {
      /* keep the last known value; screens show their own errors */
    }
  }
  /** Poll at `ms`; 0 stops polling (Live drives the value from its stream). */
  poll(ms: number) {
    if (ms === this.period) return;
    this.period = ms;
    if (this.timer) clearInterval(this.timer);
    this.timer = null;
    if (ms > 0) {
      void this.refresh();
      this.timer = setInterval(() => void this.refresh(), ms);
    }
  }
}

export const connection = new ConnectionStore();
