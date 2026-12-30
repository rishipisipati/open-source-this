//! Topic keyword table used to compare Meta's interest labels with what you liked/followed.
//! Matching is by whole lowercase word (or word prefix for stems marked with '*').
//! PROPOSED (changes.md): move into config.rs next to the other thresholds.

pub const TOPICS: &[(&str, &[&str])] = &[
    (
        "running",
        &["run", "running", "runner*", "runs", "marathon*", "5k", "10k", "jogging", "trail", "parkrun", "ultra"],
    ),
    ("ceramics", &["ceramic*", "pottery", "potter*", "clay", "kiln", "glaze*", "stoneware", "porcelain", "throwing"]),
    ("cycling", &["cycling", "cyclist*", "bike*", "bicycle*", "velo"]),
    ("photography", &["photo*", "camera*", "film", "darkroom"]),
    ("cooking", &["cooking", "recipe*", "kitchen*", "chef*", "baking", "bakery", "bread", "sourdough"]),
    ("coffee", &["coffee", "espresso", "roaster*", "barista*", "cafe", "café"]),
    ("music", &["music", "band", "jazz", "concert*", "vinyl", "guitar*", "piano", "choir"]),
    ("books", &["book*", "reading", "library", "novel*", "poetry", "bookshop*"]),
    ("travel", &["travel*", "trip*", "flight*", "hostel*", "backpack*"]),
    ("hiking", &["hiking", "hike*", "mountain*", "climbing", "outdoor*"]),
    ("surfing", &["surf*"]),
    ("yoga", &["yoga", "pilates", "meditation"]),
    ("gardening", &["garden*", "plant*", "allotment*"]),
    ("football", &["football", "soccer", "futebol"]),
    ("film", &["cinema", "movie*", "films"]),
    ("gaming", &["gaming", "game*", "esports"]),
    ("fashion", &["fashion", "vintage", "thrift*", "clothing"]),
    ("design", &["design*", "typography", "illustration*"]),
    ("art", &["art", "arts", "gallery", "museum*", "painting*"]),
    ("swimming", &["swim*", "pool"]),
    ("dogs", &["dog*", "puppy", "puppies"]),
    ("cats", &["cat", "cats", "kitten*"]),
];

/// Lowercase alphanumeric words of a label (accents kept).
pub fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

fn word_matches(word: &str, kw: &str) -> bool {
    match kw.strip_suffix('*') {
        Some(stem) => word.starts_with(stem),
        None => word == kw,
    }
}

/// Topic index whose keywords match any word of `label`. First topic in table order wins.
pub fn topic_of(label: &str) -> Option<usize> {
    let ws = words(label);
    // The topic name itself counts (e.g. interest "Running").
    TOPICS.iter().position(|(name, kws)| ws.iter().any(|w| w == name || kws.iter().any(|k| word_matches(w, k))))
}

/// Do `target`'s words contain any of `kws` (plain words, no stems)?
pub fn target_mentions(target_words: &[String], kws: &[String]) -> bool {
    target_words.iter().any(|w| kws.iter().any(|k| w == k))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn topics_match() {
        assert_eq!(topic_of("Running").map(|i| TOPICS[i].0), Some("running"));
        assert_eq!(topic_of("Lisbon Trail Runners").map(|i| TOPICS[i].0), Some("running"));
        assert_eq!(topic_of("Clay Studio Alfama").map(|i| TOPICS[i].0), Some("ceramics"));
        assert_eq!(topic_of("Accounting software"), None);
    }
}
