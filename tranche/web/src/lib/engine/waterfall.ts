/**
 * Exit waterfall (domain-math §5) — closed form in the common value per share v — and the
 * breakpoints of §6. Exact rationals throughout; cents by largest remainder (§5.6).
 */
import { Rational, ZERO } from './rational';
import { fmtMoney, fmtPrice, fmtShares } from '../format';
import type { ExplainStep, WaterfallTakes } from './types';

export type PrefKind = 'np' | 'p' | 'pc';

export interface PrefHolder {
  key: string;
  shares: bigint;
}

export interface PrefClass {
  key: string;
  name: string;
  /** 'preferred' for real classes, 'safe' for the synthetic unconverted-SAFE class (§5.5). */
  classKind: 'preferred' | 'safe';
  kind: PrefKind;
  shares: bigint;
  /** n_c = floor(shares × conversion ratio). */
  n: bigint;
  lp: Rational;
  /** Total-return cap (incl. LP) for capped participation. */
  cap: Rational | null;
  rank: number;
  holders: PrefHolder[];
}

export interface CommonLine {
  holderKey: string;
  classKey: string;
  className: string;
  n: bigint;
}

export interface OptionLine {
  holderKey: string;
  grantKey: string;
  className: string;
  n: bigint;
  strike: Rational;
}

export interface HolderInfo {
  key: string;
  stakeholderId: string | null;
  name: string;
  kind: 'founder' | 'employee' | 'advisor' | 'investor' | 'entity';
  invested: Rational | null;
}

export interface WaterfallModel {
  prefs: PrefClass[];
  commons: CommonLine[];
  options: OptionLine[];
  holders: HolderInfo[];
}

/* ------------------------------------------------------------------ closed form */

function prefPayAtV(c: PrefClass, v: Rational): Rational {
  const nv = v.mul(c.n);
  switch (c.kind) {
    case 'np':
      return Rational.max(c.lp, nv);
    case 'p':
      return c.lp.add(nv);
    case 'pc':
      return Rational.max(Rational.min(c.lp.add(nv), c.cap as Rational), nv);
  }
}

function optionPayAtV(o: OptionLine, v: Rational): Rational {
  return v.gt(o.strike) ? v.sub(o.strike).mul(o.n) : ZERO;
}

export function totalPreference(m: WaterfallModel): Rational {
  return Rational.sum(m.prefs.map((c) => c.lp));
}

/** E(v): total proceeds consistent with common value per share v (> 0 regime). */
export function proceedsAtV(m: WaterfallModel, v: Rational): Rational {
  let acc = ZERO;
  for (const c of m.prefs) acc = acc.add(prefPayAtV(c, v));
  for (const l of m.commons) acc = acc.add(v.mul(l.n));
  for (const o of m.options) acc = acc.add(optionPayAtV(o, v));
  return acc;
}

export interface Kink {
  v: Rational;
  label: string;
  classKeys: string[];
}

export function kinks(m: WaterfallModel): Kink[] {
  const out: Kink[] = [];
  for (const c of m.prefs) {
    if (c.n <= 0n) continue;
    const n = Rational.from(c.n);
    if (c.kind === 'np') out.push({ v: c.lp.div(n), label: `${c.name} converts to common`, classKeys: [c.key] });
    if (c.kind === 'pc' && c.cap) {
      out.push({ v: c.cap.sub(c.lp).div(n), label: `${c.name} reaches participation cap`, classKeys: [c.key] });
      out.push({ v: c.cap.div(n), label: `${c.name} converts to common`, classKeys: [c.key] });
    }
  }
  const strikes = new Map<string, OptionLine[]>();
  for (const o of m.options) {
    const k = o.strike.toFixed(6);
    strikes.set(k, [...(strikes.get(k) ?? []), o]);
  }
  for (const [, group] of strikes) {
    const first = group[0];
    if (!first) continue;
    out.push({ v: first.strike, label: `Options at ${fmtPrice(first.strike)} enter the money`, classKeys: [...new Set(group.map((g) => g.grantKey))] });
  }
  return out.filter((k) => k.v.gt(0)).sort((a, b) => a.v.cmp(b.v));
}

