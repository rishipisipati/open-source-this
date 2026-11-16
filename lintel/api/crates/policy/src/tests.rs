use crate::impact::GroupRow;
use crate::*;
use std::collections::HashSet;
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

const ENG: u128 = 0x100;
const CON: u128 = 0x101;
const FIN: u128 = 0x102;
const WIKI: u128 = 0x200;
const PAY: u128 = 0x201;
const OFFICE: u128 = 0x300;
const VPN: u128 = 0x301;
const ANY: u128 = 0x302;

fn names() -> Names {
    let mut n = Names::default();
    n.groups.insert(id(ENG), "Engineering".into());
    n.groups.insert(id(CON), "Contractors".into());
    n.groups.insert(id(FIN), "Finance".into());
    n.apps.insert(id(WIKI), "Wiki".into());
    n.apps.insert(id(PAY), "Payroll".into());
    n.zones.insert(id(OFFICE), "Office HQ".into());
    n.zones.insert(id(VPN), "VPN".into());
    n.zones.insert(id(ANY), "Anywhere".into());
    n
}

fn known() -> Known {
    Known {
        groups: [id(ENG), id(CON), id(FIN)].into_iter().collect(),
        apps: [id(WIKI), id(PAY)].into_iter().collect(),
        zones: [id(OFFICE), id(VPN), id(ANY)].into_iter().collect(),
    }
}

fn user(n: u128, groups: &[u128]) -> Subject {
    Subject {
        id: id(n),
        display_name: format!("User {n}"),
        active: true,
        country: "US".into(),
        group_ids: groups.iter().map(|g| id(*g)).collect(),
        totp: true,
        webauthn: false,
    }
}

fn app(n: u128, groups: &[u128]) -> AppRef {
    AppRef { id: id(n), group_ids: groups.iter().map(|g| id(*g)).collect() }
}

fn ctx() -> Context {
    Context { zone_id: id(ANY), country: "US".into(), platform: Platform::Windows, risk: Risk::Low }
}

fn cond(field: Field, op: Op, values: &[&str]) -> Condition {
    Condition { field, op, values: values.iter().map(|s| s.to_string()).collect() }
}

fn rule(n: u128, name: &str, conditions: Vec<Condition>, action: Action) -> Rule {
    Rule { id: id(n), name: name.into(), enabled: true, conditions, action }
}

fn s(n: u128) -> String {
    id(n).to_string()
}

fn set(rules: Vec<Rule>, default_action: Action) -> RuleSet {
    RuleSet { rules, default_action }
}

fn eval(rs: &RuleSet, u: &Subject, a: &AppRef, c: &Context) -> (Decision, Trace) {
    evaluate(rs, u, a, c, &names())
}

#[test]
fn first_match_wins() {
    let rs = set(
        vec![
            rule(1, "Deny contractors", vec![cond(Field::Group, Op::AnyOf, &[&s(CON)])], Action::deny()),
            rule(2, "Everyone MFA", vec![], Action::mfa(FactorReq::Any, None)),
            rule(3, "Never reached", vec![], Action::allow()),
        ],
        Action::allow(),
    );
    let a = app(WIKI, &[ENG, CON]);
    let (d, t) = eval(&rs, &user(1, &[CON]), &a, &ctx());
    assert_eq!(d.outcome, Outcome::Deny);
    assert_eq!(d.reason, DecisionReason::Rule);
    assert_eq!(d.matched_position, Some(1));
    assert_eq!(d.matched_rule_name.as_deref(), Some("Deny contractors"));
    assert_eq!(t.steps.len(), 1);
    assert_eq!(t.remaining_not_evaluated, 2);

    let (d, t) = eval(&rs, &user(2, &[ENG]), &a, &ctx());
    assert_eq!(d.outcome, Outcome::Mfa);
    assert_eq!(d.matched_position, Some(2));
    assert_eq!(d.matched_rule_id, Some(id(2)));
    assert_eq!(d.factor, Some(FactorReq::Any));
    assert_eq!(d.frequency, Some(Frequency::EverySignin));
    assert_eq!(t.steps[0].status, StepStatus::NotMatched);
    assert_eq!(t.steps[1].status, StepStatus::Matched);
    assert_eq!(t.remaining_not_evaluated, 1);
}

