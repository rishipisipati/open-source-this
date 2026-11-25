// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// `path` is matched segment by segment; `:name` segments are params (read them with routeParams()).
import type { Component } from 'svelte';
import Sessions from './Sessions.svelte';
import Code from './Code.svelte';
import Analyze from './Analyze.svelte';
import Playlists from './Playlists.svelte';
import PlaylistEditor from './PlaylistEditor.svelte';
import CodeWindows from './CodeWindows.svelte';

export interface AppRoute {
  path: string;
  /** Nav label. */
  label: string;
  /** document.title prefix (defaults to label). */
  title?: string;
  component: Component;
  /** Show in the top nav (default true). */
  nav?: boolean;
  /** "g then <key>" shortcut. */
  key?: string;
}

export const ROUTES: AppRoute[] = [
  { path: '/', label: 'Sessions', component: Sessions, key: 's' },
  { path: '/playlists', label: 'Playlists', component: Playlists, key: 'p' },
  { path: '/code-windows', label: 'Code windows', component: CodeWindows, key: 'w' },
  { path: '/sessions/:id/code', label: 'Code', component: Code, nav: false },
  { path: '/sessions/:id/analyze', label: 'Analyze', component: Analyze, nav: false },
  { path: '/playlists/:id', label: 'Playlist', component: PlaylistEditor, nav: false },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = ROUTES[0]?.path ?? '/';

function split(p: string): string[] {
  return p.split('/').filter(Boolean);
}

/** Params of `pattern` in `path`, or null when it does not match. */
export function routeParams(pattern: string, path: string): Record<string, string> | null {
  const a = split(pattern);
  const b = split(path);
  if (a.length !== b.length) return null;
  const out: Record<string, string> = {};
  for (let i = 0; i < a.length; i++) {
    const s = a[i] as string;
    const v = b[i] as string;
    if (s.startsWith(':')) out[s.slice(1)] = decodeURIComponent(v);
    else if (s !== v) return null;
  }
  return out;
}

export function matchRoute(path: string): AppRoute | undefined {
  return ROUTES.find((r) => routeParams(r.path, path) !== null);
}

/** True when nav item `navPath` should be marked current for `path`. */
export function isCurrent(navPath: string, path: string): boolean {
  if (navPath === '/') return path === '/' || path.startsWith('/sessions/');
  return path === navPath || path.startsWith(`${navPath}/`);
}
