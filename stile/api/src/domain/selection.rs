//! Problem selection: the workspace template whose skills carry the most unmastered weight
//! sum(1 - P(L)); ties go to the template seen least recently (never seen first), then lowest id.

use super::bkt::THRESHOLD;
use super::skills::SkillCode;

#[derive(Debug, Clone)]
pub struct Candidate {
    pub template_id: i64,
    pub skills: Vec<SkillCode>,
    /// Unix seconds of the student's latest problem from this template (None = never seen).
    pub last_seen: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub template_id: i64,
    pub reason: String,
}

/// `p_l(skill)` gives the student's current P(L) (P(L0) when unobserved).
pub fn select(cands: &[Candidate], p_l: impl Fn(SkillCode) -> f64) -> Option<Choice> {
    let score = |c: &Candidate| c.skills.iter().map(|s| 1.0 - p_l(*s)).sum::<f64>();
    let best = cands.iter().max_by(|a, b| {
        let (sa, sb) = (score(a), score(b));
        if (sa - sb).abs() > 1e-9 {
            return sa.total_cmp(&sb);
        }
        // Least recently seen wins: never seen > old > recent, then the lower id.
        let ra = a.last_seen.unwrap_or(i64::MIN);
        let rb = b.last_seen.unwrap_or(i64::MIN);
        rb.cmp(&ra).then(b.template_id.cmp(&a.template_id))
    })?;
    Some(Choice { template_id: best.template_id, reason: reason(&best.skills, &p_l) })
}

/// One line: the weakest skill of the template, e.g. "Distribute is at 0.41."
pub fn reason(skills: &[SkillCode], p_l: impl Fn(SkillCode) -> f64) -> String {
    let weakest = skills.iter().map(|s| (*s, p_l(*s))).min_by(|a, b| a.1.total_cmp(&b.1));
    match weakest {
        Some((s, p)) if p < THRESHOLD => format!("{} is at {p:.2}.", s.name()),
        Some(_) => "Every skill here is mastered. This one is for review.".into(),
        None => "Practice problem.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SkillCode::*;

    fn c(id: i64, skills: &[SkillCode], last_seen: Option<i64>) -> Candidate {
        Candidate { template_id: id, skills: skills.to_vec(), last_seen }
    }

    #[test]
    fn picks_most_unmastered_weight_with_reason() {
        let p = |s: SkillCode| match s {
            Distribute => 0.41,
            AddSubConstant => 0.9,
            _ => 0.5,
        };
        let got = select(&[c(1, &[AddSubConstant], None), c(2, &[Distribute, AddSubConstant], Some(10))], p).unwrap();
        assert_eq!(got, Choice { template_id: 2, reason: "Distribute is at 0.41.".into() });
    }

    #[test]
    fn ties_go_to_least_recently_seen() {
        let p = |_: SkillCode| 0.5;
        let cands = [c(1, &[Distribute], Some(100)), c(2, &[AddSubConstant], Some(50)), c(3, &[DivideCoefficient], Some(70))];
        assert_eq!(select(&cands, p).unwrap().template_id, 2);
        let cands = [c(1, &[Distribute], Some(100)), c(2, &[AddSubConstant], None)];
        assert_eq!(select(&cands, p).unwrap().template_id, 2);
        let cands = [c(4, &[Distribute], None), c(3, &[AddSubConstant], None)];
        assert_eq!(select(&cands, p).unwrap().template_id, 3);
        assert!(select(&[], p).is_none());
    }

    #[test]
    fn mastered_reason() {
        assert_eq!(reason(&[Distribute], |_| 0.97), "Every skill here is mastered. This one is for review.");
    }
}
