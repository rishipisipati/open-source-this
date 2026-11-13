/** Render client-engine waterfall results in the API's `Waterfall` shape, so the UI has one path. */
import type { Schemas } from '../api/client';
import { Rational } from './rational';
import { breakpoints, computeWaterfall, type BreakpointPoint, type WaterfallModel } from './waterfall';
import { ENGINE_VERSION } from './types';

type Waterfall = Schemas['Waterfall'];

export interface WaterfallMeta {
  basis: Waterfall['basis'];
  options: Schemas['OptionsTreatment'];
  notes?: string[];
}

export function waterfallResult(m: WaterfallModel, exitValue: Rational, expenses: Rational, meta: WaterfallMeta, bps?: BreakpointPoint[]): Waterfall {
  const E = exitValue.sub(expenses);
  const w = computeWaterfall(m, E.lt(0) ? Rational.ZERO : E);
  const bp = bps ?? breakpoints(m);
  const money = (r: Rational) => r.toFixed(2);
  const cents = (c: bigint) => Rational.of(c, 100n).toFixed(2);
  return {
    basis: meta.basis,
    exitValue: money(exitValue),
    expenses: money(expenses),
    netProceeds: money(E),
    optionsTreatment: meta.options,
    commonValuePerShare: w.v.toFixed(6),
    totalPreference: money(w.L),
    holders: w.holders
      .filter((h) => h.lines.length > 0)
      .map((h) => {
        const total = Rational.of(h.cents, 100n);
        const pref = h.preference.roundHalfUp(2);
        const prefC = Rational.min(pref, total);
        return {
          key: h.key,
          stakeholderId: h.info.stakeholderId,
          name: h.info.name,
          kind: h.info.kind,
          asConvertedShares: Number(h.asConvertedShares),
          preference: money(prefC),
          participation: money(total.sub(prefC)),
          total: cents(h.cents),
          pctOfProceeds: E.gt(0) ? total.div(E).toFixed(10) : '0.0000000000',
          perShare: h.asConvertedShares > 0n ? total.div(h.asConvertedShares).toFixed(6) : null,
          invested: h.info.invested ? money(h.info.invested) : null,
          multiple: h.info.invested && h.info.invested.gt(0) ? total.div(h.info.invested).toFixed(10) : null,
          lines: h.lines.map((l) => ({
            classKey: l.classKey,
            className: l.className,
            asConvertedShares: Number(l.asConvertedShares),
            takes: l.takes,
            total: cents(l.cents),
          })),
        };
      }),
    classes: w.classes.map((c) => ({
      key: c.key,
      name: c.name,
      kind: c.kind,
      seniority: c.seniority,
      asConvertedShares: Number(c.asConvertedShares),
      liquidationPreference: money(c.liquidationPreference),
      takes: c.takes,
      payout: c.payout.toFixed(2),
      conversionThreshold: c.conversionThreshold ? c.conversionThreshold.toFixed(6) : null,
    })),
    breakpoints: bp.map((b) => ({
      index: b.index,
      exitValue: money(b.E.add(expenses)),
      netProceeds: money(b.E),
      labels: b.labels,
      classKeys: b.classKeys,
      commonValuePerShare: b.v.toFixed(6),
      payouts: Object.fromEntries([...b.payouts].map(([k, v]) => [k, v.toFixed(2)])),
      perClass: {},
    })),
    notes: meta.notes ?? [],
    computedAt: new Date().toISOString(),
    engineVersion: ENGINE_VERSION,
  };
}
