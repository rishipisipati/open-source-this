/**
 * Rich, internally consistent demo data for dev screenshots, typed against the frozen contract.
 * Prism's static examples are abridged (one cap-table row, one class); this fixture replays a
 * 22-row Northwind ledger so every screen has realistic data. Values agree with the contract
 * examples (FD 10,140,625; Maya 4,000,000; Priya 114,375 vested; Bluefin estimate 533,717).
 * Test/dev only — never shipped in the app bundle.
 */
import type { components } from '../../src/lib/api/schema';
import { Rational } from '../../src/lib/engine/rational';
import { vestedAsOf, vestingSchedule, addMonths, parseDate, formatISO } from '../../src/lib/engine/vesting';
import { solveRound } from '../../src/lib/engine/round';
import { roundBase, roundParams, rerunScenario, waterfallModel } from '../../src/lib/model';
import { waterfallResult } from '../../src/lib/engine/toApi';
import { breakpoints } from '../../src/lib/engine/waterfall';

type S = components['schemas'];

export const TODAY = '2026-11-12';
export const CID = '0192f0a1-7c3e-7b42-9d1a-3f6c2e8b5a01';
export const CID2 = '0192f0a1-7c3e-7b42-9d1a-3f6c2e8b5a02';
const sid = (n: number) => `0192f0a2-1111-7a00-8000-0000000000${String(n).padStart(2, '0')}`;
const txid = (n: number) => `0192f0a4-3333-7c00-8000-0000000000${String(n).padStart(2, '0')}`;
export const COMMON = '0192f0a3-2222-7b00-8000-000000000001';
export const SEED = '0192f0a3-2222-7b00-8000-000000000002';
export const POOL = '0192f0a3-2222-7b00-8000-000000000003';
const ADMIN: S['UserRef'] = { id: '0192f0a0-0000-7000-8000-000000000001', displayName: 'Maya Okafor' };

interface P {
  n: number;
  name: string;
  kind: S['StakeholderKind'];
  email?: string;
}
const PEOPLE: P[] = [
  { n: 1, name: 'Maya Okafor', kind: 'founder', email: 'maya@northwind.example' },
  { n: 2, name: 'Daniel Reyes', kind: 'founder', email: 'daniel@northwind.example' },
  { n: 3, name: 'Priya Nair', kind: 'employee', email: 'priya.nair@northwind.example' },
  { n: 4, name: 'Tomás Alvarez', kind: 'employee' },
  { n: 5, name: 'Grace Lin', kind: 'employee' },
  { n: 6, name: 'Elena Petrova', kind: 'employee' },
  { n: 7, name: 'Samir Haddad', kind: 'employee' },
  { n: 8, name: 'Jonah Whitfield', kind: 'employee' },
  { n: 9, name: 'Aiko Tanaka', kind: 'employee' },
  { n: 10, name: 'Ruth Mbeki', kind: 'employee' },
  { n: 11, name: 'Lucas Brandt', kind: 'employee' },
  { n: 12, name: 'Hana Kowalski', kind: 'employee' },
  { n: 13, name: 'Owen Fairley', kind: 'employee' },
  { n: 14, name: 'Iris Calder', kind: 'advisor' },
  { n: 15, name: 'Ben Okoro', kind: 'employee' },
  { n: 20, name: 'Harbor Lane Ventures', kind: 'investor' },
  { n: 21, name: 'Tessellate Angels', kind: 'investor' },
  { n: 22, name: 'Bluefin Capital', kind: 'investor' },
];
const nameOf = (id: string) => PEOPLE.find((p) => sid(p.n) === id)?.name ?? '';

type Input = S['TransactionInput'];
const grant = (who: number, date: string, qty: number, strike: string, months = 48, cliff = 12): Input => ({
  type: 'grant_options',
  effectiveDate: date,
  stakeholderId: sid(who),
  poolClassId: POOL,
  quantity: qty,
  optionType: 'iso',
  strikePrice: strike,
  vestingStartDate: date,
  vestingMonths: months,
  cliffMonths: cliff,
  vestingFrequency: 'monthly',
  expirationDate: formatISO(addMonths(parseDate(date), 120)),
  note: null,
  documentRef: null,
});

