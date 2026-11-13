/**
 * Priced round with SAFE conversion and option-pool top-up (domain-math §3).
 * Exact solve in u = 1/PPS, discount-set iteration, then the deterministic integerization B1–B7.
 * Output has the same shape as the API's RoundResult so client and server results render alike.
 */
import { Rational, ZERO, ONE } from './rational';
import { fmtMoney, fmtPrice, fmtShares, fmtPct } from '../format';
import type { EngineOutcome, ExplainStep, ExplainInput, Group, RoundResult } from './types';

/** Prices are emitted half-up at 6 dp (A3). See report: domain-math B4 says 4 dp, A3 and the oracle say 6. */
export const PRICE_SCALE = 6;
const RATIO_DP = 10;

export interface RoundSafe {
  id: string;
  stakeholderId: string;
  name: string;
  principal: Rational;
  cap: Rational | null;
  discount: Rational | null;
}

export interface RoundInvestor {
  rowId: string;
  stakeholderId: string | null;
  name: string;
  amount: Rational;
}

export interface BaseHolder {
  key: string;
  stakeholderId: string | null;
  label: string;
  group: Group;
  /** FD shares in the base (holdings as-converted + options outstanding). */
  fdShares: bigint;
}

export interface RoundBase {
  /** O: outstanding, as-converted. */
  os: bigint;
  /** G: options outstanding. */
  options: bigint;
  /** P₀: unallocated pool. */
  pool: bigint;
  holders: BaseHolder[];
  poolKey: string;
  poolLabel: string;
  asOf: string;
}

export interface RoundParams {
  preMoney: Rational;
  investors: RoundInvestor[];
  pool: { mode: 'pre' | 'post' | 'none'; sizing: 'target' | 'exact'; target: Rational | null; exact: bigint | null };
  /** SAFEs converting in this round (already filtered by the include flag). */
  safes: RoundSafe[];
}

export interface SafeOutcome {
  safe: RoundSafe;
  capPrice: Rational | null;
  discountPrice: Rational | null;
  price: Rational;
  term: 'cap' | 'discount' | 'round_price';
  shares: bigint;
}

export interface RoundExact {
  u: Rational;
  ppsExact: Rational;
  K: Rational;
  iterations: { n: number; D: string[]; pps: Rational; K: Rational }[];
}

export interface RoundComputation {
  result: RoundResult;
  exact: RoundExact;
  safes: SafeOutcome[];
  c0: bigint;
}

const fail = (code: string, pointer: string, message: string, params?: Record<string, unknown>): EngineOutcome<never> => ({
  ok: false,
  error: { code, pointer, message, params },
});

function ratio(r: Rational): string {
  return r.toFixed(RATIO_DP);
}

