// Rich, deterministic fixture data for screenshots and multi-lane e2e flows.
// Served via Playwright route interception; shapes follow handoff/arch/openapi.yaml.
import type { Page, Route } from '@playwright/test';
import type { components } from '../../src/lib/api/schema';

type S = components['schemas'];
const NOW = '2026-11-23T06:00:00Z';
const FROM = Date.parse('2026-11-23T04:00:00Z');
const t = (h: number, m = 0) => new Date(FROM + (h * 60 + m) * 60000).toISOString().replace('.000Z', 'Z');

export const products: S['Product'][] = [
  { id: 1, code: 'regular', name: 'Regular', tax_micros_per_gal: 184000 },
  { id: 2, code: 'premium', name: 'Premium', tax_micros_per_gal: 184000 },
  { id: 3, code: 'diesel', name: 'Diesel', tax_micros_per_gal: 244000 },
];
const P = (i: number) => products[i]! as S['ProductRef'];
const siteNames = ['Northgate 12', 'Eastbrook 07', 'Pike Road 19', 'Sable Cove 03', 'Dunmore 09', 'Larch Hill 14', 'Ashford 05', 'Millbrook 21', 'Oakridge 02', 'Pinecrest 11', 'Harbor View 08', 'Westfield 16'];
const cities = ['Northgate', 'Eastbrook', 'Pike', 'Sable Cove', 'Dunmore', 'Larch', 'Ashford', 'Millbrook', 'Oakridge', 'Pinecrest', 'Harbor', 'Westfield'];
export const sites: S['Site'][] = siteNames.map((n, i) => ({
  id: 10 + i,
  code: `#${String(i + 2).padStart(2, '0')}`,
  name: n,
  city: cities[i]!,
  lat: 41.7 + i * 0.03,
  lon: -87.7 + i * 0.04,
  tanks: [1, 2, 3].map((p) => ({ id: 100 + i * 3 + p, product_id: p, capacity_gal: p === 3 ? 10000 : 12000, safety_gal: 2400, target_drop_gal: 9000 })),
}));
const SR = (i: number): S['SiteRef'] => ({ id: sites[i]!.id, code: sites[i]!.code, name: sites[i]!.name, city: sites[i]!.city });
const terminalsRef: S['TerminalRef'][] = [
  { id: 2, code: 'BRK', name: 'Brook Terminal', city: 'Brookfield' },
  { id: 3, code: 'HRB', name: 'Harbor Terminal', city: 'Harbor' },
  { id: 4, code: 'RDG', name: 'Ridge Terminal', city: 'Ridgeway' },
  { id: 5, code: 'LKS', name: 'Lakeside Terminal', city: 'Lakeside' },
  { id: 6, code: 'MDW', name: 'Meadow Terminal', city: 'Meadow' },
];
const suppliers: S['SupplierRef'][] = [
  { id: 1, name: 'Eastline Supply' },
  { id: 2, name: 'Prairie Fuels' },
  { id: 3, name: 'Northwind Energy' },
  { id: 4, name: 'Copperline Oil' },
];
export const terminals: S['Terminal'][] = terminalsRef.map((tr, i) => ({
  ...tr,
  lat: 41.9 - i * 0.05,
  lon: -87.3 - i * 0.06,
  contracts: [1, 2, 3].map((p) => ({
    id: 10 + i * 3 + p,
    supplier: suppliers[(i + p) % 4]!,
    product_id: p,
    period_start: '2026-11-01',
    period_end: '2026-11-30',
    allocation_gal: 400000,
    allocation_remaining_gal: i === 4 ? 0 : 118000 - i * 21000,
  })),
}));
const shifts: [number, number, string][] = [
  [5, 16, 'R. Okafor'],
  [6, 18, 'M. Lindqvist'],
  [5, 17, 'D. Alvarez'],
  [7, 19, 'S. Park'],
  [4, 15, 'J. Moreau'],
  [10, 22, 'A. Singh'],
];
export const trucks: S['Truck'][] = shifts.map(([a, b, d], i) => {
  const comps = i === 2 ? [1, 2, 3, 4].map((p) => ({ position: p, capacity_gal: 2250 })) : i === 5 ? [1, 2, 3].map((p) => ({ position: p, capacity_gal: 3000 })) : [1, 2, 3, 4, 5].map((p) => ({ position: p, capacity_gal: 1800 }));
  return {
    id: i + 1,
    code: `T-0${i + 1}`,
    capacity_gal: comps.reduce((s, c) => s + c.capacity_gal, 0),
    compartments: comps,
    shift: { id: 40 + i, driver_name: d, starts_at: t(a - 4), ends_at: t(b - 4), limit_minutes: 720, legal_max_minutes: 840 },
  };
});