const LEDGER: Input[] = [
  { type: 'issue_shares', effectiveDate: '2023-02-01', stakeholderId: sid(1), shareClassId: COMMON, quantity: 4_000_000, pricePerShare: '0.0001', certificateId: 'CS-001', note: 'Founder stock purchase', documentRef: null },
  { type: 'issue_shares', effectiveDate: '2023-02-01', stakeholderId: sid(2), shareClassId: COMMON, quantity: 3_000_000, pricePerShare: '0.0001', certificateId: 'CS-002', note: 'Founder stock purchase', documentRef: null },
  { type: 'authorize_pool', effectiveDate: '2023-03-15', poolClassId: POOL, quantity: 1_500_000, note: '2023 Equity Incentive Plan adopted', documentRef: 'Board consent 2023-03-15' },
  grant(3, '2023-04-03', 150_000, '0.12'),
  grant(4, '2023-05-15', 120_000, '0.12'),
  grant(5, '2023-06-01', 100_000, '0.12'),
  grant(15, '2023-07-01', 40_000, '0.12'),
  { type: 'issue_safe', effectiveDate: '2023-09-20', stakeholderId: sid(21), principal: '500000.00', safeType: 'post_money', valuationCap: '12000000.00', discount: '0.2', note: 'Angel syndicate', documentRef: null },
  grant(7, '2024-01-08', 80_000, '0.42'),
  grant(14, '2024-02-01', 20_000, '0.42', 24, 0),
  { type: 'cancel', effectiveDate: '2024-02-15', target: 'options', grantId: txid(7), quantity: 40_000, returnToPool: true, reason: 'termination', note: 'Left before cliff', documentRef: null },
  grant(6, '2024-03-01', 48_000, '0.42'),
  grant(8, '2024-04-15', 60_000, '0.42'),
  grant(9, '2024-06-03', 50_000, '0.42'),
  { type: 'issue_shares', effectiveDate: '2025-03-14', stakeholderId: sid(20), shareClassId: SEED, quantity: 1_250_000, pricePerShare: '1.60', certificateId: 'PS-001', note: 'Series Seed lead', documentRef: 'SS-CLOSING-2025' },
  { type: 'convert', effectiveDate: '2025-03-14', safeId: txid(8), shareClassId: SEED, roundPricePerShare: '1.60', companyCapitalization: 8_869_565, sharesOverride: null, note: 'Converted at Series Seed closing', documentRef: 'SS-CLOSING-2025' },
  grant(10, '2025-05-12', 45_000, '0.65'),
  grant(11, '2025-08-04', 40_000, '0.65'),
  { type: 'exercise', effectiveDate: '2025-11-03', grantId: txid(4), quantity: 20_000, note: null, documentRef: null },
  grant(12, '2026-01-12', 35_000, '0.65'),
  grant(13, '2026-03-02', 25_000, '0.65'),
  { type: 'issue_safe', effectiveDate: '2026-06-02', stakeholderId: sid(22), principal: '1000000.00', safeType: 'post_money', valuationCap: '20000000.00', discount: null, note: 'Bridge ahead of Series A', documentRef: null },
];

/* ------------------------------------------------------------------ transactions */

function derivedFor(i: Input, seq: number): S['Transaction']['derived'] {
  switch (i.type) {
    case 'issue_shares':
      return { quantityDelta: i.quantity, amount: Rational.from(i.pricePerShare ?? '0').mul(i.quantity).toFixed(2) };
    case 'grant_options':
      return { quantityDelta: i.quantity, amount: null };
    case 'exercise':
      return { quantityDelta: i.quantity, amount: '2400.00' };
    case 'cancel':
      return { quantityDelta: -i.quantity, amount: null };
    case 'issue_safe':
      return { quantityDelta: 0, amount: i.principal };
    case 'convert':
      return { quantityDelta: 390_625, amount: '500000.00', conversionPrice: '1.280000', conversionTerm: 'discount', computedShares: 390_625, sharesIssued: 390_625 };
    case 'authorize_pool':
      return { quantityDelta: i.quantity, amount: null };
    default:
      void seq;
      return { quantityDelta: 0, amount: null };
  }
}

