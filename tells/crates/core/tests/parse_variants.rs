//! Every generated variant goes through the real parse path (scan + parse_file).

use tells_core::config::Thresholds;
use tells_core::model::{ActionKind, Channel, FileCategory, NoticeCode, SkipReason, SourceKind, ThreadKind, flags};
use tells_core::parse::{Fragment, InputFile, ParseOptions, parse_file, scan};
use tells_core::view::Choices;

fn parse_with(name: &str, bytes: &[u8], choices: &Choices, hint: Option<&str>, t: &Thresholds) -> Fragment {
    let tz = tells_samplegen::ines_tz();
    let opts = ParseOptions { tz: &tz, thresholds: t, choices, owner_hint: hint };
    let mut src = bytes.to_vec();
    let mut input = InputFile { file_id: &format!("f-{name}"), name, sample: true, src: &mut src };
    let mut last = 0u64;
    parse_file(&mut input, &opts, &mut |b| {
        assert!(b >= last || b == 0, "progress went backwards");
        last = last.max(b);
    })
}

/// Like the session: scan every file of the variant first, then parse with the owner hint.
fn variant(v: &str) -> Vec<Fragment> {
    let files = tells_samplegen::variant_files(v);
    assert!(!files.is_empty(), "{v} generated nothing");
    let tz = tells_samplegen::ines_tz();
    let t = Thresholds::default();
    let choices = Choices::default();
    let opts = ParseOptions { tz: &tz, thresholds: &t, choices: &choices, owner_hint: None };
    let mut hint = None;
    for f in &files {
        let mut src = f.bytes.clone();
        let mut input = InputFile { file_id: "scan", name: &f.name, sample: true, src: &mut src };
        let s = scan(&mut input, &opts);
        hint = hint.or(s.owner_name);
    }
    files.iter().map(|f| parse_with(&f.name, &f.bytes, &choices, hint.as_deref(), &t)).collect()
}

fn one(v: &str) -> Fragment {
    let mut f = variant(v);
    assert_eq!(f.len(), 1);
    f.remove(0)
}

fn me_for(f: &Fragment, who: &str) -> Choices {
    let m = &f.model;
    let th = &m.threads[0];
    let person = th.participants.iter().map(|&i| &m.people[i as usize]).find(|p| p.name == who).expect("participant");
    Choices {
        me: vec![tells_core::view::MeChoice {
            thread_key: tells_core::ids::key('t', th.key),
            person_key: Some(tells_core::ids::key('p', person.key)),
        }],
        ..Choices::default()
    }
}

fn reparse(v: &str, choices: &Choices) -> Fragment {
    let f = &tells_samplegen::variant_files(v)[0];
    parse_with(&f.name, &f.bytes, choices, None, &Thresholds::default())
}

fn ms(y: i32, m: u8, d: u8) -> i64 {
    tells_core::time::days_from_civil(y, m, d) * 86_400_000
}

fn count(f: &Fragment, k: ActionKind) -> usize {
    f.model.actions.iter().filter(|a| a.kind == k).count()
}

fn notice(f: &Fragment, c: NoticeCode) -> Option<Option<u32>> {
    f.model.notices.iter().find(|n| n.code == c).map(|n| n.count)
}

#[test]
fn facebook_current() {
    let f = one("fb-current");
    let m = &f.model;
    let e = &m.exports[0];
    assert_eq!((e.source, e.layout, e.owner_name.as_deref()), (SourceKind::Facebook, "current", Some("Ines Duarte")));
    assert!(m.skips.is_empty(), "{:?}", m.skips);
    assert!(m.msgs.len() > 10_000);
    assert!(m.threads.iter().all(|t| t.channel == Channel::Messenger));
    assert_eq!(m.people.iter().filter(|p| p.is_owner).count(), 1);
    // inbox + archived_threads + e2ee_cutover are read; requests/filtered are counted only
    assert!(m.threads.iter().any(|t| t.title == "Lena Fischer"), "archived thread");
    assert!(m.threads.iter().any(|t| t.title == "Zoë Laurent"), "e2ee_cutover thread");
    assert!(!m.threads.iter().any(|t| ["Clara Nunes", "Ruth Adeyemi", "Yuki Sato"].contains(&t.title.as_str()) && t.participants.len() == 2 && m.msgs.iter().filter(|x| m.threads[x.thread as usize].key == t.key).count() < 5));
    assert_eq!(notice(&f, NoticeCode::MessageRequestsSkipped), Some(Some(2)));
    assert_eq!(notice(&f, NoticeCode::FilteredThreadsSkipped), Some(Some(1)));
    // repaired names: accents and a non-Latin script
    for n in ["Zoë Laurent", "Søren Dahl", "Δήμητρα Παπαδοπούλου", "Joaquín Herrera"] {
        if n == "Joaquín Herrera" {
            continue; // WhatsApp only
        }
        assert!(m.people.iter().any(|p| p.name == n), "{n}");
    }
    assert!(m.threads.iter().any(|t| t.kind == ThreadKind::Group && t.title == "Flat 3B"));
    for k in [ActionKind::Post, ActionKind::Comment, ActionKind::Like, ActionKind::Reaction, ActionKind::Friend] {
        assert!(count(&f, k) > 0, "{k:?}");
    }
    assert!(m.targets.iter().any(|t| t == "Lisbon Trail Runners"));
    assert!(m.targets.iter().any(|t| t == "Clay and Kiln Studio"));
    assert_eq!(m.inferences.len(), 13); // 7 interests + 6 advertisers
    assert!(m.inferences.iter().any(|i| i.label == "Running"));
    assert!(!m.inferences.iter().any(|i| i.label.contains("eramic")));
    assert!(m.msgs.iter().all(|x| x.ts > ms(2018, 12, 1) && x.ts < ms(2026, 12, 2)));
    assert_eq!(f.msg_hashes.len(), m.msgs.len());
    assert!(m.files.media_ignored > 0 && m.files.not_used >= 5);
}

