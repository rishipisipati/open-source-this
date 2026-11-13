/**
 * Golden values from handoff/arch/domain-math.md, produced by the exact-rational oracle
 * handoff/arch/reference/tranche_math_ref.py. Comparison is exact (string / bigint equality).
 */
import { describe, expect, it } from 'vitest';
import { Rational, R } from './rational';
import { monthsElapsed, vestedAsOf } from './vesting';
import { solveRound, type RoundBase, type RoundParams, type RoundSafe } from './round';
import {
  allocateCents,
  breakpoints,
  computeWaterfall,
  solveV,
  tailSlopes,
  type WaterfallModel,
} from './waterfall';
import { fullyDiluted, pct, safeEstimates } from './captable';

describe('Rational', () => {
  it('parses decimals exactly and rounds half-up', () => {
    expect(R('1.600000').eq(R('1.6'))).toBe(true);
    expect(R('0.1').add('0.2').eq('0.3')).toBe(true);
    expect(R(2).div(3).toFixed(10)).toBe('0.6666666667');
    expect(R('2.5').roundHalfUp(0).toFixed(0)).toBe('3');
    expect(R('-2.5').roundHalfUp(0).toFixed(0)).toBe('-3');
    expect(R('2.4e7').eq(24000000)).toBe(true);
    expect(R(-7).div(2).floor()).toBe(-4n);
    expect(R(-7).div(2).ceil()).toBe(-3n);
  });
});

describe('Example 1 — OS vs FD', () => {
  const os = 4_000_000n + 3_000_000n + 1_000_000n + 20_000n;
  const G = 48_000n + 100_000n;
  const P = 1_500_000n - 148_000n - 20_000n;
  const fd = fullyDiluted({ os, optionsOutstanding: G, poolAvailable: P });
  it('totals', () => {
    expect(os).toBe(8_020_000n);
    expect(G).toBe(148_000n);
    expect(P).toBe(1_332_000n);
    expect(fd).toBe(9_500_000n);
  });
  it('percentages', () => {
    expect(pct(4_000_000n, os)).toBe('0.4987531172');
    expect(pct(4_000_000n, fd)).toBe('0.4210526316');
    expect(pct(20_000n, os)).toBe('0.0024937656');
    expect(pct(120_000n, fd)).toBe('0.0126315789');
    expect(pct(1_000_000n, fd)).toBe('0.1052631579');
    expect(pct(P, fd)).toBe('0.1402105263');
  });
  it('SAFE estimate (not in FD)', () => {
    expect(safeEstimates(fd, [{ principal: '500000', cap: '10000000' }])).toEqual([500_000n]);
  });
});

describe('Example 1b — vesting', () => {
  const g48 = { quantity: 48_000, startDate: '2024-03-01', months: 48, cliffMonths: 12 };
  const g10 = { quantity: 10_000, startDate: '2024-01-15', months: 48, cliffMonths: 12 };
  it.each([
    ['2025-02-28', 11, 0n],
    ['2025-03-01', 12, 12_000n],
    ['2025-06-30', 15, 15_000n],
    ['2029-03-01', 60, 48_000n],
  ])('48k grant as of %s', (d, m, v) => {
    expect(monthsElapsed(g48.startDate, d)).toBe(m);
    expect(vestedAsOf(g48, d)).toBe(v);
  });
  it.each([
    ['2025-02-14', 12, 2_500n],
    ['2025-02-15', 13, 2_708n],
    ['2028-01-15', 48, 10_000n],
  ])('10k grant as of %s', (d, m, v) => {
    expect(monthsElapsed(g10.startDate, d)).toBe(m);
    expect(vestedAsOf(g10, d)).toBe(v);
  });
  it('month-end anchor', () => {
    expect(monthsElapsed('2024-01-31', '2024-02-28')).toBe(0);
    expect(monthsElapsed('2024-01-31', '2024-02-29')).toBe(1);
    expect(monthsElapsed('2024-01-31', '2025-02-28')).toBe(13);
  });
  it('before start and quarterly frequency', () => {
    expect(vestedAsOf(g48, '2024-01-01')).toBe(0n);
    expect(vestedAsOf({ ...g48, frequency: 'quarterly' }, '2025-05-01')).toBe(12_000n);
    expect(vestedAsOf({ ...g48, frequency: 'quarterly' }, '2025-06-01')).toBe(15_000n);
  });
});