export const transactions: S['Transaction'][] = LEDGER.map((input, k) => ({
  id: txid(k + 1),
  seq: k + 1,
  type: input.type,
  effectiveDate: input.effectiveDate,
  status: 'active',
  input,
  derived: derivedFor(input, k + 1),
  createdAt: `${input.effectiveDate}T15:0${k % 10}:00Z`,
  createdBy: ADMIN,
  replacesTransactionId: null,
  replacedByTransactionId: null,
  voidedAt: null,
  voidedBy: null,
  voidReason: null,
  importId: null,
}));
// One voided row so the ledger shows the struck-through state.
transactions.push({
  ...(transactions[12] as S['Transaction']),
  id: txid(23),
  seq: 23,
  status: 'voided',
  voidedAt: '2024-04-16T09:12:00Z',
  voidedBy: ADMIN,
  voidReason: 'Entered twice; duplicate of #13',
  createdAt: '2024-04-16T09:10:00Z',
});

/* ------------------------------------------------------------------ projection */

const STRIKES: Record<string, string> = {};
for (const t of transactions) if (t.input.type === 'grant_options') STRIKES[t.id] = t.input.strikePrice;

export function project(asOf: string): S['CapTable'] {
  const holdings = new Map<string, Map<string, number>>();
  const add = (s: string, c: string, q: number) => {
    const m = holdings.get(s) ?? new Map<string, number>();
    m.set(c, (m.get(c) ?? 0) + q);
    holdings.set(s, m);
  };
  let reserved = 0;
  let granted = 0;
  let exercised = 0;
  let cancelled = 0;
  const grants = new Map<string, { sid: string; qty: number; ex: number; cx: number; input: Extract<Input, { type: 'grant_options' }> }>();
  const safes = new Map<string, { sid: string; principal: string; cap: string | null; converted: boolean }>();
  for (const t of transactions) {
    if (t.status !== 'active' || t.effectiveDate > asOf) continue;
    const i = t.input;
    if (i.type === 'issue_shares') add(i.stakeholderId, i.shareClassId, i.quantity);
    else if (i.type === 'authorize_pool') reserved += i.quantity;
    else if (i.type === 'grant_options') {
      granted += i.quantity;
      grants.set(t.id, { sid: i.stakeholderId, qty: i.quantity, ex: 0, cx: 0, input: i });
    } else if (i.type === 'exercise') {
      exercised += i.quantity;
      const g = grants.get(i.grantId);
      if (g) {
        g.ex += i.quantity;
        add(g.sid, COMMON, i.quantity);
      }
    } else if (i.type === 'cancel' && i.grantId) {
      cancelled += i.quantity;
      const g = grants.get(i.grantId);
      if (g) g.cx += i.quantity;
    } else if (i.type === 'issue_safe') safes.set(t.id, { sid: i.stakeholderId, principal: i.principal, cap: i.valuationCap ?? null, converted: false });
    else if (i.type === 'convert') {
      const s = safes.get(i.safeId);
      if (s) {
        s.converted = true;
        add(s.sid, i.shareClassId, 390_625);
      }
    }
  }
  const optionsOut = granted - exercised - cancelled;
  const poolAvail = reserved - granted + cancelled;
  const os = [...holdings.values()].reduce((a, m) => a + [...m.values()].reduce((x, y) => x + y, 0), 0);
  const fd = os + optionsOut + poolAvail;
  const pct = (n: number, d: number) => (d ? Rational.of(BigInt(n), BigInt(d)).toFixed(10) : '0.0000000000');
  const outSafes = [...safes.entries()].filter(([, s]) => !s.converted);
  const F = Rational.sum(outSafes.filter(([, s]) => s.cap).map(([, s]) => Rational.from(s.principal).div(s.cap as string)));
  const K = F.lt(1) && fd > 0 ? Rational.from(fd).div(Rational.ONE.sub(F)) : Rational.ZERO;
  const group = (k: S['StakeholderKind']): S['HolderGroup'] => (k === 'founder' ? 'founders' : k === 'investor' ? 'investors' : k === 'entity' ? 'other' : 'employees_advisors');

  const rows: S['CapTableHolderRow'][] = [];
  for (const p of PEOPLE) {
    const id = sid(p.n);
    const h = holdings.get(id);
    const gs = [...grants.values()].filter((g) => g.sid === id);
    const out = gs.reduce((a, g) => a + g.qty - g.ex - g.cx, 0);
    const vested = gs.reduce((a, g) => a + Math.max(0, Number(vestedAsOf({ quantity: g.qty, startDate: g.input.vestingStartDate, months: g.input.vestingMonths, cliffMonths: g.input.cliffMonths }, asOf)) - g.ex), 0);
    const vestedOut = Math.min(out, vested);
    const osShares = h ? [...h.values()].reduce((a, b) => a + b, 0) : 0;
    const ps = outSafes.filter(([, s]) => s.sid === id);
    const safeP = Rational.sum(ps.map(([, s]) => s.principal));
    const est = ps.reduce((a, [, s]) => a + (s.cap ? Number(Rational.from(s.principal).div(s.cap).mul(K).floor()) : 0), 0);
    if (osShares + out === 0 && safeP.isZero()) continue;
    rows.push({
      stakeholderId: id,
      name: p.name,
      kind: p.kind,
      group: group(p.kind),
      holdings: h ? [...h.entries()].map(([c, q]) => ({ shareClassId: c, shares: q, asConvertedShares: q })) : [],
      options: { outstanding: out, vested: vestedOut, unvested: out - vestedOut },
      osShares,
      fdShares: osShares + out,
      osPct: pct(osShares, os),
      fdPct: pct(osShares + out, fd),
      safePrincipal: safeP.toFixed(2),
      safeEstimateShares: est,
    });
  }
  rows.sort((a, b) => b.fdShares - a.fdShares || a.name.localeCompare(b.name));
  const groups: S['CapTableGroupRow'][] = (['founders', 'investors', 'employees_advisors'] as const)
    .map((g) => {
      const rs = rows.filter((r) => r.group === g);
      const o = rs.reduce((a, r) => a + r.osShares, 0);
      const f = rs.reduce((a, r) => a + r.fdShares, 0);
      return { group: g, osShares: o, fdShares: f, osPct: pct(o, os), fdPct: pct(f, fd) };
    })
    .filter((g) => g.fdShares > 0);
  if (poolAvail > 0) groups.push({ group: 'pool_available', osShares: 0, fdShares: poolAvail, osPct: '0.0000000000', fdPct: pct(poolAvail, fd) });
  const issued = (c: string) => [...holdings.values()].reduce((a, m) => a + (m.get(c) ?? 0), 0);
  const seedIssued = issued(SEED);
  const classes: S['CapTableClassRow'][] = [];
  if (seedIssued > 0)
    classes.push({ shareClassId: SEED, name: 'Series Seed Preferred', kind: 'preferred', seniority: 1, authorized: 2_000_000, issued: seedIssued, asConvertedShares: seedIssued, optionsOutstanding: 0, poolAvailable: 0, fdShares: seedIssued, fdPct: pct(seedIssued, fd), osPct: pct(seedIssued, os), liquidationPreference: Rational.from('1.6').mul(seedIssued).toFixed(2) });
  const ci = issued(COMMON);
  if (ci > 0) classes.push({ shareClassId: COMMON, name: 'Common', kind: 'common', seniority: null, authorized: 15_000_000, issued: ci, asConvertedShares: ci, optionsOutstanding: 0, poolAvailable: 0, fdShares: ci, fdPct: pct(ci, fd), osPct: pct(ci, os), liquidationPreference: '0.00' });
  if (reserved > 0) classes.push({ shareClassId: POOL, name: '2023 Equity Incentive Plan', kind: 'option_pool', seniority: null, authorized: reserved, issued: 0, asConvertedShares: 0, optionsOutstanding: optionsOut, poolAvailable: poolAvail, fdShares: optionsOut + poolAvail, fdPct: pct(optionsOut + poolAvail, fd), osPct: '0.0000000000', liquidationPreference: '0.00' });

  const dates = [...new Set(transactions.filter((t) => t.status === 'active').map((t) => t.effectiveDate))].sort();
  let cum = 0;
  const events = dates.map((d) => {
    const ts = transactions.filter((t) => t.status === 'active' && t.effectiveDate === d);
    cum += ts.length;
    const major = ts
      .filter((t) => t.type === 'convert' || t.type === 'issue_safe' || (t.input.type === 'issue_shares' && t.input.shareClassId === SEED))
      .map((t) => (t.type === 'convert' ? 'SAFE converted' : t.type === 'issue_safe' ? `${nameOf((t.input as { stakeholderId: string }).stakeholderId)} SAFE` : 'Series Seed Preferred issued'));
    return { date: d, count: ts.length, cumulativeCount: cum, majorLabels: [...new Set(major)] };
  });
  return {
    companyId: CID,
    asOf,
    ledgerVersion: 31,
    dataVersion: 47,
    computedAt: `${TODAY}T15:04:31Z`,
    engineVersion: '1.0.0',
    totals: {
      outstandingShares: os,
      optionsOutstanding: optionsOut,
      poolAvailable: poolAvail,
      fullyDilutedShares: fd,
      safeEstimateShares: rows.reduce((a, r) => a + r.safeEstimateShares, 0),
      safePrincipal: Rational.sum(outSafes.map(([, s]) => s.principal)).toFixed(2),
      liquidationPreference: Rational.from('1.6').mul(seedIssued).toFixed(2),
    },
    lastPricedRound: seedIssued > 0 ? { pricePerShare: '1.600000', shareClassId: SEED, className: 'Series Seed Preferred', effectiveDate: '2025-03-14', transactionId: txid(15) } : null,
    stakeholders: rows,
    groups,
    classes,
    pools: reserved
      ? [{ shareClassId: POOL, name: '2023 Equity Incentive Plan', reserved, granted, exercised, cancelledReturned: cancelled, outstanding: optionsOut, available: poolAvail, fdPct: pct(poolAvail, fd) }]
      : [],
    timeline: { firstTxDate: dates[0] ?? null, events },
  };
}