#[test]
fn facebook_legacy_and_split() {
    let legacy = one("fb-legacy");
    let e = &legacy.model.exports[0];
    assert_eq!((e.layout, e.owner_name.as_deref()), ("legacy", Some("Ines Duarte")));
    assert!(legacy.model.msgs.iter().all(|x| x.ts < ms(2022, 6, 1)));
    assert!(legacy.model.msgs.len() > 5000 && count(&legacy, ActionKind::Like) > 0);
    assert_eq!(legacy.model.inferences.len(), 13);

    let current = one("fb-current");
    let split = variant("fb-split");
    assert_eq!(split.len(), 2);
    let total: usize = split.iter().map(|f| f.model.msgs.len()).sum();
    assert_eq!(total, current.model.msgs.len());
    // part 2 has no profile but learns the owner from the hint
    assert!(split.iter().all(|f| f.model.exports[0].owner_name.as_deref() == Some("Ines Duarte")));
    assert_eq!(split[0].scan.stem, split[1].scan.stem);
    // same thread split across parts keeps one key
    let keys = |f: &Fragment| f.model.threads.iter().map(|t| t.key).collect::<Vec<_>>();
    assert!(keys(&split[0]).iter().any(|k| keys(&split[1]).contains(k)));
}

#[test]
fn dedupe_overlapping_exports() {
    use tells_core::parse::dedupe::keep_masks;
    let current = one("fb-current");
    let legacy = one("fb-legacy");
    let split = variant("fb-split");
    let n = current.model.msgs.len();
    let kept = |lists: &[&[u64]]| keep_masks(lists).iter().flatten().filter(|k| **k).count();
    assert_eq!(kept(&[&current.msg_hashes, &legacy.msg_hashes]), n, "legacy is a subset");
    assert_eq!(kept(&[&legacy.msg_hashes, &current.msg_hashes]), n, "order does not matter");
    assert_eq!(kept(&[&current.msg_hashes, &split[0].msg_hashes, &split[1].msg_hashes]), n);
    assert_eq!(kept(&[&current.msg_hashes, &current.msg_hashes]), n);
}

#[test]
fn encrypted_messenger() {
    let f = one("fb-e2ee");
    let m = &f.model;
    assert_eq!(m.exports[0].source, SourceKind::MessengerE2ee);
    assert_eq!(m.exports[0].owner_name.as_deref(), Some("Ines Duarte"));
    assert!(m.threads.iter().all(|t| t.channel == Channel::MessengerE2ee && t.kind == ThreadKind::OneToOne));
    let alex = m.people.iter().find(|p| p.name == "Alex Rivera").expect("alex");
    // same app as Facebook Messenger: same person key, no prompt needed
    let fb = one("fb-current");
    assert!(fb.model.people.iter().any(|p| p.key == alex.key));
    assert!(m.msgs.iter().all(|x| x.ts >= ms(2023, 1, 1) && x.ts < ms(2026, 12, 2)));
    assert!(m.msgs.iter().any(|x| x.flags & flags::FROM_OWNER != 0));
}

