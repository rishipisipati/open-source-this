//! Minimal RFC 5545 support: enough to export availability feeds that
//! Airbnb / Vrbo / Booking.com can subscribe to, and to import theirs.

use chrono::NaiveDate;

use crate::models::{Property, Reservation};

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedEvent {
    pub uid: String,
    pub summary: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

fn compact(date: &str) -> String {
    date.replace('-', "")
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

/// Export a property's calendar. Guest names are never included — channels
/// only need to know the dates are taken.
pub fn export(property: &Property, reservations: &[Reservation], stamp: &str) -> String {
    let mut out = String::new();
    out.push_str("BEGIN:VCALENDAR\r\n");
    out.push_str("VERSION:2.0\r\n");
    out.push_str("PRODID:-//Porchlight//Availability 1.0//EN\r\n");
    out.push_str("CALSCALE:GREGORIAN\r\n");
    out.push_str(&format!("X-WR-CALNAME:{}\r\n", escape(&property.name)));
    for r in reservations {
        let uid = r
            .external_uid
            .clone()
            .unwrap_or_else(|| format!("{}@porchlight", r.id));
        let summary = if r.channel == "block" {
            "Not available"
        } else {
            "Reserved"
        };
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!("UID:{}\r\n", escape(&uid)));
        out.push_str(&format!("DTSTAMP:{stamp}\r\n"));
        out.push_str(&format!(
            "DTSTART;VALUE=DATE:{}\r\n",
            compact(&r.start_date)
        ));
        out.push_str(&format!("DTEND;VALUE=DATE:{}\r\n", compact(&r.end_date)));
        out.push_str(&format!("SUMMARY:{summary}\r\n"));
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

fn parse_date(value: &str) -> Option<NaiveDate> {
    let digits: String = value.chars().take(8).collect();
    NaiveDate::parse_from_str(&digits, "%Y%m%d").ok()
}

/// Parse VEVENTs from an iCalendar document. Unknown properties are ignored;
/// events without a usable start date are skipped.
/// In-progress VEVENT: (uid, summary, start, end).
type Draft = (Option<String>, String, Option<NaiveDate>, Option<NaiveDate>);

pub fn parse(input: &str) -> Vec<ImportedEvent> {
    // Unfold continuation lines (RFC 5545 §3.1).
    let mut lines: Vec<String> = Vec::new();
    for raw in input.split('\n') {
        let line = raw.trim_end_matches('\r');
        if (line.starts_with(' ') || line.starts_with('\t')) && !lines.is_empty() {
            if let Some(last) = lines.last_mut() {
                last.push_str(&line[1..]);
            }
        } else {
            lines.push(line.to_string());
        }
    }

    let mut events = Vec::new();
    let mut current: Option<Draft> = None;
    for line in lines {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let name = key.split(';').next().unwrap_or("").to_ascii_uppercase();
        match (name.as_str(), value) {
            ("BEGIN", "VEVENT") => current = Some((None, String::new(), None, None)),
            ("END", "VEVENT") => {
                if let Some((uid, summary, Some(start), end)) = current.take() {
                    let end = end
                        .filter(|e| *e > start)
                        .unwrap_or(start + chrono::Days::new(1));
                    let uid = uid.unwrap_or_else(|| format!("{}-{}", start, end));
                    events.push(ImportedEvent {
                        uid,
                        summary,
                        start,
                        end,
                    });
                }
            }
            ("UID", v) => {
                if let Some(c) = current.as_mut() {
                    c.0 = Some(v.trim().to_string());
                }
            }
            ("SUMMARY", v) => {
                if let Some(c) = current.as_mut() {
                    c.1 = v.replace("\\,", ",").replace("\\;", ";").trim().to_string();
                }
            }
            ("DTSTART", v) => {
                if let Some(c) = current.as_mut() {
                    c.2 = parse_date(v.trim());
                }
            }
            ("DTEND", v) => {
                if let Some(c) = current.as_mut() {
                    c.3 = parse_date(v.trim());
                }
            }
            _ => {}
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn property() -> Property {
        Property {
            id: "p1".into(),
            name: "Cedar, Loft".into(),
            short: "CDR".into(),
            city: "Asheville".into(),
            color: "#000".into(),
            nightly_rate: 180,
            max_guests: 4,
            wifi: "x".into(),
            checkin_time: "16:00".into(),
            checkout_time: "10:00".into(),
            ical_token: "t".into(),
        }
    }

    #[test]
    fn export_hides_guest_names_and_roundtrips() {
        let r = Reservation {
            id: "r1".into(),
            property_id: "p1".into(),
            guest_name: "Jane Secret".into(),
            channel: "direct".into(),
            start_date: "2026-11-20".into(),
            end_date: "2026-11-23".into(),
            guests: 2,
            total: 540,
            notes: String::new(),
            external_uid: None,
        };
        let ics = export(&property(), &[r], "20261111T000000Z");
        assert!(!ics.contains("Jane"));
        assert!(ics.contains("X-WR-CALNAME:Cedar\\, Loft"));
        let parsed = parse(&ics);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].uid, "r1@porchlight");
        assert_eq!(
            parsed[0].start,
            NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()
        );
        assert_eq!(
            parsed[0].end,
            NaiveDate::from_ymd_opt(2026, 11, 23).unwrap()
        );
    }

    #[test]
    fn parses_folded_lines_datetimes_and_missing_end() {
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:abc\n 123\nSUMMARY:Airbnb (Not available)\nDTSTART:20261201T150000Z\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:no start\nEND:VEVENT\nEND:VCALENDAR\n";
        let parsed = parse(ics);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].uid, "abc123");
        assert_eq!(parsed[0].end, NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());
    }
}
