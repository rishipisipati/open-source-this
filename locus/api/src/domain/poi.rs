//! Points of interest with explanations: roots and intersections (Brent on sign changes),
//! extrema (Brent minimisation: golden section + parabolic steps), y-intercepts (direct).

use serde::Serialize;

use super::geom::{round_sig, Frame};
use super::limits::{Deadline, MAX_POIS_PER_ROW};
use super::sample::Piece;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PoiKind {
    Root,
    ExtremumMin,
    ExtremumMax,
    YIntercept,
    Intersection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Brent,
    BrentMinimize,
    Direct,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Explain {
    pub method: Method,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bracket: Option<[f64; 2]>,
    pub iterations: u32,
    pub residual: f64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Poi {
    pub kind: PoiKind,
    pub x: f64,
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with_id: Option<String>,
    pub explain: Explain,
}

const EPS: f64 = f64::EPSILON;

/// Brent-Dekker root finding on a sign-change bracket. Returns (root, iterations).
pub fn brent_root(f: &dyn Fn(f64) -> f64, a0: f64, b0: f64, fa0: f64, fb0: f64, deadline: &Deadline) -> (f64, u32) {
    let (mut a, mut b, mut fa, mut fb) = (a0, b0, fa0, fb0);
    let xtol = 1e-14 * (b0 - a0).abs();
    let (mut c, mut fc) = (b, fb);
    let mut d = b - a;
    let mut e = d;
    for iter in 1..=100u32 {
        if (fb > 0.0 && fc > 0.0) || (fb < 0.0 && fc < 0.0) {
            c = a;
            fc = fa;
            d = b - a;
            e = d;
        }
        if fc.abs() < fb.abs() {
            a = b;
            b = c;
            c = a;
            fa = fb;
            fb = fc;
            fc = fa;
        }
        let tol1 = 2.0 * EPS * b.abs() + 0.5 * xtol;
        let xm = 0.5 * (c - b);
        if xm.abs() <= tol1 || fb == 0.0 || deadline.expired() {
            return (b, iter);
        }
        if e.abs() >= tol1 && fa.abs() > fb.abs() {
            let s = fb / fa;
            let (mut p, mut q);
            if a == c {
                p = 2.0 * xm * s;
                q = 1.0 - s;
            } else {
                let qq = fa / fc;
                let r = fb / fc;
                p = s * (2.0 * xm * qq * (qq - r) - (b - a) * (r - 1.0));
                q = (qq - 1.0) * (r - 1.0) * (s - 1.0);
            }
            if p > 0.0 {
                q = -q;
            }
            p = p.abs();
            let min1 = 3.0 * xm * q - (tol1 * q).abs();
            let min2 = (e * q).abs();
            if 2.0 * p < min1.min(min2) {
                e = d;
                d = p / q;
            } else {
                d = xm;
                e = d;
            }
        } else {
            d = xm;
            e = d;
        }
        a = b;
        fa = fb;
        b += if d.abs() > tol1 { d } else { tol1.copysign(xm) };
        fb = f(b);
    }
    (b, 100)
}

/// Brent minimisation on [a, b] starting from x0. Returns (x, f(x), iterations, final width).
pub fn brent_min(f: &dyn Fn(f64) -> f64, a0: f64, b0: f64, x0: f64, deadline: &Deadline) -> (f64, f64, u32, f64) {
    const CGOLD: f64 = 0.381_966_011_250_105_1;
    let (mut a, mut b) = (a0.min(b0), a0.max(b0));
    let abs_tol = 1e-12 * (b - a);
    let (mut x, mut w, mut v) = (x0, x0, x0);
    let mut fx = f(x);
    let (mut fw, mut fv) = (fx, fx);
    let (mut d, mut e) = (0.0f64, 0.0f64);
    let mut iters = 0u32;
    for iter in 1..=100u32 {
        iters = iter;
        let xm = 0.5 * (a + b);
        let tol1 = EPS.sqrt() * x.abs() + abs_tol;
        let tol2 = 2.0 * tol1;
        if (x - xm).abs() <= tol2 - 0.5 * (b - a) || deadline.expired() {
            break;
        }
        let mut golden = true;
        if e.abs() > tol1 {
            let r = (x - w) * (fx - fv);
            let mut q = (x - v) * (fx - fw);
            let mut p = (x - v) * q - (x - w) * r;
            q = 2.0 * (q - r);
            if q > 0.0 {
                p = -p;
            }
            q = q.abs();
            let etemp = e;
            if !(p.abs() >= (0.5 * q * etemp).abs() || p <= q * (a - x) || p >= q * (b - x)) {
                e = d;
                d = p / q;
                let u = x + d;
                if u - a < tol2 || b - u < tol2 {
                    d = tol1.copysign(xm - x);
                }
                golden = false;
            }
        }
        if golden {
            e = if x >= xm { a - x } else { b - x };
            d = CGOLD * e;
        }
        let u = if d.abs() >= tol1 { x + d } else { x + tol1.copysign(d) };
        let fu = f(u);
        if fu <= fx {
            if u >= x {
                a = x;
            } else {
                b = x;
            }
            v = w;
            fv = fw;
            w = x;
            fw = fx;
            x = u;
            fx = fu;
        } else {
            if u < x {
                a = u;
            } else {
                b = u;
            }
            if fu <= fw || w == x {
                v = w;
                fv = fw;
                w = u;
                fw = fu;
            } else if fu <= fv || v == x || v == w {
                v = u;
                fv = fu;
            }
        }
    }
    (x, fx, iters, b - a)
}

pub fn fmt(v: f64) -> String {
    let r = round_sig(v, 4);
    if r == 0.0 {
        return "0".into();
    }
    let s = format!("{r}");
    if s.len() > 12 {
        format!("{r:.3e}")
    } else {
        s
    }
}

/// Round for output and snap float noise (|v| below 1e-12 of the viewport span) to 0.
fn snap(v: f64, span: f64) -> f64 {
    if v.abs() < 1e-12 * span {
        0.0
    } else {
        round_sig(v, 10)
    }
}

fn in_view(fr: &Frame, x: f64, y: f64) -> bool {
    x >= fr.vp.xmin && x <= fr.vp.xmax && y >= fr.vp.ymin && y <= fr.vp.ymax
}

fn bracket(fr: &Frame, a: f64, b: f64) -> [f64; 2] {
    [fr.qx(a), fr.qx(b)]
}

/// Roots, extrema and the y-intercept of y = f(x) from its sampled pieces.
pub fn curve_pois(f: &dyn Fn(f64) -> f64, pieces: &[Piece], fr: &Frame, text: &str, deadline: &Deadline) -> (Vec<Poi>, bool) {
    let mut out: Vec<Poi> = Vec::new();
    let mut truncated = false;
    let span = fr.vp.width();
    let push = |out: &mut Vec<Poi>, p: Poi| -> bool {
        if !in_view(fr, p.x, p.y) {
            return true;
        }
        if out.iter().any(|q| q.kind == p.kind && (q.x - p.x).abs() < 1e-9 * span) {
            return true;
        }
        if out.len() >= MAX_POIS_PER_ROW {
            return false;
        }
        out.push(p);
        true
    };
    'pieces: for piece in pieces {
        for (i, w) in piece.windows(2).enumerate() {
            if deadline.expired() {
                truncated = true;
                break 'pieces;
            }
            let ((xa, ya), (xb, yb)) = (w[0], w[1]);
            if ya == 0.0 && i > 0 && piece[i - 1].1 != 0.0 && yb != 0.0 {
                let p = Poi {
                    kind: PoiKind::Root,
                    x: snap(xa, fr.vp.width()),
                    y: 0.0,
                    with_id: None,
                    explain: Explain {
                        method: Method::Direct,
                        bracket: None,
                        iterations: 0,
                        residual: 0.0,
                        note: format!("f(x) = {text} is exactly 0 at the sample x = {}.", fmt(xa)),
                    },
                };
                if !push(&mut out, p) {
                    truncated = true;
                    break 'pieces;
                }
            } else if ya * yb < 0.0 {
                let (x, it) = brent_root(f, xa, xb, ya, yb, deadline);
                let r = f(x).abs();
                if r.is_finite() && r <= 1e-6 * (1.0 + fr.vp.height()) {
                    let p = Poi {
                        kind: PoiKind::Root,
                        x: snap(x, fr.vp.width()),
                        y: 0.0,
                        with_id: None,
                        explain: Explain {
                            method: Method::Brent,
                            bracket: Some(bracket(fr, xa, xb)),
                            iterations: it,
                            residual: r,
                            note: format!("Sign change of f(x) = {text} between x = {} and x = {}.", fmt(xa), fmt(xb)),
                        },
                    };
                    if !push(&mut out, p) {
                        truncated = true;
                        break 'pieces;
                    }
                }
            }
        }
        for i in 1..piece.len().saturating_sub(1) {
            let (y0, y1, y2) = (piece[i - 1].1, piece[i].1, piece[i + 1].1);
            let is_max = y1 > y0 && y1 >= y2;
            let is_min = y1 < y0 && y1 <= y2;
            if !(is_max || is_min) {
                continue;
            }
            if deadline.expired() {
                truncated = true;
                break 'pieces;
            }
            let (a, b) = (piece[i - 1].0, piece[i + 1].0);
            let sign = if is_max { -1.0 } else { 1.0 };
            let g = |x: f64| {
                let v = f(x);
                if v.is_finite() {
                    sign * v
                } else {
                    f64::INFINITY
                }
            };
            let (x, gx, it, width) = brent_min(&g, a, b, piece[i].0, deadline);
            if !gx.is_finite() || x <= a || x >= b {
                continue;
            }
            let (kind, word) = if is_max { (PoiKind::ExtremumMax, "maximum") } else { (PoiKind::ExtremumMin, "minimum") };
            let p = Poi {
                kind,
                x: snap(x, fr.vp.width()),
                y: snap(sign * gx, fr.vp.height()),
                with_id: None,
                explain: Explain {
                    method: Method::BrentMinimize,
                    bracket: Some(bracket(fr, a, b)),
                    iterations: it,
                    residual: width.abs(),
                    note: format!("Local {word} of f(x) = {text}; residual is the final bracket width."),
                },
            };
            if !push(&mut out, p) {
                truncated = true;
                break 'pieces;
            }
        }
    }
    if fr.vp.xmin <= 0.0 && 0.0 <= fr.vp.xmax {
        let y0 = f(0.0);
        if y0.is_finite() {
            let p = Poi {
                kind: PoiKind::YIntercept,
                x: 0.0,
                y: snap(y0, fr.vp.height()),
                with_id: None,
                explain: Explain {
                    method: Method::Direct,
                    bracket: None,
                    iterations: 0,
                    residual: 0.0,
                    note: format!("Evaluated f(0) directly for f(x) = {text}."),
                },
            };
            if !push(&mut out, p) {
                truncated = true;
            }
        }
    }
    (out, truncated)
}

/// One curve taking part in intersections.
pub struct Curve<'a> {
    pub row: usize,
    pub id: &'a str,
    pub text: &'a str,
    pub f: &'a dyn Fn(f64) -> f64,
}

