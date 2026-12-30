//! Findings: metric results that pass their own threshold, as plain-language sentences,
//! ranked by strength (0..=1000, ties by id). 0..=max_findings; never padded.
//! Each finding mentions a person only if that person's own metric passed its threshold.

pub mod game;
pub mod text;

use crate::config::Thresholds;
use crate::metrics::{Metrics, Mi, PersonM, mi_str};
use crate::model::Model;
use crate::time::{TzTable, date_str, days_from_civil};
use crate::view::{
    Bar, Chart, ChartUnit, DateRange, DefinitionId, Finding, FindingKind, MonthMark, PersonStatus, Screen, Seg, Stat,
    VoiceChannel,
};
use crate::view_build::Names;
use text::{channel_name, count, duration, hour, month_name, month_year, num, pct, person, text};

/// Max findings of one kind, so the list stays varied.
pub const MAX_PER_KIND: usize = 2;

pub struct Env<'a> {
    pub m: &'a Metrics,
    pub model: &'a Model,
    pub names: &'a Names,
    pub tz: &'a TzTable,
    pub t: &'a Thresholds,
}

impl Env<'_> {
    pub fn range(&self, a: i64, b: i64) -> DateRange {
        DateRange { from: date_str(self.tz.local(a).epoch_day), to: date_str(self.tz.local(b).epoch_day) }
    }
    pub fn pkey(&self, p: &PersonM) -> String {
        crate::ids::key('p', self.model.people[p.key as usize].key)
    }
    pub fn short(&self, p: &PersonM) -> String {
        self.names.short(p.display).to_owned()
    }
    pub fn full(&self, p: &PersonM) -> String {
        self.names.full(p.display).to_owned()
    }
}

fn month_range(from: Mi, to: Mi) -> DateRange {
    let first = days_from_civil(from.div_euclid(12), (from.rem_euclid(12) + 1) as u8, 1);
    let next = to + 1;
    let last = days_from_civil(next.div_euclid(12), (next.rem_euclid(12) + 1) as u8, 1) - 1;
    DateRange { from: date_str(first), to: date_str(last) }
}

fn stat(n: u32, range: DateRange, definition: DefinitionId) -> Stat {
    Stat { n, range, definition, overlap: None }
}

fn kind_id(k: FindingKind) -> &'static str {
    match k {
        FindingKind::Initiation => "initiation",
        FindingKind::ReplyGap => "reply_gap",
        FindingKind::ChannelMove => "channel_move",
        FindingKind::Drift => "drift",
        FindingKind::Return => "return",
        FindingKind::LateNightShift => "late_night_shift",
        FindingKind::MetaStale => "meta_stale",
        FindingKind::MetaUnlisted => "meta_unlisted",
        FindingKind::PeakHour => "peak_hour",
        FindingKind::Voice => "voice",
        FindingKind::Watching => "watching",
    }
}

pub fn find(env: &Env<'_>) -> Vec<Finding> {
    let mut all = Vec::new();
    for p in &env.m.persons {
        all.extend(initiation(env, p));
        all.extend(reply_gap(env, p));
        all.extend(channel_move(env, p));
        all.extend(drift(env, p));
    }
    all.extend(late_night(env));
    all.extend(meta(env));
    all.extend(peak_hour(env));
    all.extend(voice(env));
    all.extend(watching(env));
    all.sort_by(|a, b| b.strength.cmp(&a.strength).then(a.id.cmp(&b.id)));
    let mut out: Vec<Finding> = Vec::new();
    for f in all {
        if out.len() >= env.t.max_findings {
            break;
        }
        if out.iter().filter(|x| x.kind == f.kind).count() >= MAX_PER_KIND {
            continue;
        }
        out.push(f);
    }
    out
}

/// Strength scaled down when the sample is small (full weight from `full_n`).
fn scale(strength: u32, n: u32, full_n: u32) -> u16 {
    let s = if n >= full_n { strength } else { strength * n / full_n.max(1) };
    s.min(1000) as u16
}

pub fn initiation_sentence(env: &Env<'_>, p: &PersonM, share: u16) -> Vec<Seg> {
    let n = p.conv_you + p.conv_them;
    let since = env.tz.local(p.conv_first).year;
    let (name, key) = (env.short(p), env.pkey(p));
    if share >= 500 {
        vec![
            text("You usually text "),
            person(&name, &key),
            text(" first: "),
            num(pct(share)),
            text(" of "),
            num(count(n)),
            text(format!(" conversations since {since}.")),
        ]
    } else {
        vec![
            person(&name, &key),
            text(" usually texts you first: "),
            num(pct(1000 - share)),
            text(" of "),
            num(count(n)),
            text(format!(" conversations since {since}.")),
        ]
    }
}

