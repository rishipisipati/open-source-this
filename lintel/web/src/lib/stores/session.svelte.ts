import { api, unwrap, type S } from '../api/client';

class Session {
  user = $state<S['SessionUser'] | null>(null);
  checked = $state(false);
  async load() {
    try {
      this.user = await unwrap(api.GET('/api/v1/auth/me'));
    } catch {
      this.user = null;
    }
    this.checked = true;
  }
  async logout() {
    try {
      await api.POST('/api/v1/auth/logout');
    } catch {
      /* ignore */
    }
    this.user = null;
  }
}
export const session = new Session();