/** Common value per share for net proceeds E (0 when E ≤ total preference). */
export function solveV(m: WaterfallModel, E: Rational): Rational {
  const L = totalPreference(m);
  if (E.le(L)) return ZERO;
  const exactKs: Rational[] = [];
  for (const k of kinks(m)) if (!exactKs.some((e) => e.eq(k.v))) exactKs.push(k.v);
  let lo = ZERO;
  let eLo = proceedsAtV(m, lo);
  for (const hi of exactKs) {
    const eHi = proceedsAtV(m, hi);
    if (eHi.ge(E)) return interpolate(lo, hi, eLo, eHi, E);
    lo = hi;
    eLo = eHi;
  }
  // Past the last kink: extend by doubling.
  let hi = lo.add(1).mul(2);
  let eHi = proceedsAtV(m, hi);
  while (eHi.lt(E)) {
    hi = hi.mul(2);
    eHi = proceedsAtV(m, hi);
  }
  return interpolate(lo, hi, eLo, eHi, E);
}

function interpolate(lo: Rational, hi: Rational, eLo: Rational, eHi: Rational, E: Rational): Rational {
  if (eHi.eq(eLo)) return hi;
  return lo.add(E.sub(eLo).mul(hi.sub(lo)).div(eHi.sub(eLo)));
}

/* ------------------------------------------------------------------ distribution */

export interface Line {
  holderKey: string;
  classKey: string;
  className: string;
  asConvertedShares: bigint;
  takes: WaterfallTakes;
  preference: Rational;
  participation: Rational;
  total: Rational;
}

export interface ClassOutcome {
  key: string;
  name: string;
  kind: 'common' | 'preferred' | 'option_pool' | 'safe';
  seniority: number | null;
  asConvertedShares: bigint;
  liquidationPreference: Rational;
  takes: WaterfallTakes;
  payout: Rational;
  conversionThreshold: Rational | null;
}

export interface HolderOutcome {
  key: string;
  info: HolderInfo;
  asConvertedShares: bigint;
  preference: Rational;
  exact: Rational;
  cents: bigint;
  lines: (Line & { cents: bigint })[];
}

export interface WaterfallOutcome {
  E: Rational;
  v: Rational;
  L: Rational;
  lines: Line[];
  classes: ClassOutcome[];
  holders: HolderOutcome[];
  rankPayments: { rank: number; classKeys: string[]; owed: Rational; paid: Rational }[];
}

function prefTakes(c: PrefClass, v: Rational, paid: Rational): WaterfallTakes {
  if (v.isZero()) return paid.gt(0) ? 'preference' : 'nothing';
  const n = Rational.from(c.n);
  if (c.kind === 'np') return v.gt(c.lp.div(n)) ? 'converts' : 'preference';
  if (c.kind === 'p') return 'participates';
  const cap = c.cap as Rational;
  if (v.gt(cap.div(n))) return 'converts';
  if (v.ge(cap.sub(c.lp).div(n))) return 'capped';
  return 'participates';
}

export function conversionThreshold(c: PrefClass): Rational | null {
  if (c.n <= 0n) return null;
  if (c.kind === 'np') return c.lp.div(Rational.from(c.n));
  if (c.kind === 'pc' && c.cap) return c.cap.div(Rational.from(c.n));
  return null;
}

