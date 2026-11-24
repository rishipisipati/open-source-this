//! Load evaluation: arrival vs runout, ullage fit per compartment, shift hours, landed cost.

use chrono::{DateTime, Utc};
use std::collections::BTreeMap;

use super::buy::PriceInfo;
use super::geo::{route_freight, LatLon};
use super::money::cents;
use super::projection::{TankParams, TankProjection};
use super::trip::{plan_trip, Stop, Trip};
use super::{minutes_between, PlanSettings};
use crate::model::{
    EvalCompartment, EvalDrop, EvalLanded, EvalShift, Evaluation, Issue, IssueCode, Severity,
};

#[derive(Debug, Clone)]
pub struct DropCtx {
    pub site_id: i64,
    pub tank_id: i64,
    pub label: String,
    pub pos: LatLon,
    pub params: TankParams,
    /// Projection including in-flight and other assigned planned loads (not this one).
    pub projection: Option<TankProjection>,
    /// (position, gallons) for this drop.
    pub compartments: Vec<(i16, i32)>,
}

#[derive(Debug, Clone)]
pub struct OtherLoad {
    pub code: String,
    pub start_at: DateTime<Utc>,
    pub end_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy)]
pub struct ShiftCtx {
    pub id: i64,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub limit_minutes: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct LandedCtx {
    pub contract_id: Option<i64>,
    pub price: Option<PriceInfo>,
    pub tax_micros: i64,
    /// Allocation remaining excluding this load; None when there is no contract.
    pub allocation_remaining: Option<i64>,
    /// Best landed among rankable best-buy options for the first drop at this volume.
    pub best_landed: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct EvalInput<'a> {
    pub now: DateTime<Utc>,
    pub window: (DateTime<Utc>, DateTime<Utc>),
    pub settings: &'a PlanSettings,
    pub start_at: DateTime<Utc>,
    pub terminal_pos: LatLon,
    pub truck_code: &'a str,
    /// (position, capacity) of the truck's compartments.
    pub truck_compartments: &'a [(i16, i32)],
    pub drops: Vec<DropCtx>,
    /// Other placed loads on the same truck (excluding the evaluated load).
    pub others_on_truck: &'a [OtherLoad],
    pub shift: Option<ShiftCtx>,
    pub landed: LandedCtx,
}

pub fn hm(t: DateTime<Utc>) -> String {
    t.format("%H:%M").to_string()
}

pub fn fmt_minutes(m: i32) -> String {
    format!("{} h {:02} m", m / 60, m % 60)
}

fn fmt_gal(g: i32) -> String {
    let s = g.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if g < 0 {
        format!("-{out}")
    } else {
        out
    }
}

fn overlaps(a0: DateTime<Utc>, a1: DateTime<Utc>, b0: DateTime<Utc>, b1: DateTime<Utc>) -> bool {
    a0 < b1 && b0 < a1
}

/// Shift used minutes = this trip + other loads overlapping the shift (or plan window).
pub fn shift_used(
    others: &[OtherLoad],
    span: (DateTime<Utc>, DateTime<Utc>),
    this_minutes: i32,
) -> i32 {
    let others: i32 = others
        .iter()
        .filter(|o| overlaps(o.start_at, o.end_at, span.0, span.1))
        .map(|o| minutes_between(o.start_at, o.end_at).max(0))
        .sum();
    others.saturating_add(this_minutes)
}

/// Shift severity: red > limit (or no shift with work), amber > shift_amber_pct of limit.
pub fn shift_severity(used: i32, limit: Option<i32>, s: &PlanSettings) -> Severity {
    match limit {
        None if used > 0 => Severity::Red,
        None => Severity::Green,
        Some(l) if used > l => Severity::Red,
        Some(l) if i64::from(used) * 100 > i64::from(l) * i64::from(s.shift_amber_pct) => Severity::Amber,
        Some(_) => Severity::Green,
    }
}

pub fn evaluate(input: EvalInput<'_>) -> (Evaluation, Trip) {
    let s = input.settings;
    let stops: Vec<Stop> = input.drops.iter().map(|d| Stop { site_id: d.site_id, pos: d.pos }).collect();
    let trip = plan_trip(input.start_at, input.terminal_pos, &stops, s);
    let mut issues: Vec<Issue> = Vec::new();
    let mut worst = Severity::Green;

    // ---- placement (blocking)
    for o in input.others_on_truck {
        if overlaps(trip.start_at, trip.end_at, o.start_at, o.end_at) {
            issues.push(Issue {
                code: IssueCode::Overlap,
                message: format!("Overlaps {} on {} ({}-{}).", o.code, input.truck_code, hm(o.start_at), hm(o.end_at)),
                blocking: true,
            });
        }
    }
    if input.start_at < input.now {
        issues.push(Issue {
            code: IssueCode::BeforeNow,
            message: format!("Starts at {}, before sim now {}.", hm(input.start_at), hm(input.now)),
            blocking: true,
        });
    }
    if input.start_at < input.window.0 || input.start_at >= input.window.1 {
        issues.push(Issue {
            code: IssueCode::OutsideWindow,
            message: format!(
                "Starts outside the plan window {} {} to {} {}.",
                input.window.0.format("%b %d"),
                hm(input.window.0),
                input.window.1.format("%b %d"),
                hm(input.window.1)
            ),
            blocking: true,
        });
    }

    // ---- compartments and drops
    let truck: BTreeMap<i16, i32> = input.truck_compartments.iter().copied().collect();
    let mut comps: Vec<EvalCompartment> = Vec::new();
    let mut drops: Vec<EvalDrop> = Vec::new();
    let mut total_gal: i32 = 0;
    for (i, d) in input.drops.iter().enumerate() {
        let arrival = trip.arrivals.get(i).copied().unwrap_or(trip.end_at);
        let (projected, runout_at) = match &d.projection {
            Some(p) => (p.curve.gallons_at(arrival).min(d.params.capacity_gal), p.runout_at),
            None => (0, None),
        };
        let ullage = (d.params.capacity_gal - projected).max(0);
        let margin = runout_at.map(|r| minutes_between(arrival, r));
        let runout_severity = match (d.projection.is_some(), margin) {
            (false, _) => Severity::Amber,
            (true, None) => Severity::Green,
            (true, Some(m)) if m < 0 => Severity::Red,
            (true, Some(m)) if m < s.runout_amber_margin_minutes => Severity::Amber,
            _ => Severity::Green,
        };
        let mut sorted = d.compartments.clone();
        sorted.sort_by_key(|c| c.0);
        let mut remaining = ullage;
        let mut any_over = false;
        let mut delivered: i32 = 0;
        for (pos, gal) in sorted {
            let cap = truck.get(&pos).copied();
            let over_cap = match cap {
                Some(c) => (gal - c).max(0),
                None => gal,
            };
            let overflow = (gal - remaining.max(0)).max(0);
            remaining -= gal;
            let over_by = over_cap.max(overflow);
            match cap {
                None => issues.push(Issue {
                    code: IssueCode::CompartmentMissing,
                    message: format!("{} has no compartment {}.", input.truck_code, pos),
                    blocking: false,
                }),
                Some(c) if gal > c => issues.push(Issue {
                    code: IssueCode::CompartmentOverCapacity,
                    message: format!("Compartment {} holds {} gal; {} gal planned.", pos, fmt_gal(c), fmt_gal(gal)),
                    blocking: false,
                }),
                Some(_) => {}
            }
            any_over |= over_by > 0;
            delivered = delivered.saturating_add(gal);
            comps.push(EvalCompartment { position: pos, capacity_gal: cap, site_id: d.site_id, gallons: gal, over_by_gal: over_by });
        }
        total_gal = total_gal.saturating_add(delivered);
        let fits = delivered <= ullage;
        if !fits {
            issues.push(Issue {
                code: IssueCode::TankOverfill,
                message: format!(
                    "{} can take {} gal at {}; {} gal planned.",
                    d.label,
                    fmt_gal(ullage),
                    hm(arrival),
                    fmt_gal(delivered)
                ),
                blocking: false,
            });
        }
        let fit_severity = if fits && !any_over { Severity::Green } else { Severity::Red };
        worst = worst.max(runout_severity).max(fit_severity);
        drops.push(EvalDrop {
            site_id: d.site_id,
            tank_id: d.tank_id,
            arrival_at: arrival,
            runout_at,
            margin_minutes: margin,
            runout_severity,
            projected_gallons_at_arrival: projected,
            capacity_gal: d.params.capacity_gal,
            ullage_at_arrival_gal: ullage,
            delivered_gal: delivered,
            fits,
            fit_severity,
        });
    }
    comps.sort_by_key(|c| c.position);

    // ---- shift
    let span = input.shift.map_or(input.window, |sh| (sh.starts_at, sh.ends_at));
    let used = shift_used(input.others_on_truck, span, trip.duration_minutes);
    let shift_sev = shift_severity(used, input.shift.map(|sh| sh.limit_minutes), s);
    if input.shift.is_none() {
        issues.push(Issue {
            code: IssueCode::NoShift,
            message: format!("{} has no driver shift in the plan window.", input.truck_code),
            blocking: false,
        });
    }
    let mut shift_sev_final = shift_sev;
    if used > s.legal_max_duty_minutes {
        shift_sev_final = Severity::Red;
        issues.push(Issue {
            code: IssueCode::OverLegalMax,
            message: format!(
                "Duty {} exceeds the legal maximum of {}.",
                fmt_minutes(used),
                fmt_minutes(s.legal_max_duty_minutes)
            ),
            blocking: false,
        });
    }
    worst = worst.max(shift_sev_final);
    let shift = EvalShift {
        shift_id: input.shift.map(|sh| sh.id),
        used_minutes: used,
        limit_minutes: input.shift.map_or(0, |sh| sh.limit_minutes),
        legal_max_minutes: s.legal_max_duty_minutes,
        severity: shift_sev_final,
    };

    // ---- landed
    let positions: Vec<LatLon> = input.drops.iter().map(|d| d.pos).collect();
    let (why, freight) = route_freight(input.terminal_pos, &positions, s);
    let l = input.landed;
    let rack = l.price.map_or(0, |p| p.micros);
    let landed_micros = rack + freight + l.tax_micros;
    let best = l.best_landed.unwrap_or(landed_micros);
    let delta = landed_micros - best;
    let mut landed_sev = if delta > s.landed_amber_delta_micros { Severity::Amber } else { Severity::Green };
    if l.contract_id.is_none() {
        landed_sev = Severity::Red;
        issues.push(Issue {
            code: IssueCode::NoContract,
            message: "No supplier contract covers this terminal and product today.".into(),
            blocking: false,
        });
    }
    match l.price {
        None => {
            landed_sev = Severity::Red;
            issues.push(Issue {
                code: IssueCode::NoPriceToday,
                message: "No rack price is posted for this supplier and terminal.".into(),
                blocking: false,
            });
        }
        Some(p) if !p.is_today => {
            landed_sev = landed_sev.max(Severity::Amber);
            issues.push(Issue {
                code: IssueCode::NoPriceToday,
                message: "No rack price posted today; using the latest earlier price.".into(),
                blocking: false,
            });
        }
        Some(_) => {}
    }
    let remaining = l.allocation_remaining.unwrap_or(0);
    if l.contract_id.is_some() && remaining < i64::from(total_gal) {
        landed_sev = Severity::Red;
        issues.push(Issue {
            code: IssueCode::AllocationExceeded,
            message: format!(
                "Contract has {} gal left; this load needs {} gal.",
                fmt_gal(i32::try_from(remaining).unwrap_or(i32::MIN)),
                fmt_gal(total_gal)
            ),
            blocking: false,
        });
    }
    worst = worst.max(landed_sev);
    let landed = EvalLanded {
        contract_id: l.contract_id,
        rack_micros: rack,
        freight_micros: freight,
        tax_micros: l.tax_micros,
        landed_micros,
        best_landed_micros: best,
        delta_vs_best_micros: delta,
        total_cents: cents(rack, total_gal) + cents(freight, total_gal) + cents(l.tax_micros, total_gal),
        allocation_remaining_gal: remaining,
        severity: landed_sev,
        why,
    };

    if issues.iter().any(|i| i.blocking) {
        worst = Severity::Red;
    }
    let eval = Evaluation {
        overall: worst,
        evaluated_at: input.now,
        trip: trip.to_eval(),
        drops,
        compartments: comps,
        shift,
        landed,
        issues,
    };
    (eval, trip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::projection::project;
    use chrono::Duration;

    fn ts(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).unwrap()
    }

    const PARAMS: TankParams = TankParams { capacity_gal: 12_000, safety_gal: 2_400, target_drop_gal: 9_000 };
    const TRUCK: [(i16, i32); 5] = [(1, 1800), (2, 1800), (3, 1800), (4, 1800), (5, 1800)];

    fn base<'a>(
        s: &'a PlanSettings,
        start: &str,
        reading: i32,
        comps: Vec<(i16, i32)>,
        others: &'a [OtherLoad],
    ) -> EvalInput<'a> {
        let now = ts("2026-11-23T06:00:00Z");
        let proj = project(PARAMS, now, reading, &[600; 24], &[], now, Some(now + Duration::hours(30)));
        EvalInput {
            now,
            window: (ts("2026-11-23T04:00:00Z"), ts("2026-11-24T04:00:00Z")),
            settings: s,
            start_at: ts(start),
            terminal_pos: LatLon { lat: 41.0, lon: -87.0 },
            truck_code: "T-04",
            truck_compartments: &TRUCK,
            drops: vec![DropCtx {
                site_id: 12,
                tank_id: 31,
                label: "Northgate #12 Regular".into(),
                pos: LatLon { lat: 41.3, lon: -87.0 },
                params: PARAMS,
                projection: Some(proj),
                compartments: comps,
            }],
            others_on_truck: others,
            shift: Some(ShiftCtx {
                id: 40,
                starts_at: ts("2026-11-23T05:00:00Z"),
                ends_at: ts("2026-11-23T17:00:00Z"),
                limit_minutes: 720,
            }),
            landed: LandedCtx {
                contract_id: Some(4),
                price: Some(PriceInfo { id: 801, micros: 2_341_700, is_today: true }),
                tax_micros: 184_000,
                allocation_remaining: Some(118_000),
                best_landed: None,
            },
        }
    }

    #[test]
    fn green_when_it_fits_in_time() {
        let s = PlanSettings::default();
        // 9000 gal at 10 gal/min: runout at 06:00 + 900 min = 21:00
        let (e, trip) = evaluate(base(&s, "2026-11-23T06:15:00Z", 9_000, vec![(1, 1800), (2, 1800)], &[]));
        assert_eq!(e.overall, Severity::Green, "{:?}", e.issues);
        assert!(e.issues.is_empty());
        let d = &e.drops[0];
        assert_eq!(d.arrival_at, trip.arrivals[0]);
        assert_eq!(d.runout_at, Some(ts("2026-11-23T21:00:00Z")));
        assert!(d.fits);
        assert_eq!(d.delivered_gal, 3_600);
        assert_eq!(e.landed.landed_micros, e.landed.rack_micros + e.landed.freight_micros + e.landed.tax_micros);
        assert_eq!(e.landed.delta_vs_best_micros, 0);
        assert_eq!(e.shift.used_minutes, trip.duration_minutes);
        assert_eq!(e.trip.end_at, trip.end_at);
    }

    #[test]
    fn red_when_arriving_after_runout_and_overfill() {
        let s = PlanSettings::default();
        // 1000 gal: runout at 07:40; arrival later than that.
        let (e, _) = evaluate(base(&s, "2026-11-23T07:00:00Z", 1_000, vec![(1, 1800)], &[]));
        assert_eq!(e.drops[0].runout_severity, Severity::Red);
        assert!(e.drops[0].margin_minutes.unwrap_or(0) < 0);
        assert_eq!(e.overall, Severity::Red);
        // Nearly full tank: 11000 gal -> ullage ~1000 + drawdown; 3600 doesn't fit.
        let (e, _) = evaluate(base(&s, "2026-11-23T06:00:00Z", 12_000, vec![(1, 1800), (2, 1800), (3, 1800)], &[]));
        assert!(!e.drops[0].fits);
        assert_eq!(e.drops[0].fit_severity, Severity::Red);
        assert!(e.issues.iter().any(|i| i.code == IssueCode::TankOverfill && !i.blocking));
        // filled in position order: the first takes the remaining ullage, later ones overflow fully
        let ullage = e.drops[0].ullage_at_arrival_gal;
        assert_eq!(e.compartments[0].over_by_gal, 1800 - ullage);
        assert_eq!(e.compartments[2].over_by_gal, 1800);
    }

    #[test]
    fn compartment_capacity_and_missing() {
        let s = PlanSettings::default();
        let (e, _) = evaluate(base(&s, "2026-11-23T06:15:00Z", 3_000, vec![(1, 2000), (7, 500)], &[]));
        assert_eq!(e.compartments[0].over_by_gal, 200);
        assert_eq!(e.compartments[1].capacity_gal, None);
        assert_eq!(e.compartments[1].over_by_gal, 500);
        assert!(e.issues.iter().any(|i| i.code == IssueCode::CompartmentMissing));
        assert!(e.issues.iter().any(|i| i.code == IssueCode::CompartmentOverCapacity));
        assert_eq!(e.overall, Severity::Red);
    }

    #[test]
    fn blocking_overlap_before_now_outside_window() {
        let s = PlanSettings::default();
        let others = [OtherLoad {
            code: "L-1043".into(),
            start_at: ts("2026-11-23T07:00:00Z"),
            end_at: ts("2026-11-23T09:00:00Z"),
        }];
        let (e, _) = evaluate(base(&s, "2026-11-23T05:30:00Z", 9_000, vec![(1, 1800)], &others));
        let codes: Vec<IssueCode> = e.issues.iter().filter(|i| i.blocking).map(|i| i.code).collect();
        assert_eq!(codes, vec![IssueCode::Overlap, IssueCode::BeforeNow]);
        assert_eq!(e.overall, Severity::Red);
        let (e, _) = evaluate(base(&s, "2026-11-24T04:00:00Z", 9_000, vec![(1, 1800)], &[]));
        assert!(e.issues.iter().any(|i| i.code == IssueCode::OutsideWindow && i.blocking));
    }

    #[test]
    fn shift_and_landed_severities() {
        let s = PlanSettings::default();
        assert_eq!(shift_severity(600, Some(720), &s), Severity::Green);
        assert_eq!(shift_severity(700, Some(720), &s), Severity::Amber);
        assert_eq!(shift_severity(721, Some(720), &s), Severity::Red);
        assert_eq!(shift_severity(0, None, &s), Severity::Green);
        assert_eq!(shift_severity(10, None, &s), Severity::Red);
        let mut i = base(&s, "2026-11-23T06:15:00Z", 9_000, vec![(1, 1800)], &[]);
        i.shift = None;
        i.landed.best_landed = Some(2_000_000);
        i.landed.allocation_remaining = Some(100);
        let (e, _) = evaluate(i);
        assert_eq!(e.shift.severity, Severity::Red);
        assert!(e.landed.delta_vs_best_micros > 0);
        assert_eq!(e.landed.severity, Severity::Red);
        assert!(e.issues.iter().any(|x| x.code == IssueCode::NoShift));
        assert!(e.issues.iter().any(|x| x.code == IssueCode::AllocationExceeded));
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(fmt_gal(1_234_567), "1,234,567");
        assert_eq!(fmt_gal(-900), "-900");
        assert_eq!(fmt_minutes(910), "15 h 10 m");
    }
}
