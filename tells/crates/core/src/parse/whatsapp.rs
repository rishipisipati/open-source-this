//! WhatsApp chat exports (`WhatsApp Chat with X.txt`, iPhone `_chat.txt`). Streamed line by
//! line, twice: pass 1 reads headers only (format, day/month order, participants, group
//! signals); pass 2 emits messages with features. Text is never kept beyond one message.

use super::build::{Builder, RawMsg};
use crate::ids::{hash_parts, key};
use crate::model::{
    AmbiguousDates, App, Channel, DateOrder, FileCategory, NoticeCode, Precision, SourceKind, ThreadKind, flags,
};
use crate::time::{TzTable, days_from_civil};
use crate::view::Choices;
use crate::zipread::ZipError;

/// What a pattern does to a message or line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Media,
    Sticker,
    Deleted,
    /// Trailing marker; stripped from the text before features.
    Edited,
    Call,
    /// Location / contact card / view-once: flagged as media, text never analysed.
    Opaque,
    /// System line that shows the chat is a group.
    Group,
    /// Any other system line (no sender).
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Exact,
    Prefix,
    Suffix,
    Contains,
}

/// The one pattern table (English first). `true` in the last column = applies to system
/// lines (no sender, or iPhone lines whose text starts with U+200E); `false` = message text.
pub const PATTERNS: &[(How, &str, Effect, bool)] = &[
    (How::Exact, "<Media omitted>", Effect::Media, false),
    (How::Exact, "sticker omitted", Effect::Sticker, false),
    (How::Exact, "<Sticker omitted>", Effect::Sticker, false),
    (How::Exact, "Contact card omitted", Effect::Opaque, false),
    (How::Suffix, "omitted", Effect::Media, false),
    (How::Suffix, "omitted>", Effect::Media, false),
    (How::Prefix, "<attached: ", Effect::Media, false),
    (How::Suffix, "(file attached)", Effect::Media, false),
    (How::Exact, "This message was deleted", Effect::Deleted, false),
    (How::Exact, "This message was deleted.", Effect::Deleted, false),
    (How::Exact, "You deleted this message", Effect::Deleted, false),
    (How::Exact, "You deleted this message.", Effect::Deleted, false),
    (How::Suffix, "<This message was edited>", Effect::Edited, false),
    (How::Prefix, "Missed voice call", Effect::Call, false),
    (How::Prefix, "Missed video call", Effect::Call, false),
    (How::Prefix, "Missed group voice call", Effect::Call, false),
    (How::Prefix, "Missed group video call", Effect::Call, false),
    (How::Exact, "Voice call", Effect::Call, false),
    (How::Exact, "Video call", Effect::Call, false),
    (How::Prefix, "location: ", Effect::Opaque, false),
    (How::Prefix, "Location: ", Effect::Opaque, false),
    (How::Prefix, "live location shared", Effect::Opaque, false),
    (How::Exact, "null", Effect::Opaque, false),
    (How::Exact, "Waiting for this message. This may take a while.", Effect::Opaque, false),
    (How::Contains, "Messages and calls are end-to-end encrypted", Effect::System, true),
    (How::Contains, "created group", Effect::Group, true),
    (How::Contains, "created this group", Effect::Group, true),
    (How::Contains, " added ", Effect::Group, true),
    (How::Contains, " removed ", Effect::Group, true),
    (How::Suffix, " left", Effect::Group, true),
    (How::Contains, "joined using this group's invite link", Effect::Group, true),
    (How::Contains, "changed the subject", Effect::Group, true),
    (How::Contains, "changed the group name", Effect::Group, true),
    (How::Contains, "changed this group's icon", Effect::Group, true),
    (How::Contains, "deleted this group's icon", Effect::Group, true),
    (How::Contains, "changed the group description", Effect::Group, true),
    (How::Contains, "changed this group's settings", Effect::Group, true),
    (How::Contains, "now an admin", Effect::Group, true),
    (How::Contains, "changed their phone number", Effect::System, true),
    (How::Contains, "changed to +", Effect::System, true),
    (How::Contains, "security code", Effect::System, true),
    (How::Contains, "is a contact", Effect::System, true),
    (How::Contains, "disappearing messages", Effect::System, true),
    (How::Contains, "Disappearing messages", Effect::System, true),
    (How::Contains, "message timer", Effect::System, true),
    (How::Contains, "pinned a message", Effect::System, true),
    (How::Contains, "business account", Effect::System, true),
    (How::Contains, "blocked this contact", Effect::System, true),
    (How::Contains, "Tap to learn more", Effect::System, true),
    (How::Prefix, "Missed voice call", Effect::System, true),
    (How::Prefix, "Missed video call", Effect::System, true),
];

