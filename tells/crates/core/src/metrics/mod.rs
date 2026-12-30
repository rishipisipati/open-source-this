//! Metrics over the canonical model (owner: analysis). Definitions: docs/METRICS.md.
//! Rules: integers out (permille, seconds, counts); iterate only sorted Vecs/BTreeMaps;
//! no person names in here except inside `matches` (resolved for display in view_build).

pub mod meta;
pub mod misc;
pub mod people;
pub mod rhythm;
pub mod topics;

use crate::config::Thresholds;
use crate::model::{Model, Msg, Precision, ThreadKind, Ts, flags};
use crate::time::{TzTable, date_str, month_str};
use crate::view::{App, Channel, Choices, DateRange, MatchDecision, MatchReason, MatchState, SourceKind};

pub use people::{GroupM, PersonM};

/// Month index: year * 12 + (month - 1).
pub type Mi = i32;

pub fn mi(year: i32, month: u8) -> Mi {
    year * 12 + i32::from(month) - 1
}

pub fn mi_str(m: Mi) -> String {
    month_str(m.div_euclid(12), (m.rem_euclid(12) + 1) as u8)
}

pub fn quarter_str(m: Mi) -> String {
    format!("{:04}-Q{}", m.div_euclid(12), m.rem_euclid(12) / 3 + 1)
}

/// Round-half-up permille of a / b (0 when b == 0).
pub fn permille(a: u64, b: u64) -> u16 {
    if b == 0 {
        return 0;
    }
    ((a * 1000 * 2 + b) / (2 * b)).min(1000) as u16
}

/// Lower median of a slice (sorted in place). None when empty.
pub fn lower_median(v: &mut [u32]) -> Option<u32> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(v[(v.len() - 1) / 2])
}

/// Everything about time the metrics need, computed once per message/action.
pub struct Ctx<'a> {
    pub model: &'a Model,
    pub tz: &'a TzTable,
    pub t: &'a Thresholds,
    /// Per person: owner in any source (profile owner or chosen WhatsApp "me").
    pub owner: Vec<bool>,
    /// Per thread: owner person index if known (WhatsApp: only after "which one is you").
    pub thread_owner: Vec<Option<u32>>,
    /// Per person: merged group id (union of confirmed cross-app matches).
    pub group: Vec<u32>,
    /// Per thread: message indices in time order.
    pub by_thread: Vec<Vec<u32>>,
    /// Latest instant any loaded export covers.
    pub data_end: Option<Ts>,
    pub data_start: Option<Ts>,
}

impl Ctx<'_> {
    pub fn day(&self, ts: Ts) -> i64 {
        self.tz.local(ts).epoch_day
    }
    pub fn date(&self, ts: Ts) -> String {
        date_str(self.day(ts))
    }
    pub fn month(&self, ts: Ts) -> Mi {
        let l = self.tz.local(ts);
        mi(l.year, l.month)
    }
    pub fn range(&self, from: Ts, to: Ts) -> DateRange {
        DateRange { from: self.date(from), to: self.date(to) }
    }
    /// Is this message from the owner? WhatsApp threads with no "me" answer: nobody is.
    pub fn from_owner(&self, m: &Msg) -> bool {
        match self.thread_owner.get(m.thread as usize).copied().flatten() {
            Some(o) => m.sender == o,
            None => {
                let wa = self.model.threads.get(m.thread as usize).is_some_and(|t| t.channel == Channel::Whatsapp);
                !wa && m.flags & flags::FROM_OWNER != 0
            }
        }
    }
    pub fn channel(&self, m: &Msg) -> Channel {
        self.model.threads.get(m.thread as usize).map_or(Channel::Messenger, |t| t.channel)
    }
    pub fn source_of_thread(&self, thread: u32) -> Option<SourceKind> {
        let t = self.model.threads.get(thread as usize)?;
        self.model.exports.get(t.export as usize).map(|e| e.source)
    }
    /// The coverage end for a thread: its own `covered_until`, else its export's end.
    pub fn thread_covered_until(&self, thread: u32) -> Ts {
        let Some(t) = self.model.threads.get(thread as usize) else { return 0 };
        if t.covered_until > 0 {
            return t.covered_until;
        }
        self.model.exports.get(t.export as usize).and_then(|e| e.last).unwrap_or(0)
    }
}

/// Cross-app match suggestion with indices (names resolved by view_build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchM {
    pub a: u32,
    pub b: u32,
    pub reason: MatchReason,
    pub state: MatchState,
}

