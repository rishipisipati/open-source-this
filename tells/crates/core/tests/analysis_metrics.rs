//! Analysis against a small hand-made model with the same planted patterns as the sample
//! (handoff/arch/model.md). Independent of the parsers and samplegen, so a metric bug shows
//! up here and not as a parser mystery. Tolerances are the ones in model.md.

use tells_core::config::Thresholds;
use tells_core::ids::{hash_parts, key};
use tells_core::model::*;
use tells_core::time::{TzTable, days_from_civil};
use tells_core::view::*;
use tells_core::view_build::build_from;

const MIN: i64 = 60_000;
const HOUR: i64 = 3_600_000;
const DAY: i64 = 86_400_000;

fn at(y: i32, m: u8, d: u8, h: i64, mi: i64) -> i64 {
    days_from_civil(y, m, d) * DAY + h * HOUR + mi * MIN
}

/// Deterministic jitter (no RNG dependency): 0..n from a counter.
fn jit(i: u64, n: i64) -> i64 {
    (hash_parts(&[&i.to_le_bytes()]) % n as u64) as i64
}

#[derive(Default)]
struct B {
    m: Model,
    seq: u64,
}

impl B {
    fn export(&mut self, source: SourceKind, first: i64, last: i64) -> u32 {
        let id = format!("f-{}", self.m.exports.len());
        self.m.exports.push(ExportInfo {
            key: hash_parts(&[id.as_bytes()]),
            source,
            layout: "test",
            file_ids: vec![id],
            sample: true,
            owner_name: (source != SourceKind::Whatsapp).then(|| "Ines Duarte".to_owned()),
            first: Some(first),
            last: Some(last),
        });
        (self.m.exports.len() - 1) as u32
    }
    fn person(&mut self, app: App, name: &str, owner: bool) -> u32 {
        self.m.people.push(Person {
            key: hash_parts(&[&[app as u8], name.as_bytes()]),
            app,
            name: name.into(),
            username: None,
            is_owner: owner,
        });
        (self.m.people.len() - 1) as u32
    }
    fn thread(&mut self, ch: Channel, parts: &[u32], export: u32, title: &str, me: Option<u32>) -> u32 {
        let kind = if parts.len() == 2 { ThreadKind::OneToOne } else { ThreadKind::Group };
        let cu = self.m.exports[export as usize].last.unwrap_or(0);
        self.m.threads.push(Thread {
            key: hash_parts(&[&[ch as u8], title.as_bytes()]),
            channel: ch,
            kind,
            title: title.into(),
            participants: parts.to_vec(),
            export,
            covered_until: cu,
            precision: Precision::Seconds,
            me,
        });
        (self.m.threads.len() - 1) as u32
    }
    fn msg(&mut self, ts: i64, thread: u32, sender: u32, owner: bool) {
        self.seq += 1;
        let q = self.seq.is_multiple_of(7);
        self.m.msgs.push(Msg {
            ts,
            thread,
            sender,
            len: 10 + (self.seq % 40) as u16,
            words: 3,
            flags: if owner { flags::FROM_OWNER } else { 0 } | if q { flags::QUESTION } else { 0 },
            emoji: 0,
            reactions: 0,
        });
    }
    fn like(&mut self, ts: i64, target: &str) {
        let t = match self.m.targets.iter().position(|x| x == target) {
            Some(i) => i as u32,
            None => {
                self.m.targets.push(target.into());
                (self.m.targets.len() - 1) as u32
            }
        };
        self.m.actions.push(Action {
            ts,
            kind: ActionKind::Like,
            source: SourceKind::Facebook,
            export: 0,
            target: Some(t),
        });
    }
}

struct Fixture {
    model: Model,
    keys: std::collections::BTreeMap<&'static str, String>,
}