pub fn classify(text: &str, system: bool) -> Option<Effect> {
    PATTERNS.iter().find_map(|&(how, pat, eff, sys)| {
        let hit = sys == system
            && match how {
                How::Exact => text == pat,
                How::Prefix => text.starts_with(pat),
                How::Suffix => text.ends_with(pat),
                How::Contains => text.contains(pat),
            };
        hit.then_some(eff)
    })
}

fn is_mark(c: char) -> bool {
    matches!(c, '\u{FEFF}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn trim_marks(s: &str) -> &str {
    s.trim_matches(|c: char| is_mark(c) || c.is_whitespace())
}

/// One parsed line header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub a: u16,
    pub b: u16,
    pub y: u16,
    /// first field was a 4-digit year (YYYY-MM-DD style)
    pub ymd: bool,
    pub h: u8,
    pub mi: u8,
    pub s: Option<u8>,
    pub iphone: bool,
    pub twelve_h: bool,
    /// byte range of the date token in the line, for prompt examples
    pub date_end: usize,
    pub date_start: usize,
    /// byte offset where `sender: text` (or the system text) starts
    pub rest: usize,
}

struct Cur<'a> {
    s: &'a str,
    i: usize,
}

impl Cur<'_> {
    fn peek(&self) -> Option<char> {
        self.s[self.i..].chars().next()
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += c.len_utf8();
            true
        } else {
            false
        }
    }
    fn num(&mut self, max_digits: usize) -> Option<(u16, usize)> {
        let start = self.i;
        let mut v: u16 = 0;
        while let Some(c) = self.peek().filter(char::is_ascii_digit) {
            if self.i - start >= max_digits {
                return None;
            }
            v = v * 10 + c as u16 - '0' as u16;
            self.i += 1;
        }
        let n = self.i - start;
        (n > 0).then_some((v, n))
    }
    fn spaces(&mut self) {
        while self.peek().is_some_and(|c| c == ' ' || c == '\u{202F}' || c == '\u{00A0}' || is_mark(c)) {
            self.i += self.peek().map_or(1, char::len_utf8);
        }
    }
}

