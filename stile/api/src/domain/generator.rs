//! Template DSL: validate a pattern with placeholders, generate instances (derived placeholder
//! solved linearly so the solution lands in range), fold signs for rendering, attach ideal paths.

use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};

use super::check::{prepare, SolutionSet};
use super::expr::{contains_x, expand, lin_of, parse_pattern, render_equation, Equation, Expr, Style};
use super::ideal::{path, IdealStep};
use super::rational::Rational;
use super::skills::SkillCode;

pub const MAX_DRAWS: usize = 200;
pub const PREVIEW_COUNT: usize = 5;
pub const MAX_PLACEHOLDERS: usize = 6;
pub const RANGE_LIMIT: i64 = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamSpec {
    pub name: String,
    pub min: i64,
    pub max: i64,
    pub nonzero: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub pattern: String,
    pub params: Vec<ParamSpec>,
    pub derived: String,
    pub solution_min: i64,
    pub solution_max: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecError {
    pub field: &'static str,
    pub message: String,
    pub position: Option<usize>,
}

fn err(field: &'static str, message: impl Into<String>) -> SpecError {
    SpecError { field, message: message.into(), position: None }
}

#[derive(Debug, Clone)]
pub struct Instance {
    pub text: String,
    pub display: String,
    pub solution: Rational,
    pub path: Vec<IdealStep>,
}

#[derive(Debug, Clone)]
pub struct Compiled {
    eq: Equation,
    params: Vec<(char, ParamSpec)>,
    derived: char,
    solution: (i64, i64),
}

fn holes(e: &Expr, out: &mut Vec<(char, usize)>) {
    match e {
        Expr::Hole { name, pos } => out.push((*name, *pos)),
        Expr::Neg(i) | Expr::Paren(i) => holes(i, out),
        Expr::Add(l, r) | Expr::Sub(l, r) => {
            holes(l, out);
            holes(r, out);
        }
        Expr::Mul { l, r, .. } | Expr::Div { l, r, .. } => {
            holes(l, out);
            holes(r, out);
        }
        Expr::Num { .. } | Expr::X => {}
    }
}

fn in_divisor(e: &Expr, name: char, under: bool) -> bool {
    match e {
        Expr::Hole { name: n, .. } => under && *n == name,
        Expr::Neg(i) | Expr::Paren(i) => in_divisor(i, name, under),
        Expr::Add(l, r) | Expr::Sub(l, r) => in_divisor(l, name, under) || in_divisor(r, name, under),
        Expr::Mul { l, r, .. } => in_divisor(l, name, under) || in_divisor(r, name, under),
        Expr::Div { l, r, .. } => in_divisor(l, name, under) || in_divisor(r, name, true),
        Expr::Num { .. } | Expr::X => false,
    }
}

fn one_letter(s: &str) -> Option<char> {
    let mut it = s.chars();
    match (it.next(), it.next()) {
        (Some(c @ 'a'..='w'), None) => Some(c),
        _ => None,
    }
}

/// Validate a template (errors name the field and, for the pattern, a 1-based position).
pub fn compile(spec: &Spec) -> Result<Compiled, SpecError> {
    let n = spec.pattern.chars().count();
    if !(3..=120).contains(&n) {
        return Err(err("pattern", "Use 3 to 120 characters for the pattern."));
    }
    let eq = parse_pattern(&spec.pattern).map_err(|e| {
        let message = if e.message.starts_with("Pattern error") { e.message } else { format!("Pattern error: {}", e.message) };
        SpecError { field: "pattern", message, position: Some(e.position) }
    })?;
    if !contains_x(&eq.lhs) && !contains_x(&eq.rhs) {
        return Err(err("pattern", "Pattern error: the pattern needs an x."));
    }
    let mut hs = Vec::new();
    holes(&eq.lhs, &mut hs);
    holes(&eq.rhs, &mut hs);
    for (i, (name, pos)) in hs.iter().enumerate() {
        if hs[..i].iter().any(|(n, _)| n == name) {
            return Err(SpecError {
                field: "pattern",
                message: format!("Pattern error at character {pos}: {{{name}}} appears twice. Use each placeholder once."),
                position: Some(*pos),
            });
        }
    }
    if hs.len() > MAX_PLACEHOLDERS {
        return Err(err("pattern", format!("Pattern error: use at most {MAX_PLACEHOLDERS} placeholders.")));
    }
    if spec.params.len() > MAX_PLACEHOLDERS {
        return Err(err("params", format!("Use at most {MAX_PLACEHOLDERS} placeholders.")));
    }
    let mut params: Vec<(char, ParamSpec)> = Vec::new();
    for p in &spec.params {
        let Some(c) = one_letter(&p.name) else {
            return Err(err("params", "Placeholder names are one letter from a to w."));
        };
        if !hs.iter().any(|(n, _)| *n == c) {
            return Err(err("params", format!("{{{c}}} is not in the pattern. Remove it or add {{{c}}} to the pattern.")));
        }
        if params.iter().any(|(n, _)| *n == c) {
            return Err(err("params", format!("{{{c}}} has two ranges. Keep one.")));
        }
        if p.min.abs() > RANGE_LIMIT || p.max.abs() > RANGE_LIMIT {
            return Err(err("params", "Ranges must stay between −1000 and 1000."));
        }
        if p.min > p.max {
            return Err(err("params", format!("The range for {{{c}}} is empty: min is greater than max.")));
        }
        if p.nonzero && p.min == 0 && p.max == 0 {
            return Err(err("params", format!("{{{c}}} must be nonzero, but its range only contains 0.")));
        }
        params.push((c, p.clone()));
    }
    for (name, pos) in &hs {
        if !params.iter().any(|(n, _)| n == name) {
            return Err(SpecError {
                field: "pattern",
                message: format!("Pattern error at character {pos}: {{{name}}} has no range."),
                position: Some(*pos),
            });
        }
    }
    let derived = match one_letter(&spec.derived) {
        Some(c) if hs.iter().any(|(n, _)| *n == c) => c,
        _ => return Err(err("derived", "Pick the derived value from the placeholders in the pattern.")),
    };
    if in_divisor(&eq.lhs, derived, false) || in_divisor(&eq.rhs, derived, false) {
        return Err(err(
            "derived",
            format!("{{{derived}}} is a divisor, so it cannot be derived. Derive a placeholder that is a term or a coefficient."),
        ));
    }
    if spec.solution_min.abs() > RANGE_LIMIT || spec.solution_max.abs() > RANGE_LIMIT {
        return Err(err("solution", "The solution range must stay between −1000 and 1000."));
    }
    if spec.solution_min > spec.solution_max {
        return Err(err("solution", "The solution range is empty: min is greater than max."));
    }
    Ok(Compiled { eq, params, derived, solution: (spec.solution_min, spec.solution_max) })
}

fn draw(rng: &mut impl RngCore, min: i64, max: i64) -> i64 {
    let span = (max - min + 1).max(1) as u64;
    min + (rng.next_u64() % span) as i64
}

fn subst(e: &Expr, val: &dyn Fn(char) -> Option<Expr>, x: Option<&Expr>) -> Expr {
    let b = |i: &Expr| Box::new(subst(i, val, x));
    match e {
        Expr::Hole { name, .. } => val(*name).unwrap_or_else(|| e.clone()),
        Expr::X => x.cloned().unwrap_or(Expr::X),
        Expr::Num { .. } => e.clone(),
        Expr::Neg(i) => Expr::Neg(b(i)),
        Expr::Paren(i) => Expr::Paren(b(i)),
        Expr::Add(l, r) => Expr::Add(b(l), b(r)),
        Expr::Sub(l, r) => Expr::Sub(b(l), b(r)),
        Expr::Mul { l, r, implicit, pos } => Expr::Mul { l: b(l), r: b(r), implicit: *implicit, pos: *pos },
        Expr::Div { l, r, pos } => Expr::Div { l: b(l), r: b(r), pos: *pos },
    }
}

fn num_val(e: &Expr) -> Option<Rational> {
    match e {
        Expr::Num { value, .. } => Some(*value),
        _ => None,
    }
}

fn is_num(e: &Expr, v: i64) -> bool {
    num_val(e) == Some(Rational::int(v))
}

/// If `e` reads as a negative quantity, the same quantity with the sign removed.
fn negated(e: &Expr) -> Option<Expr> {
    match e {
        Expr::Num { value, .. } if value.is_negative() => value.neg().ok().map(Expr::num),
        Expr::Neg(i) => Some((**i).clone()),
        Expr::Mul { l, r, implicit, pos } => {
            let pos_l = negated(l)?;
            Some(if is_num(&pos_l, 1) { (**r).clone() } else { Expr::Mul { l: Box::new(pos_l), r: r.clone(), implicit: *implicit, pos: *pos } })
        }
        Expr::Div { l, r, pos } => Some(Expr::Div { l: Box::new(negated(l)?), r: r.clone(), pos: *pos }),
        _ => None,
    }
}

/// Fold signs and units after substitution: "x + −3" -> "x − 3", "1x" -> "x", "−1x" -> "−x",
/// "+ 0" dropped.
fn fold(e: Expr) -> Expr {
    let zero = || Expr::num(Rational::ZERO);
    match e {
        Expr::Add(l, r) => {
            let (l, r) = (fold(*l), fold(*r));
            if is_num(&r, 0) {
                l
            } else if is_num(&l, 0) {
                r
            } else if let Some(p) = negated(&r) {
                Expr::Sub(Box::new(l), Box::new(p))
            } else {
                Expr::Add(Box::new(l), Box::new(r))
            }
        }
        Expr::Sub(l, r) => {
            let (l, r) = (fold(*l), fold(*r));
            if is_num(&r, 0) {
                l
            } else if is_num(&l, 0) {
                fold(Expr::Neg(Box::new(r)))
            } else if let Some(p) = negated(&r) {
                Expr::Add(Box::new(l), Box::new(p))
            } else {
                Expr::Sub(Box::new(l), Box::new(r))
            }
        }
        Expr::Mul { l, r, implicit, pos } => {
            let (l, r) = (fold(*l), fold(*r));
            if is_num(&l, 0) || is_num(&r, 0) {
                zero()
            } else if is_num(&l, 1) {
                r
            } else if is_num(&l, -1) {
                fold(Expr::Neg(Box::new(r)))
            } else if is_num(&r, 1) {
                l
            } else {
                Expr::Mul { l: Box::new(l), r: Box::new(r), implicit, pos }
            }
        }
        Expr::Div { l, r, pos } => {
            let (l, r) = (fold(*l), fold(*r));
            if is_num(&r, 1) {
                l
            } else if is_num(&l, 0) {
                zero()
            } else if let Some(p) = num_val(&r).filter(Rational::is_negative).and_then(|v| v.neg().ok()) {
                Expr::Neg(Box::new(Expr::Div { l: Box::new(l), r: Box::new(Expr::num(p)), pos }))
            } else {
                Expr::Div { l: Box::new(l), r: Box::new(r), pos }
            }
        }
        Expr::Neg(i) => {
            let i = fold(*i);
            match i {
                Expr::Num { value, .. } if value.is_zero() => zero(),
                Expr::Num { value, .. } if value.is_negative() => value.neg().map(Expr::num).unwrap_or_else(|_| zero()),
                Expr::Neg(inner) => *inner,
                other => Expr::Neg(Box::new(other)),
            }
        }
        Expr::Paren(i) => {
            let i = fold(*i);
            match i {
                Expr::X => Expr::X,
                Expr::Num { value, .. } if !value.is_negative() => i,
                other => Expr::Paren(Box::new(other)),
            }
        }
        other => other,
    }
}

impl Compiled {
    fn spec_of(&self, c: char) -> Option<&ParamSpec> {
        self.params.iter().find(|(n, _)| *n == c).map(|(_, p)| p)
    }

    fn try_draw(&self, rng: &mut impl RngCore) -> Option<Instance> {
        let s = draw(rng, self.solution.0, self.solution.1);
        let mut vals: Vec<(char, i64)> = Vec::new();
        for (c, p) in &self.params {
            if *c == self.derived {
                continue;
            }
            let mut v = draw(rng, p.min, p.max);
            let mut tries = 0;
            while p.nonzero && v == 0 && tries < 50 {
                v = draw(rng, p.min, p.max);
                tries += 1;
            }
            if p.nonzero && v == 0 {
                return None;
            }
            vals.push((*c, v));
        }
        let lookup = |vals: &[(char, i64)], c: char| vals.iter().find(|(n, _)| *n == c).map(|(_, v)| Expr::num(Rational::int(*v)));
        // Linear in the derived placeholder once x = s: alpha·d + beta = gamma·d + delta.
        let derived = self.derived;
        let xs = Expr::num(Rational::int(s));
        let as_d = |c: char| if c == derived { Some(Expr::X) } else { lookup(&vals, c) };
        let lhs = subst(&self.eq.lhs, &as_d, Some(&xs));
        let rhs = subst(&self.eq.rhs, &as_d, Some(&xs));
        let l = lin_of(&expand(&lhs, false).ok()?).ok()?;
        let r = lin_of(&expand(&rhs, false).ok()?).ok()?;
        let denom = l.a.sub(r.a).ok()?;
        if denom.is_zero() {
            return None;
        }
        let d = r.b.sub(l.b).ok()?.div(denom).ok()?;
        let p = self.spec_of(derived)?;
        if !d.is_integer() || d.num() < p.min || d.num() > p.max || (p.nonzero && d.is_zero()) {
            return None;
        }
        vals.push((derived, d.num()));
        let val = |c: char| lookup(&vals, c);
        let eq = Equation { lhs: fold(subst(&self.eq.lhs, &val, None)), rhs: fold(subst(&self.eq.rhs, &val, None)) };
        let text = render_equation(&eq, Style::Text);
        let prepared = prepare(&text).ok()?;
        if prepared.sol != SolutionSet::One(Rational::int(s)) || prepared.is_solved_form() {
            return None;
        }
        let steps = path(&text).ok()?;
        Some(Instance { display: prepared.display(), text, solution: Rational::int(s), path: steps })
    }

    /// One instance in at most 200 draws, avoiding equations listed in `avoid` when possible.
    pub fn generate(&self, rng: &mut impl RngCore, avoid: &[String]) -> Option<Instance> {
        (0..MAX_DRAWS).find_map(|_| self.try_draw(rng).filter(|i| !avoid.contains(&i.text)))
    }

    /// The instance for a problem seed (deterministic).
    pub fn instance(&self, seed: u64) -> Option<Instance> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        self.generate(&mut rng, &[])
    }
}

