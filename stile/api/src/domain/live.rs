//! Class live flags, computed at read time from a problem's counters.

pub const ACTIVE_WINDOW_SECONDS: i64 = 1800;
pub const IDLE_AFTER_SECONDS: i64 = 120;
pub const STRUGGLING_ERRORS: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    None,
    Struggling,
    Idle,
}

impl Flag {
    pub fn code(self) -> &'static str {
        match self {
            Flag::None => "none",
            Flag::Struggling => "struggling",
            Flag::Idle => "idle",
        }
    }
}

/// Struggling (>= 3 errors or a bottom-out hint) wins over idle (no event for 120 s). Both
/// describe an open problem: a solved problem carries no flag.
pub fn flag(solved: bool, errors: i32, bottom_out: bool, idle_seconds: i64) -> Flag {
    if solved {
        Flag::None
    } else if errors >= STRUGGLING_ERRORS || bottom_out {
        Flag::Struggling
    } else if idle_seconds >= IDLE_AFTER_SECONDS {
        Flag::Idle
    } else {
        Flag::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags() {
        assert_eq!(flag(false, 3, false, 5), Flag::Struggling);
        assert_eq!(flag(false, 0, true, 500), Flag::Struggling);
        assert_eq!(flag(false, 2, false, 120), Flag::Idle);
        assert_eq!(flag(false, 2, false, 119), Flag::None);
        assert_eq!(flag(true, 5, true, 900), Flag::None);
    }
}
