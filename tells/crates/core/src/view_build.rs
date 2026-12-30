//! Model + metrics + findings -> ViewModel (owner: analysis). Applies Hide names here
//! (stable fake names), so real names never reach the main thread when it is on.

use crate::findings::{self, Env};
use crate::ids::{hash_parts, key};
use crate::metrics::{self, Metrics, PersonM, fold_name};
use crate::model::{ActionKind, Model, ThreadKind};
use crate::session::Session;
use crate::time::{TzTable, date_str};
use crate::view::*;

/// Invented first names for Hide names (combined with a surname initial).
const FAKE_FIRST: &[&str] = &[
    "Abel", "Ada", "Aino", "Alba", "Alder", "Amara", "Anouk", "Arlo", "Asa", "Aster", "Aurel", "Ayla", "Bastian",
    "Bea", "Bodil", "Bram", "Brisa", "Cael", "Calla", "Cato", "Cleo", "Corin", "Dace", "Dagny", "Dario", "Delphine",
    "Edda", "Elio", "Elsa", "Emre", "Enzo", "Esme", "Ezra", "Fable", "Faye", "Fenna", "Florin", "Freya", "Gaia",
    "Gideon", "Greer", "Hale", "Hana", "Ilse", "Isla", "Ione", "Isak", "Ivo", "Jael", "Jory", "Juno", "Kaia",
    "Kasimir", "Kenji", "Lark", "Lior", "Lumi", "Maelle", "Marek", "Mira", "Nadi", "Nell", "Niko", "Noor", "Odile",
    "Olen", "Orla", "Otto", "Pax", "Petra", "Quill", "Rasmus", "Remy", "Rhea", "Ronan", "Rune", "Saga", "Selin",
    "Silas", "Soren", "Suvi", "Tamsin", "Teo", "Thea", "Tove", "Ulla", "Una", "Vale", "Vesna", "Wren", "Xavi", "Yara",
    "Yuki", "Zadie", "Zev", "Zora",
];
const INITIALS: &[u8] = b"ABCDEFGHIJKLMNOPRSTVWZ";

/// Display names, real or fake. Built once per view.
pub struct Names {
    pub hidden: bool,
    full: Vec<String>,
    short: Vec<String>,
    group_titles: Vec<Option<String>>,
}

impl Names {
    pub fn new(model: &Model, owner: &[bool], hide: bool) -> Self {
        let n = model.people.len();
        let mut full = vec![String::new(); n];
        if hide {
            let slots = FAKE_FIRST.len() * INITIALS.len();
            let mut used = vec![false; slots];
            let mut assigned = 0usize;
            // People are sorted by key: probing in this order is stable.
            for (i, p) in model.people.iter().enumerate() {
                if owner[i] {
                    full[i] = "You".into();
                    continue;
                }
                if assigned >= slots {
                    // Every name-initial slot is taken: fall back to numbered names (still stable).
                    assigned += 1;
                    full[i] = format!("Person {}", assigned - slots);
                    continue;
                }
                let mut s = (hash_parts(&[b"fake", &p.key.to_le_bytes()]) % slots as u64) as usize;
                while used[s] {
                    s = (s + 1) % slots;
                }
                used[s] = true;
                assigned += 1;
                full[i] = format!("{} {}.", FAKE_FIRST[s / INITIALS.len()], INITIALS[s % INITIALS.len()] as char);
            }
        } else {
            for (i, p) in model.people.iter().enumerate() {
                full[i].clone_from(&p.name);
            }
        }
        // Short = first word, unless another distinct name shares it.
        let firsts: Vec<String> = full.iter().map(|f| f.split_whitespace().next().unwrap_or("").to_owned()).collect();
        // first word -> distinct folded full names using it (owners excluded)
        let mut by_first: std::collections::BTreeMap<&str, Vec<String>> = std::collections::BTreeMap::new();
        for j in (0..n).filter(|&j| !owner[j]) {
            let v = by_first.entry(firsts[j].as_str()).or_default();
            let f = fold_name(&full[j]);
            if !v.contains(&f) {
                v.push(f);
            }
        }
        let short = (0..n)
            .map(|i| {
                let clash =
                    by_first.get(firsts[i].as_str()).is_some_and(|v| v.iter().any(|f| *f != fold_name(&full[i])));
                if clash || firsts[i].is_empty() { full[i].clone() } else { firsts[i].clone() }
            })
            .collect();
        let mut group_titles = vec![None; model.threads.len()];
        let mut k = 0;
        for (i, t) in model.threads.iter().enumerate() {
            if t.kind == ThreadKind::Group {
                k += 1;
                group_titles[i] = Some(if hide { format!("Group {k}") } else { t.title.clone() });
            }
        }
        Names { hidden: hide, full, short, group_titles }
    }
    pub fn full(&self, p: u32) -> &str {
        self.full.get(p as usize).map_or("", String::as_str)
    }
    pub fn short(&self, p: u32) -> &str {
        self.short.get(p as usize).map_or("", String::as_str)
    }
    pub fn group_title(&self, thread: u32) -> &str {
        self.group_titles.get(thread as usize).and_then(|t| t.as_deref()).unwrap_or("")
    }
}

