//! Synthetic exports for Ines Duarte, a fictional person (owner: ingest).
//! Deterministic: everything flows from `SEED` through ChaCha8. Same bytes every run.
//! Used by the CLI (fixtures/generated/) and compiled into wasm for the demo button.
//! Pure: no file system access here (the CLI writes files).

pub mod phrases;
pub mod render;
pub mod world;

use render::{IgStyle, Span, WaStyle};
use tells_core::zipread::ZipWriter;

pub const SEED: u64 = 0x7e11_5000_2019_2026;

/// Every variant name; must equal `SAMPLE_VARIANTS` in web/src/lib/protocol.ts.
pub const VARIANTS: &[&str] = &[
    "fb-current", "fb-legacy", "fb-split", "fb-e2ee",
    "ig-older", "ig-2026", "ig-translated",
    "wa-android-12h-mdy", "wa-android-24h-dmy", "wa-iphone", "wa-group", "wa-ambiguous",
    "bad-html", "bad-truncated-json", "bad-empty", "bad-wrong-type", "bad-oversize",
];

/// What "Try it with sample data" loads; must equal `DEMO_SAMPLE` in protocol.ts.
pub const DEMO: &[&str] =
    &["fb-current", "fb-e2ee", "ig-2026", "wa-android-12h-mdy", "wa-iphone", "wa-group"];

/// The one RNG every generator draws from, in a fixed order.
pub fn rng() -> rand_chacha::ChaCha8Rng {
    use rand_core::SeedableRng;
    rand_chacha::ChaCha8Rng::seed_from_u64(SEED)
}

/// Ines lives in Lisbon. Planted hours (late night etc.) are local Lisbon time.
pub fn ines_tz() -> tells_core::time::TzTable {
    tells_core::time::TzTable::eu_rule("Europe/Lisbon", 0, 2018, 2027)
}

pub struct GeneratedFile {
    /// e.g. "facebook-inesduarte-2026-12-01-sample.zip", "WhatsApp Chat with Alex Rivera.zip"
    pub name: String,
    pub bytes: Vec<u8>,
}

fn file(name: &str, bytes: Vec<u8>) -> GeneratedFile {
    GeneratedFile { name: name.to_owned(), bytes }
}

fn ms(y: i32, m: u8, d: u8) -> i64 {
    tells_core::time::days_from_civil(y, m, d) * 86_400_000
}

fn wa_thread(w: &world::World, title: &str) -> Option<usize> {
    w.threads.iter().position(|t| t.ch == world::Ch::Whatsapp && t.title == title)
}

/// Files for one variant (most give one file; "fb-split" gives two). Unknown -> empty.
pub fn variant_files(variant: &str) -> Vec<GeneratedFile> {
    if variant.starts_with("bad-") {
        return bad(variant);
    }
    let w = world::build();
    match variant {
        "fb-current" => {
            vec![file("facebook-inesduarte-2026-12-01-sample.zip", render::zip(&render::facebook_entries(&w, false, Span::all())))]
        }
        "fb-legacy" => {
            // older export (made mid-2022), legacy layout, inside a root folder
            let entries: Vec<(String, Vec<u8>)> = render::facebook_entries(&w, true, Span { until_ms: ms(2022, 6, 1) })
                .into_iter()
                .map(|(p, b)| (format!("facebook-inesduarte-legacy/{p}"), b))
                .collect();
            vec![file("facebook-inesduarte-2022-06-01-legacy-sample.zip", render::zip(&entries))]
        }
        "fb-split" => {
            // same content as fb-current across two archives; profile only in part 1
            let entries = render::facebook_entries(&w, false, Span::all());
            let (mut a, mut b) = (Vec::new(), Vec::new());
            for (i, e) in entries.into_iter().enumerate() {
                if e.0.contains("profile_information") || (i % 2 == 0 && !e.0.ends_with("message_2.json")) {
                    a.push(e);
                } else {
                    b.push(e);
                }
            }
            vec![
                file("facebook-inesduarte-2026-12-01-split-part1.zip", render::zip(&a)),
                file("facebook-inesduarte-2026-12-01-split-part2.zip", render::zip(&b)),
            ]
        }
        "fb-e2ee" => vec![file("messenger-encrypted-chats-sample.zip", render::zip(&render::e2ee_entries(&w)))],
        "ig-older" => vec![file(
            "instagram-ines.duarte-2025-06-01-older-sample.zip",
            render::zip(&render::instagram_entries(&w, IgStyle::Older, Span { until_ms: ms(2025, 6, 1) })),
        )],
        "ig-2026" => vec![file(
            "instagram-ines.duarte-2026-12-01-sample.zip",
            render::zip(&render::instagram_entries(&w, IgStyle::Y2026, Span::all())),
        )],
        "ig-translated" => vec![file(
            "instagram-ines.duarte-2026-12-01-pt-sample.zip",
            render::zip(&render::instagram_entries(&w, IgStyle::Translated, Span::all())),
        )],
        "wa-android-12h-mdy" => wa(&w, "Alex Rivera", WaStyle::Android12hMdy),
        "wa-android-24h-dmy" => wa(&w, "Joaquín Herrera", WaStyle::Android24hDmy),
        "wa-iphone" => wa(&w, "Jo Nakamura", WaStyle::Iphone),
        "wa-group" => wa(&w, "Saturday Long Run", WaStyle::Iphone),
        "wa-ambiguous" => wa(&w, "Ana Ribeiro", WaStyle::Android24hDmy),
        _ => Vec::new(),
    }
}

