//! Item templates: parameterised generators with a documented difficulty model (b from params).
//! Pure: everything is driven by the caller's seeded RNG.

use rand::seq::SliceRandom;
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde_json::{json, Value};

use super::cat::GRADE_MEANS;
use super::Domain;

/// A generated item draft (before it gets a code and a DB row).
#[derive(Debug, Clone)]
pub struct Draft {
    pub params: Value,
    pub stem: String,
    pub choices: [String; 4],
    pub answer_index: i16,
    pub visual: Option<Value>,
    pub b: f64,
}

pub struct Template {
    pub id: &'static str,
    pub code_prefix: &'static str,
    pub name: &'static str,
    pub domain: Domain,
    pub grade_min: i16,
    pub grade_max: i16,
    pub description: &'static str,
    pub difficulty_model: &'static str,
    /// Relative share of the seeded bank.
    pub weight: u32,
    pub gen: fn(&mut ChaCha8Rng) -> Draft,
}

impl Template {
    /// Grade band for an item of difficulty b: the grade whose mean is nearest to b, ±1,
    /// clamped into the template band.
    pub fn band_for(&self, b: f64) -> (i16, i16) {
        let mut best = 0usize;
        for (g, m) in GRADE_MEANS.iter().enumerate() {
            if (m - b).abs() < (GRADE_MEANS[best] - b).abs() {
                best = g;
            }
        }
        let c = (best as i16).clamp(self.grade_min, self.grade_max);
        ((c - 1).max(self.grade_min), (c + 1).min(self.grade_max))
    }
}

pub fn find(id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.id == id)
}

fn round2(x: f64) -> f64 {
    ((x * 100.0).round() / 100.0).clamp(-3.5, 3.5)
}

