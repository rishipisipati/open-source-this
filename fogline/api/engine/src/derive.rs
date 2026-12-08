//! Per-match derived data: dense per-second series, LH/min, deaths with gold lost,
//! first purchases, buyback state, per-minute curves and match aggregates.

use crate::constants::{table, HeroRef};
use crate::tick::{Inventory, Tick};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Stretches between recorded in-game ticks longer than this are reported as gaps.
pub const GAP_MIN_S: i32 = 5;
/// Trailing window of the LH/min series.
pub const LH_RATE_WINDOW_S: i32 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub from_t: i32,
    pub to_t: i32,
}

/// One value per game second from 0 to `duration`, forward-filled.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Series {
    pub duration: i32,
    pub net_worth: Vec<i32>,
    pub last_hits: Vec<i32>,
    pub gold: Vec<i32>,
    pub gold_unreliable: Vec<i32>,
    pub level: Vec<i32>,
    pub kills: Vec<i32>,
    pub alive: Vec<bool>,
    pub buyback_cooldown: Vec<i32>,
    pub buyback_cost: Vec<i32>,
    pub respawn_seconds: Vec<i32>,
    pub has_tp: Vec<bool>,
    pub gaps: Vec<Gap>,
    /// False when no packet carried an `items` section (TP rule can't judge).
    pub inventory_known: bool,
}

impl Series {
    pub fn len(&self) -> usize {
        self.net_worth.len()
    }

    pub fn is_empty(&self) -> bool {
        self.net_worth.is_empty()
    }

    /// Value index for game second `t`, clamped into range.
    pub fn idx(&self, t: i32) -> usize {
        (t.clamp(0, self.duration.max(0))) as usize
    }

    /// Trailing 120 s LH rate (last hits in the window x 0.5); before 2:00 it is
    /// last hits / elapsed minutes. Rounded to 1 decimal.
    pub fn lh_per_min(&self) -> Vec<f32> {
        (0..self.len())
            .map(|s| {
                let s_i = s as i32;
                let v = if s_i >= LH_RATE_WINDOW_S {
                    let back = s - LH_RATE_WINDOW_S as usize;
                    (self.last_hits[s] - self.last_hits[back]) as f32 * 60.0
                        / LH_RATE_WINDOW_S as f32
                } else if s_i > 0 {
                    self.last_hits[s] as f32 * 60.0 / s_i as f32
                } else {
                    0.0
                };
                round1(v)
            })
            .collect()
    }
}

pub fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

