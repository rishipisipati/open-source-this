//! Deterministic, seeded mutation fuzzing of the three entry points (ZIP, JSON, WhatsApp text)
//! inside `cargo test`: no panics, bounded output, bounded peak memory. Coverage-guided fuzzing
//! lives in `fuzz/` (cargo-fuzz, nightly).
#![allow(unsafe_code)] // only for the counting allocator below

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use tells_core::config::Thresholds;
use tells_core::parse::{InputFile, ParseOptions, parse_file};
use tells_core::time::TzTable;
use tells_core::view::Choices;
use tells_core::zipread::{self, ZipWriter};

struct Counting;
static CUR: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards to System and only adds counters.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            let now = CUR.fetch_add(l.size(), Ordering::Relaxed) + l.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        CUR.fetch_sub(l.size(), Ordering::Relaxed);
    }
}

#[global_allocator]
static A: Counting = Counting;

const ITERS: u32 = 2_000;
/// Peak heap per parse above the baseline. Inputs are < 64 KiB; caps are 1 MiB.
const MAX_EXTRA_HEAP: usize = 48 << 20;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

const INTERESTING: &[&[u8]] = &[
    b"\xff\xff\xff\xff", b"\0\0\0\0", b"PK\x01\x02", b"PK\x05\x06", b"PK\x06\x06", b"\x7f\xff\xff\xff",
    b"{", b"}", b"[", b"]", b"\"", b":", b",", b"null", b"1e999", b"-1", b"0", b"\\u00c3", b"\xc3",
    b"\n", b"\r\n", b" - ", b": ", b"[", b"] ", b"\xe2\x80\x8e", b"\xe2\x80\xaf", b"PM", b"12/31/99, ", b"99:99",
];

fn mutate(r: &mut Rng, seed: &[u8], max_ops: usize) -> Vec<u8> {
    let mut v = seed.to_vec();
    for _ in 0..1 + r.below(max_ops) {
        let len = v.len();
        match r.below(7) {
            0 if len > 0 => {
                let i = r.below(len);
                v[i] ^= 1 << r.below(8);
            }
            1 if len > 0 => {
                let i = r.below(len);
                v[i] = r.next() as u8;
            }
            2 => {
                let i = r.below(len + 1);
                let tok = INTERESTING[r.below(INTERESTING.len())];
                v.splice(i..i, tok.iter().copied());
            }
            3 if len > 0 => {
                let i = r.below(len);
                let tok = INTERESTING[r.below(INTERESTING.len())];
                let end = (i + tok.len()).min(len);
                v.splice(i..end, tok.iter().copied());
            }
            4 if len > 0 => v.truncate(r.below(len)),
            5 if len > 1 => {
                let a = r.below(len);
                let b = (a + r.below(64)).min(len);
                v.drain(a..b);
            }
            _ if len > 0 => {
                // duplicate a chunk
                let a = r.below(len);
                let b = (a + r.below(256)).min(len);
                let chunk = v[a..b].to_vec();
                let at = r.below(v.len() + 1);
                v.splice(at..at, chunk);
            }
            _ => {}
        }
    }
    v
}

/// Returns true when the parse produced records (proves mutations still reach the parsers).
fn run(name: &str, bytes: &[u8]) -> bool {
    let t = Thresholds {
        max_json_entry_bytes: 1 << 20,
        max_text_entry_bytes: 1 << 20,
        max_zip_entries: 2_000,
        ..Thresholds::default()
    };
    let tz = TzTable::eu_rule("Europe/Lisbon", 0, 2018, 2027);
    let choices = Choices::default();
    let opts = ParseOptions { tz: &tz, thresholds: &t, choices: &choices, owner_hint: None };
    let mut src = bytes.to_vec();
    let base = CUR.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let f = {
        let mut input = InputFile { file_id: "fz", name, sample: false, src: &mut src };
        parse_file(&mut input, &opts, &mut |_| {})
    };
    let extra = PEAK.load(Ordering::Relaxed).saturating_sub(base);
    assert!(extra < MAX_EXTRA_HEAP, "{name}: peak heap {extra} bytes");
    // Output is bounded by input size (every message needs at least a few bytes of input).
    let m = &f.model;
    let budget = 2_000_000; // decompressed caps bound everything
    assert!(m.msgs.len() + m.actions.len() < budget);
    assert_eq!(f.msg_hashes.len(), m.msgs.len());
    for msg in &m.msgs {
        assert!((msg.thread as usize) < m.threads.len() && (msg.sender as usize) < m.people.len());
    }
    !m.msgs.is_empty() || !m.actions.is_empty() || !m.inferences.is_empty()
}

fn fb_seed() -> Vec<u8> {
    let thread = r#"{"participants":[{"name":"Zo\u00c3\u00ab"},{"name":"Ines Duarte"}],"messages":[
      {"sender_name":"Zo\u00c3\u00ab","timestamp_ms":1735815600000,"content":"ol\u00c3\u00a1 \u00f0\u009f\u0098\u0086?","reactions":[{"reaction":"x","actor":"Ines Duarte"}]},
      {"sender_name":"Ines Duarte","timestamp_ms":1735815700000,"photos":[{"uri":"a.jpg"}]},
      {"sender_name":"Ines Duarte","timestamp_ms":1735815800000,"content":"ok","is_unsent":true,"call_duration":3}],
      "title":"Zo\u00c3\u00ab","thread_path":"inbox/zoe_1"}"#;
    let likes = r#"[{"timestamp":1735815600,"data":[{"reaction":{"reaction":"LIKE","actor":"Ines Duarte"}}],"title":"Ines Duarte likes Clay Studio's post."}]"#;
    let mut z = ZipWriter::new();
    z.add("your_facebook_activity/messages/inbox/zoe_1/message_1.json", thread.as_bytes(), 0);
    z.add("your_facebook_activity/comments_and_reactions/likes_and_reactions_1.json", likes.as_bytes(), 6);
    z.add("personal_information/profile_information/profile_information.json", br#"{"profile_v2":{"name":{"full_name":"Ines Duarte"}}}"#, 0);
    z.add("your_facebook_activity/messages/message_requests/x_1/message_1.json", b"{}", 0);
    z.add("your_facebook_activity/messages/inbox/zoe_1/photos/1.jpg", &[0xFF, 0xD8, 0xFF], 0);
    z.finish()
}

