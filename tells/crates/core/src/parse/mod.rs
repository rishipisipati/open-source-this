//! Format detection and parsers (owner: ingest). One input file in, one `Fragment` out.
//! A bad entry becomes a `Skip`; nothing here may panic (wasm is panic=abort).
//!
//! Detection (docs/FORMATS.md): ZIP by magic; inside, paths are normalised (root folder
//! stripped) and matched by suffix, then each parser confirms the JSON structure. Loose files:
//! `.json` = encrypted-Messenger chat, text = WhatsApp chat, HTML = an HTML export (refused
//! with a how-to). Media is never decompressed.

pub mod build;
pub mod dedupe;
mod json;
pub mod meta;
pub mod paths;
pub mod text;
pub mod whatsapp;

use serde_json::Value;

use crate::config::Thresholds;
use crate::model::{Channel, FileCategory, Model, NoticeCode, SkipReason, SourceKind};
use crate::time::TzTable;
use crate::view::Choices;
use crate::zipread::{self, Entry, EntryStream, RandomAccess, ZipError};
use build::Builder;
use paths::Kind;

pub struct InputFile<'a> {
    pub file_id: &'a str,
    /// File.name; used for detection only, never stored unredacted.
    pub name: &'a str,
    pub sample: bool,
    pub src: &'a mut dyn RandomAccess,
}

pub struct ParseOptions<'a> {
    pub tz: &'a TzTable,
    pub thresholds: &'a Thresholds,
    pub choices: &'a Choices,
    /// Owner display name learned in the scan pass from another file of the same export
    /// (split ZIPs). For an encrypted-Messenger download, pass the Facebook owner if one is
    /// loaded (same app). Used only when this file has no profile of its own.
    pub owner_hint: Option<&'a str>,
}

/// Cheap first pass: what is this file, who owns it, which export does it belong to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanInfo {
    pub source: Option<SourceKind>,
    pub owner_name: Option<String>,
    /// Archive name without part suffixes; files with equal (source, owner, stem) form one export.
    pub stem: String,
}

/// Parse result for one input file. Indices are local to `model`.
#[derive(Debug, Clone, Default)]
pub struct Fragment {
    pub file_id: String,
    pub scan: ScanInfo,
    pub model: Model,
    /// Parallel to `model.msgs`: hash(channel family, thread identity, sender, ts, text).
    /// Used for cross-file dedupe, then dropped.
    pub msg_hashes: Vec<u64>,
}

/// What a top-level file is, from its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Top {
    Zip,
    Json,
    Html,
    Text,
    Empty,
    Unknown,
}

