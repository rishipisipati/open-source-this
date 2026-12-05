//! Adaptive samplers. Explicit: bisect while the midpoint leaves the chord by > 0.5 px, down to
//! ~1/16 px; at the finest level a chord that still fails and looks like a jump (non-monotone
//! or one-sided) breaks the polyline, as do non-finite values. Parametric/polar use the same
//! scheme on screen-space distance (midpoint off the chord by > 0.5 px, chord > 48 px, or a turn
//! > 20° over more than a pixel), depth-capped, within the per-curve sample budget.

use super::limits::Deadline;

pub type Piece = Vec<(f64, f64)>;

pub struct Sampled {
    pub pieces: Vec<Piece>,
    pub truncated: bool,
}

const TOL_PX: f64 = 0.5;
/// cos(20°): parametric/polar intervals that turn more than this are split.
const MAX_TURN_COS: f64 = 0.939_692_620_785_908_4;

struct S1<'a> {
    f: &'a dyn Fn(f64) -> f64,
    sy: f64,
    maxd: u32,
    count: usize,
    budget: usize,
    deadline: &'a Deadline,
    truncated: bool,
    pieces: Vec<Piece>,
    cur: Piece,
}

impl S1<'_> {
    fn eval(&mut self, x: f64) -> f64 {
        self.count += 1;
        if self.count.is_multiple_of(64) && self.deadline.expired() {
            self.truncated = true;
        }
        (self.f)(x)
    }
    fn end_piece(&mut self) {
        let p = std::mem::take(&mut self.cur);
        if p.len() >= 2 {
            self.pieces.push(p);
        }
    }
    fn link(&mut self, ya: f64, xb: f64, yb: f64, jump: bool) {
        if !yb.is_finite() {
            self.end_piece();
        } else if !ya.is_finite() || jump {
            self.end_piece();
            self.cur.push((xb, yb));
        } else {
            self.cur.push((xb, yb));
        }
    }
    fn refine(&mut self, xa: f64, ya: f64, xb: f64, yb: f64, d: u32) {
        if self.truncated || self.count >= self.budget {
            if self.count >= self.budget {
                self.truncated = true;
            }
            self.link(ya, xb, yb, false);
            return;
        }
        let xm = 0.5 * (xa + xb);
        let ym = self.eval(xm);
        let (fa, fb, fm) = (ya.is_finite(), yb.is_finite(), ym.is_finite());
        let off_chord = fa && fb && fm && (ym - 0.5 * (ya + yb)).abs() * self.sy > TOL_PX;
        let edge = fa != fb || (fa && fb && !fm) || (!fa && !fb && fm);
        if d < self.maxd && (off_chord || edge) {
            self.refine(xa, ya, xm, ym, d + 1);
            self.refine(xm, ym, xb, yb, d + 1);
            return;
        }
        let jump = fa && fb && (!fm || (off_chord && is_jump(ya, ym, yb, self.sy)));
        self.link(ya, xb, yb, jump);
    }
}

fn is_jump(ya: f64, ym: f64, yb: f64, sy: f64) -> bool {
    let d1 = ym - ya;
    let d2 = yb - ym;
    let big = d1.abs().max(d2.abs());
    if big * sy < 2.0 {
        return false;
    }
    d1 * d2 < 0.0 || d1.abs().min(d2.abs()) < 0.05 * big
}

/// Sample `f` on [a, b]. `sx`/`sy`: px per world unit of the independent/dependent axis.
pub fn explicit(f: &dyn Fn(f64) -> f64, a: f64, b: f64, sx: f64, sy: f64, budget: usize, deadline: &Deadline) -> Sampled {
    let mut s = S1 { f, sy, maxd: 1, count: 0, budget, deadline, truncated: false, pieces: Vec::new(), cur: Vec::new() };
    if b <= a || !a.is_finite() || !b.is_finite() {
        return Sampled { pieces: Vec::new(), truncated: false };
    }
    let span_px = (b - a) * sx;
    let n0 = ((span_px / 8.0).ceil() as usize).clamp(16, 256).min(budget.max(2) / 2);
    let interval_px = span_px / n0 as f64;
    s.maxd = ((interval_px * 16.0).max(1.0).log2().ceil() as u32).clamp(1, 12);
    let mut xa = a;
    let mut ya = s.eval(a);
    if ya.is_finite() {
        s.cur.push((xa, ya));
    }
    for i in 1..=n0 {
        let xb = if i == n0 { b } else { a + (b - a) * (i as f64) / (n0 as f64) };
        let yb = s.eval(xb);
        s.refine(xa, ya, xb, yb, 0);
        xa = xb;
        ya = yb;
    }
    s.end_piece();
    Sampled { pieces: s.pieces, truncated: s.truncated }
}

struct S2<'a> {
    f: &'a dyn Fn(f64) -> (f64, f64),
    sx: f64,
    sy: f64,
    span_px: f64,
    maxd: u32,
    count: usize,
    budget: usize,
    deadline: &'a Deadline,
    truncated: bool,
    pieces: Vec<Piece>,
    cur: Piece,
}

