/**
 * The one formatting module (brand.md §5). Components never call toFixed / toLocaleString
 * on money themselves. Money and ratios arrive as decimal strings and are formatted from
 * exact rationals — never through a JS float.
 */
import { Rational, type RationalLike } from './engine/rational';

const MINUS = '−';

let currency = 'USD';
export function setCurrency(code: string): void {
  currency = code || 'USD';
}
export function currencySymbol(code: string = currency): string {
  switch (code) {
    case 'USD':
    case 'CAD':
    case 'AUD':
      return '$';
    case 'EUR':
      return '€';
    case 'GBP':
      return '£';
    case 'JPY':
      return '¥';
    default:
      return code + ' ';
  }
}

/** Insert thousands separators into a non-negative integer digit string. */
function group(intDigits: string): string {
  return intDigits.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
}

function splitFixed(s: string): { neg: boolean; int: string; frac: string } {
  const neg = s.startsWith('-');
  const body = neg ? s.slice(1) : s;
  const [int = '0', frac = ''] = body.split('.');
  return { neg, int, frac };
}

function toR(x: RationalLike | null | undefined): Rational | null {
  if (x === null || x === undefined || x === '') return null;
  try {
    return Rational.from(x);
  } catch {
    return null;
  }
}

export const DASH = '—';

/** Share counts: integer, thousands separators, never decimals. */
export function fmtShares(n: bigint | number | string | null | undefined): string {
  if (n === null || n === undefined || n === '') return DASH;
  const b = typeof n === 'bigint' ? n : BigInt(typeof n === 'number' ? Math.trunc(n) : n);
  const neg = b < 0n;
  return (neg ? MINUS : '') + group((neg ? -b : b).toString());
}

/** Signed share delta: "+20,000" / "−40,000". */
export function fmtSharesSigned(n: bigint | number): string {
  const b = BigInt(n);
  if (b === 0n) return '0';
  return (b > 0n ? '+' : MINUS) + group((b < 0n ? -b : b).toString());
}

/** Ownership ratio ("0.2040") → "20.40%". */
export function fmtPct(ratio: RationalLike | null | undefined, dp = 2): string {
  const r = toR(ratio);
  if (!r) return DASH;
  const { neg, int, frac } = splitFixed(r.mul(100).toFixed(dp));
  const body = group(int) + (dp > 0 ? '.' + frac : '');
  return (neg && !/^0*\.?0*$/.test(int + frac) ? MINUS : '') + body + '%';
}

/** Percentage-point change from a signed ratio: "−12.63 pts". */
export function fmtPts(delta: RationalLike | null | undefined, dp = 2): string {
  const r = toR(delta);
  if (!r) return DASH;
  const fixed = r.mul(100).toFixed(dp);
  const { neg, int, frac } = splitFixed(fixed);
  const isZero = /^0+$/.test(int) && /^0*$/.test(frac);
  const sign = isZero ? '' : neg ? MINUS : '+';
  return `${sign}${group(int)}.${frac} pts`;
}

/** Sign class for deltas. */
export function deltaTone(delta: RationalLike | null | undefined, dp = 4): 'pos' | 'neg' | 'zero' {
  const r = toR(delta);
  if (!r) return 'zero';
  const rounded = r.roundHalfUp(dp);
  return rounded.isZero() ? 'zero' : rounded.sign() > 0 ? 'pos' : 'neg';
}

/**
 * Money: symbol + separators; 0 dp when whole and ≥ 1,000, else 2 dp. Negative uses a leading true minus.
 */
export function fmtMoney(x: RationalLike | null | undefined, opts: { dp?: number; currency?: string } = {}): string {
  const r = toR(x);
  if (!r) return DASH;
  const sym = currencySymbol(opts.currency);
  const abs = r.abs();
  let dp = opts.dp;
  if (dp === undefined) dp = abs.isInteger() && abs.ge(1000) ? 0 : 2;
  const { int, frac } = splitFixed(abs.toFixed(dp));
  return (r.sign() < 0 ? MINUS : '') + sym + group(int) + (dp > 0 ? '.' + frac : '');
}

