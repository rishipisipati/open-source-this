//! Explainable ranking (ADR "Scoring"): interest 60 / budget 15 / distance 15 / rating 10.
//! All arithmetic is integer with half-up rounding so results are exact and reproducible.

use super::{travel, Member, Place, Trip};

pub const W_INTEREST: i64 = 60;
pub const W_BUDGET: i64 = 15;
pub const W_DISTANCE: i64 = 15;
pub const W_RATING: i64 = 10;
/// Distance at which the distance term reaches 0.
pub const DISTANCE_ZERO_M: i64 = 6000;

/// Round `num / den` half-up (den > 0, num >= 0).
pub fn div_round(num: i64, den: i64) -> i64 {
    (2 * num + den) / (2 * den)
}

/// A member's weight for a place: the max weight over the place's tags (0..3).
pub fn member_weight(m: &Member, tags: u16) -> u8 {
    (0..16).filter(|i| tags & (1 << i) != 0).map(|i| m.weights[i]).max().unwrap_or(0)
}

pub fn party_has_interests(members: &[Member]) -> bool {
    members.iter().any(|m| m.weights.iter().any(|w| *w > 0))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub key: &'static str,
    pub value: i64,
    pub weight: i64,
    pub points: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberMatch {
    pub member_id: i64,
    pub weight: u8,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    pub score: i64,
    pub distance_m: Option<i64>,
    pub terms: Vec<Term>,
    pub members: Vec<MemberMatch>,
}

/// Interest term 0..100 = 100 * (0.5 * min_m im + 0.5 * mean_m im), im = weight / 3.
pub fn interest_value(weights: &[u8], has_interests: bool) -> i64 {
    if weights.is_empty() || !has_interests {
        return 0;
    }
    let n = weights.len() as i64;
    let min = i64::from(weights.iter().copied().min().unwrap_or(0));
    let sum: i64 = weights.iter().map(|w| i64::from(*w)).sum();
    div_round(50 * (n * min + sum), 3 * n)
}

/// Budget term: 100 when cost <= budget/pace_max, falling linearly to 0 at twice that share.
pub fn budget_value(cost: i64, daily_budget: i64, pace_max: i64) -> i64 {
    if daily_budget <= 0 {
        return if cost == 0 { 100 } else { 0 };
    }
    if cost * pace_max <= daily_budget {
        return 100;
    }
    let num = 100 * (2 * daily_budget - cost * pace_max);
    if num <= 0 {
        0
    } else {
        div_round(num, daily_budget)
    }
}

pub fn distance_value(straight_m: Option<i64>) -> i64 {
    match straight_m {
        None => 50,
        Some(d) if d >= DISTANCE_ZERO_M => 0,
        Some(d) => div_round(100 * (DISTANCE_ZERO_M - d), DISTANCE_ZERO_M),
    }
}

/// Points per term apportioned by largest remainder so they sum to the rounded score.
fn apportion(terms: &mut [Term]) -> i64 {
    let exact: i64 = terms.iter().map(|t| t.value * t.weight).sum();
    let score = div_round(exact, 100);
    let mut floor_sum = 0;
    for t in terms.iter_mut() {
        t.points = t.value * t.weight / 100;
        floor_sum += t.points;
    }
    let mut order: Vec<usize> = (0..terms.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(terms[i].value * terms[i].weight % 100), i));
    for &i in order.iter().take((score - floor_sum).max(0) as usize) {
        terms[i].points += 1;
    }
    score
}

