// Tiny history router. Routes are matched in App.svelte; links are plain <a href="/...">.

export type Route =
  | { name: 'overview' }
  | { name: 'tests' }
  | { name: 'test'; id: number }
  | { name: 'runs' }
  | { name: 'quarantine' }
  | { name: 'sign-in' }
  | { name: 'not-found' };

class Router {
  path = $state(location.pathname);
  search = $state(location.search);

  route: Route = $derived.by(() => match(this.path));
  query: URLSearchParams = $derived(new URLSearchParams(this.search));

  constructor() {
    addEventListener('popstate', () => this.sync());
    document.addEventListener('click', (e) => this.onClick(e));
  }

  private sync(): void {
    this.path = location.pathname;
    this.search = location.search;
  }

  navigate(to: string, opts: { replace?: boolean } = {}): void {
    const url = new URL(to, location.origin);
    if (url.pathname + url.search === location.pathname + location.search) return;
    if (opts.replace) history.replaceState(null, '', url);
    else history.pushState(null, '', url);
    const changedPath = url.pathname !== this.path;
    this.sync();
    if (changedPath && !opts.replace) scrollTo(0, 0);
  }

  /** Update query params in place (no history entry). */
  setQuery(params: Record<string, string | number | null | undefined>): void {
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- local scratch copy, not state
    const q = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries(params)) {
      if (v === null || v === undefined || v === '') q.delete(k);
      else q.set(k, String(v));
    }
    const s = q.toString();
    history.replaceState(null, '', location.pathname + (s ? `?${s}` : ''));
    this.search = location.search;
  }

  private onClick(e: MouseEvent): void {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = (e.target as Element | null)?.closest?.('a');
    if (!a || a.target || a.hasAttribute('download')) return;
    const href = a.getAttribute('href');
    if (!href || !href.startsWith('/') || href.startsWith('//') || href.startsWith('/api/')) return;
    e.preventDefault();
    this.navigate(href);
  }
}

function match(path: string): Route {
  const p = path.replace(/\/+$/, '') || '/';
  if (p === '/') return { name: 'overview' };
  if (p === '/tests') return { name: 'tests' };
  const t = /^\/tests\/(\d+)$/.exec(p);
  if (t) return { name: 'test', id: Number(t[1]) };
  if (p === '/runs') return { name: 'runs' };
  if (p === '/quarantine') return { name: 'quarantine' };
  if (p === '/sign-in') return { name: 'sign-in' };
  return { name: 'not-found' };
}

export const router = new Router();
