// The ONE place money, basis points and counts are turned into text. Inputs are integers from the API.

const intFmt = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });
const centsFmt = new Intl.NumberFormat('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

export type MoneyMode = 'aggregate' | 'unit';

/**
 * Money from integer cents. aggregate: whole dollars ("$9,420", "-$31"); unit: 2 decimals ("$12.40").
 * signed adds "+" for positive values (deltas).
 */
export function money(cents: number | null | undefined, mode: MoneyMode = 'aggregate', signed = false): string {
  if (cents === null || cents === undefined) return '—';
  const neg = cents < 0;
  const abs = Math.abs(cents);
  const body = mode === 'unit' ? centsFmt.format(abs / 100) : intFmt.format(Math.round(abs / 100));
  const sign = neg ? '-' : signed && cents > 0 ? '+' : '';
  return `${sign}$${body}`;
}

export type BpsAs = 'pct' | 'roi' | 'pts';

/**
 * Basis points (10000 = 100% = 1.00x). pct: "52%", roi: "2.62x", pts: "-4 pts" (difference of two rates).
 * signed adds "+" for positive values. null renders an em dash.
 */
export function bps(value: number | null | undefined, as: BpsAs = 'pct', signed = false): string {
  if (value === null || value === undefined) return '—';
  const sign = value < 0 ? '-' : signed && value > 0 ? '+' : '';
  const abs = Math.abs(value);
  switch (as) {
    case 'roi':
      return `${sign}${(abs / 10000).toFixed(2)}x`;
    case 'pts':
      return `${sign}${intFmt.format(Math.round(abs / 100))} pts`;
    default: {
      const pct = abs / 100;
      const digits = pct !== 0 && pct < 10 && !Number.isInteger(pct) ? 1 : 0;
      return `${sign}${pct.toFixed(digits)}%`;
    }
  }
}

export function count(n: number | null | undefined, signed = false): string {
  if (n === null || n === undefined) return '—';
  const sign = n < 0 ? '-' : signed && n > 0 ? '+' : '';
  return sign + intFmt.format(Math.abs(n));
}

/** Compact counts for dense chips: 22,400 stays exact; 1.2M above a million. */
export function compact(n: number | null | undefined): string {
  if (n === null || n === undefined) return '—';
  if (Math.abs(n) >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  return intFmt.format(n);
}

const dateFmt = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' });
const dateTimeFmt = new Intl.DateTimeFormat('en-US', {
  month: 'short',
  day: 'numeric',
  hour: 'numeric',
  minute: '2-digit',
  timeZone: 'UTC',
});

export function date(iso: string | null | undefined): string {
  if (!iso) return '—';
  return dateFmt.format(new Date(iso));
}
export function dateTime(iso: string | null | undefined): string {
  if (!iso) return '—';
  return dateTimeFmt.format(new Date(iso));
}

/** Relative age against a reference time (the simulator clock when known). */
export function ago(iso: string | null | undefined, now: Date = new Date()): string {
  if (!iso) return '—';
  const mins = Math.round((now.getTime() - new Date(iso).getTime()) / 60000);
  if (mins < 1) return 'now';
  if (mins < 60) return `${mins}m`;
  const h = Math.round(mins / 60);
  if (h < 48) return `${h}h`;
  return `${Math.round(h / 24)}d`;
}

export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  return ((parts[0]?.[0] ?? '') + (parts[1]?.[0] ?? '')).toUpperCase() || '?';
}

export function humanize(s: string): string {
  const t = s.replace(/_/g, ' ');
  return t.charAt(0).toUpperCase() + t.slice(1);
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${count(n)} ${n === 1 ? one : many}`;
}
