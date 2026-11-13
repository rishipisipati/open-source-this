/** Vesting (domain-math §2): cliff + periodic, cumulative floor, month-end anchoring. */

export interface YMD {
  y: number;
  m: number; // 1..12
  d: number;
}

export function parseDate(iso: string): YMD {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!m) throw new SyntaxError(`Not an ISO date: ${iso}`);
  return { y: Number(m[1]), m: Number(m[2]), d: Number(m[3]) };
}

export function formatISO(d: YMD): string {
  return `${String(d.y).padStart(4, '0')}-${String(d.m).padStart(2, '0')}-${String(d.d).padStart(2, '0')}`;
}

export function daysInMonth(y: number, m: number): number {
  return new Date(Date.UTC(y, m, 0)).getUTCDate();
}

export function cmpDate(a: YMD, b: YMD): number {
  return a.y - b.y || a.m - b.m || a.d - b.d;
}

/** Add whole months, clamping the day to the target month's last day. */
export function addMonths(d: YMD, months: number): YMD {
  const total = d.y * 12 + (d.m - 1) + months;
  const y = Math.floor(total / 12);
  const m = (total % 12) + 1;
  return { y, m, d: Math.min(d.d, daysInMonth(y, m)) };
}

/** Elapsed whole months m(S, D); −1 when D < S. */
export function monthsElapsed(start: string | YMD, asOf: string | YMD): number {
  const S = typeof start === 'string' ? parseDate(start) : start;
  const D = typeof asOf === 'string' ? parseDate(asOf) : asOf;
  if (cmpDate(D, S) < 0) return -1;
  let m = (D.y - S.y) * 12 + (D.m - S.m);
  const anchor = Math.min(S.d, daysInMonth(D.y, D.m));
  if (D.d < anchor) m -= 1;
  return m;
}

export type Frequency = 'monthly' | 'quarterly' | 'annually';
export const frequencyMonths: Record<Frequency, number> = { monthly: 1, quarterly: 3, annually: 12 };

export interface VestingTerms {
  quantity: bigint | number;
  startDate: string;
  months: number;
  cliffMonths: number;
  frequency?: Frequency;
  /** Vesting stops after this date (termination). */
  terminationDate?: string | null;
}

/** Cumulative vested (incl. exercised) as of a date. Floor of the cumulative amount, never per-period. */
export function vestedAsOf(t: VestingTerms, asOf: string): bigint {
  const Q = BigInt(t.quantity);
  let D = asOf;
  if (t.terminationDate && t.terminationDate < asOf) D = t.terminationDate;
  const m = monthsElapsed(t.startDate, D);
  if (m < 0 || m < t.cliffMonths) return 0n;
  const f = frequencyMonths[t.frequency ?? 'monthly'];
  const mf = Math.floor(Math.min(m, t.months) / f) * f;
  return (Q * BigInt(mf)) / BigInt(t.months);
}

export interface SchedulePoint {
  date: string;
  vested: bigint;
}

/** One point per month boundary from S to S+M (UX vesting chart series). */
export function vestingSchedule(t: VestingTerms): SchedulePoint[] {
  const S = parseDate(t.startDate);
  const out: SchedulePoint[] = [];
  for (let i = 0; i <= t.months; i++) {
    const date = formatISO(addMonths(S, i));
    out.push({ date, vested: vestedAsOf(t, date) });
  }
  return out;
}
