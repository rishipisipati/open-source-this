
## frontend note (2026-11-23) - example quirk, no schema change
- openapi.yaml examples write `name: Northgate #12` unquoted; YAML treats ` #12` as a comment, so Prism serves
  `"Northgate"`. Quote it (`'Northgate #12'`) if the mock should match the seed naming. Frontend tests use `Northgate`.

## backend notes (2026-11-23) - interpretations, no schema change

1. `POST /api/plan/evaluate` with a `start_at` not on a 15-minute boundary returns **422**
   (`errors.start_at`) instead of 200. Rationale: PATCH must reject it anyway (DB CHECK) and the board
   always snaps; a 200 with an issue would need a new Issue code. ARCH: confirm or add an issue code.
2. `BuyOption` when a contract has no price **today**: the option uses the latest earlier price
   (`rack_price_id` of that row), `rankable=false`, `excluded_reason=no_price_today`. Contracts with no
   price at all are omitted, because `rack_price_id`/`rack_micros` are required non-null.
3. Inventory `summary` partitions all tanks by severity: red -> `runout_lt_12h`, amber ->
   `in_reorder_window`, green -> `healthy` (sums to the tank count).
4. `reorder_window.open_now` = ullage >= target_drop_gal now; a tank already below safety has
   `closes_at = now` and `open_now = true`. `reorder_only=true` and auto-suggest include those tanks.
5. 2-drop loads: freight = route terminal -> drop 1 -> drop 2 (`why` shows summed straight/road metres).
