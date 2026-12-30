//! Turn the world into export files, in the shapes docs/FORMATS.md describes.

use serde_json::{Value, json};
use tells_core::zipread::ZipWriter;

use crate::world::{self, ActKind, Ch, Ev, Kind, OWNER, OWNER_IG, World};

pub const LEVEL: u8 = 6;

/// Meta's double encoding: every string and key written as its UTF-8 bytes in \u00XX escapes.
pub fn meta_json(v: &Value) -> Vec<u8> {
    fn breakv(v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(tells_core::parse::break_like_meta(s)),
            Value::Array(a) => Value::Array(a.iter().map(breakv).collect()),
            Value::Object(m) => {
                Value::Object(m.iter().map(|(k, x)| (tells_core::parse::break_like_meta(k), breakv(x))).collect())
            }
            other => other.clone(),
        }
    }
    let s = serde_json::to_string_pretty(&breakv(v)).unwrap_or_default();
    let mut out = String::with_capacity(s.len() + s.len() / 8);
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            out.push_str(&format!("\\u{:04x}", u32::from(c)));
        }
    }
    out.into_bytes()
}

fn secs(ms: i64) -> i64 {
    ms / 1000
}

/// Tiny stand-in "photo" (JPEG magic + padding): proves media is listed, never decompressed.
pub const FAKE_JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 0xFF, 0xD9];

// ---------------- Facebook / Instagram messages ----------------

fn meta_message(w: &World, e: &Ev, dir_prefix: &str) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("sender_name".into(), json!(world::sender_name(w, e.sender)));
    m.insert("timestamp_ms".into(), json!(e.ts));
    match e.kind {
        Kind::Text | Kind::Edited => {
            m.insert("content".into(), json!(e.text));
        }
        Kind::Link => {
            m.insert("content".into(), json!(e.text));
            m.insert("share".into(), json!({"link": e.text}));
        }
        Kind::Photo => {
            m.insert("photos".into(), json!([{"uri": format!("{dir_prefix}/photos/{}.jpg", e.ts % 100_000), "creation_timestamp": secs(e.ts)}]));
        }
        Kind::Sticker => {
            m.insert("sticker".into(), json!({"uri": "your_facebook_activity/messages/stickers_used/sticker.png"}));
        }
        Kind::Unsent => {
            m.insert("is_unsent".into(), json!(true));
        }
        Kind::Call => {
            m.insert("content".into(), json!("Call ended"));
            m.insert("call_duration".into(), json!(60 + e.ts % 600));
        }
    }
    if e.reaction {
        let actor = if e.sender == 0 { world::sender_name(w, w.threads[e.thread].members[1]) } else { OWNER };
        m.insert("reactions".into(), json!([{"reaction": "❤", "actor": actor}]));
    }
    m.insert("is_geoblocked_for_viewer".into(), json!(false));
    Value::Object(m)
}

/// `message_N.json` files for one thread (newest first, `per_file` messages each).
fn thread_files(w: &World, t: usize, root: &str, filter: &dyn Fn(&Ev) -> bool, per_file: usize) -> Vec<(String, Vec<u8>)> {
    let th = &w.threads[t];
    let mut msgs: Vec<&Ev> = w.msgs.iter().filter(|e| e.thread == t && filter(e)).collect();
    if msgs.is_empty() {
        return Vec::new();
    }
    msgs.reverse();
    let dir = format!("{root}messages/{}/{}", th.folder, th.dir);
    let parts: Vec<Value> = th.members.iter().map(|&p| json!({"name": world::sender_name(w, p)})).collect();
    let mut out = Vec::new();
    for (i, chunk) in msgs.chunks(per_file).enumerate() {
        let v = json!({
            "participants": parts,
            "messages": chunk.iter().map(|e| meta_message(w, e, &dir)).collect::<Vec<_>>(),
            "title": th.title,
            "is_still_participant": true,
            "thread_path": format!("{}/{}", th.folder, th.dir),
            "magic_words": [],
        });
        out.push((format!("{dir}/message_{}.json", i + 1), meta_json(&v)));
    }
    if msgs.iter().any(|e| e.kind == Kind::Photo) {
        out.push((format!("{dir}/photos/1001.jpg"), FAKE_JPEG.to_vec()));
    }
    out
}

/// Which slice of time a variant covers.
#[derive(Clone, Copy)]
pub struct Span {
    pub until_ms: i64,
}