#[test]
fn default_rule_when_nothing_matches() {
    let rs = set(vec![rule(1, "High risk", vec![cond(Field::Risk, Op::Gte, &["high"])], Action::deny())], Action::allow());
    let (d, t) = eval(&rs, &user(1, &[ENG]), &app(WIKI, &[ENG]), &ctx());
    assert_eq!(d.outcome, Outcome::Allow);
    assert_eq!(d.reason, DecisionReason::DefaultRule);
    assert_eq!(d.matched_rule_id, None);
    assert_eq!(d.matched_rule_name.as_deref(), Some(DEFAULT_RULE_NAME));
    assert_eq!(d.matched_position, Some(2));
    let last = t.steps.last().map(|s| (s.position, s.rule_id, s.status));
    assert_eq!(last, Some((2, None, StepStatus::Matched)));
    assert_eq!(t.remaining_not_evaluated, 0);
}

#[test]
fn empty_rule_list_uses_default() {
    let rs = set(vec![], Action::deny());
    let (d, _) = eval(&rs, &user(1, &[ENG]), &app(WIKI, &[ENG]), &ctx());
    assert_eq!((d.outcome, d.reason, d.matched_position), (Outcome::Deny, DecisionReason::DefaultRule, Some(1)));
}

#[test]
fn disabled_rules_are_skipped_and_traced() {
    let mut r = rule(1, "Off", vec![], Action::deny());
    r.enabled = false;
    let rs = set(vec![r], Action::allow());
    let (d, t) = eval(&rs, &user(1, &[ENG]), &app(WIKI, &[ENG]), &ctx());
    assert_eq!(d.outcome, Outcome::Allow);
    assert_eq!(t.steps[0].status, StepStatus::SkippedDisabled);
    assert!(t.steps[0].conditions.is_empty());
}

#[test]
fn suspended_user_denied_before_rules() {
    let rs = set(vec![rule(1, "Allow all", vec![], Action::allow())], Action::allow());
    let mut u = user(1, &[ENG]);
    u.active = false;
    let (d, t) = eval(&rs, &u, &app(WIKI, &[ENG]), &ctx());
    assert_eq!((d.outcome, d.reason), (Outcome::Deny, DecisionReason::UserSuspended));
    assert_eq!(d.matched_position, None);
    assert_eq!(d.matched_rule_name, None);
    assert_eq!(t.pre_checks.len(), 1);
    assert_eq!(t.pre_checks[0].check, CheckKind::UserActive);
    assert_eq!(t.pre_checks[0].result, PassFail::Fail);
    assert!(t.steps.is_empty());
    assert_eq!(t.remaining_not_evaluated, 1);
}

#[test]
fn unassigned_app_denied() {
    let rs = set(vec![], Action::allow());
    let (d, t) = eval(&rs, &user(1, &[ENG]), &app(PAY, &[FIN]), &ctx());
    assert_eq!((d.outcome, d.reason), (Outcome::Deny, DecisionReason::NotAssigned));
    assert_eq!(t.pre_checks[1].check, CheckKind::AppAssigned);
    assert_eq!(t.pre_checks[1].result, PassFail::Fail);
    let (_, t) = eval(&rs, &user(1, &[FIN, ENG]), &app(PAY, &[FIN]), &ctx());
    assert_eq!(t.pre_checks[1].detail, "via Finance");
}