/* ------------------------------------------------------------- round fixtures */

function base(C0os: bigint, G: bigint, P0: bigint): RoundBase {
  return {
    os: C0os,
    options: G,
    pool: P0,
    asOf: '2026-11-12',
    holders: [
      { key: 'founders', stakeholderId: 'founders', label: 'Founders', group: 'founders', fdShares: C0os },
      { key: 'options', stakeholderId: 'options', label: 'Options', group: 'employees_advisors', fdShares: G },
    ],
    poolKey: 'pool:p',
    poolLabel: 'Option pool',
  };
}
const safe = (id: string, inv: string, cap: string | null, disc: string | null): RoundSafe => ({
  id,
  stakeholderId: `safe-${id}`,
  name: `SAFE ${id}`,
  principal: R(inv),
  cap: cap ? R(cap) : null,
  discount: disc ? R(disc) : null,
});
const params = (pre: string, investors: [string, string][], mode: 'pre' | 'post' | 'none', t: string, safes: RoundSafe[]): RoundParams => ({
  preMoney: R(pre),
  investors: investors.map(([id, a]) => ({ rowId: id, stakeholderId: null, name: id, amount: R(a) })),
  pool: { mode, sizing: 'target', target: R(t), exact: null },
  safes,
});
function after(res: ReturnType<typeof solveRound>, key: string): string {
  if (!res.ok) throw new Error(res.error.message);
  const row = res.value.result.rows.find((r) => r.key === key);
  if (!row) throw new Error(`no row ${key}`);
  return row.fdPctAfter;
}

describe('Example 2 — pre-money shuffle, caps win', () => {
  const res = solveRound(
    base(7_000_000n, 500_000n, 500_000n),
    params('22000000', [['lead', '6000000'], ['second', '2000000']], 'pre', '0.1', [
      safe('A', '1000000', '8000000', null),
      safe('B', '750000', '10000000', '0.2'),
    ]),
  );
  it('solves', () => {
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    const { result, exact } = res.value;
    expect(exact.iterations.length).toBe(1);
    expect(exact.u.eq(R('0.5'))).toBe(true);
    expect(exact.K.eq(10_000_000)).toBe(true);
    expect(result.safes.map((s) => s.shares)).toEqual([1_250_000, 750_000]);
    expect(result.safes.map((s) => s.term)).toEqual(['cap', 'cap']);
    expect(result.safes[1]?.capPrice).toBe('1.000000');
    expect(result.safes[1]?.discountPrice).toBe('1.600000');
    expect(result.poolTopUpShares).toBe(1_000_000);
    expect(result.fdPre).toBe(11_000_000);
    expect(result.pricePerShare).toBe('2.000000');
    expect(result.investors.map((i) => i.shares)).toEqual([3_000_000, 1_000_000]);
    expect(result.fdPost).toBe(15_000_000);
    expect(result.postPoolPct).toBe('0.1000000000');
    expect(result.postMoney).toBe('30000000.00');
  });
  it('after %', () => {
    expect(after(res, 'founders')).toBe('0.4666666667');
    expect(after(res, 'options')).toBe('0.0333333333');
    expect(after(res, 'pool:p')).toBe('0.1000000000');
    expect(after(res, 'safe-A')).toBe('0.0833333333');
    expect(after(res, 'safe-B')).toBe('0.0500000000');
    expect(after(res, 'new:lead')).toBe('0.2000000000');
    expect(after(res, 'new:second')).toBe('0.0666666667');
    if (!res.ok) return;
    const f = res.value.result.rows.find((r) => r.key === 'founders');
    expect(f?.fdPctBefore).toBe('0.8750000000');
    expect(f?.deltaPp).toBe('-0.4083333333');
  });
  it('emits the explain step ids of domain-math §4', () => {
    if (!res.ok) return;
    const ids = res.value.result.trace.map((s) => s.id);
    for (const id of ['base_os', 'base_options', 'base_pool', 'c0', 'safe_iter_0', 'k_capitalization', 'safe_A_price', 'safe_A_shares', 'pool_topup', 'fd_pre', 'pps', 'new_shares_lead', 'fd_post', 'post_pool_pct', 'holder_founders_after_pct']) {
      expect(ids).toContain(id);
    }
    expect(res.value.result.trace.find((s) => s.id === 'pps')?.value).toBe('2.000000');
  });
});

