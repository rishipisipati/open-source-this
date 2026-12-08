export type Route =
  | { name: 'signin' }
  | { name: 'live' }
  | { name: 'matches' }
  | { name: 'review'; id: number }
  | { name: 'trends' }
  | { name: 'setup' }
  | { name: 'home' }
  | { name: 'notfound' };

function parse(hash: string): { route: Route; query: URLSearchParams } {
  const raw = hash.replace(/^#/, '') || '/';
  const [path, qs = ''] = raw.split('?');
  const query = new URLSearchParams(qs);
  const parts = path.split('/').filter(Boolean);
  let route: Route = { name: 'notfound' };
  if (parts.length === 0) route = { name: 'home' };
  else if (parts.length === 1) {
    const n = parts[0];
    if (n === 'signin' || n === 'live' || n === 'matches' || n === 'trends' || n === 'setup') route = { name: n };
  } else if (parts.length === 2 && parts[0] === 'matches' && /^\d+$/.test(parts[1])) {
    route = { name: 'review', id: Number(parts[1]) };
  }
  return { route, query };
}

class Router {
  route = $state<Route>({ name: 'home' });
  query = $state(new URLSearchParams());
  path = $state('/');

  constructor() {
    if (typeof window !== 'undefined') {
      this.sync();
      window.addEventListener('hashchange', () => this.sync());
    }
  }
  private sync() {
    const { route, query } = parse(location.hash);
    this.route = route;
    this.query = query;
    this.path = location.hash.replace(/^#/, '') || '/';
  }
}

export const router = new Router();

export function href(path: string): string {
  return '#' + path;
}

export function navigate(path: string, opts: { replace?: boolean } = {}) {
  const target = '#' + path;
  if (opts.replace) {
    history.replaceState(history.state, '', target);
    window.dispatchEvent(new HashChangeEvent('hashchange'));
  } else if (location.hash !== target) {
    location.hash = target;
  }
}
