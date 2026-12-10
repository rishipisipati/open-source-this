//! Step checking: equivalence by solution set, classification of accepted lines, the seven
//! misconception rules (in contract order) with just-in-time messages, and explain text.

use super::expr::{
    const_ops, contains_x, dist_sites, expand, expand_error, is_simple_literal, join_sides, lin_of, parse_equation,
    render, render_equation, render_lin, render_terms, strip_parens, DistSite, Equation, Expr, Lin, ParseError,
    Style, Term,
};
use super::rational::{MathError, Rational};
use super::skills::{RejectReason, SkillCode, StepKind};

/// One side of a prepared equation with the features the checker needs.
#[derive(Debug, Clone)]
pub struct Side {
    pub expr: Expr,
    pub terms: Vec<Term>,
    pub lin: Lin,
    pub sites: Vec<DistSite>,
    pub const_ops: usize,
}

impl Side {
    fn new(expr: Expr) -> Result<Side, ParseError> {
        let terms = expand(&expr, false).map_err(expand_error)?;
        let lin = lin_of(&terms).map_err(|_| super::expr::overflow_error(1))?;
        let mut sites = Vec::new();
        dist_sites(&expr, &mut sites);
        let const_ops = const_ops(&expr);
        Ok(Side { expr, terms, lin, sites, const_ops })
    }
    pub fn x_terms(&self) -> usize {
        self.terms.iter().filter(|t| t.x && !t.c.is_zero()).count()
    }
    pub fn const_terms(&self) -> usize {
        self.terms.iter().filter(|t| !t.x && !t.c.is_zero()).count()
    }
    pub fn needs_combine(&self) -> bool {
        self.x_terms() > 1 || self.const_terms() > 1
    }
    fn score(&self) -> usize {
        3 * self.sites.len() + self.x_terms() + self.const_terms() + self.const_ops
    }
    pub fn is_x(&self) -> bool {
        matches!(strip_parens(&self.expr), Expr::X)
    }
    pub fn is_answer(&self) -> bool {
        !contains_x(&self.expr) && is_simple_literal(&self.expr)
    }
    pub fn text(&self) -> String {
        render(&self.expr, Style::Text)
    }
    /// Distinct parts a student could move: every expanded term plus the combined x and constant parts.
    fn parts(&self) -> Vec<Lin> {
        let mut out: Vec<Lin> = self
            .terms
            .iter()
            .filter(|t| !t.c.is_zero())
            .map(|t| if t.x { Lin::xterm(t.c) } else { Lin::konst(t.c) })
            .collect();
        if !self.lin.a.is_zero() {
            out.push(Lin::xterm(self.lin.a));
        }
        if !self.lin.b.is_zero() {
            out.push(Lin::konst(self.lin.b));
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolutionSet {
    One(Rational),
    All,
    None,
}

impl SolutionSet {
    pub fn of(l: Lin, r: Lin) -> Result<SolutionSet, MathError> {
        let d = l.sub(r)?;
        if d.a.is_zero() {
            Ok(if d.b.is_zero() { SolutionSet::All } else { SolutionSet::None })
        } else {
            Ok(SolutionSet::One(d.b.neg()?.div(d.a)?))
        }
    }
    pub fn display(&self) -> String {
        match self {
            SolutionSet::One(v) => format!("x = {}", v.display()),
            SolutionSet::All => "every x".into(),
            SolutionSet::None => "no x".into(),
        }
    }
    fn phrase(&self) -> String {
        match self {
            SolutionSet::One(v) => format!("true only at x = {}", v.display()),
            SolutionSet::All => "true for every x".into(),
            SolutionSet::None => "never true".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Explain {
    pub before: SolutionSet,
    pub after: SolutionSet,
    pub text: String,
}

impl Explain {
    fn new(before: SolutionSet, after: SolutionSet) -> Explain {
        let text = if before == after {
            match before {
                SolutionSet::One(v) => format!("Line above and yours are both true only at x = {}.", v.display()),
                other => format!("Line above and yours are both {}.", other.phrase()),
            }
        } else {
            format!("Line above is {}; yours is {}.", before.phrase(), after.phrase())
        };
        Explain { before, after, text }
    }
}

/// A parsed line with its sides and solution set.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub eq: Equation,
    pub l: Side,
    pub r: Side,
    pub sol: SolutionSet,
}

pub fn prepare(text: &str) -> Result<Prepared, ParseError> {
    let eq = parse_equation(text)?;
    let l = Side::new(eq.lhs.clone())?;
    let r = Side::new(eq.rhs.clone())?;
    let sol = SolutionSet::of(l.lin, r.lin).map_err(|_| super::expr::overflow_error(1))?;
    Ok(Prepared { eq, l, r, sol })
}

impl Prepared {
    pub fn display(&self) -> String {
        render_equation(&self.eq, Style::Display)
    }
    pub fn text(&self) -> String {
        render_equation(&self.eq, Style::Text)
    }
    /// "x = c" or "c = x" with c a simple number.
    pub fn is_solved_form(&self) -> bool {
        (self.l.is_x() && self.r.is_answer()) || (self.r.is_x() && self.l.is_answer())
    }
    fn lins(&self) -> (Lin, Lin) {
        (self.l.lin, self.r.lin)
    }
    fn total_sites(&self) -> usize {
        self.l.sites.len() + self.r.sites.len()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// `skill` is None for `multi` (credits the expected skill of the ideal step).
    Accepted { kind: StepKind, skill: Option<SkillCode>, solved: bool },
    Rejected { reason: RejectReason, message: String, explain: Explain },
}

/// Check `new` against the line above it.
pub fn check(prev: &Prepared, new: &Prepared) -> Result<Verdict, MathError> {
    let explain = Explain::new(prev.sol, new.sol);
    if prev.sol == new.sol {
        return classify(prev, new, explain);
    }
    if let Some((reason, message)) = misconception(prev, new.lins()) {
        return Ok(Verdict::Rejected { reason, message, explain });
    }
    Ok(Verdict::Rejected {
        reason: RejectReason::NotEquivalent,
        message: "This line is not equivalent to the line above. Check the arithmetic on each side.".into(),
        explain,
    })
}

fn accepted(kind: StepKind, skill: Option<SkillCode>, solved: bool) -> Verdict {
    Verdict::Accepted { kind, skill, solved }
}

fn orientations(p: (Lin, Lin)) -> [(Lin, Lin); 2] {
    [p, (p.1, p.0)]
}

/// k with l2 = k·l1 and r2 = k·r1, if any.
fn common_factor(l1: Lin, r1: Lin, l2: Lin, r2: Lin) -> Option<Rational> {
    let pairs = [(l1.a, l2.a), (l1.b, l2.b), (r1.a, r2.a), (r1.b, r2.b)];
    let k = pairs.iter().find(|(o, _)| !o.is_zero()).and_then(|(o, n)| n.div(*o).ok())?;
    (l1.scale(k).ok()? == l2 && r1.scale(k).ok()? == r2 && !k.is_zero()).then_some(k)
}

fn factor_of(s1: Lin, s2: Lin) -> Option<Rational> {
    let k = if !s1.a.is_zero() { s2.a.div(s1.a).ok()? } else { s2.b.div(s1.b).ok()? };
    (s1.scale(k).ok()? == s2).then_some(k)
}

fn x_coefficient(l: Lin, r: Lin) -> Rational {
    if !l.a.is_zero() {
        l.a
    } else {
        r.a
    }
}

fn classify(prev: &Prepared, new: &Prepared, explain: Explain) -> Result<Verdict, MathError> {
    let (l1, r1) = prev.lins();
    let (l2, r2) = new.lins();
    let solved = new.is_solved_form();
    let direct = l1 == l2 && r1 == r2;
    if direct || (l1 == r2 && r1 == l2) {
        if solved && !prev.is_solved_form() {
            return Ok(accepted(StepKind::Solved, Some(SkillCode::StateSolution), true));
        }
        let (na, nb) = if direct { (&new.l, &new.r) } else { (&new.r, &new.l) };
        let before = prev.l.score() + prev.r.score();
        let after = na.score() + nb.score();
        if after < before {
            let kind = if na.sites.len() + nb.sites.len() < prev.total_sites() {
                StepKind::Distribute
            } else if na.x_terms() + na.const_terms() + nb.x_terms() + nb.const_terms()
                < prev.l.x_terms() + prev.l.const_terms() + prev.r.x_terms() + prev.r.const_terms()
            {
                StepKind::CombineLikeTerms
            } else {
                StepKind::Simplify
            };
            let skill = match kind {
                StepKind::Distribute => SkillCode::Distribute,
                StepKind::CombineLikeTerms => SkillCode::CombineLikeTerms,
                _ => SkillCode::SimplifyConstants,
            };
            return Ok(accepted(kind, Some(skill), solved));
        }
        return Ok(Verdict::Rejected {
            reason: RejectReason::NoProgress,
            message: "This line says the same thing as the line above. Try a step that gets x closer to being by itself."
                .into(),
            explain,
        });
    }
    // Prefer a single named move; orientation as written first, then with the sides swapped.
    let mut found: Option<(StepKind, Option<SkillCode>)> = None;
    for (nl, nr) in orientations((l2, r2)) {
        let dl = nl.sub(l1)?;
        let dr = nr.sub(r1)?;
        if dl == dr && !dl.is_zero() {
            if dl.a.is_zero() {
                found = Some((StepKind::AddConstant, Some(SkillCode::AddSubConstant)));
            } else if dl.b.is_zero() {
                found = Some((StepKind::AddXTerm, Some(SkillCode::MoveVariableTerm)));
            }
        }
        if found.is_none() {
            if let Some(k) = common_factor(l1, r1, nl, nr).filter(|k| *k != Rational::ONE) {
                // Same naming as the ideal step: undoing an integer coefficient is a division,
                // undoing a fractional one is a multiplication.
                let coef = x_coefficient(l1, r1);
                let undoes_coef = !coef.is_zero() && coef.recip().ok() == Some(k);
                let kind = if undoes_coef {
                    if coef.is_integer() {
                        StepKind::DivideBoth
                    } else {
                        StepKind::MultiplyBoth
                    }
                } else if k.is_integer() || k.num().abs() != 1 {
                    StepKind::MultiplyBoth
                } else {
                    StepKind::DivideBoth
                };
                let skill = if k.is_negative() { SkillCode::DivideNegative } else { SkillCode::DivideCoefficient };
                found = Some((kind, Some(skill)));
            }
        }
        if found.is_some() {
            break;
        }
    }
    let (mut kind, mut skill) = found.unwrap_or((StepKind::Multi, None));
    if kind != StepKind::Multi && new.total_sites() < prev.total_sites() {
        kind = StepKind::Multi;
        skill = None;
    }
    if solved && kind == StepKind::Multi {
        return Ok(accepted(StepKind::Solved, Some(SkillCode::StateSolution), true));
    }
    Ok(accepted(kind, skill, solved))
}

// ------------------------------------------------------------------ misconceptions

fn show(l: Lin) -> String {
    render_lin(l, Style::Display)
}

/// ("subtract", "4", "from", "subtracted") for q = −4.
fn op_words(q: Lin) -> Result<(&'static str, String, &'static str, &'static str, &'static str), MathError> {
    Ok(if q.is_negative() {
        ("subtract", show(q.neg()?), "from", "subtracted", "subtracting")
    } else {
        ("add", show(q), "to", "added", "adding")
    })
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn side_name(left: bool) -> &'static str {
    if left {
        "left"
    } else {
        "right"
    }
}

fn matches(cand: (Lin, Lin), n: (Lin, Lin)) -> bool {
    cand == n || (cand.0 == n.1 && cand.1 == n.0)
}

type Rule = fn(&Prepared, (Lin, Lin)) -> Result<Option<String>, MathError>;

/// The first misconception rule (contract order) that explains the non-equivalent line.
pub fn misconception(prev: &Prepared, new: (Lin, Lin)) -> Option<(RejectReason, String)> {
    let rules: [(RejectReason, Rule); 7] = [
        (RejectReason::SignFlipOneSide, rule_sign_flip),
        (RejectReason::OneSideOnly, rule_one_side_only),
        (RejectReason::DividedOneTerm, rule_divided_one_term),
        (RejectReason::PartialDistribution, rule_partial_distribution),
        (RejectReason::CombinedUnlikeTerms, rule_combined_unlike),
        (RejectReason::MultipliedInsteadOfDivided, rule_multiplied_instead),
        (RejectReason::DroppedNegativeCoefficient, rule_dropped_negative),
    ];
    rules.iter().find_map(|(reason, rule)| match rule(prev, new) {
        Ok(Some(msg)) => Some((*reason, msg)),
        _ => None,
    })
}

fn rule_sign_flip(prev: &Prepared, new: (Lin, Lin)) -> Result<Option<String>, MathError> {
    let (l1, r1) = prev.lins();
    for (nl, nr) in orientations(new) {
        let dl = nl.sub(l1)?;
        let dr = nr.sub(r1)?;
        if dl.is_zero() || dl != dr.neg()? {
            continue;
        }
        // The side the term was removed from did the right thing; the other side has the sign flipped.
        let left_primary = prev.l.parts().contains(&dl.neg()?) || !prev.r.parts().contains(&dr.neg()?);
        let (good, bad) = if left_primary { (dl, dr) } else { (dr, dl) };
        let (verb, q, prep, _, _) = op_words(good)?;
        let (_, q2, prep2, _, gerund2) = op_words(bad)?;
        return Ok(Some(format!(
            "A term that moves to the other side changes its sign. {} {q} {prep} both sides instead of {gerund2} {q2} {prep2} the {} side.",
            capitalize(verb),
            side_name(!left_primary)
        )));
    }
    Ok(None)
}

fn rule_one_side_only(prev: &Prepared, new: (Lin, Lin)) -> Result<Option<String>, MathError> {
    let (l1, r1) = prev.lins();
    let mut parts = prev.l.parts();
    parts.extend(prev.r.parts());
    for (nl, nr) in orientations(new) {
        let dl = nl.sub(l1)?;
        let dr = nr.sub(r1)?;
        for (d, other_zero, left) in [(dl, dr.is_zero(), true), (dr, dl.is_zero(), false)] {
            if !d.is_zero() && other_zero && parts.contains(&d.neg()?) {
                let (verb, q, prep, past, _) = op_words(d)?;
                return Ok(Some(format!(
                    "You {past} {q} on the {} side only. Do the same to both sides: {verb} {q} {prep} the {} side too.",
                    side_name(left),
                    side_name(!left)
                )));
            }
        }
        for (s1, s2, o1, o2, left) in [(l1, nl, r1, nr, true), (r1, nr, l1, nl, false)] {
            if o1 != o2 || s1.is_zero() {
                continue;
            }
            if let Some(k) = factor_of(s1, s2) {
                if k == Rational::ONE || k == Rational::int(-1) || k.is_zero() {
                    continue;
                }
                let (past, verb, amount) = if k.num().abs() == 1 && !k.is_integer() {
                    ("divided", "Divide", k.recip()?.display())
                } else {
                    ("multiplied", "Multiply", k.display())
                };
                return Ok(Some(format!(
                    "You {past} the {} side by {amount} but not the {} side. {verb} both sides by {amount}.",
                    side_name(left),
                    side_name(!left)
                )));
            }
        }
    }
    Ok(None)
}

fn rule_divided_one_term(prev: &Prepared, new: (Lin, Lin)) -> Result<Option<String>, MathError> {
    let (l1, r1) = prev.lins();
    let mut divisors: Vec<Rational> = Vec::new();
    for a in [l1.a, r1.a] {
        if !a.is_zero() && a.abs()? != Rational::ONE && !divisors.contains(&a) {
            divisors.push(a);
        }
    }
    for m in divisors {
        let k = m.recip()?;
        // (lin, Some(message) when only part of that side was divided)
        let variants = |side: &Side| -> Result<Vec<(Lin, Option<String>)>, MathError> {
            let s = side.lin;
            let mut v = vec![(s.scale(k)?, None), (s, None)];
            if side.sites.is_empty() && !s.a.is_zero() && !s.b.is_zero() {
                v.push((Lin::new(s.a.mul(k)?, s.b), Some(show(Lin::konst(s.b)))));
                v.push((Lin::new(s.a, s.b.mul(k)?), Some(show(Lin::xterm(s.a)))));
            }
            Ok(v)
        };
        let lv = variants(&prev.l)?;
        let rv = variants(&prev.r)?;
        for (lc, lm) in &lv {
            for (rc, rm) in &rv {
                let Some(missed) = lm.as_ref().or(rm.as_ref()) else { continue };
                if matches((*lc, *rc), new) {
                    return Ok(Some(format!(
                        "When you divide by {}, divide every term on both sides. The {missed} needs dividing too.",
                        m.display()
                    )));
                }
            }
        }
    }
    Ok(None)
}

fn site_message(site: &DistSite) -> String {
    let terms = expand(&site.inner, false).unwrap_or_default();
    let names: Vec<String> = terms
        .iter()
        .map(|t| render_terms(&[Term { c: t.c.abs().unwrap_or(t.c), x: t.x }], Style::Display))
        .collect();
    let pair = match names.as_slice() {
        [a, b] => Some(format!("the {b} as well as the {a}")),
        _ => None,
    };
    if site.factor == "\u{2212}" {
        match pair {
            Some(p) => format!("The minus sign in front of the parentheses applies to every term inside, {p}."),
            None => "The minus sign in front of the parentheses applies to every term inside, not just the first one.".into(),
        }
    } else if site.divide {
        match pair {
            Some(p) => format!("Divide both terms inside the parentheses by {}, {p}.", site.factor),
            None => format!("Divide every term inside the parentheses by {}, not just the first one.", site.factor),
        }
    } else {
        match pair {
            Some(p) => format!("Multiply {} by both terms inside the parentheses, {p}.", site.factor),
            None => format!("Multiply {} by every term inside the parentheses, not just the first one.", site.factor),
        }
    }
}

/// Linear form of a side when the factor reaches only the first term of each group.
pub fn partial_lin(side: &Side) -> Result<Lin, MathError> {
    let terms = expand(&side.expr, true).map_err(|_| MathError::Overflow)?;
    lin_of(&terms)
}

fn rule_partial_distribution(prev: &Prepared, new: (Lin, Lin)) -> Result<Option<String>, MathError> {
    let (l1, r1) = prev.lins();
    let lp = if prev.l.sites.is_empty() { None } else { Some(partial_lin(&prev.l)?) };
    let rp = if prev.r.sites.is_empty() { None } else { Some(partial_lin(&prev.r)?) };
    let mut cands: Vec<((Lin, Lin), &DistSite)> = Vec::new();
    if let (Some(l), Some(site)) = (lp, prev.l.sites.first()) {
        cands.push(((l, r1), site));
        if let Some(r) = rp {
            cands.push(((l, r), site));
        }
    }
    if let (Some(r), Some(site)) = (rp, prev.r.sites.first()) {
        cands.push(((l1, r), site));
    }
    Ok(cands.into_iter().find(|(c, _)| matches(*c, new)).map(|(_, site)| site_message(site)))
}

fn rule_combined_unlike(prev: &Prepared, new: (Lin, Lin)) -> Result<Option<String>, MathError> {
    let (l1, r1) = prev.lins();
    let variants = |s: Lin| -> Result<Vec<Lin>, MathError> {
        if s.a.is_zero() || s.b.is_zero() {
            return Ok(vec![s]);
        }
        let sum = s.a.add(s.b)?;
        Ok(vec![s, Lin::xterm(sum), Lin::konst(sum)])
    };
    for lc in variants(l1)? {
        for rc in variants(r1)? {
            if (lc, rc) == (l1, r1) || !matches((lc, rc), new) {
                continue;
            }
            let side = if lc != l1 { l1 } else { r1 };
            return Ok(Some(format!(
                "{} and {} are unlike terms, so they cannot be combined. Only x terms combine with x terms, and numbers with numbers.",
                show(Lin::xterm(side.a)),
                show(Lin::konst(side.b))
            )));
        }
    }
    Ok(None)
}

/// The side holding x when exactly one side has an x term: (x side, other side, x side is left).
fn x_side(l: Lin, r: Lin) -> Option<(Lin, Lin, bool)> {
    match (l.a.is_zero(), r.a.is_zero()) {
        (false, true) => Some((l, r, true)),
        (true, false) => Some((r, l, false)),
        _ => None,
    }
}

fn rule_multiplied_instead(prev: &Prepared, new: (Lin, Lin)) -> Result<Option<String>, MathError> {
    let (l1, r1) = prev.lins();
    let Some((xs, other, left)) = x_side(l1, r1) else { return Ok(None) };
    let m = xs.a;
    if m.abs()? == Rational::ONE {
        return Ok(None);
    }
    let cand = (xs.scale(m.recip()?)?, other.scale(m)?);
    if !matches(cand, new) {
        return Ok(None);
    }
    let other_name = side_name(!left);
    Ok(Some(if m.is_integer() {
        format!(
            "To undo multiplying x by {0}, divide both sides by {0}. You multiplied the {other_name} side by {0} instead.",
            m.display()
        )
    } else if m.num().abs() == 1 {
        let q = m.recip()?.display();
        format!("To undo dividing x by {q}, multiply both sides by {q}. You divided the {other_name} side by {q} instead.")
    } else {
        format!(
            "To undo the coefficient {0}, divide both sides by {0}. You multiplied the {other_name} side by {0} instead.",
            m.display()
        )
    }))
}

fn rule_dropped_negative(prev: &Prepared, new: (Lin, Lin)) -> Result<Option<String>, MathError> {
    let (l1, r1) = prev.lins();
    let Some((xs, other, _)) = x_side(l1, r1) else { return Ok(None) };
    let m = xs.a;
    if !m.is_negative() {
        return Ok(None);
    }
    let pos = m.neg()?;
    let flipped = Lin::new(pos, xs.b);
    let cands = [(xs.scale(m.recip()?)?, other.scale(pos.recip()?)?), (flipped, other)];
    if !cands.iter().any(|c| matches(*c, new)) {
        return Ok(None);
    }
    Ok(Some(format!(
        "The coefficient of x is {}, not {}. Divide both sides by {}, so the other side changes sign too.",
        m.display(),
        pos.display(),
        m.display()
    )))
}

// ------------------------------------------------------------------ erroneous lines (simulator)

fn lin_line(l: Lin, r: Lin) -> String {
    join_sides(&render_lin(l, Style::Text), &render_lin(r, Style::Text), Style::Text)
}

/// Wrong next lines produced by applying misconception rules to the ideal step from `prev` to
/// `ideal` (its next line). Only lines the checker classifies with that same reason are returned.
pub fn misconception_lines(prev: &Prepared, ideal: &Prepared) -> Vec<(RejectReason, String)> {
    let mut raw: Vec<(RejectReason, String)> = Vec::new();
    let _ = build_wrong_lines(prev, ideal, &mut raw);
    raw.into_iter()
        .filter(|(reason, text)| {
            prepare(text).ok().and_then(|n| check(prev, &n).ok()).is_some_and(
                |v| matches!(v, Verdict::Rejected { reason: got, .. } if got == *reason),
            )
        })
        .collect()
}

fn build_wrong_lines(prev: &Prepared, ideal: &Prepared, out: &mut Vec<(RejectReason, String)>) -> Result<(), MathError> {
    let (l1, r1) = prev.lins();
    let (l2, r2) = ideal.lins();
    // Distribution pending: partial distribution.
    if prev.total_sites() > 0 {
        let side_text = |s: &Side| -> String {
            if s.sites.is_empty() {
                s.text()
            } else {
                expand(&s.expr, true).map(|t| render_terms(&t, Style::Text)).unwrap_or_else(|_| s.text())
            }
        };
        out.push((RejectReason::PartialDistribution, join_sides(&side_text(&prev.l), &side_text(&prev.r), Style::Text)));
        return Ok(());
    }
    // Combined unlike terms on any side with both parts.
    for (s, left) in [(l1, true), (r1, false)] {
        if !s.a.is_zero() && !s.b.is_zero() {
            let merged = Lin::xterm(s.a.add(s.b)?);
            let line = if left { lin_line(merged, r1) } else { lin_line(l1, merged) };
            out.push((RejectReason::CombinedUnlikeTerms, line));
        }
    }
    let dl = l2.sub(l1)?;
    let dr = r2.sub(r1)?;
    if dl == dr && !dl.is_zero() {
        out.push((RejectReason::SignFlipOneSide, lin_line(l2, r1.sub(dl)?)));
        if prev.l.parts().contains(&dl.neg()?) {
            out.push((RejectReason::OneSideOnly, lin_line(l2, r1)));
        } else {
            out.push((RejectReason::OneSideOnly, lin_line(l1, r2)));
        }
        if let Some((xs, other, left)) = x_side(l1, r1) {
            if !xs.b.is_zero() && xs.a.abs()? != Rational::ONE {
                let k = xs.a.recip()?;
                let half = Lin::new(Rational::ONE, xs.b);
                let o = other.scale(k)?;
                out.push((RejectReason::DividedOneTerm, if left { lin_line(half, o) } else { lin_line(o, half) }));
            }
        }
    }
    if let Some((xs, other, _)) = x_side(l1, r1) {
        let m = xs.a;
        if xs.b.is_zero() && m.abs()? != Rational::ONE {
            let x_only = xs.scale(m.recip()?)?;
            out.push((RejectReason::MultipliedInsteadOfDivided, lin_line(x_only, other.scale(m)?)));
            out.push((RejectReason::OneSideOnly, lin_line(x_only, other)));
        }
        if xs.b.is_zero() && m.is_negative() {
            out.push((RejectReason::DroppedNegativeCoefficient, lin_line(xs.scale(m.recip()?)?, other.scale(m.neg()?.recip()?)?)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(prev: &str, new: &str) -> Verdict {
        check(&prepare(prev).unwrap(), &prepare(new).unwrap()).unwrap()
    }

    fn kind(prev: &str, new: &str) -> (StepKind, Option<SkillCode>, bool) {
        match verdict(prev, new) {
            Verdict::Accepted { kind, skill, solved } => (kind, skill, solved),
            v => panic!("{prev} -> {new}: expected accepted, got {v:?}"),
        }
    }

    fn reason(prev: &str, new: &str) -> (RejectReason, String, String) {
        match verdict(prev, new) {
            Verdict::Rejected { reason, message, explain } => (reason, message, explain.text),
            v => panic!("{prev} -> {new}: expected rejected, got {v:?}"),
        }
    }

    #[test]
    fn accepts_any_valid_path() {
        use StepKind::*;
        assert_eq!(kind("3(x-2)=2x+7", "3x-6=2x+7").0, Distribute);
        assert_eq!(kind("3x-6=2x+7", "x-6=7"), (AddXTerm, Some(SkillCode::MoveVariableTerm), false));
        assert_eq!(kind("x-6=7", "x=13"), (AddConstant, Some(SkillCode::AddSubConstant), true));
        // move x right instead of left
        assert_eq!(kind("3x-6=2x+7", "-6=-x+7").0, AddXTerm);
        assert_eq!(kind("3x-6=2x+7", "x=13"), (Solved, Some(SkillCode::StateSolution), true));
        // divide first
        assert_eq!(kind("2x+4=10", "x+2=5"), (DivideBoth, Some(SkillCode::DivideCoefficient), false));
        assert_eq!(kind("-3x=12", "x=-4"), (DivideBoth, Some(SkillCode::DivideNegative), true));
        assert_eq!(kind("x/3=4", "x=12"), (MultiplyBoth, Some(SkillCode::DivideCoefficient), true));
        assert_eq!(kind("2x/3=4", "x=6").0, MultiplyBoth);
        assert_eq!(kind("-x=5", "x=-5"), (DivideBoth, Some(SkillCode::DivideNegative), true));
        assert_eq!(kind("2x=8", "4x=16").0, MultiplyBoth);
        assert_eq!(kind("2x+3x=10", "5x=10").0, CombineLikeTerms);
        assert_eq!(kind("x=12/4", "x=3"), (Solved, Some(SkillCode::StateSolution), true));
        assert_eq!(kind("2*3x=12", "6x=12").0, Simplify);
        assert_eq!(kind("3=x+1", "2=x"), (AddConstant, Some(SkillCode::AddSubConstant), true));
        assert_eq!(kind("2x+3=11", "2x+3-3=11-3").0, AddConstant);
        // distribute and move at once
        assert_eq!(kind("3(x-2)=2x+7", "3x-2x=7+6").0, Multi);
        assert_eq!(kind("2x+3=x+7", "x+3=7").0, AddXTerm);
        assert_eq!(kind("2x+3=x+7", "x=4").0, Solved);
    }

    #[test]
    fn no_progress_is_rejected_without_error() {
        let (r, msg, explain) = reason("2x+3=11", "2x + 3 = 11");
        assert_eq!(r, RejectReason::NoProgress);
        assert!(msg.starts_with("This line says the same thing"));
        assert_eq!(explain, "Line above and yours are both true only at x = 4.");
        assert_eq!(reason("2x+3=11", "11=2x+3").0, RejectReason::NoProgress);
    }

    #[test]
    fn misconception_sign_flip() {
        let (r, msg, explain) = reason("x+4=10", "x=10+4");
        assert_eq!(r, RejectReason::SignFlipOneSide);
        assert_eq!(msg, "A term that moves to the other side changes its sign. Subtract 4 from both sides instead of adding 4 to the right side.");
        assert_eq!(explain, "Line above is true only at x = 6; yours is true only at x = 14.");
        assert_eq!(reason("3x-6=2x+7", "x-6=4x+7").0, RejectReason::SignFlipOneSide);
    }

    #[test]
    fn misconception_one_side_only() {
        let (r, msg, _) = reason("2x+3=11", "2x=11");
        assert_eq!(r, RejectReason::OneSideOnly);
        assert_eq!(msg, "You subtracted 3 on the left side only. Do the same to both sides: subtract 3 from the right side too.");
        let (r, msg, _) = reason("3x=12", "x=12");
        assert_eq!(r, RejectReason::OneSideOnly);
        assert_eq!(msg, "You divided the left side by 3 but not the right side. Divide both sides by 3.");
    }

    #[test]
    fn misconception_divided_one_term() {
        let (r, msg, _) = reason("2x+4=10", "x+4=5");
        assert_eq!(r, RejectReason::DividedOneTerm);
        assert_eq!(msg, "When you divide by 2, divide every term on both sides. The 4 needs dividing too.");
    }

    #[test]
    fn misconception_partial_distribution() {
        let (r, msg, explain) = reason("3(x-2)=2x+7", "3x-2=2x+7");
        assert_eq!(r, RejectReason::PartialDistribution);
        assert_eq!(msg, "Multiply 3 by both terms inside the parentheses, the 2 as well as the x.");
        assert_eq!(explain, "Line above is true only at x = 13; yours is true only at x = 9.");
        let (r, msg, _) = reason("5-(x-4)=2", "5-x-4=2");
        assert_eq!(r, RejectReason::PartialDistribution);
        assert!(msg.starts_with("The minus sign in front of the parentheses"));
        assert_eq!(reason("3(x+2)=12", "3x+2=12").0, RejectReason::PartialDistribution);
    }

    #[test]
    fn misconception_combined_unlike_terms() {
        let (r, msg, _) = reason("2x+3=11", "5x=11");
        assert_eq!(r, RejectReason::CombinedUnlikeTerms);
        assert!(msg.starts_with("2x and 3 are unlike terms"));
    }

    #[test]
    fn misconception_multiplied_instead_of_divided() {
        let (r, msg, _) = reason("3x=12", "x=36");
        assert_eq!(r, RejectReason::MultipliedInsteadOfDivided);
        assert_eq!(msg, "To undo multiplying x by 3, divide both sides by 3. You multiplied the right side by 3 instead.");
        let (r, msg, _) = reason("x/3=4", "x=4/3");
        assert_eq!(r, RejectReason::MultipliedInsteadOfDivided);
        assert!(msg.starts_with("To undo dividing x by 3, multiply both sides by 3."));
    }

    #[test]
    fn misconception_dropped_negative() {
        let (r, msg, _) = reason("-3x=12", "x=4");
        assert_eq!(r, RejectReason::DroppedNegativeCoefficient);
        assert_eq!(msg, "The coefficient of x is −3, not 3. Divide both sides by −3, so the other side changes sign too.");
        assert_eq!(reason("-x=5", "x=5").0, RejectReason::DroppedNegativeCoefficient);
    }

    #[test]
    fn fallback_not_equivalent_explains_both_sets() {
        let (r, _, explain) = reason("x+4=10", "x=7");
        assert_eq!(r, RejectReason::NotEquivalent);
        assert_eq!(explain, "Line above is true only at x = 6; yours is true only at x = 7.");
        let (_, _, explain) = reason("x+4=10", "x+4=x+5");
        assert_eq!(explain, "Line above is true only at x = 6; yours is never true.");
    }

    #[test]
    fn generated_wrong_lines_round_trip() {
        let cases = [("2x+3=11", "2x=8"), ("3(x-2)=2x+7", "3x-6=2x+7"), ("-3x=12", "x=-4"), ("3x-6=2x+7", "x-6=7")];
        let mut seen = std::collections::BTreeSet::new();
        for (p, i) in cases {
            let lines = misconception_lines(&prepare(p).unwrap(), &prepare(i).unwrap());
            assert!(!lines.is_empty(), "{p}");
            seen.extend(lines.into_iter().map(|(r, _)| r));
        }
        for r in [
            RejectReason::SignFlipOneSide,
            RejectReason::OneSideOnly,
            RejectReason::DividedOneTerm,
            RejectReason::PartialDistribution,
            RejectReason::CombinedUnlikeTerms,
            RejectReason::MultipliedInsteadOfDivided,
            RejectReason::DroppedNegativeCoefficient,
        ] {
            assert!(seen.contains(&r), "{r:?} never generated");
        }
    }
}