fn fin(p: (f64, f64)) -> bool {
    p.0.is_finite() && p.1.is_finite()
}

impl S2<'_> {
    fn eval(&mut self, t: f64) -> (f64, f64) {
        self.count += 1;
        if self.count.is_multiple_of(64) && self.deadline.expired() {
            self.truncated = true;
        }
        (self.f)(t)
    }
    fn end_piece(&mut self) {
        let p = std::mem::take(&mut self.cur);
        if p.len() >= 2 {
            self.pieces.push(p);
        }
    }
    fn px_dist(&self, a: (f64, f64), b: (f64, f64)) -> f64 {
        (((a.0 - b.0) * self.sx).powi(2) + ((a.1 - b.1) * self.sy).powi(2)).sqrt()
    }
    /// The path a -> m -> b turns by more than MAX_TURN while spanning more than a pixel: catches
    /// tight loops and cusps whose midpoint happens to sit near the chord.
    fn turns(&self, a: (f64, f64), m: (f64, f64), b: (f64, f64)) -> bool {
        let (ux, uy) = ((m.0 - a.0) * self.sx, (m.1 - a.1) * self.sy);
        let (vx, vy) = ((b.0 - m.0) * self.sx, (b.1 - m.1) * self.sy);
        let (lu, lv) = ((ux * ux + uy * uy).sqrt(), (vx * vx + vy * vy).sqrt());
        lu.max(lv) > 1.0 && ux * vx + uy * vy < MAX_TURN_COS * lu * lv
    }
    fn link(&mut self, pa: (f64, f64), pb: (f64, f64), jump: bool) {
        if !fin(pb) {
            self.end_piece();
        } else if !fin(pa) || jump {
            self.end_piece();
            self.cur.push(pb);
        } else {
            self.cur.push(pb);
        }
    }
    fn refine(&mut self, ta: f64, pa: (f64, f64), tb: f64, pb: (f64, f64), d: u32) {
        if self.truncated || self.count >= self.budget {
            if self.count >= self.budget {
                self.truncated = true;
            }
            self.link(pa, pb, false);
            return;
        }
        let tm = 0.5 * (ta + tb);
        let pm = self.eval(tm);
        let (fa, fb, fm) = (fin(pa), fin(pb), fin(pm));
        let mut off = false;
        let mut turns = false;
        if fa && fb && fm {
            let mid = (0.5 * (pa.0 + pb.0), 0.5 * (pa.1 + pb.1));
            off = self.px_dist(pm, mid) > TOL_PX || self.px_dist(pa, pb) > 48.0;
            turns = self.turns(pa, pm, pb);
        }
        let edge = fa != fb || (fa && fb && !fm) || (!fa && !fb && fm);
        if d < self.maxd && (off || turns || edge) {
            self.refine(ta, pa, tm, pm, d + 1);
            self.refine(tm, pm, tb, pb, d + 1);
            return;
        }
        let mut jump = fa && fb && !fm;
        if fa && fb && fm && off {
            let d1 = self.px_dist(pa, pm);
            let d2 = self.px_dist(pm, pb);
            let big = d1.max(d2);
            jump = self.px_dist(pa, pb) > self.span_px || (big > 2.0 && d1.min(d2) < 0.05 * big);
        }
        self.link(pa, pb, jump);
    }
}

