//! Levenberg-Marquardt least squares for `lhs ~ rhs` over table rows. Deterministic: the start
//! is the slider values (else 1); when that start does not converge to a good fit, a fixed list
//! of alternative starts is tried and the best one reported (with its start).

use serde::Serialize;

use super::eval::{Code, Program, Vars};
use super::limits::{Deadline, MAX_LM_ITERATIONS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    StepTolerance,
    GradientTolerance,
    MaxIterations,
    Singular,
    Deadline,
}

impl StopReason {
    pub fn converged(self) -> bool {
        matches!(self, StopReason::StepTolerance | StopReason::GradientTolerance)
    }
    pub fn text(self) -> &'static str {
        match self {
            StopReason::StepTolerance => "the step became negligible",
            StopReason::GradientTolerance => "the gradient vanished",
            StopReason::MaxIterations => "the iteration limit was reached",
            StopReason::Singular => "the normal equations were singular",
            StopReason::Deadline => "the time budget ran out",
        }
    }
}

pub struct Problem<'a> {
    pub prog: &'a Program,
    pub lhs: &'a Code,
    pub rhs: &'a Code,
    /// Column values per used table row (complete rows only).
    pub data: &'a [Vec<f64>],
    pub n_cols: usize,
}

#[derive(Debug, Clone)]
pub struct Fit {
    pub params: Vec<f64>,
    pub start: Vec<f64>,
    pub sse: f64,
    pub r2: Option<f64>,
    pub rmse: f64,
    pub residuals: Vec<f64>,
    pub iterations: u32,
    pub stop: StopReason,
    pub restarted: bool,
}

