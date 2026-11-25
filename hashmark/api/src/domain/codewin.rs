//! Code window documents: validation rules and the built-in football template.

use std::collections::HashMap;

use crate::model::{ButtonDoc, ButtonKind, CodeWindowWrite, LabelDoc, LabelGroupDoc};

pub const MAX_BUTTONS: usize = 60;
pub const MAX_GROUPS: usize = 10;
pub const MAX_LABELS: usize = 40;
pub const MAX_LEAD_LAG_MS: i32 = 120_000;
const EVENTS: [&str; 10] = ["shot", "goal", "corner", "free_kick", "throw_in", "foul", "offside", "cross", "tackle", "save"];

pub fn hotkey_ok(h: &str) -> bool {
    let key = h.strip_prefix("Shift+").unwrap_or(h);
    let mut chars = key.chars();
    let single = matches!((chars.next(), chars.next()), (Some(c), None) if c.is_ascii_uppercase() || c.is_ascii_digit());
    single && !matches!(h, "J" | "K" | "L")
}

pub fn color_ok(c: &str) -> bool {
    c.strip_prefix("code-").and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=10).contains(&n) && !c.contains("code-0"))
}

fn len_ok(s: &str, lo: usize, hi: usize) -> bool {
    (lo..=hi).contains(&s.chars().count())
}

/// Ids that already exist in the window being saved (empty for a create).
#[derive(Debug, Default)]
pub struct Existing {
    pub buttons: Vec<i64>,
    pub groups: Vec<i64>,
    /// (label id, its label group id): labels never move between groups.
    pub labels: Vec<(i64, i64)>,
}

/// Validate a document. Returns (field path, message) pairs; empty = valid.
pub fn validate(doc: &CodeWindowWrite, existing: &Existing) -> Vec<(String, String)> {
    let mut e: Vec<(String, String)> = Vec::new();
    if !len_ok(doc.name.trim(), 1, 80) {
        e.push(("name".into(), "Name must be 1-80 characters.".into()));
    }
    let buttons = doc.buttons.as_deref().unwrap_or(&[]);
    let groups = doc.label_groups.as_deref().unwrap_or(&[]);
    if buttons.len() > MAX_BUTTONS {
        e.push(("buttons".into(), format!("At most {MAX_BUTTONS} buttons.")));
    }
    if groups.len() > MAX_GROUPS {
        e.push(("label_groups".into(), format!("At most {MAX_GROUPS} label groups.")));
    }
    let mut hotkeys: HashMap<String, String> = HashMap::new();
    let mut seen_ids: Vec<(String, i64)> = Vec::new();
    let mut check_hotkey = |field: String, hk: Option<&str>, name: &str, e: &mut Vec<(String, String)>| {
        let Some(h) = hk else { return };
        if !hotkey_ok(h) {
            let msg = if matches!(h, "J" | "K" | "L") {
                format!("{h} is reserved for transport (J/K/L).")
            } else {
                "Use a letter or digit, optionally with Shift+.".to_string()
            };
            e.push((field, msg));
        } else if let Some(other) = hotkeys.get(h) {
            e.push((field, format!("{h} is already used by {other}.")));
        } else {
            hotkeys.insert(h.to_string(), name.to_string());
        }
    };
    let mut check_id = |field: String, id: Option<i64>, pool: &[i64], what: &str, e: &mut Vec<(String, String)>| {
        let Some(id) = id else { return };
        if !pool.contains(&id) {
            e.push((field, format!("{what} {id} is not part of this code window.")));
        } else if seen_ids.contains(&(what.to_string(), id)) {
            e.push((field, format!("{what} {id} is listed twice.")));
        } else {
            seen_ids.push((what.to_string(), id));
        }
    };
    for (i, b) in buttons.iter().enumerate() {
        let f = |k: &str| format!("buttons[{i}].{k}");
        check_id(f("id"), b.id, &existing.buttons, "Button", &mut e);
        if !len_ok(b.name.trim(), 1, 40) {
            e.push((f("name"), "Name must be 1-40 characters.".into()));
        }
        check_hotkey(f("hotkey"), b.hotkey.as_deref(), &b.name, &mut e);
        if !color_ok(&b.color_token) {
            e.push((f("color_token"), "Use a colour token code-1 to code-10.".into()));
        }
        for (k, v) in [("lead_ms", b.lead_ms), ("lag_ms", b.lag_ms)] {
            if !(0..=MAX_LEAD_LAG_MS).contains(&v) {
                e.push((f(k), "Must be 0-120000 ms.".into()));
            }
        }
        if let Some(g) = &b.exclusive_group {
            if b.kind != ButtonKind::Toggle {
                e.push((f("exclusive_group"), "Only toggle buttons have an exclusive group.".into()));
            } else if !len_ok(g, 1, 40) {
                e.push((f("exclusive_group"), "Group must be 1-40 characters.".into()));
            }
        }
        if let Some(s) = &b.sim_event {
            if b.kind != ButtonKind::Instance {
                e.push((f("sim_event"), "Only instance buttons are scored against sim events.".into()));
            } else if !EVENTS.contains(&s.as_str()) {
                e.push((f("sim_event"), "Unknown sim event.".into()));
            }
        }
    }
    for (gi, g) in groups.iter().enumerate() {
        check_id(format!("label_groups[{gi}].id"), g.id, &existing.groups, "Label group", &mut e);
        if !len_ok(g.name.trim(), 1, 40) {
            e.push((format!("label_groups[{gi}].name"), "Name must be 1-40 characters.".into()));
        }
        if g.labels.len() > MAX_LABELS {
            e.push((format!("label_groups[{gi}].labels"), format!("At most {MAX_LABELS} labels per group.")));
        }
        for (li, l) in g.labels.iter().enumerate() {
            let f = |k: &str| format!("label_groups[{gi}].labels[{li}].{k}");
            let pool: Vec<i64> = existing.labels.iter().filter(|x| g.id == Some(x.1)).map(|x| x.0).collect();
            check_id(f("id"), l.id, &pool, "Label", &mut e);
            if !len_ok(l.name.trim(), 1, 40) {
                e.push((f("name"), "Name must be 1-40 characters.".into()));
            }
            check_hotkey(f("hotkey"), l.hotkey.as_deref(), &l.name, &mut e);
            if !color_ok(&l.color_token) {
                e.push((f("color_token"), "Use a colour token code-1 to code-10.".into()));
            }
        }
    }
    e
}