/// Pairwise intersections of explicit curves in view: Brent on sign changes of f - g over a
/// 512-interval grid. Returns (row of the first curve, poi with `with_id` = second curve).
pub fn intersections(curves: &[Curve], fr: &Frame, deadline: &Deadline) -> (Vec<(usize, Poi)>, bool) {
    const N: usize = 512;
    let xs: Vec<f64> = (0..=N).map(|i| fr.vp.xmin + fr.vp.width() * (i as f64) / (N as f64)).collect();
    let mut vals: Vec<Vec<f64>> = Vec::with_capacity(curves.len());
    for c in curves {
        if deadline.expired() {
            return (Vec::new(), true);
        }
        vals.push(xs.iter().map(|&x| (c.f)(x)).collect());
    }
    let mut out = Vec::new();
    let tol = 1e-6 * (1.0 + fr.vp.height());
    for i in 0..curves.len() {
        for j in i + 1..curves.len() {
            if deadline.expired() {
                return (out, true);
            }
            let (ci, cj) = (&curves[i], &curves[j]);
            let d: Vec<f64> = vals[i].iter().zip(&vals[j]).map(|(a, b)| a - b).collect();
            let zeros = d.iter().filter(|v| v.abs() < 1e-12).count();
            if zeros * 4 > d.len() {
                continue; // the same curve
            }
            let diff = |x: f64| (ci.f)(x) - (cj.f)(x);
            let note_f = format!("({}) - ({})", ci.text, cj.text);
            let mut found: Vec<Poi> = Vec::new();
            for k in 0..N {
                let (da, db) = (d[k], d[k + 1]);
                if !(da.is_finite() && db.is_finite()) {
                    continue;
                }
                let (x, explain) = if da == 0.0 && k > 0 {
                    (
                        xs[k],
                        Explain {
                            method: Method::Direct,
                            bracket: None,
                            iterations: 0,
                            residual: 0.0,
                            note: format!("{note_f} is exactly 0 at the grid point x = {}.", fmt(xs[k])),
                        },
                    )
                } else if da * db < 0.0 {
                    let (x, it) = brent_root(&diff, xs[k], xs[k + 1], da, db, deadline);
                    let r = diff(x).abs();
                    if !(r.is_finite() && r <= tol) {
                        continue;
                    }
                    (
                        x,
                        Explain {
                            method: Method::Brent,
                            bracket: Some(bracket(fr, xs[k], xs[k + 1])),
                            iterations: it,
                            residual: r,
                            note: format!("Solved {note_f} = 0 on [{}, {}].", fmt(xs[k]), fmt(xs[k + 1])),
                        },
                    )
                } else {
                    continue;
                };
                let y = (ci.f)(x);
                if !y.is_finite() || !in_view(fr, x, y) || found.iter().any(|p| (p.x - x).abs() < 1e-9 * fr.vp.width()) {
                    continue;
                }
                found.push(Poi {
                    kind: PoiKind::Intersection,
                    x: snap(x, fr.vp.width()),
                    y: snap(y, fr.vp.height()),
                    with_id: Some(cj.id.to_string()),
                    explain,
                });
            }
            out.extend(found.into_iter().map(|p| (ci.row, p)));
        }
    }
    (out, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::Viewport;

    #[test]
    fn brent_root_is_accurate() {
        let f = |x: f64| x * x - 2.0;
        let (x, it) = brent_root(&f, 1.0, 2.0, -1.0, 2.0, &Deadline::never());
        assert!((x - 2f64.sqrt()).abs() < 1e-14, "{x}");
        assert!(it < 15, "{it}");
        let g = |x: f64| x.cos() - x;
        let (x, _) = brent_root(&g, 0.0, 1.0, 1.0, 1f64.cos() - 1.0, &Deadline::never());
        assert!((x - 0.739_085_133_215_160_6).abs() < 1e-14);
        let h = |x: f64| (x - 1.0).powi(3);
        let (x, it) = brent_root(&h, 0.0, 3.0, -1.0, 8.0, &Deadline::never());
        assert!((x - 1.0).abs() < 1e-5 && it <= 100, "{x}");
    }

    #[test]
    fn brent_min_finds_minimum() {
        let f = |x: f64| (x - 0.3).powi(2) + 1.0;
        let (x, fx, it, w) = brent_min(&f, -1.0, 1.0, 0.0, &Deadline::never());
        assert!((x - 0.3).abs() < 1e-7 && (fx - 1.0).abs() < 1e-12 && it > 0 && w < 1e-6, "{x} {w}");
    }

    #[test]
    fn parabola_pois() {
        let vp = Viewport { xmin: -3.0, xmax: 3.0, ymin: -3.0, ymax: 7.0 };
        let fr = Frame::new(vp, 600, 1000);
        let f = |x: f64| x * x - 2.0;
        let s = crate::domain::sample::explicit(&f, -3.0, 3.0, fr.sx(), fr.sy(), 2000, &Deadline::never());
        let (p, tr) = curve_pois(&f, &s.pieces, &fr, "x^2 - 2", &Deadline::never());
        assert!(!tr);
        let roots: Vec<f64> = p.iter().filter(|p| p.kind == PoiKind::Root).map(|p| p.x).collect();
        assert_eq!(roots.len(), 2, "{p:?}");
        assert!((roots[0] + 2f64.sqrt()).abs() < 1e-9 && (roots[1] - 2f64.sqrt()).abs() < 1e-9);
        let min = p.iter().find(|p| p.kind == PoiKind::ExtremumMin).unwrap();
        assert!(min.x.abs() < 1e-6 && (min.y + 2.0).abs() < 1e-9);
        assert!(p.iter().any(|p| p.kind == PoiKind::YIntercept && p.y == -2.0));
    }

    #[test]
    fn intersections_of_line_and_parabola() {
        let vp = Viewport { xmin: -5.0, xmax: 5.0, ymin: -5.0, ymax: 10.0 };
        let fr = Frame::new(vp, 800, 600);
        let f = |x: f64| x * x;
        let g = |x: f64| x + 2.0;
        let cs = [Curve { row: 0, id: "a", text: "x^2", f: &f }, Curve { row: 1, id: "b", text: "x + 2", f: &g }];
        let (out, _) = intersections(&cs, &fr, &Deadline::never());
        let xs: Vec<f64> = out.iter().map(|(_, p)| p.x).collect();
        assert_eq!(xs.len(), 2, "{out:?}");
        assert!((xs[0] + 1.0).abs() < 1e-9 && (xs[1] - 2.0).abs() < 1e-9);
        assert_eq!(out[0].1.with_id.as_deref(), Some("b"));
    }
}
