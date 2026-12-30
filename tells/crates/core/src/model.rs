//! Normalized model. Lives only in the worker. Holds NO message text: parsers turn text
//! into `MsgFeatures` + owner-only token counts and drop it (see handoff/arch/model.md).
//!
//! Indices (`u32`) point into the `Model` vectors. After every build, `Model::canonicalize`
//! sorts people/threads by key and events by (ts, thread, sender, seq) and remaps indices,
//! so the model never depends on file order.

pub use crate::view::{App, Channel, DateOrder, FileCategory, NoticeCode, SkipReason, SourceKind};

/// UTC milliseconds since the Unix epoch. 0 in a source means "missing" and is never stored.
pub type Ts = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Precision {
    Millis,
    Seconds,
    /// Android WhatsApp: never show seconds.
    Minutes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportInfo {
    /// hash of sorted member file ids
    pub key: u64,
    pub source: SourceKind,
    /// "current" | "legacy" | "e2ee" | "android_12h" | "android_24h" | "iphone" ...
    pub layout: &'static str,
    pub file_ids: Vec<String>,
    pub sample: bool,
    /// From profile_v2 / personal_information; None for WhatsApp.
    pub owner_name: Option<String>,
    /// Account-wide exports: [first record, last record of any kind]. WhatsApp: per chat.
    pub first: Option<Ts>,
    pub last: Option<Ts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// hash(app, canonical identity) -> "p…" key
    pub key: u64,
    pub app: App,
    /// Repaired display name (mojibake fixed). Instagram: name or username.
    pub name: String,
    pub username: Option<String>,
    pub is_owner: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadKind {
    OneToOne,
    Group,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    /// hash(channel, thread identity) -> "t…" key. Never depends on timestamps.
    pub key: u64,
    pub channel: Channel,
    pub kind: ThreadKind,
    /// Group name or other participant's name; never shown when hide-names is on.
    pub title: String,
    pub participants: Vec<u32>,
    pub export: u32,
    /// Last instant the source holding this thread covers (see Coverage rules).
    pub covered_until: Ts,
    pub precision: Precision,
    /// WhatsApp only: chosen "me" (person idx) or None until answered.
    pub me: Option<u32>,
}

pub mod flags {
    pub const QUESTION: u16 = 1 << 0;
    pub const MEDIA: u16 = 1 << 1;
    pub const LINK: u16 = 1 << 2;
    pub const UNSENT: u16 = 1 << 3;
    pub const CALL: u16 = 1 << 4;
    pub const EDITED: u16 = 1 << 5;
    pub const HAS_EMOJI: u16 = 1 << 6;
    pub const FROM_OWNER: u16 = 1 << 7;
    pub const STICKER: u16 = 1 << 8;
    pub const REPLY_TO: u16 = 1 << 9;
}

/// One message, 24 bytes. 1M messages = 24 MB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Msg {
    pub ts: Ts,
    pub thread: u32,
    pub sender: u32,
    /// chars, saturating
    pub len: u16,
    /// words, saturating
    pub words: u16,
    pub flags: u16,
    pub emoji: u8,
    pub reactions: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionKind {
    Post,
    Comment,
    Like,
    Reaction,
    StoryLike,
    StoryView,
    PostView,
    VideoView,
    AdView,
    Follow,
    Follower,
    Friend,
}

/// Non-message activity: posts, likes, views, follows. `target` indexes `Model::targets`
/// (account/page names used only for topic matching; never sent to the main thread).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub ts: Ts,
    pub kind: ActionKind,
    pub source: SourceKind,
    pub export: u32,
    pub target: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum InferenceKind {
    Interest,
    Advertiser,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inference {
    pub source: SourceKind,
    pub export: u32,
    pub kind: InferenceKind,
    /// "Running" (prefixes like "The user might be interested in" stripped).
    pub label: String,
}

/// Owner-only word/emoji counts per channel. Only tokens with total >= min_token_sends
/// ever leave the worker.
#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    pub counts: rustc_hash::FxHashMap<String, [u32; 4]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skip {
    pub file_id: String,
    /// In-archive path with personal segments replaced by <thread> / <name>.
    pub path: Option<String>,
    pub category: FileCategory,
    pub reason: SkipReason,
    pub record_index: Option<u32>,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub code: NoticeCode,
    pub source: Option<SourceKind>,
    pub count: Option<u32>,
}

/// WhatsApp files whose day/month order stayed ambiguous; prompt material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmbiguousDates {
    pub file_id: String,
    /// Up to 3 date tokens like "03/04/21". Never message text.
    pub examples: Vec<String>,
    pub answer: Option<DateOrder>,
}

#[derive(Debug, Clone, Default)]
pub struct FileStats {
    pub read: u32,
    pub not_used: u32,
    pub media_ignored: u32,
    pub bytes_read: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub exports: Vec<ExportInfo>,
    pub people: Vec<Person>,
    pub threads: Vec<Thread>,
    pub msgs: Vec<Msg>,
    pub actions: Vec<Action>,
    pub targets: Vec<String>,
    pub inferences: Vec<Inference>,
    pub vocabulary: Vocabulary,
    pub skips: Vec<Skip>,
    pub notices: Vec<Notice>,
    pub ambiguous: Vec<AmbiguousDates>,
    pub files: FileStats,
}

impl Model {
    /// Sort everything by stable keys and remap indices, so the model (and every view
    /// built from it) never depends on file or record order.
    pub fn canonicalize(&mut self) {
        fn perm<T>(v: &mut Vec<T>, key: impl Fn(&T, &T) -> std::cmp::Ordering) -> Vec<u32> {
            let mut idx: Vec<u32> = (0..v.len() as u32).collect();
            idx.sort_by(|&a, &b| key(&v[a as usize], &v[b as usize]).then(a.cmp(&b)));
            let mut remap = vec![0u32; v.len()];
            for (new, &old) in idx.iter().enumerate() {
                remap[old as usize] = new as u32;
            }
            let mut slots: Vec<Option<T>> = std::mem::take(v).into_iter().map(Some).collect();
            *v = idx.iter().filter_map(|&old| slots[old as usize].take()).collect();
            remap
        }
        let map = |r: &[u32], i: u32| r.get(i as usize).copied().unwrap_or(i);

        let ex = perm(&mut self.exports, |a, b| a.key.cmp(&b.key));
        let pe = perm(&mut self.people, |a, b| a.key.cmp(&b.key));
        let th = perm(&mut self.threads, |a, b| a.key.cmp(&b.key));
        let ta = perm(&mut self.targets, |a, b| a.cmp(b));

        for t in &mut self.threads {
            t.export = map(&ex, t.export);
            for p in &mut t.participants {
                *p = map(&pe, *p);
            }
            t.participants.sort_unstable();
            t.participants.dedup();
            t.me = t.me.map(|p| map(&pe, p));
        }
        for m in &mut self.msgs {
            m.thread = map(&th, m.thread);
            m.sender = map(&pe, m.sender);
        }
        self.msgs.sort_unstable_by_key(|m| {
            (m.ts, m.thread, m.sender, m.len, m.words, m.flags, m.emoji, m.reactions)
        });
        for a in &mut self.actions {
            a.export = map(&ex, a.export);
            a.target = a.target.map(|t| map(&ta, t));
        }
        self.actions.sort_unstable_by_key(|a| (a.ts, a.kind, a.source, a.export, a.target));
        for i in &mut self.inferences {
            i.export = map(&ex, i.export);
        }
        self.inferences.sort_by(|a, b| {
            (a.source, a.kind, &a.label, a.export).cmp(&(b.source, b.kind, &b.label, b.export))
        });
        self.inferences.dedup_by(|a, b| a.source == b.source && a.kind == b.kind && a.label == b.label);
        self.skips.sort_by(|a, b| {
            (&a.file_id, &a.path, a.category, a.reason, a.record_index)
                .cmp(&(&b.file_id, &b.path, b.category, b.reason, b.record_index))
        });
        self.notices.sort_by_key(|n| (n.code, n.source, n.count));
        self.ambiguous.sort_by(|a, b| a.file_id.cmp(&b.file_id));
        for e in &mut self.exports {
            e.file_ids.sort();
        }
    }

    /// Overwrite what we can before the worker is terminated (best effort; see PRIVACY.md).
    pub fn wipe(&mut self) {
        for p in &mut self.people {
            zero_string(&mut p.name);
        }
        for t in &mut self.targets {
            zero_string(t);
        }
        *self = Model::default();
    }
}

/// Overwrite a String's bytes with spaces (keeps it valid UTF-8) before it is dropped.
pub fn zero_string(s: &mut String) {
    let n = s.len();
    s.clear();
    s.extend(std::iter::repeat_n(' ', n));
    s.clear();
}
