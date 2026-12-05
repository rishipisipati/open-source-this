//! End-to-end engine tests (pure: Deadline::never()).

use super::*;
use crate::domain::profile::FeatureGate;
use crate::domain::examples::{examples, seed_graphs};
use crate::domain::state::{GraphState, Viewport};

fn e(id: &str, text: &str) -> Expression {
    Expression { id: id.into(), text: text.into(), color: None, hidden: None, line_style: None, slider: None, table: None }
}

fn run(exprs: &[Expression], vp: Viewport) -> EvalOutput {
    evaluate(&EvalInput { expressions: exprs, viewport: vp, width_px: 800, height_px: 500, degrees: false, gate: FeatureGate::OPEN }, Limits::EVALUATE, &Deadline::never())
}

fn run_state(s: &GraphState) -> EvalOutput {
    evaluate(
        &EvalInput { expressions: &s.expressions, viewport: s.viewport, width_px: 800, height_px: 500, degrees: s.settings.degrees, gate: FeatureGate::OPEN },
        Limits::EVALUATE,
        &Deadline::never(),
    )
}

fn assert_finite(o: &EvalOutput) {
    let json = serde_json::to_string(o).unwrap();
    assert!(!json.contains("NaN") && !json.contains("inf"), "{json}");
    for r in &o.results {
        for l in r.polylines.iter().chain(&r.fills) {
            assert!(l.len() % 2 == 0 && l.iter().all(|v| v.is_finite()));
        }
    }
}

#[test]
fn every_example_and_seed_graph_evaluates_without_errors() {
    let mut states: Vec<(String, GraphState)> = examples().into_iter().map(|x| (x.key.to_string(), x.state)).collect();
    for g in seed_graphs() {
        states.push((g.title.to_string(), g.state));
        for (k, v) in g.versions.into_iter().enumerate() {
            states.push((format!("{} v{k}", g.title), v.state));
        }
    }
    for (name, s) in &states {
        let mut problems = Vec::new();
        state::validate_state(s, "state", &mut problems);
        assert!(problems.is_empty(), "{name}: {problems:?}");
        let o = run_state(s);
        for r in &o.results {
            assert!(r.error.is_none(), "{name}: row {} error {:?}", r.id, r.error);
            assert_ne!(r.kind, "error", "{name}");
            let visible = s.expressions.iter().find(|x| x.id == r.id).is_some_and(|x| !x.is_hidden());
            let drawable = !matches!(r.kind, "variable" | "value" | "empty" | "regression" | "table");
            if visible && drawable {
                assert!(!r.polylines.is_empty() || !r.points.is_empty(), "{name}: row {} draws nothing", r.id);
            }
        }
        let tr: Vec<&str> = o.results.iter().filter(|r| r.truncated).map(|r| r.id.as_str()).collect();
        assert!(!o.truncated, "{name} truncated {tr:?}");
        assert_finite(&o);
    }
}

#[test]
fn classification_and_contract_example() {
    let mut a = e("e1", "a = 2");
    a.slider = Some(state::SliderBounds { min: -5.0, max: 5.0, step: 0.1 });
    let exprs = vec![a, e("e2", "y = x^2 - a"), e("e3", "y = sin(x")];
    let o = run(&exprs, Viewport { xmin: -3.0, xmax: 3.0, ymin: -3.0, ymax: 7.0 });
    assert_eq!(o.results[0].kind, "variable");
    assert_eq!(o.results[0].latex, "a=2");
    assert_eq!(o.results[0].value, Some(2.0));
    assert_eq!(o.results[0].slider.as_ref().unwrap().min, -5.0);
    assert_eq!(o.results[1].kind, "explicit");
    assert_eq!(o.results[1].latex, "y=x^{2}-a");
    let roots: Vec<f64> = o.results[1].pois.iter().filter(|p| p.kind == poi::PoiKind::Root).map(|p| p.x).collect();
    assert_eq!(roots.len(), 2);
    assert!((roots[1] - 2f64.sqrt()).abs() < 1e-9);
    let err = o.results[2].error.as_ref().unwrap();
    assert_eq!((o.results[2].kind, err.start, err.end), ("error", 7, 8));
    assert_eq!(err.fix.as_ref().unwrap().replacement, ")");
    assert!(o.description.starts_with("Slider a = 2. Parabola y = x^2 - 2 opening up; vertex (0, -2); roots at x ≈ -1.41 and 1.41"), "{}", o.description);
    assert!(o.description.ends_with("Row 3 has an error."), "{}", o.description);
    // determinism
    let o2 = run(&exprs, Viewport { xmin: -3.0, xmax: 3.0, ymin: -3.0, ymax: 7.0 });
    assert_eq!(serde_json::to_string(&o).unwrap(), serde_json::to_string(&o2).unwrap());
}