/** Compute the waterfall at net proceeds E (= exit − expenses). */
export function computeWaterfall(m: WaterfallModel, E: Rational): WaterfallOutcome {
  const L = totalPreference(m);
  const v = solveV(m, E);
  const lines: Line[] = [];
  const classes: ClassOutcome[] = [];
  const rankPayments: WaterfallOutcome['rankPayments'] = [];

  // Preferred classes
  const prefPaid = new Map<string, { pref: Rational; part: Rational }>();
  if (E.le(L)) {
    let rem = E;
    const ranks = [...new Set(m.prefs.map((c) => c.rank))].sort((a, b) => a - b);
    for (const r of ranks) {
      const rc = m.prefs.filter((c) => c.rank === r);
      const Lr = Rational.sum(rc.map((c) => c.lp));
      const pay = Rational.min(rem, Lr);
      for (const c of rc) prefPaid.set(c.key, { pref: Lr.isZero() ? ZERO : pay.mul(c.lp).div(Lr), part: ZERO });
      rankPayments.push({ rank: r, classKeys: rc.map((c) => c.key), owed: Lr, paid: pay });
      rem = rem.sub(pay);
    }
  } else {
    const ranks = [...new Set(m.prefs.map((c) => c.rank))].sort((a, b) => a - b);
    for (const r of ranks) {
      const rc = m.prefs.filter((c) => c.rank === r);
      const owed = Rational.sum(rc.map((c) => c.lp));
      const paid = Rational.sum(rc.filter((c) => prefTakes(c, v, c.lp) !== 'converts').map((c) => c.lp));
      rankPayments.push({ rank: r, classKeys: rc.map((c) => c.key), owed, paid });
    }
    for (const c of m.prefs) {
      const total = prefPayAtV(c, v);
      const takes = prefTakes(c, v, total);
      const pref = takes === 'converts' ? ZERO : c.lp;
      prefPaid.set(c.key, { pref, part: total.sub(pref) });
    }
  }
  for (const c of m.prefs) {
    const paid = prefPaid.get(c.key) ?? { pref: ZERO, part: ZERO };
    const total = paid.pref.add(paid.part);
    const takes = prefTakes(c, v, total);
    classes.push({
      key: c.key,
      name: c.name,
      kind: c.classKind,
      seniority: c.rank,
      asConvertedShares: c.n,
      liquidationPreference: c.lp,
      takes,
      payout: total,
      conversionThreshold: conversionThreshold(c),
    });
    const sharesTotal = c.holders.reduce((a, h) => a + h.shares, 0n);
    for (const h of c.holders) {
      const w = sharesTotal > 0n ? Rational.from(h.shares).div(sharesTotal) : ZERO;
      lines.push({
        holderKey: h.key,
        classKey: c.key,
        className: c.name,
        asConvertedShares: sharesTotal > 0n ? (c.n * h.shares) / sharesTotal : 0n,
        takes,
        preference: paid.pref.mul(w),
        participation: paid.part.mul(w),
        total: total.mul(w),
      });
    }
  }
  // Common
  const commonByClass = new Map<string, { name: string; n: bigint; pay: Rational }>();
  for (const l of m.commons) {
    const pay = v.mul(l.n);
    lines.push({
      holderKey: l.holderKey,
      classKey: l.classKey,
      className: l.className,
      asConvertedShares: l.n,
      takes: v.gt(0) ? 'common' : 'nothing',
      preference: ZERO,
      participation: pay,
      total: pay,
    });
    const acc = commonByClass.get(l.classKey) ?? { name: l.className, n: 0n, pay: ZERO };
    commonByClass.set(l.classKey, { name: l.className, n: acc.n + l.n, pay: acc.pay.add(pay) });
  }
  for (const [key, c] of commonByClass) {
    classes.push({
      key,
      name: c.name,
      kind: 'common',
      seniority: null,
      asConvertedShares: c.n,
      liquidationPreference: ZERO,
      takes: v.gt(0) ? 'common' : 'nothing',
      payout: c.pay,
      conversionThreshold: null,
    });
  }
  // Options
  const optByClass = new Map<string, { name: string; n: bigint; pay: Rational }>();
  for (const o of m.options) {
    const pay = optionPayAtV(o, v);
    lines.push({
      holderKey: o.holderKey,
      classKey: o.grantKey,
      className: `${o.className} @ ${fmtPrice(o.strike)}`,
      asConvertedShares: o.n,
      takes: pay.gt(0) ? 'options' : 'nothing',
      preference: ZERO,
      participation: pay,
      total: pay,
    });
    const acc = optByClass.get(o.className) ?? { name: o.className, n: 0n, pay: ZERO };
    optByClass.set(o.className, { name: o.className, n: acc.n + o.n, pay: acc.pay.add(pay) });
  }
  for (const [key, c] of optByClass) {
    classes.push({
      key: `options:${key}`,
      name: `${c.name} (options)`,
      kind: 'option_pool',
      seniority: null,
      asConvertedShares: c.n,
      liquidationPreference: ZERO,
      takes: c.pay.gt(0) ? 'options' : 'nothing',
      payout: c.pay,
      conversionThreshold: null,
    });
  }

  // Holders + cents (§5.6)
  const holderMap = new Map<string, HolderOutcome>();
  for (const info of m.holders) {
    holderMap.set(info.key, { key: info.key, info, asConvertedShares: 0n, preference: ZERO, exact: ZERO, cents: 0n, lines: [] });
  }
  for (const l of lines) {
    const h = holderMap.get(l.holderKey);
    if (!h) continue;
    h.exact = h.exact.add(l.total);
    h.preference = h.preference.add(l.preference);
    h.asConvertedShares += l.asConvertedShares;
    h.lines.push({ ...l, cents: 0n });
  }
  const holders = [...holderMap.values()];
  const cents = allocateCents(
    holders.map((h) => ({ key: h.key, amount: h.exact })),
    E,
  );
  for (const h of holders) {
    h.cents = cents.get(h.key) ?? 0n;
    const lc = allocateCents(
      h.lines.map((l, i) => ({ key: String(i).padStart(4, '0'), amount: l.total })),
      Rational.of(h.cents, 100n),
    );
    h.lines.forEach((l, i) => (l.cents = lc.get(String(i).padStart(4, '0')) ?? 0n));
  }
  return { E, v, L, lines, classes, holders, rankPayments };
}

