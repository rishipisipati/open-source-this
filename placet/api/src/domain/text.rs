//! Text primitives for the evidence engine. Everything works on UTF-8 byte ranges of the original
//! document text (never on a lowercased copy, so offsets stay exact); the API boundary converts to
//! UTF-16 code units with `byte_to_u16` / `u16_to_byte`.

use chrono::NaiveDate;

pub type Range = (usize, usize);

// ------------------------------------------------------------------ UTF-16 offsets

/// Length in UTF-16 code units (JavaScript `string.length`).
pub fn u16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// UTF-16 offset of a byte offset (which must be a char boundary; otherwise the preceding one).
pub fn byte_to_u16(s: &str, byte: usize) -> usize {
    let mut b = byte.min(s.len());
    while b > 0 && !s.is_char_boundary(b) {
        b -= 1;
    }
    s[..b].encode_utf16().count()
}

/// Byte offset of a UTF-16 offset; `None` when past the end or inside a surrogate pair.
pub fn u16_to_byte(s: &str, u: usize) -> Option<usize> {
    let mut acc = 0usize;
    for (b, c) in s.char_indices() {
        if acc == u {
            return Some(b);
        }
        acc += c.len_utf16();
        if acc > u {
            return None;
        }
    }
    (acc == u).then_some(s.len())
}

/// Why a reviewer span is rejected (422).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanError {
    Empty,
    TooLong,
    OutOfBounds,
    SplitsSurrogate,
}

impl SpanError {
    pub fn message(self) -> &'static str {
        match self {
            SpanError::Empty => "Select at least one character.",
            SpanError::TooLong => "Select at most 2000 characters.",
            SpanError::OutOfBounds => "The selection is outside the document.",
            SpanError::SplitsSurrogate => "The selection splits a character.",
        }
    }
}

pub const MAX_SPAN_U16: usize = 2000;

/// Validate a UTF-16 span `[start, end)` of `text`; returns the byte range.
pub fn check_span(text: &str, start: usize, end: usize) -> Result<Range, SpanError> {
    if end <= start {
        return Err(SpanError::Empty);
    }
    if end - start > MAX_SPAN_U16 {
        return Err(SpanError::TooLong);
    }
    if end > u16_len(text) {
        return Err(SpanError::OutOfBounds);
    }
    let s = u16_to_byte(text, start).ok_or(SpanError::SplitsSurrogate)?;
    let e = u16_to_byte(text, end).ok_or(SpanError::SplitsSurrogate)?;
    Ok((s, e))
}

// ------------------------------------------------------------------ sentences and tokens

/// Sentence byte ranges: split after `.`, `!`, `?` followed by whitespace (or the end), and at
/// newlines. Leading/trailing whitespace is trimmed; empty sentences are dropped.
pub fn sentences(text: &str) -> Vec<Range> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let end = match c {
            '\n' | '\r' => Some(i),
            '.' | '!' | '?' => match it.peek() {
                None => Some(i + 1),
                Some(&(_, n)) if n.is_whitespace() => Some(i + 1),
                _ => None,
            },
            _ => None,
        };
        if let Some(e) = end {
            push_trimmed(text, start, e, &mut out);
            start = if c == '\n' || c == '\r' { i + 1 } else { e };
        }
    }
    push_trimmed(text, start, text.len(), &mut out);
    out
}

fn push_trimmed(text: &str, s: usize, e: usize, out: &mut Vec<Range>) {
    if s >= e {
        return;
    }
    let slice = &text[s..e];
    let lead = slice.len() - slice.trim_start().len();
    let trail = slice.len() - slice.trim_end().len();
    if lead + trail < slice.len() {
        out.push((s + lead, e - trail));
    }
}

/// A word token: maximal run of alphanumeric characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub lower: String,
}

