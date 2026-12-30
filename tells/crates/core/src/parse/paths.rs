//! Path handling inside archives: normalisation, root-prefix stripping, classification by
//! suffix (structure is confirmed later by each parser), and redaction for "What's in here".

use crate::model::FileCategory;

/// Folders that start the meaningful part of a Meta export path. Anything before the first
/// of these is a root folder added by the user or by Meta's archive naming.
const ANCHORS: &[&str] = &[
    "your_facebook_activity",
    "your_instagram_activity",
    "connections",
    "ads_information",
    "logged_information",
    "personal_information",
    "profile_information",
    "security_and_login_information",
    "apps_and_websites_off_of_facebook",
    "preferences",
    "messages",
    "posts",
    "comments_and_reactions",
    "friends_and_followers",
    "likes",
    "comments",
    "content",
    "media",
    "story_interactions",
    "followers_and_following",
];

/// `\` → `/`, strip `./` and leading `/`, then drop everything before the first anchor.
pub fn normalize(raw: &str) -> String {
    let p = raw.replace('\\', "/");
    let p = p.trim_start_matches("./").trim_start_matches('/');
    let segs: Vec<&str> = p.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    let start = segs.iter().position(|s| ANCHORS.contains(s)).unwrap_or(0);
    // A trailing slash marks a directory; keep it.
    let mut out = segs[start.min(segs.len())..].join("/");
    if p.ends_with('/') {
        out.push('/');
    }
    out
}

/// Strip the per-app activity folder so current and legacy layouts share suffix rules.
pub fn rel(p: &str) -> &str {
    p.strip_prefix("your_facebook_activity/")
        .or_else(|| p.strip_prefix("your_instagram_activity/"))
        .unwrap_or(p)
}

pub fn file_name(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

pub fn ext(p: &str) -> String {
    let f = file_name(p);
    f.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

const MEDIA_EXT: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp", "tif", "tiff", "mp4", "mov", "m4v", "3gp",
    "webm", "avi", "mkv", "m4a", "aac", "opus", "ogg", "oga", "mp3", "wav", "amr", "pdf", "vcf", "doc",
    "docx", "xls", "xlsx", "ppt", "pptx", "srt", "zip",
];

pub fn is_media(p: &str) -> bool {
    MEDIA_EXT.contains(&ext(p).as_str())
}

/// Magic numbers of media formats (checked on the first bytes of candidate entries).
pub fn is_media_magic(b: &[u8]) -> bool {
    b.starts_with(&[0xFF, 0xD8, 0xFF])
        || b.starts_with(b"\x89PNG")
        || b.starts_with(b"GIF8")
        || b.starts_with(b"%PDF")
        || b.starts_with(b"OggS")
        || b.starts_with(b"ID3")
        || (b.len() >= 12 && &b[0..4] == b"RIFF")
        || (b.len() >= 8 && &b[4..8] == b"ftyp")
        || b.starts_with(b"PK\x03\x04")
}

/// Categories we deliberately never open: IPs, locations, contacts, payments.
pub fn is_never_opened(p: &str) -> bool {
    let l = p.to_ascii_lowercase();
    ["security_and_login_information/", "location", "contacts/", "address_book", "payment", "device", "ip_address"]
        .iter()
        .any(|k| l.contains(k))
}

/// What a JSON entry is, by path suffix (structure is confirmed by the parser).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Messages,
    /// messages/message_requests or messages/filtered_threads: skipped and counted.
    SkippedThread { filtered: bool },
    FbPosts,
    FbComments,
    FbLikes,
    FbFriends,
    FbProfile,
    Advertisers,
    FbInterests,
    IgLikedPosts,
    IgLikedComments,
    IgComments,
    IgPosts,
    IgStoryLikes,
    IgStoriesViewed,
    IgPostsViewed,
    IgVideosWatched,
    IgAdsViewed,
    IgInterests,
    IgFollowers,
    IgFollowing,
    IgProfile,
}

impl Kind {
    pub fn category(self) -> FileCategory {
        use FileCategory as C;
        match self {
            Kind::Messages | Kind::SkippedThread { .. } => C::Messages,
            Kind::FbPosts | Kind::IgPosts => C::Posts,
            Kind::FbComments | Kind::IgComments => C::Comments,
            Kind::FbLikes | Kind::IgLikedPosts | Kind::IgLikedComments => C::Likes,
            Kind::IgStoryLikes | Kind::IgStoriesViewed => C::StoryInteractions,
            Kind::IgPostsViewed | Kind::IgVideosWatched | Kind::IgAdsViewed => C::Views,
            Kind::FbFriends | Kind::IgFollowers | Kind::IgFollowing => C::Connections,
            Kind::Advertisers => C::Ads,
            Kind::FbInterests | Kind::IgInterests => C::Interests,
            Kind::FbProfile | Kind::IgProfile => C::Profile,
        }
    }
}

