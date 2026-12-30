//! Facebook, Instagram and encrypted-Messenger JSON files. Each function reads one parsed
//! (and, for FB/IG, mojibake-repaired) document. Records that don't fit are counted, never
//! fatal. Nothing here reads emails, phone numbers, IPs, locations or contact lists.

use serde_json::Value;

use super::build::{Builder, RawMsg};
use super::json::{arr, millis, record, records, s, secs};
use super::paths::Kind;
use crate::ids::hash_parts;
use crate::model::{
    ActionKind, App, Channel, FileCategory, InferenceKind, Precision, SkipReason, SourceKind, ThreadKind, flags,
};

/// Messenger/Instagram thread file: `{participants:[{name}], messages:[...], title, thread_path}`.
/// Returns false when the structure doesn't match.
pub fn messages(b: &mut Builder<'_>, v: &Value, channel: Channel, path: &str, redacted: &str) -> bool {
    let (Some(parts), Some(msgs)) = (v.get("participants").and_then(Value::as_array), v.get("messages").and_then(Value::as_array))
    else {
        return false;
    };
    let app = channel.app();
    let mut names: Vec<&str> = parts.iter().filter_map(|p| s(p, "name").or_else(|| p.as_str())).collect();
    names.dedup();
    // Thread identity: last segment of thread_path, else the folder holding message_N.json.
    let folder = path.rsplit('/').nth(1).unwrap_or("");
    let ident = s(v, "thread_path").and_then(|t| t.rsplit('/').next()).filter(|t| !t.is_empty()).unwrap_or(folder);
    let people: Vec<u32> = names.iter().map(|n| b.person(app, n, None)).collect();
    let kind = if people.len() == 2 { ThreadKind::OneToOne } else { ThreadKind::Group };
    let title = match kind {
        ThreadKind::OneToOne => names.iter().find(|n| Some(**n) != b.owner.as_deref()).copied().unwrap_or(""),
        ThreadKind::Group => s(v, "title").unwrap_or(""),
    };
    let thread = b.thread(channel, ident, kind, title, people, Precision::Millis, None);
    let conv = conv_hash(App::Messenger == app, app, &names);
    for (i, m) in msgs.iter().enumerate() {
        let (Some(sender), Some(ts)) = (s(m, "sender_name"), millis(m.get("timestamp_ms"))) else {
            b.bad_record(Some(redacted), FileCategory::Messages, SkipReason::UnrecognizedShape, i);
            continue;
        };
        let sender = b.person(app, sender, None);
        let mut f = 0u16;
        for k in ["photos", "videos", "gifs", "audio_files", "files"] {
            if !arr(m, k).is_empty() {
                f |= flags::MEDIA;
            }
        }
        if m.get("sticker").is_some() {
            f |= flags::STICKER | flags::MEDIA;
        }
        if m.get("share").is_some() {
            f |= flags::LINK;
        }
        if m.get("call_duration").is_some() || s(m, "type") == Some("Call") {
            f |= flags::CALL;
        }
        if m.get("is_unsent").and_then(Value::as_bool) == Some(true) {
            f |= flags::UNSENT;
        }
        let text = s(m, "content").unwrap_or("");
        b.add_msg(RawMsg {
            ts,
            thread,
            sender,
            text,
            flags: f,
            reactions: arr(m, "reactions").len(),
            opaque: false,
            conv,
            hash_ts: ts,
        });
    }
    true
}

/// Conversation identity for dedupe: family + sorted participant names (so the same chat in
/// `inbox/` and `e2ee_cutover/`, or in two exports, hashes alike).
fn conv_hash(messenger_family: bool, app: App, names: &[&str]) -> u64 {
    let mut n: Vec<&str> = names.to_vec();
    n.sort_unstable();
    n.dedup();
    let fam: &[u8] = if messenger_family { b"messenger" } else { super::build::app_tag(app) };
    hash_parts(&[fam, n.join("\u{0}").as_bytes()])
}