#[test]
fn kinds_for_every_form() {
    let exprs = vec![
        e("a", "f(x) = x^2 - 3"),
        e("b", "y = f(x - 1)"),
        e("c", "(cos t, 2 sin t)"),
        e("d", "r = 1 + cos(θ)"),
        e("f", "x^2 + y^2 = 9"),
        e("g", "(1, 2)"),
        e("h", "y < sin x"),
        e("i", "y = x^2 {0 < x < 2}"),
        e("j", "2 + 3"),
        e("k", "x = y^2"),
        e("l", ""),
        e("m", "x^2 + y^2 > 4"),
    ];
    let o = run(&exprs, Viewport::DEFAULT);
    let kinds: Vec<&str> = o.results.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        vec!["function", "explicit", "parametric", "polar", "implicit", "point", "inequality", "explicit", "value", "explicit", "empty", "inequality"]
    );
    assert_eq!(o.results[5].points, vec![1.0, 2.0]);
    assert_eq!(o.results[6].strict, Some(true));
    assert!(!o.results[6].fills.is_empty());
    assert!(!o.results[11].fills.is_empty());
    assert_eq!(o.results[8].value, Some(5.0));
    // restriction: x within [0, 2]
    let xs: Vec<f64> = o.results[7].polylines.iter().flat_map(|l| l.iter().step_by(2).copied()).collect();
    assert!(xs.iter().all(|x| (0.0..=2.0).contains(x)) && xs.contains(&0.0) && xs.contains(&2.0), "{xs:?}");
    assert_finite(&o);
}

#[test]
fn resolution_errors() {
    let exprs = vec![e("a", "a = b + 1"), e("b", "b = a"), e("c", "y = k x"), e("d", "c = 1"), e("e", "c = 2"), e("f", "y = g(x)")];
    let o = run(&exprs, Viewport::DEFAULT);
    let codes: Vec<Option<ErrCode>> = o.results.iter().map(|r| r.error.as_ref().map(|e| e.code)).collect();
    assert_eq!(
        codes,
        vec![
            Some(ErrCode::Cycle),
            Some(ErrCode::Cycle),
            Some(ErrCode::UndefinedVariable),
            Some(ErrCode::Redefinition),
            Some(ErrCode::Redefinition),
            Some(ErrCode::UndefinedFunction)
        ]
    );
    let k = o.results[2].error.as_ref().unwrap();
    assert_eq!(k.variable.as_deref(), Some("k"));
    assert!(k.hint.as_ref().unwrap().contains("slider"));
}

#[test]
fn regression_on_tea_sample() {
    let ex = examples::example("cooling-tea").unwrap();
    let o = run_state(&ex.state);
    let r = o.results[1].regression.as_ref().unwrap();
    assert!(r.converged, "{r:?}");
    let a = r.params.0[0].1;
    let k = r.params.0[1].1;
    assert_eq!(r.params.0[0].0, "a");
    assert!((a - 69.0).abs() < 1.5 && (k - 0.07).abs() < 0.005, "{a} {k}");
    assert!(r.r2.unwrap() > 0.99);
    assert_eq!(r.residuals.len(), 16);
    assert_eq!(r.source_table_id, "t1");
    assert!(!o.results[1].polylines.is_empty());
    assert_eq!(o.results[0].points.len(), 32);
}

#[test]
fn degrees_mode_and_tan_breaks() {
    let o = evaluate(
        &EvalInput { expressions: &[e("a", "y = sin(x)")], viewport: Viewport { xmin: 0.0, xmax: 360.0, ymin: -2.0, ymax: 2.0 }, width_px: 720, height_px: 400, degrees: true, gate: FeatureGate::OPEN },
        Limits::EVALUATE,
        &Deadline::never(),
    );
    let max = o.results[0].pois.iter().find(|p| p.kind == poi::PoiKind::ExtremumMax).unwrap();
    assert!((max.x - 90.0).abs() < 1e-4 && (max.y - 1.0).abs() < 1e-9);
    let o = run(&[e("t", "y = tan x")], Viewport::DEFAULT);
    assert_eq!(o.results[0].polylines.len(), 7);
    // no POI root at an asymptote
    assert!(o.results[0].pois.iter().filter(|p| p.kind == poi::PoiKind::Root).all(|p| (p.x / std::f64::consts::PI - (p.x / std::f64::consts::PI).round()).abs() < 1e-9));
}

