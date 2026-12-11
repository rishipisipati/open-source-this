// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// `path` is matched segment by segment; `:name` segments are parameters (read with routeParam).
import type { Component } from 'svelte';
import Garage from './Garage.svelte';
import Ride from './Ride.svelte';
import RideVr from './RideVr.svelte';
import RideResults from './RideResults.svelte';
import Banks from './Banks.svelte';
import BankDetail from './BankDetail.svelte';
import Progress from './Progress.svelte';
import Trophies from './Trophies.svelte';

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
  /** Render the app chrome (TopBar). Default true; the Ride is full-viewport. */
  chrome?: boolean;
}

export const ROUTES: AppRoute[] = [
  { path: '/', label: 'Garage', component: Garage, key: 'h' },
  { path: '/banks', label: 'Banks', component: Banks, key: 'b' },
  { path: '/progress', label: 'Progress', component: Progress, key: 'p' },
  { path: '/trophies', label: 'Trophies', title: 'Trophy room', component: Trophies, key: 't' },
  { path: '/banks/:id', label: 'Bank', component: BankDetail, nav: false },
  { path: '/ride/:bank', label: 'Ride', component: Ride, nav: false, chrome: false },
  { path: '/vr/:bank', label: 'VR ride', component: RideVr, nav: false, chrome: false },
  { path: '/rides/:id', label: 'Ride results', component: RideResults, nav: false },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = ROUTES[0]?.path ?? '/';

function split(p: string): string[] {
  return p.split('/').filter(Boolean);
}

function matches(pattern: string, path: string): Record<string, string> | null {
  const a = split(pattern);
  const b = split(path);
  if (a.length !== b.length) return null;
  const out: Record<string, string> = {};
  for (let i = 0; i < a.length; i++) {
    const seg = a[i] as string;
    const val = b[i] as string;
    if (seg.startsWith(':')) out[seg.slice(1)] = decodeURIComponent(val);
    else if (seg !== val) return null;
  }
  return out;
}

export function matchRoute(path: string): AppRoute | undefined {
  return ROUTES.find((r) => matches(r.path, path) != null);
}

/** Numeric path parameter of the current route (e.g. routeParam(router.path, 'id')); null if absent or not a positive integer. */
export function routeParam(path: string, name: string): number | null {
  const r = matchRoute(path);
  const v = r ? matches(r.path, path)?.[name] : undefined;
  const n = v == null ? NaN : Number(v);
  return Number.isInteger(n) && n > 0 ? n : null;
}
