//! Replay: run one profile's events in a time window through the engine for one journey graph.
//! Used by simulate (real events or the simulator) and by the demo seed (which persists the result).
//! Order per profile: due wake-ups first, then the event, then segment checks (ADR §4).

use chrono::{DateTime, Duration, TimeZone, Utc};
use std::collections::{BTreeMap, HashMap};

use super::engine::{self, Ctx, Effect, Input, Output, State, Tpl};
use super::graph::{Compiled, Kind, NodeType};
use super::guardrails::{Guardrails, LedgerEntry, Reason};
use super::rules::{self, RuleGroup};
use super::{Ev, History, Names, Profile};

/// Everything a replay needs besides the profile.
pub struct Journey<'a> {
    pub g: &'a Compiled,
    pub journey_id: i64,
    pub segments: &'a HashMap<i64, RuleGroup>,
    pub guardrails: &'a Guardrails,
    pub templates: &'a HashMap<i64, Tpl>,
    /// Distinct `within_days` of the entry segment's event conditions (segment-only entries).
    pub entry_windows: Vec<i64>,
}

impl<'a> Journey<'a> {
    pub fn new(g: &'a Compiled, journey_id: i64, segments: &'a HashMap<i64, RuleGroup>, guardrails: &'a Guardrails, templates: &'a HashMap<i64, Tpl>) -> Self {
        let mut entry_windows = Vec::new();
        if let (Some(seg), None, _) = g.entry_config() {
            if let Some(rg) = segments.get(&seg) {
                let mut refs = Vec::new();
                rules::referenced_events(rg, &mut refs);
                entry_windows = refs.into_iter().map(|r| r.1).collect();
                entry_windows.sort_unstable();
                entry_windows.dedup();
            }
        }
        Journey { g, journey_id, segments, guardrails, templates, entry_windows }
    }

    /// Event lookback needed before the window for rule evaluation.
    pub fn lookback_days(&self) -> i64 {
        let mut d = 0;
        for rg in self.referenced_rules() {
            d = d.max(rules::max_window_days(rg));
        }
        d
    }

    fn referenced_rules(&self) -> Vec<&RuleGroup> {
        let mut v = Vec::new();
        if let (Some(seg), _, _) = self.g.entry_config() {
            if let Some(rg) = self.segments.get(&seg) {
                v.push(rg);
            }
        }
        for n in &self.g.nodes {
            if let Kind::Split { rule: Some(r) } = &n.kind {
                v.push(r);
            }
        }
        v
    }
}

/// One enrollment produced by a replay.
#[derive(Debug, Clone)]
pub struct Run {
    pub state: State,
    pub out: Output,
}

fn ceil_hour(t: DateTime<Utc>) -> DateTime<Utc> {
    let s = t.timestamp();
    let c = (s + 3_599).div_euclid(3_600) * 3_600;
    Utc.timestamp_opt(c, 0).single().unwrap_or(t)
}

