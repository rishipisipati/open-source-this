/**
 * Assemble client-engine inputs from data the API already returns (ADR D3 "Client engine inputs"):
 * cap table + share classes + grants + SAFEs (+ a saved scenario for an exit on a round).
 */
import type { Schemas } from './api/client';
import { Rational, ZERO, ONE } from './engine/rational';
import { solveRound, type RoundBase, type RoundParams, type RoundSafe } from './engine/round';
import type { HolderInfo, OptionLine, PrefClass, WaterfallModel } from './engine/waterfall';
import type { EngineOutcome, Group, RoundResult } from './engine/types';

type CapTable = Schemas['CapTable'];
type ShareClass = Schemas['ShareClass'];
type Grant = Schemas['Grant'];
type Safe = Schemas['Safe'];
type Scenario = Schemas['Scenario'];
type RoundInputs = Schemas['RoundInputs'];

export type OptionsTreatment = Schemas['OptionsTreatment'];

/* ------------------------------------------------------------------ round */

export function roundBase(cap: CapTable): RoundBase {
  const pool = cap.pools[0];
  return {
    os: BigInt(cap.totals.outstandingShares),
    options: BigInt(cap.totals.optionsOutstanding),
    pool: BigInt(cap.totals.poolAvailable),
    asOf: cap.asOf,
    holders: cap.stakeholders
      .filter((s) => s.fdShares > 0 || s.safePrincipal !== '0.00')
      .map((s) => ({ key: s.stakeholderId, stakeholderId: s.stakeholderId, label: s.name, group: s.group as Group, fdShares: BigInt(s.fdShares) })),
    poolKey: `pool:${pool?.shareClassId ?? 'pool'}`,
    poolLabel: 'Option pool',
  };
}

export function roundParams(inputs: RoundInputs, safes: Safe[]): RoundParams {
  const included = new Set(inputs.safes.filter((s) => s.include).map((s) => s.safeId));
  const rs: RoundSafe[] = safes
    .filter((s) => s.status === 'outstanding' && included.has(s.id))
    .map((s) => ({
      id: s.id,
      stakeholderId: s.stakeholder.id,
      name: s.stakeholder.name,
      principal: Rational.from(s.principal),
      cap: s.valuationCap ? Rational.from(s.valuationCap) : null,
      discount: s.discount !== null ? Rational.from(s.discount) : null,
    }));
  return {
    preMoney: Rational.from(inputs.preMoney || '0'),
    investors: inputs.investors.map((i) => ({ rowId: i.rowId, stakeholderId: i.stakeholderId ?? null, name: i.name, amount: Rational.from(i.amount || '0') })),
    pool: {
      mode: inputs.pool.mode,
      sizing: inputs.pool.sizing,
      target: inputs.pool.targetAvailable ? Rational.from(inputs.pool.targetAvailable) : ZERO,
      exact: inputs.pool.exactShares !== null && inputs.pool.exactShares !== undefined ? BigInt(inputs.pool.exactShares) : null,
    },
    safes: rs,
  };
}

/** SAFEs as they stood on `asOf`: issued by then and not yet converted on that date. */
export function safesAsOf(safes: Safe[], asOf: string): Safe[] {
  return safes
    .filter((s) => s.issueDate <= asOf && (s.status === 'outstanding' || (s.conversion !== null && s.conversion.date > asOf)))
    .map((s) => (s.status === 'outstanding' ? s : { ...s, status: 'outstanding' as const, conversion: null }));
}

/**
 * Re-run a saved scenario's round from its saved *inputs* against the current ledger projected at
 * the scenario's base date (C-003 #1, matching the server). Saved outputs (`scenario.result`) are
 * never added onto a fresh projection: if the base changed, they no longer describe it.
 * `capAtBase` must be the cap table as of `scenario.baseAsOf`; `safes` should be as of that date too.
 */
export function rerunScenario(scenario: Scenario, capAtBase: CapTable, safes: Safe[]): EngineOutcome<RoundResult> {
  const o = solveRound(roundBase(capAtBase), roundParams(scenario.inputs, safes));
  return o.ok ? { ok: true, value: o.value.result } : o;
}

