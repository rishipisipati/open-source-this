//! JSON loading, Meta mojibake repair (strings and keys), and the three record shapes
//! (A string_list_data, B string_map_data, C label_values) with English labels first and a
//! structural fallback for translated exports.

use serde_json::{Map, Value};

use super::repair_mojibake;
use crate::model::{SkipReason, Ts};

/// Parse bytes as JSON. A BOM is tolerated. EOF errors are reported as truncation.
pub fn load(bytes: &[u8]) -> Result<Value, SkipReason> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(SkipReason::Empty);
    }
    serde_json::from_slice::<Value>(bytes).map_err(|e| match e.classify() {
        serde_json::error::Category::Eof => SkipReason::TruncatedJson,
        _ => SkipReason::InvalidJson,
    })
}

/// Repair every string and object key in place (Facebook/Instagram only).
pub fn repair(v: &mut Value) {
    match v {
        Value::String(s) => {
            if let std::borrow::Cow::Owned(fixed) = repair_mojibake(s) {
                *s = fixed;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(repair),
        Value::Object(m) => {
            let needs_key_fix = m.keys().any(|k| !k.is_ascii());
            if needs_key_fix {
                let old = std::mem::take(m);
                for (k, mut val) in old {
                    repair(&mut val);
                    m.insert(repair_mojibake(&k).into_owned(), val);
                }
            } else {
                m.values_mut().for_each(repair);
            }
        }
        _ => {}
    }
}

pub fn s<'v>(v: &'v Value, key: &str) -> Option<&'v str> {
    v.get(key).and_then(Value::as_str)
}

pub fn arr<'v>(v: &'v Value, key: &str) -> &'v [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

pub fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().filter(|f| f.is_finite() && f.abs() < 9e15).map(|f| f as i64))
}

/// Seconds field -> ms. 0/missing/negative -> None. Values > 1e11 are already ms.
pub fn secs(v: Option<&Value>) -> Option<Ts> {
    let n = int(v?)?;
    if n <= 0 {
        None
    } else if n > 100_000_000_000 {
        Some(n)
    } else {
        Some(n.saturating_mul(1000))
    }
}

/// Milliseconds field. Values < 1e11 are treated as seconds (guard).
pub fn millis(v: Option<&Value>) -> Option<Ts> {
    let n = int(v?)?;
    if n <= 0 {
        None
    } else if n < 100_000_000_000 {
        Some(n.saturating_mul(1000))
    } else {
        Some(n)
    }
}

/// The first array found among `keys`, else the value itself if it is an array, else the
/// first array-valued field of an object (wrapped lists like `{likes_media_likes: [...]}`).
pub fn records<'v>(v: &'v Value, keys: &[&str]) -> Option<&'v [Value]> {
    for k in keys {
        if let Some(a) = v.get(*k).and_then(Value::as_array) {
            return Some(a);
        }
    }
    if let Some(a) = v.as_array() {
        return Some(a);
    }
    v.as_object()?.values().find_map(Value::as_array).map(Vec::as_slice)
}

/// What one A/B/C record says, after label lookup and fallback.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Rec {
    pub ts: Option<Ts>,
    /// Account/page/owner the record is about (username or name). Never free text.
    pub target: Option<String>,
    /// Plain values (vec entries, labels) for inference files.
    pub values: Vec<String>,
}

/// English labels that name the account a record is about.
const OWNER_LABELS: &[&str] = &["Media Owner", "Owner", "Author", "Username", "Account", "Name", "Profile"];
const TIME_LABELS: &[&str] = &["Time", "Timestamp", "Date", "Creation Time"];

fn is_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

/// Looks like an account handle or a short name, not a sentence of free text.
pub fn handle_like(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && s.chars().count() <= 60
        && !is_url(s)
        && s.chars().any(char::is_alphanumeric)
        && s.split_whitespace().count() <= 5
        && !s.contains(['?', '!', '\n'])
}

/// Strict username shape (letters, digits, dot, underscore).
fn username_like(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '_')
}

