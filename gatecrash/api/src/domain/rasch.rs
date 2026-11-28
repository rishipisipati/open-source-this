//! Rasch model primitives and EAP estimation (adapted from the reference CAT engine). Pure.

/// Number of quadrature nodes on [-4, 4].
pub const NODES: usize = 61;

/// Rasch probability of a correct answer.
pub fn p_correct(theta: f64, b: f64) -> f64 {
    1.0 / (1.0 + (-(theta - b)).exp())
}

/// Fisher information P(1-P).
pub fn information(theta: f64, b: f64) -> f64 {
    let p = p_correct(theta, b);
    p * (1.0 - p)
}

/// θ_k = -4 + 8k/60.
pub fn node(k: usize) -> f64 {
    -4.0 + 8.0 * k as f64 / (NODES - 1) as f64
}

/// ln(1 + e^x) without overflow.
fn softplus(x: f64) -> f64 {
    if x > 30.0 {
        x
    } else if x < -30.0 {
        x.exp()
    } else {
        x.exp().ln_1p()
    }
}

/// EAP estimate over 61 nodes with a N(0, 1) prior. `answers` are (b, correct). Returns (θ̂, SE).
pub fn eap(answers: &[(f64, bool)]) -> (f64, f64) {
    let mut logp = [0.0f64; NODES];
    for (k, lp) in logp.iter_mut().enumerate() {
        let t = node(k);
        let mut acc = -0.5 * t * t;
        for &(b, u) in answers {
            // ln P = -softplus(-(θ-b)); ln(1-P) = -softplus(θ-b)
            let d = t - b;
            acc -= if u { softplus(-d) } else { softplus(d) };
        }
        *lp = acc;
    }
    let max = logp.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut w = [0.0f64; NODES];
    let (mut sw, mut st) = (0.0, 0.0);
    for k in 0..NODES {
        w[k] = (logp[k] - max).exp();
        sw += w[k];
        st += node(k) * w[k];
    }
    let mean = st / sw;
    let sv: f64 = w.iter().enumerate().map(|(k, wk)| (node(k) - mean).powi(2) * wk).sum();
    // SE is strictly positive in practice; keep the DB CHECK (se > 0) safe for degenerate input.
    (mean, (sv / sw).sqrt().max(1e-6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prior_only() {
        let (t, se) = eap(&[]);
        assert!(t.abs() < 1e-9);
        assert!((se - 1.0).abs() < 0.01, "se {se}");
    }

    #[test]
    fn one_correct_at_zero_matches_known_value() {
        let (t, se) = eap(&[(0.0, true)]);
        assert!((t - 0.40).abs() < 0.02, "theta {t}");
        assert!((se - 0.92).abs() < 0.02, "se {se}");
    }

    #[test]
    fn raw_score_is_sufficient_and_extremes_stay_finite() {
        let (a, _) = eap(&[(0.5, true), (-0.5, false)]);
        let (b, _) = eap(&[(-0.5, true), (0.5, false)]);
        assert!((a - b).abs() < 1e-9);
        let all_right: Vec<(f64, bool)> = (0..30).map(|_| (3.5, true)).collect();
        let (t, se) = eap(&all_right);
        assert!(t > 3.0 && t <= 4.0 && se > 0.0);
        assert!((information(0.0, 0.0) - 0.25).abs() < 1e-12);
        assert!(p_correct(1.0, 0.0) > 0.7);
    }
}
