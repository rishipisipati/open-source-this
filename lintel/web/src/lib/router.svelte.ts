export type Route =
  | { name: 'signin' }
  | { name: 'mfa' }
  | { name: 'overview' }
  | { name: 'people' }
  | { name: 'groups'; id?: string }
  | { name: 'apps' }
  | { name: 'policies' }
  | { name: 'studio'; id: string }
  | { name: 'notfound' };

function parse(path: string): Route {
  const p = path.replace(/\/+$/, '') || '/';
  if (p === '/' || p === '/overview') return { name: 'overview' };
  if (p === '/signin') return { name: 'signin' };
  if (p === '/signin/mfa') return { name: 'mfa' };
  if (p === '/people') return { name: 'people' };
  if (p === '/apps') return { name: 'apps' };
  if (p === '/policies') return { name: 'policies' };
  if (p === '/groups') return { name: 'groups' };
  let m = p.match(/^\/groups\/([^/]+)$/);
  if (m) return { name: 'groups', id: decodeURIComponent(m[1]) };
  m = p.match(/^\/policies\/([^/]+)$/);
  if (m) return { name: 'studio', id: decodeURIComponent(m[1]) };
  return { name: 'notfound' };
}

class Router {
  path = $state(location.pathname);
  search = $state(location.search);
  route = $derived(parse(this.path));
  query = $derived(new URLSearchParams(this.search));

  constructor() {
    addEventListener('popstate', () => this.sync());
    document.addEventListener('click', (e) => {
      if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
      const a = (e.target as Element | null)?.closest?.('a');
      if (!a || a.target || a.hasAttribute('download') || a.dataset.external !== undefined) return;
      const href = a.getAttribute('href');
      if (!href || !href.startsWith('/') || href.startsWith('/api') || href.startsWith('/oidc')) return;
      e.preventDefault();
      this.go(href);
    });
  }
  sync() {
    this.path = location.pathname;
    this.search = location.search;
  }
  go(to: string, opts: { replace?: boolean } = {}) {
    if (to === location.pathname + location.search) return;
    if (opts.replace) history.replaceState(null, '', to);
    else history.pushState(null, '', to);
    this.sync();
  }
  /** Update query params on the current path (null removes). */
  setQuery(params: Record<string, string | null>, opts: { replace?: boolean } = {}) {
    const q = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries(params)) {
      if (v === null || v === '') q.delete(k);
      else q.set(k, v);
    }
    const s = q.toString();
    this.go(location.pathname + (s ? `?${s}` : ''), opts);
  }
}

export const router = new Router();