export const capTable = project(TODAY);

/* ------------------------------------------------------------------ entities */

export const company: S['Company'] = {
  id: CID,
  name: 'Northwind Robotics',
  slug: 'northwind-robotics',
  currency: 'USD',
  incorporationDate: '2023-01-17',
  ledgerVersion: 31,
  dataVersion: 47,
  currencyLocked: true,
  stakeholderCount: 18,
  lastTxDate: '2026-06-02',
  fdShares: capTable.totals.fullyDilutedShares,
  createdAt: '2026-11-01T09:12:40Z',
  updatedAt: '2026-11-10T17:03:22Z',
};
export const company2: S['Company'] = {
  ...company,
  id: CID2,
  name: 'Larkspur Bio',
  slug: 'larkspur-bio',
  incorporationDate: '2026-02-03',
  ledgerVersion: 6,
  dataVersion: 9,
  currencyLocked: false,
  stakeholderCount: 4,
  lastTxDate: '2026-04-20',
  fdShares: 9_000_000,
};

export const stakeholders: S['Stakeholder'][] = PEOPLE.map((p) => ({
  id: sid(p.n),
  name: p.name,
  kind: p.kind,
  email: p.email ?? `${p.name.split(' ')[0]?.toLowerCase()}@northwind.example`,
  externalId: p.kind === 'employee' ? `EMP-${String(p.n).padStart(4, '0')}` : null,
  hasTransactions: true,
  lastActivityDate: transactions.filter((t) => JSON.stringify(t.input).includes(sid(p.n))).map((t) => t.effectiveDate).sort().pop() ?? null,
  createdAt: '2026-11-01T09:12:40Z',
  updatedAt: '2026-11-01T09:12:40Z',
})).sort((a, b) => a.name.localeCompare(b.name));