let nextId = 1038;
function mkLoad(o: {
  p: number; site: number; site2?: number; gallons: number; truck?: number; start?: [number, number]; dur?: number; term?: number; check?: S['Severity'] | null; runoutH?: number; status?: S['LoadStatus'];
}): S['Load'] {
  const id = nextId++;
  const comps = Math.round(o.gallons / 1800);
  const startAt = o.start ? t(o.start[0] - 4, o.start[1]) : null;
  const endAt = o.start ? t(o.start[0] - 4, o.start[1] + (o.dur ?? 200)) : null;
  return {
    id,
    code: `L-${id}`,
    status: o.status ?? 'planned',
    version: 3,
    product: P(o.p),
    terminal: terminalsRef[o.term ?? 0]!,
    supplier: suppliers[0]!,
    truck_id: o.truck ?? null,
    start_at: startAt,
    end_at: endAt,
    gallons: o.gallons,
    drops: [
      { seq: 1, site: SR(o.site), tank_id: 100 + o.site * 3 + o.p + 1, gallons: o.site2 != null ? o.gallons / 2 : o.gallons },
      ...(o.site2 != null ? [{ seq: 2, site: SR(o.site2), tank_id: 100 + o.site2 * 3 + o.p + 1, gallons: o.gallons / 2 }] : []),
    ],
    compartments: Array.from({ length: comps }, (_, k) => ({ position: k + 1, site_id: sites[o.site]!.id, gallons: Math.round(o.gallons / comps) })),
    landed_micros: 2586900 + o.p * 41000 + (o.term ?? 0) * 6000,
    total_cents: Math.round(((2586900 + o.p * 41000) * o.gallons) / 10000),
    check_status: o.truck ? (o.check ?? 'green') : null,
    earliest_runout_at: t(o.runoutH ?? 20),
  };
}

export function board(): S['DispatchBoard'] {
  nextId = 1038;
  const placed = [
    mkLoad({ p: 2, site: 1, gallons: 9000, truck: 1, start: [5, 0], dur: 200, check: 'green' }),
    mkLoad({ p: 0, site: 6, gallons: 9000, truck: 3, start: [5, 30], dur: 260, check: 'red' }),
    mkLoad({ p: 1, site: 0, gallons: 7200, truck: 2, start: [6, 30], dur: 240, check: 'amber' }),
    mkLoad({ p: 0, site: 5, gallons: 9000, truck: 1, start: [11, 30], dur: 200, check: 'green' }),
    mkLoad({ p: 0, site: 9, gallons: 9000, truck: 4, start: [5, 0], dur: 160, check: 'green' }),
    mkLoad({ p: 0, site: 7, gallons: 9000, truck: 5, start: [9, 0], dur: 230, check: 'amber' }),
    mkLoad({ p: 0, site: 10, gallons: 9000, truck: 2, start: [14, 0], dur: 160, check: 'green' }),
    mkLoad({ p: 2, site: 4, gallons: 9000, truck: 5, start: [4, 30], dur: 200, check: 'green' }),
    mkLoad({ p: 1, site: 11, gallons: 9000, truck: 6, start: [13, 0], dur: 160, check: 'green' }),
    mkLoad({ p: 2, site: 3, gallons: 6750, truck: 3, start: [17, 0], dur: 140, check: 'green', status: 'dispatched' }),
  ];
  const tray = [
    mkLoad({ p: 2, site: 1, gallons: 9000, runoutH: 12 }),
    mkLoad({ p: 0, site: 2, gallons: 7200, runoutH: 16 }),
    mkLoad({ p: 1, site: 3, gallons: 5400, runoutH: 21 }),
    mkLoad({ p: 0, site: 4, site2: 8, gallons: 9000, runoutH: 33 }),
  ];
  const used = [570, 645, 480, 675, 420, 195];
  const sev: S['Severity'][] = ['green', 'amber', 'green', 'amber', 'green', 'green'];
  return {
    now: NOW,
    window: { from: t(0), to: t(24) },
    snap_minutes: 15,
    lanes: trucks.map((tr, i) => ({
      truck: { id: tr.id, code: tr.code, compartments: tr.compartments },
      shift: tr.shift,
      used_minutes: used[i]!,
      shift_severity: sev[i]!,
      loads: placed.filter((l) => l.truck_id === tr.id),
    })),
    unassigned: tray,
  };
}

