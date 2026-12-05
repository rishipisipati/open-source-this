//! Viewport frame, clipping, 1/16 px quantisation and polyline simplification.

use super::state::Viewport;

#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub vp: Viewport,
    pub w: f64,
    pub h: f64,
}

impl Frame {
    pub fn new(vp: Viewport, w_px: u32, h_px: u32) -> Self {
        Frame { vp, w: f64::from(w_px.max(1)), h: f64::from(h_px.max(1)) }
    }
    /// Pixels per world unit along x / y.
    pub fn sx(&self) -> f64 {
        self.w / self.vp.width()
    }
    pub fn sy(&self) -> f64 {
        self.h / self.vp.height()
    }
    fn digits(world_per_px: f64) -> i32 {
        // Decimal step at or below 1/16 px.
        let q = world_per_px / 16.0;
        -(q.log10().floor() as i32)
    }
    pub fn qx(&self, v: f64) -> f64 {
        quant(v, Self::digits(1.0 / self.sx()))
    }
    pub fn qy(&self, v: f64) -> f64 {
        quant(v, Self::digits(1.0 / self.sy()))
    }
}

pub fn quant(v: f64, d: i32) -> f64 {
    let d = d.clamp(-300, 300);
    let r = if d >= 0 {
        let m = 10f64.powi(d);
        (v * m).round() / m
    } else {
        let m = 10f64.powi(-d);
        (v / m).round() * m
    };
    if r == 0.0 {
        0.0 // no negative zero in JSON
    } else if r.is_finite() {
        r
    } else {
        v
    }
}

/// Round to `sig` significant digits (POI coordinates, regression output).
pub fn round_sig(v: f64, sig: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return if v.is_finite() { 0.0 } else { v };
    }
    let mag = v.abs().log10().floor() as i32;
    quant(v, sig - 1 - mag)
}

/// Liang-Barsky clip of segment p->q to the box; returns the clipped segment.
fn clip(p: (f64, f64), q: (f64, f64), b: (f64, f64, f64, f64)) -> Option<((f64, f64), (f64, f64))> {
    let (xl, xr, yb, yt) = b;
    let dx = q.0 - p.0;
    let dy = q.1 - p.1;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for (pk, qk) in [(-dx, p.0 - xl), (dx, xr - p.0), (-dy, p.1 - yb), (dy, yt - p.1)] {
        if pk == 0.0 {
            if qk < 0.0 {
                return None;
            }
        } else {
            let r = qk / pk;
            if pk < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    let a = if t0 > 0.0 { (p.0 + t0 * dx, p.1 + t0 * dy) } else { p };
    let c = if t1 < 1.0 { (p.0 + t1 * dx, p.1 + t1 * dy) } else { q };
    Some((a, c))
}

/// Simplification tolerance (px) and the longest run of dropped points between two kept ones.
const SIMPLIFY_PX: f64 = 0.2;
const MAX_RUN: usize = 64;

/// `p` within SIMPLIFY_PX of segment a-b and projecting inside it (all in px).
fn near_chord(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt() <= SIMPLIFY_PX;
    }
    let along = (p.0 - a.0) * dx + (p.1 - a.1) * dy;
    let dist = ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / len2.sqrt();
    dist <= SIMPLIFY_PX && (0.0..=len2).contains(&along)
}

/// Output sink with a shared vertex budget (per response).
pub struct Sink<'a> {
    pub frame: Frame,
    pub budget: &'a mut usize,
    pub truncated: bool,
}

