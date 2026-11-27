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

// ---- Wayfold units (see handoff/arch/endpoints.md): minutes from midnight, metres, ISO dates.
/** Minutes from local midnight -> "08:30"; >= 1440 (after midnight) -> "00:30+1". */
export function clock(min: Maybe<number>): string {
  if (min == null) return NA;
  const day = Math.floor(min / 1440);
  const m = ((min % 1440) + 1440) % 1440;
  const s = `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
  return day > 0 ? `${s}+${day}` : s;
}
/** "08:30" -> 510; null when not a valid 24 h time. `max` allows close times past midnight (e.g. 30:00). */
export function parseClock(s: string, max = 1439): number | null {
  const m = /^(\d{1,2}):(\d{2})$/.exec(s.trim());
  if (!m) return null;
  const h = Number(m[1]);
  const mm = Number(m[2]);
  if (mm > 59) return null;
  const v = h * 60 + mm;
  return v > max ? null : v;
}
/** Metres -> "1.2 km" (or "850 m" below 1 km). */
export function km(m: Maybe<number>): string {
  if (m == null) return NA;
  return m < 1000 ? `${Math.round(m)} m` : `${decimal(m / 1000, 1)} km`;
}
/** Short minutes -> "45m" / "1h 30m" (stop durations). */
export function mins(min: Maybe<number>): string {
  if (min == null) return NA;
  const h = Math.floor(min / 60);
  const m = min % 60;
  return h === 0 ? `${m}m` : m === 0 ? `${h}h` : `${h}h ${m}m`;
}
/** Whole dollars for budgets/spend: 21200 -> "$212". */
export function dollars(cents: Maybe<number>): string {
  if (cents == null) return NA;
  return new Intl.NumberFormat(LOCALE, { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }).format(cents / 100);
}
function isoDate(iso: string): Date {
  return new Date(`${iso}T00:00:00Z`);
}
/** "2026-03-14" -> "Sat 14 Mar". */
export function dayDate(iso: Maybe<string>): string {
  if (!iso) return NA;
  const d = isoDate(iso);
  const wd = new Intl.DateTimeFormat('en-GB', { weekday: 'short', timeZone: TIME_ZONE }).format(d);
  const dm = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', timeZone: TIME_ZONE }).format(d);
  return `${wd} ${dm}`;
}
/** "Fri 13 – Sun 15 Mar" style range. */
export function dateRange(start: Maybe<string>, end: Maybe<string>): string {
  if (!start) return NA;
  if (!end || end === start) return dayDate(start);
  return `${dayDate(start).replace(/ \w+$/, (m) => (start.slice(5, 7) === end.slice(5, 7) ? '' : m))} – ${dayDate(end)}`;
}
/** Long range for labels: "13 to 15 March". */
export function dateRangeLong(start: Maybe<string>, end: Maybe<string>): string {
  if (!start) return NA;
  const f = (iso: string, month: boolean) =>
    new Intl.DateTimeFormat('en-GB', { day: 'numeric', ...(month ? { month: 'long' } : {}), timeZone: TIME_ZONE }).format(isoDate(iso));
  if (!end || end === start) return f(start, true);
  return `${f(start, start.slice(5, 7) !== end.slice(5, 7))} to ${f(end, true)}`;
}
/** ISO date + n days (calendar display only). */
export function addDays(iso: string, n: number): string {
  const d = isoDate(iso);
  d.setUTCDate(d.getUTCDate() + n);
  return d.toISOString().slice(0, 10);
}
export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}
