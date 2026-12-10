//! Bayesian knowledge tracing: standard update with a printable arithmetic trace, folds for
//! replay, parameter validation.

pub const THRESHOLD: f64 = 0.95;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub p_l0: f64,
    pub p_t: f64,
    pub p_g: f64,
    pub p_s: f64,
}

/// Field errors for a parameter set: each in [0, 1] and p_g + p_s < 1.
pub fn validate(p: &Params) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for (name, v) in [("p_l0", p.p_l0), ("p_t", p.p_t), ("p_g", p.p_g), ("p_s", p.p_s)] {
        if !v.is_finite() || !(0.0..=1.0).contains(&v) {
            out.push((name, "Use a value between 0 and 1.".to_string()));
        }
    }
    if out.is_empty() && p.p_g + p.p_s >= 1.0 {
        out.push(("p_g", "P(G) plus P(S) must be less than 1, otherwise a correct answer lowers mastery.".to_string()));
    }
    out
}

fn fmt(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// One observation: (posterior, arithmetic text).
pub fn update(prior: f64, correct: bool, p: &Params) -> (f64, String) {
    let (num, den, text_num, text_den, label) = if correct {
        let n = prior * (1.0 - p.p_s);
        let d = n + (1.0 - prior) * p.p_g;
        (
            n,
            d,
            format!("{}·(1 − {})", fmt(prior), fmt(p.p_s)),
            format!("{}·(1 − {}) + {}·{}", fmt(prior), fmt(p.p_s), fmt(1.0 - prior), fmt(p.p_g)),
            "correct",
        )
    } else {
        let n = prior * p.p_s;
        let d = n + (1.0 - prior) * (1.0 - p.p_g);
        (
            n,
            d,
            format!("{}·{}", fmt(prior), fmt(p.p_s)),
            format!("{}·{} + {}·(1 − {})", fmt(prior), fmt(p.p_s), fmt(1.0 - prior), fmt(p.p_g)),
            "wrong",
        )
    };
    let cond = if den > 0.0 { num / den } else { prior };
    let post = (cond + (1.0 - cond) * p.p_t).clamp(0.0, 1.0);
    let text = format!(
        "P(L|{label}) = {text_num} / ({text_den}) = {cond:.2}; {cond:.2} + {:.2}·{} = {post:.2}",
        1.0 - cond,
        fmt(p.p_t)
    );
    (post, text)
}

pub fn fold(p: &Params, obs: impl IntoIterator<Item = bool>) -> f64 {
    obs.into_iter().fold(p.p_l0, |acc, c| update(acc, c, p).0)
}

pub fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Params = Params { p_l0: 0.2, p_t: 0.15, p_g: 0.2, p_s: 0.1 };

    #[test]
    fn update_matches_hand_arithmetic() {
        let (post, text) = update(0.2, true, &P);
        // 0.18 / (0.18 + 0.16) = 0.5294; + 0.4706·0.15 = 0.6
        assert!((post - 0.6).abs() < 1e-3, "{post}");
        assert_eq!(text, "P(L|correct) = 0.2·(1 − 0.1) / (0.2·(1 − 0.1) + 0.8·0.2) = 0.53; 0.53 + 0.47·0.15 = 0.60");
        let (post, text) = update(0.6, false, &P);
        assert!(post < 0.6);
        assert!(text.starts_with("P(L|wrong) = 0.6·0.1 / (0.6·0.1 + 0.4·(1 − 0.2))"), "{text}");
    }

    #[test]
    fn fold_reaches_mastery_with_correct_answers() {
        let p = fold(&P, std::iter::repeat_n(true, 8));
        assert!(p >= THRESHOLD, "{p}");
        assert_eq!(fold(&P, []), 0.2);
        assert!(fold(&P, [false, false, false]) < 0.2);
    }

    #[test]
    fn validation() {
        assert!(validate(&P).is_empty());
        assert_eq!(validate(&Params { p_g: 0.6, p_s: 0.4, ..P })[0].0, "p_g");
        assert_eq!(validate(&Params { p_t: 1.5, ..P })[0].0, "p_t");
        assert_eq!(validate(&Params { p_l0: f64::NAN, ..P })[0].0, "p_l0");
    }
}
