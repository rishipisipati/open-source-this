import type { Label, Role, BlockReason, PrincipalRef } from './api/types';

const nf = new Intl.NumberFormat('en-US');
export const num = (n: number): string => nf.format(n);

export function bytes(n: number | undefined | null): string {
  if (n === undefined || n === null) return '';
  if (n < 1024) return `${n} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let v = n / 1024;
  let u = 0;
  while (v >= 1024 && u < units.length - 1) {
    v /= 1024;
    u++;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[u]}`;
}

export const LABELS: Label[] = ['public', 'internal', 'confidential', 'restricted'];
export const ROLES: Role[] = ['previewer', 'viewer', 'editor', 'manager'];

export const cap = (s: string): string => (s ? s[0]!.toUpperCase() + s.slice(1) : s);
export const labelName = (l: Label): string => cap(l);
export const roleName = (r: Role): string => cap(r);
export const roleRank = (r: Role): number => ROLES.indexOf(r) + 1;

export const REASON_TEXT: Record<BlockReason, string> = {
  label_blocks_external: 'label blocks external guests',
  label_blocks_agents: 'label blocks agents',
  label_blocks_links: 'label blocks links',
  outside_agent_scope: 'outside agent scope',
  owner_lacks_access: 'owner lacks access',
};

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${num(n)} ${n === 1 ? one : many}`;
}

export function relativeTime(iso: string, now = Date.now()): string {
  const t = new Date(iso).getTime();
  const s = Math.round((now - t) / 1000);
  if (s < 45) return 'just now';
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} h ago`;
  const d = Math.round(h / 24);
  if (d < 30) return `${d} d ago`;
  return shortDate(iso);
}

const df = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', year: 'numeric' });
const dtf = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false });
export const shortDate = (iso: string): string => df.format(new Date(iso));
export const dateTime = (iso: string): string => dtf.format(new Date(iso));

export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  const a = parts[0]?.[0] ?? '';
  const b = parts.length > 1 ? (parts[parts.length - 1]?.[0] ?? '') : (parts[0]?.[1] ?? '');
  return (a + b).toUpperCase();
}

export type PrincipalKindUI = 'person' | 'guest' | 'group' | 'agent';
export function principalKind(p: Pick<PrincipalRef, 'kind' | 'external'>): PrincipalKindUI {
  if (p.kind === 'group') return 'group';
  if (p.kind === 'agent') return 'agent';
  return p.external ? 'guest' : 'person';
}

/** Presentation bucket for an API-computed reach_pct (the API owns the number). */
export function reachBucket(pct: number): 'none' | '1' | '2' | '3' | 'full' {
  if (pct <= 0) return 'none';
  if (pct <= 25) return '1';
  if (pct <= 60) return '2';
  if (pct < 100) return '3';
  return 'full';
}

/** Path of the parent folder, e.g. "/Finance/Close" for "/Finance/Close/q3.csv". */
export function parentPath(path: string): string {
  const i = path.lastIndexOf('/');
  return i <= 0 ? '/' : path.slice(0, i);
}

export const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);
export const modKey = isMac ? '⌘' : 'Ctrl';
