//! 320x200 SVG thumbnails from the evaluate pipeline. The stored SVG uses theme-neutral classes;
//! `with_theme` injects the palette `<style>` per request. No user text is ever embedded.

use std::fmt::Write;

use super::limits::{Deadline, Limits};
use super::state::{GraphState, LineStyle, Viewport};
use super::profile::FeatureGate;
use super::{evaluate, EvalInput};

pub const W: f64 = 320.0;
pub const H: f64 = 200.0;

/// Expand the viewport to the thumbnail aspect (equal unit scale) when it is not far off;
/// very different aspects are stretched instead.
pub fn fit_viewport(vp: Viewport) -> Viewport {
    let target = W / H;
    let r = vp.width() / vp.height();
    if !(r / target > 1.0 / 3.0 && r / target < 3.0) {
        return vp;
    }
    let (cx, cy) = ((vp.xmin + vp.xmax) / 2.0, (vp.ymin + vp.ymax) / 2.0);
    if r < target {
        let w = vp.height() * target;
        Viewport { xmin: cx - w / 2.0, xmax: cx + w / 2.0, ..vp }
    } else {
        let h = vp.width() / target;
        Viewport { ymin: cy - h / 2.0, ymax: cy + h / 2.0, ..vp }
    }
}

fn nice_step(span: f64) -> f64 {
    let raw = span / 8.0;
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    mag * if n < 1.5 {
        1.0
    } else if n < 3.5 {
        2.0
    } else if n < 7.5 {
        5.0
    } else {
        10.0
    }
}

/// Render a thumbnail; the flag is false when the deadline or a cap cut the work short.
pub fn render(state: &GraphState, deadline: &Deadline) -> (String, bool) {
    let vp = fit_viewport(state.viewport);
    let out = evaluate(
        &EvalInput { expressions: &state.expressions, viewport: vp, width_px: W as u32, height_px: H as u32, degrees: state.settings.degrees, gate: FeatureGate::OPEN },
        Limits::THUMBNAIL,
        deadline,
    );
    let px = |x: f64| (x - vp.xmin) * W / vp.width();
    let py = |y: f64| H - (y - vp.ymin) * H / vp.height();
    let mut s = String::with_capacity(16 * 1024);
    s.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 320 200\" width=\"320\" height=\"200\">");
    s.push_str("<rect class=\"bg\" width=\"320\" height=\"200\"/>");
    if state.settings.grid {
        let step = nice_step(vp.width().max(vp.height() * W / H));
        let mut d = String::new();
        let mut x = (vp.xmin / step).ceil() * step;
        let mut n = 0;
        while x <= vp.xmax && n < 100 {
            let _ = write!(d, "M{:.1} 0V200", px(x));
            x += step;
            n += 1;
        }
        let ystep = nice_step(vp.height() * W / H);
        let mut y = (vp.ymin / ystep).ceil() * ystep;
        n = 0;
        while y <= vp.ymax && n < 100 {
            let _ = write!(d, "M0 {:.1}H320", py(y));
            y += ystep;
            n += 1;
        }
        let _ = write!(s, "<path class=\"g\" d=\"{d}\"/>");
    }
    let mut axes = String::new();
    if vp.xmin <= 0.0 && vp.xmax >= 0.0 {
        let _ = write!(axes, "M{:.1} 0V200", px(0.0));
    }
    if vp.ymin <= 0.0 && vp.ymax >= 0.0 {
        let _ = write!(axes, "M0 {:.1}H320", py(0.0));
    }
    if !axes.is_empty() {
        let _ = write!(s, "<path class=\"a\" d=\"{axes}\"/>");
    }
    for (i, (e, r)) in state.expressions.iter().zip(&out.results).enumerate() {
        let color = e.color.unwrap_or((i % 8) as i64 + 1).clamp(1, 8);
        for ring in &r.fills {
            let mut d = String::new();
            for (k, p) in ring.chunks_exact(2).enumerate() {
                let _ = write!(d, "{}{:.1} {:.1}", if k == 0 { "M" } else { "L" }, px(p[0]), py(p[1]));
            }
            let _ = write!(s, "<path class=\"f{color}\" d=\"{d}Z\"/>");
        }
        let dash = match (e.line_style, r.strict) {
            (Some(LineStyle::Dotted), _) => " o",
            (Some(LineStyle::Dashed), _) | (_, Some(true)) => " d",
            _ => "",
        };
        for line in &r.polylines {
            let mut d = String::new();
            for (k, p) in line.chunks_exact(2).enumerate() {
                let _ = write!(d, "{}{:.1} {:.1}", if k == 0 { "M" } else { "L" }, px(p[0]), py(p[1]));
            }
            let _ = write!(s, "<path class=\"c{color}{dash}\" d=\"{d}\"/>");
        }
        for p in r.points.chunks_exact(2) {
            let _ = write!(s, "<circle class=\"p{color}\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"3\"/>", px(p[0]), py(p[1]));
        }
    }
    s.push_str("</svg>");
    (s, !out.truncated)
}

const LIGHT: [&str; 8] = ["#2f5fd0", "#c96300", "#0c8a67", "#b0409a", "#1f87c0", "#8f7400", "#4b5263", "#d03e2a"];
const DARK: [&str; 8] = ["#7ea1ff", "#ffa43a", "#3ed3a2", "#f083d2", "#5cc4f4", "#e6c53b", "#b9c0cf", "#ff7b64"];

/// Insert the theme palette right after the opening `<svg …>` tag.
pub fn with_theme(svg: &str, dark: bool) -> String {
    let (bg, grid, axis, pal) = if dark { ("#0b0c10", "#1e2029", "#9096aa", DARK) } else { ("#fcfcfe", "#e4e7ef", "#5a5f72", LIGHT) };
    let mut css = format!(
        "<style>.bg{{fill:{bg}}}.g{{stroke:{grid};stroke-width:1;fill:none}}.a{{stroke:{axis};stroke-width:1.2;fill:none}}\
         .d{{stroke-dasharray:6 4}}.o{{stroke-dasharray:1.5 4}}"
    );
    for (k, c) in pal.iter().enumerate() {
        let n = k + 1;
        let _ = write!(
            css,
            ".c{n}{{stroke:{c};stroke-width:2;fill:none;stroke-linejoin:round;stroke-linecap:round}}.f{n}{{fill:{c};fill-opacity:.18}}.p{n}{{fill:{c}}}"
        );
    }
    css.push_str("</style>");
    match svg.find('>') {
        Some(i) => format!("{}{css}{}", &svg[..=i], &svg[i + 1..]),
        None => svg.to_string(),
    }
}