pub fn tokens(text: &str, range: Range) -> Vec<Token> {
    let mut out = Vec::new();
    let mut cur: Option<usize> = None;
    for (i, c) in text[range.0..range.1].char_indices() {
        let i = i + range.0;
        if c.is_alphanumeric() {
            if cur.is_none() {
                cur = Some(i);
            }
        } else if let Some(s) = cur.take() {
            out.push(Token { start: s, end: i, lower: text[s..i].to_lowercase() });
        }
    }
    if let Some(s) = cur {
        out.push(Token { start: s, end: range.1, lower: text[s..range.1].to_lowercase() });
    }
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

/// Case-insensitive, word-bounded occurrences of `phrase` inside `range`. A space in the phrase
/// matches any run of whitespace in the text. Non-overlapping, left to right.
pub fn find_phrase(text: &str, range: Range, phrase: &str) -> Vec<Range> {
    let pat: Vec<char> = normalize_phrase(phrase);
    if pat.is_empty() {
        return Vec::new();
    }
    let first_word = pat.first().is_some_and(|c| is_word_char(*c));
    let last_word = pat.last().is_some_and(|c| is_word_char(*c));
    let hay = &text[range.0..range.1];
    let mut out = Vec::new();
    let mut from = 0usize;
    for (i, c) in hay.char_indices() {
        if i < from {
            continue;
        }
        if first_word && hay[..i].chars().next_back().is_some_and(is_word_char) {
            continue;
        }
        if !c.to_lowercase().next().is_some_and(|lc| lc == pat[0]) {
            continue;
        }
        if let Some(end) = match_at(hay, i, &pat) {
            if last_word && hay[end..].chars().next().is_some_and(is_word_char) {
                continue;
            }
            out.push((range.0 + i, range.0 + end));
            from = end;
        }
    }
    out
}

fn normalize_phrase(phrase: &str) -> Vec<char> {
    let mut out = Vec::new();
    for word in phrase.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}

/// End byte (relative to `hay`) when `pat` matches at `start`.
fn match_at(hay: &str, start: usize, pat: &[char]) -> Option<usize> {
    let mut it = hay[start..].char_indices().peekable();
    let mut i = 0usize;
    while i < pat.len() {
        if pat[i] == ' ' {
            let mut n = 0;
            while let Some(&(_, c)) = it.peek() {
                if c.is_whitespace() {
                    it.next();
                    n += 1;
                } else {
                    break;
                }
            }
            if n == 0 {
                return None;
            }
            i += 1;
            continue;
        }
        let (_, c) = it.next()?;
        for lc in c.to_lowercase() {
            if i < pat.len() && pat[i] == lc {
                i += 1;
            } else {
                return None;
            }
        }
    }
    Some(start + it.peek().map_or(hay.len() - start, |&(o, _)| o))
}

// ------------------------------------------------------------------ negation

const NEG_SINGLE: &[&str] = &["no", "not", "denies", "denied", "deny", "without", "never"];
const NEG_PAIRS: &[(&str, &str)] = &[("negative", "for"), ("absence", "of"), ("free", "of")];
/// Words that end a negation's scope ("no fever but reports foot drop").
const NEG_STOP: &[&str] = &["but", "however", "although", "though", "yet", "except", "aside"];
pub const NEG_WINDOW: usize = 5;

/// A negation cue: byte range of the cue and its lowercase text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Negation {
    pub start: usize,
    pub cue: String,
}

