import type { Page } from '@playwright/test';
// v2 response bodies for page.route() fulfilment (shapes from handoff/arch/openapi.yaml).
export const json = (body: unknown, status = 200) => ({ status, contentType: 'application/json', body: JSON.stringify(body) });

export function ride(over: Record<string, unknown> = {}) {
  return {
    id: 43, bank_id: 1, bank_name: 'Web & Systems Engineering', status: 'active', end_reason: null, pips: 5, health: 5,
    score: 0, streak: 0, best_streak: 0, gates: 0, correct_count: 0, accuracy: null, theta: 0, se: 1, rating: 1000, rating_pm: 200,
    started_at: '2026-11-29T09:40:00Z', ended_at: null, mode: 'classic', course: null, target_count: 40, cleared_count: 0,
    cleared_at: null, official_ms: 0, penalty_ms: 0, split_ms: [], titles: [],
    ...over,
  };
}
export function speedRide(over: Record<string, unknown> = {}) {
  return ride({ mode: 'speedrun', pips: null, health: null, course: { seed: 1, size: 3, par_ms: 9000, is_default: true }, target_count: 3, ...over });
}
export function pres(id: number, seq: number, stem: string, options: string[], over: Record<string, unknown> = {}) {
  return { id, seq, stem, options, topic: 'HTTP', difficulty_label: 'easy', speed_limit_kmh: 90, gate_distance_m: 300, timeout_ms: 13000, curve: 0.2, rematch: false, ...over };
}
export const noEvents = { pip_restored: false, finish_line: false, split: null, fluency: null, freeze_earned: false };
export function outcome(o: Record<string, unknown>) {
  return { points: 0, early_bonus: 0, explanation: null, gate_ms: 1500, penalty_ms: 0, rematch: false, rematch_in: null, commit: 'boost', ...o };
}
export const course = {
  seed: 1, size: 40, is_default: true, par_ms: 152000,
  medal_ms: { diamond: 152000, gold: 182400, silver: 228000, bronze: 304000 },
  record: { attempts: 3, pb_ms: 186400, pb_ride_id: 57, pb_at: '2026-11-28T18:12:40Z', medal: 'silver', sum_of_best_ms: 179900, best_split_ms: [35100, 37200, 36000, 34800, 36800] },
  next_medal: { medal: 'gold', target_ms: 182400, gap_ms: 4000 },
  runs: [
    { ride_id: 51, attempt: 1, official_ms: 250000, medal: 'bronze', ended_at: '2026-11-26T18:00:00Z' },
    { ride_id: 54, attempt: 2, official_ms: 205000, medal: 'silver', ended_at: '2026-11-27T18:00:00Z' },
    { ride_id: 57, attempt: 3, official_ms: 186400, medal: 'silver', ended_at: '2026-11-28T18:12:40Z' },
  ],
};

// The Ride is driven deterministically through ?e2e=1 (fixed timestep, window.__gatecrash).
export type GameState = {
  status: string;
  phase?: string;
  mode?: string;
  seq?: number;
  lane?: number;
  remaining_m?: number;
  gate_ahead_m?: number | null;
  gate_labels?: string[];
  sends?: number;
  health?: number | null;
  score?: number;
  run_ms?: number;
  official_ms?: number;
  cleared?: number;
  split?: { index: number; pb_delta_ms: number | null } | null;
  ghost?: boolean;
  why?: string | null;
  strip?: boolean;
  muted?: boolean;
  end_reason?: string | null;
};
export const state = (page: Page) => page.evaluate(() => (window as unknown as { __gatecrash: { state(): GameState } }).__gatecrash.state());
export const advance = (page: Page, ms: number) => page.evaluate((m) => (window as unknown as { __gatecrash: { advance(ms: number): void } }).__gatecrash.advance(m), ms);

/** Advance game time in 100 ms steps until the phase matches (answers resolve between steps). */
export async function until(page: Page, phase: string, maxMs = 20_000) {
  for (let t = 0; t < maxMs; t += 100) {
    if ((await state(page)).phase === phase) return;
    await advance(page, 100);
  }
  throw new Error(`phase ${phase} not reached`);
}

export async function ready(page: Page) {
  await page.waitForFunction(() => (window as unknown as { __gatecrash?: { state(): GameState } }).__gatecrash?.state().status === 'ready', null, { timeout: 20_000 });
}