export const shareClasses: S['ShareClass'][] = [
  { id: SEED, name: 'Series Seed Preferred', kind: 'preferred', underlyingClassId: null, authorized: 2_000_000, originalIssuePrice: '1.600000', seniority: 1, liquidationMultiple: '1', participation: 'none', participationCapMultiple: null, conversionRatio: '1', stats: { issued: 1_640_625, liquidationPreference: '2625000.00', usedByTransactionCount: 2, reserved: null }, createdAt: '2026-11-01T09:12:40Z', updatedAt: '2026-11-01T09:12:40Z' },
  { id: COMMON, name: 'Common', kind: 'common', underlyingClassId: null, authorized: 15_000_000, originalIssuePrice: null, seniority: null, liquidationMultiple: null, participation: null, participationCapMultiple: null, conversionRatio: null, stats: { issued: 7_020_000, liquidationPreference: '0.00', usedByTransactionCount: 3, reserved: null }, createdAt: '2026-11-01T09:12:40Z', updatedAt: '2026-11-01T09:12:40Z' },
  { id: POOL, name: '2023 Equity Incentive Plan', kind: 'option_pool', underlyingClassId: COMMON, authorized: null, originalIssuePrice: null, seniority: null, liquidationMultiple: null, participation: null, participationCapMultiple: null, conversionRatio: null, stats: { issued: 0, liquidationPreference: '0.00', usedByTransactionCount: 16, reserved: 1_500_000 }, createdAt: '2026-11-01T09:12:40Z', updatedAt: '2026-11-01T09:12:40Z' },
];