describe('Example 3 — discount wins after iteration', () => {
  const res = solveRound(
    base(7_000_000n, 500_000n, 500_000n),
    params('23000000', [['lead', '4500000']], 'pre', '0.1', [safe('A', '2000000', '10000000', null), safe('B', '800000', '20000000', '0.2')]),
  );
  it('iterates twice, D = {B}', () => {
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    const { exact, result } = res.value;
    expect(exact.iterations.length).toBe(2);
    expect(exact.iterations[0]?.D).toEqual([]);
    expect(exact.iterations[0]?.pps.eq(R(513).div(254))).toBe(true);
    expect(exact.iterations[1]?.D).toEqual(['B']);
    expect(exact.u.eq(R('0.5'))).toBe(true);
    expect(exact.K.eq(10_625_000)).toBe(true);
    expect(result.safes[0]?.conversionPrice).toBe('0.941176');
    expect(result.safes[0]?.shares).toBe(2_125_000);
    expect(result.safes[1]?.conversionPrice).toBe('1.600000');
    expect(result.safes[1]?.term).toBe('discount');
    expect(result.safes[1]?.capPrice).toBe('1.882353');
    expect(result.safes[1]?.shares).toBe(500_000);
    expect(result.poolTopUpShares).toBe(875_000);
    expect(result.fdPre).toBe(11_500_000);
    expect(result.pricePerShare).toBe('2.000000');
    expect(result.investors[0]?.shares).toBe(2_250_000);
    expect(result.fdPost).toBe(13_750_000);
    expect(result.postPoolPct).toBe('0.1000000000');
  });
  it('after %', () => {
    expect(after(res, 'founders')).toBe('0.5090909091');
    expect(after(res, 'safe-A')).toBe('0.1545454545');
    expect(after(res, 'safe-B')).toBe('0.0363636364');
    expect(after(res, 'new:lead')).toBe('0.1636363636');
    expect(after(res, 'options')).toBe('0.0363636364');
    expect(after(res, 'pool:p')).toBe('0.1000000000');
  });
});

describe('Decimal trap — round_decimal_trap_01', () => {
  it('S = 230,000 exactly (no off-by-one)', () => {
    const res = solveRound(base(3_450_000n, 0n, 0n), params('10000000', [['x', '1']], 'none', '0', [safe('T', '250000', '4000000', null)]));
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    expect(res.value.exact.K.eq(3_680_000)).toBe(true);
    expect(res.value.result.safes[0]?.shares).toBe(230_000);
  });
});

