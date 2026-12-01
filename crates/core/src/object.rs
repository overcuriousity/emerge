//! Things fixed in place: machines, furniture, the probe. Each has a type from the catalogue.
//! The code knows kinds of mechanism (a process, a container, a need effect), never a particular object.

use serde::{Deserialize, Serialize};

use crate::station::{Pos, RoomId};
use crate::units::{AgentId, GoodId, NeedId, ObjectId, ObjectTypeId, Qty};
use crate::world::World;

/// One way an object turns inputs into outputs, by itself, while switched on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcessDef {
    pub inputs: Vec<(GoodId, Qty)>,
    pub outputs: Vec<(GoodId, Qty)>,
    pub minutes: u32,
    /// Power drawn (above 0) or supplied (below 0) while running.
    pub power: f64,
    /// The chance, per completed run, that the object comes back damaged.
    #[serde(default)]
    pub damage_chance: f64,
    /// Condition lost when it does.
    #[serde(default)]
    pub damage: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectTypeDef {
    pub key: String,
    /// Run by themselves, in turn (round robin), when inputs and power allow.
    pub processes: Vec<ProcessDef>,
    /// Per good.
    pub input_cap: Qty,
    pub output_cap: Qty,
    /// Free-form container capacity, by total quantity.
    pub storage: Qty,
    /// Fill per hour for an agent resting at it.
    pub need_effects: Vec<(NeedId, f64)>,
    /// Goods an agent's body gives up into it.
    pub accepts: Vec<GoodId>,
    /// How many agents can use it at once; 0 means unlimited.
    pub users: u32,
    /// Condition lost per day while switched on or in use.
    pub wear_per_day: f64,
    /// Goods to restore condition by `repair_step`.
    pub repair: Vec<(GoodId, Qty)>,
    /// Outputs that go into the station air instead of the buffer.
    pub vents_to_air: Vec<GoodId>,
    /// Inputs taken from the station air instead of the hopper.
    pub draws_from_air: Vec<GoodId>,
}

impl ObjectTypeDef {
    /// Whether some process takes this good into the hopper.
    pub fn takes_input(&self, good: GoodId) -> bool {
        self.processes.iter().any(|p| p.inputs.iter().any(|(g, _)| *g == good)) && !self.draws_from_air.contains(&good)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: ObjectId,
    pub kind: ObjectTypeId,
    pub pos: Pos,
    pub room: Option<RoomId>,
    pub owner: Option<AgentId>,
    pub on: bool,
    /// 0 (worn out) to 1 (as new).
    pub condition: f64,
    /// Each indexed by `GoodId`.
    pub inputs: Vec<Qty>,
    pub outputs: Vec<Qty>,
    pub stored: Vec<Qty>,
    pub next_process: usize,
    /// Minutes into the current run.
    pub progress: u32,
    pub running: bool,
    pub users: Vec<AgentId>,
    /// Why it stopped at the last tick, so that a stop is reported only when its reason changes.
    #[serde(default)]
    pub stopped: Option<crate::infrastructure::Stop>,
}

impl World {
    pub fn object_type(&self, id: ObjectId) -> &ObjectTypeDef {
        &self.catalogue.objects[self.objects[id.index()].kind.index()]
    }

    /// Whether the object is the agent's to use: it has no owner, or the agent owns it. The engine
    /// records this but does not enforce it (spec section 5): anyone present can use anything.
    pub fn has_access(&self, a: AgentId, id: ObjectId) -> bool {
        self.objects[id.index()].owner.is_none_or(|o| o == a)
    }

    /// Goods lying on the floor of a room, indexed by `GoodId`.
    pub fn floor(&self, room: RoomId) -> &[Qty] {
        &self.floor[room.index()]
    }
}
