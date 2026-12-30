//! Edge cases: WhatsApp grammar, mojibake, ZIP corner cases, privacy of the model.

use tells_core::config::Thresholds;
use tells_core::model::{ActionKind, FileCategory, Precision, SkipReason, SourceKind, flags};
use tells_core::parse::{Fragment, InputFile, ParseOptions, break_like_meta, dedupe::keep_masks, parse_file};
use tells_core::time::TzTable;
use tells_core::view::Choices;
use tells_core::zipread::ZipWriter;

fn parse_t(name: &str, bytes: &[u8], t: &Thresholds) -> Fragment {
    let tz = TzTable::utc();
    let choices = Choices::default();
    let opts = ParseOptions { tz: &tz, thresholds: t, choices: &choices, owner_hint: None };
    let mut src = bytes.to_vec();
    let mut input = InputFile { file_id: "f1", name, sample: false, src: &mut src };
    parse_file(&mut input, &opts, &mut |_| {})
}

fn parse(name: &str, bytes: &[u8]) -> Fragment {
    parse_t(name, bytes, &Thresholds::default())
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = ZipWriter::new();
    for (n, b) in entries {
        z.add(n, b, 6);
    }
    z.finish()
}

const ANDROID: &str = "\u{FEFF}1/3/25, 7:22\u{202F}PM - Messages and calls are end-to-end encrypted. Tap to learn more.\r
1/3/25, 7:22\u{202F}PM - \u{200E}Alice Smith\u{200F}: hi there?\r
second line of hi\r
1/3/25, 7:23\u{00A0}PM - Bob: <Media omitted>\r
1/3/25, 7:24 PM - Bob: This message was deleted\r
1/3/25, 7:25 PM - Alice Smith: fixed it <This message was edited>\r
1/3/25, 7:26 PM - Bob: location: https://maps.example.com/?q=38.7,-9.1\r
1/3/25, 7:27 PM - something odd happened\r
1/13/25, 9:00 AM - Bob: ok \u{1F44D}\u{1F3FD}\r
1/13/25, 12:05 AM - Alice Smith: bad byte \u{FFFD} here\r
";

#[test]
fn whatsapp_android_grammar() {
    let f = parse("WhatsApp Chat with Bob.txt", ANDROID.as_bytes());
    let m = &f.model;
    assert_eq!(m.exports[0].source, SourceKind::Whatsapp);
    assert_eq!(m.exports[0].layout, "android_12h");
    assert_eq!(m.threads[0].title, "Bob");
    assert_eq!(m.threads[0].precision, Precision::Minutes);
    let names: Vec<&str> = m.people.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Alice Smith", "Bob"], "direction marks stripped");
    assert_eq!(m.msgs.len(), 7);
    let hi = &m.msgs[0];
    assert!(hi.flags & flags::QUESTION != 0);
    assert_eq!(hi.words, 6, "continuation line belongs to the message");
    assert!(m.msgs[1].flags & flags::MEDIA != 0 && m.msgs[1].len == 0);
    assert!(m.msgs[2].flags & flags::UNSENT != 0);
    assert!(m.msgs[3].flags & flags::EDITED != 0 && m.msgs[3].words == 2);
    assert!(m.msgs[4].flags & flags::MEDIA != 0 && m.msgs[4].len == 0, "locations are never analysed");
    assert!(m.msgs[5].flags & flags::HAS_EMOJI != 0 && m.msgs[5].emoji == 1);
    // month-first inferred from 1/13: 2025-01-03 19:22 UTC
    assert_eq!(m.msgs[0].ts, (tells_core::time::days_from_civil(2025, 1, 3) * 86_400 + 19 * 3600 + 22 * 60) * 1000);
    assert_eq!(m.msgs[6].ts % 86_400_000, 5 * 60 * 1000, "12:05 AM is 00:05");
    let unrec = m.notices.iter().find(|n| n.code == tells_core::model::NoticeCode::UnrecognizedWhatsappLines);
    assert_eq!(unrec.and_then(|n| n.count), Some(1));
}

