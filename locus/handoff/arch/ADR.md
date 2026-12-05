# ADR-001 Locus architecture (frozen 2026-12-04)
Status: accepted. Contract: `openapi.yaml` (20 operations), `endpoints.md`, `schema.sql`. Scale assumption: ~500 users,
~100k graphs+versions, 2 CPUs. No queues, caches-as-services, or extra processes: one Axum binary + Postgres.
## 1. Boundaries
- ALL math lives in `api/src/domain/`: pure, deterministic functions of their inputs. No DB, no I/O, no clock except an
  injected `Deadline`. `http/` validates and maps DTOs; `store/` does SQL; `domain/` never imports either.
- The frontend NEVER parses or evaluates math. It renders the API's world-coordinate geometry on a canvas plus axes/grid
  (view math only), shows `latex` via KaTeX, and diffs expression lists by `id`/`text` (string compare, no parsing).
- `POST /api/evaluate` is the only engine entry point for the UI and third parties alike. Thumbnails use the same pipeline.
## 2. Module map (`api/src/domain/`)
| module | responsibility |
|---|---|
| `state.rs` | GraphState/Expression types + validation (ids unique, slider min<max, table names unique, caps) |
| `lexer.rs`, `parser.rs`, `ast.rs` | tokens with UTF-16 spans; recursive-descent parser -> AST; syntax errors with span + `fix` |
| `resolve.rs` | classify rows (`kind`), symbol table, dependency DAG across rows, topo order, cycle + undefined-name errors ("add slider?") |
| `eval.rs` | compile AST to an f64 closure tree; degrees mode; user functions (1 arg, call depth <= 32) |
| `sample.rs` | adaptive sampler for explicit / parametric / polar; breaks at non-finite, asymptotes, jumps > viewport span; 1/16 px quantisation |
| `implicit.rs` | marching squares for implicit relations (cell ~4 px, <= 256x256 cells) |
| `fill.rs` | inequality shading polygons (explicit: band between curve and viewport edge; implicit: marching-squares cells merged per row) |
| `poi.rs` | roots + intersections (Brent on sign changes of f or f-g), extrema (Brent minimise), y-intercept (direct), with `explain` |
| `regress.rs` | Levenberg-Marquardt (<= 8 params, <= 100 iterations, start = slider values else 1), R2, RMSE, residuals, stop reason |
| `latex.rs`, `describe.rs` | AST -> LaTeX; plain-language description |
| `svg.rs` | 320x200 thumbnail SVG from evaluate output (theme-neutral classes; palette `<style>` injected at serve time) |
| `examples.rs`, `limits.rs` | 5 built-in example states (`/api/examples`, `seed_demo`); caps + `Deadline` (tests: `Deadline::never()`) |
## 3. Expression grammar (EBNF; whitespace insignificant; Backend owns details)
```
row         = [ statement ] , { restriction } ;
statement   = funcdef | relation | expr ;
funcdef     = letter_id "(" letter_id ")" "=" expr ;              (* f(x) = x^2 - 3 *)
relation    = expr relop expr ;                                  (* y = ..., x^2+y^2 = 9, a = 2, y1 ~ m x1 + b *)
relop       = "=" | "<" | ">" | "<=" | ">=" | "≤" | "≥" | "~" ;
restriction = "{" cond { "," cond } "}" ;                        (* {0 < x < 2}, {t > 0, t < 5} *)
cond        = expr ineq expr [ ineq expr ] ;     ineq = "<" | ">" | "<=" | ">=" | "≤" | "≥" ;
expr        = term { ( "+" | "-" ) term } ;
term        = unary { ( "*" | "/" | (* juxtaposition *) ) unary } ; (* implicit mult = same precedence as * : 1/2x = (1/2)x *)
unary       = "-" unary | power ;                                 (* -x^2 = -(x^2) *)
power       = atom [ "^" unary ] ;                                 (* right-assoc; 2^-x ok *)
atom        = number | constant | ident | call | "(" expr ")" | "(" expr "," expr ")" ;   (* pair = point/parametric *)
call        = builtin ( "(" expr { "," expr } ")" | atom_token )  (* sin x: single-token arg only; sin 2x = sin(2)·x *)
            | letter_id "(" expr ")" ;                           (* user fn if defined, else implicit multiplication *)
number      = digit { digit } [ "." { digit } ] | "." digit { digit } ;
ident       = letter_id | "θ" | "theta" ;   letter_id = letter [ [ "_" ] digit [ digit ] ] ;   (* a, x1, y_2 *)
constant    = "pi" | "π" | "e" ;
builtin     = sin cos tan sec csc cot asin acos atan sinh cosh tanh sqrt abs ln log exp floor ceil round sign min max mod ;
```
Lexing is greedy for builtins/constants/`theta`, otherwise one letter (+subscript) per identifier, so `xy` = x·y and `ab` = a·b.
Reserved: `x y t r θ`. Classification: `ident = const-expr` -> variable (slider); `y=`/`x=`/bare expr in x -> explicit; `r=` in θ ->
polar (θ default [0, 2π]); pair in t -> parametric (t default [0, 2π]; restriction on t/θ sets the range); constant pair -> point;
other x,y relation -> implicit; `< > <= >=` -> inequality; `~` -> regression over table columns; `ident(ident) =` -> function.
## 4. Evaluation contract
- Caps (422 if the request shape violates them, otherwise per-row `truncated`): <= 100 expressions, text <= 500 chars, AST depth
  <= 64, <= 2000 samples per curve, <= 100k vertices per response, <= 30 POIs per row and 200 per response, intersections only
  among the first 10 visible explicit rows, tables <= 10 columns x 1000 rows, body <= 1 MiB (413).
