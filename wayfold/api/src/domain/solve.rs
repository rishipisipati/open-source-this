//! Fold: deterministic greedy insertion + first-improvement local search (ADR "Solver").
//!
//! Objective (lexicographic, larger is better): least happy member's satisfaction, total
//! satisfaction, summed rank score of the chosen stops, then less travel + waiting. Satisfaction is
//! the ADR formula in integer micro-units (`weights * 1e6 / (3 * max(n, days * pace))`, minus the
//! per-member rule penalties that only exist once a constraint was relaxed). Hard rules: open on
//! arrival, daily budget, walking limit, earliest start, pace; plus two quality rules so drafts are
//! usable: no stop waits more than `MAX_WAIT_MIN`, days end by `LATEST_RETURN_MIN`, and no two
//! food stops follow each other.
//! Bounded by `MOVE_CAP` move evaluations (no wall clock) so results are reproducible.

use super::evaluate::{base_depart, run_day};
use super::score::{member_weight, party_has_interests, rank_place};
use super::travel::LegMatrix;
use super::{Place, Trip, Kind};

pub const MAX_CANDIDATES: usize = 60;
pub const MOVE_CAP: usize = 20_000;
pub const MAX_WAIT_MIN: i32 = 240;
pub const LATEST_RETURN_MIN: i32 = 1500;
const SAT_SCALE: i64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relax {
    pub code: &'static str,
    pub title: &'static str,
}

