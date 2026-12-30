//! The evidence engine: pure, deterministic evaluation of a criteria tree against a request's
//! codes and clinical documents, with reviewer evidence and overrides layered on top.
//!
//! Precedence per criterion: override > reviewer evidence (>= 1 attachment => met) > engine.
//! Output order is fixed: criteria and groups in tree order (groups pre-order, root first),
//! findings by document position then start offset. Offsets in the output are UTF-16 code units.

use chrono::{Datelike, Months, NaiveDate};
use std::collections::{BTreeMap, BTreeSet};

use super::text::{self, Range};
use super::types::*;

/// Everything `evaluate` looks at. No clock: `received` anchors recency rules.
pub struct Input<'a> {
    pub tree: &'a Group,
    pub codes: &'a RequestCodes,
    pub received: NaiveDate,
    pub docs: &'a [Doc],
    pub evidence: &'a [EvidenceIn],
    pub overrides: &'a [OverrideIn],
}

/// A finding before UTF-16 conversion: document index + byte range.
#[derive(Debug, Clone)]
struct Raw {
    doc: usize,
    start: usize,
    end: usize,
    kind: FindingKind,
    rule: String,
    attachment_id: Option<i64>,
    added_by: Option<UserRef>,
}

struct LeafEngine {
    status: Status,
    explanation: String,
    findings: Vec<Raw>,
}

/// Evaluate the tree. Inputs whose criterion key is not in the tree are ignored.
pub fn evaluate(inp: &Input<'_>) -> Evaluation {
    let sentences: Vec<Vec<Range>> = inp.docs.iter().map(|d| text::sentences(&d.text)).collect();
    let mut overrides: BTreeMap<&str, &Override> = BTreeMap::new();
    for o in inp.overrides {
        overrides.insert(o.criterion_key.as_str(), &o.value);
    }
    let mut evidence: BTreeMap<&str, Vec<Raw>> = BTreeMap::new();
    for e in inp.evidence {
        let Some(doc) = inp.docs.iter().position(|d| d.id == e.document_id) else { continue };
        let Ok((s, en)) = text::check_span(&inp.docs[doc].text, e.start, e.end) else { continue };
        evidence.entry(e.criterion_key.as_str()).or_default().push(Raw {
            doc,
            start: s,
            end: en,
            kind: FindingKind::Reviewer,
            rule: "reviewer evidence".into(),
            attachment_id: e.attachment_id,
            added_by: e.added_by.clone(),
        });
    }

    let mut criteria = Vec::new();
    let mut leaf_status: BTreeMap<String, Status> = BTreeMap::new();
    for (i, leaf) in inp.tree.leaves().into_iter().enumerate() {
        let eng = run_matcher(&leaf.matcher, inp, &sentences);
        let ev = evidence.remove(leaf.key.as_str()).unwrap_or_default();
        let ov = overrides.get(leaf.key.as_str()).copied();
        let (status, source, explanation) = match ov {
            Some(o) => (
                o.status,
                Source::Reviewer,
                format!(
                    "Marked {} by override. Engine result: {}.",
                    o.status.label().to_lowercase(),
                    eng.status.label()
                ),
            ),
            None if !ev.is_empty() => (
                Status::Met,
                Source::Reviewer,
                format!("Met by reviewer evidence. Engine result: {}.", eng.status.label()),
            ),
            None => (eng.status, Source::Engine, eng.explanation.clone()),
        };
        let mut raw = eng.findings;
        raw.extend(ev);
        raw.sort_by_key(|r| (r.doc, r.start, r.end));
        let findings = raw.into_iter().map(|r| to_finding(r, inp.docs)).collect();
        leaf_status.insert(leaf.key.clone(), status);
        criteria.push(CriterionResult {
            key: leaf.key.clone(),
            number: i + 1,
            status,
            source,
            engine_status: eng.status,
            explanation,
            findings,
            override_: ov.cloned(),
        });
    }

    let mut groups = Vec::new();
    let root = eval_group(inp.tree, &leaf_status, &mut groups);
    let mut counts = Counts::default();
    for c in &criteria {
        match c.status {
            Status::Met => counts.met += 1,
            Status::NotMet => counts.not_met += 1,
            Status::NotFound => counts.not_found += 1,
        }
    }
    Evaluation { recommendation: recommend(root), counts, criteria, groups }
}

/// Engine-only evaluation (no reviewer inputs): the "on arrival" recommendation.
pub fn evaluate_engine_only(tree: &Group, codes: &RequestCodes, received: NaiveDate, docs: &[Doc]) -> Evaluation {
    evaluate(&Input { tree, codes, received, docs, evidence: &[], overrides: &[] })
}

pub fn recommend(root: Status) -> Recommendation {
    match root {
        Status::Met => Recommendation::ReadyToApprove,
        Status::NotMet => Recommendation::NeedsPhysicianReview,
        Status::NotFound => Recommendation::MissingInformation,
    }
}