fn sniff(src: &mut dyn RandomAccess) -> Top {
    if src.is_empty() {
        return Top::Empty;
    }
    if zipread::looks_like_zip(src) {
        return Top::Zip;
    }
    let n = src.len().min(4096) as usize;
    let mut head = vec![0u8; n];
    if src.read_at(0, &mut head).is_err() {
        return Top::Unknown;
    }
    if paths::is_media_magic(&head) {
        return Top::Unknown;
    }
    let body = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&head);
    let trimmed: &[u8] = {
        let start = body.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(body.len());
        &body[start..]
    };
    if trimmed.is_empty() {
        return Top::Empty;
    }
    let lower: Vec<u8> = trimmed.iter().take(64).map(u8::to_ascii_lowercase).collect();
    if lower.starts_with(b"<!doctype html") || lower.starts_with(b"<html") {
        return Top::Html;
    }
    if trimmed[0] == b'{' || trimmed[0] == b'[' {
        return Top::Json;
    }
    // Text: valid UTF-8 (allowing a cut multi-byte char at the end) and no NULs.
    let valid = match std::str::from_utf8(body) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none(),
    };
    if valid && !body.contains(&0) { Top::Text } else { Top::Unknown }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchKind {
    Meta(SourceKind, &'static str),
    Whatsapp,
    E2ee,
    Html(Option<SourceKind>),
    Empty,
    Unknown,
}

struct Arch {
    entries: Vec<(String, Entry)>,
    kind: ArchKind,
}

fn zip_reason(e: ZipError) -> SkipReason {
    match e {
        ZipError::TooLarge | ZipError::TooManyEntries => SkipReason::TooLarge,
        ZipError::Unsupported => SkipReason::UnsupportedCompression,
        ZipError::Encrypted => SkipReason::EncryptedZip,
        ZipError::NotZip | ZipError::Truncated | ZipError::Corrupt | ZipError::Read(_) => SkipReason::Unreadable,
    }
}

fn is_wa_txt(p: &str) -> bool {
    let f = paths::file_name(p);
    f == "_chat.txt" || (f.ends_with(".txt") && f.starts_with("WhatsApp Chat"))
}

fn analyse(src: &mut dyn RandomAccess, name: &str, t: &Thresholds) -> Result<Arch, ZipError> {
    let raw = zipread::list(src, t.max_zip_entries)?;
    let mut entries: Vec<(String, Entry)> =
        raw.into_iter().filter(|e| !e.is_dir()).map(|e| (paths::normalize(&e.name), e)).collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.local_header_offset.cmp(&b.1.local_header_offset)));
    if entries.is_empty() {
        return Ok(Arch { entries, kind: ArchKind::Empty });
    }
    if entries.iter().any(|(p, _)| is_wa_txt(p)) {
        return Ok(Arch { entries, kind: ArchKind::Whatsapp });
    }
    let lname = name.to_ascii_lowercase();
    let (mut fb, mut ig) = (0i32, 0i32);
    let (mut json_n, mut html_n, mut classified) = (0, 0, 0);
    for (p, _) in &entries {
        let e = paths::ext(p);
        json_n += i32::from(e == "json");
        html_n += i32::from(e == "html" || e == "htm");
        if p.starts_with("your_facebook_activity/") {
            fb += 10;
        }
        if p.starts_with("your_instagram_activity/") {
            ig += 10;
        }
        let f = paths::file_name(p);
        let r = paths::rel(p);
        fb += 5 * i32::from(f.starts_with("profile_information."));
        ig += 5 * i32::from(f.starts_with("personal_information."));
        fb += 3 * i32::from(r.starts_with("comments_and_reactions/") || r.starts_with("posts/your_posts") || r.contains("friends"));
        ig += 3
            * i32::from(
                r.contains("followers_and_following/")
                    || r.starts_with("likes/liked_")
                    || r.starts_with("story_interactions/")
                    || r.contains("instagram_ads_and_businesses"),
            );
        if e == "json" && paths::classify(p, false).is_some() {
            classified += 1;
        }
    }
    fb += 2 * i32::from(lname.contains("facebook"));
    ig += 2 * i32::from(lname.contains("instagram"));
    let source = if ig > fb { SourceKind::Instagram } else { SourceKind::Facebook };
    if json_n == 0 && html_n > 0 {
        let s = (fb > 0 || ig > 0).then_some(source);
        return Ok(Arch { entries, kind: ArchKind::Html(s) });
    }
    if classified > 0 || fb > 0 || ig > 0 {
        let current = entries.iter().any(|(p, _)| p.starts_with("your_facebook_activity/") || p.starts_with("your_instagram_activity/"));
        let layout = if current { "current" } else { "legacy" };
        return Ok(Arch { entries, kind: ArchKind::Meta(source, layout) });
    }
    // No Meta paths: encrypted-Messenger chats zipped, or a WhatsApp .txt with another name.
    let kind = if let Some((_, e)) = entries.iter().find(|(p, _)| paths::ext(p) == "json") {
        let e = e.clone();
        match zipread::read_entry(src, &e, t.max_json_entry_bytes).ok().and_then(|b| json::load(&b).ok()) {
            Some(v) if meta::is_e2ee(&v) => ArchKind::E2ee,
            _ => ArchKind::Unknown,
        }
    } else if let Some((_, e)) = entries.iter().find(|(p, _)| paths::ext(p) == "txt") {
        let e = e.clone();
        let head = zipread::peek_entry(src, &e, 4096).unwrap_or_default();
        let text = String::from_utf8_lossy(&head);
        if text.lines().take(5).any(|l| whatsapp::header(l).is_some()) { ArchKind::Whatsapp } else { ArchKind::Unknown }
    } else {
        ArchKind::Unknown
    };
    Ok(Arch { entries, kind })
}

/// Read and parse one JSON entry with the size cap and a media-magic check.
fn load_entry(src: &mut dyn RandomAccess, e: &Entry, t: &Thresholds, repair: bool) -> Result<Value, SkipReason> {
    if e.uncompressed_size > t.max_json_entry_bytes {
        return Err(SkipReason::TooLarge); // honest header: refuse without inflating
    }
    let head = zipread::peek_entry(src, e, 16).map_err(zip_reason)?;
    if paths::is_media_magic(&head) {
        return Err(SkipReason::UnknownType);
    }
    let bytes = zipread::read_entry(src, e, t.max_json_entry_bytes).map_err(zip_reason)?;
    let mut v = json::load(&bytes)?;
    drop(bytes);
    if repair {
        json::repair(&mut v);
    }
    Ok(v)
}

