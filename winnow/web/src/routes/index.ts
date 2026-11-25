// Route table: drives the nav rail, page titles, g-key shortcuts and the router outlet in App.svelte.
import type { Component } from 'svelte';
import Search from './Search.svelte';
import Review from './Review.svelte';
import Privilege from './Privilege.svelte';
import Productions from './Productions.svelte';
import MatterScreen from './Matter.svelte';

export interface AppRoute {
  path: string;
  /** Nav label. */
  label: string;
  /** document.title prefix and top-bar title (defaults to label). */
  title?: string;
  component: Component;
  /** Show in the nav rail (default true). */
  nav?: boolean;
  /** "g then <key>" shortcut. */
  key?: string;
}

export const ROUTES: AppRoute[] = [
  { path: '/search', label: 'Search', component: Search, key: 's' },
  { path: '/review', label: 'Review', component: Review, key: 'r' },
  { path: '/privilege', label: 'Privilege', component: Privilege, key: 'p' },
  { path: '/productions', label: 'Produce', title: 'Productions', component: Productions, key: 'o' },
  { path: '/matter', label: 'Matter', component: MatterScreen, key: 'm' },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = '/search';

export function matchRoute(path: string): AppRoute | undefined {
  const p = path.length > 1 ? path.replace(/\/+$/, '') : path;
  if (p === '/') return ROUTES[0];
  return ROUTES.find((r) => r.path === p);
}