pub const LADDER: [Relax; 4] = [
    Relax { code: "daily_budget", title: "Daily budget" },
    Relax { code: "walking_limit", title: "Walking limit" },
    Relax { code: "earliest_start", title: "Earliest start" },
    Relax { code: "pace", title: "Pace" },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolveOutput {
    /// Place ids per day.
    pub layout: Vec<Vec<i64>>,
    pub relaxed: Vec<Relax>,
    pub candidates: usize,
    pub iterations: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolveError {
    /// No place is open on any trip day.
    NoCandidates,
    /// Some day stays empty even with every constraint relaxed.
    Unsolvable,
}

#[derive(Debug, Clone, Copy, Default)]
struct Rules {
    budget: bool,
    walk: bool,
    early: bool,
    pace: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct DaySum {
    feasible: bool,
    cost: i64,
    walk_m: i32,
    depart: i32,
}

type Obj = (i64, i64, i64, i64);

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

struct Search<'a> {
    trip: &'a Trip,
    pts: &'a [Place],
    legs: &'a LegMatrix,
    rules: Rules,
    /// weights[c][m]
    weights: Vec<Vec<i64>>,
    rank: Vec<i64>,
    pace_cap: usize,
    min_walk: i32,
    max_earliest: i32,
    days: Vec<Vec<usize>>,
    sums: Vec<DaySum>,
    used: Vec<bool>,
    sumw: Vec<i64>,
    n: usize,
    rank_sum: i64,
    evals: usize,
}

impl<'a> Search<'a> {
    fn day_sum(&mut self, d: usize, stops: &[usize]) -> DaySum {
        self.evals += 1;
        if stops.is_empty() {
            return DaySum { feasible: true, cost: 0, walk_m: 0, depart: base_depart(self.trip) };
        }
        if stops.len() > self.pace_cap {
            return DaySum::default();
        }
        let t = run_day(self.trip, self.pts, self.legs, d, stops, &[]);
        let food_twice = stops.windows(2).any(|w| self.pts[w[0]].kind == Kind::Food && self.pts[w[1]].kind == Kind::Food);
        let feasible = !food_twice
            && t.closed == 0
            && t.ret <= LATEST_RETURN_MIN
            && t.stops.iter().all(|s| s.wait <= MAX_WAIT_MIN)
            && (self.rules.budget || t.spend <= self.trip.daily_budget_cents)
            && (self.rules.walk || t.walk_m <= self.min_walk)
            && (self.rules.early || t.depart >= self.max_earliest);
        let wait: i32 = t.stops.iter().map(|s| s.wait).sum();
        DaySum { feasible, cost: i64::from(t.travel_min + wait), walk_m: t.walk_m, depart: t.depart }
    }

    fn objective(&self, sumw: &[i64], n: usize, rank_sum: i64, over: &[(usize, DaySum)]) -> Obj {
        let sum_at = |d: usize| over.iter().find(|(od, _)| *od == d).map_or(self.sums[d], |(_, s)| *s);
        let denom = 3 * (n.max(self.trip.days * self.trip.pace.max_stops()) as i64);
        let mut min = i64::MAX;
        let mut total = 0;
        for (m, member) in self.trip.members.iter().enumerate() {
            let mut s = sumw[m] * SAT_SCALE / denom;
            for d in 0..self.trip.days {
                let ds = sum_at(d);
                if ds.walk_m > member.max_walk_m {
                    s -= SAT_SCALE / 10;
                }
                if ds.depart < member.earliest_start_min && !self.days[d].is_empty() {
                    s -= SAT_SCALE / 10;
                }
            }
            min = min.min(s);
            total += s;
        }
        if self.trip.members.is_empty() {
            min = 0;
        }
        let cost: i64 = (0..self.trip.days).map(|d| sum_at(d).cost).sum();
        (min, total, rank_sum, -cost)
    }

    fn current(&self) -> Obj {
        self.objective(&self.sumw, self.n, self.rank_sum, &[])
    }

    fn with_added(&self, c: usize) -> Vec<i64> {
        self.sumw.iter().zip(&self.weights[c]).map(|(a, b)| a + b).collect()
    }

    fn greedy(&mut self) {
        let k = self.pts.len();
        loop {
            let cur = self.current();
            let mut best: Option<(Obj, usize, usize, usize, DaySum)> = None;
            for c in 0..k {
                if self.used[c] {
                    continue;
                }
                let sumw = self.with_added(c);
                for d in 0..self.trip.days {
                    if self.days[d].len() >= self.pace_cap {
                        continue;
                    }
                    for pos in 0..=self.days[d].len() {
                        let mut tmp = self.days[d].clone();
                        tmp.insert(pos, c);
                        let ds = self.day_sum(d, &tmp);
                        if !ds.feasible {
                            continue;
                        }
                        let obj = self.objective(&sumw, self.n + 1, self.rank_sum + self.rank[c], &[(d, ds)]);
                        if best.as_ref().is_none_or(|b| obj > b.0) {
                            best = Some((obj, c, d, pos, ds));
                        }
                    }
                }
            }
            match best {
                Some((obj, c, d, pos, ds)) if obj > cur => {
                    self.sumw = self.with_added(c);
                    self.n += 1;
                    self.rank_sum += self.rank[c];
                    self.days[d].insert(pos, c);
                    self.sums[d] = ds;
                    self.used[c] = true;
                }
                _ => return,
            }
        }
    }

    /// Evaluate a move touching days `changed`; apply it when feasible and strictly better.
    /// Returns None when the move cap is reached.
    fn try_move(&mut self, changed: Vec<(usize, Vec<usize>)>, swap_in: Option<(usize, usize)>) -> Option<bool> {
        if self.evals >= MOVE_CAP {
            return None;
        }
        let mut over = Vec::with_capacity(changed.len());
        for (d, stops) in &changed {
            let ds = self.day_sum(*d, stops);
            if !ds.feasible {
                return Some(false);
            }
            over.push((*d, ds));
        }
        let (sumw, rank_sum) = match swap_in {
            Some((out, inn)) => (
                self.sumw.iter().enumerate().map(|(m, s)| s - self.weights[out][m] + self.weights[inn][m]).collect(),
                self.rank_sum - self.rank[out] + self.rank[inn],
            ),
            None => (self.sumw.clone(), self.rank_sum),
        };
        let obj = self.objective(&sumw, self.n, rank_sum, &over);
        if obj <= self.current() {
            return Some(false);
        }
        for ((d, stops), (_, ds)) in changed.into_iter().zip(over) {
            self.days[d] = stops;
            self.sums[d] = ds;
        }
        if let Some((out, inn)) = swap_in {
            self.used[out] = false;
            self.used[inn] = true;
        }
        self.sumw = sumw;
        self.rank_sum = rank_sum;
        Some(true)
    }

    /// One pass over the neighbourhoods in fixed order; Some(true) after the first accepted move.
    fn improve_once(&mut self) -> Option<bool> {
        let nd = self.trip.days;
        // relocate
        for d1 in 0..nd {
            for i in 0..self.days[d1].len() {
                for d2 in 0..nd {
                    let len2 = if d1 == d2 { self.days[d2].len() - 1 } else { self.days[d2].len() };
                    for pos in 0..=len2 {
                        if d1 == d2 && pos == i {
                            continue;
                        }
                        let mut a = self.days[d1].clone();
                        let c = a.remove(i);
                        let changed = if d1 == d2 {
                            a.insert(pos, c);
                            vec![(d1, a)]
                        } else {
                            let mut b = self.days[d2].clone();
                            b.insert(pos, c);
                            vec![(d1, a), (d2, b)]
                        };
                        if self.try_move(changed, None)? {
                            return Some(true);
                        }
                    }
                }
            }
        }
        // swap two stops on different days
        for d1 in 0..nd {
            for d2 in d1 + 1..nd {
                for i in 0..self.days[d1].len() {
                    for j in 0..self.days[d2].len() {
                        let (mut a, mut b) = (self.days[d1].clone(), self.days[d2].clone());
                        std::mem::swap(&mut a[i], &mut b[j]);
                        if self.try_move(vec![(d1, a), (d2, b)], None)? {
                            return Some(true);
                        }
                    }
                }
            }
        }
        // replace a stop with an unused candidate
        for d in 0..nd {
            for i in 0..self.days[d].len() {
                for c in 0..self.pts.len() {
                    if self.used[c] {
                        continue;
                    }
                    let mut a = self.days[d].clone();
                    let out = a[i];
                    a[i] = c;
                    if self.try_move(vec![(d, a)], Some((out, c)))? {
                        return Some(true);
                    }
                }
            }
        }
        // 2-opt within a day
        for d in 0..nd {
            let len = self.days[d].len();
            for i in 0..len {
                for j in i + 1..len {
                    let mut a = self.days[d].clone();
                    a[i..=j].reverse();
                    if self.try_move(vec![(d, a)], None)? {
                        return Some(true);
                    }
                }
            }
        }
        Some(false)
    }

    fn local_search(&mut self) {
        while let Some(true) = self.improve_once() {}
    }
}

/// Candidate places: non-stays open on at least one trip weekday, top `MAX_CANDIDATES` by rank
/// score (ties by id, or by a seeded permutation of ids when `seed > 0`).
pub fn candidates(trip: &Trip, catalog: &[Place], seed: u64) -> Vec<(Place, i64)> {
    let has = party_has_interests(&trip.members);
    let mut v: Vec<(&Place, i64)> = catalog
        .iter()
        .filter(|p| p.kind != Kind::Stay && (0..trip.days).any(|d| p.open_on(trip.weekday(d))))
        .map(|p| (p, rank_place(trip, p, has).score))
        .collect();
    let tie = |id: i64| if seed == 0 { id as u64 } else { splitmix(seed ^ (id as u64)) };
    v.sort_by_key(|(p, s)| (std::cmp::Reverse(*s), tie(p.id), p.id));
    v.into_iter().take(MAX_CANDIDATES).map(|(p, s)| (p.clone(), s)).collect()
}

pub fn solve(trip: &Trip, catalog: &[Place], seed: u64) -> Result<SolveOutput, SolveError> {
    let cands = candidates(trip, catalog, seed);
    if cands.is_empty() || trip.days == 0 {
        return Err(SolveError::NoCandidates);
    }
    let rank: Vec<i64> = cands.iter().map(|(_, s)| *s).collect();
    let pts: Vec<Place> = cands.into_iter().map(|(p, _)| p).collect();
    let legs = LegMatrix::new(&pts, trip.stay.as_ref(), trip.mode);
    let weights: Vec<Vec<i64>> =
        pts.iter().map(|p| trip.members.iter().map(|m| i64::from(member_weight(m, p.tags))).collect()).collect();
    let mut relaxed = Vec::new();
    let mut rules = Rules::default();
    let mut iterations = 0;
    for step in 0..=LADDER.len() {
        if step > 0 {
            let r = LADDER[step - 1];
            match r.code {
                "daily_budget" => rules.budget = true,
                "walking_limit" => rules.walk = true,
                "earliest_start" => rules.early = true,
                _ => rules.pace = true,
            }
            relaxed.push(r);
        }
        let base_cap = trip.pace.max_stops();
        let mut s = Search {
            trip,
            pts: &pts,
            legs: &legs,
            rules,
            weights: weights.clone(),
            rank: rank.clone(),
            pace_cap: if rules.pace { (base_cap + 2).min(12) } else { base_cap },
            min_walk: trip.members.iter().map(|m| m.max_walk_m).min().unwrap_or(i32::MAX),
            max_earliest: base_depart(trip),
            days: vec![Vec::new(); trip.days],
            sums: vec![DaySum { feasible: true, cost: 0, walk_m: 0, depart: base_depart(trip) }; trip.days],
            used: vec![false; pts.len()],
            sumw: vec![0; trip.members.len()],
            n: 0,
            rank_sum: 0,
            evals: 0,
        };
        s.greedy();
        let greedy_evals = s.evals;
        s.evals = 0;
        s.local_search();
        iterations += greedy_evals + s.evals;
        if s.days.iter().all(|d| !d.is_empty()) {
            let layout = s.days.iter().map(|d| d.iter().map(|&c| pts[c].id).collect()).collect();
            return Ok(SolveOutput { layout, relaxed, candidates: pts.len(), iterations });
        }
    }
    Err(SolveError::Unsolvable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::evaluate::{evaluate, StopIn};
    use crate::domain::testutil::place;
    use crate::domain::{Member, Mode, Pace, TAGS};

    /// ~150 places over a 12 km x 9 km area with mixed kinds, tags and hours.
    fn catalog() -> Vec<Place> {
        let kinds = [Kind::Sight, Kind::Food, Kind::Activity, Kind::Night, Kind::Food, Kind::Sight];
        (0..150)
            .map(|i| {
                let x = f64::from((i * 7919) % 12_000);
                let y = f64::from((i * 104_729) % 9_000);
                let tags = [TAGS[(i % 16) as usize], TAGS[((i * 5 + 3) % 16) as usize]];
                let kind = if i % 25 == 0 { Kind::Stay } else { kinds[(i % 6) as usize] };
                let mut p = place(i64::from(i) + 1, kind, x, y, &tags, i64::from(500 + (i % 9) * 900), 45 + (i % 4) * 30);
                p.rating_tenths = 30 + (i % 20);
                p.hours = std::array::from_fn(|wd| match (kind, (i + wd as i32) % 7) {
                    (_, 0) if i % 3 == 0 => vec![],
                    (Kind::Night, _) => vec![(1020, 1500)],
                    (Kind::Food, _) => vec![(690, 870), (1080, 1350)],
                    _ => vec![(540, 1080)],
                });
                p
            })
            .collect()
    }

    fn party() -> Vec<Member> {
        (0..6)
            .map(|m| {
                let mut mem = Member::new(m + 1, &format!("M{m}"), 480 + (m as i32) * 20, 9000 + (m as i32) * 1000);
                for t in 0..16 {
                    mem.weights[t] = ((t as i64 * 7 + m * 3) % 4) as u8;
                }
                mem
            })
            .collect()
    }

    fn big_trip(cat: &[Place]) -> Trip {
        Trip {
            start_weekday: 2,
            days: 7,
            daily_budget_cents: 30_000,
            pace: Pace::Packed,
            mode: Mode::Transit,
            stay: cat.iter().find(|p| p.kind == Kind::Stay).cloned(),
            members: party(),
        }
    }

    #[test]
    fn solver_is_deterministic_feasible_and_bounded() {
        let cat = catalog();
        let trip = big_trip(&cat);
        let a = solve(&trip, &cat, 0).expect("solvable");
        let b = solve(&trip, &cat, 0).expect("solvable");
        assert_eq!(a, b);
        assert_eq!(a.layout.len(), 7);
        assert!(a.layout.iter().all(|d| !d.is_empty() && d.len() <= 6));
        assert!(a.iterations > 0);
        assert_eq!(a.candidates, MAX_CANDIDATES);
        // Every place at most once; no stays.
        let mut ids: Vec<i64> = a.layout.iter().flatten().copied().collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n);
        // Re-evaluating the proposal finds no hard conflicts unless a constraint was relaxed.
        let pts: Vec<Place> = ids.iter().filter_map(|id| cat.iter().find(|p| p.id == *id).cloned()).collect();
        let legs = LegMatrix::new(&pts, trip.stay.as_ref(), trip.mode);
        let layout: Vec<Vec<StopIn>> = a
            .layout
            .iter()
            .map(|d| d.iter().map(|id| StopIn { idx: pts.iter().position(|p| p.id == *id).unwrap_or(0), pinned: None }).collect())
            .collect();
        let e = evaluate(&trip, &pts, &legs, &layout);
        assert_eq!(e.totals.errors, 0, "{:?}", e.conflicts);
        if a.relaxed.is_empty() {
            assert_eq!(e.totals.warnings, 0, "{:?}", e.conflicts);
        }
        assert!(e.satisfaction.iter().all(|(_, s)| *s > 0), "{:?}", e.satisfaction);
    }

    #[test]
    fn seed_changes_tie_order_only() {
        let cat = catalog();
        let trip = big_trip(&cat);
        let a = candidates(&trip, &cat, 0);
        let b = candidates(&trip, &cat, 7);
        let sa: Vec<i64> = a.iter().map(|(_, s)| *s).collect();
        let sb: Vec<i64> = b.iter().map(|(_, s)| *s).collect();
        assert_eq!(sa, sb);
    }

    #[test]
    fn maxmin_prefers_the_least_happy_member() {
        // Two members, one day, relaxed pace (3). A loves art only, B loves food only: the plan must
        // give B at least one food stop even though art places are rated higher.
        let stay = place(100, Kind::Stay, 0.0, 0.0, &[], 0, 60);
        let mut cat: Vec<Place> = (0..6).map(|i| place(i + 1, Kind::Sight, 300.0 * i as f64, 200.0, &["art"], 0, 60)).collect();
        cat.push(place(20, Kind::Food, 500.0, 500.0, &["food"], 0, 60));
        for p in cat.iter_mut().take(6) {
            p.rating_tenths = 50;
        }
        let trip = Trip {
            start_weekday: 0,
            days: 1,
            daily_budget_cents: 10_000,
            pace: Pace::Relaxed,
            mode: Mode::Walk,
            stay: Some(stay),
            members: vec![Member::new(1, "A", 540, 8000).with("art", 3), Member::new(2, "B", 540, 8000).with("food", 3)],
        };
        let out = solve(&trip, &cat, 0).expect("solvable");
        assert!(out.layout[0].contains(&20), "{:?}", out.layout);
        assert_eq!(out.layout[0].len(), 3);
    }

    #[test]
    fn relaxes_budget_when_nothing_is_affordable() {
        let stay = place(100, Kind::Stay, 0.0, 0.0, &[], 0, 60);
        let cat = vec![place(1, Kind::Sight, 500.0, 0.0, &["art"], 50_000, 60)];
        let mut trip = big_trip(&cat);
        trip.days = 1;
        trip.stay = Some(stay);
        trip.members = vec![Member::new(1, "A", 540, 8000).with("art", 3)];
        let out = solve(&trip, &cat, 0).expect("solvable after relaxing");
        assert_eq!(out.relaxed.first().map(|r| r.code), Some("daily_budget"));
        let mut closed = cat.clone();
        closed[0].hours = std::array::from_fn(|_| vec![]);
        assert_eq!(solve(&trip, &closed, 0), Err(SolveError::NoCandidates));
    }

    /// Loose timing guard (debug builds are ~10-20x slower than release; the 300 ms target is for
    /// release and is measured with `cargo test --release solve_timing`).
    #[test]
    fn solve_timing_7_days_6_stops_150_places() {
        let cat = catalog();
        let trip = big_trip(&cat);
        let t = std::time::Instant::now();
        let out = solve(&trip, &cat, 0).expect("solvable");
        let ms = t.elapsed().as_millis();
        eprintln!("solve: {ms} ms, {} iterations, {} stops", out.iterations, out.layout.iter().map(Vec::len).sum::<usize>());
        let limit = if cfg!(debug_assertions) { 8000 } else { 300 };
        assert!(ms < limit, "solve took {ms} ms (limit {limit})");
    }
}
