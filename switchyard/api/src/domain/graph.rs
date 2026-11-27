//! Journey graph: DTO (round-trips drafts as saved), validation with issues pinned to node ids /
//! ports, and compilation into the indexed form the engine runs.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

use super::rules::RuleGroup;
use super::valid_event_name;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeType {
    Entry,
    Message,
    Delay,
    Split,
    Wait,
    Holdout,
    Exit,
}

impl NodeType {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeType::Entry => "entry",
            NodeType::Message => "message",
            NodeType::Delay => "delay",
            NodeType::Split => "split",
            NodeType::Wait => "wait",
            NodeType::Holdout => "holdout",
            NodeType::Exit => "exit",
        }
    }
    /// Output ports in order (index 0, 1).
    pub fn ports(self) -> &'static [Port] {
        match self {
            NodeType::Entry | NodeType::Message | NodeType::Delay => &[Port::Out],
            NodeType::Split => &[Port::Yes, Port::No],
            NodeType::Wait => &[Port::Event, Port::Timeout],
            NodeType::Holdout => &[Port::Treat, Port::Held],
            NodeType::Exit => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Port {
    Out,
    Yes,
    No,
    Event,
    Timeout,
    Treat,
    Held,
}

impl Port {
    pub fn as_str(self) -> &'static str {
        match self {
            Port::Out => "out",
            Port::Yes => "yes",
            Port::No => "no",
            Port::Event => "event",
            Port::Timeout => "timeout",
            Port::Treat => "treat",
            Port::Held => "held",
        }
    }
    pub fn parse(s: &str) -> Option<Port> {
        Some(match s {
            "out" => Port::Out,
            "yes" => Port::Yes,
            "no" => Port::No,
            "event" => Port::Event,
            "timeout" => Port::Timeout,
            "treat" => Port::Treat,
            "held" => Port::Held,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub event: String,
    pub within_days: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    pub title: String,
    pub position: Position,
    pub config: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub from: String,
    pub port: Port,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Graph {
    pub goal: Option<Goal>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}


pub const MAX_NODES: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub severity: &'static str,
    pub node_id: Option<String>,
    pub port: Option<Port>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Validation {
    pub valid: bool,
    pub issues: Vec<Issue>,
}

/// What the graph may reference (ids that exist, events seen).
#[derive(Debug, Default, Clone)]
pub struct Known {
    pub segments: HashSet<i64>,
    pub templates: HashSet<i64>,
    pub events: HashSet<String>,
}

// ------------------------------------------------------------------ typed node configs

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReEntry {
    Never,
    AfterExit,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EntryConfig {
    pub segment_id: Option<i64>,
    pub trigger_event: Option<String>,
    pub re_entry: ReEntry,
}

#[derive(Debug, Clone, Deserialize)]
struct MessageConfig {
    template_id: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Minutes,
    Hours,
    Days,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Duration {
    pub amount: i64,
    pub unit: Unit,
}

impl Duration {
    pub fn seconds(self) -> i64 {
        self.amount
            * match self.unit {
                Unit::Minutes => 60,
                Unit::Hours => 3_600,
                Unit::Days => 86_400,
            }
    }
    pub fn label(self) -> String {
        let u = match self.unit {
            Unit::Minutes => "min",
            Unit::Hours => "h",
            Unit::Days => "d",
        };
        format!("{} {u}", self.amount)
    }
    fn valid(self) -> bool {
        (1..=10_000).contains(&self.amount)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct SplitConfig {
    rule: RuleGroup,
}

#[derive(Debug, Clone, Deserialize)]
struct WaitConfig {
    event: String,
    timeout: Duration,
    #[serde(default)]
    event_label: String,
    #[serde(default)]
    timeout_label: String,
}

#[derive(Debug, Clone, Deserialize)]
struct HoldoutConfig {
    percent: i64,
    seed: i64,
}

#[derive(Debug, Clone, Deserialize)]
struct ExitConfig {
    #[serde(default)]
    reason: String,
}

/// Node behaviour after compilation. Broken configs compile to safe fallbacks (documented per variant)
/// so a half-edited draft still simulates; validation reports them as `bad_config`.
#[derive(Debug, Clone)]
pub enum Kind {
    Entry { segment_id: Option<i64>, trigger: Option<String>, re_entry: ReEntry },
    /// None: no template chosen -> suppressed as render_error.
    Message { template_id: Option<i64> },
    /// Bad config -> 0 s.
    Delay { secs: i64, label: String },
    /// Bad rule -> always "no".
    Split { rule: Option<RuleGroup> },
    /// Bad config -> times out immediately.
    Wait { event: Option<String>, timeout_secs: i64, label: String },
    /// Bad config -> everyone treated.
    Holdout { percent: u32, seed: i64 },
    Exit { reason: String },
}

#[derive(Debug, Clone)]
pub struct CNode {
    pub id: String,
    pub title: String,
    pub node_type: NodeType,
    pub kind: Kind,
    /// Target node per output port (index = position in `NodeType::ports`).
    pub next: [Option<usize>; 2],
}

#[derive(Debug, Clone)]
pub struct Compiled {
    pub nodes: Vec<CNode>,
    pub entry: usize,
    pub goal: Option<Goal>,
    pub index: HashMap<String, usize>,
}

impl Compiled {
    pub fn entry_config(&self) -> (Option<i64>, Option<&str>, ReEntry) {
        match &self.nodes[self.entry].kind {
            Kind::Entry { segment_id, trigger, re_entry } => (*segment_id, trigger.as_deref(), *re_entry),
            _ => (None, None, ReEntry::Never),
        }
    }
    pub fn node_by_id(&self, id: &str) -> Option<&CNode> {
        self.index.get(id).map(|i| &self.nodes[*i])
    }
}

fn typed<T: serde::de::DeserializeOwned>(v: &Value) -> Option<T> {
    serde_json::from_value(v.clone()).ok()
}

fn compile_kind(n: &Node) -> Kind {
    match n.node_type {
        NodeType::Entry => match typed::<EntryConfig>(&n.config) {
            Some(c) => Kind::Entry { segment_id: c.segment_id, trigger: c.trigger_event, re_entry: c.re_entry },
            None => Kind::Entry { segment_id: None, trigger: None, re_entry: ReEntry::Never },
        },
        NodeType::Message => Kind::Message { template_id: typed::<MessageConfig>(&n.config).map(|c| c.template_id) },
        NodeType::Delay => match typed::<Duration>(&n.config).filter(|d| d.valid()) {
            Some(d) => Kind::Delay { secs: d.seconds(), label: d.label() },
            None => Kind::Delay { secs: 0, label: "0 min".into() },
        },
        NodeType::Split => Kind::Split { rule: typed::<SplitConfig>(&n.config).map(|c| c.rule) },
        NodeType::Wait => match typed::<WaitConfig>(&n.config).filter(|c| c.timeout.valid() && valid_event_name(&c.event)) {
            Some(c) => Kind::Wait { event: Some(c.event), timeout_secs: c.timeout.seconds(), label: c.timeout.label() },
            None => Kind::Wait { event: None, timeout_secs: 0, label: "0 min".into() },
        },
        NodeType::Holdout => match typed::<HoldoutConfig>(&n.config).filter(|c| (1..=50).contains(&c.percent)) {
            Some(c) => Kind::Holdout { percent: u32::try_from(c.percent).unwrap_or(0), seed: c.seed },
            None => Kind::Holdout { percent: 0, seed: 0 },
        },
        NodeType::Exit => Kind::Exit { reason: typed::<ExitConfig>(&n.config).map(|c| c.reason).unwrap_or_default() },
    }
}

fn issue(issues: &mut Vec<Issue>, code: &'static str, severity: &'static str, node: Option<&str>, port: Option<Port>, msg: String) {
    issues.push(Issue { code, severity, node_id: node.map(str::to_string), port, message: msg });
}

/// Codes that make a graph unrunnable (simulate returns ran=false).
pub const FATAL: [&str; 4] = ["no_entry", "multiple_entries", "cycle", "too_many_nodes"];

pub fn validate(g: &Graph, known: &Known) -> Validation {
    let mut is = Vec::new();
    if g.nodes.len() > MAX_NODES {
        issue(&mut is, "too_many_nodes", "error", None, None, format!("{} steps; the limit is {MAX_NODES}", g.nodes.len()));
    }
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (i, n) in g.nodes.iter().enumerate() {
        if index.insert(n.id.as_str(), i).is_some() {
            issue(&mut is, "bad_config", "error", Some(&n.id), None, format!("Step id '{}' is used twice", n.id));
        }
    }
    let entries: Vec<&Node> = g.nodes.iter().filter(|n| n.node_type == NodeType::Entry).collect();
    match entries.len() {
        0 => issue(&mut is, "no_entry", "error", None, None, "Add an Entry step".into()),
        1 => {}
        _ => {
            for e in &entries[1..] {
                issue(&mut is, "multiple_entries", "error", Some(&e.id), None, format!("{} is a second Entry; a journey has exactly one", e.title));
            }
        }
    }
    // Edges.
    let mut out_count: HashMap<(&str, Port), usize> = HashMap::new();
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in &g.edges {
        let (Some(fi), Some(ti)) = (index.get(e.from.as_str()), index.get(e.to.as_str())) else {
            let missing = if index.contains_key(e.from.as_str()) { &e.to } else { &e.from };
            let node = index.contains_key(e.from.as_str()).then_some(e.from.as_str());
            issue(&mut is, "dangling_edge", "error", node, Some(e.port), format!("Connection points to missing step '{missing}'"));
            continue;
        };
        let from = &g.nodes[*fi];
        let to = &g.nodes[*ti];
        if !from.node_type.ports().contains(&e.port) {
            issue(&mut is, "bad_port", "error", Some(&from.id), Some(e.port), format!("{} has no '{}' output", from.title, e.port.as_str()));
            continue;
        }
        if to.node_type == NodeType::Entry {
            issue(&mut is, "entry_has_input", "error", Some(&to.id), None, format!("{} is the Entry; nothing can lead into it", to.title));
            continue;
        }
        *out_count.entry((from.id.as_str(), e.port)).or_default() += 1;
        adj.entry(from.id.as_str()).or_default().push(to.id.as_str());
    }
    for n in &g.nodes {
        for p in n.node_type.ports() {
            match out_count.get(&(n.id.as_str(), *p)).copied().unwrap_or(0) {
                0 => {
                    let msg = if n.node_type.ports().len() == 1 {
                        format!("{} has no next step", n.title)
                    } else {
                        format!("{} has no next step for '{}'", n.title, p.as_str())
                    };
                    issue(&mut is, "port_unconnected", "error", Some(&n.id), Some(*p), msg);
                }
                1 => {}
                k => issue(&mut is, "port_multiple", "error", Some(&n.id), Some(*p), format!("{} has {k} connections on '{}'; keep one", n.title, p.as_str())),
            }
        }
        config_issues(n, known, &mut is);
    }
    // Cycles (iterative DFS colouring).
    let mut colour: HashMap<&str, u8> = HashMap::new();
    let mut cyclic: Vec<&str> = Vec::new();
    for start in g.nodes.iter().map(|n| n.id.as_str()) {
        if colour.contains_key(start) {
            continue;
        }
        let mut stack: Vec<(&str, usize)> = vec![(start, 0)];
        colour.insert(start, 1);
        while let Some((node, i)) = stack.pop() {
            let succ = adj.get(node).map(Vec::as_slice).unwrap_or(&[]);
            if let Some(next) = succ.get(i) {
                stack.push((node, i + 1));
                match colour.get(next) {
                    None => {
                        colour.insert(next, 1);
                        stack.push((next, 0));
                    }
                    Some(1) if !cyclic.contains(next) => cyclic.push(next),
                    _ => {}
                }
            } else {
                colour.insert(node, 2);
            }
        }
    }
    for c in cyclic {
        let title = index.get(c).map_or(c, |i| g.nodes[*i].title.as_str());
        issue(&mut is, "cycle", "error", Some(c), None, format!("The flow loops back to {title}; journeys cannot loop"));
    }
    // Reachability from the entry.
    if let Some(entry) = entries.first() {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut todo = vec![entry.id.as_str()];
        while let Some(n) = todo.pop() {
            if seen.insert(n) {
                if let Some(s) = adj.get(n) {
                    todo.extend(s.iter().copied());
                }
            }
        }
        for n in &g.nodes {
            if !seen.contains(n.id.as_str()) && n.node_type != NodeType::Entry {
                issue(&mut is, "unreachable", "error", Some(&n.id), None, format!("No path from the Entry reaches {}", n.title));
            }
        }
    }
    let valid = !is.iter().any(|i| i.severity == "error");
    Validation { valid, issues: is }
}

fn config_issues(n: &Node, known: &Known, is: &mut Vec<Issue>) {
    let id = Some(n.id.as_str());
    let bad = |is: &mut Vec<Issue>, m: &str| issue(is, "bad_config", "error", id, None, format!("{}: {m}", n.title));
    let unknown_event = |is: &mut Vec<Issue>, ev: &str| {
        if !known.events.contains(ev) {
            issue(is, "unknown_event", "warning", id, None, format!("{}: no '{ev}' events have been received yet", n.title));
        }
    };
    match n.node_type {
        NodeType::Entry => match typed::<EntryConfig>(&n.config) {
            None => bad(is, "choose a segment and/or trigger event"),
            Some(c) => {
                if let Some(s) = c.segment_id {
                    if !known.segments.contains(&s) {
                        issue(is, "unknown_segment", "error", id, None, format!("{}: segment {s} does not exist", n.title));
                    }
                }
                match c.trigger_event.as_deref() {
                    Some(t) if !valid_event_name(t) => bad(is, "trigger event name is invalid"),
                    Some(t) => unknown_event(is, t),
                    None if c.segment_id.is_none() => bad(is, "choose a segment or a trigger event"),
                    None => {}
                }
            }
        },
        NodeType::Message => match typed::<MessageConfig>(&n.config) {
            None => bad(is, "choose a template"),
            Some(c) if !known.templates.contains(&c.template_id) => {
                issue(is, "unknown_template", "error", id, None, format!("{}: template {} does not exist", n.title, c.template_id));
            }
            Some(_) => {}
        },
        NodeType::Delay => {
            if !typed::<Duration>(&n.config).is_some_and(Duration::valid) {
                bad(is, "delay must be 1 to 10000 minutes, hours or days");
            }
        }
        NodeType::Split => match typed::<SplitConfig>(&n.config) {
            None => bad(is, "add a rule"),
            Some(c) => {
                if let Some((_, m)) = super::rules::validate(&c.rule, "rule").into_iter().next() {
                    bad(is, &m);
                }
            }
        },
        NodeType::Wait => match typed::<WaitConfig>(&n.config) {
            None => bad(is, "choose an event and a timeout"),
            Some(c) => {
                if !valid_event_name(&c.event) {
                    bad(is, "event name is invalid");
                } else {
                    unknown_event(is, &c.event);
                }
                if !c.timeout.valid() {
                    bad(is, "timeout must be 1 to 10000 minutes, hours or days");
                }
                if c.event_label.chars().count() > 20 || c.timeout_label.chars().count() > 20 {
                    bad(is, "branch labels are at most 20 characters");
                }
            }
        },
        NodeType::Holdout => match typed::<HoldoutConfig>(&n.config) {
            Some(c) if (1..=50).contains(&c.percent) && (0..=i64::from(i32::MAX)).contains(&c.seed) => {}
            _ => bad(is, "holdout percent must be 1 to 50 with a seed"),
        },
        NodeType::Exit => {
            if !typed::<ExitConfig>(&n.config).is_some_and(|c| c.reason.chars().count() <= 40) {
                bad(is, "exit reason is at most 40 characters");
            }
        }
    }
}

/// Compile for the engine; None when unrunnable (see `FATAL`).
pub fn compile(g: &Graph) -> Option<Compiled> {
    if g.nodes.len() > MAX_NODES {
        return None;
    }
    let mut index = HashMap::new();
    for (i, n) in g.nodes.iter().enumerate() {
        index.entry(n.id.clone()).or_insert(i);
    }
    let entries: Vec<usize> = (0..g.nodes.len()).filter(|i| g.nodes[*i].node_type == NodeType::Entry).collect();
    if entries.len() != 1 {
        return None;
    }
    let mut nodes: Vec<CNode> = g
        .nodes
        .iter()
        .map(|n| CNode { id: n.id.clone(), title: n.title.clone(), node_type: n.node_type, kind: compile_kind(n), next: [None, None] })
        .collect();
    for e in &g.edges {
        let (Some(&f), Some(&t)) = (index.get(&e.from), index.get(&e.to)) else { continue };
        if nodes[t].node_type == NodeType::Entry {
            continue;
        }
        if let Some(pi) = nodes[f].node_type.ports().iter().position(|p| *p == e.port) {
            if nodes[f].next[pi].is_none() {
                nodes[f].next[pi] = Some(t);
            }
        }
    }
    // Cycle check over the compiled successor table (Kahn).
    let mut indeg = vec![0usize; nodes.len()];
    for n in &nodes {
        for t in n.next.iter().flatten() {
            indeg[*t] += 1;
        }
    }
    let mut queue: Vec<usize> = (0..nodes.len()).filter(|i| indeg[*i] == 0).collect();
    let mut seen = 0;
    while let Some(i) = queue.pop() {
        seen += 1;
        for t in nodes[i].next.iter().flatten() {
            indeg[*t] -= 1;
            if indeg[*t] == 0 {
                queue.push(*t);
            }
        }
    }
    if seen != nodes.len() {
        return None;
    }
    let goal = g.goal.clone().filter(|gl| valid_event_name(&gl.event) && (1..=30).contains(&gl.within_days));
    Some(Compiled { nodes, entry: entries[0], goal, index })
}

/// Validate request-shape rules that make a graph unsavable (422): ids, titles, sizes.
pub fn shape_errors(g: &Graph, prefix: &str) -> Vec<(String, String)> {
    let mut errs = Vec::new();
    if g.nodes.len() > 500 || g.edges.len() > 1000 {
        errs.push((format!("{prefix}.nodes"), "Graph is too large.".into()));
        return errs;
    }
    for (i, n) in g.nodes.iter().enumerate() {
        if !super::valid_node_id(&n.id) {
            errs.push((format!("{prefix}.nodes.{i}.id"), "Use 1-32 letters, digits, '-' or '_'.".into()));
        }
        let len = n.title.chars().count();
        if len == 0 || len > 80 {
            errs.push((format!("{prefix}.nodes.{i}.title"), "Title must be 1 to 80 characters.".into()));
        }
        if !n.config.is_object() {
            errs.push((format!("{prefix}.nodes.{i}.config"), "Config must be an object.".into()));
        }
        if !(n.position.x.is_finite() && n.position.y.is_finite()) {
            errs.push((format!("{prefix}.nodes.{i}.position"), "Position must be finite numbers.".into()));
        }
    }
    for (i, e) in g.edges.iter().enumerate() {
        if !super::valid_node_id(&e.from) || !super::valid_node_id(&e.to) {
            errs.push((format!("{prefix}.edges.{i}"), "Edge ends must be step ids.".into()));
        }
    }
    if let Some(goal) = &g.goal {
        if !valid_event_name(&goal.event) {
            errs.push((format!("{prefix}.goal.event"), "Pick a goal event.".into()));
        }
        if !(1..=30).contains(&goal.within_days) {
            errs.push((format!("{prefix}.goal.within_days"), "Goal window must be 1 to 30 days.".into()));
        }
    }
    errs
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub fn sample() -> Graph {
        serde_json::from_value(json!({
            "goal": {"event": "purchase", "within_days": 7},
            "nodes": [
                {"id": "entry", "type": "entry", "title": "Signed up", "position": {"x": 0, "y": 0}, "config": {"segment_id": null, "trigger_event": "signup", "re_entry": "never"}},
                {"id": "hold", "type": "holdout", "title": "Holdout", "position": {"x": 1, "y": 0}, "config": {"percent": 10, "seed": 7}},
                {"id": "msg", "type": "message", "title": "Welcome", "position": {"x": 2, "y": 0}, "config": {"template_id": 1}},
                {"id": "wait", "type": "wait", "title": "Wait purchase", "position": {"x": 3, "y": 0}, "config": {"event": "purchase", "timeout": {"amount": 2, "unit": "days"}, "event_label": "bought", "timeout_label": "no"}},
                {"id": "split", "type": "split", "title": "Pro?", "position": {"x": 4, "y": 0}, "config": {"rule": {"combinator": "and", "conditions": [{"kind": "attribute", "attribute": "plan", "operator": "eq", "value": "pro"}]}}},
                {"id": "delay", "type": "delay", "title": "1 h", "position": {"x": 5, "y": 0}, "config": {"amount": 1, "unit": "hours"}},
                {"id": "done", "type": "exit", "title": "Done", "position": {"x": 6, "y": 0}, "config": {"reason": "completed"}}
            ],
            "edges": [
                {"from": "entry", "port": "out", "to": "hold"},
                {"from": "hold", "port": "treat", "to": "msg"},
                {"from": "hold", "port": "held", "to": "done"},
                {"from": "msg", "port": "out", "to": "wait"},
                {"from": "wait", "port": "event", "to": "done"},
                {"from": "wait", "port": "timeout", "to": "split"},
                {"from": "split", "port": "yes", "to": "delay"},
                {"from": "split", "port": "no", "to": "done"},
                {"from": "delay", "port": "out", "to": "done"}
            ]
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn known() -> Known {
        Known {
            segments: [1].into_iter().collect(),
            templates: [1].into_iter().collect(),
            events: ["signup", "purchase"].into_iter().map(String::from).collect(),
        }
    }

    fn codes(v: &Validation) -> Vec<&'static str> {
        v.issues.iter().map(|i| i.code).collect()
    }

    #[test]
    fn sample_is_valid_and_compiles() {
        let v = validate(&sample(), &known());
        assert!(v.valid, "{:?}", v.issues);
        let c = compile(&sample()).unwrap_or_else(|| panic!("compiles"));
        assert_eq!(c.nodes[c.entry].id, "entry");
        assert_eq!(c.nodes[c.index["wait"]].next[1], Some(c.index["split"]));
    }

    #[test]
    fn structural_issues_are_pinned() {
        let mut g = sample();
        g.edges.retain(|e| !(e.from == "split" && e.port == Port::No));
        g.edges.push(Edge { from: "delay".into(), port: Port::Out, to: "msg".into() });
        g.edges.push(Edge { from: "done".into(), port: Port::Out, to: "msg".into() });
        g.edges.push(Edge { from: "msg".into(), port: Port::Out, to: "ghost".into() });
        g.edges.push(Edge { from: "msg".into(), port: Port::Out, to: "entry".into() });
        g.nodes[2].config = json!({"template_id": 99});
        g.nodes[3].config = json!({"event": "never_seen", "timeout": {"amount": 1, "unit": "hours"}, "event_label": "", "timeout_label": ""});
        let v = validate(&g, &known());
        let c = codes(&v);
        for want in ["port_unconnected", "port_multiple", "cycle", "bad_port", "dangling_edge", "entry_has_input", "unknown_template", "unknown_event"] {
            assert!(c.contains(&want), "missing {want}: {c:?}");
        }
        let pu = v.issues.iter().find(|i| i.code == "port_unconnected").unwrap_or_else(|| panic!("pu"));
        assert_eq!((pu.node_id.as_deref(), pu.port), (Some("split"), Some(Port::No)));
        assert!(!v.valid);
        assert!(v.issues.iter().any(|i| FATAL.contains(&i.code)), "cycle is unrunnable");
    }

    #[test]
    fn entry_rules_and_reachability() {
        let mut g = sample();
        g.nodes.retain(|n| n.id != "entry");
        assert!(codes(&validate(&g, &known())).contains(&"no_entry"));
        assert!(compile(&g).is_none());
        let mut g = sample();
        let mut stray = g.nodes[6].clone();
        stray.id = "stray".into();
        g.nodes.push(stray);
        let v = validate(&g, &known());
        assert_eq!(codes(&v), vec!["unreachable"]);
        let mut g = sample();
        g.nodes[0].config = json!({"segment_id": 5, "trigger_event": null, "re_entry": "never"});
        assert_eq!(codes(&validate(&g, &known())), vec!["unknown_segment"]);
        assert!(shape_errors(&g, "graph").is_empty());
        g.nodes[1].id = "bad id".into();
        assert_eq!(shape_errors(&g, "graph")[0].0, "graph.nodes.1.id");
    }
}
