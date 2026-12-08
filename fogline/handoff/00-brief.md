# Fogline: brief

Fogline is a Dota 2 game analyzer that runs on your own machine. It's an open-source alternative inspired by **Dota 2 match analytics and live-game companions** (subscription coaching overlays, match-stats sites, overlay apps). The user asked for "a Dota game analyzer, using a server that runs locally."

## How data gets in

Dota 2 has an official, Valve-supported feature called **Game State Integration (GSI)**. You drop a `.cfg` file into `…/dota 2 beta/game/dota/cfg/gamestate_integration/` and add the `-gamestateintegration` launch option. The client then POSTs JSON snapshots of the game state to a local URL about every 0.5 s, carrying only what the playing user can see.

- **Config format (VDF):** `"Fogline" { "uri" "http://127.0.0.1:<port>/api/gsi" "timeout" "5.0" "buffer" "0.1" "throttle" "0.5" "heartbeat" "30.0" "data" { "provider" "1" "map" "1" "player" "1" "hero" "1" "abilities" "1" "items" "1" "buildings" "1" "draft" "1" } "auth" { "token" "<secret>" } }`
- **Payload sections used:**
  - `provider`
  - `map`: matchid, game_time, clock_time, daytime, game_state (`DOTA_GAMERULES_STATE_*`), win_team, radiant_score, dire_score
  - `player`: steamid, name, team_name, kills, deaths, assists, last_hits, denies, kill_streak, gold, gold_reliable, gold_unreliable, gold_from_hero_kills, gold_from_creep_kills, gold_from_income, gold_from_shared, gpm, xpm
  - `hero`: id, name `npc_dota_hero_*`, level, alive, respawn_seconds, buyback_cost, buyback_cooldown, health, max_health, mana, max_mana
  - `items`: slot0–8, stash0–5, teleport0, neutral0, each with `{ "name": "item_*" | "empty", ... }`
  - `auth.token`
  - `previously` and `added`: diffs to ignore or use
- **Reference:** the `dota-gsi` crate source on crates.io (readable via `cargo` download) and the antonpup/Dota2GSI field list. Parse leniently: fields can be missing, and in hero-select or spectator mode whole sections are absent.

Hero and item names, costs and display names come from the **`dotaconstants`** npm package (MIT, OpenDota). A build-time script converts it into a small JSON table that the Rust API embeds.

**No Valve art ships with Fogline:** no hero portraits, item icons or logos. Heroes show as text plus a generated monogram glyph. A dotaconstants-derived table of names and costs is fine.

## The core experience

You play a match. Fogline records it in the background, shows a live screen while you play (a second monitor or alt-tab), and gives you a review with concrete, numbered moments when the game ends. Over time it tells you how you're trending against *yourself*.

## What people pay for elsewhere

- Live in-game guidance and post-game graphs (subscription inside the client).
- Personal match history with item-timing and farm benchmarks (stats-site premium tiers).
- Overlay apps that need a third-party launcher, accounts and ads.

## How Fogline is better (the README's "What it does" carries these)

1. **Fully local and private.** The game talks to `127.0.0.1`. There are no accounts, no launcher, no ads, and nothing leaves your machine. The data is yours in Postgres.
2. **Compared with you, not the global meta.** Benchmarks come from your own past games on the same hero/role: LH@10, item timings, deaths by phase. Fogline doesn't pretend to have pro or global data it doesn't have.
3. **Every insight points at a minute and shows its numbers.** "Unspent gold above 2,000 for 2m40s (18:10–20:50) while you were alive" links to that span on the timeline, with the samples behind it.

## Original name

**Fogline** (fog of war). Logo: abstract; don't use Dota/Valve marks. Avoid Dota's red/green palette for teams; use two neutral team hues.

## The analyzer (Rust, one place)

A pure Rust `engine` crate with no I/O.

**GSI sample stream → normalized `Tick` rows (1 per game second, deduped) → per-match derived series:**
- net worth: gold + item values via the cost table
- LH/min
- gold/xp rates
- deaths with gold lost: approximated from the unreliable gold drop at death (state the formula)
- item purchase events: an item appears in inventory/stash (first time)
- buyback availability