/**
 * Largest-remainder allocation to cents: floor each, hand leftover cents to the largest
 * fractional remainders, ties by ascending key. Σ = total × 100 exactly.
 */
export function allocateCents(items: { key: string; amount: Rational }[], total: Rational): Map<string, bigint> {
  const target = total.mul(100).floor();
  const floors = items.map((it) => {
    const c = it.amount.mul(100);
    const f = c.floor();
    return { key: it.key, f, rem: c.sub(f) };
  });
  let left = target - floors.reduce((a, x) => a + x.f, 0n);
  const order = [...floors].sort((a, b) => b.rem.cmp(a.rem) || (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
  const out = new Map<string, bigint>(floors.map((x) => [x.key, x.f]));
  for (const x of order) {
    if (left <= 0n) break;
    if (x.rem.isZero()) continue;
    out.set(x.key, (out.get(x.key) ?? 0n) + 1n);
    left -= 1n;
  }
  return out;
}

/* ------------------------------------------------------------------ breakpoints (§6) */

export interface BreakpointPoint {
  index: number;
  /** Net proceeds E at the breakpoint. */
  E: Rational;
  v: Rational;
  labels: string[];
  classKeys: string[];
  /** Exact payout per holder key. */
  payouts: Map<string, Rational>;
}

function holderPayoutsAtE(m: WaterfallModel, E: Rational): Map<string, Rational> {
  const w = computeWaterfall(m, E);
  return new Map(w.holders.map((h) => [h.key, h.exact]));
}

export function breakpoints(m: WaterfallModel): BreakpointPoint[] {
  const pts: { E: Rational; v: Rational; labels: string[]; classKeys: string[] }[] = [];
  const ranks = [...new Set(m.prefs.map((c) => c.rank))].sort((a, b) => a - b);
  let acc = ZERO;
  for (const r of ranks) {
    const rc = m.prefs.filter((c) => c.rank === r);
    acc = acc.add(Rational.sum(rc.map((c) => c.lp)));
    pts.push({ E: acc, v: ZERO, labels: [`Rank ${r} preference fully paid (${rc.map((c) => c.name).join(', ')})`], classKeys: rc.map((c) => c.key) });
  }
  for (const k of kinks(m)) pts.push({ E: proceedsAtV(m, k.v), v: k.v, labels: [k.label], classKeys: k.classKeys });
  const merged: typeof pts = [];
  for (const p of pts.filter((x) => x.E.gt(0)).sort((a, b) => a.E.cmp(b.E))) {
    const last = merged[merged.length - 1];
    if (last && last.E.eq(p.E)) {
      last.labels.push(...p.labels);
      last.classKeys.push(...p.classKeys.filter((k) => !last.classKeys.includes(k)));
      if (p.v.gt(last.v)) last.v = p.v;
    } else merged.push({ ...p, labels: [...p.labels], classKeys: [...p.classKeys] });
  }
  const all = [{ E: ZERO, v: ZERO, labels: ['start'], classKeys: [] as string[] }, ...merged];
  return all.map((p, index) => ({ index, ...p, payouts: holderPayoutsAtE(m, p.E) }));
}

/** d payout / dE per holder past the last breakpoint (constant slopes, §6). */
export function tailSlopes(m: WaterfallModel, last: BreakpointPoint): Map<string, Rational> {
  const E1 = last.E.add(1000000);
  const E2 = last.E.add(2000000);
  const a = holderPayoutsAtE(m, E1);
  const b = holderPayoutsAtE(m, E2);
  const out = new Map<string, Rational>();
  for (const [k, va] of a) out.set(k, (b.get(k) ?? ZERO).sub(va).div(1000000));
  return out;
}

/* ------------------------------------------------------------------ explain */

const TAKES_TEXT: Record<WaterfallTakes, string> = {
  preference: 'takes its preference',
  converts: 'converts to common',
  participates: 'takes its preference and participates',
  capped: 'participates up to its cap',
  common: 'common',
  options: 'option spread',
  nothing: 'receives nothing',
};

export function explainHolderPayout(m: WaterfallModel, w: WaterfallOutcome, holderKey: string, expenses: Rational): ExplainStep[] {
  const h = w.holders.find((x) => x.key === holderKey);
  if (!h) return [];
  const steps: ExplainStep[] = [];
  steps.push({
    id: 'net_proceeds',
    label: 'Net proceeds to equity',
    formula: 'E = exit value − expenses',
    substituted: `${fmtMoney(w.E.add(expenses))} − ${fmtMoney(expenses)} = ${fmtMoney(w.E)}`,
    inputs: [{ name: 'Exit value', value: w.E.add(expenses).toFixed(2) }],
    value: w.E.toFixed(2),
    unit: 'money',
  });
  for (const rp of w.rankPayments) {
    const names = rp.classKeys.map((k) => m.prefs.find((c) => c.key === k)?.name ?? k).join(', ');
    steps.push({
      id: `pref_rank_${rp.rank}`,
      label: `Seniority ${rp.rank}: ${names}`,
      formula: 'paid = min(remaining, Σ LP of unconverted classes in the rank), pro rata by LP',
      substituted: `owed ${fmtMoney(rp.owed)} → paid ${fmtMoney(rp.paid)}`,
      inputs: [],
      value: rp.paid.toFixed(2),
      unit: 'money',
    });
  }
  steps.push({
    id: 'common_value_per_share',
    label: 'Common value per share',
    formula: w.v.isZero() ? 'E ≤ total preference → v = 0' : 'solve Σ payouts(v) = E on the bracketing linear segment',
    substituted: w.v.isZero()
      ? `${fmtMoney(w.E)} ≤ ${fmtMoney(w.L)} → v = 0`
      : `v = ${w.v.toFixed(10)}… → ${fmtPrice(w.v)}`,
    inputs: [{ name: 'E', value: w.E.toFixed(2), stepRef: 'net_proceeds' }],
    value: w.v.toFixed(6),
    unit: 'price',
  });
  for (const l of h.lines) {
    const c = m.prefs.find((x) => x.key === l.classKey);
    let detail = '';
    if (c) {
      const asConv = w.v.mul(c.n);
      detail =
        c.kind === 'np'
          ? `LP ${fmtMoney(c.lp)} vs as-converted ${fmtShares(c.n)} × ${fmtPrice(w.v)} = ${fmtMoney(asConv)} → ${TAKES_TEXT[l.takes]}`
          : c.kind === 'p'
            ? `LP ${fmtMoney(c.lp)} + ${fmtShares(c.n)} × ${fmtPrice(w.v)}`
            : `min(LP ${fmtMoney(c.lp)} + ${fmtShares(c.n)} × ${fmtPrice(w.v)}, cap ${fmtMoney(c.cap)}) vs as-converted ${fmtMoney(asConv)} → ${TAKES_TEXT[l.takes]}`;
      detail += `; holder owns ${fmtShares(c.holders.find((x) => x.key === holderKey)?.shares ?? 0n)} of ${fmtShares(c.shares)}`;
    } else if (l.takes === 'options' || l.className.includes('@')) {
      detail = `${fmtShares(l.asConvertedShares)} × max(0, ${fmtPrice(w.v)} − strike)`;
    } else {
      detail = `${fmtShares(l.asConvertedShares)} × ${fmtPrice(w.v)}`;
    }
    steps.push({
      id: c ? `class_${c.key}_decision` : `line_${l.classKey}`,
      label: `${l.className}`,
      formula: c ? 'pay = max(LP, n·v) | LP + n·v | max(min(LP + n·v, CAP), n·v)' : 'pay = n × v (options: n × (v − strike) when in the money)',
      substituted: detail,
      inputs: [],
      value: l.total.toFixed(2),
      unit: 'money',
    });
  }
  steps.push({
    id: `holder_${holderKey}_payout`,
    label: `${h.info.name}: total payout`,
    formula: 'Σ lines, allocated to the cent by largest remainder',
    substituted: `${h.exact.toFixed(6)}… → ${fmtMoney(Rational.of(h.cents, 100n), { dp: 2 })}`,
    inputs: [],
    value: Rational.of(h.cents, 100n).toFixed(2),
    unit: 'money',
  });
  return steps;
}

export function explainBreakpoint(m: WaterfallModel, bp: BreakpointPoint, expenses: Rational): ExplainStep[] {
  const steps: ExplainStep[] = [];
  const L = totalPreference(m);
  for (const key of bp.classKeys) {
    const c = m.prefs.find((x) => x.key === key);
    if (c && bp.v.gt(0)) {
      const isCap = bp.labels.some((l) => l.includes('cap')) && c.kind === 'pc' && c.cap && bp.v.eq(c.cap.sub(c.lp).div(c.n));
      steps.push({
        id: `class_${c.key}_threshold`,
        label: `${c.name}: where behaviour changes`,
        formula: isCap ? 'v* = (CAP − LP) ÷ n' : c.kind === 'np' ? 'converts when n·v > LP ⇒ v* = LP ÷ n' : 'converts when n·v > CAP ⇒ v* = CAP ÷ n',
        substituted: isCap
          ? `(${fmtMoney(c.cap)} − ${fmtMoney(c.lp)}) ÷ ${fmtShares(c.n)} = ${fmtPrice(bp.v)}`
          : `${fmtMoney(c.kind === 'np' ? c.lp : c.cap)} ÷ ${fmtShares(c.n)} = ${fmtPrice(bp.v)}`,
        inputs: [
          { name: 'Liquidation preference', value: c.lp.toFixed(2) },
          { name: 'As-converted shares', value: String(c.n) },
          ...(c.cap ? [{ name: 'Participation cap', value: c.cap.toFixed(2) }] : []),
        ],
        value: bp.v.toFixed(6),
        unit: 'price',
      });
    }
  }
  if (bp.v.isZero()) {
    steps.push({
      id: 'pref_stack',
      label: 'Preference stack',
      formula: 'E = Σ LP of ranks paid so far',
      substituted: `${fmtMoney(bp.E)} of ${fmtMoney(L)} total preference`,
      inputs: [],
      value: bp.E.toFixed(2),
      unit: 'money',
    });
  } else {
    steps.push({
      id: 'proceeds_at_v',
      label: 'Exit value where that happens',
      formula: 'E(v*) = Σ every holder’s payout at v*',
      substituted: `E(${fmtPrice(bp.v)}) = ${fmtMoney(bp.E)}` + (expenses.gt(0) ? ` + expenses ${fmtMoney(expenses)}` : ''),
      inputs: [],
      value: bp.E.add(expenses).toFixed(2),
      unit: 'money',
    });
  }
  return steps;
}

export function takesLabel(t: WaterfallTakes): string {
  return {
    preference: 'Preference',
    converts: 'Converts',
    participates: 'Participates',
    capped: 'Capped',
    common: 'Common',
    options: 'Options',
    nothing: 'Nothing',
  }[t];
}
