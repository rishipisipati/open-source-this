# Moments detector rules (`engine::moments`)

One pure function, `detect(series, deaths, items, thresholds, bench) -> Vec<Moment>`, used live (re-run on the in-memory series after every new second) and at finalization (whole match, result stored). Same input, same output. Moment key is `(kind, start_t)`; live diffs by key and sends `moment` events, `open: true` while the span is still growing at the live edge.
Series: one value per game second from 0 to `duration`, forward-filled. `LH[t]` last hits, `G[t]` gold, `A[t]` alive. "Run" = maximal interval where a condition holds, with false gaps of 2 s or less bridged (packet jitter). Pre-horn seconds (t < 0) are ignored. `bench` = your other complete matches on this hero, as of match start; benchmark rules need `bench.games >= 3`, else they don't fire.
`actual`/`threshold` are `{value, unit}`; `samples` is the rule's input sampled every 30 s across the span (span start, +30, ..., end).

| Field (Setup) | Default | Range |
|---|---|---|
| unspent_gold_amount / unspent_gold_seconds | 2000 gold / 60 s | 500-6000 / 10-600 |
| farm_stall_pct / farm_stall_window_s | 50 % / 180 s | 10-90 / 60-600 |
| late_game_from_s | 1800 (30:00) | 600-3600 |
| tp_missing_seconds | 90 s | 30-600 |
| death_streak_count / death_streak_window_s | 3 / 300 s | 2-10 / 60-900 |
| item_timing_delta_s / lh10_delta | 120 s / 8 LH | 30-600 / 1-50 |

## 1. `unspent_gold` (warn) "Unspent gold"
Inputs G, A. Condition `A[t] && G[t] > amount`. Fires for each run with `end - start >= unspent_gold_seconds`. Span = the run. Death ends a run.
actual = peak gold (gold), threshold = amount (gold). evidence `{duration_s, peak_gold, mean_gold}`. samples: G.

## 2. `farm_stall` (warn) "Farm stall"
Inputs LH, A. W = window, R = 600 s baseline length, evaluated for t >= 600.
`rate(t) = (LH[t] - LH[t-W]) * 60 / W`; `base(t) = (LH[t-W] - LH[max(0, t-W-R)]) * 60 / min(R, t-W)` (needs t-W >= 300); `dead(t)` = seconds with !A in (t-W, t].
Fires at t when `rate(t) < pct/100 * base(t)` and `base(t) >= 2.0` (skips support-level farm) and `dead(t) <= 60` (deaths are the death rules' job). Firing seconds closer than 30 s merge. Span = [first firing t - W, last firing t].
actual = rate at the worst t (LH/min, 1 dp), threshold = pct% x base at that t. evidence `{window_s, window_lh, rolling_lh_per_min, pct, dead_s, worst_t}`. samples: rate(t).

## 3. `death_no_buyback` (bad) "Died without buyback"
Inputs: deaths (first tick with !A), and at that tick `buyback_cooldown`, `buyback_cost`, G. For each death with `t >= late_game_from_s`: buyback available = `cooldown == 0 && G >= cost`. Fires when not available and no buyback was used during that death. Span = [death t, respawn t] (end of game if no respawn).
actual = gold at death (gold), threshold = buyback cost (gold). evidence `{reason: "cooldown"|"gold"|"both", cooldown_s, buyback_cost, gold, gold_lost, respawn_s}`. samples: none.

## 4. `no_tp` (warn) "No TP scroll"
Inputs: inventory change log, G. Condition `t >= 600` and no `item_tpscroll` in `teleport0`, main slots or backpack. Dead seconds count (you can buy while dead). Fires for each run with length `>= tp_missing_seconds` and `max G >= 100` in the run (TP cost from the item table), so it's something you could have fixed.
actual = run length (s), threshold = tp_missing_seconds (s). evidence `{duration_s, min_gold, max_gold, tp_cost}`. samples: G.

## 5. `death_streak` (bad) "Death streak"
Inputs: deaths, kills counter. A chain is consecutive deaths each within `death_streak_window_s` of the previous one, with no increase in your kills between them. Fires for each maximal chain with `>= death_streak_count` deaths. Span = [first death t, last death t].
actual = deaths in chain (deaths), threshold = count (deaths). evidence `{deaths: [{t, gold_lost}], gold_lost_total, span_s}`. samples: none.

## 6. `item_timing` (info) "<Item> late" / "<Item> early"
Inputs: first-purchase events (first appearance anywhere: slots, backpack, stash, TP, neutral), `bench` median first-purchase time for that item on this hero (only matches that bought it, needs >= 3). Only items with cost >= 1000 and not consumable (TP, wards, dust, smoke, tango, salve, clarity, bottle, neutral items). `delta = t - median_t`. Fires when `|delta| >= item_timing_delta_s`. Span = [min(t, median_t), max(t, median_t)].
actual = delta (s, signed, + = late), threshold = item_timing_delta_s (s). evidence `{item, display_name, t, median_t, delta_s, games}`. samples: none.

## 7. `lh10` (info) "LH@10 below your median" / "above"
Inputs: LH[600] (needs duration >= 600), `bench.lh10_median`. `delta = LH[600] - median`. Fires when `|delta| >= lh10_delta`. Span = [0, 600].
actual = delta (LH, signed), threshold = lh10_delta (LH). evidence `{lh10, median, delta, games}`. samples: LH every 60 s from 0 to 600.

## Death gold formula (used by 3, 5 and the Deaths lane)
`gold_lost = max(0, gold_unreliable[last alive tick] - gold_unreliable[first dead tick])`. It's an approximation from the GSI unreliable-gold drop (Dota takes death gold from unreliable gold); gold earned in the same second hides part of the loss. Buyback used = `buyback_cooldown` goes from 0 to > 0 while dead.
