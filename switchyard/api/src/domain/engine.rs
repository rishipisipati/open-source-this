//! THE step engine. One pure function family shared by simulate (in-memory replay), the demo seed
//! and the live runner, so preview == production. Time is always an argument.
//!
//! `enter` starts an enrollment at the entry node; `step` advances it on an event or a wake-up;
//! `convert` records the goal. Each call appends trace steps (texts only when `Ctx::full`),
//! effects (sends / suppressions), node visits, port moves and deferrals to an `Output`.

use chrono::{DateTime, Duration, Utc};
use std::collections::HashMap;

use super::graph::{Compiled, Kind, NodeType, Port, ReEntry};
use super::guardrails::{self, Decision, Guardrails, LedgerEntry, Reason};
use super::rules::{self, Predicate, RuleGroup};
use super::template::{self, Parsed};
use super::{hash, ts_string, Channel, History, Profile};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arm {
    Treat,
    Held,
}

impl Arm {
    pub fn as_str(self) -> &'static str {
        match self {
            Arm::Treat => "treat",
            Arm::Held => "held",
        }
    }
    pub fn parse(s: &str) -> Option<Arm> {
        match s {
            "treat" => Some(Arm::Treat),
            "held" => Some(Arm::Held),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Entered,
    Sent,
    Suppressed,
    Deferred,
    Delayed,
    Waiting,
    Branched,
    TimedOut,
    Exited,
    Converted,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Entered => "entered",
            Outcome::Sent => "sent",
            Outcome::Suppressed => "suppressed",
            Outcome::Deferred => "deferred",
            Outcome::Delayed => "delayed",
            Outcome::Waiting => "waiting",
            Outcome::Branched => "branched",
            Outcome::TimedOut => "timed_out",
            Outcome::Exited => "exited",
            Outcome::Converted => "converted",
        }
    }
    pub fn parse(s: &str) -> Option<Outcome> {
        Some(match s {
            "entered" => Outcome::Entered,
            "sent" => Outcome::Sent,
            "suppressed" => Outcome::Suppressed,
            "deferred" => Outcome::Deferred,
            "delayed" => Outcome::Delayed,
            "waiting" => Outcome::Waiting,
            "branched" => Outcome::Branched,
            "timed_out" => Outcome::TimedOut,
            "exited" => Outcome::Exited,
            "converted" => Outcome::Converted,
            _ => return None,
        })
    }
}

/// Position of one profile in one journey version.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub node: usize,
    pub active: bool,
    pub wake_at: Option<DateTime<Utc>>,
    pub waiting_event: Option<String>,
    pub holdout_arm: Option<Arm>,
    pub entered_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub converted_at: Option<DateTime<Utc>>,
}

/// One explain-trace line (same shape live and simulated).
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub at: DateTime<Utc>,
    pub node: usize,
    pub outcome: Outcome,
    pub port: Option<Port>,
    pub text: String,
    pub predicates: Vec<Predicate>,
    pub reason: Option<Reason>,
    pub caused_by_outbox_id: Option<i64>,
    pub deferred_until: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Send {
        node: usize,
        at: DateTime<Utc>,
        template_id: i64,
        template_name: String,
        channel: Channel,
        subject: Option<String>,
        body: Option<String>,
    },
    Suppress {
        node: usize,
        at: DateTime<Utc>,
        template_id: Option<i64>,
        template_name: String,
        channel: Channel,
        reason: Reason,
        reason_text: String,
    },
}

/// Accumulated results of engine calls.
#[derive(Debug, Default, Clone)]
pub struct Output {
    pub steps: Vec<Step>,
    pub effects: Vec<Effect>,
    /// Node index each time a profile arrives at it.
    pub visits: Vec<usize>,
    /// (node, port index) each time a profile leaves through a port.
    pub moves: Vec<(usize, u8)>,
    /// Message node each time a send was deferred by quiet hours.
    pub deferrals: Vec<usize>,
    /// Number of conversions recorded.
    pub conversions: usize,
}