/// Read a record in shape A, B or C (or a plain `{title, timestamp}` object).
pub fn record(v: &Value) -> Rec {
    let mut r = Rec::default();
    // ---- A: string_list_data
    if let Some(list) = v.get("string_list_data").and_then(Value::as_array) {
        let title = s(v, "title").filter(|t| handle_like(t));
        for item in list {
            r.ts = r.ts.or_else(|| secs(item.get("timestamp")));
            if r.target.is_none() {
                let val = s(item, "value").filter(|x| handle_like(x));
                // Title first (2026 following.json, liked_posts); value is often an emoji there.
                r.target = title
                    .map(str::to_owned)
                    .or_else(|| val.filter(|x| x.chars().any(char::is_alphanumeric)).map(str::to_owned))
                    .or_else(|| s(item, "href").and_then(last_path_segment).map(str::to_owned));
            }
        }
        if r.target.is_none() {
            r.target = title.map(str::to_owned);
        }
        r.ts = r.ts.or_else(|| secs(v.get("timestamp")));
        return r;
    }
    // ---- B: string_map_data
    if let Some(map) = v.get("string_map_data").and_then(Value::as_object) {
        r.ts = TIME_LABELS.iter().find_map(|l| map.get(*l).and_then(|x| secs(x.get("timestamp"))));
        r.target = OWNER_LABELS.iter().find_map(|l| map.get(*l).and_then(|x| s(x, "value")).map(str::to_owned));
        if r.ts.is_none() {
            r.ts = map.values().find_map(|x| secs(x.get("timestamp")));
        }
        if r.target.is_none() {
            // Translated labels: only a value shaped like a username can be the owner, and only
            // if it is the only one (a one-word comment looks like a username too).
            let cands: Vec<&str> = sorted_values(map).into_iter().filter(|x| username_like(x)).collect();
            if let [one] = cands.as_slice() {
                r.target = Some((*one).to_owned());
            }
        }
        r.ts = r.ts.or_else(|| secs(v.get("timestamp")));
        return r;
    }
    // ---- C: label_values
    if let Some(lv) = v.get("label_values").and_then(Value::as_array) {
        r.ts = secs(v.get("timestamp"));
        let mut fallback_target: Option<String> = None;
        for item in lv {
            let label = s(item, "label").or_else(|| s(item, "title")).unwrap_or("");
            if r.ts.is_none() {
                r.ts = secs(item.get("timestamp_value"));
            }
            if let Some(vec) = item.get("vec").and_then(Value::as_array) {
                r.values.extend(vec.iter().filter_map(|x| s(x, "value")).map(str::to_owned));
            }
            if let Some(dict) = item.get("dict").and_then(Value::as_array)
                && let Some(t) = owner_from_dict(dict)
            {
                if OWNER_LABELS.contains(&label) {
                    r.target = Some(t);
                } else if fallback_target.is_none() {
                    fallback_target = Some(t);
                }
            }
            if let Some(val) = s(item, "value") {
                if OWNER_LABELS.contains(&label) && r.target.is_none() && handle_like(val) {
                    r.target = Some(val.to_owned());
                } else if !is_url(val) {
                    r.values.push(val.to_owned());
                }
            }
        }
        if r.target.is_none() {
            r.target = fallback_target;
        }
        return r;
    }
    // ---- plain object
    r.ts = secs(v.get("timestamp")).or_else(|| secs(v.get("creation_timestamp")));
    r.target = s(v, "title").or_else(|| s(v, "name")).filter(|t| handle_like(t)).map(str::to_owned);
    r
}

fn sorted_values(map: &Map<String, Value>) -> Vec<&str> {
    map.values().filter_map(|x| s(x, "value")).collect()
}

/// C nested owner: `{title:"Owner", dict:[{dict:[{label:"Name"},{label:"Username"}]}]}`.
fn owner_from_dict(dict: &[Value]) -> Option<String> {
    // English "Username" first; then (translated labels) a username-shaped value; then any short name.
    let mut handle: Option<&str> = None;
    let mut first: Option<&str> = None;
    for group in dict {
        let inner = group.get("dict").and_then(Value::as_array).map_or(std::slice::from_ref(group), Vec::as_slice);
        for kv in inner {
            let (Some(l), Some(val)) = (s(kv, "label"), s(kv, "value")) else { continue };
            if l == "Username" && username_like(val) {
                return Some(val.to_owned());
            }
            if handle.is_none() && username_like(val) {
                handle = Some(val);
            }
            if first.is_none() && !is_url(val) && handle_like(val) {
                first = Some(val);
            }
        }
    }
    handle.or(first).map(str::to_owned)
}

fn last_path_segment(href: &str) -> Option<&str> {
    let seg = href.trim_end_matches('/').rsplit('/').next()?;
    (username_like(seg) && !seg.is_empty()).then_some(seg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shapes() {
        let a = json!({"title":"","media_list_data":[],"string_list_data":[{"href":"https://x/u","value":"maya.okafor","timestamp":1735815600}]});
        assert_eq!(record(&a), Rec { ts: Some(1_735_815_600_000), target: Some("maya.okafor".into()), values: vec![] });
        let a26 = json!({"title":"theo.l","string_list_data":[{"href":"https://www.instagram.com/_u/theo.l","timestamp":1}]});
        assert_eq!(record(&a26).target.as_deref(), Some("theo.l"));
        let b = json!({"string_map_data":{"Comment":{"value":"Nice!"},"Media Owner":{"value":"user"},"Time":{"timestamp":1735819500}}});
        assert_eq!(record(&b).target.as_deref(), Some("user"));
        let bpt = json!({"string_map_data":{"Comentário":{"value":"Que bonito!"},"Proprietário":{"value":"clay.studio"},"Hora":{"timestamp":5}}});
        let r = record(&bpt);
        assert_eq!((r.target.as_deref(), r.ts), (Some("clay.studio"), Some(5000)));
        let c = json!({"timestamp":1735718400,"media":[],"label_values":[
            {"label":"URL","value":"https://www.instagram.com/p/X/"},
            {"title":"Owner","dict":[{"dict":[{"label":"Name","value":"Clay Studio"},{"label":"Username","value":"clay.studio"}]}]}]});
        assert_eq!(record(&c).target.as_deref(), Some("clay.studio"));
        let cpt = json!({"label_values":[{"label":"Data","timestamp_value":7},{"title":"Proprietário","dict":[{"dict":[{"label":"Nome","value":"Trail Lisboa"}]}]}]});
        let r = record(&cpt);
        assert_eq!((r.target.as_deref(), r.ts), (Some("Trail Lisboa"), Some(7000)));
    }

    #[test]
    fn repair_keys_and_values() {
        let mut v = json!({"Coment\u{c3}\u{a1}rio": {"value": "Ol\u{c3}\u{a1}"}});
        repair(&mut v);
        assert_eq!(v["Comentário"]["value"], "Olá");
    }

    #[test]
    fn load_errors() {
        assert_eq!(load(b"{\"a\": [1, 2").unwrap_err(), SkipReason::TruncatedJson);
        assert_eq!(load(b"{\"a\" 1}").unwrap_err(), SkipReason::InvalidJson);
        assert_eq!(load(b"  ").unwrap_err(), SkipReason::Empty);
    }
}
