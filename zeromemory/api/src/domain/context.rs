//! In-RAM context window with a token cap: the system prompt is always kept, the oldest messages
//! are dropped first (and zeroized), and the newest message always stays. Tokens are estimated as
//! chars / 4 (rounded up); local mode reports Ollama's own counts in the receipt instead.

use std::collections::VecDeque;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

#[derive(Clone)]
pub struct Msg {
    pub role: Role,
    pub content: Zeroizing<String>,
}

pub fn est_tokens(s: &str) -> usize {
    s.chars().count().div_ceil(4)
}

pub struct ContextWindow {
    system: Zeroizing<String>,
    msgs: VecDeque<Msg>,
    cap_tokens: usize,
    reserve_tokens: usize,
}

impl ContextWindow {
    pub fn new(system: Zeroizing<String>, cap_tokens: usize) -> Self {
        ContextWindow { system, msgs: VecDeque::with_capacity(64), cap_tokens, reserve_tokens: (cap_tokens / 4).min(512) }
    }
    pub fn cap_tokens(&self) -> usize {
        self.cap_tokens
    }
    pub fn push(&mut self, role: Role, content: Zeroizing<String>) {
        self.msgs.push_back(Msg { role, content });
        self.trim();
    }
    fn trim(&mut self) {
        let budget = self.cap_tokens.saturating_sub(self.reserve_tokens);
        while self.tokens() > budget && self.msgs.len() > 1 {
            // Dropped message: its Zeroizing content is zeroed here.
            self.msgs.pop_front();
        }
    }
    pub fn tokens(&self) -> usize {
        est_tokens(&self.system) + self.msgs.iter().map(|m| est_tokens(&m.content)).sum::<usize>()
    }
    pub fn bytes(&self) -> usize {
        self.system.len() + self.msgs.iter().map(|m| m.content.len()).sum::<usize>()
    }
    pub fn len(&self) -> usize {
        self.msgs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.msgs.is_empty()
    }
    /// Copy for one LLM request (system first). The copy is zeroized when the request drops it.
    pub fn snapshot(&self) -> Vec<Msg> {
        let mut v = Vec::with_capacity(self.msgs.len() + 1);
        v.push(Msg { role: Role::System, content: self.system.clone() });
        v.extend(self.msgs.iter().cloned());
        v
    }
    /// W5: count, then zeroize every message and the system prompt copy. Returns the token count.
    pub fn wipe(&mut self) -> usize {
        let t = self.tokens();
        self.msgs.clear();
        self.system = Zeroizing::new(String::new());
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn z(s: &str) -> Zeroizing<String> {
        Zeroizing::new(s.to_string())
    }

    #[test]
    fn keeps_system_and_drops_oldest() {
        let mut c = ContextWindow::new(z(&"s".repeat(400)), 512); // system = 100 tokens, budget 384
        for i in 0..20 {
            c.push(if i % 2 == 0 { Role::User } else { Role::Assistant }, z(&"x".repeat(80)));
        }
        assert!(c.tokens() <= 384, "{}", c.tokens());
        let snap = c.snapshot();
        assert_eq!(snap[0].role, Role::System);
        assert_eq!(snap.len(), c.len() + 1);
        assert_eq!(c.len(), 14);
        let t = c.tokens();
        assert_eq!(c.wipe(), t);
        assert!(c.is_empty());
        assert_eq!(c.bytes(), 0);
    }

    #[test]
    fn newest_message_always_stays() {
        let mut c = ContextWindow::new(z("sys"), 512);
        c.push(Role::User, z(&"y".repeat(10_000)));
        assert_eq!(c.len(), 1);
        assert_eq!(est_tokens("abcde"), 2);
    }
}
