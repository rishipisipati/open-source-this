/** Minimal history router. Deep links need the web server to fall back to index.html. */
class Router {
  path = $state(typeof location === 'undefined' ? '/' : location.pathname);
  search = $state(typeof location === 'undefined' ? '' : location.search);
  /** history.length-like counter so screens can tell whether "back" stays in-app */
  depth = $state(0);

  constructor() {
    if (typeof window !== 'undefined') {
      window.addEventListener('popstate', () => {
        this.path = location.pathname;
        this.search = location.search;
      });
    }
  }

  get query(): URLSearchParams {
    return new URLSearchParams(this.search);
  }

  navigate(to: string, opts: { replace?: boolean } = {}) {
    const url = new URL(to, location.origin);
    if (url.pathname === this.path && url.search === this.search) return;
    if (opts.replace) history.replaceState(null, '', url.pathname + url.search);
    else {
      history.pushState(null, '', url.pathname + url.search);
      this.depth++;
    }
    this.path = url.pathname;
    this.search = url.search;
  }

  /** update one query param without a new history entry */
  setQuery(key: string, value: string | null) {
    const q = this.query;
    if (value === null || value === '') q.delete(key);
    else q.set(key, value);
    const s = q.toString();
    this.navigate(this.path + (s ? `?${s}` : ''), { replace: true });
  }

  back(fallback: string) {
    if (this.depth > 0) {
      this.depth--;
      history.back();
    } else this.navigate(fallback);
  }
}

export const router = new Router();

export function match(pattern: string, path: string): Record<string, string> | null {
  const p = pattern.split('/').filter(Boolean);
  const s = path.split('/').filter(Boolean);
  if (p.length !== s.length) return null;
  const params: Record<string, string> = {};
  for (let i = 0; i < p.length; i++) {
    if (p[i].startsWith(':')) params[p[i].slice(1)] = decodeURIComponent(s[i]);
    else if (p[i] !== s[i]) return null;
  }
  return params;
}
