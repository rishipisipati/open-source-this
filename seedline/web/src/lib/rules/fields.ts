// Display metadata for rule condition fields: labels, units and input parsing. No rule evaluation here;
// verdicts, matches and replay totals always come from the API.
import type { ConditionField, ConditionOp, Condition, ConditionResult, RuleAction } from '../api/client';
import { bps, count, money } from '../format';

export type Unit = 'count' | 'money' | 'pct' | 'roi' | 'bool';

interface FieldMeta {
  label: string;
  chip: string;
  unit: Unit;
}

export const FIELDS: Record<ConditionField, FieldMeta> = {
  followers: { label: 'Followers', chip: 'followers', unit: 'count' },
  avg_views: { label: 'Avg views', chip: 'avg views', unit: 'count' },
  gmv_30d_cents: { label: 'GMV 30d', chip: 'gmv_30d', unit: 'money' },
  posting_rate_bps: { label: 'Posting rate', chip: 'posting', unit: 'pct' },
  open_samples: { label: 'Open samples', chip: 'open samples', unit: 'count' },
  category_match: { label: 'Category', chip: 'category', unit: 'bool' },
  est_roi_bps: { label: 'Est. ROI', chip: 'ROI', unit: 'roi' },
  product_price_cents: { label: 'Product price', chip: 'product.price', unit: 'money' },
  product_stock: { label: 'Product stock', chip: 'stock', unit: 'count' },
};

export const FIELD_ORDER = Object.keys(FIELDS) as ConditionField[];

export const OP_SYMBOL: Record<ConditionOp, string> = { gte: '≥', lte: '≤', eq: '=' };
const OP_NEGATED: Record<ConditionOp, string> = { gte: '<', lte: '>', eq: '≠' };

export const ACTION_LABEL: Record<RuleAction, string> = {
  auto_approve: 'Auto-approve',
  auto_reject: 'Auto-reject',
  send_to_review: 'Send to review',
};

export function opsFor(field: ConditionField): ConditionOp[] {
  return FIELDS[field].unit === 'bool' ? ['eq'] : ['gte', 'lte', 'eq'];
}

/** Text for a value in the field's unit ("$2,000", "45%", "1.2x", "20,000"). */
export function formatValue(field: ConditionField, v: number | boolean | null | undefined): string {
  if (v === null || v === undefined) return 'no data';
  const unit = FIELDS[field].unit;
  if (unit === 'bool' || typeof v === 'boolean') return v ? "product's" : 'other';
  switch (unit) {
    case 'money':
      return money(v);
    case 'pct':
      return bps(v, 'pct');
    case 'roi':
      return trimRoi(v);
    default:
      return count(v);
  }
}

function trimRoi(v: number): string {
  return `${(v / 10000).toFixed(2).replace(/0$/, '')}x`;
}

/** Value shown inside the editor input (unit suffix is rendered separately). */
export function toInput(field: ConditionField, v: number | boolean): string {
  const unit = FIELDS[field].unit;
  if (typeof v === 'boolean') return v ? 'true' : 'false';
  switch (unit) {
    case 'money':
      return count(Math.round(v / 100));
    case 'pct':
      return String(v / 100);
    case 'roi':
      return String(v / 10000);
    default:
      return count(v);
  }
}

/** Parse the editor input back into the wire unit (integer cents / bps / count). null = invalid. */
export function fromInput(field: ConditionField, text: string): number | null {
  const unit = FIELDS[field].unit;
  const cleaned = text.replace(/[,\s$%x]/gi, '');
  if (cleaned === '' || !/^-?\d*\.?\d+$/.test(cleaned)) return null;
  const n = Number(cleaned);
  if (!Number.isFinite(n) || n < 0) return null;
  switch (unit) {
    case 'money':
      return Math.round(n * 100);
    case 'pct':
      return Math.round(n * 100);
    case 'roi':
      return Math.round(n * 10000);
    default:
      return Number.isInteger(n) ? n : null;
  }
}

export function suffix(field: ConditionField): string {
  switch (FIELDS[field].unit) {
    case 'money':
      return '$';
    case 'pct':
      return '%';
    case 'roi':
      return 'x';
    default:
      return '';
  }
}

export function defaultValue(field: ConditionField): number | boolean {
  switch (FIELDS[field].unit) {
    case 'bool':
      return true;
    case 'money':
      return 100000;
    case 'pct':
      return 4500;
    case 'roi':
      return 12000;
    default:
      return field === 'open_samples' ? 1 : 10000;
  }
}

/** Collapsed-card chip: "gmv_30d ≥ $2,000". */
export function conditionText(c: Condition): string {
  if (c.field === 'category_match') return c.value ? 'category match' : 'category mismatch';
  return `${FIELDS[c.field].chip} ${OP_SYMBOL[c.op]} ${formatValue(c.field, c.value)}`;
}

/** Evidence chip from an API ConditionResult: "followers 22,400 ≥ 20,000" or "open samples 2 > 1". */
export function resultText(r: ConditionResult): string {
  const meta = FIELDS[r.field];
  if (r.field === 'category_match') {
    if (r.actual === null) return 'category no data';
    return r.passed ? 'category match' : 'category mismatch';
  }
  const op = r.passed ? OP_SYMBOL[r.op] : OP_NEGATED[r.op];
  const actual = r.actual === null ? 'no data' : formatValue(r.field, r.actual);
  return `${meta.chip} ${actual} ${r.actual === null ? '·' : op} ${formatValue(r.field, r.expected)}`;
}

export function newRuleId(): string {
  return `r_${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
}
