//! Voice parameter rules (ADR section 8).

/// Effective Chatterbox exaggeration: clamp(voice x (0.5 + expressiveness), 0.25, 2.0), 2 dp.
pub fn effective_exaggeration(voice_exaggeration: f64, expressiveness: f64) -> f64 {
    super::round2((voice_exaggeration * (0.5 + expressiveness.clamp(0.0, 1.0))).clamp(0.25, 2.0))
}

/// The fixed preview sentence (GET /api/voices/{id}/preview).
pub const PREVIEW_TEXT: &str = "I will not remember this.";

/// Default name for the n-th clone: the smallest "Cloned voice N" not already taken.
pub fn default_clone_name(taken: &[String]) -> String {
    let lower: Vec<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    (1..)
        .map(|n| format!("Cloned voice {n}"))
        .find(|c| !lower.contains(&c.to_lowercase()))
        .unwrap_or_else(|| "Cloned voice".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exaggeration_scaling() {
        assert_eq!(effective_exaggeration(0.5, 0.5), 0.5);
        assert_eq!(effective_exaggeration(1.2, 1.0), 1.8);
        assert_eq!(effective_exaggeration(0.3, 0.0), 0.25);
        assert_eq!(effective_exaggeration(1.5, 1.0), 2.0);
    }

    #[test]
    fn clone_names() {
        assert_eq!(default_clone_name(&[]), "Cloned voice 1");
        assert_eq!(default_clone_name(&["cloned voice 1".into(), "Other".into()]), "Cloned voice 2");
    }
}
