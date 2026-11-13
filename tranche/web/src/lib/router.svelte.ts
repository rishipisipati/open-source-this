/**
 * Small history-API router (routes per jtbd-ia.md §2.2). View state lives in the query string:
 * `push` for discrete toggles, `replace` (debounced by callers) for slider drags.
 */

export type RouteName =
  | 'login'
  | 'root'
  | 'companies'
  | 'companies-new'
  | 'overview'
  | 'captable'
  | 'ledger'
  | 'ledger-new'
  | 'ledger-import'
  | 'ledger-tx'
  | 'stakeholders'
  | 'stakeholders-new'
  | 'stakeholder'
  | 'classes'
  | 'classes-new'
  | 'class'
  | 'rounds'
  | 'rounds-compare'
  | 'round'
  | 'exit'
  | 'settings'
  | 'not-found';

interface RouteDef {
  name: RouteName;
  pattern: RegExp;
  keys: string[];
}

function def(name: RouteName, path: string): RouteDef {
  const keys: string[] = [];
  const src = path.replace(/:([a-z]+)/g, (_m, k: string) => {
    keys.push(k);
    return '([^/]+)';
  });
  return { name, pattern: new RegExp(`^${src}/?$`), keys };
}

const ROUTES: RouteDef[] = [
  def('login', '/login'),
  def('root', '/'),
  def('companies-new', '/companies/new'),
  def('companies', '/companies'),
  def('overview', '/c/:cid'),
  def('captable', '/c/:cid/captable'),
  def('ledger-new', '/c/:cid/ledger/new'),
  def('ledger-import', '/c/:cid/ledger/import'),
  def('ledger-tx', '/c/:cid/ledger/:txid'),
  def('ledger', '/c/:cid/ledger'),
  def('stakeholders-new', '/c/:cid/stakeholders/new'),
  def('stakeholder', '/c/:cid/stakeholders/:sid'),
  def('stakeholders', '/c/:cid/stakeholders'),
  def('classes-new', '/c/:cid/classes/new'),
  def('class', '/c/:cid/classes/:clsid'),
  def('classes', '/c/:cid/classes'),
  def('rounds-compare', '/c/:cid/rounds/compare'),
  def('round', '/c/:cid/rounds/:scid'),
  def('rounds', '/c/:cid/rounds'),
  def('exit', '/c/:cid/exit'),
  def('settings', '/c/:cid/settings'),
];

export interface Match {
  name: RouteName;
  params: Record<string, string>;
}

export function match(path: string): Match {
  for (const r of ROUTES) {
    const m = r.pattern.exec(path);
    if (m) {
      const params: Record<string, string> = {};
      r.keys.forEach((k, i) => (params[k] = decodeURIComponent(m[i + 1] ?? '')));
      return { name: r.name, params };
    }
  }
  return { name: 'not-found', params: {} };
}

type Guard = (to: string) => boolean | Promise<boolean>;

class Router {
  path = $state(typeof location !== 'undefined' ? location.pathname : '/');
  search = $state(typeof location !== 'undefined' ? location.search : '');
  hash = $state(typeof location !== 'undefined' ? location.hash : '');
  /** Bumps on every navigation (not on replaceQuery), so pages can react to "a real navigation". */
  navId = $state(0);
  private guards = new Set<Guard>();

  route: Match = $derived(match(this.path));
  query: URLSearchParams = $derived(new URLSearchParams(this.search));

  constructor() {
    if (typeof window !== 'undefined') {
      window.addEventListener('popstate', () => this.sync(true));
      window.addEventListener('hashchange', () => (this.hash = location.hash));
    }
  }

  private sync(isNav: boolean): void {
    this.path = location.pathname;
    this.search = location.search;
    this.hash = location.hash;
    if (isNav) this.navId++;
  }

  /** Register a leave guard (e.g. unsaved scenario). Return a disposer. */
  guard(fn: Guard): () => void {
    this.guards.add(fn);
    return () => this.guards.delete(fn);
  }

  async navigate(to: string, opts: { replace?: boolean; force?: boolean } = {}): Promise<void> {
    const url = new URL(to, location.origin);
    const samePath = url.pathname === location.pathname;
    if (!opts.force && !samePath) {
      for (const g of this.guards) {
        if (!(await g(url.pathname + url.search))) return;
      }
    }
    const full = url.pathname + url.search + url.hash;
    if (opts.replace) history.replaceState(history.state, '', full);
    else history.pushState(null, '', full);
    this.sync(!samePath || !opts.replace);
    if (!samePath) window.scrollTo(0, 0);
  }

  /** Update query params on the current path. `replace` for live drags. */
  setQuery(patch: Record<string, string | null | undefined>, opts: { replace?: boolean } = {}): void {
    const q = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries(patch)) {
      if (v === null || v === undefined || v === '') q.delete(k);
      else q.set(k, v);
    }
    const s = q.toString();
    const full = location.pathname + (s ? `?${s}` : '') + location.hash;
    if (opts.replace) history.replaceState(history.state, '', full);
    else history.pushState(null, '', full);
    this.search = location.search;
  }

  setHash(h: string | null): void {
    const full = location.pathname + location.search + (h ? `#${h}` : '');
    history.replaceState(history.state, '', full);
    this.hash = location.hash;
  }
}

export const router = new Router();

/** Delegated link handling: same-origin <a href> clicks become client navigations. */
export function installLinkInterceptor(): void {
  document.addEventListener('click', (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = (e.target as Element | null)?.closest?.('a');
    if (!a || a.target || a.hasAttribute('download') || a.getAttribute('rel') === 'external') return;
    const href = a.getAttribute('href');
    if (!href || href.startsWith('#') || /^[a-z]+:/i.test(href) || href.startsWith('/api/')) return;
    e.preventDefault();
    void router.navigate(href);
  });
}

/** Build a company-scoped path. */
export function cpath(cid: string, sub = ''): string {
  return `/c/${encodeURIComponent(cid)}${sub}`;
}