**Moments detector (rules, each with thresholds, the numbers that fired it, and a time span):**
- unspent gold > X while alive for > Y s
- farm stall (LH/min over a 3-min window < 50% of your rolling rate)
- death without buyback available late game
- no TP scroll in slot for > Z s after 10:00
- death streak
- item timing vs your personal median for that item on that hero (earlier or later by N min)
- LH@10 vs your median

**Benchmarks:** your medians across stored matches, per hero and overall (needs ≥ 3 matches, else "not enough games yet").

**Seeded simulator:** a ChaCha-seeded match generator producing GSI-shaped payloads for a full 30–55 min game with a plausible arc (laning, item buys, deaths, buybacks, win/loss). Used to:
- (a) seed about 30 past matches across 6 heroes so benchmarks and trends have data
- (b) stream a live match into `/api/gsi` at 1x–20x speed for the Live demo, via the same ingest path as the real game

## SCOPE BOX (hard caps)

**Screens (≤ 5 + sign-in):**
1. **Live:** current match. Big numbers (K/D/A, LH/DN, GPM/XPM, net worth), net-worth and LH curves vs your benchmark curve for this hero, item timeline, live moment alerts as they fire, and connection status. Empty state: "Waiting for Dota…" with setup link and a "Run simulated match" button.
2. **Matches:** recorded games list (hero, result, duration, KDA, LH@10, moments count), keyboard nav (j/k, Enter), and filters by hero/result.
3. **Match review (signature):** a scrubbable minute timeline.
   - Stacked lanes: net worth vs your benchmark band, LH/min, deaths, item purchases, moment spans.
   - Drag or arrow-key the scrubber and the state panel shows the exact snapshot at that second (inventory, gold, level, KDA).
   - Moments list on the side: clicking one jumps the scrubber and highlights its span. Each shows rule, threshold, actual values.
   - The scrubber requests the snapshot from the API (debounced ~150 ms, abort stale).
4. **Trends:** per-hero and overall.
   - LH@10, GPM, deaths per game, and item timing for the top items, across your last N matches (sparkline/line chart).
   - Your benchmark table (medians).
5. **Setup:** generates the GSI `.cfg` file with this install's token and port (copy and download), shows where it goes on Windows/macOS/Linux and the launch option, live connection status (last packet received), simulator controls (start/stop, speed), and moment threshold settings.

**Sign-in:** a single local user (auth still real: argon2id + session cookie, so you can expose it on your LAN safely). The demo user is documented.

**API:** ≤ 40 endpoints, only what the screens need. Sketch:
- `POST /api/gsi` (token-authenticated, not cookie)
- auth (login/logout/me)
- live (current match state + server-sent events stream or short polling)
- matches list/detail/series/snapshot-at-second/moments, delete match
- trends + benchmarks
- setup (cfg, token rotate, connection status, thresholds get/put)
- simulator (start/stop/status)
- health

**Domain logic lives in Rust only.** The frontend never re-computes net worth, moments or benchmarks.

## OUT of scope

- Replay (.dem) parsing.
- OpenDota/Steam API calls and any network access at runtime.
- Global/meta stats.
- Multiple users or teams, user admin, multi-tenancy.
- Spectator/caster mode.
- Overlays drawn over the game.
- Abilities/skill-build analysis (store the data, don't analyze it).
- Import/export (except the cfg download).
- Mobile layout beyond "doesn't break" at 390 px.

## Seed data

- **Demo user:** `demo@fogline.local` / `fogline-demo`.
- **About 30 simulated matches** over the last 6 weeks:
  - 6 heroes (e.g. Juggernaut, Crystal Maiden, Shadow Fiend, Axe, Lion, Phantom Assassin)
  - a mix of wins and losses, 28–55 min
  - a visible improvement arc in LH@10 for one hero, plus one clearly bad game with many moments
- The seed is fixed, so the data is identical every run.

## Tone and copy

Follow `handoff/WRITING.md` for all UI copy and docs: plain, specific, human. No hype.