fn wa(w: &world::World, title: &str, style: WaStyle) -> Vec<GeneratedFile> {
    let Some(t) = wa_thread(w, title) else { return Vec::new() };
    let text = render::whatsapp_text(w, t, style).into_bytes();
    let mut z = ZipWriter::new();
    let name = if style == WaStyle::Iphone {
        z.add("_chat.txt", &text, render::LEVEL);
        z.add("00000012-PHOTO-2021-07-14-21-05-33.jpg", render::FAKE_JPEG, 0);
        format!("WhatsApp Chat - {title}.zip")
    } else {
        z.add(&format!("WhatsApp Chat with {title}.txt"), &text, render::LEVEL);
        z.add("IMG-20230801-WA0001.jpg", render::FAKE_JPEG, 0);
        format!("WhatsApp Chat with {title}.zip")
    };
    vec![file(&name, z.finish())]
}

/// Damaged inputs: each must give a clear skip and never stop other files.
fn bad(variant: &str) -> Vec<GeneratedFile> {
    match variant {
        "bad-html" => {
            let mut z = ZipWriter::new();
            let page = b"<!DOCTYPE html><html><head><title>Your information</title></head><body>Fictional sample</body></html>";
            z.add("index.html", page, render::LEVEL);
            z.add("your_facebook_activity/messages/inbox/mayaokafor_1/message_1.html", page, render::LEVEL);
            z.add("your_facebook_activity/posts/your_posts_1.html", page, render::LEVEL);
            vec![file("facebook-inesduarte-html-sample.zip", z.finish())]
        }
        "bad-truncated-json" => {
            let w = world::build();
            let mut entries: Vec<(String, Vec<u8>)> = render::facebook_entries(&w, false, Span::all())
                .into_iter()
                .filter(|(p, _)| p.contains("profile_information") || p.contains("samkowalski") || p.contains("mayaokafor"))
                .filter(|(p, _)| p.ends_with(".json"))
                .collect();
            for (p, b) in &mut entries {
                if p.contains("mayaokafor") && p.ends_with("message_1.json") {
                    b.truncate(b.len() / 2);
                }
            }
            vec![file("facebook-inesduarte-truncated-sample.zip", render::zip(&entries))]
        }
        "bad-empty" => vec![file("facebook-empty-sample.zip", ZipWriter::new().finish())],
        "bad-wrong-type" => {
            // a PNG with a .zip name
            let png: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\nIDATx\x9cc\0\x01\0\0\x05\0\x01\r\n-\xb4\0\0\0\0IEND\xaeB`\x82";
            vec![file("holiday-photos-sample.zip", png.to_vec())]
        }
        "bad-oversize" => {
            let w = world::build();
            let mut z = ZipWriter::new();
            for (p, b) in render::instagram_entries(&w, IgStyle::Y2026, Span::all()) {
                if p.ends_with("following.json") || p.contains("personal_information") {
                    z.add(&p, &b, render::LEVEL);
                }
            }
            let (body, crc, len) = oversize_json(OVERSIZE_BYTES);
            z.add_raw("your_instagram_activity/likes/liked_posts.json", 8, &body, crc, len);
            vec![file("instagram-oversize-sample.zip", z.finish())]
        }
        _ => Vec::new(),
    }
}

/// Just past the default 256 MiB JSON cap.
pub const OVERSIZE_BYTES: u64 = (256 << 20) + (1 << 20);

/// `[` + spaces + `]` of `len` bytes, deflated in a stream (never all in memory).
/// Returns (raw deflate body, crc32, uncompressed length).
pub fn oversize_json(len: u64) -> (Vec<u8>, u32, u64) {
    use miniz_oxide::deflate::core::CompressorOxide;
    use miniz_oxide::deflate::stream::deflate;
    use miniz_oxide::{DataFormat, MZFlush, MZStatus};
    let mut c = CompressorOxide::default();
    c.set_format_and_level(DataFormat::Raw, 9);
    let chunk = vec![b' '; 1 << 20];
    let mut out = Vec::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut crc = 0u32;
    let mut left = len;
    let mut first = true;
    loop {
        let mut input: Vec<u8> = Vec::new();
        let n = left.min(chunk.len() as u64) as usize;
        input.extend_from_slice(&chunk[..n]);
        if first && !input.is_empty() {
            input[0] = b'[';
            first = false;
        }
        left -= n as u64;
        if left == 0
            && let Some(last) = input.last_mut()
        {
            *last = b']';
        }
        crc = tells_core::zipread::crc32_update(crc, &input);
        let flush = if left == 0 { MZFlush::Finish } else { MZFlush::None };
        let mut at = 0;
        loop {
            let r = deflate(&mut c, &input[at..], &mut buf, flush);
            at += r.bytes_consumed;
            out.extend_from_slice(&buf[..r.bytes_written]);
            match r.status {
                Ok(MZStatus::StreamEnd) | Err(_) => return (out, crc, len),
                Ok(_) => {}
            }
            let stuck = r.bytes_consumed == 0 && r.bytes_written == 0;
            if flush == MZFlush::None && (at >= input.len() || stuck) {
                break;
            }
        }
        if left == 0 {
            break;
        }
    }
    (out, crc, len)
}

/// Perf inputs (never written to fixtures/): a Facebook export with `n` messages across 100
/// thread files (~10k per file at 1M, like Meta's split), and a WhatsApp chat with `n` lines.
pub fn scale_files(n: u64) -> Vec<GeneratedFile> {
    use world::{R, below, pick};
    let mut r: R = rng();
    let threads = 100u64;
    let per = n.div_ceil(threads);
    let start_s = tells_core::time::days_from_civil(2019, 1, 1) * 86_400;
    let span_s = 8 * 365 * 86_400;
    let mut z = ZipWriter::new();
    z.add(
        "personal_information/profile_information/profile_information.json",
        b"{\"profile_v2\":{\"name\":{\"full_name\":\"Ines Duarte\"}}}",
        render::LEVEL,
    );
    let words = ["ok", "Bora correr amanh\\u00c3\\u00a3?", "haha \\u00f0\\u009f\\u0098\\u0082", "Até já", "Can we move it to Thursday?"];
    for t in 0..threads {
        let other = format!("Perf Person {t}");
        let mut s = String::with_capacity(per as usize * 110);
        s.push_str(&format!("{{\"participants\":[{{\"name\":\"{other}\"}},{{\"name\":\"Ines Duarte\"}}],\"messages\":["));
        let step = span_s / per.max(1) as i64;
        for i in (0..per).rev() {
            let ts = (start_s + i as i64 * step + below(&mut r, 60) as i64) * 1000;
            let who = if below(&mut r, 2) == 0 { "Ines Duarte" } else { other.as_str() };
            let text = pick(&mut r, &words);
            if i + 1 != per {
                s.push(',');
            }
            s.push_str(&format!("{{\"sender_name\":\"{who}\",\"timestamp_ms\":{ts},\"content\":\"{text}\"}}"));
        }
        s.push_str(&format!("],\"title\":\"{other}\",\"thread_path\":\"inbox/perfperson{t}_1\"}}"));
        z.add(&format!("your_facebook_activity/messages/inbox/perfperson{t}_1/message_1.json"), s.as_bytes(), 1);
    }
    let fb = file(&format!("facebook-perf-{n}.zip"), z.finish());
    let mut text = String::with_capacity(n as usize * 50);
    for i in 0..n {
        let local = start_s + (i as i64 * span_s) / n.max(1) as i64;
        let (y, m, d) = tells_core::time::civil_from_days(local.div_euclid(86_400));
        let sod = local.rem_euclid(86_400);
        let who = if below(&mut r, 2) == 0 { "Ines Duarte" } else { "Perf Friend" };
        text.push_str(&format!("{d:02}/{m:02}/{y}, {:02}:{:02} - {who}: {}\n", sod / 3600, sod % 3600 / 60, pick(&mut r, &["ok", "Bora correr amanhã?", "haha 😂", "Até já"])));
    }
    let mut z = ZipWriter::new();
    z.add("WhatsApp Chat with Perf Friend.txt", text.as_bytes(), 1);
    vec![fb, file("WhatsApp Chat with Perf Friend.zip", z.finish())]
}

#[cfg(test)]
mod tests {
    #[test]
    fn demo_is_subset_of_variants() {
        assert!(super::DEMO.iter().all(|d| super::VARIANTS.contains(d)));
    }
}
