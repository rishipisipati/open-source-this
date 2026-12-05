//! Marching squares for F(x, y) = 0 (cells ~4 px, <= 256 x 256) with linear interpolation,
//! saddle disambiguation by the cell centre, pole rejection and segment joining into polylines.
//! Also the inside region of F op 0 for implicit inequalities.

use super::ast::RelOp;
use super::geom::Frame;
use super::limits::{Deadline, MAX_IMPLICIT_CELLS};
use super::sample::Piece;

pub struct Grid {
    pub nx: usize,
    pub ny: usize,
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub v: Vec<f64>,
}

impl Grid {
    fn at(&self, i: usize, j: usize) -> f64 {
        self.v[j * (self.nx + 1) + i]
    }
}

/// Evaluate F on the corner grid. Returns None when the deadline fires.
pub fn grid(f: &dyn Fn(f64, f64) -> f64, fr: &Frame, deadline: &Deadline) -> Option<Grid> {
    let nx = ((fr.w / 4.0).ceil() as usize).clamp(8, MAX_IMPLICIT_CELLS);
    let ny = ((fr.h / 4.0).ceil() as usize).clamp(8, MAX_IMPLICIT_CELLS);
    let xs: Vec<f64> = (0..=nx).map(|i| fr.vp.xmin + fr.vp.width() * (i as f64) / (nx as f64)).collect();
    let ys: Vec<f64> = (0..=ny).map(|j| fr.vp.ymin + fr.vp.height() * (j as f64) / (ny as f64)).collect();
    let mut v = Vec::with_capacity((nx + 1) * (ny + 1));
    for &y in &ys {
        if deadline.expired() {
            return None;
        }
        for &x in &xs {
            v.push(f(x, y));
        }
    }
    Some(Grid { nx, ny, xs, ys, v })
}

fn edge_id(nx: usize, i: usize, j: usize, vertical: bool) -> usize {
    2 * (j * (nx + 1) + i) + usize::from(vertical)
}

/// Contour polylines of F = 0.
pub fn contour(f: &dyn Fn(f64, f64) -> f64, g: &Grid) -> Vec<Piece> {
    let nx = g.nx;
    let n_edges = 2 * (nx + 1) * (g.ny + 1);
    let mut pos: Vec<Option<(f64, f64)>> = vec![None; n_edges];
    let mut segs: Vec<(usize, usize)> = Vec::new();
    for j in 0..g.ny {
        for i in 0..nx {
            let c = [g.at(i, j), g.at(i + 1, j), g.at(i + 1, j + 1), g.at(i, j + 1)];
            if c.iter().any(|v| !v.is_finite()) {
                continue;
            }
            let p: [bool; 4] = [c[0] > 0.0, c[1] > 0.0, c[2] > 0.0, c[3] > 0.0];
            // edges: bottom (0-1), right (1-2), top (3-2), left (0-3)
            let edges = [
                (edge_id(nx, i, j, false), 0usize, 1usize, (g.xs[i], g.ys[j]), (g.xs[i + 1], g.ys[j])),
                (edge_id(nx, i + 1, j, true), 1, 2, (g.xs[i + 1], g.ys[j]), (g.xs[i + 1], g.ys[j + 1])),
                (edge_id(nx, i, j + 1, false), 3, 2, (g.xs[i], g.ys[j + 1]), (g.xs[i + 1], g.ys[j + 1])),
                (edge_id(nx, i, j, true), 0, 3, (g.xs[i], g.ys[j]), (g.xs[i], g.ys[j + 1])),
            ];
            let crossing: Vec<usize> = (0..4).filter(|&k| p[edges[k].1] != p[edges[k].2]).collect();
            if crossing.is_empty() {
                continue;
            }
            let cx = 0.5 * (g.xs[i] + g.xs[i + 1]);
            let cy = 0.5 * (g.ys[j] + g.ys[j + 1]);
            let fc = f(cx, cy);
            let maxc = c.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            if !fc.is_finite() || fc.abs() > 2.0 * maxc {
                continue; // a pole, not a zero
            }
            for &k in &crossing {
                let (id, a, b, pa, pb) = edges[k];
                if pos[id].is_none() {
                    let t = c[a] / (c[a] - c[b]);
                    pos[id] = Some((pa.0 + t * (pb.0 - pa.0), pa.1 + t * (pb.1 - pa.1)));
                }
            }
            let e = |k: usize| edges[k].0;
            if crossing.len() == 2 {
                segs.push((e(crossing[0]), e(crossing[1])));
            } else if crossing.len() == 4 {
                if (fc > 0.0) == p[0] {
                    segs.push((e(0), e(1)));
                    segs.push((e(2), e(3)));
                } else {
                    segs.push((e(3), e(0)));
                    segs.push((e(1), e(2)));
                }
            }
        }
    }
    join(&segs, &pos, n_edges)
}