- Deadline: handler acquires a `tokio::Semaphore` permit (permits = available CPUs) within 100 ms or returns 503 + Retry-After;
  then `spawn_blocking` with a 300 ms cooperative `Deadline` checked every 64 samples / solver iteration. On expiry, finished
  rows are returned, unfinished ones keep partial geometry, `truncated: true`. Thumbnails: 100 ms, <= 400 samples per curve.
- Determinism: identical request -> identical body except `elapsed_ms`, unless the deadline fired. No randomness; ordered
  maps only (regression `params` in order of first appearance in the model).
- Numbers: f64 everywhere. Non-finite samples end a polyline; NaN/Inf are never serialised (optional fields omitted, `r2` null).
  Geometry is flat `[x0,y0,x1,y1,...]` arrays rounded to 1/16 px of the request viewport (smaller JSON, gzip ~5x).
- Errors: per-row `error{code,start,end,message,hint?,variable?,fix?}`; offsets UTF-16 `[start,end)`; 200 overall.
- Rate limit: token bucket, 20 req/s sustained, burst 40, keyed by user id when a valid session cookie is present, else client IP
  (same `client_ip` + `TRUSTED_PROXY_HOPS` rules as login, fails closed) -> 429 + Retry-After. Exempt from `check_origin`: it reads
  no session state for authorisation and has no side effects; CORS stays app-origin only (JSON POST needs a preflight).
## 5. Persistence, autosave and versions
- `graphs.revision` is optimistic concurrency. `PATCH` runs in one tx: `SELECT ... FOR UPDATE` by (id, owner) -> 404; revision
  != base_revision -> 409 `{current_revision, updated_at}`; else maybe checkpoint, write, `revision+1`, `updated_at=now()`.
  Sharing toggles and lazy thumbnail writes never bump the revision.