export function evaluate(req: S['EvaluateRequest']): S['Evaluation'] {
  const start = Date.parse(req.start_at);
  const hours = (start - FROM) / 3600e3;
  const margin = Math.round((14 - hours) * 60 - 120);
  const runSev: S['Severity'] = margin < 0 ? 'red' : margin < 120 ? 'amber' : 'green';
  const total = req.drops.reduce((s, d) => s + d.compartments.reduce((a, c) => a + c.gallons, 0), 0);
  const truck = trucks.find((x) => x.id === req.truck_id)!;
  const comps = req.drops.flatMap((d) => d.compartments.map((c) => ({ ...c, site_id: d.site_id })));
  const evComps = comps.map((c) => {
    const cap = truck.compartments.find((x) => x.position === c.position)?.capacity_gal ?? null;
    return { position: c.position, capacity_gal: cap, site_id: c.site_id, gallons: c.gallons, over_by_gal: cap == null ? c.gallons : Math.max(0, c.gallons - cap) };
  });
  const over = evComps.some((c) => c.over_by_gal > 0);
  const shiftUsed = 420 + Math.round(hours * 20);
  const shiftSev: S['Severity'] = shiftUsed > 720 ? 'red' : shiftUsed > 612 ? 'amber' : 'green';
  const delta = req.terminal_id === 2 ? 0 : 12000;
  const legs = [
    { kind: 'load' as const, minutes: 30, road_m: 0 },
    { kind: 'drive' as const, to_site_id: req.drops[0]!.site_id, road_m: 77500, minutes: 80 },
    { kind: 'unload' as const, to_site_id: req.drops[0]!.site_id, minutes: 45 },
    { kind: 'return' as const, road_m: 77500, minutes: 80 },
  ];
  const dur = legs.reduce((s, l) => s + l.minutes, 0);
  const sevs = [runSev, over ? 'red' : 'green', shiftSev, delta > 10000 ? 'amber' : 'green'] as S['Severity'][];
  const overall: S['Severity'] = sevs.includes('red') ? 'red' : sevs.includes('amber') ? 'amber' : 'green';
  return {
    overall,
    evaluated_at: NOW,
    trip: { start_at: req.start_at, end_at: new Date(start + dur * 60000).toISOString().replace('.000Z', 'Z'), duration_minutes: dur, legs },
    drops: req.drops.map((d) => ({
      site_id: d.site_id,
      tank_id: 100,
      arrival_at: new Date(start + 110 * 60000).toISOString().replace('.000Z', 'Z'),
      runout_at: new Date(start + (110 + margin) * 60000).toISOString().replace('.000Z', 'Z'),
      margin_minutes: margin,
      runout_severity: runSev,
      projected_gallons_at_arrival: 2420,
      capacity_gal: 12000,
      ullage_at_arrival_gal: 9580,
      delivered_gal: d.compartments.reduce((a, c) => a + c.gallons, 0),
      fits: total <= 9580,
      fit_severity: total <= 9580 ? 'green' : 'red',
    })),
    compartments: evComps,
    shift: { shift_id: truck.shift?.id ?? null, used_minutes: shiftUsed, limit_minutes: 720, legal_max_minutes: 840, severity: shiftSev },
    landed: {
      contract_id: 11,
      rack_micros: 2341700,
      freight_micros: 61200,
      tax_micros: 184000,
      landed_micros: 2586900 + delta,
      best_landed_micros: 2586900,
      delta_vs_best_micros: delta,
      total_cents: Math.round(((2586900 + delta) * total) / 10000),
      allocation_remaining_gal: 118000,
      severity: delta > 10000 ? 'amber' : 'green',
      why: { straight_m: 62000, road_factor_milli: 1250, road_m: 77500, freight_rate_micros_per_gal_km: 790 },
    },
    issues: [],
  };
}

