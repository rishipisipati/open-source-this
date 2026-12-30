//! "Call it": questions whose answers come from the same metrics as the dashboard.
//! Options are ordered by a hash of their label (deterministic, not by rank). Nothing is saved.

use super::Env;
use super::text::{count, duration, hour, num, pct, person, text};
use crate::ids::hash_parts;
use crate::metrics::PersonM;
use crate::view::{GameKind, GameOption, GameQuestion, InterestStatus, Screen, Seg};

const IDS: [&str; 4] = ["a", "b", "c", "d"];

/// `opts[0]` is the answer. Returns None with fewer than 2 options.
fn question(
    id: &str,
    kind: GameKind,
    prompt: &str,
    opts: Vec<String>,
    reveal: Vec<Seg>,
    screen: Screen,
) -> Option<GameQuestion> {
    if opts.len() < 2 {
        return None;
    }
    let answer_label = opts[0].clone();
    let mut opts = opts;
    opts.truncate(4);
    opts.sort_by_key(|l| (hash_parts(&[id.as_bytes(), l.as_bytes()]), l.clone()));
    let options: Vec<GameOption> =
        opts.iter().zip(IDS).map(|(l, i)| GameOption { id: i.into(), label: l.clone() }).collect();
    let answer = options.iter().find(|o| o.label == answer_label)?.id.clone();
    Some(GameQuestion { id: id.into(), kind, prompt: prompt.into(), options, answer, reveal, screen })
}

fn person_opts(env: &Env<'_>, answer: &PersonM, others: &[&PersonM]) -> Vec<String> {
    let mut v = vec![env.full(answer)];
    for p in others.iter().filter(|p| p.key != answer.key).take(3) {
        let n = env.full(p);
        if !v.contains(&n) {
            v.push(n);
        }
    }
    v
}

pub fn questions(env: &Env<'_>) -> Vec<GameQuestion> {
    let t = env.t;
    let mut out = Vec::new();

    // Who do you text first most often?
    let mut init: Vec<(&PersonM, u16)> =
        env.m.persons.iter().filter_map(|p| p.initiation_share(t.min_conversations).map(|s| (p, s))).collect();
    init.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.messages.cmp(&a.0.messages)).then(a.0.key.cmp(&b.0.key)));
    if let Some(&(top, share)) = init.first() {
        let mut others: Vec<&PersonM> = init[1..].iter().map(|x| x.0).collect();
        others.sort_by(|a, b| b.messages.cmp(&a.messages).then(a.key.cmp(&b.key)));
        let n = top.conv_you + top.conv_them;
        out.extend(question(
            "texts_first",
            GameKind::TextsFirst,
            "Who do you text first most often?",
            person_opts(env, top, &others),
            vec![
                person(&env.short(top), &env.pkey(top)),
                text(": you started "),
                num(pct(share)),
                text(" of "),
                num(count(n)),
                text(" conversations."),
            ],
            Screen::People,
        ));
    }

    // Who do you answer fastest?
    let mut fast: Vec<&PersonM> = env.m.persons.iter().filter(|p| p.reply_you.is_some()).collect();
    fast.sort_by(|a, b| a.reply_you.cmp(&b.reply_you).then(b.messages.cmp(&a.messages)).then(a.key.cmp(&b.key)));
    if let Some(&top) = fast.first() {
        let mut others: Vec<&PersonM> = fast[1..].to_vec();
        others.sort_by(|a, b| b.messages.cmp(&a.messages).then(a.key.cmp(&b.key)));
        out.extend(question(
            "fastest_reply",
            GameKind::FastestReply,
            "Who do you answer fastest?",
            person_opts(env, top, &others),
            vec![
                person(&env.short(top), &env.pkey(top)),
                text(": about "),
                num(duration(top.reply_you.unwrap_or(0))),
                text(", median of "),
                num(count(top.n_reply_you)),
                text(" replies."),
            ],
            Screen::People,
        ));
    }

    if let Some(r) = env.m.rhythm.as_ref() {
        // Which year had the most late nights?
        let mut years: Vec<_> = r.by_year.iter().filter(|y| y.n >= 100).collect();
        years.sort_by(|a, b| b.share.cmp(&a.share).then(a.year.cmp(&b.year)));
        if let Some(top) = years.first() {
            out.extend(question(
                "late_night_year",
                GameKind::LateNightYear,
                "Which year had the most late nights?",
                years.iter().take(4).map(|y| y.year.to_string()).collect(),
                vec![
                    text(format!("In {}, ", top.year)),
                    num(pct(top.share)),
                    text(format!(
                        " of your activity was between {} and {}.",
                        hour(t.late_night_start_hour),
                        hour(t.late_night_end_hour)
                    )),
                ],
                Screen::Rhythm,
            ));
        }
        // When are you busiest?
        if r.n >= 100 {
            let h = r.peak_hour;
            let opts: Vec<String> = [0u8, 6, 12, 18].iter().map(|d| hour((h + d) % 24)).collect();
            out.extend(question(
                "busiest_hour",
                GameKind::BusiestHour,
                "When are you busiest?",
                opts,
                vec![
                    text("Around "),
                    num(hour(h)),
                    text(": "),
                    num(count(r.hour_totals[usize::from(h)])),
                    text(" things you did started in that hour."),
                ],
                Screen::Rhythm,
            ));
        }
    }

    // Which emoji do you send most?
    if let Some(v) = env.m.voice.as_ref()
        && let Some(top) = v.emoji.first()
    {
        {
            out.extend(question(
                "top_emoji",
                GameKind::TopEmoji,
                "Which emoji do you send most?",
                v.emoji.iter().take(4).map(|e| e.token.clone()).collect(),
                vec![num(top.token.clone()), text(": sent "), num(count(top.count)), text(" times.")],
                Screen::Voice,
            ));
        }
    }

    // Which of Meta's guesses is out of date?
    if let Some(m) = env.m.meta.as_ref()
        && let Some(s) = m.stale.first()
    {
        {
            let mut opts = vec![s.label.clone()];
            for r in m.interests.iter().filter(|r| r.status == InterestStatus::Backed) {
                if !opts.contains(&r.label) {
                    opts.push(r.label.clone());
                }
            }
            out.extend(question(
                "meta_wrong",
                GameKind::MetaWrong,
                "Meta lists all of these as your interests. Which one did you stop liking long ago?",
                opts,
                vec![
                    num(s.label.clone()),
                    text(": your last like was in "),
                    num(super::text::month_year(s.last)),
                    text("."),
                ],
                Screen::Meta,
            ));
        }
    }
    out
}