/// Sample a parametric curve over t in [a, b].
#[allow(clippy::too_many_arguments)]
pub fn parametric(
    f: &dyn Fn(f64) -> (f64, f64),
    a: f64,
    b: f64,
    sx: f64,
    sy: f64,
    span_px: f64,
    budget: usize,
    deadline: &Deadline,
) -> Sampled {
    let mut s = S2 {
        f,
        sx,
        sy,
        span_px,
        maxd: 10,
        count: 0,
        budget,
        deadline,
        truncated: false,
        pieces: Vec::new(),
        cur: Vec::new(),
    };
    if b <= a || !a.is_finite() || !b.is_finite() {
        return Sampled { pieces: Vec::new(), truncated: false };
    }
    let n0 = 200usize.min(budget.max(2) / 2);
    let mut ta = a;
    let mut pa = s.eval(a);
    if fin(pa) {
        s.cur.push(pa);
    }
    for i in 1..=n0 {
        let tb = if i == n0 { b } else { a + (b - a) * (i as f64) / (n0 as f64) };
        let pb = s.eval(tb);
        s.refine(ta, pa, tb, pb, 0);
        ta = tb;
        pa = pb;
    }
    s.end_piece();
    Sampled { pieces: s.pieces, truncated: s.truncated }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(f: &dyn Fn(f64) -> f64, a: f64, b: f64) -> Sampled {
        // 800x500 px over [-10, 10] x [-6.25, 6.25]
        explicit(f, a, b, 40.0, 40.0, 2000, &Deadline::never())
    }

    #[test]
    fn smooth_curve_is_one_piece_within_budget() {
        let s = run(&|x: f64| x.sin(), -10.0, 10.0);
        assert_eq!(s.pieces.len(), 1);
        assert!(!s.truncated);
        let n = s.pieces[0].len();
        assert!(n > 50 && n <= 2000, "{n}");
        assert_eq!(s.pieces[0][0].0, -10.0);
        assert_eq!(s.pieces[0][n - 1].0, 10.0);
    }

    #[test]
    fn tan_breaks_at_every_asymptote() {
        let s = run(&|x: f64| x.tan(), -10.0, 10.0);
        // asymptotes at odd multiples of pi/2 in [-10, 10]: 6 of them -> 7 branches
        assert_eq!(s.pieces.len(), 7, "{}", s.pieces.len());
        for p in &s.pieces {
            for w in p.windows(2) {
                // no segment jumps from far above to far below
                assert!(!(w[0].1 > 50.0 && w[1].1 < -50.0) && !(w[0].1 < -50.0 && w[1].1 > 50.0));
            }
        }
    }

    #[test]
    fn reciprocal_breaks_at_zero_and_reaches_far() {
        let s = run(&|x: f64| 1.0 / x, -10.0, 10.0);
        assert_eq!(s.pieces.len(), 2);
        let left_max = s.pieces[0].iter().map(|p| p.1.abs()).fold(0.0, f64::max);
        assert!(left_max > 100.0, "{left_max}");
    }

    #[test]
    fn floor_breaks_at_jumps_and_domain_edges_are_found() {
        let s = run(&|x: f64| x.floor(), -3.0, 3.0);
        assert_eq!(s.pieces.len(), 6);
        let s = run(&|x: f64| x.sqrt(), -1.0, 1.0);
        assert_eq!(s.pieces.len(), 1);
        assert!(s.pieces[0][0].0 < 1e-3, "{}", s.pieces[0][0].0);
    }

    #[test]
    fn budget_caps_samples() {
        let s = explicit(&|x: f64| (50.0 * x).sin(), -10.0, 10.0, 40.0, 40.0, 300, &Deadline::never());
        assert!(s.truncated);
        assert!(s.pieces.iter().map(Vec::len).sum::<usize>() <= 301);
    }

    /// Max distance (px) of the true curve from the sampled polyline, checked at 64 points per segment.
    fn max_dev_px(f: &dyn Fn(f64) -> (f64, f64), a: f64, b: f64, pts: &[(f64, f64)], k: f64) -> f64 {
        let n = 20_000;
        let mut worst = 0.0f64;
        for i in 0..=n {
            let p = f(a + (b - a) * f64::from(i) / f64::from(n));
            let d = pts
                .windows(2)
                .map(|w| {
                    let (ax, ay, bx, by, px, py) = (w[0].0 * k, w[0].1 * k, w[1].0 * k, w[1].1 * k, p.0 * k, p.1 * k);
                    let (dx, dy) = (bx - ax, by - ay);
                    let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy).max(1e-300)).clamp(0.0, 1.0);
                    ((ax + t * dx - px).powi(2) + (ay + t * dy - py).powi(2)).sqrt()
                })
                .fold(f64::INFINITY, f64::min);
            worst = worst.max(d);
        }
        worst
    }

    #[test]
    fn smooth_parametric_and_polar_arcs_stay_within_a_pixel() {
        // projectile arc (seed graph) at 30 px/unit and at thumbnail scale 6.7 px/unit
        let (v, g, a) = (20.0f64, 9.8f64, 50f64.to_radians());
        let f = move |t: f64| (v * a.cos() * t, v * a.sin() * t - g * t * t / 2.0);
        let t1 = 2.0 * v * a.sin() / g;
        for (k, budget) in [(30.0, 2000), (320.0 / 48.0, 400)] {
            let s = parametric(&f, 0.0, t1, k, k, 1440.0, budget, &Deadline::never());
            assert_eq!(s.pieces.len(), 1);
            assert!(max_dev_px(&f, 0.0, t1, &s.pieces[0], k) <= 1.0);
        }
        // a small tight polar loop (radius ~12 px) and a 5-petal rose
        let rose = |th: f64| {
            let r = 4.0 * (5.0 * th).sin();
            (r * th.cos(), r * th.sin())
        };
        let small = |th: f64| (0.3 * th.cos(), 0.3 * th.sin());
        for (f, k) in [(&rose as &dyn Fn(f64) -> (f64, f64), 80.0), (&small, 40.0)] {
            let s = parametric(f, 0.0, std::f64::consts::TAU, k, k, 800.0, 2000, &Deadline::never());
            assert!(!s.truncated);
            let pts: Vec<(f64, f64)> = s.pieces.concat();
            assert!(max_dev_px(f, 0.0, std::f64::consts::TAU, &pts, k) <= 1.0);
            assert!(pts.len() <= 2001);
        }
    }

    #[test]
    fn parametric_circle_closes() {
        let f = |t: f64| (t.cos(), t.sin());
        let s = parametric(&f, 0.0, std::f64::consts::TAU, 40.0, 40.0, 800.0, 2000, &Deadline::never());
        assert_eq!(s.pieces.len(), 1);
        let p = &s.pieces[0];
        let (a, b) = (p[0], p[p.len() - 1]);
        assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    }
}