#[test]
fn intersections_are_reported_with_ids() {
    let o = run(&[e("p", "y = x^2"), e("q", "y = x + 2")], Viewport::DEFAULT);
    let ix: Vec<&poi::Poi> = o.results[0].pois.iter().filter(|p| p.kind == poi::PoiKind::Intersection).collect();
    assert_eq!(ix.len(), 2);
    assert!(ix.iter().all(|p| p.with_id.as_deref() == Some("q")));
}

#[test]
fn typical_graph_is_fast() {
    // Not a benchmark: guards against accidental quadratic behaviour (debug build, generous bound).
    let g = seed_graphs();
    let start = std::time::Instant::now();
    for s in &g {
        let _ = run_state(&s.state);
    }
    assert!(start.elapsed().as_secs_f64() < 20.0);
}

#[test]
fn thumbnail_svg_is_themeable() {
    let (s, complete) = svg::render(&examples::example("sine-waves").unwrap().state, &Deadline::never());
    assert!(complete);
    assert!(s.starts_with("<svg") && s.ends_with("</svg>") && s.contains("class=\"c1\""));
    let dark = svg::with_theme(&s, true);
    assert!(dark.contains("<style>") && dark.contains("#0b0c10"));
}

#[test]
fn exponential_function_chains_are_rejected() {
    let mut exprs = vec![e("f0", "f(x) = x")];
    // g(x) = f(x) + f(x), h(x) = g(x) + g(x), ... doubles the work per level
    let names = ["g", "h", "k", "m", "n", "p", "q", "s", "u", "v", "w", "z"];
    let mut prev = "f";
    for (i, n) in names.iter().enumerate() {
        exprs.push(e(&format!("r{i}"), &format!("{n}(x) = {prev}(x) + {prev}(x)")));
        prev = n;
    }
    exprs.push(e("plot", &format!("y = {prev}(x)")));
    let o = run(&exprs, Viewport::DEFAULT);
    let last = o.results.last().unwrap();
    assert_eq!(last.kind, "error");
    assert!(o.results.iter().any(|r| r.error.as_ref().is_some_and(|e| e.code == ErrCode::TooComplex)));
}

#[test]
fn hostile_inputs_never_panic_or_emit_non_finite_numbers() {
    let deep_parens = format!("y = {}x{}", "(".repeat(240), ")".repeat(240));
    let deep_unary = format!("y = {}x", "-".repeat(480));
    let deep_pow = format!("y = {}", vec!["x"; 240].join("^"));
    let deep_calls = format!("y = {}x{}", "sin(".repeat(100), ")".repeat(100));
    let texts = [
        deep_parens.as_str(),
        deep_unary.as_str(),
        deep_pow.as_str(),
        deep_calls.as_str(),
        "y = 1/0",
        "y = 1/x^2",
        "y = 0^0",
        "y = 10^10^10^10",
        "y = 1e308*1e308",
        "y = x^1e308",
        "y = ln(0) + ln(-1)",
        "y = sqrt(-x)^(1/3)",
        "y = tan(x)/0",
        "x^2 + y^2 = 1e300",
        "1/x = 1/y",
        "y = 99999999999999999999999999999999999999999999999999",
        "y = 1e999",
        "x = 1/0",
        "y = floor(x)/floor(x)",
        "f(x) = f(x) + 1",
        "a = b",
        "b = a",
    ];
    let exprs: Vec<Expression> = texts.iter().enumerate().map(|(i, t)| e(&format!("r{i}"), t)).collect();
    for vp in [Viewport::DEFAULT, Viewport { xmin: -1e12, xmax: 1e12, ymin: -1e12, ymax: 1e12 }, Viewport { xmin: 0.0, xmax: 1e-9, ymin: 0.0, ymax: 1e-9 }] {
        let o = run(&exprs, vp);
        assert_eq!(o.results.len(), exprs.len());
        assert_finite(&o);
    }
}

fn run_gated(s: &GraphState, gate: FeatureGate) -> EvalOutput {
    evaluate(
        &EvalInput { expressions: &s.expressions, viewport: s.viewport, width_px: 800, height_px: 500, degrees: false, gate },
        Limits::EVALUATE,
        &Deadline::never(),
    )
}