function inventory(): S['InventoryResponse'] {
  const rows: S['InventoryRow'][] = [];
  sites.forEach((s, i) => {
    s.tanks.forEach((tk, j) => {
      const k = i * 3 + j;
      const fill = [18, 26, 31, 44, 52, 63, 71, 38, 22, 84, 47, 58][k % 12]! + (j * 3);
      const gallons = Math.round((tk.capacity_gal * fill) / 100);
      const rate = 260 + ((k * 37) % 300);
      const mins = Math.round(((gallons - 0) / rate) * 60);
      const sev: S['Severity'] = mins < 720 ? 'red' : gallons - (tk.capacity_gal - 9000) <= 0 ? 'amber' : 'green';
      const hist = Array.from({ length: 48 }, (_, h) => Math.max(0, Math.round(gallons + rate * (47 - h) * 0.4 - (h > 30 ? 0 : (h % 17 === 0 ? 3000 : 0)))));
      rows.push({
        tank_id: tk.id,
        site: SR(i),
        product: P(j),
        capacity_gal: tk.capacity_gal,
        safety_gal: tk.safety_gal,
        gallons,
        fill_pct: Math.round((gallons / tk.capacity_gal) * 100),
        runout_at: mins < 1440 ? new Date(Date.parse(NOW) + mins * 60000).toISOString().replace('.000Z', 'Z') : null,
        minutes_to_runout: mins < 1440 ? mins : null,
        severity: sev,
        reorder_window: gallons <= tk.capacity_gal - 9000 ? { opens_at: NOW, closes_at: t(6 + (k % 9)), open_now: true } : { opens_at: t(10 + (k % 8)), closes_at: t(18 + (k % 5)), open_now: false },
        sparkline: { step_minutes: 60, history: hist, forecast: Array.from({ length: 24 }, (_, h) => Math.max(0, gallons - rate * (h + 1))) },
      });
    });
  });
  rows.sort((a, b) => (a.minutes_to_runout ?? 9e9) - (b.minutes_to_runout ?? 9e9));
  return { as_of: NOW, summary: { runout_lt_12h: rows.filter((r) => r.severity === 'red').length, in_reorder_window: rows.filter((r) => r.reorder_window.open_now).length, healthy: rows.filter((r) => r.severity === 'green').length }, rows };
}

