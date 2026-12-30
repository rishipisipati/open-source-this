//! Rhythm: when you are active. Activity = your own messages + posts, comments, likes and
//! reactions, in the chosen timezone.

use super::{Ctx, Mi, lower_median, mi, mi_str, permille};
use crate::model::{ActionKind, flags};
use crate::time::date_str;
use crate::view::{Channel, ChannelHeatmap, DateRange, Heatmap, MonthValue, QuietStretch, YearShare};
use std::collections::BTreeMap;

/// A shift must last at least this many consecutive months. Monthly shares are lumpy (a few
/// late conversations move a month by 10 points), so 1-2 month blips are not reported.
/// PROPOSED for config.rs.
pub const SHIFT_MIN_MONTHS: Mi = 3;

/// One late-night shift (consecutive qualifying months).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShiftM {
    pub from: Mi,
    pub to: Mi,
    /// Late-night share over the shift months.
    pub share: u16,
    pub n: u32,
    /// Comparison level: the rest of `to`'s year, else the 12 months before.
    pub base: u16,
    pub base_is_rest_of_year: bool,
    pub points: Vec<MonthValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RhythmM {
    pub heatmap: Heatmap,
    pub by_channel: Vec<ChannelHeatmap>,
    pub by_year: Vec<YearShare>,
    pub late_n: u32,
    pub n: u32,
    pub range: DateRange,
    pub quiet: Vec<QuietStretch>,
    pub shifts: Vec<ShiftM>,
    /// Busiest weekday/hour cell and its count; mean of non-empty cells.
    pub peak: (u8, u8, u32),
    pub peak_hour: u8,
    pub hour_totals: [u32; 24],
}

fn empty_cells() -> Vec<Vec<u32>> {
    vec![vec![0u32; 24]; 7]
}

fn is_activity(k: ActionKind) -> bool {
    matches!(
        k,
        ActionKind::Post | ActionKind::Comment | ActionKind::Like | ActionKind::Reaction | ActionKind::StoryLike
    )
}

pub fn compute(ctx: &Ctx<'_>) -> Option<RhythmM> {
    let t = ctx.t;
    let late = |h: u8| {
        if t.late_night_start_hour <= t.late_night_end_hour {
            h >= t.late_night_start_hour && h < t.late_night_end_hour
        } else {
            h >= t.late_night_start_hour || h < t.late_night_end_hour
        }
    };
    let mut cells = empty_cells();
    let mut chan_cells: [Vec<Vec<u32>>; 4] = [empty_cells(), empty_cells(), empty_cells(), empty_cells()];
    let mut chan_n = [0u32; 4];
    let mut years: BTreeMap<i32, (u32, u32)> = BTreeMap::new();
    let mut months: BTreeMap<Mi, (u32, u32)> = BTreeMap::new();
    let mut days: Vec<i64> = Vec::new();
    let (mut n, mut late_n) = (0u32, 0u32);
    let (mut first, mut last) = (i64::MAX, i64::MIN);

    let mut add = |ts: i64, ch: Option<Channel>| {
        let l = ctx.tz.local(ts);
        cells[l.weekday as usize][l.hour as usize] += 1;
        if let Some(c) = ch {
            chan_cells[c.index()][l.weekday as usize][l.hour as usize] += 1;
            chan_n[c.index()] += 1;
        }
        let is_late = late(l.hour);
        let y = years.entry(l.year).or_default();
        y.1 += 1;
        let mo = months.entry(mi(l.year, l.month)).or_default();
        mo.1 += 1;
        if is_late {
            y.0 += 1;
            mo.0 += 1;
            late_n += 1;
        }
        n += 1;
        days.push(l.epoch_day);
        first = first.min(ts);
        last = last.max(ts);
    };
    for m in &ctx.model.msgs {
        if m.flags & flags::UNSENT == 0 && ctx.from_owner(m) {
            add(m.ts, Some(ctx.channel(m)));
        }
    }
    for a in ctx.model.actions.iter().filter(|a| is_activity(a.kind)) {
        add(a.ts, None);
    }
    if n == 0 {
        return None;
    }
    let heatmap = heatmap_of(cells);
    let mut hour_totals = [0u32; 24];
    let mut peak = (0u8, 0u8, 0u32);
    for (d, row) in heatmap.cells.iter().enumerate() {
        for (h, &c) in row.iter().enumerate() {
            hour_totals[h] += c;
            if c > peak.2 {
                peak = (d as u8, h as u8, c);
            }
        }
    }
    let peak_hour = (0..24u8).max_by_key(|&h| (hour_totals[h as usize], std::cmp::Reverse(h))).unwrap_or(0);
    let by_channel = Channel::ALL
        .iter()
        .zip(chan_cells)
        .filter(|(c, _)| chan_n[c.index()] > 0)
        .map(|(c, cells)| ChannelHeatmap { channel: *c, heatmap: heatmap_of(cells) })
        .collect();
    let by_year = years
        .iter()
        .map(|(&year, &(l, n))| YearShare { year, share: permille(u64::from(l), u64::from(n)), n })
        .collect();
    days.sort_unstable();
    days.dedup();
    let quiet = quiet_stretches(ctx, &days);
    let shifts = shifts(ctx, &months);
    Some(RhythmM {
        heatmap,
        by_channel,
        by_year,
        late_n,
        n,
        range: ctx.range(first, last),
        quiet,
        shifts,
        peak,
        peak_hour,
        hour_totals,
    })
}

