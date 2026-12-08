// Formatting only. Every number shown comes from the API as-is.

const intFmt = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });
const oneDp = new Intl.NumberFormat('en-US', { minimumFractionDigits: 1, maximumFractionDigits: 1 });

export function int(n: number | null | undefined): string {
  return n === null || n === undefined ? '–' : intFmt.format(n);
}

/** One decimal, for LH/min and medians that may be fractional. */
export function dec1(n: number | null | undefined): string {
  return n === null || n === undefined ? '–' : oneDp.format(n);
}

/** Medians can be x.5; show an integer when whole, else one decimal. */
export function med(n: number | null | undefined): string {
  if (n === null || n === undefined) return '–';
  return Number.isInteger(n) ? intFmt.format(n) : oneDp.format(n);
}

export function signed(n: number, fmt: (v: number) => string = int): string {
  if (n > 0) return '+' + fmt(n);
  if (n < 0) return '−' + fmt(-n);
  return fmt(0);
}

/** Game clock m:ss (minutes are not padded, as in Dota). */
export function clock(t: number | null | undefined): string {
  if (t === null || t === undefined) return '–';
  const neg = t < 0;
  const a = Math.abs(Math.trunc(t));
  const m = Math.floor(a / 60);
  const s = a % 60;
  return (neg ? '−' : '') + m + ':' + String(s).padStart(2, '0');
}

/** Spoken clock for aria text: "18:10" reads fine, but keep a helper for clarity. */
export const clockText = clock;

/** Durations: 45s, 2m40s, 3 min. */
export function dur(s: number | null | undefined): string {
  if (s === null || s === undefined) return '–';
  const a = Math.abs(Math.round(s));
  if (a < 60) return `${a}s`;
  const m = Math.floor(a / 60);
  const r = a % 60;
  return r === 0 ? `${m} min` : `${m}m${String(r).padStart(2, '0')}s`;
}

/** Axis label in thousands: 12k, 1.5k, 800. */
export function kfmt(n: number): string {
  if (Math.abs(n) < 1000) return String(Math.round(n));
  const k = n / 1000;
  return (Number.isInteger(k) ? k.toFixed(0) : k.toFixed(1)) + 'k';
}

const dateFmt = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric' });
const timeFmt = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' });

export function date(iso: string): string {
  return dateFmt.format(new Date(iso));
}
export function dateTime(iso: string): string {
  const d = new Date(iso);
  return `${dateFmt.format(d)}, ${timeFmt.format(d)}`;
}

export function ageMs(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return '–';
  if (ms < 10_000) return `${(ms / 1000).toFixed(1)}s`;
  if (ms < 120_000) return `${Math.round(ms / 1000)}s`;
  return dur(Math.round(ms / 1000));
}

export function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

export function teamName(team: string | null | undefined): string {
  return team === 'radiant' ? 'Radiant' : team === 'dire' ? 'Dire' : 'Unknown side';
}

export function resultWord(r: string): string {
  return r === 'win' ? 'Win' : r === 'loss' ? 'Loss' : 'No result';
}

export function plural(n: number, one: string, many = one + 's'): string {
  return `${int(n)} ${n === 1 ? one : many}`;
}
