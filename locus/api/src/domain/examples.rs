//! Built-in example states (`GET /api/examples`) and the demo seed graphs (`seed_demo`).
//! Pure data; tests evaluate every state and require zero errors.

use super::profile::{AssessmentProfile, Feature, ShareMode};
use super::state::{Expression, GraphState, LineStyle, Settings, SliderBounds, Table, TableColumn, Viewport};

fn ex(id: &str, text: &str, color: i64) -> Expression {
    Expression { id: id.into(), text: text.into(), color: Some(color), hidden: None, line_style: None, slider: None, table: None }
}

fn slider(id: &str, text: &str, min: f64, max: f64, step: f64) -> Expression {
    Expression { slider: Some(SliderBounds { min, max, step }), color: None, ..ex(id, text, 1) }
}

fn hidden(mut e: Expression) -> Expression {
    e.hidden = Some(true);
    e
}

fn styled(mut e: Expression, s: LineStyle) -> Expression {
    e.line_style = Some(s);
    e
}

fn table(id: &str, cols: &[(&str, &[f64])]) -> Expression {
    Expression {
        table: Some(Table {
            columns: cols.iter().map(|(n, v)| TableColumn { name: (*n).into(), values: v.iter().map(|x| Some(*x)).collect() }).collect(),
        }),
        color: Some(2),
        ..ex(id, "", 2)
    }
}

fn state(vp: (f64, f64, f64, f64), expressions: Vec<Expression>) -> GraphState {
    GraphState {
        schema_version: 1,
        expressions,
        viewport: Viewport { xmin: vp.0, xmax: vp.1, ymin: vp.2, ymax: vp.3 },
        settings: Settings { grid: true, axis_labels: true, degrees: false },
    }
}

pub struct Example {
    pub key: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub sample: bool,
    pub state: GraphState,
}

const TEA_MIN: [f64; 16] = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 30.0];
/// Made-up readings (21 + 69 e^(-0.07 t) plus small fixed noise). Sample data, not a measurement.
const TEA_TEMP: [f64; 16] = [90.4, 80.7, 73.3, 65.8, 60.5, 55.6, 50.6, 47.3, 43.4, 40.3, 38.2, 35.9, 33.5, 32.5, 30.5, 29.5];

fn tea() -> GraphState {
    state(
        (-2.0, 34.0, 0.0, 100.0),
        vec![
            table("t1", &[("x1", &TEA_MIN), ("y1", &TEA_TEMP)]),
            ex("t2", "y1 ~ a e^(-k x1) + 21", 1),
            styled(ex("t3", "y = 21", 7), LineStyle::Dashed),
        ],
    )
}

fn sine() -> GraphState {
    state(
        (-10.0, 10.0, -6.25, 6.25),
        vec![
            slider("s1", "a = 2", -5.0, 5.0, 0.1),
            slider("s2", "b = 1", 0.0, 4.0, 0.1),
            slider("s3", "c = 0", -5.0, 5.0, 0.1),
            slider("s4", "d = 0", -4.0, 4.0, 0.1),
            ex("s5", "y = a sin(b(x - c)) + d", 1),
            styled(ex("s6", "y = sin x", 7), LineStyle::Dotted),
        ],
    )
}

fn rose() -> GraphState {
    state((-1.6, 1.6, -1.0, 1.0), vec![slider("p1", "k = 4", 1.0, 9.0, 1.0), ex("p2", "r = cos(k θ)", 4)])
}

fn heart() -> GraphState {
    state((-2.0, 2.0, -1.4, 1.6), vec![ex("h1", "(x^2 + y^2 - 1)^3 = x^2 y^3", 8)])
}

fn lissajous() -> GraphState {
    state(
        (-1.8, 1.8, -1.125, 1.125),
        vec![
            slider("l1", "a = 3", 1.0, 8.0, 1.0),
            slider("l2", "b = 2", 1.0, 8.0, 1.0),
            slider("l3", "d = 1.57", 0.0, 3.2, 0.01),
            ex("l4", "(sin(a t + d), sin(b t))", 5),
        ],
    )
}