fn initiation(env: &Env<'_>, p: &PersonM) -> Option<Finding> {
    let t = env.t;
    let share = p.initiation_share(t.min_conversations)?;
    let thr = t.initiation_finding_permille;
    if share < thr && share > 1000 - thr {
        return None;
    }
    let n = p.conv_you + p.conv_them;
    let dev = u32::from(share.abs_diff(500));
    let key = env.pkey(p);
    Some(Finding {
        id: format!("initiation:{key}"),
        kind: FindingKind::Initiation,
        strength: scale(400 + dev, n, 100),
        sentence: initiation_sentence(env, p, share),
        person_keys: vec![key],
        stat: stat(n, env.range(p.conv_first, p.conv_last), DefinitionId::Initiation),
        chart: Chart::Split {
            unit: ChartUnit::Count,
            left: Bar { label: "You started".into(), value: i64::from(p.conv_you), highlight: share >= 500 },
            right: Bar {
                label: format!("{} started", env.short(p)),
                value: i64::from(p.conv_them),
                highlight: share < 500,
            },
        },
        screen: Screen::People,
    })
}

pub fn reply_sentence(env: &Env<'_>, p: &PersonM) -> Option<Vec<Seg>> {
    let (you, them) = (p.reply_you?, p.reply_them?);
    let (name, key) = (env.short(p), env.pkey(p));
    Some(vec![
        text("You answer "),
        person(&name, &key),
        text(" in about "),
        num(duration(you)),
        text(". "),
        person(&name, &key),
        text(" takes about "),
        num(duration(them)),
        text("."),
    ])
}

fn reply_gap(env: &Env<'_>, p: &PersonM) -> Option<Finding> {
    let t = env.t;
    let (you, them) = (p.reply_you?, p.reply_them?);
    let (fast, slow) = (you.min(them).max(1), you.max(them));
    if slow < fast * t.reply_gap_ratio || slow - fast < t.reply_gap_min_diff_s {
        return None;
    }
    let r10 = slow * 10 / fast;
    let n = p.n_reply_you + p.n_reply_them;
    let key = env.pkey(p);
    Some(Finding {
        id: format!("reply_gap:{key}"),
        kind: FindingKind::ReplyGap,
        strength: scale(400 + (r10.saturating_sub(10 * t.reply_gap_ratio) * 5).min(450), n, 100),
        sentence: reply_sentence(env, p)?,
        person_keys: vec![key],
        stat: stat(n, env.range(p.reply_first, p.reply_last), DefinitionId::ReplyTime),
        chart: Chart::Split {
            unit: ChartUnit::Seconds,
            left: Bar { label: "Your median reply".into(), value: i64::from(you), highlight: true },
            right: Bar { label: format!("{}'s median reply", env.short(p)), value: i64::from(them), highlight: false },
        },
        screen: Screen::People,
    })
}

pub fn move_sentence(env: &Env<'_>, p: &PersonM) -> Option<Vec<Seg>> {
    let first = p.moves.first()?;
    let (name, key) = (env.short(p), env.pkey(p));
    let same_year = p.moves.iter().all(|m| m.2.div_euclid(12) == first.2.div_euclid(12));
    let mut s = Vec::new();
    if same_year {
        s.push(text(format!("In {} your chat with ", first.2.div_euclid(12))));
        s.push(person(&name, &key));
        s.push(text(format!(" moved from {} to {}", channel_name(first.0), channel_name(first.1))));
        for m in &p.moves[1..] {
            s.push(text(format!(", then to {}", channel_name(m.1))));
        }
    } else {
        s.push(text("Your chat with "));
        s.push(person(&name, &key));
        s.push(text(format!(
            " moved from {} to {} in {}",
            channel_name(first.0),
            channel_name(first.1),
            month_year(first.2)
        )));
        for m in &p.moves[1..] {
            s.push(text(format!(", then to {} in {}", channel_name(m.1), month_year(m.2))));
        }
    }
    s.push(text("."));
    Some(s)
}

fn channel_move(env: &Env<'_>, p: &PersonM) -> Option<Finding> {
    if p.moves.is_empty() || p.messages < env.t.min_conversations {
        return None;
    }
    let key = env.pkey(p);
    let mut st = stat(p.messages, env.range(p.first, p.last), DefinitionId::ChannelMove);
    st.overlap.clone_from(&env.m.channel_overlap);
    Some(Finding {
        id: format!("channel_move:{key}"),
        kind: FindingKind::ChannelMove,
        strength: move_strength(p),
        sentence: move_sentence(env, p)?,
        person_keys: vec![key],
        stat: st,
        chart: Chart::Channels { quarters: p.quarters.clone() },
        screen: Screen::Where,
    })
}

