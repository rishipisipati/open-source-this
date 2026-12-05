# Locus: brief

**One line:** Locus is a self-hosted graphing studio. You type math into an expression list and the graph redraws as you type. Sliders animate parameters, and every root, extremum, intersection and regression fit explains how it was found.
It is an open-source alternative inspired by online graphing calculators. It does not copy any company's name, logo, branding, copy or assets.

## The core experience (what people use and pay for in this category)
- An expression list on the left and an infinite pannable/zoomable coordinate plane on the right. The plot updates live while you type.
- A bare definition like `a = 2` becomes a slider (min/max/step, play/pause animation), and every curve that uses `a` moves as it changes.
- Supported forms: explicit (`y = sin(a x)`, `x = y^2`), function definitions (`f(x) = x^2 - 3`, then `y = f(x - 1)`), parametric (`(cos t, 2 sin t)`), polar (`r = 1 + cos(θ)`), implicit relations (`x^2 + y^2 = 9`), points (`(1, 2)`), explicit inequalities (`y < sin x`, shaded), and domain restrictions (`y = x^2 {0 < x < 2}`).
- Tables (columns `x1`, `y1`) with regression `y1 ~ m x1 + b` (any model in the table's columns plus free parameters). Fitted parameters and R² are shown.
- Points of interest: roots, extrema, y-intercepts and intersections appear as grey dots that you click to label. Trace mode follows a curve.
- Saved graphs, a graph library, and share links/embeds. In this category the money comes from licensing the embeddable calculator/engine to publishers and test platforms. The calculator itself is free.

## How Locus is better (commit to these 3)
1. **Explainable math.** Every point of interest, regression and error carries a trace. A root shows its bracket, method (Brent), iterations and residual |f(x)|. An intersection shows the difference function it solved. A regression shows parameters, R², the residuals table and the starting point and iterations of Levenberg–Marquardt. A parse error shows the exact span and a fix hint. The server also writes a plain-language **graph description** for screen readers ("Parabola opening up; vertex (1, -3); roots at x ≈ -0.73 and 2.73").
2. **You own your graphs, and history is first-class.** Graphs are self-hosted in Postgres. Named snapshots (Ctrl+S) and an automatic checkpoint after idle let you see a **version history with an overlay preview** (old curves ghosted under new) and an expression diff, then restore. Read-only share links and an `/embed/:slug` view are free and need no license.
3. **The engine is an open, documented HTTP API.** The UI calls the same `POST /api/evaluate` endpoint that anyone can use. It is described in OpenAPI, deterministic and bounded (time/size caps), so other apps can render or check math server-side.

## Name and voice
Locus ("the set of all points satisfying a condition"). Precise, calm and a little playful. Copy talks about math, not about "AI".

## SCOPE BOX (hard caps)
- **≤ 40 API endpoints.** This is a ceiling, not a target; expect ~16–20. **5 screens + sign-in:**
  1. **Library** `/`: your graphs as cards with engine-rendered SVG thumbnails, search, new, duplicate, delete, and a small "Start from an example" row.
  2. **Workspace** `/g/:id`: **THE signature interaction** (see below).
  3. **History** `/g/:id/history`: version list, overlay preview of the selected version against current, expression diff, restore, rename snapshot.
  4. **Shared view** `/s/:slug`: public, read-only graph. Pan/zoom and slider play work (local state, not saved). "Make a copy" when signed in.
  5. **Embed** `/embed/:slug`: chrome-less variant of the shared view for iframes (same components) with a "Made with Locus" link.
  Sharing settings (toggle public, copy link, copy iframe snippet) are a modal inside the Workspace, not a screen.
- **Signature interaction (Workspace):** type in the expression list and the curves redraw. Drag to pan, wheel/pinch and +/- to zoom, drag a slider or press play to animate, hover or arrow-key to trace a curve, and click a grey POI dot to open its explanation popover. Calls to `/api/evaluate` are debounced to ~150 ms and never overlap: at most one in flight, latest state wins. While panning, the client re-projects the last geometry with a transform and refetches on settle. Slider animation steps at the rate responses return.
- **Domain logic lives in ONE place, the Rust API** (`api/src/domain/`): parser, evaluator, adaptive sampler (discontinuity/asymptote breaks), marching squares for implicit curves, inequality shading polygons, POI solvers, Levenberg–Marquardt regression, AST→LaTeX printer, graph describer, SVG thumbnail renderer. The frontend **never** parses or evaluates math in TypeScript. It renders the geometry the API returns (world-coordinate polylines/points/polygons) on a canvas, plus axes/grid, which is pure view math. It renders the API's LaTeX for each row with KaTeX as a typeset preview under the plain-text input.
- Evaluate request: `{expressions[], viewport{xmin,xmax,ymin,ymax}, width_px, height_px}`. Response: per-expression `{id, kind, latex, error?{span,message,hint}, slider?, polylines[], points[], fills[], pois[], regression?, table?}` plus `description`. Caps: ≤ 100 expressions, ≤ 2000 samples per curve, a 300 ms CPU budget per request (spawn_blocking + deadline). Partial results are allowed and flagged `truncated`.
- Numbers are f64 throughout. Non-finite values break polylines and are never serialised as NaN.
- Persistence: `graphs` (owner, title, state JSONB = expressions + viewport + settings, `revision` for optimistic concurrency → 409 on a stale save, `share_slug` nullable, timestamps) and `graph_versions` (graph_id, seq, label nullable, state, created_at, kind manual|auto). Autosave is a debounced PUT with `base_revision`.
- `/api/evaluate` and `GET /api/public/graphs/{slug}` need no session. Evaluate is per-IP rate limited (fail closed, same client-IP rules as login).
- **Realistic seed data** (env flag): demo admin plus 10–12 graphs that show off every form:
  - Sine transformations with sliders a, b, c, d
  - Projectile motion (parametric, v and angle sliders)
  - Polar roses r = cos(kθ)
  - An implicit heart curve
  - Taylor polynomials of sin(x) with n
  - Lissajous figures
  - A shaded feasible region from inequalities
  - A piecewise function with restrictions
  - A regression on a clearly labelled *sample* lab dataset ("Cooling cup of tea, sample readings": exponential decay fit; do NOT claim it is real published data)
  - A "find the intersections" demo
  Three graphs have 3–5 history versions each (manual and auto), and two are shared publicly.
- **OUT of scope:** sign-up and user/admin management (seeded users only), multi-tenancy/teams, classroom/teacher activities, rich LaTeX editor (input is plain text with a typeset preview), lists and list comprehensions, derivatives/integrals/sums, complex numbers, 3D, the geometry tool, folders/notes/images in the list, image/PNG/CSV import or export, real-time collaboration, offline/PWA.

## Expression language (Backend owns the grammar. Arch writes it in ADR.md as a short EBNF.)
- Numbers, `+ - * / ^`, unary minus, parentheses, implicit multiplication (`2x`, `a sin(x)`, `3(x+1)`), and function application with or without parentheses for single-token arguments (`sin x`).
- Functions: sin cos tan sec csc cot asin acos atan sinh cosh tanh sqrt abs ln log exp floor ceil round sign min max mod.
- Constants: `pi`/`π`, `e`. Reserved variables: `x y t r θ` (`theta` accepted).
- Identifiers: single letter, optionally with a numeric subscript (`a`, `x1`, `y_2`). Users define functions as `f(x)=…` with one argument.
- Relations: `= < > <= >= ~` plus restrictions `{…}`. Dependency resolution across rows, cycle detection, and "undefined variable `k`: add slider?" hints.

## Quality bar
- Distinctive, keyboard-first UI: Enter adds a row, ↑/↓ moves between rows, Ctrl+K opens the command palette, Ctrl+S takes a snapshot, Esc blurs to the canvas, arrow keys pan the canvas, and +/- zoom.
- Every screen has crafted empty, loading, error and success states.
- Light and dark themes. Curve colours stay readable in both and are colour-blind-safe in sequence.
- Performance target: a typical graph (≤ 10 expressions) evaluates in < 30 ms server-side on 2 CPUs.
