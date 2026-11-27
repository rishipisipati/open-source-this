// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// `path` is matched exactly; a `:param` segment matches one path segment (read it with routeParam).
import type { Component } from 'svelte';
import Journeys from './Journeys.svelte';
import JourneyCanvas from './JourneyCanvas.svelte';
import Segments from './Segments.svelte';
import Messages from './Messages.svelte';
import Profiles from './Profiles.svelte';
import ProfileDetail from './ProfileDetail.svelte';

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
  { path: '/journeys', label: 'Journeys', component: Journeys, key: 'j' },
  { path: '/segments', label: 'Segments', component: Segments, key: 's' },
  { path: '/messages', label: 'Messages', component: Messages, key: 'm' },
  { path: '/profiles', label: 'Profiles', component: Profiles, key: 'p' },
  { path: '/journeys/:id', label: 'Journey', title: 'Journey canvas', component: JourneyCanvas, nav: false },
  { path: '/profiles/:id', label: 'Profile', component: ProfileDetail, nav: false },
  { path: '/', label: 'Journeys', component: Journeys, nav: false },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = ROUTES[0]?.path ?? '/';

function norm(path: string): string {
  return path.length > 1 ? path.replace(/\/+$/, '') : path;
}

function matches(pattern: string, path: string): Record<string, string> | null {
  const a = pattern.split('/');
  const b = norm(path).split('/');
  if (a.length !== b.length) return null;
  const params: Record<string, string> = {};
  for (let i = 0; i < a.length; i++) {
    const p = a[i] ?? '';
    const v = b[i] ?? '';
    if (p.startsWith(':')) {
      if (!v) return null;
      params[p.slice(1)] = decodeURIComponent(v);
    } else if (p !== v) return null;
  }
  return params;
}

export function matchRoute(path: string): AppRoute | undefined {
  return ROUTES.find((r) => matches(r.path, path) != null);
}

/** Value of a `:name` segment of the current route, e.g. routeParam('/journeys/7', 'id') -> '7'. */
export function routeParam(path: string, name: string): string | null {
  for (const r of ROUTES) {
    const m = matches(r.path, path);
    if (m) return m[name] ?? null;
  }
  return null;
}
