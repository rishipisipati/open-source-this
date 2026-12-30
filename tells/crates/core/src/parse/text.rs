//! Text → features. The only place message text is looked at. Nothing here keeps text:
//! callers get counts and flags, and owner tokens through a callback.

use crate::model::flags;

pub struct Features {
    pub len: u16,
    pub words: u16,
    pub flags: u16,
    pub emoji: u8,
}

pub fn features(text: &str) -> Features {
    let mut f = 0u16;
    if text.contains(['?', '？', '¿']) {
        f |= flags::QUESTION;
    }
    if text.contains("http://") || text.contains("https://") || text.contains("www.") {
        f |= flags::LINK;
    }
    let mut emoji = 0usize;
    for_each_emoji(text, |_| emoji += 1);
    if emoji > 0 {
        f |= flags::HAS_EMOJI;
    }
    Features {
        len: text.chars().count().min(u16::MAX as usize) as u16,
        words: text.split_whitespace().count().min(u16::MAX as usize) as u16,
        flags: f,
        emoji: emoji.min(255) as u8,
    }
}

/// Extended-pictographic approximation without a Unicode table crate.
pub fn is_emoji_base(c: char) -> bool {
    matches!(
        u32::from(c),
        0x1F000..=0x1F3FA
            | 0x1F400..=0x1FAFF
            | 0x2600..=0x27BF
            | 0x2B05..=0x2B55
            | 0x231A..=0x23FF
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
    )
}

fn is_modifier(c: char) -> bool {
    matches!(u32::from(c), 0xFE0F | 0xFE0E | 0x1F3FB..=0x1F3FF | 0x20E3 | 0xE0020..=0xE007F)
}

fn is_regional(c: char) -> bool {
    matches!(u32::from(c), 0x1F1E6..=0x1F1FF)
}

/// Calls `f` with each emoji cluster (base + modifiers + ZWJ sequences; flag pairs).
pub fn for_each_emoji(text: &str, mut f: impl FnMut(&str)) {
    let b = text.as_bytes();
    let mut it = text.char_indices().peekable();
    while let Some((start, c)) = it.next() {
        if !is_emoji_base(c) {
            continue;
        }
        let mut end = start + c.len_utf8();
        if is_regional(c) {
            if let Some(&(i, n)) = it.peek()
                && is_regional(n)
            {
                end = i + n.len_utf8();
                it.next();
            }
            f(&text[start..end]);
            continue;
        }
        loop {
            match it.peek() {
                Some(&(i, n)) if is_modifier(n) => {
                    end = i + n.len_utf8();
                    it.next();
                }
                Some(&(i, '\u{200D}')) => {
                    // ZWJ: join only if an emoji follows.
                    let after = i + 3;
                    match text.get(after..).and_then(|s| s.chars().next()) {
                        Some(n) if is_emoji_base(n) => {
                            it.next();
                            it.next();
                            end = after + n.len_utf8();
                        }
                        _ => break,
                    }
                }
                _ => break,
            }
        }
        debug_assert!(end <= b.len());
        f(&text[start..end]);
    }
}

/// English stopwords never counted as "your words". (Proposed to move to config.rs.)
pub const STOPWORDS: &[&str] = &[
    "a", "about", "after", "again", "all", "am", "an", "and", "any", "are", "as", "at", "be", "been", "but",
    "by", "can", "could", "did", "do", "does", "for", "from", "get", "got", "had", "has", "have", "he",
    "her", "him", "his", "how", "i", "i'm", "if", "in", "into", "is", "it", "it's", "its", "just", "me",
    "my", "no", "not", "of", "oh", "ok", "on", "or", "our", "out", "she", "so", "than", "that", "the",
    "their", "them", "then", "there", "they", "this", "to", "too", "up", "us", "was", "we", "were",
    "what", "when", "where", "which", "who", "will", "with", "would", "you", "your", "yes", "don't",
    "that's", "there's", "i'll", "you're", "we're", "can't", "im", "dont", "also", "very", "now",
];

/// Owner vocabulary tokens: lowercase words (letters, digits, apostrophes; 2..=max chars;
/// not all digits; no stopwords) and emoji clusters. Whitespace-separated chunks holding
/// '@', "://" or "www." are dropped whole, so emails and URLs never become tokens.
pub fn tokens(text: &str, max_chars: usize, mut f: impl FnMut(&str)) {
    let mut word = String::new();
    for chunk in text.split_whitespace() {
        if chunk.contains('@') || chunk.contains("://") || chunk.contains("www.") {
            continue;
        }
        for_each_emoji(chunk, &mut f);
        let mut flush = |w: &mut String| {
            let t = w.trim_matches('\'');
            let n = t.chars().count();
            if n >= 2 && n <= max_chars && !t.chars().all(|c| c.is_ascii_digit()) && !STOPWORDS.contains(&t) {
                f(t);
            }
            w.clear();
        };
        for c in chunk.chars() {
            if c.is_alphanumeric() {
                word.extend(c.to_lowercase());
            } else if c == '\'' || c == '’' {
                word.push('\'');
            } else {
                flush(&mut word);
            }
        }
        flush(&mut word);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_clusters() {
        let mut v = Vec::new();
        for_each_emoji("hi 😆👍🏽 👨‍👩‍👧 🇵🇹 ❤️ é", |e| v.push(e.to_owned()));
        assert_eq!(v, ["😆", "👍🏽", "👨‍👩‍👧", "🇵🇹", "❤️"]);
    }

    #[test]
    fn features_basic() {
        let f = features("Vamos correr amanhã? 🏃");
        assert_eq!(f.words, 4);
        assert!(f.flags & flags::QUESTION != 0 && f.flags & flags::HAS_EMOJI != 0);
        assert_eq!(f.emoji, 1);
    }

    #[test]
    fn tokens_skip_emails_numbers_stopwords() {
        let mut v = Vec::new();
        tokens("The CLAY is ready ines@example.com 912345678 don't Søren's kiln 🔥", 24, |t| v.push(t.to_owned()));
        assert_eq!(v, ["clay", "ready", "søren's", "kiln", "🔥"]);
    }
}
