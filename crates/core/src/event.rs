//! Events and the sinks that receive them.

use serde::{Deserialize, Serialize};

use crate::action::{Action, Outcome};
use crate::station::RoomId;
use crate::units::{AgentId, Minutes, NeedId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    Started(Action),
    Finished(Action, Outcome),
    Died {
        cause: Option<NeedId>,
        /// Who dealt the last injury, if the agent died of injury and of no empty need.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<AgentId>,
    },
    /// The action just finished touched a thing of `owner`'s, with or without a permit. Follows
    /// the `Finished`, for the same agent. A record, not a judgement.
    Used { owner: AgentId, permitted: bool },
    /// The agent walked into a room.
    Entered { room: RoomId },
    /// Something the infrastructure did, reported with the agent ID `u32::MAX`.
    Infra(crate::infrastructure::InfraEvent),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub at: Minutes,
    pub agent: AgentId,
    pub kind: EventKind,
}

/// What a brain was shown, what it could choose from and what it chose.
/// This, not the event stream, is the training material for later brains.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub observation: crate::brain::Observation,
    pub candidates: Vec<Action>,
    pub choice: crate::brain::Choice,
}

/// Receives everything a run produces. The simulation itself stores none of it.
pub trait Sink {
    fn event(&mut self, e: &Event);
    fn decision(&mut self, d: &DecisionRecord);
}

/// Discards everything.
pub struct NullSink;

impl Sink for NullSink {
    fn event(&mut self, _: &Event) {}
    fn decision(&mut self, _: &DecisionRecord) {}
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a over a byte string, continuing from `hash`.
pub fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// The JSON form of an event, as written to event files and fed to the hash.
pub fn event_json(e: &Event) -> String {
    // Events hold only numbers and enums, which always serialise.
    serde_json::to_string(e).expect("events serialise")
}

/// A fingerprint of the event stream: two runs with the same hash had the same history.
pub struct HashSink {
    pub hash: u64,
    pub events: u64,
}

impl Default for HashSink {
    fn default() -> Self {
        HashSink { hash: FNV_OFFSET, events: 0 }
    }
}

impl Sink for HashSink {
    fn event(&mut self, e: &Event) {
        self.hash = fnv1a(self.hash, event_json(e).as_bytes());
        self.events += 1;
    }
    fn decision(&mut self, _: &DecisionRecord) {}
}

/// Keeps everything in memory. For tests and short runs.
#[derive(Default)]
pub struct VecSink {
    pub events: Vec<Event>,
    pub decisions: Vec<DecisionRecord>,
}

impl Sink for VecSink {
    fn event(&mut self, e: &Event) {
        self.events.push(e.clone());
    }
    fn decision(&mut self, d: &DecisionRecord) {
        self.decisions.push(d.clone());
    }
}
