//! Medians, percentiles and the benchmark views built from stored per-match aggregates.
//!
//! Median of an even count is the mean of the middle two. p25/p75 use nearest rank
//! (rank = ceil(p * n), 1-based). Gold and time medians round to integers; LH and
//! count medians round to 1 decimal.

use crate::constants::{table, HeroRef};
use crate::derive::round1_f64;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Minimum games before a benchmark or median is shown.
pub const REQUIRED: usize = 3;

pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

pub fn percentile(values: &[f64], p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let rank = ((p * v.len() as f64).ceil() as usize).clamp(1, v.len());
    Some(v[rank - 1])
}

fn median_i(values: &[f64]) -> Option<i32> {
    median(values).map(|m| m.round() as i32)
}

fn median_1(values: &[f64]) -> Option<f64> {
    median(values).map(round1_f64)
}

/// The per-match aggregate row benchmarks are computed from (complete matches only).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AggRow {
    pub match_id: i64,
    pub hero_id: i32,
    pub hero_name: String,
    /// RFC 3339, passed through to Trends points.
    pub started_at: String,
    pub duration_s: i32,
    pub kills: i32,
    pub deaths: i32,
    pub assists: i32,
    pub last_hits: i32,
    pub lh10: Option<i32>,
    pub gpm: i32,
    pub nw_at_20: Option<i32>,
    pub deaths_laning: i32,
    pub deaths_mid: i32,
    pub deaths_late: i32,
}