fn load_whole(src: &mut dyn RandomAccess, t: &Thresholds) -> Result<Vec<u8>, SkipReason> {
    if src.len() > t.max_json_entry_bytes {
        return Err(SkipReason::TooLarge);
    }
    let mut buf = vec![0u8; src.len() as usize];
    src.read_at(0, &mut buf).map_err(|_| SkipReason::Unreadable)?;
    Ok(buf)
}

/// Cheap first pass: source, owner (from a profile file only) and export stem.
pub fn scan(input: &mut InputFile<'_>, opts: &ParseOptions<'_>) -> ScanInfo {
    let t = opts.thresholds;
    let mut info = ScanInfo { stem: paths::stem(input.name), ..ScanInfo::default() };
    match sniff(input.src) {
        Top::Zip => {
            let Ok(arch) = analyse(input.src, input.name, t) else { return info };
            match arch.kind {
                ArchKind::Meta(source, _) => {
                    info.source = Some(source);
                    info.owner_name = profile_in(input.src, &arch, source, t).map(|x| x.0);
                }
                ArchKind::Whatsapp => info.source = Some(SourceKind::Whatsapp),
                ArchKind::E2ee => {
                    info.source = Some(SourceKind::MessengerE2ee);
                    info.owner_name = e2ee_owner_from(input.src, &arch, t);
                }
                ArchKind::Html(s) => info.source = s,
                ArchKind::Empty | ArchKind::Unknown => {}
            }
        }
        Top::Json => {
            if let Ok(v) = load_whole(input.src, t).and_then(|b| json::load(&b))
                && meta::is_e2ee(&v)
            {
                info.source = Some(SourceKind::MessengerE2ee);
                info.owner_name = meta::e2ee_owner_guess(&v);
            }
        }
        Top::Text => info.source = Some(SourceKind::Whatsapp),
        Top::Html | Top::Empty | Top::Unknown => {}
    }
    info
}

fn profile_in(src: &mut dyn RandomAccess, arch: &Arch, source: SourceKind, t: &Thresholds) -> Option<(String, Option<String>)> {
    let want = if source == SourceKind::Instagram { Kind::IgProfile } else { Kind::FbProfile };
    let (_, e) = arch.entries.iter().find(|(p, _)| paths::classify(p, source == SourceKind::Instagram) == Some(want))?;
    let v = load_entry(src, e, t, true).ok()?;
    meta::profile_owner(&v)
}

/// Owner for a zipped e2ee download: most common per-chat guess (threadName rule), ties by name.
fn e2ee_owner_from(src: &mut dyn RandomAccess, arch: &Arch, t: &Thresholds) -> Option<String> {
    let mut votes: Vec<(String, u32)> = Vec::new();
    for (p, e) in &arch.entries {
        if paths::ext(p) != "json" {
            continue;
        }
        if let Some(g) = load_entry(src, e, t, false).ok().as_ref().and_then(meta::e2ee_owner_guess) {
            match votes.iter_mut().find(|v| v.0 == g) {
                Some(v) => v.1 += 1,
                None => votes.push((g, 1)),
            }
        }
    }
    votes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    votes.into_iter().next().map(|v| v.0)
}

/// FB/IG fallback owner: the one name present in every thread with 2+ participants (needs 2+ threads).
fn owner_from_threads(src: &mut dyn RandomAccess, arch: &Arch, ig: bool, t: &Thresholds) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Name {
        #[serde(default)]
        name: String,
    }
    #[derive(serde::Deserialize)]
    struct Parts {
        #[serde(default)]
        participants: Vec<Name>,
    }
    let mut counts: Vec<(String, u32)> = Vec::new();
    let mut threads = 0u32;
    for (p, e) in &arch.entries {
        if paths::classify(p, ig) != Some(Kind::Messages) || !paths::file_name(p).ends_with("message_1.json") {
            continue;
        }
        if e.uncompressed_size > t.max_json_entry_bytes {
            continue;
        }
        let Ok(bytes) = zipread::read_entry(src, e, t.max_json_entry_bytes) else { continue };
        let Ok(parts) = serde_json::from_slice::<Parts>(&bytes) else { continue };
        if parts.participants.len() < 2 {
            continue;
        }
        threads += 1;
        let mut seen: Vec<String> = parts.participants.iter().map(|n| repair_mojibake(&n.name).into_owned()).collect();
        seen.sort();
        seen.dedup();
        for n in seen {
            match counts.iter_mut().find(|c| c.0 == n) {
                Some(c) => c.1 += 1,
                None => counts.push((n, 1)),
            }
        }
    }
    let all: Vec<&(String, u32)> = counts.iter().filter(|c| c.1 == threads).collect();
    (threads >= 2 && all.len() == 1).then(|| all[0].0.clone())
}

