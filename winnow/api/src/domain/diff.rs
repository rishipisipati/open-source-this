//! Word-level diff for the near-dup "Why" (this document vs another, default the pivot).

use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Op {
    pub op: &'static str,
    pub text: String,
}

/// ops: eq + ins concatenated == `this`; eq + del concatenated == `against`.
pub fn word_diff(against: &str, this: &str) -> Vec<Op> {
    let d = TextDiff::from_words(against, this);
    let mut out: Vec<Op> = Vec::new();
    for c in d.iter_all_changes() {
        let op = match c.tag() {
            ChangeTag::Equal => "eq",
            ChangeTag::Insert => "ins",
            ChangeTag::Delete => "del",
        };
        match out.last_mut() {
            Some(last) if last.op == op => last.text.push_str(c.value()),
            _ => out.push(Op {
                op,
                text: c.value().to_string(),
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconstructs_both_sides() {
        let a = "ship forty pallets by Friday";
        let b = "ship forty two pallets by Monday";
        let ops = word_diff(a, b);
        let mine: String = ops
            .iter()
            .filter(|o| o.op != "del")
            .map(|o| o.text.as_str())
            .collect();
        let theirs: String = ops
            .iter()
            .filter(|o| o.op != "ins")
            .map(|o| o.text.as_str())
            .collect();
        assert_eq!(mine, b);
        assert_eq!(theirs, a);
        assert!(ops.iter().any(|o| o.op == "ins" && o.text.contains("two")));
        assert!(ops
            .iter()
            .any(|o| o.op == "del" && o.text.contains("Friday")));
    }
}