/// A template ready to render.
#[derive(Debug, Clone)]
pub struct Tpl {
    pub id: i64,
    pub name: String,
    pub channel: Channel,
    pub subject: Option<Result<Parsed, String>>,
    pub body: Result<Parsed, String>,
}

impl Tpl {
    pub fn new(id: i64, name: &str, channel: Channel, subject: Option<&str>, body: &str) -> Tpl {
        let p = |s: &str| template::parse(s).map_err(|e| e.first().map(|e| e.message.clone()).unwrap_or_default());
        Tpl { id, name: name.to_string(), channel, subject: subject.map(p), body: p(body) }
    }
}

pub struct Ctx<'a> {
    pub journey_id: i64,
    pub profile: &'a Profile,
    pub history: History<'a>,
    pub guardrails: &'a Guardrails,
    pub templates: &'a HashMap<i64, Tpl>,
    /// The profile's queued/sent messages (all journeys); sends append to it.
    pub ledger: &'a mut Vec<LedgerEntry>,
    /// Build trace texts/predicates and rendered bodies (live, seed, the traced profile).
    pub full: bool,
}

pub enum Input<'a> {
    Event(&'a str),
    Wake,
}

/// Can the profile enter now? Segment check with predicates (for the trace) when `preds` is given.
pub fn entry_allowed(
    g: &Compiled,
    segments: &HashMap<i64, RuleGroup>,
    p: &Profile,
    h: &History,
    at: DateTime<Utc>,
    preds: Option<&mut Vec<Predicate>>,
) -> bool {
    let (segment, _, _) = g.entry_config();
    match segment {
        None => true,
        Some(id) => segments.get(&id).is_some_and(|rg| rules::eval(rg, p, h, at, preds)),
    }
}

/// May a profile (re-)enter given its previous enrollment in this journey?
pub fn may_reenter(g: &Compiled, previous: Option<&State>) -> bool {
    match previous {
        None => true,
        Some(s) => !s.active && g.entry_config().2 == ReEntry::AfterExit,
    }
}

struct Emit<'o> {
    out: &'o mut Output,
    full: bool,
}

impl Emit<'_> {
    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, at: DateTime<Utc>, node: usize, outcome: Outcome, port: Option<Port>, text: impl FnOnce() -> String, predicates: Vec<Predicate>, reason: Option<Reason>, caused_by: Option<i64>, deferred_until: Option<DateTime<Utc>>) {
        if self.full {
            self.out.steps.push(Step { at, node, outcome, port, text: text(), predicates, reason, caused_by_outbox_id: caused_by, deferred_until });
        }
    }
}

/// Start an enrollment at the entry node and run until it waits or exits.
pub fn enter(g: &Compiled, ctx: &mut Ctx, at: DateTime<Utc>, entry_predicates: Vec<Predicate>, out: &mut Output) -> State {
    let mut st = State {
        node: g.entry,
        active: true,
        wake_at: None,
        waiting_event: None,
        holdout_arm: None,
        entered_at: at,
        completed_at: None,
        converted_at: None,
    };
    out.visits.push(g.entry);
    let full = ctx.full;
    let mut em = Emit { out, full };
    let (_, trigger, _) = g.entry_config();
    em.step(
        at,
        g.entry,
        Outcome::Entered,
        Some(Port::Out),
        || match trigger {
            Some(t) => format!("Entered on '{t}'"),
            None => "Entered: segment matched".to_string(),
        },
        entry_predicates,
        None,
        None,
        None,
    );
    move_on(g, &mut st, 0, ctx, at, em.out);
    st
}