pub fn examples() -> Vec<Example> {
    vec![
        Example {
            key: "sine-waves",
            title: "Sine transformations",
            description: "Stretch, shift and scale y = a sin(b(x - c)) + d with four sliders.",
            sample: false,
            state: sine(),
        },
        Example {
            key: "polar-rose",
            title: "Polar roses",
            description: "r = cos(kθ): odd k gives k petals, even k gives 2k.",
            sample: false,
            state: rose(),
        },
        Example {
            key: "implicit-heart",
            title: "Implicit heart",
            description: "A heart traced by marching squares from (x² + y² − 1)³ = x²y³.",
            sample: false,
            state: heart(),
        },
        Example {
            key: "lissajous",
            title: "Lissajous figures",
            description: "Parametric curves (sin(at + d), sin(bt)) for whole-number ratios a : b.",
            sample: false,
            state: lissajous(),
        },
        Example {
            key: "cooling-tea",
            title: "Cooling cup of tea (sample readings)",
            description: "Exponential decay fit to a clearly labelled sample dataset.",
            sample: true,
            state: tea(),
        },
    ]
}

pub fn example(key: &str) -> Option<Example> {
    examples().into_iter().find(|e| e.key == key)
}

pub struct SeedVersion {
    pub kind: &'static str,
    pub label: Option<&'static str>,
    pub minutes_ago: i64,
    pub state: GraphState,
}

pub struct SeedGraph {
    pub title: &'static str,
    pub sample: bool,
    /// Shared publicly with this assessment profile (None = private).
    pub share: Option<AssessmentProfile>,
    pub minutes_ago: i64,
    pub state: GraphState,
    pub versions: Vec<SeedVersion>,
}

fn with(mut s: GraphState, f: impl FnOnce(&mut Vec<Expression>)) -> GraphState {
    f(&mut s.expressions);
    s
}

fn v(kind: &'static str, label: Option<&'static str>, minutes_ago: i64, state: GraphState) -> SeedVersion {
    SeedVersion { kind, label, minutes_ago, state }
}