#[test]
fn mfa_requires_enrolled_factor() {
    let a = app(WIKI, &[ENG]);
    let mut u = user(1, &[ENG]);
    u.totp = false;
    u.webauthn = false;
    let any = set(vec![rule(1, "MFA", vec![], Action::mfa(FactorReq::Any, Some(12)))], Action::allow());
    let (d, t) = eval(&any, &u, &a, &ctx());
    assert_eq!((d.outcome, d.reason), (Outcome::Deny, DecisionReason::FactorNotEnrolled));
    assert_eq!(d.matched_rule_id, Some(id(1)));
    let fc = t.pre_checks.last().map(|p| (p.check, p.result));
    assert_eq!(fc, Some((CheckKind::FactorEnrolled, PassFail::Fail)));

    u.webauthn = true;
    let (d, _) = eval(&any, &u, &a, &ctx());
    assert_eq!((d.outcome, d.frequency, d.hours), (Outcome::Mfa, Some(Frequency::Hours), Some(12)));
    let totp = set(vec![rule(1, "TOTP", vec![], Action::mfa(FactorReq::Totp, None))], Action::allow());
    assert_eq!(eval(&totp, &u, &a, &ctx()).0.reason, DecisionReason::FactorNotEnrolled);
    let wa = set(vec![rule(1, "WA", vec![], Action::mfa(FactorReq::Webauthn, None))], Action::allow());
    assert_eq!(eval(&wa, &u, &a, &ctx()).0.outcome, Outcome::Mfa);
}

#[test]
fn default_rule_mfa_checks_factor_too() {
    let rs = set(vec![], Action::mfa(FactorReq::Webauthn, None));
    let (d, _) = eval(&rs, &user(1, &[ENG]), &app(WIKI, &[ENG]), &ctx());
    assert_eq!((d.outcome, d.reason), (Outcome::Deny, DecisionReason::FactorNotEnrolled));
}

fn matches(c: Condition, u: &Subject, a: &AppRef, cx: &Context) -> bool {
    let rs = set(vec![rule(1, "R", vec![c], Action::deny())], Action::allow());
    eval(&rs, u, a, cx).0.outcome == Outcome::Deny
}

#[test]
fn condition_group_any_of() {
    let a = app(WIKI, &[ENG, CON, FIN]);
    let c = cond(Field::Group, Op::AnyOf, &[&s(CON), &s(FIN)]);
    assert!(matches(c.clone(), &user(1, &[ENG, FIN]), &a, &ctx()));
    assert!(!matches(c, &user(1, &[ENG]), &a, &ctx()));
}

#[test]
fn condition_app_any_of() {
    let c = cond(Field::App, Op::AnyOf, &[&s(PAY)]);
    assert!(matches(c.clone(), &user(1, &[ENG]), &app(PAY, &[ENG]), &ctx()));
    assert!(!matches(c, &user(1, &[ENG]), &app(WIKI, &[ENG]), &ctx()));
}

#[test]
fn condition_zone_in_and_not_in() {
    let (u, a) = (user(1, &[ENG]), app(WIKI, &[ENG]));
    let mut office = ctx();
    office.zone_id = id(OFFICE);
    assert!(matches(cond(Field::Zone, Op::In, &[&s(OFFICE)]), &u, &a, &office));
    assert!(!matches(cond(Field::Zone, Op::In, &[&s(OFFICE)]), &u, &a, &ctx()));
    assert!(matches(cond(Field::Zone, Op::NotIn, &[&s(OFFICE), &s(VPN)]), &u, &a, &ctx()));
    assert!(!matches(cond(Field::Zone, Op::NotIn, &[&s(OFFICE)]), &u, &a, &office));
}

#[test]
fn condition_country_in_and_not_in() {
    let (u, a) = (user(1, &[ENG]), app(WIKI, &[ENG]));
    let mut de = ctx();
    de.country = "DE".into();
    assert!(matches(cond(Field::Country, Op::In, &["DE", "GB"]), &u, &a, &de));
    assert!(!matches(cond(Field::Country, Op::In, &["DE"]), &u, &a, &ctx()));
    assert!(matches(cond(Field::Country, Op::NotIn, &["US", "GB"]), &u, &a, &de));
    assert!(!matches(cond(Field::Country, Op::NotIn, &["US"]), &u, &a, &ctx()));
}