export function solveRound(base: RoundBase, p: RoundParams): EngineOutcome<RoundComputation> {
  const C0 = Rational.from(base.os + base.options + base.pool);
  const P0 = Rational.from(base.pool);
  const Vpre = p.preMoney;
  const N = Rational.sum(p.investors.map((i) => i.amount));
  const Vpost = Vpre.add(N);
  const mode = p.pool.mode;
  const exactSizing = p.pool.sizing === 'exact';
  const t = mode === 'none' || exactSizing ? ZERO : (p.pool.target ?? ZERO);
  const Tfix = exactSizing && mode !== 'none' ? Rational.from(p.pool.exact ?? 0n) : null;

  if (Vpre.le(0)) return fail('out_of_range', '/preMoney', 'Enter a pre-money valuation, like 24m.');
  if (p.investors.length === 0) return fail('required', '/investors', 'Add at least one investor.');
  for (const [i, inv] of p.investors.entries()) {
    if (inv.amount.le(0)) return fail('out_of_range', `/investors/${i}/amount`, 'Enter an amount greater than 0.');
  }
  if (!exactSizing && mode !== 'none' && (t.lt(0) || t.gt('0.5'))) {
    return fail('out_of_range', '/pool/targetAvailable', 'Enter a pool target between 0% and 50%.');
  }
  if (t.ge(1)) return fail('pool_target_infeasible', '/pool/targetAvailable', 'The pool target must be below 100%.');
  if (mode === 'pre' && !exactSizing && t.mul(Vpost).ge(Vpre)) {
    return fail(
      'pool_target_infeasible',
      '/pool/targetAvailable',
      'These inputs can’t balance: the pool target plus new investors would exceed 100% of the company. Lower the pool target or the raise.',
    );
  }

  const safes = p.safes;
  const capped = (s: RoundSafe) => s.cap !== null && s.cap.gt(0);
  let D = new Set(safes.filter((s) => !capped(s)).map((s) => s.id));
  const iterations: RoundExact['iterations'] = [];
  const maxIter = 2 * safes.length + 2;
  let u = ZERO;
  let K = ZERO;
  let Texact = ZERO;
  let pps = ZERO;
  let stable = false;
  let poolCollapsed = false;

  for (let it = 0; it < maxIter; it++) {
    const Fc = Rational.sum(safes.filter((s) => !D.has(s.id)).map((s) => s.principal.div(s.cap as Rational)));
    const A = Rational.sum(safes.filter((s) => D.has(s.id)).map((s) => s.principal.div(ONE.sub(s.discount ?? ZERO))));
    if (Fc.ge(1)) {
      return fail(
        'safe_ownership_infeasible',
        '/safes',
        'The converting SAFEs would own 100% or more of the company at their caps. Exclude a SAFE or check the caps.',
      );
    }
    const oneMinusFc = ONE.sub(Fc);
    const C0adj = C0.div(oneMinusFc);
    const Aadj = A.div(oneMinusFc);
    poolCollapsed = false;
    if (mode === 'pre' && !exactSizing) {
      const den = Vpre.sub(t.mul(Vpost)).sub(Aadj);
      if (den.le(0)) {
        return fail(
          'pool_target_infeasible',
          '/pool/targetAvailable',
          'These inputs can’t balance: the pool target plus new investors would exceed 100% of the company. Lower the pool target or the raise.',
        );
      }
      u = C0adj.sub(P0).div(den);
      Texact = t.mul(Vpost).mul(u).sub(P0);
      if (Texact.lt(0)) {
        const den2 = Vpre.sub(Aadj);
        if (den2.le(0)) return fail('safe_ownership_infeasible', '/preMoney', 'The pre-money valuation is too low for the converting SAFEs.');
        u = C0adj.div(den2);
        Texact = ZERO;
        poolCollapsed = true;
      }
    } else if (mode === 'pre' && exactSizing) {
      const den = Vpre.sub(Aadj);
      if (den.le(0)) return fail('safe_ownership_infeasible', '/preMoney', 'The pre-money valuation is too low for the converting SAFEs.');
      u = C0adj.add(Tfix ?? ZERO).div(den);
      Texact = Tfix ?? ZERO;
    } else {
      const den = Vpre.sub(Aadj);
      if (den.le(0)) return fail('safe_ownership_infeasible', '/preMoney', 'The pre-money valuation is too low for the converting SAFEs.');
      u = C0adj.div(den);
      Texact = ZERO;
    }
    pps = u.inv();
    K = C0.add(A.mul(u)).div(oneMinusFc);
    iterations.push({ n: it, D: [...D].sort(), pps, K });

    const newD = new Set<string>();
    for (const s of safes) {
      const capP = capped(s) ? (s.cap as Rational).div(K) : null;
      const discP = s.discount !== null ? pps.mul(ONE.sub(s.discount)) : null;
      if (capP === null) newD.add(s.id);
      else if (discP !== null && discP.lt(capP)) newD.add(s.id);
    }
    const same = newD.size === D.size && [...newD].every((x) => D.has(x));
    if (same) {
      stable = true;
      break;
    }
    D = newD;
  }
  if (!stable) {
    return fail('safe_conversion_unstable', '/safes', 'The SAFE conversion terms don’t settle on one price. Check the caps and discounts.');
  }

  // Phase B — integerization (B1–B7).
  const safeOut: SafeOutcome[] = safes.map((s) => {
    const capP = capped(s) ? (s.cap as Rational).div(K) : null;
    const discP = s.discount !== null ? pps.mul(ONE.sub(s.discount)) : null;
    const atDiscount = D.has(s.id);
    const price = atDiscount ? pps.mul(ONE.sub(s.discount ?? ZERO)) : (capP as Rational);
    const term: SafeOutcome['term'] = atDiscount ? (s.discount !== null && !s.discount.isZero() ? 'discount' : 'round_price') : 'cap';
    return { safe: s, capPrice: capP, discountPrice: discP, price, term, shares: s.principal.div(price).floor() };
  });
  const sumS = safeOut.reduce((a, s) => a + s.shares, 0n);
  const c0 = base.os + base.options + base.pool;

  let T = 0n;
  let Fpre: bigint;
  let ppsIssued: Rational;
  const newShares = new Map<string, bigint>();
  if (mode === 'pre') {
    T = exactSizing ? (p.pool.exact ?? 0n) : maxBig(0n, Texact.ceil());
    Fpre = c0 + sumS + T;
    ppsIssued = Vpre.div(Fpre).roundHalfUp(PRICE_SCALE);
    for (const inv of p.investors) newShares.set(inv.rowId, inv.amount.div(ppsIssued).floor());
  } else {
    Fpre = c0 + sumS;
    ppsIssued = Vpre.div(Fpre).roundHalfUp(PRICE_SCALE);
    for (const inv of p.investors) newShares.set(inv.rowId, inv.amount.div(ppsIssued).floor());
    const sumNew = [...newShares.values()].reduce((a, b) => a + b, 0n);
    if (mode === 'post') {
      if (exactSizing) T = p.pool.exact ?? 0n;
      else {
        const Tp = t.mul(Fpre + sumNew).sub(P0).div(ONE.sub(t));
        T = maxBig(0n, Tp.ceil());
      }
    }
  }
  const sumNew = [...newShares.values()].reduce((a, b) => a + b, 0n);
  const Fpost = Fpre + sumNew + (mode === 'post' ? T : 0n);
  const FpostR = Rational.from(Fpost);
  const C0R = Rational.from(c0);
  const postPool = Rational.from(base.pool + T).div(FpostR);

  // Rows: base holders + converting SAFE holders + new investors + pool.
  interface Acc {
    key: string;
    stakeholderId: string | null;
    label: string;
    group: Group;
    isNew: boolean;
    before: bigint;
    added: bigint;
  }
  const rows = new Map<string, Acc>();
  for (const h of base.holders) {
    rows.set(h.key, { key: h.key, stakeholderId: h.stakeholderId, label: h.label, group: h.group, isNew: false, before: h.fdShares, added: 0n });
  }
  for (const s of safeOut) {
    const k = s.safe.stakeholderId;
    const row = rows.get(k);
    if (row) row.added += s.shares;
    else rows.set(k, { key: k, stakeholderId: k, label: s.safe.name, group: 'investors', isNew: false, before: 0n, added: s.shares });
  }
  for (const inv of p.investors) {
    const add = newShares.get(inv.rowId) ?? 0n;
    const existing = inv.stakeholderId ? rows.get(inv.stakeholderId) : undefined;
    if (existing) existing.added += add;
    else {
      const key = inv.stakeholderId ?? `new:${inv.rowId}`;
      rows.set(key, { key, stakeholderId: inv.stakeholderId, label: inv.name, group: 'investors', isNew: true, before: 0n, added: add });
    }
  }
  rows.set(base.poolKey, {
    key: base.poolKey,
    stakeholderId: null,
    label: base.poolLabel,
    group: 'pool_available',
    isNew: false,
    before: base.pool,
    added: T,
  });

  const outRows: RoundResult['rows'] = [];
  const groupAcc = new Map<Group, { before: Rational; after: Rational }>();
  for (const r of rows.values()) {
    const after = r.before + r.added;
    const pb = c0 > 0n ? Rational.from(r.before).div(C0R) : ZERO;
    const pa = Rational.from(after).div(FpostR);
    outRows.push({
      key: r.key,
      stakeholderId: r.stakeholderId,
      label: r.label,
      group: r.group,
      isNew: r.isNew,
      sharesBefore: Number(r.before),
      fdPctBefore: ratio(pb),
      newShares: Number(r.added),
      sharesAfter: Number(after),
      fdPctAfter: ratio(pa),
      deltaPp: pa.sub(pb).toFixed(RATIO_DP),
    });
    const g = groupAcc.get(r.group) ?? { before: ZERO, after: ZERO };
    groupAcc.set(r.group, { before: g.before.add(pb), after: g.after.add(pa) });
  }
  const groupOrder: Group[] = ['founders', 'employees_advisors', 'investors', 'other', 'pool_available'];
  const groups: RoundResult['groups'] = groupOrder
    .filter((g) => groupAcc.has(g))
    .map((g) => {
      const v = groupAcc.get(g) as { before: Rational; after: Rational };
      return { group: g, fdPctBefore: ratio(v.before), fdPctAfter: ratio(v.after), deltaPp: v.after.sub(v.before).toFixed(RATIO_DP) };
    });

  const trace = buildTrace({
    base,
    p,
    c0,
    Vpre,
    Vpost,
    t,
    iterations,
    K,
    safeOut,
    T,
    Texact,
    poolCollapsed,
    Fpre,
    ppsExactPre: Vpre.div(Fpre),
    ppsIssued,
    newShares,
    Fpost,
    postPool,
    rows: outRows,
  });

  const result: RoundResult = {
    pricePerShare: ppsIssued.toFixed(PRICE_SCALE),
    preMoney: Vpre.toFixed(2),
    postMoney: Vpost.toFixed(2),
    totalRaise: N.toFixed(2),
    fdPre: Number(Fpre),
    fdPost: Number(Fpost),
    poolTopUpShares: Number(T),
    postPoolPct: ratio(postPool),
    investors: p.investors.map((i) => ({
      rowId: i.rowId,
      stakeholderId: i.stakeholderId,
      name: i.name,
      amount: i.amount.toFixed(2),
      shares: Number(newShares.get(i.rowId) ?? 0n),
    })),
    safes: safeOut.map((s) => ({
      safeId: s.safe.id,
      stakeholderId: s.safe.stakeholderId,
      name: s.safe.name,
      principal: s.safe.principal.toFixed(2),
      capPrice: s.capPrice ? s.capPrice.toFixed(PRICE_SCALE) : null,
      discountPrice: s.discountPrice ? s.discountPrice.toFixed(PRICE_SCALE) : null,
      conversionPrice: s.price.toFixed(PRICE_SCALE),
      term: s.term,
      shares: Number(s.shares),
    })),
    rows: outRows,
    groups,
    trace,
  };
  void C0R;
  return { ok: true, value: { result, exact: { u, ppsExact: pps, K, iterations }, safes: safeOut, c0 } };
}