export function grantsAsOf(asOf: string, opts: { stakeholderId?: string | null; status?: string | null; schedule?: boolean } = {}): S['Grant'][] {
  const out: S['Grant'][] = [];
  for (const t of transactions) {
    if (t.status !== 'active' || t.input.type !== 'grant_options') continue;
    const i = t.input;
    if (opts.stakeholderId && i.stakeholderId !== opts.stakeholderId) continue;
    const ex = transactions.filter((x) => x.status === 'active' && x.input.type === 'exercise' && x.input.grantId === t.id && x.effectiveDate <= asOf);
    const cx = transactions.filter((x) => x.status === 'active' && x.input.type === 'cancel' && x.input.grantId === t.id && x.effectiveDate <= asOf);
    const exercised = ex.reduce((a, x) => a + (x.input as { quantity: number }).quantity, 0);
    const cancelled = cx.reduce((a, x) => a + (x.input as { quantity: number }).quantity, 0);
    const terms = { quantity: i.quantity, startDate: i.vestingStartDate, months: i.vestingMonths, cliffMonths: i.cliffMonths, frequency: i.vestingFrequency, terminationDate: cx[0]?.effectiveDate ?? null };
    const vested = Number(vestedAsOf(terms, asOf));
    const outstanding = i.quantity - exercised - cancelled;
    if (opts.status === 'outstanding' && outstanding <= 0) continue;
    out.push({
      id: t.id,
      seq: t.seq,
      stakeholder: { id: i.stakeholderId, name: nameOf(i.stakeholderId) },
      poolClass: { id: POOL, name: '2023 Equity Incentive Plan' },
      underlyingClass: { id: COMMON, name: 'Common' },
      grantDate: i.effectiveDate,
      quantity: i.quantity,
      strikePrice: Rational.from(i.strikePrice).toFixed(6),
      optionType: i.optionType ?? 'iso',
      vesting: { startDate: i.vestingStartDate, months: i.vestingMonths, cliffMonths: i.cliffMonths, frequency: i.vestingFrequency },
      expirationDate: i.expirationDate ?? '',
      vested: Math.min(vested, i.quantity - cancelled),
      exercised,
      cancelled,
      outstanding,
      exercisable: Math.max(0, Math.min(vested, i.quantity - cancelled) - exercised),
      unvested: Math.max(0, outstanding - Math.max(0, Math.min(vested, i.quantity - cancelled) - exercised)),
      status: outstanding <= 0 ? (cancelled > 0 ? 'cancelled' : 'fully_exercised') : 'outstanding',
      exercises: ex.map((x) => ({ transactionId: x.id, seq: x.seq, date: x.effectiveDate, quantity: (x.input as { quantity: number }).quantity })),
      ...(opts.schedule ? { schedule: vestingSchedule(terms).map((p) => ({ date: p.date, vested: Number(p.vested) })) } : {}),
    });
  }
  return out;
}

export function safesAsOf(asOf: string, status: string | null, stakeholderId?: string | null): S['Safe'][] {
  const cap = project(asOf);
  return transactions
    .filter((t) => t.status === 'active' && t.input.type === 'issue_safe' && t.effectiveDate <= asOf)
    .map((t): S['Safe'] => {
      const i = t.input as Extract<Input, { type: 'issue_safe' }>;
      const conv = transactions.find((x) => x.input.type === 'convert' && x.input.safeId === t.id && x.effectiveDate <= asOf);
      const row = cap.stakeholders.find((r) => r.stakeholderId === i.stakeholderId);
      return {
        id: t.id,
        seq: t.seq,
        stakeholder: { id: i.stakeholderId, name: nameOf(i.stakeholderId) },
        issueDate: t.effectiveDate,
        principal: i.principal,
        safeType: 'post_money',
        valuationCap: i.valuationCap ?? null,
        discount: i.discount ?? null,
        status: conv ? 'converted' : 'outstanding',
        conversion: conv ? { transactionId: conv.id, seq: conv.seq, date: conv.effectiveDate, shareClass: { id: SEED, name: 'Series Seed Preferred' }, conversionPrice: '1.280000', shares: 390_625 } : null,
        estimate: !conv && i.valuationCap ? { asOf, shares: row?.safeEstimateShares ?? 0, ownership: Rational.from(i.principal).div(i.valuationCap).toFixed(10) } : null,
      };
    })
    .filter((s) => !status || status === 'all' || s.status === status)
    .filter((s) => !stakeholderId || s.stakeholder.id === stakeholderId);
}

