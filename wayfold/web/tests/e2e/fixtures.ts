// Richer fixtures than the YAML examples, for Planner flows (served with page.route on top of the Prism mock).
import type { Page, Route } from '@playwright/test';

const place = (id: number, name: string, kind: string, x: number, y: number, duration = 60, district = 'Old Harbour') => ({
  id, name, kind, district_id: 1, district_name: district, lat: 40.15, lon: -70.0, x_m: x, y_m: y,
  tags: ['food'], price_level: 1, typical_cost_cents: 1800, duration_min: duration, rating_tenths: 44,
  hours: [[], [{ open_min: 540, close_min: 1260 }], [{ open_min: 540, close_min: 1260 }], [{ open_min: 540, close_min: 1260 }],
    [{ open_min: 540, close_min: 1260 }], [{ open_min: 540, close_min: 1260 }], [{ open_min: 600, close_min: 1080 }]],
  updated_at: '2026-11-02T15:40:00Z',
});

export const PLACES = [
  place(12, 'Tidehall Gallery', 'sight', 6290, 4310, 75),
  place(21, 'Saltmarket Hall', 'food', 4800, 3600, 60),
  place(22, 'Lantern Museum', 'sight', 3600, 2500, 90, 'Lantern Hill'),
  place(23, 'Pier Nine Oysters', 'food', 7400, 5600, 75),
  place(24, 'Kelp & Co Coffee', 'food', 5400, 2400, 30),
  place(25, 'Northpoint Lookout', 'activity', 9200, 1800, 45, 'Northpoint'),
  place(26, 'Rope Walk Market', 'food', 8600, 3900, 60),
  place(27, 'Blue Note Cellar', 'night', 6800, 3200, 90),
];
const STAY = { id: 3, name: 'Harbour Lantern Inn', kind: 'stay', x_m: 5600, y_m: 4900 };
const brief = (id: number) => {
  const p = PLACES.find((x) => x.id === id)!;
  return { id: p.id, name: p.name, kind: p.kind, x_m: p.x_m, y_m: p.y_m };
};

export const MAP = {
  city: 'Port Calloway',
  width_m: 12400,
  height_m: 9800,
  projection: { origin_lat: 40.19, origin_lon: -70.08, m_per_deg_lat: 110574, m_per_deg_lon: 85020 },
  coast: [[0, 0], [12400, 0], [12400, 6400], [11000, 6900], [9800, 7600], [8200, 7300], [6800, 8000], [5000, 7700], [3600, 8300], [1800, 7900], [0, 8400]],
  districts: [
    { id: 1, name: 'Old Harbour', polygon: [[4400, 3000], [7600, 3000], [7900, 6200], [4300, 6400]], label: [6000, 5800] },
    { id: 2, name: 'Lantern Hill', polygon: [[1200, 1200], [4400, 1200], [4400, 4200], [1200, 4400]], label: [2800, 1700] },
    { id: 3, name: 'Northpoint', polygon: [[7600, 600], [11400, 600], [11600, 3200], [7600, 3000]], label: [9500, 1100] },
    { id: 4, name: 'Ropeworks', polygon: [[7600, 3000], [11600, 3200], [11200, 6300], [7900, 6200]], label: [9600, 5200] },
  ],
  roads: [
    { id: 1, name: 'Shore Road', class: 'main', line: [[400, 6900], [4000, 6700], [7000, 6900], [11800, 6000]] },
    { id: 2, name: 'Hill Street', class: 'main', line: [[2600, 400], [4200, 3200], [6000, 4600], [6400, 7200]] },
    { id: 3, name: null, class: 'minor', line: [[4400, 2400], [9800, 2600]] },
    { id: 4, name: null, class: 'minor', line: [[7600, 800], [8400, 5800]] },
  ],
  parks: [{ id: 1, name: 'Signal Park', polygon: [[1600, 4800], [3200, 4600], [3400, 5800], [1800, 6100]] }],
  water_label: [9600, 8600],
};

export const TRIP = {
  id: 1, title: 'Slow food weekend', start_date: '2026-03-13', end_date: '2026-03-15', days: 3, daily_budget_cents: 24000,
  pace: 'balanced', mode: 'walk', stay_place_id: 3, stay_name: 'Harbour Lantern Inn', plan_version: 4, stop_count: 7, conflict_count: 2,
  intent: [{ tag: 'food', weight: 3 }, { tag: 'markets', weight: 3 }, { tag: 'coffee', weight: 2 }, { tag: 'art', weight: 2 }, { tag: 'views', weight: 1 }],
  members: [
    { id: 1, name: 'Mara', color_index: 1, earliest_start_min: 510, max_walk_m: 8000, interests: { food: 3, art: 2 } },
    { id: 2, name: 'Joss', color_index: 2, earliest_start_min: 600, max_walk_m: 5000, interests: { food: 3, coffee: 2, markets: 3 } },
  ],
  created_at: '2026-11-01T10:00:00Z', updated_at: '2026-11-20T09:12:00Z',
};

