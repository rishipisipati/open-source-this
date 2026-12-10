//! Ideal next step (strategy: distribute, combine per side, x terms left, constants right,
//! divide). Drives the three hint levels, the expected skill for crediting errors, the ideal
//! solution path shown in the template preview, and the simulator's correct moves.

use super::check::{prepare, Prepared, Side};
use super::expr::{join_sides, render, render_lin, render_terms, Lin, ParseError, Style};
use super::rational::{MathError, Rational};
use super::skills::{SkillCode, StepKind};

#[derive(Debug, Clone, PartialEq)]
pub struct IdealStep {
    pub kind: StepKind,
    pub skill: SkillCode,
    /// The next line, ASCII input syntax.
    pub text: String,
    pub display: String,
    /// Hint level 1.
    pub goal: String,
    /// Hint level 2.
    pub action: String,
}

impl IdealStep {
    pub fn hint(&self, level: u8) -> String {
        match level {
            1 => self.goal.clone(),
            2 => self.action.clone(),
            _ => format!("Next line: {}", self.display),
        }
    }
}

fn step(kind: StepKind, skill: SkillCode, l: &str, r: &str, goal: &str, action: String) -> IdealStep {
    let text = join_sides(l, r, Style::Text);
    let display = prepare(&text).map(|p| p.display()).unwrap_or_else(|_| text.clone());
    IdealStep { kind, skill, text, display, goal: goal.into(), action }
}

fn lin_text(l: Lin) -> String {
    render_lin(l, Style::Text)
}

/// The next ideal step, or None when the line is already "x = c" (or has no single solution).
pub fn next_step(p: &Prepared) -> Result<Option<IdealStep>, MathError> {
    if p.is_solved_form() {
        return Ok(None);
    }
    // 1. Distribute.
    if let Some(site) = p.l.sites.first().or(p.r.sites.first()) {
        let side_text = |s: &Side| if s.sites.is_empty() { s.text() } else { render_terms(&s.terms, Style::Text) };
        let action = if site.factor == "\u{2212}" {
            "Action: change the sign of every term inside the parentheses.".to_string()
        } else if site.divide {
            format!("Action: divide every term inside the parentheses by {}.", site.factor)
        } else {
            format!("Action: multiply every term inside the parentheses by {}.", site.factor)
        };
        return Ok(Some(step(
            StepKind::Distribute,
            SkillCode::Distribute,
            &side_text(&p.l),
            &side_text(&p.r),
            "Goal: remove the parentheses.",
            action,
        )));
    }
    // 2. Combine like terms / simplify numbers on each side.
    let messy = |s: &Side| s.needs_combine() || s.const_ops > 0;
    if messy(&p.l) || messy(&p.r) {
        let side_text = |s: &Side| if messy(s) { lin_text(s.lin) } else { render(&s.expr, Style::Text) };
        let combine = p.l.needs_combine() || p.r.needs_combine();
        let (kind, skill, goal, action) = if combine {
            (
                StepKind::CombineLikeTerms,
                SkillCode::CombineLikeTerms,
                "Goal: combine like terms on each side.",
                "Action: add the x terms together and the numbers together on each side.",
            )
        } else {
            (
                StepKind::Simplify,
                SkillCode::SimplifyConstants,
                "Goal: simplify the numbers on each side.",
                "Action: work out the arithmetic so each number is written once, in lowest terms.",
            )
        };
        return Ok(Some(step(kind, skill, &side_text(&p.l), &side_text(&p.r), goal, action.into())));
    }
    let (l, r) = (p.l.lin, p.r.lin);
    // 3. Move x terms to the left.
    if !l.a.is_zero() && !r.a.is_zero() {
        if l.a == r.a {
            return Ok(None);
        }
        let q = Lin::xterm(r.a);
        let nl = l.sub(q)?;
        let nr = r.sub(q)?;
        let action = if r.a.is_negative() {
            format!("Action: add {} to both sides.", render_lin(q.neg()?, Style::Display))
        } else {
            format!("Action: subtract {} from both sides.", render_lin(q, Style::Display))
        };
        return Ok(Some(step(
            StepKind::AddXTerm,
            SkillCode::MoveVariableTerm,
            &lin_text(nl),
            &lin_text(nr),
            "Goal: get all the x terms on one side.",
            action,
        )));
    }
    let (xs, other, left) = if !l.a.is_zero() {
        (l, r, true)
    } else if !r.a.is_zero() {
        (r, l, false)
    } else {
        return Ok(None);
    };
    // 4. Constants to the other side.
    if !xs.b.is_zero() {
        let q = Lin::konst(xs.b);
        let nx = xs.sub(q)?;
        let no = other.sub(q)?;
        let action = if xs.b.is_negative() {
            format!("Action: add {} to both sides.", xs.b.neg()?.display())
        } else {
            format!("Action: subtract {} from both sides.", xs.b.display())
        };
        let (lt, rt) = if left { (lin_text(nx), lin_text(no)) } else { (lin_text(no), lin_text(nx)) };
        return Ok(Some(step(
            StepKind::AddConstant,
            SkillCode::AddSubConstant,
            &lt,
            &rt,
            "Goal: get the x term by itself on one side.",
            action,
        )));
    }
    // 5. Divide (or multiply) by the coefficient.
    let a = xs.a;
    let value = other.b.div(a)?;
    let skill = if a.is_negative() { SkillCode::DivideNegative } else { SkillCode::DivideCoefficient };
    let goal = "Goal: make the coefficient of x equal to 1.";
    if a == Rational::ONE {
        // Equivalent to "x = c" but not written that way ("x + 0 = 2", "1x = 5"): rewrite it.
        return Ok(Some(step(
            StepKind::Solved,
            SkillCode::StateSolution,
            "x",
            &value.text(),
            "Goal: write the answer as x = a number.",
            format!("Action: write x = {}.", value.display()),
        )));
    }
    let (kind, action) = if a.is_integer() {
        (StepKind::DivideBoth, format!("Action: divide both sides by {}.", a.display()))
    } else {
        (StepKind::MultiplyBoth, format!("Action: multiply both sides by {}.", a.recip()?.display()))
    };
    Ok(Some(step(kind, skill, "x", &value.text(), goal, action)))
}