/// Encrypted Messenger download: `{participants:[string], threadName, messages:[{senderName,
/// text, timestamp(ms), isUnsent, media, reactions, type}]}`. Already UTF-8, not repaired.
pub fn is_e2ee(v: &Value) -> bool {
    v.get("participants").and_then(Value::as_array).is_some_and(|p| p.iter().all(Value::is_string))
        && v.get("messages").and_then(Value::as_array).is_some_and(|m| m.is_empty() || m.iter().any(|x| x.get("senderName").is_some()))
}

/// Owner guess for one e2ee chat: `threadName` is "<other person>_<n>" in 1:1 chats.
pub fn e2ee_owner_guess(v: &Value) -> Option<String> {
    let parts: Vec<&str> = arr(v, "participants").iter().filter_map(Value::as_str).collect();
    let tn = s(v, "threadName")?;
    let base = tn.rsplit_once('_').filter(|(_, n)| n.bytes().all(|c| c.is_ascii_digit())).map_or(tn, |x| x.0);
    if parts.len() == 2 && parts.contains(&base) {
        return parts.iter().find(|p| **p != base).map(|p| (*p).to_owned());
    }
    None
}

pub fn e2ee(b: &mut Builder<'_>, v: &Value, redacted: &str) -> bool {
    if !is_e2ee(v) {
        return false;
    }
    let names: Vec<&str> = arr(v, "participants").iter().filter_map(Value::as_str).collect();
    let people: Vec<u32> = names.iter().map(|n| b.person(App::Messenger, n, None)).collect();
    let kind = if people.len() == 2 { ThreadKind::OneToOne } else { ThreadKind::Group };
    let ident = s(v, "threadName").unwrap_or("");
    let title = match kind {
        ThreadKind::OneToOne => names.iter().find(|n| Some(**n) != b.owner.as_deref()).copied().unwrap_or(""),
        ThreadKind::Group => ident.rsplit_once('_').map_or(ident, |x| x.0),
    };
    let thread = b.thread(Channel::MessengerE2ee, ident, kind, title, people, Precision::Millis, None);
    let conv = conv_hash(true, App::Messenger, &names);
    for (i, m) in arr(v, "messages").iter().enumerate() {
        let (Some(sender), Some(ts)) = (s(m, "senderName"), millis(m.get("timestamp"))) else {
            b.bad_record(Some(redacted), FileCategory::E2eeMessages, SkipReason::UnrecognizedShape, i);
            continue;
        };
        let sender = b.person(App::Messenger, sender, None);
        let mut f = 0u16;
        if !arr(m, "media").is_empty() {
            f |= flags::MEDIA;
        }
        if m.get("isUnsent").and_then(Value::as_bool) == Some(true) {
            f |= flags::UNSENT;
        }
        match s(m, "type").map(str::to_ascii_lowercase).as_deref() {
            Some(t) if t.contains("call") => f |= flags::CALL,
            Some(t) if t.contains("sticker") => f |= flags::STICKER | flags::MEDIA,
            _ => {}
        }
        b.add_msg(RawMsg {
            ts,
            thread,
            sender,
            text: s(m, "text").unwrap_or(""),
            flags: f,
            reactions: arr(m, "reactions").len(),
            opaque: false,
            conv,
            hash_ts: ts,
        });
    }
    true
}

/// "Ines Duarte likes Trail Runners Lisbon's post." -> "Trail Runners Lisbon".
pub fn target_from_title(title: &str) -> Option<&str> {
    let mut rest = None;
    for marker in [" likes ", " liked ", " reacted to ", " commented on ", " replied to ", " loves ", " shared "] {
        if let Some(i) = title.find(marker) {
            rest = Some(&title[i + marker.len()..]);
            break;
        }
    }
    let rest = rest?.trim().trim_end_matches('.');
    // "a post", "his own post": no account named
    let owner = &rest[..rest.rfind("'s ").or_else(|| rest.rfind("’s "))?];
    let owner = owner.trim();
    (!owner.is_empty() && !matches!(owner, "his" | "her" | "their" | "your")).then_some(owner)
}