#[test]
fn instagram_variants() {
    let older = one("ig-older");
    let y26 = one("ig-2026");
    let pt = one("ig-translated");
    for f in [&older, &y26, &pt] {
        let m = &f.model;
        assert_eq!(m.exports[0].source, SourceKind::Instagram);
        assert_eq!(m.exports[0].owner_name.as_deref(), Some("Ines Duarte"));
        assert!(m.skips.is_empty(), "{:?}", m.skips);
        assert!(m.threads.iter().all(|t| t.channel == Channel::Instagram));
        assert!(m.threads.iter().any(|t| t.title == "Theo Lindqvist"));
        for k in [ActionKind::Like, ActionKind::Comment, ActionKind::Post, ActionKind::Follow, ActionKind::Follower] {
            assert!(count(f, k) > 0, "{k:?}");
        }
    }
    assert_eq!(older.model.exports[0].layout, "legacy");
    assert!(older.model.msgs.iter().all(|x| x.ts < ms(2025, 6, 1)));
    // 2026 following.json: username only in title
    assert!(y26.model.targets.iter().any(|t| t == "clay.kiln.studio"));
    // translated labels give exactly the same records via the structural fallback
    let recs = |f: &Fragment| {
        let mut v: Vec<(ActionKind, i64, Option<String>)> =
            f.model.actions.iter().map(|a| (a.kind, a.ts, a.target.map(|t| f.model.targets[t as usize].clone()))).collect();
        v.sort();
        v
    };
    let (a, b) = (recs(&y26), recs(&pt));
    let only_a: Vec<_> = a.iter().filter(|x| !b.contains(x)).take(3).collect();
    let only_b: Vec<_> = b.iter().filter(|x| !a.contains(x)).take(3).collect();
    assert_eq!(a, b, "only 2026: {only_a:?} only pt: {only_b:?}");
    let infs = |f: &Fragment| f.model.inferences.iter().map(|i| (i.kind, i.label.clone())).collect::<Vec<_>>();
    assert_eq!(infs(&y26), infs(&pt));
    assert!(infs(&y26).iter().any(|(_, l)| l == "Running"));
    // views cover only the last ~90 days
    let views: Vec<i64> =
        y26.model.actions.iter().filter(|a| matches!(a.kind, ActionKind::PostView | ActionKind::VideoView | ActionKind::AdView)).map(|a| a.ts).collect();
    assert!(!views.is_empty() && views.iter().all(|&t| t >= ms(2026, 9, 1)));
    assert!(count(&y26, ActionKind::StoryLike) > 0);
    // followers are counted, never named
    assert!(y26.model.actions.iter().filter(|a| a.kind == ActionKind::Follower).all(|a| a.target.is_none()));
}

#[test]
fn whatsapp_variants() {
    let cases = [
        ("wa-android-12h-mdy", "android_12h", "Alex Rivera", ThreadKind::OneToOne),
        ("wa-android-24h-dmy", "android_24h", "Joaquín Herrera", ThreadKind::OneToOne),
        ("wa-iphone", "iphone", "Jo Nakamura", ThreadKind::OneToOne),
        ("wa-group", "iphone", "Saturday Long Run", ThreadKind::Group),
    ];
    for (v, layout, title, kind) in cases {
        let f = one(v);
        let m = &f.model;
        assert_eq!(m.exports[0].source, SourceKind::Whatsapp, "{v}");
        assert_eq!(m.exports[0].layout, layout, "{v}");
        assert_eq!(m.exports[0].owner_name, None, "{v}: WhatsApp has no owner");
        assert_eq!(m.threads.len(), 1);
        assert_eq!((m.threads[0].title.as_str(), m.threads[0].kind), (title, kind), "{v}");
        assert_eq!(m.threads[0].me, None);
        assert!(m.msgs.len() > 50, "{v}");
        assert!(m.msgs.iter().all(|x| x.flags & flags::FROM_OWNER == 0));
        assert!(m.vocabulary.counts.is_empty(), "{v}: no owner, no vocabulary");
        assert!(m.msgs.iter().any(|x| x.flags & flags::MEDIA != 0), "{v}: media markers");
        assert!(notice(&f, NoticeCode::WhatsappMayBeCut).is_some());
        assert_eq!(notice(&f, NoticeCode::AndroidMinutePrecision).is_some(), layout != "iphone", "{v}");
        assert_eq!(m.threads[0].covered_until, m.msgs.iter().map(|x| x.ts).max().unwrap_or(0));
        // "Which one is you?" answered -> owner flags + vocabulary
        let choices = me_for(&f, "Ines Duarte");
        let g = reparse(v, &choices);
        assert!(g.model.threads[0].me.is_some());
        let own = g.model.msgs.iter().filter(|x| x.flags & flags::FROM_OWNER != 0).count();
        assert!(own > 10 && own < g.model.msgs.len(), "{v}");
        assert!(!g.model.vocabulary.counts.is_empty());
    }
    // Jo's export ends 2022-09-14 (the trap)
    let jo = one("wa-iphone");
    let last = jo.model.msgs.iter().map(|x| x.ts).max().unwrap_or(0);
    assert!(last >= ms(2022, 9, 14) && last < ms(2022, 9, 15));
    // the group's unsaved number is never stored
    let grp = one("wa-group");
    assert_eq!(grp.model.people.len(), 5);
    assert!(grp.model.people.iter().any(|p| p.name == "Unsaved number 1"));
    assert!(!format!("{:?}", grp.model).contains("900 000"));
    // Alex Android: edited and deleted markers
    let alex = one("wa-android-12h-mdy");
    assert!(alex.model.msgs.iter().any(|x| x.flags & flags::EDITED != 0));
    assert!(alex.model.msgs.iter().any(|x| x.flags & flags::UNSENT != 0));
    assert_eq!(notice(&alex, NoticeCode::UnrecognizedWhatsappLines), Some(Some(1)));
}

