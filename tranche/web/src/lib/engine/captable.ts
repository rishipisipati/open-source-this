/** OS / FD definitions and the SAFE as-converted estimate (domain-math §1). */
import { Rational, ZERO, ONE } from './rational';

export interface Totals {
  os: bigint;
  optionsOutstanding: bigint;
  poolAvailable: bigint;
}

export function fullyDiluted(t: Totals): bigint {
  return t.os + t.optionsOutstanding + t.poolAvailable;
}

/** Ratio half-up at 10 dp, as the API emits it. */
export function pct(part: bigint, whole: bigint): string {
  if (whole === 0n) return '0.0000000000';
  return Rational.of(part, whole).toFixed(10);
}

/** K = FD / (1 − Σ f) over capped SAFEs; estimate_i = floor(f_i × K). Uncapped SAFEs: null. */
export function safeEstimates(fd: bigint, safes: { principal: string; cap: string | null }[]): (bigint | null)[] {
  const fs = safes.map((s) => (s.cap ? Rational.from(s.principal).div(s.cap) : null));
  const F = Rational.sum(fs.filter((f): f is Rational => f !== null));
  if (F.ge(ONE)) return fs.map(() => null);
  const K = Rational.from(fd).div(ONE.sub(F));
  return fs.map((f) => (f ? f.mul(K).floor() : null));
}

export { ZERO };