/// Ines (owner) and the planted cast. Times are UTC (tests use the UTC table).
fn fixture() -> Fixture {
    let mut b = B::default();
    let fb = b.export(SourceKind::Facebook, at(2019, 1, 1, 0, 0), at(2026, 12, 1, 0, 0));
    let ig = b.export(SourceKind::Instagram, at(2019, 1, 1, 0, 0), at(2026, 12, 1, 0, 0));
    let wa_jo = b.export(SourceKind::Whatsapp, at(2020, 1, 1, 10, 0), at(2022, 9, 14, 20, 0));
    let wa_alex = b.export(SourceKind::Whatsapp, at(2023, 7, 1, 10, 0), at(2026, 11, 20, 20, 0));
    let e2ee = b.export(SourceKind::MessengerE2ee, at(2023, 1, 1, 0, 0), at(2026, 11, 30, 0, 0));
    let me_fb = b.person(App::Messenger, "Ines Duarte", true);
    let me_ig = b.person(App::Instagram, "ines.duarte", true);
    let me_wa = b.person(App::Whatsapp, "Ines Duarte", false);
    let maya = b.person(App::Messenger, "Maya Okafor", false);
    let theo = b.person(App::Instagram, "Theo Lindqvist", false);
    let sam = b.person(App::Messenger, "Sam Kowalski", false);
    let priya = b.person(App::Messenger, "Priya Raman", false);
    let jo = b.person(App::Whatsapp, "Jo Nakamura", false);
    let alex_fb = b.person(App::Messenger, "Alex Rivera", false);
    let alex_wa = b.person(App::Whatsapp, "Alex Rivera", false);

    // Maya: a conversation every 3 days, Ines starts 7 in 10.
    let t = b.thread(Channel::Messenger, &[me_fb, maya], fb, "Maya Okafor", None);
    let mut day = days_from_civil(2019, 1, 2);
    let mut i = 0u64;
    while day < days_from_civil(2026, 11, 25) {
        let start = day * DAY + 18 * HOUR + jit(i, 60) * MIN;
        let ines_first = i % 10 < 7;
        for k in 0..4 {
            let own = (k % 2 == 0) == ines_first;
            b.msg(start + k * 10 * MIN, t, if own { me_fb } else { maya }, own);
        }
        day += 3;
        i += 1;
    }

    // Theo (Instagram): Ines answers in ~4 min, Theo in ~45 min.
    let t = b.thread(Channel::Instagram, &[me_ig, theo], ig, "Theo Lindqvist", None);
    let mut day = days_from_civil(2020, 3, 2);
    while day < days_from_civil(2026, 11, 28) {
        let mut ts = day * DAY + 12 * HOUR + jit(day as u64, 120) * MIN;
        for k in 0..6 {
            let own = k % 2 == 1;
            b.msg(ts, t, if own { me_ig } else { theo }, own);
            ts += if own {
                45 * MIN + jit(ts as u64, 10) * MIN - 5 * MIN
            } else {
                4 * MIN + jit(ts as u64, 3) * MIN - MIN
            };
        }
        day += 4;
    }

    // Sam (control): 50/50 starts, ~13 min replies both ways, ~30 messages a month.
    let t = b.thread(Channel::Messenger, &[me_fb, sam], fb, "Sam Kowalski", None);
    let mut day = days_from_civil(2019, 2, 1);
    let mut i = 0u64;
    while day < days_from_civil(2026, 11, 28) {
        let start = day * DAY + 10 * HOUR;
        for k in 0..3 {
            let own = (k % 2 == 0) == i.is_multiple_of(2);
            b.msg(start + k * 13 * MIN, t, if own { me_fb } else { sam }, own);
        }
        day += 3;
        i += 1;
    }

    // Priya: ~40/month, fades from 2023-06 to nothing by 2024-03; FB still covers to 2026-12.
    let t = b.thread(Channel::Messenger, &[me_fb, priya], fb, "Priya Raman", None);
    for y in 2019..=2024 {
        for mo in 1..=12u8 {
            let idx = y * 12 + i32::from(mo) - 1;
            let fade_start = 2023 * 12 + 5;
            let n = if idx < fade_start {
                40
            } else {
                let k = idx - fade_start;
                (40 - k * 5).max(0)
            };
            if idx >= 2024 * 12 + 2 {
                continue;
            }
            for j in 0..n {
                let ts = at(y, mo, 1 + (j % 27) as u8, 20, i64::from(j));
                let own = j % 2 == 0;
                b.msg(ts, t, if own { me_fb } else { priya }, own);
            }
        }
    }

    // Jo (trap): steady WhatsApp until that export ends on 2022-09-14.
    let t = b.thread(Channel::Whatsapp, &[me_wa, jo], wa_jo, "Jo Nakamura", Some(me_wa));
    let mut ts = at(2020, 1, 1, 10, 0);
    let mut i = 0;
    while ts < at(2022, 9, 14, 20, 0) {
        let own = i % 2 == 0;
        b.msg(ts, t, if own { me_wa } else { jo }, own);
        ts += 20 * HOUR;
        i += 1;
    }

    // Alex: Messenger to 2022, encrypted Messenger 2023-01..06, WhatsApp from 2023-07.
    let t_fb = b.thread(Channel::Messenger, &[me_fb, alex_fb], fb, "Alex Rivera", None);
    let t_e2 = b.thread(Channel::MessengerE2ee, &[me_fb, alex_fb], e2ee, "Alex Rivera", None);
    let t_wa = b.thread(Channel::Whatsapp, &[me_wa, alex_wa], wa_alex, "Alex Rivera", Some(me_wa));
    let mut ts = at(2019, 1, 3, 9, 0);
    let mut i = 0;
    while ts < at(2026, 11, 20, 9, 0) {
        let thread = if ts < at(2023, 1, 1, 0, 0) {
            t_fb
        } else if ts < at(2023, 7, 1, 0, 0) {
            t_e2
        } else {
            t_wa
        };
        let own = i % 2 == 0;
        let (me, them) = if thread == t_wa { (me_wa, alex_wa) } else { (me_fb, alex_fb) };
        b.msg(ts, thread, if own { me } else { them }, own);
        ts += 17 * HOUR;
        i += 1;
    }

    // Activity for the late-night shift and Meta's guesses: likes every day.
    // Normally 1 of 10 at 01:00; Jan-Mar 2022, 4 of 10.
    let mut day = days_from_civil(2019, 1, 1);
    while day < days_from_civil(2026, 11, 30) {
        let (y, mo, _) = tells_core::time::civil_from_days(day);
        let late = if y == 2022 && mo <= 3 { 4 } else { 1 };
        let target_of = |k: i64| -> &'static str {
            let ceramics = day >= days_from_civil(2025, 2, 1);
            match (ceramics, k % 3) {
                (false, 0) => "Lisbon Trail Runners",
                (false, _) => "Marathon Training Club",
                (true, 0) => "Clay Studio Alfama",
                (true, _) => "Pottery Wheel Weekly",
            }
        };
        for k in 0..10 {
            let h = if k < late { 1 } else { 14 };
            let ts = day * DAY + h * HOUR + k * MIN;
            if k % 5 == 0 {
                b.like(ts, target_of(k));
            } else {
                b.like(ts, "Neighbourhood Notices");
            }
        }
        day += 1;
    }
    b.m.inferences.push(Inference {
        source: SourceKind::Facebook,
        export: 0,
        kind: InferenceKind::Interest,
        label: "Running".into(),
    });
    b.m.inferences.push(Inference {
        source: SourceKind::Facebook,
        export: 0,
        kind: InferenceKind::Interest,
        label: "Accounting software".into(),
    });
    b.m.inferences.push(Inference {
        source: SourceKind::Facebook,
        export: 0,
        kind: InferenceKind::Advertiser,
        label: "Example Shoes".into(),
    });
    let _ = (ig, e2ee);

    let pk = |b: &B, p: u32| key('p', b.m.people[p as usize].key);
    let mut keys = std::collections::BTreeMap::new();
    for (n, p) in [
        ("maya", maya),
        ("theo", theo),
        ("sam", sam),
        ("priya", priya),
        ("jo", jo),
        ("alex_fb", alex_fb),
        ("alex_wa", alex_wa),
    ] {
        keys.insert(n, pk(&b, p));
    }
    let mut model = b.m;
    model.canonicalize();
    Fixture { model, keys }
}

