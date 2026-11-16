//! Evaluation: pre-checks, ordered rules (first match wins), mandatory default rule.

use crate::model::*;
use uuid::Uuid;

/// Display name used for the default rule in decisions and traces.
pub const DEFAULT_RULE_NAME: &str = "Default rule";

#[derive(Debug, Clone)]
enum CCond {
    Group(Vec<Uuid>),
    App(Vec<Uuid>),
    Zone { negate: bool, ids: Vec<Uuid> },
    Country { negate: bool, codes: Vec<String> },
    Platform(Vec<Platform>),
    Risk(Risk),
    /// Invalid field/op pair or value: never matches (validate() rejects these before storage).
    Never,
}

fn ids(values: &[String]) -> Vec<Uuid> {
    values.iter().filter_map(|v| Uuid::parse_str(v).ok()).collect()
}

impl CCond {
    fn compile(c: &Condition) -> CCond {
        match (c.field, c.op) {
            (Field::Group, Op::AnyOf) => CCond::Group(ids(&c.values)),
            (Field::App, Op::AnyOf) => CCond::App(ids(&c.values)),
            (Field::Zone, Op::In) => CCond::Zone { negate: false, ids: ids(&c.values) },
            (Field::Zone, Op::NotIn) => CCond::Zone { negate: true, ids: ids(&c.values) },
            (Field::Country, Op::In) => CCond::Country { negate: false, codes: c.values.clone() },
            (Field::Country, Op::NotIn) => CCond::Country { negate: true, codes: c.values.clone() },
            (Field::Platform, Op::In) => CCond::Platform(c.values.iter().filter_map(|v| Platform::parse(v)).collect()),
            (Field::Risk, Op::Gte) => match c.values.as_slice() {
                [one] => Risk::parse(one).map(CCond::Risk).unwrap_or(CCond::Never),
                _ => CCond::Never,
            },
            _ => CCond::Never,
        }
    }

    fn eval(&self, subj: &Subject, app: &AppRef, ctx: &Context) -> bool {
        match self {
            CCond::Group(g) => subj.group_ids.iter().any(|id| g.contains(id)),
            CCond::App(a) => a.contains(&app.id),
            CCond::Zone { negate, ids } => ids.contains(&ctx.zone_id) != *negate,
            CCond::Country { negate, codes } => codes.contains(&ctx.country) != *negate,
            CCond::Platform(p) => p.contains(&ctx.platform),
            CCond::Risk(r) => ctx.risk >= *r,
            CCond::Never => false,
        }
    }
}

/// A rule set with condition values parsed once (impact evaluates it tens of thousands of times).
#[derive(Debug, Clone)]
pub struct Compiled<'a> {
    pub set: &'a RuleSet,
    conds: Vec<Vec<CCond>>,
}

impl<'a> Compiled<'a> {
    pub fn new(set: &'a RuleSet) -> Self {
        let conds = set.rules.iter().map(|r| r.conditions.iter().map(CCond::compile).collect()).collect();
        Compiled { set, conds }
    }
}

/// Which rule decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matched {
    PreCheck,
    Rule(usize),
    Default,
}

/// Allocation-free decision used by impact; converted to [`Decision`] for responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    pub outcome: Outcome,
    pub factor: Option<FactorReq>,
    pub frequency: Option<Frequency>,
    pub hours: Option<i32>,
    pub reason: DecisionReason,
    pub matched: Matched,
}

impl Verdict {
    /// Same outcome and (for MFA) same factor / frequency / hours.
    pub fn same_as(&self, other: &Verdict) -> bool {
        self.outcome == other.outcome
            && (self.outcome != Outcome::Mfa
                || (self.factor == other.factor && self.frequency == other.frequency && self.hours == other.hours))
    }

    pub fn to_decision(&self, set: &RuleSet) -> Decision {
        let (id, name, pos) = match self.matched {
            Matched::PreCheck => (None, None, None),
            Matched::Rule(i) => match set.rules.get(i) {
                Some(r) => (Some(r.id), Some(r.name.clone()), Some(i as i32 + 1)),
                None => (None, None, None),
            },
            Matched::Default => (None, Some(DEFAULT_RULE_NAME.to_string()), Some(set.rules.len() as i32 + 1)),
        };
        Decision {
            outcome: self.outcome,
            factor: self.factor,
            frequency: self.frequency,
            hours: self.hours,
            reason: self.reason,
            matched_rule_id: id,
            matched_rule_name: name,
            matched_position: pos,
        }
    }
}

fn deny(reason: DecisionReason, matched: Matched) -> Verdict {
    Verdict { outcome: Outcome::Deny, factor: None, frequency: None, hours: None, reason, matched }
}

fn has_factor(subj: &Subject, f: FactorReq) -> bool {
    match f {
        FactorReq::Any => subj.totp || subj.webauthn,
        FactorReq::Totp => subj.totp,
        FactorReq::Webauthn => subj.webauthn,
    }
}

