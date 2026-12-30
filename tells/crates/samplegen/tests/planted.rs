//! Raw checks on the generated world: each planted pattern is present in the events with the
//! margins model.md asks for. (The analysis lane's patterns.rs checks what the metrics find.)

use tells_samplegen::world::{self, Ch, Ev, World};

const GAP_MS: i64 = 6 * 3600 * 1000;

fn thread(w: &World, ch: Ch, title: &str) -> usize {
    w.threads.iter().position(|t| t.ch == ch && t.title == title).expect(title)
}

fn msgs(w: &World, t: usize) -> Vec<&Ev> {
    w.msgs.iter().filter(|e| e.thread == t).collect()
}

/// (conversations, started by owner)
fn initiation(m: &[&Ev]) -> (usize, usize) {
    let (mut n, mut own) = (0, 0);
    let mut prev = i64::MIN / 2;
    for e in m {
        if e.ts - prev > GAP_MS {
            n += 1;
            own += usize::from(e.sender == 0);
        }
        prev = e.ts;
    }
    (n, own)
}

/// Median reply seconds (owner replying, other replying) and counts.
fn replies(m: &[&Ev]) -> ((i64, usize), (i64, usize)) {
    let (mut mine, mut theirs) = (Vec::new(), Vec::new());
    for w in m.windows(2) {
        let gap = w[1].ts - w[0].ts;
        if w[1].sender != w[0].sender && gap <= GAP_MS {
            if w[1].sender == 0 { mine.push(gap / 1000) } else { theirs.push(gap / 1000) }
        }
    }
    let med = |v: &mut Vec<i64>| {
        v.sort_unstable();
        (v.get((v.len().max(1) - 1) / 2).copied().unwrap_or(0), v.len())
    };
    (med(&mut mine), med(&mut theirs))
}

fn month(e: &Ev) -> (i32, u8) {
    let (y, m, _) = tells_core::time::civil_from_days(e.local_s.div_euclid(86_400));
    (y, m)
}

#[test]
fn planted_patterns_are_in_the_events() {
    let w = world::build();
    // Maya: Ines starts ~70%
    let maya = msgs(&w, thread(&w, Ch::Messenger, "Maya Okafor"));
    let (n, own) = initiation(&maya);
    let share = own * 1000 / n;
    assert!(n >= 200 && (650..=750).contains(&share), "maya n={n} share={share}");
    // Theo: Ines ~4 min, Theo ~45 min
    let theo = msgs(&w, thread(&w, Ch::Instagram, "Theo Lindqvist"));
    let ((me_med, me_n), (th_med, th_n)) = replies(&theo);
    assert!((180..=300).contains(&me_med) && (2100..=3300).contains(&th_med), "theo {me_med} {th_med}");
    assert!(me_n >= 250 && th_n >= 250, "theo replies {me_n} {th_n}");
    // Sam (control): balanced, ~13-14 min both ways, steady ~30/month
    let sam = msgs(&w, thread(&w, Ch::Messenger, "Sam Kowalski"));
    let (n, own) = initiation(&sam);
    assert!((430..=570).contains(&(own * 1000 / n)), "sam share {}", own * 1000 / n);
    let ((a, _), (b, _)) = replies(&sam);
    assert!((700..=950).contains(&a) && (700..=950).contains(&b), "sam replies {a} {b}");
    let per_year = |m: &[&Ev], y: i32| m.iter().filter(|e| month(e).0 == y).count();
    for y in 2019..=2025 {
        let c = per_year(&sam, y);
        assert!((250..=480).contains(&c), "sam {y}: {c}");
    }
    let maya_total = maya.len();
    assert!(sam.len() < maya_total, "Sam has lower volume than Maya");
    // Priya: nothing from 2024-03 on; Facebook (any Messenger thread) continues to 2026-11
    let priya = msgs(&w, thread(&w, Ch::Messenger, "Priya Raman"));
    assert!(priya.iter().all(|e| month(e) < (2024, 3)));
    assert!(priya.iter().filter(|e| month(e) >= (2022, 1) && month(e) < (2023, 1)).count() >= 12 * 10);
    assert!(w.msgs.iter().any(|e| w.threads[e.thread].ch == Ch::Messenger && month(e) >= (2026, 11)));
    // Alex: Messenger -> encrypted Messenger (2023-01..06) -> WhatsApp (2023-07..)
    for (ch, from, to) in [(Ch::Messenger, (2019, 1), (2022, 12)), (Ch::E2ee, (2023, 1), (2023, 6)), (Ch::Whatsapp, (2023, 7), (2026, 11))] {
        let m = msgs(&w, thread(&w, ch, "Alex Rivera"));
        assert!(m.iter().all(|e| month(e) >= from && month(e) <= to), "{ch:?}");
        assert!(m.len() > 100);
    }
    // Jo: steady, last message on 2022-09-14
    let jo = msgs(&w, thread(&w, Ch::Whatsapp, "Jo Nakamura"));
    let last = jo.last().map(|e| tells_core::time::civil_from_days(e.local_s.div_euclid(86_400)));
    assert_eq!(last, Some((2022, 9, 14)));
    let (n, own) = initiation(&jo);
    assert!((400..=600).contains(&(own * 1000 / n)));
    // Late night: Jan-Mar 2022 ~30% of owner messages vs ~12% otherwise
    let late = |f: &dyn Fn((i32, u8)) -> bool| {
        let own: Vec<&Ev> = w.msgs.iter().filter(|e| e.sender == 0 && f(month(e))).collect();
        let n = own.iter().filter(|e| matches!(e.local_s.rem_euclid(86_400) / 3600, 23 | 0..=4)).count();
        n * 1000 / own.len()
    };
    let shifted = late(&|m| ((2022, 1)..=(2022, 3)).contains(&m));
    let base = late(&|m| m.0 == 2021);
    assert!((220..=400).contains(&shifted) && (80..=160).contains(&base), "late {shifted} vs {base}");
    // Likes: running pages until Jan 2025, ceramics from Feb 2025
    let tz = tells_samplegen::ines_tz();
    let ym = |ts: i64| {
        let l = tz.local(ts);
        (l.year, l.month)
    };
    let likes = |pages: &[&str]| -> Vec<(i32, u8)> {
        w.acts.iter().filter(|a| pages.contains(&a.target.as_str())).map(|a| ym(a.ts)).collect()
    };
    let run = likes(world::RUNNING_PAGES);
    let cer = likes(world::CERAMICS_PAGES);
    assert!(run.iter().all(|m| *m < (2025, 2)) && run.iter().any(|m| *m >= (2024, 12)));
    assert!(cer.iter().all(|m| *m >= (2025, 2)) && cer.iter().filter(|m| **m >= (2025, 12)).count() >= 10);
    assert!(world::FB_INTERESTS.contains(&"Running") && !world::FB_INTERESTS.iter().any(|i| i.contains("eramic")));
}