/// Parse a line header. Returns None for continuation lines.
pub fn header(line: &str) -> Option<Header> {
    let mut c = Cur { s: line, i: 0 };
    while c.peek().is_some_and(is_mark) {
        c.i += c.peek().map_or(1, char::len_utf8);
    }
    let iphone = c.eat('[');
    let date_start = c.i;
    let (a, an) = c.num(4)?;
    let sep = c.peek().filter(|ch| matches!(ch, '/' | '.' | '-'))?;
    c.i += 1;
    let (b, _) = c.num(2)?;
    if !c.eat(sep) {
        return None;
    }
    let (y, yn) = c.num(4)?;
    let date_end = c.i;
    let ymd = an == 4;
    if !ymd && yn != 2 && yn != 4 {
        return None;
    }
    c.eat('.');
    c.eat(',');
    c.spaces();
    let (h, _) = c.num(2)?;
    if !c.eat(':') {
        return None;
    }
    let (mi, mn) = c.num(2)?;
    if mn != 2 {
        return None;
    }
    let s = if c.eat(':') { Some(c.num(2)?.0 as u8) } else { None };
    // optional AM/PM after a space, U+202F or U+00A0
    let save = c.i;
    c.spaces();
    let rest_tail = &line[c.i..];
    let mut twelve_h = false;
    let mut h = h;
    let mut ampm_len = 0;
    for (pat, pm) in [("AM", false), ("PM", true), ("am", false), ("pm", true), ("a.m.", false), ("p.m.", true), ("a. m.", false), ("p. m.", true)] {
        if rest_tail.starts_with(pat) {
            twelve_h = true;
            ampm_len = pat.len();
            if h > 12 || h == 0 {
                return None;
            }
            h = match (pm, h) {
                (false, 12) => 0,
                (true, 12) => 12,
                (true, x) => x + 12,
                (false, x) => x,
            };
            break;
        }
    }
    if twelve_h {
        c.i += ampm_len;
    } else {
        c.i = save;
    }
    if h > 23 || mi > 59 || s.is_some_and(|s| s > 59) {
        return None;
    }
    if iphone {
        if !c.eat(']') {
            return None;
        }
        c.spaces();
    } else {
        c.spaces();
        if !(c.eat('-') || c.eat('–')) {
            return None;
        }
        c.spaces();
    }
    // plausibility of the date fields (order decided later)
    if ymd {
        if !(1..=12).contains(&b) || !(1..=31).contains(&y) {
            return None;
        }
    } else if a == 0 || b == 0 || a > 31 || b > 31 || (a > 12 && b > 12) {
        return None;
    }
    Some(Header { a, b, y, ymd, h: h as u8, mi: mi as u8, s, iphone, twelve_h, date_start, date_end, rest: c.i })
}

/// Line → (sender, text, text-starts-with-mark). `None` sender = system line.
fn split_rest(rest: &str) -> (Option<&str>, &str, bool) {
    match rest.find(": ") {
        Some(i) if i > 0 && i <= 120 && classify(&rest[..i], true).is_none() => {
            let text = &rest[i + 2..];
            let marked = text.starts_with(|c: char| is_mark(c));
            (Some(trim_marks(&rest[..i])), trim_marks(text), marked)
        }
        _ => (None, trim_marks(rest), true),
    }
}

/// "+351 912 345 678" and friends: never stored as a name.
pub fn phone_like(s: &str) -> bool {
    let digits = s.chars().filter(char::is_ascii_digit).count();
    digits >= 6 && s.chars().all(|c| c.is_ascii_digit() || " +-().".contains(c) || is_mark(c) || c == '\u{00A0}')
}

/// Calendar validation and conversion of (y, m, d) to an epoch day.
fn epoch_day(y: u16, m: u16, d: u16) -> Option<i64> {
    let y = if y < 100 { 2000 + i32::from(y) } else { i32::from(y) };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let day = days_from_civil(y, m as u8, d as u8);
    (crate::time::civil_from_days(day) == (y, m as u8, d as u8)).then_some(day)
}

