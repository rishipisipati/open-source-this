// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// Paths may contain `:param` segments; params are passed to the screen component as props.
import type { Component } from 'svelte';
import Library from './Library.svelte';
import Workspace from './Workspace.svelte';
import History from './History.svelte';
import Shared from './Shared.svelte';
import Embed from './Embed.svelte';

export interface AppRoute {
  path: string;
  /** Nav label. */
  label: string;
  /** document.title prefix (defaults to label). */
  title?: string;
  // Screens take differing prop shapes (slug, id, none); a precise union would force casts at the call site.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  component: Component<any>;
  /** Show in the top nav (default true). */
  nav?: boolean;
  /** "g then <key>" shortcut. */
  key?: string;
  /** Renders without a session (Shared view, Embed). */
  public?: boolean;
}

export const ROUTES: AppRoute[] = [
  { path: '/', label: 'Library', title: 'Your graphs', component: Library, key: 'l' },
  { path: '/g/:id', label: 'Workspace', component: Workspace, nav: false },
  { path: '/g/:id/history', label: 'History', component: History, nav: false },
  { path: '/s/:slug', label: 'Shared graph', component: Shared, nav: false, public: true },
  { path: '/embed/:slug', label: 'Embedded graph', component: Embed, nav: false, public: true },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = ROUTES[0]?.path ?? '/';

export interface Match {
  route: AppRoute;
  params: Record<string, string>;
}

export function matchRoute(path: string): Match | undefined {
  const p = path.length > 1 ? path.replace(/\/+$/, '') : path;
  const parts = p.split('/');
  for (const route of ROUTES) {
    const segs = route.path.split('/');
    if (segs.length !== parts.length) continue;
    const params: Record<string, string> = {};
    let ok = true;
    for (let i = 0; i < segs.length; i++) {
      const s = segs[i] as string;
      const v = parts[i] as string;
      if (s.startsWith(':')) {
        if (!v) ok = false;
        else params[s.slice(1)] = decodeURIComponent(v);
      } else if (s !== v) ok = false;
      if (!ok) break;
    }
    if (ok) return { route, params };
  }
  return undefined;
}
