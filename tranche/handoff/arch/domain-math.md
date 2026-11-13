# Tranche domain math (normative, implementation-ready)

This document defines every number the engine computes. The Rust engine (`api/crates/engine`) and the TS mirror (`web/src/lib/engine`) implement exactly this.

**Golden values.** Every number in the worked examples was produced by the exact-rational oracle `handoff/arch/reference/tranche_math_ref.py`; run it with `python3 -I tranche_math_ref.py` to reproduce them all. The examples are the seed set for `engine/fixtures/*.json`. The oracle also runs a property check that the closed-form waterfall (§5.3) equals the iterative reference definition (§5.2) on 300 random exit values.

**Ownership of this spec.** Anything not defined here is out of scope for the slice. Examples: dividends, warrants, MFN, pro-rata rights, debt, ESPP, early exercise, and anti-dilution adjustments.

---

## 0. Arithmetic and rounding conventions

| # | Rule |
|---|---|
| A1 | All engine arithmetic is **exact rational** (BigRational in Rust, a bigint `Rational` in TS). Decimal strings and integers convert to rationals exactly. **No intermediate rounding** except at the explicit integerization steps in §3.4. |
| A2 | **Share counts are integers.** A share count derived from money is **floored** (an investor never receives a fractional share, and the remainder stays uninvested). Pool top-up is **ceiled**, so the target pool is met or slightly exceeded. |
| A3 | **Prices** (PPS, conversion price, per-share exit value) are emitted rounded **half-up to 6 dp** (`PRICE_SCALE = 6`, matching the UX input precision for prices). The *issued* round PPS is the rounded value, and investor shares are computed from it, as in a real term sheet. |
| A4 | **Ratios and ownership** are emitted as decimal fractions rounded half-up to **10 dp**, e.g. `"0.4666666667"`. The UI formats them as percentages. |
| A5 | **Money outputs** are in currency units at **2 dp**. Waterfall payouts per holder are allocated by **largest remainder** so they sum exactly to the exit value (§5.6). Other money outputs (for example, invested amount echoes) are exact inputs. |
| A6 | Half-up means half away from zero. All inputs are ≥ 0, so this never matters for negatives. |
| A7 | Dates have no time zone (`YYYY-MM-DD`). "As of D" includes transactions effective on D. |

---

## 1. Share counts: outstanding vs fully diluted

Notation, for a cap table **as of date D** (a projection of the ledger through D):

- **Issued shares** (per class): Σ `issue_shares` + `exercise` (which lands in common) + `convert` (lands in the target class) − `cancel` (of shares), with `transfer` moving shares between holders without changing totals.
- **As-converted shares** of a preferred holding: `floor(shares × conversion_ratio)`, with ratio = 1 by default. Every FD and ownership figure counts preferred **as-converted**.
- **Pool authorized** `PA` = Σ `authorize_pool` quantities through D.
- **Options granted** `GR`, **exercised** `EX` and **cancelled/forfeited** `CX` are cumulative through D.
- **Options outstanding** `G = GR − EX − CX`.
- **Unallocated pool** `P = PA − GR + CX`, which equals `PA − G − EX`.
  - Cancelled and forfeited options return to the pool.
  - Exercised shares consume the pool permanently.
  - The replay rejects P < 0.

**Definitions**
- **Outstanding (OS)** = Σ issued shares across all classes, as-converted. This **excludes** options, the pool and SAFEs.
- **Fully diluted (FD)** = `OS + G + P`.
  - It includes vested and unvested outstanding options and the unallocated pool.
  - It **excludes** unconverted SAFEs, which are shown separately as "SAFEs (as-converted estimate)" (UX: excluded from FD by default).
- **Holder OS %** = holder OS shares / OS. **Holder FD %** = (holder OS shares + holder options outstanding) / FD.
- **Class %**: the same with the class as the grouping key. The pool is its own row in FD.
- **SAFE as-converted estimate** (display only, never added to FD):
  - Let `f_i = I_i / cap_i` and `F = Σ f_i` over capped SAFEs.
  - Then `K = FD / (1 − F)` and the estimate for SAFE i is `floor(f_i × K)`.
  - Uncapped SAFEs show "converts at next round price", with no estimate.

### Example 1: OS vs FD (golden)

Ledger as of 2025-06-30:

| Holder | Holding |
|---|---|
| Founder A | 4,000,000 common |
| Founder B | 3,000,000 common |
| Seed Fund | 1,000,000 Series Seed preferred (ratio 1) |
| Emp 1 | grant 48,000 options |
| Emp 2 | grant 120,000 options, of which 20,000 exercised (now 20,000 common) |
| Emp 3 | grant 30,000 options, cancelled |
| Pool | authorized 1,500,000 |
| SAFE Co | $500,000 post-money SAFE, cap $10,000,000 |

