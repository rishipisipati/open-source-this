//! Fogline engine: all domain logic, no I/O, no clock, no async.
//!
//! Callers pass packets, ticks and wall-clock values in; everything here is pure and
//! deterministic. Modules follow ADR-001 section 1.

pub mod bench;
pub mod constants;
pub mod derive;
pub mod gsi;
pub mod moments;
pub mod networth;
pub mod sim;
pub mod tick;

use bench::BenchContext;
use derive::{Aggregates, Curves, Death, Purchase, Series};
use moments::{Moment, Thresholds};
use tick::{Inventory, Tick};

/// Everything computed for one match from its ticks and inventory log.
#[derive(Debug, Clone)]
pub struct Analysis {
    pub series: Series,
    pub deaths: Vec<Death>,
    pub purchases: Vec<Purchase>,
    pub aggregates: Aggregates,
    pub curves: Curves,
    pub moments: Vec<Moment>,
}

/// Full analysis used at finalization (`live = false`) and by the live view (`live = true`).
pub fn analyze(
    ticks: &[Tick],
    inventory_log: &[(i32, Inventory)],
    thresholds: &Thresholds,
    bench: &BenchContext,
    live: bool,
) -> Analysis {
    let series = derive::build_series(ticks, inventory_log);
    let deaths = derive::deaths(&series);
    let purchases = derive::first_purchases(inventory_log);
    let aggregates = derive::aggregates(ticks, &series, &deaths);
    let curves = derive::curves(&series);
    let moments = moments::detect(&moments::Input {
        series: &series,
        deaths: &deaths,
        purchases: &purchases,
        thresholds,
        bench,
        live,
    });
    Analysis {
        series,
        deaths,
        purchases,
        aggregates,
        curves,
        moments,
    }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::gsi::Packet;
    use crate::sim::{Profile, SimConfig, Simulator};
    use crate::tick::{Normalizer, Pushed, SecondBuffer};

    /// Runs a simulated match through parse -> normalize -> analyze, like the server does.
    fn simulate(seed: u64, hero: i32, profile: Profile) -> Analysis {
        let sim = Simulator::new(SimConfig {
            seed,
            hero_id: Some(hero),
            profile,
            match_key: "k".into(),
            token: "t".into(),
        });
        let Ok(sim) = sim else { panic!("sim") };
        let mut norm = Normalizer::default();
        let mut buf = SecondBuffer::default();
        let mut ticks = Vec::new();
        let mut inv: Vec<(i32, Inventory)> = Vec::new();
        let keep = |f: tick::Frame, ticks: &mut Vec<Tick>, inv: &mut Vec<(i32, Inventory)>| {
            if inv.last().map(|l| &l.1) != Some(&f.inventory) {
                inv.push((f.tick.t, f.inventory.clone()));
            }
            ticks.push(f.tick);
        };
        for p in sim {
            let bytes = serde_json::to_vec(&p.payload).unwrap_or_default();
            let pkt = Packet::from_slice(&bytes).unwrap_or_default();
            if !pkt.has_game_sections() || pkt.phase() == gsi::Phase::Other {
                continue;
            }
            if let Some(f) = norm.frame(&pkt) {
                if let Pushed::Finished(done) = buf.push(f) {
                    keep(*done, &mut ticks, &mut inv);
                }
            }
        }
        if let Some(f) = buf.take() {
            keep(f, &mut ticks, &mut inv);
        }
        analyze(
            &ticks,
            &inv,
            &Thresholds::default(),
            &BenchContext::default(),
            false,
        )
    }

    #[test]
    fn simulated_match_end_to_end() {
        let a = simulate(99, 11, Profile::normal());
        assert!(a.series.duration >= sim::MIN_DURATION_S);
        assert!(a.series.gaps.is_empty());
        assert!(
            a.aggregates.lh10.is_some_and(|v| (25..=90).contains(&v)),
            "lh10 {:?}",
            a.aggregates.lh10
        );
        assert!(
            a.aggregates.net_worth_end > 10_000,
            "nw {}",
            a.aggregates.net_worth_end
        );
        assert_eq!(a.deaths.len() as i32, a.aggregates.deaths);
        assert!(a.purchases.iter().any(|p| p.name == "item_black_king_bar"));
        assert_eq!(a.curves.nw_per_min.len() as i32, a.series.duration / 60 + 1);
    }

    #[test]
    fn bad_game_has_many_moments() {
        let normal = simulate(5, 8, Profile::normal());
        let bad = simulate(5, 8, Profile::bad_game());
        let count = |a: &Analysis| {
            a.moments
                .iter()
                .map(|m| m.kind.as_str())
                .collect::<Vec<_>>()
        };
        eprintln!("normal {:?}\nbad {:?}", count(&normal), count(&bad));
        assert!(bad.moments.len() > normal.moments.len());
        assert!(
            bad.moments.len() >= 6,
            "bad game moments {}",
            bad.moments.len()
        );
    }
}
