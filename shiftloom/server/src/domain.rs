//! The slice of the Shiftloom workspace document the server understands.
//! The full document is stored verbatim; these types only validate it and
//! drive calendar feeds.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Doc {
    pub week_start: String,
    pub location: Location,
    pub roles: Vec<Role>,
    pub employees: Vec<Employee>,
    pub shifts: Vec<Shift>,
}

#[derive(Debug, Deserialize)]
pub struct Location {
    pub name: String,
    pub open: u32,
    pub close: u32,
}

#[derive(Debug, Deserialize)]
pub struct Role {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct Employee {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Shift {
    pub id: String,
    pub employee_id: String,
    pub role_id: String,
    pub day: u8,
    pub start: u32,
    pub end: u32,
}

const DAY_MINUTES: u32 = 24 * 60;

/// Structural checks only. Labor-rule checks (rest, overtime…) are advisory
/// and run in the client, so a manager can still save a draft with warnings.
pub fn validate(doc: &Doc) -> Result<(), String> {
    chrono::NaiveDate::parse_from_str(&doc.week_start, "%Y-%m-%d")
        .map_err(|_| format!("weekStart '{}' is not a yyyy-mm-dd date", doc.week_start))?;
    if doc.location.open >= doc.location.close || doc.location.close > DAY_MINUTES {
        return Err("location opening hours are invalid".into());
    }
    if doc.shifts.len() > 5_000 {
        return Err("too many shifts in one week (limit 5000)".into());
    }
    for s in &doc.shifts {
        if s.day > 6 {
            return Err(format!("shift {} has day {}; expected 0 (Mon) to 6 (Sun)", s.id, s.day));
        }
        if s.start >= s.end || s.end > DAY_MINUTES {
            return Err(format!("shift {} must start before it ends, within one day", s.id));
        }
        if !doc.employees.iter().any(|e| e.id == s.employee_id) {
            return Err(format!("shift {} references unknown employee {}", s.id, s.employee_id));
        }
        if !doc.roles.iter().any(|r| r.id == s.role_id) {
            return Err(format!("shift {} references unknown role {}", s.id, s.role_id));
        }
    }
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', r"\;").replace(',', "\\,").replace('\n', "\\n")
}

/// RFC 5545 calendar of one employee's published shifts, in floating local time.
pub fn ical(doc: &Doc, employee_id: &str, published_at: &str) -> Option<String> {
    let emp = doc.employees.iter().find(|e| e.id == employee_id)?;
    let monday = chrono::NaiveDate::parse_from_str(&doc.week_start, "%Y-%m-%d").ok()?;
    let stamp = chrono::DateTime::parse_from_rfc3339(published_at)
        .map(|d| d.with_timezone(&chrono::Utc).format("%Y%m%dT%H%M%SZ").to_string())
        .unwrap_or_else(|_| chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string());

    let mut out = String::new();
    let mut line = |s: &str| {
        out.push_str(s);
        out.push_str("\r\n");
    };
    line("BEGIN:VCALENDAR");
    line("VERSION:2.0");
    line("PRODID:-//Shiftloom//Shift feed//EN");
    line("CALSCALE:GREGORIAN");
    line(&format!("X-WR-CALNAME:{}", esc(&format!("{} shifts", emp.name))));
    let mut shifts: Vec<&Shift> = doc.shifts.iter().filter(|s| s.employee_id == employee_id).collect();
    shifts.sort_by_key(|s| (s.day, s.start));
    for s in shifts {
        let date = monday + chrono::Days::new(u64::from(s.day));
        let at = |m: u32| format!("{}T{:02}{:02}00", date.format("%Y%m%d"), m / 60, m % 60);
        let role = doc.roles.iter().find(|r| r.id == s.role_id).map_or("Shift", |r| r.name.as_str());
        line("BEGIN:VEVENT");
        line(&format!("UID:{}-{}@shiftloom", s.id, employee_id));
        line(&format!("DTSTAMP:{stamp}"));
        line(&format!("DTSTART:{}", at(s.start)));
        line(&format!("DTEND:{}", at(s.end)));
        line(&format!("SUMMARY:{}", esc(&format!("{role} at {}", doc.location.name))));
        line(&format!("LOCATION:{}", esc(&doc.location.name)));
        line("END:VEVENT");
    }
    line("END:VCALENDAR");
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(shifts: &str) -> Doc {
        serde_json::from_str(&format!(
            r#"{{"weekStart":"2026-11-16","location":{{"name":"Juniper St, Bakehouse","open":360,"close":1260}},
            "roles":[{{"id":"bar","name":"Barista"}}],"employees":[{{"id":"e1","name":"Maya Okafor"}}],
            "shifts":{shifts},"extra":"ignored"}}"#
        ))
        .unwrap()
    }

    #[test]
    fn accepts_a_valid_week() {
        let d = doc(r#"[{"id":"s1","employeeId":"e1","roleId":"bar","day":0,"start":360,"end":840}]"#);
        assert!(validate(&d).is_ok());
    }

    #[test]
    fn rejects_backwards_shift() {
        let d = doc(r#"[{"id":"s1","employeeId":"e1","roleId":"bar","day":0,"start":900,"end":840}]"#);
        assert!(validate(&d).unwrap_err().contains("start before it ends"));
    }

    #[test]
    fn rejects_unknown_employee() {
        let d = doc(r#"[{"id":"s1","employeeId":"nobody","roleId":"bar","day":0,"start":360,"end":840}]"#);
        assert!(validate(&d).unwrap_err().contains("unknown employee"));
    }

    #[test]
    fn ical_has_dated_events_and_escapes_text() {
        let d = doc(r#"[{"id":"s1","employeeId":"e1","roleId":"bar","day":5,"start":390,"end":870}]"#);
        let cal = ical(&d, "e1", "2026-11-12T10:00:00Z").unwrap();
        assert!(cal.contains("DTSTART:20261121T063000\r\n"));
        assert!(cal.contains("DTEND:20261121T143000\r\n"));
        assert!(cal.contains("SUMMARY:Barista at Juniper St\\, Bakehouse"));
        assert!(cal.contains("DTSTAMP:20261112T100000Z"));
        assert!(ical(&d, "e2", "2026-11-12T10:00:00Z").is_none());
    }
}