| Quantity | Value |
|---|---|
| OS | 4,000,000 + 3,000,000 + 1,000,000 + 20,000 = **8,020,000** |
| G (options outstanding) | 48,000 + 100,000 = **148,000** |
| P (unallocated) | 1,500,000 − 148,000 − 20,000 = **1,332,000** |
| FD | **9,500,000** |
| Founder A OS % / FD % | **0.4987531172** / **0.4210526316** |
| Emp 2 OS % / FD % | 20,000/8,020,000 = **0.0024937656**; (20,000+100,000)/9,500,000 = **0.0126315789** |
| Seed Fund FD % | **0.1052631579** |
| Pool FD % | **0.1402105263** |
| SAFE Co estimate | f = 0.05, K = 9,500,000 / 0.95 = 10,000,000, estimate **500,000** shares, not in FD |

---

## 2. Vesting (cliff + periodic, as-of date)

Grant parameters:
- `Q` = quantity;
- `S` = vesting start date;
- `M` = total months (e.g. 48);
- `C` = cliff months (e.g. 12, and 0 means no cliff);
- `f` = frequency in months (1 = monthly, which is the slice default; 3 = quarterly);
- optional `T` = termination date, after which vesting stops.

**Elapsed whole months** `m(S, D)`:
```
if D < S: m = −1 (nothing vested)
m = (D.year − S.year)·12 + (D.month − S.month)
anchor = min(S.day, last_day_of_month(D.year, D.month))   # Jan 31 start → Feb 28/29 anchor
if D.day < anchor: m = m − 1
```
**Vested** as of D. Use `D' = min(D, T)` when terminated.
```
m  = m(S, D')
if m < C: vested = 0
else:     m_f = floor(min(m, M) / f) · f
          vested = floor(Q · m_f / M)
```
- Use the floor of the **cumulative** amount, never the sum of per-period floors. There is no drift, and the last period absorbs the remainder (vested = Q exactly at m ≥ M).
- **Vested outstanding** = vested − exercised (cannot be negative, and replay rejects exercise > vested − exercised).
- **Unvested** = G_grant − vested outstanding, where G_grant = granted − exercised − cancelled.
- On termination, the ledger records a `cancel` of the unvested remainder dated T. That cancel returns to the pool.
- Vesting chart series (UX): for each month boundary from S to S+M, the point (date, vested).

### Example 1b: vesting (golden)

| Grant | As of | m | Vested |
|---|---|---|---|
| 48,000, S = 2024-03-01, M=48, C=12, f=1 | 2025-02-28 | 11 | **0** |
| ″ | 2025-03-01 | 12 | **12,000** (cliff) |
| ″ | 2025-06-30 | 15 | **15,000** |
| ″ | 2029-03-01 | 60 → capped at 48 | **48,000** |
| 10,000, S = 2024-01-15, 48/12 | 2025-02-14 | 12 | **2,500** |
| ″ | 2025-02-15 | 13 | **2,708** (floor of 2,708.33) |
| ″ | 2028-01-15 | 48 | **10,000** |
| Anchor test: S = 2024-01-31 | 2024-02-28 | 0 | anchor is 29 in 2024, so m=0 |
| ″ | 2024-02-29 | 1 | – |
| ″ | 2025-02-28 | 13 | anchor is 28 in 2025 |

---

## 3. Priced round with SAFE conversion and option-pool top-up

### 3.1 Inputs

- **Base cap table** as of the scenario base date:
  - `O` = OS (as-converted);
  - `G` = options outstanding;
  - `P₀` = unallocated pool;
  - **`C₀ = O + G + P₀`** (the base FD, excluding SAFEs).
- **SAFEs converting in this round**, i = 1..m: investment `Iᵢ`, optional post-money cap `capᵢ`, optional discount `dᵢ ∈ [0,1)`. By default this is all outstanding SAFEs; the user may exclude some.
- **Pre-money valuation** `V_pre`. **New money** from investors j: `A_j`, with `N = Σ A_j` and **`V_post = V_pre + N`**.
- **Pool mode**:
  - `pre` (the "shuffle": the top-up is in the pre-money and dilutes only existing holders);
  - `post` (the top-up is issued after pricing and dilutes everyone, including new investors);
  - `none`.
  - The pool size is given either as a **target** post-money unallocated pool `t ∈ [0, 0.5]` (the UX range), or as **exact top-up shares** `T_fix` (UX "Add exact shares"). With `T_fix`, the pre/post choice still decides who is diluted.