/// The negation cue governing a mention starting at `at`, if any: a cue within the
/// `NEG_WINDOW` tokens before it in the same sentence, with no scope-ending word in between.
pub fn negation(text: &str, sentence: Range, at: usize) -> Option<Negation> {
    let at = at.max(sentence.0);
    let start = negation_scope_start(text, sentence, at);
    let before = tokens(text, (start, at));
    let cut = before.iter().rposition(|t| NEG_STOP.contains(&t.lower.as_str())).map_or(0, |p| p + 1);
    let scope = &before[cut..];
    let lo = scope.len().saturating_sub(NEG_WINDOW);
    for i in (lo..scope.len()).rev() {
        let t = &scope[i];
        // "no relief with physical therapy": the cue negates the outcome word, not the phrase.
        let negates_outcome = |from: usize| scope[from..scope.len().min(from + 2)].iter().any(|x| OUTCOME_WORDS.contains(&x.lower.as_str()));
        if i > 0 {
            let p = &scope[i - 1];
            if NEG_PAIRS.iter().any(|(a, b)| p.lower == *a && t.lower == *b) && !negates_outcome(i + 1) {
                return Some(Negation { start: p.start, cue: format!("{} {}", p.lower, t.lower) });
            }
        }
        if NEG_SINGLE.contains(&t.lower.as_str()) && !negates_outcome(i + 1) {
            return Some(Negation { start: t.start, cue: t.lower.clone() });
        }
    }
    None
}

/// Outcome nouns a cue may negate without negating a later phrase ("no relief", "without benefit").
const OUTCOME_WORDS: &[&str] =
    &["relief", "improvement", "benefit", "response", "change", "help", "success", "lasting", "significant", "further"];
/// Words that open a new clause after a comma ("No fever, has foot drop").
const CLAUSE_STARTERS: &[&str] = &[
    "has", "have", "had", "reports", "reported", "notes", "noted", "shows", "showed", "show", "is", "was", "are",
    "were", "with", "now", "presents", "complains", "endorses", "describes", "admits", "exam", "examination",
    "found", "demonstrates", "but",
];

/// Where a negation cue may start: after the last `;` before `at`, or after the last comma that
/// opens a new clause (a list like "denies fever, chills or foot drop" stays in scope).
fn negation_scope_start(text: &str, sentence: Range, at: usize) -> usize {
    let mut start = text[sentence.0..at].rfind(';').map_or(sentence.0, |p| sentence.0 + p + 1);
    let commas: Vec<usize> = text[start..at].match_indices(',').map(|(p, _)| start + p).collect();
    for c in commas.into_iter().rev() {
        if tokens(text, (c + 1, at)).iter().any(|t| CLAUSE_STARTERS.contains(&t.lower.as_str())) {
            start = c + 1;
            break;
        }
    }
    start
}

/// The clause around `r` inside `sentence`: bounded by `,` and `;`.
pub fn clause(text: &str, sentence: Range, r: Range) -> Range {
    let is_b = |c: char| c == ',' || c == ';';
    let s = text[sentence.0..r.0.max(sentence.0)].rfind(is_b).map_or(sentence.0, |p| sentence.0 + p + 1);
    let e = text[r.1.min(sentence.1)..sentence.1].find(is_b).map_or(sentence.1, |p| r.1 + p);
    (s, e)
}

/// How a mention is asserted, beyond a negation cue before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Modality {
    Asserted,
    /// Planned, ordered, recommended, pending: not evidence that it happened.
    Hypothetical(String),
    /// Negated after the phrase ("x-ray not yet performed"); `end` closes the negated span.
    NegatedAfter { end: usize, cue: String },
}

const PRE_HYPOTHETICAL: &[&str] = &[
    "will", "would", "plan", "plans", "planning", "planned", "start", "begin", "schedule", "scheduled",
    "recommend", "recommended", "recommends", "consider", "considering", "order", "ordered", "request",
    "requested", "pending", "might", "should", "candidate", "if",
];
const POST_HYPOTHETICAL: &[&str] = &["pending", "ordered", "scheduled", "planned", "recommended", "requested"];
const POST_NEGATION: &[&str] = &["never", "declined", "deferred", "refused", "cancelled", "canceled"];
const NOT_DONE: &[&str] =
    &["yet", "done", "completed", "performed", "started", "attended", "obtained", "available", "been", "scheduled", "tried"];
/// A result in the same clause means an "ordered" study did happen ("ordered x-ray showed ...").
const RESULT_WORDS: &[&str] =
    &["showed", "shows", "show", "revealed", "reveals", "demonstrated", "demonstrates", "found", "findings", "completed", "done", "performed"];
