/** Presentation-only formatting of numbers the API already computed. No statistics here. */
export const dash = '—';
export function f2(n: number | null | undefined): string {
  return n === null || n === undefined || Number.isNaN(n) ? dash : n.toFixed(2);
}
export function f1(n: number | null | undefined): string {
  return n === null || n === undefined || Number.isNaN(n) ? dash : n.toFixed(1);
}
export function pct(n: number | null | undefined, digits = 0): string {
  return n === null || n === undefined || Number.isNaN(n) ? dash : (n * 100).toFixed(digits) + '%';
}
export function int(n: number | null | undefined): string {
  return n === null || n === undefined ? dash : Math.round(n).toLocaleString('en-US');
}
/** Formats a Stat by its trace key: rates as %, counts as ints, the rest 2 dp. */
export function statText(key: string, v: number | null | undefined): string {
  if (key === 'n' || key.endsWith('count')) return int(v);
  if (key.includes('rate') || key.includes('share')) return pct(v);
  return f2(v);
}
const dtf = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
const df = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
export function dateTime(s: string | null | undefined): string {
  return s ? dtf.format(new Date(s)) : dash;
}
export function date(s: string | null | undefined): string {
  return s ? df.format(new Date(s)) : dash;
}
export function windowText(a: string, b: string): string {
  return `${dateTime(a)} – ${dateTime(b)}`;
}
export function ago(ts: number, now: number): string {
  const s = Math.max(0, Math.round((now - ts) / 1000));
  if (s < 60) return `${s} s ago`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  return `${Math.round(m / 60)} h ago`;
}
export function levelLabel(l: string): string {
  return l.charAt(0).toUpperCase() + l.slice(1);
}
export function statusLabel(s: string): string {
  return s === 'in_review' ? 'In review' : s === 'not_started' ? 'Not started' : s === 'in_progress' ? 'In progress' : s.charAt(0).toUpperCase() + s.slice(1);
}
export function multiplierText(m: number): string {
  return `${Number.isInteger(m) ? m.toFixed(0) : String(m)}x time`;
}
