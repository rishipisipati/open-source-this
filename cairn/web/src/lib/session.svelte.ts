import { api, ApiError, setUnauthenticatedHandler, unwrap } from './api/client';
import type { User } from './api/types';
import { navigate, router } from './router.svelte';

class Session {
  user = $state<User | null>(null);
  /** 'unknown' until the boot /auth/me call settles. */
  status = $state<'unknown' | 'signed-in' | 'signed-out' | 'offline'>('unknown');
  get isAdmin(): boolean {
    return this.user?.role === 'admin';
  }
}
export const session = new Session();

function toSignIn(): void {
  session.user = null;
  session.status = 'signed-out';
  if (router.path !== '/sign-in') {
    const next = router.path + router.search;
    navigate(`/sign-in${next && next !== '/' ? `?next=${encodeURIComponent(next)}` : ''}`, { replace: true });
  }
}

export async function boot(): Promise<void> {
  setUnauthenticatedHandler(toSignIn);
  try {
    const me = await unwrap(api.GET('/api/v1/auth/me'));
    session.user = me;
    session.status = 'signed-in';
  } catch (e) {
    if (e instanceof ApiError && e.status === 401) toSignIn();
    else session.status = 'offline';
  }
}

export async function signOut(): Promise<void> {
  try {
    await api.POST('/api/v1/auth/logout');
  } finally {
    toSignIn();
  }
}