/// Owner name from a profile file (FB profile_v2 / legacy profile, IG profile_user).
pub fn profile_owner(v: &Value) -> Option<(String, Option<String>)> {
    for k in ["profile_v2", "profile"] {
        if let Some(n) = v.get(k).and_then(|p| p.get("name")).and_then(|n| s(n, "full_name")) {
            return Some((n.to_owned(), None));
        }
    }
    let users = arr(v, "profile_user");
    for u in users {
        let Some(map) = u.get("string_map_data").and_then(Value::as_object) else { continue };
        let name = map.get("Name").and_then(|x| s(x, "value"));
        let username = map.get("Username").and_then(|x| s(x, "value"));
        if let Some(n) = name.filter(|n| !n.is_empty()).or(username) {
            return Some((n.to_owned(), username.map(str::to_owned)));
        }
    }
    None
}

/// Every other FB/IG file: actions and inferences. Returns false on unrecognised structure.
pub fn other(b: &mut Builder<'_>, v: &Value, kind: Kind, src: SourceKind, redacted: &str) -> bool {
    use ActionKind as A;
    let cat = kind.category();
    let bad = |b: &mut Builder<'_>, i: usize| b.bad_record(Some(redacted), cat, SkipReason::UnrecognizedShape, i);
    match kind {
        Kind::FbPosts | Kind::IgPosts => {
            let Some(list) = records(v, &["ig_posts", "posts"]) else { return false };
            for (i, r) in list.iter().enumerate() {
                let ts = secs(r.get("timestamp"))
                    .or_else(|| secs(r.get("creation_timestamp")))
                    .or_else(|| arr(r, "media").iter().find_map(|m| secs(m.get("creation_timestamp"))))
                    .or_else(|| record(r).ts);
                if !b.action(ts.unwrap_or(0), A::Post, src, None) {
                    bad(b, i);
                }
            }
        }
        Kind::FbComments => {
            let Some(list) = records(v, &["comments_v2", "comments"]) else { return false };
            for (i, r) in list.iter().enumerate() {
                let ts = secs(r.get("timestamp"))
                    .or_else(|| arr(r, "data").iter().find_map(|d| d.get("comment").and_then(|c| secs(c.get("timestamp")))));
                let target = s(r, "title").and_then(target_from_title);
                if !b.action(ts.unwrap_or(0), A::Comment, src, target) {
                    bad(b, i);
                }
            }
        }
        Kind::FbLikes => {
            let Some(list) = records(v, &["reactions_v2", "likes_and_reactions_v2", "likes_and_reactions"]) else {
                return false;
            };
            for (i, r) in list.iter().enumerate() {
                let reaction = arr(r, "data").iter().find_map(|d| d.get("reaction").and_then(|x| s(x, "reaction")));
                let kind = if reaction.is_none_or(|x| x.eq_ignore_ascii_case("like")) { A::Like } else { A::Reaction };
                let target = s(r, "title").and_then(target_from_title);
                if !b.action(secs(r.get("timestamp")).unwrap_or(0), kind, src, target) {
                    bad(b, i);
                }
            }
        }
        Kind::FbFriends => {
            // Dates only: a friend list is a contact list, so names are never kept.
            let Some(list) = records(v, &["friends_v2", "friends"]) else { return false };
            for (i, r) in list.iter().enumerate() {
                if !b.action(secs(r.get("timestamp")).unwrap_or(0), A::Friend, src, None) {
                    bad(b, i);
                }
            }
        }
        Kind::IgFollowers => {
            let Some(list) = records(v, &["relationships_followers"]) else { return false };
            for (i, r) in list.iter().enumerate() {
                if !b.action(record(r).ts.unwrap_or(0), A::Follower, src, None) {
                    bad(b, i);
                }
            }
        }
        Kind::IgFollowing | Kind::IgLikedPosts | Kind::IgLikedComments | Kind::IgStoryLikes | Kind::IgStoriesViewed
        | Kind::IgPostsViewed | Kind::IgVideosWatched | Kind::IgAdsViewed | Kind::IgComments => {
            let (keys, ak): (&[&str], A) = match kind {
                Kind::IgFollowing => (&["relationships_following"], A::Follow),
                Kind::IgLikedPosts => (&["likes_media_likes"], A::Like),
                Kind::IgLikedComments => (&["likes_comment_likes"], A::Like),
                Kind::IgStoryLikes => (&["story_activities_story_likes"], A::StoryLike),
                Kind::IgStoriesViewed => (&["story_activities_stories_viewed"], A::StoryView),
                Kind::IgPostsViewed => (&["impressions_history_posts_seen"], A::PostView),
                Kind::IgVideosWatched => (&["impressions_history_videos_watched"], A::VideoView),
                Kind::IgAdsViewed => (&["impressions_history_ads_seen"], A::AdView),
                _ => (&["comments_media_comments"], A::Comment),
            };
            let Some(list) = records(v, keys) else { return false };
            for (i, r) in list.iter().enumerate() {
                let rec = record(r);
                if !b.action(rec.ts.unwrap_or(0), ak, src, rec.target.as_deref()) {
                    bad(b, i);
                }
            }
        }
        Kind::Advertisers => {
            let n = std::cell::Cell::new(0u32);
            let push = |b: &mut Builder<'_>, label: &str| {
                b.inference(src, InferenceKind::Advertiser, label);
                n.set(n.get() + 1);
            };
            if let Some(list) = records(v, &["ig_custom_audiences_all_types", "custom_audiences_all_types_v2", "label_values"]) {
                for r in list {
                    if let Some(x) = r.as_str() {
                        push(b, x);
                    } else if let Some(x) = s(r, "advertiser_name") {
                        push(b, x);
                    } else if let Some(vec) = r.get("vec").and_then(Value::as_array) {
                        for x in vec.iter().filter_map(|x| s(x, "value")) {
                            push(b, x);
                        }
                    } else {
                        let rec = record(r);
                        for x in rec.target.iter().chain(rec.values.iter()) {
                            push(b, x);
                        }
                    }
                }
            }
            if n.get() == 0 {
                // one object in shape C with vec
                for x in record(v).values {
                    push(b, &x);
                }
            }
            return n.get() > 0 || records(v, &[]).is_some_and(<[Value]>::is_empty);
        }
        Kind::FbInterests | Kind::IgInterests => {
            let mut n = 0;
            if let Some(list) = records(v, &["topics_v2", "topics", "inferred_topics_v2", "topics_your_topics", "label_values"]) {
                for r in list {
                    let labels: Vec<String> = if let Some(x) = r.as_str() {
                        vec![x.to_owned()]
                    } else if let Some(m) = r.get("string_map_data").and_then(Value::as_object) {
                        m.get("Name").and_then(|x| s(x, "value")).or_else(|| m.values().find_map(|x| s(x, "value"))).map(str::to_owned).into_iter().collect()
                    } else if let Some(vec) = r.get("vec").and_then(Value::as_array) {
                        vec.iter().filter_map(|x| s(x, "value")).map(str::to_owned).collect()
                    } else if let Some(x) = s(r, "value").or_else(|| s(r, "name")) {
                        vec![x.to_owned()]
                    } else {
                        record(r).values
                    };
                    for l in labels {
                        b.inference(src, InferenceKind::Interest, &l);
                        n += 1;
                    }
                }
            }
            if n == 0 {
                for x in record(v).values {
                    b.inference(src, InferenceKind::Interest, &x);
                    n += 1;
                }
            }
            return n > 0 || records(v, &[]).is_some_and(<[Value]>::is_empty);
        }
        Kind::Messages | Kind::SkippedThread { .. } | Kind::FbProfile | Kind::IgProfile => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(target_from_title("Ines Duarte likes Trail Runners Lisbon's post."), Some("Trail Runners Lisbon"));
        assert_eq!(target_from_title("Ines Duarte commented on Maya Okafor's photo."), Some("Maya Okafor"));
        assert_eq!(target_from_title("Ines Duarte likes a post."), None);
        assert_eq!(target_from_title("Ines Duarte commented on her own post."), None);
    }

    #[test]
    fn e2ee_guess() {
        let v = serde_json::json!({"participants":["Ines Duarte","Alex Rivera"],"threadName":"Alex Rivera_6","messages":[]});
        assert!(is_e2ee(&v));
        assert_eq!(e2ee_owner_guess(&v).as_deref(), Some("Ines Duarte"));
    }
}