pub fn build(s: &Session) -> ViewModel {
    build_from(&s.model, &s.tz, &s.thresholds, &s.choices)
}

pub fn build_from(model: &Model, tz: &TzTable, t: &crate::config::Thresholds, choices: &Choices) -> ViewModel {
    let mut v = ViewModel::empty(choices);
    v.definitions = crate::config::definitions(t);
    if model.exports.is_empty() && model.skips.is_empty() {
        return v;
    }
    let m = metrics::compute(model, tz, t, choices);
    let names = Names::new(model, &m.owner, choices.hide_names);
    let env = Env { m: &m, model, names: &names, tz, t };

    v.state = ViewState::Ready;
    v.sample = !model.exports.is_empty() && model.exports.iter().all(|e| e.sample);
    v.owner = Owner {
        name: if names.hidden {
            Some("You".into())
        } else {
            let mut ex: Vec<_> = model.exports.iter().filter(|e| e.owner_name.is_some()).collect();
            ex.sort_by_key(|e| (e.source, e.key));
            ex.first().and_then(|e| e.owner_name.clone())
        },
    };
    v.range.clone_from(&m.data_range);
    v.exports = exports(model, &names, &m, tz);
    v.prompts = prompts(model, &names, &v.exports);
    v.matches = m
        .matches
        .iter()
        .map(|x| {
            let (pa, pb) = (&model.people[x.a as usize], &model.people[x.b as usize]);
            MatchSuggestion {
                a: key('p', pa.key),
                b: key('p', pb.key),
                a_name: names.full(x.a).into(),
                b_name: names.full(x.b).into(),
                a_app: pa.app,
                b_app: pb.app,
                reason: x.reason,
                state: x.state,
            }
        })
        .collect();
    v.tells = findings::find(&env);
    v.rhythm = rhythm(&env);
    v.people = people(&env);
    v.where_you_talk = where_you_talk(&env);
    v.meta = meta(&env);
    v.watching = match m.watching.clone() {
        Some(w) => Feature::ok(w),
        None => Feature::missing(MissingReason::NoViewData, vec![SourceKind::Instagram]),
    };
    v.voice = voice(&env);
    v.coverage = m.coverage.clone();
    v.game = findings::game::questions(&env);
    v
}

fn pending_or(m: &Metrics, reason: MissingReason, needs: Vec<SourceKind>) -> Missing {
    if m.wa_pending > 0 {
        Missing { reason: MissingReason::WhoIsYouPending, needs: Vec::new() }
    } else {
        Missing { reason, needs }
    }
}

fn missing<T>(x: Missing) -> Feature<T> {
    Feature { available: false, data: None, missing: Some(x) }
}

const ALL_SOURCES: [SourceKind; 4] =
    [SourceKind::Facebook, SourceKind::Instagram, SourceKind::MessengerE2ee, SourceKind::Whatsapp];

fn rhythm(env: &Env<'_>) -> Feature<Rhythm> {
    let Some(r) = env.m.rhythm.as_ref() else {
        return missing(pending_or(env.m, MissingReason::NoMessages, ALL_SOURCES.to_vec()));
    };
    let t = env.t;
    Feature::ok(Rhythm {
        heatmap: r.heatmap.clone(),
        by_channel: r.by_channel.clone(),
        late_night: LateNight {
            start_hour: t.late_night_start_hour,
            end_hour: t.late_night_end_hour,
            by_year: r.by_year.clone(),
            stat: Stat { n: r.n, range: r.range.clone(), definition: DefinitionId::LateNight, overlap: None },
        },
        quiet: r.quiet.clone(),
        shifts: r
            .shifts
            .iter()
            .map(|s| Shift {
                from: metrics::mi_str(s.from),
                to: metrics::mi_str(s.to),
                sentence: findings::late_sentence(env, s),
                points: s.points.clone(),
            })
            .collect(),
        stat: Stat { n: r.n, range: r.range.clone(), definition: DefinitionId::Activity, overlap: None },
    })
}