/// Ideal solution path from `text` to "x = c" (at most 12 steps).
pub fn path(text: &str) -> Result<Vec<IdealStep>, PathError> {
    let mut out = Vec::new();
    let mut cur = prepare(text).map_err(PathError::Parse)?;
    for _ in 0..12 {
        match next_step(&cur).map_err(|_| PathError::Overflow)? {
            None => return Ok(out),
            Some(s) => {
                cur = prepare(&s.text).map_err(PathError::Parse)?;
                out.push(s);
            }
        }
    }
    Err(PathError::TooLong)
}

#[derive(Debug, Clone, PartialEq)]
pub enum PathError {
    Parse(ParseError),
    Overflow,
    TooLong,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::check::{check, Verdict};

    fn path_of(t: &str) -> Vec<(StepKind, String)> {
        path(t).unwrap().into_iter().map(|s| (s.kind, s.display)).collect()
    }

    #[test]
    fn unsimplified_solved_forms_get_a_final_step() {
        for t in ["x+0=2", "0+x=5", "1x=5", "1*x=5", "5=1x"] {
            let p = path(t).unwrap();
            let last = p.last().unwrap();
            assert_eq!(last.kind, StepKind::Solved, "{t}");
            assert!(prepare(&last.text).unwrap().is_solved_form(), "{t}");
        }
    }

    #[test]
    fn strategy_paths() {
        use StepKind::*;
        assert_eq!(
            path_of("3(x-2)=2x+7"),
            vec![(Distribute, "3x − 6 = 2x + 7".into()), (AddXTerm, "x − 6 = 7".into()), (AddConstant, "x = 13".into())]
        );
        assert_eq!(
            path_of("3(x-2)=12"),
            vec![(Distribute, "3x − 6 = 12".into()), (AddConstant, "3x = 18".into()), (DivideBoth, "x = 6".into())]
        );
        assert_eq!(path_of("x/3+2=5"), vec![(AddConstant, "x/3 = 3".into()), (MultiplyBoth, "x = 9".into())]);
        assert_eq!(path_of("7=2x+1"), vec![(AddConstant, "6 = 2x".into()), (DivideBoth, "x = 3".into())]);
        assert_eq!(path_of("2x+3x-4=6"), vec![(CombineLikeTerms, "5x − 4 = 6".into()), (AddConstant, "5x = 10".into()), (DivideBoth, "x = 2".into())]);
        assert_eq!(path_of("-3x=7"), vec![(DivideBoth, "x = −7/3".into())]);
        assert_eq!(path_of("x=12/4"), vec![(Simplify, "x = 3".into())]);
        assert!(path_of("x=5").is_empty());
        assert_eq!(path_of("5-(x+2)=1")[0].1, "5 − x − 2 = 1");
    }

