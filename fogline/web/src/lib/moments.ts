import type { S } from './api/client';
import { clock, dur, int, dec1 } from './format';

export type Moment = S['Moment'];
export type Tone = 'warn' | 'bad' | 'info';

export function tone(m: Pick<Moment, 'severity'>): Tone {
  return m.severity;
}

type Ev = Record<string, unknown>;
const num = (ev: Ev, k: string): number | null => (typeof ev[k] === 'number' ? (ev[k] as number) : null);

function measureValue(v: number, unit: string, signedValue = false): string {
  const sign = signedValue && v > 0 ? '+' : signedValue && v < 0 ? '−' : '';
  const a = signedValue ? Math.abs(v) : v;
  if (unit === 's') return sign + dur(a);
  if (unit === 'LH/min') return sign + dec1(a);
  return sign + int(a);
}

/** "18.0 vs 31.0 LH/min": actual vs threshold, the numbers that fired the rule. */
export function numbers(m: Moment): string {
  const signedKinds = m.kind === 'item_timing' || m.kind === 'lh10';
  const a = measureValue(m.actual.value, m.actual.unit, signedKinds);
  const t = measureValue(m.threshold.value, m.threshold.unit);
  const unit = m.actual.unit === 's' ? '' : ` ${m.actual.unit}`;
  if (m.actual.unit === m.threshold.unit) return `${a} vs ${t}${unit}`;
  return `${a} ${m.actual.unit} vs ${t} ${m.threshold.unit}`;
}

/** One-line description composed from kind + actual + threshold + evidence. */
export function detail(m: Moment): string {
  const ev = (m.evidence ?? {}) as Ev;
  switch (m.kind) {
    case 'unspent_gold': {
      const d = num(ev, 'duration_s') ?? m.end_t - m.start_t;
      const peak = num(ev, 'peak_gold') ?? m.actual.value;
      return `Above ${int(m.threshold.value)} for ${dur(d)}, alive. Peak ${int(peak)}`;
    }
    case 'farm_stall': {
      const w = num(ev, 'window_s');
      const pct = num(ev, 'pct');
      const roll = num(ev, 'rolling_lh_per_min');
      const head = `LH/min over ${w !== null ? dur(w) : 'the window'}: ${dec1(m.actual.value)} vs ${dec1(m.threshold.value)}`;
      return pct !== null && roll !== null ? `${head} (${pct}% of your ${dec1(roll)} rolling)` : head;
    }
    case 'death_no_buyback': {
      const reason = ev.reason;
      const gold = num(ev, 'gold') ?? m.actual.value;
      const cost = num(ev, 'buyback_cost') ?? m.threshold.value;
      const cd = num(ev, 'cooldown_s');
      if (reason === 'cooldown') return `Buyback on cooldown${cd !== null ? ` (${dur(cd)} left)` : ''}`;
      if (reason === 'both') return `Buyback on cooldown and ${int(gold)} gold of ${int(cost)} needed`;
      return `${int(gold)} gold, buyback cost ${int(cost)}`;
    }
    case 'no_tp': {
      const d = num(ev, 'duration_s') ?? m.actual.value;
      const maxGold = num(ev, 'max_gold');
      return `No TP scroll for ${dur(d)}${maxGold !== null ? ` with up to ${int(maxGold)} gold` : ''}`;
    }
    case 'death_streak': {
      const span = num(ev, 'span_s') ?? m.end_t - m.start_t;
      const lost = num(ev, 'gold_lost_total');
      return `${int(m.actual.value)} deaths in ${dur(span)}${lost !== null ? `, ${int(lost)} gold lost` : ''}`;
    }
    case 'item_timing': {
      const delta = num(ev, 'delta_s') ?? m.actual.value;
      const median = num(ev, 'median_t');
      const word = delta > 0 ? 'later' : 'earlier';
      return `Bought ${clock(Math.abs(delta))} ${word} than your median${median !== null ? ` (${clock(median)})` : ''}`;
    }
    case 'lh10': {
      const lh = num(ev, 'lh10');
      const median = num(ev, 'median');
      if (lh !== null && median !== null) return `${int(lh)} last hits at 10:00, your median ${int(median)}`;
      return m.rule;
    }
    default:
      return m.rule;
  }
}

export function range(m: Pick<Moment, 'start_t' | 'end_t'>): string {
  return m.start_t === m.end_t ? clock(m.start_t) : `${clock(m.start_t)} to ${clock(m.end_t)}`;
}

export function key(m: Pick<Moment, 'kind' | 'start_t'>): string {
  return `${m.kind}@${m.start_t}`;
}