**What is included in the pre-money FD shares (PPS denominator):** `F_pre = O + G + P₀ + T + Σ Sᵢ`. That is all outstanding shares as-converted, all outstanding options vested and unvested, the existing unallocated pool, the pool top-up (pre mode only) and all SAFE conversion shares. **It excludes** the new investors' shares (and, in post mode, the top-up). Then:

> **PPS = V_pre / F_pre**   **new shares_j = A_j / PPS**   (then integerized per §3.4)

**SAFE "Company Capitalization"** (post-money SAFE convention): `K = C₀ + Σ Sᵢ`.
- It includes the existing pool and the SAFE shares themselves.
- It **excludes the pool top-up** and the new money.
- So a post-money SAFE converting at its cap owns exactly `fᵢ = Iᵢ / capᵢ` of K. Its holder is diluted by the new money and by any top-up, but not by other SAFEs.

**SAFE conversion price** is the better price for the investor, i.e. the lower one:
- cap price `pcᵢ = capᵢ / K`;
- discount price `pdᵢ = PPS × (1 − dᵢ)`;
- `qᵢ = min(pcᵢ, pdᵢ)`, over whichever of the two are defined.
- If neither is defined (an uncapped, no-discount SAFE), then `qᵢ = PPS`.
- On a tie, use the cap.
- `Sᵢ = Iᵢ / qᵢ`.

### 3.2 Exact solve

The unknowns are mutually dependent: PPS depends on Sᵢ and T, Sᵢ depends on PPS (discount) and K, and T depends on PPS. Solve in **u = 1/PPS**, which makes the system linear for a fixed choice of which SAFEs take the discount.

Let `D` = the set of SAFEs converting at the discount or round price, and the rest convert at cap.
```
Fc = Σ_{i∉D} Iᵢ/capᵢ                  # ownership claimed by cap-converting SAFEs
A  = Σ_{i∈D} Iᵢ/(1 − dᵢ)              # discount SAFEs: Sᵢ = Iᵢ/(PPS(1−dᵢ)) = (Iᵢ/(1−dᵢ))·u
K(u) = (C₀ + A·u) / (1 − Fc)          # because K = C₀ + Fc·K + A·u

pre mode:   (V_pre − t·V_post)·u = K(u) − P₀
            ⇒ u = (C₀/(1−Fc) − P₀) / (V_pre − t·V_post − A/(1−Fc))
            T = t·V_post·u − P₀;  if T < 0 → T := 0 and re-solve as `none` (existing pool already ≥ target; never shrink a pool)
post/none:  V_pre·u = K(u)
            ⇒ u = (C₀/(1−Fc)) / (V_pre − A/(1−Fc))
pre + exact T_fix:   V_pre·u = K(u) + T_fix
            ⇒ u = (C₀/(1−Fc) + T_fix) / (V_pre − A/(1−Fc));  T = T_fix
post + exact T_fix:  solve as post/none; after B5, T = T_fix
```
The pre-mode equation comes from three facts:
- `F_pre = K + T`;
- `F_post·PPS = V_post`;
- `P₀ + T = t·F_post`.

**Discount-set iteration (reference definition):**
1. Set `D₀` to the SAFEs with no cap.
2. Solve for u.
3. Recompute `D' = {no cap} ∪ {i : dᵢ defined ∧ PPS·(1−dᵢ) < capᵢ/K}`.
4. Repeat until `D' = D`.
5. If it has not stabilized after `2m + 2` iterations, return `engine_infeasible` with code `safe_conversion_unstable`.

The trace records every iteration (UX explain: "SAFE B: cap price $1.882353 vs discount price $1.600000 → discount").

**Infeasible:**
- any denominator ≤ 0;
- `Fc ≥ 1`;
- `t ≥ 1`;
- `t·V_post ≥ V_pre` in pre mode.

Each returns 422 `engine_infeasible` with a human message.

### 3.3 Post mode, after pricing

```
F_pre  = C₀ + Σ Sᵢ  (= K)
PPS    = V_pre / F_pre
new_j  = A_j / PPS
T      = (t·(F_pre + Σ new_j) − P₀) / (1 − t)     # so that (P₀+T)/F_post = t
```

### 3.4 Integerization (deterministic order; Rust and TS must follow it exactly)