#[derive(Debug, Clone, Default)]
pub struct Metrics {
    pub rhythm: Option<rhythm::RhythmM>,
    pub persons: Vec<PersonM>,
    pub groups: Vec<GroupM>,
    pub overall_quarters: Vec<crate::view::QuarterChannels>,
    pub channels_present: Vec<Channel>,
    pub channel_overlap: Option<DateRange>,
    pub meta: Option<meta::MetaM>,
    pub watching: Option<crate::view::Watching>,
    pub voice: Option<misc::VoiceM>,
    pub coverage: crate::view::Coverage,
    pub matches: Vec<MatchM>,
    pub owner: Vec<bool>,
    pub thread_owner: Vec<Option<u32>>,
    /// WhatsApp threads still waiting for "which one is you".
    pub wa_pending: u32,
    pub any_one_to_one: bool,
    pub data_range: Option<DateRange>,
    pub data_end_month: Option<Mi>,
}

pub fn compute(model: &Model, tz: &TzTable, t: &Thresholds, choices: &Choices) -> Metrics {
    let owner = owner_people(model);
    let thread_owner: Vec<Option<u32>> = model
        .threads
        .iter()
        .map(|th| match th.channel {
            Channel::Whatsapp => th.me,
            _ => th.participants.iter().copied().find(|&p| owner[p as usize]),
        })
        .collect();
    let wa_pending =
        model.threads.iter().filter(|th| th.channel == Channel::Whatsapp && th.me.is_none()).count() as u32;

    let matches = suggest_matches(model, &owner, choices);
    let group = union_groups(model, &matches);

    let mut by_thread: Vec<Vec<u32>> = vec![Vec::new(); model.threads.len()];
    for (i, m) in model.msgs.iter().enumerate() {
        if let Some(v) = by_thread.get_mut(m.thread as usize) {
            v.push(i as u32);
        }
    }
    let data_end = model.exports.iter().filter_map(|e| e.last).max();
    let data_start = model.exports.iter().filter_map(|e| e.first).min();
    let ctx = Ctx {
        model,
        tz,
        t,
        owner: owner.clone(),
        thread_owner: thread_owner.clone(),
        group,
        by_thread,
        data_end,
        data_start,
    };

    let rhythm = rhythm::compute(&ctx);
    let (persons, groups) = people::compute(&ctx, &matches);
    let (overall_quarters, channels_present, channel_overlap) = people::overall_channels(&ctx);
    let meta = meta::compute(&ctx);
    let watching = misc::watching(&ctx);
    let voice = misc::voice(&ctx);
    let coverage = misc::coverage(&ctx);
    let any_one_to_one = model.threads.iter().any(|t| t.kind == ThreadKind::OneToOne);
    Metrics {
        rhythm,
        persons,
        groups,
        overall_quarters,
        channels_present,
        channel_overlap,
        meta,
        watching,
        voice,
        coverage,
        matches,
        owner,
        thread_owner,
        wa_pending,
        any_one_to_one,
        data_range: match (data_start, data_end) {
            (Some(a), Some(b)) => Some(ctx.range(a, b)),
            _ => None,
        },
        data_end_month: data_end.map(|e| ctx.month(e)),
    }
}

/// Owner persons: profile owners plus every WhatsApp "me" answer.
fn owner_people(model: &Model) -> Vec<bool> {
    let mut owner: Vec<bool> = model.people.iter().map(|p| p.is_owner).collect();
    for th in &model.threads {
        if let Some(me) = th.me
            && let Some(o) = owner.get_mut(me as usize)
        {
            *o = true;
        }
    }
    owner
}

/// Lowercase, accents folded for the common Latin letters, non-alphanumerics dropped.
pub fn fold_name(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c => c,
        };
        if c.is_alphanumeric() {
            out.push(c);
        }
    }
    out
}