/* ------------------------------------------------------------------ waterfall */

function prefKind(c: ShareClass): 'np' | 'p' | 'pc' {
  return c.participation === 'full' ? 'p' : c.participation === 'capped' ? 'pc' : 'np';
}

export interface WaterfallInputs {
  cap: CapTable;
  classes: ShareClass[];
  grants: Grant[];
  safes: Safe[];
  options: OptionsTreatment;
  /**
   * Scenario base: `cap` and `safes` must be as of `scenario.baseAsOf`, and `round` is the round
   * re-run from the scenario's inputs on that base (see `rerunScenario`), not the saved result.
   */
  scenario?: { scenario: Scenario; round: RoundResult } | null;
}

export function waterfallModel(inp: WaterfallInputs): WaterfallModel {
  const { cap, classes, grants, options } = inp;
  const byId = new Map(classes.map((c) => [c.id, c]));
  const prefs: PrefClass[] = [];
  const commons: WaterfallModel['commons'] = [];
  const holders = new Map<string, HolderInfo>();
  const addHolder = (key: string, stakeholderId: string | null, name: string, kind: HolderInfo['kind']) => {
    if (!holders.has(key)) holders.set(key, { key, stakeholderId, name, kind, invested: null });
  };

  // Preferred and common holdings
  const prefHolders = new Map<string, { key: string; shares: bigint }[]>();
  for (const s of cap.stakeholders) {
    for (const h of s.holdings) {
      const c = byId.get(h.shareClassId);
      if (!c || h.shares <= 0) continue;
      addHolder(s.stakeholderId, s.stakeholderId, s.name, s.kind);
      if (c.kind === 'preferred') prefHolders.set(c.id, [...(prefHolders.get(c.id) ?? []), { key: s.stakeholderId, shares: BigInt(h.shares) }]);
      else if (c.kind === 'common') commons.push({ holderKey: s.stakeholderId, classKey: c.id, className: c.name, n: BigInt(h.shares) });
    }
  }
  for (const c of classes) {
    if (c.kind !== 'preferred') continue;
    const hs = prefHolders.get(c.id) ?? [];
    const shares = hs.reduce((a, h) => a + h.shares, 0n);
    if (shares === 0n) continue;
    const oip = Rational.from(c.originalIssuePrice ?? '0');
    const mult = Rational.from(c.liquidationMultiple ?? '1');
    const ratio = Rational.from(c.conversionRatio ?? '1');
    const kind = prefKind(c);
    prefs.push({
      key: c.id,
      name: c.name,
      classKind: 'preferred',
      kind,
      shares,
      n: ratio.mul(shares).floor(),
      lp: oip.mul(mult).mul(shares),
      cap: kind === 'pc' && c.participationCapMultiple ? oip.mul(Rational.from(c.participationCapMultiple)).mul(shares) : null,
      rank: c.seniority ?? 1,
      holders: hs,
    });
  }

  // Scenario base (domain-math §5.4)
  const sc = inp.scenario?.scenario ?? null;
  const round = inp.scenario?.round ?? null;
  const convertedSafeIds = new Set<string>();
  if (sc && round) {
    const r = round;
    const nc = sc.inputs.newClass;
    const shs: { key: string; shares: bigint }[] = [];
    for (const inv of r.investors) {
      const key = inv.stakeholderId ?? `new:${inv.rowId}`;
      addHolder(key, inv.stakeholderId ?? null, inv.name, 'investor');
      if (inv.shares > 0) shs.push({ key, shares: BigInt(inv.shares) });
    }
    for (const s of r.safes) {
      convertedSafeIds.add(s.safeId);
      addHolder(s.stakeholderId, s.stakeholderId, s.name, 'investor');
      if (s.shares > 0) shs.push({ key: s.stakeholderId, shares: BigInt(s.shares) });
    }
    const shares = shs.reduce((a, h) => a + h.shares, 0n);
    const oip = Rational.from(r.pricePerShare);
    const kind = nc.participation === 'full' ? 'p' : nc.participation === 'capped' ? 'pc' : 'np';
    const minRank = prefs.length ? Math.min(...prefs.map((p) => p.rank)) : 1;
    if (nc.seniorityMode === 'senior') for (const p of prefs) p.rank += 1;
    if (shares > 0n) {
      prefs.push({
        key: `scenario:${sc.id}:class`,
        name: nc.name,
        classKind: 'preferred',
        kind,
        shares,
        n: Rational.from(nc.conversionRatio).mul(shares).floor(),
        lp: oip.mul(Rational.from(nc.liquidationMultiple)).mul(shares),
        cap: kind === 'pc' && nc.participationCapMultiple ? oip.mul(Rational.from(nc.participationCapMultiple)).mul(shares) : null,
        rank: nc.seniorityMode === 'senior' ? 1 : minRank,
        holders: shs,
      });
    }
  }

  // Options per treatment
  const opts: OptionLine[] = [];
  if (options !== 'exclude') {
    for (const g of grants) {
      const n = options === 'vested_only' ? g.exercisable : g.outstanding;
      if (n <= 0 || g.status === 'expired') continue;
      const name = cap.stakeholders.find((s) => s.stakeholderId === g.stakeholder.id)?.kind ?? 'employee';
      addHolder(g.stakeholder.id, g.stakeholder.id, g.stakeholder.name, name);
      opts.push({ holderKey: g.stakeholder.id, grantKey: g.id, className: g.underlyingClass.name, n: BigInt(n), strike: Rational.from(g.strikePrice) });
    }
  }

  // Unconverted SAFEs (§5.5)
  const outstanding = inp.safes.filter((s) => s.status === 'outstanding' && !convertedSafeIds.has(s.id));
  if (outstanding.length) {
    const G = opts.reduce((a, o) => a + o.n, 0n);
    let OS = BigInt(cap.totals.outstandingShares);
    if (round) OS += BigInt(round.investors.reduce((a, i) => a + i.shares, 0) + round.safes.reduce((a, s) => a + s.shares, 0));
    const fs = outstanding.map((s) => (s.valuationCap ? Rational.from(s.principal).div(s.valuationCap) : null));
    const F = Rational.sum(fs.filter((f): f is Rational => f !== null));
    const Kliq = F.lt(ONE) ? Rational.from(OS + G).div(ONE.sub(F)) : ZERO;
    const rank = prefs.length ? Math.max(...prefs.map((p) => p.rank)) : 1;
    outstanding.forEach((s, i) => {
      const f = fs[i] ?? null;
      const n = f ? f.mul(Kliq).floor() : 0n;
      addHolder(s.stakeholder.id, s.stakeholder.id, s.stakeholder.name, 'investor');
      const h = holders.get(s.stakeholder.id);
      if (h) h.invested = (h.invested ?? ZERO).add(Rational.from(s.principal));
      prefs.push({
        key: `safe:${s.id}`,
        name: `${s.stakeholder.name} SAFE`,
        classKind: 'safe',
        kind: 'np',
        shares: n,
        n,
        lp: Rational.from(s.principal),
        cap: null,
        rank,
        holders: [{ key: s.stakeholder.id, shares: n > 0n ? n : 1n }],
      });
    });
  }
  return { prefs, commons, options: opts, holders: [...holders.values()] };
}

/** Holder-type grouping for the waterfall "Holder type" view. */
export function holderGroupLabel(kind: string): string {
  return kind === 'founder' ? 'Founders' : kind === 'investor' ? 'Investors' : kind === 'entity' ? 'Other' : 'Employees & advisors';
}

/* ------------------------------------------------------------------ palette */

export function paletteIndex(palette: Record<string, number>, key: string): number | null {
  const i = palette[key];
  return i === undefined || i > 7 ? null : i;
}

export const GROUP_LABEL: Record<string, string> = {
  founders: 'Founders',
  employees_advisors: 'Employees & advisors',
  investors: 'Investors',
  other: 'Other',
  pool_available: 'Option pool (available)',
};
export const KIND_LABEL: Record<string, string> = {
  founder: 'Founder',
  employee: 'Employee',
  advisor: 'Advisor',
  investor: 'Investor',
  entity: 'Entity',
};
