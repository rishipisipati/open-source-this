// Minimal history router: tracks path + query. The route table lives in src/routes/index.ts.
class Router {
  path = $state(location.pathname);
  search = $state(location.search);
  query: URLSearchParams = $derived(new URLSearchParams(this.search));

  constructor() {
    window.addEventListener('popstate', () => this.sync());
  }
  private sync() {
    this.path = location.pathname;
    this.search = location.search;
  }
  /** Optional navigation guard (e.g. unsaved Planner draft): return false to block `go(to)`. */
  guard: ((to: string) => boolean) | null = null;
  go(to: string, opts: { replace?: boolean; force?: boolean } = {}) {
    if (to === location.pathname + location.search) return;
    if (!opts.force && this.guard && !this.guard(to)) return;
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
