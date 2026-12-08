import { api, unwrap, setUnauthorizedHandler, type S } from '../api/client';
import { navigate, router } from '../router.svelte';

type Status = 'unknown' | 'in' | 'out';

class Session {
  status = $state<Status>('unknown');
  user = $state<S['Me']['user'] | null>(null);
  liveMatchId = $state<number | null>(null);

  async check() {
    try {
      const me = await unwrap(api.GET('/api/auth/me'));
      this.signedIn(me);
    } catch {
      this.status = 'out';
    }
  }
  signedIn(me: S['Me']) {
    this.user = me.user;
    this.liveMatchId = me.live_match_id;
    this.status = 'in';
  }
  expire() {
    if (this.status === 'out') return;
    this.status = 'out';
    this.user = null;
    if (router.route.name !== 'signin') navigate('/signin');
  }
  async signOut() {
    try {
      await api.POST('/api/auth/logout');
    } catch {
      /* the cookie is cleared server-side; nothing else to do */
    }
    this.status = 'out';
    this.user = null;
    navigate('/signin');
  }
}

export const session = new Session();
setUnauthorizedHandler(() => session.expire());