```
B1  Sᵢ   = floor(Iᵢ / qᵢ_exact)                      for each SAFE (qᵢ from the exact solve)
B2  T    = max(0, ceil(T_exact))                     pre mode only
B3  F_pre = C₀ + Σ Sᵢ + T                            (pre)   |  C₀ + Σ Sᵢ  (post/none)
B4  PPS  = round_half_up(V_pre / F_pre, 4)           ← issued price
B5  new_j = floor(A_j / PPS)                         per investor
B6  post mode only: T = max(0, ceil((t·(F_pre + Σ new_j) − P₀) / (1 − t)))
B7  F_post = F_pre + Σ new_j (+ T in post mode)
```
Outputs:
- PPS (6 dp);
- per SAFE: `qᵢ` (6 dp), `Sᵢ`, cap-or-discount;
- T;
- `F_pre`, `F_post`;
- post pool % = `(P₀+T)/F_post` (10 dp), which may differ from t in the 8th+ decimal because of rounding;
- per stakeholder:
  - **before** shares and FD % (base FD, excluding SAFEs);
  - **after** shares and % of `F_post`;
  - **Δ pp** = after − before;
  - relative dilution = 1 − after/before.

The post-money valuation shown is `V_post` (the input sum), not PPS × F_post.

### Example 2: pre-money shuffle, both SAFEs convert at cap (golden)

**Base:**
- 7,000,000 common (founders);
- 500,000 options outstanding;
- 500,000 unallocated pool;
- **C₀ = 8,000,000**, P₀ = 500,000.

**SAFEs:**
- A: $1,000,000, cap $8,000,000;
- B: $750,000, cap $10,000,000, 20% discount.

**Round:** V_pre = $22,000,000. Lead $6,000,000, Second $2,000,000, so N = $8M and V_post = $30M. Pool `pre`, t = 10%.

| Step | Value |
|---|---|
| Iteration 0, D = ∅: Fc = 0.125 + 0.075 = 0.2, A = 0 | |
| u = (8,000,000/0.8 − 500,000) / (22,000,000 − 3,000,000) = 9,500,000/19,000,000 | u = 0.5, **PPS = 2** |
| K = 8,000,000 / 0.8 | **10,000,000** |
| Check B: cap price 10M/10M = 1.000000, discount price 2 × 0.8 = 1.600000, so cap wins and D stays ∅ | stable after 1 iteration |
| S_A = 1,000,000 / 0.8, S_B = 750,000 / 1.0 | **1,250,000**, **750,000** (A owns 12.5% of K = 1M/8M ✓) |
| T = 0.1 × 30,000,000 × 0.5 − 500,000 | **1,000,000** |
| F_pre = 8,000,000 + 2,000,000 + 1,000,000 | **11,000,000** |
| PPS = 22,000,000 / 11,000,000 | **2.000000** |
| New shares: Lead 6M/2, Second 2M/2 | **3,000,000**, **1,000,000** |
| F_post | **15,000,000** |
| Post pool = (500,000 + 1,000,000)/15,000,000 | **0.1000000000** |

**After % (of 15,000,000):**

| Holder | After % |
|---|---|
| Founders | 0.4666666667 (before 0.875, Δ −0.4083333333) |
| Options | 0.0333333333 |
| Pool | 0.1 |
| SAFE A | 0.0833333333 |
| SAFE B | 0.05 |
| Lead | 0.2 |
| Second | 0.0666666667 |

### Example 3: the discount wins after iteration (golden)

**Base:** same as Example 2 (C₀ = 8,000,000, P₀ = 500,000).

**SAFEs:**
- A: $2,000,000, cap $10,000,000, no discount;
- B: $800,000, cap $20,000,000, 20% discount.

**Round:** V_pre = $23,000,000, Lead $4,500,000, so V_post = $27,500,000. Pool `pre`, t = 10%.

| Step | Value |
|---|---|
| Iteration 0, D = ∅: Fc = 0.2 + 0.04 = 0.24, K = 8M/0.76 = 10,526,315.789…, PPS = 513/254 = 2.0196850394… | B: cap price 20M/K = 1.9000, discount price = 1.6157…, so discount wins and D = {B} |
| Iteration 1, D = {B}: Fc = 0.2, A = 800,000/0.8 = 1,000,000. u = (8,000,000/0.8 − 500,000)/(23,000,000 − 2,750,000 − 1,000,000/0.8) = 9,500,000/19,000,000 | u = 0.5, **PPS = 2** |
| K = (8,000,000 + 1,000,000 × 0.5)/0.8 | **10,625,000** |
| Check B: cap price 20M/10.625M = 1.882353 vs discount price 1.600000, so discount wins. A: cap only | stable after 2 iterations |
| q_A = 10,000,000/10,625,000 = 16/17 (shown as **0.941176**), S_A = floor(2,000,000 × 17/16) | **2,125,000** (exactly 20% of K) |
| q_B = **1.600000**, S_B = 800,000/1.6 | **500,000** |
| T = 0.1 × 27,500,000 × 0.5 − 500,000 | **875,000** |
| F_pre = 8,000,000 + 2,125,000 + 500,000 + 875,000 | **11,500,000** → PPS 23M/11.5M = **2.000000** |
| Lead = 4,500,000/2 | **2,250,000** |
| F_post | **13,750,000**; post pool 1,375,000/13,750,000 = **0.1** |