pub fn parse_file(input: &mut InputFile<'_>, opts: &ParseOptions<'_>, progress: &mut dyn FnMut(u64)) -> Fragment {
    let t = opts.thresholds;
    let scan_info = ScanInfo { stem: paths::stem(input.name), ..ScanInfo::default() };
    let mut b = Builder::new(input.file_id, scan_info, t);
    let (source, layout) = match sniff(input.src) {
        Top::Empty => {
            b.skip(None, FileCategory::Other, SkipReason::Empty);
            (None, "")
        }
        Top::Unknown => {
            b.skip(None, FileCategory::Other, SkipReason::UnknownType);
            (None, "")
        }
        Top::Html => {
            b.skip(None, FileCategory::Other, SkipReason::HtmlExport);
            b.notice(NoticeCode::HtmlExport, None, None);
            (None, "")
        }
        Top::Json => loose_json(&mut b, input, opts),
        Top::Text => loose_text(&mut b, input, opts, progress),
        Top::Zip => archive(&mut b, input, opts, progress),
    };
    progress(input.src.len());
    b.finish(source, layout, input.sample)
}

fn loose_json(b: &mut Builder<'_>, input: &mut InputFile<'_>, opts: &ParseOptions<'_>) -> (Option<SourceKind>, &'static str) {
    let v = match load_whole(input.src, opts.thresholds).and_then(|x| json::load(&x)) {
        Ok(v) => v,
        Err(r) => {
            b.skip(None, FileCategory::E2eeMessages, r);
            return (None, "");
        }
    };
    if !meta::is_e2ee(&v) {
        b.skip(None, FileCategory::Other, SkipReason::UnrecognizedShape);
        return (None, "");
    }
    b.frag.model.files.bytes_read += input.src.len();
    b.frag.model.files.read += 1;
    b.owner = opts.owner_hint.map(str::to_owned).or_else(|| meta::e2ee_owner_guess(&v));
    meta::e2ee(b, &v, "<chat>.json");
    (Some(SourceKind::MessengerE2ee), "e2ee")
}

fn loose_text(
    b: &mut Builder<'_>,
    input: &mut InputFile<'_>,
    opts: &ParseOptions<'_>,
    progress: &mut dyn FnMut(u64),
) -> (Option<SourceKind>, &'static str) {
    let t = opts.thresholds;
    if input.src.len() > t.max_text_entry_bytes {
        b.skip(None, FileCategory::WhatsappChat, SkipReason::TooLarge);
        return (None, "");
    }
    let stem = paths::stem(input.name);
    let src = &mut *input.src;
    let len = src.len();
    let mut open = |f: &mut dyn FnMut(&[u8]) -> bool| -> Result<(), ZipError> {
        let mut off = 0u64;
        let mut buf = vec![0u8; zipread::CHUNK];
        while off < len {
            let n = (len - off).min(zipread::CHUNK as u64) as usize;
            src.read_at(off, &mut buf[..n])?;
            off += n as u64;
            progress(off);
            if !f(&buf[..n]) {
                break;
            }
        }
        Ok(())
    };
    match whatsapp::parse(b, &mut open, &stem, Some("<chat>.txt"), opts.tz, opts.choices) {
        Ok(layout) => {
            b.frag.model.files.read += 1;
            b.frag.model.files.bytes_read += len;
            (Some(SourceKind::Whatsapp), layout)
        }
        Err(e) => {
            b.skip(None, FileCategory::WhatsappChat, zip_reason(e));
            (None, "")
        }
    }
}