/// Five instances for the preview (also the validation used at save).
pub fn preview(spec: &Spec, seed: u64) -> Result<Vec<Instance>, SpecError> {
    let c = compile(spec)?;
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut out: Vec<Instance> = Vec::new();
    for _ in 0..PREVIEW_COUNT {
        let avoid: Vec<String> = out.iter().map(|i| i.text.clone()).collect();
        if let Some(i) = c.generate(&mut rng, &avoid) {
            out.push(i);
        }
    }
    if out.len() < PREVIEW_COUNT {
        return Err(err("params", format!("Ranges too narrow: {} of {PREVIEW_COUNT} problems generated.", out.len())));
    }
    Ok(out)
}

/// Skills exercised by the ideal paths, in skill order.
pub fn skills_of(instances: &[Instance]) -> Vec<SkillCode> {
    let mut out: Vec<SkillCode> = instances.iter().flat_map(|i| i.path.iter().map(|s| s.skill)).collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, min: i64, max: i64, nonzero: bool) -> ParamSpec {
        ParamSpec { name: name.into(), min, max, nonzero }
    }

    fn spec(pattern: &str, params: Vec<ParamSpec>, derived: &str) -> Spec {
        Spec { pattern: pattern.into(), params, derived: derived.into(), solution_min: -10, solution_max: 10 }
    }

    fn distributive() -> Spec {
        spec("{a}(x + {b}) = {c}", vec![p("a", -9, 9, true), p("b", -9, 9, true), p("c", -200, 200, false)], "c")
    }

    #[test]
    fn generates_five_with_paths_and_skills() {
        let got = preview(&distributive(), 1).unwrap();
        assert_eq!(got.len(), 5);
        for i in &got {
            let solved = prepare(&i.path.last().unwrap().text).unwrap();
            assert_eq!(solved.sol, SolutionSet::One(i.solution));
            assert!(i.solution.num().abs() <= 10);
            assert!(!i.display.contains("+ −"), "{}", i.display);
            assert!(!i.display.contains("1x"), "{}", i.display);
        }
        let skills = skills_of(&got);
        assert!(skills.contains(&SkillCode::Distribute));
        // deterministic per seed
        let again = preview(&distributive(), 1).unwrap();
        assert_eq!(got.iter().map(|i| &i.text).collect::<Vec<_>>(), again.iter().map(|i| &i.text).collect::<Vec<_>>());
    }

    #[test]
    fn folds_signs_and_units() {
        let c = compile(&spec("{a}x + {b} = {c}", vec![p("a", -1, -1, true), p("b", -3, -3, true), p("c", -50, 50, false)], "c")).unwrap();
        let i = c.instance(7).unwrap();
        assert!(i.display.starts_with("−x − 3 = "), "{}", i.display);
    }

    #[test]
    fn validation_errors_name_the_field() {
        let e = compile(&spec("{a}x + {d} = {c}", vec![p("a", 1, 5, true), p("c", 0, 50, false)], "c")).unwrap_err();
        assert_eq!((e.field, e.position), ("pattern", Some(8)));
        assert_eq!(e.message, "Pattern error at character 8: {d} has no range.");
        let e = compile(&spec("{a}x + {a} = 3", vec![p("a", 1, 5, true)], "a")).unwrap_err();
        assert_eq!(e.position, Some(8));
        assert_eq!(compile(&spec("{a}x = {c}", vec![p("a", 5, 1, true), p("c", 0, 9, false)], "c")).unwrap_err().field, "params");
        assert_eq!(compile(&spec("{a}x = {c}", vec![p("a", 1, 5, true), p("c", 0, 9, false)], "q")).unwrap_err().field, "derived");
        assert_eq!(compile(&spec("x/{a} = {c}", vec![p("a", 1, 5, true), p("c", 0, 9, false)], "a")).unwrap_err().field, "derived");
        assert_eq!(compile(&spec("x*x = {c}", vec![p("c", 0, 9, false)], "c")).unwrap_err().position, Some(2));
        assert_eq!(compile(&spec("{a} = {c}", vec![p("a", 0, 9, false), p("c", 0, 9, false)], "c")).unwrap_err().field, "pattern");
        let mut s = distributive();
        s.solution_min = 5;
        s.solution_max = 1;
        assert_eq!(compile(&s).unwrap_err().field, "solution");
        let narrow = spec("{a}x = {c}", vec![p("a", 2, 2, true), p("c", -4, 4, false)], "c");
        let e = preview(&Spec { solution_min: 1, solution_max: 2, ..narrow }, 1).unwrap_err();
        assert_eq!(e.message, "Ranges too narrow: 2 of 5 problems generated.");
    }
}
