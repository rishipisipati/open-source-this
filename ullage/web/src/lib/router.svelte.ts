// Minimal history router: path + query, no params beyond query strings.
export type RouteName = 'signin' | 'inventory' | 'best-buy' | 'dispatch' | 'loads' | 'setup' | 'notfound';

export const NAV: { name: RouteName; path: string; label: string; key: string }[] = [
  { name: 'inventory', path: '/inventory', label: 'Inventory', key: 'i' },
  { name: 'best-buy', path: '/best-buy', label: 'Best Buy', key: 'b' },
  { name: 'dispatch', path: '/dispatch', label: 'Dispatch', key: 'd' },
  { name: 'loads', path: '/loads', label: 'Loads', key: 'l' },
  { name: 'setup', path: '/setup', label: 'Setup', key: 's' },
];

function resolve(pathname: string): RouteName {
  if (pathname === '/' || pathname === '') return 'inventory';
  if (pathname === '/sign-in') return 'signin';
  return NAV.find((n) => n.path === pathname)?.name ?? 'notfound';
}

class Router {
  path = $state(location.pathname);
  search = $state(location.search);
  route: RouteName = $derived(resolve(this.path));
  query: URLSearchParams = $derived(new URLSearchParams(this.search));

  constructor() {
    window.addEventListener('popstate', () => this.sync());
  }
  private sync() {
    this.path = location.pathname;
    this.search = location.search;
  }
  go(to: string, opts: { replace?: boolean } = {}) {
    if (to === location.pathname + location.search) return;
    if (opts.replace) history.replaceState(null, '', to);
    else history.pushState(null, '', to);
    this.sync();
    window.scrollTo(0, 0);
  }
  /** Update query params on the current path without a new history entry. */
  setQuery(params: Record<string, string | null>) {
    const q = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries(params)) {
      if (v == null || v === '') q.delete(k);
      else q.set(k, v);
    }
    const s = q.toString();
    history.replaceState(null, '', location.pathname + (s ? `?${s}` : ''));
    this.sync();
  }
}

export const router = new Router();

/** Click handler for <a href> that routes in-app (respects modifier clicks). */
export function link(e: MouseEvent) {
  const a = e.currentTarget as HTMLAnchorElement;
  if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  e.preventDefault();
  router.go(a.getAttribute('href') ?? '/');
}