fn archive(
    b: &mut Builder<'_>,
    input: &mut InputFile<'_>,
    opts: &ParseOptions<'_>,
    progress: &mut dyn FnMut(u64),
) -> (Option<SourceKind>, &'static str) {
    let t = opts.thresholds;
    let arch = match analyse(input.src, input.name, t) {
        Ok(a) => a,
        Err(e) => {
            b.skip(None, FileCategory::Archive, zip_reason(e));
            return (None, "");
        }
    };
    match arch.kind {
        ArchKind::Empty => {
            b.skip(None, FileCategory::Archive, SkipReason::Empty);
            (None, "")
        }
        ArchKind::Unknown => {
            count_unused(b, &arch);
            b.skip(None, FileCategory::Archive, SkipReason::UnknownType);
            (None, "")
        }
        ArchKind::Html(s) => {
            count_unused(b, &arch);
            b.skip(None, FileCategory::Archive, SkipReason::HtmlExport);
            b.notice(NoticeCode::HtmlExport, s, None);
            (None, "")
        }
        ArchKind::Whatsapp => whatsapp_archive(b, input, &arch, opts, progress),
        ArchKind::E2ee => e2ee_archive(b, input, &arch, opts, progress),
        ArchKind::Meta(source, layout) => meta_archive(b, input, &arch, source, layout, opts, progress),
    }
}

fn count_unused(b: &mut Builder<'_>, arch: &Arch) {
    for (p, _) in &arch.entries {
        if paths::is_media(p) {
            b.frag.model.files.media_ignored += 1;
        } else {
            b.frag.model.files.not_used += 1;
        }
    }
}

fn whatsapp_archive(
    b: &mut Builder<'_>,
    input: &mut InputFile<'_>,
    arch: &Arch,
    opts: &ParseOptions<'_>,
    progress: &mut dyn FnMut(u64),
) -> (Option<SourceKind>, &'static str) {
    let t = opts.thresholds;
    let archive_stem = paths::stem(input.name);
    let mut layout = "";
    for (p, e) in &arch.entries {
        if paths::is_media(p) {
            b.frag.model.files.media_ignored += 1;
            continue;
        }
        if paths::ext(p) != "txt" {
            b.frag.model.files.not_used += 1;
            continue;
        }
        let f = paths::file_name(p);
        let stem = if f == "_chat.txt" { archive_stem.clone() } else { paths::stem(f) };
        let redacted = if f == "_chat.txt" { "_chat.txt" } else { "<chat>.txt" };
        let src = &mut *input.src;
        let mut open = |sink: &mut dyn FnMut(&[u8]) -> bool| -> Result<(), ZipError> {
            let mut s = EntryStream::open(src, e, t.max_text_entry_bytes)?;
            let mut last = 0;
            while let Some(c) = s.next_chunk()? {
                if !sink(c) {
                    break;
                }
                if s.consumed() >= last + (1 << 20) {
                    last = s.consumed();
                    progress(last);
                }
            }
            Ok(())
        };
        match whatsapp::parse(b, &mut open, &stem, Some(redacted), opts.tz, opts.choices) {
            Ok(l) => {
                layout = l;
                b.frag.model.files.read += 1;
                b.frag.model.files.bytes_read += e.uncompressed_size;
            }
            Err(err) => b.skip(Some(redacted), FileCategory::WhatsappChat, zip_reason(err)),
        }
    }
    if layout.is_empty() { (None, "") } else { (Some(SourceKind::Whatsapp), layout) }
}

fn e2ee_archive(
    b: &mut Builder<'_>,
    input: &mut InputFile<'_>,
    arch: &Arch,
    opts: &ParseOptions<'_>,
    progress: &mut dyn FnMut(u64),
) -> (Option<SourceKind>, &'static str) {
    let t = opts.thresholds;
    b.owner = opts.owner_hint.map(str::to_owned).or_else(|| e2ee_owner_from(input.src, arch, t));
    let mut done = 0u64;
    for (p, e) in &arch.entries {
        done += e.compressed_size;
        if paths::is_media(p) {
            b.frag.model.files.media_ignored += 1;
            continue;
        }
        if paths::ext(p) != "json" {
            b.frag.model.files.not_used += 1;
            continue;
        }
        match load_entry(input.src, e, t, false) {
            Ok(v) => {
                if meta::e2ee(b, &v, "<chat>.json") {
                    b.frag.model.files.read += 1;
                    b.frag.model.files.bytes_read += e.uncompressed_size;
                } else {
                    b.skip(Some("<chat>.json"), FileCategory::E2eeMessages, SkipReason::UnrecognizedShape);
                }
            }
            Err(r) => b.skip(Some("<chat>.json"), FileCategory::E2eeMessages, r),
        }
        progress(done);
    }
    (Some(SourceKind::MessengerE2ee), "e2ee")
}

