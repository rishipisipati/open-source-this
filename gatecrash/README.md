# Gatecrash

Gatecrash is an adaptive quiz disguised as an endless low-poly motorcycle ride. You upload your own multiple-choice question banks, and every question arrives as four gates on the road. Steer into the answer and hit the throttle, or let the road decide. It's a self-hosted study game for one player, and an original concept: the arcade lane-racer crossed with computer-adaptive testing. It isn't modeled on any company's product.

| | |
|---|---|
| ![Ride (light)](docs/screenshots/ride-light.png) | ![Ride (dark HUD)](docs/screenshots/ride-dark.png) |

## Why

Most flashcard apps hand you cards at random, and after a while you're tapping through things you knew cold last week. I wanted the next question to be the one that tells the engine the most about you right now, so less of your time goes to what you already know. I also wanted studying to feel like something you'd play anyway.

## How it plays

Each question flashes onto the HUD while four gates (A–D) carrying the options roll toward you down an endless, bright, flat-shaded road.

- Steer with `←/→` (or `A/D`), or jump straight to a lane with `1–4`.
- Commit with `↑`, `W` or `Space` and the bike boosts through the gate you're in. Committing early earns a bonus.
- If you don't commit, the lane you're in when the gate arrives counts as your answer.
- A right answer bursts the gate and gives you a boost. A wrong one shatters it and costs you a health pip. You choose how many pips you ride with (1–10, default 5).
- Speed limits follow difficulty. Easy questions are fast highways and hard ones are slow roads, so you get time to read. A roadside sign shows the limit for each question.

Behind the scenes it's a real adaptive test. A Rasch (1-parameter IRT) engine picks each next question for maximum information at your current ability. It re-estimates that ability (EAP) after every gate and shows it as a rating with an error band.

There are two modes. Classic is an endless ride with health pips. Questions are pitched at about a 77% chance of success, and every 3 correct in a row heals a pip. Missed questions come back as rematch gates, and clearing the whole bank is a finish line.

Speedrun has you clear a whole course (the bank, or 20 questions for big banks) against the clock. There's no health: a wrong gate costs +5 s and the question comes back. The server keeps the official time. You get live splits against your personal best, a ghost of your PB run, Bronze to Diamond medals (par is computed from the question text), rider titles, and a run card you can save as an image.

There's nothing to buy, so every bit of pride is earned. The Trophy room shows medals, personal bests and run times falling. Every question moves through **New → Learned → Fluent → Locked in**, and recall speed counts toward that along with correctness. A daily streak with earned freezes, procedural sound (`M` mutes), curving roads and roadside wildlife round it out.

You import banks as CSV or JSON, keep them in your own Postgres, and can recalibrate question difficulty from your own answer history (JMLE with shrinkage for items with few answers). Points are for fun. Your rating comes from correctness alone and is shown with its uncertainty, and the correct answer is never sent to the browser before you answer.

| | |
|---|---|
| ![Garage](docs/screenshots/garage-light.png) | ![Ride results](docs/screenshots/results-light.png) |
| ![Speedrun HUD: timer, split delta, lane strip](docs/screenshots/speedrun-hud.png) | ![Run card](docs/screenshots/run-card.png) |
| ![Trophy room](docs/screenshots/trophies-light.png) | ![Classic: wrong-answer explanation and pip regen](docs/screenshots/classic-why.png) |

## Running it

```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080  (admin@gatecrash.dev / gatecrash-demo-2026)
```

The demo seed adds three original 40-question banks (Web & Systems Engineering, World Geography, Everyday Science) and a few past rides. You can download a sample CSV from the Banks screen. It plays best on a laptop keyboard in a browser with WebGL.

### Without Docker

```bash
createdb gatecrash
cd api && DATABASE_URL=postgres://localhost/gatecrash SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@gatecrash.dev DEMO_ADMIN_PASSWORD=gatecrash-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

Deploying to AWS (ECS, RDS and CloudFront) is covered in [DEPLOY_AWS.md](DEPLOY_AWS.md).

### In VR

There's a WebXR mode for Meta Quest headsets: first person on the bike, with the question on the dashboard and Touch controller input. Run `npm run dev:vr` (HTTPS on your LAN) and open it in the Quest Browser. Setup and controls are in [docs/VR.md](docs/VR.md).

## How it's built

```
web/  Svelte 5 (runes) + TS strict + Tailwind 4 + three.js (lazy-loaded on the Ride only)
      rendering, input, animation, timing; displays what the API decides
api/  Rust · Axum · Tokio · sqlx (compile-checked) · Postgres 16
      src/domain/   pure + unit-tested: rasch (EAP over 61 nodes), ride (selection, option shuffle,
                    speed limit, gate distance, scoring, health), calibrate (JMLE), import (CSV/JSON), scale
      src/http/     banks, rides (+ template auth: argon2id, sliding sessions, Origin CSRF, login rate limit)
handoff/  design spec + mockup, OpenAPI 3.1 spec, ADR, review notes (design history)
```

The server owns every rule. The browser sends `{presentation, lane, commit|timeout, response_ms}` and gets back the outcome, the updated ride (health, streak, rating) and the next question in one response, so there's no pause between gates.

The speed limit is `round10(130 − (b+3)/6·80)` km/h, clamped to 50–130. The gate distance is `260 m + 3 m × words`, capped at 520 m. Selection takes maximum information at θ̂, with a random pick among the top 5, and nothing repeats until the bank is exhausted.

The tables are `banks`, `items`, `rides` and `presentations`. Answers live on the presentation row, and answering is idempotent, so a retried request never counts twice.

## Tests

```bash
cd api && cargo test                 # unit + integration (bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # e2e + axe (light/dark) vs Prism mock; the ride is driven via ?e2e=1
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke          # against the real stack: every screen + one real gate
SMOKE_BASE_URL=http://localhost:8080 npm run test:playtest       # bot players (Rasch-model answers) measure pacing; metrics in test-results/playtest/
```

## Known gaps

- Timing trusts the client a little. The server clamps each gate to at least 0.3 s, but it accepts the client's reported `paused_ms` and can't tell a sped-up client from a fast player. That's fine for quizzing yourself, but not for public leaderboards.
- Classic still ends a bit early for an average player. Simulated θ = 0 learners averaged about 19 gates (v1: 9; the target was 20), because the 40-question demo banks have too few easy items at the low end.
- A struggling player's speedrun is long. At θ = −1.5 on a hard bank, clearing it took about 86 gates (about 9 minutes of riding, 46 misses).
- The ghost rides in lane `seq % 4`, because the timeline doesn't record a lane yet. The "freeze saved your streak" chip and the per-day run counter aren't shown yet, since the OpenAPI spec doesn't cover them.
- Skidding on a tight curve is visual only and costs no time.
- There are no gamepad or touch controls outside VR. The Docker images aren't built in CI; only `docker compose config` is validated.
- The login rate limit is in memory, per API instance.