/// Advance on an event (wait matches) or a wake-up (delay end, wait timeout, deferred send).
/// Inactive enrollments and non-due wakes are ignored.
pub fn step(g: &Compiled, st: &mut State, input: Input, ctx: &mut Ctx, at: DateTime<Utc>, out: &mut Output) {
    if !st.active {
        return;
    }
    let node = st.node;
    match (&g.nodes[node].kind, input) {
        (Kind::Wait { event: Some(ev), .. }, Input::Event(name)) if ev == name => {
            st.wait_clear();
            let mut em = Emit { out, full: ctx.full };
            em.step(at, node, Outcome::Branched, Some(Port::Event), || format!("Received '{name}'"), Vec::new(), None, None, None);
            move_on(g, st, 0, ctx, at, out);
        }
        (_, Input::Event(_)) => {}
        (kind, Input::Wake) => {
            if st.wake_at.is_none_or(|w| w > at) {
                return;
            }
            match kind {
                Kind::Delay { .. } => {
                    st.wake_at = None;
                    move_on(g, st, 0, ctx, at, out);
                }
                Kind::Wait { event, label, .. } => {
                    st.wait_clear();
                    let mut em = Emit { out, full: ctx.full };
                    let ev = event.clone().unwrap_or_default();
                    em.step(at, node, Outcome::TimedOut, Some(Port::Timeout), || format!("No '{ev}' within {label}"), Vec::new(), None, None, None);
                    move_on(g, st, 1, ctx, at, out);
                }
                Kind::Message { .. } => {
                    st.wake_at = None;
                    run(g, st, ctx, at, out, false);
                }
                _ => st.wake_at = None,
            }
        }
    }
}

impl State {
    fn wait_clear(&mut self) {
        self.waiting_event = None;
        self.wake_at = None;
    }
}

/// Goal: first goal event within `within_days` of entry (also after the profile exited).
pub fn convert(g: &Compiled, st: &mut State, name: &str, at: DateTime<Utc>, full: bool, out: &mut Output) -> bool {
    let Some(goal) = &g.goal else { return false };
    if st.converted_at.is_some() || goal.event != name || at < st.entered_at || at > st.entered_at + Duration::days(goal.within_days) {
        return false;
    }
    st.converted_at = Some(at);
    out.conversions += 1;
    let node = st.node;
    let days = goal.within_days;
    Emit { out, full }.step(at, node, Outcome::Converted, None, || format!("Converted: '{name}' within {days} d of entry"), Vec::new(), None, None, None);
    true
}

fn move_on(g: &Compiled, st: &mut State, port_idx: u8, ctx: &mut Ctx, at: DateTime<Utc>, out: &mut Output) {
    let from = st.node;
    out.moves.push((from, port_idx));
    match g.nodes[from].next[usize::from(port_idx)] {
        Some(next) => {
            st.node = next;
            out.visits.push(next);
            run(g, st, ctx, at, out, true);
        }
        None => {
            st.active = false;
            st.completed_at = Some(at);
            Emit { out, full: ctx.full }.step(at, from, Outcome::Exited, None, || "No next step; exited".to_string(), Vec::new(), None, None, None);
        }
    }
}