/// Moves between apps rank higher than Messenger -> encrypted Messenger alone, which Meta
/// switched on by default for many chats (not necessarily your choice).
fn move_strength(p: &PersonM) -> u16 {
    use crate::view::App;
    let cross_app = p.moves.iter().filter(|m| m.0.app() != m.1.app()).count() as u16;
    let same_app = p.moves.len() as u16 - cross_app;
    if cross_app == 0 { 450 } else { (550 + 100 * (cross_app - 1) + 50 * same_app).min(800) }
        .min(if p.channels.iter().all(|c| c.app() == App::Messenger) { 450 } else { 1000 })
}

fn closeness_chart(p: &PersonM, marks: Vec<MonthMark>) -> Chart {
    Chart::Series { unit: ChartUnit::Count, points: p.closeness.clone(), marks }
}

pub fn drift_sentence(env: &Env<'_>, p: &PersonM) -> Option<Vec<Seg>> {
    let (name, key) = (env.short(p), env.pkey(p));
    let cov = env.tz.local(p.covered_until.max(p.last));
    let runs_to = month_year(crate::metrics::mi(cov.year, cov.month));
    match p.status {
        PersonStatus::Drifted => {
            let d = p.drift.as_ref()?;
            let after: u32 =
                p.monthly.range(d.from + env.t.drift_window_months as Mi..).map(|(_, c)| c.iter().sum::<u32>()).sum();
            if after == 0 {
                let last = env.tz.local(p.last);
                Some(vec![
                    text("You and "),
                    person(&name, &key),
                    text(" last spoke in "),
                    num(month_year(crate::metrics::mi(last.year, last.month))),
                    text(". Your data runs to "),
                    num(runs_to),
                    text("."),
                ])
            } else {
                Some(vec![
                    text("You and "),
                    person(&name, &key),
                    text(" went from about "),
                    num(format!("{}", (d.baseline_x10 + 5) / 10)),
                    text(" messages a month to "),
                    num(format!("{}", (d.window_x10 + 5) / 10)),
                    text(format!(", starting {}. Your data runs to ", month_year(d.from))),
                    num(runs_to),
                    text("."),
                ])
            }
        }
        PersonStatus::Returned => {
            let (q, back) = p.returned?;
            Some(vec![
                text("You and "),
                person(&name, &key),
                text(" were quiet for "),
                num(format!("{}{}months", back - q, text::NBSP)),
                text(", then picked up again in "),
                num(month_year(back)),
                text("."),
            ])
        }
        _ => None,
    }
}

fn drift(env: &Env<'_>, p: &PersonM) -> Option<Finding> {
    if p.wa_only || p.pending_match_active {
        return None;
    }
    let key = env.pkey(p);
    let (kind, strength, def, mark) = match p.status {
        PersonStatus::Drifted => {
            let d = p.drift.as_ref()?;
            (
                FindingKind::Drift,
                500 + (d.baseline_x10 / 2).min(300) as u16,
                DefinitionId::Drift,
                (d.from, "Went quiet"),
            )
        }
        PersonStatus::Returned => {
            let (_, back) = p.returned?;
            (FindingKind::Return, 550, DefinitionId::Return, (back, "Came back"))
        }
        _ => return None,
    };
    let mut marks = vec![MonthMark { month: mi_str(mark.0), label: mark.1.into() }];
    let cov_end = env.tz.local(p.covered_until);
    let cov_m = crate::metrics::mi(cov_end.year, cov_end.month);
    if cov_m != mark.0 {
        marks.push(MonthMark { month: mi_str(cov_m), label: "Data ends".into() });
    }
    let mut st = stat(p.messages, env.range(p.first, p.covered_until.max(p.last)), def);
    st.overlap = Some(env.range(p.first, p.covered_until.max(p.last)));
    Some(Finding {
        id: format!("{}:{key}", kind_id(kind)),
        kind,
        strength,
        sentence: drift_sentence(env, p)?,
        person_keys: vec![key],
        stat: st,
        chart: closeness_chart(p, marks),
        screen: Screen::People,
    })
}

