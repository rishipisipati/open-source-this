// Thin client for POST /api/evaluate plus helpers that pair results with rows.
// The engine does all math; this file only shapes requests and looks results up by id.
import { api, unwrap } from '../api/client';
import type { EvaluateRequest, EvaluateResponse, Expression, ExpressionResult, Viewport } from '../api/types';
import { pad, type Size } from './view';

/** Fraction of the view fetched beyond each edge so short pans reveal geometry at once. */
export const PREFETCH = 0.25;

export function evaluate(req: EvaluateRequest): Promise<EvaluateResponse> {
  return unwrap(api.POST('/api/evaluate', { body: req }));
}

/** Shared view + Embed: same contract, but the server applies the link's assessment profile. */
export function evaluatePublic(slug: string, req: EvaluateRequest): Promise<EvaluateResponse> {
  return unwrap(api.POST('/api/public/graphs/{slug}/evaluate', { params: { path: { slug } }, body: req }));
}

/** Build an evaluate request for the visible view (padded) at the canvas resolution. */
export function evalRequest(
  exprs: Expression[],
  view: Viewport,
  size: Size,
  degrees = false,
  textOverride?: ReadonlyMap<string, string>,
): EvaluateRequest {
  const k = 1 + 2 * PREFETCH;
  const clampPx = (n: number) => Math.max(16, Math.min(4096, Math.round(n)));
  return {
    expressions: exprs.map((e) => {
      const o: Expression = { id: e.id, text: textOverride?.get(e.id) ?? e.text };
      if (e.hidden) o.hidden = true;
      if (e.slider) o.slider = { ...e.slider };
      if (e.table) o.table = { columns: e.table.columns.map((c) => ({ name: c.name, values: [...c.values] })) };
      return o;
    }),
    viewport: pad(view, PREFETCH),
    width_px: clampPx(size.w * k),
    height_px: clampPx(size.h * k),
    degrees,
  };
}

/** Results keyed by row id (the API answers in request order; ids are the primary key). */
export function resultsById(res: EvaluateResponse | null, exprs: Expression[]): Map<string, ExpressionResult> {
  const m = new Map<string, ExpressionResult>();
  if (!res) return m;
  for (const r of res.results) m.set(r.id, r);
  // Fallback by position when ids do not line up (e.g. a stale response for a list that just changed length).
  if (exprs.some((e) => !m.has(e.id)) && res.results.length === exprs.length) {
    exprs.forEach((e, i) => {
      const r = res.results[i];
      if (!m.has(e.id) && r) m.set(e.id, { ...r, id: e.id });
    });
  }
  return m;
}

export interface Layer {
  id: string;
  /** Palette slot 1..8; null = neutral. */
  slot: number | null;
  lineStyle: 'solid' | 'dashed' | 'dotted';
  hidden: boolean;
  text: string;
  /** 1-based row number shown in the gutter. */
  index: number;
  result: ExpressionResult;
}

export function buildLayers(exprs: Expression[], results: Map<string, ExpressionResult>): Layer[] {
  const out: Layer[] = [];
  exprs.forEach((e, i) => {
    const r = results.get(e.id);
    if (!r) return;
    out.push({
      id: e.id,
      slot: e.color ?? ((i % 8) + 1),
      lineStyle: e.line_style ?? 'solid',
      hidden: Boolean(e.hidden),
      text: e.table ? `table ${e.table.columns.map((c) => c.name).join(', ')}` : e.text,
      index: i + 1,
      result: r,
    });
  });
  return out;
}

export const KIND_LABEL: Record<string, string> = {
  root: 'Root',
  extremum_min: 'Minimum',
  extremum_max: 'Maximum',
  y_intercept: 'y-intercept',
  intersection: 'Intersection',
};