fn person_summary(env: &Env<'_>, p: &PersonM, with_closeness: bool) -> PersonSummary {
    let t = env.t;
    let model = env.model;
    PersonSummary {
        person_key: env.pkey(p),
        member_keys: p.members.iter().map(|&i| key('p', model.people[i as usize].key)).collect(),
        name: env.full(p),
        channels: p.channels.clone(),
        messages: p.messages,
        range: env.range(p.first, p.last),
        covered_until: date_str(env.tz.local(p.covered_until.max(p.last)).epoch_day),
        closeness: if with_closeness { p.closeness.clone() } else { Vec::new() },
        initiation: Initiation {
            you: p.conv_you,
            them: p.conv_them,
            share: p.initiation_share(t.min_conversations),
            stat: Stat {
                n: p.conv_you + p.conv_them,
                range: env.range(p.conv_first, p.conv_last),
                definition: DefinitionId::Initiation,
                overlap: None,
            },
        },
        reply: Reply {
            you: p.reply_you,
            them: p.reply_them,
            n_you: p.n_reply_you,
            n_them: p.n_reply_them,
            stat: Stat {
                n: p.n_reply_you + p.n_reply_them,
                range: if p.reply_first > 0 { env.range(p.reply_first, p.reply_last) } else { DateRange::default() },
                definition: DefinitionId::ReplyTime,
                overlap: None,
            },
        },
        status: p.status,
        status_month: p.status_month.map(metrics::mi_str),
    }
}

fn people(env: &Env<'_>) -> Feature<People> {
    let m = env.m;
    let t = env.t;
    if m.persons.is_empty() && m.groups.is_empty() {
        let reason = if m.any_one_to_one { MissingReason::NoMessages } else { MissingReason::NoOneToOne };
        return missing(pending_or(m, reason, ALL_SOURCES.to_vec()));
    }
    let persons: Vec<PersonSummary> = m
        .persons
        .iter()
        .take(t.max_persons)
        .enumerate()
        .map(|(i, p)| person_summary(env, p, i < t.max_closeness_persons))
        .collect();
    let groups = m
        .groups
        .iter()
        .take(t.max_groups)
        .map(|g| GroupSummary {
            thread_key: key('t', env.model.threads[g.thread as usize].key),
            title: env.names.group_title(g.thread).into(),
            channel: g.channel,
            members: g.members,
            messages: g.messages,
            your_share: g.your_share,
            range: env.range(g.first, g.last),
        })
        .collect();
    let n: u32 = m.persons.iter().map(|p| p.messages).sum();
    let first = m.persons.iter().map(|p| p.first).min().unwrap_or(0);
    let last = m.persons.iter().map(|p| p.last).max().unwrap_or(0);
    Feature::ok(People {
        persons,
        more: m.persons.len().saturating_sub(t.max_persons) as u32,
        groups,
        stat: Stat {
            n,
            range: if n > 0 { env.range(first, last) } else { DateRange::default() },
            definition: DefinitionId::Closeness,
            overlap: None,
        },
    })
}

const WHERE_MAX_PEOPLE: usize = 8;

fn where_you_talk(env: &Env<'_>) -> Feature<WhereYouTalk> {
    let m = env.m;
    if m.channels_present.len() < 2 {
        let have: Vec<SourceKind> = env.model.exports.iter().map(|e| e.source).collect();
        let needs = ALL_SOURCES.iter().copied().filter(|s| !have.contains(s)).collect();
        return missing(Missing { reason: MissingReason::NeedTwoChannels, needs });
    }
    let people = m
        .persons
        .iter()
        .filter(|p| p.channels.len() >= 2)
        .take(WHERE_MAX_PEOPLE)
        .map(|p| PersonChannels {
            person_key: env.pkey(p),
            name: env.full(p),
            quarters: p.quarters.clone(),
            moves: p.moves.iter().map(|&(from, to, mo)| ChannelMove { from, to, month: metrics::mi_str(mo) }).collect(),
        })
        .collect();
    let n: u32 = m.overall_quarters.iter().map(|q| q.counts.iter().sum::<u32>()).sum();
    Feature::ok(WhereYouTalk {
        overall: m.overall_quarters.clone(),
        people,
        stat: Stat {
            n,
            range: m.data_range.clone().unwrap_or_default(),
            definition: DefinitionId::ChannelMove,
            overlap: m.channel_overlap.clone(),
        },
    })
}