/** Compact money for chips and axes: "$6.00M", "$250K", "$1.20B". Full value goes in a title. */
export function fmtMoneyCompact(x: RationalLike | null | undefined, opts: { dp?: number; currency?: string } = {}): string {
  const r = toR(x);
  if (!r) return DASH;
  const sym = currencySymbol(opts.currency);
  const abs = r.abs();
  const sign = r.sign() < 0 ? MINUS : '';
  const units: [Rational, string][] = [
    [Rational.from('1000000000'), 'B'],
    [Rational.from('1000000'), 'M'],
    [Rational.from('1000'), 'K'],
  ];
  for (const [u, suffix] of units) {
    if (abs.ge(u)) {
      const v = abs.div(u);
      const dp = opts.dp ?? 2;
      return `${sign}${sym}${v.toFixed(dp)}${suffix}`;
    }
  }
  return `${sign}${sym}${abs.toFixed(abs.isInteger() ? 0 : 2)}`;
}

/** Axis money: shortest exact-looking compact form ("$10M", "$2.5M", "$500K"). */
export function fmtMoneyAxis(x: number): string {
  const sym = currencySymbol();
  const abs = Math.abs(x);
  const trim = (v: number) => {
    const s = v.toFixed(v >= 100 ? 0 : v >= 10 ? 1 : 2);
    return s.includes('.') ? s.replace(/0+$/, '').replace(/\.$/, '') : s;
  };
  if (abs >= 1e9) return `${sym}${trim(abs / 1e9)}B`;
  if (abs >= 1e6) return `${sym}${trim(abs / 1e6)}M`;
  if (abs >= 1e3) return `${sym}${trim(abs / 1e3)}K`;
  return `${sym}${trim(abs)}`;
}

/** Price per share: 4 dp in UI; sub-cent prices keep up to 6 dp. */
export function fmtPrice(x: RationalLike | null | undefined, opts: { currency?: string } = {}): string {
  const r = toR(x);
  if (!r) return DASH;
  const sym = currencySymbol(opts.currency);
  let s = r.abs().toFixed(6);
  if (r.abs().ge('0.01')) s = r.abs().toFixed(4);
  else s = s.replace(/0{1,2}$/, '');
  const { int, frac } = splitFixed(s);
  return (r.sign() < 0 ? MINUS : '') + sym + group(int) + '.' + frac;
}

/** Explain carried value: 10 dp with an ellipsis when inexact. */
export function fmtCarried(x: RationalLike): string {
  const r = Rational.from(x);
  const s = r.toFixed(10);
  const exact = Rational.from(s).eq(r);
  const { neg, int, frac } = splitFixed(s);
  return (neg ? MINUS : '') + group(int) + '.' + frac + (exact ? '' : '…');
}

/** Multiples: 1 dp + ×. */
export function fmtMultiple(x: RationalLike | null | undefined, dp = 1): string {
  const r = toR(x);
  if (!r) return DASH;
  return r.toFixed(dp) + '×';
}

/** Plain decimal with grouping (for Explain values with no unit). */
export function fmtDecimal(x: RationalLike | null | undefined, dp: number): string {
  const r = toR(x);
  if (!r) return DASH;
  const { neg, int, frac } = splitFixed(r.toFixed(dp));
  return (neg ? MINUS : '') + group(int) + (dp > 0 ? '.' + frac : '');
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const MONTHS_LONG = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

/** "2026-11-12" → "12 Nov 2026". */
export function fmtDate(iso: string | null | undefined, long = false): string {
  if (!iso) return DASH;
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso);
  if (!m) return iso;
  const mon = (long ? MONTHS_LONG : MONTHS)[Number(m[2]) - 1];
  return `${Number(m[3])} ${mon} ${m[1]}`;
}