impl Problem<'_> {
    fn residuals(&self, p: &[f64], out: &mut Vec<f64>) -> f64 {
        out.clear();
        let mut ext = [0.0f64; 32];
        let n = self.n_cols + p.len();
        ext[self.n_cols..n].copy_from_slice(p);
        let mut sse = 0.0;
        for row in self.data {
            ext[..self.n_cols].copy_from_slice(row);
            let v = Vars { x: 0.0, y: 0.0, t: 0.0, theta: 0.0, ext: &ext[..n] };
            let r = self.prog.eval(self.lhs, &v, 0.0) - self.prog.eval(self.rhs, &v, 0.0);
            sse += r * r;
            out.push(r);
        }
        sse
    }

    fn lhs_values(&self, p: &[f64]) -> Vec<f64> {
        let mut ext = [0.0f64; 32];
        let n = self.n_cols + p.len();
        ext[self.n_cols..n].copy_from_slice(p);
        self.data
            .iter()
            .map(|row| {
                ext[..self.n_cols].copy_from_slice(row);
                self.prog.eval(self.lhs, &Vars { x: 0.0, y: 0.0, t: 0.0, theta: 0.0, ext: &ext[..n] }, 0.0)
            })
            .collect()
    }

    /// One LM run from `start`. Err when the model is not finite at the start.
    fn lm(&self, start: &[f64], deadline: &Deadline) -> Option<(Vec<f64>, f64, u32, StopReason)> {
        let n = start.len();
        let m = self.data.len();
        let mut p = start.to_vec();
        let mut r = Vec::with_capacity(m);
        let mut sse = self.residuals(&p, &mut r);
        if !sse.is_finite() {
            return None;
        }
        if n == 0 {
            return Some((p, sse, 0, StopReason::GradientTolerance));
        }
        let mut lambda = 1e-3;
        let mut jac = vec![0.0f64; m * n];
        let mut rt = Vec::with_capacity(m);
        let mut stop = StopReason::MaxIterations;
        let mut iters = 0u32;
        for it in 1..=MAX_LM_ITERATIONS as u32 {
            iters = it;
            if deadline.expired() {
                stop = StopReason::Deadline;
                break;
            }
            // forward-difference Jacobian of the residuals
            for j in 0..n {
                let h = f64::EPSILON.sqrt() * p[j].abs().max(1e-3);
                let old = p[j];
                p[j] = old + h;
                self.residuals(&p, &mut rt);
                p[j] = old;
                for i in 0..m {
                    jac[i * n + j] = (rt[i] - r[i]) / h;
                }
            }
            let mut a = vec![0.0f64; n * n];
            let mut g = vec![0.0f64; n];
            for i in 0..m {
                for j in 0..n {
                    let jij = jac[i * n + j];
                    g[j] += jij * r[i];
                    for k in 0..n {
                        a[j * n + k] += jij * jac[i * n + k];
                    }
                }
            }
            if a.iter().chain(g.iter()).any(|v| !v.is_finite()) {
                stop = StopReason::Singular;
                break;
            }
            let gmax = g.iter().fold(0.0f64, |acc, v| acc.max(v.abs()));
            if gmax <= 1e-12 * (1.0 + sse) {
                stop = StopReason::GradientTolerance;
                break;
            }
            let mut accepted = None;
            let mut singular = false;
            for _ in 0..12 {
                let mut aa = a.clone();
                for j in 0..n {
                    aa[j * n + j] += lambda * a[j * n + j].max(1e-12);
                }
                let neg_g: Vec<f64> = g.iter().map(|v| -v).collect();
                let Some(delta) = solve(&mut aa, neg_g, n) else {
                    singular = true;
                    lambda *= 10.0;
                    continue;
                };
                singular = false;
                let cand: Vec<f64> = p.iter().zip(&delta).map(|(a, d)| a + d).collect();
                let s_new = self.residuals(&cand, &mut rt);
                if s_new.is_finite() && s_new <= sse {
                    accepted = Some((cand, s_new, delta));
                    lambda = (lambda / 3.0).max(1e-12);
                    break;
                }
                lambda *= 4.0;
            }
            match accepted {
                Some((cand, s_new, delta)) => {
                    let step = delta.iter().zip(&cand).fold(0.0f64, |acc, (d, x)| acc.max(d.abs() / (x.abs() + 1e-8)));
                    let gain = sse - s_new;
                    p = cand;
                    std::mem::swap(&mut r, &mut rt);
                    sse = s_new;
                    if step <= 1e-10 || gain <= 1e-14 * sse.max(1e-300) {
                        stop = StopReason::StepTolerance;
                        break;
                    }
                }
                None if singular => {
                    stop = StopReason::Singular;
                    break;
                }
                None => {
                    // No downhill step at any damping: we are at a (local) minimum.
                    stop = StopReason::StepTolerance;
                    break;
                }
            }
        }
        Some((p, sse, iters, stop))
    }

    /// Fit with the given start (slider values else 1); `fixed[j]` marks slider-started params
    /// that keep their start when restarting.
    pub fn fit(&self, start: &[f64], fixed: &[bool], deadline: &Deadline) -> Option<Fit> {
        let (mut best_p, mut best_sse, mut best_it, mut best_stop) = self.lm(start, deadline)?;
        let mut best_start = start.to_vec();
        let mut restarted = false;
        let lhs = self.lhs_values(&best_p);
        let mean = lhs.iter().sum::<f64>() / lhs.len().max(1) as f64;
        let sst: f64 = lhs.iter().map(|v| (v - mean).powi(2)).sum();
        let good = |sse: f64, stop: StopReason| stop.converged() && (sst == 0.0 || sse <= 0.05 * sst);
        if !good(best_sse, best_stop) && !start.is_empty() {
            for alt in [0.1, -1.0, 10.0, 0.01, -0.1, 100.0] {
                if deadline.expired() {
                    break;
                }
                let s: Vec<f64> = start.iter().zip(fixed).map(|(v, f)| if *f { *v } else { alt }).collect();
                if let Some((p, sse, it, stop)) = self.lm(&s, deadline) {
                    let better = (stop.converged() && !best_stop.converged()) || (stop.converged() == best_stop.converged() && sse < best_sse * (1.0 - 1e-9));
                    if better {
                        (best_p, best_sse, best_it, best_stop, best_start) = (p, sse, it, stop, s);
                        restarted = true;
                    }
                    if good(best_sse, best_stop) {
                        break;
                    }
                }
            }
        }
        let mut res = Vec::new();
        let sse = self.residuals(&best_p, &mut res);
        if !sse.is_finite() {
            return None;
        }
        let lhs = self.lhs_values(&best_p);
        let mean = lhs.iter().sum::<f64>() / lhs.len().max(1) as f64;
        let sst: f64 = lhs.iter().map(|v| (v - mean).powi(2)).sum();
        let r2 = if sst > 0.0 && sst.is_finite() { Some(1.0 - sse / sst) } else { None };
        Some(Fit {
            params: best_p,
            start: best_start,
            sse,
            r2,
            rmse: (sse / res.len().max(1) as f64).sqrt(),
            residuals: res,
            iterations: best_it,
            stop: best_stop,
            restarted,
        })
    }
}