fn join(segs: &[(usize, usize)], pos: &[Option<(f64, f64)>], n_edges: usize) -> Vec<Piece> {
    const NONE: usize = usize::MAX;
    let mut adj = vec![[NONE, NONE]; n_edges];
    for (s, &(a, b)) in segs.iter().enumerate() {
        for e in [a, b] {
            let slot = &mut adj[e];
            if slot[0] == NONE {
                slot[0] = s;
            } else if slot[1] == NONE {
                slot[1] = s;
            }
        }
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    let pt = |e: usize| pos[e];
    for s0 in 0..segs.len() {
        if used[s0] {
            continue;
        }
        used[s0] = true;
        let (a0, b0) = segs[s0];
        // walk forward from b0, then backward from a0
        let mut fwd = vec![a0, b0];
        let mut cur_edge = b0;
        loop {
            let next = adj[cur_edge].iter().copied().find(|&s| s != NONE && !used[s]);
            let Some(s) = next else { break };
            used[s] = true;
            let (a, b) = segs[s];
            cur_edge = if a == cur_edge { b } else { a };
            fwd.push(cur_edge);
        }
        let mut back = Vec::new();
        let mut cur_edge = a0;
        loop {
            let next = adj[cur_edge].iter().copied().find(|&s| s != NONE && !used[s]);
            let Some(s) = next else { break };
            used[s] = true;
            let (a, b) = segs[s];
            cur_edge = if a == cur_edge { b } else { a };
            back.push(cur_edge);
        }
        back.reverse();
        back.extend(fwd);
        let piece: Piece = back.into_iter().filter_map(pt).collect();
        if piece.len() >= 2 {
            out.push(piece);
        }
    }
    out
}

/// Filled region where `F op 0`: runs of fully-inside cells per row as rectangles, plus the
/// clipped inside part of each boundary cell.
pub fn region(g: &Grid, op: RelOp) -> Vec<Piece> {
    let inside = |v: f64| v.is_finite() && op.holds(v, 0.0);
    let mut out = Vec::new();
    for j in 0..g.ny {
        let (y0, y1) = (g.ys[j], g.ys[j + 1]);
        let mut run: Option<usize> = None;
        for i in 0..=g.nx {
            let full = i < g.nx && [g.at(i, j), g.at(i + 1, j), g.at(i + 1, j + 1), g.at(i, j + 1)].iter().all(|&v| inside(v));
            if full {
                run.get_or_insert(i);
                continue;
            }
            if let Some(s) = run.take() {
                out.push(vec![(g.xs[s], y0), (g.xs[i], y0), (g.xs[i], y1), (g.xs[s], y1)]);
            }
            if i == g.nx {
                break;
            }
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let vals: Vec<f64> = corners.iter().map(|&(a, b)| g.at(a, b)).collect();
            if !vals.iter().any(|&v| inside(v)) {
                continue;
            }
            let mut poly = Vec::with_capacity(8);
            for k in 0..4 {
                let (ia, ja) = corners[k];
                let (ib, jb) = corners[(k + 1) % 4];
                let (va, vb) = (vals[k], vals[(k + 1) % 4]);
                let pa = (g.xs[ia], g.ys[ja]);
                let pb = (g.xs[ib], g.ys[jb]);
                if inside(va) {
                    poly.push(pa);
                }
                if va.is_finite() && vb.is_finite() && inside(va) != inside(vb) && va != vb {
                    let t = (va / (va - vb)).clamp(0.0, 1.0);
                    poly.push((pa.0 + t * (pb.0 - pa.0), pa.1 + t * (pb.1 - pa.1)));
                }
            }
            if poly.len() >= 3 {
                out.push(poly);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::Viewport;

    #[test]
    fn marching_squares_circle() {
        let vp = Viewport { xmin: -5.0, xmax: 5.0, ymin: -5.0, ymax: 5.0 };
        let fr = Frame::new(vp, 400, 400);
        let f = |x: f64, y: f64| x * x + y * y - 9.0;
        let g = grid(&f, &fr, &Deadline::never()).unwrap();
        let lines = contour(&f, &g);
        assert_eq!(lines.len(), 1, "one closed loop");
        let l = &lines[0];
        assert!(l.len() > 100);
        assert_eq!(l.first(), l.last(), "closed");
        for &(x, y) in l {
            let r = (x * x + y * y).sqrt();
            assert!((r - 3.0).abs() < 0.01, "{r}");
        }
        let fills = region(&g, RelOp::Lt);
        let area: f64 = fills
            .iter()
            .map(|p| {
                let n = p.len();
                (0..n).map(|k| p[k].0 * p[(k + 1) % n].1 - p[(k + 1) % n].0 * p[k].1).sum::<f64>() / 2.0
            })
            .sum();
        assert!((area.abs() - 9.0 * std::f64::consts::PI).abs() < 0.1, "{area}");
    }

    #[test]
    fn two_branches_of_hyperbola() {
        let vp = Viewport { xmin: -5.0, xmax: 5.0, ymin: -5.0, ymax: 5.0 };
        let fr = Frame::new(vp, 300, 300);
        let f = |x: f64, y: f64| x * y - 1.0;
        let g = grid(&f, &fr, &Deadline::never()).unwrap();
        assert_eq!(contour(&f, &g).len(), 2);
    }
}
