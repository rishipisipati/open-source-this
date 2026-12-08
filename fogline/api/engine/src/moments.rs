//! Moments detector, implemented exactly per handoff/arch/moments.md.
//!
//! `detect` is one pure function used live (re-run over the in-memory series after each
//! new second, `live = true`) and at finalization (`live = false`, result stored).
//! Same input, same output. The moment key is `(kind, start_t)`.

use crate::bench::BenchContext;
use crate::constants::table;
use crate::derive::{round1_f64, Death, Purchase, Series, LANING_END_S};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// False gaps of this many seconds or fewer are bridged inside a run (packet jitter).
pub const BRIDGE_S: usize = 2;
/// Farm-stall baseline length.
pub const FARM_BASELINE_S: i32 = 600;
/// Farm-stall firing seconds closer than this merge into one moment.
pub const FARM_MERGE_S: i32 = 30;
pub const SAMPLE_STEP_S: i32 = 30;

// ------------------------------------------------------------------ thresholds

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Thresholds {
    pub unspent_gold_amount: i32,
    pub unspent_gold_seconds: i32,
    pub farm_stall_pct: i32,
    pub farm_stall_window_s: i32,
    pub late_game_from_s: i32,
    pub tp_missing_seconds: i32,
    pub death_streak_count: i32,
    pub death_streak_window_s: i32,
    pub item_timing_delta_s: i32,
    pub lh10_delta: i32,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            unspent_gold_amount: 2000,
            unspent_gold_seconds: 60,
            farm_stall_pct: 50,
            farm_stall_window_s: 180,
            late_game_from_s: 1800,
            tp_missing_seconds: 90,
            death_streak_count: 3,
            death_streak_window_s: 300,
            item_timing_delta_s: 120,
            lh10_delta: 8,
        }
    }
}

