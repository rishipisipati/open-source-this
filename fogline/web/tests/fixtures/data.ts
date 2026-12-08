// Deterministic fixtures shaped like the OpenAPI examples, for states the Prism mock
// can't produce (a full-length series, many matches, empty and error states).
import type { components } from '../../src/lib/api/schema';

type S = components['schemas'];

function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 2 ** 32;
  };
}

const SF = { id: 11, name: 'npc_dota_hero_nevermore', display_name: 'Shadow Fiend' };
const HEROES = [
  SF,
  { id: 8, name: 'npc_dota_hero_juggernaut', display_name: 'Juggernaut' },
  { id: 5, name: 'npc_dota_hero_crystal_maiden', display_name: 'Crystal Maiden' },
  { id: 2, name: 'npc_dota_hero_axe', display_name: 'Axe' },
  { id: 26, name: 'npc_dota_hero_lion', display_name: 'Lion' },
  { id: 44, name: 'npc_dota_hero_phantom_assassin', display_name: 'Phantom Assassin' },
];

export const heroes: S['HeroCount'][] = HEROES.map((h, i) => ({ ...h, games: 9 - i }));

export function matchList(): S['MatchList'] {
  const r = rng(7);
  const items: S['MatchSummary'][] = Array.from({ length: 12 }, (_, i) => {
    const hero = HEROES[i % HEROES.length];
    return {
      id: 30 - i,
      dota_match_id: `sim-${30 - i}`,
      started_at: new Date(Date.UTC(2026, 10, 21 - i * 2, 21, 4)).toISOString(),
      hero,
      team: i % 2 ? 'dire' : 'radiant',
      result: i % 3 === 0 ? 'loss' : 'win',
      status: 'complete',
      duration_s: 1700 + Math.floor(r() * 1500),
      kills: Math.floor(r() * 14),
      deaths: Math.floor(r() * 9),
      assists: Math.floor(r() * 16),
      lh10: 30 + Math.floor(r() * 30),
      moments_count: Math.floor(r() * 8),
      simulated: true,
    };
  });
  return { total: items.length, limit: 500, offset: 0, items };
}

export const matchDetail: S['MatchDetail'] = {
  id: 30,
  dota_match_id: 'sim-20261121-11',
  started_at: '2026-11-21T21:04:00Z',
  hero: SF,
  team: 'radiant',
  result: 'loss',
  status: 'complete',
  ended_reason: 'post_game',
  duration_s: 2472,
  kills: 9,
  deaths: 7,
  assists: 11,
  last_hits: 298,
  denies: 14,
  lh10: 41,
  gpm: 487,
  xpm: 590,
  net_worth_end: 19870,
  nw_at_20: 12050,
  gold_lost_deaths: 3860,
  buybacks: 1,
  moments_count: 5,
  simulated: true,
  benchmark: {
    games: 9,
    required: 3,
    kills_median: 8,
    deaths_median: 5,
    assists_median: 10,
    lh10_median: 52,
    gpm_median: 561,
    nw_at_20_p25: 12300,
    nw_at_20_median: 13700,
    nw_at_20_p75: 15400,
  },
};

export function matchSeries(): S['MatchSeries'] {
  const r = rng(11);
  const dur = 2472;
  const nw: number[] = [];
  const lh: number[] = [];
  const lhc: number[] = [];
  const gold: number[] = [];
  const level: number[] = [];
  let v = 600;
  let rate = 5;
  for (let t = 0; t <= dur; t++) {
    v += 4 + t / 900 + (r() - 0.45) * 3;
    nw.push(Math.round(v));
    if (t % 20 === 0) rate = Math.max(0, (t > 760 && t < 940 ? 2.4 : t > 1900 ? 4.1 : 5) + (r() - 0.5) * 0.6);
    lh.push(t < 30 ? 0 : Math.round(rate * 10) / 10);
    lhc.push(Math.round((t / 60) * 4.6));
    gold.push(Math.round(400 + (t % 300) * 6));
    level.push(Math.min(25, 1 + Math.floor(t / 120)));
  }
  const mins = Math.floor(dur / 60) + 1;
  const med = Array.from({ length: mins }, (_, m) => Math.round(600 + m * m * 6.1 + m * 380));
  return {
    match_id: 30,
    res: 'second',
    start_t: 0,
    step_s: 1,
    duration_s: dur,
    net_worth: nw,
    lh_per_min: lh,
    last_hits: lhc,
    gold,
    level,
    gaps: [],
    deaths: [488, 1090, 1440, 1570, 1730, 1930, 2200].map((t, i) => ({
      t,
      gold_lost: 300 + i * 90,
      respawn_t: t + 20 + i * 5,
      buyback_t: i === 5 ? t + 8 : null,
    })),
    items: [
      { t: 300, name: 'item_power_treads', display_name: 'Power Treads', cost: 1400 },
      { t: 560, name: 'item_magic_wand', display_name: 'Magic Wand', cost: 450 },
      { t: 780, name: 'item_maelstrom', display_name: 'Maelstrom', cost: 2950 },
      { t: 1090, name: 'item_blink', display_name: 'Blink Dagger', cost: 2250 },
      { t: 1370, name: 'item_black_king_bar', display_name: 'Black King Bar', cost: 4050 },
      { t: 1780, name: 'item_cyclone', display_name: "Eul's Scepter", cost: 2625 },
      { t: 2080, name: 'item_sange', display_name: 'Sange', cost: 2050 },
      { t: 2290, name: 'item_lesser_crit', display_name: 'Crystalys', cost: 2050 },
    ].map((x) => ({ ...x, median_t: null, delta_s: null })),
    benchmark: {
      hero_id: 11,
      games: 9,
      required: 3,
      band: {
        nw_p25: med.map((m) => Math.round(m * 0.88)),
        nw_median: med,
        nw_p75: med.map((m) => Math.round(m * 1.13)),
      },
      lh_per_min_median: 5.1,
      lh10_median: 52,
    },
  };
}

