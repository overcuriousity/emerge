//! Events and the sinks that receive them.

use serde::{Deserialize, Serialize};

use crate::action::{Action, Outcome};
use crate::units::{AgentId, Minutes, NeedId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    Started(Action),
    Finished(Action, Outcome),
    Died { cause: Option<NeedId> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub at: Minutes,
    pub agent: AgentId,
    pub kind: EventKind,
}