/// (field, min, max) in the order the Setup form shows them.
pub const LIMITS: [(&str, i32, i32); 10] = [
    ("unspent_gold_amount", 500, 6000),
    ("unspent_gold_seconds", 10, 600),
    ("farm_stall_pct", 10, 90),
    ("farm_stall_window_s", 60, 600),
    ("late_game_from_s", 600, 3600),
    ("tp_missing_seconds", 30, 600),
    ("death_streak_count", 2, 10),
    ("death_streak_window_s", 60, 900),
    ("item_timing_delta_s", 30, 600),
    ("lh10_delta", 1, 50),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

impl Thresholds {
    /// Stored JSON may be partial or stale: missing or invalid keys fall back to defaults.
    pub fn from_stored(v: &Value) -> Thresholds {
        let d = Thresholds::default();
        let Ok(Value::Object(dm)) = serde_json::to_value(d) else {
            return d;
        };
        let mut merged = dm;
        if let Value::Object(m) = v {
            for (field, min, max) in LIMITS {
                if let Some(x) = m.get(field).and_then(Value::as_i64) {
                    if x >= i64::from(min) && x <= i64::from(max) {
                        merged.insert(field.to_string(), json!(x));
                    }
                }
            }
        }
        serde_json::from_value(Value::Object(merged)).unwrap_or(d)
    }

    /// Strict validation of a PUT body: every field required, integers in range, no
    /// unknown keys. Returns one error per offending field.
    pub fn validate_input(v: &Value) -> Result<Thresholds, Vec<FieldError>> {
        let Value::Object(m) = v else {
            return Err(vec![FieldError {
                field: "body".into(),
                message: "Send a JSON object with all ten fields.".into(),
            }]);
        };
        let mut errors = Vec::new();
        for key in m.keys() {
            if !LIMITS.iter().any(|(f, _, _)| f == key) {
                errors.push(FieldError {
                    field: key.clone(),
                    message: "Unknown field.".into(),
                });
            }
        }
        let mut out = serde_json::Map::new();
        for (field, min, max) in LIMITS {
            let msg = format!(
                "Enter a number from {} to {}.",
                thousands(i64::from(min)),
                thousands(i64::from(max))
            );
            match m.get(field).and_then(Value::as_i64) {
                Some(x) if x >= i64::from(min) && x <= i64::from(max) => {
                    out.insert(field.to_string(), json!(x));
                }
                _ => errors.push(FieldError {
                    field: field.to_string(),
                    message: msg,
                }),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        serde_json::from_value(Value::Object(out)).map_err(|e| {
            vec![FieldError {
                field: "body".into(),
                message: e.to_string(),
            }]
        })
    }
}

// ------------------------------------------------------------------ moment model

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    UnspentGold,
    FarmStall,
    DeathNoBuyback,
    NoTp,
    DeathStreak,
    ItemTiming,
    Lh10,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::UnspentGold => "unspent_gold",
            Kind::FarmStall => "farm_stall",
            Kind::DeathNoBuyback => "death_no_buyback",
            Kind::NoTp => "no_tp",
            Kind::DeathStreak => "death_streak",
            Kind::ItemTiming => "item_timing",
            Kind::Lh10 => "lh10",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        serde_json::from_value(Value::String(s.to_string())).ok()
    }

    pub fn severity(self) -> Severity {
        match self {
            Kind::UnspentGold | Kind::FarmStall | Kind::NoTp => Severity::Warn,
            Kind::DeathNoBuyback | Kind::DeathStreak => Severity::Bad,
            Kind::ItemTiming | Kind::Lh10 => Severity::Info,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Warn,
    Bad,
    Info,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Warn => "warn",
            Severity::Bad => "bad",
            Severity::Info => "info",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    pub value: f64,
    pub unit: String,
}

fn measure(value: f64, unit: &str) -> Measure {
    Measure {
        value,
        unit: unit.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub t: i32,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub id: Option<i64>,
    pub kind: Kind,
    pub severity: Severity,
    pub title: String,
    pub rule: String,
    pub start_t: i32,
    pub end_t: i32,
    pub open: bool,
    pub actual: Measure,
    pub threshold: Measure,
    pub evidence: Value,
    pub samples: Vec<Sample>,
}

impl Moment {
    pub fn key(&self) -> (Kind, i32) {
        (self.kind, self.start_t)
    }
}

pub struct Input<'a> {
    pub series: &'a Series,
    pub deaths: &'a [Death],
    pub purchases: &'a [Purchase],
    pub thresholds: &'a Thresholds,
    pub bench: &'a BenchContext,
    /// Live detection marks spans that reach the newest second as `open`.
    pub live: bool,
}

/// Runs every rule. Output is sorted by `(start_t, kind)` with unique keys.
pub fn detect(inp: &Input) -> Vec<Moment> {
    let mut out = Vec::new();
    if inp.series.is_empty() {
        return out;
    }
    unspent_gold(inp, &mut out);
    farm_stall(inp, &mut out);
    death_no_buyback(inp, &mut out);
    no_tp(inp, &mut out);
    death_streak(inp, &mut out);
    item_timing(inp, &mut out);
    lh10(inp, &mut out);
    let dur = inp.series.duration;
    for m in out.iter_mut() {
        m.open = inp.live && m.end_t >= dur;
    }
    out.sort_by(|a, b| a.start_t.cmp(&b.start_t).then(a.kind.cmp(&b.kind)));
    out.dedup_by(|b, a| a.key() == b.key());
    out
}

#[allow(clippy::too_many_arguments)]
fn new_moment(
    kind: Kind,
    title: String,
    rule: String,
    span: (i32, i32),
    actual: Measure,
    threshold: Measure,
    evidence: Value,
    samples: Vec<Sample>,
) -> Moment {
    Moment {
        id: None,
        kind,
        severity: kind.severity(),
        title,
        rule,
        start_t: span.0,
        end_t: span.1.max(span.0),
        open: false,
        actual,
        threshold,
        evidence,
        samples,
    }
}

/// Maximal runs where `cond` holds, from index `from`, bridging false gaps <= 2 s.
/// Returns inclusive (start, end) index pairs.
pub fn runs(cond: &[bool], from: usize) -> Vec<(usize, usize)> {
    let mut raw: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in cond.iter().enumerate().skip(from) {
        match (c, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                raw.push((s, i - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        raw.push((s, cond.len() - 1));
    }
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for r in raw {
        match merged.last_mut() {
            Some(last) if r.0 - last.1 - 1 <= BRIDGE_S => last.1 = r.1,
            _ => merged.push(r),
        }
    }
    merged
}

/// Samples of `f` every 30 s from `start` to `end` (end always included).
fn samples(start: i32, end: i32, f: impl Fn(i32) -> f64) -> Vec<Sample> {
    let mut v = Vec::new();
    let mut t = start;
    while t < end {
        v.push(Sample { t, value: f(t) });
        t += SAMPLE_STEP_S;
    }
    v.push(Sample {
        t: end,
        value: f(end),
    });
    v
}

// ------------------------------------------------------------------ 1. unspent_gold

fn unspent_gold(inp: &Input, out: &mut Vec<Moment>) {
    let s = inp.series;
    let th = inp.thresholds;
    let cond: Vec<bool> = (0..s.len())
        .map(|i| s.alive[i] && s.gold[i] > th.unspent_gold_amount)
        .collect();
    for (a, b) in runs(&cond, 0) {
        let dur = (b - a) as i32;
        if dur < th.unspent_gold_seconds {
            continue;
        }
        let peak = s.gold[a..=b].iter().copied().max().unwrap_or(0);
        let mean = s.gold[a..=b].iter().map(|g| f64::from(*g)).sum::<f64>() / (b - a + 1) as f64;
        out.push(new_moment(
            Kind::UnspentGold,
            "Unspent gold".into(),
            format!(
                "Gold above {} while alive for more than {}s",
                thousands(i64::from(th.unspent_gold_amount)),
                th.unspent_gold_seconds
            ),
            (a as i32, b as i32),
            measure(f64::from(peak), "gold"),
            measure(f64::from(th.unspent_gold_amount), "gold"),
            json!({ "duration_s": dur, "peak_gold": peak, "mean_gold": mean.round() as i64 }),
            samples(a as i32, b as i32, |t| f64::from(s.gold[s.idx(t)])),
        ));
    }
}

// ------------------------------------------------------------------ 2. farm_stall

fn farm_stall(inp: &Input, out: &mut Vec<Moment>) {
    let s = inp.series;
    let th = inp.thresholds;
    let w = th.farm_stall_window_s;
    if w <= 0 {
        return;
    }
    let lh = |t: i32| f64::from(s.last_hits[s.idx(t)]);
    let rate = |t: i32| (lh(t) - lh((t - w).max(0))) * 60.0 / f64::from(w);
    // dead_prefix[i] = dead seconds in [0, i)
    let mut dead_prefix = vec![0i32; s.len() + 1];
    for i in 0..s.len() {
        dead_prefix[i + 1] = dead_prefix[i] + i32::from(!s.alive[i]);
    }
    let pct = f64::from(th.farm_stall_pct) / 100.0;
    // (t, rate, base, dead)
    let mut firing: Vec<(i32, f64, f64, i32)> = Vec::new();
    for t in LANING_END_S..=s.duration {
        if t - w < 300 {
            continue;
        }
        let r = rate(t);
        let base_len = FARM_BASELINE_S.min(t - w);
        let base = (lh(t - w) - lh((t - w - FARM_BASELINE_S).max(0))) * 60.0 / f64::from(base_len);
        // dead seconds in (t - W, t]
        let dead = dead_prefix[(t + 1) as usize] - dead_prefix[(t - w + 1) as usize];
        if r < pct * base && base >= 2.0 && dead <= 60 {
            firing.push((t, r, base, dead));
        }
    }
    let mut groups: Vec<Vec<(i32, f64, f64, i32)>> = Vec::new();
    for f in firing {
        match groups.last_mut() {
            Some(g) if g.last().is_some_and(|l| f.0 - l.0 < FARM_MERGE_S) => g.push(f),
            _ => groups.push(vec![f]),
        }
    }
    for g in groups {
        let (Some(first), Some(last)) = (g.first(), g.last()) else {
            continue;
        };
        let worst = g
            .iter()
            .fold(first, |acc, x| if x.1 < acc.1 { x } else { acc });
        let span = (first.0 - w, last.0);
        out.push(new_moment(
            Kind::FarmStall,
            "Farm stall".into(),
            format!(
                "LH/min over {} below {}% of your rolling rate",
                words_duration(w),
                th.farm_stall_pct
            ),
            span,
            measure(round1_f64(worst.1), "LH/min"),
            measure(round1_f64(pct * worst.2), "LH/min"),
            json!({
                "window_s": w,
                "window_lh": (lh(worst.0) - lh(worst.0 - w)) as i64,
                "rolling_lh_per_min": round1_f64(worst.2),
                "pct": th.farm_stall_pct,
                "dead_s": worst.3,
                "worst_t": worst.0,
            }),
            samples(span.0, span.1, |t| round1_f64(rate(t))),
        ));
    }
}

// ------------------------------------------------------------------ 3. death_no_buyback

fn death_no_buyback(inp: &Input, out: &mut Vec<Moment>) {
    let s = inp.series;
    let th = inp.thresholds;
    for d in inp.deaths.iter().filter(|d| d.t >= th.late_game_from_s) {
        let i = s.idx(d.t);
        let (cd, cost, gold) = (s.buyback_cooldown[i], s.buyback_cost[i], s.gold[i]);
        let available = cd == 0 && gold >= cost;
        if available || d.buyback_t.is_some() {
            continue;
        }
        let reason = match (cd > 0, gold < cost) {
            (true, true) => "both",
            (true, false) => "cooldown",
            _ => "gold",
        };
        out.push(new_moment(
            Kind::DeathNoBuyback,
            "Died without buyback".into(),
            format!(
                "Died after {} without buyback available",
                clock(th.late_game_from_s)
            ),
            (d.t, d.respawn_t.unwrap_or(s.duration)),
            measure(f64::from(gold), "gold"),
            measure(f64::from(cost), "gold"),
            json!({
                "reason": reason,
                "cooldown_s": cd,
                "buyback_cost": cost,
                "gold": gold,
                "gold_lost": d.gold_lost,
                "respawn_s": s.respawn_seconds[i],
            }),
            Vec::new(),
        ));
    }
}

// ------------------------------------------------------------------ 4. no_tp

fn no_tp(inp: &Input, out: &mut Vec<Moment>) {
    let s = inp.series;
    let th = inp.thresholds;
    if !s.inventory_known || s.duration < LANING_END_S {
        return;
    }
    let tp_cost = table().tp_cost();
    let cond: Vec<bool> = (0..s.len())
        .map(|i| i as i32 >= LANING_END_S && !s.has_tp[i])
        .collect();
    for (a, b) in runs(&cond, LANING_END_S as usize) {
        let dur = (b - a) as i32;
        if dur < th.tp_missing_seconds {
            continue;
        }
        let max_g = s.gold[a..=b].iter().copied().max().unwrap_or(0);
        let min_g = s.gold[a..=b].iter().copied().min().unwrap_or(0);
        if max_g < tp_cost {
            continue;
        }
        out.push(new_moment(
            Kind::NoTp,
            "No TP scroll".into(),
            format!(
                "No TP scroll for more than {}s after 10:00",
                th.tp_missing_seconds
            ),
            (a as i32, b as i32),
            measure(f64::from(dur), "s"),
            measure(f64::from(th.tp_missing_seconds), "s"),
            json!({ "duration_s": dur, "min_gold": min_g, "max_gold": max_g, "tp_cost": tp_cost }),
            samples(a as i32, b as i32, |t| f64::from(s.gold[s.idx(t)])),
        ));
    }
}

// ------------------------------------------------------------------ 5. death_streak

fn death_streak(inp: &Input, out: &mut Vec<Moment>) {
    let s = inp.series;
    let th = inp.thresholds;
    let mut chains: Vec<Vec<&Death>> = Vec::new();
    for d in inp.deaths.iter().filter(|d| d.t >= 0) {
        let extends = chains.last().and_then(|c| c.last()).is_some_and(|prev| {
            d.t - prev.t <= th.death_streak_window_s
                && s.kills[s.idx(d.t)] <= s.kills[s.idx(prev.t)]
        });
        match chains.last_mut() {
            Some(c) if extends => c.push(d),
            _ => chains.push(vec![d]),
        }
    }
    for c in chains
        .into_iter()
        .filter(|c| c.len() as i32 >= th.death_streak_count)
    {
        let (Some(first), Some(last)) = (c.first(), c.last()) else {
            continue;
        };
        let total: i32 = c.iter().map(|d| d.gold_lost).sum();
        out.push(new_moment(
            Kind::DeathStreak,
            "Death streak".into(),
            format!(
                "{} or more deaths, each within {} of the last, with no kills between",
                th.death_streak_count,
                words_duration(th.death_streak_window_s)
            ),
            (first.t, last.t),
            measure(c.len() as f64, "deaths"),
            measure(f64::from(th.death_streak_count), "deaths"),
            json!({
                "deaths": c.iter().map(|d| json!({ "t": d.t, "gold_lost": d.gold_lost })).collect::<Vec<_>>(),
                "gold_lost_total": total,
                "span_s": last.t - first.t,
            }),
            Vec::new(),
        ));
    }
}

// ------------------------------------------------------------------ 6. item_timing

fn item_timing(inp: &Input, out: &mut Vec<Moment>) {
    let th = inp.thresholds;
    if inp.bench.games < crate::bench::REQUIRED {
        return;
    }
    let tbl = table();
    for p in inp.purchases.iter().filter(|p| tbl.is_timing_item(&p.name)) {
        let Some((median_t, games)) = inp.bench.item_medians.get(&p.name) else {
            continue;
        };
        if *games < crate::bench::REQUIRED {
            continue;
        }
        let delta = p.t - median_t;
        if delta.abs() < th.item_timing_delta_s {
            continue;
        }
        let name = tbl.item_display_name(&p.name);
        out.push(new_moment(
            Kind::ItemTiming,
            format!("{name} {}", if delta > 0 { "late" } else { "early" }),
            format!(
                "First purchase at least {} away from your median on this hero",
                words_duration(th.item_timing_delta_s)
            ),
            (p.t.min(*median_t), p.t.max(*median_t)),
            measure(f64::from(delta), "s"),
            measure(f64::from(th.item_timing_delta_s), "s"),
            json!({
                "item": p.name,
                "display_name": name,
                "t": p.t,
                "median_t": median_t,
                "delta_s": delta,
                "games": games,
            }),
            Vec::new(),
        ));
    }
}

// ------------------------------------------------------------------ 7. lh10

fn lh10(inp: &Input, out: &mut Vec<Moment>) {
    let s = inp.series;
    let th = inp.thresholds;
    if s.duration < LANING_END_S || inp.bench.games < crate::bench::REQUIRED {
        return;
    }
    let Some(median) = inp.bench.lh10_median else {
        return;
    };
    let lh10 = s.last_hits[LANING_END_S as usize];
    let delta = round1_f64(f64::from(lh10) - median);
    if delta.abs() < f64::from(th.lh10_delta) {
        return;
    }
    let mut samples = Vec::new();
    for t in (0..=LANING_END_S).step_by(60) {
        samples.push(Sample {
            t,
            value: f64::from(s.last_hits[t as usize]),
        });
    }
    out.push(new_moment(
        Kind::Lh10,
        format!(
            "LH@10 {} your median",
            if delta < 0.0 { "below" } else { "above" }
        ),
        format!(
            "Last hits at 10:00 at least {} away from your median",
            th.lh10_delta
        ),
        (0, LANING_END_S),
        measure(delta, "LH"),
        measure(f64::from(th.lh10_delta), "LH"),
        json!({ "lh10": lh10, "median": median, "delta": delta, "games": inp.bench.games }),
        samples,
    ));
}

// ------------------------------------------------------------------ formatting

/// 2000 -> "2,000".
pub fn thousands(v: i64) -> String {
    let s = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if v < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// 1800 -> "30:00".
pub fn clock(t: i32) -> String {
    format!("{}:{:02}", t / 60, (t % 60).abs())
}

/// 180 -> "3 min", 90 -> "90s".
pub fn words_duration(s: i32) -> String {
    if s % 60 == 0 {
        format!("{} min", s / 60)
    } else {
        format!("{s}s")
    }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::bench::BenchContext;
    use crate::derive::{build_series, deaths, Series};
    use crate::tick::{Inventory, Tick};
    use std::collections::BTreeMap;

    fn base_ticks(n: i32) -> Vec<Tick> {
        (0..=n)
            .map(|t| Tick {
                t,
                alive: true,
                level: 10,
                gold: 500,
                gold_unreliable: 300,
                buyback_cost: 1500,
                last_hits: t / 10, // 6 LH/min baseline
                ..Tick::default()
            })
            .collect()
    }

    fn tp_inv(has: bool) -> Inventory {
        let mut i = Inventory::default();
        if has {
            i.teleport = Some("item_tpscroll".into());
        }
        i
    }

    fn run(
        series: &Series,
        th: &Thresholds,
        bench: &BenchContext,
        purchases: &[Purchase],
    ) -> Vec<Moment> {
        let d = deaths(series);
        detect(&Input {
            series,
            deaths: &d,
            purchases,
            thresholds: th,
            bench,
            live: false,
        })
    }

    fn kinds(m: &[Moment], k: Kind) -> Vec<&Moment> {
        m.iter().filter(|x| x.kind == k).collect()
    }

    #[test]
    fn runs_bridge_short_gaps() {
        let c = [true, true, false, false, true, false, false, false, true];
        assert_eq!(runs(&c, 0), vec![(0, 4), (8, 8)]);
        assert_eq!(runs(&c, 1), vec![(1, 4), (8, 8)]);
    }

    #[test]
    fn unspent_gold_fires_and_respects_threshold() {
        let mut ticks = base_ticks(1200);
        for t in 300..=380 {
            ticks[t].gold = 2400;
        }
        ticks[340].gold = 1000; // 1 s dip is bridged
        for t in 500..=540 {
            ticks[t].gold = 3000; // only 40 s: no moment
        }
        let s = build_series(&ticks, &[(0, tp_inv(true))]);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        let u = kinds(&m, Kind::UnspentGold);
        assert_eq!(u.len(), 1);
        assert_eq!((u[0].start_t, u[0].end_t), (300, 380));
        assert_eq!(u[0].actual.value, 2400.0);
        assert_eq!(u[0].threshold.value, 2000.0);
        assert_eq!(u[0].evidence["duration_s"], 80);
        assert_eq!(u[0].samples.first().map(|x| x.t), Some(300));
        assert_eq!(u[0].samples.last().map(|x| x.t), Some(380));
        assert_eq!(u[0].severity, Severity::Warn);
    }

    #[test]
    fn unspent_gold_death_ends_run() {
        let mut ticks = base_ticks(1200);
        for t in 300..=430 {
            ticks[t].gold = 2400;
        }
        for t in 350..=360 {
            ticks[t].alive = false;
        }
        let s = build_series(&ticks, &[(0, tp_inv(true))]);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        let u = kinds(&m, Kind::UnspentGold);
        assert_eq!(u.len(), 1);
        assert_eq!((u[0].start_t, u[0].end_t), (361, 430));
    }

    #[test]
    fn farm_stall_detects_flat_last_hits() {
        let mut ticks = base_ticks(1500);
        // LH stops growing from 900 to 1100.
        let frozen = ticks[900].last_hits;
        for t in 900..=1100 {
            ticks[t].last_hits = frozen;
        }
        for t in 1101..=1500 {
            ticks[t].last_hits = frozen + (t as i32 - 1100) / 10;
        }
        let s = build_series(&ticks, &[(0, tp_inv(true))]);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        let f = kinds(&m, Kind::FarmStall);
        assert_eq!(f.len(), 1);
        let f = f[0];
        assert!(f.actual.value < f.threshold.value);
        assert_eq!(f.threshold.unit, "LH/min");
        assert_eq!(f.evidence["window_s"], 180);
        assert_eq!(f.evidence["rolling_lh_per_min"], 6.0);
        assert!(f.start_t >= 900 - 180 && f.end_t <= 1300);
    }

    #[test]
    fn farm_stall_skips_support_farm_and_deaths() {
        let mut ticks = base_ticks(1500);
        for (i, t) in ticks.iter_mut().enumerate() {
            t.last_hits = (i / 60) as i32; // 1 LH/min: below the 2.0 floor
        }
        let s = build_series(&ticks, &[(0, tp_inv(true))]);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        assert!(kinds(&m, Kind::FarmStall).is_empty());
    }

    #[test]
    fn death_no_buyback_late_only() {
        let mut ticks = base_ticks(2400);
        for t in 1000..1030 {
            ticks[t].alive = false; // early death: ignored
        }
        for t in 2000..2050 {
            ticks[t].alive = false;
            ticks[t].gold = 900; // below cost 1500
            ticks[t].respawn_seconds = 50;
        }
        for t in 2100..2240 {
            ticks[t].buyback_cooldown = 200; // still cooling down from an earlier buyback
        }
        for t in 2200..2240 {
            ticks[t].alive = false;
            ticks[t].gold = 5000;
        }
        let s = build_series(&ticks, &[(0, tp_inv(true))]);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        let d = kinds(&m, Kind::DeathNoBuyback);
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].start_t, d[0].end_t), (2000, 2050));
        assert_eq!(d[0].evidence["reason"], "gold");
        assert_eq!(d[0].actual.value, 900.0);
        assert_eq!(d[0].threshold.value, 1500.0);
        assert_eq!(d[1].evidence["reason"], "cooldown");
        assert_eq!(d[1].severity, Severity::Bad);
    }

    #[test]
    fn death_no_buyback_not_when_bought_back() {
        let mut ticks = base_ticks(2400);
        for t in 2000..2010 {
            ticks[t].alive = false;
            ticks[t].gold = 900;
        }
        for t in ticks.iter_mut().skip(2009) {
            t.buyback_cooldown = 480;
        }
        let s = build_series(&ticks, &[(0, tp_inv(true))]);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        assert!(kinds(&m, Kind::DeathNoBuyback).is_empty());
    }

    #[test]
    fn no_tp_needs_gold_and_duration() {
        let ticks = base_ticks(1500);
        let inv = vec![
            (0, tp_inv(true)),
            (700, tp_inv(false)),
            (900, tp_inv(true)),
            (1000, tp_inv(false)),
            (1050, tp_inv(true)),
        ];
        let s = build_series(&ticks, &inv);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        let n = kinds(&m, Kind::NoTp);
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].start_t, n[0].end_t), (700, 899));
        assert_eq!(n[0].actual.value, 199.0);
        assert_eq!(n[0].evidence["tp_cost"], 100);

        let mut poor = base_ticks(1500);
        for t in poor.iter_mut() {
            t.gold = 50;
        }
        let s = build_series(&poor, &inv);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        assert!(kinds(&m, Kind::NoTp).is_empty());
    }

    #[test]
    fn death_streak_breaks_on_kill() {
        let mut ticks = base_ticks(2000);
        let die = |ticks: &mut Vec<Tick>, at: usize| {
            for t in at..at + 20 {
                ticks[t].alive = false;
            }
        };
        die(&mut ticks, 100);
        die(&mut ticks, 300);
        die(&mut ticks, 550);
        die(&mut ticks, 1000); // > 300 s after: new chain
        die(&mut ticks, 1100);
        for t in 1050..=2000 {
            ticks[t].kills = 1; // kill between 1000 and 1100 deaths
        }
        die(&mut ticks, 1200);
        let s = build_series(&ticks, &[(0, tp_inv(true))]);
        let m = run(&s, &Thresholds::default(), &BenchContext::default(), &[]);
        let d = kinds(&m, Kind::DeathStreak);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].start_t, d[0].end_t), (100, 550));
        assert_eq!(d[0].actual.value, 3.0);
        assert_eq!(d[0].evidence["span_s"], 450);
    }

    fn bench_with(item: &str, median: i32, games: usize, lh10: Option<f64>) -> BenchContext {
        let mut items = BTreeMap::new();
        items.insert(item.to_string(), (median, games));
        BenchContext {
            games: 5,
            lh10_median: lh10,
            item_medians: items,
        }
    }

    #[test]
    fn item_timing_late_early_and_requirements() {
        let s = build_series(&base_ticks(2000), &[(0, tp_inv(true))]);
        let th = Thresholds::default();
        let late = [Purchase {
            t: 1500,
            name: "item_black_king_bar".into(),
        }];
        let m = run(
            &s,
            &th,
            &bench_with("item_black_king_bar", 1200, 4, None),
            &late,
        );
        let it = kinds(&m, Kind::ItemTiming);
        assert_eq!(it.len(), 1);
        assert_eq!(it[0].title, "Black King Bar late");
        assert_eq!((it[0].start_t, it[0].end_t), (1200, 1500));
        assert_eq!(it[0].actual.value, 300.0);

        let early = [Purchase {
            t: 1000,
            name: "item_black_king_bar".into(),
        }];
        let m = run(
            &s,
            &th,
            &bench_with("item_black_king_bar", 1200, 4, None),
            &early,
        );
        assert_eq!(kinds(&m, Kind::ItemTiming)[0].title, "Black King Bar early");

        // under 3 games for the item, or a consumable: nothing
        let m = run(
            &s,
            &th,
            &bench_with("item_black_king_bar", 1200, 2, None),
            &late,
        );
        assert!(kinds(&m, Kind::ItemTiming).is_empty());
        let tp = [Purchase {
            t: 1500,
            name: "item_tpscroll".into(),
        }];
        let m = run(&s, &th, &bench_with("item_tpscroll", 100, 9, None), &tp);
        assert!(kinds(&m, Kind::ItemTiming).is_empty());
    }

    #[test]
    fn lh10_vs_median() {
        let s = build_series(&base_ticks(2000), &[(0, tp_inv(true))]); // LH@10 = 60
        let th = Thresholds::default();
        let m = run(&s, &th, &bench_with("x", 0, 0, Some(70.0)), &[]);
        let l = kinds(&m, Kind::Lh10);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].title, "LH@10 below your median");
        assert_eq!(l[0].actual.value, -10.0);
        assert_eq!(l[0].samples.len(), 11);
        let m = run(&s, &th, &bench_with("x", 0, 0, Some(55.0)), &[]);
        assert!(kinds(&m, Kind::Lh10).is_empty());
        let few = BenchContext {
            games: 2,
            lh10_median: Some(90.0),
            item_medians: BTreeMap::new(),
        };
        assert!(kinds(&run(&s, &th, &few, &[]), Kind::Lh10).is_empty());
    }

    #[test]
    fn live_marks_open_spans() {
        let mut ticks = base_ticks(1000);
        for t in 900..=1000 {
            ticks[t].gold = 2500;
        }
        let s = build_series(&ticks, &[(0, tp_inv(true))]);
        let d = deaths(&s);
        let m = detect(&Input {
            series: &s,
            deaths: &d,
            purchases: &[],
            thresholds: &Thresholds::default(),
            bench: &BenchContext::default(),
            live: true,
        });
        let u = kinds(&m, Kind::UnspentGold);
        assert!(u[0].open);
    }

    #[test]
    fn thresholds_validation() {
        let ok = serde_json::to_value(Thresholds::default()).unwrap_or_default();
        assert_eq!(Thresholds::validate_input(&ok), Ok(Thresholds::default()));
        let bad = json!({ "unspent_gold_amount": 100, "extra": 1 });
        let errs = Thresholds::validate_input(&bad).err().unwrap_or_default();
        assert!(errs.iter().any(|e| e.field == "unspent_gold_amount"
            && e.message == "Enter a number from 500 to 6,000."));
        assert!(errs.iter().any(|e| e.field == "extra"));
        assert!(errs.iter().any(|e| e.field == "lh10_delta"));
        let partial = Thresholds::from_stored(&json!({ "lh10_delta": 12, "farm_stall_pct": 999 }));
        assert_eq!(partial.lh10_delta, 12);
        assert_eq!(partial.farm_stall_pct, 50);
    }

    #[test]
    fn formatting() {
        assert_eq!(thousands(2000), "2,000");
        assert_eq!(thousands(-1234567), "-1,234,567");
        assert_eq!(clock(1800), "30:00");
        assert_eq!(words_duration(180), "3 min");
        assert_eq!(words_duration(90), "90s");
    }
}