export const LAYOUT = {
  days: [
    { stops: [{ place_id: 24, pinned_start_min: null }, { place_id: 22, pinned_start_min: null }, { place_id: 21, pinned_start_min: null }] },
    { stops: [{ place_id: 12, pinned_start_min: 600 }, { place_id: 27, pinned_start_min: null }, { place_id: 26, pinned_start_min: null }] },
    { stops: [{ place_id: 25, pinned_start_min: null }] },
  ],
};

/** A plausible evaluation for any layout (fixture only: fixed 15-minute legs, so the UI has something to draw). */
export function evaluationFor(layout: { days: { stops: { place_id: number; pinned_start_min?: number | null }[] }[] }) {
  const days = layout.days.map((d, di) => {
    let t = 540;
    const ids = d.stops.map((s) => s.place_id);
    const legs = [null, ...ids].map((from, i) => ({ from_place_id: from, to_place_id: i < ids.length ? ids[i]! : null, mode: 'walk', minutes: 15, distance_m: 1200, walk_m: 1200 }));
    const stops = d.stops.map((s) => {
      const p = PLACES.find((x) => x.id === s.place_id)!;
      const arrive = t + 15;
      const leave = arrive + p.duration_min;
      t = leave;
      return { place: brief(s.place_id), arrive_min: arrive, start_min: arrive, leave_min: leave, wait_min: 0, pinned_start_min: s.pinned_start_min ?? null };
    });
    return { day_index: di, date: `2026-03-1${3 + di}`, depart_min: 540, return_min: t + 15, spend_cents: 1800 * ids.length, walk_m: 1200 * (ids.length + 1), travel_min: 15 * (ids.length + 1), stops, legs: ids.length ? legs : [] };
  });
  const n = days.reduce((a, d) => a + d.stops.length, 0);
  const conflicts = [
    { code: 'closed', severity: 'error', day_index: 0, place_id: 22, member_id: null, title: 'Closed on arrival', message: 'Lantern Museum opens 10:00; you arrive 09:37 (Day 1).' },
    { code: 'over_budget', severity: 'warn', day_index: 1, place_id: null, member_id: null, title: 'Over budget by $18', message: 'Day 2 spend is $258 of $240.' },
  ].filter((c) => c.place_id == null || layout.days[c.day_index]?.stops.some((s) => s.place_id === c.place_id));
  return {
    days, conflicts,
    satisfaction: [{ member_id: 1, score: 86 }, { member_id: 2, score: 71 - n }],
    least_happy_member_id: 2,
    stay: STAY,
    totals: { stops: n, spend_cents: 1800 * n, distance_m: days.reduce((a, d) => a + d.walk_m, 0), walk_m: 0, travel_min: 0, errors: 1, warnings: 1, infos: 0 },
  };
}

/** Serve the planner fixtures. Records every evaluate request body. */
export async function plannerFixtures(page: Page, opts: { saveStatus?: number } = {}) {
  const evals: unknown[] = [];
  const saves: unknown[] = [];
  const json = (route: Route, body: unknown, status = 200) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) });
  await page.route('**/api/map', (r) => json(r, MAP));
  await page.route('**/api/trips/1', (r) => (r.request().method() === 'GET' ? json(r, TRIP) : r.fallback()));
  await page.route('**/api/places?*', (r) => json(r, { items: PLACES, total: PLACES.length }));
  await page.route('**/api/trips/1/plan', (r) => {
    if (r.request().method() === 'PUT') {
      saves.push(r.request().postDataJSON());
      if (opts.saveStatus === 409)
        return r.fulfill({ status: 409, contentType: 'application/problem+json', body: JSON.stringify({ type: 'about:blank', title: 'Plan changed elsewhere', status: 409 }) });
      const body = r.request().postDataJSON() as { layout: typeof LAYOUT };
      return json(r, { version: 5, saved_at: '2026-11-27T10:00:00Z', layout: body.layout, evaluation: evaluationFor(body.layout) });
    }
    return json(r, { version: 4, saved_at: '2026-11-20T09:12:00Z', layout: LAYOUT, evaluation: evaluationFor(LAYOUT) });
  });
  await page.route('**/api/trips/1/evaluate', (r) => {
    const body = r.request().postDataJSON() as { layout: typeof LAYOUT };
    evals.push(body);
    return json(r, evaluationFor(body.layout));
  });
  return { evals, saves };
}