    #[test]
    fn hints_name_the_move() {
        let p = prepare("3x-6=2x+7").unwrap();
        let s = next_step(&p).unwrap().unwrap();
        assert_eq!(s.hint(1), "Goal: get all the x terms on one side.");
        assert_eq!(s.hint(2), "Action: subtract 2x from both sides.");
        assert_eq!(s.hint(3), "Next line: x − 6 = 7");
        assert_eq!(s.skill, SkillCode::MoveVariableTerm);
        let s = next_step(&prepare("-2x-4=8").unwrap()).unwrap().unwrap();
        assert_eq!(s.action, "Action: add 4 to both sides.");
        let s = next_step(&prepare("-2x=12").unwrap()).unwrap().unwrap();
        assert_eq!((s.action.as_str(), s.skill), ("Action: divide both sides by −2.", SkillCode::DivideNegative));
    }

    #[test]
    fn every_ideal_step_is_accepted_by_the_checker() {
        for start in ["3(x-2)=2x+7", "-2(x+4)=10", "5-(x+2)=1", "2x+3=5x-9", "x/4-3=2", "4x-(x-5)=2x+1", "7=2x+1", "2x/3=4", "2x+3=3x+5"] {
            let mut cur = prepare(start).unwrap();
            while let Some(s) = next_step(&cur).unwrap() {
                let n = prepare(&s.text).unwrap();
                let v = check(&cur, &n).unwrap();
                match v {
                    Verdict::Accepted { kind, solved, .. } => {
                        assert!(solved || kind == s.kind, "{} -> {}: {kind:?} vs ideal {:?}", cur.display(), s.display, s.kind)
                    }
                    other => panic!("{} -> {}: {other:?}", cur.display(), s.display),
                }
                cur = n;
            }
            assert!(cur.is_solved_form());
        }
    }

    /// Sweep many generated shapes: every ideal step (= hint level 3) is accepted by the checker,
    /// keeps the solution set, the path ends in solved form, and a perturbed line is rejected.
    #[test]
    fn sweep_paths_are_valid_and_perturbations_rejected() {
        let r = [-7i64, -4, -3, -2, -1, 2, 3, 5, 6];
        let c = [-9i64, -4, 1, 3, 8];
        let mut cases = Vec::new();
        for &a in &r {
            for &b in &c {
                for &d in &r {
                    for &e in &c {
                        cases.push(format!("{a}(x+{b})={d}x+{e}").replace("+-", "-"));
                        cases.push(format!("{a}x+{b}={d}x+{e}").replace("+-", "-"));
                        cases.push(format!("{e}={a}x+{b}").replace("+-", "-"));
                        cases.push(format!("{a}x/{}+{b}={e}", d.abs()).replace("+-", "-"));
                        cases.push(format!("{b}-({a}x+{d})={e}").replace("+-", "-").replace("--", "+"));
                    }
                }
            }
        }
        for start in cases {
            let Ok(first) = prepare(&start) else { continue };
            if !matches!(first.sol, crate::domain::check::SolutionSet::One(_)) {
                continue;
            }
            let mut cur = first.clone();
            let mut n = 0;
            while let Some(s) = next_step(&cur).unwrap() {
                n += 1;
                assert!(n <= 12, "path too long for {start}");
                let nx = prepare(&s.text).unwrap_or_else(|e| panic!("{start}: unparsable ideal {} ({e:?})", s.text));
                match check(&cur, &nx).unwrap() {
                    Verdict::Accepted { .. } => {}
                    other => panic!("{start}: {} -> {}: {other:?}", cur.display(), s.display),
                }
                assert_eq!(nx.sol, first.sol, "{start}: solution changed at {}", s.display);
                cur = nx;
            }
            assert!(cur.is_solved_form(), "{start} ended at {}", cur.display());
            // A wrong answer is never accepted.
            let wrong = prepare("x=1234567/7").unwrap();
            assert!(matches!(check(&first, &wrong).unwrap(), Verdict::Rejected { .. }), "{start}");
        }
    }
}