export const moments: S['Moment'][] = [
  {
    id: 141, kind: 'farm_stall', severity: 'warn', title: 'Farm stall', rule: 'LH/min over 3 min below 50% of your rolling rate',
    start_t: 760, end_t: 940, open: false, actual: { value: 2.0, unit: 'LH/min' }, threshold: { value: 3.1, unit: 'LH/min' },
    evidence: { window_s: 180, window_lh: 6, rolling_lh_per_min: 6.2, pct: 50, dead_s: 0 },
    samples: [{ t: 760, value: 2.0 }, { t: 790, value: 1.8 }, { t: 820, value: 2.2 }, { t: 850, value: 2.4 }],
  },
  {
    id: 142, kind: 'unspent_gold', severity: 'warn', title: 'Unspent gold', rule: 'Gold above 2,000 while alive for more than 60s',
    start_t: 1090, end_t: 1250, open: false, actual: { value: 2940, unit: 'gold' }, threshold: { value: 2000, unit: 'gold' },
    evidence: { duration_s: 160, peak_gold: 2940, mean_gold: 2410 },
    samples: [{ t: 1090, value: 2050 }, { t: 1120, value: 2400 }, { t: 1150, value: 2940 }],
  },
  {
    id: 143, kind: 'item_timing', severity: 'info', title: 'Black King Bar late', rule: 'Item bought 2:00 or more away from your median',
    start_t: 1180, end_t: 1370, open: false, actual: { value: 190, unit: 's' }, threshold: { value: 120, unit: 's' },
    evidence: { item: 'item_black_king_bar', display_name: 'Black King Bar', t: 1370, median_t: 1180, delta_s: 190, games: 7 },
    samples: [],
  },
  {
    id: 144, kind: 'death_streak', severity: 'bad', title: 'Death streak', rule: '3 or more deaths, each within 5:00, with no kill between',
    start_t: 1440, end_t: 1730, open: false, actual: { value: 3, unit: 'deaths' }, threshold: { value: 3, unit: 'deaths' },
    evidence: { deaths: [], gold_lost_total: 1420, span_s: 290 }, samples: [],
  },
  {
    id: 145, kind: 'death_no_buyback', severity: 'bad', title: 'Died without buyback', rule: 'Death after 30:00 with buyback unavailable',
    start_t: 2200, end_t: 2250, open: false, actual: { value: 1100, unit: 'gold' }, threshold: { value: 1514, unit: 'gold' },
    evidence: { reason: 'gold', cooldown_s: 0, buyback_cost: 1514, gold: 1100, gold_lost: 840, respawn_s: 50 }, samples: [],
  },
];

export function snapshot(t: number): S['Snapshot'] {
  const i = (n: string, d: string) => ({ name: n, display_name: d });
  return {
    t, exact: true, level: Math.min(25, 1 + Math.floor(t / 120)), alive: true, respawn_seconds: 0,
    kills: Math.floor(t / 300), deaths: Math.floor(t / 400), assists: Math.floor(t / 250),
    last_hits: Math.floor(t / 6.4), denies: Math.floor(t / 120), net_worth: 600 + Math.floor(t * 9.7),
    gold: 400 + (t % 300) * 6, gold_reliable: 640, gold_unreliable: 1670, gpm: 487, xpm: 602,
    buyback: { available: t < 1800, cost: 1514, cooldown_s: 0 },
    inventory: {
      slots: [i('item_power_treads', 'Power Treads'), i('item_magic_wand', 'Magic Wand'), t > 1090 ? i('item_blink', 'Blink Dagger') : null, t > 780 ? i('item_maelstrom', 'Maelstrom') : null, null, null],
      backpack: [null, null, null],
      teleport: i('item_tpscroll', 'Town Portal Scroll'),
      neutral: i('item_trusty_shovel', 'Trusty Shovel'),
    },
  };
}

export const idleLive: S['LiveState'] = {
  status: 'idle',
  connection: { state: 'not_connected', last_packet_at: null, last_packet_age_ms: null, source: null, packets_total: 0, packets_dropped: 0 },
  match: null, latest: null, series: null, items: [], moments: [], benchmark: null, ended: null,
};