impl Sink<'_> {
    /// Clip a world polyline to the viewport extended by one span on each side, quantise,
    /// simplify (0.2 px) and append the pieces to `out`.
    pub fn polyline(&mut self, pts: &[(f64, f64)], out: &mut Vec<Vec<f64>>) {
        let vp = self.frame.vp;
        let bx = (vp.xmin - vp.width(), vp.xmax + vp.width(), vp.ymin - vp.height(), vp.ymax + vp.height());
        let mut cur: Vec<(f64, f64)> = Vec::new();
        for w in pts.windows(2) {
            match clip(w[0], w[1], bx) {
                Some((a, c)) => {
                    if cur.last() != Some(&a) {
                        self.flush(&mut cur, out);
                        cur.push(a);
                    }
                    cur.push(c);
                    if c != w[1] {
                        self.flush(&mut cur, out);
                    }
                }
                None => self.flush(&mut cur, out),
            }
        }
        self.flush(&mut cur, out);
    }

    fn flush(&mut self, cur: &mut Vec<(f64, f64)>, out: &mut Vec<Vec<f64>>) {
        let pts = std::mem::take(cur);
        let flat = self.encode(&pts, false);
        if flat.len() >= 4 {
            out.push(flat);
        }
    }

    /// A closed ring (fills): quantised and simplified, no clipping (callers keep rings in view).
    pub fn ring(&mut self, pts: &[(f64, f64)], out: &mut Vec<Vec<f64>>) {
        let flat = self.encode(pts, true);
        if flat.len() >= 6 {
            out.push(flat);
        }
    }

    pub fn point(&mut self, x: f64, y: f64, out: &mut Vec<f64>) {
        if !(x.is_finite() && y.is_finite()) {
            return;
        }
        if *self.budget == 0 {
            self.truncated = true;
            return;
        }
        *self.budget -= 1;
        out.push(self.frame.qx(x));
        out.push(self.frame.qy(y));
    }

    fn encode(&mut self, pts: &[(f64, f64)], closed: bool) -> Vec<f64> {
        let f = self.frame;
        let mut q: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
        for &(x, y) in pts {
            if !(x.is_finite() && y.is_finite()) {
                continue;
            }
            let p = (f.qx(x), f.qy(y));
            if q.last() != Some(&p) {
                q.push(p);
            }
        }
        // Greedy simplification in pixel space: a point is dropped only while every point dropped
        // since the last kept one stays within SIMPLIFY_PX of the new chord (so the error does not
        // accumulate along gentle arcs) and lies between its ends (paths that turn back keep their
        // points). Runs are capped, which bounds the work at O(n * MAX_RUN).
        let (sx, sy) = (f.sx(), f.sy());
        let px = |p: (f64, f64)| (p.0 * sx, p.1 * sy);
        let mut kept: Vec<(f64, f64)> = Vec::with_capacity(q.len());
        let mut start = 0usize;
        for i in 0..q.len() {
            if i == 0 || i + 1 == q.len() {
                kept.push(q[i]);
                continue;
            }
            let droppable = i - start < MAX_RUN && (start + 1..=i).all(|j| near_chord(px(q[start]), px(q[i + 1]), px(q[j])));
            if !droppable {
                kept.push(q[i]);
                start = i;
            }
        }
        let min = if closed { 3 } else { 2 };
        if kept.len() < min {
            return Vec::new();
        }
        if kept.len() > *self.budget {
            self.truncated = true;
            return Vec::new();
        }
        *self.budget -= kept.len();
        kept.iter().flat_map(|&(x, y)| [x, y]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantisation_and_rounding() {
        assert_eq!(quant(1.23456, 2), 1.23);
        assert_eq!(quant(1234.0, -2), 1200.0);
        assert_eq!(quant(-0.0001, 2), 0.0);
        assert_eq!(round_sig(1.23456789, 4), 1.235);
        let f = Frame::new(Viewport { xmin: -10.0, xmax: 10.0, ymin: -10.0, ymax: 10.0 }, 200, 200);
        // 0.1 world/px -> 1/16 px = 0.00625 -> 3 decimals
        assert_eq!(f.qx(1.23456), 1.235);
    }

    #[test]
    fn clipping_keeps_far_points_bounded() {
        let vp = Viewport { xmin: 0.0, xmax: 1.0, ymin: 0.0, ymax: 1.0 };
        let mut budget = 1000;
        let mut s = Sink { frame: Frame::new(vp, 100, 100), budget: &mut budget, truncated: false };
        let mut out = Vec::new();
        s.polyline(&[(0.5, 0.5), (0.6, 1e9), (0.7, 0.5)], &mut out);
        assert_eq!(out.len(), 2);
        assert!(out.iter().flatten().all(|v| v.abs() <= 2.0));
    }

    #[test]
    fn simplification_error_does_not_accumulate_on_gentle_arcs() {
        // 1 world unit = 1 px; a radius-400 px arc sampled every ~1 px
        let vp = Viewport { xmin: -500.0, xmax: 500.0, ymin: -500.0, ymax: 500.0 };
        let mut budget = 100_000;
        let mut s = Sink { frame: Frame::new(vp, 1000, 1000), budget: &mut budget, truncated: false };
        let arc: Vec<(f64, f64)> = (0..=600).map(|i| {
            let a = f64::from(i) / 600.0 * 1.5;
            (400.0 * a.cos(), 400.0 * a.sin())
        }).collect();
        let mut out = Vec::new();
        s.polyline(&arc, &mut out);
        assert_eq!(out.len(), 1);
        let v: Vec<(f64, f64)> = out[0].chunks(2).map(|c| (c[0], c[1])).collect();
        assert!(v.len() > 20, "{}", v.len());
        // every input point lies within ~0.3 px (0.2 tolerance + 1/16 px quantisation) of the output
        for p in &arc {
            let d = v.windows(2).map(|w| seg_dist(w[0], w[1], *p)).fold(f64::INFINITY, f64::min);
            assert!(d < 0.3, "{d}");
        }
    }

    fn seg_dist(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        ((a.0 + t * dx - p.0).powi(2) + (a.1 + t * dy - p.1).powi(2)).sqrt()
    }
}
