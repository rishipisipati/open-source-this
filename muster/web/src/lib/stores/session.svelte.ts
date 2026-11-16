import { api, call, setUnauthorizedHandler, type Schemas } from '../api/client';
import { router } from '../router.svelte';

class Session {
  me = $state<Schemas['Me'] | null>(null);
  booted = $state(false);
  bootError = $state<string | null>(null);

  async boot() {
    this.bootError = null;
    try {
      this.me = await call(api.GET('/api/auth/me'));
    } catch (e) {
      this.me = null;
      const status = (e as { status?: number }).status;
      if (status !== 401) this.bootError = "Couldn't reach the API. Check that it is running, then retry.";
    }
    this.booted = true;
  }

  async login(email: string, password: string) {
    this.me = await call(api.POST('/api/auth/login', { body: { email, password } }));
  }

  async logout() {
    try {
      await call(api.POST('/api/auth/logout'));
    } catch {
      /* the session is gone either way */
    }
    this.me = null;
    router.navigate('/signin');
  }
}
export const session = new Session();

setUnauthorizedHandler(() => {
  if (session.me) {
    session.me = null;
    const back = router.path + router.search;
    router.navigate(`/signin?next=${encodeURIComponent(back)}`, { replace: true });
  }
});
