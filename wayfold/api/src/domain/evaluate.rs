//! Day timelines, conflicts and per-member satisfaction (ADR "Evaluation").
//! Points are indexes into the `points` slice the `LegMatrix` was built from.

use super::score::member_weight;
use super::travel::{Leg, LegMatrix};
use super::{dollars_ceil, hhmm, Place, Trip};

/// Last representable computed time (`DayMin` maximum).
pub const DAY_MIN_MAX: i32 = 2879;
pub const DEFAULT_DEPART_MIN: i32 = 540;
pub const LATE_FINISH_MIN: i32 = 1380;
const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopIn {
    pub idx: usize,
    pub pinned: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopTime {
    pub arrive: i32,
    pub start: i32,
    pub leave: i32,
    pub wait: i32,
    pub closed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegOut {
    /// None = the stay.
    pub from: Option<usize>,
    pub to: Option<usize>,
    pub leg: Leg,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayTimeline {
    pub depart: i32,
    pub ret: i32,
    pub spend: i64,
    pub walk_m: i32,
    pub travel_min: i32,
    pub distance_m: i32,
    pub stops: Vec<StopTime>,
    pub legs: Vec<LegOut>,
    pub closed: usize,
}

/// Latest member earliest-start (540 with no members).
pub fn base_depart(trip: &Trip) -> i32 {
    trip.members.iter().map(|m| m.earliest_start_min).max().unwrap_or(DEFAULT_DEPART_MIN)
}

/// First opening range on `weekday` that fits the visit from `t0`; `(start, closed)`.
pub fn fit_start(p: &Place, weekday: usize, t0: i32) -> (i32, bool) {
    for &(open, close) in &p.hours[weekday % 7] {
        let s = t0.max(open);
        if s + p.duration_min <= close {
            return (s, false);
        }
    }
    (t0, true)
}

/// Simulate one day: stay -> stops -> stay (no stay: first stop to last stop).
pub fn run_day(trip: &Trip, points: &[Place], legs: &LegMatrix, day_index: usize, stops: &[usize], pins: &[Option<i32>]) -> DayTimeline {
    let weekday = trip.weekday(day_index);
    let has_stay = trip.stay.is_some();
    let stay = legs.stay();
    let pin = |i: usize| pins.get(i).copied().flatten();
    let mut depart = base_depart(trip);
    if let (Some(&first), Some(p)) = (stops.first(), pin(0)) {
        let leg1 = if has_stay { legs.get(stay, first).minutes } else { 0 };
        depart = (p - leg1).max(0);
    }
    let mut day = DayTimeline {
        depart,
        ret: depart,
        spend: 0,
        walk_m: 0,
        travel_min: 0,
        distance_m: 0,
        stops: Vec::with_capacity(stops.len()),
        legs: Vec::with_capacity(stops.len() + 1),
        closed: 0,
    };
    let mut t = depart;
    let mut prev: Option<usize> = None;
    for (i, &idx) in stops.iter().enumerate() {
        let from = match prev {
            Some(p) => Some(p),
            None if has_stay => None,
            None => {
                // No stay: the day starts at the first stop.
                prev = Some(idx);
                let st = visit(&points[idx], weekday, t, pin(i));
                day.spend += points[idx].cost_cents;
                day.closed += usize::from(st.closed);
                t = st.leave;
                day.stops.push(st);
                continue;
            }
        };
        let leg = legs.get(from.unwrap_or(stay), idx);
        add_leg(&mut day, from, Some(idx), leg);
        let st = visit(&points[idx], weekday, t + leg.minutes, pin(i));
        day.spend += points[idx].cost_cents;
        day.closed += usize::from(st.closed);
        t = st.leave;
        day.stops.push(st);
        prev = Some(idx);
    }
    if let (Some(last), true) = (prev, has_stay) {
        let leg = legs.get(last, stay);
        add_leg(&mut day, Some(last), None, leg);
        t += leg.minutes;
    }
    day.ret = t.min(DAY_MIN_MAX);
    day
}

fn add_leg(day: &mut DayTimeline, from: Option<usize>, to: Option<usize>, leg: Leg) {
    day.walk_m += leg.walk_m;
    day.travel_min += leg.minutes;
    day.distance_m += leg.distance_m;
    day.legs.push(LegOut { from, to, leg });
}

fn visit(p: &Place, weekday: usize, arrive: i32, pinned: Option<i32>) -> StopTime {
    let t0 = arrive.max(pinned.unwrap_or(0));
    let (start, closed) = fit_start(p, weekday, t0);
    let c = |v: i32| v.min(DAY_MIN_MAX);
    StopTime {
        arrive: c(arrive),
        start: c(start),
        leave: c(start + p.duration_min),
        wait: c(start) - c(arrive),
        closed,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warn,
    Info,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warn => "warn",
            Severity::Info => "info",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Code {
    Closed,
    OverBudget,
    TooMuchWalking,
    EarlyStart,
    PaceExceeded,
    PinnedLate,
    LateFinish,
    NoStay,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Closed => "closed",
            Code::OverBudget => "over_budget",
            Code::TooMuchWalking => "too_much_walking",
            Code::EarlyStart => "early_start",
            Code::PaceExceeded => "pace_exceeded",
            Code::PinnedLate => "pinned_late",
            Code::LateFinish => "late_finish",
            Code::NoStay => "no_stay",
        }
    }
    pub fn severity(self) -> Severity {
        match self {
            Code::Closed => Severity::Error,
            Code::LateFinish | Code::NoStay => Severity::Info,
            _ => Severity::Warn,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub code: Code,
    pub day_index: Option<usize>,
    /// Stop position within the day (sort key only).
    pub position: Option<usize>,
    pub place_id: Option<i64>,
    pub member_id: Option<i64>,
    pub title: String,
    pub message: String,
}

impl Conflict {
    pub fn severity(&self) -> Severity {
        self.code.severity()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    pub stops: usize,
    pub spend_cents: i64,
    pub distance_m: i64,
    pub walk_m: i64,
    pub travel_min: i64,
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    pub days: Vec<DayTimeline>,
    pub conflicts: Vec<Conflict>,
    /// (member_id, 0..100) in member order.
    pub satisfaction: Vec<(i64, i64)>,
    pub least_happy_member_id: Option<i64>,
    pub totals: Totals,
}

fn km(m: i32) -> String {
    let s = format!("{:.1}", f64::from(m) / 1000.0);
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// Conflicts of one day (excluding plan-wide `no_stay`).
pub fn day_conflicts(trip: &Trip, points: &[Place], day_index: usize, stops: &[StopIn], day: &DayTimeline) -> Vec<Conflict> {
    let mut out = Vec::new();
    let dn = day_index + 1;
    let weekday = WEEKDAYS[trip.weekday(day_index)];
    let mk = |code: Code, position: Option<usize>, place_id: Option<i64>, member_id: Option<i64>, title: String, message: String| Conflict {
        code,
        day_index: Some(day_index),
        position,
        place_id,
        member_id,
        title,
        message,
    };
    for (i, (s, st)) in stops.iter().zip(&day.stops).enumerate() {
        let p = &points[s.idx];
        if st.closed {
            out.push(mk(
                Code::Closed,
                Some(i),
                Some(p.id),
                None,
                "Closed on arrival".into(),
                format!(
                    "{} has no opening on {weekday} that fits a {}-min visit from {} (day {dn}).",
                    p.name,
                    p.duration_min,
                    hhmm(st.arrive)
                ),
            ));
        }
        if let Some(pin) = s.pinned {
            if st.arrive > pin {
                out.push(mk(
                    Code::PinnedLate,
                    Some(i),
                    Some(p.id),
                    None,
                    format!("Arrives {} min after the pinned {}", st.arrive - pin, hhmm(pin)),
                    format!("{} is pinned at {} but the earliest arrival is {}.", p.name, hhmm(pin), hhmm(st.arrive)),
                ));
            }
        }
    }
    if stops.is_empty() {
        return out;
    }
    if day.spend > trip.daily_budget_cents {
        out.push(mk(
            Code::OverBudget,
            None,
            None,
            None,
            format!("Over budget by {}", dollars_ceil(day.spend - trip.daily_budget_cents)),
            format!(
                "Day {dn} costs {} per traveler against a {} daily budget.",
                dollars_ceil(day.spend),
                dollars_ceil(trip.daily_budget_cents)
            ),
        ));
    }
    let first_place = stops.first().map(|s| points[s.idx].id);
    for m in &trip.members {
        if day.walk_m > m.max_walk_m {
            out.push(mk(
                Code::TooMuchWalking,
                None,
                None,
                Some(m.id),
                format!("Too much walking ({} km, limit {})", km(day.walk_m), km(m.max_walk_m)),
                format!("Day {dn} has {} km on foot; {} prefers at most {} km.", km(day.walk_m), m.name, km(m.max_walk_m)),
            ));
        }
        if day.depart < m.earliest_start_min {
            out.push(mk(
                Code::EarlyStart,
                Some(0),
                first_place,
                Some(m.id),
                format!("Starts before {}'s earliest start ({})", m.name, hhmm(m.earliest_start_min)),
                format!("Day {dn} leaves at {}; {} prefers {}.", hhmm(day.depart), m.name, hhmm(m.earliest_start_min)),
            ));
        }
    }
    let max = trip.pace.max_stops();
    if stops.len() > max {
        out.push(mk(
            Code::PaceExceeded,
            None,
            None,
            None,
            format!("Pace exceeded ({} stops, {max} max)", stops.len()),
            format!("Day {dn} has {} stops; the {} pace plans at most {max}.", stops.len(), trip.pace.as_str()),
        ));
    }
    if day.ret > LATE_FINISH_MIN {
        let what = if trip.stay.is_some() { "back at the stay" } else { "after the last stop" };
        out.push(mk(
            Code::LateFinish,
            None,
            None,
            None,
            format!("Late finish ({})", hhmm(day.ret)),
            format!("Day {dn} ends {what} at {}.", hhmm(day.ret)),
        ));
    }
    out
}

/// Satisfaction 0..100 per member (ADR formula), in member order.
pub fn satisfaction(trip: &Trip, points: &[Place], layout: &[Vec<StopIn>], conflicts: &[Conflict]) -> Vec<(i64, i64)> {
    let n: usize = layout.iter().map(Vec::len).sum();
    let cap = (trip.days.max(1) * trip.pace.max_stops()) as f64;
    let fill = (n as f64 / cap).min(1.0);
    let closed = conflicts.iter().filter(|c| c.code == Code::Closed).count() as f64;
    trip.members
        .iter()
        .map(|m| {
            let mean = if n == 0 {
                0.0
            } else {
                let sum: u32 = layout.iter().flatten().map(|s| u32::from(member_weight(m, points[s.idx].tags))).sum();
                f64::from(sum) / (3.0 * n as f64)
            };
            let own = conflicts
                .iter()
                .filter(|c| c.member_id == Some(m.id) && matches!(c.code, Code::TooMuchWalking | Code::EarlyStart))
                .count() as f64;
            let x = (mean * fill - 0.10 * own - 0.05 * closed).clamp(0.0, 1.0);
            (m.id, (100.0 * x).round() as i64)
        })
        .collect()
}

/// Full evaluation of a layout (`layout.len()` = trip days).
pub fn evaluate(trip: &Trip, points: &[Place], legs: &LegMatrix, layout: &[Vec<StopIn>]) -> Evaluation {
    let mut days = Vec::with_capacity(layout.len());
    let mut conflicts = Vec::new();
    if trip.stay.is_none() {
        conflicts.push(Conflict {
            code: Code::NoStay,
            day_index: None,
            position: None,
            place_id: None,
            member_id: None,
            title: "No stay set".into(),
            message: "Pick a stay on Party to include travel from and back to your base.".into(),
        });
    }
    for (d, stops) in layout.iter().enumerate() {
        let idx: Vec<usize> = stops.iter().map(|s| s.idx).collect();
        let pins: Vec<Option<i32>> = stops.iter().map(|s| s.pinned).collect();
        let day = run_day(trip, points, legs, d, &idx, &pins);
        conflicts.extend(day_conflicts(trip, points, d, stops, &day));
        days.push(day);
    }
    conflicts.sort_by_key(|c| (c.severity(), c.day_index.map_or(-1, |d| d as i64), c.position.map_or(-1, |p| p as i64), c.code, c.member_id));
    let satisfaction = satisfaction(trip, points, layout, &conflicts);
    let least_happy_member_id = satisfaction.iter().min_by_key(|(id, s)| (*s, *id)).map(|(id, _)| *id);
    let mut totals = Totals { stops: layout.iter().map(Vec::len).sum(), ..Totals::default() };
    for d in &days {
        totals.spend_cents += d.spend;
        totals.distance_m += i64::from(d.distance_m);
        totals.walk_m += i64::from(d.walk_m);
        totals.travel_min += i64::from(d.travel_min);
    }
    for c in &conflicts {
        match c.severity() {
            Severity::Error => totals.errors += 1,
            Severity::Warn => totals.warnings += 1,
            Severity::Info => totals.infos += 1,
        }
    }
    Evaluation { days, conflicts, satisfaction, least_happy_member_id, totals }
}

/// Conflicts that count on trip cards (errors + warnings).
pub fn conflict_count(e: &Evaluation) -> i32 {
    (e.totals.errors + e.totals.warnings) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::testutil::{place, trip};
    use crate::domain::{Kind, Member, Pace};

    fn layout(v: &[&[usize]]) -> Vec<Vec<StopIn>> {
        v.iter().map(|d| d.iter().map(|&idx| StopIn { idx, pinned: None }).collect()).collect()
    }

    #[test]
    fn timeline_waits_for_opening_and_returns_to_stay() {
        let stay = place(100, Kind::Stay, 0.0, 0.0, &[], 0, 60);
        let mut a = place(1, Kind::Sight, 800.0, 0.0, &["art"], 1500, 90);
        a.hours = std::array::from_fn(|_| vec![(600, 1080)]);
        let pts = vec![a];
        let t = trip(Some(stay.clone()), vec![Member::new(7, "Joss", 510, 5000).with("art", 3)], 1, Pace::Balanced);
        let legs = LegMatrix::new(&pts, Some(&stay), t.mode);
        let e = evaluate(&t, &pts, &legs, &layout(&[&[0]]));
        let d = &e.days[0];
        assert_eq!(d.depart, 510);
        let s = d.stops[0];
        assert_eq!(s.arrive, 510 + 13);
        assert_eq!((s.start, s.leave, s.wait), (600, 690, 600 - 523));
        assert_eq!(d.ret, 690 + 13);
        assert_eq!(d.legs.len(), 2);
        assert_eq!(d.legs[0].from, None);
        assert!(e.conflicts.is_empty(), "{:?}", e.conflicts);
        // 1 of 4 stops filled, full interest: 25.
        assert_eq!(e.satisfaction, vec![(7, 25)]);
        assert_eq!(e.least_happy_member_id, Some(7));
    }

    #[test]
    fn conflict_codes() {
        let stay = place(100, Kind::Stay, 0.0, 0.0, &[], 0, 60);
        let mut closed = place(1, Kind::Sight, 3000.0, 0.0, &["art"], 15_000, 60);
        closed.hours[0] = vec![];
        let far = place(2, Kind::Food, 6000.0, 0.0, &["food"], 9000, 60);
        let pts = vec![closed, far, place(3, Kind::Food, 100.0, 0.0, &[], 0, 30)];
        let members = vec![Member::new(1, "Mara", 615, 3000), Member::new(2, "Joss", 400, 20_000)];
        let mut t = trip(Some(stay.clone()), members, 1, Pace::Relaxed);
        t.daily_budget_cents = 20_000;
        let legs = LegMatrix::new(&pts, Some(&stay), t.mode);
        let mut l = layout(&[&[0, 1, 2, 2]]);
        l[0][3] = StopIn { idx: 2, pinned: Some(600) };
        let e = evaluate(&t, &pts, &legs, &l);
        let codes: Vec<&str> = e.conflicts.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(codes[0], "closed");
        for want in ["over_budget", "too_much_walking", "pace_exceeded", "pinned_late"] {
            assert!(codes.contains(&want), "{want} in {codes:?}");
        }
        let over = e.conflicts.iter().find(|c| c.code == Code::OverBudget).map(|c| c.title.clone());
        assert_eq!(over.as_deref(), Some("Over budget by $40"));
        assert_eq!(e.totals.errors, 1);
        // Mara: walking conflict + closed penalty and no interests -> 0.
        assert_eq!(e.satisfaction[0], (1, 0));
    }

    #[test]
    fn pinned_first_stop_moves_departure_and_flags_early_start() {
        let stay = place(100, Kind::Stay, 0.0, 0.0, &[], 0, 60);
        let pts = vec![place(1, Kind::Sight, 800.0, 0.0, &[], 0, 60)];
        let t = trip(Some(stay.clone()), vec![Member::new(2, "Mara", 615, 8000)], 1, Pace::Balanced);
        let legs = LegMatrix::new(&pts, Some(&stay), t.mode);
        let e = evaluate(&t, &pts, &legs, &[vec![StopIn { idx: 0, pinned: Some(600) }]]);
        assert_eq!(e.days[0].depart, 600 - 13);
        let c = &e.conflicts[0];
        assert_eq!(c.code, Code::EarlyStart);
        assert_eq!(c.title, "Starts before Mara's earliest start (10:15)");
        assert_eq!(c.member_id, Some(2));
    }

    #[test]
    fn no_stay_is_info_and_skips_first_and_last_legs() {
        let pts = vec![place(1, Kind::Sight, 0.0, 0.0, &[], 0, 60), place(2, Kind::Sight, 800.0, 0.0, &[], 0, 60)];
        let t = trip(None, vec![], 1, Pace::Balanced);
        let legs = LegMatrix::new(&pts, None, t.mode);
        let e = evaluate(&t, &pts, &legs, &layout(&[&[0, 1]]));
        assert_eq!(e.days[0].legs.len(), 1);
        assert_eq!(e.days[0].stops[0].arrive, DEFAULT_DEPART_MIN);
        assert_eq!(e.conflicts.len(), 1);
        assert_eq!(e.conflicts[0].code, Code::NoStay);
        assert_eq!(e.totals.infos, 1);
        assert_eq!(e.least_happy_member_id, None);
    }
}