fn meta(env: &Env<'_>) -> Feature<AccordingToMeta> {
    let needs = vec![SourceKind::Facebook, SourceKind::Instagram];
    let Some(x) = env.m.meta.as_ref() else {
        return missing(Missing { reason: MissingReason::NoMetaInferences, needs });
    };
    if !x.has_evidence || x.n_interests == 0 {
        let reason = if x.n_interests == 0 { MissingReason::NoMetaInferences } else { MissingReason::NoLikesOrFollows };
        return missing(Missing { reason, needs });
    }
    Feature::ok(AccordingToMeta {
        interests: x.interests.clone(),
        unlisted: x.unlisted.clone(),
        topics: x.topics.clone(),
        advertisers: x.advertisers.clone(),
        stat: Stat {
            n: x.evidence_n,
            range: x.range.clone().unwrap_or_default(),
            definition: DefinitionId::MetaInterest,
            overlap: None,
        },
    })
}

fn voice(env: &Env<'_>) -> Feature<Voice> {
    let Some(x) = env.m.voice.as_ref() else {
        return missing(pending_or(env.m, MissingReason::NoOwnMessages, ALL_SOURCES.to_vec()));
    };
    let mut words = x.words.clone();
    if env.names.hidden {
        // Drop any word that is part of a real name (names never cross while hidden).
        let mut name_tokens: Vec<String> = Vec::new();
        for p in &env.model.people {
            for w in crate::metrics::topics::words(&p.name) {
                name_tokens.push(w);
            }
        }
        for th in &env.model.threads {
            for w in crate::metrics::topics::words(&th.title) {
                name_tokens.push(w);
            }
        }
        name_tokens.sort();
        name_tokens.dedup();
        words.retain(|w| name_tokens.binary_search(&w.token.to_lowercase()).is_err());
    }
    words.truncate(env.t.max_top_words);
    Feature::ok(Voice {
        rows: x.rows.clone(),
        top_emoji: x.emoji.clone(),
        top_words: words,
        length_by_year: x.length_by_year.clone(),
        stat: Stat { n: x.n, range: x.range.clone(), definition: DefinitionId::MessageLength, overlap: None },
    })
}

/// Label for one WhatsApp export: "WhatsApp chat with X" / "WhatsApp group: T".
fn wa_label(model: &Model, names: &Names, export: u32, owner: &[bool]) -> Option<String> {
    let (ti, th) = model.threads.iter().enumerate().find(|(_, t)| t.export == export)?;
    if th.kind == ThreadKind::Group {
        return Some(format!("WhatsApp group: {}", names.group_title(ti as u32)));
    }
    let other = th
        .participants
        .iter()
        .copied()
        .find(|&p| Some(p) != th.me && !owner[p as usize] && model.people[p as usize].name == th.title)
        .or_else(|| th.participants.iter().copied().find(|&p| Some(p) != th.me && !owner[p as usize]))?;
    Some(format!("WhatsApp chat with {}", names.full(other)))
}