**After %:**

| Holder | After % |
|---|---|
| Founders | 0.5090909091 |
| SAFE A | 0.1545454545 |
| SAFE B | 0.0363636364 |
| Lead | 0.1636363636 |
| Options | 0.0363636364 |
| Pool | 0.1 |

**Decimal trap (fixture `round_decimal_trap_01`).** Take C₀ = 3,450,000 and one SAFE of $250,000 with a $4,000,000 cap, so f = 0.0625. Then K = 3,450,000/0.9375 = **3,680,000** and S = **230,000** exactly.
- With 28-significant-digit decimal arithmetic, `K` evaluates to 3,680,000.000…, the cap price to 1.0869565217391304347826086957, and `I / q` to 229,999.9999999999999999999999. That floors to **229,999**, which is wrong.
- A random search of 200,000 SAFE configurations (C₀, I and cap on $50k/$500k grids) found 1,099 such off-by-one cases (Python `decimal`, prec 28).
- **Compute Sᵢ from the exact rational** (A1). This is the reason the engine is rational internally.

### Example 4: post-money pool mode, with floors and ceils (golden)

Inputs are identical to Example 2 except the pool mode is `post`.

| Step | Value |
|---|---|
| D = ∅, u = (8,000,000/0.8)/22,000,000 | **PPS = 2.2** (K = 10,000,000, so S_A = 1,250,000 and S_B = 750,000 as before) |
| F_pre = K | **10,000,000** |
| Lead = floor(6,000,000/2.2) = floor(2,727,272.72…) | **2,727,272** |
| Second = floor(2,000,000/2.2) = floor(909,090.90…) | **909,090** |
| T = ceil((0.1 × (10,000,000 + 3,636,362) − 500,000)/0.9) = ceil(959,595.77…) | **959,596** |
| F_post = 10,000,000 + 3,636,362 + 959,596 | **14,595,958** |
| Post pool = 1,459,596 / 14,595,958 | **0.1000000137** |

**After %:**

| Holder | After % |
|---|---|
| Founders | 0.4795848275 |
| Lead | 0.1868511817 |
| Second | 0.0622836816 |
| SAFE A | 0.0856401478 |
| SAFE B | 0.0513840887 |
| Options | 0.0342560591 |

---

### 3.5 Ledger `convert` transaction (F6.7: recording a conversion that actually happened)

The inputs are user-entered: round PPS `p`, company capitalization `K` (prefilled with FD shares as of the date plus the SAFE as-converted estimates), and optional `sharesOverride`.

```
pc = cap / K (if cap)     pd = p·(1 − d) (if discount)     q = min(pc, pd), or p if neither
shares = floor(I / q)   computed exactly, e.g. floor(I·K/cap) for the cap branch
```
- If `sharesOverride` is set, it is stored and used instead.
- The ledger also stores the computed shares, so the >0.5% warning is reproducible.

## 4. Explain steps the engine must emit (round)

The step ids, which are stable and used as `explainKey`:
- `base_os`, `base_options`, `base_pool`, `c0`;
- `safe_iter_{n}` (with `Fc`, `A`, `u`, `K`, per-SAFE cap/discount comparison);
- `k_capitalization`;
- `safe_{id}_price`, `safe_{id}_shares`;
- `pool_topup`;
- `fd_pre`, `pps`;
- `new_shares_{investorId}`;
- `fd_post`, `post_pool_pct`;
- `holder_{sid}_after_pct`.

Each step has `formula` text with symbols as in §3, `inputs` holding their values and source references, and a `value`.

---

## 5. Exit waterfall

### 5.1 Inputs

