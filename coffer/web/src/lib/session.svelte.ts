import { api, configureApi, unwrap, ApiError } from './api/client';
import type { Meta, Principal } from './api/types';
import { router } from './router.svelte';

export const READ_ONLY_REASON = 'Read-only while viewing as someone else';

class SessionState {
  status = $state<'unknown' | 'authed' | 'anon'>('unknown');
  user = $state<Principal | null>(null);
  isAdmin = $state(false);
  viewingAs = $state<Principal | null>(null);
  meta = $state<Meta | null>(null);

  /** The view-as principal id lives in the URL so a reload keeps it (ADR 1). */
  get viewAsId(): string | null {
    return this.isAdmin || this.status !== 'authed' ? router.get('as') : null;
  }
  get readOnly(): boolean {
    return this.viewAsId !== null;
  }
  /** Tooltip for a disabled write action, or null when writes are allowed. */
  get writeBlock(): string | null {
    return this.readOnly ? READ_ONLY_REASON : null;
  }

  async loadMeta(): Promise<void> {
    if (this.meta) return;
    try {
      this.meta = await unwrap(api.GET('/meta'));
    } catch {
      this.meta = null;
    }
  }

  /** Resolve the session (and the view-as principal when the URL carries one). */
  async refresh(): Promise<void> {
    try {
      const s = await unwrap(api.GET('/auth/session'));
      this.user = s.user;
      this.isAdmin = s.is_admin;
      this.status = 'authed';
      // viewing_as only means something when we sent X-View-As.
      this.viewingAs = router.get('as') && s.is_admin ? (s.viewing_as ?? null) : null;
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) this.clear();
      else throw e;
    }
  }

  clear(): void {
    this.status = 'anon';
    this.user = null;
    this.isAdmin = false;
    this.viewingAs = null;
  }

  async signOut(): Promise<void> {
    try {
      await unwrap(api.POST('/auth/logout'));
    } finally {
      this.clear();
      router.go('/signin', {}, { keepAs: false });
    }
  }

  viewAs(principalId: string): void {
    router.setQuery({ as: principalId });
  }
  exitViewAs(): void {
    router.setQuery({ as: null });
  }
}

export const session = new SessionState();

configureApi({
  viewAs: () => session.viewAsId,
  onUnauthenticated: () => {
    if (session.status !== 'anon') session.clear();
  },
});