- Auto checkpoint: when a PATCH changes `state` and the newest version is > 10 min old (or none exists), the PRE-save state is
  inserted as `kind=auto` (skipped if it equals the newest version's state). Returned as `checkpoint`.
- Manual snapshot (Ctrl+S): client flushes its pending PATCH, then `POST versions {base_revision,label?}` copies stored state.
- Restore never rewrites history: under the row lock, current state -> new auto version "Before restoring version N" (skipped if
  equal to newest), then graph.state = version N's state, revision+1. Renaming an auto version makes it manual.
- Cap 200 versions per graph: after an insert, delete the oldest `auto` while count > 200. If all 200 are manual, snapshot and
  restore answer 409 (`type .../version-limit`) and auto checkpoints are skipped. `seq` comes from `graphs.next_version_seq`.
- Delete with Undo: the Library hides the card and sends `DELETE` after the 8 s toast (flushed with `fetch keepalive` on pagehide).
- Thumbnails: rendered on first GET for a revision, stored in `graphs.thumbnail_svg/_revision`, theme palette injected per request.
- Share slugs: 12 CSPRNG bytes -> 16 base64url chars (96 bits); off clears the slug (old links die), on again mints a new one.
  Public responses expose title + state + updated_at only, never owner data. Other users' graphs answer 404, never 403.
## 6. Auth and state ownership
Auth is the template's: `users` + argon2id, server-side sessions (sha256 token hash) in an HttpOnly SameSite=Lax cookie, Origin
CSRF check, login limiter. Seeded users only.
| data | owner | persisted |
|---|---|---|
| title, expressions (text incl. slider value `a = 1.5`, slider bounds, color 1-8, hidden, line_style, table cells), home viewport, settings | server (graphs.state) | yes, autosave |
| versions, revision, share_slug | server | yes |
| geometry, POIs, latex, description, regression | engine (derived) | never |
| current pan/zoom, slider play/speed (value saved when paused), trace, POI labels, row focus, panel width, theme, overlay mode | client | no (localStorage at most) |
`state.viewport` is the HOME view: panning does not dirty the graph; Home/0 returns to it (contain-fit, equal unit scale);
palette action "Set current view as home" PATCHes it. Shared/Embed: everything local, nothing saved.
## 7. Notes for lanes
- Backend: `DefaultBodyLimit` 1 MiB -> 413 problem+json; tower-http `CompressionLayer` (gzip); thumbnail/example routes set their
  own `Cache-Control`. `/api/examples*` and `/api/public/*` and `/api/evaluate` sit outside the `protected` router.
- Frontend: `/embed/` needs CSP `frame-ancestors *` (template sends `'none'`); nginx drops inherited `add_header` in a location
  with its own, so repeat the full header set in `location /embed/`. Thumbnails only via `<img>`, never `{@html}`.
  Evaluate loop: debounce 150 ms, one in flight, latest wins; on 429/503 wait Retry-After and keep the last good geometry.
## 8. Top 3 risks at 10x (5k users, 1M rows)
1. Engine CPU on 2 cores: slider animation is a sustained load. Bounded by one-in-flight per client (closed loop), the CPU
   semaphore + 503, per-key rate limit, quantised + gzipped geometry, lazy stored thumbnails. Fix at 10x: more CPUs/replicas
   (the engine is stateless); nothing else changes.
2. Rate-limit keying: a classroom behind one NAT, or a proxy with `TRUSTED_PROXY_HOPS` unset, shares one IP bucket -> 429s.
   Mitigated by per-user keys for signed-in users and the deploy doc; limiter is per process (N replicas = N x limit, acceptable).
3. Version storage: full JSONB copies (2-20 KB typical, tables more) x 200 per graph. Bounded by the cap, checkpoint dedupe, the
   10-min rule and TOAST compression; if it bites, prune autos older than 90 days. No diff storage now.
## 9. Lint (redocly, valid, 3 warnings)
- `no-server-example-com`: template's local server URL, kept unchanged.
- `operation-4xx-response` on `GET /api/examples`: static compiled data, no input, cannot fail with 4xx.
- `no-unused-components` `Conflict`: template shared response, kept for lanes; 409s here need `StaleRevision`'s extra fields.
## 10. FLOW -> ENDPOINT (numbers = endpoints.md rows)
| screen | flows -> endpoints |
|---|---|
| Sign-in | boot 3; submit 1 (401/422/429 states); avatar Sign out 2 |
| Library `/` | list/search/more 4; card image 10; New 5; examples row 19 + 20, start from example 5 {state,sample}; Duplicate 9; Rename 7; Delete+Undo 8 |
| Workspace `/g/:id` | load 6; plot/sliders/trace/POIs/description 18; autosave + title 7; conflict: Reload 6, Save as copy 5; Ctrl+S 7 then 13; Share modal 11 |
| History `/g/:id/history` | list 12; select -> 14 + current 6, overlay geometry 18 (version, then current); Restore 16; Rename (F2) 15 |
| Shared view `/s/:slug` | load 17 (404 = not shared); plot/sliders 18; Make a copy (signed in via 3) 5 |
| Embed `/embed/:slug` | load 17; plot/sliders 18 |
GATE CHECK: every screen above has >= 1 endpoint; endpoints used: 1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20 = all 20. No orphan endpoint, no screen without one -> freeze allowed.
