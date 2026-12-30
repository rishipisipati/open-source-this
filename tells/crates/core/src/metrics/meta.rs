//! "You, according to Meta": interest labels from the export, checked against the pages and
//! accounts you liked, reacted to, commented on or followed. Matching is by keyword
//! (metrics/topics.rs), so some pairs are missed; METRICS.md says so.

use super::topics::{TOPICS, target_mentions, topic_of, words};
use super::{Ctx, Mi};
use crate::model::{ActionKind, InferenceKind, Ts};
use crate::view::{
    Advertisers, DateRange, InterestRow, InterestStatus, SourceKind, TopicYears, UnlistedTopic, YearCount,
};
use std::collections::BTreeMap;

pub const MAX_ADVERTISERS: usize = 1000;
pub const MAX_TOPICS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleM {
    pub label: String,
    pub topic: Option<usize>,
    pub last: Mi,
    pub evidence: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentTopicM {
    pub topic: usize,
    /// Evidence in the last 12 months before the data end.
    pub recent: u32,
    pub since: Mi,
    pub listed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaM {
    pub interests: Vec<InterestRow>,
    pub unlisted: Vec<UnlistedTopic>,
    pub topics: Vec<TopicYears>,
    pub advertisers: Advertisers,
    pub has_evidence: bool,
    pub n_interests: u32,
    pub n_backed: u32,
    pub evidence_n: u32,
    pub range: Option<DateRange>,
    pub stale: Vec<StaleM>,
    pub recent: Vec<RecentTopicM>,
    pub sources: Vec<SourceKind>,
}

fn is_evidence(k: ActionKind) -> bool {
    matches!(
        k,
        ActionKind::Like | ActionKind::Reaction | ActionKind::Comment | ActionKind::Follow | ActionKind::StoryLike
    )
}

pub fn compute(ctx: &Ctx<'_>) -> Option<MetaM> {
    let model = ctx.model;
    if model.inferences.is_empty() {
        return None;
    }
    let t = ctx.t;
    // Evidence pool: (ts, month, target index).
    let target_words: Vec<Vec<String>> = model.targets.iter().map(|s| words(s)).collect();
    let target_topic: Vec<Option<usize>> = model.targets.iter().map(|s| topic_of(s)).collect();
    let ev: Vec<(Ts, Mi, u32)> = model
        .actions
        .iter()
        .filter(|a| is_evidence(a.kind))
        .filter_map(|a| a.target.map(|tg| (a.ts, ctx.month(a.ts), tg)))
        .collect();
    let data_end_m = ctx.data_end.map_or(0, |e| ctx.month(e));
    let recent_from = data_end_m - t.stale_after_months as Mi + 1;

    // Per topic: evidence by month.
    let mut topic_months: Vec<BTreeMap<Mi, u32>> = vec![BTreeMap::new(); TOPICS.len()];
    for &(_, m, tg) in &ev {
        if let Some(Some(k)) = target_topic.get(tg as usize) {
            *topic_months[*k].entry(m).or_default() += 1;
        }
    }

    let mut rows = Vec::new();
    let mut stale = Vec::new();
    let mut listed = vec![false; TOPICS.len()];
    let mut sources: Vec<SourceKind> = Vec::new();
    let (mut n_interests, mut n_backed) = (0u32, 0u32);
    for inf in model.inferences.iter().filter(|i| i.kind == InferenceKind::Interest) {
        n_interests += 1;
        if !sources.contains(&inf.source) {
            sources.push(inf.source);
        }
        let end_m = model.exports.get(inf.export as usize).and_then(|e| e.last).map_or(data_end_m, |e| ctx.month(e));
        let topic = topic_of(&inf.label);
        let (evidence, last) = match topic {
            Some(k) => {
                listed[k] = true;
                let months = &topic_months[k];
                (months.values().sum::<u32>(), months.keys().next_back().copied())
            }
            None => {
                let kws: Vec<String> = words(&inf.label).into_iter().filter(|w| w.chars().count() >= 4).collect();
                let mut n = 0u32;
                let mut last = None;
                if !kws.is_empty() {
                    for &(_, m, tg) in &ev {
                        if target_words.get(tg as usize).is_some_and(|w| target_mentions(w, &kws)) {
                            n += 1;
                            last = Some(last.map_or(m, |l: Mi| l.max(m)));
                        }
                    }
                }
                (n, last)
            }
        };
        let status = match last {
            None => InterestStatus::Unbacked,
            Some(l) if l > end_m - t.stale_after_months as Mi => InterestStatus::Backed,
            Some(_) => InterestStatus::Stale,
        };
        if status == InterestStatus::Backed {
            n_backed += 1;
        }
        if let (InterestStatus::Stale, Some(l)) = (status, last) {
            stale.push(StaleM { label: inf.label.clone(), topic, last: l, evidence });
        }
        rows.push(InterestRow {
            label: inf.label.clone(),
            source: inf.source,
            status,
            topic: topic.map(|k| TOPICS[k].0.to_owned()),
            evidence,
            last_evidence: last.map(super::mi_str),
        });
    }
    let rank = |s: InterestStatus| match s {
        InterestStatus::Stale => 0,
        InterestStatus::Backed => 1,
        InterestStatus::Unbacked => 2,
    };
    rows.sort_by(|a, b| (rank(a.status), &a.label, a.source).cmp(&(rank(b.status), &b.label, b.source)));
    stale.sort_by(|a, b| b.evidence.cmp(&a.evidence).then(a.label.cmp(&b.label)));

    let mut recent: Vec<RecentTopicM> = Vec::new();
    for (k, months) in topic_months.iter().enumerate() {
        let r: u32 = months.range(recent_from..).map(|(_, v)| v).sum();
        let Some(&since) = months.keys().next() else { continue };
        if r > 0 {
            recent.push(RecentTopicM { topic: k, recent: r, since, listed: listed[k] });
        }
    }
    recent.sort_by(|a, b| b.recent.cmp(&a.recent).then(a.topic.cmp(&b.topic)));
    let unlisted = recent
        .iter()
        .filter(|r| !r.listed && r.recent >= t.unlisted_min_evidence)
        .map(|r| UnlistedTopic {
            topic: TOPICS[r.topic].0.to_owned(),
            evidence: r.recent,
            since: super::mi_str(r.since),
        })
        .collect();

    let mut totals: Vec<(u32, usize)> =
        topic_months.iter().enumerate().map(|(k, m)| (m.values().sum::<u32>(), k)).filter(|x| x.0 > 0).collect();
    totals.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let topics = totals
        .iter()
        .take(MAX_TOPICS)
        .map(|&(_, k)| {
            let mut by_year: BTreeMap<i32, u32> = BTreeMap::new();
            for (&m, &v) in &topic_months[k] {
                *by_year.entry(m.div_euclid(12)).or_default() += v;
            }
            TopicYears {
                topic: TOPICS[k].0.to_owned(),
                by_year: by_year.into_iter().map(|(year, count)| YearCount { year, count }).collect(),
            }
        })
        .collect();

    let mut adv: Vec<String> =
        model.inferences.iter().filter(|i| i.kind == InferenceKind::Advertiser).map(|i| i.label.clone()).collect();
    adv.sort();
    adv.dedup();
    let count = adv.len() as u32;
    adv.truncate(MAX_ADVERTISERS);

    let range = match (ev.iter().map(|e| e.0).min(), ev.iter().map(|e| e.0).max()) {
        (Some(a), Some(b)) => Some(ctx.range(a, b)),
        _ => None,
    };
    sources.sort();
    Some(MetaM {
        interests: rows,
        unlisted,
        topics,
        advertisers: Advertisers { count, names: adv },
        has_evidence: !ev.is_empty(),
        n_interests,
        n_backed,
        evidence_n: ev.len() as u32,
        range,
        stale,
        recent,
        sources,
    })
}