function siteInventory(siteId: number): S['SiteInventory'] {
  const inv = inventory();
  const mine = inv.rows.filter((r) => r.site.id === siteId);
  return {
    site: mine[0]!.site,
    as_of: NOW,
    tanks: mine.map((r) => ({
      tank_id: r.tank_id,
      product: r.product,
      capacity_gal: r.capacity_gal,
      safety_gal: r.safety_gal,
      gallons: r.gallons,
      runout_at: r.runout_at,
      severity: r.severity,
      reorder_window: r.reorder_window,
      target_drop_gal: 9000,
      history: r.sparkline.history.map((g, h) => ({ at: new Date(Date.parse(NOW) - (47 - h) * 3600e3).toISOString().replace('.000Z', 'Z'), gallons: g })),
      projection: r.sparkline.forecast.map((g, h) => ({ at: new Date(Date.parse(NOW) + (h + 1) * 3600e3).toISOString().replace('.000Z', 'Z'), gallons: g })),
      why: { reading_gallons: r.gallons ?? 0, reading_at: NOW, avg_rate_gal_per_hour: Math.round(((r.gallons ?? 0) - (r.sparkline.forecast[0] ?? 0))), safety_gal: r.safety_gal, minutes_to_safety: r.minutes_to_runout == null ? null : Math.max(0, r.minutes_to_runout - 300), minutes_to_runout: r.minutes_to_runout },
    })),
  };
}

function bestBuy(gallons: number): S['BestBuyResponse'] {
  const opts = terminalsRef.map((tr, i) => {
    const rack = 2341700 + [0, 9800, 4200, 15600, -3000][i]!;
    const freight = [61200, 48800, 77100, 39900, 52000][i]!;
    const landed = rack + freight + 184000;
    return { tr, i, rack, freight, landed };
  });
  opts.sort((a, b) => a.landed - b.landed);
  let rank = 0;
  return {
    as_of: NOW,
    product_id: 1,
    site_id: 10,
    gallons,
    options: opts.map((o) => {
      const exhausted = o.i === 4;
      return {
        rank: exhausted ? null : ++rank,
        terminal: o.tr,
        supplier: suppliers[(o.i + 1) % 4]!,
        contract_id: 10 + o.i * 3 + 1,
        rack_price_id: 800 + o.i,
        rack_micros: o.rack,
        freight_micros: o.freight,
        tax_micros: 184000,
        landed_micros: o.landed,
        total_cents: Math.round((o.landed * gallons) / 10000),
        allocation_gal: 400000,
        allocation_remaining_gal: exhausted ? 0 : 118000 - o.i * 21000,
        rankable: !exhausted,
        excluded_reason: exhausted ? ('allocation_exhausted' as const) : null,
        why: { straight_m: 52000 + o.i * 9000, road_factor_milli: 1250, road_m: (52000 + o.i * 9000) * 1.25, freight_rate_micros_per_gal_km: 790 },
      };
    }).sort((a, b) => (a.rank ?? 99) - (b.rank ?? 99)),
  };
}

function history(): S['PriceHistoryResponse'] {
  return {
    product_id: 1,
    from: '2026-11-17',
    to: '2026-11-23',
    series: terminalsRef.map((tr, i) => ({
      terminal_id: tr.id,
      supplier_id: suppliers[(i + 1) % 4]!.id,
      points: Array.from({ length: 7 }, (_, d) => ({ date: `2026-11-${17 + d}`, price_micros: 2300000 + ((d * 7919 + i * 3571) % 60000) + i * 4000 })),
    })),
  };
}

function loadsPage(): S['LoadPage'] {
  const b = board();
  const all = [...b.lanes.flatMap((l) => l.loads), ...b.unassigned];
  all[1] = { ...all[1]!, status: 'loaded' };
  all[3] = { ...all[3]!, status: 'delivered' };
  const c = { all: all.length, planned: 0, dispatched: 0, loaded: 0, delivered: 0 };
  for (const l of all) c[l.status]++;
  return { counts: c, items: all, next_cursor: null };
}

function rackPrices() {
  return {
    date: '2026-11-23',
    items: terminals.flatMap((tr) => tr.contracts.map((c, k) => ({ id: 800 + tr.id * 10 + k, date: '2026-11-23', terminal_id: tr.id, supplier_id: c.supplier.id, product_id: c.product_id, price_micros: 2341700 + tr.id * 3100 + c.product_id * 41000, updated_at: '2026-11-23T04:00:00Z' }))),
  };
}