pub fn late_sentence(env: &Env<'_>, s: &crate::metrics::rhythm::ShiftM) -> Vec<Seg> {
    let t = env.t;
    let span = if s.from == s.to {
        format!("In {}, ", month_year(s.from))
    } else if s.from.div_euclid(12) == s.to.div_euclid(12) {
        format!("From {} to {}, ", month_name(s.from), month_year(s.to))
    } else {
        format!("From {} to {}, ", month_year(s.from), month_year(s.to))
    };
    vec![
        text(span),
        num(pct(s.share)),
        text(format!(
            " of your activity was between {} and {}. ",
            hour(t.late_night_start_hour),
            hour(t.late_night_end_hour)
        )),
        text(if s.base_is_rest_of_year { "The rest of that year, " } else { "The 12 months before, " }),
        num(pct(s.base)),
        text("."),
    ]
}

fn late_night(env: &Env<'_>) -> Vec<Finding> {
    let Some(r) = env.m.rhythm.as_ref() else { return Vec::new() };
    r.shifts
        .iter()
        .filter(|s| s.share > s.base)
        .map(|s| {
            let delta = u32::from(s.share - s.base);
            Finding {
                id: format!("late_night_shift:{}", mi_str(s.from)),
                kind: FindingKind::LateNightShift,
                strength: scale(400 + (delta * 2).min(450), s.n, 150),
                sentence: late_sentence(env, s),
                person_keys: Vec::new(),
                stat: stat(s.n, month_range(s.from, s.to), DefinitionId::PatternShift),
                chart: Chart::Series {
                    unit: ChartUnit::Permille,
                    points: s.points.clone(),
                    marks: vec![
                        MonthMark { month: mi_str(s.from), label: "Shift starts".into() },
                        MonthMark { month: mi_str(s.to), label: "Shift ends".into() },
                    ],
                },
                screen: Screen::Rhythm,
            }
        })
        .collect()
}

fn meta(env: &Env<'_>) -> Vec<Finding> {
    use crate::metrics::topics::TOPICS;
    let Some(m) = env.m.meta.as_ref() else { return Vec::new() };
    let mut out = Vec::new();
    let range = m.range.clone().unwrap_or_default();
    if let Some(s) = m.stale.first() {
        let other = m.recent.iter().find(|r| Some(r.topic) != s.topic && r.recent >= env.t.unlisted_min_evidence);
        let mut sentence = vec![text("Meta still lists "), num(s.label.clone()), text(" among your interests. ")];
        let mut bars = Vec::new();
        let stale_word = s.topic.map_or_else(|| s.label.to_lowercase(), |k| TOPICS[k].0.to_owned());
        match other {
            Some(o) => {
                sentence.push(text(format!("Since {} you've been liking ", o.since.div_euclid(12))));
                sentence.push(num(TOPICS[o.topic].0));
                sentence.push(text("."));
                let stale_recent = m.recent.iter().find(|r| Some(r.topic) == s.topic).map_or(0, |r| r.recent);
                bars.push(Bar {
                    label: format!("{stale_word}, last 12 months"),
                    value: i64::from(stale_recent),
                    highlight: false,
                });
                bars.push(Bar {
                    label: format!("{}, last 12 months", TOPICS[o.topic].0),
                    value: i64::from(o.recent),
                    highlight: true,
                });
            }
            None => {
                sentence.push(text(format!("Your last {stale_word} like was in ")));
                sentence.push(num(month_year(s.last)));
                sentence.push(text("."));
                bars.push(Bar {
                    label: format!("{stale_word}, all time"),
                    value: i64::from(s.evidence),
                    highlight: true,
                });
            }
        }
        let mut st = stat(m.evidence_n, range.clone(), DefinitionId::MetaInterest);
        st.overlap = m.range.clone();
        out.push(Finding {
            id: format!("meta_stale:{}", stale_word),
            kind: FindingKind::MetaStale,
            strength: 800,
            sentence,
            person_keys: Vec::new(),
            stat: st,
            chart: Chart::Bars { unit: ChartUnit::Count, bars },
            screen: Screen::Meta,
        });
    }
    if let Some(u) = m.unlisted.first() {
        let topic = &u.topic;
        let bars = m
            .topics
            .iter()
            .find(|t| &t.topic == topic)
            .map(|t| {
                t.by_year
                    .iter()
                    .map(|y| Bar { label: y.year.to_string(), value: i64::from(y.count), highlight: false })
                    .collect()
            })
            .unwrap_or_default();
        out.push(Finding {
            id: format!("meta_unlisted:{topic}"),
            kind: FindingKind::MetaUnlisted,
            strength: 650,
            sentence: vec![
                text("You liked or followed "),
                num(count(u.evidence)),
                text(format!(" {topic} pages and posts in your last year of data. Meta's list doesn't mention ")),
                num(topic.clone()),
                text("."),
            ],
            person_keys: Vec::new(),
            stat: stat(u.evidence, range, DefinitionId::MetaUnlisted),
            chart: Chart::Bars { unit: ChartUnit::Count, bars },
            screen: Screen::Meta,
        });
    }
    out
}

