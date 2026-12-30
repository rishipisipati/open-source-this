//! The planted patterns in the generated sample are found by the real pipeline
//! (samplegen bytes -> parsers -> session -> metrics -> findings), within the tolerances in
//! handoff/arch/model.md and docs/METRICS.md. Control (Sam) and trap (Jo) give no finding.

use tells_core::session::{Session, SourceFile};
use tells_core::view::*;

/// Load the demo variants the way the worker does ("s-<variant>" ids, same add_file path).
fn load(choices: Choices) -> Session {
    let mut s = Session::new(choices, Vec::new());
    s.set_tz(tells_samplegen::ines_tz());
    for v in tells_samplegen::DEMO {
        for (i, f) in tells_samplegen::variant_files(v).into_iter().enumerate() {
            let id = if i == 0 { format!("s-{v}") } else { format!("s-{v}-{i}") };
            s.add_file(SourceFile { file_id: id, name: f.name, sample: true, src: Box::new(f.bytes) }, &mut |_| {});
        }
    }
    s
}

/// Answer every "which one is you" with the suggestion; optionally confirm Alex's match.
fn answered(confirm_alex: bool) -> ViewModel {
    let mut s = load(Choices::default());
    let v = s.view();
    assert!(!v.exports.is_empty(), "samplegen produced no files");
    let mut c = s.choices.clone();
    c.me = v
        .prompts
        .who_is_you
        .iter()
        .map(|p| MeChoice { thread_key: p.thread_key.clone(), person_key: p.suggested.clone() })
        .collect();
    assert!(c.me.iter().all(|m| m.person_key.is_some()), "every WhatsApp chat has a suggested 'you'");
    s.set_choices(c.clone());
    let v = s.view();
    if !confirm_alex {
        return v;
    }
    let m = v
        .matches
        .iter()
        .find(|m| m.a_name == "Alex Rivera" && m.b_name == "Alex Rivera")
        .expect("Alex FB/WA suggested");
    c.matches.push(MatchChoice { a: m.a.clone(), b: m.b.clone(), decision: MatchDecision::Confirm });
    s.set_choices(c);
    s.view()
}

fn person<'a>(v: &'a ViewModel, name: &str) -> &'a PersonSummary {
    let p = v.people.data.as_ref().expect("people");
    p.persons.iter().find(|x| x.name == name).unwrap_or_else(|| panic!("{name} not in people"))
}

fn about(v: &ViewModel, key: &str) -> Vec<String> {
    v.tells.iter().filter(|t| t.person_keys.iter().any(|k| k == key)).map(|t| t.id.clone()).collect()
}

fn in_range(m: &str, from: &str, to: &str) -> bool {
    m >= from && m <= to
}

#[test]
fn maya_initiation() {
    let v = answered(false);
    let p = person(&v, "Maya Okafor");
    let share = p.initiation.share.expect("enough conversations");
    assert!((650..=750).contains(&share), "Maya share {share}");
    assert!(p.initiation.stat.n >= 150, "n {}", p.initiation.stat.n);
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::Initiation && t.person_keys == [p.person_key.clone()]));
}

#[test]
fn theo_reply_times() {
    let v = answered(false);
    let p = person(&v, "Theo Lindqvist");
    let (you, them) = (p.reply.you.expect("you"), p.reply.them.expect("them"));
    assert!((180..=300).contains(&you), "you {you}");
    assert!((2100..=3300).contains(&them), "them {them}");
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::ReplyGap && t.person_keys == [p.person_key.clone()]));
}

