//! Watching vs taking part, your voice, and coverage ("What's in here").

use super::{Ctx, Mi, lower_median, permille};
use crate::model::{ActionKind, Precision, Ts, flags};
use crate::time::date_str;
use crate::view::DefinitionId;
use crate::view::{
    AllTag, Channel, Coverage, DateRange, FileCounts, MonthValue, Notice, NoticeCode, Overlap, SkippedFile,
    SourceCoverage, SourceKind, Span, Stat, TokenCount, VoiceChannel, VoiceRow, WatchTotals, WatchWeek, Watching,
    YearLength,
};
use std::collections::BTreeMap;

const DAY_MS: i64 = 86_400_000;

// ---------------- watching ----------------

fn is_view(k: ActionKind) -> bool {
    matches!(k, ActionKind::PostView | ActionKind::VideoView | ActionKind::AdView | ActionKind::StoryView)
}

pub fn watching(ctx: &Ctx<'_>) -> Option<Watching> {
    let model = ctx.model;
    let views: Vec<Ts> = model.actions.iter().filter(|a| is_view(a.kind)).map(|a| a.ts).collect();
    let (from, to) = (*views.iter().min()?, *views.iter().max()?);
    let (d0, d1) = (ctx.day(from), ctx.day(to));
    // Weeks start on Monday (local).
    let week0 = d0 - i64::from(crate::time::weekday(d0));
    let nweeks = ((d1 - week0) / 7 + 1) as usize;
    let mut weeks = vec![(0u32, 0u32); nweeks];
    let mut tot = WatchTotals::default();
    let in_window = |d: i64| d >= d0 && d <= d1;
    let wk = |d: i64| ((d - week0) / 7) as usize;
    for a in &model.actions {
        let d = ctx.day(a.ts);
        if !in_window(d) {
            continue;
        }
        let w = wk(d);
        let (viewed, engaged) = match a.kind {
            ActionKind::PostView | ActionKind::StoryView => {
                tot.posts_viewed += 1;
                (1, 0)
            }
            ActionKind::VideoView => {
                tot.videos_watched += 1;
                (1, 0)
            }
            ActionKind::AdView => {
                tot.ads_viewed += 1;
                (1, 0)
            }
            ActionKind::Like | ActionKind::Reaction | ActionKind::StoryLike => {
                tot.likes += 1;
                (0, 1)
            }
            ActionKind::Comment => {
                tot.comments += 1;
                (0, 1)
            }
            ActionKind::Post => {
                tot.posts += 1;
                (0, 1)
            }
            _ => (0, 0),
        };
        weeks[w].0 += viewed;
        weeks[w].1 += engaged;
    }
    for m in &model.msgs {
        if m.flags & flags::UNSENT != 0 || !ctx.from_owner(m) {
            continue;
        }
        let d = ctx.day(m.ts);
        if in_window(d) {
            tot.messages += 1;
            weeks[wk(d)].1 += 1;
        }
    }
    let viewed = tot.posts_viewed + tot.videos_watched + tot.ads_viewed;
    let engaged = tot.likes + tot.comments + tot.posts + tot.messages;
    let views_per_action = (engaged > 0).then(|| (viewed + engaged / 2) / engaged);
    let window = DateRange { from: date_str(d0), to: date_str(d1) };
    Some(Watching {
        window: window.clone(),
        weeks: weeks
            .into_iter()
            .enumerate()
            .map(|(i, (viewed, engaged))| WatchWeek { week: date_str(week0 + 7 * i as i64), viewed, engaged })
            .collect(),
        totals: tot,
        views_per_action,
        stat: Stat { n: viewed, range: window, definition: DefinitionId::Watching, overlap: None },
    })
}

// ---------------- voice ----------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceM {
    pub rows: Vec<VoiceRow>,
    /// Sorted by count desc, token asc; longer than shown so hide-names filtering can drop some.
    pub emoji: Vec<TokenCount>,
    pub words: Vec<TokenCount>,
    pub length_by_year: Vec<YearLength>,
    pub n: u32,
    pub range: DateRange,
}

#[derive(Default)]
struct VAcc {
    lens: Vec<u32>,
    messages: u32,
    emoji: u32,
    questions: u32,
    turns: u32,
    double_turns: u32,
}

