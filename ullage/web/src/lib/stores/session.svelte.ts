import { api, unwrap } from '../api/client';
import type { SimClock, User } from '../api/types';

class Session {
  user = $state<User | null>(null);
  /** 'unknown' until /api/auth/me resolves on boot. */
  status = $state<'unknown' | 'signed-in' | 'signed-out'>('unknown');
  clock = $state<SimClock | null>(null);
  /** Bumped whenever sim state changes (step/reset/delivery) so screens can refetch. */
  epoch = $state(0);

  async boot() {
    try {
      this.user = await unwrap(api.GET('/api/auth/me'));
      this.status = 'signed-in';
      void this.refreshClock();
    } catch {
      this.user = null;
      this.status = 'signed-out';
    }
  }
  async refreshClock() {
    try {
      this.clock = await unwrap(api.GET('/api/sim/clock'));
    } catch {
      /* clock chip shows n/a */
    }
  }
  signedIn(u: User) {
    this.user = u;
    this.status = 'signed-in';
    void this.refreshClock();
  }
  signedOut() {
    this.user = null;
    this.clock = null;
    this.status = 'signed-out';
  }
  async signOut() {
    try {
      await api.POST('/api/auth/logout');
    } finally {
      this.signedOut();
    }
  }
  bump(clock?: SimClock) {
    if (clock) this.clock = clock;
    this.epoch++;
  }
}
export const session = new Session();
