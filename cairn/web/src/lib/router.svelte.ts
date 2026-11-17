/** Tiny history router: reactive path/query, link interception, pattern matching. */
class RouterState {
  path = $state(location.pathname);
  search = $state(location.search);
}
export const router = new RouterState();

export function query(): URLSearchParams {
  return new URLSearchParams(router.search);
}

export function navigate(to: string, opts: { replace?: boolean } = {}): void {
  const url = new URL(to, location.origin);
  if (url.pathname + url.search === location.pathname + location.search) return;
  if (opts.replace) history.replaceState(null, '', url.pathname + url.search + url.hash);
  else history.pushState(null, '', url.pathname + url.search + url.hash);
  router.path = url.pathname;
  router.search = url.search;
  if (!opts.replace) window.scrollTo(0, 0);
}

/** Update query parameters in place (replace, no scroll). */
export function setQuery(params: Record<string, string | null | undefined>): void {
  const q = query();
  for (const [k, v] of Object.entries(params)) {
    if (v === null || v === undefined || v === '') q.delete(k);
    else q.set(k, v);
  }
  const s = q.toString();
  navigate(router.path + (s ? `?${s}` : ''), { replace: true });
}

export function startRouter(): void {
  window.addEventListener('popstate', () => {
    router.path = location.pathname;
    router.search = location.search;
  });
  document.addEventListener('click', (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = (e.target as Element | null)?.closest?.('a');
    if (!a || a.target || a.hasAttribute('download') || a.dataset.external !== undefined) return;
    const href = a.getAttribute('href');
    if (!href || !href.startsWith('/') || href.startsWith('//') || href.startsWith('/api/')) return;
    e.preventDefault();
    navigate(href);
  });
}

export type Params = Record<string, string>;

/** Match "/students/:id" against a path; returns params or null. */
export function match(pattern: string, path: string): Params | null {
  const p = pattern.split('/').filter(Boolean);
  const s = path.split('/').filter(Boolean);
  if (p.length !== s.length) return null;
  const params: Params = {};
  for (let i = 0; i < p.length; i++) {
    const seg = p[i] as string;
    const val = s[i] as string;
    if (seg.startsWith(':')) params[seg.slice(1)] = decodeURIComponent(val);
    else if (seg !== val) return null;
  }
  return params;
}