fn exports(model: &Model, names: &Names, m: &Metrics, tz: &TzTable) -> Vec<ExportSummary> {
    let mut counts = vec![ExportCounts::default(); model.exports.len()];
    for th in &model.threads {
        if let Some(c) = counts.get_mut(th.export as usize) {
            c.threads += 1;
        }
    }
    for msg in &model.msgs {
        if let Some(th) = model.threads.get(msg.thread as usize)
            && let Some(c) = counts.get_mut(th.export as usize)
        {
            c.messages += 1;
        }
    }
    for a in &model.actions {
        let Some(c) = counts.get_mut(a.export as usize) else { continue };
        match a.kind {
            ActionKind::Like | ActionKind::Reaction | ActionKind::StoryLike => c.likes += 1,
            ActionKind::Comment => c.comments += 1,
            ActionKind::Post => c.posts += 1,
            ActionKind::PostView | ActionKind::VideoView | ActionKind::AdView | ActionKind::StoryView => c.views += 1,
            ActionKind::Follow => c.follows += 1,
            ActionKind::Follower | ActionKind::Friend => {}
        }
    }
    for i in &model.inferences {
        if let Some(c) = counts.get_mut(i.export as usize) {
            c.inferences += 1;
        }
    }
    model
        .exports
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let base = match e.source {
                SourceKind::Facebook => "Facebook export".to_owned(),
                SourceKind::Instagram => "Instagram export".to_owned(),
                SourceKind::MessengerE2ee => "Encrypted Messenger chats".to_owned(),
                SourceKind::Whatsapp => {
                    wa_label(model, names, i as u32, &m.owner).unwrap_or_else(|| "WhatsApp chat".to_owned())
                }
            };
            let label = if e.file_ids.len() > 1 { format!("{base} ({} files)", e.file_ids.len()) } else { base };
            ExportSummary {
                export_id: key('x', e.key),
                source: e.source,
                label,
                layout: e.layout.to_owned(),
                file_ids: e.file_ids.clone(),
                sample: e.sample,
                range: match (e.first, e.last) {
                    (Some(a), Some(b)) => {
                        Some(DateRange { from: date_str(tz.local(a).epoch_day), to: date_str(tz.local(b).epoch_day) })
                    }
                    _ => None,
                },
                counts: std::mem::take(&mut counts[i]),
            }
        })
        .collect()
}

fn prompts(model: &Model, names: &Names, exports: &[ExportSummary]) -> Prompts {
    let owner_names: Vec<String> =
        model.exports.iter().filter_map(|e| e.owner_name.as_deref()).map(fold_name).collect();
    let wa: Vec<(usize, &crate::model::Thread)> =
        model.threads.iter().enumerate().filter(|(_, t)| t.channel == Channel::Whatsapp).collect();
    let mut sender_counts = vec![0u32; model.people.len()];
    let mut thread_sender: rustc_hash::FxHashMap<(u32, u32), u32> = rustc_hash::FxHashMap::default();
    for msg in &model.msgs {
        if model.threads.get(msg.thread as usize).is_some_and(|t| t.channel == Channel::Whatsapp) {
            *thread_sender.entry((msg.thread, msg.sender)).or_default() += 1;
            if let Some(c) = sender_counts.get_mut(msg.sender as usize) {
                *c += 1;
            }
        }
    }
    let who_is_you = wa
        .iter()
        .map(|&(ti, th)| {
            let mut participants: Vec<Participant> = th
                .participants
                .iter()
                .map(|&p| Participant {
                    person_key: key('p', model.people[p as usize].key),
                    name: names.full(p).into(),
                    messages: thread_sender.get(&(ti as u32, p)).copied().unwrap_or(0),
                })
                .collect();
            participants.sort_by(|a, b| b.messages.cmp(&a.messages).then(a.person_key.cmp(&b.person_key)));
            // Suggest: the participant named like a Facebook/Instagram owner, else the one
            // present in every WhatsApp chat (when there are several).
            let by_name = th
                .participants
                .iter()
                .copied()
                .find(|&p| owner_names.contains(&fold_name(&model.people[p as usize].name)));
            let in_all = (wa.len() >= 2)
                .then(|| th.participants.iter().copied().find(|&p| wa.iter().all(|(_, o)| o.participants.contains(&p))))
                .flatten();
            let suggested = by_name.or(in_all).map(|p| key('p', model.people[p as usize].key));
            let label =
                exports.get(th.export as usize).map(|e| e.label.clone()).unwrap_or_else(|| "WhatsApp chat".to_owned());
            WhoIsYouPrompt {
                thread_key: key('t', th.key),
                label,
                participants,
                suggested,
                answer: th.me.map(|p| key('p', model.people[p as usize].key)),
            }
        })
        .collect();
    let date_order = model
        .ambiguous
        .iter()
        .map(|a| DateOrderPrompt {
            file_id: a.file_id.clone(),
            label: exports
                .iter()
                .find(|e| e.file_ids.contains(&a.file_id))
                .map_or_else(|| "WhatsApp chat".to_owned(), |e| e.label.clone()),
            examples: a.examples.clone(),
            answer: a.answer,
        })
        .collect();
    Prompts { who_is_you, date_order }
}
