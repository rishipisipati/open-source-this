## backend 2026-12-10
- Live flags (`/classes/{id}/live`): `struggling` and `idle` are set only while the card's problem is
  unsolved; a solved problem shows `flag: none` even if it had >= 3 errors (contract text did not say).
- Step kinds: the line that reaches "x = c" keeps its move kind (divide_both, add_constant...) and credits
  that skill, matching the preview example; `solved` (state_solution) is used when the line is a pure
  rewrite into "x = c" or a multi-move jump straight to the answer.