#[test]
fn background_people_stay_below_finding_thresholds() {
    let w = world::build();
    let named = ["Maya Okafor", "Theo Lindqvist", "Alex Rivera", "Priya Raman", "Sam Kowalski", "Jo Nakamura", "Rafa Moreno", "Ana Ribeiro"];
    for (i, t) in w.threads.iter().enumerate() {
        if t.group || named.contains(&t.title) || t.folder != "inbox" && t.folder != "archived_threads" && t.folder != "e2ee_cutover" {
            continue;
        }
        let m = msgs(&w, i);
        let (n, _) = initiation(&m);
        assert!(n < 30, "{} has {n} conversations", t.title);
        let months = 95.0;
        assert!((m.len() as f64) / months < 10.0, "{} volume", t.title);
    }
}

#[test]
fn generation_is_deterministic() {
    for v in ["fb-current", "ig-2026", "wa-iphone", "fb-e2ee"] {
        let a = tells_samplegen::variant_files(v);
        let b = tells_samplegen::variant_files(v);
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(&b) {
            assert_eq!((&x.name, &x.bytes), (&y.name, &y.bytes), "{v}");
        }
    }
}

#[test]
fn every_variant_generates_and_demo_is_small() {
    let mut demo_bytes = 0;
    for v in tells_samplegen::VARIANTS.iter().filter(|v| **v != "bad-oversize") {
        let files = tells_samplegen::variant_files(v);
        assert!(!files.is_empty(), "{v}");
        if tells_samplegen::DEMO.contains(v) {
            demo_bytes += files.iter().map(|f| f.bytes.len()).sum::<usize>();
        }
    }
    assert!(demo_bytes < 1_000_000, "demo is {demo_bytes} bytes");
    assert!(tells_samplegen::variant_files("nope").is_empty());
}

#[test]
fn scale_files_have_the_requested_size() {
    let files = tells_samplegen::scale_files(2_000);
    assert_eq!(files.len(), 2);
    assert!(files[0].name.starts_with("facebook-perf-2000"));
}