fn view(f: &Fixture, choices: &Choices) -> ViewModel {
    build_from(&f.model, &TzTable::utc(), &Thresholds::default(), choices)
}

fn person<'a>(v: &'a ViewModel, k: &str) -> &'a PersonSummary {
    let people = v.people.data.as_ref().expect("people available");
    people.persons.iter().find(|p| p.person_key == k || p.member_keys.iter().any(|m| m == k)).expect("person present")
}

fn has_finding(v: &ViewModel, kind: FindingKind, k: &str) -> bool {
    v.tells.iter().any(|f| f.kind == kind && f.person_keys.iter().any(|p| p == k))
}

fn plain(f: &Finding) -> String {
    f.sentence
        .iter()
        .map(|s| match s {
            Seg::Text { v } | Seg::Num { v } | Seg::Person { v, .. } => v.clone(),
        })
        .collect()
}

#[test]
fn maya_initiation() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    let p = person(&v, &f.keys["maya"]);
    let share = p.initiation.share.expect("share shown");
    assert!((650..=750).contains(&share), "share {share}");
    assert!(p.initiation.stat.n >= 150);
    assert!(
        has_finding(&v, FindingKind::Initiation, &f.keys["maya"]),
        "{:#?}",
        v.tells.iter().map(plain).collect::<Vec<_>>()
    );
    let s = plain(
        v.tells.iter().find(|x| x.kind == FindingKind::Initiation && x.person_keys[0] == f.keys["maya"]).unwrap(),
    );
    assert!(s.starts_with("You usually text Maya first: 70%"), "{s}");
}