fn col(rows: &[AggRow], f: impl Fn(&AggRow) -> Option<i32>) -> Vec<f64> {
    rows.iter().filter_map(f).map(f64::from).collect()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MatchBenchmark {
    pub games: usize,
    pub required: usize,
    pub kills_median: Option<f64>,
    pub deaths_median: Option<f64>,
    pub assists_median: Option<f64>,
    pub lh10_median: Option<f64>,
    pub gpm_median: Option<f64>,
    pub nw_at_20_p25: Option<i32>,
    pub nw_at_20_median: Option<i32>,
    pub nw_at_20_p75: Option<i32>,
}

/// Stat-tile medians from your other complete matches on the hero.
pub fn match_benchmark(others: &[AggRow]) -> MatchBenchmark {
    let mut b = MatchBenchmark {
        games: others.len(),
        required: REQUIRED,
        ..Default::default()
    };
    if others.len() < REQUIRED {
        return b;
    }
    b.kills_median = median_1(&col(others, |r| Some(r.kills)));
    b.deaths_median = median_1(&col(others, |r| Some(r.deaths)));
    b.assists_median = median_1(&col(others, |r| Some(r.assists)));
    b.lh10_median = median_1(&col(others, |r| r.lh10));
    b.gpm_median = median_i(&col(others, |r| Some(r.gpm))).map(f64::from);
    let nw = col(others, |r| r.nw_at_20);
    b.nw_at_20_p25 = percentile(&nw, 0.25).map(|v| v.round() as i32);
    b.nw_at_20_median = median_i(&nw);
    b.nw_at_20_p75 = percentile(&nw, 0.75).map(|v| v.round() as i32);
    b
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub nw_p25: Vec<Option<i32>>,
    pub nw_median: Vec<Option<i32>>,
    pub nw_p75: Vec<Option<i32>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CurveBenchmark {
    pub hero_id: i32,
    pub games: usize,
    pub required: usize,
    pub band: Option<Band>,
    pub lh_per_min_median: Option<f64>,
    pub lh10_median: Option<f64>,
}

/// Net-worth band per game minute from past curves (each `nw_per_min`). A minute is
/// null when fewer than 3 past matches lasted that long; trailing nulls are trimmed.
pub fn curve_benchmark(hero_id: i32, rows: &[AggRow], nw_curves: &[Vec<i32>]) -> CurveBenchmark {
    let mut b = CurveBenchmark {
        hero_id,
        games: rows.len(),
        required: REQUIRED,
        ..Default::default()
    };
    if rows.len() < REQUIRED {
        return b;
    }
    let max_len = nw_curves.iter().map(Vec::len).max().unwrap_or(0);
    let mut band = Band::default();
    for m in 0..max_len {
        let vals: Vec<f64> = nw_curves
            .iter()
            .filter_map(|c| c.get(m))
            .map(|v| f64::from(*v))
            .collect();
        if vals.len() >= REQUIRED {
            band.nw_p25
                .push(percentile(&vals, 0.25).map(|v| v.round() as i32));
            band.nw_median.push(median_i(&vals));
            band.nw_p75
                .push(percentile(&vals, 0.75).map(|v| v.round() as i32));
        } else {
            band.nw_p25.push(None);
            band.nw_median.push(None);
            band.nw_p75.push(None);
        }
    }
    while band.nw_median.last().is_some_and(Option::is_none) {
        band.nw_p25.pop();
        band.nw_median.pop();
        band.nw_p75.pop();
    }
    b.band = Some(band);
    let rates: Vec<f64> = rows
        .iter()
        .filter(|r| r.duration_s > 0)
        .map(|r| f64::from(r.last_hits) * 60.0 / f64::from(r.duration_s))
        .collect();
    b.lh_per_min_median = median_1(&rates);
    b.lh10_median = median_1(&col(rows, |r| r.lh10));
    b
}

/// Item -> (median first-purchase time, games) from (item, t) rows.
pub fn item_medians(rows: &[(String, i32)]) -> BTreeMap<String, (i32, usize)> {
    let mut by_item: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for (item, t) in rows {
        by_item
            .entry(item.as_str())
            .or_default()
            .push(f64::from(*t));
    }
    by_item
        .into_iter()
        .filter_map(|(k, v)| median_i(&v).map(|m| (k.to_string(), (m, v.len()))))
        .collect()
}

/// Everything the moments detector needs from your past games on this hero.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BenchContext {
    pub games: usize,
    pub lh10_median: Option<f64>,
    /// item -> (median_t, games)
    pub item_medians: BTreeMap<String, (i32, usize)>,
}

pub fn context(rows: &[AggRow], item_rows: &[(String, i32)]) -> BenchContext {
    BenchContext {
        games: rows.len(),
        lh10_median: median_1(&col(rows, |r| r.lh10)),
        item_medians: item_medians(item_rows),
    }
}

// ------------------------------------------------------------------ benchmark table

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Phases {
    pub laning: f64,
    pub mid: f64,
    pub late: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkRow {
    pub hero: Option<HeroRef>,
    pub games: usize,
    pub enough: bool,
    pub lh10_median: Option<f64>,
    pub gpm_median: Option<f64>,
    pub deaths_median: Option<f64>,
    pub deaths_by_phase: Option<Phases>,
}

pub fn benchmark_row(hero: Option<HeroRef>, rows: &[AggRow]) -> BenchmarkRow {
    let enough = rows.len() >= REQUIRED;
    let m = |f: &dyn Fn(&AggRow) -> Option<i32>| {
        if enough {
            median_1(&col(rows, f))
        } else {
            None
        }
    };
    BenchmarkRow {
        hero,
        games: rows.len(),
        enough,
        lh10_median: m(&|r| r.lh10),
        gpm_median: if enough {
            median_i(&col(rows, |r| Some(r.gpm))).map(f64::from)
        } else {
            None
        },
        deaths_median: m(&|r| Some(r.deaths)),
        deaths_by_phase: if enough {
            Some(Phases {
                laning: median_1(&col(rows, |r| Some(r.deaths_laning))).unwrap_or(0.0),
                mid: median_1(&col(rows, |r| Some(r.deaths_mid))).unwrap_or(0.0),
                late: median_1(&col(rows, |r| Some(r.deaths_late))).unwrap_or(0.0),
            })
        } else {
            None
        },
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkTable {
    pub required: usize,
    pub overall: BenchmarkRow,
    pub heroes: Vec<BenchmarkRow>,
}

/// Overall row plus one row per hero, most played first (ties by display name).
pub fn benchmark_table(rows: &[AggRow]) -> BenchmarkTable {
    let mut by_hero: HashMap<i32, Vec<AggRow>> = HashMap::new();
    for r in rows {
        by_hero.entry(r.hero_id).or_default().push(r.clone());
    }
    let mut heroes: Vec<BenchmarkRow> = by_hero
        .into_iter()
        .map(|(id, rs)| {
            let name = rs.first().map(|r| r.hero_name.clone()).unwrap_or_default();
            benchmark_row(Some(table().hero_ref(id, &name)), &rs)
        })
        .collect();
    heroes.sort_by(|a, b| {
        b.games.cmp(&a.games).then_with(|| {
            let an = a
                .hero
                .as_ref()
                .map(|h| h.display_name.as_str())
                .unwrap_or("");
            let bn = b
                .hero
                .as_ref()
                .map(|h| h.display_name.as_str())
                .unwrap_or("");
            an.cmp(bn)
        })
    });
    BenchmarkTable {
        required: REQUIRED,
        overall: benchmark_row(None, rows),
        heroes,
    }
}

// ------------------------------------------------------------------ trends

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrendPoint {
    pub match_id: i64,
    pub started_at: String,
    pub lh10: Option<i32>,
    pub gpm: i32,
    pub deaths: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrendMedians {
    pub lh10: Option<f64>,
    pub gpm: Option<f64>,
    pub deaths: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemTimingPoint {
    pub match_id: i64,
    pub t: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemTrend {
    pub name: String,
    pub display_name: String,
    pub games: usize,
    pub median_t: i32,
    pub last5: Vec<ItemTimingPoint>,
    pub trend_s: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trends {
    pub hero_id: Option<i32>,
    pub last: usize,
    pub games: usize,
    pub required: usize,
    pub enough: bool,
    pub points: Vec<TrendPoint>,
    pub medians: TrendMedians,
    pub items: Vec<ItemTrend>,
}

pub const TREND_TOP_ITEMS: usize = 6;

/// `rows_newest_first`: all complete matches in scope, newest first.
/// `item_rows`: (match_id, item, t) first purchases for those matches.
pub fn trends(
    hero_id: Option<i32>,
    last: usize,
    rows_newest_first: &[AggRow],
    item_rows: &[(i64, String, i32)],
) -> Trends {
    let mut selected: Vec<&AggRow> = rows_newest_first.iter().take(last).collect();
    selected.reverse();
    let enough = selected.len() >= REQUIRED;
    let sel_rows: Vec<AggRow> = selected.iter().map(|r| (*r).clone()).collect();
    let medians = TrendMedians {
        lh10: if enough {
            median_1(&col(&sel_rows, |r| r.lh10))
        } else {
            None
        },
        gpm: if enough {
            median_i(&col(&sel_rows, |r| Some(r.gpm))).map(f64::from)
        } else {
            None
        },
        deaths: if enough {
            median_1(&col(&sel_rows, |r| Some(r.deaths)))
        } else {
            None
        },
    };
    // Position of each selected match in time order (oldest = 0).
    let order: HashMap<i64, usize> = selected
        .iter()
        .enumerate()
        .map(|(i, r)| (r.match_id, i))
        .collect();
    let mut by_item: BTreeMap<&str, Vec<(usize, i64, i32)>> = BTreeMap::new();
    for (mid, item, t) in item_rows {
        if let Some(pos) = order.get(mid) {
            if table().is_timing_item(item) {
                by_item
                    .entry(item.as_str())
                    .or_default()
                    .push((*pos, *mid, *t));
            }
        }
    }
    let mut items: Vec<ItemTrend> = by_item
        .into_iter()
        .filter_map(|(name, mut v)| {
            v.sort_by_key(|e| e.0);
            let all: Vec<f64> = v.iter().map(|e| f64::from(e.2)).collect();
            let median_t = median_i(&all)?;
            let last5: Vec<ItemTimingPoint> = v
                .iter()
                .skip(v.len().saturating_sub(5))
                .map(|e| ItemTimingPoint {
                    match_id: e.1,
                    t: e.2,
                })
                .collect();
            let l5: Vec<f64> = last5.iter().map(|p| f64::from(p.t)).collect();
            let trend_s = if v.len() >= REQUIRED {
                median_i(&l5).map(|m| m - median_t)
            } else {
                None
            };
            Some(ItemTrend {
                name: name.to_string(),
                display_name: table().item_display_name(name),
                games: v.len(),
                median_t,
                last5,
                trend_s,
            })
        })
        .collect();
    items.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then_with(|| a.median_t.cmp(&b.median_t))
    });
    items.truncate(TREND_TOP_ITEMS);
    Trends {
        hero_id,
        last,
        games: rows_newest_first.len(),
        required: REQUIRED,
        enough,
        points: selected
            .iter()
            .map(|r| TrendPoint {
                match_id: r.match_id,
                started_at: r.started_at.clone(),
                lh10: r.lh10,
                gpm: r.gpm,
                deaths: r.deaths,
            })
            .collect(),
        medians,
        items,
    }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    fn row(id: i64, lh10: i32, gpm: i32, deaths: i32, nw20: i32) -> AggRow {
        AggRow {
            match_id: id,
            hero_id: 11,
            hero_name: "npc_dota_hero_nevermore".into(),
            started_at: format!("2026-11-{:02}T20:00:00Z", id),
            duration_s: 2400,
            kills: 5,
            deaths,
            assists: 7,
            last_hits: 240,
            lh10: Some(lh10),
            gpm,
            nw_at_20: Some(nw20),
            deaths_laning: 1,
            deaths_mid: deaths - 1,
            deaths_late: 0,
        }
    }

    #[test]
    fn median_even_and_odd() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
        assert_eq!(median(&[]), None);
    }

    #[test]
    fn percentile_nearest_rank() {
        let v = [10.0, 20.0, 30.0, 40.0];
        assert_eq!(percentile(&v, 0.25), Some(10.0));
        assert_eq!(percentile(&v, 0.75), Some(30.0));
        assert_eq!(percentile(&[5.0], 0.75), Some(5.0));
    }

    #[test]
    fn match_benchmark_needs_three_games() {
        let two = vec![row(1, 40, 500, 5, 12000), row(2, 50, 520, 4, 13000)];
        let b = match_benchmark(&two);
        assert_eq!(b.games, 2);
        assert_eq!(b.lh10_median, None);
        let three = vec![
            row(1, 40, 500, 5, 12000),
            row(2, 50, 520, 4, 13000),
            row(3, 45, 541, 6, 15000),
        ];
        let b = match_benchmark(&three);
        assert_eq!(b.lh10_median, Some(45.0));
        assert_eq!(b.gpm_median, Some(520.0));
        assert_eq!(b.nw_at_20_p25, Some(12000));
        assert_eq!(b.nw_at_20_median, Some(13000));
        assert_eq!(b.nw_at_20_p75, Some(15000));
    }

    #[test]
    fn curve_band_drops_minutes_with_few_games() {
        let rows = vec![
            row(1, 40, 500, 5, 0),
            row(2, 50, 520, 4, 0),
            row(3, 45, 541, 6, 0),
        ];
        let curves = vec![
            vec![600, 1000, 1500],
            vec![600, 1100],
            vec![600, 1200, 1600, 9000],
        ];
        let b = curve_benchmark(11, &rows, &curves);
        let band = b.band.unwrap_or_default();
        assert_eq!(band.nw_median, vec![Some(600), Some(1100)]);
        assert_eq!(b.lh_per_min_median, Some(6.0));
    }

    #[test]
    fn item_medians_and_trends() {
        let rows: Vec<AggRow> = (1..=4)
            .rev()
            .map(|i| row(i, 40 + i as i32, 500, 5, 0))
            .collect();
        let items: Vec<(i64, String, i32)> = (1..=4)
            .map(|i| (i, "item_black_king_bar".to_string(), 1500 - (i as i32) * 60))
            .chain(std::iter::once((1, "item_tango".to_string(), -80)))
            .collect();
        let t = trends(Some(11), 20, &rows, &items);
        assert!(t.enough);
        assert_eq!(t.points.first().map(|p| p.match_id), Some(1));
        assert_eq!(t.items.len(), 1);
        let bkb = &t.items[0];
        assert_eq!(bkb.games, 4);
        assert_eq!(bkb.median_t, 1350);
        assert_eq!(bkb.trend_s, Some(0));
        let m = item_medians(&[("a".into(), 10), ("a".into(), 20)]);
        assert_eq!(m.get("a"), Some(&(15, 2)));
    }

    #[test]
    fn benchmark_table_rows() {
        let mut rows = vec![
            row(1, 40, 500, 5, 0),
            row(2, 50, 520, 4, 0),
            row(3, 45, 541, 6, 0),
        ];
        let mut axe = row(4, 30, 400, 9, 0);
        axe.hero_id = 2;
        axe.hero_name = "npc_dota_hero_axe".into();
        rows.push(axe);
        let t = benchmark_table(&rows);
        assert_eq!(t.overall.games, 4);
        assert!(t.overall.enough);
        assert_eq!(t.heroes.len(), 2);
        assert_eq!(t.heroes[0].games, 3);
        assert!(!t.heroes[1].enough);
        assert_eq!(t.heroes[1].deaths_by_phase, None);
    }
}