pub fn round1_f64(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Dense series from sorted ticks (any order is accepted; they are sorted by `t`) and
/// the inventory change log. Pre-horn ticks only seed the forward fill.
pub fn build_series(ticks: &[Tick], inventory_log: &[(i32, Inventory)]) -> Series {
    let mut sorted: Vec<&Tick> = ticks.iter().collect();
    sorted.sort_by_key(|t| t.t);
    let duration = sorted.last().map(|t| t.t.max(0)).unwrap_or(0);
    let n = duration as usize + 1;
    let mut s = Series {
        duration,
        ..Series::default()
    };
    if sorted.is_empty() {
        return s;
    }
    let mut inv_sorted: Vec<&(i32, Inventory)> = inventory_log.iter().collect();
    inv_sorted.sort_by_key(|e| e.0);
    s.inventory_known = !inv_sorted.is_empty();
    let mut ti = 0usize;
    let mut ii = 0usize;
    let mut cur: &Tick = sorted[0];
    let mut cur_tp = inv_sorted.first().map(|e| e.1.has_tp()).unwrap_or(false);
    for sec in 0..n {
        let sec_i = sec as i32;
        while ti < sorted.len() && sorted[ti].t <= sec_i {
            cur = sorted[ti];
            ti += 1;
        }
        while ii < inv_sorted.len() && inv_sorted[ii].0 <= sec_i {
            cur_tp = inv_sorted[ii].1.has_tp();
            ii += 1;
        }
        s.net_worth.push(cur.net_worth);
        s.last_hits.push(cur.last_hits);
        s.gold.push(cur.gold);
        s.gold_unreliable.push(cur.gold_unreliable);
        s.level.push(cur.level);
        s.kills.push(cur.kills);
        s.alive.push(cur.alive);
        s.buyback_cooldown.push(cur.buyback_cooldown);
        s.buyback_cost.push(cur.buyback_cost);
        s.respawn_seconds.push(cur.respawn_seconds);
        s.has_tp.push(cur_tp);
    }
    let in_game: Vec<i32> = sorted.iter().map(|t| t.t).filter(|t| *t >= 0).collect();
    for w in in_game.windows(2) {
        if w[1] - w[0] > GAP_MIN_S {
            s.gaps.push(Gap {
                from_t: w[0],
                to_t: w[1],
            });
        }
    }
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Death {
    pub t: i32,
    /// max(0, gold_unreliable at the last alive tick - gold_unreliable at the first dead tick).
    pub gold_lost: i32,
    pub respawn_t: Option<i32>,
    pub buyback_t: Option<i32>,
}

/// Deaths from the dense series. A death is the first second with `alive == false`
/// after an alive second. Buyback used = `buyback_cooldown` goes from 0 to > 0 while
/// dead (up to and including the respawn second).
pub fn deaths(s: &Series) -> Vec<Death> {
    let mut out = Vec::new();
    let n = s.len();
    let mut sec = 1usize;
    while sec < n {
        if s.alive[sec - 1] && !s.alive[sec] {
            let gold_lost = (s.gold_unreliable[sec - 1] - s.gold_unreliable[sec]).max(0);
            let respawn = (sec + 1..n).find(|&k| s.alive[k]);
            let end = respawn.unwrap_or(n - 1);
            let buyback = (sec..=end)
                .find(|&k| k > 0 && s.buyback_cooldown[k - 1] == 0 && s.buyback_cooldown[k] > 0);
            out.push(Death {
                t: sec as i32,
                gold_lost,
                respawn_t: respawn.map(|r| r as i32),
                buyback_t: buyback.map(|b| b as i32),
            });
            sec = respawn.unwrap_or(n);
        } else {
            sec += 1;
        }
    }
    out
}

/// First appearance of each item anywhere in the inventory, in time order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Purchase {
    pub t: i32,
    pub name: String,
}

pub fn first_purchases(inventory_log: &[(i32, Inventory)]) -> Vec<Purchase> {
    let mut sorted: Vec<&(i32, Inventory)> = inventory_log.iter().collect();
    sorted.sort_by_key(|e| e.0);
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for (t, inv) in sorted {
        for name in inv.all_items() {
            if seen.insert(name) {
                out.push(Purchase {
                    t: *t,
                    name: name.to_string(),
                });
            }
        }
    }
    out
}

/// API shape of a first purchase (ItemEvent).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemEvent {
    pub t: i32,
    pub name: String,
    pub display_name: String,
    pub cost: i32,
    pub median_t: Option<i32>,
    pub delta_s: Option<i32>,
}

/// Item medians: item name -> (median first-purchase time, games). Only entries with
/// at least `bench::REQUIRED` games are used for `median_t`.
pub fn item_events(
    purchases: &[Purchase],
    medians: &BTreeMap<String, (i32, usize)>,
) -> Vec<ItemEvent> {
    let t = table();
    purchases
        .iter()
        .map(|p| {
            let median = medians
                .get(&p.name)
                .filter(|(_, games)| *games >= crate::bench::REQUIRED)
                .map(|(m, _)| *m);
            ItemEvent {
                t: p.t,
                name: p.name.clone(),
                display_name: t.item_display_name(&p.name),
                cost: t.item_cost(&p.name),
                median_t: median,
                delta_s: median.map(|m| p.t - m),
            }
        })
        .collect()
}

/// Per-match aggregates written to `matches` at finalization.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Aggregates {
    pub duration_s: i32,
    pub kills: i32,
    pub deaths: i32,
    pub assists: i32,
    pub last_hits: i32,
    pub denies: i32,
    pub lh10: Option<i32>,
    pub dn10: Option<i32>,
    pub gpm: i32,
    pub xpm: i32,
    pub net_worth_end: i32,
    pub nw_at_20: Option<i32>,
    pub gold_lost_deaths: i32,
    pub buybacks: i32,
    pub deaths_laning: i32,
    pub deaths_mid: i32,
    pub deaths_late: i32,
}

pub const LANING_END_S: i32 = 600;
pub const MID_END_S: i32 = 1500;