#[test]
fn theo_reply_gap() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    let p = person(&v, &f.keys["theo"]);
    let (you, them) = (p.reply.you.unwrap(), p.reply.them.unwrap());
    assert!((180..=300).contains(&you), "you {you}");
    assert!((2100..=3300).contains(&them), "them {them}");
    assert!(has_finding(&v, FindingKind::ReplyGap, &f.keys["theo"]));
}

#[test]
fn sam_control_has_no_finding() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    let p = person(&v, &f.keys["sam"]);
    let share = p.initiation.share.unwrap();
    assert!((430..=570).contains(&share), "{share}");
    assert_eq!(p.status, PersonStatus::Steady);
    assert!(v.tells.iter().all(|t| !t.person_keys.contains(&f.keys["sam"])));
}

#[test]
fn priya_drifts_with_coverage() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    let p = person(&v, &f.keys["priya"]);
    assert_eq!(p.status, PersonStatus::Drifted);
    let m = p.status_month.clone().unwrap();
    assert!(("2023-10".."2024-04").contains(&m.as_str()), "{m}");
    assert!(has_finding(&v, FindingKind::Drift, &f.keys["priya"]));
}

#[test]
fn jo_trap_is_export_end_not_drift() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    let p = person(&v, &f.keys["jo"]);
    assert_eq!(p.status, PersonStatus::ExportEnded);
    assert!(v.tells.iter().all(|t| !t.person_keys.contains(&f.keys["jo"])));
}

#[test]
fn late_night_shift_found() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    let r = v.rhythm.data.as_ref().unwrap();
    assert_eq!(r.shifts.len(), 1, "{:?}", r.shifts.iter().map(|s| (&s.from, &s.to)).collect::<Vec<_>>());
    let s = &r.shifts[0];
    assert!(("2021-12".."2022-03").contains(&s.from.as_str()), "{}", s.from);
    assert!(("2022-02".."2022-05").contains(&s.to.as_str()), "{}", s.to);
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::LateNightShift));
}