describe('Example 4 — post-money pool, floors and ceils', () => {
  const res = solveRound(
    base(7_000_000n, 500_000n, 500_000n),
    params('22000000', [['lead', '6000000'], ['second', '2000000']], 'post', '0.1', [
      safe('A', '1000000', '8000000', null),
      safe('B', '750000', '10000000', '0.2'),
    ]),
  );
  it('solves', () => {
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    const r = res.value.result;
    expect(r.pricePerShare).toBe('2.200000');
    expect(r.fdPre).toBe(10_000_000);
    expect(r.safes.map((s) => s.shares)).toEqual([1_250_000, 750_000]);
    expect(r.investors.map((i) => i.shares)).toEqual([2_727_272, 909_090]);
    expect(r.poolTopUpShares).toBe(959_596);
    expect(r.fdPost).toBe(14_595_958);
    expect(r.postPoolPct).toBe('0.1000000137');
  });
  it('after %', () => {
    expect(after(res, 'founders')).toBe('0.4795848275');
    expect(after(res, 'new:lead')).toBe('0.1868511817');
    expect(after(res, 'new:second')).toBe('0.0622836816');
    expect(after(res, 'safe-A')).toBe('0.0856401478');
    expect(after(res, 'safe-B')).toBe('0.0513840887');
    expect(after(res, 'options')).toBe('0.0342560591');
  });
});

describe('Contract example — ScenarioSeriesA reproduces the saved server result', () => {
  it('matches pricePerShare, fdPre, fdPost, top-up and SAFE shares', () => {
    const res = solveRound(
      { ...base(8_660_625n, 753_000n, 727_000n), holders: [{ key: 'maya', stakeholderId: 'maya', label: 'Maya Okafor', group: 'founders', fdShares: 4_000_000n }] },
      params('24000000', [['lead', '6000000']], 'pre', '0.10', [safe('bluefin', '1000000', '20000000', null)]),
    );
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    const r = res.value.result;
    expect(r.pricePerShare).toBe('2.111117');
    expect(r.fdPre).toBe(11_368_391);
    expect(r.fdPost).toBe(14_210_488);
    expect(r.poolTopUpShares).toBe(694_049);
    expect(r.postPoolPct).toBe('0.1000000141');
    expect(r.investors[0]?.shares).toBe(2_842_097);
    expect(r.safes[0]?.capPrice).toBe('1.873652');
    expect(r.safes[0]?.shares).toBe(533_717);
    const maya = r.rows.find((x) => x.key === 'maya');
    expect(maya?.fdPctBefore).toBe('0.3944530046');
    expect(maya?.fdPctAfter).toBe('0.2814822404');
    expect(maya?.deltaPp).toBe('-0.1129707642');
  });
});

describe('Round infeasibility', () => {
  it('rejects a pool target that cannot balance', () => {
    const res = solveRound(base(1_000_000n, 0n, 0n), params('1000000', [['x', '9000000']], 'pre', '0.5', []));
    expect(res.ok).toBe(false);
    if (res.ok) return;
    expect(res.error.code).toBe('pool_target_infeasible');
  });
  it('pre-mode pool already above target collapses to no top-up', () => {
    const res = solveRound(base(1_000_000n, 0n, 1_000_000n), params('10000000', [['x', '1000000']], 'pre', '0.1', []));
    expect(res.ok && res.value.result.poolTopUpShares).toBe(0);
  });
});

/* ------------------------------------------------------------- waterfall fixtures */

function ex5(): WaterfallModel {
  return {
    prefs: [
      { key: 'A', name: 'Series A', classKind: 'preferred', kind: 'np', shares: 2_000_000n, n: 2_000_000n, lp: R(5_000_000), cap: null, rank: 1, holders: [{ key: 'hA', shares: 2_000_000n }] },
      { key: 'Seed', name: 'Seed', classKind: 'preferred', kind: 'pc', shares: 1_000_000n, n: 1_000_000n, lp: R(1_000_000), cap: R(3_000_000), rank: 2, holders: [{ key: 'hSeed', shares: 1_000_000n }] },
    ],
    commons: [{ holderKey: 'hCommon', classKey: 'common', className: 'Common', n: 6_000_000n }],
    options: [
      { holderKey: 'hOpt050', grantKey: 'g050', className: 'Common', n: 500_000n, strike: R('0.50') },
      { holderKey: 'hOpt150', grantKey: 'g150', className: 'Common', n: 500_000n, strike: R('1.50') },
    ],
    holders: ['hA', 'hSeed', 'hCommon', 'hOpt050', 'hOpt150'].map((key) => ({ key, stakeholderId: key, name: key, kind: 'investor' as const, invested: null })),
  };
}