#[test]
fn condition_platform_in() {
    let (u, a) = (user(1, &[ENG]), app(WIKI, &[ENG]));
    let mut ios = ctx();
    ios.platform = Platform::Ios;
    assert!(matches(cond(Field::Platform, Op::In, &["ios", "android"]), &u, &a, &ios));
    assert!(!matches(cond(Field::Platform, Op::In, &["ios"]), &u, &a, &ctx()));
}

#[test]
fn condition_risk_gte_orders_levels() {
    let (u, a) = (user(1, &[ENG]), app(WIKI, &[ENG]));
    let at = |r: Risk| Context { risk: r, ..ctx() };
    let c = cond(Field::Risk, Op::Gte, &["medium"]);
    assert!(!matches(c.clone(), &u, &a, &at(Risk::Low)));
    assert!(matches(c.clone(), &u, &a, &at(Risk::Medium)));
    assert!(matches(c, &u, &a, &at(Risk::High)));
    assert!(matches(cond(Field::Risk, Op::Gte, &["low"]), &u, &a, &at(Risk::Low)));
}

#[test]
fn invalid_pairs_never_match() {
    let (u, a) = (user(1, &[ENG]), app(WIKI, &[ENG]));
    assert!(!matches(cond(Field::Platform, Op::NotIn, &["ios"]), &u, &a, &ctx()));
    assert!(!matches(cond(Field::Risk, Op::Gte, &["low", "high"]), &u, &a, &ctx()));
}

#[test]
fn trace_records_conditions_with_names_and_short_circuits() {
    let rs = set(
        vec![rule(
            1,
            "Contractors outside VPN",
            vec![
                cond(Field::Group, Op::AnyOf, &[&s(CON)]),
                cond(Field::Zone, Op::NotIn, &[&s(VPN)]),
                cond(Field::Country, Op::In, &["DE"]),
                cond(Field::Platform, Op::In, &["linux"]),
            ],
            Action::deny(),
        )],
        Action::allow(),
    );
    let (d, t) = eval(&rs, &user(1, &[ENG, CON]), &app(WIKI, &[ENG]), &ctx());
    assert_eq!(d.outcome, Outcome::Allow);
    assert_eq!(t.pre_checks.len(), 2);
    let step = &t.steps[0];
    assert_eq!(step.status, StepStatus::NotMatched);
    // country fails, platform never evaluated
    assert_eq!(step.conditions.len(), 3);
    assert_eq!(step.conditions[0].values, vec!["Contractors"]);
    assert_eq!(step.conditions[0].actual, "Contractors, Engineering");
    assert_eq!(step.conditions[0].result, PassFail::Pass);
    assert_eq!(step.conditions[1].values, vec!["VPN"]);
    assert_eq!(step.conditions[1].actual, "Anywhere");
    assert_eq!(step.conditions[2].result, PassFail::Fail);
    assert_eq!(step.conditions[2].actual, "US");
    assert_eq!(t.steps[1].rule_name, DEFAULT_RULE_NAME);
}

#[test]
fn trace_json_shape_matches_contract() {
    let rs = set(vec![rule(1, "R", vec![cond(Field::Risk, Op::Gte, &["high"])], Action::deny())], Action::allow());
    let (d, t) = eval(&rs, &user(1, &[ENG]), &app(WIKI, &[ENG]), &ctx());
    let tj = serde_json::to_value(&t).unwrap();
    assert_eq!(tj["pre_checks"][0]["check"], "user_active");
    assert_eq!(tj["steps"][0]["conditions"][0]["op"], "gte");
    assert_eq!(tj["steps"][1]["rule_id"], serde_json::Value::Null);
    let dj = serde_json::to_value(&d).unwrap();
    for k in ["outcome", "factor", "frequency", "hours", "reason", "matched_rule_id", "matched_rule_name", "matched_position"] {
        assert!(dj.get(k).is_some(), "decision missing {k}");
    }
    assert_eq!(dj["reason"], "default_rule");
}

