# Gatecrash

> An adaptive quiz disguised as an endless low-poly motorcycle ride. Upload your own multiple-choice
> question banks; every question arrives as four gates on the road. Steer into the answer and hit the
> throttle, or let the road decide.

## What it is
Gatecrash is a self-hosted study game for one player. Each question flashes onto the HUD while four
gates (A–D) carrying the options roll toward you down an endless, bright, flat-shaded road.

- **Steer** with `←/→` (or `A/D`), or jump straight to a lane with `1–4`.
- **Commit** with `↑`, `W` or `Space`: the bike boosts through the gate you're in. Committing early earns a bonus.
- **Or don't.** When the gate arrives, the lane you're in counts as your answer.
- **Right answer:** the gate bursts and you get a boost. **Wrong answer:** the gate shatters and you lose a health pip.
  You choose how many pips you ride with (1–10, default 5).
- **Speed limits follow difficulty.** Easy questions are fast highways; hard questions are slow roads so
  you get time to read. A roadside sign shows the limit for each question.
- Behind the scenes it's a real **adaptive test**: a Rasch (1-parameter IRT) engine picks each next
  question for maximum information at your current ability. It re-estimates your ability (EAP) after
  every gate and shows it as a rating with an error band.

Two modes:
- **Classic.** An endless ride with health pips. Questions are pitched at about a 77% chance of success, and
  every 3 correct in a row heals a pip. Missed questions come back as rematch gates, and clearing the whole
  bank is a finish line.
- **Speedrun.** Clear a whole course (the bank, or 20 questions for big banks) against the clock. There's no
  health: a wrong gate costs +5 s and the question comes back. The server keeps the official time. You get
  live splits against your personal best, a ghost of your PB run, Bronze to Diamond medals (par is computed
  from the question text), rider titles, and a run card you can save as an image.

Pride is earned, never bought. The **Trophy room** shows medals, personal bests and run times falling, and
every question moves through **New → Learned → Fluent → Locked in**, so recall speed counts, not just
correctness. A daily streak with earned freezes, procedural sound (`M` mutes), curving roads and roadside
wildlife round it out.

## Inspiration
An original concept: the arcade lane-racer meets computer-adaptive testing. It isn't modelled on any company's product.

## Why it's nicer than a flashcard app
1. **Adaptive, not random.** The question you get is the one that tells the engine the most about you right
   now, so you spend less time on what you already know.
2. **Your questions, your server.** Import CSV/JSON banks, keep them in your own Postgres, and recalibrate
   question difficulty from your own answer history (JMLE with shrinkage for items with few answers).
3. **Honest scoring.** Points are for fun. Your rating comes from correctness alone and is shown with its
   uncertainty. The correct answer is never sent to the browser before you answer.

## Screenshots
| | |
|---|---|
| ![Ride (light)](docs/screenshots/ride-light.png) | ![Ride (dark HUD)](docs/screenshots/ride-dark.png) |
| ![Garage](docs/screenshots/garage-light.png) | ![Ride results](docs/screenshots/results-light.png) |
| ![Speedrun HUD: timer, split delta, lane strip](docs/screenshots/speedrun-hud.png) | ![Run card](docs/screenshots/run-card.png) |
| ![Trophy room](docs/screenshots/trophies-light.png) | ![Classic: wrong-answer explanation and pip regen](docs/screenshots/classic-why.png) |

## Architecture
```
web/  Svelte 5 (runes) + TS strict + Tailwind 4 + three.js (lazy-loaded on the Ride only)
      rendering, input, animation, timing; displays what the API decides
api/  Rust · Axum · Tokio · sqlx (compile-checked) · Postgres 16
      src/domain/   pure + unit-tested: rasch (EAP over 61 nodes), ride (selection, option shuffle,
                    speed limit, gate distance, scoring, health), calibrate (JMLE), import (CSV/JSON), scale
      src/http/     banks, rides (+ template auth: argon2id, sliding sessions, Origin CSRF, login rate limit)
handoff/  design spec + mockup, OpenAPI 3.1 contract, ADR, review notes (design history)
```
- **The server owns every rule.** The browser sends `{presentation, lane, commit|timeout, response_ms}` and
  gets back the outcome, the updated ride (health, streak, rating) and the next question in one response,
  so there's no pause between gates.
- **Speed limit:** `round10(130 − (b+3)/6·80)` km/h, clamped to 50–130.
  **Gate distance:** `260 m + 3 m × words`, capped at 520 m.
- **Selection:** maximum information at θ̂, with a random pick among the top 5. No repeats until the bank is exhausted.
- Tables: `banks`, `items`, `rides`, `presentations`. Answers live on the presentation row, and answering is idempotent.

## Run it
### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080  (admin@gatecrash.dev / gatecrash-demo-2026)
```
The demo seed adds three original 40-question banks (Web & Systems Engineering, World Geography,
Everyday Science) and a few past rides. A sample CSV is downloadable from the Banks screen.
Best played on a laptop keyboard in a browser with WebGL.

### Native
```bash
createdb gatecrash
cd api && DATABASE_URL=postgres://localhost/gatecrash SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@gatecrash.dev DEMO_ADMIN_PASSWORD=gatecrash-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```
Deploying to AWS (ECS + RDS + CloudFront): see [DEPLOY_AWS.md](DEPLOY_AWS.md).

## Tests
```bash
cd api && cargo test                 # unit + integration (bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # e2e + axe (light/dark) vs Prism mock; the ride is driven via ?e2e=1
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke          # against the real stack: every screen + one real gate
SMOKE_BASE_URL=http://localhost:8080 npm run test:playtest       # bot players (Rasch-model answers) measure pacing; metrics in test-results/playtest/
```

## What's rough
- **Timing trusts the client a little.** The server clamps each gate to at least 0.3 s, but it accepts the client's
  reported `paused_ms` and can't tell a sped-up client from a fast player. That's fine for a self-quiz, not for public leaderboards.
- **Classic still ends a bit early for an average player.** Simulated θ = 0 learners averaged about 19 gates
  (v1: 9; the target was 20), because the 40-question demo banks have too few easy items at the low end.
- **A struggling player's speedrun is long.** At θ = −1.5 on a hard bank, clearing it took about 86 gates (about 9 minutes
  of riding, 46 misses).
- The ghost rides in lane `seq % 4` (the timeline has no lane yet). The "freeze saved your streak" chip and
  the per-day run counter aren't shown yet (contract gaps).
- Skidding on a tight curve is visual only and costs no time.
- No gamepad or touch controls. Docker images aren't built in CI; `docker compose config` is validated.
- The login rate limit is in memory, per API instance.
