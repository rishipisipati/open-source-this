import { api, call, ApiError, type Me } from '../api/client';

export const session = $state<{ me: Me | null; status: 'booting' | 'ready' | 'anonymous' | 'offline' }>({
  me: null,
  status: 'booting',
});

export async function boot(): Promise<void> {
  try {
    session.me = await call(api.GET('/api/v1/auth/me'));
    session.status = 'ready';
  } catch (e) {
    session.me = null;
    session.status = e instanceof ApiError && e.status === 401 ? 'anonymous' : 'offline';
  }
}

/** Re-read the shell context (sim day, pending count) after a write. Failures are ignored. */
export async function refreshMe(): Promise<void> {
  try {
    session.me = await call(api.GET('/api/v1/auth/me'));
  } catch {
    /* keep the last known values */
  }
}

export async function signOut(): Promise<void> {
  try {
    await call(api.POST('/api/v1/auth/logout'));
  } finally {
    session.me = null;
    session.status = 'anonymous';
  }
}
