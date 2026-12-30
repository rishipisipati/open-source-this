import { api, unwrap } from '../api/client';
import type { User } from '../api/types';

class Session {
  user = $state<User | null>(null);
  /** 'unknown' until /api/auth/me resolves on boot. */
  status = $state<'unknown' | 'signed-in' | 'signed-out'>('unknown');

  async boot() {
    try {
      this.user = await unwrap(api.GET('/api/auth/me'));
      this.status = 'signed-in';
    } catch {
      this.user = null;
      this.status = 'signed-out';
    }
  }
  signedIn(u: User) {
    this.user = u;
    this.status = 'signed-in';
  }
  signedOut() {
    this.user = null;
    this.status = 'signed-out';
  }
  async signOut() {
    try {
      await api.POST('/api/auth/logout');
    } finally {
      this.signedOut();
    }
  }
}
export const session = new Session();