/// Group rollup. all_of: all met -> met, any not_met -> not_met. any_of: any met -> met, all
/// not_met -> not_met. at_least(n): met >= n -> met, met + not_found < n -> not_met. Else not_found.
pub fn rollup(rule: GroupRule, n: Option<u32>, statuses: &[Status]) -> Status {
    let met = statuses.iter().filter(|s| **s == Status::Met).count();
    let not_met = statuses.iter().filter(|s| **s == Status::NotMet).count();
    let not_found = statuses.len() - met - not_met;
    match rule {
        GroupRule::AllOf if met == statuses.len() => Status::Met,
        GroupRule::AllOf if not_met > 0 => Status::NotMet,
        GroupRule::AnyOf if met > 0 => Status::Met,
        GroupRule::AnyOf if not_met == statuses.len() => Status::NotMet,
        GroupRule::AtLeast => {
            let n = n.unwrap_or(1) as usize;
            if met >= n {
                Status::Met
            } else if met + not_found < n {
                Status::NotMet
            } else {
                Status::NotFound
            }
        }
        _ => Status::NotFound,
    }
}

fn eval_group(g: &Group, leaves: &BTreeMap<String, Status>, out: &mut Vec<GroupResult>) -> Status {
    let idx = out.len();
    out.push(GroupResult { key: g.key.clone(), rule: g.rule, n: g.n, met: 0, total: g.children.len(), status: Status::NotFound });
    let statuses: Vec<Status> = g
        .children
        .iter()
        .map(|c| match c {
            Node::Criterion(cr) => leaves.get(&cr.key).copied().unwrap_or(Status::NotFound),
            Node::Group(sub) => eval_group(sub, leaves, out),
        })
        .collect();
    let status = rollup(g.rule, g.n, &statuses);
    out[idx].met = statuses.iter().filter(|s| **s == Status::Met).count();
    out[idx].status = status;
    status
}

fn to_finding(r: Raw, docs: &[Doc]) -> Finding {
    let t = &docs[r.doc].text;
    Finding {
        kind: r.kind,
        document_id: docs[r.doc].id,
        start: text::byte_to_u16(t, r.start),
        end: text::byte_to_u16(t, r.end),
        quote: t.get(r.start..r.end).unwrap_or_default().to_string(),
        rule: r.rule,
        attachment_id: r.attachment_id,
        added_by: r.added_by,
    }
}