export function stakeholderDetail(id: string): S['StakeholderDetail'] | null {
  const s = stakeholders.find((x) => x.id === id);
  if (!s) return null;
  const row = capTable.stakeholders.find((r) => r.stakeholderId === id);
  const lots = transactions.filter((t) => t.status === 'active' && ((t.input.type === 'issue_shares' && t.input.stakeholderId === id) || (t.input.type === 'exercise' && grantsAsOf(TODAY, { stakeholderId: id }).some((g) => g.id === (t.input as { grantId: string }).grantId)) || (t.input.type === 'convert' && safesAsOf(TODAY, null, id).length > 0)));
  const holdings = (row?.holdings ?? []).map((h) => ({
    shareClass: { id: h.shareClassId, name: shareClasses.find((c) => c.id === h.shareClassId)?.name ?? '' },
    shares: h.shares,
    costBasis: h.shareClassId === SEED ? (id === sid(21) ? '500000.00' : Rational.from('1.6').mul(h.shares).toFixed(2)) : id === sid(3) ? '2400.00' : Rational.from('0.0001').mul(h.shares).toFixed(2),
    lots: lots
      .filter((t) => (t.input.type === 'issue_shares' ? t.input.shareClassId === h.shareClassId : t.input.type === 'convert' ? h.shareClassId === SEED : h.shareClassId === COMMON))
      .map((t) => ({ transactionId: t.id, seq: t.seq, date: t.effectiveDate, type: t.type, quantity: t.derived.quantityDelta, pricePerShare: t.input.type === 'issue_shares' ? Rational.from(t.input.pricePerShare ?? '0').toFixed(6) : t.input.type === 'exercise' ? '0.120000' : '1.280000' })),
  }));
  return {
    ...s,
    illustrativeValue: row ? { amount: Rational.from('1.6').mul(row.fdShares).toFixed(2), pricePerShare: '1.600000', source: 'Series Seed Preferred, 14 Mar 2025' } : null,
    holdings,
  };
}

/* ------------------------------------------------------------------ scenarios (computed by the engine) */

const bluefin = txid(22);
function scenario(id: string, name: string, preMoney: string, investors: { rowId: string; name: string; amount: string }[], pool: { mode: 'pre' | 'post'; target: string }, rev: number, updatedAt: string): S['Scenario'] {
  const inputs: S['RoundInputs'] = {
    preMoney,
    investors: investors.map((i) => ({ ...i, stakeholderId: null })),
    newClass: { name: 'Series A Preferred', seniorityMode: 'senior', liquidationMultiple: '1', participation: 'none', participationCapMultiple: null, conversionRatio: '1' },
    pool: { mode: pool.mode, sizing: 'target', targetAvailable: pool.target, exactShares: null, poolClassId: POOL },
    safes: [{ safeId: bluefin, include: true }],
  };
  const r = solveRound(roundBase(capTable), roundParams(inputs, safesAsOf(TODAY, 'outstanding')));
  if (!r.ok) throw new Error(r.error.message);
  const result = r.value.result;
  return {
    id,
    name,
    revision: rev,
    baseAsOf: TODAY,
    stale: false,
    preMoney: result.preMoney,
    raise: result.totalRaise,
    postMoney: result.postMoney,
    pricePerShare: result.pricePerShare,
    poolMode: pool.mode,
    updatedAt,
    updatedBy: ADMIN,
    baseLedgerVersion: 31,
    inputs,
    result,
    engineVersion: '1.0.0',
    createdAt: '2026-11-10T14:20:02Z',
  };
}
export const scenarios: S['Scenario'][] = [
  scenario('0192f0a5-4444-7d00-8000-000000000001', 'Series A — base case', '24000000.00', [{ rowId: 'lead', name: 'Granite Peak Partners', amount: '6000000.00' }, { rowId: 'follow', name: 'Larkspur Ventures', amount: '2000000.00' }], { mode: 'pre', target: '0.10' }, 7, '2026-11-12T14:58:31Z'),
  scenario('0192f0a5-4444-7d00-8000-000000000002', 'Series A — larger pool', '24000000.00', [{ rowId: 'lead', name: 'Granite Peak Partners', amount: '6000000.00' }, { rowId: 'follow', name: 'Larkspur Ventures', amount: '2000000.00' }], { mode: 'pre', target: '0.15' }, 3, '2026-11-11T10:02:00Z'),
  scenario('0192f0a5-4444-7d00-8000-000000000003', 'Series A — $20M pre', '20000000.00', [{ rowId: 'lead', name: 'Granite Peak Partners', amount: '6000000.00' }], { mode: 'post', target: '0.10' }, 2, '2026-11-09T16:40:00Z'),
];
export const scenarioPage = (): S['ScenarioPage'] => ({
  items: scenarios.map(({ inputs: _i, result: _r, baseLedgerVersion: _b, engineVersion: _e, createdAt: _c, ...summary }) => summary),
  nextCursor: null,
  total: scenarios.length,
});