fn ymd_of(h: &Header, order: Order) -> (u16, u16, u16) {
    match order {
        Order::Ymd => (h.a, h.b, h.y),
        Order::Dmy => (h.y, h.b, h.a),
        Order::Mdy => (h.y, h.a, h.b),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Order {
    Dmy,
    Mdy,
    Ymd,
}

/// A re-readable stream of decompressed chunks; called once per pass. The callback returns
/// false to stop early.
pub type Open<'s> = dyn FnMut(&mut dyn FnMut(&[u8]) -> bool) -> Result<(), ZipError> + 's;

/// Feed each line (without `\r\n`) to `f`. Invalid UTF-8 is replaced. Stops if `f` is false.
pub fn lines(open: &mut Open<'_>, f: &mut dyn FnMut(&str) -> bool) -> Result<(), ZipError> {
    let mut pending: Vec<u8> = Vec::new();
    let mut go = true;
    let emit = |raw: &[u8], f: &mut dyn FnMut(&str) -> bool| -> bool {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        match std::str::from_utf8(raw) {
            Ok(s) => f(s),
            Err(_) => f(&String::from_utf8_lossy(raw)),
        }
    };
    open(&mut |chunk: &[u8]| {
        if !go {
            return false;
        }
        let mut start = 0;
        for (i, &b) in chunk.iter().enumerate() {
            if b == b'\n' {
                if pending.is_empty() {
                    go = emit(&chunk[start..i], f);
                } else {
                    pending.extend_from_slice(&chunk[start..i]);
                    go = emit(&pending, f);
                    pending.clear();
                }
                start = i + 1;
                if !go {
                    return false;
                }
            }
        }
        pending.extend_from_slice(&chunk[start..]);
        // a single line longer than 16 MiB is not a chat line: flush it as one
        if pending.len() > 16 << 20 {
            go = emit(&pending, f);
            pending.clear();
        }
        go
    })?;
    if go && !pending.is_empty() {
        emit(&pending, f);
    }
    Ok(())
}

/// Chat title from a file or archive name.
pub fn title_from_name(stem: &str) -> String {
    let s = stem.trim();
    for p in ["WhatsApp Chat with ", "WhatsApp Chat - ", "WhatsApp Chat – ", "WhatsApp chat with "] {
        if let Some(r) = s.strip_prefix(p) {
            return r.trim().to_owned();
        }
    }
    s.to_owned()
}

#[derive(Default)]
struct Probe {
    headers: u64,
    unrecognized: u32,
    before_first: bool,
    ev_dmy: bool,
    ev_mdy: bool,
    ymd: bool,
    back_dmy: u32,
    back_mdy: u32,
    prev_dmy: (u16, u16, u16),
    prev_mdy: (u16, u16, u16),
    iphone: u64,
    twelve: u64,
    with_seconds: u64,
    senders: Vec<String>,
    group: bool,
    examples: Vec<String>,
}

/// Parse one chat. `name_stem` is the chat's file stem (or the archive stem for `_chat.txt`).
pub fn parse(
    b: &mut Builder<'_>,
    open: &mut Open<'_>,
    name_stem: &str,
    path: Option<&str>,
    tz: &TzTable,
    choices: &Choices,
) -> Result<&'static str, ZipError> {
    // ---------------- pass 1: headers only ----------------
    let mut p = Probe { before_first: true, ..Probe::default() };
    lines(open, &mut |line| {
        let Some(h) = header(line) else {
            if p.before_first && !trim_marks(line).is_empty() {
                p.unrecognized += 1;
            }
            return true;
        };
        p.before_first = false;
        p.headers += 1;
        if h.iphone {
            p.iphone += 1;
        }
        if h.twelve_h {
            p.twelve += 1;
        }
        if h.s.is_some() {
            p.with_seconds += 1;
        }
        if h.ymd {
            p.ymd = true;
        } else {
            p.ev_dmy |= h.a > 12;
            p.ev_mdy |= h.b > 12;
            let kd = (h.y, h.b, h.a);
            let km = (h.y, h.a, h.b);
            if kd < p.prev_dmy {
                p.back_dmy += 1;
            }
            if km < p.prev_mdy {
                p.back_mdy += 1;
            }
            p.prev_dmy = kd;
            p.prev_mdy = km;
            if p.examples.len() < 3 && h.a != h.b {
                let tok = &line[h.date_start..h.date_end];
                if !p.examples.iter().any(|e| e == tok) {
                    p.examples.push(tok.to_owned());
                }
            }
        }
        let (sender, text, marked) = split_rest(&line[h.rest..]);
        match sender {
            Some(s) if !(h.iphone && marked && classify(text, true).is_some()) => {
                if !s.is_empty() && !p.senders.iter().any(|x| x == s) && p.senders.len() < 2048 {
                    p.senders.push(s.to_owned());
                }
            }
            _ => match classify(text, true) {
                Some(Effect::Group) => p.group = true,
                Some(_) => {}
                None => p.unrecognized += 1,
            },
        }
        true
    })?;

    // ---------------- decide format ----------------
    let iphone = p.iphone * 2 > p.headers;
    let layout = if iphone {
        "iphone"
    } else if p.twelve * 2 > p.headers {
        "android_12h"
    } else {
        "android_24h"
    };
    let precision = if p.with_seconds * 2 > p.headers { Precision::Seconds } else { Precision::Minutes };
    let title = title_from_name(name_stem);
    let mut sorted = p.senders.clone();
    sorted.sort();
    let identity = format!("{name_stem}\u{0}{}", sorted.join("\u{0}"));
    let conv = hash_parts(&[b"whatsapp", identity.as_bytes()]);
    let kind = if p.senders.len() > 2 || p.group { ThreadKind::Group } else { ThreadKind::OneToOne };

    // people (phone numbers become "Unsaved number N", identity scoped to this chat)
    let mut unsaved = 0u32;
    let mut people = Vec::with_capacity(p.senders.len());
    for s in &p.senders {
        let idx = if phone_like(s) {
            unsaved += 1;
            let ident = format!("unsaved\u{0}{identity}\u{0}{unsaved}");
            b.person_with_identity(App::Whatsapp, &ident, &format!("Unsaved number {unsaved}"), None)
        } else {
            b.person(App::Whatsapp, s, None)
        };
        people.push(idx);
    }
    let tkey = super::build::thread_key(Channel::Whatsapp, &identity);
    let tkey_str = key('t', tkey);
    let me = choices
        .me
        .iter()
        .find(|c| c.thread_key == tkey_str)
        .and_then(|c| c.person_key.as_deref())
        .and_then(|pk| people.iter().copied().find(|&i| b.frag.model.people.get(i as usize).is_some_and(|x| key('p', x.key) == pk)));
    let thread = b.thread(Channel::Whatsapp, &identity, kind, &title, people.clone(), precision, me);

    if p.unrecognized > 0 {
        b.notice(NoticeCode::UnrecognizedWhatsappLines, Some(SourceKind::Whatsapp), Some(p.unrecognized));
    }
    b.notice(NoticeCode::WhatsappMayBeCut, Some(SourceKind::Whatsapp), None);
    b.notice(NoticeCode::TimezoneAssumed, Some(SourceKind::Whatsapp), None);
    if !iphone && precision == Precision::Minutes {
        b.notice(NoticeCode::AndroidMinutePrecision, Some(SourceKind::Whatsapp), None);
    }
    if p.headers == 0 {
        b.skip(path, FileCategory::WhatsappChat, crate::model::SkipReason::UnrecognizedShape);
        return Ok(layout);
    }

    let inferred = if p.ymd {
        Some(Order::Ymd)
    } else {
        match (p.ev_dmy, p.ev_mdy) {
            (true, false) => Some(Order::Dmy),
            (false, true) => Some(Order::Mdy),
            _ if p.back_dmy == 0 && p.back_mdy > 0 => Some(Order::Dmy),
            _ if p.back_mdy == 0 && p.back_dmy > 0 => Some(Order::Mdy),
            (true, true) if p.back_dmy != p.back_mdy => {
                Some(if p.back_dmy < p.back_mdy { Order::Dmy } else { Order::Mdy })
            }
            _ => None,
        }
    };
    let file_id = b.frag.file_id.clone();
    let order = match inferred {
        Some(o) => o,
        None => {
            let answer = choices.date_order.iter().find(|c| c.file_id == file_id).map(|c| c.order);
            b.model().ambiguous.push(AmbiguousDates { file_id, examples: p.examples.clone(), answer });
            match answer {
                Some(DateOrder::Dmy) => Order::Dmy,
                Some(DateOrder::Mdy) => Order::Mdy,
                None => return Ok(layout),
            }
        }
    };

    // ---------------- pass 2: messages ----------------
    let mut text = String::new();
    let mut cur: Option<(i64, u32, bool)> = None; // (ts ms, sender idx, opaque-from-system)
    let mut cur_flags = 0u16;
    let mut bad = 0usize;
    let sender_idx = |name: &str| p.senders.iter().position(|x| x == name).and_then(|i| people.get(i).copied());
    let flush = |b: &mut Builder<'_>, cur: &mut Option<(i64, u32, bool)>, text: &mut String, fl: u16| {
        if let Some((ts, sender, opaque)) = cur.take() {
            let mut f = fl;
            if me == Some(sender) {
                f |= flags::FROM_OWNER;
            }
            let mut opaque = opaque;
            let mut body: &str = text.as_str();
            if let Some(stripped) = body.strip_suffix("<This message was edited>") {
                f |= flags::EDITED;
                body = stripped.trim_end();
            }
            match classify(body, false) {
                Some(Effect::Media) => {
                    f |= flags::MEDIA;
                    opaque = true;
                }
                Some(Effect::Sticker) => {
                    f |= flags::MEDIA | flags::STICKER;
                    opaque = true;
                }
                Some(Effect::Deleted) => f |= flags::UNSENT,
                Some(Effect::Call) => f |= flags::CALL,
                Some(Effect::Opaque) => {
                    f |= flags::MEDIA;
                    opaque = true;
                }
                _ => {}
            }
            b.add_msg(RawMsg {
                ts,
                thread,
                sender,
                text: body,
                flags: f,
                reactions: 0,
                opaque,
                conv,
                hash_ts: ts - ts.rem_euclid(60_000),
            });
            // overwrite before reuse so text does not linger in the buffer
            let n = text.len();
            text.clear();
            text.extend(std::iter::repeat_n(' ', n));
            text.clear();
        }
    };
    lines(open, &mut |line| {
        let Some(h) = header(line) else {
            if cur.is_some() {
                text.push('\n');
                text.push_str(line);
            }
            return true;
        };
        flush(b, &mut cur, &mut text, cur_flags);
        cur_flags = 0;
        let (sender, body, marked) = split_rest(&line[h.rest..]);
        let Some(sender) = sender.filter(|_| !(h.iphone && marked && classify(body, true).is_some())) else {
            return true; // system line
        };
        let (y, m, d) = ymd_of(&h, order);
        let Some(day) = epoch_day(y, m, d) else {
            bad += 1;
            return true;
        };
        let local_s = day * 86_400 + i64::from(h.h) * 3600 + i64::from(h.mi) * 60 + i64::from(h.s.unwrap_or(0));
        let ts = tz.local_to_utc(local_s) * 1000;
        let Some(si) = sender_idx(sender) else {
            return true;
        };
        cur = Some((ts, si, false));
        text.push_str(body);
        true
    })?;
    flush(b, &mut cur, &mut text, cur_flags);
    if bad > 0 {
        b.bad_record(path, FileCategory::WhatsappChat, crate::model::SkipReason::UnrecognizedShape, 0);
    }
    Ok(layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers() {
        let h = header("1/3/25, 7:22\u{202F}PM - Alice: hi").unwrap();
        assert_eq!((h.a, h.b, h.y, h.h, h.mi, h.twelve_h, h.iphone), (1, 3, 25, 19, 22, true, false));
        let h = header("\u{200E}[03/01/2025, 19:22:10] Alice: \u{200E}image omitted").unwrap();
        assert_eq!((h.a, h.b, h.y, h.h, h.s, h.iphone), (3, 1, 2025, 19, Some(10), true));
        let h = header("\u{FEFF}13.01.25, 07:05 - Bob: ok").unwrap();
        assert_eq!((h.a, h.h), (13, 7));
        let h = header("12/25/24, 12:05\u{00A0}a.m. - X: y").unwrap();
        assert_eq!(h.h, 0);
        assert!(header("hello there 1/2/3").is_none());
        assert!(header("1/3/25 is a date - but no time").is_none());
        let (s, t, _) = split_rest("Alice: hi: there");
        assert_eq!((s, t), (Some("Alice"), "hi: there"));
    }

    #[test]
    fn pattern_table() {
        assert_eq!(classify("<Media omitted>", false), Some(Effect::Media));
        assert_eq!(classify("image omitted", false), Some(Effect::Media));
        assert_eq!(classify("sticker omitted", false), Some(Effect::Sticker));
        assert_eq!(classify("<attached: 00000012-PHOTO-2025-01-03.jpg>", false), Some(Effect::Media));
        assert_eq!(classify("This message was deleted", false), Some(Effect::Deleted));
        assert_eq!(classify("Alice added Bob", true), Some(Effect::Group));
        assert_eq!(classify("I added sugar", false), None);
        assert!(phone_like("+351 912 345 678"));
        assert!(!phone_like("Maya Okafor"));
    }
}