- **E**: net exit proceeds to equity holders, `E = exitValue − expenses`. Expenses cover transaction costs and debt. They must satisfy 0 ≤ expenses ≤ exitValue, otherwise the request is rejected with 422 (UX F12).
- Per **preferred class c**:
  - `shares_c`;
  - `n_c` = as-converted shares (`floor(shares_c × ratio_c)`);
  - original issue price `OIP_c`;
  - multiple `m_c`;
  - **liquidation preference `LP_c = shares_c × OIP_c × m_c`**;
  - `participation_c ∈ {none, full, capped}`;
  - for capped participation, **`CAP_c = shares_c × OIP_c × capmult_c`**, the *total* return including the LP, with `capmult_c > m_c` required;
  - `seniority_c ∈ ℤ`, where **1 = most senior** and equal values are pari passu.
- **Common holders:** common shares.
- **Options:** per outstanding grant j, count `n_j` and strike `k_j`. The treatment flag `options` is:
  - `all_outstanding` (default; assumes full acceleration on the exit, which shows the maximum dilution to other holders);
  - `vested_only` (only options vested as of the exit date; unvested ones are treated as forfeited or assumed and receive nothing);
  - `exclude` (options receive nothing and do not dilute; UX "Exclude options").
- **The unallocated pool never participates.**
- **Option assumption (stated):** an option is treated as **exercised if and only if it is in the money**, meaning the common per-share value `v > k_j`. Its payout is the **spread `n_j × (v − k_j)`**, so the strike is deducted.
  - This is equivalent to a cash exercise in which the strike is added to the proceeds and the option holder then receives v per share.
  - Out-of-the-money options receive 0 and do not dilute.

### 5.2 Reference definition (iterative conversion decision)

For a fixed set `X` of converted classes:
1. **Pay preferences by seniority.**
   - For ranks r = 1, 2, …, take the unconverted classes in rank r. They receive `min(remaining, Σ LP)`, split **pro-rata by LP** within the rank.
   - Converted classes take no LP.