/// Replay one profile over [from, to]. `events` is the profile's full history (sorted; may start
/// before `from` for rule lookback). `ledger` holds other journeys' sends and receives this one's.
#[allow(clippy::too_many_arguments)]
pub fn replay_profile(
    j: &Journey,
    p: &Profile,
    events: &[Ev],
    names: &Names,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    ledger: &mut Vec<LedgerEntry>,
    full: bool,
) -> Vec<Run> {
    let g = j.g;
    let (_, trigger, _) = g.entry_config();
    let trigger_id = trigger.and_then(|t| names.get(t));
    let segment_only = trigger.is_none();
    let goal_id = g.goal.as_ref().and_then(|gl| names.get(&gl.event));
    let history = History::new(events, names);
    let mut ctx = Ctx { journey_id: j.journey_id, profile: p, history, guardrails: j.guardrails, templates: j.templates, ledger, full };
    let mut runs: Vec<Run> = Vec::new();
    let mut active: Option<usize> = None;
    let mut i = events.partition_point(|e| e.ts < from);

    let mut checks: Vec<DateTime<Utc>> = Vec::new();
    if segment_only {
        checks.push(ceil_hour(from));
        let lb = j.entry_windows.last().copied().unwrap_or(0);
        for e in events.iter().filter(|e| e.ts >= from - Duration::days(lb) && e.ts <= to) {
            if e.ts >= from {
                checks.push(ceil_hour(e.ts));
            }
            for w in &j.entry_windows {
                // Count-based rules can flip when an event leaves the window.
                let t = ceil_hour(e.ts + Duration::days(*w) + Duration::seconds(1));
                if t >= from && t <= to {
                    checks.push(t);
                }
            }
        }
        checks.retain(|t| *t <= to);
        checks.sort_unstable();
        checks.dedup();
    }
    let mut ci = 0usize;
    let mut now = from;

    let try_enter = |at: DateTime<Utc>, ctx: &mut Ctx, runs: &mut Vec<Run>, active: &mut Option<usize>| {
        if active.is_some() || !engine::may_reenter(g, runs.last().map(|r| &r.state)) {
            return;
        }
        let mut preds = Vec::new();
        if !engine::entry_allowed(g, j.segments, p, &ctx.history, at, full.then_some(&mut preds)) {
            return;
        }
        let mut out = Output::default();
        let st = engine::enter(g, ctx, at, preds, &mut out);
        if st.active {
            *active = Some(runs.len());
        }
        runs.push(Run { state: st, out });
    };

    loop {
        let ev = events.get(i).filter(|e| e.ts <= to).copied();
        let wake = active.and_then(|a| runs[a].state.wake_at).filter(|w| *w <= to);
        while ci < checks.len() && checks[ci] < now {
            ci += 1;
        }
        let eligible = segment_only && active.is_none() && engine::may_reenter(g, runs.last().map(|r| &r.state));
        let chk = if eligible { checks.get(ci).copied() } else { None };

        let ev_ts = ev.map(|e| e.ts);
        let before = |a: DateTime<Utc>, b: Option<DateTime<Utc>>| b.is_none_or(|b| a <= b);
        if let Some(w) = wake.filter(|w| before(*w, ev_ts) && before(*w, chk)) {
            now = w;
            if let Some(a) = active {
                let r = &mut runs[a];
                engine::step(g, &mut r.state, Input::Wake, &mut ctx, w, &mut r.out);
                if !r.state.active {
                    active = None;
                }
            }
        } else if let Some(e) = ev.filter(|e| before(e.ts, chk)) {
            i += 1;
            now = e.ts;
            let name = names.name(e.name);
            if goal_id == Some(e.name) {
                for r in &mut runs {
                    engine::convert(g, &mut r.state, name, e.ts, full, &mut r.out);
                }
            }
            if let Some(a) = active {
                let r = &mut runs[a];
                engine::step(g, &mut r.state, Input::Event(name), &mut ctx, e.ts, &mut r.out);
                if !r.state.active {
                    active = None;
                }
            }
            if trigger_id == Some(e.name) {
                try_enter(e.ts, &mut ctx, &mut runs, &mut active);
            }
        } else if let Some(c) = chk {
            ci += 1;
            now = c;
            try_enter(c, &mut ctx, &mut runs, &mut active);
        } else {
            break;
        }
    }
    runs
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArmCount {
    pub profiles: i64,
    pub converted: i64,
}

/// Counters folded from replays (simulate).
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub entered: i64,
    pub converted: i64,
    pub sent: i64,
    pub suppressed: i64,
    pub deferred: i64,
    pub node_entered: Vec<i64>,
    pub node_sent: Vec<i64>,
    pub node_suppressed: Vec<i64>,
    pub node_deferred: Vec<i64>,
    pub node_in_progress: Vec<i64>,
    pub port_counts: Vec<[i64; 2]>,
    pub reasons: BTreeMap<Reason, i64>,
    /// Holdout node index -> [treat, held].
    pub holdouts: BTreeMap<usize, [ArmCount; 2]>,
}

impl Summary {
    pub fn new(g: &Compiled) -> Self {
        let n = g.nodes.len();
        let mut s = Summary {
            node_entered: vec![0; n],
            node_sent: vec![0; n],
            node_suppressed: vec![0; n],
            node_deferred: vec![0; n],
            node_in_progress: vec![0; n],
            port_counts: vec![[0, 0]; n],
            ..Default::default()
        };
        for (i, node) in g.nodes.iter().enumerate() {
            if node.node_type == NodeType::Holdout {
                s.holdouts.insert(i, [ArmCount::default(); 2]);
            }
        }
        s
    }