#[test]
fn whatsapp_ambiguous_dates() {
    let f = one("wa-ambiguous");
    assert!(f.model.msgs.is_empty(), "nothing is dated until the user picks an order");
    assert_eq!(f.model.ambiguous.len(), 1);
    let a = &f.model.ambiguous[0];
    assert_eq!(a.answer, None);
    assert!(!a.examples.is_empty() && a.examples.len() <= 3);
    assert!(a.examples.iter().all(|e| e.len() <= 10 && e.chars().all(|c| c.is_ascii_digit() || c == '/')));
    assert_eq!(f.model.threads.len(), 1, "the thread still exists for the prompt label");
    let pick = |o| Choices {
        date_order: vec![tells_core::view::DateOrderChoice { file_id: a.file_id.clone(), order: o }],
        ..Choices::default()
    };
    let dmy = reparse("wa-ambiguous", &pick(tells_core::view::DateOrder::Dmy));
    let mdy = reparse("wa-ambiguous", &pick(tells_core::view::DateOrder::Mdy));
    assert!(!dmy.model.msgs.is_empty() && dmy.model.msgs.len() == mdy.model.msgs.len());
    assert_eq!(dmy.model.ambiguous[0].answer, Some(tells_core::view::DateOrder::Dmy));
    assert!(dmy.model.msgs.iter().all(|x| x.ts >= ms(2021, 1, 1) && x.ts < ms(2023, 1, 1)));
    assert_ne!(dmy.model.msgs[0].ts, mdy.model.msgs[0].ts);
}

#[test]
fn damaged_inputs() {
    let html = one("bad-html");
    assert_eq!(html.model.skips[0].reason, SkipReason::HtmlExport);
    assert!(notice(&html, NoticeCode::HtmlExport).is_some());
    assert!(html.model.msgs.is_empty());

    let tr = one("bad-truncated-json");
    assert_eq!(tr.model.skips.len(), 1);
    let s = &tr.model.skips[0];
    assert_eq!((s.reason, s.category), (SkipReason::TruncatedJson, FileCategory::Messages));
    assert_eq!(s.path.as_deref(), Some("your_facebook_activity/messages/inbox/<thread>/message_1.json"));
    assert!(tr.model.threads.iter().any(|t| t.title == "Sam Kowalski"), "the rest still loads");

    let empty = one("bad-empty");
    assert_eq!(empty.model.skips[0].reason, SkipReason::Empty);
    let wrong = one("bad-wrong-type");
    assert_eq!(wrong.model.skips[0].reason, SkipReason::UnknownType);
    for f in [&html, &empty, &wrong] {
        assert!(f.model.exports.is_empty());
    }
}

#[test]
fn oversize_entry_is_refused_and_the_rest_loads() {
    let files = tells_samplegen::variant_files("bad-oversize");
    let file = &files[0];
    let f = parse_with(&file.name, &file.bytes, &Choices::default(), None, &Thresholds::default());
    assert!(file.bytes.len() < 400_000, "small on disk: {}", file.bytes.len());
    let s = &f.model.skips;
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].reason, s[0].category), (SkipReason::TooLarge, FileCategory::Likes));
    assert!(count(&f, ActionKind::Follow) > 0);
    // lower cap: inflating stops at the cap (sizes in headers are not trusted)
    let t = Thresholds { max_json_entry_bytes: 2_000, ..Thresholds::default() };
    let g = parse_with(&file.name, &file.bytes, &Choices::default(), None, &t);
    assert!(g.model.skips.iter().all(|s| s.reason == SkipReason::TooLarge));
}

/// Scaling smoke check (ignored by default): `TELLS_SCALE=200000 cargo test --release -p
/// tells-core --test parse_variants -- --ignored --nocapture`. The analysis lane owns the
/// 1M measurement; this only shows parse time grows linearly.
#[test]
#[ignore]
fn parse_scale_files() {
    let n: u64 = std::env::var("TELLS_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(100_000);
    for f in tells_samplegen::scale_files(n) {
        let t0 = std::time::Instant::now();
        let frag = parse_with(&f.name, &f.bytes, &Choices::default(), None, &Thresholds::default());
        eprintln!("{}: {} msgs in {:?}", f.name, frag.model.msgs.len(), t0.elapsed());
        assert!(frag.model.msgs.len() as u64 >= n - 100);
    }
}