const PRE_HYPO_WINDOW: usize = 6;
const POST_WINDOW: usize = 4;

/// Classify a mention `occ` (byte range) for duration, recency and phrase rules.
pub fn modality(text: &str, sentence: Range, occ: Range) -> Modality {
    let cl = clause(text, sentence, occ);
    let after = tokens(text, (occ.1, cl.1));
    let after = &after[..after.len().min(POST_WINDOW)];
    for (i, t) in after.iter().enumerate() {
        let w = t.lower.as_str();
        if w == "not" {
            if let Some(n) = after.get(i + 1).filter(|n| NOT_DONE.contains(&n.lower.as_str())) {
                return Modality::NegatedAfter { end: n.end, cue: format!("not {}", n.lower) };
            }
        }
        if POST_NEGATION.contains(&w) {
            return Modality::NegatedAfter { end: t.end, cue: t.lower.clone() };
        }
    }
    let has_result = tokens(text, cl).iter().any(|t| RESULT_WORDS.contains(&t.lower.as_str()));
    if has_result {
        return Modality::Asserted;
    }
    if let Some(t) = after.iter().find(|t| POST_HYPOTHETICAL.contains(&t.lower.as_str())) {
        return Modality::Hypothetical(t.lower.clone());
    }
    let before = tokens(text, (cl.0, occ.0.max(cl.0)));
    let lo = before.len().saturating_sub(PRE_HYPO_WINDOW);
    match before[lo..].iter().rev().find(|t| PRE_HYPOTHETICAL.contains(&t.lower.as_str())) {
        Some(t) => Modality::Hypothetical(t.lower.clone()),
        None => Modality::Asserted,
    }
}

// ------------------------------------------------------------------ numbers

/// A number after a label: byte span (label start .. number/unit end) and value in thousandths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberHit {
    pub start: usize,
    pub end: usize,
    pub milli: i64,
}

/// Max words allowed between a label and its number ("BMI of 42", "AHI was 18").
const NUMBER_GAP_WORDS: usize = 3;

/// First number after the label occurrence `label` in `sentence`, with `unit` right after it when
/// set. `None` when no number follows closely or the unit is missing.
pub fn number_after(text: &str, sentence: Range, label: Range, unit: Option<&str>) -> Option<NumberHit> {
    // "Goal BMI under 40", "target AHI below 5": a target, not a measurement.
    let cl = clause(text, sentence, label);
    let pre = tokens(text, (cl.0, label.0));
    if pre[pre.len().saturating_sub(3)..].iter().any(|t| GOAL_WORDS.contains(&t.lower.as_str())) {
        return None;
    }
    let date_hits = dates(text, sentence);
    let rest = &text[label.1..sentence.1];
    let mut words = 0usize;
    let mut prev_word = false;
    let mut skip_to = 0usize;
    let mut num_at: Option<usize> = None;
    let mut prev_lower = String::new();
    let mut cur_word = String::new();
    for (i, c) in rest.char_indices() {
        let abs = label.1 + i;
        if abs < skip_to {
            continue;
        }
        if let Some(d) = date_hits.iter().find(|d| d.start == abs) {
            skip_to = d.end; // "BMI on 10/14/2026 was 42": skip the date
            prev_word = false;
            continue;
        }
        if c.is_ascii_digit() {
            if prev_word {
                return None; // digit glued to a word ("B12")
            }
            // a bare year after "in"/"since" ("BMI in 2020 was 44")
            let digits: String = rest[i..].chars().take_while(char::is_ascii_digit).collect();
            let year = digits.len() == 4 && digits.starts_with(['1', '2']);
            if year && ["in", "since", "from", "during"].contains(&prev_lower.as_str()) {
                skip_to = abs + 4;
                continue;
            }
            num_at = Some(i);
            break;
        }
        if c.is_alphanumeric() {
            if !prev_word {
                words += 1;
                if words > NUMBER_GAP_WORDS {
                    return None;
                }
                cur_word.clear();
            }
            cur_word.extend(c.to_lowercase());
            prev_word = true;
        } else {
            if prev_word {
                if GOAL_WORDS.contains(&cur_word.as_str()) {
                    return None; // "BMI goal of 30"
                }
                prev_lower = std::mem::take(&mut cur_word);
            }
            prev_word = false;
        }
    }
    let n0 = label.1 + num_at?;
    let (milli, n_end) = parse_decimal(text, n0)?;
    let end = match unit {
        None => n_end,
        Some(u) => {
            let after = &text[n_end..sentence.1];
            let skipped = after.len() - after.trim_start().len();
            let found = find_prefix_ci(&text[n_end + skipped..sentence.1], u)?;
            n_end + skipped + found
        }
    };
    Some(NumberHit { start: label.0, end, milli })
}