fn meta_archive(
    b: &mut Builder<'_>,
    input: &mut InputFile<'_>,
    arch: &Arch,
    source: SourceKind,
    layout: &'static str,
    opts: &ParseOptions<'_>,
    progress: &mut dyn FnMut(u64),
) -> (Option<SourceKind>, &'static str) {
    let t = opts.thresholds;
    let ig = source == SourceKind::Instagram;
    let channel = if ig { Channel::Instagram } else { Channel::Messenger };
    let profile = profile_in(input.src, arch, source, t);
    b.frag.scan.owner_name = profile.as_ref().map(|x| x.0.clone());
    b.owner = profile
        .map(|x| x.0)
        .or_else(|| opts.owner_hint.map(str::to_owned))
        .or_else(|| owner_from_threads(input.src, arch, ig, t));
    let mut requests: Vec<&str> = Vec::new();
    let mut filtered: Vec<&str> = Vec::new();
    let mut done = 0u64;
    for (p, e) in &arch.entries {
        done += e.compressed_size;
        let ext = paths::ext(p);
        if paths::is_media(p) {
            b.frag.model.files.media_ignored += 1;
            continue;
        }
        if ext != "json" || paths::is_never_opened(p) {
            b.frag.model.files.not_used += 1;
            continue;
        }
        let Some(kind) = paths::classify(p, ig) else {
            b.frag.model.files.not_used += 1;
            continue;
        };
        if let Kind::SkippedThread { filtered: f } = kind {
            // count distinct thread folders, never read them
            let folder = p.rsplit('/').nth(1).unwrap_or("");
            let list = if f { &mut filtered } else { &mut requests };
            if !list.contains(&folder) {
                list.push(folder);
            }
            b.frag.model.files.not_used += 1;
            continue;
        }
        let redacted = paths::redact(p);
        let v = match load_entry(input.src, e, t, true) {
            Ok(v) => v,
            Err(SkipReason::UnknownType) => {
                b.frag.model.files.media_ignored += 1;
                continue;
            }
            Err(r) => {
                b.skip(Some(&redacted), kind.category(), r);
                continue;
            }
        };
        let ok = match kind {
            Kind::Messages => meta::messages(b, &v, channel, p, &redacted),
            // translated labels: the structure is fine even if no English "Name" label matched
            Kind::FbProfile | Kind::IgProfile => {
                meta::profile_owner(&v).is_some() || ["profile_v2", "profile", "profile_user"].iter().any(|k| v.get(*k).is_some())
            }
            _ => meta::other(b, &v, kind, source, &redacted),
        };
        if ok {
            b.frag.model.files.read += 1;
            b.frag.model.files.bytes_read += e.uncompressed_size;
        } else {
            b.skip(Some(&redacted), kind.category(), SkipReason::UnrecognizedShape);
        }
        progress(done);
    }
    if !requests.is_empty() {
        b.notice(NoticeCode::MessageRequestsSkipped, Some(source), Some(requests.len() as u32));
    }
    if !filtered.is_empty() {
        b.notice(NoticeCode::FilteredThreadsSkipped, Some(source), Some(filtered.len() as u32));
    }
    (Some(source), layout)
}

/// Mojibake repair (FORMATS.md): if every char <= U+00FF, reinterpret as bytes and strictly
/// decode UTF-8; keep the original on failure.
pub fn repair_mojibake(s: &str) -> std::borrow::Cow<'_, str> {
    if s.is_ascii() || s.chars().any(|c| u32::from(c) > 0xff) {
        return std::borrow::Cow::Borrowed(s);
    }
    let bytes: Vec<u8> = s.chars().map(|c| u32::from(c) as u8).collect();
    match String::from_utf8(bytes) {
        Ok(fixed) => std::borrow::Cow::Owned(fixed),
        Err(_) => std::borrow::Cow::Borrowed(s),
    }
}

/// Inverse of `repair_mojibake`: how Meta writes UTF-8 (samplegen, tests).
pub fn break_like_meta(s: &str) -> String {
    s.bytes().map(char::from).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn mojibake() {
        assert_eq!(super::repair_mojibake("Ã©"), "é");
        assert_eq!(super::repair_mojibake("é"), "é"); // lone 0xE9 is invalid UTF-8: kept
        assert_eq!(super::repair_mojibake("ð\u{9f}\u{98}\u{86}"), "😆");
        let s = "Zoë Δήμητρα 😆";
        assert_eq!(super::repair_mojibake(&super::break_like_meta(s)), s);
    }
}