#[test]
fn whatsapp_iphone_grammar_and_bad_bytes() {
    let mut txt = "[03/01/2025, 19:22:10] Alice: \u{200E}Messages and calls are end-to-end encrypted.\n\
        \u{200E}[03/01/2025, 19:22:11] Alice: \u{200E}image omitted\n\
        [03/01/2025, 19:23:00] Bob: hello\n\
        [13/01/2025, 08:00:00] Alice: \u{200E}<attached: 00000012-PHOTO-2025-01-03.jpg>\n\
        [13/01/2025, 08:01:00] Bob: \u{200E}Missed voice call, \u{200E}Tap to call back\n"
        .as_bytes()
        .to_vec();
    txt.extend_from_slice(b"[13/01/2025, 08:02:00] Bob: raw \xff\xfe bytes\n");
    let f = parse("Chat.zip", &zip(&[("_chat.txt", &txt)]));
    let m = &f.model;
    assert_eq!(m.exports[0].layout, "iphone");
    assert_eq!(m.threads[0].precision, Precision::Seconds);
    assert_eq!(m.threads[0].title, "Chat");
    assert_eq!(m.msgs.len(), 4, "system lines with U+200E are not messages");
    assert!(m.msgs[0].flags & flags::MEDIA != 0);
    assert!(m.msgs[2].flags & flags::MEDIA != 0);
    assert_eq!(m.msgs[2].ts, (tells_core::time::days_from_civil(2025, 1, 13) * 86_400 + 8 * 3600) * 1000);
}

#[test]
fn whatsapp_lines_before_first_header_are_counted_and_garbage_text_is_unknown() {
    let txt = "exported by someone\nanother line\n13/01/2025, 19:22 - Alice: hi\n";
    let f = parse("WhatsApp Chat with Alice.txt", txt.as_bytes());
    assert_eq!(f.model.msgs.len(), 1);
    let n = f.model.notices.iter().find(|n| n.code == tells_core::model::NoticeCode::UnrecognizedWhatsappLines);
    assert_eq!(n.and_then(|n| n.count), Some(2));
    // plain text that isn't a chat at all
    let g = parse("notes.txt", b"just some notes\nnothing here\n");
    assert!(g.model.msgs.is_empty());
    assert_eq!(g.model.skips[0].reason, SkipReason::UnrecognizedShape);
}

#[test]
fn mojibake_in_strings_and_keys() {
    let thread = format!(
        r#"{{"participants":[{{"name":"{zoe}"}},{{"name":"Ines Duarte"}}],"messages":[{{"sender_name":"{zoe}","timestamp_ms":1735815600000,"content":"{txt}"}}],"title":"{zoe}","thread_path":"inbox/zoe_1"}}"#,
        zoe = break_like_meta("Zoë Laurent"),
        txt = break_like_meta("Olá 😆"),
    );
    let comments = format!(
        r#"[{{"string_map_data":{{"{c}":{{"value":"Que bonito!"}},"{o}":{{"value":"clay.studio"}},"{h}":{{"timestamp":1735819500}}}}}}]"#,
        c = break_like_meta("Comentário"),
        o = break_like_meta("Proprietário da publicação"),
        h = "Hora",
    );
    let profile = r#"{"profile_user":[{"string_map_data":{"Name":{"value":"Ines Duarte"}}}]}"#;
    let z = zip(&[
        ("your_instagram_activity/messages/inbox/zoe_1/message_1.json", thread.as_bytes()),
        ("your_instagram_activity/comments/post_comments_1.json", comments.as_bytes()),
        ("personal_information/personal_information/personal_information.json", profile.as_bytes()),
    ]);
    let f = parse("instagram-x.zip", &z);
    let m = &f.model;
    assert!(m.skips.is_empty(), "{:?}", m.skips);
    assert!(m.people.iter().any(|p| p.name == "Zoë Laurent"));
    assert_eq!(m.msgs[0].emoji, 1);
    assert_eq!(m.msgs[0].len, 5);
    let c = m.actions.iter().find(|a| a.kind == ActionKind::Comment).expect("comment");
    assert_eq!(c.target.map(|t| m.targets[t as usize].as_str()), Some("clay.studio"));
}

#[test]
fn translated_fallback_never_guesses_between_two_handles() {
    // a one-word comment looks like a username: with two candidates, keep no target at all
    let comments = r#"[{"string_map_data":{"Comentario":{"value":"bonito"},"Propietario":{"value":"clay.studio"},"Hora":{"timestamp":1735819500}}}]"#;
    let profile = r#"{"profile_user":[{"string_map_data":{"Name":{"value":"I"}}}]}"#;
    let z = zip(&[
        ("your_instagram_activity/comments/post_comments_1.json", comments.as_bytes()),
        ("personal_information/personal_information/personal_information.json", profile.as_bytes()),
    ]);
    let f = parse("instagram-x.zip", &z);
    assert_eq!(f.model.actions.len(), 1);
    assert_eq!(f.model.actions[0].target, None);
    assert!(f.model.targets.is_empty());
}