impl Span {
    pub fn all() -> Self {
        Span { until_ms: i64::MAX }
    }
    fn ok(self, ts: i64) -> bool {
        ts < self.until_ms
    }
}

// ---------------- Facebook ----------------

/// All Facebook export entries (path, bytes). `root` = "your_facebook_activity/" (current) or "" (legacy).
pub fn facebook_entries(w: &World, legacy: bool, span: Span) -> Vec<(String, Vec<u8>)> {
    let act = if legacy { "" } else { "your_facebook_activity/" };
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, th) in w.threads.iter().enumerate() {
        if th.ch == Ch::Messenger {
            out.extend(thread_files(w, i, act, &|e| span.ok(e.ts), 1000));
        }
    }
    let acts = |k: ActKind| w.acts.iter().filter(move |a| a.kind == k && span.ok(a.ts));
    let posts: Vec<Value> = acts(ActKind::FbPost)
        .map(|a| json!({"timestamp": secs(a.ts), "data": [{"post": "Fim de semana na serra ⛰️"}], "title": "Ines Duarte updated her status."}))
        .collect();
    out.push((format!("{act}posts/your_posts__check_ins_photos_and_videos_1.json"), meta_json(&Value::Array(posts))));
    let comments: Vec<Value> = acts(ActKind::FbComment)
        .map(|a| {
            json!({"timestamp": secs(a.ts), "data": [{"comment": {"timestamp": secs(a.ts), "comment": "Que bonito! 😍", "author": OWNER}}],
                "title": format!("{OWNER} commented on {}'s post.", a.target)})
        })
        .collect();
    out.push((format!("{act}comments_and_reactions/comments.json"), meta_json(&json!({"comments_v2": comments}))));
    let likes: Vec<Value> = w
        .acts
        .iter()
        .filter(|a| matches!(a.kind, ActKind::FbLike | ActKind::FbReaction) && span.ok(a.ts))
        .map(|a| {
            let (verb, reaction) = if a.kind == ActKind::FbLike { ("likes", "LIKE") } else { ("reacted to", "LOVE") };
            json!({"timestamp": secs(a.ts), "data": [{"reaction": {"reaction": reaction, "actor": OWNER}}],
                "title": format!("{OWNER} {verb} {}'s post.", a.target)})
        })
        .collect();
    out.push((format!("{act}comments_and_reactions/likes_and_reactions_1.json"), meta_json(&Value::Array(likes))));
    let friends: Vec<Value> = acts(ActKind::Friend).map(|a| json!({"name": a.target, "timestamp": secs(a.ts)})).collect();
    let friends_path = if legacy { "friends_and_followers/friends.json" } else { "connections/friends/your_friends.json" };
    out.push((friends_path.into(), meta_json(&json!({"friends_v2": friends}))));
    let adv: Vec<Value> = world::ADVERTISERS
        .iter()
        .map(|a| json!({"advertiser_name": a, "has_data_file_custom_audience": true, "has_remarketing_custom_audience": false}))
        .collect();
    out.push(("ads_information/advertisers_using_your_activity_or_information.json".into(), meta_json(&json!({"custom_audiences_all_types_v2": adv}))));
    let interests_path =
        if legacy { "other_logged_information/ads_interests.json" } else { "logged_information/other_logged_information/ads_interests.json" };
    out.push((interests_path.into(), meta_json(&json!({"topics_v2": world::FB_INTERESTS}))));
    let profile_path =
        if legacy { "profile_information/profile_information.json" } else { "personal_information/profile_information/profile_information.json" };
    // Email and phone are present (as in real exports) and must never be extracted.
    out.push((
        profile_path.into(),
        meta_json(&json!({"profile_v2": {"name": {"full_name": OWNER, "first_name": "Ines", "last_name": "Duarte"},
            "emails": {"emails": ["ines.duarte@example.com"]}, "phone_numbers": [{"phone_number": "+351 900 000 001"}],
            "registration_timestamp": 1_230_000_000}})),
    ));
    // Never opened: login IPs (documentation range only).
    out.push((
        "security_and_login_information/logins_and_logouts.json".into(),
        meta_json(&json!({"account_accesses_v2": [{"action": "Login", "timestamp": 1_700_000_000, "ip_address": "192.0.2.10"}]})),
    ));
    out.push(("preferences/language_and_locale.json".into(), meta_json(&json!({"language_and_locale_v2": []}))));
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Encrypted Messenger download: one JSON per chat, already UTF-8.
pub fn e2ee_entries(w: &World) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for th in w.threads.iter().enumerate().filter(|(_, t)| t.ch == Ch::E2ee) {
        let (i, th) = th;
        let msgs: Vec<Value> = w
            .msgs
            .iter()
            .filter(|e| e.thread == i)
            .map(|e| {
                let media = if e.kind == Kind::Photo { json!([{"uri": "media/photo.jpg"}]) } else { json!([]) };
                let reactions = if e.reaction { json!([{"actor": if e.sender == 0 { th.title } else { OWNER }, "reaction": "😆"}]) } else { json!([]) };
                json!({"isUnsent": e.kind == Kind::Unsent, "media": media, "senderName": world::sender_name(w, e.sender),
                    "text": if matches!(e.kind, Kind::Text | Kind::Link | Kind::Edited) { e.text.as_str() } else { "" },
                    "reactions": reactions, "timestamp": e.ts,
                    "type": match e.kind { Kind::Call => "call", Kind::Sticker => "sticker", Kind::Photo => "media", _ => "text" }})
            })
            .collect();
        let names: Vec<&str> = th.members.iter().map(|&p| world::sender_name(w, p)).collect();
        let v = json!({"participants": names, "threadName": th.dir, "messages": msgs});
        out.push((format!("{}.json", th.dir), serde_json::to_vec_pretty(&v).unwrap_or_default()));
    }
    out
}