/// 12345 -> "12,345"
pub fn num(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

fn numeric_value(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    if t.is_empty() {
        return None;
    }
    t.parse().ok()
}

/// Assemble 4 distinct choices. Numeric choices are sorted ascending; others shuffled.
fn finish(rng: &mut ChaCha8Rng, answer: String, distractors: Vec<String>, fallback: &dyn Fn(usize) -> String) -> ([String; 4], i16) {
    let mut set: Vec<String> = vec![answer.clone()];
    for d in distractors {
        if set.len() == 4 {
            break;
        }
        if !d.is_empty() && !d.starts_with('-') && !set.contains(&d) {
            set.push(d);
        }
    }
    let mut i = 0;
    while set.len() < 4 && i < 200 {
        let d = fallback(i);
        if !d.is_empty() && !d.starts_with('-') && !set.contains(&d) {
            set.push(d);
        }
        i += 1;
    }
    while set.len() < 4 {
        // Unreachable with sane fallbacks; keep distinctness anyway.
        set.push(format!("{answer} ({})", set.len()));
    }
    let all_numeric = set.iter().all(|s| numeric_value(s).is_some() && !s.contains('/'));
    if all_numeric {
        set.sort_by(|a, b| numeric_value(a).unwrap_or(0.0).total_cmp(&numeric_value(b).unwrap_or(0.0)));
    } else {
        set.shuffle(rng);
    }
    let idx = set.iter().position(|s| *s == answer).unwrap_or(0) as i16;
    let arr = [set[0].clone(), set[1].clone(), set[2].clone(), set[3].clone()];
    (arr, idx)
}

fn int_choices(rng: &mut ChaCha8Rng, answer: i64, cands: &[i64]) -> ([String; 4], i16) {
    let ds: Vec<String> = cands.iter().filter(|&&c| c >= 0 && c != answer).map(|&c| num(c)).collect();
    let fb = move |i: usize| {
        let step = (i as i64 / 2) + 1;
        num(if i.is_multiple_of(2) { answer + step } else { answer - step })
    };
    finish(rng, num(answer), ds, &fb)
}

fn draft(params: Value, stem: String, (choices, answer_index): ([String; 4], i16), visual: Option<Value>, b: f64) -> Draft {
    Draft { params, stem, choices, answer_index, visual, b: round2(b) }
}

// ------------------------------------------------------------------ number sense

fn gen_ten_frame(rng: &mut ChaCha8Rng) -> Draft {
    let frames: i64 = if rng.gen_bool(0.5) { 1 } else { 2 };
    let cap = frames * 10;
    let make = rng.gen_bool(0.4);
    let filled: i64 = if frames == 1 { rng.gen_range(1..=if make { 9 } else { 10 }) } else { rng.gen_range(11..=if make { 19 } else { 20 }) };
    let (stem, ans) = if make {
        (format!("How many more dots are needed to make {cap}?"), cap - filled)
    } else {
        ("How many dots are in the ten-frame?".to_string(), filled)
    };
    let b = -3.0 + 0.09 * filled as f64 + 0.5 * f64::from(make);
    let ch = int_choices(rng, ans, &[ans + 1, ans - 1, ans + 2, if make { filled } else { ans - 2 }]);
    draft(
        json!({"frames": frames, "filled": filled, "ask": if make { "make" } else { "count" }}),
        stem,
        ch,
        Some(json!({"kind": "ten_frame", "frames": frames, "filled": filled})),
        b,
    )
}

fn gen_place_value(rng: &mut ChaCha8Rng) -> Draft {
    let digits: u32 = rng.gen_range(2..=5);
    // distinct digits, leading digit non-zero
    let mut pool: Vec<i64> = (0..10).collect();
    pool.shuffle(rng);
    if pool[0] == 0 {
        pool.swap(0, 1);
    }
    let ds: Vec<i64> = pool[..digits as usize].to_vec();
    let number = ds.iter().fold(0i64, |acc, d| acc * 10 + d);
    // pick a non-zero digit position (0 = ones)
    let mut pos: u32 = rng.gen_range(0..digits);
    let digit_at = |p: u32| ds[(digits - 1 - p) as usize];
    if digit_at(pos) == 0 {
        pos = (pos + 1) % digits;
    }
    let d = digit_at(pos);
    let ans = d * 10i64.pow(pos);
    let b = -2.2 + 0.55 * (digits as f64 - 2.0) + 0.25 * pos as f64;
    let cands = [d, d * 10i64.pow(pos + 1), if pos > 0 { d * 10i64.pow(pos - 1) } else { d * 100 }, d * 10i64.pow(pos + 2)];
    let ch = int_choices(rng, ans, &cands);
    draft(
        json!({"number": number, "position": pos}),
        format!("What is the value of the digit {d} in {}?", num(number)),
        ch,
        None,
        b,
    )
}

fn gen_number_line(rng: &mut ChaCha8Rng) -> Draft {
    let maxes = [10i64, 20, 50, 100, 1000];
    let max = maxes[rng.gen_range(0..maxes.len())];
    let step = max / 10;
    let between = step >= 2 && rng.gen_bool(0.5);
    let k: i64 = rng.gen_range(1..=9);
    let (marked, cands) = if between {
        let m = k * step + step / 2;
        (m, vec![m + step, m - step, k * step, m + 1])
    } else {
        let m = k * step;
        (m, vec![m + step, m - step, k, m + step / 2])
    };
    let b = -2.4 + 0.9 * ((max as f64) / 10.0).log10() + 0.8 * f64::from(between);
    let ch = int_choices(rng, marked, &cands);
    draft(
        json!({"max": max, "step": step, "marked": marked}),
        "What number is marked on the number line?".into(),
        ch,
        Some(json!({"kind": "number_line", "min": 0, "max": max, "step": step, "marked": marked})),
        b,
    )
}

// ------------------------------------------------------------------ operations

fn rand_digits(rng: &mut ChaCha8Rng, d: u32) -> i64 {
    let lo = if d == 1 { 1 } else { 10i64.pow(d - 1) };
    rng.gen_range(lo..10i64.pow(d))
}

fn gen_add_sub(rng: &mut ChaCha8Rng) -> Draft {
    let digits: u32 = rng.gen_range(1..=4);
    let sub = rng.gen_bool(0.45);
    let mut a = rand_digits(rng, digits);
    let mut c = rand_digits(rng, digits);
    if sub && c > a {
        std::mem::swap(&mut a, &mut c);
    }
    if sub && a == c {
        a += 1;
    }
    // regrouping: any column needs a carry/borrow
    let mut regroup = false;
    let (mut x, mut y) = (a, c);
    while x > 0 || y > 0 {
        let (dx, dy) = (x % 10, y % 10);
        if (!sub && dx + dy >= 10) || (sub && dx < dy) {
            regroup = true;
        }
        x /= 10;
        y /= 10;
    }
    let (ans, sym, err) = if sub {
        // smaller-from-larger digit error
        let (mut x, mut y, mut p, mut e) = (a, c, 1, 0);
        while x > 0 || y > 0 {
            e += ((x % 10) - (y % 10)).abs() * p;
            x /= 10;
            y /= 10;
            p *= 10;
        }
        (a - c, "−", e)
    } else {
        // no-carry error
        let (mut x, mut y, mut p, mut e) = (a, c, 1, 0);
        while x > 0 || y > 0 {
            e += ((x % 10) + (y % 10)) % 10 * p;
            x /= 10;
            y /= 10;
            p *= 10;
        }
        (a + c, "+", e)
    };
    let b = -2.6 + 0.75 * (digits as f64 - 1.0) + 0.6 * f64::from(regroup) + 0.3 * f64::from(sub);
    let ch = int_choices(rng, ans, &[err, ans + 10, ans - 10, ans + 1]);
    draft(
        json!({"a": a, "b": c, "op": if sub { "sub" } else { "add" }}),
        format!("{} {sym} {} = ?", num(a), num(c)),
        ch,
        None,
        b,
    )
}

fn gen_mul_div(rng: &mut ChaCha8Rng) -> Draft {
    let level: i64 = rng.gen_range(0..=2);
    let div = rng.gen_bool(0.4);
    let (x, y) = match level {
        0 => (rng.gen_range(2..=12i64), rng.gen_range(2..=12i64)),
        1 => (rng.gen_range(11..=99i64), rng.gen_range(2..=9i64)),
        _ => (rng.gen_range(11..=49i64), rng.gen_range(11..=29i64)),
    };
    let p = x * y;
    let fact = x.max(y).min(12) as f64;
    let b = -1.2 + 0.1 * fact + 0.9 * level as f64 + 0.4 * f64::from(div);
    if div {
        let ch = int_choices(rng, x, &[x + 1, x - 1, y, x + 10]);
        draft(json!({"x": x, "y": y, "op": "div"}), format!("{} ÷ {} = ?", num(p), num(y)), ch, None, b)
    } else {
        let ch = int_choices(rng, p, &[p + x, p - y, x + y, p + 10]);
        draft(json!({"x": x, "y": y, "op": "mul"}), format!("{} × {} = ?", num(x), num(y)), ch, None, b)
    }
}

fn gen_recipe(rng: &mut ChaCha8Rng) -> Draft {
    let per: i64 = rng.gen_range(2..=9);
    let batches: i64 = rng.gen_range(2..=8);
    let things = ["cups of flour", "eggs", "spoons of sugar", "cups of milk", "apples"];
    let t = things[rng.gen_range(0..things.len())];
    let ans = per * batches;
    let b = -1.0 + 0.1 * per as f64 + 0.12 * batches as f64;
    let ch = int_choices(rng, ans, &[per + batches, ans + per, ans - per, per * (batches + 1)]);
    draft(
        json!({"per": per, "batches": batches, "thing": t}),
        format!("A recipe uses {per} {t} for 1 batch. How many {t} are needed for {batches} batches?"),
        ch,
        None,
        b,
    )
}

// ------------------------------------------------------------------ fractions

fn gen_fraction_of_set(rng: &mut ChaCha8Rng) -> Draft {
    let d: i64 = rng.gen_range(2..=8);
    let n: i64 = rng.gen_range(1..d);
    let mult: i64 = rng.gen_range(1..=(40 / d).max(1));
    let whole = d * mult;
    let ans = whole / d * n;
    let b = -0.6 + 0.35 * (d as f64 - 2.0) + 0.4 * f64::from(n > 1) + 0.02 * whole as f64;
    let ch = int_choices(rng, ans, &[whole / d, whole - ans, ans + n, whole * n / (d + 1).max(1)]);
    draft(
        json!({"numerator": n, "denominator": d, "whole": whole}),
        format!("What is {n}/{d} of {whole}?"),
        ch,
        None,
        b,
    )
}

fn gen_fraction_bar(rng: &mut ChaCha8Rng) -> Draft {
    let parts: i64 = rng.gen_range(2..=12);
    let shaded: i64 = rng.gen_range(1..parts);
    let b = -1.6 + 0.12 * parts as f64 + 0.25 * f64::from(shaded > 1);
    let ans = format!("{shaded}/{parts}");
    let ds = vec![
        format!("{}/{parts}", parts - shaded),
        format!("{shaded}/{}", parts - shaded),
        format!("{parts}/{shaded}"),
        format!("{shaded}/{}", parts + 1),
    ];
    let fb = move |i: usize| format!("{}/{}", shaded + 1 + i as i64, parts + 2 + i as i64);
    let ch = finish(rng, ans, ds, &fb);
    draft(
        json!({"parts": parts, "shaded": shaded}),
        "What fraction of the bar is shaded?".into(),
        ch,
        Some(json!({"kind": "fraction_bar", "parts": parts, "shaded": shaded})),
        b,
    )
}

fn gen_compare_fractions(rng: &mut ChaCha8Rng) -> Draft {
    // kind: 0 same denominator, 1 same numerator, 2 unlike
    let kind: i64 = rng.gen_range(0..=2);
    let greatest = rng.gen_bool(0.6);
    let mut fr: Vec<(i64, i64)> = Vec::new();
    let mut guard = 0;
    while fr.len() < 4 && guard < 500 {
        guard += 1;
        let f = match kind {
            0 => {
                let d = 12;
                (rng.gen_range(1..d), d)
            }
            1 => (3, rng.gen_range(4..=12)),
            _ => {
                let d = rng.gen_range(2..=12);
                (rng.gen_range(1..d), d)
            }
        };
        let v = f.0 as f64 / f.1 as f64;
        if fr.iter().all(|g| ((g.0 as f64 / g.1 as f64) - v).abs() > 1e-9) {
            fr.push(f);
        }
    }
    while fr.len() < 4 {
        let k = fr.len() as i64;
        fr.push((1, 20 + k));
    }
    fr.sort_by(|a, b| (a.0 * b.1).cmp(&(b.0 * a.1)).then(a.1.cmp(&b.1)));
    let target = if greatest { fr[3] } else { fr[0] };
    let max_den = fr.iter().map(|f| f.1).max().unwrap_or(2) as f64;
    let b = 0.2 + 0.6 * f64::from(kind == 2) + 0.3 * f64::from(kind == 1) + 0.05 * max_den + 0.2 * f64::from(!greatest);
    let ans = format!("{}/{}", target.0, target.1);
    let ds: Vec<String> = fr.iter().filter(|f| **f != target).map(|f| format!("{}/{}", f.0, f.1)).collect();
    let fb = |i: usize| format!("1/{}", 30 + i);
    let ch = finish(rng, ans, ds, &fb);
    let mut pairs: Vec<Vec<i64>> = fr.iter().map(|f| vec![f.0, f.1]).collect();
    pairs.sort();
    draft(
        json!({"fractions": pairs, "ask": if greatest { "greatest" } else { "least" }}),
        format!("Which fraction is the {}?", if greatest { "greatest" } else { "least" }),
        ch,
        None,
        b,
    )
}

// ------------------------------------------------------------------ measurement

fn gen_convert(rng: &mut ChaCha8Rng) -> Draft {
    let units: [(&str, &str, i64); 9] = [
        ("meters", "centimeters", 100),
        ("centimeters", "millimeters", 10),
        ("kilometers", "meters", 1000),
        ("feet", "inches", 12),
        ("yards", "feet", 3),
        ("hours", "minutes", 60),
        ("minutes", "seconds", 60),
        ("kilograms", "grams", 1000),
        ("liters", "milliliters", 1000),
    ];
    let (from, to, f) = units[rng.gen_range(0..units.len())];
    let half = f % 2 == 0 && rng.gen_bool(0.3);
    let v: i64 = rng.gen_range(2..=9);
    let ans = v * f + if half { f / 2 } else { 0 };
    let shown = if half { format!("{v}.5") } else { v.to_string() };
    let pow10 = matches!(f, 10 | 100 | 1000);
    let b = -1.4 + 0.35 * f64::from(!pow10) + 0.25 * (f as f64).log10() + 0.05 * v as f64 + 0.8 * f64::from(half);
    let ch = int_choices(rng, ans, &[ans / 10, ans * 10, v + f, v * f * 10 / 12]);
    draft(
        json!({"from": from, "to": to, "value": shown}),
        format!("How many {to} are in {shown} {from}?"),
        ch,
        None,
        b,
    )
}

fn clock(mins: i64) -> String {
    let h = (mins / 60) % 12;
    let h = if h == 0 { 12 } else { h };
    format!("{}:{:02}", h, mins % 60)
}

fn gen_elapsed(rng: &mut ChaCha8Rng) -> Draft {
    let start = 7 * 60 + 5 * rng.gen_range(0..96i64); // 7:00 .. 14:55
    let dur = 5 * rng.gen_range(2..=30i64); // 10 .. 150 minutes
    let end = start + dur;
    let crosses = start / 60 != end / 60;
    let b = -1.6 + 0.012 * dur as f64 + 0.5 * f64::from(crosses) + 0.3 * f64::from(dur > 60);
    let naive = (end / 60 * 100 + end % 60) - (start / 60 * 100 + start % 60);
    let ch = int_choices(rng, dur, &[naive, dur + 10, dur - 10, dur + 60]);
    draft(
        json!({"start": start, "duration": dur}),
        format!("A lesson starts at {} and ends at {}. How many minutes long is it?", clock(start), clock(end)),
        ch,
        None,
        b,
    )
}

fn gen_area_perimeter(rng: &mut ChaCha8Rng) -> Draft {
    let w: i64 = rng.gen_range(2..=15);
    let h: i64 = rng.gen_range(2..=15);
    let ask = ["area", "perimeter", "side"][rng.gen_range(0..3)];
    let big = w.max(h) as f64;
    let b = -0.6 + 0.06 * big + 0.4 * f64::from(ask == "perimeter") + 0.9 * f64::from(ask == "side");
    let (stem, ans, cands) = match ask {
        "area" => (
            format!("A rectangle is {w} cm long and {h} cm wide. What is its area in square centimeters?"),
            w * h,
            vec![2 * (w + h), w + h, w * h + w, w * h - h],
        ),
        "perimeter" => (
            format!("A rectangle is {w} cm long and {h} cm wide. What is its perimeter in centimeters?"),
            2 * (w + h),
            vec![w * h, w + h, 2 * w + h, 2 * (w + h) + 2],
        ),
        _ => (
            format!("A rectangle has an area of {} square centimeters. One side is {w} cm. How long is the other side?", w * h),
            h,
            vec![w * h - w, h + 1, h - 1, w],
        ),
    };
    let ch = int_choices(rng, ans, &cands);
    draft(json!({"w": w, "h": h, "ask": ask}), stem, ch, None, b)
}

// ------------------------------------------------------------------ ratio

fn gen_unit_rate(rng: &mut ChaCha8Rng) -> Draft {
    let things = ["notebooks", "pencils", "stickers", "tickets", "bags of rice"];
    let t = things[rng.gen_range(0..things.len())];
    let unit: i64 = rng.gen_range(1..=9);
    let n1: i64 = rng.gen_range(2..=6);
    let mut n2: i64 = rng.gen_range(2..=12);
    if n2 == n1 {
        n2 += 1;
    }
    let ans = unit * n2;
    let b = 0.3 + 0.1 * unit as f64 + 0.04 * n2 as f64 + 0.4 * f64::from(n2 % n1 != 0);
    let ch = int_choices(rng, ans, &[unit * n1 + (n2 - n1), unit, n2 * n1, ans + unit]);
    draft(
        json!({"unit": unit, "n1": n1, "n2": n2, "thing": t}),
        format!("{n1} {t} cost ${}. How many dollars do {n2} {t} cost?", unit * n1),
        ch,
        None,
        b,
    )
}

fn gen_ratio_table(rng: &mut ChaCha8Rng) -> Draft {
    let a: i64 = rng.gen_range(2..=9);
    let mut c: i64 = rng.gen_range(2..=9);
    if c == a {
        c = if a < 9 { a + 1 } else { 2 };
    }
    let k: i64 = rng.gen_range(2..=8);
    let ans = c * k;
    let b = 0.6 + 0.08 * (a + c) as f64 + 0.06 * k as f64;
    let ch = int_choices(rng, ans, &[a * k + (c - a), a * k, ans + c, ans - c]);
    draft(
        json!({"a": a, "b": c, "k": k}),
        format!("For every {a} red beads there are {c} blue beads. If there are {} red beads, how many blue beads are there?", a * k),
        ch,
        None,
        b,
    )
}

fn gen_percent(rng: &mut ChaCha8Rng) -> Draft {
    let ps = [10i64, 20, 25, 50, 75, 5, 15, 30, 40, 60, 80];
    let p = ps[rng.gen_range(0..ps.len())];
    // n so that p% of n is an integer
    let unit = 100 / gcd(p, 100);
    let n = unit * rng.gen_range(1..=(200 / unit).max(1));
    let ans = p * n / 100;
    let easy = matches!(p, 10 | 25 | 50);
    let b = 0.8 + 0.4 * f64::from(!easy) + 0.01 * n.min(200) as f64 + 0.3 * f64::from(p > 50);
    let ch = int_choices(rng, ans, &[n - ans, ans * 10, p + n / 10, ans + p / 5]);
    draft(json!({"p": p, "n": n}), format!("What is {p}% of {}?", num(n)), ch, None, b)
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a.abs().max(1)
    } else {
        gcd(b, a % b)
    }
}

