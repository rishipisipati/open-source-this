//! Session-level behaviour through the real parse path, with small hand-written WhatsApp
//! chats: file-order independence, remove-by-rebuild, overlap dedupe, "which one is you".

use tells_core::session::{Session, SourceFile};
use tells_core::time::TzTable;
use tells_core::view::*;

fn chat(other: &str, from_day: u32, days: u32) -> Vec<u8> {
    let mut s = String::new();
    for d in from_day..from_day + days {
        let (m, day) = (1 + (d / 28) % 12, 1 + d % 28);
        let y = 21 + d / 336;
        s.push_str(&format!("{day:02}/{m:02}/{y}, 19:{:02} - Ines Duarte: hello there {d}?\n", d % 50));
        s.push_str(&format!("{day:02}/{m:02}/{y}, 20:{:02} - {other}: hi back {d}\n", d % 50));
    }
    s.into_bytes()
}

fn file(id: &str, name: &str, bytes: Vec<u8>) -> SourceFile {
    SourceFile { file_id: id.into(), name: name.into(), sample: false, src: Box::new(bytes) }
}

fn session(files: Vec<SourceFile>, choices: Choices) -> Session {
    let mut s = Session::new(choices, Vec::new());
    s.set_tz(TzTable::eu_rule("Europe/Lisbon", 0, 2019, 2027));
    for f in files {
        s.add_file(f, &mut |_| {});
    }
    s
}

fn a() -> SourceFile {
    file("fa", "WhatsApp Chat with Jo Nakamura.txt", chat("Jo Nakamura", 0, 200))
}
fn b() -> SourceFile {
    file("fb", "WhatsApp Chat with Alex Rivera.txt", chat("Alex Rivera", 10, 200))
}

#[test]
fn file_order_does_not_matter() {
    let ab = session(vec![a(), b()], Choices::default()).view().to_json();
    let ba = session(vec![b(), a()], Choices::default()).view().to_json();
    assert_eq!(ab, ba);
}

#[test]
fn remove_is_rebuild_and_equals_never_loaded() {
    let mut both = session(vec![a(), b()], Choices::default());
    let vb = both.view();
    assert_eq!(vb.exports.len(), 2, "{:?}", vb.coverage.skipped);
    // "Remove B" = new session from the remaining files with the same choices.
    let after = session(vec![a()], both.choices.clone()).view().to_json();
    let only_a = session(vec![a()], Choices::default()).view().to_json();
    assert_eq!(after, only_a);
    assert!(!only_a.contains("Alex"));
}

#[test]
fn overlapping_exports_are_deduplicated() {
    let one = session(vec![a()], Choices::default()).view();
    // Same chat exported again later: first 150 days overlap, 50 new ones.
    let later = file("fc", "WhatsApp Chat with Jo Nakamura (1).txt", chat("Jo Nakamura", 50, 200));
    let two = session(vec![a(), later], Choices::default()).view();
    let n1: u32 = one.exports.iter().map(|e| e.counts.messages).sum();
    let n2: u32 = two.exports.iter().map(|e| e.counts.messages).sum();
    assert_eq!(n1, 400);
    assert_eq!(n2, 500, "overlap must not double count");
}

#[test]
fn which_one_is_you_unlocks_people() {
    let mut s = session(vec![a(), b()], Choices::default());
    let v = s.view();
    assert_eq!(v.prompts.who_is_you.len(), 2);
    assert!(v.people.data.is_none());
    assert_eq!(v.people.missing.as_ref().unwrap().reason, MissingReason::WhoIsYouPending);
    let p = &v.prompts.who_is_you[0];
    let suggested = p.suggested.clone().expect("Ines is in every chat");
    let me: Vec<MeChoice> = v
        .prompts
        .who_is_you
        .iter()
        .map(|p| MeChoice { thread_key: p.thread_key.clone(), person_key: p.suggested.clone() })
        .collect();
    let mut c = s.choices.clone();
    c.me = me;
    s.set_choices(c.clone());
    let v = s.view();
    assert!(v.prompts.who_is_you.iter().all(|p| p.answer.as_deref() == Some(suggested.as_str())));
    let people = v.people.data.as_ref().expect("people after answering");
    assert_eq!(people.persons.len(), 2);
    assert!(v.voice.available);
    // Same answer in a fresh session gives the same view (choices replay on rebuild).
    let fresh = session(vec![b(), a()], c).view();
    assert_eq!(fresh.to_json(), v.to_json());
}

#[test]
fn quarantined_files_are_recorded_not_read() {
    let mut s = Session::new(Choices::default(), vec!["fb".into()]);
    s.add_file(a(), &mut |_| {});
    s.add_file(b(), &mut |_| {});
    let v = s.view();
    assert_eq!(v.exports.len(), 1);
    assert!(v.coverage.skipped.iter().any(|k| k.file_id == "fb" && k.reason == SkipReason::EngineError));
}

#[test]
fn wipe_clears_everything() {
    let mut s = session(vec![a(), b()], Choices::default());
    let _ = s.view();
    s.wipe();
    let v = s.view();
    assert_eq!(v.state, ViewState::Empty);
    assert!(!v.to_json().contains("Jo"));
}