#[test]
fn feature_gate_enforces_disabled_features() {
    let tea = examples::example("cooling-tea").unwrap().state;
    let no_reg = run_gated(&tea, FeatureGate { regressions: true, ..FeatureGate::OPEN });
    let reg = &no_reg.results[1];
    let err = reg.error.as_ref().unwrap();
    assert_eq!((reg.kind, reg.latex.as_str(), err.code), ("error", "", ErrCode::DisabledFeature));
    assert_eq!((err.start, err.end), (0, lexer::utf16_len(&tea.expressions[1].text)));
    assert_eq!(err.message, "Regressions are turned off for this link.");
    assert!(reg.polylines.is_empty() && reg.regression.is_none());
    assert!(no_reg.results[0].error.is_none() && !no_reg.results[0].points.is_empty(), "table still drawn");
    let no_tables = run_gated(&tea, FeatureGate { tables: true, ..FeatureGate::OPEN });
    assert!(no_tables.results[..2].iter().all(|r| r.error.as_ref().map(|e| e.code) == Some(ErrCode::DisabledFeature)));

    let circles = seed_graphs().into_iter().find(|g| g.title == "Circles and ellipses").unwrap().state;
    let o = run_gated(&circles, FeatureGate { inequalities: true, ..FeatureGate::OPEN });
    assert!(o.results[3].error.is_some() && o.results[3].fills.is_empty() && o.results[0].error.is_none());
    let o = run_gated(&circles, FeatureGate { implicit: true, ..FeatureGate::OPEN });
    assert_eq!(o.results.iter().filter(|r| r.error.is_some()).count(), 3, "circle, ellipse, disc");
}

#[test]
fn feature_gate_strips_pois_and_their_description() {
    let g = seed_graphs().into_iter().find(|g| g.title == "Find the intersections").unwrap();
    let open = run_gated(&g.state, FeatureGate::OPEN);
    assert!(open.results.iter().any(|r| !r.pois.is_empty()));
    assert!(open.description.contains("vertex") && open.description.contains("meets"));
    let gate = g.share.unwrap().gate();
    assert!(gate.pois && gate.regressions);
    let o = run_gated(&g.state, gate);
    assert!(o.results.iter().all(|r| r.pois.is_empty() && r.error.is_none()));
    assert!(o.results.iter().all(|r| !r.polylines.is_empty()));
    for word in ["vertex", "root", "meets", "intercept", "between"] {
        assert!(!o.description.contains(word), "{word}: {}", o.description);
    }
    assert!(o.description.contains("Parabola y = x^2 - 2x - 2 opening up"), "{}", o.description);
}

#[test]
fn projectile_arc_is_smooth_on_screen_and_in_thumbnails() {
    let g = seed_graphs().into_iter().find(|g| g.title == "Projectile motion").unwrap().state;
    let (v, gr, a) = (20.0f64, 9.8f64, 50f64.to_radians());
    let t1 = 2.0 * v * a.sin() / gr;
    let curve = |t: f64| (v * a.cos() * t, v * a.sin() * t - gr * t * t / 2.0);
    for (w, h, limits) in [(1440u32, 900u32, Limits::EVALUATE), (320, 200, Limits::THUMBNAIL)] {
        let inp = EvalInput { expressions: &g.expressions, viewport: g.viewport, width_px: w, height_px: h, degrees: false, gate: FeatureGate::OPEN };
        let o = evaluate(&inp, limits, &Deadline::never());
        let line = &o.results[3].polylines;
        assert_eq!(line.len(), 1);
        let (kx, ky) = (f64::from(w) / g.viewport.width(), f64::from(h) / g.viewport.height());
        let px: Vec<(f64, f64)> = line[0].chunks(2).map(|c| (c[0] * kx, c[1] * ky)).collect();
        let mut worst = 0.0f64;
        for i in 0..=4000 {
            let (x, y) = curve(t1 * f64::from(i) / 4000.0);
            let (x, y) = (x * kx, y * ky);
            let d = px
                .windows(2)
                .map(|s| {
                    let (dx, dy) = (s[1].0 - s[0].0, s[1].1 - s[0].1);
                    let t = (((x - s[0].0) * dx + (y - s[0].1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    ((s[0].0 + t * dx - x).powi(2) + (s[0].1 + t * dy - y).powi(2)).sqrt()
                })
                .fold(f64::INFINITY, f64::min);
            worst = worst.max(d);
        }
        assert!(worst <= 1.0, "{w}x{h}: {worst} px off with {} vertices", px.len());
    }
}