    pub fn add(&mut self, runs: &[Run]) {
        for r in runs {
            self.entered += 1;
            let conv = r.state.converted_at.is_some();
            if conv {
                self.converted += 1;
            }
            if r.state.active {
                self.node_in_progress[r.state.node] += 1;
            }
            for v in &r.out.visits {
                self.node_entered[*v] += 1;
            }
            for (n, p) in &r.out.moves {
                self.port_counts[*n][usize::from(*p)] += 1;
                if let Some(arms) = self.holdouts.get_mut(n) {
                    let a = &mut arms[usize::from(*p)];
                    a.profiles += 1;
                    a.converted += i64::from(conv);
                }
            }
            for d in &r.out.deferrals {
                self.deferred += 1;
                self.node_deferred[*d] += 1;
            }
            for e in &r.out.effects {
                match e {
                    Effect::Send { node, .. } => {
                        self.sent += 1;
                        self.node_sent[*node] += 1;
                    }
                    Effect::Suppress { node, reason, .. } => {
                        self.suppressed += 1;
                        self.node_suppressed[*node] += 1;
                        *self.reasons.entry(*reason).or_default() += 1;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::graph::{compile, tests::sample};
    use crate::domain::Channel;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).unwrap_or_default()
    }

    #[test]
    fn replays_entry_wait_and_conversion_deterministically() {
        let g = compile(&sample()).unwrap_or_else(|| panic!("compile"));
        let segs = HashMap::new();
        let gr = Guardrails::default();
        let mut tpls = HashMap::new();
        tpls.insert(1, Tpl::new(1, "Welcome", Channel::Email, Some("Hi"), "Hello"));
        let jid = (1..100).find(|j| !crate::domain::hash::is_held(1, *j, 7, 10)).unwrap_or(1);
        let j = Journey::new(&g, jid, &segs, &gr, &tpls);
        let mut names = Names::default();
        let signup = names.intern("signup");
        let purchase = names.intern("purchase");
        let p = Profile { id: 1, external_id: "u1".into(), email: Some("a@b.co".into()), timezone: "UTC".into(), ..Default::default() };
        let evs = vec![
            Ev { ts: t("2026-11-01T00:00:00Z"), name: signup }, // before the window: ignored
            Ev { ts: t("2026-11-10T10:00:00Z"), name: signup },
            Ev { ts: t("2026-11-11T10:00:00Z"), name: purchase },
            Ev { ts: t("2026-11-12T10:00:00Z"), name: signup }, // re_entry never
        ];
        let mut ledger = Vec::new();
        let runs = replay_profile(&j, &p, &evs, &names, t("2026-11-05T00:00:00Z"), t("2026-11-19T00:00:00Z"), &mut ledger, true);
        assert_eq!(runs.len(), 1);
        let r = &runs[0];
        assert!(!r.state.active, "purchase arrived while waiting -> exit");
        assert_eq!(r.state.converted_at, Some(t("2026-11-11T10:00:00Z")));
        assert_eq!(ledger.len(), 1);
        let mut s = Summary::new(&g);
        s.add(&runs);
        assert_eq!((s.entered, s.converted, s.sent), (1, 1, 1));
        assert_eq!(s.holdouts[&g.index["hold"]][0], ArmCount { profiles: 1, converted: 1 });
        assert_eq!(s.port_counts[g.index["wait"]], [1, 0]);
    }

    #[test]
    fn segment_only_entry_when_rule_becomes_true() {
        let mut graph = sample();
        graph.nodes[0].config = serde_json::json!({"segment_id": 1, "trigger_event": null, "re_entry": "never"});
        let g = compile(&graph).unwrap_or_else(|| panic!("compile"));
        let rg: RuleGroup = serde_json::from_value(serde_json::json!({"combinator": "and", "conditions": [
            {"kind": "event_count", "event": "session_start", "operator": "eq", "count": 0, "within_days": 3}
        ]}))
        .unwrap_or_else(|e| panic!("{e}"));
        let segs: HashMap<i64, RuleGroup> = [(1, rg)].into_iter().collect();
        let gr = Guardrails::default();
        let tpls = HashMap::new();
        let j = Journey::new(&g, 1, &segs, &gr, &tpls);
        assert_eq!((j.entry_windows.clone(), j.lookback_days()), (vec![3], 3));
        let mut names = Names::default();
        let s = names.intern("session_start");
        let p = Profile { id: 2, external_id: "u2".into(), timezone: "UTC".into(), ..Default::default() };
        let evs = vec![Ev { ts: t("2026-11-04T12:00:00Z"), name: s }, Ev { ts: t("2026-11-06T12:30:00Z"), name: s }];
        let mut ledger = Vec::new();
        let runs = replay_profile(&j, &p, &evs, &names, t("2026-11-05T00:00:00Z"), t("2026-11-19T00:00:00Z"), &mut ledger, false);
        assert_eq!(runs.len(), 1);
        // Last session 11-06 12:30 + 3 d -> rule true from 11-09 12:30, checked on the next hour.
        assert_eq!(runs[0].state.entered_at, t("2026-11-09T13:00:00Z"));
    }
}