pub fn aggregates(ticks: &[Tick], series: &Series, deaths: &[Death]) -> Aggregates {
    let last = ticks
        .iter()
        .max_by_key(|t| t.t)
        .copied()
        .unwrap_or_default();
    let at = |t: i32| -> Option<usize> {
        (series.duration >= t && !series.is_empty()).then_some(t as usize)
    };
    // Denies at 10:00 come from the tick itself (not in the dense series).
    let dn10 = if series.duration >= LANING_END_S {
        ticks
            .iter()
            .filter(|t| t.t <= LANING_END_S)
            .max_by_key(|t| t.t)
            .map(|t| t.denies)
    } else {
        None
    };
    Aggregates {
        duration_s: series.duration,
        kills: last.kills,
        deaths: last.deaths,
        assists: last.assists,
        last_hits: last.last_hits,
        denies: last.denies,
        lh10: at(LANING_END_S).map(|i| series.last_hits[i]),
        dn10,
        gpm: last.gpm,
        xpm: last.xpm,
        net_worth_end: last.net_worth,
        nw_at_20: at(1200).map(|i| series.net_worth[i]),
        gold_lost_deaths: deaths.iter().map(|d| d.gold_lost).sum(),
        buybacks: deaths.iter().filter(|d| d.buyback_t.is_some()).count() as i32,
        deaths_laning: deaths.iter().filter(|d| d.t < LANING_END_S).count() as i32,
        deaths_mid: deaths
            .iter()
            .filter(|d| (LANING_END_S..MID_END_S).contains(&d.t))
            .count() as i32,
        deaths_late: deaths.iter().filter(|d| d.t >= MID_END_S).count() as i32,
    }
}

/// Per-minute curves (index i = minute i): net worth and cumulative last hits.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Curves {
    pub nw_per_min: Vec<i32>,
    pub lh_per_min: Vec<i32>,
}

pub fn curves(series: &Series) -> Curves {
    if series.is_empty() {
        return Curves::default();
    }
    let minutes = series.duration / 60;
    Curves {
        nw_per_min: (0..=minutes)
            .map(|m| series.net_worth[(m * 60) as usize])
            .collect(),
        lh_per_min: (0..=minutes)
            .map(|m| series.last_hits[(m * 60) as usize])
            .collect(),
    }
}