/// Gaussian elimination with partial pivoting; None when singular.
fn solve(a: &mut [f64], mut b: Vec<f64>, n: usize) -> Option<Vec<f64>> {
    let scale = a.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-300);
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| a[i * n + col].abs().total_cmp(&a[j * n + col].abs()))?;
        if a[piv * n + col].abs() <= 1e-14 * scale {
            return None;
        }
        if piv != col {
            for k in 0..n {
                a.swap(piv * n + k, col * n + k);
            }
            b.swap(piv, col);
        }
        for row in col + 1..n {
            let f = a[row * n + col] / a[col * n + col];
            for k in col..n {
                a[row * n + k] -= f * a[col * n + k];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let mut s = b[row];
        for k in row + 1..n {
            s -= a[row * n + k] * x[k];
        }
        x[row] = s / a[row * n + row];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ast::BinOp;

    fn bx(c: Code) -> Box<Code> {
        Box::new(c)
    }

    #[test]
    fn lm_recovers_exact_exponential() {
        // y = a * exp(-k x) + 21 with a = 69, k = 0.07; ext = [x, y, a, k]
        let rhs = Code::Bin(
            BinOp::Add,
            bx(Code::Bin(
                BinOp::Mul,
                bx(Code::Ext(2)),
                bx(Code::F1(
                    crate::domain::ast::Func::Exp,
                    bx(Code::Neg(bx(Code::Bin(BinOp::Mul, bx(Code::Ext(3)), bx(Code::Ext(0)))))),
                )),
            )),
            bx(Code::Num(21.0)),
        );
        let lhs = Code::Ext(1);
        let data: Vec<Vec<f64>> = (0..16)
            .map(|i| {
                let x = 2.0 * f64::from(i);
                vec![x, 69.0 * (-0.07 * x).exp() + 21.0]
            })
            .collect();
        let prog = Program::default();
        let p = Problem { prog: &prog, lhs: &lhs, rhs: &rhs, data: &data, n_cols: 2 };
        let fit = p.fit(&[1.0, 1.0], &[false, false], &Deadline::never()).unwrap();
        assert!(fit.stop.converged(), "{:?}", fit.stop);
        assert!((fit.params[0] - 69.0).abs() < 1e-6, "{:?}", fit.params);
        assert!((fit.params[1] - 0.07).abs() < 1e-9, "{:?}", fit.params);
        assert!(fit.r2.unwrap() > 0.999_999_999);
        assert!(fit.rmse < 1e-6);
        assert_eq!(fit.residuals.len(), 16);
    }

    #[test]
    fn linear_fit_and_constant_data() {
        // y = m x + b
        let rhs = Code::Bin(BinOp::Add, bx(Code::Bin(BinOp::Mul, bx(Code::Ext(2)), bx(Code::Ext(0)))), bx(Code::Ext(3)));
        let lhs = Code::Ext(1);
        let data = vec![vec![0.0, 1.0], vec![1.0, 3.0], vec![2.0, 5.0]];
        let prog = Program::default();
        let p = Problem { prog: &prog, lhs: &lhs, rhs: &rhs, data: &data, n_cols: 2 };
        let fit = p.fit(&[1.0, 1.0], &[false, false], &Deadline::never()).unwrap();
        assert!((fit.params[0] - 2.0).abs() < 1e-9 && (fit.params[1] - 1.0).abs() < 1e-9);
        let flat = vec![vec![0.0, 2.0], vec![1.0, 2.0]];
        let p = Problem { prog: &prog, lhs: &lhs, rhs: &rhs, data: &flat, n_cols: 2 };
        assert_eq!(p.fit(&[1.0, 1.0], &[false, false], &Deadline::never()).unwrap().r2, None);
    }
}