#[test]
fn fast_verdict_equals_traced_decision() {
    let rs = set(
        vec![
            rule(1, "A", vec![cond(Field::Group, Op::AnyOf, &[&s(CON)])], Action::mfa(FactorReq::Totp, Some(8))),
            rule(2, "B", vec![cond(Field::Zone, Op::NotIn, &[&s(OFFICE)])], Action::deny()),
        ],
        Action::allow(),
    );
    let a = app(WIKI, &[ENG, CON]);
    for groups in [&[ENG][..], &[CON], &[FIN], &[ENG, CON]] {
        for zone in [OFFICE, VPN, ANY] {
            let c = Context { zone_id: id(zone), ..ctx() };
            let u = user(9, groups);
            assert_eq!(decide(&rs, &u, &a, &c), eval(&rs, &u, &a, &c).0);
        }
    }
}

#[test]
fn action_json_roundtrip() {
    let a: Action = serde_json::from_str(r#"{"type":"mfa","factor":"totp","frequency":"hours","hours":12}"#).unwrap();
    assert_eq!(a, Action::mfa(FactorReq::Totp, Some(12)));
    let d: Action = serde_json::from_str(r#"{"type":"deny"}"#).unwrap();
    assert_eq!(serde_json::to_string(&d).unwrap(), r#"{"type":"deny"}"#);
    assert_eq!(Action::mfa(FactorReq::Any, Some(12)).label(), "MFA (any, every 12 h)");
}

// ------------------------------------------------------------------ validate

fn errs(rs: &RuleSet) -> Errors {
    validate(rs, &known()).err().unwrap_or_default()
}

#[test]
fn validate_accepts_full_grammar() {
    let rs = set(
        vec![rule(
            1,
            "All fields",
            vec![
                cond(Field::Group, Op::AnyOf, &[&s(ENG)]),
                cond(Field::App, Op::AnyOf, &[&s(WIKI)]),
                cond(Field::Zone, Op::NotIn, &[&s(VPN)]),
                cond(Field::Country, Op::In, &["DE"]),
                cond(Field::Platform, Op::In, &["ios"]),
                cond(Field::Risk, Op::Gte, &["medium"]),
            ],
            Action::mfa(FactorReq::Webauthn, Some(720)),
        )],
        Action::deny(),
    );
    assert_eq!(validate(&rs, &known()), Ok(()));
}

#[test]
fn validate_rejects_bad_conditions_with_paths() {
    let rs = set(
        vec![
            rule(1, "ok", vec![cond(Field::Group, Op::In, &[&s(ENG)])], Action::allow()),
            rule(
                2,
                "dup",
                vec![cond(Field::Country, Op::In, &["DE"]), cond(Field::Country, Op::NotIn, &["US"])],
                Action::allow(),
            ),
            rule(3, "unknown group", vec![cond(Field::Group, Op::AnyOf, &[&s(0x999)])], Action::allow()),
            rule(4, "bad country", vec![cond(Field::Country, Op::In, &["de"])], Action::allow()),
            rule(5, "bad platform", vec![cond(Field::Platform, Op::In, &["beos"])], Action::allow()),
            rule(6, "risk two", vec![cond(Field::Risk, Op::Gte, &["low", "high"])], Action::allow()),
            rule(7, "empty", vec![cond(Field::Zone, Op::In, &[])], Action::allow()),
            rule(8, "dupe vals", vec![cond(Field::Country, Op::In, &["DE", "DE"])], Action::allow()),
        ],
        Action::allow(),
    );
    let e = errs(&rs);
    for k in [
        "rules.0.conditions.0",
        "rules.1.conditions.1",
        "rules.2.conditions.0",
        "rules.3.conditions.0",
        "rules.4.conditions.0",
        "rules.5.conditions.0",
        "rules.6.conditions.0",
        "rules.7.conditions.0",
    ] {
        assert!(e.contains_key(k), "missing {k}: {e:?}");
    }
    assert!(!e.contains_key("rules.1.conditions.0"));
}

#[test]
fn validate_rejects_bad_actions_names_ids_and_counts() {
    let bad_mfa = Action { kind: ActionType::Mfa, factor: None, frequency: Some(Frequency::EverySignin), hours: None };
    let bad_hours = Action { kind: ActionType::Mfa, factor: Some(FactorReq::Any), frequency: Some(Frequency::Hours), hours: Some(0) };
    let rs = set(
        vec![rule(1, "  ", vec![], bad_mfa), rule(1, "dup id", vec![], bad_hours.clone())],
        bad_hours,
    );
    let e = errs(&rs);
    for k in ["rules.0.name", "rules.0.action", "rules.1.id", "rules.1.action", "default_action"] {
        assert!(e.contains_key(k), "missing {k}: {e:?}");
    }
    let many = set((0..51).map(|i| rule(i + 1, "r", vec![], Action::allow())).collect(), Action::allow());
    assert!(errs(&many).contains_key("rules"));
    let seven = set(
        vec![rule(1, "r", (0..7).map(|_| cond(Field::Risk, Op::Gte, &["low"])).collect(), Action::allow())],
        Action::allow(),
    );
    assert!(errs(&seven).contains_key("rules.0.conditions"));
}

// ------------------------------------------------------------------ diff

#[test]
fn diff_detects_every_change_kind() {
    let a = rule(1, "A", vec![], Action::allow());
    let b = rule(2, "B", vec![], Action::deny());
    let c = rule(3, "C", vec![], Action::allow());
    let d = rule(4, "D", vec![], Action::allow());
    let published = set(vec![a.clone(), b.clone(), c.clone(), d.clone()], Action::allow());
    let mut b2 = b.clone();
    b2.action = Action::mfa(FactorReq::Totp, None);
    let mut c2 = c.clone();
    c2.enabled = false;
    let e = rule(5, "E", vec![], Action::deny());
    // order: D (moved from 4 to 1), A, B (edited), C (disabled), E (added); removed: none -> remove A instead
    let draft = set(vec![d.clone(), b2, c2, e], Action::deny());
    let ch = diff(&published, &draft);
    let kinds: Vec<(ChangeKind, Option<Uuid>)> = ch.iter().map(|c| (c.kind, c.rule_id)).collect();
    assert_eq!(
        kinds,
        vec![
            (ChangeKind::Moved, Some(id(4))),
            (ChangeKind::Edited, Some(id(2))),
            (ChangeKind::Disabled, Some(id(3))),
            (ChangeKind::Added, Some(id(5))),
            (ChangeKind::Removed, Some(id(1))),
            (ChangeKind::DefaultChanged, None),
        ]
    );
    assert_eq!(ch[0].summary, "Rule moved: D, 4 to 1");
    assert_eq!((ch[0].from_position, ch[0].to_position), (Some(4), Some(1)));
    assert_eq!(ch[3].summary, "Rule added: E");
    assert_eq!(ch[4].to_position, None);
    assert_eq!(ch[5].summary, "Default rule changed: allow to deny");
}

#[test]
fn diff_identical_and_enable_and_rename() {
    let a = rule(1, "A", vec![], Action::allow());
    let p = set(vec![a.clone()], Action::allow());
    assert!(diff(&p, &p).is_empty());
    // mfa hours are ignored when frequency is every_signin (normalisation)
    let mut noisy = p.clone();
    noisy.default_action = Action { kind: ActionType::Allow, factor: Some(FactorReq::Totp), frequency: None, hours: Some(3) };
    assert!(diff(&p, &noisy).is_empty());
    let mut off = a.clone();
    off.enabled = false;
    let ch = diff(&set(vec![off], Action::allow()), &p);
    assert_eq!(ch[0].kind, ChangeKind::Enabled);
    let mut renamed = a;
    renamed.name = "A2".into();
    let ch = diff(&p, &set(vec![renamed], Action::allow()));
    assert_eq!(ch[0].kind, ChangeKind::Edited);
    assert!(ch[0].summary.contains("renamed from A"));
}

#[test]
fn diff_insert_at_top_is_not_a_move() {
    let a = rule(1, "A", vec![], Action::allow());
    let b = rule(2, "B", vec![], Action::allow());
    let n = rule(3, "N", vec![], Action::deny());
    let ch = diff(&set(vec![a.clone(), b.clone()], Action::allow()), &set(vec![n, a, b], Action::allow()));
    assert_eq!(ch.len(), 1);
    assert_eq!(ch[0].kind, ChangeKind::Added);
}

// ------------------------------------------------------------------ impact

#[test]
fn impact_counts_cells_counters_and_expansion() {
    let mut susp = user(4, &[CON]);
    susp.active = false;
    let mut nofactor = user(5, &[ENG]);
    nofactor.totp = false;
    let users = vec![user(1, &[ENG]), user(2, &[ENG, CON]), user(3, &[CON]), susp, nofactor, user(6, &[FIN])];
    let apps = vec![app(WIKI, &[ENG, CON]), app(PAY, &[FIN, ENG])];
    let groups = vec![
        GroupRow { id: id(ENG), name: "Engineering".into(), member_ids: vec![id(1), id(2), id(5)] },
        GroupRow { id: id(CON), name: "Contractors".into(), member_ids: vec![id(2), id(3), id(4)] },
        GroupRow { id: id(FIN), name: "Finance".into(), member_ids: vec![id(6)] },
    ];
    let published = set(vec![], Action::allow());
    let draft = set(
        vec![
            rule(1, "Deny contractors on payroll", vec![cond(Field::Group, Op::AnyOf, &[&s(CON)]), cond(Field::App, Op::AnyOf, &[&s(PAY)])], Action::deny()),
            rule(2, "MFA wiki", vec![cond(Field::App, Op::AnyOf, &[&s(WIKI)])], Action::mfa(FactorReq::Any, None)),
        ],
        Action::allow(),
    );
    let r = impact(&ImpactInput {
        users: &users,
        apps: &apps,
        groups: &groups,
        draft: &draft,
        published: &published,
        zone_id: id(ANY),
        platform: Platform::Windows,
        risk: Risk::Low,
        country: None,
        expand: &[id(CON)],
    });
    // distinct members: 1,2,3,4,5,6 -> 6 users x 2 apps
    assert_eq!(r.counters.evaluated_pairs, 12);
    // wiki: users 1,2,3 allow->mfa; user 5 allow->deny (no factor). payroll: user 2 allow->deny.
    assert_eq!(r.counters.newly_mfa, 3);
    assert_eq!(r.counters.newly_denied, 2);
    assert_eq!(r.counters.changed_pairs, 5);
    assert_eq!(r.counters.no_longer_mfa, 0);
    assert_eq!(r.counters.newly_allowed, 0);

    let eng = &r.groups[0];
    assert_eq!(eng.member_count, 3);
    let wiki = &eng.cells[0];
    assert_eq!(wiki.counts, OutcomeCounts { allow: 0, mfa: 2, deny: 1 });
    assert_eq!(wiki.published_counts, OutcomeCounts { allow: 3, mfa: 0, deny: 0 });
    assert_eq!(wiki.outcome, Outcome::Mfa);
    assert_eq!(wiki.changed, 3);

    let con = &r.groups[1];
    // contractors on payroll: user2 (via ENG assigned) denied by rule; user3 not assigned; user4 suspended
    let pay = &con.cells[1];
    assert_eq!(pay.counts.deny, 3);
    assert_eq!(pay.not_assigned, 1);
    assert_eq!(pay.changed, 1);
    assert_eq!(pay.outcome, Outcome::Deny);

    assert_eq!(r.expanded.len(), 1);
    let ex = &r.expanded[0];
    assert_eq!(ex.group_id, id(CON));
    assert_eq!(ex.users.len(), 3);
    assert_eq!(ex.users[0].display_name, "User 2");
    assert!(ex.users[0].cells[1].changed);
    assert_eq!(ex.users[0].cells[1].published_outcome, Outcome::Allow);
}

#[test]
fn impact_mfa_frequency_change_counts_as_changed_but_not_transition() {
    let users = vec![user(1, &[ENG])];
    let apps = vec![app(WIKI, &[ENG])];
    let groups = vec![GroupRow { id: id(ENG), name: "Engineering".into(), member_ids: vec![id(1)] }];
    let published = set(vec![], Action::mfa(FactorReq::Any, None));
    let draft = set(vec![], Action::mfa(FactorReq::Any, Some(12)));
    let r = impact(&ImpactInput {
        users: &users,
        apps: &apps,
        groups: &groups,
        draft: &draft,
        published: &published,
        zone_id: id(ANY),
        platform: Platform::Windows,
        risk: Risk::Low,
        country: Some("DE".into()),
        expand: &[],
    });
    assert_eq!(r.counters.changed_pairs, 1);
    assert_eq!(r.counters.newly_mfa + r.counters.newly_denied + r.counters.no_longer_mfa, 0);
    assert_eq!(r.groups[0].cells[0].changed, 1);
    assert!(r.expanded.is_empty());
}

#[test]
fn impact_no_longer_mfa_and_newly_allowed() {
    let users = vec![user(1, &[ENG]), user(2, &[FIN])];
    let apps = vec![app(WIKI, &[ENG, FIN])];
    let groups = vec![
        GroupRow { id: id(ENG), name: "E".into(), member_ids: vec![id(1)] },
        GroupRow { id: id(FIN), name: "F".into(), member_ids: vec![id(2)] },
    ];
    let published = set(
        vec![rule(1, "fin deny", vec![cond(Field::Group, Op::AnyOf, &[&s(FIN)])], Action::deny())],
        Action::mfa(FactorReq::Any, None),
    );
    let draft = set(vec![], Action::allow());
    let r = impact(&ImpactInput {
        users: &users,
        apps: &apps,
        groups: &groups,
        draft: &draft,
        published: &published,
        zone_id: id(ANY),
        platform: Platform::Windows,
        risk: Risk::Low,
        country: None,
        expand: &[],
    });
    assert_eq!((r.counters.no_longer_mfa, r.counters.newly_allowed), (1, 1));
}

#[test]
fn dominant_outcome_ties_are_restrictive() {
    assert_eq!(OutcomeCounts { allow: 2, mfa: 2, deny: 0 }.dominant(), Outcome::Mfa);
    assert_eq!(OutcomeCounts { allow: 2, mfa: 0, deny: 2 }.dominant(), Outcome::Deny);
    assert_eq!(OutcomeCounts { allow: 3, mfa: 2, deny: 1 }.dominant(), Outcome::Allow);
}

// ------------------------------------------------------------------ context helpers

#[test]
fn zone_longest_prefix_and_default() {
    let net = |s: &str, p: u8| Cidr { addr: s.parse().unwrap(), prefix: p };
    let zones = vec![
        ZoneNets { zone_id: id(VPN), cidrs: vec![net("10.0.0.0", 8)] },
        ZoneNets { zone_id: id(OFFICE), cidrs: vec![net("10.1.0.0", 16), net("2001:db8::", 32)] },
    ];
    let z = |ip: &str| resolve_zone(ip.parse().unwrap(), &zones, id(ANY));
    assert_eq!(z("10.1.2.3"), id(OFFICE));
    assert_eq!(z("10.2.2.3"), id(VPN));
    assert_eq!(z("192.0.2.1"), id(ANY));
    assert_eq!(z("2001:db8::1"), id(OFFICE));
    assert_eq!(z("::ffff:10.2.0.1"), id(VPN));
    let all: HashSet<Uuid> = [z("0.0.0.0")].into_iter().collect();
    assert!(all.contains(&id(ANY)));
}

#[test]
fn platform_detection() {
    let p = platform_from_user_agent;
    assert_eq!(p("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"), Platform::Windows);
    assert_eq!(p("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)"), Platform::Macos);
    assert_eq!(p("Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)"), Platform::Ios);
    assert_eq!(p("Mozilla/5.0 (Linux; Android 14; Pixel 8)"), Platform::Android);
    assert_eq!(p("Mozilla/5.0 (X11; Linux x86_64)"), Platform::Linux);
    assert_eq!(p("curl/8.0"), Platform::Other);
}