#[test]
fn running_stale_ceramics_unlisted() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    let m = v.meta.data.as_ref().unwrap();
    let running = m.interests.iter().find(|i| i.label == "Running").unwrap();
    assert_eq!(running.status, InterestStatus::Stale);
    let last = running.last_evidence.clone().unwrap();
    assert!(("2024-12".."2025-07").contains(&last.as_str()), "{last}");
    assert!(m.unlisted.iter().any(|u| u.topic == "ceramics"));
    let acct = m.interests.iter().find(|i| i.label == "Accounting software").unwrap();
    assert_eq!(acct.status, InterestStatus::Unbacked);
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::MetaStale));
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::MetaUnlisted));
    let s = plain(v.tells.iter().find(|t| t.kind == FindingKind::MetaStale).unwrap());
    assert_eq!(s, "Meta still lists Running among your interests. Since 2025 you've been liking ceramics.");
}

#[test]
fn alex_moves_only_after_confirming() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    let sug = v
        .matches
        .iter()
        .find(|m| [&m.a, &m.b].contains(&&f.keys["alex_fb"]) && [&m.a, &m.b].contains(&&f.keys["alex_wa"]))
        .expect("suggested");
    assert_eq!(sug.reason, MatchReason::SameName);
    assert_eq!(sug.state, MatchState::Suggested);
    // Unconfirmed: two separate people, and Messenger-Alex's stop is not called a drift.
    assert_ne!(person(&v, &f.keys["alex_fb"]).person_key, person(&v, &f.keys["alex_wa"]).person_key);
    assert!(!has_finding(&v, FindingKind::Drift, &f.keys["alex_fb"]));

    let choices = Choices {
        matches: vec![MatchChoice { a: sug.a.clone(), b: sug.b.clone(), decision: MatchDecision::Confirm }],
        ..Choices::default()
    };
    let v = view(&f, &choices);
    let p = person(&v, &f.keys["alex_wa"]);
    assert_eq!(p.member_keys.len(), 2);
    let w = v.where_you_talk.data.as_ref().unwrap();
    let pc = w.people.iter().find(|x| x.person_key == p.person_key).unwrap();
    let mv: Vec<_> = pc.moves.iter().map(|m| (m.from, m.to, m.month.as_str())).collect();
    assert_eq!(mv.len(), 2, "{mv:?}");
    assert_eq!((mv[0].0, mv[0].1), (Channel::Messenger, Channel::MessengerE2ee));
    assert!(("2023-01".."2023-07").contains(&mv[0].2));
    assert_eq!((mv[1].0, mv[1].1), (Channel::MessengerE2ee, Channel::Whatsapp));
    assert!(("2023-04".."2024-01").contains(&mv[1].2));
    assert!(has_finding(&v, FindingKind::ChannelMove, &p.person_key));
    assert_eq!(p.status, PersonStatus::Steady);
}

#[test]
fn findings_are_ranked_capped_and_described() {
    let f = fixture();
    let v = view(&f, &Choices::default());
    for t in &v.tells {
        eprintln!("{:4} {}", t.strength, plain(t));
    }
    assert!(!v.tells.is_empty() && v.tells.len() <= 8);
    for w in v.tells.windows(2) {
        assert!(w[0].strength >= w[1].strength);
    }
    for t in &v.tells {
        assert!(t.stat.n > 0, "{}", t.id);
        assert!(!t.stat.range.from.is_empty());
        let s = plain(t).to_lowercase();
        for bad in ["healthy", "toxic", "anxious", "distant", "lonely", "addict"] {
            assert!(!s.contains(bad), "{s}");
        }
    }
}

