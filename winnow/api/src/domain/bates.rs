//! Bates numbering, production arithmetic, privilege-log lines and CSV (RFC 4180 + formula guard).

pub const MAX_BATES: i64 = 999_999;

pub fn valid_prefix(p: &str) -> bool {
    (2..=10).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_uppercase())
}

pub fn bates(prefix: &str, n: i64) -> String {
    format!("{prefix}{n:06}")
}

/// One family to produce: parent first, then attachments by index (already ordered).
#[derive(Debug, Clone)]
pub struct FamilyDocs {
    pub doc_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Numbered {
    pub doc_id: i64,
    pub number: i64,
    pub bates: String,
    pub family_begin: String,
    pub family_end: String,
}

/// Number families in the given order. Err when the range would pass 999999.
pub fn number(prefix: &str, start: i64, families: &[FamilyDocs]) -> Result<Vec<Numbered>, String> {
    let total: i64 = families.iter().map(|f| f.doc_ids.len() as i64).sum();
    if total > 0 && start + total - 1 > MAX_BATES {
        return Err(format!(
            "range {}..{} exceeds {MAX_BATES}",
            start,
            start + total - 1
        ));
    }
    let mut out = Vec::with_capacity(total as usize);
    let mut n = start;
    for f in families {
        let (b, e) = (
            bates(prefix, n),
            bates(prefix, n + f.doc_ids.len() as i64 - 1),
        );
        for &d in &f.doc_ids {
            out.push(Numbered {
                doc_id: d,
                number: n,
                bates: bates(prefix, n),
                family_begin: b.clone(),
                family_end: e.clone(),
            });
            n += 1;
        }
    }
    Ok(out)
}

/// Bates ranges [a1,a2] and [b1,b2] overlap.
pub fn overlaps(a: (i64, i64), b: (i64, i64)) -> bool {
    a.0 <= b.1 && b.0 <= a.1
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Line {
    pub op: &'static str,
    pub label: &'static str,
    pub value: i64,
    pub explanation: String,
}

/// responsive − privileged + family − duplicates = to produce.
pub fn arithmetic(responsive: i64, privileged: i64, family: i64, dups: i64) -> (i64, Vec<Line>) {
    let total = responsive - privileged + family - dups;
    let lines = vec![
        Line {
            op: "",
            label: "Responsive in source",
            value: responsive,
            explanation: "Reviewable documents in the source coded responsive.".into(),
        },
        Line {
            op: "\u{2212}",
            label: "Privileged (withheld)",
            value: privileged,
            explanation: "Coded privileged: withheld and listed in privilege_log.csv.".into(),
        },
        Line {
            op: "+",
            label: "Family members",
            value: family,
            explanation: "Non-privileged parents and attachments of the produced documents.".into(),
        },
        Line {
            op: "\u{2212}",
            label: "Duplicates",
            value: dups,
            explanation: "Family members that are exact copies of a document already produced."
                .into(),
        },
        Line {
            op: "=",
            label: "To produce",
            value: total,
            explanation: format!(
                "{responsive} \u{2212} {privileged} + {family} \u{2212} {dups} = {total}"
            ),
        },
    ];
    (total, lines)
}

pub fn default_description(basis: &str) -> &'static str {
    match basis {
        "work_product" => {
            "Document prepared in anticipation of litigation at the direction of counsel."
        }
        _ => "Confidential communication with counsel for the purpose of obtaining legal advice.",
    }
}

/// One CSV cell: formula-injection guard (`= + - @` prefixed with `'`), then RFC 4180 quoting.
pub fn csv_cell(s: &str) -> String {
    let guarded = if s.starts_with(['=', '+', '-', '@']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

pub fn csv_row(cells: &[&str]) -> String {
    let mut s = cells
        .iter()
        .map(|c| csv_cell(c))
        .collect::<Vec<_>>()
        .join(",");
    s.push_str("\r\n");
    s
}

/// "Name <addr>" or the bare address.
pub fn display_addr(name: Option<&str>, addr: &str) -> String {
    match name.filter(|n| !n.is_empty()) {
        Some(n) => format!("{n} <{addr}>"),
        None => addr.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_and_family_ranges() {
        let fams = vec![
            FamilyDocs {
                doc_ids: vec![10, 11, 12],
            },
            FamilyDocs { doc_ids: vec![20] },
        ];
        let n = number("WIN", 1, &fams).unwrap();
        assert_eq!(n[0].bates, "WIN000001");
        assert_eq!(
            (n[2].family_begin.as_str(), n[2].family_end.as_str()),
            ("WIN000001", "WIN000003")
        );
        assert_eq!(
            (n[3].bates.as_str(), n[3].family_begin.as_str()),
            ("WIN000004", "WIN000004")
        );
        assert!(number("WIN", 999_999, &fams).is_err());
        assert!(
            valid_prefix("WIN")
                && !valid_prefix("W")
                && !valid_prefix("win")
                && !valid_prefix("ABCDEFGHIJK")
        );
        assert!(overlaps((1, 10), (10, 20)) && !overlaps((1, 9), (10, 20)));
    }

    #[test]
    fn arithmetic_and_csv() {
        let (t, lines) = arithmetic(100, 7, 30, 4);
        assert_eq!(t, 119);
        assert_eq!(lines[4].explanation, "100 \u{2212} 7 + 30 \u{2212} 4 = 119");
        assert_eq!(csv_cell("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(csv_cell("a,\"b\""), "\"a,\"\"b\"\"\"");
        assert_eq!(csv_row(&["x", "-1"]), "x,'-1\r\n");
        assert_eq!(
            display_addr(Some("Ann Lee"), "a@x.example"),
            "Ann Lee <a@x.example>"
        );
    }
}
