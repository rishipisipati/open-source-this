import { api, unwrap, setUnauthorizedHandler, type S } from '../api/client';
import { router } from './router.svelte';

const LAST_KEY = 'heisen-last-path';

class Session {
  me = $state<S['Me'] | null>(null);
  /** 'unknown' until the first /me probe returns. */
  status = $state<'unknown' | 'signed-in' | 'signed-out'>('unknown');
  expired = $state(false);
  bootError = $state<string | null>(null);

  project = $derived(this.me?.projects[0] ?? null);
  slug = $derived(this.project?.slug ?? 'acme-monorepo');

  async probe(): Promise<void> {
    this.bootError = null;
    try {
      this.me = await unwrap(api.GET('/api/v1/me'));
      this.status = 'signed-in';
    } catch (e) {
      const status = (e as { status?: number }).status;
      if (status === 401) this.status = 'signed-out';
      else {
        this.status = 'signed-out';
        this.bootError = "Can't reach the Heisen server. Check your connection and retry.";
      }
    }
  }

  signedIn(me: S['Me']): void {
    this.me = me;
    this.status = 'signed-in';
    this.expired = false;
    let next = '/';
    try {
      next = sessionStorage.getItem(LAST_KEY) || '/';
    } catch {
      /* storage blocked */
    }
    router.navigate(next.startsWith('/sign-in') ? '/' : next, { replace: true });
  }

  async signOut(): Promise<void> {
    try {
      await unwrap(api.DELETE('/api/v1/auth/session'));
    } catch {
      /* already signed out */
    }
    this.me = null;
    this.status = 'signed-out';
    router.navigate('/sign-in', { replace: true });
  }

  rememberPath(path: string): void {
    try {
      sessionStorage.setItem(LAST_KEY, path);
    } catch {
      /* storage blocked */
    }
  }

  onExpired(): void {
    if (this.status !== 'signed-in') return;
    this.status = 'signed-out';
    this.expired = true;
    this.me = null;
    router.navigate('/sign-in', { replace: true });
  }
}

export const session = new Session();
setUnauthorizedHandler(() => session.onExpired());