function payouts(m: WaterfallModel, E: number | string): Record<string, string> {
  const w = computeWaterfall(m, R(E));
  return Object.fromEntries(w.holders.map((h) => [h.key, h.exact.toFixed(2)]));
}

describe('Example 5 — seniority, non-participating, capped participating, options', () => {
  const m = ex5();
  it.each([
    [3_000_000, '0', ['3000000.00', '0.00', '0.00', '0.00', '0.00']],
    [5_500_000, '0', ['5000000.00', '500000.00', '0.00', '0.00', '0.00']],
    [10_000_000, '17/30', ['5000000.00', '1566666.67', '3400000.00', '33333.33', '0.00']],
    [13_250_000, '1', ['5000000.00', '2000000.00', '6000000.00', '250000.00', '0.00']],
    [24_500_000, '5/2', ['5000000.00', '3000000.00', '15000000.00', '1000000.00', '500000.00']],
    [26_750_000, '11/4', ['5500000.00', '3000000.00', '16500000.00', '1125000.00', '625000.00']],
    [50_000_000, '51/10', ['10200000.00', '5100000.00', '30600000.00', '2300000.00', '1800000.00']],
  ])('E = %i', (E, v, expected) => {
    expect(solveV(m, R(E)).toString()).toBe(v);
    const p = payouts(m, E);
    expect([p.hA, p.hSeed, p.hCommon, p.hOpt050, p.hOpt150]).toEqual(expected);
  });
  it('conversion flags at the boundaries', () => {
    const at245 = computeWaterfall(m, R(24_500_000));
    expect(at245.classes.find((c) => c.key === 'A')?.takes).toBe('preference'); // indifferent → not converted
    expect(at245.classes.find((c) => c.key === 'Seed')?.takes).toBe('capped');
    const at2675 = computeWaterfall(m, R(26_750_000));
    expect(at2675.classes.find((c) => c.key === 'A')?.takes).toBe('converts');
    expect(at2675.classes.find((c) => c.key === 'Seed')?.takes).toBe('capped');
    const at50 = computeWaterfall(m, R(50_000_000));
    expect(at50.classes.find((c) => c.key === 'Seed')?.takes).toBe('converts');
  });
  it('cents test at E = 10,000,000 (largest remainder)', () => {
    const w = computeWaterfall(m, R(10_000_000));
    const cents = Object.fromEntries(w.holders.map((h) => [h.key, h.cents]));
    expect(cents).toEqual({ hA: 500000000n, hSeed: 156666667n, hCommon: 340000000n, hOpt050: 3333333n, hOpt150: 0n });
    expect(w.holders.reduce((a, h) => a + h.cents, 0n)).toBe(1_000_000_000n);
  });
  it('breakpoints and tail slopes', () => {
    const bps = breakpoints(m);
    expect(bps.map((b) => b.E.toFixed(0))).toEqual(['0', '5000000', '6000000', '9500000', '17000000', '21000000', '24500000', '29000000']);
    expect(bps.map((b) => b.v.toFixed(2))).toEqual(['0.00', '0.00', '0.00', '0.50', '1.50', '2.00', '2.50', '3.00']);
    expect(bps[1]?.labels[0]).toContain('Rank 1 preference fully paid');
    expect(bps[5]?.labels[0]).toBe('Seed reaches participation cap');
    expect(bps[6]?.labels[0]).toBe('Series A converts to common');
    expect(bps[7]?.labels[0]).toBe('Seed converts to common');
    const last = bps[bps.length - 1];
    if (!last) throw new Error('no breakpoints');
    const tail = tailSlopes(m, last);
    expect(tail.get('hA')?.toFixed(2)).toBe('0.20');
    expect(tail.get('hSeed')?.toFixed(2)).toBe('0.10');
    expect(tail.get('hCommon')?.toFixed(2)).toBe('0.60');
    expect(tail.get('hOpt050')?.toFixed(2)).toBe('0.05');
    expect(tail.get('hOpt150')?.toFixed(2)).toBe('0.05');
  });
});

