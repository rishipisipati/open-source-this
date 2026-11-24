//! Calls: the in-RAM registry and ticket store (`hub`), the per-socket actor (`actor`) and the
//! reply pipeline task it spawns per agent utterance (`reply`). Nothing here touches Postgres
//! except the actor's periodic session re-check (a read).

pub mod actor;
pub mod hub;
pub mod reply;

pub use hub::CallHub;