const GOAL_WORDS: &[&str] = &["goal", "goals", "target", "targeted", "aim", "desired"];

/// Parse `\d{1,12}(\.\d+)?` at `at` into thousandths (extra decimals truncated).
pub fn parse_decimal(text: &str, at: usize) -> Option<(i64, usize)> {
    let b = text.as_bytes();
    let mut i = at;
    let mut int: i64 = 0;
    let mut digits = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        if digits >= 12 {
            return None;
        }
        int = int * 10 + i64::from(b[i] - b'0');
        digits += 1;
        i += 1;
    }
    if digits == 0 {
        return None;
    }
    if i < b.len() && i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
        i += 1;
        let mut frac: i64 = 0;
        let mut fd = 0;
        while i < b.len() && b[i].is_ascii_digit() {
            if fd < 3 {
                frac = frac * 10 + i64::from(b[i] - b'0');
                fd += 1;
            }
            i += 1;
        }
        while fd < 3 {
            frac *= 10;
            fd += 1;
        }
        return Some((int * 1000 + frac, i));
    }
    Some((int * 1000, i))
}

/// Byte length of `s`'s prefix matching `prefix` case-insensitively (word-bounded at the end
/// when the prefix ends with a word character).
fn find_prefix_ci(s: &str, prefix: &str) -> Option<usize> {
    let pat = normalize_phrase(prefix);
    if pat.is_empty() {
        return None;
    }
    let end = match_at(s, 0, &pat)?;
    if pat.last().is_some_and(|c| is_word_char(*c)) && s[end..].chars().next().is_some_and(is_word_char) {
        return None;
    }
    Some(end)
}

/// Thousandths -> "42.3" / "40".
pub fn fmt_milli(m: i64) -> String {
    let sign = if m < 0 { "-" } else { "" };
    let a = m.unsigned_abs();
    let (i, f) = (a / 1000, a % 1000);
    if f == 0 {
        return format!("{sign}{i}");
    }
    let fs = format!("{f:03}");
    format!("{sign}{i}.{}", fs.trim_end_matches('0'))
}

// ------------------------------------------------------------------ durations

/// "6 weeks", "six-week", "3 months", "12 wks".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurationHit {
    pub start: usize,
    pub end: usize,
    pub count: i64,
    pub months: bool,
}

impl DurationHit {
    pub fn days(&self) -> i64 {
        self.count * if self.months { 30 } else { 7 }
    }
    pub fn label(&self) -> String {
        let unit = match (self.months, self.count == 1) {
            (true, true) => "month",
            (true, false) => "months",
            (false, true) => "week",
            (false, false) => "weeks",
        };
        format!("{} {unit}", self.count)
    }
}