/// Process the node the profile just arrived at (`fresh`) or is retrying (deferred send).
fn run(g: &Compiled, st: &mut State, ctx: &mut Ctx, at: DateTime<Utc>, out: &mut Output, fresh: bool) {
    let node = st.node;
    let n = &g.nodes[node];
    let full = ctx.full;
    match &n.kind {
        Kind::Entry { .. } => move_on(g, st, 0, ctx, at, out),
        Kind::Exit { reason } => {
            st.active = false;
            st.completed_at = Some(at);
            Emit { out, full }.step(at, node, Outcome::Exited, None, || if reason.is_empty() { "Exited".into() } else { format!("Exited: {reason}") }, Vec::new(), None, None, None);
        }
        Kind::Delay { secs, label } => {
            let until = at + Duration::seconds(*secs);
            st.wake_at = Some(until);
            Emit { out, full }.step(at, node, Outcome::Delayed, None, || format!("Waiting {label}, until {}", ts_string(until)), Vec::new(), None, None, None);
        }
        Kind::Wait { event, timeout_secs, label } => {
            let until = at + Duration::seconds(*timeout_secs);
            st.wake_at = Some(until);
            st.waiting_event.clone_from(event);
            if event.is_none() {
                // Broken config: time out right away.
                st.wake_at = Some(at);
                step(g, st, Input::Wake, ctx, at, out);
                return;
            }
            let ev = event.clone().unwrap_or_default();
            Emit { out, full }.step(at, node, Outcome::Waiting, None, || format!("Waiting up to {label} for '{ev}'"), Vec::new(), None, None, None);
        }
        Kind::Split { rule } => {
            let mut preds = Vec::new();
            let yes = rule.as_ref().is_some_and(|r| rules::eval(r, ctx.profile, &ctx.history, at, full.then_some(&mut preds)));
            let (port, idx) = if yes { (Port::Yes, 0) } else { (Port::No, 1) };
            Emit { out, full }.step(at, node, Outcome::Branched, Some(port), || format!("Went to {}", port.as_str()), preds, None, None, None);
            move_on(g, st, idx, ctx, at, out);
        }
        Kind::Holdout { percent, seed } => {
            let held = *percent > 0 && hash::is_held(ctx.profile.id, ctx.journey_id, *seed, *percent);
            let (arm, port, idx) = if held { (Arm::Held, Port::Held, 1) } else { (Arm::Treat, Port::Treat, 0) };
            st.holdout_arm = Some(arm);
            let pct = *percent;
            Emit { out, full }.step(
                at,
                node,
                Outcome::Branched,
                Some(port),
                || if held { format!("Held out ({pct} % holdout): receives no messages on this path") } else { format!("Treatment group ({pct} % holdout)") },
                Vec::new(),
                None,
                None,
                None,
            );
            move_on(g, st, idx, ctx, at, out);
        }
        Kind::Message { template_id } => {
            if message(st, *template_id, ctx, at, out, fresh) {
                move_on(g, st, 0, ctx, at, out);
            }
        }
    }
}

/// Returns true when the profile moves on (sent or suppressed), false when deferred.
fn message(st: &mut State, template_id: Option<i64>, ctx: &mut Ctx, at: DateTime<Utc>, out: &mut Output, fresh: bool) -> bool {
    let node = st.node;
    let full = ctx.full;
    let tpl = template_id.and_then(|id| ctx.templates.get(&id));
    let suppress = |out: &mut Output, reason: Reason, text: String, caused_by: Option<i64>| {
        let (tid, tname, channel) = tpl.map_or((template_id, String::from("(no template)"), Channel::Email), |t| (Some(t.id), t.name.clone(), t.channel));
        if full {
            out.steps.push(Step { at, node, outcome: Outcome::Suppressed, port: Some(Port::Out), text: format!("Suppressed: {text}"), predicates: Vec::new(), reason: Some(reason), caused_by_outbox_id: caused_by, deferred_until: None });
        }
        out.effects.push(Effect::Suppress { node, at, template_id: tid, template_name: tname, channel, reason, reason_text: text });
    };
    let Some(t) = tpl else {
        suppress(out, Reason::RenderError, "No template selected".into(), None);
        return true;
    };
    if let Some((reason, text)) = guardrails::contact_check(t.channel, ctx.profile) {
        suppress(out, reason, text, None);
        return true;
    }
    // Render (syntax errors in a saved template are render errors at send time).
    let render = |p: &Result<Parsed, String>| -> Result<String, String> {
        match p {
            Err(e) => Err(e.clone()),
            Ok(parsed) => template::render(parsed, ctx.profile).map_err(|e| e.first().map(|e| e.message.clone()).unwrap_or_default()),
        }
    };
    let body = render(&t.body);
    let subject = t.subject.as_ref().map(render).transpose();
    let (subject, body) = match (subject, body) {
        (Ok(s), Ok(b)) => (s, b),
        (Err(e), _) | (_, Err(e)) => {
            suppress(out, Reason::RenderError, format!("'{}' could not render: {e}", t.name), None);
            return true;
        }
    };
    match guardrails::delivery_check(ctx.guardrails, t.channel, ctx.profile, ctx.ledger, at, fresh) {
        Decision::Suppress { reason, text, caused_by } => {
            suppress(out, reason, text, caused_by);
            true
        }
        Decision::Defer { until, text } => {
            st.wake_at = Some(until);
            out.deferrals.push(node);
            Emit { out, full }.step(at, node, Outcome::Deferred, None, || text, Vec::new(), None, None, Some(until));
            false
        }
        Decision::Send => {
            ctx.ledger.push(LedgerEntry { at, template_name: t.name.clone(), outbox_id: None });
            let ch = t.channel;
            Emit { out, full }.step(at, node, Outcome::Sent, Some(Port::Out), || format!("Sent '{}' ({})", t.name, ch.as_str()), Vec::new(), None, None, None);
            out.effects.push(Effect::Send {
                node,
                at,
                template_id: t.id,
                template_name: t.name.clone(),
                channel: ch,
                subject: if full { subject } else { None },
                body: if full { Some(body) } else { None },
            });
            true
        }
    }
}