fn list(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{} or {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

/// Non-overlapping occurrences of any phrase in a sentence, deduplicated, in text order.
fn occurrences(t: &str, sentence: Range, phrases: &[String]) -> Vec<(Range, usize)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (pi, p) in phrases.iter().enumerate() {
        for r in text::find_phrase(t, sentence, p) {
            if seen.insert(r) {
                out.push((r, pi));
            }
        }
    }
    out.sort();
    out
}

fn run_matcher(m: &Matcher, inp: &Input<'_>, sentences: &[Vec<Range>]) -> LeafEngine {
    match m {
        Matcher::Phrase { phrases, expect } => phrase(phrases, *expect, inp.docs, sentences),
        Matcher::Number { labels, comparator, value, unit } => {
            number(labels, *comparator, milli(*value), unit.as_deref(), inp, sentences)
        }
        Matcher::Duration { phrases, min, unit } => duration(phrases, *min, *unit, inp.docs, sentences),
        Matcher::Recency { phrases, within_months } => recency(phrases, *within_months, inp, sentences),
        Matcher::Code { system, prefixes } => code(*system, prefixes, inp.codes),
    }
}

/// Matcher threshold as thousandths (validated to <= 3 decimals by `tree::validate`).
pub fn milli(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

fn raw(doc: usize, r: Range, kind: FindingKind, rule: String) -> Raw {
    Raw { doc, start: r.0, end: r.1, kind, rule, attachment_id: None, added_by: None }
}

fn phrase(phrases: &[String], expect: Expect, docs: &[Doc], sentences: &[Vec<Range>]) -> LeafEngine {
    let mut findings = Vec::new();
    let mut positive: Option<usize> = None;
    let mut negated: Option<usize> = None;
    for (di, d) in docs.iter().enumerate() {
        for &s in &sentences[di] {
            for (occ, pi) in occurrences(&d.text, s, phrases) {
                let p = &phrases[pi];
                match text::negation(&d.text, s, occ.0) {
                    Some(n) => {
                        negated.get_or_insert(pi);
                        let rule = format!("phrase \"{p}\" (negated by \"{}\")", n.cue);
                        findings.push(raw(di, (n.start, occ.1), FindingKind::Negated, rule));
                    }
                    None => match text::modality(&d.text, s, occ) {
                        text::Modality::Asserted => {
                            positive.get_or_insert(pi);
                            findings.push(raw(di, occ, FindingKind::Engine, format!("phrase \"{p}\"")));
                        }
                        text::Modality::NegatedAfter { end, cue } => {
                            negated.get_or_insert(pi);
                            let rule = format!("phrase \"{p}\" (negated by \"{cue}\")");
                            findings.push(raw(di, (occ.0, end), FindingKind::Negated, rule));
                        }
                        // planned, ordered, recommended: not evidence either way
                        text::Modality::Hypothetical(_) => {}
                    },
                }
            }
        }
    }
    let shown = |i: Option<usize>| i.map_or_else(|| list(phrases), |i| phrases[i].clone());
    let (status, explanation) = match (expect, positive, negated) {
        (Expect::Present, Some(_), _) => (Status::Met, format!("Phrase rule: {}. Found a mention.", shown(positive))),
        (Expect::Present, None, Some(_)) => {
            (Status::NotMet, format!("Phrase rule: {}. Found only a negated mention.", shown(negated)))
        }
        (Expect::Absent, Some(_), _) => {
            (Status::NotMet, format!("Phrase rule: no {}. Found a mention.", shown(positive)))
        }
        (Expect::Absent, None, Some(_)) => {
            (Status::Met, format!("Phrase rule: no {}. Found only a negated mention.", shown(negated)))
        }
        (Expect::Present, None, None) => {
            (Status::NotFound, format!("Phrase rule: {}. No mention found.", list(phrases)))
        }
        (Expect::Absent, None, None) => {
            (Status::NotFound, format!("Phrase rule: no {}. No mention found.", list(phrases)))
        }
    };
    LeafEngine { status, explanation, findings }
}

fn number(
    labels: &[String],
    cmp: Comparator,
    threshold: i64,
    unit: Option<&str>,
    inp: &Input<'_>,
    sentences: &[Vec<Range>],
) -> LeafEngine {
    let docs = inp.docs;
    let old = inp.received.checked_sub_months(Months::new(12)).unwrap_or(NaiveDate::MIN);
    let unit_sfx = unit.map(|u| format!(" {u}")).unwrap_or_default();
    let rule_text = format!("{} {} {}{unit_sfx}", labels[0], cmp.symbol(), text::fmt_milli(threshold));
    let mut findings = Vec::new();
    // (context rank, date, doc index, start) -> value; the max key wins: a value marked current
    // beats an unmarked one, which beats a historical one; then the latest mention.
    let mut latest: Option<((u8, NaiveDate, usize, usize), i64)> = None;
    for (di, d) in docs.iter().enumerate() {
        for &s in &sentences[di] {
            for (occ, _) in occurrences(&d.text, s, labels) {
                let Some(hit) = text::number_after(&d.text, s, occ, unit) else { continue };
                let key = (value_rank(&d.text, s, (hit.start, hit.end), old), d.date, di, hit.start);
                if latest.as_ref().is_none_or(|(k, _)| key > *k) {
                    latest = Some((key, hit.milli));
                }
                findings.push(raw(di, (hit.start, hit.end), FindingKind::Engine, format!("number {rule_text}")));
            }
        }
    }
    let (status, explanation) = match latest {
        None => (Status::NotFound, format!("Number rule: {rule_text}. No value found.")),
        Some((_, v)) => {
            let st = if cmp.holds(v, threshold) { Status::Met } else { Status::NotMet };
            (st, format!("Number rule: {rule_text}. Found {}{unit_sfx} (latest mention).", text::fmt_milli(v)))
        }
    };
    LeafEngine { status, explanation, findings }
}

const CURRENT_WORDS: &[&str] = &["current", "currently", "today", "now", "recent", "latest"];
const PAST_WORDS: &[&str] = &["previously", "prior", "former", "formerly", "ago", "peak", "highest", "baseline", "historical"];

/// 2 = marked current ("current BMI 38"), 0 = historical ("BMI was 44 in 2020", "prior BMI"),
/// 1 = unmarked. Looks at the clause around the value.
fn value_rank(t: &str, sentence: Range, hit: Range, old: NaiveDate) -> u8 {
    let cl = text::clause(t, sentence, hit);
    let toks = text::tokens(t, cl);
    if toks.iter().any(|x| CURRENT_WORDS.contains(&x.lower.as_str())) {
        return 2;
    }
    let past_word = toks.iter().any(|x| PAST_WORDS.contains(&x.lower.as_str()));
    let old_date = text::dates(t, cl).iter().any(|d| d.date < old)
        || toks.windows(2).any(|w| {
            ["in", "since", "during"].contains(&w[0].lower.as_str())
                && w[1].lower.len() == 4
                && w[1].lower.parse::<i32>().is_ok_and(|y| (1900..2100).contains(&y) && y <= old.year())
        });
    if past_word || old_date {
        0
    } else {
        1
    }
}

fn gap(a: Range, b: Range) -> usize {
    if a.1 <= b.0 {
        b.0 - a.1
    } else {
        a.0.saturating_sub(b.1)
    }
}

fn duration(phrases: &[String], min: i64, unit: DurationUnit, docs: &[Doc], sentences: &[Vec<Range>]) -> LeafEngine {
    let rule = format!("duration >= {min} {}", unit.word(min));
    let mut findings = Vec::new();
    let mut best: Option<text::DurationHit> = None;
    for (di, d) in docs.iter().enumerate() {
        for &s in &sentences[di] {
            let durs = text::durations(&d.text, s);
            if durs.is_empty() {
                continue;
            }
            // Each asserted mention binds the nearest duration in its own clause (ties: the one after it).
            let mut bound: Vec<(usize, Range, &text::DurationHit)> = Vec::new();
            for (occ, _) in occurrences(&d.text, s, phrases) {
                if text::negation(&d.text, s, occ.0).is_some() || text::modality(&d.text, s, occ) != text::Modality::Asserted {
                    continue;
                }
                let cl = text::clause(&d.text, s, occ);
                let near = durs
                    .iter()
                    .filter(|h| h.start >= cl.0 && h.end <= cl.1)
                    .min_by_key(|h| (gap(occ, (h.start, h.end)), h.start < occ.0));
                if let Some(h) = near {
                    bound.push((gap(occ, (h.start, h.end)), occ, h));
                }
            }
            // One finding per duration, from its closest mention.
            bound.sort_by_key(|(g, occ, h)| (h.start, *g, occ.0));
            bound.dedup_by_key(|(_, _, h)| h.start);
            for (_, occ, h) in bound {
                findings.push(raw(di, (occ.0.min(h.start), occ.1.max(h.end)), FindingKind::Engine, rule.clone()));
                if best.as_ref().is_none_or(|b| h.days() > b.days()) {
                    best = Some(h.clone());
                }
            }
        }
    }
    let head = format!("Duration rule: {min} {} or more.", unit.word(min));
    let (status, explanation) = match best {
        None => (Status::NotFound, format!("{head} No mention found.")),
        Some(b) => {
            let st = if b.days() >= min * unit.days() { Status::Met } else { Status::NotMet };
            (st, format!("{head} Found {}.", b.label()))
        }
    };
    LeafEngine { status, explanation, findings }
}

fn recency(phrases: &[String], within: i64, inp: &Input<'_>, sentences: &[Vec<Range>]) -> LeafEngine {
    let months = u32::try_from(within).unwrap_or(0);
    let cutoff = inp.received.checked_sub_months(Months::new(months)).unwrap_or(NaiveDate::MIN);
    let rule = format!("recency <= {within} months");
    let mut findings = Vec::new();
    let mut newest: Option<NaiveDate> = None;
    for (di, d) in inp.docs.iter().enumerate() {
        for &s in &sentences[di] {
            let occs: Vec<Range> = occurrences(&d.text, s, phrases)
                .into_iter()
                .map(|(r, _)| r)
                .filter(|r| text::negation(&d.text, s, r.0).is_none())
                .filter(|r| text::modality(&d.text, s, *r) == text::Modality::Asserted)
                .collect();
            let Some(first) = occs.first().copied() else { continue };
            let dates = text::dates(&d.text, s);
            let (date, span) = match occs
                .iter()
                .flat_map(|o| dates.iter().map(move |dt| (gap(*o, (dt.start, dt.end)), *o, dt)))
                .min_by_key(|(g, o, dt)| (*g, o.0, dt.start))
            {
                Some((_, o, dt)) => (dt.date, (o.0.min(dt.start), o.1.max(dt.end))),
                None => (d.date, first),
            };
            findings.push(raw(di, span, FindingKind::Engine, rule.clone()));
            if newest.is_none_or(|n| date > n) {
                newest = Some(date);
            }
        }
    }
    let head = format!("Recency rule: within {within} months of receipt.");
    let (status, explanation) = match newest {
        None => (Status::NotFound, format!("{head} No mention found.")),
        Some(d) if d >= cutoff => (Status::Met, format!("{head} Found {d}.")),
        Some(d) => (Status::NotMet, format!("{head} Found {d}, more than {within} months before receipt.")),
    };
    LeafEngine { status, explanation, findings }
}

fn norm_code(c: &str) -> String {
    c.chars().filter(|c| *c != '.').flat_map(char::to_uppercase).collect()
}

fn code(system: CodeSystem, prefixes: &[String], codes: &RequestCodes) -> LeafEngine {
    let (label, pool) = match system {
        CodeSystem::Icd10 => ("ICD-10", &codes.icd10),
        CodeSystem::Cpt => ("CPT/HCPCS", &codes.cpt),
    };
    let head = format!("Code rule: {label} starting with {}.", list(prefixes));
    let found = pool.iter().find(|c| prefixes.iter().any(|p| norm_code(c).starts_with(&norm_code(p))));
    let (status, explanation) = match found {
        Some(c) => (Status::Met, format!("{head} Found {c} on the request.")),
        None if pool.is_empty() => (Status::NotMet, format!("{head} The request has no {label} codes.")),
        None => (Status::NotMet, format!("{head} No match among {}.", pool.join(", "))),
    };
    LeafEngine { status, explanation, findings: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use serde_json::json;

    fn tree(v: serde_json::Value) -> Group {
        serde_json::from_value::<Tree>(v).expect("tree").0
    }

    fn leaf(key: &str, matcher: serde_json::Value) -> serde_json::Value {
        json!({"type": "criterion", "key": key, "text": key, "matcher": matcher})
    }

    fn one(matcher: serde_json::Value) -> Group {
        tree(json!({"type": "group", "key": "root", "rule": "all_of", "n": null, "children": [leaf("c", matcher)]}))
    }

    fn doc(id: i64, date: &str, text: &str) -> Doc {
        Doc { id, date: date.parse().expect("date"), text: text.into() }
    }

    fn run(g: &Group, docs: &[Doc]) -> Evaluation {
        let codes = RequestCodes { cpt: vec!["72148".into()], icd10: vec!["M54.16".into()] };
        evaluate_engine_only(g, &codes, "2026-12-29".parse().expect("date"), docs)
    }

    fn status_of(g: &Group, text: &str) -> (Status, Vec<(FindingKind, String)>) {
        let e = run(g, &[doc(1, "2026-12-21", text)]);
        let c = &e.criteria[0];
        (c.status, c.findings.iter().map(|f| (f.kind, f.quote.clone())).collect())
    }

    fn lumbar() -> Group {
        tree(json!({
            "type": "group", "key": "root", "rule": "all_of", "n": null, "children": [
                leaf("symptoms-6wk", json!({"kind": "duration", "phrases": ["low back pain", "radicular symptoms"], "min": 6, "unit": "weeks"})),
                leaf("pt-6wk", json!({"kind": "duration", "phrases": ["physical therapy", "PT"], "min": 6, "unit": "weeks"})),
                {"type": "group", "key": "indication", "rule": "any_of", "n": null, "children": [
                    leaf("neuro-deficit", json!({"kind": "phrase", "phrases": ["foot drop", "progressive weakness"], "expect": "present"})),
                    leaf("cauda-equina", json!({"kind": "phrase", "phrases": ["bowel or bladder dysfunction", "saddle anesthesia"], "expect": "present"})),
                    leaf("xray-12mo", json!({"kind": "recency", "phrases": ["lumbar x-ray", "radiograph"], "within_months": 12})),
                ]},
                leaf("dx-code", json!({"kind": "code", "system": "icd10", "prefixes": ["M54.1", "M51"]})),
            ]
        }))
    }

    const NOTE: &str = "Chief complaint: low back pain radiating to the left leg.\nHistory: Low back pain with left leg radicular symptoms for 8 weeks. Completed 6 weeks of physical therapy with partial relief. Denies bowel or bladder dysfunction.\nExam: Decreased left ankle reflex. Strength 5/5 in both legs.\nPlan: MRI lumbar spine without contrast.";

    #[test]
    fn contract_example_case_evaluates_as_documented() {
        let g = lumbar();
        let docs = [doc(301, "2026-12-21", NOTE)];
        let e = run(&g, &docs);
        let st: Vec<Status> = e.criteria.iter().map(|c| c.status).collect();
        use Status::*;
        assert_eq!(st, vec![Met, Met, NotFound, NotMet, NotFound, Met]);
        assert_eq!(e.recommendation, Recommendation::MissingInformation);
        assert_eq!(e.counts, Counts { met: 3, not_met: 1, not_found: 2 });
        let sym = &e.criteria[0];
        assert_eq!(sym.explanation, "Duration rule: 6 weeks or more. Found 8 weeks.");
        assert_eq!(sym.findings[0].quote, "radicular symptoms for 8 weeks");
        let cauda = &e.criteria[3];
        assert_eq!(cauda.findings[0].kind, FindingKind::Negated);
        assert_eq!(cauda.findings[0].quote, "Denies bowel or bladder dysfunction");
        assert_eq!(cauda.findings[0].rule, "phrase \"bowel or bladder dysfunction\" (negated by \"denies\")");
        assert_eq!(cauda.explanation, "Phrase rule: bowel or bladder dysfunction. Found only a negated mention.");
        assert_eq!(e.criteria[5].explanation, "Code rule: ICD-10 starting with M54.1 or M51. Found M54.16 on the request.");
        // groups pre-order, root first
        assert_eq!(e.groups.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), vec!["root", "indication"]);
        assert_eq!((e.groups[0].met, e.groups[0].total, e.groups[0].status), (3, 4, NotFound));

        // Reviewer evidence on the deficit flips the any_of group and the recommendation.
        let start = NOTE.find("Decreased left ankle reflex").expect("span");
        let nurse = UserRef { id: 2, name: "J. Alvarez".into(), role: Role::Nurse };
        let ev = [EvidenceIn {
            attachment_id: Some(9001),
            criterion_key: "neuro-deficit".into(),
            document_id: 301,
            start,
            end: start + "Decreased left ankle reflex".len(),
            added_by: Some(nurse.clone()),
        }];
        let codes = RequestCodes { cpt: vec![], icd10: vec!["M54.16".into()] };
        let e2 = evaluate(&Input {
            tree: &g,
            codes: &codes,
            received: "2026-12-29".parse().expect("d"),
            docs: &docs,
            evidence: &ev,
            overrides: &[],
        });
        let nd = &e2.criteria[2];
        assert_eq!((nd.status, nd.source, nd.engine_status), (Met, Source::Reviewer, NotFound));
        assert_eq!(nd.explanation, "Met by reviewer evidence. Engine result: Not found.");
        assert_eq!(nd.findings[0].attachment_id, Some(9001));
        assert_eq!(e2.recommendation, Recommendation::ReadyToApprove);
        assert_eq!(e2.groups[1].met, 1);

        // An override beats evidence and the engine.
        let ov = [OverrideIn {
            criterion_key: "dx-code".into(),
            value: Override {
                status: NotMet,
                reason: "Code is a typo".into(),
                by: nurse,
                at: Utc.with_ymd_and_hms(2026, 12, 30, 15, 0, 0).single().expect("ts"),
            },
        }];
        let e3 = evaluate(&Input {
            tree: &g,
            codes: &codes,
            received: "2026-12-29".parse().expect("d"),
            docs: &docs,
            evidence: &ev,
            overrides: &ov,
        });
        assert_eq!(e3.criteria[5].status, NotMet);
        assert_eq!(e3.criteria[5].engine_status, Met);
        assert!(e3.criteria[5].override_.is_some());
        assert_eq!(e3.recommendation, Recommendation::NeedsPhysicianReview);
    }

    #[test]
    fn phrase_present_absent_and_negation() {
        let present = one(json!({"kind": "phrase", "phrases": ["chest pain"], "expect": "present"}));
        let absent = one(json!({"kind": "phrase", "phrases": ["tobacco use"], "expect": "absent"}));
        assert_eq!(status_of(&present, "Reports exertional chest pain.").0, Status::Met);
        let (s, f) = status_of(&present, "Patient denies chest pain at rest.");
        assert_eq!(s, Status::NotMet);
        assert_eq!(f, vec![(FindingKind::Negated, "denies chest pain".to_string())]);
        assert_eq!(status_of(&present, "Negative for chest pain.").0, Status::NotMet);
        assert_eq!(status_of(&present, "No chest pain today. Chest pain on exertion last week.").0, Status::Met);
        assert_eq!(status_of(&present, "Shortness of breath.").0, Status::NotFound);
        assert_eq!(status_of(&absent, "Denies tobacco use.").0, Status::Met);
        assert_eq!(status_of(&absent, "Current tobacco use, 1 pack per day.").0, Status::NotMet);
        assert_eq!(status_of(&absent, "Married, two children.").0, Status::NotFound);
        // negation does not cross sentences
        assert_eq!(status_of(&present, "No fever. Chest pain with exertion.").0, Status::Met);
    }

    #[test]
    fn number_thresholds_units_and_latest_mention() {
        let bmi = one(json!({"kind": "number", "labels": ["BMI", "body mass index"], "comparator": "gte", "value": 40, "unit": null}));
        assert_eq!(status_of(&bmi, "BMI 42.3 today.").0, Status::Met);
        assert_eq!(status_of(&bmi, "BMI: 40.0").0, Status::Met);
        assert_eq!(status_of(&bmi, "Body mass index of 39.9.").0, Status::NotMet);
        assert_eq!(status_of(&bmi, "Weight 120 kg.").0, Status::NotFound);
        // latest mention wins: later document date first, then last offset
        let e = run(&bmi, &[doc(1, "2026-12-01", "BMI 44."), doc(2, "2026-06-01", "BMI 38.")]);
        assert_eq!(e.criteria[0].status, Status::Met);
        assert_eq!(e.criteria[0].explanation, "Number rule: BMI >= 40. Found 44 (latest mention).");
        assert_eq!(e.criteria[0].findings.len(), 2);
        assert_eq!(status_of(&bmi, "BMI 44 in March. Current BMI 39.").0, Status::NotMet);

        let ahi = one(json!({"kind": "number", "labels": ["AHI"], "comparator": "gte", "value": 15, "unit": "events/hr"}));
        assert_eq!(status_of(&ahi, "AHI 18 events/hr.").0, Status::Met);
        assert_eq!(status_of(&ahi, "AHI of 9.5 events/hr.").0, Status::NotMet);
        assert_eq!(status_of(&ahi, "AHI 18.").0, Status::NotFound, "unit required");
        let lt = one(json!({"kind": "number", "labels": ["BMI"], "comparator": "lt", "value": 40.5, "unit": null}));
        assert_eq!(status_of(&lt, "BMI 40.4").0, Status::Met);
        assert_eq!(status_of(&lt, "BMI 40.5").0, Status::NotMet);
    }

    #[test]
    fn durations_with_words_and_months() {
        let pt = one(json!({"kind": "duration", "phrases": ["physical therapy"], "min": 6, "unit": "weeks"}));
        assert_eq!(status_of(&pt, "Six weeks of physical therapy without relief.").0, Status::Met);
        assert_eq!(status_of(&pt, "Physical therapy for 4 weeks.").0, Status::NotMet);
        assert_eq!(status_of(&pt, "Physical therapy for 2 months.").0, Status::Met);
        assert_eq!(status_of(&pt, "Physical therapy started.").0, Status::NotFound);
        assert_eq!(status_of(&pt, "Pain for 8 weeks. Physical therapy planned.").0, Status::NotFound);
        assert_eq!(status_of(&pt, "No physical therapy in the last 12 weeks.").0, Status::NotFound);
        let diet = one(json!({"kind": "duration", "phrases": ["supervised diet"], "min": 6, "unit": "months"}));
        assert_eq!(status_of(&diet, "Completed a 6-month supervised diet.").0, Status::Met);
        assert_eq!(status_of(&diet, "Supervised diet for twenty-four weeks.").0, Status::NotMet, "168 days < 180");
        let (_, f) = status_of(&diet, "Supervised diet for three months.");
        assert_eq!(f[0].1, "Supervised diet for three months");
    }

    #[test]
    fn recency_uses_sentence_date_or_document_date() {
        let x = one(json!({"kind": "recency", "phrases": ["knee x-ray"], "within_months": 12}));
        assert_eq!(status_of(&x, "Knee x-ray 2026-03-02 shows narrowing.").0, Status::Met);
        assert_eq!(status_of(&x, "Knee x-ray on 11/2024 showed narrowing.").0, Status::NotMet);
        // within 12 calendar months of 2026-12-29 means on or after 2025-12-29
        assert_eq!(status_of(&x, "Knee x-ray 2025-12-29.").0, Status::Met);
        assert_eq!(status_of(&x, "Knee x-ray 2025-12-28.").0, Status::NotMet);
        // no date in the sentence: document date (2026-12-21)
        assert_eq!(status_of(&x, "Knee x-ray shows bone-on-bone change.").0, Status::Met);
        assert_eq!(status_of(&x, "No knee x-ray on file.").0, Status::NotFound);
        let e = run(&x, &[doc(1, "2026-12-21", "Knee x-ray 2023-01-05 was normal. Repeat knee x-ray October 2026: severe narrowing.")]);
        assert_eq!(e.criteria[0].status, Status::Met);
        assert_eq!(e.criteria[0].explanation, "Recency rule: within 12 months of receipt. Found 2026-10-01.");
    }

    #[test]
    fn codes_match_by_prefix_ignoring_dots() {
        let g = one(json!({"kind": "code", "system": "icd10", "prefixes": ["M54.1"]}));
        assert_eq!(run(&g, &[]).criteria[0].status, Status::Met);
        let g = one(json!({"kind": "code", "system": "cpt", "prefixes": ["7215"]}));
        let e = run(&g, &[]);
        assert_eq!(e.criteria[0].status, Status::NotMet);
        assert_eq!(e.criteria[0].explanation, "Code rule: CPT/HCPCS starting with 7215. No match among 72148.");
    }

    #[test]
    fn rollups() {
        use Status::*;
        assert_eq!(rollup(GroupRule::AllOf, None, &[Met, Met]), Met);
        assert_eq!(rollup(GroupRule::AllOf, None, &[Met, NotFound, NotMet]), NotMet);
        assert_eq!(rollup(GroupRule::AllOf, None, &[Met, NotFound]), NotFound);
        assert_eq!(rollup(GroupRule::AnyOf, None, &[NotMet, Met]), Met);
        assert_eq!(rollup(GroupRule::AnyOf, None, &[NotMet, NotMet]), NotMet);
        assert_eq!(rollup(GroupRule::AnyOf, None, &[NotMet, NotFound]), NotFound);
        assert_eq!(rollup(GroupRule::AtLeast, Some(2), &[Met, Met, NotMet]), Met);
        assert_eq!(rollup(GroupRule::AtLeast, Some(2), &[Met, NotMet, NotMet]), NotMet);
        assert_eq!(rollup(GroupRule::AtLeast, Some(2), &[Met, NotFound, NotMet]), NotFound);
        assert_eq!(recommend(Met), Recommendation::ReadyToApprove);
        assert_eq!(recommend(NotMet), Recommendation::NeedsPhysicianReview);
        assert_eq!(recommend(NotFound), Recommendation::MissingInformation);
    }

    #[test]
    fn offsets_are_utf16_with_non_ascii_text() {
        let g = one(json!({"kind": "phrase", "phrases": ["foot drop"], "expect": "present"}));
        let t = "Señora 😀 — café: left foot drop noted.";
        let e = run(&g, &[doc(7, "2026-12-01", t)]);
        let f = &e.criteria[0].findings[0];
        let js: Vec<u16> = t.encode_utf16().collect();
        let expect_start = String::from_utf16(&js[..f.start]).expect("utf16");
        assert!(expect_start.ends_with("left "), "{expect_start}");
        assert_eq!(String::from_utf16(&js[f.start..f.end]).expect("utf16"), "foot drop");
        assert_eq!(f.quote, "foot drop");
        assert!(f.start < t.find("foot drop").expect("pos"), "u16 offset is smaller than the byte offset");

        // reviewer evidence in UTF-16 units round-trips to the same quote
        let s16 = js.len() - "noted.".len();
        let ev = [EvidenceIn { attachment_id: None, criterion_key: "c".into(), document_id: 7, start: s16, end: js.len() - 1, added_by: None }];
        let codes = RequestCodes::default();
        let docs = [doc(7, "2026-12-01", t)];
        let e = evaluate(&Input { tree: &g, codes: &codes, received: "2026-12-29".parse().expect("d"), docs: &docs, evidence: &ev, overrides: &[] });
        let rf = e.criteria[0].findings.iter().find(|f| f.kind == FindingKind::Reviewer).expect("reviewer");
        assert_eq!(rf.quote, "noted");
        assert_eq!((rf.start, rf.end), (s16, js.len() - 1));
    }

    #[test]
    fn unknown_keys_and_bad_spans_are_ignored() {
        let g = one(json!({"kind": "phrase", "phrases": ["x"], "expect": "present"}));
        let docs = [doc(1, "2026-01-01", "abc")];
        let ev = [
            EvidenceIn { attachment_id: None, criterion_key: "gone".into(), document_id: 1, start: 0, end: 1, added_by: None },
            EvidenceIn { attachment_id: None, criterion_key: "c".into(), document_id: 1, start: 2, end: 9, added_by: None },
            EvidenceIn { attachment_id: None, criterion_key: "c".into(), document_id: 99, start: 0, end: 1, added_by: None },
        ];
        let codes = RequestCodes::default();
        let e = evaluate(&Input { tree: &g, codes: &codes, received: "2026-12-29".parse().expect("d"), docs: &docs, evidence: &ev, overrides: &[] });
        assert_eq!(e.criteria[0].status, Status::NotFound);
        assert!(e.criteria[0].findings.is_empty());
    }

    #[test]
    fn evaluation_serializes_to_contract_shape() {
        let e = run(&lumbar(), &[doc(301, "2026-12-21", NOTE)]);
        let v = serde_json::to_value(&e).expect("json");
        assert!(v["criteria"][0]["override"].is_null());
        assert_eq!(v["criteria"][3]["findings"][0]["kind"], "negated");
        assert_eq!(v["groups"][0]["rule"], "all_of");
        assert!(v["groups"][0]["n"].is_null());
        assert_eq!(v["recommendation"], "missing_information");
    }

    // ---- review findings (handoff/review.md, high 1-4, medium 5)

    #[test]
    fn duration_binds_to_its_own_clause() {
        let pt = one(json!({"kind": "duration", "phrases": ["physical therapy"], "min": 6, "unit": "weeks"}));
        let (st, f) = status_of(&pt, "Back pain for 9 months, physical therapy for 2 weeks.");
        assert_eq!(st, Status::NotMet);
        assert_eq!(f, vec![(FindingKind::Engine, "physical therapy for 2 weeks".to_string())]);
        assert_eq!(status_of(&pt, "Back pain for 9 months and physical therapy for 2 weeks.").0, Status::NotMet);
        assert_eq!(status_of(&pt, "Physical therapy for 2 weeks; symptoms for 6 months.").0, Status::NotMet);
        assert_eq!(status_of(&pt, "Completed 8 weeks of physical therapy, back pain for 1 year.").0, Status::Met);
    }

    #[test]
    fn planned_or_not_done_care_does_not_count() {
        let pt = one(json!({"kind": "duration", "phrases": ["physical therapy"], "min": 6, "unit": "weeks"}));
        assert_eq!(status_of(&pt, "Plan: start physical therapy for 6 weeks.").0, Status::NotFound);
        assert_eq!(status_of(&pt, "Physical therapy was not completed in 8 weeks.").0, Status::NotFound);
        assert_eq!(status_of(&pt, "Will schedule physical therapy for 8 weeks.").0, Status::NotFound);
        assert_eq!(status_of(&pt, "Started physical therapy 8 weeks ago.").0, Status::Met);
        let x = one(json!({"kind": "recency", "phrases": ["x-ray"], "within_months": 12}));
        assert_eq!(status_of(&x, "Will order an x-ray.").0, Status::NotFound);
        assert_eq!(status_of(&x, "X-ray not yet performed.").0, Status::NotFound);
        assert_eq!(status_of(&x, "X-ray ordered.").0, Status::NotFound);
        assert_eq!(status_of(&x, "Ordered x-ray showed narrowing.").0, Status::Met);
        let inj = one(json!({"kind": "phrase", "phrases": ["steroid injection"], "expect": "present"}));
        assert_eq!(status_of(&inj, "Consider a steroid injection.").0, Status::NotFound);
        let (st, f) = status_of(&inj, "Steroid injection was not done.");
        assert_eq!(st, Status::NotMet);
        assert_eq!(f, vec![(FindingKind::Negated, "Steroid injection was not done".to_string())]);
        assert_eq!(status_of(&inj, "Steroid injection declined by the member.").0, Status::NotMet);
    }

    #[test]
    fn numbers_skip_dates_and_targets() {
        let bmi = one(json!({"kind": "number", "labels": ["BMI"], "comparator": "gte", "value": 40, "unit": null}));
        let (st, f) = status_of(&bmi, "BMI on 10/14/2026 was 42.");
        assert_eq!(st, Status::Met);
        assert_eq!(f[0].1, "BMI on 10/14/2026 was 42");
        assert_eq!(status_of(&bmi, "BMI on 2026-10-14 was 38.").0, Status::NotMet);
        assert_eq!(status_of(&bmi, "Goal BMI under 40.").0, Status::NotFound);
        assert_eq!(status_of(&bmi, "BMI goal of 45 after surgery.").0, Status::NotFound);
        assert_eq!(status_of(&bmi, "BMI in 2020 was 44.").0, Status::Met);
    }

    #[test]
    fn current_value_beats_historical_value() {
        let bmi = one(json!({"kind": "number", "labels": ["BMI"], "comparator": "gte", "value": 40, "unit": null}));
        let (st, _) = status_of(&bmi, "Current BMI 38. BMI was 44 in 2020.");
        assert_eq!(st, Status::NotMet);
        assert_eq!(status_of(&bmi, "BMI 44 today. Prior BMI 38.").0, Status::Met);
        assert_eq!(status_of(&bmi, "BMI was 46 in 2019. BMI 39.").0, Status::NotMet, "unmarked beats historical");
        let e = run(&bmi, &[doc(1, "2026-12-01", "Current BMI 38. BMI was 44 in 2020.")]);
        assert_eq!(e.criteria[0].explanation, "Number rule: BMI >= 40. Found 38 (latest mention).");
    }

    #[test]
    fn negation_stops_at_clause_boundaries_and_outcomes() {
        let fd = one(json!({"kind": "phrase", "phrases": ["foot drop"], "expect": "present"}));
        assert_eq!(status_of(&fd, "No fever; has foot drop.").0, Status::Met);
        assert_eq!(status_of(&fd, "Denies pain, exam shows foot drop.").0, Status::Met);
        assert_eq!(status_of(&fd, "Denies fever, chills or foot drop.").0, Status::NotMet, "a list stays negated");
        let pt = one(json!({"kind": "duration", "phrases": ["physical therapy"], "min": 6, "unit": "weeks"}));
        assert_eq!(status_of(&pt, "No relief with physical therapy for 8 weeks.").0, Status::Met);
        assert_eq!(status_of(&pt, "No physical therapy in the last 12 weeks.").0, Status::NotFound);
    }
}