// ---------------- Instagram ----------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IgStyle {
    /// older shapes and layout: folders at the root, A records, `content/`
    Older,
    /// 2026: `your_instagram_activity/`, C records, following.json username in title only
    Y2026,
    /// 2026 shapes with Portuguese labels (tests the structural fallback)
    Translated,
}

struct L {
    time: &'static str,
    owner: &'static str,
    name: &'static str,
    username: &'static str,
    url: &'static str,
    comment: &'static str,
    media_owner: &'static str,
    interest: &'static str,
    advertiser: &'static str,
}

const EN: L = L {
    time: "Time",
    owner: "Owner",
    name: "Name",
    username: "Username",
    url: "URL",
    comment: "Comment",
    media_owner: "Media Owner",
    interest: "Interest",
    advertiser: "Advertiser name",
};
const PT: L = L {
    time: "Hora",
    owner: "Proprietário",
    name: "Nome",
    username: "Nome de utilizador",
    url: "Endereço",
    comment: "Comentário",
    media_owner: "Proprietário da publicação",
    interest: "Interesse",
    advertiser: "Nome do anunciante",
};

fn c_record(l: &L, ts: i64, acct: &str) -> Value {
    json!({"timestamp": secs(ts), "media": [], "label_values": [
        {"label": l.url, "value": format!("https://www.instagram.com/p/{}/", ts % 1_000_000)},
        {"title": l.owner, "dict": [{"dict": [
            {"label": l.url, "value": format!("https://www.instagram.com/{acct}")},
            {"label": l.name, "value": acct.replace('.', " ")},
            {"label": l.username, "value": acct}]}]}],
        "fbid": format!("{}", ts % 9_999_999)})
}

fn a_record(title: &str, value: Option<&str>, href: &str, ts: i64) -> Value {
    let mut item = serde_json::Map::new();
    item.insert("href".into(), json!(href));
    if let Some(v) = value {
        item.insert("value".into(), json!(v));
    }
    item.insert("timestamp".into(), json!(secs(ts)));
    json!({"title": title, "media_list_data": [], "string_list_data": [Value::Object(item)]})
}