2. **Share the residual R among the common pool:**
   - common;
   - converted classes (n_c each);
   - unconverted *full* or *capped* participating classes (n_c each, but a capped class's participation is limited to `CAP_c − LP_c`);
   - options in the money (n_j × (v − k_j)).
   - Find the per-share value v ≥ 0 such that these sum to R. Their sum is continuous and increasing in v.

Conversion decision:
1. Start with X = ∅. The candidates are the non-participating and capped-participating classes. Full participation never converts, because LP + n·v ≥ n·v.
2. Repeat:
   1. If some class in X would receive strictly more by un-converting, remove it and restart this step.
   2. Otherwise, among the classes not in X that would receive **strictly more** by converting (all else fixed), add the one with the lowest `LP_c/n_c` (ties broken by class id).
   3. Stop when there is no change.
3. The iteration cap is `4·|candidates| + 4`. Hitting it returns the internal error `waterfall_not_converged`, which a property test asserts can never be reached.

### 5.3 Closed form (what the engine runs; it gives the same result as §5.2)

When v > 0, every unconverted LP is fully paid, because common is junior to all preferences. Each holder's payout is then a function of v alone:
```
non-participating:   pay_c(v) = max(LP_c, n_c·v)                        converts ⇔ v > LP_c/n_c
full participating:  pay_c(v) = LP_c + n_c·v
capped participating:pay_c(v) = max(min(LP_c + n_c·v, CAP_c), n_c·v)   capped ⇔ v ≥ (CAP_c−LP_c)/n_c ; converts ⇔ v > CAP_c/n_c
common holder:       pay(v)   = n·v
option grant j:      pay_j(v) = n_j·max(0, v − k_j)
E(v) = Σ all of the above      (continuous, non-decreasing, piecewise-linear)
L    = E(0) = Σ_c LP_c         (total preference)
```
Algorithm for a given E:
1. **If E ≤ L:** v = 0. Pay the seniority stack as in §5.2 step 1, with no conversions. Common and options get 0.
2. **Else:**
   1. Let the kink set be `κ = {LP_c/n_c (non-part)} ∪ {(CAP_c−LP_c)/n_c, CAP_c/n_c (capped)} ∪ {k_j}`, sorted, keeping values > 0.
   2. Walk the kinks to find consecutive `[κ_a, κ_b]` with `E(κ_a) < E ≤ E(κ_b)`, with κ₀ = 0, and past the last kink extend by doubling until E(hi) ≥ E.
   3. Interpolate linearly, which is exact on a linear segment: `v = κ_a + (E − E(κ_a))·(κ_b − κ_a)/(E(κ_b) − E(κ_a))`.
   4. Payouts are `pay_*(v)`.
   5. A class's `converted` flag is `v > threshold`. At exact equality it is reported as *not* converted; its payout is identical either way.
3. Per-class payouts are distributed to holders pro-rata by shares in the class. A holder's total is the sum over their holdings and grants.

Explain steps:
- `pref_rank_{r}`;
- `class_{id}_decision` ("LP $5,000,000 vs as-converted 2,000,000 × $2.750000 = $5,500,000 → converts");
- `common_value_per_share` (shows the bracketing kinks and the interpolation);
- `holder_{sid}_payout`.

### 5.4 Base from a round scenario

When the waterfall base is a saved round scenario, the post-money cap table adds:
- a new preferred class with the scenario's terms, where `OIP = PPS` (6 dp) and the default is 1x non-participating at seniority 1, unless the user sets otherwise;
- converted SAFE shares, in the new class unless the user maps them to a shadow series;
- the topped-up pool, which receives nothing.

### 5.5 Unconverted post-money SAFEs at exit

Each outstanding SAFE at exit is modeled as a synthetic **non-participating** class:
- `LP = Iᵢ` (1x cash-out);
- `n = floor(fᵢ × K_liq)`, where `fᵢ = Iᵢ/capᵢ` and **`K_liq = (OS + G_participating) / (1 − Σ_capped f)`**.
  - The liquidity capitalization **excludes the unallocated pool**.
  - It counts the options per the treatment flag.
- An uncapped SAFE has n = 0 (cash-out only).
- **Seniority:** pari passu with the most junior preferred rank, or, if there is no preferred, a rank immediately senior to common.

Stated simplification: K_liq is not recomputed when some SAFEs take the cash-out while others convert. It is exact when all SAFEs make the same choice. This is flagged in the explain trace.

### 5.6 Rounding to cents

Exact rational payouts per holder are allocated to cents by **largest remainder**:
1. Floor every holder's amount to the cent.
2. Distribute the leftover cents (`E×100 − Σ floors`) one each to the holders with the largest fractional remainder.
3. Break ties by ascending holder id.

The sum then equals E exactly. Per-class totals are the sums of their holders' cents.

### Example 5: seniority + non-participating + capped participating + options (golden)

| Security | Terms |
|---|---|
| Series A preferred | 2,000,000 sh, OIP $2.50, 1x, **non-participating**, seniority 1 → LP **$5,000,000**, converts when v > **$2.50** |
| Seed preferred | 1,000,000 sh, OIP $1.00, 1x, **participating, cap 3x** (CAP $3,000,000), seniority 2 → LP **$1,000,000**, hits cap at v ≥ **$2.00**, converts when v > **$3.00** |
| Common | 6,000,000 sh |
| Options @ $0.50 | 500,000 (all outstanding) |
| Options @ $1.50 | 500,000 (all outstanding) |

L = $6,000,000.

| E | v (common $/sh) | Series A | Seed | Common | Opt @0.50 | Opt @1.50 |
|---|---|---|---|---|---|---|
| 3,000,000 | 0 | 3,000,000 | 0 | 0 | 0 | 0 |
| 5,500,000 | 0 | 5,000,000 | 500,000 | 0 | 0 | 0 |
| 10,000,000 | 17/30 = 0.566667 | 5,000,000 | 1,566,666.67 | 3,400,000.00 | 33,333.33 | 0 |
| 13,250,000 | 1.000000 | 5,000,000 | 2,000,000 | 6,000,000 | 250,000 | 0 |
| 24,500,000 | 2.500000 | 5,000,000 (indifferent: reported not converted) | 3,000,000 (capped) | 15,000,000 | 1,000,000 | 500,000 |
| 26,750,000 | 2.750000 | **5,500,000 (converted)** | 3,000,000 (capped; converting would give 2,750,000) | 16,500,000 | 1,125,000 | 625,000 |
| 50,000,000 | 5.100000 | 10,200,000 (converted) | **5,100,000 (converted)** | 30,600,000 | 2,300,000 | 1,800,000 |

Hand derivation for E = 13,250,000:
- Prefs total 6,000,000.
- At v = 1, the common pool is 6,000,000 (common) + 1,000,000 (Seed participation, under its 2,000,000 room) + 500,000 × (1 − 0.5) = 7,250,000.
- 6,000,000 + 7,250,000 = 13,250,000 ✓.

**Cents test (E = 10,000,000).**
- The exact amounts are Seed 4,700,000/3 = 1,566,666.666… and Opt@0.50 100,000/3 = 33,333.333….
- The floors sum to 9,999,999.99, so 1 cent is left over. It goes to Seed, which has the largest remainder (0.666…).
- Result: Seed **1,566,666.67** and Opt@0.50 **33,333.33**. In cents: A 500000000, Seed 156666667, Common 340000000, Opt@0.50 3333333, Opt@1.50 0.

### Example 6: unconverted SAFE at exit (golden)

**Inputs:**
- Common 9,000,000, no options, no pool.
- SAFE $1,000,000, cap $10,000,000, so f = 0.1, K_liq = 9,000,000/0.9 = 10,000,000, n = 1,000,000, LP = $1,000,000, and it converts when v > $1.00.

| E | v | SAFE | Common |
|---|---|---|---|
| 5,000,000 | 0.444444 | 1,000,000 (cash-out) | 4,000,000 |
| 10,000,000 | 1.000000 | 1,000,000 (indifferent) | 9,000,000 |
| 20,000,000 | 2.000000 | 2,000,000 (converted: 10%) | 18,000,000 |

Breakpoints: 1,000,000 (preference fully paid) and 10,000,000 (SAFE converts).

---

## 6. Breakpoints (for the exit chart)

A **breakpoint** is an exit value where at least one holder's payout slope dE changes. Between consecutive breakpoints every payout is affine in E, so the chart draws straight segments between breakpoints and is exact.

**Computation** (no sampling):
1. **Preference-stack points:** `L_{≤r} = Σ_{rank ≤ r} LP` for each seniority rank r. The label is "Rank r preference fully paid", plus the class names.
2. **Kink points:** for each `κ ∈` the kink set of §5.3, the point `E(κ)`. Labels:
   - `LP_c/n_c` → "{class} converts to common";
   - `(CAP_c−LP_c)/n_c` → "{class} reaches participation cap";
   - `CAP_c/n_c` → "{class} converts to common";
   - `k_j` → "Options at ${k} enter the money" (grants with an equal strike are grouped).
3. Deduplicate by exact E, merging labels. Sort ascending. Prepend E = 0.
4. Each returned breakpoint has `{ exitValue, labels[], classIds[], v, payouts: {holderId → money}, perClass: {classId → money} }`.
   - The client renders polylines through these points.
   - Past the last breakpoint, every slope is constant, so the client extends to `E_max` using the last segment's slope. That slope is returned as `tailSlope: {holderId → ratio}`.

A non-participating class's conversion breakpoint is continuous in total payout, but it **is** a slope change for every holder: the converting class starts sharing, and the others' slopes drop. That is why it is plotted.

### Example 5 breakpoints (golden)

| Exit value | Label | v |
|---|---|---|
| 0 | start | 0 |
| **5,000,000** | Rank 1 preference fully paid (Series A) | 0 |
| **6,000,000** | Rank 2 preference fully paid (Seed) | 0 |
| **9,500,000** | Options at $0.50 enter the money | 0.50 |
| **17,000,000** | Options at $1.50 enter the money | 1.50 |
| **21,000,000** | Seed reaches participation cap | 2.00 |
| **24,500,000** | Series A converts to common | 2.50 |
| **29,000,000** | Seed converts to common | 3.00 |

Above 29,000,000: E = 10,000,000·v − 1,000,000, so every security is as-converted. The tail slopes per $1 of exit are A 0.2, Seed 0.1, Common 0.6, each option tranche 0.05.

---

## 7. Fixture index (seed for `engine/fixtures`)

| Fixture | Section | Asserts |
|---|---|---|
| `captable_os_fd_01` | Ex 1 | OS, G, P, FD, the % values listed, SAFE estimate |
| `vesting_01` | Ex 1b | all 10 rows |
| `round_pre_caps_01` | Ex 2 | every value in the table + after % |
| `round_pre_discount_iter_01` | Ex 3 | iteration trace (2 iterations, D sequence), all values |
| `round_decimal_trap_01` | Ex 3 note | C₀ 3,450,000, SAFE $250k at $4M cap, no round money needed (pool `none`): S = 230,000 exactly |
| `round_post_pool_01` | Ex 4 | floors and ceils, F_post 14,595,958, pool 0.1000000137 |
| `waterfall_mixed_01..07` | Ex 5 | the 7 rows, converted flags, cents allocation at 10M |
| `breakpoints_mixed_01` | Ex 5 | the 8 breakpoints and the tail slopes |
| `waterfall_safe_exit_01..03` | Ex 6 | 3 rows + 2 breakpoints |
| `prop_waterfall_closed_vs_iterative` | §5.2 vs §5.3 | random cap tables (≤ 4 classes, ≤ 3 strikes) × 300 E values give equal exact payouts |
| `prop_round_invariants` | §3 | Σ after shares = F_post; post pool ≥ t − 1/F_post; each cap-converting SAFE's S/K within 1/K of f |