/* ------------------------------------------------------------------ waterfall */

export function waterfall(exitValue: string, expenses: string, options: S['OptionsTreatment'], scenarioId: string | null): S['Waterfall'] {
  const sc = scenarioId ? (scenarios.find((s) => s.id === scenarioId) ?? null) : null;
  // Like the server (C-003 #1): the scenario's round is re-run from its inputs on the ledger as of its base date.
  const base = sc ? project(sc.baseAsOf) : capTable;
  const baseSafes = safesAsOf(sc ? sc.baseAsOf : TODAY, 'outstanding');
  const rerun = sc ? rerunScenario(sc, base, baseSafes) : null;
  if (rerun && !rerun.ok) throw new Error(rerun.error.message);
  const m = waterfallModel({ cap: base, classes: shareClasses, grants: grantsAsOf(TODAY, { status: 'outstanding' }), safes: baseSafes, options, scenario: sc && rerun?.ok ? { scenario: sc, round: rerun.value } : null });
  for (const h of m.holders) {
    if (h.stakeholderId === sid(20)) h.invested = Rational.from('2000000');
    if (h.stakeholderId === sid(21)) h.invested = Rational.from('500000');
  }
  return waterfallResult(m, Rational.from(exitValue), Rational.from(expenses || '0'), {
    basis: sc ? { kind: 'scenario', asOf: TODAY, ledgerVersion: 31, scenarioId: sc.id, scenarioName: sc.name } : { kind: 'captable', asOf: TODAY, ledgerVersion: 31 },
    options,
    notes: ['Unconverted SAFEs are modeled as non-participating at 1x with as-converted shares on the liquidity capitalization.'],
  }, breakpoints(m));
}

export const explainMaya: S['ExplainTrace'] = {
  explainId: `captable:${TODAY}:holder:${sid(1)}:fdPct`,
  title: 'Fully diluted ownership — Maya Okafor',
  context: 'As of 12 Nov 2026 · Fully diluted',
  result: { value: '0.3944530046', unit: 'ratio' },
  formula: 'FD % = (holder shares + holder options outstanding) ÷ FD shares',
  steps: [
    { id: 'fd_total', label: 'Fully diluted shares', formula: 'OS + options outstanding + pool available', substituted: '8,660,625 + 753,000 + 727,000 = 10,140,625', inputs: [], value: '10140625', unit: 'shares' },
    { id: 'holder_fd', label: 'Maya Okafor FD shares', formula: 'shares + options outstanding', substituted: '4,000,000 + 0 = 4,000,000', inputs: [{ name: '#1 Issue shares', value: '4000000', source: { kind: 'transaction', id: txid(1), seq: 1, label: '#1 Issue shares · 2023-02-01' } }], value: '4000000', unit: 'shares' },
    { id: 'holder_fd_pct', label: 'Maya Okafor’s share of FD', formula: 'holder FD shares ÷ FD shares', substituted: '4,000,000 ÷ 10,140,625 = 0.3944530046', inputs: [{ name: 'FD shares', value: '10140625', stepRef: 'fd_total' }], value: '0.3944530046', unit: 'ratio' },
  ],
  inputs: [],
  conventions: ['Ratios are exact fractions rounded half-up to 10 decimal places.', 'Fully diluted excludes unconverted SAFEs (shown separately as an estimate).'],
  sources: [{ kind: 'captable', label: 'Cap table as of 2026-11-12 (ledger v31)' }],
  stale: false,
};

export const fixtureIds = { sid, txid };