#[allow(clippy::too_many_arguments)] // a table-row literal helper for the template
fn btn(name: &str, kind: ButtonKind, hotkey: &str, color: u8, lead: i32, lag: i32, group: Option<&str>, ev: Option<&str>) -> ButtonDoc {
    ButtonDoc {
        id: None,
        name: name.into(),
        kind,
        hotkey: Some(hotkey.into()),
        color_token: format!("code-{color}"),
        lead_ms: lead,
        lag_ms: lag,
        exclusive_group: group.map(str::to_string),
        sim_event: ev.map(str::to_string),
    }
}

fn label(name: &str, hotkey: &str, color: u8) -> LabelDoc {
    LabelDoc { id: None, name: name.into(), hotkey: Some(hotkey.into()), color_token: format!("code-{color}") }
}

/// The built-in football window: 10 event codes, 2 possession toggles, 3 label groups.
pub fn football_template(name: &str) -> CodeWindowWrite {
    use ButtonKind::{Instance as I, Toggle as T};
    CodeWindowWrite {
        name: name.into(),
        version: None,
        from_template: None,
        buttons: Some(vec![
            btn("Possession Home", T, "H", 1, 0, 0, Some("possession"), None),
            btn("Possession Away", T, "W", 9, 0, 0, Some("possession"), None),
            btn("Shot", I, "S", 2, 8_000, 4_000, None, Some("shot")),
            btn("Goal", I, "G", 3, 12_000, 8_000, None, Some("goal")),
            btn("Save", I, "V", 4, 6_000, 4_000, None, Some("save")),
            btn("Corner", I, "C", 5, 3_000, 10_000, None, Some("corner")),
            btn("Free kick", I, "F", 6, 3_000, 8_000, None, Some("free_kick")),
            btn("Throw-in", I, "T", 7, 2_000, 5_000, None, Some("throw_in")),
            btn("Foul", I, "O", 8, 5_000, 3_000, None, Some("foul")),
            btn("Offside", I, "X", 10, 5_000, 3_000, None, Some("offside")),
            btn("Cross", I, "R", 4, 5_000, 4_000, None, Some("cross")),
            btn("Tackle", I, "A", 6, 4_000, 3_000, None, Some("tackle")),
        ]),
        label_groups: Some(vec![
            LabelGroupDoc { id: None, name: "Channel".into(), labels: vec![label("Left", "1", 6), label("Centre", "2", 7), label("Right", "3", 8)] },
            LabelGroupDoc {
                id: None,
                name: "Outcome".into(),
                labels: vec![label("On target", "4", 3), label("Off target", "5", 10), label("Blocked", "6", 9)],
            },
            LabelGroupDoc {
                id: None,
                name: "Player".into(),
                labels: vec![label("#7", "7", 1), label("#9", "9", 2), label("#10", "0", 5), label("#11", "8", 4)],
            },
        ]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_is_valid() {
        let t = football_template("Football");
        assert!(validate(&t, &Existing::default()).is_empty());
        assert_eq!(t.buttons.as_ref().map(Vec::len), Some(12));
    }

    #[test]
    fn hotkey_rules() {
        assert!(hotkey_ok("S") && hotkey_ok("Shift+3") && hotkey_ok("0"));
        assert!(!hotkey_ok("J") && !hotkey_ok("s") && !hotkey_ok("SS") && !hotkey_ok("Shift+") && !hotkey_ok("Ctrl+S"));
        let mut t = football_template("F");
        if let Some(b) = t.buttons.as_mut() {
            b[3].hotkey = Some("S".into());
            b[4].hotkey = Some("K".into());
            b[5].exclusive_group = Some("x".into());
            b[0].sim_event = Some("shot".into());
            b[6].id = Some(5);
        }
        let e = validate(&t, &Existing::default());
        let fields: Vec<&str> = e.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(fields, vec!["buttons[0].sim_event", "buttons[3].hotkey", "buttons[4].hotkey", "buttons[5].exclusive_group", "buttons[6].id"]);
        assert!(e[1].1.contains("already used by Shot"));
    }

    #[test]
    fn colors() {
        assert!(color_ok("code-1") && color_ok("code-10"));
        assert!(!color_ok("code-0") && !color_ok("code-11") && !color_ok("red") && !color_ok("code-01"));
    }
}
