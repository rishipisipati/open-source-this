//! Privilege rules. Suggestions only: each hit records which rule fired, the configured entry and
//! the text as written. A person codes the document.

use crate::domain::normalize::domain_of;

#[derive(Debug, Clone)]
pub struct Rules {
    pub counsel_domains: Vec<String>,
    pub counsel_addresses: Vec<String>,
    pub phrases: Vec<String>,
    /// Internal domain: the participant rule fires for in-house counsel with internal-only participants.
    pub internal_domain: String,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            counsel_domains: vec!["pellmaw-law.example".into()],
            counsel_addresses: vec![
                "legal@coldwater.example".into(),
                "marta.okafor@coldwater.example".into(),
            ],
            phrases: [
                "privileged & confidential",
                "privileged and confidential",
                "attorney-client",
                "attorney client privilege",
                "attorney work product",
                "legal advice",
                "at the direction of counsel",
            ]
            .map(String::from)
            .to_vec(),
            internal_domain: "coldwater.example".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// counsel_domain | counsel_address | phrase | participant
    pub rule: &'static str,
    pub rule_detail: String,
    /// from | to | cc | bcc | subject | body
    pub field: &'static str,
    pub evidence: String,
    /// UTF-16 offsets into the field (subject/body hits).
    pub start: Option<i32>,
    pub end: Option<i32>,
    /// 1-based body line.
    pub line: Option<i32>,
}

pub struct PrivInput<'a> {
    pub from: Option<&'a str>,
    pub to: &'a [String],
    pub cc: &'a [String],
    pub bcc: &'a [String],
    pub subject: &'a str,
    pub body: &'a str,
}

fn find_ci(hay: &str, needle: &str) -> Vec<usize> {
    // ASCII case-insensitive search returning byte offsets (needles are ASCII).
    let h = hay.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return Vec::new();
    }
    (0..=h.len() - n.len())
        .filter(|&i| {
            h[i..i + n.len()].eq_ignore_ascii_case(n)
                && hay.is_char_boundary(i)
                && hay.is_char_boundary(i + n.len())
        })
        .collect()
}

pub fn evaluate(r: &Rules, m: &PrivInput) -> Vec<Hit> {
    let mut hits = Vec::new();
    let fields: [(&'static str, Vec<&str>); 4] = [
        ("from", m.from.into_iter().collect()),
        ("to", m.to.iter().map(String::as_str).collect()),
        ("cc", m.cc.iter().map(String::as_str).collect()),
        ("bcc", m.bcc.iter().map(String::as_str).collect()),
    ];
    let mut all: Vec<String> = Vec::new();
    for (field, addrs) in &fields {
        for a in addrs {
            let a = a.to_lowercase();
            if let Some(entry) = r.counsel_addresses.iter().find(|c| **c == a) {
                hits.push(Hit {
                    rule: "counsel_address",
                    rule_detail: entry.clone(),
                    field,
                    evidence: a.clone(),
                    start: None,
                    end: None,
                    line: None,
                });
            } else if let Some(d) =
                domain_of(&a).and_then(|d| r.counsel_domains.iter().find(|c| c.as_str() == d))
            {
                hits.push(Hit {
                    rule: "counsel_domain",
                    rule_detail: d.clone(),
                    field,
                    evidence: a.clone(),
                    start: None,
                    end: None,
                    line: None,
                });
            }
            all.push(a);
        }
    }
    let has_inhouse = all.iter().any(|a| r.counsel_addresses.contains(a));
    let internal_only = !all.is_empty()
        && all
            .iter()
            .all(|a| domain_of(a) == Some(r.internal_domain.as_str()));
    if has_inhouse && internal_only {
        hits.push(Hit {
            rule: "participant",
            rule_detail: format!(
                "in-house counsel with only {} participants",
                r.internal_domain
            ),
            field: "from",
            evidence: m.from.unwrap_or_default().to_lowercase(),
            start: None,
            end: None,
            line: None,
        });
    }
    for (field, text) in [("subject", m.subject), ("body", m.body)] {
        for p in &r.phrases {
            for b in find_ci(text, p) {
                let (s, e) = crate::domain::byte_ranges_to_utf16(text, &[(b, b + p.len())])[0];
                let line = (field == "body").then(|| text[..b].matches('\n').count() as i32 + 1);
                hits.push(Hit {
                    rule: "phrase",
                    rule_detail: p.clone(),
                    field,
                    evidence: text[b..b + p.len()].to_string(),
                    start: Some(s as i32),
                    end: Some(e as i32),
                    line,
                });
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_fire_with_evidence() {
        let r = Rules::default();
        let to = vec!["j.reyes@pellmaw-law.example".to_string()];
        let body = "Hello,\nPRIVILEGED & CONFIDENTIAL — please review.";
        let hits = evaluate(
            &r,
            &PrivInput {
                from: Some("a.b@coldwater.example"),
                to: &to,
                cc: &[],
                bcc: &[],
                subject: "Penalty clause",
                body,
            },
        );
        assert_eq!(hits.len(), 2);
        assert_eq!(
            (hits[0].rule, hits[0].field, hits[0].rule_detail.as_str()),
            ("counsel_domain", "to", "pellmaw-law.example")
        );
        let p = &hits[1];
        assert_eq!(
            (p.rule, p.field, p.line, p.evidence.as_str()),
            ("phrase", "body", Some(2), "PRIVILEGED & CONFIDENTIAL")
        );
        assert_eq!((p.start, p.end), (Some(7), Some(32)));
    }

    #[test]
    fn participant_rule_and_misses() {
        let r = Rules::default();
        let to = vec!["marta.okafor@coldwater.example".to_string()];
        let hits = evaluate(
            &r,
            &PrivInput {
                from: Some("x@coldwater.example"),
                to: &to,
                cc: &[],
                bcc: &[],
                subject: "",
                body: "Can we talk about the contract?",
            },
        );
        let rules: Vec<&str> = hits.iter().map(|h| h.rule).collect();
        assert_eq!(rules, vec!["counsel_address", "participant"]);
        // "legal" in an unrelated sense is not a phrase hit.
        let none = evaluate(
            &r,
            &PrivInput {
                from: Some("x@coldwater.example"),
                to: &[],
                cc: &[],
                bcc: &[],
                subject: "Legal pad order",
                body: "Is the trailer street legal?",
            },
        );
        assert!(none.is_empty());
    }
}
