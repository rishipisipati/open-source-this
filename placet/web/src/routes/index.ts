// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// `path` is matched exactly, except `:name` segments (e.g. /cases/:id); use query strings for state.
import type { Component } from 'svelte';
import Worklist from './Worklist.svelte';
import CaseReview from './CaseReview.svelte';
import Policies from './Policies.svelte';
import Insights from './Insights.svelte';
import Audit from './Audit.svelte';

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
  /** Nav item highlighted while this route is shown (for nav: false routes). */
  parent?: string;
}

export const ROUTES: AppRoute[] = [
  { path: '/', label: 'Worklist', component: Worklist, key: 'w' },
  { path: '/cases/:id', label: 'Case review', component: CaseReview, nav: false, parent: '/' },
  { path: '/policies', label: 'Policies', component: Policies, key: 'p' },
  { path: '/insights', label: 'Insights', component: Insights, key: 'i' },
  { path: '/audit', label: 'Audit log', component: Audit, key: 'a' },
];

/** Where sign-in lands when there is no ?next=. */
export const HOME = ROUTES[0]?.path ?? '/';

function norm(path: string): string {
  return path.length > 1 ? path.replace(/\/+$/, '') : path;
}

function matches(pattern: string, path: string): Record<string, string> | null {
  const a = pattern.split('/');
  const b = path.split('/');
  if (a.length !== b.length) return null;
  const out: Record<string, string> = {};
  for (let i = 0; i < a.length; i++) {
    const p = a[i] as string;
    const v = b[i] as string;
    if (p.startsWith(':')) {
      if (!v) return null;
      out[p.slice(1)] = decodeURIComponent(v);
    } else if (p !== v) return null;
  }
  return out;
}

export function matchRoute(path: string): AppRoute | undefined {
  const p = norm(path);
  return ROUTES.find((r) => matches(r.path, p) !== null);
}

export function routeParams(path: string): Record<string, string> {
  const p = norm(path);
  for (const r of ROUTES) {
    const m = matches(r.path, p);
    if (m) return m;
  }
  return {};
}