describe('Example 6 — unconverted SAFE at exit', () => {
  const m: WaterfallModel = {
    prefs: [{ key: 'safe:x', name: 'SAFE', classKind: 'safe', kind: 'np', shares: 1_000_000n, n: 1_000_000n, lp: R(1_000_000), cap: null, rank: 1, holders: [{ key: 'safeHolder', shares: 1_000_000n }] }],
    commons: [{ holderKey: 'c', classKey: 'common', className: 'Common', n: 9_000_000n }],
    options: [],
    holders: [
      { key: 'safeHolder', stakeholderId: 's', name: 'SAFE holder', kind: 'investor', invested: R(1_000_000) },
      { key: 'c', stakeholderId: 'c', name: 'Common', kind: 'founder', invested: null },
    ],
  };
  it.each([
    [5_000_000, '0.444444', '1000000.00', '4000000.00', 'preference'],
    [10_000_000, '1.000000', '1000000.00', '9000000.00', 'preference'],
    [20_000_000, '2.000000', '2000000.00', '18000000.00', 'converts'],
  ])('E = %i', (E, v, safeP, common, takes) => {
    const w = computeWaterfall(m, R(E));
    expect(w.v.toFixed(6)).toBe(v);
    expect(w.holders.find((h) => h.key === 'safeHolder')?.exact.toFixed(2)).toBe(safeP);
    expect(w.holders.find((h) => h.key === 'c')?.exact.toFixed(2)).toBe(common);
    expect(w.classes.find((c) => c.key === 'safe:x')?.takes).toBe(takes);
  });
  it('breakpoints 1,000,000 and 10,000,000', () => {
    expect(breakpoints(m).map((b) => b.E.toFixed(0))).toEqual(['0', '1000000', '10000000']);
  });
});