fn enrolled_label(subj: &Subject) -> String {
    match (subj.totp, subj.webauthn) {
        (true, true) => "totp, webauthn".into(),
        (true, false) => "totp".into(),
        (false, true) => "webauthn".into(),
        (false, false) => "none".into(),
    }
}

fn name_of(map: &std::collections::HashMap<Uuid, String>, raw: &str) -> String {
    Uuid::parse_str(raw).ok().and_then(|id| map.get(&id).cloned()).unwrap_or_else(|| raw.to_string())
}

fn display_values(c: &Condition, names: &Names) -> Vec<String> {
    match c.field {
        Field::Group => c.values.iter().map(|v| name_of(&names.groups, v)).collect(),
        Field::App => c.values.iter().map(|v| name_of(&names.apps, v)).collect(),
        Field::Zone => c.values.iter().map(|v| name_of(&names.zones, v)).collect(),
        _ => c.values.clone(),
    }
}

fn group_names(ids: &[Uuid], names: &Names) -> String {
    let mut v: Vec<String> = ids.iter().map(|g| names.groups.get(g).cloned().unwrap_or_else(|| g.to_string())).collect();
    v.sort_by_key(|s| s.to_lowercase());
    if v.is_empty() {
        "no groups".into()
    } else {
        v.join(", ")
    }
}

fn actual(c: &Condition, subj: &Subject, app: &AppRef, ctx: &Context, names: &Names) -> String {
    match c.field {
        Field::Group => group_names(&subj.group_ids, names),
        Field::App => names.apps.get(&app.id).cloned().unwrap_or_else(|| app.id.to_string()),
        Field::Zone => names.zones.get(&ctx.zone_id).cloned().unwrap_or_else(|| ctx.zone_id.to_string()),
        Field::Country => ctx.country.clone(),
        Field::Platform => ctx.platform.as_str().into(),
        Field::Risk => ctx.risk.as_str().into(),
    }
}

/// Core evaluation. When `trace` is given, every step is recorded with display names.
fn run(c: &Compiled, subj: &Subject, app: &AppRef, ctx: &Context, mut trace: Option<(&mut Trace, &Names)>) -> Verdict {
    let set = c.set;
    let n = set.rules.len() as i32;

    // Pre-check 1: user active.
    if let Some((t, _)) = trace.as_mut() {
        t.pre_checks.push(PreCheck {
            check: CheckKind::UserActive,
            result: subj.active.into(),
            detail: if subj.active { "active".into() } else { "suspended".into() },
        });
    }
    if !subj.active {
        if let Some((t, _)) = trace.as_mut() {
            t.remaining_not_evaluated = n;
        }
        return deny(DecisionReason::UserSuspended, Matched::PreCheck);
    }

    // Pre-check 2: app assigned via any of the user's groups.
    let assigned = subj.group_ids.iter().any(|g| app.group_ids.contains(g));
    if let Some((t, names)) = trace.as_mut() {
        let via: Vec<Uuid> = subj.group_ids.iter().copied().filter(|g| app.group_ids.contains(g)).collect();
        t.pre_checks.push(PreCheck {
            check: CheckKind::AppAssigned,
            result: assigned.into(),
            detail: if assigned {
                format!("via {}", group_names(&via, names))
            } else {
                "not assigned to any of the person's groups".into()
            },
        });
    }
    if !assigned {
        if let Some((t, _)) = trace.as_mut() {
            t.remaining_not_evaluated = n;
        }
        return deny(DecisionReason::NotAssigned, Matched::PreCheck);
    }

    // Rules in order, first match wins.
    let mut matched: Option<usize> = None;
    for (i, rule) in set.rules.iter().enumerate() {
        if !rule.enabled {
            if let Some((t, _)) = trace.as_mut() {
                t.steps.push(TraceStep {
                    position: i as i32 + 1,
                    rule_id: Some(rule.id),
                    rule_name: rule.name.clone(),
                    status: StepStatus::SkippedDisabled,
                    conditions: vec![],
                });
            }
            continue;
        }
        let mut ok = true;
        let mut ctrace = Vec::new();
        for (j, cc) in c.conds[i].iter().enumerate() {
            let pass = cc.eval(subj, app, ctx);
            if let Some((_, names)) = trace.as_ref() {
                let cond = &rule.conditions[j];
                ctrace.push(ConditionTrace {
                    field: cond.field,
                    op: cond.op,
                    values: display_values(cond, names),
                    result: pass.into(),
                    actual: actual(cond, subj, app, ctx, names),
                });
            }
            if !pass {
                ok = false;
                break;
            }
        }
        if let Some((t, _)) = trace.as_mut() {
            t.steps.push(TraceStep {
                position: i as i32 + 1,
                rule_id: Some(rule.id),
                rule_name: rule.name.clone(),
                status: if ok { StepStatus::Matched } else { StepStatus::NotMatched },
                conditions: ctrace,
            });
        }
        if ok {
            matched = Some(i);
            break;
        }
    }

    let (action, m) = match matched {
        Some(i) => (&set.rules[i].action, Matched::Rule(i)),
        None => {
            if let Some((t, _)) = trace.as_mut() {
                t.steps.push(TraceStep {
                    position: n + 1,
                    rule_id: None,
                    rule_name: DEFAULT_RULE_NAME.into(),
                    status: StepStatus::Matched,
                    conditions: vec![],
                });
            }
            (&set.default_action, Matched::Default)
        }
    };
    if let Some((t, _)) = trace.as_mut() {
        t.remaining_not_evaluated = match m {
            Matched::Rule(i) => n - i as i32 - 1,
            _ => 0,
        };
    }
    let reason = if m == Matched::Default { DecisionReason::DefaultRule } else { DecisionReason::Rule };

    match action.kind {
        ActionType::Allow => Verdict { outcome: Outcome::Allow, factor: None, frequency: None, hours: None, reason, matched: m },
        ActionType::Deny => deny(reason, m),
        ActionType::Mfa => {
            let factor = action.factor.unwrap_or(FactorReq::Any);
            let ok = has_factor(subj, factor);
            if let Some((t, _)) = trace.as_mut() {
                t.pre_checks.push(PreCheck {
                    check: CheckKind::FactorEnrolled,
                    result: ok.into(),
                    detail: format!("requires {}; enrolled: {}", factor.as_str(), enrolled_label(subj)),
                });
            }
            if !ok {
                return deny(DecisionReason::FactorNotEnrolled, m);
            }
            let frequency = action.frequency.unwrap_or(Frequency::EverySignin);
            Verdict {
                outcome: Outcome::Mfa,
                factor: Some(factor),
                frequency: Some(frequency),
                hours: if frequency == Frequency::Hours { action.hours } else { None },
                reason,
                matched: m,
            }
        }
    }
}

