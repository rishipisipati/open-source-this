//! Who may take which decision in which status (ADR section 2). The engine never denies.

use super::types::{CaseStatus, DecisionAction, Role};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// 403: the role may never take this action here.
    Forbidden(String),
    /// 409 `invalid-transition`: the case status does not allow it.
    InvalidTransition(String),
}

fn is_physician(r: Role) -> bool {
    matches!(r, Role::Physician | Role::Admin)
}

fn is_nurse(r: Role) -> bool {
    matches!(r, Role::Nurse | Role::Admin)
}

/// Role-only check (independent of status).
pub fn role_may(role: Role, action: DecisionAction) -> Result<(), Refusal> {
    let ok = match action {
        DecisionAction::Approve | DecisionAction::RequestInfo => true,
        DecisionAction::RouteToPhysician => is_nurse(role),
        DecisionAction::Deny => is_physician(role),
    };
    if ok {
        Ok(())
    } else {
        Err(Refusal::Forbidden(match action {
            DecisionAction::Deny => "Only a physician reviewer can deny a request.".into(),
            _ => "Only a nurse reviewer routes cases to a physician.".into(),
        }))
    }
}

/// Full check; returns the status the case moves to.
pub fn check(role: Role, status: CaseStatus, action: DecisionAction) -> Result<CaseStatus, Refusal> {
    role_may(role, action)?;
    if status == CaseStatus::WithPhysician && !is_physician(role) {
        return Err(Refusal::Forbidden("This case is with a physician reviewer.".into()));
    }
    use CaseStatus::*;
    use DecisionAction::*;
    let to = match (action, status) {
        (Approve, Open | WaitingOnInfo | WithPhysician) => Approved,
        (RouteToPhysician, Open | WaitingOnInfo) => WithPhysician,
        (RequestInfo, Open | WithPhysician) => WaitingOnInfo,
        (Deny, Open | WaitingOnInfo | WithPhysician) => Denied,
        _ => {
            return Err(Refusal::InvalidTransition(if status.is_decided() {
                "This case is already decided.".into()
            } else {
                format!("A case that is {} cannot take this action.", status.as_str().replace('_', " "))
            }))
        }
    };
    Ok(to)
}

/// Decision buttons for this role on a case in this status (enum order). Empty when decided.
pub fn allowed_actions(role: Role, status: CaseStatus) -> Vec<DecisionAction> {
    DecisionAction::ALL.iter().copied().filter(|a| check(role, status, *a).is_ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use CaseStatus::*;
    use DecisionAction::*;

    #[test]
    fn table_from_the_adr() {
        assert_eq!(allowed_actions(Role::Nurse, Open), vec![Approve, RouteToPhysician, RequestInfo]);
        assert_eq!(allowed_actions(Role::Nurse, WaitingOnInfo), vec![Approve, RouteToPhysician]);
        assert_eq!(allowed_actions(Role::Nurse, WithPhysician), vec![]);
        assert_eq!(allowed_actions(Role::Physician, Open), vec![Approve, Deny, RequestInfo]);
        assert_eq!(allowed_actions(Role::Physician, WithPhysician), vec![Approve, Deny, RequestInfo]);
        assert_eq!(allowed_actions(Role::Physician, WaitingOnInfo), vec![Approve, Deny]);
        assert_eq!(allowed_actions(Role::Admin, Open), vec![Approve, Deny, RouteToPhysician, RequestInfo]);
        assert_eq!(allowed_actions(Role::Admin, Approved), vec![]);
        assert!(matches!(check(Role::Nurse, Open, Deny), Err(Refusal::Forbidden(_))));
        assert!(matches!(check(Role::Nurse, WithPhysician, Approve), Err(Refusal::Forbidden(_))));
        assert!(matches!(check(Role::Physician, Open, RouteToPhysician), Err(Refusal::Forbidden(_))));
        assert!(matches!(check(Role::Admin, Denied, Approve), Err(Refusal::InvalidTransition(_))));
        assert!(matches!(check(Role::Admin, WithPhysician, RouteToPhysician), Err(Refusal::InvalidTransition(_))));
        assert_eq!(check(Role::Physician, WithPhysician, RequestInfo), Ok(WaitingOnInfo));
    }
}
