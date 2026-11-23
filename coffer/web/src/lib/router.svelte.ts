/** Hash router: `#/files/<id>?as=<principal>&open=<item>`. Hash keeps deep links working behind any static server. */
export type RouteName = 'signin' | 'files' | 'reach' | 'agents' | 'audit' | 'policy';

const ROUTES: RouteName[] = ['signin', 'files', 'reach', 'agents', 'audit', 'policy'];

function parse(hash: string): { name: RouteName; param: string | null; query: URLSearchParams } {
  const raw = hash.replace(/^#/, '') || '/files';
  const [pathPart = '', queryPart = ''] = raw.split('?');
  const segs = pathPart.split('/').filter(Boolean);
  const first = segs[0] as RouteName | undefined;
  const name: RouteName = first && ROUTES.includes(first) ? first : 'files';
  return { name, param: segs[1] ? decodeURIComponent(segs[1]) : null, query: new URLSearchParams(queryPart) };
}

class Router {
  name = $state<RouteName>('files');
  param = $state<string | null>(null);
  query = $state(new URLSearchParams());

  constructor() {
    if (typeof window === 'undefined') return;
    this.sync();
    window.addEventListener('hashchange', () => this.sync());
  }

  private sync(): void {
    const r = parse(location.hash);
    this.name = r.name;
    this.param = r.param;
    this.query = r.query;
  }

  get(key: string): string | null {
    return this.query.get(key);
  }

  /** Build a hash href; keeps the view-as param unless `keepAs` is false. */
  href(path: string, params: Record<string, string | null | undefined> = {}, keepAs = true): string {
    const q = new URLSearchParams();
    const as = this.query.get('as');
    if (keepAs && as && !('as' in params)) q.set('as', as);
    for (const [k, v] of Object.entries(params)) if (v) q.set(k, v);
    const qs = q.toString();
    return `#${path}${qs ? `?${qs}` : ''}`;
  }

  go(path: string, params: Record<string, string | null | undefined> = {}, opts: { replace?: boolean; keepAs?: boolean } = {}): void {
    const h = this.href(path, params, opts.keepAs ?? true);
    if (h === location.hash) return;
    if (opts.replace) {
      history.replaceState(history.state, '', h);
      this.sync();
    } else {
      location.hash = h;
    }
  }

  /** Update query params on the current route (replace, no history entry). */
  setQuery(params: Record<string, string | null | undefined>): void {
    const q = new URLSearchParams(this.query);
    for (const [k, v] of Object.entries(params)) {
      if (v) q.set(k, v);
      else q.delete(k);
    }
    const path = `/${this.name}${this.param ? `/${encodeURIComponent(this.param)}` : ''}`;
    const qs = q.toString();
    history.replaceState(history.state, '', `#${path}${qs ? `?${qs}` : ''}`);
    this.sync();
  }
}

export const router = new Router();