/// Fast path (no trace, no allocation) — used by impact.
pub fn verdict(c: &Compiled, subj: &Subject, app: &AppRef, ctx: &Context) -> Verdict {
    run(c, subj, app, ctx, None)
}

/// Full evaluation with a step trace. The decision is identical to [`verdict`]'s.
pub fn evaluate(set: &RuleSet, subj: &Subject, app: &AppRef, ctx: &Context, names: &Names) -> (Decision, Trace) {
    let c = Compiled::new(set);
    let mut t = Trace::default();
    let v = run(&c, subj, app, ctx, Some((&mut t, names)));
    (v.to_decision(set), t)
}

/// Decision only (no trace).
pub fn decide(set: &RuleSet, subj: &Subject, app: &AppRef, ctx: &Context) -> Decision {
    verdict(&Compiled::new(set), subj, app, ctx).to_decision(set)
}

/// IPv4/IPv6 network (address + prefix length).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cidr {
    pub addr: std::net::IpAddr,
    pub prefix: u8,
}

impl Cidr {
    pub fn contains(&self, ip: std::net::IpAddr) -> bool {
        use std::net::IpAddr::*;
        match (self.addr, normalize_ip(ip)) {
            (V4(net), V4(ip)) => {
                let p = u32::from(self.prefix.min(32));
                let mask = if p == 0 { 0 } else { u32::MAX << (32 - p) };
                (u32::from(net) & mask) == (u32::from(ip) & mask)
            }
            (V6(net), V6(ip)) => {
                let p = u32::from(self.prefix.min(128));
                let mask = if p == 0 { 0 } else { u128::MAX << (128 - p) };
                (u128::from(net) & mask) == (u128::from(ip) & mask)
            }
            _ => false,
        }
    }
}

fn normalize_ip(ip: std::net::IpAddr) -> std::net::IpAddr {
    match ip {
        std::net::IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => std::net::IpAddr::V4(v4),
            None => ip,
        },
        v4 => v4,
    }
}

/// A zone and its networks, for request-zone resolution.
#[derive(Debug, Clone)]
pub struct ZoneNets {
    pub zone_id: Uuid,
    pub cidrs: Vec<Cidr>,
}

/// Longest-prefix CIDR match across all zones; no match -> `default_zone`.
pub fn resolve_zone(ip: std::net::IpAddr, zones: &[ZoneNets], default_zone: Uuid) -> Uuid {
    let mut best: Option<(u8, Uuid)> = None;
    for z in zones {
        for c in &z.cidrs {
            if c.contains(ip) && best.is_none_or(|(p, _)| c.prefix > p) {
                best = Some((c.prefix, z.zone_id));
            }
        }
    }
    best.map(|(_, id)| id).unwrap_or(default_zone)
}

/// Coarse device platform from a User-Agent header.
pub fn platform_from_user_agent(ua: &str) -> Platform {
    if ua.contains("iPhone") || ua.contains("iPad") || ua.contains("iPod") {
        Platform::Ios
    } else if ua.contains("Android") {
        Platform::Android
    } else if ua.contains("Windows") {
        Platform::Windows
    } else if ua.contains("Macintosh") || ua.contains("Mac OS X") {
        Platform::Macos
    } else if ua.contains("Linux") || ua.contains("X11") || ua.contains("CrOS") {
        Platform::Linux
    } else {
        Platform::Other
    }
}