pub fn seed_graphs() -> Vec<SeedGraph> {
    let projectile = state(
        (-2.0, 46.0, -3.0, 27.0),
        vec![
            slider("q1", "v = 20", 5.0, 30.0, 0.5),
            slider("q2", "A = 50", 5.0, 85.0, 1.0),
            slider("q3", "g = 9.8", 1.0, 25.0, 0.1),
            ex("q4", "(v cos(A π/180) t, v sin(A π/180) t - g t^2/2) {0 <= t <= 2 v sin(A π/180)/g}", 1),
            ex("q5", "(v^2 sin(2A π/180)/g, 0)", 2),
            styled(ex("q6", "y = 0", 7), LineStyle::Dashed),
        ],
    );
    let intersections = state(
        (-5.0, 6.0, -4.0, 6.0),
        vec![ex("i1", "y = x^2 - 2x - 2", 1), ex("i2", "y = 0.5x + 1", 2), ex("i3", "y = 2 sin(x)", 3)],
    );
    let taylor = state(
        (-8.0, 8.0, -3.0, 3.0),
        vec![
            ex("y1", "y = sin(x)", 7),
            slider("y2", "n = 5", 1.0, 11.0, 2.0),
            hidden(ex("y3", "s(k) = min(1, max(0, n - k + 1))", 2)),
            ex("y4", "y = x - s(3) x^3/6 + s(5) x^5/120 - s(7) x^7/5040 + s(9) x^9/362880 - s(11) x^11/39916800", 1),
        ],
    );
    let sine_v1 = state((-10.0, 10.0, -6.25, 6.25), vec![ex("s5", "y = sin(x)", 1)]);
    let sine_v2 = state(
        (-10.0, 10.0, -6.25, 6.25),
        vec![slider("s1", "a = 2", -5.0, 5.0, 0.1), ex("s5", "y = a sin(x)", 1)],
    );
    let sine_v3 = state(
        (-10.0, 10.0, -6.25, 6.25),
        vec![
            slider("s1", "a = 2", -5.0, 5.0, 0.1),
            slider("s2", "b = 1", 0.0, 4.0, 0.1),
            ex("s5", "y = a sin(b x)", 1),
        ],
    );
    let sine_v4 = with(sine(), |e| {
        e.pop();
    });
    vec![
        SeedGraph {
            title: "Sine transformations",
            sample: false,
            share: Some(AssessmentProfile::default()),
            minutes_ago: 35,
            state: sine(),
            versions: vec![
                v("manual", Some("Plain sine"), 4 * 1440, sine_v1),
                v("auto", None, 3 * 1440, sine_v2),
                v("manual", Some("Added frequency"), 2 * 1440, sine_v3),
                v("auto", None, 1440, sine_v4),
            ],
        },
        SeedGraph {
            title: "Projectile motion",
            sample: false,
            share: None,
            minutes_ago: 90,
            state: projectile.clone(),
            versions: vec![
                v(
                    "manual",
                    Some("Fixed launch angle"),
                    3 * 1440,
                    state(
                        (-2.0, 46.0, -3.0, 27.0),
                        vec![ex("q4", "(20 cos(0.87) t, 20 sin(0.87) t - 4.9 t^2) {0 <= t <= 3.13}", 1)],
                    ),
                ),
                v(
                    "auto",
                    None,
                    2 * 1440,
                    state(
                        (-2.0, 46.0, -3.0, 27.0),
                        vec![
                            slider("q1", "v = 20", 5.0, 30.0, 0.5),
                            slider("q2", "A = 50", 5.0, 85.0, 1.0),
                            ex("q4", "(v cos(A π/180) t, v sin(A π/180) t - 4.9 t^2) {0 <= t <= 4}", 1),
                        ],
                    ),
                ),
                v("manual", Some("Range marker"), 1440, with(projectile, |e| e.truncate(5))),
            ],
        },
        SeedGraph { title: "Polar roses", sample: false, share: Some(AssessmentProfile::default()), minutes_ago: 3 * 60, state: rose(), versions: vec![] },
        SeedGraph { title: "Implicit heart", sample: false, share: None, minutes_ago: 5 * 60, state: heart(), versions: vec![] },
        SeedGraph { title: "Taylor polynomials of sin(x)", sample: false, share: None, minutes_ago: 8 * 60, state: taylor, versions: vec![] },
        SeedGraph { title: "Lissajous figures", sample: false, share: None, minutes_ago: 26 * 60, state: lissajous(), versions: vec![] },
        SeedGraph {
            title: "Feasible region",
            sample: false,
            share: None,
            minutes_ago: 2 * 1440,
            state: state(
                (-1.0, 9.0, -1.0, 7.0),
                vec![
                    ex("r1", "y <= -x + 7", 1),
                    ex("r2", "y >= x/2 - 1", 2),
                    ex("r3", "y >= 0", 3),
                    ex("r4", "x >= 0", 4),
                    styled(ex("r5", "y = 4 - 2x/3", 7), LineStyle::Dashed),
                ],
            ),
            versions: vec![],
        },
        SeedGraph {
            title: "Piecewise function",
            sample: false,
            share: None,
            minutes_ago: 3 * 1440,
            state: state(
                (-4.0, 6.0, -1.5, 5.0),
                vec![
                    ex("w1", "y = x^2 {x < 0}", 1),
                    ex("w2", "y = x {0 <= x <= 2}", 1),
                    ex("w3", "y = 4 - x {x > 2}", 1),
                    ex("w4", "(0, 0)", 2),
                    ex("w5", "(2, 2)", 2),
                ],
            ),
            versions: vec![],
        },
        SeedGraph {
            title: "Cooling cup of tea (sample readings)",
            sample: true,
            share: None,
            minutes_ago: 4 * 1440,
            state: tea(),
            versions: vec![],
        },
        SeedGraph {
            title: "Find the intersections",
            sample: false,
            share: Some(AssessmentProfile {
                mode: ShareMode::Explore,
                disabled: vec![Feature::PointsOfInterest, Feature::Regressions],
            }),
            minutes_ago: 5 * 1440,
            state: intersections.clone(),
            versions: vec![
                v("manual", Some("Parabola only"), 9 * 1440, state((-5.0, 6.0, -4.0, 6.0), vec![ex("i1", "y = x^2 - 2x - 2", 1)])),
                v("auto", None, 8 * 1440, with(intersections.clone(), |e| e.truncate(2))),
                v("manual", Some("Line and parabola"), 7 * 1440, with(intersections.clone(), |e| e.truncate(2))),
                v("auto", None, 6 * 1440, intersections),
            ],
        },
        SeedGraph {
            title: "Circles and ellipses",
            sample: false,
            share: None,
            minutes_ago: 6 * 1440,
            state: state(
                (-6.0, 6.0, -3.75, 3.75),
                vec![
                    ex("c1", "x^2 + y^2 = 9", 1),
                    slider("c2", "h = 1", -4.0, 4.0, 0.1),
                    ex("c3", "(x - h)^2/4 + (y - 1)^2 = 1", 2),
                    ex("c4", "x^2 + y^2 < 1", 3),
                ],
            ),
            versions: vec![],
        },
        SeedGraph {
            title: "Asymptotes and jumps",
            sample: false,
            share: None,
            minutes_ago: 7 * 1440,
            state: state(
                (-7.0, 7.0, -5.0, 5.0),
                vec![ex("a1", "y = tan(x)", 1), ex("a2", "y = 1/(x - 1)", 2), ex("a3", "y = floor(x)", 3)],
            ),
            versions: vec![],
        },
    ]
}
