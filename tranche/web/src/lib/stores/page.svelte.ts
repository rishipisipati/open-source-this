/** Per-page chrome the shell renders: breadcrumbs, a status pill and top-bar actions. */
import type { Snippet } from 'svelte';

export interface Crumb {
  label: string;
  href?: string;
}
export interface StatusPill {
  text: string;
  tone: 'trace' | 'muted' | 'warn';
}

class PageChrome {
  crumbs = $state<Crumb[]>([]);
  status = $state<StatusPill | null>(null);
  actions = $state<Snippet | null>(null);
  title = $state('');

  set(c: { crumbs: Crumb[]; title: string; status?: StatusPill | null; actions?: Snippet | null }): void {
    this.crumbs = c.crumbs;
    this.title = c.title;
    this.status = c.status ?? null;
    this.actions = c.actions ?? null;
  }
}
export const page = new PageChrome();
