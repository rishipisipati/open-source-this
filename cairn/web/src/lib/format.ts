import type { Domain, Season, StopReason, Tier } from './api/types';

export const TIERS: readonly Tier[] = ['on_track', 'watch', 'support', 'intensive'] as const;

export const TIER_LABEL: Record<Tier, string> = {
  on_track: 'On Track',
  watch: 'Watch',
  support: 'Support',
  intensive: 'Intensive',
};
/** data-tier value for the .tier-glyph helper in tokens.css (1..4). */
export const TIER_NUM: Record<Tier, 1 | 2 | 3 | 4> = { on_track: 1, watch: 2, support: 3, intensive: 4 };
/** Tailwind token suffix for tier colors. */
export const TIER_TOKEN: Record<Tier, string> = {
  on_track: 'ontrack',
  watch: 'watch',
  support: 'support',
  intensive: 'intensive',
};

export const DOMAINS: readonly Domain[] = ['number_sense', 'operations', 'fractions', 'measurement', 'ratio'] as const;
export const DOMAIN_LABEL: Record<Domain, string> = {
  number_sense: 'Number sense',
  operations: 'Operations',
  fractions: 'Fractions',
  measurement: 'Measurement',
  ratio: 'Ratio',
};

export const SEASON_LABEL: Record<Season, string> = { fall: 'Fall', winter: 'Winter', spring: 'Spring' };

export const STOP_LABEL: Record<StopReason, string> = {
  se_target: 'SE target',
  max_items: 'Max length',
  pool_exhausted: 'Pool exhausted',
};

export function gradeLabel(g: number): string {
  return g === 0 ? 'K' : String(g);
}
export function gradeName(g: number): string {
  return g === 0 ? 'Kindergarten' : `Grade ${g}`;
}

/** Logit values: 2 dp, with a real minus sign. */
export function fmtTheta(x: number | null | undefined): string {
  if (x === null || x === undefined || Number.isNaN(x)) return '–';
  const s = Math.abs(x).toFixed(2);
  return x < 0 && s !== '0.00' ? `−${s}` : s;
}
export function fmtNum(x: number | null | undefined, dp = 1): string {
  if (x === null || x === undefined || Number.isNaN(x)) return '–';
  const s = Math.abs(x).toFixed(dp);
  return x < 0 && Number(s) !== 0 ? `−${s}` : s;
}
export function fmtSigned(x: number, dp = 1): string {
  const s = Math.abs(x).toFixed(dp);
  if (Number(s) === 0) return s;
  return x < 0 ? `−${s}` : `+${s}`;
}
export function fmtPct(x: number | null | undefined): string {
  if (x === null || x === undefined) return '–';
  return `${Math.round(x * 100)}%`;
}
export function ordinal(n: number): string {
  const s = ['th', 'st', 'nd', 'rd'];
  const v = n % 100;
  return `${n}${s[(v - 20) % 10] ?? s[v] ?? s[0]}`;
}

/** Parse a YYYY-MM-DD date as a local calendar date (no TZ shift). */
export function parseDate(d: string): Date {
  const [y, m, day] = d.slice(0, 10).split('-').map(Number);
  return new Date(y ?? 1970, (m ?? 1) - 1, day ?? 1);
}
const shortFmt = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric' });
const longFmt = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', year: 'numeric' });
/** "Mar 14" for date-only strings or instants. */
export function fmtDate(d: string | null | undefined): string {
  if (!d) return '–';
  return shortFmt.format(d.length <= 10 ? parseDate(d) : new Date(d));
}
export function fmtDateLong(d: string | null | undefined): string {
  if (!d) return '–';
  return longFmt.format(d.length <= 10 ? parseDate(d) : new Date(d));
}
export function todayISO(): string {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}
export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}
export function joinOr(parts: string[]): string {
  if (parts.length <= 1) return parts.join('');
  return `${parts.slice(0, -1).join(', ')} or ${parts[parts.length - 1]}`;
}
