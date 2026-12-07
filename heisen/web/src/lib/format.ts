// Presentation helpers only. No domain logic: rates, classification and risk come from the API.

const nf = new Intl.NumberFormat('en-US');
export const num = (n: number | null | undefined): string => (n == null ? '–' : nf.format(n));

/** Fraction 0..1 from the API to a whole percent label. */
export function pct(f: number | null | undefined, digits = 0): string {
  if (f == null || Number.isNaN(f)) return '–';
  return `${(f * 100).toFixed(digits)}%`;
}

export const sha7 = (sha: string | null | undefined): string => (sha ? sha.slice(0, 7) : '–');

export function duration(ms: number | null | undefined): string {
  if (ms == null) return '–';
  if (ms < 1000) return `${Math.round(ms)} ms`;
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(s < 10 ? 1 : 0)} s`;
  const m = Math.floor(s / 60);
  const rs = Math.round(s % 60);
  if (m < 60) return rs ? `${m}m ${rs}s` : `${m}m`;
  const h = Math.floor(m / 60);
  return `${h}h ${m % 60}m`;
}

export const minutes = (ms: number): number => Math.round(ms / 60000);

export function hoursApprox(ms: number): string {
  const h = ms / 3_600_000;
  return h < 1 ? `about ${Math.round(ms / 60000)} min` : `about ${num(Math.round(h))} h`;
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

export function shortDate(iso: string | null | undefined): string {
  if (!iso) return '–';
  const d = new Date(iso);
  return `${d.getDate()} ${MONTHS[d.getMonth()]}`;
}

export function dateTime(iso: string | null | undefined): string {
  if (!iso) return '–';
  const d = new Date(iso);
  const hh = String(d.getHours()).padStart(2, '0');
  const mm = String(d.getMinutes()).padStart(2, '0');
  return `${d.getDate()} ${MONTHS[d.getMonth()]}, ${hh}:${mm}`;
}

/** "2 min ago", "in 3 days", "tomorrow", "3 days ago". */
export function relative(iso: string | null | undefined, now = Date.now()): string {
  if (!iso) return 'never';
  const diff = new Date(iso).getTime() - now;
  const abs = Math.abs(diff);
  const future = diff > 0;
  const min = 60_000;
  const hour = 60 * min;
  const day = 24 * hour;
  let label: string;
  if (abs < min) return 'just now';
  if (abs < hour) label = `${Math.round(abs / min)} min`;
  else if (abs < day) label = `${Math.round(abs / hour)} h`;
  else {
    const days = Math.round(abs / day);
    if (days === 1) return future ? 'tomorrow' : 'yesterday';
    label = `${days} days`;
  }
  return future ? `in ${label}` : `${label} ago`;
}

export function daysUntil(iso: string, now = Date.now()): number {
  return (new Date(iso).getTime() - now) / 86_400_000;
}

/** Local date (yyyy-mm-dd) n days from today, for <input type="date">. */
export function dateInputFromNow(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() + days);
  return toDateInput(d);
}
export function toDateInput(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}
/** End of the chosen local day, as RFC 3339 UTC. */
export function dateInputToIso(v: string): string {
  const [y, m, d] = v.split('-').map(Number);
  return new Date(y, m - 1, d, 23, 59, 0).toISOString();
}

export function initials(name: string | null | undefined): string {
  if (!name) return '?';
  const parts = name
    .replace(/@.*/, '')
    .split(/[\s._-]+/)
    .filter(Boolean);
  return ((parts[0]?.[0] ?? '?') + (parts[1]?.[0] ?? '')).toUpperCase();
}

export const plural = (n: number, one: string, many = `${one}s`): string =>
  `${num(n)} ${n === 1 ? one : many}`;

/** Suite label for dense rows: drop the test-file extension ("checkout/coupon.spec.ts" -> "checkout/coupon"). */
export function suiteShort(suite: string): string {
  return suite.replace(/(\.(spec|test|e2e))?\.(c|m)?[jt]sx?$|\.py$|_test\.go$|\.rs$|\.java$|\.kt$|\.rb$/, '');
}