pub fn voice(ctx: &Ctx<'_>) -> Option<VoiceM> {
    let model = ctx.model;
    let t = ctx.t;
    let mut acc: [VAcc; 4] = Default::default();
    let mut years: BTreeMap<i32, Vec<u32>> = BTreeMap::new();
    let (mut first, mut last) = (i64::MAX, i64::MIN);
    let gap_ms = i64::from(t.new_conversation_gap_s) * 1000;
    let dbl_ms = i64::from(t.double_text_gap_s) * 1000;
    for (ti, th) in model.threads.iter().enumerate() {
        if ctx.thread_owner[ti].is_none() && th.channel == Channel::Whatsapp {
            continue;
        }
        let c = th.channel.index();
        let mut prev: Option<(Ts, bool)> = None;
        let mut run_double = false;
        for &i in &ctx.by_thread[ti] {
            let m = &model.msgs[i as usize];
            if m.flags & flags::UNSENT != 0 {
                continue;
            }
            let own = ctx.from_owner(m);
            let same_conv = prev.is_some_and(|(p, _)| m.ts - p < gap_ms);
            if own {
                let continues_run = same_conv && prev.is_some_and(|(_, po)| po);
                if !continues_run {
                    acc[c].turns += 1;
                    run_double = false;
                } else if !run_double && prev.is_some_and(|(p, _)| m.ts - p >= dbl_ms) {
                    acc[c].double_turns += 1;
                    run_double = true;
                }
                if m.flags & flags::CALL == 0 {
                    let a = &mut acc[c];
                    a.messages += 1;
                    if m.flags & flags::HAS_EMOJI != 0 || m.emoji > 0 {
                        a.emoji += 1;
                    }
                    if m.flags & flags::QUESTION != 0 {
                        a.questions += 1;
                    }
                    if m.len > 0 {
                        a.lens.push(u32::from(m.len));
                        years.entry(ctx.tz.local(m.ts).year).or_default().push(u32::from(m.len));
                    }
                    first = first.min(m.ts);
                    last = last.max(m.ts);
                }
            }
            prev = Some((m.ts, own));
        }
    }
    let total: u32 = acc.iter().map(|a| a.messages).sum();
    if total == 0 {
        return None;
    }
    let row = |ch: VoiceChannel, a: &mut VAcc| VoiceRow {
        channel: ch,
        messages: a.messages,
        median_length: lower_median(&mut a.lens).unwrap_or(0),
        emoji_share: permille(u64::from(a.emoji), u64::from(a.messages)),
        question_share: permille(u64::from(a.questions), u64::from(a.messages)),
        double_text_share: permille(u64::from(a.double_turns), u64::from(a.turns)),
    };
    let mut all = VAcc::default();
    for a in &acc {
        all.lens.extend_from_slice(&a.lens);
        all.messages += a.messages;
        all.emoji += a.emoji;
        all.questions += a.questions;
        all.turns += a.turns;
        all.double_turns += a.double_turns;
    }
    let mut rows = vec![row(VoiceChannel::All(AllTag::All), &mut all)];
    for c in Channel::ALL {
        if acc[c.index()].messages > 0 {
            rows.push(row(VoiceChannel::Channel(c), &mut acc[c.index()]));
        }
    }
    let mut emoji = Vec::new();
    let mut words = Vec::new();
    for (tok, counts) in &model.vocabulary.counts {
        let n: u32 = counts.iter().sum();
        if n < t.min_token_sends || tok.chars().count() > t.max_token_chars {
            continue;
        }
        let tc = TokenCount { token: tok.clone(), count: n };
        if tok.chars().next().is_some_and(char::is_alphanumeric) {
            words.push(tc);
        } else {
            emoji.push(tc);
        }
    }
    let ord = |a: &TokenCount, b: &TokenCount| b.count.cmp(&a.count).then(a.token.cmp(&b.token));
    emoji.sort_by(ord);
    words.sort_by(ord);
    emoji.truncate(t.max_top_emoji);
    words.truncate(t.max_top_words + 100);
    let length_by_year = years
        .into_iter()
        .map(|(year, mut v)| YearLength { year, median_length: lower_median(&mut v).unwrap_or(0) })
        .collect();
    Some(VoiceM { rows, emoji, words, length_by_year, n: total, range: ctx.range(first, last) })
}

