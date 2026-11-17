//! Simulated test taker (ADR §7) and an in-memory CAT runner used by the seed and tests.

use rand::Rng;

use super::cat::{self, PoolItem, Selection, StopReason, STREAM_SIM};

/// The simulated answer for (true θ, item b, answer index) at a given seq.
/// Correct iff u < P(θ*, b); otherwise a uniform pick among the 3 other choices.
pub fn answer(true_theta: f64, b: f64, answer_index: i16, sim_seed: i64, seq: i16) -> (i16, bool) {
    let mut rng = cat::rng_for(sim_seed, seq, STREAM_SIM);
    let u: f64 = rng.gen();
    if u < cat::p_correct(true_theta, b) {
        (answer_index, true)
    } else {
        let others: Vec<i16> = (0..4).filter(|&c| c != answer_index).collect();
        let pick = others[rng.gen_range(0..others.len())];
        (pick, false)
    }
}

/// Engine snapshot for a session.
#[derive(Debug, Clone, Copy)]
pub struct EngineConfig {
    pub prior_mean: f64,
    pub prior_sd: f64,
    pub start_theta: f64,
    pub se_target: f64,
    pub min_items: i16,
    pub max_items: i16,
    pub selection_seed: i64,
}

/// One answered step of an in-memory run.
#[derive(Debug, Clone)]
pub struct RunStep {
    pub seq: i16,
    pub selection: Selection,
    pub choice_index: i16,
    pub correct: bool,
    pub theta_after: f64,
    pub se_after: f64,
}

#[derive(Debug, Clone)]
pub struct RunResult {
    pub steps: Vec<RunStep>,
    pub theta: f64,
    pub se: f64,
    pub stop: StopReason,
}

/// Run a whole CAT in memory. `answer_of(item_index_in_pool)` gives the answer index of an item.
pub fn run(
    cfg: &EngineConfig,
    pool: &[PoolItem],
    answer_index: &dyn Fn(&uuid::Uuid) -> i16,
    true_theta: f64,
    sim_seed: i64,
) -> Option<RunResult> {
    let mut remaining: Vec<PoolItem> = pool.to_vec();
    let mut answers: Vec<(f64, bool)> = Vec::new();
    let mut steps: Vec<RunStep> = Vec::new();
    let mut theta = cfg.start_theta;
    let mut se = cfg.prior_sd;
    let mut prev = None;
    let mut seq: i16 = 1;
    let mut sel = cat::select(&remaining, theta, se, prev, cfg.selection_seed, seq)?;
    loop {
        let pos = remaining.iter().position(|i| i.id == sel.item_id)?;
        let item = remaining.swap_remove(pos);
        let (choice, correct) = answer(true_theta, item.b, answer_index(&item.id), sim_seed, seq);
        answers.push((item.b, correct));
        let (t, s) = cat::eap(cfg.prior_mean, cfg.prior_sd, &answers);
        theta = t;
        se = s;
        prev = Some(item.domain);
        steps.push(RunStep { seq, selection: sel, choice_index: choice, correct, theta_after: t, se_after: s });
        if let Some(stop) = cat::stop_before_selection(seq, se, cfg.min_items, cfg.max_items, cfg.se_target) {
            return Some(RunResult { steps, theta, se, stop });
        }
        seq += 1;
        match cat::select(&remaining, theta, se, prev, cfg.selection_seed, seq) {
            Some(s) => sel = s,
            None => return Some(RunResult { steps, theta, se, stop: StopReason::PoolExhausted }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::items;
    use rand::SeedableRng;

    #[test]
    fn simulator_answers_follow_probability() {
        let mut right = 0;
        for s in 0..4000 {
            let (c, ok) = answer(1.0, 0.0, 2, s, 1);
            if ok {
                assert_eq!(c, 2);
                right += 1;
            } else {
                assert_ne!(c, 2);
            }
        }
        let p = right as f64 / 4000.0;
        assert!((p - cat::p_correct(1.0, 0.0)).abs() < 0.03, "p {p}");
        assert_eq!(answer(0.3, 0.1, 1, 99, 4), answer(0.3, 0.1, 1, 99, 4));
    }

    #[test]
    fn simulator_recovers_true_theta() {
        let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(42);
        let bank = items::generate_bank(&mut rng, 800);
        let pool: Vec<PoolItem> = bank
            .iter()
            .filter(|i| i.grade_min <= 4 && i.grade_max >= 1)
            .map(|i| PoolItem { id: i.id, code: i.code_hint.clone(), domain: i.domain, b: i.b, seen_recently: false })
            .collect();
        let keys: std::collections::HashMap<uuid::Uuid, i16> =
            bank.iter().map(|i| (i.id, i.answer_index)).collect();
        let key = |id: &uuid::Uuid| keys.get(id).copied().unwrap_or(0);
        let mut total_err = 0.0;
        let runs = 200;
        for r in 0..runs {
            let true_theta = -2.0 + 4.0 * (r as f64) / (runs as f64 - 1.0);
            let cfg = EngineConfig {
                prior_mean: 0.0,
                prior_sd: 1.0,
                start_theta: 0.0,
                se_target: cat::se_target(crate::engine::TestKind::Screening),
                min_items: 10,
                max_items: 30,
                selection_seed: r as i64 * 7919,
            };
            let res = run(&cfg, &pool, &key, true_theta, r as i64 * 104_729).expect("run");
            assert!(res.steps.len() >= 10 && res.steps.len() <= 30);
            total_err += (res.theta - true_theta).abs();
        }
        let mae = total_err / runs as f64;
        assert!(mae < 0.35, "mean abs error {mae}");
    }

    #[test]
    fn runs_are_reproducible() {
        let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(1);
        let bank = items::generate_bank(&mut rng, 300);
        let pool: Vec<PoolItem> = bank
            .iter()
            .map(|i| PoolItem { id: i.id, code: i.code_hint.clone(), domain: i.domain, b: i.b, seen_recently: false })
            .collect();
        let cfg = EngineConfig {
            prior_mean: 0.0,
            prior_sd: 1.0,
            start_theta: 0.0,
            se_target: 0.3,
            min_items: 6,
            max_items: 12,
            selection_seed: 5,
        };
        let a = run(&cfg, &pool, &|_| 0, 0.5, 9).expect("run");
        let b = run(&cfg, &pool, &|_| 0, 0.5, 9).expect("run");
        assert_eq!(a.steps.len(), b.steps.len());
        assert_eq!(a.theta, b.theta);
    }
}