pub fn instagram_entries(w: &World, style: IgStyle, span: Span) -> Vec<(String, Vec<u8>)> {
    let older = style == IgStyle::Older;
    let l = if style == IgStyle::Translated { &PT } else { &EN };
    let act = if older { "" } else { "your_instagram_activity/" };
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, th) in w.threads.iter().enumerate() {
        if th.ch == Ch::Instagram {
            out.extend(thread_files(w, i, act, &|e| span.ok(e.ts), 1000));
        }
    }
    let acts = |k: ActKind| w.acts.iter().filter(move |a| a.kind == k && span.ok(a.ts));
    // likes
    let likes: Vec<Value> = if older {
        acts(ActKind::IgLike).map(|a| a_record(&a.target, Some("👍"), "https://www.instagram.com/p/x/", a.ts)).collect()
    } else {
        acts(ActKind::IgLike).map(|a| c_record(l, a.ts, &a.target)).collect()
    };
    let likes_v = if older { json!({"likes_media_likes": likes}) } else { Value::Array(likes) };
    out.push((format!("{act}likes/liked_posts.json"), meta_json(&likes_v)));
    out.push((format!("{act}likes/liked_comments.json"), meta_json(&json!({"likes_comment_likes": []}))));
    // comments (B)
    let comments: Vec<Value> = acts(ActKind::IgComment)
        .map(|a| {
            let mut m = serde_json::Map::new();
            m.insert(l.comment.into(), json!({"value": "Que lindo 😍 parabéns!"}));
            m.insert(l.media_owner.into(), json!({"value": a.target}));
            m.insert(l.time.into(), json!({"timestamp": secs(a.ts)}));
            json!({"string_map_data": Value::Object(m)})
        })
        .collect();
    out.push((format!("{act}comments/post_comments_1.json"), meta_json(&Value::Array(comments))));
    // posts
    let posts: Vec<Value> = acts(ActKind::IgPost)
        .map(|a| json!({"media": [{"uri": "media/posts/202001/1.jpg", "creation_timestamp": secs(a.ts), "title": "Domingo ☀️"}]}))
        .collect();
    let posts_path = if older { "content/posts_1.json".to_owned() } else { format!("{act}media/posts_1.json") };
    out.push((posts_path, meta_json(&Value::Array(posts))));
    // stories
    if !older {
        let sl: Vec<Value> = acts(ActKind::IgStoryLike).map(|a| c_record(l, a.ts, &a.target)).collect();
        out.push((format!("{act}story_interactions/story_likes.json"), meta_json(&Value::Array(sl))));
        // views: last 90 days only
        for (k, file) in [(ActKind::IgPostView, "posts_viewed"), (ActKind::IgVideoView, "videos_watched"), (ActKind::IgAdView, "ads_viewed")] {
            let v: Vec<Value> = acts(k).map(|a| c_record(l, a.ts, &a.target)).collect();
            out.push((format!("ads_information/ads_and_topics/{file}.json"), meta_json(&Value::Array(v))));
        }
        let adv = json!({"label_values": [{"label": l.advertiser, "vec": world::ADVERTISERS.iter().map(|a| json!({"value": a})).collect::<Vec<_>>()}]});
        out.push(("ads_information/instagram_ads_and_businesses/advertisers_using_your_activity_or_information.json".into(), meta_json(&adv)));
        let ints = json!({"label_values": [{"label": l.interest, "vec": world::IG_INTERESTS.iter()
            .map(|i| json!({"value": format!("The user might be interested in {i}")})).collect::<Vec<_>>()}]});
        out.push((format!("{act}ai/interest_categories.json"), meta_json(&ints)));
    }
    // followers / following
    let fp = if older { "followers_and_following" } else { "connections/followers_and_following" };
    let followers: Vec<Value> =
        acts(ActKind::IgFollower).map(|a| a_record("", Some(&a.target), &format!("https://www.instagram.com/{}", a.target), a.ts)).collect();
    out.push((format!("{fp}/followers_1.json"), meta_json(&Value::Array(followers))));
    let following: Vec<Value> = acts(ActKind::IgFollow)
        .map(|a| {
            let href = format!("https://www.instagram.com/_u/{}", a.target);
            if older { a_record("", Some(&a.target), &href, a.ts) } else { a_record(&a.target, None, &href, a.ts) }
        })
        .collect();
    out.push((format!("{fp}/following.json"), meta_json(&json!({"relationships_following": following}))));
    // profile (email/phone present and never extracted)
    let mut sm = serde_json::Map::new();
    sm.insert(l.name.into(), json!({"value": OWNER, "href": ""}));
    sm.insert(l.username.into(), json!({"value": OWNER_IG, "href": ""}));
    sm.insert("Email".into(), json!({"value": "ines.duarte@example.com", "href": ""}));
    sm.insert("Phone Number".into(), json!({"value": "+351 900 000 001", "href": ""}));
    let prof_path =
        if older { "personal_information/personal_information.json" } else { "personal_information/personal_information/personal_information.json" };
    out.push((prof_path.into(), meta_json(&json!({"profile_user": [{"media_map_data": {}, "string_map_data": Value::Object(sm)}]}))));
    out.push(("media/posts/202001/1.jpg".into(), FAKE_JPEG.to_vec()));
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