#[test]
fn alex_moves_apps_after_confirming() {
    let v = answered(false);
    let m = v.matches.iter().find(|m| m.a_name == "Alex Rivera" && m.b_name == "Alex Rivera").expect("suggested");
    assert_eq!(m.reason, MatchReason::SameName);
    assert_eq!(m.state, MatchState::Suggested);
    let v = answered(true);
    let p = v
        .people
        .data
        .as_ref()
        .unwrap()
        .persons
        .iter()
        .find(|x| x.name == "Alex Rivera" && x.member_keys.len() == 2)
        .expect("merged Alex");
    let w = v.where_you_talk.data.as_ref().expect("where you talk");
    let pc = w.people.iter().find(|x| x.person_key == p.person_key).expect("Alex in where");
    let mv: Vec<_> = pc.moves.iter().map(|m| (m.from, m.to, m.month.clone())).collect();
    assert!(
        mv.iter().any(|(f, t, m)| *f == Channel::Messenger
            && *t == Channel::MessengerE2ee
            && in_range(m, "2023-01", "2023-06")),
        "{mv:?}"
    );
    assert!(mv.iter().any(|(_, t, m)| *t == Channel::Whatsapp && in_range(m, "2023-04", "2023-12")), "{mv:?}");
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::ChannelMove && t.person_keys == [p.person_key.clone()]));
}

#[test]
fn priya_drifts_while_coverage_continues() {
    let v = answered(false);
    let p = person(&v, "Priya Raman");
    assert_eq!(p.status, PersonStatus::Drifted);
    let m = p.status_month.clone().unwrap();
    // model.md said 2023-10..2024-03; the fade starts 2023-06 and the sample falls below 20 %
    // of baseline in 2023-09, so any month inside the fade is correct (see changes.md).
    assert!(in_range(&m, "2023-07", "2024-03"), "{m}");
    assert!(p.covered_until.as_str() >= "2026-11-01", "{}", p.covered_until);
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::Drift && t.person_keys == [p.person_key.clone()]));
}

#[test]
fn late_night_rise_early_2022() {
    let v = answered(false);
    let r = v.rhythm.data.as_ref().expect("rhythm");
    let s = r
        .shifts
        .iter()
        .find(|s| in_range(&s.from, "2021-12", "2022-02"))
        .unwrap_or_else(|| panic!("{:?}", r.shifts.iter().map(|s| (&s.from, &s.to)).collect::<Vec<_>>()));
    assert!(in_range(&s.to, "2022-02", "2022-04"), "{}", s.to);
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::LateNightShift));
}

#[test]
fn running_to_ceramics_while_meta_says_running() {
    let v = answered(false);
    let m = v.meta.data.as_ref().expect("meta");
    let running: Vec<_> = m.interests.iter().filter(|i| i.topic.as_deref() == Some("running")).collect();
    assert!(!running.is_empty(), "Meta lists running");
    for r in &running {
        assert_eq!(r.status, InterestStatus::Stale, "{}", r.label);
        let last = r.last_evidence.clone().unwrap();
        assert!(in_range(&last, "2024-12", "2025-06"), "{last}");
    }
    assert!(m.unlisted.iter().any(|u| u.topic == "ceramics"), "{:?}", m.unlisted);
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::MetaStale));
    assert!(v.tells.iter().any(|t| t.kind == FindingKind::MetaUnlisted));
}

#[test]
fn sam_control_gives_no_finding() {
    for confirm in [false, true] {
        let v = answered(confirm);
        let p = person(&v, "Sam Kowalski");
        assert_eq!(p.status, PersonStatus::Steady);
        let share = p.initiation.share.expect("share");
        assert!((430..=570).contains(&share), "Sam share {share}");
        assert!(about(&v, &p.person_key).is_empty(), "{:?}", about(&v, &p.person_key));
    }
}

#[test]
fn jo_trap_is_not_drift() {
    for confirm in [false, true] {
        let v = answered(confirm);
        let p = person(&v, "Jo Nakamura");
        assert_eq!(p.status, PersonStatus::ExportEnded);
        assert!(about(&v, &p.person_key).is_empty(), "{:?}", about(&v, &p.person_key));
    }
}

#[test]
fn five_to_eight_findings_on_the_demo() {
    let v = answered(false);
    assert!((5..=8).contains(&v.tells.len()), "{}", v.tells.len());
    assert!(v.sample);
}