// ------------------------------------------------------------------ API views

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRef {
    pub name: String,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryView {
    pub slots: Vec<Option<ItemRef>>,
    pub backpack: Vec<Option<ItemRef>>,
    pub teleport: Option<ItemRef>,
    pub neutral: Option<ItemRef>,
}

impl InventoryView {
    pub fn from_inventory(inv: &Inventory) -> InventoryView {
        let r = |s: &Option<String>| {
            s.as_ref().map(|n| ItemRef {
                name: n.clone(),
                display_name: table().item_display_name(n),
            })
        };
        InventoryView {
            slots: inv.slots[..6].iter().map(r).collect(),
            backpack: inv.slots[6..9].iter().map(r).collect(),
            teleport: r(&inv.teleport),
            neutral: r(&inv.neutral),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Buyback {
    pub available: bool,
    pub cost: i32,
    pub cooldown_s: i32,
}

pub fn buyback(t: &Tick) -> Buyback {
    Buyback {
        available: t.buyback_cooldown == 0 && t.gold >= t.buyback_cost,
        cost: t.buyback_cost,
        cooldown_s: t.buyback_cooldown,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub t: i32,
    pub exact: bool,
    pub level: i32,
    pub alive: bool,
    pub respawn_seconds: i32,
    pub kills: i32,
    pub deaths: i32,
    pub assists: i32,
    pub last_hits: i32,
    pub denies: i32,
    pub net_worth: i32,
    pub gold: i32,
    pub gold_reliable: i32,
    pub gold_unreliable: i32,
    pub gpm: i32,
    pub xpm: i32,
    pub buyback: Buyback,
    pub inventory: InventoryView,
}

pub fn snapshot(t: &Tick, inv: &Inventory, exact: bool) -> Snapshot {
    Snapshot {
        t: t.t,
        exact,
        level: t.level,
        alive: t.alive,
        respawn_seconds: t.respawn_seconds,
        kills: t.kills,
        deaths: t.deaths,
        assists: t.assists,
        last_hits: t.last_hits,
        denies: t.denies,
        net_worth: t.net_worth,
        gold: t.gold,
        gold_reliable: t.gold_reliable,
        gold_unreliable: t.gold_unreliable,
        gpm: t.gpm,
        xpm: t.xpm,
        buyback: buyback(t),
        inventory: InventoryView::from_inventory(inv),
    }
}

/// SSE `tick` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveTick {
    pub t: i32,
    pub level: i32,
    pub alive: bool,
    pub respawn_seconds: i32,
    pub kills: i32,
    pub deaths: i32,
    pub assists: i32,
    pub last_hits: i32,
    pub denies: i32,
    pub net_worth: i32,
    pub gold: i32,
    pub gpm: i32,
    pub xpm: i32,
    pub lh_per_min: f32,
    pub buyback_available: bool,
}

pub fn live_tick(t: &Tick, lh_per_min: f32) -> LiveTick {
    LiveTick {
        t: t.t,
        level: t.level,
        alive: t.alive,
        respawn_seconds: t.respawn_seconds,
        kills: t.kills,
        deaths: t.deaths,
        assists: t.assists,
        last_hits: t.last_hits,
        denies: t.denies,
        net_worth: t.net_worth,
        gold: t.gold,
        gpm: t.gpm,
        xpm: t.xpm,
        lh_per_min,
        buyback_available: buyback(t).available,
    }
}

pub fn hero_ref(id: i32, npc_name: &str) -> HeroRef {
    table().hero_ref(id, npc_name)
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    fn tick(t: i32) -> Tick {
        Tick {
            t,
            alive: true,
            level: 1,
            ..Tick::default()
        }
    }

    #[test]
    fn series_forward_fills_and_reports_gaps() {
        let mut a = tick(-5);
        a.last_hits = 0;
        let mut b = tick(0);
        b.last_hits = 1;
        let mut c = tick(10);
        c.last_hits = 4;
        let s = build_series(&[c, a, b], &[]);
        assert_eq!(s.duration, 10);
        assert_eq!(s.len(), 11);
        assert_eq!(s.last_hits[9], 1);
        assert_eq!(s.last_hits[10], 4);
        assert_eq!(
            s.gaps,
            vec![Gap {
                from_t: 0,
                to_t: 10
            }]
        );
    }

    #[test]
    fn lh_per_min_uses_trailing_window() {
        let ticks: Vec<Tick> = (0..=240)
            .map(|t| Tick {
                last_hits: t / 10,
                ..tick(t)
            })
            .collect();
        let s = build_series(&ticks, &[]);
        let r = s.lh_per_min();
        assert_eq!(r[0], 0.0);
        assert_eq!(r[60], 6.0); // 6 LH in the first minute
        assert_eq!(r[240], 6.0); // 12 LH in 120 s x 0.5
    }

    #[test]
    fn deaths_gold_lost_respawn_and_buyback() {
        let mut ticks: Vec<Tick> = (0..=100).map(tick).collect();
        for t in ticks.iter_mut() {
            t.gold_unreliable = 900;
        }
        for t in 40..60 {
            ticks[t].alive = false;
            ticks[t].gold_unreliable = 600;
        }
        for t in 80..90 {
            ticks[t].alive = false;
            ticks[t].gold_unreliable = 1000; // gained gold the same second: clamps to 0
        }
        ticks[85].buyback_cooldown = 480;
        for t in ticks.iter_mut().skip(86) {
            t.buyback_cooldown = 470;
        }
        let s = build_series(&ticks, &[]);
        let d = deaths(&s);
        assert_eq!(d.len(), 2);
        assert_eq!(
            d[0],
            Death {
                t: 40,
                gold_lost: 300,
                respawn_t: Some(60),
                buyback_t: None
            }
        );
        assert_eq!(d[1].gold_lost, 0);
        assert_eq!(d[1].buyback_t, Some(85));
        let agg = aggregates(&ticks, &s, &d);
        assert_eq!(agg.gold_lost_deaths, 300);
        assert_eq!(agg.buybacks, 1);
        assert_eq!(agg.deaths_laning, 2);
        assert_eq!(agg.lh10, None);
    }

    #[test]
    fn first_purchases_once_each() {
        let mut a = Inventory::default();
        a.slots[0] = Some("item_tango".into());
        let mut b = a.clone();
        b.stash[2] = Some("item_blink".into());
        let mut c = b.clone();
        c.slots[1] = Some("item_blink".into());
        let p = first_purchases(&[(-80, a), (300, b), (320, c)]);
        assert_eq!(
            p,
            vec![
                Purchase {
                    t: -80,
                    name: "item_tango".into()
                },
                Purchase {
                    t: 300,
                    name: "item_blink".into()
                }
            ]
        );
    }

    #[test]
    fn curves_per_minute() {
        let ticks: Vec<Tick> = (0..=125)
            .map(|t| Tick {
                net_worth: t * 2,
                last_hits: t / 5,
                ..tick(t)
            })
            .collect();
        let s = build_series(&ticks, &[]);
        let c = curves(&s);
        assert_eq!(c.nw_per_min, vec![0, 120, 240]);
        assert_eq!(c.lh_per_min, vec![0, 12, 24]);
    }
}