describe('Closed form vs iterative definition (property check on Example 5)', () => {
  // Reference §5.2: fixed conversion set X, pay preferences by seniority, share residual.
  const m = ex5();
  function distributeFixed(E: Rational, conv: Set<string>): Map<string, Rational> {
    const out = new Map<string, Rational>();
    let rem = E;
    for (const r of [...new Set(m.prefs.map((c) => c.rank))].sort()) {
      const rc = m.prefs.filter((c) => c.rank === r && !conv.has(c.key));
      if (rc.length === 0) continue;
      const Lr = Rational.sum(rc.map((c) => c.lp));
      const pay = Rational.min(rem, Lr);
      for (const c of rc) out.set(c.key, pay.mul(c.lp).div(Lr));
      rem = rem.sub(pay);
    }
    const pool = (v: Rational) => {
      const o = new Map<string, Rational>();
      for (const c of m.prefs) {
        if (conv.has(c.key) || c.kind === 'p') o.set(c.key, v.mul(c.n));
        else if (c.kind === 'pc') o.set(c.key, Rational.min(v.mul(c.n), (c.cap as Rational).sub(c.lp)));
      }
      for (const l of m.commons) o.set(l.holderKey, v.mul(l.n));
      for (const op of m.options) o.set(op.holderKey, v.gt(op.strike) ? v.sub(op.strike).mul(op.n) : R(0));
      return o;
    };
    const sum = (mm: Map<string, Rational>) => Rational.sum(mm.values());
    const ks = [...m.options.map((o) => o.strike), ...m.prefs.filter((c) => c.kind === 'pc' && !conv.has(c.key)).map((c) => (c.cap as Rational).sub(c.lp).div(c.n))].sort((a, b) => a.cmp(b));
    let v = R(0);
    if (rem.gt(0)) {
      let lo = R(0);
      for (const hi of [...ks, R(10).mul(1_000_000_000)]) {
        if (sum(pool(hi)).ge(rem)) {
          const e0 = sum(pool(lo));
          const e1 = sum(pool(hi));
          v = lo.add(rem.sub(e0).mul(hi.sub(lo)).div(e1.sub(e0)));
          break;
        }
        lo = hi;
      }
    }
    for (const [k, x] of pool(v)) out.set(k, (out.get(k) ?? R(0)).add(x));
    return out;
  }
  function iterative(E: Rational): Map<string, Rational> {
    let conv = new Set<string>();
    const cands = m.prefs.filter((c) => c.kind !== 'p');
    for (let i = 0; i < 4 * cands.length + 4; i++) {
      const b = distributeFixed(E, conv);
      let changed = false;
      for (const c of cands) {
        if (!conv.has(c.key)) continue;
        const without = new Set(conv);
        without.delete(c.key);
        if ((distributeFixed(E, without).get(c.key) ?? R(0)).gt(b.get(c.key) ?? R(0))) {
          conv = without;
          changed = true;
          break;
        }
      }
      if (changed) continue;
      const gains = cands
        .filter((c) => !conv.has(c.key) && (distributeFixed(E, new Set([...conv, c.key])).get(c.key) ?? R(0)).gt(b.get(c.key) ?? R(0)))
        .sort((a, b2) => a.lp.div(a.n).cmp(b2.lp.div(b2.n)));
      const first = gains[0];
      if (!first) return b;
      conv = new Set([...conv, first.key]);
    }
    throw new Error('not converged');
  }
  it('agrees on 300 pseudo-random exit values', () => {
    let seed = 7;
    const rnd = () => {
      seed = (seed * 1103515245 + 12345) % 2147483648;
      return seed;
    };
    const keyMap: Record<string, string> = { A: 'hA', Seed: 'hSeed' };
    let mismatches = 0;
    for (let i = 0; i < 300; i++) {
      const E = R(rnd() % 80_000_000);
      const closed = computeWaterfall(m, E);
      const it = iterative(E);
      for (const [k, x] of it) {
        const hk = keyMap[k] ?? k;
        const c = closed.holders.find((h) => h.key === hk)?.exact ?? R(0);
        if (!c.eq(x)) mismatches++;
      }
    }
    expect(mismatches).toBe(0);
  });
});

describe('allocateCents', () => {
  it('sums exactly and breaks ties by key', () => {
    const out = allocateCents(
      [
        { key: 'b', amount: R(1).div(3) },
        { key: 'a', amount: R(1).div(3) },
        { key: 'c', amount: R(1).div(3) },
      ],
      R(1),
    );
    expect([out.get('a'), out.get('b'), out.get('c')]).toEqual([34n, 33n, 33n]);
  });
});

import { lrPercents, fmtMoney, fmtPrice, fmtPts, parseMoney, parseShares } from '../format';
describe('format', () => {
  it('largest remainder sums to 100.00%', () => {
    const out = lrPercents(['0.3333333333', '0.3333333333', '0.3333333334']);
    expect(out).toEqual(['33.33%', '33.33%', '33.34%']);
  });
  it('money, price, pts', () => {
    expect(fmtMoney('24000000.00')).toBe('$24,000,000');
    expect(fmtMoney('1512.5')).toBe('$1,512.50');
    expect(fmtMoney('-250000')).toBe('−$250,000');
    expect(fmtPrice('1.813283')).toBe('$1.8133');
    expect(fmtPrice('0.000100')).toBe('$0.0001');
    expect(fmtPts('-0.1263')).toBe('−12.63 pts');
    expect(fmtPts('0.0561')).toBe('+5.61 pts');
  });
  it('parses shorthand inputs exactly', () => {
    expect(parseMoney('$24M')).toEqual({ ok: true, value: '24000000' });
    expect(parseMoney('2.4e7')).toEqual({ ok: true, value: '24000000' });
    expect(parseMoney('1.5k')).toEqual({ ok: true, value: '1500' });
    expect(parseShares('1,250.5')).toEqual({ ok: false, reason: 'fraction' });
    expect(parseShares('10k')).toEqual({ ok: true, value: '10000' });
  });
});