function maxBig(a: bigint, b: bigint): bigint {
  return a > b ? a : b;
}

interface TraceCtx {
  base: RoundBase;
  p: RoundParams;
  c0: bigint;
  Vpre: Rational;
  Vpost: Rational;
  t: Rational;
  iterations: RoundExact['iterations'];
  K: Rational;
  safeOut: SafeOutcome[];
  T: bigint;
  Texact: Rational;
  poolCollapsed: boolean;
  Fpre: bigint;
  ppsExactPre: Rational;
  ppsIssued: Rational;
  newShares: Map<string, bigint>;
  Fpost: bigint;
  postPool: Rational;
  rows: RoundResult['rows'];
}

const capt = (label: string, asOf: string): ExplainInput['source'] => ({ kind: 'captable', label: `Cap table as of ${asOf}` + (label ? ` · ${label}` : '') });
const inp = (field: string, label: string): ExplainInput['source'] => ({ kind: 'scenario_input', field, label });

function buildTrace(c: TraceCtx): ExplainStep[] {
  const steps: ExplainStep[] = [];
  const { base, p } = c;
  steps.push({
    id: 'base_os',
    label: 'Outstanding shares today',
    formula: 'O = issued shares, preferred as-converted',
    substituted: `O = ${fmtShares(base.os)}`,
    inputs: [{ name: 'Outstanding shares', value: String(base.os), source: capt('', base.asOf) }],
    value: String(base.os),
    unit: 'shares',
  });
  steps.push({
    id: 'base_options',
    label: 'Options outstanding',
    formula: 'G = granted − exercised − cancelled',
    substituted: `G = ${fmtShares(base.options)}`,
    inputs: [{ name: 'Options outstanding', value: String(base.options), source: capt('', base.asOf) }],
    value: String(base.options),
    unit: 'shares',
  });
  steps.push({
    id: 'base_pool',
    label: 'Unallocated pool today',
    formula: 'P₀ = reserved − granted + cancelled',
    substituted: `P₀ = ${fmtShares(base.pool)}`,
    inputs: [{ name: 'Pool available', value: String(base.pool), source: capt('', base.asOf) }],
    value: String(base.pool),
    unit: 'shares',
  });
  steps.push({
    id: 'c0',
    label: 'Fully diluted shares today',
    formula: 'C₀ = O + G + P₀',
    substituted: `${fmtShares(base.os)} + ${fmtShares(base.options)} + ${fmtShares(base.pool)} = ${fmtShares(c.c0)}`,
    inputs: [
      { name: 'O', value: String(base.os), stepRef: 'base_os' },
      { name: 'G', value: String(base.options), stepRef: 'base_options' },
      { name: 'P₀', value: String(base.pool), stepRef: 'base_pool' },
    ],
    value: String(c.c0),
    unit: 'shares',
  });
  for (const it of c.iterations) {
    if (c.safeOut.length === 0) break;
    const d = it.D.length === 0 ? '∅' : `{${it.D.map((id) => c.safeOut.find((s) => s.safe.id === id)?.safe.name ?? id).join(', ')}}`;
    steps.push({
      id: `safe_iter_${it.n}`,
      label: `SAFE solve, pass ${it.n + 1}`,
      formula: 'solve u = 1/PPS with discount set D fixed; re-check cap vs discount',
      substituted: `D = ${d} → PPS ${fmtPrice(it.pps)} (exact ${it.pps.toFixed(10)}…), K = ${it.K.toFixed(4)}`,
      inputs: [],
      value: it.pps.toFixed(10),
      unit: 'price',
    });
  }
  if (c.safeOut.length > 0) {
    steps.push({
      id: 'k_capitalization',
      label: 'Company capitalization for the SAFEs',
      formula: 'K = C₀ + Σ SAFE shares (excludes the pool top-up and new money)',
      substituted: `K = ${c.K.toFixed(4)}`,
      inputs: [{ name: 'C₀', value: String(c.c0), stepRef: 'c0' }],
      value: c.K.toFixed(10),
      unit: 'shares',
    });
  }
  c.safeOut.forEach((s, i) => {
    const capTxt = s.capPrice ? `cap price ${fmtMoney(s.safe.cap)} ÷ K = ${fmtPrice(s.capPrice)}` : 'no cap';
    const discTxt = s.discountPrice ? `discount price PPS × (1 − ${fmtPct(s.safe.discount, 0)}) = ${fmtPrice(s.discountPrice)}` : 'no discount';
    steps.push({
      id: `safe_${s.safe.id}_price`,
      label: `${s.safe.name}: conversion price`,
      formula: 'q = min(cap ÷ K, PPS × (1 − d)); tie → cap',
      substituted: `${capTxt}; ${discTxt} → ${s.term === 'cap' ? 'cap' : s.term === 'discount' ? 'discount' : 'round price'} wins: ${fmtPrice(s.price)}`,
      inputs: [
        { name: 'Principal', value: s.safe.principal.toFixed(2), source: { kind: 'transaction', id: s.safe.id, label: `${s.safe.name} SAFE` } },
        ...(s.safe.cap ? [{ name: 'Valuation cap', value: s.safe.cap.toFixed(2), source: { kind: 'transaction' as const, id: s.safe.id, label: `${s.safe.name} SAFE` } }] : []),
        { name: 'K', value: c.K.toFixed(10), stepRef: 'k_capitalization' },
      ],
      value: s.price.toFixed(PRICE_SCALE),
      unit: 'price',
    });
    steps.push({
      id: `safe_${s.safe.id}_shares`,
      label: `${s.safe.name}: conversion shares`,
      formula: 'S = floor(principal ÷ q), from the exact price',
      substituted: `floor(${fmtMoney(s.safe.principal)} ÷ ${s.price.toFixed(10)}…) = ${fmtShares(s.shares)}`,
      inputs: [
        { name: 'Principal', value: s.safe.principal.toFixed(2), source: { kind: 'transaction', id: s.safe.id, label: `${s.safe.name} SAFE` } },
        { name: 'Conversion price', value: s.price.toFixed(PRICE_SCALE), stepRef: `safe_${s.safe.id}_price` },
      ],
      value: String(s.shares),
      unit: 'shares',
    });
    void i;
  });
  if (p.pool.mode !== 'none') {
    const isPre = p.pool.mode === 'pre';
    const exact = p.pool.sizing === 'exact';
    steps.push({
      id: 'pool_topup',
      label: 'Option pool top-up',
      formula: exact
        ? 'T = exact shares entered'
        : isPre
          ? 'T = ceil(t × V_post ÷ PPS − P₀); pool and price solved together'
          : 'T = ceil((t × (F_pre + new shares) − P₀) ÷ (1 − t))',
      substituted: exact
        ? `T = ${fmtShares(c.T)}`
        : c.poolCollapsed
          ? `Existing pool ${fmtShares(base.pool)} already meets ${fmtPct(c.t)} → T = 0`
          : isPre
            ? `${fmtPct(c.t)} × ${fmtMoney(c.Vpost)} × u − ${fmtShares(base.pool)} = ${c.Texact.toFixed(2)} → ${fmtShares(c.T)}`
            : `→ ${fmtShares(c.T)}`,
      inputs: [
        ...(exact
          ? [{ name: 'Exact shares', value: String(c.T), source: inp('/pool/exactShares', 'Pool top-up shares') }]
          : [{ name: 'Pool target', value: c.t.toFixed(4), source: inp('/pool/targetAvailable', 'Option pool target') }]),
        { name: 'P₀', value: String(base.pool), stepRef: 'base_pool' },
      ],
      value: String(c.T),
      unit: 'shares',
    });
  }
  const sumS = c.safeOut.reduce((a, s) => a + s.shares, 0n);
  const preT = p.pool.mode === 'pre' ? c.T : 0n;
  steps.push({
    id: 'fd_pre',
    label: 'Pre-money fully diluted shares',
    formula: p.pool.mode === 'pre' ? 'F_pre = C₀ + Σ SAFE shares + T' : 'F_pre = C₀ + Σ SAFE shares',
    substituted:
      `${fmtShares(c.c0)} + ${fmtShares(sumS)}` + (p.pool.mode === 'pre' ? ` + ${fmtShares(preT)}` : '') + ` = ${fmtShares(c.Fpre)}`,
    inputs: [
      { name: 'C₀', value: String(c.c0), stepRef: 'c0' },
      ...c.safeOut.map((s) => ({ name: `${s.safe.name} shares`, value: String(s.shares), stepRef: `safe_${s.safe.id}_shares` })),
      ...(p.pool.mode === 'pre' ? [{ name: 'T', value: String(c.T), stepRef: 'pool_topup' }] : []),
    ],
    value: String(c.Fpre),
    unit: 'shares',
  });
  steps.push({
    id: 'pps',
    label: 'Price per share',
    formula: 'PPS = pre-money ÷ pre-money FD shares (half-up, 6 dp)',
    substituted: `${fmtMoney(c.Vpre)} ÷ ${fmtShares(c.Fpre)} = ${c.ppsExactPre.toFixed(10)}… → ${c.ppsIssued.toFixed(PRICE_SCALE)}`,
    inputs: [
      { name: 'Pre-money', value: c.Vpre.toFixed(2), source: inp('/preMoney', 'Pre-money valuation') },
      { name: 'Pre-money FD shares', value: String(c.Fpre), stepRef: 'fd_pre' },
    ],
    value: c.ppsIssued.toFixed(PRICE_SCALE),
    unit: 'price',
  });
  p.investors.forEach((inv, i) => {
    const n = c.newShares.get(inv.rowId) ?? 0n;
    steps.push({
      id: `new_shares_${inv.rowId}`,
      label: `${inv.name}: new shares`,
      formula: 'floor(amount ÷ PPS)',
      substituted: `floor(${fmtMoney(inv.amount)} ÷ ${c.ppsIssued.toFixed(PRICE_SCALE)}) = ${fmtShares(n)}`,
      inputs: [
        { name: 'Amount', value: inv.amount.toFixed(2), source: inp(`/investors/${i}/amount`, `${inv.name} amount`) },
        { name: 'PPS', value: c.ppsIssued.toFixed(PRICE_SCALE), stepRef: 'pps' },
      ],
      value: String(n),
      unit: 'shares',
    });
  });
  const sumNew = [...c.newShares.values()].reduce((a, b) => a + b, 0n);
  steps.push({
    id: 'fd_post',
    label: 'Post-close fully diluted shares',
    formula: p.pool.mode === 'post' ? 'F_post = F_pre + new shares + T' : 'F_post = F_pre + new shares',
    substituted:
      `${fmtShares(c.Fpre)} + ${fmtShares(sumNew)}` + (p.pool.mode === 'post' ? ` + ${fmtShares(c.T)}` : '') + ` = ${fmtShares(c.Fpost)}`,
    inputs: [
      { name: 'F_pre', value: String(c.Fpre), stepRef: 'fd_pre' },
      ...p.investors.map((inv) => ({ name: `${inv.name} shares`, value: String(c.newShares.get(inv.rowId) ?? 0n), stepRef: `new_shares_${inv.rowId}` })),
    ],
    value: String(c.Fpost),
    unit: 'shares',
  });
  steps.push({
    id: 'post_pool_pct',
    label: 'Unallocated pool after the round',
    formula: '(P₀ + T) ÷ F_post',
    substituted: `(${fmtShares(base.pool)} + ${fmtShares(c.T)}) ÷ ${fmtShares(c.Fpost)} = ${fmtPct(c.postPool, 4)}`,
    inputs: [
      { name: 'P₀', value: String(base.pool), stepRef: 'base_pool' },
      { name: 'T', value: String(c.T), stepRef: 'pool_topup' },
      { name: 'F_post', value: String(c.Fpost), stepRef: 'fd_post' },
    ],
    value: c.postPool.toFixed(RATIO_DP),
    unit: 'ratio',
  });
  for (const r of c.rows) {
    steps.push({
      id: `holder_${r.key}_after_pct`,
      label: `${r.label}: post-close FD %`,
      formula: 'shares after ÷ F_post',
      substituted: `${fmtShares(r.sharesAfter)} ÷ ${fmtShares(c.Fpost)} = ${fmtPct(r.fdPctAfter, 4)} (was ${fmtPct(r.fdPctBefore, 4)})`,
      inputs: [
        { name: 'Shares before', value: String(r.sharesBefore), source: capt(r.label, base.asOf) },
        { name: 'New shares', value: String(r.newShares) },
        { name: 'F_post', value: String(c.Fpost), stepRef: 'fd_post' },
      ],
      value: r.fdPctAfter,
      unit: 'ratio',
    });
  }
  return steps;
}