#[test]
fn deterministic_and_order_independent() {
    let f = fixture();
    let a = view(&f, &Choices::default()).to_json();
    let b = view(&f, &Choices::default()).to_json();
    assert_eq!(a, b);
    // Shuffle every vector of the model, canonicalize, and compare.
    let mut m = f.model.clone();
    m.msgs.reverse();
    m.actions.reverse();
    m.inferences.reverse();
    let n = m.people.len() as u32;
    m.people.reverse();
    for t in &mut m.threads {
        for p in &mut t.participants {
            *p = n - 1 - *p;
        }
        t.me = t.me.map(|p| n - 1 - p);
    }
    for x in &mut m.msgs {
        x.sender = n - 1 - x.sender;
    }
    m.canonicalize();
    let c = build_from(&m, &TzTable::utc(), &Thresholds::default(), &Choices::default()).to_json();
    assert_eq!(a, c);
}

#[test]
fn hide_names_removes_every_real_name() {
    let f = fixture();
    let v = view(&f, &Choices { hide_names: true, ..Choices::default() });
    let json = v.to_json();
    for name in [
        "Maya",
        "Okafor",
        "Theo",
        "Lindqvist",
        "Sam",
        "Kowalski",
        "Priya",
        "Raman",
        "Jo Nakamura",
        "Alex",
        "Rivera",
        "Ines",
        "Duarte",
    ] {
        assert!(!json.contains(name), "{name} leaked with hide names on");
    }
    // Stable: the same person gets the same fake name every time.
    let again = view(&f, &Choices { hide_names: true, ..Choices::default() }).to_json();
    assert_eq!(json, again);
    assert_eq!(v.owner.name.as_deref(), Some("You"));
}

#[test]
fn empty_model_gives_empty_view() {
    let v = build_from(&Model::default(), &TzTable::utc(), &Thresholds::default(), &Choices::default());
    assert_eq!(v.state, ViewState::Empty);
    assert!(v.tells.is_empty());
}

/// Exact definitions on a tiny chat: 6 h conversation gap, reply = last message of the other
/// run to the first message of the reply, lower median, >= 20 replies per side.
#[test]
fn conversation_and_reply_definitions() {
    let mut b = B::default();
    let fb = b.export(SourceKind::Facebook, at(2024, 1, 1, 0, 0), at(2024, 12, 31, 0, 0));
    let me = b.person(App::Messenger, "Ines Duarte", true);
    let x = b.person(App::Messenger, "Xavi Test", false);
    let t = b.thread(Channel::Messenger, &[me, x], fb, "Xavi Test", None);
    // 40 conversations, one per day. Xavi starts 30 of them.
    // Each: X, X(+1 min), me(+3 min after X's last), X(+7 min after mine).
    for d in 0..40i64 {
        let s = at(2024, 2, 1, 9, 0) + d * DAY;
        let x_starts = d % 4 != 0;
        let (first, second) = if x_starts { (x, me) } else { (me, x) };
        b.msg(s, t, first, first == me);
        b.msg(s + MIN, t, first, first == me);
        b.msg(s + 4 * MIN, t, second, second == me);
        b.msg(s + 11 * MIN, t, first, first == me);
        // Same chat 5 h 59 min later = same conversation; no new start counted.
        b.msg(s + 11 * MIN + 359 * MIN, t, first, first == me);
    }
    let mut model = b.m;
    model.canonicalize();
    let v = build_from(&model, &TzTable::utc(), &Thresholds::default(), &Choices::default());
    let p = &v.people.data.as_ref().unwrap().persons[0];
    assert_eq!((p.initiation.you, p.initiation.them), (10, 30));
    assert_eq!(p.initiation.share, Some(250));
    // Replies: 30 convs where X starts: me replies after 3 min, X after 7 min; 10 the other way.
    assert_eq!(p.reply.n_you + p.reply.n_them, 80);
    assert_eq!(p.reply.you, Some(180)); // 30 x 180 s and 10 x 420 s -> median 180
    assert_eq!(p.reply.them, Some(420)); // 30 x 420 s and 10 x 180 s -> median 420
    assert_eq!(p.status, PersonStatus::New);
}