/** "Nov 2026". */
export function fmtMonthYear(iso: string): string {
  const m = /^(\d{4})-(\d{2})/.exec(iso);
  if (!m) return iso;
  return `${MONTHS[Number(m[2]) - 1]} ${m[1]}`;
}

/** Relative time for "Saved 2 min ago". */
export function fmtRelative(ts: string | number | Date, now: Date = new Date()): string {
  const t = ts instanceof Date ? ts : new Date(ts);
  const s = Math.round((now.getTime() - t.getTime()) / 1000);
  if (s < 45) return 'just now';
  const min = Math.round(s / 60);
  if (min < 60) return `${min} min ago`;
  const h = Math.round(min / 60);
  if (h < 24) return `${h} h ago`;
  const iso = t.toISOString().slice(0, 10);
  return fmtDate(iso);
}

export function fmtTimestamp(ts: string | null | undefined): string {
  if (!ts) return DASH;
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts;
  const hh = String(d.getUTCHours()).padStart(2, '0');
  const mm = String(d.getUTCMinutes()).padStart(2, '0');
  return `${fmtDate(d.toISOString().slice(0, 10))}, ${hh}:${mm} UTC`;
}

export function todayISO(now: Date = new Date()): string {
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

export function initials(name: string): string {
  const parts = name.replace(/[^\p{L}\p{N} ]/gu, ' ').trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return '?';
  const first = parts[0] ?? '';
  const second = parts[1] ?? '';
  return ((first[0] ?? '') + (second[0] ?? first[1] ?? '')).toUpperCase();
}

export function plural(n: number | bigint, one: string, many: string = one + 's'): string {
  return `${fmtShares(n)} ${BigInt(n) === 1n ? one : many}`;
}

export function slugify(s: string): string {
  return s
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[^\w\s-]/g, '')
    .trim()
    .replace(/[\s_]+/g, '-');
}

/* --------------------------------------------------------------- input parsing */

export type ParseResult = { ok: true; value: string } | { ok: false; reason: 'empty' | 'invalid' | 'fraction' | 'negative' | 'precision' };

function normalizeNumeric(raw: string): string {
  return raw.replace(/[\s,_]/g, '').replace(/^[$€£¥]/, '').replace(/^USD/i, '').replace(/−/g, '-');
}

/** Money: accepts "24m", "24,000,000", "$24M", "2.4e7", "1.5k". Returns an exact decimal string (≤ dp). */
export function parseMoney(raw: string, dp = 2): ParseResult {
  const s = normalizeNumeric(raw.trim());
  if (s === '') return { ok: false, reason: 'empty' };
  const m = /^(-?)(\d*\.?\d*(?:e[+-]?\d+)?)([kmb])?$/i.exec(s);
  if (!m || m[2] === '' || m[2] === '.') return { ok: false, reason: 'invalid' };
  let r: Rational;
  try {
    r = Rational.from(m[2] ?? '');
  } catch {
    return { ok: false, reason: 'invalid' };
  }
  const suffix = (m[3] ?? '').toLowerCase();
  if (suffix === 'k') r = r.mul(1000);
  if (suffix === 'm') r = r.mul(1000000);
  if (suffix === 'b') r = r.mul(1000000000);
  if (m[1] === '-') return { ok: false, reason: 'negative' };
  if (!r.mul(10n ** BigInt(dp)).isInteger()) return { ok: false, reason: 'precision' };
  return { ok: true, value: canonicalDecimal(r, dp) };
}

/** Prices: up to 6 dp, no suffixes. */
export function parsePrice(raw: string): ParseResult {
  const s = normalizeNumeric(raw.trim());
  if (s === '') return { ok: false, reason: 'empty' };
  if (!/^-?\d*\.?\d*$/.test(s) || s === '.' || s === '-') return { ok: false, reason: 'invalid' };
  if (s.startsWith('-')) return { ok: false, reason: 'negative' };
  const r = Rational.from(s);
  if (!r.mul(1000000).isInteger()) return { ok: false, reason: 'precision' };
  return { ok: true, value: canonicalDecimal(r, 6) };
}