// ---------------- WhatsApp ----------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WaStyle {
    Android12hMdy,
    Android24hDmy,
    Iphone,
}

fn wa_stamp(style: WaStyle, local_s: i64) -> String {
    let (y, m, d) = tells_core::time::civil_from_days(local_s.div_euclid(86_400));
    let sod = local_s.rem_euclid(86_400);
    let (h, mi, s) = (sod / 3600, sod % 3600 / 60, sod % 60);
    match style {
        WaStyle::Android12hMdy => {
            let (h12, ap) = match h {
                0 => (12, "AM"),
                1..=11 => (h, "AM"),
                12 => (12, "PM"),
                _ => (h - 12, "PM"),
            };
            format!("{m}/{d}/{:02}, {h12}:{mi:02}\u{202F}{ap} -", y % 100)
        }
        WaStyle::Android24hDmy => format!("{d:02}/{m:02}/{y}, {h:02}:{mi:02} -"),
        WaStyle::Iphone => format!("[{d:02}/{m:02}/{y}, {h:02}:{mi:02}:{s:02}]"),
    }
}

/// `_chat.txt` / `WhatsApp Chat with X.txt` content for one thread.
pub fn whatsapp_text(w: &World, t: usize, style: WaStyle) -> String {
    let th = &w.threads[t];
    let msgs: Vec<&Ev> = w.msgs.iter().filter(|e| e.thread == t).collect();
    let mut out = String::new();
    let iphone = style == WaStyle::Iphone;
    if !iphone {
        out.push('\u{FEFF}');
    }
    let first = msgs.first().map_or(0, |e| e.local_s) - 60;
    let enc = "Messages and calls are end-to-end encrypted. No one outside of this chat, not even WhatsApp, can read or listen to them.";
    if iphone {
        out.push_str(&format!("{} {}: \u{200E}{enc}\n", wa_stamp(style, first), th.title));
    } else {
        out.push_str(&format!("{} {enc} Tap to learn more.\n", wa_stamp(style, first)));
    }
    if th.group {
        let line = if iphone {
            format!("\u{200E}{} {}: \u{200E}{OWNER} created group “{}”\n", wa_stamp(style, first), th.title, th.title)
        } else {
            format!("{} {OWNER} created group \"{}\"\n", wa_stamp(style, first), th.title)
        };
        out.push_str(&line);
        for &p in th.members.iter().skip(1) {
            let line = if iphone {
                format!("\u{200E}{} {}: \u{200E}{OWNER} added {}\n", wa_stamp(style, first), th.title, world::sender_name(w, p))
            } else {
                format!("{} {OWNER} added {}\n", wa_stamp(style, first), world::sender_name(w, p))
            };
            out.push_str(&line);
        }
    } else if !iphone {
        // one line no grammar knows: counted as unrecognised
        out.push_str(&format!("{} {} is now on a fictional feature\n", wa_stamp(style, first), th.title));
    }
    for e in msgs {
        let who = world::sender_name(w, e.sender);
        let stamp = wa_stamp(style, e.local_s);
        let (prefix, body) = match (e.kind, iphone) {
            (Kind::Text | Kind::Link | Kind::Call, _) => ("", e.text.clone()),
            (Kind::Edited, _) => ("", format!("{} <This message was edited>", e.text)),
            (Kind::Photo, false) => ("", "<Media omitted>".to_owned()),
            (Kind::Photo, true) => ("\u{200E}", "\u{200E}image omitted".to_owned()),
            (Kind::Sticker, false) => ("", "<Media omitted>".to_owned()),
            (Kind::Sticker, true) => ("\u{200E}", "\u{200E}sticker omitted".to_owned()),
            (Kind::Unsent, _) => ("", if e.sender == 0 { "You deleted this message".into() } else { "This message was deleted".into() }),
        };
        let body = if body.is_empty() { "ok".to_owned() } else { body };
        out.push_str(&format!("{prefix}{stamp} {who}: {body}\n"));
    }
    out
}

pub fn zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut z = ZipWriter::new();
    for (p, b) in entries {
        let level = if p.ends_with(".jpg") || p.ends_with(".png") { 0 } else { LEVEL };
        z.add(p, b, level);
    }
    z.finish()
}
