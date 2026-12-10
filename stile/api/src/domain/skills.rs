//! Shared enums of the contract: SkillCode (8 knowledge components), StepKind, RejectReason.
//! Skill ids are stable: the 0002 migration inserts them in this order (1..8); boot verifies it.

macro_rules! code_enum {
    ($name:ident { $($var:ident = $code:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name { $($var),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var),+];
            pub fn code(self) -> &'static str {
                match self { $($name::$var => $code),+ }
            }
            pub fn from_code(s: &str) -> Option<Self> {
                match s { $($code => Some($name::$var),)+ _ => None }
            }
        }
    };
}

code_enum!(SkillCode {
    AddSubConstant = "add_sub_constant",
    DivideCoefficient = "divide_coefficient",
    DivideNegative = "divide_negative",
    Distribute = "distribute",
    CombineLikeTerms = "combine_like_terms",
    MoveVariableTerm = "move_variable_term",
    SimplifyConstants = "simplify_constants",
    StateSolution = "state_solution",
});

impl SkillCode {
    /// 0-based index (array slot).
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
    /// Database id (insert order of the 0002 migration).
    pub fn id(self) -> i64 {
        self.index() as i64 + 1
    }
    pub fn from_id(id: i64) -> Option<Self> {
        usize::try_from(id - 1).ok().and_then(|i| Self::ALL.get(i).copied())
    }
    pub fn name(self) -> &'static str {
        match self {
            SkillCode::AddSubConstant => "Add or subtract a constant",
            SkillCode::DivideCoefficient => "Divide by the coefficient",
            SkillCode::DivideNegative => "Divide by a negative coefficient",
            SkillCode::Distribute => "Distribute",
            SkillCode::CombineLikeTerms => "Combine like terms",
            SkillCode::MoveVariableTerm => "Move a variable term",
            SkillCode::SimplifyConstants => "Simplify fractions and constants",
            SkillCode::StateSolution => "State the solution",
        }
    }
}

code_enum!(StepKind {
    AddConstant = "add_constant",
    AddXTerm = "add_x_term",
    MultiplyBoth = "multiply_both",
    DivideBoth = "divide_both",
    Distribute = "distribute",
    CombineLikeTerms = "combine_like_terms",
    Simplify = "simplify",
    Multi = "multi",
    Solved = "solved",
});

impl StepKind {
    /// Human step name shown next to an accepted line.
    pub fn name(self) -> &'static str {
        match self {
            StepKind::AddConstant => "Move a constant",
            StepKind::AddXTerm => "Move an x term",
            StepKind::MultiplyBoth => "Multiply both sides",
            StepKind::DivideBoth => "Divide both sides",
            StepKind::Distribute => "Distribute",
            StepKind::CombineLikeTerms => "Combine like terms",
            StepKind::Simplify => "Simplify",
            StepKind::Multi => "Several steps at once",
            StepKind::Solved => "Solved",
        }
    }
}

code_enum!(RejectReason {
    SignFlipOneSide = "sign_flip_one_side",
    OneSideOnly = "one_side_only",
    DividedOneTerm = "divided_one_term",
    PartialDistribution = "partial_distribution",
    CombinedUnlikeTerms = "combined_unlike_terms",
    MultipliedInsteadOfDivided = "multiplied_instead_of_divided",
    DroppedNegativeCoefficient = "dropped_negative_coefficient",
    NotEquivalent = "not_equivalent",
    NoProgress = "no_progress",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_codes_round_trip() {
        for (i, s) in SkillCode::ALL.iter().enumerate() {
            assert_eq!(s.id(), i as i64 + 1);
            assert_eq!(SkillCode::from_id(s.id()), Some(*s));
            assert_eq!(SkillCode::from_code(s.code()), Some(*s));
        }
        assert_eq!(SkillCode::from_id(9), None);
        assert_eq!(SkillCode::from_id(0), None);
        assert_eq!(StepKind::from_code("multi"), Some(StepKind::Multi));
        assert_eq!(RejectReason::ALL.len(), 9);
    }
}