fn numbered(name: &str, stem: &str) -> bool {
    name.strip_prefix(stem).and_then(|r| r.strip_suffix(".json")).is_some_and(|mid| {
        mid.is_empty() || mid.strip_prefix('_').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Classify a normalised JSON path. `ig` = the archive is an Instagram export.
pub fn classify(p: &str, ig: bool) -> Option<Kind> {
    let r = rel(p);
    let name = file_name(r);
    if !name.ends_with(".json") {
        return None;
    }
    if let Some(after) = r.strip_prefix("messages/").or_else(|| r.split_once("/messages/").map(|x| x.1)) {
        if numbered(name, "message") {
            if after.starts_with("message_requests/") {
                return Some(Kind::SkippedThread { filtered: false });
            }
            if after.starts_with("filtered_threads/") {
                return Some(Kind::SkippedThread { filtered: true });
            }
            // <folder>/<thread>/message_N.json
            return (after.matches('/').count() >= 2).then_some(Kind::Messages);
        }
        return None;
    }
    let has = |s: &str| r.contains(s);
    Some(match name {
        n if n.starts_with("your_posts") && has("posts/") => Kind::FbPosts,
        "comments.json" if has("comments_and_reactions/") || has("comments/") && !ig => Kind::FbComments,
        n if n.starts_with("likes_and_reactions") => Kind::FbLikes,
        "your_friends.json" | "friends.json" => Kind::FbFriends,
        "profile_information.json" => Kind::FbProfile,
        "advertisers_using_your_activity_or_information.json" => Kind::Advertisers,
        "ads_interests.json" => Kind::FbInterests,
        "liked_posts.json" => Kind::IgLikedPosts,
        "liked_comments.json" => Kind::IgLikedComments,
        n if numbered(n, "post_comments") => Kind::IgComments,
        n if numbered(n, "posts") && (has("media/") || has("content/")) => Kind::IgPosts,
        "story_likes.json" => Kind::IgStoryLikes,
        "stories_viewed.json" => Kind::IgStoriesViewed,
        "posts_viewed.json" => Kind::IgPostsViewed,
        "videos_watched.json" => Kind::IgVideosWatched,
        "ads_viewed.json" => Kind::IgAdsViewed,
        "interest_categories.json" => Kind::IgInterests,
        n if numbered(n, "followers") && has("followers_and_following/") => Kind::IgFollowers,
        "following.json" if has("followers_and_following/") => Kind::IgFollowing,
        "personal_information.json" => Kind::IgProfile,
        _ => return None,
    })
}

/// Redacted path for "What's in here": thread folders become `<thread>`, any segment that
/// isn't a plain lowercase Meta name becomes `<name>`. Never carries a person's name.
pub fn redact(p: &str) -> String {
    let segs: Vec<&str> = p.split('/').collect();
    let mut out = Vec::with_capacity(segs.len());
    for (i, seg) in segs.iter().enumerate() {
        let in_thread = i >= 2 && segs[i - 2] == "messages" && i + 1 < segs.len();
        if in_thread {
            out.push("<thread>".to_owned());
        } else if !seg.is_empty()
            && seg.len() <= 80
            && seg.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.' || b == b'-')
            && (!seg.contains('.') || [".json", ".html", ".txt"].iter().any(|e| seg.ends_with(e)))
        {
            out.push((*seg).to_owned());
        } else {
            out.push("<name>".to_owned());
        }
    }
    out.join("/")
}

/// Archive name without extension and without part suffixes (`-part2`, `_part2`, ` (2)`).
pub fn stem(name: &str) -> String {
    let f = file_name(&name.replace('\\', "/")).to_owned();
    let mut s = match f.rsplit_once('.') {
        Some((a, e)) if e.len() <= 4 => a.to_owned(),
        _ => f,
    };
    for sep in ["-part", "_part", " part", "-Part", "_Part"] {
        if let Some(i) = s.rfind(sep)
            && s[i + sep.len()..].bytes().all(|b| b.is_ascii_digit())
            && s.len() > i + sep.len()
        {
            s.truncate(i);
        }
    }
    if s.ends_with(')')
        && let Some(i) = s.rfind(" (")
        && s[i + 2..s.len() - 1].bytes().all(|b| b.is_ascii_digit())
    {
        s.truncate(i);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_classify() {
        let p = normalize("facebook-ines-2026/your_facebook_activity/messages/inbox/maya_1/message_1.json");
        assert_eq!(p, "your_facebook_activity/messages/inbox/maya_1/message_1.json");
        assert_eq!(classify(&p, false), Some(Kind::Messages));
        assert_eq!(classify("messages/message_requests/x_1/message_1.json", false), Some(Kind::SkippedThread { filtered: false }));
        assert_eq!(classify("your_instagram_activity/comments/post_comments_1.json", true), Some(Kind::IgComments));
        assert_eq!(classify("your_instagram_activity/media/posts_1.json", true), Some(Kind::IgPosts));
        assert_eq!(classify("connections/followers_and_following/followers_1.json", true), Some(Kind::IgFollowers));
        assert_eq!(classify("your_facebook_activity/posts/your_posts__check_ins_photos_and_videos_1.json", false), Some(Kind::FbPosts));
        assert_eq!(classify("your_facebook_activity/comments_and_reactions/likes_and_reactions_1.json", false), Some(Kind::FbLikes));
        assert_eq!(classify("x/unknown.json", false), None);
    }

    #[test]
    fn redaction() {
        assert_eq!(redact("your_facebook_activity/messages/inbox/mayaokafor_123/message_1.json"),
            "your_facebook_activity/messages/inbox/<thread>/message_1.json");
        assert_eq!(redact("WhatsApp Chat with Maya.txt"), "<name>");
        assert_eq!(redact("photos/IMG_001.jpg"), "photos/<name>");
    }

    #[test]
    fn stems() {
        assert_eq!(stem("facebook-ines-2026-12-01-sample-part2.zip"), "facebook-ines-2026-12-01-sample");
        assert_eq!(stem("x (2).zip"), "x");
        assert_eq!(stem("WhatsApp Chat with Maya.txt"), "WhatsApp Chat with Maya");
    }
}
