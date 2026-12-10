// Display formatting only (numbers, money, dates, durations). Domain math belongs in the API.
// Locale and time zone are fixed so screenshots and tests are deterministic; change per project.
export const LOCALE = 'en-US';
export const TIME_ZONE = 'UTC';
export const NA = 'n/a';

const intFmt = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 0 });

type Maybe<T> = T | null | undefined;

export function int(n: Maybe<number>): string {
  return n == null ? NA : intFmt.format(n);
}
/** Fixed decimals, e.g. decimal(3.14159, 2) -> "3.14". */
export function decimal(n: Maybe<number>, digits = 2): string {
  return n == null ? NA : new Intl.NumberFormat(LOCALE, { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
}
/** Ratio 0..1 -> "42%" (or with digits). */
export function percent(ratio: Maybe<number>, digits = 0): string {
  return ratio == null ? NA : new Intl.NumberFormat(LOCALE, { style: 'percent', maximumFractionDigits: digits, minimumFractionDigits: digits }).format(ratio);
}
/** Integer minor units (cents) -> "$1,234.50". Integer math, no float drift. */
export function money(cents: Maybe<number>, currency = 'USD'): string {
  if (cents == null) return NA;
  const f = new Intl.NumberFormat(LOCALE, { style: 'currency', currency });
  const digits = f.resolvedOptions().maximumFractionDigits ?? 2;
  return f.format(cents / 10 ** digits);
}
/** Compact numbers: 12_300 -> "12.3K". */
export function compact(n: Maybe<number>): string {
  return n == null ? NA : new Intl.NumberFormat(LOCALE, { notation: 'compact', maximumFractionDigits: 1 }).format(n);
}

function d(v: string | Date): Date {
  return typeof v === 'string' ? new Date(v) : v;
}
/** "Nov 23, 2026" */
export function date(v: Maybe<string | Date>): string {
  return v == null ? NA : new Intl.DateTimeFormat(LOCALE, { dateStyle: 'medium', timeZone: TIME_ZONE }).format(d(v));
}
/** "Nov 23, 2026, 06:00" */
export function dateTime(v: Maybe<string | Date>): string {
  return v == null
    ? NA
    : new Intl.DateTimeFormat(LOCALE, { dateStyle: 'medium', timeStyle: 'short', hourCycle: 'h23', timeZone: TIME_ZONE }).format(d(v));
}
/** "06:00" */
export function time(v: Maybe<string | Date>): string {
  return v == null ? NA : new Intl.DateTimeFormat(LOCALE, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23', timeZone: TIME_ZONE }).format(d(v));
}
/** Minutes -> "6 h 20 m" / "45 m" / "-1 h". */
export function duration(min: Maybe<number>): string {
  if (min == null) return NA;
  const neg = min < 0;
  const a = Math.abs(Math.round(min));
  const h = Math.floor(a / 60);
  const m = a % 60;
  const s = h === 0 ? `${m} m` : m === 0 ? `${h} h` : `${h} h ${String(m).padStart(2, '0')} m`;
  return neg ? `-${s}` : s;
}
/** "3 minutes ago" / "in 2 days" relative to now (or `from`). */
export function relative(v: Maybe<string | Date>, from: Date = new Date()): string {
  if (v == null) return NA;
  const secs = Math.round((d(v).getTime() - from.getTime()) / 1000);
  const rtf = new Intl.RelativeTimeFormat(LOCALE, { numeric: 'auto' });
  const units: [Intl.RelativeTimeFormatUnit, number][] = [['day', 86400], ['hour', 3600], ['minute', 60]];
  for (const [u, s] of units) if (Math.abs(secs) >= s) return rtf.format(Math.round(secs / s), u);
  return rtf.format(secs, 'second');
}
export function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** P(L) 0..1 -> whole percent for skill bars ("41"). Display only. */
export function pct(p: number): number {
  return Math.round(p * 100);
}
/** P(L) as a heatmap cell: ".41", "1.0", or "–" when there is no data. */
export function pl(p: number | null | undefined): string {
  if (p == null) return '–';
  if (p >= 0.995) return '1.0';
  return p.toFixed(2).replace(/^0/, '');
}
/** Seconds -> "2 min" (rounded down, at least 1). */
export function minutes(s: number): string {
  return `${Math.max(1, Math.floor(s / 60))} min`;
}