#[test]
fn genuine_repeats_survive_dedupe() {
    let msg = r#"{"sender_name":"Ines Duarte","timestamp_ms":1735815600000,"content":"ok"}"#;
    let thread = format!(
        r#"{{"participants":[{{"name":"Maya"}},{{"name":"Ines Duarte"}}],"messages":[{msg},{msg},{msg}],"title":"Maya","thread_path":"inbox/maya_1"}}"#
    );
    let z = zip(&[
        ("your_facebook_activity/messages/inbox/maya_1/message_1.json", thread.as_bytes()),
        ("personal_information/profile_information/profile_information.json", br#"{"profile_v2":{"name":{"full_name":"Ines Duarte"}}}"#),
    ]);
    let a = parse("facebook-a.zip", &z);
    let b = parse("facebook-b.zip", &z);
    assert_eq!(a.model.msgs.len(), 3);
    let kept = keep_masks(&[&a.msg_hashes, &b.msg_hashes]).iter().flatten().filter(|k| **k).count();
    assert_eq!(kept, 3, "three genuine 'ok's, exported twice, are still three");
}

#[test]
fn zip64_archives_and_root_folders() {
    let mut z = ZipWriter::new().zip64();
    z.add("Some Folder/WhatsApp Chat with Bob.txt", ANDROID.as_bytes(), 6);
    let f = parse("WhatsApp Chat with Bob.zip", &z.finish());
    assert_eq!(f.model.msgs.len(), 7);
}

#[test]
fn compression_encryption_and_lying_headers() {
    // unsupported method
    let mut w = ZipWriter::new();
    w.add_raw("your_facebook_activity/posts/your_posts_1.json", 12, b"BZh9", 0, 4);
    w.add("personal_information/profile_information/profile_information.json", br#"{"profile_v2":{"name":{"full_name":"I"}}}"#, 6);
    let f = parse("facebook-x.zip", &w.finish());
    assert_eq!(f.model.skips[0].reason, SkipReason::UnsupportedCompression);
    assert_eq!(f.model.skips[0].category, FileCategory::Posts);
    // encrypted flag set in the central directory
    let mut bytes = zip(&[
        ("your_facebook_activity/posts/your_posts_1.json", b"[]"),
        ("personal_information/profile_information/profile_information.json", br#"{"profile_v2":{"name":{"full_name":"I"}}}"#),
    ]);
    let cd = bytes.windows(4).position(|w| w == b"PK\x01\x02").expect("central dir");
    bytes[cd + 8] |= 1;
    let f = parse("facebook-x.zip", &bytes);
    assert!(f.model.skips.iter().any(|s| s.reason == SkipReason::EncryptedZip));
    // header claims 10 bytes; inflating finds 20 000 > cap 5 000
    let big = format!("[{}]", " ".repeat(20_000));
    let mut bytes = zip(&[("your_facebook_activity/posts/your_posts_1.json", big.as_bytes())]);
    let cd = bytes.windows(4).position(|w| w == b"PK\x01\x02").expect("central dir");
    bytes[cd + 24..cd + 28].copy_from_slice(&10u32.to_le_bytes());
    let t = Thresholds { max_json_entry_bytes: 5_000, ..Thresholds::default() };
    let f = parse_t("facebook-x.zip", &bytes, &t);
    assert_eq!(f.model.skips[0].reason, SkipReason::TooLarge);
}

#[test]
fn media_is_never_decompressed() {
    let mut w = ZipWriter::new();
    // a "photo" whose deflate data is garbage: opening it would fail loudly
    w.add_raw("your_facebook_activity/messages/inbox/maya_1/photos/1.jpg", 8, &[0xFF; 64], 0, 1_000_000);
    // JSON name, JPEG content
    w.add("your_facebook_activity/posts/your_posts_1.json", &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3], 6);
    w.add("personal_information/profile_information/profile_information.json", br#"{"profile_v2":{"name":{"full_name":"I"}}}"#, 6);
    let f = parse("facebook-x.zip", &w.finish());
    assert!(f.model.skips.is_empty(), "{:?}", f.model.skips);
    assert_eq!(f.model.files.media_ignored, 2);
}

#[test]
fn loose_files() {
    let e2ee = r#"{"participants":["Ines Duarte","Alex Rivera"],"threadName":"Alex Rivera_6","messages":[{"isUnsent":false,"media":[],"senderName":"Ines Duarte","text":"hi","reactions":[{"actor":"Alex Rivera","reaction":"😆"}],"timestamp":1746193477720,"type":"text"}]}"#;
    let f = parse("Alex Rivera_6.json", e2ee.as_bytes());
    assert_eq!(f.model.exports[0].source, SourceKind::MessengerE2ee);
    assert_eq!(f.model.msgs.len(), 1);
    assert!(f.model.msgs[0].flags & flags::FROM_OWNER != 0 && f.model.msgs[0].reactions == 1);
    let h = parse("index.html", b"<!DOCTYPE html><html><body>x</body></html>");
    assert_eq!(h.model.skips[0].reason, SkipReason::HtmlExport);
    let e = parse("empty.zip", b"");
    assert_eq!(e.model.skips[0].reason, SkipReason::Empty);
    let t = parse("x.json", br#"{"participants": ["a", "b"], "messages": [{"senderName": "a", "timest"#);
    assert_eq!(t.model.skips[0].reason, SkipReason::TruncatedJson);
}

/// Message text never reaches the model. Other people's words never appear at all; the
/// owner's words exist only as lowercase single tokens in `vocabulary` (model.md: they leave
/// the worker only once sent >= 5 times). Emails, phone numbers and IPs are never extracted.
#[test]
fn no_text_in_the_model() {
    let fb_thread = r#"{"participants":[{"name":"Maya"},{"name":"Ines Duarte"}],"messages":[
        {"sender_name":"Maya","timestamp_ms":1735815600000,"content":"Mxqzmarkerother secret sentence"},
        {"sender_name":"Ines Duarte","timestamp_ms":1735815700000,"content":"Ownermarkerfb in a sentence ines@example.com +351 900 000 001"}],
        "title":"Maya","thread_path":"inbox/maya_1"}"#;
    let profile = r#"{"profile_v2":{"name":{"full_name":"Ines Duarte"},"emails":{"emails":["ines@example.com"]},"phone_numbers":[{"phone_number":"+351 900 000 001"}]}}"#;
    let ips = r#"{"account_accesses_v2":[{"ip_address":"192.0.2.10","timestamp":1700000000}]}"#;
    let comments = r#"{"comments_v2":[{"timestamp":1735815600,"data":[{"comment":{"timestamp":1735815600,"comment":"Commentmarker words","author":"Ines Duarte"}}],"title":"Ines Duarte commented on Maya's post."}]}"#;
    let fb = zip(&[
        ("your_facebook_activity/messages/inbox/maya_1/message_1.json", fb_thread.as_bytes()),
        ("personal_information/profile_information/profile_information.json", profile.as_bytes()),
        ("security_and_login_information/logins_and_logouts.json", ips.as_bytes()),
        ("your_facebook_activity/comments_and_reactions/comments.json", comments.as_bytes()),
    ]);
    let wa = "03/01/2025, 19:22 - Bob: Waothermarker hello\n13/01/2025, 19:23 - Ines Duarte: Waownermarker bye\n";
    let e2ee = r#"{"participants":["Ines Duarte","Alex"],"threadName":"Alex_1","messages":[{"senderName":"Alex","text":"E2eeothermarker yo","timestamp":1746193477720,"type":"text","media":[],"reactions":[],"isUnsent":false}]}"#;
    let frags = [parse("facebook-x.zip", &fb), parse("WhatsApp Chat with Bob.txt", wa.as_bytes()), parse("Alex_1.json", e2ee.as_bytes())];
    for f in &frags {
        let mut m = f.model.clone();
        let vocab = std::mem::take(&mut m.vocabulary.counts);
        let dump = format!("{m:?} {:?}", f.scan).to_lowercase();
        for needle in [
            "mxqzmarkerother", "ownermarkerfb", "waothermarker", "waownermarker", "e2eeothermarker", "commentmarker",
            "secret sentence", "in a sentence", "example.com", "900 000", "192.0.2", "hello", "bye",
        ] {
            assert!(!dump.contains(needle), "{needle} leaked into the model");
        }
        for tok in vocab.keys() {
            assert!(!tok.contains(' ') && !tok.contains('@') && *tok == tok.to_lowercase(), "token {tok:?}");
            assert!(!["mxqzmarkerother", "waothermarker", "e2eeothermarker", "secret", "commentmarker"].contains(&tok.as_str()));
        }
    }
    // the owner's own words are counted (that is the only path to "Your voice")
    assert!(frags[0].model.vocabulary.counts.contains_key("ownermarkerfb"));
}