pub static TEMPLATES: [Template; 15] = [
    Template { id: "ten-frame-count", code_prefix: "TF", name: "Ten-frame count", domain: Domain::NumberSense, grade_min: 0, grade_max: 1,
        description: "Count dots in one or two ten-frames, or find how many more make 10 or 20.",
        difficulty_model: "b = -3.0 + 0.09·filled + 0.5·[ask = make]", weight: 40, gen: gen_ten_frame },
    Template { id: "place-value", code_prefix: "PV", name: "Place value", domain: Domain::NumberSense, grade_min: 1, grade_max: 4,
        description: "Name the value of one digit in a 2- to 5-digit whole number.",
        difficulty_model: "b = -2.2 + 0.55·(digits − 2) + 0.25·position", weight: 70, gen: gen_place_value },
    Template { id: "number-line", code_prefix: "NL", name: "Number line", domain: Domain::NumberSense, grade_min: 0, grade_max: 4,
        description: "Read the marked point on a number line from 0 to 10, 20, 50, 100 or 1000.",
        difficulty_model: "b = -2.4 + 0.9·log10(max / 10) + 0.8·[between ticks]", weight: 60, gen: gen_number_line },
    Template { id: "add-subtract", code_prefix: "AS", name: "Add and subtract", domain: Domain::Operations, grade_min: 1, grade_max: 4,
        description: "Add or subtract whole numbers with 1 to 4 digits, with or without regrouping.",
        difficulty_model: "b = -2.6 + 0.75·(digits − 1) + 0.6·[regroup] + 0.3·[subtract]", weight: 80, gen: gen_add_sub },
    Template { id: "multiply-divide", code_prefix: "MD", name: "Multiply and divide", domain: Domain::Operations, grade_min: 3, grade_max: 6,
        description: "Multiplication facts, 2-digit by 1-digit and 2-digit by 2-digit products, and the matching divisions.",
        difficulty_model: "b = -1.2 + 0.1·min(max(x, y), 12) + 0.9·level + 0.4·[divide]", weight: 70, gen: gen_mul_div },
    Template { id: "fraction-of-set", code_prefix: "FS", name: "Fraction of a set", domain: Domain::Fractions, grade_min: 3, grade_max: 5,
        description: "Find a unit or non-unit fraction of a small whole number set.",
        difficulty_model: "b = -0.6 + 0.35·(denominator − 2) + 0.4·[numerator > 1] + 0.02·whole", weight: 60, gen: gen_fraction_of_set },
    Template { id: "fraction-bar", code_prefix: "FB", name: "Shaded fraction bar", domain: Domain::Fractions, grade_min: 1, grade_max: 4,
        description: "Name the fraction of a bar that is shaded.",
        difficulty_model: "b = -1.6 + 0.12·parts + 0.25·[shaded > 1]", weight: 60, gen: gen_fraction_bar },
    Template { id: "compare-fractions", code_prefix: "CF", name: "Compare fractions", domain: Domain::Fractions, grade_min: 3, grade_max: 6,
        description: "Pick the greatest or least of four fractions with like denominators, like numerators or unlike parts.",
        difficulty_model: "b = 0.2 + 0.6·[unlike] + 0.3·[same numerator] + 0.05·max denominator + 0.2·[least]", weight: 50, gen: gen_compare_fractions },
    Template { id: "unit-conversion", code_prefix: "UC", name: "Unit conversion", domain: Domain::Measurement, grade_min: 2, grade_max: 5,
        description: "Convert lengths, masses, volumes and times from a larger to a smaller unit.",
        difficulty_model: "b = -1.4 + 0.35·[factor not a power of 10] + 0.25·log10(factor) + 0.05·value + 0.8·[half unit]", weight: 55, gen: gen_convert },
    Template { id: "elapsed-time", code_prefix: "ET", name: "Elapsed time", domain: Domain::Measurement, grade_min: 2, grade_max: 5,
        description: "Find how many minutes pass between two clock times.",
        difficulty_model: "b = -1.6 + 0.012·minutes + 0.5·[crosses the hour] + 0.3·[over 60 minutes]", weight: 60, gen: gen_elapsed },
    Template { id: "area-perimeter", code_prefix: "AP", name: "Area and perimeter", domain: Domain::Measurement, grade_min: 3, grade_max: 6,
        description: "Area or perimeter of a rectangle, or a missing side from the area.",
        difficulty_model: "b = -0.6 + 0.06·longer side + 0.4·[perimeter] + 0.9·[missing side]", weight: 55, gen: gen_area_perimeter },
    Template { id: "recipe-scale", code_prefix: "RS", name: "Scale a recipe", domain: Domain::Ratio, grade_min: 2, grade_max: 5,
        description: "Scale an amount for one batch up to several batches.",
        difficulty_model: "b = -1.0 + 0.1·amount per batch + 0.12·batches", weight: 45, gen: gen_recipe },
    Template { id: "unit-rate", code_prefix: "UR", name: "Unit rate", domain: Domain::Ratio, grade_min: 4, grade_max: 6,
        description: "Use a price for a few items to find the price for a different number.",
        difficulty_model: "b = 0.3 + 0.1·unit price + 0.04·n2 + 0.4·[n2 not a multiple of n1]", weight: 45, gen: gen_unit_rate },
    Template { id: "ratio-table", code_prefix: "RT", name: "Ratio table", domain: Domain::Ratio, grade_min: 5, grade_max: 6,
        description: "Extend a part-to-part ratio to a larger quantity.",
        difficulty_model: "b = 0.6 + 0.08·(a + b) + 0.06·k", weight: 40, gen: gen_ratio_table },
    Template { id: "percent-of", code_prefix: "PC", name: "Percent of a number", domain: Domain::Ratio, grade_min: 5, grade_max: 6,
        description: "Find a whole-number percent of a whole number.",
        difficulty_model: "b = 0.8 + 0.4·[percent not 10, 25 or 50] + 0.01·min(n, 200) + 0.3·[percent > 50]", weight: 40, gen: gen_percent },
];

