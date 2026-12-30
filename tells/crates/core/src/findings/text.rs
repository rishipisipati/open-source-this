//! Sentence pieces. Numbers and units are joined with a no-break space (design spec).
//! No pronouns for other people (the name is repeated) and no judgement words.

use crate::metrics::Mi;
use crate::view::{Channel, Seg};

pub const NBSP: char = '\u{a0}';

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

pub fn text(s: impl Into<String>) -> Seg {
    Seg::Text { v: s.into() }
}
pub fn num(s: impl Into<String>) -> Seg {
    Seg::Num { v: s.into() }
}
pub fn person(name: &str, key: &str) -> Seg {
    Seg::Person { v: name.to_owned(), person_key: key.to_owned() }
}

/// 712 -> "71%" (round half up).
pub fn pct(permille: u16) -> String {
    format!("{}%", (u32::from(permille) + 5) / 10)
}

pub fn month_name(m: Mi) -> &'static str {
    MONTHS[m.rem_euclid(12) as usize]
}

pub fn month_year(m: Mi) -> String {
    format!("{} {}", month_name(m), m.div_euclid(12))
}

pub fn weekday_name(d: u8) -> &'static str {
    WEEKDAYS[usize::from(d % 7)]
}

pub fn hour(h: u8) -> String {
    format!("{h:02}:00")
}

/// "under a minute", "4 minutes", "1 minute", "2 hours", "2.5 hours".
pub fn duration(s: u32) -> String {
    if s < 60 {
        return "under a minute".into();
    }
    if s < 90 * 60 {
        let m = (s + 30) / 60;
        return if m == 1 { format!("1{NBSP}minute") } else { format!("{m}{NBSP}minutes") };
    }
    let half_hours = (s + 900) / 1800;
    let (h, half) = (half_hours / 2, half_hours % 2 == 1);
    match (h, half) {
        (1, false) => format!("1{NBSP}hour"),
        (h, false) => format!("{h}{NBSP}hours"),
        (h, true) => format!("{h}.5{NBSP}hours"),
    }
}

pub fn channel_name(c: Channel) -> &'static str {
    match c {
        Channel::Messenger => "Messenger",
        Channel::MessengerE2ee => "encrypted Messenger",
        Channel::Instagram => "Instagram",
        Channel::Whatsapp => "WhatsApp",
    }
}

/// Capitalised for the start of a label.
pub fn channel_label(c: Channel) -> &'static str {
    match c {
        Channel::MessengerE2ee => "Encrypted Messenger",
        c => channel_name(c),
    }
}

/// Integer with thin grouping: 41230 -> "41,230".
pub fn count(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Plain sentence text (for aria labels and tests).
pub fn plain(segs: &[Seg]) -> String {
    segs.iter()
        .map(|s| match s {
            Seg::Text { v } | Seg::Num { v } | Seg::Person { v, .. } => v.as_str(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(pct(712), "71%");
        assert_eq!(pct(715), "72%");
        assert_eq!(duration(238), format!("4{NBSP}minutes"));
        assert_eq!(duration(2710), format!("45{NBSP}minutes"));
        assert_eq!(duration(30), "under a minute");
        assert_eq!(duration(2 * 3600 + 20 * 60), format!("2.5{NBSP}hours"));
        assert_eq!(count(41230), "41,230");
        assert_eq!(count(999), "999");
        assert_eq!(month_year(2024 * 12 + 2), "March 2024");
    }
}
