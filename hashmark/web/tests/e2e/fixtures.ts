import type { Page, Route } from '@playwright/test';

// Richer fixtures layered over the Prism mock (its examples have one row each). Only GETs that need
// more rows are fulfilled here; writes go to Prism unless a test overrides them.
export const MATCH = {
  id: 1, name: 'Spring Cup', opponent: 'Harbor FC', played_on: '2026-04-12', kind: 'sim', sim_variant: 'match',
  seed: 20260412, code_window_id: 1, duration_ms: 5640000, has_video: false, instance_count: 40,
  periods: [{ period: 1, start_ms: 0, end_ms: 2760000 }, { period: 2, start_ms: 2820000, end_ms: 5640000 }],
  created_at: '2026-04-12T18:00:00Z',
};
const B = (id: number, name: string, kind: 'instance' | 'toggle', hotkey: string, color: string, extra: Record<string, unknown> = {}) => ({
  id, name, kind, hotkey, color_token: color, lead_ms: 5000, lag_ms: 5000, exclusive_group: kind === 'toggle' ? 'possession' : null, sim_event: null, ...extra,
});
export const WINDOW = {
  id: 1, name: 'Football match', version: 4,
  buttons: [
    B(2, 'Pass', 'instance', 'Q', 'code-1'), B(3, 'Shot', 'instance', 'S', 'code-2', { sim_event: 'shot', lead_ms: 8000, lag_ms: 4000 }),
    B(4, 'Tackle', 'instance', 'T', 'code-3'), B(5, 'Foul', 'instance', 'F', 'code-4'), B(6, 'Corner', 'instance', 'C', 'code-5'),
    B(7, 'Turnover', 'instance', 'V', 'code-6'), B(8, 'Poss. Home', 'toggle', 'H', 'code-7'), B(9, 'Poss. Away', 'toggle', 'B', 'code-8'),
  ],
  label_groups: [
    { id: 1, name: 'Zone', labels: [{ id: 20, name: 'Right', hotkey: '1', color_token: 'code-2' }, { id: 21, name: 'Centre', hotkey: '2', color_token: 'code-9' }, { id: 22, name: 'Left', hotkey: '3', color_token: 'code-9' }] },
    { id: 2, name: 'Outcome', labels: [{ id: 23, name: 'On target', hotkey: '8', color_token: 'code-10' }, { id: 24, name: 'Blocked', hotkey: '9', color_token: 'code-10' }] },
  ],
};
export const WINDOWS = [{ id: 1, name: 'Football match', button_count: 13, match_count: 3, updated_at: '2026-04-01T09:00:00Z' }];

export function instances() {
  const out = [];
  let id = 100;
  const codes = WINDOW.buttons.filter((b) => b.kind === 'instance');
  for (let k = 0; k < 40; k++) {
    const b = codes[k % codes.length]!;
    const t = 1800000 + k * 23000 + (k % 3) * 7000;
    out.push({
      id: id++, match_id: 1, button_id: b.id, code_name: b.name, color_token: b.color_token, kind: 'instance', t_ms: t,
      start_ms: t - 5000, end_ms: t + 5000, labels: k % 4 === 0 ? [{ id: 20, name: 'Right', group_id: 1, group_name: 'Zone' }] : [], notes: '',
    });
  }
  for (let k = 0; k < 6; k++) {
    const b = WINDOW.buttons[6 + (k % 2)]!;
    const s = 1790000 + k * 150000;
    out.push({ id: id++, match_id: 1, button_id: b.id, code_name: b.name, color_token: b.color_token, kind: 'toggle', t_ms: s, start_ms: s, end_ms: s + 140000, labels: [], notes: '' });
  }
  return out.sort((a, b) => a.start_ms - b.start_ms);
}

export function frames(from: number, span: number) {
  const n = Math.floor(span / 100);
  const pos: number[] = [];
  const poss: number[] = [];
  for (let f = 0; f < n; f++) {
    const t = (from + f * 100) / 1000;
    for (let e = 0; e < 23; e++) {
      const side = e < 11 ? 0 : e < 22 ? 1 : 2;
      const k = e % 11;
      const bx = side === 2 ? 5250 : side === 0 ? 1200 + (k % 4) * 1500 : 9300 - (k % 4) * 1500;
      const by = side === 2 ? 3400 : 700 + Math.floor(k / 4) * 2400 + (k % 2) * 500;
      pos.push(Math.round(bx + Math.sin(t / 3 + e) * 600), Math.round(by + Math.cos(t / 4 + e) * 400));
    }
    poss.push(9);
  }
  return { t0_ms: from, hz: 10, frame_count: n, entity_count: 23, positions_cm: pos, possession: poss };
}

export const MATRIX = {
  label_groups: WINDOW.label_groups,
  rows: WINDOW.buttons.map((b, i) => ({
    button_id: b.id, code_name: b.name, color_token: b.color_token,
    total: { count: 10 + i, duration_ms: (10 + i) * 10000 }, no_label: { count: 2, duration_ms: 20000 },
    cells: [20, 21, 22, 23, 24].map((l, j) => ({ label_id: l, count: (i + j) % 4, duration_ms: ((i + j) % 4) * 10000 })),
  })),
  column_totals: [20, 21, 22, 23, 24].map((l) => ({ label_id: l, count: 12, duration_ms: 120000 })),
  grand_total: { count: 116, duration_ms: 1160000 },
};

export const PLAYLIST = {
  id: 1, name: 'Right-side shots', updated_at: '2026-04-13T10:00:00Z',
  items: [0, 1, 2].map((k) => ({
    id: 10 + k, position: k, instance_id: 101 + k, match_id: 1, match_name: 'Spring Cup v Harbor FC', match_kind: 'sim',
    title: ['Shot - Right', 'Shot - Left', 'Corner'][k], start_ms: 754000 + k * 60000, end_ms: 766000 + k * 60000, footage_available: true,
    telestration: k === 0 ? { at_ms: 760000, show_ms: 3000, shapes: [{ type: 'circle', color: 'code-4', width: 4, points: [400, 260, 460, 320] }] } : null,
  })),
};

const json = (route: Route, body: unknown, status = 200) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) });

/** Route the read endpoints of match 1, code window 1 and playlist 1 to the fixtures above. */
export async function mockRich(page: Page) {
  await page.route(/\/api\/matches\/1$/, (r) => (r.request().method() === 'GET' ? json(r, MATCH) : r.fallback()));
  await page.route(/\/api\/matches\/1\/instances(\?.*)?$/, (r) => (r.request().method() === 'GET' ? json(r, instances()) : r.fallback()));
  await page.route(/\/api\/matches\/1\/sim\/frames/, (r) => {
    const u = new URL(r.request().url());
    return json(r, frames(Number(u.searchParams.get('from_ms') ?? 0), Number(u.searchParams.get('span_ms') ?? 30000)));
  });
  await page.route(/\/api\/matches\/1\/matrix$/, (r) => json(r, MATRIX));
  await page.route(/\/api\/code-windows$/, (r) => (r.request().method() === 'GET' ? json(r, WINDOWS) : r.fallback()));
  await page.route(/\/api\/code-windows\/1$/, (r) => (r.request().method() === 'GET' ? json(r, WINDOW) : r.fallback()));
  await page.route(/\/api\/playlists\/1$/, (r) => (r.request().method() === 'GET' ? json(r, PLAYLIST) : r.fallback()));
}
