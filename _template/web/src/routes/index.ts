// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// FRONTEND: add one entry per screen. `path` is matched exactly; use query strings for state.
import type { Component } from 'svelte';
import Home from './Home.svelte';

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
  { path: '/', label: 'Home', component: Home, key: 'h' },
  // { path: '/things', label: 'Things', component: Things, key: 't' },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = ROUTES[0]?.path ?? '/';

export function matchRoute(path: string): AppRoute | undefined {
  const p = path.length > 1 ? path.replace(/\/+$/, '') : path;
  return ROUTES.find((r) => r.path === p);
}
