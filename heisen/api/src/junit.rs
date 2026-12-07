//! Streaming JUnit XML parser (quick-xml, no DOM).
//!
//! Understands the common dialects: classic JUnit/Ant, Jest (`jest-junit`), pytest,
//! Playwright and cargo2junit. `<failure>` and `<error>` are failures, `<skipped>` is a skip,
//! `time` is seconds. The suite is the testcase `classname`, else the enclosing
//! `<testsuite name>`. Entity expansion beyond the XML built-ins is rejected by quick-xml,
//! so there is no XXE or billion-laughs surface.

use quick_xml::events::attributes::Attributes;
use quick_xml::events::Event;
use quick_xml::Reader;

use crate::util::truncate;

pub const MAX_MESSAGE_BYTES: usize = 4096;
pub const MAX_STACK_LINES: usize = 20;
const MAX_NAME_BYTES: usize = 1024;
const MAX_BODY_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseOutcome {
    Pass,
    Fail,
    Skip,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestCase {
    pub suite: String,
    pub name: String,
    pub outcome: CaseOutcome,
    pub duration_ms: i32,
    /// Failure message (<= 4 KB) and the first 20 stack lines.
    pub failure: Option<(String, String)>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub cases: Vec<TestCase>,
    /// Sum of top-level `<testsuite time>` in ms (fallback CI duration).
    pub suites_time_ms: i64,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum JunitError {
    #[error("Malformed JUnit XML: {0}")]
    Malformed(String),
    #[error("The report contains no <testcase> elements.")]
    Empty,
}

fn attr(attrs: Attributes<'_>, name: &[u8]) -> Option<String> {
    attrs
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

fn seconds_to_ms(raw: Option<String>) -> i64 {
    raw.and_then(|t| t.trim().replace(',', "").parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| (s * 1000.0).round().min(i32::MAX as f64) as i64)
        .unwrap_or(0)
}

fn clean_name(s: &str) -> String {
    truncate(s.trim(), MAX_NAME_BYTES).to_string()
}

/// Playwright puts only `file:line:col title` in `message`; the error is in the body.
/// Returns the first body line that names an error, else the first non-header line.
fn playwright_error(test_name: &str, message: &str, body: &str) -> Option<String> {
    let title = test_name.rsplit(" › ").next().unwrap_or(test_name).trim();
    if title.is_empty() || !message.trim_end().ends_with(title) {
        return None;
    }
    let lines: Vec<&str> = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .iter()
        .find(|l| l.contains("Error") || l.starts_with("expect("))
        .or_else(|| lines.iter().find(|l| !l.starts_with('[')))
        .map(|l| (*l).to_string())
}

/// Split a failure into (message, stack). Without a `message` attribute the first body line
/// is the message (Jest, cargo2junit).
fn split_failure(test_name: &str, message: Option<String>, body: &str) -> (String, String) {
    let body = body.trim_matches(['\n', '\r']);
    let message = message.map(|m| playwright_error(test_name, &m, body).unwrap_or(m));
    let (message, stack_src) = match message.filter(|m| !m.trim().is_empty()) {
        Some(m) => (m, body),
        None => {
            let mut lines = body.lines();
            let first = lines.next().unwrap_or("").trim().to_string();
            let rest_start = body.find('\n').map_or(body.len(), |i| i + 1);
            (
                if first.is_empty() {
                    "(no message)".to_string()
                } else {
                    first
                },
                &body[rest_start..],
            )
        }
    };
    let stack: Vec<&str> = stack_src
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(MAX_STACK_LINES)
        .collect();
    (
        truncate(message.trim(), MAX_MESSAGE_BYTES).to_string(),
        stack.join("\n"),
    )
}

struct OpenCase {
    suite: String,
    name: String,
    duration_ms: i64,
    outcome: CaseOutcome,
    message: Option<String>,
    body: String,
    in_failure: bool,
    has_failure_body: bool,
}

impl OpenCase {
    fn finish(self) -> TestCase {
        let failure = (self.outcome == CaseOutcome::Fail)
            .then(|| split_failure(&self.name, self.message, &self.body));
        TestCase {
            suite: self.suite,
            name: self.name,
            outcome: self.outcome,
            duration_ms: i32::try_from(self.duration_ms).unwrap_or(i32::MAX),
            failure,
        }
    }
}

/// Parse a JUnit XML document.
pub fn parse(xml: &[u8]) -> Result<Report, JunitError> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    let mut report = Report::default();
    let mut suites: Vec<String> = Vec::new();
    let mut case: Option<OpenCase> = None;

    loop {
        let event = reader.read_event_into(&mut buf).map_err(|e| {
            JunitError::Malformed(format!("{e} at byte {}", reader.buffer_position()))
        })?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(event, Event::Empty(_));
                match e.local_name().as_ref() {
                    b"testsuite" => {
                        if suites.is_empty() {
                            report.suites_time_ms += seconds_to_ms(attr(e.attributes(), b"time"));
                        }
                        if !empty {
                            suites.push(attr(e.attributes(), b"name").unwrap_or_default());
                        }
                    }
                    b"testcase" => {
                        let classname =
                            attr(e.attributes(), b"classname").filter(|c| !c.trim().is_empty());
                        let suite = classname
                            .or_else(|| suites.last().cloned().filter(|s| !s.trim().is_empty()))
                            .unwrap_or_else(|| "(root)".to_string());
                        let open = OpenCase {
                            suite: clean_name(&suite),
                            name: clean_name(&attr(e.attributes(), b"name").unwrap_or_default()),
                            duration_ms: seconds_to_ms(attr(e.attributes(), b"time")),
                            outcome: CaseOutcome::Pass,
                            message: None,
                            body: String::new(),
                            in_failure: false,
                            has_failure_body: false,
                        };
                        if empty {
                            report.cases.push(open.finish());
                        } else {
                            case = Some(open);
                        }
                    }
                    b"failure" | b"error" => {
                        if let Some(c) = case.as_mut() {
                            // Keep the first failure's message; later ones append to the body.
                            if c.outcome != CaseOutcome::Fail {
                                c.message = attr(e.attributes(), b"message");
                            }
                            c.outcome = CaseOutcome::Fail;
                            c.in_failure = !empty && !c.has_failure_body;
                        }
                    }
                    b"skipped" => {
                        if let Some(c) = case.as_mut() {
                            if c.outcome == CaseOutcome::Pass {
                                c.outcome = CaseOutcome::Skip;
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(ref t) => {
                if let Some(c) = case.as_mut().filter(|c| c.in_failure) {
                    let text = t
                        .unescape()
                        .map_err(|e| JunitError::Malformed(e.to_string()))?;
                    if c.body.len() < MAX_BODY_BYTES {
                        c.body.push_str(&text);
                    }
                }
            }
            Event::CData(ref t) => {
                if let Some(c) = case.as_mut().filter(|c| c.in_failure) {
                    if c.body.len() < MAX_BODY_BYTES {
                        c.body.push_str(&String::from_utf8_lossy(t.as_ref()));
                    }
                }
            }
            Event::End(ref e) => match e.local_name().as_ref() {
                b"testsuite" => {
                    suites.pop();
                }
                b"testcase" => {
                    if let Some(c) = case.take() {
                        report.cases.push(c.finish());
                    }
                }
                b"failure" | b"error" => {
                    if let Some(c) = case.as_mut() {
                        if c.in_failure {
                            c.has_failure_body = true;
                        }
                        c.in_failure = false;
                    }
                }
                _ => {}
            },
            Event::Eof => {
                if case.is_some() || !suites.is_empty() {
                    return Err(JunitError::Malformed(
                        "document ends inside an open element".to_string(),
                    ));
                }
                break;
            }
            _ => {}
        }
        buf.clear();
    }
    if report.cases.is_empty() {
        return Err(JunitError::Empty);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_junit_with_failure_error_skip() {
        let xml = br#"<?xml version="1.0"?>
        <testsuites><testsuite name="calc" time="1.5">
          <testcase classname="calc.AddTest" name="adds" time="0.010"/>
          <testcase classname="calc.AddTest" name="overflows" time="0.2">
            <failure message="expected 3 but was 4" type="AssertionError">at calc.AddTest.overflows(AddTest.java:42)
at sun.reflect.Native</failure>
          </testcase>
          <testcase classname="calc.AddTest" name="io"><error message="boom"/></testcase>
          <testcase classname="calc.AddTest" name="later"><skipped/></testcase>
        </testsuite></testsuites>"#;
        let r = parse(xml).unwrap();
        assert_eq!(r.cases.len(), 4);
        assert_eq!(r.suites_time_ms, 1500);
        assert_eq!(r.cases[0].outcome, CaseOutcome::Pass);
        assert_eq!(r.cases[0].duration_ms, 10);
        assert_eq!(r.cases[1].outcome, CaseOutcome::Fail);
        let (msg, stack) = r.cases[1].failure.clone().unwrap();
        assert_eq!(msg, "expected 3 but was 4");
        assert!(stack.starts_with("at calc.AddTest.overflows"));
        assert_eq!(r.cases[2].outcome, CaseOutcome::Fail);
        assert_eq!(r.cases[3].outcome, CaseOutcome::Skip);
    }

    #[test]
    fn jest_body_without_message_attribute() {
        let xml = br#"<testsuites name="jest tests"><testsuite name="cart"><testcase classname="cart totals" name="cart totals sums" time="0.003"><failure>Error: expect(received).toBe(expected)

Expected: 3
    at Object.&lt;anonymous&gt; (src/cart.test.ts:10:5)</failure></testcase></testsuite></testsuites>"#;
        let r = parse(xml).unwrap();
        let (msg, stack) = r.cases[0].failure.clone().unwrap();
        assert_eq!(msg, "Error: expect(received).toBe(expected)");
        assert!(stack.contains("at Object.<anonymous> (src/cart.test.ts:10:5)"));
    }

    #[test]
    fn playwright_report_uses_the_error_line() {
        let r = parse(include_bytes!("../tests/fixtures/playwright-junit.xml")).unwrap();
        assert_eq!(r.cases.len(), 5);
        assert_eq!(r.suites_time_ms, 9_811 + 4_404);
        let failed = &r.cases[0];
        assert_eq!(failed.suite, "checkout/coupon.spec.ts");
        assert_eq!(failed.duration_ms, 5_003);
        let (msg, stack) = failed.failure.clone().unwrap();
        assert_eq!(
            msg,
            "TimeoutError: locator.waitFor: Timeout 5000ms exceeded."
        );
        assert!(stack.lines().count() <= MAX_STACK_LINES);
        assert_eq!(r.cases[2].outcome, CaseOutcome::Skip);
        assert_eq!(r.cases[3].name, "Cart › keeps items after session refresh");
    }

    #[test]
    fn suite_falls_back_to_enclosing_testsuite() {
        let xml = br#"<testsuite name="pytest"><testcase name="test_a" time="0.5"/></testsuite>"#;
        let r = parse(xml).unwrap();
        assert_eq!(r.cases[0].suite, "pytest");
        assert_eq!(r.cases[0].duration_ms, 500);
    }

    #[test]
    fn stack_is_capped_at_twenty_lines() {
        let body: String = (0..50).map(|i| format!("line {i}\n")).collect();
        let xml = format!(
            r#"<testsuite name="s"><testcase name="t"><failure message="m">{body}</failure></testcase></testsuite>"#
        );
        let r = parse(xml.as_bytes()).unwrap();
        let (_, stack) = r.cases[0].failure.clone().unwrap();
        assert_eq!(stack.lines().count(), 20);
    }

    #[test]
    fn rejects_garbage_and_empty_reports() {
        assert!(matches!(
            parse(b"<testsuite><testcase name='x'></testsuite>"),
            Err(JunitError::Malformed(_))
        ));
        assert_eq!(parse(b"<testsuites></testsuites>"), Err(JunitError::Empty));
        // Custom entities are never expanded.
        match parse(br#"<!DOCTYPE x [<!ENTITY a "expanded">]><testsuite><testcase name="&a;"/></testsuite>"#) {
            Ok(r) => assert!(!r.cases[0].name.contains("expanded")),
            Err(e) => assert!(matches!(e, JunitError::Malformed(_))),
        }
    }
}
