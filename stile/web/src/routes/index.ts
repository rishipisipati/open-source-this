// Route table: drives the top nav, page titles, g-key shortcuts and the router outlet in App.svelte.
// `path` is matched exactly; screens keep their state in the query string (e.g. /solver?w=3).
import type { Component } from 'svelte';
import type { Role } from '../lib/api/types';
import Workspaces from './Workspaces.svelte';
import Solver from './Solver.svelte';
import ClassLive from './ClassLive.svelte';
import SkillsReport from './SkillsReport.svelte';
import Templates from './Templates.svelte';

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
  /** Who may open it (nav, shortcuts and the route guard follow this). */
  role: Role;
}

export const ROUTES: AppRoute[] = [
  { path: '/workspaces', label: 'Workspaces', component: Workspaces, key: 'w', role: 'student' },
  { path: '/solver', label: 'Solver', component: Solver, key: 's', role: 'student' },
  { path: '/class', label: 'Class live', component: ClassLive, key: 'c', role: 'teacher' },
  { path: '/skills', label: 'Skills report', component: SkillsReport, key: 'k', role: 'teacher' },
  { path: '/templates', label: 'Problem templates', component: Templates, key: 'p', role: 'teacher' },
];

/** Where sign-in lands when there is no ?next=, per role. */
export function homeFor(role: Role | undefined): string {
  return role === 'teacher' ? '/class' : '/workspaces';
}

export function routesFor(role: Role | undefined): AppRoute[] {
  return ROUTES.filter((r) => r.role === role);
}

export function matchRoute(path: string): AppRoute | undefined {
  const p = path.length > 1 ? path.replace(/\/+$/, '') : path;
  return ROUTES.find((r) => r.path === p);
}