const clock: S['SimClock'] = { now: NOW, seed: 42, step_count: 2, plan_window: { from: t(0), to: t(24) }, last_step: { from: '2026-11-23T04:00:00Z', to: NOW, deliveries_landed: 3, tanks_below_safety: 2, tanks_run_dry: 0, rack_prices_changed: 15 } };

/** Route all /api calls to rich fixtures. `overrides` can replace any handler by "METHOD path". */
export async function installRichMocks(page: Page, overrides: Record<string, (route: Route) => unknown> = {}) {
  const b = board();
  await page.route((u) => u.pathname.startsWith('/api/'), async (route) => {
    const req = route.request();
    const url = new URL(req.url());
    const key = `${req.method()} ${url.pathname}`;
    if (overrides[key]) return overrides[key]!(route);
    const json = (body: unknown, status = 200) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) });
    const p = url.pathname;
    if (p === '/api/auth/me' || p === '/api/auth/login') return json({ id: 1, email: 'admin@ullage.test', name: 'Demo Admin' });
    if (p === '/api/auth/logout') return route.fulfill({ status: 204 });
    if (p === '/api/sim/clock' || p === '/api/sim/step' || p === '/api/sim/reset') return json(clock);
    if (p === '/api/inventory') return json(inventory());
    const sm = /^\/api\/sites\/(\d+)\/inventory$/.exec(p);
    if (sm) return json(siteInventory(Number(sm[1])));
    if (p === '/api/best-buy') return json(bestBuy(Number(url.searchParams.get('gallons') ?? 9000)));
    if (p === '/api/rack-prices/history') return json(history());
    if (p === '/api/rack-prices') return json(rackPrices());
    if (p.startsWith('/api/rack-prices/')) return json({ ...rackPrices().items[0]!, ...(req.postDataJSON() as object) });
    if (p === '/api/dispatch/board') return json(b);
    if (p === '/api/plan/evaluate') return json(evaluate(req.postDataJSON() as S['EvaluateRequest']));
    if (p === '/api/loads/suggest') return json({ created: [], tanks_uncovered: 0 });
    if (p === '/api/loads' && req.method() === 'GET') return json(loadsPage());
    const lm = /^\/api\/loads\/(\d+)(\/advance)?$/.exec(p);
    if (lm) {
      const all = [...b.lanes.flatMap((l) => l.loads), ...b.unassigned];
      const l = all.find((x) => x.id === Number(lm[1])) ?? all[0]!;
      if (req.method() === 'PATCH') {
        const body = req.postDataJSON() as S['LoadPatch'];
        const startMs = body.start_at ? Date.parse(body.start_at) : null;
        return json({ ...l, version: l.version + 1, truck_id: body.truck_id ?? null, start_at: body.start_at ?? null, end_at: startMs ? new Date(startMs + 235 * 60000).toISOString().replace('.000Z', 'Z') : null, check_status: body.truck_id ? 'green' : null });
      }
      const detail: S['LoadDetail'] = {
        load: l,
        cost: { rack_micros: 2341700, freight_micros: 61200, tax_micros: 184000, landed_micros: 2586900, rack_cents: 2107530, freight_cents: 55080, tax_cents: 165600, total_cents: 2328210 },
        events: [{ id: 1, from_status: null, to_status: 'planned', at: '2026-11-23T04:10:00Z', user_name: 'Demo Admin' }],
        evaluation: l.truck_id && l.start_at ? evaluate({ load_id: l.id, product_id: l.product.id, truck_id: l.truck_id, start_at: l.start_at, terminal_id: l.terminal.id, supplier_id: l.supplier.id, drops: [{ site_id: l.drops[0]!.site.id, compartments: l.compartments.map((c) => ({ position: c.position, gallons: c.gallons })) }] }) : null,
      };
      return json(detail);
    }
    if (p === '/api/products') return json(products);
    if (p === '/api/sites') return json(sites);
    if (p === '/api/terminals') return json(terminals);
    if (p === '/api/trucks') return json(trucks);
    return json({ type: 'about:blank', title: 'Not found', status: 404 }, 404);
  });
}
