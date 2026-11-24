//! Turn manager states (the `state` event) and the transitions the call actor may take.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TurnState {
    Connecting,
    Listening,
    Thinking,
    Speaking,
    Interrupted,
    Wiping,
}

impl TurnState {
    pub fn can_go(self, to: TurnState) -> bool {
        use TurnState::*;
        if to == Wiping {
            return self != Wiping;
        }
        matches!(
            (self, to),
            (Connecting, Listening)
                | (Connecting, Speaking)
                | (Connecting, Thinking)
                | (Listening, Thinking)
                | (Thinking, Speaking)
                | (Thinking, Listening)
                | (Thinking, Interrupted)
                | (Speaking, Listening)
                | (Speaking, Interrupted)
                | (Interrupted, Listening)
        )
    }
}

/// Holds the current state; refuses invalid transitions (the actor then keeps its state).
#[derive(Debug)]
pub struct TurnMachine {
    state: TurnState,
}

impl Default for TurnMachine {
    fn default() -> Self {
        TurnMachine { state: TurnState::Connecting }
    }
}

impl TurnMachine {
    pub fn state(&self) -> TurnState {
        self.state
    }
    /// Ok(true) when the state changed, Ok(false) when already there.
    pub fn go(&mut self, to: TurnState) -> Result<bool, (TurnState, TurnState)> {
        if self.state == to {
            return Ok(false);
        }
        if self.state.can_go(to) {
            self.state = to;
            Ok(true)
        } else {
            Err((self.state, to))
        }
    }
    /// The agent holds the floor (barge-in applies).
    pub fn agent_busy(&self) -> bool {
        matches!(self.state, TurnState::Thinking | TurnState::Speaking)
    }
}

#[cfg(test)]
mod tests {
    use super::TurnState::*;
    use super::*;

    #[test]
    fn transitions() {
        let mut m = TurnMachine::default();
        assert_eq!(m.go(Speaking), Ok(true)); // greeting
        assert_eq!(m.go(Interrupted), Ok(true));
        assert_eq!(m.go(Speaking), Err((Interrupted, Speaking)));
        assert_eq!(m.go(Listening), Ok(true));
        assert_eq!(m.go(Listening), Ok(false));
        assert_eq!(m.go(Speaking), Err((Listening, Speaking)));
        assert_eq!(m.go(Thinking), Ok(true));
        assert!(m.agent_busy());
        assert_eq!(m.go(Wiping), Ok(true));
        assert_eq!(m.go(Listening), Err((Wiping, Listening)));
        assert!(!Wiping.can_go(Wiping));
    }
}
