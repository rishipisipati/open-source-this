//! Classroom simulator policy. Simulated students have hidden skill states; each tick a seeded
//! ChaCha stream (per seed, class and tick) decides who acts and what they do: the ideal next
//! line, a wrong line produced by a misconception rule, a hint, or a jump to the answer. The
//! actions go through the same tutoring core as real students.

use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};

use super::check::prepare;
use super::expr::{join_sides, render_lin, Lin, Style};
use super::ideal::path;
use super::rational::Rational;
use super::skills::SkillCode;
use super::tutor;

pub const TICK_MS: u64 = 2000;
pub const WORKSPACES: usize = 4;

pub fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The RNG for one tick of one class: reproducible after a restart.
pub fn tick_rng(seed: i64, class_id: i64, tick: i64) -> ChaCha8Rng {
    ChaCha8Rng::seed_from_u64(splitmix64((seed as u64) ^ ((class_id as u64) << 32) ^ (tick as u64)))
}

pub fn unit(rng: &mut impl RngCore) -> f64 {
    (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64
}

/// Hidden state of a simulated student.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Probability of knowing each skill, indexed by `SkillCode::index`.
    pub known: [f64; 8],
    /// Learning rate per practice opportunity.
    pub learn: f64,
    /// Problems solved in a workspace before moving to the next one.
    pub target: u32,
    /// Mean ticks between actions.
    pub pace: f64,
}

impl Profile {
    pub fn random(rng: &mut impl RngCore) -> Profile {
        // Skewed toward the middle and low end so a class has a real spread.
        let ability = unit(rng).powf(1.3);
        let mut known = [0.0; 8];
        for s in SkillCode::ALL {
            let hard = matches!(s, SkillCode::DivideNegative | SkillCode::MoveVariableTerm | SkillCode::Distribute);
            let base = 0.12 + 0.72 * ability - if hard { 0.12 } else { 0.0 };
            known[s.index()] = (base + (unit(rng) - 0.5) * 0.3).clamp(0.03, 0.97);
        }
        Profile {
            known,
            learn: 0.002 + 0.02 * ability * (0.5 + unit(rng)),
            target: 4 + (rng.next_u64() % 6) as u32,
            pace: 3.0 + 6.0 * unit(rng),
        }
    }

    pub fn p(&self, s: SkillCode) -> f64 {
        self.known[s.index()]
    }

