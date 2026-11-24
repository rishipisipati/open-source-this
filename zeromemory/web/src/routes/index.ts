// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// FRONTEND: add one entry per screen. `path` is matched exactly; use query strings for state.
import type { Component } from 'svelte';
import Call from './Call.svelte';
import Personas from './Personas.svelte';
import Voices from './Voices.svelte';
import Vow from './Vow.svelte';
import Engines from './Engines.svelte';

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
  { path: '/', label: 'Call', component: Call, key: 'c' },
  { path: '/personas', label: 'Personas', component: Personas, key: 'p' },
  { path: '/voices', label: 'Voices', component: Voices, key: 'v' },
  { path: '/vow', label: 'The Vow', component: Vow, key: 'w' },
  { path: '/engines', label: 'Engines', component: Engines, key: 'e' },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = ROUTES[0]?.path ?? '/';

export function matchRoute(path: string): AppRoute | undefined {
  const p = path.length > 1 ? path.replace(/\/+$/, '') : path;
  return ROUTES.find((r) => r.path === p);
}