// ---------------- coverage ----------------

pub fn coverage(ctx: &Ctx<'_>) -> Coverage {
    let model = ctx.model;
    let mut months: BTreeMap<(SourceKind, Mi), u32> = BTreeMap::new();
    for m in &model.msgs {
        if let Some(s) = ctx.source_of_thread(m.thread) {
            *months.entry((s, ctx.month(m.ts))).or_default() += 1;
        }
    }
    for a in &model.actions {
        let s = model.exports.get(a.export as usize).map_or(a.source, |e| e.source);
        *months.entry((s, ctx.month(a.ts))).or_default() += 1;
    }
    let mut sources: Vec<SourceKind> = model.exports.iter().map(|e| e.source).collect();
    sources.sort();
    sources.dedup();
    let mut src_range: BTreeMap<SourceKind, (Ts, Ts)> = BTreeMap::new();
    let by_source = sources
        .iter()
        .map(|&s| {
            let spans = model
                .exports
                .iter()
                .filter(|e| e.source == s)
                .filter_map(|e| {
                    let (f, l) = (e.first?, e.last?);
                    let r = src_range.entry(s).or_insert((f, l));
                    r.0 = r.0.min(f);
                    r.1 = r.1.max(l);
                    Some(Span { export_id: crate::ids::key('x', e.key), range: ctx.range(f, l) })
                })
                .collect();
            let months = months
                .range((s, Mi::MIN)..=(s, Mi::MAX))
                .map(|(&(_, m), &v)| MonthValue { month: super::mi_str(m), value: i64::from(v) })
                .collect();
            SourceCoverage { source: s, spans, months }
        })
        .collect();
    let mut overlaps = Vec::new();
    let rs: Vec<(SourceKind, (Ts, Ts))> = src_range.into_iter().collect();
    for (i, &(a, ra)) in rs.iter().enumerate() {
        for &(b, rb) in &rs[i + 1..] {
            let (f, l) = (ra.0.max(rb.0), ra.1.min(rb.1));
            if l >= f {
                overlaps.push(Overlap { a, b, range: ctx.range(f, l) });
            }
        }
    }
    let skipped: Vec<SkippedFile> = model
        .skips
        .iter()
        .map(|s| SkippedFile {
            file_id: s.file_id.clone(),
            path: s.path.clone(),
            category: s.category,
            reason: s.reason,
            record_index: s.record_index,
            count: s.count,
        })
        .collect();
    let mut notices: Vec<Notice> =
        model.notices.iter().map(|n| Notice { code: n.code, source: n.source, count: n.count }).collect();
    let android = model.threads.iter().any(|t| t.precision == Precision::Minutes);
    if android && !notices.iter().any(|n| n.code == NoticeCode::AndroidMinutePrecision) {
        notices.push(Notice {
            code: NoticeCode::AndroidMinutePrecision,
            source: Some(SourceKind::Whatsapp),
            count: None,
        });
    }
    let views: Vec<Ts> = model.actions.iter().filter(|a| is_view(a.kind)).map(|a| a.ts).collect();
    if let (Some(&f), Some(&l)) = (views.iter().min(), views.iter().max()) {
        let days = ((l - f) / DAY_MS + 1) as u32;
        if days < ctx.t.short_view_window_days && !notices.iter().any(|n| n.code == NoticeCode::ShortViewWindow) {
            notices.push(Notice {
                code: NoticeCode::ShortViewWindow,
                source: Some(SourceKind::Instagram),
                count: Some(days),
            });
        }
    }
    notices.sort_by_key(|n| (n.code, n.source, n.count));
    Coverage {
        by_source,
        files: FileCounts {
            read: model.files.read,
            skipped: skipped.iter().map(|s| s.count).sum(),
            not_used: model.files.not_used,
            media_ignored: model.files.media_ignored,
            bytes_read: model.files.bytes_read,
        },
        skipped,
        overlaps,
        notices,
    }
}