fn heatmap_of(cells: Vec<Vec<u32>>) -> Heatmap {
    let max = cells.iter().flatten().copied().max().unwrap_or(0);
    let n = cells.iter().flatten().sum();
    Heatmap { cells, max, n }
}

/// Covered day ranges (inclusive, local epoch days), merged.
pub fn covered_days(ctx: &Ctx<'_>) -> Vec<(i64, i64)> {
    let mut r: Vec<(i64, i64)> =
        ctx.model.exports.iter().filter_map(|e| Some((ctx.day(e.first?), ctx.day(e.last?)))).collect();
    r.sort_unstable();
    let mut out: Vec<(i64, i64)> = Vec::new();
    for (a, b) in r {
        match out.last_mut() {
            Some(last) if a <= last.1 + 1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Gaps between active days of at least `quiet_min_days`, clipped to covered time.
/// Longest first (ties: earliest), at most 5.
fn quiet_stretches(ctx: &Ctx<'_>, days: &[i64]) -> Vec<QuietStretch> {
    let cov = covered_days(ctx);
    let min = i64::from(ctx.t.quiet_min_days);
    let mut out: Vec<(i64, i64)> = Vec::new();
    for w in days.windows(2) {
        let (a, b) = (w[0] + 1, w[1] - 1);
        if b - a + 1 < min {
            continue;
        }
        for &(ca, cb) in &cov {
            let (s, e) = (a.max(ca), b.min(cb));
            if e - s + 1 >= min {
                out.push((s, e));
            }
        }
    }
    out.sort_by_key(|&(s, e)| (std::cmp::Reverse(e - s), s));
    out.truncate(5);
    out.into_iter()
        .map(|(s, e)| QuietStretch {
            range: DateRange { from: date_str(s), to: date_str(e) },
            days: (e - s + 1) as u32,
        })
        .collect()
}

/// Late-night shifts: months whose late-night share is at least `shift_min_delta_permille`
/// above the median of the trailing 12 months (each with >= `shift_min_month_actions`,
/// at least 6 such months), merged when consecutive.
fn shifts(ctx: &Ctx<'_>, months: &BTreeMap<Mi, (u32, u32)>) -> Vec<ShiftM> {
    let t = ctx.t;
    let min_n = t.shift_min_month_actions;
    let share = |m: Mi| -> Option<(u16, u32)> {
        months.get(&m).filter(|(_, n)| *n >= min_n).map(|&(l, n)| (permille(u64::from(l), u64::from(n)), n))
    };
    let mut qualifying: Vec<Mi> = Vec::new();
    for &m in months.keys() {
        let Some((s, _)) = share(m) else { continue };
        let mut trail: Vec<u32> = (m - 12..m).filter_map(|x| share(x).map(|v| u32::from(v.0))).collect();
        if trail.len() < 6 {
            continue;
        }
        let Some(med) = lower_median(&mut trail) else { continue };
        if u32::from(s) >= med + u32::from(t.shift_min_delta_permille) {
            qualifying.push(m);
        }
    }
    let mut runs: Vec<(Mi, Mi)> = Vec::new();
    for m in qualifying {
        match runs.last_mut() {
            Some(r) if r.1 + 1 == m => r.1 = m,
            _ => runs.push((m, m)),
        }
    }
    runs.into_iter()
        .filter(|(from, to)| to - from + 1 >= SHIFT_MIN_MONTHS)
        .map(|(from, to)| {
            let sum = |r: &mut dyn Iterator<Item = Mi>| {
                r.fold((0u64, 0u64), |acc, m| {
                    let (l, n) = months.get(&m).copied().unwrap_or((0, 0));
                    (acc.0 + u64::from(l), acc.1 + u64::from(n))
                })
            };
            let (l, n) = sum(&mut (from..=to));
            let year = to.div_euclid(12);
            let (rl, rn) = sum(&mut (mi(year, 1)..=mi(year, 12)).filter(|m| *m < from || *m > to));
            let (base, rest) = if rn >= 100 {
                (permille(rl, rn), true)
            } else {
                let (bl, bn) = sum(&mut (from - 12..from));
                (permille(bl, bn), false)
            };
            let points = (from - 12..=to + 12)
                .filter_map(|m| share(m).map(|(s, _)| MonthValue { month: mi_str(m), value: i64::from(s) }))
                .collect();
            ShiftM { from, to, share: permille(l, n), n: n as u32, base, base_is_rest_of_year: rest, points }
        })
        .collect()
}
