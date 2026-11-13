"""
Tranche domain-math reference oracle (NOT production code).

Exact-rational implementation of the definitions in ../domain-math.md.
Run `python3 -I tranche_math_ref.py` to print every worked example; the
printed numbers are the golden values quoted in domain-math.md and should be
copied into the Rust (cargo test) and TS (vitest) fixture file
`engine-fixtures.json` when the engine is built.
"""
from fractions import Fraction as Q
from datetime import date
import calendar
import math

PRICE_SCALE = 6


def round_half_up(x: Q, dp: int) -> Q:
    s = Q(10) ** dp
    y = x * s
    n = math.floor(abs(y) + Q(1, 2))
    return Q(n if y >= 0 else -n) / s


def ceil(x: Q) -> int:
    return -((-x.numerator) // x.denominator)


def floor(x: Q) -> int:
    return x.numerator // x.denominator


# ---------------------------------------------------------------- vesting
def months_elapsed(start: date, as_of: date) -> int:
    if as_of < start:
        return -1
    m = (as_of.year - start.year) * 12 + (as_of.month - start.month)
    anchor = min(start.day, calendar.monthrange(as_of.year, as_of.month)[1])
    if as_of.day < anchor:
        m -= 1
    return m


def vested(qty: int, start: date, total_m: int, cliff_m: int, as_of: date) -> int:
    m = months_elapsed(start, as_of)
    if m < cliff_m or m < 0:
        return 0
    return floor(Q(qty * min(m, total_m), total_m))


# ---------------------------------------------------------------- round modeler
def solve_round(C0, P0, safes, V_pre, investors, t, pool_mode="pre"):
    """safes: list of dict(name, inv, cap|None, disc|None). investors: list of (name, amount)."""
    V_pre = Q(V_pre)
    N = sum(Q(a) for _, a in investors)
    V_post = V_pre + N
    t = Q(t)
    D = set()  # names converting at discount (or at round price if no cap)
    trace = []
    for it in range(2 * len(safes) + 2):
        Fc = sum(Q(s["inv"]) / Q(s["cap"]) for s in safes if s["name"] not in D)
        A = sum(Q(s["inv"]) / (1 - Q(s.get("disc") or 0)) for s in safes if s["name"] in D)
        if pool_mode == "pre":
            # u*(V_pre - t*V_post - A/(1-Fc)) = C0/(1-Fc) - P0
            u = (Q(C0) / (1 - Fc) - P0) / (V_pre - t * V_post - A / (1 - Fc))
            T = t * V_post * u - P0
            if T < 0:
                u = (Q(C0) / (1 - Fc)) / (V_pre - A / (1 - Fc))
                T = Q(0)
        else:
            u = (Q(C0) / (1 - Fc)) / (V_pre - A / (1 - Fc))
            T = None
        p = 1 / u
        K = (Q(C0) + A * u) / (1 - Fc)
        newD = set()
        for s in safes:
            cap_p = Q(s["cap"]) / K if s.get("cap") else None
            disc_p = p * (1 - Q(s["disc"])) if s.get("disc") else None
            if cap_p is None and disc_p is None:
                newD.add(s["name"])  # converts at round price (disc 0)
            elif cap_p is None or (disc_p is not None and disc_p < cap_p):
                newD.add(s["name"])
        trace.append((it, sorted(D), p, K))
        if newD == D:
            break
        D = newD
    else:
        raise RuntimeError("SAFE conversion did not stabilise")
    # Phase B: integerise
    S = {}
    q = {}
    for s in safes:
        if s["name"] in D:
            qi = p * (1 - Q(s.get("disc") or 0))
        else:
            qi = Q(s["cap"]) / K
        q[s["name"]] = qi
        S[s["name"]] = floor(Q(s["inv"]) / qi)
    if pool_mode == "pre":
        Tint = max(0, ceil(T))
        F_pre = C0 + sum(S.values()) + Tint
        pps = round_half_up(V_pre / F_pre, PRICE_SCALE)
        new = {n: floor(Q(a) / pps) for n, a in investors}
        F_post = F_pre + sum(new.values())
    else:
        F_pre = C0 + sum(S.values())
        pps = round_half_up(V_pre / F_pre, PRICE_SCALE)
        new = {n: floor(Q(a) / pps) for n, a in investors}
        Texact = (t * (F_pre + sum(new.values())) - P0) / (1 - t)
        Tint = max(0, ceil(Texact))
        F_post = F_pre + sum(new.values()) + Tint
    return dict(trace=trace, D=D, p_exact=p, K=K, S=S, q=q, T=Tint, F_pre=F_pre,
                pps=pps, new=new, F_post=F_post, pool_pct=Q(P0 + Tint, F_post))


# ---------------------------------------------------------------- waterfall
def waterfall(classes, commons, options, E):
    """classes: list dict(name, n, lp, kind in {'np','p','pc'}, cap (total, for pc), rank)
    commons: list (name, n). options: list (name, n, strike). E: exit value."""
    E = Q(E)
    L = sum(Q(c["lp"]) for c in classes)

    def contrib(v):
        out = {}
        for c in classes:
            n, lp = c["n"], Q(c["lp"])
            if c["kind"] == "np":
                out[c["name"]] = max(lp, n * v)
            elif c["kind"] == "p":
                out[c["name"]] = lp + n * v
            else:
                out[c["name"]] = max(min(lp + n * v, Q(c["cap"])), n * v)
        for name, n in commons:
            out[name] = n * v
        for name, n, k in options:
            out[name] = n * max(Q(0), v - Q(k))
        return out

    def Ev(v):
        return sum(contrib(v).values())

    kinks = set()
    for c in classes:
        n, lp = c["n"], Q(c["lp"])
        if c["kind"] == "np":
            kinks.add(lp / n)
        elif c["kind"] == "pc":
            kinks.add((Q(c["cap"]) - lp) / n)
            kinks.add(Q(c["cap"]) / n)
    for _, _, k in options:
        kinks.add(Q(k))
    kinks = sorted(k for k in kinks if k > 0)

    if E <= L:
        out = {c["name"]: Q(0) for c in classes}
        for name, _ in commons:
            out[name] = Q(0)
        for name, _, _ in options:
            out[name] = Q(0)
        rem = E
        for r in sorted({c["rank"] for c in classes}):
            rc = [c for c in classes if c["rank"] == r]
            Lr = sum(Q(c["lp"]) for c in rc)
            pay = min(rem, Lr)
            for c in rc:
                out[c["name"]] = pay * Q(c["lp"]) / Lr
            rem -= pay
        return Q(0), out
    lo = Q(0)
    for k in kinks + [None]:
        hi = k if k is not None else (lo + 1) * 2
        if k is None:
            while Ev(hi) < E:
                hi *= 2
        if Ev(hi) >= E:
            # linear on [lo, hi]
            e0, e1 = Ev(lo), Ev(hi)
            v = lo + (E - e0) * (hi - lo) / (e1 - e0)
            return v, contrib(v)
        lo = hi


def breakpoints(classes, commons, options):
    pts = []
    acc = Q(0)
    for r in sorted({c["rank"] for c in classes}):
        acc += sum(Q(c["lp"]) for c in classes if c["rank"] == r)
        pts.append((acc, f"rank {r} preference fully paid"))
    kinks = []
    for c in classes:
        n, lp = c["n"], Q(c["lp"])
        if c["kind"] == "np":
            kinks.append((lp / n, f"{c['name']} converts"))
        elif c["kind"] == "pc":
            kinks.append(((Q(c["cap"]) - lp) / n, f"{c['name']} hits cap"))
            kinks.append((Q(c["cap"]) / n, f"{c['name']} converts"))
    for name, _, k in options:
        kinks.append((Q(k), f"{name} in the money"))
    # E(v) via a large-E call is not needed: evaluate the sum directly
    for v, why in kinks:
        tot = Q(0)
        for c in classes:
            n, lp = c["n"], Q(c["lp"])
            if c["kind"] == "np":
                tot += max(lp, n * v)
            elif c["kind"] == "p":
                tot += lp + n * v
            else:
                tot += max(min(lp + n * v, Q(c["cap"])), n * v)
        tot += sum(n * v for _, n in commons)
        tot += sum(n * max(Q(0), v - Q(k)) for _, n, k in options)
        pts.append((tot, why))
    return sorted(pts)


def cents_largest_remainder(amounts: dict, total: Q):
    """amounts exact; total has <= 2dp. Returns cents ints summing to total*100."""
    target = int(total * 100)
    fl = {k: floor(a * 100) for k, a in amounts.items()}
    rem = target - sum(fl.values())
    order = sorted(amounts, key=lambda k: (-(amounts[k] * 100 - fl[k]), k))
    for k in order[:rem]:
        fl[k] += 1
    return fl


def fmt(x):
    if isinstance(x, Q):
        if x.denominator == 1:
            return f"{x.numerator:,}"
        return f"{float(x):,.10f} ({x})"
    return f"{x:,}" if isinstance(x, int) else str(x)


if __name__ == "__main__":
    print("== Ex1 vesting ==")
    for d in [date(2025, 2, 28), date(2025, 3, 1), date(2025, 6, 30), date(2029, 3, 1)]:
        print(d, vested(48_000, date(2024, 3, 1), 48, 12, d))
    for m_as_of in [date(2025, 2, 14), date(2025, 2, 15), date(2028, 1, 15)]:
        print("10k", m_as_of, months_elapsed(date(2024, 1, 15), m_as_of),
              vested(10_000, date(2024, 1, 15), 48, 12, m_as_of))
    print("anchor", months_elapsed(date(2024, 1, 31), date(2024, 2, 29)),
          months_elapsed(date(2024, 1, 31), date(2024, 2, 28)),
          months_elapsed(date(2024, 1, 31), date(2025, 2, 28)))

    print("== Ex2 priced round, pre-money shuffle, caps win ==")
    r = solve_round(8_000_000, 500_000,
                    [dict(name="SAFE A", inv=1_000_000, cap=8_000_000, disc=None),
                     dict(name="SAFE B", inv=750_000, cap=10_000_000, disc=Q(1, 5))],
                    22_000_000, [("Lead", 6_000_000), ("Second", 2_000_000)], Q(1, 10))
    for k, v in r.items():
        print(k, v if not isinstance(v, Q) else fmt(v))

    print("== Ex3 priced round, discount wins after iteration ==")
    r = solve_round(8_000_000, 500_000,
                    [dict(name="SAFE A", inv=2_000_000, cap=10_000_000, disc=None),
                     dict(name="SAFE B", inv=800_000, cap=20_000_000, disc=Q(1, 5))],
                    23_000_000, [("Lead", 4_500_000)], Q(1, 10))
    for it, D, p, K in r["trace"]:
        print("iter", it, D, fmt(p), fmt(K))
    for k, v in r.items():
        if k != "trace":
            print(k, v if not isinstance(v, Q) else fmt(v))

    print("== Ex4 post-money pool ==")
    r = solve_round(8_000_000, 500_000,
                    [dict(name="SAFE A", inv=1_000_000, cap=8_000_000, disc=None),
                     dict(name="SAFE B", inv=750_000, cap=10_000_000, disc=Q(1, 5))],
                    22_000_000, [("Lead", 6_000_000), ("Second", 2_000_000)], Q(1, 10), "post")
    for k, v in r.items():
        if k != "trace":
            print(k, v if not isinstance(v, Q) else fmt(v))

    print("== Ex5 waterfall ==")
    classes = [
        dict(name="Series A", n=2_000_000, lp=5_000_000, kind="np", rank=1),
        dict(name="Seed", n=1_000_000, lp=1_000_000, kind="pc", cap=3_000_000, rank=2),
    ]
    commons = [("Common", 6_000_000)]
    options = [("Opt@0.50", 500_000, Q(1, 2)), ("Opt@1.50", 500_000, Q(3, 2))]
    for E in [3_000_000, 5_500_000, 10_000_000, 13_250_000, 24_500_000, 26_750_000, 50_000_000]:
        v, out = waterfall(classes, commons, options, E)
        print(E, "v=", fmt(v), {k: fmt(x) for k, x in out.items()}, "sum", fmt(sum(out.values())))
    v, out = waterfall(classes, commons, options, 10_000_000)
    print("cents @10M", cents_largest_remainder(out, Q(10_000_000)))
    for e, why in breakpoints(classes, commons, options):
        print("bp", fmt(e), why)

    print("== Ex6 SAFE at exit ==")
    # liquidity capitalisation K = 9M/(1-0.1) = 10M -> as-converted 1M shares
    cls = [dict(name="SAFE", n=1_000_000, lp=1_000_000, kind="np", rank=1)]
    for E in [5_000_000, 10_000_000, 20_000_000]:
        v, out = waterfall(cls, [("Common", 9_000_000)], [], E)
        print(E, fmt(v), {k: fmt(x) for k, x in out.items()})
    print(breakpoints(cls, [("Common", 9_000_000)], []))


# ---------------------------------------------------------------- iterative reference definition
def distribute_fixed(classes, commons, options, E, conv):
    """Distribution for a FIXED conversion set `conv` (names of converted classes)."""
    E = Q(E)
    out = {}
    rem = E
    for r in sorted({c["rank"] for c in classes}):
        rc = [c for c in classes if c["rank"] == r and c["name"] not in conv]
        if not rc:
            continue
        Lr = sum(Q(c["lp"]) for c in rc)
        pay = min(rem, Lr)
        for c in rc:
            out[c["name"]] = pay * Q(c["lp"]) / Lr
        rem -= pay
    # residual R shared: v solves sum(pool contributions at v) = R
    def pool(v):
        o = {}
        for c in classes:
            if c["name"] in conv:
                o[c["name"]] = c["n"] * v
            elif c["kind"] == "p":
                o[c["name"]] = c["n"] * v
            elif c["kind"] == "pc":
                o[c["name"]] = min(c["n"] * v, Q(c["cap"]) - Q(c["lp"]))
        for name, n in commons:
            o[name] = n * v
        for name, n, k in options:
            o[name] = n * max(Q(0), v - Q(k))
        return o
    kinks = sorted({Q(k) for _, _, k in options} |
                   {(Q(c["cap"]) - Q(c["lp"])) / c["n"] for c in classes if c["kind"] == "pc" and c["name"] not in conv})
    lo, v = Q(0), Q(0)
    if rem > 0:
        for k in kinks + [None]:
            hi = k if k is not None else Q(10) ** 9
            if sum(pool(hi).values()) >= rem:
                e0, e1 = sum(pool(lo).values()), sum(pool(hi).values())
                v = lo + (rem - e0) * (hi - lo) / (e1 - e0)
                break
            lo = hi
    for k2, x in pool(v).items():
        out[k2] = out.get(k2, Q(0)) + x
    return out


def waterfall_iterative(classes, commons, options, E):
    conv = set()
    cands = [c for c in classes if c["kind"] in ("np", "pc")]
    for _ in range(4 * len(cands) + 4):
        base = distribute_fixed(classes, commons, options, E, conv)
        changed = False
        # un-convert any class that is now better off unconverted
        for c in cands:
            if c["name"] in conv:
                alt = distribute_fixed(classes, commons, options, E, conv - {c["name"]})
                if alt[c["name"]] > base[c["name"]]:
                    conv = conv - {c["name"]}; changed = True; break
        if changed:
            continue
        gains = []
        for c in cands:
            if c["name"] not in conv:
                alt = distribute_fixed(classes, commons, options, E, conv | {c["name"]})
                if alt[c["name"]] > base[c["name"]]:
                    gains.append((Q(c["lp"]) / c["n"], c["name"]))
        if not gains:
            return conv, base
        conv = conv | {min(gains)[1]}
    raise RuntimeError("not converged")


if __name__ == "__main__":
    print("== iterative vs closed form (Ex5) ==")
    classes = [
        dict(name="Series A", n=2_000_000, lp=5_000_000, kind="np", rank=1),
        dict(name="Seed", n=1_000_000, lp=1_000_000, kind="pc", cap=3_000_000, rank=2),
    ]
    commons = [("Common", 6_000_000)]
    options = [("Opt@0.50", 500_000, Q(1, 2)), ("Opt@1.50", 500_000, Q(3, 2))]
    import random
    rnd = random.Random(7)
    Es = [3_000_000, 5_500_000, 10_000_000, 13_250_000, 24_500_000, 26_750_000, 50_000_000] + \
         [rnd.randrange(0, 80_000_000) for _ in range(300)]
    bad = 0
    for E in Es:
        _, a = waterfall(classes, commons, options, E)
        conv, b = waterfall_iterative(classes, commons, options, E)
        if any(a[k] != b.get(k, Q(0)) for k in a):
            bad += 1; print("MISMATCH", E, a, b)
    print("checked", len(Es), "mismatches", bad)