pub fn rank_place(trip: &Trip, p: &Place, has_interests: bool) -> Ranked {
    let weights: Vec<u8> = trip.members.iter().map(|m| member_weight(m, p.tags)).collect();
    let distance_m = trip.stay.as_ref().map(|s| i64::from(travel::straight_m(s, p)));
    let mut terms = vec![
        Term { key: "interest", value: interest_value(&weights, has_interests), weight: W_INTEREST, points: 0 },
        Term {
            key: "budget",
            value: budget_value(p.cost_cents, trip.daily_budget_cents, trip.pace.max_stops() as i64),
            weight: W_BUDGET,
            points: 0,
        },
        Term { key: "distance", value: distance_value(distance_m), weight: W_DISTANCE, points: 0 },
        Term { key: "rating", value: (i64::from(p.rating_tenths) * 2).clamp(0, 100), weight: W_RATING, points: 0 },
    ];
    let score = apportion(&mut terms);
    let members = trip
        .members
        .iter()
        .zip(&weights)
        .map(|(m, w)| MemberMatch { member_id: m.id, weight: *w, value: div_round(100 * i64::from(*w), 3) })
        .collect();
    Ranked { score, distance_m, terms, members }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankSort {
    Match,
    Distance,
    Rating,
}

/// Sort ranked places in place: match = score desc; distance asc (null last); rating desc; ties by id.
pub fn sort_ranked(items: &mut [(&Place, Ranked)], sort: RankSort) {
    match sort {
        RankSort::Match => items.sort_by_key(|(p, r)| (std::cmp::Reverse(r.score), p.id)),
        RankSort::Distance => items.sort_by_key(|(p, r)| (r.distance_m.unwrap_or(i64::MAX), p.id)),
        RankSort::Rating => items.sort_by_key(|(p, r)| (std::cmp::Reverse(p.rating_tenths), std::cmp::Reverse(r.score), p.id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::testutil::{place, trip};
    use crate::domain::{Kind, Member, Pace};

    #[test]
    fn interest_is_fair_mean_of_min_and_mean() {
        assert_eq!(interest_value(&[3, 3], true), 100);
        assert_eq!(interest_value(&[3, 0], true), 25); // 0.5*0 + 0.5*0.5
        assert_eq!(interest_value(&[2], true), 67);
        assert_eq!(interest_value(&[], true), 0);
        assert_eq!(interest_value(&[3], false), 0);
    }

    #[test]
    fn budget_and_distance_terms() {
        assert_eq!(budget_value(5000, 20_000, 4), 100);
        assert_eq!(budget_value(7500, 20_000, 4), 50);
        assert_eq!(budget_value(20_000, 20_000, 4), 0);
        assert_eq!(budget_value(0, 0, 4), 100);
        assert_eq!(distance_value(None), 50);
        assert_eq!(distance_value(Some(0)), 100);
        assert_eq!(distance_value(Some(3000)), 50);
        assert_eq!(distance_value(Some(9000)), 0);
    }

    #[test]
    fn points_sum_to_score_with_member_breakdown() {
        let stay = place(100, Kind::Stay, 0.0, 0.0, &[], 0, 60);
        let members = vec![
            Member::new(1, "A", 540, 8000).with("food", 3).with("art", 1),
            Member::new(2, "B", 540, 8000).with("art", 2),
        ];
        let t = trip(Some(stay), members, 2, Pace::Balanced);
        for (i, tags) in [&["food"][..], &["art", "design"], &["beach"], &["food", "art"]].iter().enumerate() {
            let mut p = place(i as i64 + 1, Kind::Food, 700.0 * i as f64, 333.0, tags, 1234 * i as i64, 60);
            p.rating_tenths = 37 + i as i32;
            let r = rank_place(&t, &p, true);
            assert_eq!(r.terms.iter().map(|t| t.points).sum::<i64>(), r.score, "{r:?}");
            assert_eq!(r.terms.iter().map(|t| t.weight).sum::<i64>(), 100);
            assert_eq!(r.members.len(), 2);
        }
        let p = place(9, Kind::Food, 0.0, 0.0, &["food", "art"], 0, 60);
        let r = rank_place(&t, &p, true);
        assert_eq!(r.members[0], MemberMatch { member_id: 1, weight: 3, value: 100 });
        assert_eq!(r.members[1], MemberMatch { member_id: 2, weight: 2, value: 67 });
        assert_eq!(r.distance_m, Some(0));
    }

    #[test]
    fn sort_orders_are_deterministic() {
        let t = trip(None, vec![], 1, Pace::Balanced);
        let a = place(2, Kind::Food, 0.0, 0.0, &[], 0, 60);
        let b = place(1, Kind::Food, 0.0, 0.0, &[], 0, 60);
        let mut v = vec![(&a, rank_place(&t, &a, false)), (&b, rank_place(&t, &b, false))];
        sort_ranked(&mut v, RankSort::Match);
        assert_eq!(v[0].0.id, 1);
    }
}