/// Suggest cross-app matches between non-owner people seen in one-to-one chats. Never merges
/// on its own: only `Choices.matches` confirmations do (see `union_groups`).
fn suggest_matches(model: &Model, owner: &[bool], choices: &Choices) -> Vec<MatchM> {
    let mut in_one_to_one = vec![false; model.people.len()];
    for th in &model.threads {
        if th.kind == ThreadKind::OneToOne {
            for &p in &th.participants {
                if let Some(x) = in_one_to_one.get_mut(p as usize) {
                    *x = true;
                }
            }
        }
    }
    let owner_names: Vec<String> = model
        .people
        .iter()
        .zip(owner)
        .filter(|(_, o)| **o)
        .map(|(p, _)| fold_name(&p.name))
        .chain(model.exports.iter().filter_map(|e| e.owner_name.as_deref().map(fold_name)))
        .collect();
    let cands: Vec<u32> = (0..model.people.len() as u32)
        .filter(|&i| {
            let p = &model.people[i as usize];
            in_one_to_one[i as usize] && !owner[i as usize] && !owner_names.contains(&fold_name(&p.name))
        })
        .collect();
    let mut out = Vec::new();
    for (x, &i) in cands.iter().enumerate() {
        for &j in &cands[x + 1..] {
            let (a, b) = (&model.people[i as usize], &model.people[j as usize]);
            if a.app == b.app {
                continue;
            }
            let reason = if a.name.to_lowercase() == b.name.to_lowercase() {
                Some(MatchReason::SameName)
            } else if username_matches(a.username.as_deref(), &b.name)
                || username_matches(b.username.as_deref(), &a.name)
                || (a.app == App::Instagram && username_matches(Some(&a.name), &b.name))
                || (b.app == App::Instagram && username_matches(Some(&b.name), &a.name))
            {
                Some(MatchReason::NameMatchesUsername)
            } else if !fold_name(&a.name).is_empty() && fold_name(&a.name) == fold_name(&b.name) {
                Some(MatchReason::SimilarName)
            } else {
                None
            };
            let Some(reason) = reason else { continue };
            let (ka, kb) = (crate::ids::key('p', a.key), crate::ids::key('p', b.key));
            let decision = choices
                .matches
                .iter()
                .rev()
                .find(|c| (c.a == ka && c.b == kb) || (c.a == kb && c.b == ka))
                .map(|c| c.decision);
            let state = match decision {
                Some(MatchDecision::Confirm) => MatchState::Confirmed,
                Some(MatchDecision::Reject) => MatchState::Rejected,
                None => MatchState::Suggested,
            };
            out.push(MatchM { a: i, b: j, reason, state });
        }
    }
    out
}

fn username_matches(username: Option<&str>, name: &str) -> bool {
    let Some(u) = username else { return false };
    let u: String = fold_name(u).chars().filter(|c| !c.is_ascii_digit()).collect();
    let n = fold_name(name);
    u.len() >= 4 && u == n
}

/// Union-find over confirmed matches. Group id = smallest person index in the group
/// (people are sorted by key, so this is the smallest key too).
fn union_groups(model: &Model, matches: &[MatchM]) -> Vec<u32> {
    let mut parent: Vec<u32> = (0..model.people.len() as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    for m in matches.iter().filter(|m| m.state == MatchState::Confirmed) {
        let (ra, rb) = (find(&mut parent, m.a), find(&mut parent, m.b));
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        parent[hi as usize] = lo;
    }
    (0..model.people.len() as u32).map(|i| find(&mut parent, i)).collect()
}

/// Minute-precision sources (Android WhatsApp) never show seconds.
pub fn round_for_precision(s: u32, p: Precision) -> u32 {
    match p {
        Precision::Minutes => (s + 30) / 60 * 60,
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_helpers() {
        assert_eq!(permille(1, 3), 333);
        assert_eq!(permille(2, 3), 667);
        assert_eq!(permille(1, 2000), 1); // 0.5 permille rounds half up
        assert_eq!(permille(5, 0), 0);
        assert_eq!(lower_median(&mut [5, 1, 3, 2]), Some(2));
        assert_eq!(lower_median(&mut [7]), Some(7));
        assert_eq!(lower_median(&mut []), None);
        assert_eq!(quarter_str(mi(2023, 5)), "2023-Q2");
        assert_eq!(mi_str(mi(2024, 12)), "2024-12");
        assert_eq!(round_for_precision(89, Precision::Minutes), 60);
        assert_eq!(round_for_precision(91, Precision::Minutes), 120);
        assert_eq!(round_for_precision(91, Precision::Seconds), 91);
    }

    #[test]
    fn names_fold_and_usernames() {
        assert_eq!(fold_name("Zoë Laurent"), "zoelaurent");
        assert!(username_matches(Some("maya.okafor"), "Maya Okafor"));
        assert!(username_matches(Some("maya_okafor92"), "Maya Okafor"));
        assert!(!username_matches(Some("mo"), "M O"));
        assert!(!username_matches(None, "Maya Okafor"));
    }
}
