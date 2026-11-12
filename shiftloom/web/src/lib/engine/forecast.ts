import { SLOT, type DemandEvent, type Role } from './types';

export interface SlotForecast {
  mean: number;
  lo: number;
  hi: number;
  base: number; // before events / manual adjustments
  eventLabel?: string;
}

/**
 * Exponentially weighted forecast per weekday and slot.
 * history[w][d][s] with w = 0 the most recent week.
 */
export function forecastWeek(
  history: number[][][],
  open: number,
  events: DemandEvent[],
  adjust: number[],
  decay = 0.72
): SlotForecast[][] {
  const weeks = history.length;
  // Trend: last 4 weeks vs the 4 before, applied once, clamped to ±15%.
  const total = (ws: number[][][]) => ws.flat(2).reduce((a, b) => a + b, 0);
  const recent = total(history.slice(0, 4));
  const prior = total(history.slice(4, 8)) || recent;
  const trend = Math.min(1.15, Math.max(0.85, 1 + (recent / prior - 1) / 4));

  const out: SlotForecast[][] = [];
  for (let d = 0; d < 7; d++) {
    const row: SlotForecast[] = [];
    const slots = history[0][d].length;
    for (let s = 0; s < slots; s++) {
      let wsum = 0;
      let mean = 0;
      for (let w = 0; w < weeks; w++) {
        const wt = decay ** w;
        wsum += wt;
        mean += wt * history[w][d][s];
      }
      mean /= wsum;
      let v = 0;
      for (let w = 0; w < weeks; w++) v += decay ** w * (history[w][d][s] - mean) ** 2;
      const sd = Math.sqrt(v / wsum);

      const base = mean * trend;
      const t = open + s * SLOT;
      let lift = 1 + (adjust[d] ?? 0) / 100;
      let eventLabel: string | undefined;
      for (const e of events) {
        if (e.day === d && t >= e.start && t < e.end) {
          lift *= 1 + e.liftPct / 100;
          eventLabel = e.label;
        }
      }
      const m = base * lift;
      row.push({ mean: m, lo: Math.max(0, m - 1.28 * sd * lift), hi: m + 1.28 * sd * lift, base, eventLabel });
    }
    out.push(row);
  }
  return out;
}

/** Staff needed per role per slot: required[d][roleIndex][slot]. */
export function requiredStaff(fc: SlotForecast[][], roles: Role[]): number[][][] {
  return fc.map((day) =>
    roles.map((role) =>
      day.map((f) => (role.perSlot > 0 ? Math.max(role.min, Math.ceil(f.mean / role.perSlot)) : role.min))
    )
  );
}
