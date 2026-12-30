//! People: one-to-one relationships (merged across apps only by confirmed matches), groups
//! kept separate. Conversations, initiation, reply times, closeness, drift/return, and the
//! per-person channel history used by "Where you talk".

use super::{Ctx, MatchM, Mi, lower_median, mi_str, quarter_str, round_for_precision};
use crate::model::{Precision, ThreadKind, Ts, flags};
use crate::view::{Channel, DateRange, MatchState, MonthValue, PersonStatus, QuarterChannels};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;

const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftM {
    /// First month of the low window.
    pub from: Mi,
    /// Mean messages per month, x10 (integer maths).
    pub baseline_x10: u32,
    pub window_x10: u32,
    /// Month of the last message after the drop, if any.
    pub last_msg: Mi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonM {
    /// Group id = smallest person index in the merged group; its key is the person key.
    pub key: u32,
    /// Person index whose name is shown (prefers a non-Instagram full name).
    pub display: u32,
    pub members: Vec<u32>,
    pub channels: Vec<Channel>,
    pub messages: u32,
    pub first: Ts,
    pub last: Ts,
    pub covered_until: Ts,
    pub monthly: BTreeMap<Mi, [u32; 4]>,
    pub closeness: Vec<MonthValue>,
    pub conv_you: u32,
    pub conv_them: u32,
    pub conv_first: Ts,
    pub conv_last: Ts,
    pub reply_you: Option<u32>,
    pub reply_them: Option<u32>,
    pub n_reply_you: u32,
    pub n_reply_them: u32,
    pub reply_first: Ts,
    pub reply_last: Ts,
    pub status: PersonStatus,
    pub status_month: Option<Mi>,
    pub drift: Option<DriftM>,
    /// (first quiet month, first month back) for `Returned`.
    pub returned: Option<(Mi, Mi)>,
    pub moves: Vec<(Channel, Channel, Mi)>,
    pub quarters: Vec<QuarterChannels>,
    pub wa_only: bool,
    /// An unanswered cross-app suggestion whose other side was active after this person's
    /// drop: the "drop" may be a move, so no drift finding.
    pub pending_match_active: bool,
}

impl PersonM {
    pub fn initiation_share(&self, min_conversations: u32) -> Option<u16> {
        let n = self.conv_you + self.conv_them;
        (n >= min_conversations).then(|| super::permille(u64::from(self.conv_you), u64::from(n)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupM {
    pub thread: u32,
    pub channel: Channel,
    pub members: u32,
    pub messages: u32,
    pub your_share: Option<u16>,
    pub first: Ts,
    pub last: Ts,
}

#[derive(Default)]
struct Acc {
    members: Vec<u32>,
    threads: Vec<u32>,
    channels: [bool; 4],
    messages: u32,
    first: Ts,
    last: Ts,
    monthly: BTreeMap<Mi, [u32; 4]>,
    conv_you: u32,
    conv_them: u32,
    conv_first: Ts,
    conv_last: Ts,
    reply_you: Vec<u32>,
    reply_them: Vec<u32>,
    reply_first: Ts,
    reply_last: Ts,
    minutes: bool,
}

fn span(first: &mut Ts, last: &mut Ts, ts: Ts) {
    if *first == 0 || ts < *first {
        *first = ts;
    }
    if ts > *last {
        *last = ts;
    }
}

pub fn compute(ctx: &Ctx<'_>, matches: &[MatchM]) -> (Vec<PersonM>, Vec<GroupM>) {
    let model = ctx.model;
    let gap_ms = i64::from(ctx.t.new_conversation_gap_s) * 1000;
    let max_reply_ms = i64::from(ctx.t.max_reply_s) * 1000;
    let mut accs: FxHashMap<u32, Acc> = FxHashMap::default();
    let mut groups = Vec::new();

    for (ti, th) in model.threads.iter().enumerate() {
        let ti = ti as u32;
        let msgs = &ctx.by_thread[ti as usize];
        if th.kind == ThreadKind::Group {
            let total = msgs.iter().filter(|&&i| model.msgs[i as usize].flags & flags::UNSENT == 0).count() as u32;
            if total == 0 {
                continue;
            }
            let owner = ctx.thread_owner[ti as usize];
            let own = msgs.iter().filter(|&&i| ctx.from_owner(&model.msgs[i as usize])).count() as u64;
            let first = msgs.first().map_or(0, |&i| model.msgs[i as usize].ts);
            let last = msgs.last().map_or(0, |&i| model.msgs[i as usize].ts);
            groups.push(GroupM {
                thread: ti,
                channel: th.channel,
                members: th.participants.len() as u32,
                messages: total,
                your_share: owner.map(|_| super::permille(own, u64::from(total))),
                first,
                last,
            });
            continue;
        }
        let Some(owner) = ctx.thread_owner[ti as usize] else { continue };
        let Some(other) = th.participants.iter().copied().find(|&p| p != owner && !ctx.owner[p as usize]) else {
            continue;
        };
        let g = ctx.group[other as usize];
        let acc = accs.entry(g).or_default();
        if !acc.members.contains(&other) {
            acc.members.push(other);
        }
        acc.threads.push(ti);
        acc.minutes |= th.precision == Precision::Minutes;
        let mut prev: Option<(Ts, bool)> = None;
        for &i in msgs {
            let m = &model.msgs[i as usize];
            if m.flags & flags::UNSENT != 0 {
                continue;
            }
            let own = m.sender == owner;
            acc.channels[th.channel.index()] = true;
            acc.messages += 1;
            span(&mut acc.first, &mut acc.last, m.ts);
            acc.monthly.entry(ctx.month(m.ts)).or_default()[th.channel.index()] += 1;
            match prev {
                Some((pts, _)) if m.ts - pts < gap_ms => {
                    if let Some((pts, pown)) = prev.filter(|p| p.1 != own) {
                        let _ = pown;
                        let d = m.ts - pts;
                        if d <= max_reply_ms {
                            let s = (d / 1000) as u32;
                            if own {
                                acc.reply_you.push(s)
                            } else {
                                acc.reply_them.push(s)
                            }
                            span(&mut acc.reply_first, &mut acc.reply_last, m.ts);
                        }
                    }
                }
                _ => {
                    if own {
                        acc.conv_you += 1
                    } else {
                        acc.conv_them += 1
                    }
                    span(&mut acc.conv_first, &mut acc.conv_last, m.ts);
                }
            }
            prev = Some((m.ts, own));
        }
    }

    let mut keys: Vec<u32> = accs.keys().copied().collect();
    keys.sort_unstable();
    let mut persons = Vec::with_capacity(keys.len());
    for g in keys {
        let Some(mut a) = accs.remove(&g) else { continue };
        if a.messages == 0 {
            continue;
        }
        a.members.sort_unstable();
        a.threads.sort_unstable();
        persons.push(finish(ctx, g, a, matches));
    }
    persons.sort_by(|a, b| b.messages.cmp(&a.messages).then(a.key.cmp(&b.key)));
    groups.sort_by(|a, b| b.messages.cmp(&a.messages).then(a.thread.cmp(&b.thread)));
    (persons, groups)
}

fn finish(ctx: &Ctx<'_>, g: u32, mut a: Acc, matches: &[MatchM]) -> PersonM {
    let t = ctx.t;
    let model = ctx.model;
    // Coverage end: the latest instant any of this person's chats is covered, capped at
    // the end of a chat whose export stops while that chat is still active.
    let mut cov_end = 0;
    let mut cap = i64::MAX;
    for &ti in &a.threads {
        let cu = ctx.thread_covered_until(ti);
        let last = ctx.by_thread[ti as usize].last().map_or(0, |&i| model.msgs[i as usize].ts);
        let cu = cu.max(last);
        cov_end = cov_end.max(cu);
        if last >= cu - 31 * DAY_MS {
            cap = cap.min(cu);
        }
    }
    let wa_only = a.channels.iter().enumerate().all(|(i, &on)| !on || i == Channel::Whatsapp.index());
    let full_end = cov_end;
    if cap < cov_end && !wa_only {
        cov_end = cap.max(a.last);
    }
    let first_m = ctx.month(a.first);
    let end_m = ctx.month(cov_end.max(a.last));
    let series: Vec<u32> = (first_m..=end_m).map(|m| a.monthly.get(&m).map_or(0, |c| c.iter().sum())).collect();
    let closeness =
        (first_m..=end_m).zip(&series).map(|(m, &v)| MonthValue { month: mi_str(m), value: i64::from(v) }).collect();

    // Drift / return state machine over complete covered months.
    let (bm, wm) = (t.drift_baseline_months as usize, t.drift_window_months as usize);
    let after = (t.drift_min_covered_after_months as usize).max(wm);
    let n = series.len();
    let mut drift: Option<DriftM> = None;
    let mut returned: Option<(Mi, Mi)> = None;
    let mut status = None;
    if !wa_only {
        let mut i = bm;
        let mut low: Option<(usize, u64)> = None; // (drift start, baseline sum)
        while i + after <= n {
            let base: u64 = series[i - bm..i].iter().map(|&v| u64::from(v)).sum();
            let win: u64 = series[i..i + wm].iter().map(|&v| u64::from(v)).sum();
            match low {
                None => {
                    let enough = base >= u64::from(t.drift_min_baseline_per_month) * bm as u64;
                    // win/wm < base/bm * p/1000
                    if enough && win * bm as u64 * 1000 < base * wm as u64 * u64::from(t.drift_drop_permille) {
                        let last_msg = (i..n).rev().find(|&k| series[k] > 0).unwrap_or(i);
                        drift = Some(DriftM {
                            from: first_m + i as Mi,
                            baseline_x10: (base * 10 / bm as u64) as u32,
                            window_x10: (win * 10 / wm as u64) as u32,
                            last_msg: first_m + last_msg as Mi,
                        });
                        status = Some((PersonStatus::Drifted, first_m + i as Mi));
                        low = Some((i, base));
                        returned = None;
                        i += wm;
                        continue;
                    }
                }
                Some((d, old_base)) => {
                    let quiet = i - d;
                    if quiet >= t.return_min_quiet_months as usize
                        && win * bm as u64 * 1000 >= old_base * wm as u64 * u64::from(t.return_recover_permille)
                    {
                        returned = Some((first_m + d as Mi, first_m + i as Mi));
                        status = Some((PersonStatus::Returned, first_m + i as Mi));
                        low = None;
                        i += wm;
                        continue;
                    }
                }
            }
            i += 1;
        }
    }
    let data_end = ctx.data_end.unwrap_or(full_end);
    let status = match status {
        Some((s, m)) => (s, Some(m)),
        None if a.last >= full_end - 31 * DAY_MS && full_end < data_end - 31 * DAY_MS => {
            (PersonStatus::ExportEnded, Some(ctx.month(full_end)))
        }
        None if end_m - first_m < 12 => (PersonStatus::New, Some(first_m)),
        None if a.messages < 30 => (PersonStatus::TooLittleData, None),
        None => (PersonStatus::Steady, None),
    };
    if status.0 != PersonStatus::Drifted {
        drift = drift.filter(|_| status.0 == PersonStatus::Returned);
    }

    // Channel moves: majority channel per month (>= move_min_messages), held >= move_min_months.
    let mut majority: Vec<(Mi, Channel)> = Vec::new();
    for (&m, c) in &a.monthly {
        let total: u32 = c.iter().sum();
        if total < t.move_min_messages {
            continue;
        }
        let best = (0..4).max_by_key(|&k| (c[k], std::cmp::Reverse(k))).unwrap_or(0);
        majority.push((m, Channel::ALL[best]));
    }
    let mut moves = Vec::new();
    if let Some(&(_, first_c)) = majority.first() {
        let mut cur = first_c;
        let hold = t.move_min_months as usize;
        for k in 0..majority.len() {
            let (m, c) = majority[k];
            if c != cur && k + hold <= majority.len() && majority[k..k + hold].iter().all(|x| x.1 == c) {
                moves.push((cur, c, m));
                cur = c;
            }
        }
    }
    let mut q: BTreeMap<Mi, [u32; 4]> = BTreeMap::new();
    for (&m, c) in &a.monthly {
        let slot = q.entry(m - m.rem_euclid(3)).or_default();
        for k in 0..4 {
            slot[k] += c[k];
        }
    }
    let quarters = q.into_iter().map(|(m, counts)| QuarterChannels { quarter: quarter_str(m), counts }).collect();

    let pending_match_active = matches.iter().any(|mm| {
        mm.state == MatchState::Suggested
            && drift.as_ref().is_some_and(|d| {
                let other = if a.members.contains(&mm.a) {
                    Some(mm.b)
                } else if a.members.contains(&mm.b) {
                    Some(mm.a)
                } else {
                    None
                };
                other.is_some_and(|o| person_active_after(ctx, o, d.from))
            })
    });

    let display = a
        .members
        .iter()
        .copied()
        .min_by_key(|&p| (model.people[p as usize].app == crate::view::App::Instagram, p))
        .unwrap_or(g);
    let minutes = a.minutes;
    let rp = |v: Option<u32>| {
        v.map(|s| round_for_precision(s, if minutes { Precision::Minutes } else { Precision::Millis }))
    };
    let min_side = t.min_replies_per_side as usize;
    let reply_you = if a.reply_you.len() >= min_side { rp(lower_median(&mut a.reply_you)) } else { None };
    let reply_them = if a.reply_them.len() >= min_side { rp(lower_median(&mut a.reply_them)) } else { None };
    PersonM {
        key: g,
        display,
        members: a.members,
        channels: Channel::ALL.iter().copied().filter(|c| a.channels[c.index()]).collect(),
        messages: a.messages,
        first: a.first,
        last: a.last,
        covered_until: full_end,
        monthly: a.monthly,
        closeness,
        conv_you: a.conv_you,
        conv_them: a.conv_them,
        conv_first: a.conv_first,
        conv_last: a.conv_last,
        reply_you,
        reply_them,
        n_reply_you: a.reply_you.len() as u32,
        n_reply_them: a.reply_them.len() as u32,
        reply_first: a.reply_first,
        reply_last: a.reply_last,
        status: status.0,
        status_month: status.1,
        drift,
        returned,
        moves,
        quarters,
        wa_only,
        pending_match_active,
    }
}

/// Does person `p` have one-to-one messages in or after month `from`?
fn person_active_after(ctx: &Ctx<'_>, p: u32, from: Mi) -> bool {
    ctx.model.threads.iter().enumerate().any(|(ti, th)| {
        th.kind == ThreadKind::OneToOne
            && th.participants.contains(&p)
            && ctx.by_thread[ti].last().is_some_and(|&i| ctx.month(ctx.model.msgs[i as usize].ts) >= from)
    })
}

/// All messages by quarter and channel; channels present; the date range all present
/// channels' exports cover (if >= min_overlap_days).
pub fn overall_channels(ctx: &Ctx<'_>) -> (Vec<QuarterChannels>, Vec<Channel>, Option<DateRange>) {
    let mut q: BTreeMap<Mi, [u32; 4]> = BTreeMap::new();
    let mut present = [false; 4];
    for m in &ctx.model.msgs {
        if m.flags & flags::UNSENT != 0 {
            continue;
        }
        let mo = ctx.month(m.ts);
        let c = ctx.channel(m).index();
        q.entry(mo - mo.rem_euclid(3)).or_default()[c] += 1;
        present[c] = true;
    }
    let channels: Vec<Channel> = Channel::ALL.iter().copied().filter(|c| present[c.index()]).collect();
    // Per channel: [earliest export start, latest export end] among exports holding it.
    let mut cov: [(Ts, Ts); 4] = [(i64::MAX, i64::MIN); 4];
    for th in &ctx.model.threads {
        if let Some(e) = ctx.model.exports.get(th.export as usize) {
            let c = &mut cov[th.channel.index()];
            if let (Some(f), Some(l)) = (e.first, e.last) {
                c.0 = c.0.min(f);
                c.1 = c.1.max(l);
            }
        }
    }
    let mut overlap = None;
    if channels.len() >= 2 {
        let from = channels.iter().map(|c| cov[c.index()].0).max().unwrap_or(i64::MAX);
        let to = channels.iter().map(|c| cov[c.index()].1).min().unwrap_or(i64::MIN);
        if to > from && (to - from) / DAY_MS >= i64::from(ctx.t.min_overlap_days) {
            overlap = Some(ctx.range(from, to));
        }
    }
    let quarters = q.into_iter().map(|(m, counts)| QuarterChannels { quarter: quarter_str(m), counts }).collect();
    (quarters, channels, overlap)
}
