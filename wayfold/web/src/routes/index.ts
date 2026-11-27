// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// `path` is matched segment by segment; `:id` segments are params (read with routeParams()).
// Routes with `:id` are trip-scoped: the nav shows them only once a trip has been opened.
import type { Component } from 'svelte';
import Trips from './Trips.svelte';
import Planner from './Planner.svelte';
import Discover from './Discover.svelte';
import Party from './Party.svelte';
import Places from './Places.svelte';
import { tripContext } from '../lib/stores/trip.svelte';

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
  { path: '/', label: 'Trips', component: Trips, key: 't' },
  { path: '/trips/:id', label: 'Planner', component: Planner, key: 'p' },
  { path: '/trips/:id/discover', label: 'Discover', component: Discover, key: 'd' },
  { path: '/trips/:id/party', label: 'Party', component: Party, key: 'y' },
  { path: '/places', label: 'Places', component: Places, key: 'l' },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = ROUTES[0]?.path ?? '/';

function split(p: string): string[] {
  return p.split('/').filter(Boolean);
}

export function routeParams(route: AppRoute, path: string): Record<string, string> | null {
  const a = split(route.path);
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
  return ROUTES.find((r) => routeParams(r, path) !== null);
}

/** Concrete href for a route, filling `:id` with the open trip; null when no trip is open. */
export function hrefFor(route: AppRoute): string | null {
  if (!route.path.includes(':id')) return route.path;
  const id = tripContext.id;
  return id == null ? null : route.path.replace(':id', String(id));
}

/** Trip id of a trip-scoped path (/trips/12, /trips/12/party), else null. */
export function pathTripId(path: string): number | null {
  const m = /^\/trips\/(\d+)(\/|$)/.exec(path);
  return m ? Number(m[1]) : null;
}