const WEEK_WORDS: &[&str] = &["week", "weeks", "wk", "wks"];
const MONTH_WORDS: &[&str] = &["month", "months", "mo", "mos"];
const NUMBER_WORDS: &[(&str, i64)] = &[
    ("a", 1), ("an", 1), ("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6),
    ("seven", 7), ("eight", 8), ("nine", 9), ("ten", 10), ("eleven", 11), ("twelve", 12),
    ("thirteen", 13), ("fourteen", 14), ("fifteen", 15), ("sixteen", 16), ("eighteen", 18),
    ("twenty", 20), ("twenty-four", 24), ("several", 0),
];

pub fn durations(text: &str, sentence: Range) -> Vec<DurationHit> {
    let toks = tokens(text, sentence);
    let mut out = Vec::new();
    for i in 1..toks.len() {
        let unit = &toks[i];
        let months = if WEEK_WORDS.contains(&unit.lower.as_str()) {
            false
        } else if MONTH_WORDS.contains(&unit.lower.as_str()) {
            true
        } else {
            continue;
        };
        let num = &toks[i - 1];
        let gap = &text[num.end..unit.start];
        if gap.len() > 2 || !gap.chars().all(|c| c == ' ' || c == '-') {
            continue;
        }
        let compound = (i >= 2 && &text[toks[i - 2].end..num.start] == "-")
            .then(|| word_number(&format!("{}-{}", toks[i - 2].lower, num.lower)))
            .flatten()
            .map(|n| (n, toks[i - 2].start));
        let hit = if num.lower.bytes().all(|b| b.is_ascii_digit()) && num.lower.len() <= 3 {
            num.lower.parse::<i64>().ok().map(|n| (n, num.start))
        } else {
            compound.or_else(|| word_number(&num.lower).map(|n| (n, num.start)))
        };
        if let Some((count, start)) = hit.filter(|(n, _)| *n > 0) {
            out.push(DurationHit { start, end: unit.end, count, months });
        }
    }
    out.retain(|d| d.count > 0);
    out
}

fn word_number(w: &str) -> Option<i64> {
    NUMBER_WORDS.iter().find(|(k, _)| *k == w).map(|(_, v)| *v)
}

// ------------------------------------------------------------------ dates

const MONTHS: &[&str] = &["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

fn month_of(word: &str) -> Option<u32> {
    if word.len() < 3 {
        return None;
    }
    let full = [
        "january", "february", "march", "april", "may", "june", "july", "august", "september", "october",
        "november", "december",
    ];
    let w = word.trim_end_matches('.');
    if w == "sept" {
        return Some(9);
    }
    MONTHS
        .iter()
        .zip(full.iter())
        .position(|(abbr, f)| w == *abbr || w == *f)
        .map(|p| p as u32 + 1)
}

/// A date mentioned in text (day 1 when only month and year are given).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateHit {
    pub start: usize,
    pub end: usize,
    pub date: NaiveDate,
}

/// Dates in `range`: 2026-10-14, 2026-10, 10/14/2026, 10/2026, Oct 14, 2026, October 2026.
pub fn dates(text: &str, range: Range) -> Vec<DateHit> {
    let toks = tokens(text, range);
    let mut out = Vec::new();
    let mut i = 0usize;
    let sep = |a: &Token, b: &Token| -> &str { &text[a.end..b.start] };
    let is_num = |t: &Token, min: usize, max: usize| {
        t.lower.len() >= min && t.lower.len() <= max && t.lower.bytes().all(|b| b.is_ascii_digit())
    };
    let num = |t: &Token| t.lower.parse::<u32>().unwrap_or(0);
    while i < toks.len() {
        let t = &toks[i];
        let next = toks.get(i + 1);
        let next2 = toks.get(i + 2);
        // ISO: YYYY-MM(-DD)
        if is_num(t, 4, 4) {
            if let Some(m) = next.filter(|m| is_num(m, 2, 2) && sep(t, m) == "-") {
                if let Some(d) = next2.filter(|d| is_num(d, 2, 2) && sep(m, d) == "-") {
                    if let Some(date) = NaiveDate::from_ymd_opt(num(t) as i32, num(m), num(d)) {
                        out.push(DateHit { start: t.start, end: d.end, date });
                        i += 3;
                        continue;
                    }
                }
                if let Some(date) = NaiveDate::from_ymd_opt(num(t) as i32, num(m), 1) {
                    out.push(DateHit { start: t.start, end: m.end, date });
                    i += 2;
                    continue;
                }
            }
        }
        // US: M/D/YYYY or M/YYYY
        if is_num(t, 1, 2) {
            if let Some(b) = next.filter(|b| sep(t, b) == "/") {
                if is_num(b, 4, 4) {
                    if let Some(date) = NaiveDate::from_ymd_opt(num(b) as i32, num(t), 1) {
                        out.push(DateHit { start: t.start, end: b.end, date });
                        i += 2;
                        continue;
                    }
                }
                if let Some(y) = next2.filter(|y| is_num(b, 1, 2) && is_num(y, 4, 4) && sep(b, y) == "/") {
                    if let Some(date) = NaiveDate::from_ymd_opt(num(y) as i32, num(t), num(b)) {
                        out.push(DateHit { start: t.start, end: y.end, date });
                        i += 3;
                        continue;
                    }
                }
            }
        }
        // Month [D,] YYYY
        if let Some(m) = month_of(&t.lower) {
            if let Some(y) = next.filter(|y| is_num(y, 4, 4)) {
                if let Some(date) = NaiveDate::from_ymd_opt(num(y) as i32, m, 1) {
                    out.push(DateHit { start: t.start, end: y.end, date });
                    i += 2;
                    continue;
                }
            }
            if let (Some(d), Some(y)) = (next.filter(|d| is_num(d, 1, 2)), next2.filter(|y| is_num(y, 4, 4))) {
                if let Some(date) = NaiveDate::from_ymd_opt(num(y) as i32, m, num(d)) {
                    out.push(DateHit { start: t.start, end: y.end, date });
                    i += 3;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str, r: Range) -> &str {
        &text[r.0..r.1]
    }

    #[test]
    fn utf16_round_trip_with_non_ascii() {
        let t = "Café – 😀 pain";
        assert_eq!(u16_len(t), 14);
        let b = t.find("pain").unwrap();
        let u = byte_to_u16(t, b);
        assert_eq!(u, 10); // C a f é ' ' – ' ' 😀(2) ' '
        assert_eq!(u16_to_byte(t, u), Some(b));
        // 😀 starts at u16 7; 8 is inside the surrogate pair
        assert!(u16_to_byte(t, 7).is_some());
        assert_eq!(u16_to_byte(t, 8), None);
        assert_eq!(u16_to_byte(t, 14), Some(t.len()));
        assert_eq!(u16_to_byte(t, 15), None);
    }

    #[test]
    fn span_checks() {
        let t = "ab😀cd";
        assert_eq!(check_span(t, 0, 2), Ok((0, 2)));
        assert_eq!(check_span(t, 2, 4), Ok((2, 6)));
        assert_eq!(check_span(t, 3, 4), Err(SpanError::SplitsSurrogate));
        assert_eq!(check_span(t, 2, 2), Err(SpanError::Empty));
        assert_eq!(check_span(t, 0, 7), Err(SpanError::OutOfBounds));
        assert_eq!(check_span(&"x".repeat(3000), 0, 2001), Err(SpanError::TooLong));
    }

    #[test]
    fn sentence_split_keeps_decimals() {
        let t = "BMI 42.3 today. Denies pain!\nPlan: MRI?  Next";
        let ss: Vec<&str> = sentences(t).into_iter().map(|r| s(t, r)).collect();
        assert_eq!(ss, vec!["BMI 42.3 today.", "Denies pain!", "Plan: MRI?", "Next"]);
    }

    #[test]
    fn phrase_search_is_case_insensitive_word_bounded_and_whitespace_flexible() {
        let t = "Physical  therapy helped. PT x6. Optimal care. physical therapy";
        let all = (0, t.len());
        let hits: Vec<&str> = find_phrase(t, all, "physical therapy").into_iter().map(|r| s(t, r)).collect();
        assert_eq!(hits, vec!["Physical  therapy", "physical therapy"]);
        assert_eq!(find_phrase(t, all, "PT").len(), 1, "no match inside 'Optimal'");
        let tr = "İstanbul pain";
        assert_eq!(find_phrase(tr, (0, tr.len()), "pain").len(), 1);
    }

    #[test]
    fn negation_window_and_scope() {
        let t = "Patient denies any bowel or bladder dysfunction.";
        let r = (0, t.len());
        let at = find_phrase(t, r, "bowel or bladder dysfunction")[0];
        let n = negation(t, r, at.0).unwrap();
        assert_eq!(n.cue, "denies");
        assert_eq!(&t[n.start..at.1], "denies any bowel or bladder dysfunction");

        let t2 = "No fever but reports foot drop.";
        let at2 = find_phrase(t2, (0, t2.len()), "foot drop")[0];
        assert_eq!(negation(t2, (0, t2.len()), at2.0), None);

        let t3 = "No history of trauma, recent infection, weight loss or foot drop.";
        let at3 = find_phrase(t3, (0, t3.len()), "foot drop")[0];
        assert_eq!(negation(t3, (0, t3.len()), at3.0), None, "cue outside 5-token window");

        let t4 = "Stress test negative for ST depression.";
        let at4 = find_phrase(t4, (0, t4.len()), "ST depression")[0];
        assert_eq!(negation(t4, (0, t4.len()), at4.0).map(|n| n.cue), Some("negative for".into()));
    }

    #[test]
    fn numbers_with_labels_and_units() {
        let t = "Weight stable, BMI of 42.3 kg/m2 and AHI 18 events/hr.";
        let r = (0, t.len());
        let bmi = find_phrase(t, r, "BMI")[0];
        let h = number_after(t, r, bmi, None).unwrap();
        assert_eq!(h.milli, 42_300);
        let ahi = find_phrase(t, r, "AHI")[0];
        let h = number_after(t, r, ahi, Some("events/hr")).unwrap();
        assert_eq!((h.milli, &t[h.start..h.end]), (18_000, "AHI 18 events/hr"));
        assert!(number_after(t, r, ahi, Some("events/min")).is_none());
        assert!(number_after("BMI was not recorded during the visit 40", (0, 40), (0, 3), None).is_none());
        assert_eq!(fmt_milli(42_300), "42.3");
        assert_eq!(fmt_milli(40_000), "40");
        assert_eq!(parse_decimal("7.12345", 0), Some((7_123, 7)));
    }

    #[test]
    fn durations_digits_words_and_hyphens() {
        let t = "Completed six weeks of PT, a 3-month NSAID trial, 12 wks total and twenty-four weeks of diet.";
        let d = durations(t, (0, t.len()));
        let got: Vec<(i64, bool, &str)> = d.iter().map(|h| (h.count, h.months, &t[h.start..h.end])).collect();
        assert_eq!(
            got,
            vec![
                (6, false, "six weeks"),
                (3, true, "3-month"),
                (12, false, "12 wks"),
                (24, false, "twenty-four weeks"),
            ]
        );
        assert_eq!(d[1].days(), 90);
        assert_eq!(d[0].label(), "6 weeks");
    }

    #[test]
    fn date_formats() {
        let t = "X-ray 2026-10-14, MRI 10/2025, echo 3/7/2026, PSG on March 5, 2026 and CT Jan 2024, 2026-02.";
        let got: Vec<String> = dates(t, (0, t.len())).iter().map(|d| d.date.to_string()).collect();
        assert_eq!(got, vec!["2026-10-14", "2025-10-01", "2026-03-07", "2026-03-05", "2024-01-01", "2026-02-01"]);
    }
}
