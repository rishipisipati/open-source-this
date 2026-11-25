//! Threading (Message-ID / In-Reply-To / References, else subject + participants within 30 days)
//! and inclusive detection. Input: unique (primary) messages; output per message.

use std::collections::{BTreeSet, HashMap};

/// 30 days in seconds: the subject-fallback window.
pub const FALLBACK_WINDOW_SECS: i64 = 30 * 24 * 3600;

#[derive(Debug, Clone)]
pub struct ThreadInput {
    pub doc_id: i64,
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub subject_norm: String,
    /// Lowercased from/to/cc addresses.
    pub participants: BTreeSet<String>,
    /// Unix seconds (0 when unknown).
    pub sent_at: i64,
    /// Normalized body text.
    pub body: String,
    /// Attachment hashes carried by this message.
    pub attachments: Vec<[u8; 32]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Root,
    InReplyTo,
    References,
    SubjectFallback,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Root => "root",
            Reason::InReplyTo => "in_reply_to",
            Reason::References => "references",
            Reason::SubjectFallback => "subject_fallback",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadOut {
    pub doc_id: i64,
    /// Index of the thread in `Threading::threads`; None for a singleton (not part of a thread).
    pub thread: Option<usize>,
    pub parent: Option<i64>,
    pub reason: Reason,
    pub position: i32,
    pub depth: i16,
    pub inclusive: bool,
    pub inclusive_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadSummary {
    /// headers | subject_fallback | mixed
    pub method: &'static str,
    pub subject_norm: String,
    pub root_message_id: Option<String>,
    pub message_count: i32,
    pub inclusive_count: i32,
}

#[derive(Debug, Default)]
pub struct Threading {
    pub messages: Vec<ThreadOut>,
    pub threads: Vec<ThreadSummary>,
}

fn find(p: &mut [usize], mut x: usize) -> usize {
    while p[x] != x {
        p[x] = p[p[x]];
        x = p[x];
    }
    x
}

/// Thread a set of unique messages. Deterministic for a given input order.
pub fn thread(msgs: &[ThreadInput]) -> Threading {
    let n = msgs.len();
    let by_mid: HashMap<&str, usize> = msgs
        .iter()
        .enumerate()
        .filter_map(|(i, m)| m.message_id.as_deref().map(|id| (id, i)))
        .collect();
    let mut parent: Vec<Option<(usize, Reason)>> = vec![None; n];
    for (i, m) in msgs.iter().enumerate() {
        if let Some(p) = m
            .in_reply_to
            .as_deref()
            .and_then(|r| by_mid.get(r))
            .filter(|&&p| p != i)
        {
            parent[i] = Some((*p, Reason::InReplyTo));
        } else if let Some(p) = m
            .references
            .iter()
            .rev()
            .filter_map(|r| by_mid.get(r.as_str()))
            .find(|&&p| p != i)
        {
            parent[i] = Some((*p, Reason::References));
        }
    }
    // Subject fallback for messages without usable headers: latest earlier message with the same
    // subject, a shared participant, within 30 days.
    let mut by_subject: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, m) in msgs.iter().enumerate() {
        if !m.subject_norm.is_empty() {
            by_subject
                .entry(m.subject_norm.as_str())
                .or_default()
                .push(i);
        }
    }
    for (i, m) in msgs.iter().enumerate() {
        let headerless =
            m.message_id.is_none() || m.in_reply_to.is_some() || !m.references.is_empty();
        if parent[i].is_some() || !headerless || m.subject_norm.is_empty() {
            continue;
        }
        let best = by_subject[m.subject_norm.as_str()]
            .iter()
            .copied()
            .filter(|&j| j != i)
            .filter(|&j| {
                let o = &msgs[j];
                (o.sent_at, j) < (m.sent_at, i)
                    && m.sent_at - o.sent_at <= FALLBACK_WINDOW_SECS
                    && o.participants
                        .intersection(&m.participants)
                        .next()
                        .is_some()
            })
            .max_by_key(|&j| (msgs[j].sent_at, j));
        if let Some(j) = best {
            parent[i] = Some((j, Reason::SubjectFallback));
        }
    }
    // Break any cycles (malformed headers): a link that closes a cycle is dropped.
    for i in 0..n {
        let mut seen = vec![i];
        let mut cur = i;
        while let Some((p, _)) = parent[cur] {
            if seen.contains(&p) {
                parent[cur] = None;
                break;
            }
            seen.push(p);
            cur = p;
        }
    }
    let mut uf: Vec<usize> = (0..n).collect();
    for (i, link) in parent.iter().enumerate() {
        if let Some((p, _)) = *link {
            let (a, b) = (find(&mut uf, i), find(&mut uf, p));
            if a != b {
                uf[a.max(b)] = a.min(b);
            }
        }
    }
    let mut comps: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let r = find(&mut uf, i);
        comps.entry(r).or_default().push(i);
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, link) in parent.iter().enumerate() {
        if let Some((p, _)) = *link {
            children[p].push(i);
        }
    }
    for c in &mut children {
        c.sort_by_key(|&j| (msgs[j].sent_at, j));
    }
    let mut out: Vec<ThreadOut> = msgs
        .iter()
        .enumerate()
        .map(|(i, m)| ThreadOut {
            doc_id: m.doc_id,
            thread: None,
            parent: parent[i].map(|(p, _)| msgs[p].doc_id),
            reason: parent[i].map_or(Reason::Root, |(_, r)| r),
            position: 0,
            depth: 0,
            inclusive: true,
            inclusive_reason: Some("not part of a thread".into()),
        })
        .collect();
    let mut keys: Vec<usize> = comps.keys().copied().collect();
    keys.sort_unstable();
    let mut threads = Vec::new();
    let flat: Vec<String> = msgs
        .iter()
        .map(|m| crate::domain::normalize::unquoted_flat(&m.body))
        .collect();
    for k in keys {
        let members = &comps[&k];
        if members.len() < 2 {
            continue;
        }
        let tix = threads.len();
        let mut roots: Vec<usize> = members
            .iter()
            .copied()
            .filter(|&i| parent[i].is_none())
            .collect();
        roots.sort_by_key(|&j| (msgs[j].sent_at, j));
        // Pre-order walk.
        let mut pos = 0;
        let mut stack: Vec<(usize, i16)> = roots.iter().rev().map(|&r| (r, 0)).collect();
        let mut order = Vec::new();
        while let Some((i, d)) = stack.pop() {
            out[i].thread = Some(tix);
            out[i].position = pos;
            out[i].depth = d;
            pos += 1;
            order.push(i);
            for &c in children[i].iter().rev() {
                stack.push((c, d + 1));
            }
        }
        // Inclusive: no descendant contains all of its text, or it carries an attachment that no
        // containing descendant carries.
        let mut inclusive_count = 0;
        for &i in &order {
            let mut desc = Vec::new();
            let mut st = children[i].clone();
            while let Some(c) = st.pop() {
                desc.push(c);
                st.extend(children[c].iter().copied());
            }
            desc.sort_unstable();
            let container = desc
                .iter()
                .copied()
                .find(|&c| !flat[i].is_empty() && flat[c].contains(flat[i].as_str()));
            let (inc, why) = match container {
                None => {
                    let d = out[i].depth;
                    let why = if d == 0 {
                        "no later message quotes its full text".to_string()
                    } else {
                        format!(
                            "contains all {d} earlier message{} in its branch",
                            if d == 1 { "" } else { "s" }
                        )
                    };
                    (true, why)
                }
                Some(c) => {
                    let unique = msgs[i]
                        .attachments
                        .iter()
                        .any(|a| !msgs[c].attachments.contains(a));
                    if unique {
                        (
                            true,
                            "has an attachment no later message carries".to_string(),
                        )
                    } else {
                        (
                            false,
                            format!("full text is quoted by document {}", msgs[c].doc_id),
                        )
                    }
                }
            };
            out[i].inclusive = inc;
            out[i].inclusive_reason = Some(why);
            if inc {
                inclusive_count += 1;
            }
        }
        let links: BTreeSet<bool> = members
            .iter()
            .filter_map(|&i| parent[i].map(|(_, r)| r == Reason::SubjectFallback))
            .collect();
        let method = match (links.contains(&false), links.contains(&true)) {
            (true, true) => "mixed",
            (false, true) => "subject_fallback",
            _ => "headers",
        };
        let root = roots[0];
        threads.push(ThreadSummary {
            method,
            subject_norm: msgs[root].subject_norm.clone(),
            root_message_id: msgs[root].message_id.clone(),
            message_count: members.len() as i32,
            inclusive_count,
        });
    }
    Threading {
        messages: out,
        threads,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(
        id: i64,
        mid: Option<&str>,
        irt: Option<&str>,
        subj: &str,
        who: &[&str],
        t: i64,
        body: &str,
    ) -> ThreadInput {
        ThreadInput {
            doc_id: id,
            message_id: mid.map(String::from),
            in_reply_to: irt.map(String::from),
            references: vec![],
            subject_norm: subj.into(),
            participants: who.iter().map(|s| s.to_string()).collect(),
            sent_at: t,
            body: body.into(),
            attachments: vec![],
        }
    }

    #[test]
    fn header_chain_and_inclusive() {
        let a = m(
            1,
            Some("<a>"),
            None,
            "rates",
            &["x@c.example"],
            10,
            "First text here",
        );
        let b = m(
            2,
            Some("<b>"),
            Some("<a>"),
            "rates",
            &["x@c.example"],
            20,
            "Reply two\n> First text here",
        );
        let c = m(
            3,
            Some("<c>"),
            Some("<b>"),
            "rates",
            &["x@c.example"],
            30,
            "Three\n> Reply two\n> > First text here",
        );
        let lone = m(4, Some("<d>"), None, "other", &["y@c.example"], 5, "solo");
        let t = thread(&[a, b, c, lone]);
        assert_eq!(t.threads.len(), 1);
        assert_eq!(t.threads[0].method, "headers");
        assert_eq!(t.threads[0].message_count, 3);
        assert_eq!(t.threads[0].inclusive_count, 1);
        let o = &t.messages;
        assert_eq!(
            (o[1].parent, o[1].reason, o[1].depth, o[1].position),
            (Some(1), Reason::InReplyTo, 1, 1)
        );
        assert!(!o[0].inclusive && !o[1].inclusive && o[2].inclusive);
        assert_eq!(
            o[0].inclusive_reason.as_deref(),
            Some("full text is quoted by document 2")
        );
        assert_eq!(
            o[2].inclusive_reason.as_deref(),
            Some("contains all 2 earlier messages in its branch")
        );
        assert_eq!(o[3].thread, None);
    }

    #[test]
    fn subject_fallback_needs_participant_and_window() {
        let a = m(
            1,
            None,
            None,
            "invoice 88",
            &["p@c.example", "q@c.example"],
            0,
            "Original",
        );
        let b = m(
            2,
            None,
            None,
            "invoice 88",
            &["q@c.example"],
            3600,
            "Reply\n> Original",
        );
        let stranger = m(
            3,
            None,
            None,
            "invoice 88",
            &["z@other.example"],
            7200,
            "Unrelated",
        );
        let late = m(
            4,
            None,
            None,
            "invoice 88",
            &["p@c.example"],
            40 * 24 * 3600,
            "Much later",
        );
        let t = thread(&[a, b, stranger, late]);
        assert_eq!(t.threads.len(), 1);
        assert_eq!(t.threads[0].method, "subject_fallback");
        assert_eq!(t.messages[1].reason, Reason::SubjectFallback);
        assert_eq!(t.messages[2].thread, None);
        assert_eq!(t.messages[3].thread, None);
    }

    #[test]
    fn unique_attachment_keeps_message_inclusive() {
        let mut a = m(1, Some("<a>"), None, "s", &["x@c.example"], 0, "Base");
        a.attachments = vec![[7u8; 32]];
        let b = m(
            2,
            Some("<b>"),
            Some("<a>"),
            "s",
            &["x@c.example"],
            5,
            "More\n> Base",
        );
        let t = thread(&[a, b]);
        assert!(t.messages[0].inclusive);
        assert_eq!(
            t.messages[0].inclusive_reason.as_deref(),
            Some("has an attachment no later message carries")
        );
    }

    #[test]
    fn references_used_when_in_reply_to_missing_and_cycles_broken() {
        let a = m(1, Some("<a>"), Some("<b>"), "s", &["x@c.example"], 0, "A");
        let mut b = m(2, Some("<b>"), Some("<a>"), "s", &["x@c.example"], 5, "B");
        b.references = vec!["<a>".into()];
        let mut c = m(3, Some("<c>"), None, "s", &["x@c.example"], 9, "C");
        c.references = vec!["<a>".into(), "<zz>".into()];
        let t = thread(&[a, b, c]);
        assert_eq!(t.threads.len(), 1);
        assert_eq!(t.messages[2].reason, Reason::References);
        assert_eq!(t.messages.iter().filter(|o| o.parent.is_none()).count(), 1);
    }
}
