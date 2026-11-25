//! Playlist clips: telestration document rules and default clip titles.

use crate::model::{ShapeType, Telestration};

pub const MAX_SHAPES: usize = 100;
pub const MAX_POINTS: usize = 2000;
pub const MAX_ITEMS: usize = 500;
/// Overlay space (x 0-1000, y 0-562; the contract allows 0-1000 on both axes).
pub const OVERLAY_MAX: i64 = 1000;

/// Validate a telestration for a clip `[start, end]`. Returns (field suffix, message) pairs.
pub fn validate_telestration(t: &Telestration, start_ms: i64, end_ms: i64) -> Vec<(String, String)> {
    let mut e = Vec::new();
    if t.at_ms < start_ms || t.at_ms > end_ms {
        e.push(("at_ms".into(), "The drawing must be on a frame inside the clip.".into()));
    }
    if !(500..=60_000).contains(&t.show_ms) {
        e.push(("show_ms".into(), "Show for 500-60000 ms.".into()));
    }
    if t.shapes.len() > MAX_SHAPES {
        e.push(("shapes".into(), format!("At most {MAX_SHAPES} shapes.")));
    }
    for (i, s) in t.shapes.iter().enumerate() {
        let f = |k: &str| format!("shapes[{i}].{k}");
        if ![2, 4, 6].contains(&s.width) {
            e.push((f("width"), "Width must be 2, 4 or 6.".into()));
        }
        let n = s.points.len();
        let shape_ok = match s.type_ {
            ShapeType::Arrow | ShapeType::Line | ShapeType::Circle => n == 4,
            ShapeType::Text => n == 2,
            ShapeType::Pen => (4..=MAX_POINTS).contains(&n) && n % 2 == 0,
        };
        if !shape_ok {
            e.push((f("points"), "Wrong number of points for this shape.".into()));
        } else if s.points.iter().any(|p| !(0..=OVERLAY_MAX).contains(p)) {
            e.push((f("points"), "Points must be within 0-1000.".into()));
        }
        match (&s.type_, &s.text) {
            (ShapeType::Text, None) => e.push((f("text"), "Text shapes need text.".into())),
            (ShapeType::Text, Some(t)) if t.trim().is_empty() || t.chars().count() > 200 => {
                e.push((f("text"), "Text must be 1-200 characters.".into()))
            }
            (ShapeType::Text, _) | (_, None) => {}
            (_, Some(_)) => e.push((f("text"), "Only text shapes carry text.".into())),
        }
    }
    e
}

/// "Shot - Right - On target" (code name + label names), cut to 120 characters.
pub fn default_title(code_name: &str, labels: &[String]) -> String {
    let mut s = code_name.to_string();
    for l in labels {
        s.push_str(" - ");
        s.push_str(l);
    }
    s.chars().take(120).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Shape, ShapeColor};

    fn shape(type_: ShapeType, points: Vec<i64>, text: Option<&str>) -> Shape {
        Shape { type_, color: ShapeColor::White, width: 4, points, text: text.map(str::to_string) }
    }

    #[test]
    fn telestration_rules() {
        let ok = Telestration {
            at_ms: 1_000,
            show_ms: 3_000,
            shapes: vec![shape(ShapeType::Arrow, vec![1, 2, 3, 4], None), shape(ShapeType::Text, vec![5, 5], Some("Press!"))],
        };
        assert!(validate_telestration(&ok, 0, 2_000).is_empty());
        let bad = Telestration {
            at_ms: 5_000,
            show_ms: 100,
            shapes: vec![shape(ShapeType::Circle, vec![1, 2], None), shape(ShapeType::Line, vec![1, 2, 3, 1001], Some("x")), shape(ShapeType::Text, vec![1, 1], None)],
        };
        let f: Vec<String> = validate_telestration(&bad, 0, 2_000).into_iter().map(|x| x.0).collect();
        assert_eq!(f, vec!["at_ms", "show_ms", "shapes[0].points", "shapes[1].points", "shapes[1].text", "shapes[2].text"]);
    }

    #[test]
    fn titles() {
        assert_eq!(default_title("Shot", &["Right".into(), "On target".into()]), "Shot - Right - On target");
        assert_eq!(default_title(&"x".repeat(200), &[]).len(), 120);
    }
}