fn ig_json_seeds() -> Vec<(&'static str, &'static str)> {
    vec![
        ("your_instagram_activity/likes/liked_posts.json", r#"[{"timestamp":1735718400,"media":[],"label_values":[{"label":"URL","value":"https://www.instagram.com/p/X/"},{"title":"Owner","dict":[{"dict":[{"label":"Name","value":"N"},{"label":"Username","value":"u.x"}]}]}]}]"#),
        ("your_instagram_activity/comments/post_comments_1.json", r#"[{"string_map_data":{"Comment":{"value":"Nice!"},"Media Owner":{"value":"user"},"Time":{"timestamp":1735819500}}}]"#),
        ("connections/followers_and_following/following.json", r#"{"relationships_following":[{"title":"theo.l","string_list_data":[{"href":"https://www.instagram.com/_u/theo.l","timestamp":1}]}]}"#),
        ("ads_information/instagram_ads_and_businesses/advertisers_using_your_activity_or_information.json", r#"{"label_values":[{"label":"Advertiser name","vec":[{"value":"A"},{"value":"B"}]}]}"#),
        ("your_instagram_activity/ai/interest_categories.json", r#"{"label_values":[{"label":"Interest","vec":[{"value":"The user might be interested in Cooking"}]}]}"#),
        ("personal_information/personal_information/personal_information.json", r#"{"profile_user":[{"string_map_data":{"Name":{"value":"Ines Duarte"},"Username":{"value":"ines"}}}]}"#),
        ("your_instagram_activity/messages/inbox/theo_1/message_1.json", r#"{"participants":[{"name":"Theo"},{"name":"Ines Duarte"}],"messages":[{"sender_name":"Theo","timestamp_ms":1735815600000,"content":"hey"}],"title":"Theo","thread_path":"inbox/theo_1"}"#),
    ]
}

const WA_SEED: &str = "\u{FEFF}1/3/25, 7:22\u{202F}PM - Messages and calls are end-to-end encrypted.
1/3/25, 7:22\u{202F}PM - \u{200E}Alice\u{200F}: hi there?
continued line
1/3/25, 7:23 PM - Bob: <Media omitted>
1/13/25, 7:24 PM - Bob: This message was deleted
1/13/25, 7:25 PM - Alice: edited <This message was edited>
1/13/25, 7:26 PM - Alice added Bob
[03/01/2025, 19:22:10] Alice: \u{200E}image omitted
";

#[test]
fn fuzz_zip() {
    let seed = fb_seed();
    let mut r = Rng(0x5EED_0001);
    let mut reached = 0;
    for i in 0..ITERS {
        let input = mutate(&mut r, &seed, 3);
        reached += u32::from(run("facebook-fuzz.zip", &input));
        // the reader on its own
        let mut src = input.clone();
        if let Ok(entries) = zipread::list(&mut src, 100) {
            for e in entries.iter().take(8) {
                let _ = zipread::read_entry(&mut src, e, 1 << 20);
                let _ = zipread::peek_entry(&mut src, e, 16);
            }
        }
        if i % 500 == 0 {
            assert!(run("facebook-fuzz.zip", &seed));
        }
    }
    assert!(reached > ITERS / 10, "only {reached} mutated archives produced records");
}

#[test]
fn fuzz_json() {
    let seeds = ig_json_seeds();
    let mut r = Rng(0x5EED_0002);
    let mut reached = 0;
    for _ in 0..ITERS {
        let (path, json) = seeds[r.below(seeds.len())];
        let doc = mutate(&mut r, json.as_bytes(), 2);
        let mut z = ZipWriter::new();
        z.add(path, &doc, 0);
        z.add("your_instagram_activity/x/placeholder.json", b"{}", 0);
        reached += u32::from(run("instagram-fuzz.zip", &z.finish()));
        // and as a loose JSON file (encrypted-chat entry point)
        let e2ee = mutate(&mut r, br#"{"participants":["A","B"],"threadName":"B_1","messages":[{"senderName":"A","text":"hi","timestamp":1746193477720,"type":"text","media":[],"reactions":[],"isUnsent":false}]}"#, 2);
        run("B_1.json", &e2ee);
    }
    assert!(reached > ITERS / 10, "only {reached} mutated documents produced records");
}

#[test]
fn fuzz_whatsapp() {
    let mut r = Rng(0x5EED_0003);
    let mut reached = 0;
    for i in 0..ITERS {
        let text = mutate(&mut r, WA_SEED.as_bytes(), 8);
        reached += u32::from(run("WhatsApp Chat with Bob.txt", &text));
        if i % 4 == 0 {
            let mut z = ZipWriter::new();
            z.add("_chat.txt", &text, 6);
            run("WhatsApp Chat - Bob.zip", &z.finish());
        }
    }
    assert!(reached > ITERS / 10, "only {reached} mutated chats produced messages");
}