fn peak_hour(env: &Env<'_>) -> Option<Finding> {
    let r = env.m.rhythm.as_ref()?;
    if r.n < 500 {
        return None;
    }
    let h = r.peak_hour;
    let mean = r.n / 24;
    let top = r.hour_totals[usize::from(h)];
    if top * 2 < mean * 3 {
        return None;
    }
    let day_totals: Vec<u32> = r.heatmap.cells.iter().map(|row| row.iter().sum()).collect();
    let day = (0..7u8).max_by_key(|&d| (day_totals[usize::from(d)], std::cmp::Reverse(d))).unwrap_or(0);
    Some(Finding {
        id: "peak_hour:all".into(),
        kind: FindingKind::PeakHour,
        strength: 300,
        sentence: vec![
            text("Your busiest hour is "),
            num(hour(h)),
            text(", and your busiest day is "),
            num(text::weekday_name(day)),
            text("."),
        ],
        person_keys: Vec::new(),
        stat: stat(r.n, r.range.clone(), DefinitionId::Activity),
        chart: Chart::Bars {
            unit: ChartUnit::Count,
            bars: (0..24u8)
                .map(|x| Bar { label: hour(x), value: i64::from(r.hour_totals[usize::from(x)]), highlight: x == h })
                .collect(),
        },
        screen: Screen::Rhythm,
    })
}

fn voice(env: &Env<'_>) -> Option<Finding> {
    let v = env.m.voice.as_ref()?;
    let rows: Vec<_> = v
        .rows
        .iter()
        .filter_map(|r| match r.channel {
            VoiceChannel::Channel(c) if r.messages >= 200 && r.median_length > 0 => Some((c, r)),
            _ => None,
        })
        .collect();
    let long = rows.iter().max_by_key(|(c, r)| (r.median_length, std::cmp::Reverse(c.index())))?;
    let short = rows.iter().min_by_key(|(c, r)| (r.median_length, c.index()))?;
    if long.1.median_length < short.1.median_length * 2 {
        return None;
    }
    Some(Finding {
        id: "voice:length".into(),
        kind: FindingKind::Voice,
        strength: 350,
        sentence: vec![
            text(format!("On {} your messages run about ", channel_name(long.0))),
            num(format!("{}{}characters", long.1.median_length, text::NBSP)),
            text(format!(". On {}, about ", channel_name(short.0))),
            num(format!("{}", short.1.median_length)),
            text("."),
        ],
        person_keys: Vec::new(),
        stat: stat(v.n, v.range.clone(), DefinitionId::MessageLength),
        chart: Chart::Bars {
            unit: ChartUnit::Count,
            bars: rows
                .iter()
                .map(|(c, r)| Bar {
                    label: text::channel_label(*c).into(),
                    value: i64::from(r.median_length),
                    highlight: *c == long.0,
                })
                .collect(),
        },
        screen: Screen::Voice,
    })
}

fn watching(env: &Env<'_>) -> Option<Finding> {
    let w = env.m.watching.as_ref()?;
    let k = w.views_per_action?;
    let viewed = w.totals.posts_viewed + w.totals.videos_watched + w.totals.ads_viewed;
    if k < 5 || viewed < 200 {
        return None;
    }
    let engaged = w.totals.likes + w.totals.comments + w.totals.posts + w.totals.messages;
    Some(Finding {
        id: "watching:ratio".into(),
        kind: FindingKind::Watching,
        strength: 450,
        sentence: vec![
            text("For every "),
            num(count(k)),
            text(" things you viewed, you liked, commented, posted or sent "),
            num("1"),
            text("."),
        ],
        person_keys: Vec::new(),
        stat: Stat {
            n: viewed,
            range: w.window.clone(),
            definition: DefinitionId::Watching,
            overlap: Some(w.window.clone()),
        },
        chart: Chart::Bars {
            unit: ChartUnit::Count,
            bars: vec![
                Bar { label: "Viewed".into(), value: i64::from(viewed), highlight: true },
                Bar { label: "Took part".into(), value: i64::from(engaged), highlight: false },
            ],
        },
        screen: Screen::Watching,
    })
}
