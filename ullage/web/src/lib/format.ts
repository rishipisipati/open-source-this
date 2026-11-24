// Display formatting only. Every domain number comes from the API.
const galFmt = new Intl.NumberFormat('en-US');
const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

export const NA = 'n/a';

export function int(n: number | null | undefined): string {
  return n == null ? NA : galFmt.format(n);
}
export function gal(n: number | null | undefined): string {
  return n == null ? NA : `${galFmt.format(n)} gal`;
}
/** micro-dollars per gallon -> "2.3417" (4 decimals, integer math). */
export function micros4(m: number | null | undefined): string {
  if (m == null) return NA;
  const neg = m < 0;
  const abs = Math.abs(Math.round(m / 100)); // 1e-4 dollars
  const whole = Math.floor(abs / 10000);
  const frac = String(abs % 10000).padStart(4, '0');
  return `${neg ? '-' : ''}${whole}.${frac}`;
}
export function perGal(m: number | null | undefined): string {
  return m == null ? NA : `$${micros4(m)}/gal`;
}
export function signedMicros(m: number): string {
  return `${m >= 0 ? '+' : '-'}$${micros4(Math.abs(m))}`;
}
export function cents(c: number | null | undefined): string {
  if (c == null) return NA;
  const neg = c < 0;
  const abs = Math.abs(c);
  return `${neg ? '-' : ''}$${galFmt.format(Math.floor(abs / 100))}.${String(abs % 100).padStart(2, '0')}`;
}
/** "2.3417" -> 2341700 micros, or null when not a 4-decimal price. */
export function parsePrice(s: string): number | null {
  const m = /^\s*\$?(\d{1,2})(?:\.(\d{1,4}))?\s*$/.exec(s);
  if (!m) return null;
  const whole = Number(m[1]);
  const frac = Number((m[2] ?? '').padEnd(4, '0'));
  return whole * 1_000_000 + frac * 100;
}

// Times are shown in UTC: the API's sim clock and plan window are UTC.
function d(iso: string | Date): Date {
  return typeof iso === 'string' ? new Date(iso) : iso;
}
const p2 = (n: number) => String(n).padStart(2, '0');
export function hm(iso: string | Date | null | undefined): string {
  if (iso == null) return NA;
  const x = d(iso);
  return `${p2(x.getUTCHours())}:${p2(x.getUTCMinutes())}`;
}
export function dayHm(iso: string | Date | null | undefined): string {
  if (iso == null) return NA;
  const x = d(iso);
  return `${DAYS[x.getUTCDay()]} ${x.getUTCDate()} ${MONTHS[x.getUTCMonth()]} ${hm(x)}`;
}
export function dayShort(iso: string | Date): string {
  const x = d(iso);
  return `${DAYS[x.getUTCDay()]} ${x.getUTCDate()} ${MONTHS[x.getUTCMonth()]}`;
}
export function dateLabel(isoDate: string): string {
  const x = new Date(`${isoDate}T00:00:00Z`);
  return `${x.getUTCDate()} ${MONTHS[x.getUTCMonth()]}`;
}
/** minutes -> "6 h 20 m" / "45 m" */
export function dur(min: number | null | undefined): string {
  if (min == null) return NA;
  const neg = min < 0;
  const a = Math.abs(Math.round(min));
  const h = Math.floor(a / 60);
  const m = a % 60;
  const s = h === 0 ? `${m} m` : m === 0 ? `${h} h` : `${h} h ${p2(m)} m`;
  return neg ? `-${s}` : s;
}
export function hours(min: number | null | undefined): string {
  return min == null ? NA : `${Math.floor(min / 60)} h`;
}
export function km(m: number): string {
  return `${galFmt.format(Math.round(m / 1000))} km`;
}
export function statusLabel(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}
