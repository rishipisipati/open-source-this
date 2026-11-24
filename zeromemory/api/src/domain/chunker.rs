//! Sentence chunker for streaming TTS (ws-protocol section 5): cut the token stream at `. ! ? …`
//! followed by whitespace once the sentence has >= 20 chars (the first sentence: >= 8, so audio
//! starts sooner), or at `, ; :` + whitespace once >= 120 chars, with a hard cut at 250 chars.
//! Offsets are UTF-16 code units into the concatenated token text (what the caption uses).

use zeroize::Zeroizing;

use super::utf16_len;

pub const FIRST_MIN_CHARS: usize = 8;
pub const MIN_CHARS: usize = 20;
pub const SOFT_CUT_CHARS: usize = 120;
pub const HARD_CUT_CHARS: usize = 250;

/// Append to a zeroizing string without letting a reallocation leave the old buffer unzeroed.
pub fn zpush(buf: &mut Zeroizing<String>, s: &str) {
    if buf.len() + s.len() > buf.capacity() {
        let mut grown = Zeroizing::new(String::with_capacity((buf.capacity() * 2).max(buf.len() + s.len()).max(64)));
        grown.push_str(buf);
        grown.push_str(s);
        *buf = grown; // the old allocation is zeroized on drop
    } else {
        buf.push_str(s);
    }
}

/// Byte offset in `s` of UTF-16 offset `off` (clamped to the end).
pub fn utf16_to_byte(s: &str, off: usize) -> usize {
    let mut u = 0;
    for (i, c) in s.char_indices() {
        if u >= off {
            return i;
        }
        u += c.len_utf16();
    }
    s.len()
}

#[derive(Debug)]
pub struct Sentence {
    pub index: usize,
    pub text: Zeroizing<String>,
    /// UTF-16 offset in the full reply text where this sentence ends.
    pub end_utf16: usize,
}

pub struct Chunker {
    buf: Zeroizing<String>,
    consumed_utf16: usize,
    emitted: usize,
}

impl Default for Chunker {
    fn default() -> Self {
        Chunker { buf: Zeroizing::new(String::with_capacity(1024)), consumed_utf16: 0, emitted: 0 }
    }
}

fn is_end(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…')
}

fn is_soft(c: char) -> bool {
    matches!(c, ',' | ';' | ':')
}

impl Chunker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add streamed text; returns every sentence completed by it.
    pub fn push(&mut self, token: &str) -> Vec<Sentence> {
        zpush(&mut self.buf, token);
        let mut out = Vec::new();
        while let Some(cut) = self.find_cut() {
            if let Some(s) = self.take(cut) {
                out.push(s);
            }
        }
        out
    }

    /// End of stream: the remainder (if any) is the last sentence.
    pub fn finish(&mut self) -> Option<Sentence> {
        let len = self.buf.len();
        self.take(len)
    }

    fn find_cut(&self) -> Option<usize> {
        let min = if self.emitted == 0 { FIRST_MIN_CHARS } else { MIN_CHARS };
        let s: &str = &self.buf;
        let mut last_ws: Option<usize> = None;
        let mut iter = s.char_indices().peekable();
        let mut n = 0usize;
        while let Some((i, c)) = iter.next() {
            n += 1;
            let next_ws = iter.peek().is_some_and(|(_, d)| d.is_whitespace());
            let end = i + c.len_utf8();
            if next_ws && is_end(c) && n >= min {
                return Some(end);
            }
            if next_ws && is_soft(c) && n >= SOFT_CUT_CHARS {
                return Some(end);
            }
            if c.is_whitespace() && n > 1 {
                last_ws = Some(i);
            }
            if n >= HARD_CUT_CHARS {
                return Some(last_ws.unwrap_or(end));
            }
        }
        None
    }

    /// Split off `buf[..cut]` as a sentence; strips surrounding whitespace, keeps offsets exact.
    fn take(&mut self, cut: usize) -> Option<Sentence> {
        let head = &self.buf[..cut];
        let lead = head.len() - head.trim_start().len();
        let body = head.trim();
        let result = if body.is_empty() {
            None
        } else {
            let end_utf16 = self.consumed_utf16 + utf16_len(&head[..lead]) + utf16_len(body);
            let s = Sentence { index: self.emitted, text: Zeroizing::new(body.to_string()), end_utf16 };
            self.emitted += 1;
            Some(s)
        };
        self.consumed_utf16 += utf16_len(head);
        let mut rest = Zeroizing::new(String::with_capacity(self.buf.capacity()));
        rest.push_str(&self.buf[cut..]);
        self.buf = rest;
        result
    }

    pub fn emitted(&self) -> usize {
        self.emitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(words: &str) -> (Vec<Sentence>, Option<Sentence>) {
        let mut c = Chunker::new();
        let mut out = Vec::new();
        for w in words.split_inclusive(' ') {
            out.extend(c.push(w));
        }
        let last = c.finish();
        (out, last)
    }

    #[test]
    fn first_sentence_cuts_early_then_twenty_chars() {
        let text = "Welcome in. Sit. This is a quiet place to talk. Nothing stays.";
        let (s, last) = feed(text);
        let texts: Vec<&str> = s.iter().map(|x| x.text.as_str()).collect();
        // "Sit." is too short (< 20 chars) to stand alone, so it joins the next sentence.
        assert_eq!(texts, vec!["Welcome in.", "Sit. This is a quiet place to talk."]);
        let last = last.unwrap();
        assert_eq!(last.text.as_str(), "Nothing stays.");
        assert_eq!(last.end_utf16, utf16_len(text));
        assert_eq!(&text[..s[0].end_utf16], "Welcome in.");
        assert_eq!(&text[..s[1].end_utf16], "Welcome in. Sit. This is a quiet place to talk.");
    }

    #[test]
    fn no_cut_without_following_whitespace() {
        let mut c = Chunker::new();
        assert!(c.push("Version 3.5 is").is_empty());
        assert!(c.push(" here now!").is_empty());
        let s = c.push(" Then");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].text.as_str(), "Version 3.5 is here now!");
    }

    #[test]
    fn soft_and_hard_cuts() {
        let long_clause = "word ".repeat(26); // 130 chars
        let text = format!("{long_clause}and then, more words follow");
        let (s, _) = feed(&text);
        assert_eq!(s.len(), 1);
        assert!(s[0].text.ends_with("then,"));
        let (s, last) = feed(&"abcdefghi ".repeat(40));
        assert!(!s.is_empty());
        assert!(s.iter().all(|x| x.text.chars().count() <= HARD_CUT_CHARS));
        assert!(last.is_some());
    }

    #[test]
    fn utf16_offsets_with_emoji() {
        let text = "Hi \u{1F600} friend! You are here now.";
        let (s, last) = feed(text);
        assert_eq!(s[0].text.as_str(), "Hi \u{1F600} friend!");
        assert_eq!(s[0].end_utf16, 13);
        assert_eq!(utf16_to_byte(text, s[0].end_utf16), "Hi \u{1F600} friend!".len());
        assert_eq!(last.unwrap().end_utf16, utf16_len(text));
    }

    #[test]
    fn zpush_grows_by_replacement() {
        let mut z = Zeroizing::new(String::with_capacity(4));
        zpush(&mut z, "abc");
        zpush(&mut z, "defgh");
        assert_eq!(z.as_str(), "abcdefgh");
    }
}
