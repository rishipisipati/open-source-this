// Display formatting only (numbers and dates). Domain math belongs in the API.
// Locale and time zone are fixed so screenshots and tests are deterministic; change per project.
export const LOCALE = 'en-US';
export const TIME_ZONE = 'UTC';
export const NA = 'n/a';

const intFmt = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 0 });

type Maybe<T> = T | null | undefined;

export function int(n: Maybe<number>): string {
  return n == null ? NA : intFmt.format(n);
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
