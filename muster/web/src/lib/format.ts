import type { Schemas } from './api/client';

export const pct = (v: number | null | undefined, digits = 0) =>
  v === null || v === undefined || Number.isNaN(v) ? '–' : `${v.toFixed(digits)}%`;

export function ago(ts: string | null | undefined, now = Date.now()): string {
  if (!ts) return 'never';
  const s = Math.max(0, Math.round((now - Date.parse(ts)) / 1000));
  if (s < 60) return `${s}s ago`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 48) return `${h} h ago`;
  return `${Math.round(h / 24)} d ago`;
}

/** compact age without "ago" for table columns */
export function age(ts: string | null | undefined, now = Date.now()): string {
  if (!ts) return '–';
  const s = Math.max(0, Math.round((now - Date.parse(ts)) / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min`;
  const h = Math.round(m / 60);
  if (h < 48) return `${h} h`;
  return `${Math.round(h / 24)} d`;
}

export function duration(seconds: number): string {
  if (seconds < 60) return `${Math.round(seconds)} seconds`;
  const m = Math.round(seconds / 60);
  if (m < 120) return `${m} minute${m === 1 ? '' : 's'}`;
  const h = Math.round(m / 6) / 10;
  return `${h} hours`;
}

export function uptime(seconds: number): string {
  const d = Math.floor(seconds / 86400);
  const h = Math.floor((seconds % 86400) / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return d > 0 ? `${d}d ${h}h` : h > 0 ? `${h}h ${m}m` : `${m}m`;
}

export const time = (ts: string | null | undefined) =>
  ts ? new Date(ts).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : '–';
export const timeSec = (ts: string | null | undefined) =>
  ts ? new Date(ts).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }) : '–';
export const dateTime = (ts: string | null | undefined) =>
  ts ? new Date(ts).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : '–';
export const date = (ts: string | null | undefined) =>
  ts ? new Date(ts).toLocaleDateString([], { year: 'numeric', month: 'short', day: 'numeric' }) : '–';

export const osLabel: Record<Schemas['Os'], string> = { windows: 'Windows', macos: 'macOS', linux: 'Linux' };
export const roleLabel: Record<Schemas['Role'], string> = { workstation: 'workstation', server: 'server' };
export const metricLabel: Record<Schemas['Metric'], string> = { cpu: 'CPU', mem: 'Memory', disk_free: 'Disk free' };
export const ringLabel: Record<Schemas['Ring'], string> = { canary: 'Canary', early: 'Early', broad: 'Broad' };
export const healthWord = ['healthy', 'nominal', 'warning', 'high', 'critical'] as const;

export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

export function debounce<A extends unknown[]>(fn: (...a: A) => void, ms = 150) {
  let t: ReturnType<typeof setTimeout> | undefined;
  const d = (...a: A) => {
    clearTimeout(t);
    t = setTimeout(() => fn(...a), ms);
  };
  d.cancel = () => clearTimeout(t);
  return d;
}

/** subsequence fuzzy match; returns matched indices or null */
export function fuzzy(q: string, text: string): number[] | null {
  if (!q) return [];
  const t = text.toLowerCase();
  const out: number[] = [];
  let j = 0;
  for (const ch of q.toLowerCase()) {
    if (ch === ' ') continue;
    const k = t.indexOf(ch, j);
    if (k < 0) return null;
    out.push(k);
    j = k + 1;
  }
  return out;
}

export function isTypingTarget(e: Event): boolean {
  const el = e.target as HTMLElement | null;
  if (!el || !el.tagName) return false;
  return el.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName);
}
