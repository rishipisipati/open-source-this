//! Assessment profiles (C2): how a shared link behaves, and the `FeatureGate` the engine uses to
//! enforce its disabled features server-side. Pure: no IO.

use serde::{Deserialize, Serialize};

use super::resolve::Plan;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareMode {
    /// Author's rows read-only, sliders play.
    #[default]
    View,
    /// Author's rows read-only; viewers may add their own (local, never saved) rows.
    Explore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Regressions,
    Inequalities,
    Implicit,
    Tables,
    PointsOfInterest,
}

impl Feature {
    pub fn message(self) -> &'static str {
        match self {
            Feature::Regressions => "Regressions are turned off for this link.",
            Feature::Inequalities => "Inequalities are turned off for this link.",
            Feature::Implicit => "Implicit equations are turned off for this link.",
            Feature::Tables => "Tables are turned off for this link.",
            Feature::PointsOfInterest => "Points of interest are turned off for this link.",
        }
    }
}

/// `AssessmentProfile` in the contract.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AssessmentProfile {
    pub mode: ShareMode,
    pub disabled: Vec<Feature>,
}

impl AssessmentProfile {
    /// Shape rules serde cannot express: features unique (hence <= 5).
    pub fn validate(&self) -> Result<(), &'static str> {
        for (i, f) in self.disabled.iter().enumerate() {
            if self.disabled[..i].contains(f) {
                return Err("List each feature at most once.");
            }
        }
        Ok(())
    }

    pub fn gate(&self) -> FeatureGate {
        let has = |f| self.disabled.contains(&f);
        FeatureGate {
            regressions: has(Feature::Regressions),
            inequalities: has(Feature::Inequalities),
            implicit: has(Feature::Implicit),
            tables: has(Feature::Tables),
            pois: has(Feature::PointsOfInterest),
        }
    }
}

/// Which engine features are off (true = disabled). `FeatureGate::OPEN` allows everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FeatureGate {
    pub regressions: bool,
    pub inequalities: bool,
    pub implicit: bool,
    pub tables: bool,
    pub pois: bool,
}

impl FeatureGate {
    pub const OPEN: FeatureGate =
        FeatureGate { regressions: false, inequalities: false, implicit: false, tables: false, pois: false };

    /// The message for a row whose plan uses a disabled feature, if any. Restrictions such as
    /// `{x > 0}` are domain bounds, not inequality rows, and stay allowed. A regression needs a
    /// table, so turning tables off also turns regressions off.
    pub fn blocks(&self, plan: &Plan) -> Option<&'static str> {
        match plan {
            Plan::Regression(_) if self.regressions => Some(Feature::Regressions.message()),
            Plan::Regression(_) if self.tables => Some("Regressions need tables, which are turned off for this link."),
            Plan::Table { .. } if self.tables => Some(Feature::Tables.message()),
            Plan::IneqExplicit { .. } | Plan::IneqImplicit { .. } if self.inequalities => Some(Feature::Inequalities.message()),
            Plan::Implicit { .. } | Plan::IneqImplicit { .. } if self.implicit => Some(Feature::Implicit.message()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::resolve;
    use crate::domain::state::Expression;

    fn plan(text: &str) -> Plan {
        let e = Expression { id: "a".into(), text: text.into(), color: None, hidden: None, line_style: None, slider: None, table: None };
        resolve::resolve(&[e], false).rows.remove(0).plan
    }

    #[test]
    fn profile_serde_and_validation() {
        let p: AssessmentProfile =
            serde_json::from_str(r#"{"mode":"explore","disabled":["regressions","points_of_interest"]}"#).unwrap();
        assert_eq!(p.mode, ShareMode::Explore);
        assert!(p.validate().is_ok());
        let g = p.gate();
        assert!(g.regressions && g.pois && !g.tables && !g.implicit && !g.inequalities);
        assert_eq!(serde_json::to_string(&AssessmentProfile::default()).unwrap(), r#"{"mode":"view","disabled":[]}"#);
        let dup: AssessmentProfile = serde_json::from_str(r#"{"mode":"view","disabled":["tables","tables"]}"#).unwrap();
        assert!(dup.validate().is_err());
        assert!(serde_json::from_str::<AssessmentProfile>(r#"{"mode":"edit","disabled":[]}"#).is_err());
        assert!(serde_json::from_str::<AssessmentProfile>(r#"{"mode":"view","disabled":["sliders"]}"#).is_err());
        assert!(serde_json::from_str::<AssessmentProfile>(r#"{"mode":"view"}"#).is_err());
    }

    #[test]
    fn gate_blocks_by_plan() {
        let all = FeatureGate { regressions: true, inequalities: true, implicit: true, tables: true, pois: true };
        assert!(FeatureGate::OPEN.blocks(&plan("x^2 + y^2 < 1")).is_none());
        assert_eq!(all.blocks(&plan("y < x")), Some(Feature::Inequalities.message()));
        assert_eq!(all.blocks(&plan("x^2 + y^2 = 1")), Some(Feature::Implicit.message()));
        let only_implicit = FeatureGate { implicit: true, ..FeatureGate::OPEN };
        assert!(only_implicit.blocks(&plan("x^2 + y^2 <= 4")).is_some(), "implicit inequality is implicit");
        assert!(only_implicit.blocks(&plan("y <= x")).is_none());
        for ok in ["y = x^2 {x > 0}", "(cos(t), sin(t))", "r = 1 + cos(θ)", "a = 2", "(1, 2)", "x = y^2"] {
            assert!(all.blocks(&plan(ok)).is_none(), "{ok}");
        }
    }
}