/** Shares: whole numbers only; accepts separators and k/m shorthand that lands on an integer. */
export function parseShares(raw: string): ParseResult {
  const s = normalizeNumeric(raw.trim());
  if (s === '') return { ok: false, reason: 'empty' };
  const m = /^(-?)(\d*\.?\d*)([km])?$/i.exec(s);
  if (!m || m[2] === '' || m[2] === '.') return { ok: false, reason: 'invalid' };
  let r = Rational.from(m[2] ?? '0');
  const suffix = (m[3] ?? '').toLowerCase();
  if (suffix === 'k') r = r.mul(1000);
  if (suffix === 'm') r = r.mul(1000000);
  if (m[1] === '-') return { ok: false, reason: 'negative' };
  if (!r.isInteger()) return { ok: false, reason: 'fraction' };
  return { ok: true, value: r.n.toString() };
}

/** Percent: "20", "20%", "12.5" → percent-number string (0–100 checked by caller). Up to 4 dp. */
export function parsePercent(raw: string): ParseResult {
  const s = normalizeNumeric(raw.trim()).replace(/%$/, '');
  if (s === '') return { ok: false, reason: 'empty' };
  if (!/^-?\d*\.?\d*$/.test(s) || s === '.' || s === '-') return { ok: false, reason: 'invalid' };
  if (s.startsWith('-')) return { ok: false, reason: 'negative' };
  const r = Rational.from(s);
  if (!r.mul(10000).isInteger()) return { ok: false, reason: 'precision' };
  return { ok: true, value: canonicalDecimal(r, 4) };
}

/** Exact decimal string with trailing zeros trimmed but at least `minDp` places when fractional. */
export function canonicalDecimal(r: Rational, maxDp: number): string {
  const s = r.toFixed(maxDp);
  if (!s.includes('.')) return s;
  return s.replace(/0+$/, '').replace(/\.$/, '');
}

/** Percent-number string ("10") ↔ API ratio string ("0.1"). */
export function percentToRatio(pct: string): string {
  return canonicalDecimal(Rational.from(pct).div(100), 10);
}
export function ratioToPercent(ratio: string | null | undefined): string {
  if (ratio === null || ratio === undefined) return '';
  return canonicalDecimal(Rational.from(ratio).mul(100), 8);
}

/** Display money input canonically on blur: "24000000" → "24,000,000"; keeps given decimals. */
export function displayMoneyInput(value: string): string {
  if (value === '') return '';
  const { neg, int, frac } = splitFixed(value);
  return (neg ? MINUS : '') + group(int) + (frac ? '.' + frac.padEnd(2, '0') : '');
}
export function displayGrouped(value: string): string {
  if (value === '') return '';
  const { neg, int, frac } = splitFixed(value);
  return (neg ? MINUS : '') + group(int) + (frac ? '.' + frac : '');
}

/**
 * Largest-remainder percentages so a displayed column sums exactly (brand.md §5: totals 100.00%).
 * Input ratios (fractions); output formatted "12.34%" strings in the same order.
 */
export function lrPercents(ratios: (string | Rational)[], dp = 2): string[] {
  const scale = 10n ** BigInt(dp + 2);
  const rs = ratios.map((r) => Rational.from(r).mul(scale));
  const floors = rs.map((r) => r.floor());
  const total = Rational.sum(rs).roundHalfUp(0).floor();
  let left = total - floors.reduce((a, b) => a + b, 0n);
  const order = rs.map((r, i) => ({ i, rem: r.sub(floors[i] ?? 0n) })).sort((a, b) => b.rem.cmp(a.rem) || a.i - b.i);
  for (const o of order) {
    if (left <= 0n) break;
    floors[o.i] = (floors[o.i] ?? 0n) + 1n;
    left -= 1n;
  }
  return floors.map((f) => fmtPct(Rational.of(f, scale), dp));
}