/// Node type of a compiled node index (for DTOs).
pub fn node_type(g: &Compiled, node: usize) -> NodeType {
    g.nodes[node].node_type
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::graph::{compile, tests::sample};
    use crate::domain::Names;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).unwrap_or_default()
    }

    struct Fixture {
        profile: Profile,
        names: Names,
        guardrails: Guardrails,
        templates: HashMap<i64, Tpl>,
    }

    fn fixture() -> Fixture {
        let mut profile = Profile { id: 3, external_id: "u3".into(), email: Some("a@b.co".into()), first_name: Some("Ada".into()), timezone: "UTC".into(), ..Default::default() };
        profile.attributes.insert("plan".into(), serde_json::json!("pro"));
        let mut templates = HashMap::new();
        templates.insert(1, Tpl::new(1, "Welcome", Channel::Email, Some("Hi {{ first_name }}"), "Hello {{ first_name | default: \"there\" }}"));
        Fixture { profile, names: Names::default(), guardrails: Guardrails::default(), templates }
    }

    fn treated_journey(f: &Fixture) -> i64 {
        (1..100).find(|j| !hash::is_held(f.profile.id, *j, 7, 10)).unwrap_or(1)
    }

    #[test]
    fn full_path_send_wait_timeout_split_delay_exit() {
        let f = fixture();
        let g = compile(&sample()).unwrap_or_else(|| panic!("compile"));
        let mut ledger = Vec::new();
        let jid = treated_journey(&f);
        let mut ctx = Ctx { journey_id: jid, profile: &f.profile, history: History::new(&[], &f.names), guardrails: &f.guardrails, templates: &f.templates, ledger: &mut ledger, full: true };
        let mut out = Output::default();
        let t0 = t("2026-11-20T10:00:00Z");
        let mut st = enter(&g, &mut ctx, t0, Vec::new(), &mut out);
        assert_eq!(g.nodes[st.node].id, "wait");
        assert_eq!(st.waiting_event.as_deref(), Some("purchase"));
        assert_eq!(st.wake_at, Some(t0 + Duration::days(2)));
        assert!(matches!(&out.effects[0], Effect::Send { subject: Some(s), body: Some(b), .. } if s == "Hi Ada" && b == "Hello Ada"));
        // Wake before due does nothing; at due it times out, the split (plan = pro) says yes, delay waits.
        step(&g, &mut st, Input::Wake, &mut ctx, t0 + Duration::hours(1), &mut out);
        assert_eq!(g.nodes[st.node].id, "wait");
        let t1 = t0 + Duration::days(2);
        step(&g, &mut st, Input::Wake, &mut ctx, t1, &mut out);
        assert_eq!(g.nodes[st.node].id, "delay");
        let split = out.steps.iter().find(|s| s.outcome == Outcome::Branched && s.port == Some(Port::Yes)).unwrap_or_else(|| panic!("split"));
        assert!(split.predicates[0].passed);
        step(&g, &mut st, Input::Wake, &mut ctx, t1 + Duration::hours(1), &mut out);
        assert!(!st.active);
        assert_eq!(g.nodes[st.node].id, "done");
        // Goal after exit still converts (within 7 d of entry), only once.
        assert!(convert(&g, &mut st, "purchase", t0 + Duration::days(3), true, &mut out));
        assert!(!convert(&g, &mut st, "purchase", t0 + Duration::days(4), true, &mut out));
        let outcomes: Vec<&str> = out.steps.iter().map(|s| s.outcome.as_str()).collect();
        assert_eq!(outcomes, ["entered", "branched", "sent", "waiting", "timed_out", "branched", "delayed", "exited", "converted"]);
        assert_eq!(out.visits.len(), 7);
    }

    #[test]
    fn wait_event_and_quiet_hours_and_cap() {
        let mut f = fixture();
        f.templates.insert(1, Tpl::new(1, "Push", Channel::Push, Some("Yo"), "Hi"));
        let g = compile(&sample()).unwrap_or_else(|| panic!("compile"));
        let jid = treated_journey(&f);
        let mut ledger = Vec::new();
        let mut ctx = Ctx { journey_id: jid, profile: &f.profile, history: History::new(&[], &f.names), guardrails: &f.guardrails, templates: &f.templates, ledger: &mut ledger, full: true };
        let mut out = Output::default();
        // 23:00 UTC is quiet for push -> deferred until 08:00.
        let t0 = t("2026-11-20T23:00:00Z");
        let mut st = enter(&g, &mut ctx, t0, Vec::new(), &mut out);
        assert_eq!(g.nodes[st.node].id, "msg");
        assert_eq!(st.wake_at, Some(t("2026-11-21T08:00:00Z")));
        assert_eq!(out.deferrals.len(), 1);
        step(&g, &mut st, Input::Wake, &mut ctx, t("2026-11-21T08:00:00Z"), &mut out);
        assert_eq!(g.nodes[st.node].id, "wait");
        step(&g, &mut st, Input::Event("session_start"), &mut ctx, t("2026-11-21T09:00:00Z"), &mut out);
        assert_eq!(g.nodes[st.node].id, "wait");
        step(&g, &mut st, Input::Event("purchase"), &mut ctx, t("2026-11-21T09:00:00Z"), &mut out);
        assert!(!st.active && st.wake_at.is_none());
        // Two more sends in the window hit the cap (2 / 24 h).
        ctx.ledger.push(LedgerEntry { at: t("2026-11-21T09:30:00Z"), template_name: "Other".into(), outbox_id: Some(5) });
        let mut out2 = Output::default();
        let st2 = enter(&g, &mut ctx, t("2026-11-21T10:00:00Z"), Vec::new(), &mut out2);
        assert!(st2.active);
        assert!(matches!(&out2.effects[0], Effect::Suppress { reason: Reason::FrequencyCap, .. }));
        assert_eq!(out2.steps.iter().find(|s| s.outcome == Outcome::Suppressed).and_then(|s| s.caused_by_outbox_id), Some(5));
        assert!(may_reenter(&g, None) && !may_reenter(&g, Some(&st)));
    }

    #[test]
    fn holdout_is_deterministic_and_lean_mode_builds_no_text() {
        let f = fixture();
        let g = compile(&sample()).unwrap_or_else(|| panic!("compile"));
        let held_jid = (1..200).find(|j| hash::is_held(f.profile.id, *j, 7, 10)).unwrap_or(1);
        let mut ledger = Vec::new();
        let mut ctx = Ctx { journey_id: held_jid, profile: &f.profile, history: History::new(&[], &f.names), guardrails: &f.guardrails, templates: &f.templates, ledger: &mut ledger, full: false };
        let mut out = Output::default();
        let st = enter(&g, &mut ctx, t("2026-11-20T10:00:00Z"), Vec::new(), &mut out);
        assert_eq!(st.holdout_arm, Some(Arm::Held));
        assert!(!st.active && out.effects.is_empty() && out.steps.is_empty());
        assert_eq!(out.moves, vec![(g.entry, 0), (g.index["hold"], 1)]);
    }
}