/// A fully generated item (seed and tests).
#[derive(Debug, Clone)]
pub struct GeneratedItem {
    pub id: uuid::Uuid,
    pub template_id: &'static str,
    /// The code the seed assigns (prefix-0001 in bank order).
    pub code_hint: String,
    pub draft: Draft,
    pub domain: Domain,
    pub grade_min: i16,
    pub grade_max: i16,
    pub b: f64,
    pub answer_index: i16,
}

/// Draw up to `count` drafts with distinct params (excluding `existing`).
pub fn draw_distinct(t: &Template, rng: &mut ChaCha8Rng, count: usize, existing: &std::collections::HashSet<String>) -> Vec<Draft> {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut attempts = 0;
    while out.len() < count && attempts < count * 40 + 200 {
        attempts += 1;
        let d = (t.gen)(rng);
        let key = d.params.to_string();
        if existing.contains(&key) || !seen.insert(key) {
            continue;
        }
        out.push(d);
    }
    out
}

/// Generate a bank of about `target` items across all templates (weights).
pub fn generate_bank(rng: &mut ChaCha8Rng, target: usize) -> Vec<GeneratedItem> {
    let total_w: u32 = TEMPLATES.iter().map(|t| t.weight).sum();
    let mut out = Vec::new();
    let mut code = 0usize;
    let empty = std::collections::HashSet::new();
    for t in TEMPLATES.iter() {
        let quota = (target as u64 * t.weight as u64 / total_w as u64) as usize;
        for d in draw_distinct(t, rng, quota, &empty) {
            code += 1;
            let mut bytes = [0u8; 16];
            rng.fill(&mut bytes);
            let id = uuid::Builder::from_random_bytes(bytes).into_uuid();
            let (gmin, gmax) = t.band_for(d.b);
            out.push(GeneratedItem {
                id,
                template_id: t.id,
                code_hint: format!("{}-{:04}", t.code_prefix, code),
                domain: t.domain,
                grade_min: gmin,
                grade_max: gmax,
                b: d.b,
                answer_index: d.answer_index,
                draft: d,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn templates_are_valid() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        let mut prefixes = std::collections::HashSet::new();
        for t in TEMPLATES.iter() {
            assert!(prefixes.insert(t.code_prefix));
            assert!(t.grade_min <= t.grade_max && t.grade_max <= 6);
            for _ in 0..200 {
                let d = (t.gen)(&mut rng);
                let uniq: std::collections::HashSet<&String> = d.choices.iter().collect();
                assert_eq!(uniq.len(), 4, "{} {:?}", t.id, d.choices);
                assert!((0..4).contains(&d.answer_index));
                assert!(d.b >= -3.5 && d.b <= 3.5);
                assert!(!d.stem.is_empty());
                let (lo, hi) = t.band_for(d.b);
                assert!(lo >= t.grade_min && hi <= t.grade_max && lo <= hi);
            }
        }
    }

    #[test]
    fn known_answers() {
        let mut rng = ChaCha8Rng::seed_from_u64(11);
        for _ in 0..100 {
            let d = gen_fraction_of_set(&mut rng);
            let n = d.params["numerator"].as_i64().unwrap_or(0);
            let den = d.params["denominator"].as_i64().unwrap_or(1);
            let w = d.params["whole"].as_i64().unwrap_or(0);
            assert_eq!(d.choices[d.answer_index as usize], num(w / den * n));
        }
        assert_eq!(num(12345), "12,345");
        assert_eq!(num(999), "999");
    }

    #[test]
    fn bank_has_spread() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let bank = generate_bank(&mut rng, 800);
        assert!(bank.len() >= 740, "bank {}", bank.len());
        for d in Domain::ALL {
            assert!(bank.iter().filter(|i| i.domain == d).count() > 60);
        }
        let lo = bank.iter().filter(|i| i.b < -1.5).count();
        let hi = bank.iter().filter(|i| i.b > 1.0).count();
        assert!(lo > 50 && hi > 50, "lo {lo} hi {hi}");
    }
}