    fn practice(&mut self, s: Option<SkillCode>, weight: f64) {
        if let Some(s) = s {
            let k = &mut self.known[s.index()];
            *k += (1.0 - *k) * self.learn * weight;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OpenProblem {
    pub problem_id: i64,
    pub workspace_pos: usize,
    pub current: String,
    pub solution: Rational,
    pub line_no: i32,
    pub errors_on_line: u32,
    pub hints_on_line: u8,
    pub events_on_line: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimState {
    pub user_id: i64,
    pub profile: Profile,
    /// Current workspace position 1..4.
    pub ws_pos: usize,
    pub solved_in_ws: [u32; WORKSPACES],
    pub open: Option<OpenProblem>,
    /// Ticks before this one are spent idle (zoned out).
    pub idle_until: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Start { workspace_pos: usize, seed: u64 },
    Step(String),
    Hint(u8),
    Nothing,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Started(OpenProblem),
    Accepted { text: String, solved: bool, skill: Option<SkillCode> },
    Rejected { error: bool, skill: Option<SkillCode> },
    Hinted { level: u8, skill: Option<SkillCode> },
    Failed,
}

fn slip_line(ideal_text: &str) -> Option<String> {
    let p = prepare(ideal_text).ok()?;
    let r = p.r.lin.add(Lin::konst(Rational::ONE)).ok()?;
    Some(join_sides(&render_lin(p.l.lin, Style::Text), &render_lin(r, Style::Text), Style::Text))
}

/// Choose this tick's action for one student. Uses the RNG in a fixed order (determinism).
pub fn decide(rng: &mut impl RngCore, st: &mut SimState, tick: i64) -> Action {
    let act = unit(rng) < 1.0 / st.profile.pace.max(1.0);
    let zone_out = unit(rng);
    let r1 = unit(rng);
    let r2 = unit(rng);
    let r3 = unit(rng);
    let pick = rng.next_u64();
    if tick < st.idle_until || !act {
        return Action::Nothing;
    }
    if zone_out < 0.006 {
        st.idle_until = tick + 40 + (pick % 80) as i64;
        return Action::Nothing;
    }
    let Some(o) = &st.open else {
        let i = st.ws_pos.clamp(1, WORKSPACES) - 1;
        if st.solved_in_ws[i] >= st.profile.target && st.ws_pos < WORKSPACES {
            st.ws_pos += 1;
        }
        return Action::Start { workspace_pos: st.ws_pos, seed: pick >> 1 };
    };
    let Ok(Some(ideal)) = tutor::ideal(&o.current) else {
        return Action::Step(format!("x={}", o.solution.text()));
    };
    if o.hints_on_line >= 3 {
        return Action::Step(ideal.text);
    }
    if o.errors_on_line >= 2 && r1 < 0.5 {
        return Action::Hint(o.hints_on_line + 1);
    }
    let p = st.profile.p(ideal.skill);
    if r2 < p {
        let remaining = path(&o.current).map(|v| v.len()).unwrap_or(0);
        if (2..=3).contains(&remaining) && r3 < st.profile.p(SkillCode::StateSolution) * 0.5 {
            return Action::Step(format!("x={}", o.solution.text()));
        }
        return Action::Step(ideal.text);
    }
    if r2 < p + (1.0 - p) * 0.25 {
        return Action::Hint(o.hints_on_line + 1);
    }
    let wrong = match (prepare(&o.current), prepare(&ideal.text)) {
        (Ok(prev), Ok(next)) => super::check::misconception_lines(&prev, &next),
        _ => Vec::new(),
    };
    if wrong.is_empty() || r3 < 0.15 {
        return slip_line(&ideal.text).map_or(Action::Step(ideal.text), Action::Step);
    }
    let (_, line) = &wrong[(pick % wrong.len() as u64) as usize];
    Action::Step(line.clone())
}

/// Update the student's state after an action was executed.
pub fn apply(st: &mut SimState, outcome: Outcome) {
    match outcome {
        Outcome::Started(o) => {
            st.ws_pos = o.workspace_pos;
            st.open = Some(o);
        }
        Outcome::Accepted { text, solved, skill } => {
            st.profile.practice(skill, 1.0);
            if solved {
                if let Some(o) = st.open.take() {
                    let i = o.workspace_pos.clamp(1, WORKSPACES) - 1;
                    st.solved_in_ws[i] += 1;
                }
            } else if let Some(o) = st.open.as_mut() {
                o.current = text;
                o.line_no += 1;
                o.errors_on_line = 0;
                o.hints_on_line = 0;
                o.events_on_line = 0;
            }
        }
        Outcome::Rejected { error, skill } => {
            st.profile.practice(skill, 0.3);
            if let Some(o) = st.open.as_mut() {
                if error {
                    o.errors_on_line += 1;
                }
                o.events_on_line += 1;
            }
        }
        Outcome::Hinted { level, skill } => {
            st.profile.practice(skill, 0.5);
            if let Some(o) = st.open.as_mut() {
                o.hints_on_line = level;
                o.events_on_line += 1;
            }
        }
        Outcome::Failed => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(ability_seed: u64) -> SimState {
        let mut rng = ChaCha8Rng::seed_from_u64(ability_seed);
        SimState {
            user_id: 1,
            profile: Profile::random(&mut rng),
            ws_pos: 1,
            solved_in_ws: [0; 4],
            open: Some(OpenProblem {
                problem_id: 1,
                workspace_pos: 3,
                current: "3(x-2)=2x+7".into(),
                solution: Rational::int(13),
                line_no: 1,
                errors_on_line: 0,
                hints_on_line: 0,
                events_on_line: 0,
            }),
            idle_until: 0,
        }
    }

    #[test]
    fn same_seed_same_actions() {
        let run = || {
            let mut st = state(3);
            (0..200).map(|t| decide(&mut tick_rng(42, 1, t), &mut st, t)).collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn actions_go_through_the_engine_and_finish_problems() {
        let mut st = state(11);
        st.profile.pace = 1.0;
        let mut errors = 0;
        let mut solved = 0;
        for t in 0..400 {
            let mut rng = tick_rng(7, 2, t);
            match decide(&mut rng, &mut st, t) {
                Action::Step(text) => {
                    let cur = st.open.as_ref().map(|o| o.current.clone()).unwrap_or_default();
                    let ev = tutor::evaluate(&cur, &text).unwrap();
                    if ev.accepted() {
                        if ev.solved() {
                            solved += 1;
                        }
                        apply(&mut st, Outcome::Accepted { text, solved: ev.solved(), skill: ev.credited });
                    } else {
                        errors += usize::from(ev.is_error());
                        apply(&mut st, Outcome::Rejected { error: ev.is_error(), skill: ev.expected });
                    }
                }
                Action::Hint(level) => apply(&mut st, Outcome::Hinted { level, skill: None }),
                Action::Start { .. } => apply(
                    &mut st,
                    Outcome::Started(OpenProblem {
                        problem_id: 2,
                        workspace_pos: 3,
                        current: "-2(x+4)=10".into(),
                        solution: Rational::int(-9),
                        line_no: 1,
                        errors_on_line: 0,
                        hints_on_line: 0,
                        events_on_line: 0,
                    }),
                ),
                Action::Nothing => {}
            }
        }
        assert!(solved >= 2, "solved {solved}");
        assert!(errors >= 1, "errors {errors}");
    }
}
