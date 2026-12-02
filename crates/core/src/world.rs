//! The state of the world: agents, sources and the goods ledger.

use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};

use crate::data::{Catalogue, NeedKind, Scenario, Settings};
use crate::needs::Needs;
use crate::object::Object;
use crate::station::{Pos, RoomId, Station};
use crate::units::{AgentId, DAY, GoodId, Minutes, NeedId, ObjectId, Qty, RecipeId, SourceId};

/// The one random generator of a simulation. Everything random draws from it, in a fixed order.
pub type SimRng = rand_chacha::ChaCha8Rng;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Traits {
    pub iq: f64,
    pub eq: f64,
    pub risk_appetite: f64,
    pub scruples: f64,
}

/// Know-how, each 0 to 1. Grows by doing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skills {
    pub gather: f64,
    /// Indexed by `RecipeId`.
    pub recipes: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub id: AgentId,
    pub needs: Needs,
    /// Indexed by `GoodId`.
    pub holdings: Vec<Qty>,
    /// The amount taken for a consume in progress, awaiting its effect.
    pub consuming: Qty,
    pub traits: Traits,
    pub skills: Skills,
    pub known_recipes: Vec<RecipeId>,
    pub alive: bool,
    pub died_of: Option<NeedId>,
    /// The tile the agent stands on; while walking, the end of the last leg finished.
    #[serde(default)]
    pub pos: Pos,
    #[serde(default)]
    pub room: Option<RoomId>,
}

/// A stand-in for a producing machine: it refills by itself up to a cap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub id: SourceId,
    pub good: GoodId,
    pub per_day: Qty,
    pub cap: Qty,
    pub stock: Qty,
    /// Production is booked up to this moment.
    pub at: Minutes,
    /// Thousandth-minutes of production not yet paid out, so rounding never loses anything.
    pub remainder: u64,
    pub owner: Option<AgentId>,
}

/// Running totals of what entered and left the world, per good.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ledger {
    pub inflow: Vec<Qty>,
    pub outflow: Vec<Qty>,
}

impl Ledger {
    pub fn add_inflow(&mut self, good: GoodId, qty: Qty) {
        let x = &mut self.inflow[good.index()];
        *x = x.saturating_add(qty);
    }
    pub fn add_outflow(&mut self, good: GoodId, qty: Qty) {
        let x = &mut self.outflow[good.index()];
        *x = x.saturating_add(qty);
    }
}

#[derive(thiserror::Error, Debug, PartialEq)]
#[error("good {good:?}: inflow {inflow:?} - outflow {outflow:?} != held {held:?}")]
pub struct ConservationError {
    pub good: GoodId,
    pub inflow: Qty,
    pub outflow: Qty,
    pub held: Qty,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    pub now: Minutes,
    pub settings: Settings,
    pub catalogue: Catalogue,
    pub agents: Vec<Agent>,
    pub sources: Vec<Source>,
    pub ledger: Ledger,
    #[serde(default)]
    pub station: Station,
    #[serde(default)]
    pub objects: Vec<Object>,
    /// Goods lying on the floor, per room, indexed by `GoodId`.
    #[serde(default)]
    pub floor: Vec<Vec<Qty>>,
    /// The station's shared air, per good.
    #[serde(default)]
    pub air: Vec<Qty>,
    /// Whether the power grid is up.
    #[serde(default)]
    pub grid_up: bool,
    /// The moment the infrastructure was last brought up to date.
    #[serde(default)]
    pub last_tick: Minutes,
    /// Per need, thousandth-minutes of breathing not yet booked, so rounding never loses anything.
    #[serde(default)]
    pub breath_remainder: Vec<u64>,
}

impl World {
    pub fn new(settings: Settings, catalogue: Catalogue, scenario: &Scenario, rng: &mut SimRng) -> World {
        let goods = catalogue.goods.len();
        let mut ledger = Ledger { inflow: vec![Qty::ZERO; goods], outflow: vec![Qty::ZERO; goods] };

        // Settings are validated to be non-negative and finite, so these cannot fail.
        let iq = Normal::new(settings.iq_mean, settings.iq_sd).expect("validated settings");
        let other = Normal::new(settings.trait_mean, settings.trait_sd).expect("validated settings");

        // The scenario was checked when it was parsed; a hand-built one with a broken map gets an empty station.
        let mut station = scenario.station().unwrap_or_default();
        for setup in &scenario.rooms {
            if let Some(r) = station.room_at(setup.at) {
                station.rooms[r.index()].owner = setup.owner.map(AgentId);
            }
        }

        let mut agents = Vec::with_capacity(scenario.agents as usize);
        for i in 0..scenario.agents {
            let traits = Traits {
                iq: iq.sample(rng),
                eq: other.sample(rng).clamp(0.0, 1.0),
                risk_appetite: other.sample(rng).clamp(0.0, 1.0),
                scruples: other.sample(rng).clamp(0.0, 1.0),
            };
            let mut holdings = vec![Qty::ZERO; goods];
            for (good, qty) in &scenario.endowment {
                holdings[good.index()] = holdings[good.index()].saturating_add(*qty);
                ledger.add_inflow(*good, *qty);
            }
            agents.push(Agent {
                id: AgentId(i),
                needs: Needs::new(&catalogue, scenario.start_fill, Minutes(0)),
                holdings,
                consuming: Qty::ZERO,
                traits,
                skills: Skills { gather: 0.0, recipes: vec![0.0; catalogue.recipes.len()] },
                known_recipes: scenario.known_recipes.clone(),
                alive: true,
                died_of: None,
                pos: if scenario.agent_start.is_empty() { Pos::default() } else { scenario.agent_start[i as usize % scenario.agent_start.len()] },
                room: None,
            });
            let agent = agents.last_mut().expect("just pushed");
            agent.room = station.room_at(agent.pos);
        }

        let mut sources = Vec::with_capacity(scenario.sources.len());
        for (i, def) in scenario.sources.iter().enumerate() {
            let stock = def.start.min(def.cap);
            ledger.add_inflow(def.good, stock);
            sources.push(Source {
                id: SourceId(i as u32),
                good: def.good,
                per_day: def.per_day,
                cap: def.cap,
                stock,
                at: Minutes(0),
                remainder: 0,
                owner: def.owner.map(AgentId),
            });
        }

        let mut objects = Vec::with_capacity(scenario.objects.len());
        for (i, p) in scenario.objects.iter().enumerate() {
            let mut fill = |list: &[(GoodId, Qty)]| {
                let mut v = vec![Qty::ZERO; goods];
                for (good, qty) in list {
                    v[good.index()] = v[good.index()].saturating_add(*qty);
                    ledger.add_inflow(*good, *qty);
                }
                v
            };
            let (inputs, outputs, stored) = (fill(&p.inputs), fill(&p.outputs), fill(&p.stored));
            objects.push(Object {
                id: ObjectId(i as u32),
                kind: p.kind,
                pos: p.pos,
                room: station.room_at(p.pos),
                owner: p.owner.map(AgentId),
                on: p.on,
                condition: 1.0,
                inputs,
                outputs,
                stored,
                next_process: 0,
                progress: 0,
                running: false,
                users: Vec::new(),
                stopped: None,
            });
        }
        let floor = vec![vec![Qty::ZERO; goods]; station.rooms.len()];
        let mut air = vec![Qty::ZERO; goods];
        for (good, qty) in &scenario.air {
            air[good.index()] = air[good.index()].saturating_add(*qty);
            ledger.add_inflow(*good, *qty);
        }

        let breath_remainder = vec![0; catalogue.needs.len()];
        let mut w = World { now: Minutes(0), settings, catalogue, agents, sources, ledger, station, objects, floor, air, grid_up: true, last_tick: Minutes(0), breath_remainder };
        w.refresh_ambient();
        w
    }

    /// How full an ambient need is for everyone: what the air holds against what all the living
    /// breathe over `ambient_buffer_days`. Full when nobody is alive.
    pub fn ambient_fill(&self, need: NeedId) -> f64 {
        let living = self.agents.iter().filter(|a| a.alive).count();
        ambient_fill_from(&self.air, living, &self.catalogue.needs[need.index()], &self.settings)
    }

    /// Sets every living agent's ambient needs from the air.
    pub fn refresh_ambient(&mut self) {
        for (i, def) in self.catalogue.needs.iter().enumerate() {
            if def.kind != NeedKind::Ambient {
                continue;
            }
            let fill = self.ambient_fill(NeedId(i as u16));
            for agent in self.agents.iter_mut().filter(|a| a.alive) {
                agent.needs.fill[i] = fill;
            }
        }
    }

    /// What a death leaves: the agent's goods drop onto the floor of its room, and the body's goods
    /// (the catalogue's `body`) are added there. An agent in no room keeps what it held.
    pub fn bury(&mut self, a: AgentId) {
        let Some(room) = self.agents[a.index()].room else { return };
        let holdings = std::mem::replace(&mut self.agents[a.index()].holdings, vec![Qty::ZERO; self.catalogue.goods.len()]);
        let floor = &mut self.floor[room.index()];
        for (f, q) in floor.iter_mut().zip(holdings) {
            *f = f.saturating_add(q);
        }
        for (good, qty) in &self.catalogue.body {
            floor[good.index()] = floor[good.index()].saturating_add(*qty);
            self.ledger.add_inflow(*good, *qty);
        }
    }

    /// Books the source's production up to `to`. What would exceed the cap is never produced.
    pub fn advance_source(&mut self, id: SourceId, to: Minutes) {
        let src = &mut self.sources[id.0 as usize];
        if to <= src.at {
            return;
        }
        let elapsed = to.0 - src.at.0;
        src.at = to;
        let numerator = (src.per_day.0 as u128) * (elapsed as u128) + src.remainder as u128;
        let produced = (numerator / DAY as u128).min(u64::MAX as u128) as u64;
        src.remainder = (numerator % DAY as u128) as u64;
        let room = src.cap.saturating_sub(src.stock);
        let added = Qty(produced).min(room);
        if added < Qty(produced) {
            // A full source stops producing; it does not save up for later.
            src.remainder = 0;
        }
        src.stock = src.stock.saturating_add(added);
        let good = src.good;
        self.ledger.add_inflow(good, added);
    }

    /// What the source would hold at `at` if its production were booked, without booking it.
    pub fn source_stock_at(&self, id: SourceId, at: Minutes) -> Qty {
        let src = &self.sources[id.0 as usize];
        let elapsed = at.0.saturating_sub(src.at.0);
        let numerator = (src.per_day.0 as u128) * (elapsed as u128) + src.remainder as u128;
        let produced = Qty((numerator / DAY as u128).min(u64::MAX as u128) as u64);
        src.stock.saturating_add(produced).min(src.cap.max(src.stock))
    }

    /// The sources an agent is aware of: the first `max_observed_sources` it may use, by ID.
    /// Both what a brain is shown and what it is offered are drawn from this, so the two agree.
    pub fn visible_sources(&self, a: AgentId) -> impl Iterator<Item = &Source> {
        self.sources.iter().filter(move |s| s.owner.is_none_or(|o| o == a)).take(self.settings.max_observed_sources)
    }

    /// The objects an agent knows of, with the length of the path to each: per object type, the
    /// `objects_per_type_seen` nearest it can reach, whoever owns them, by path length, ties by ID.
    /// Listed by ID. Both what a brain is shown and what it is offered are drawn from this.
    pub fn visible_objects_with_distance(&self, a: AgentId) -> Vec<(ObjectId, u32)> {
        if self.objects.is_empty() {
            return Vec::new();
        }
        let table = self.station.distances(self.agents[a.index()].pos);
        let mut near: Vec<(u16, u32, ObjectId)> = self
            .objects
            .iter()
            .filter_map(|o| self.station.distance_in(&table, o.pos).map(|d| (o.kind.0, d, o.id)))
            .collect();
        near.sort();
        let mut out = Vec::new();
        let mut taken = 0;
        let mut kind = None;
        for (k, d, id) in near {
            if kind != Some(k) {
                kind = Some(k);
                taken = 0;
            }
            if taken < self.settings.objects_per_type_seen {
                out.push((id, d));
                taken += 1;
            }
        }
        out.sort_by_key(|(id, _)| *id);
        out
    }

    pub fn visible_objects(&self, a: AgentId) -> Vec<ObjectId> {
        self.visible_objects_with_distance(a).into_iter().map(|(id, _)| id).collect()
    }

    /// Whether a path leads from where the agent stands to `p`.
    pub fn reachable(&self, a: AgentId, p: Pos) -> bool {
        let from = self.agents[a.index()].pos;
        from == p || self.station.path(from, p).is_some()
    }

    /// The living agents whose room this is, by ID.
    pub fn present(&self, room: RoomId) -> Vec<AgentId> {
        self.agents.iter().filter(|a| a.alive && a.room == Some(room)).map(|a| a.id).collect()
    }

    /// Both alive, two different agents, and in the same room.
    pub fn together(&self, a: AgentId, b: AgentId) -> bool {
        let (Some(x), Some(y)) = (self.agents.get(a.index()), self.agents.get(b.index())) else { return false };
        a != b && x.alive && y.alive && x.room.is_some() && x.room == y.room
    }

    /// Whose thing the action touches, if someone else's: the object's owner (gather from, put
    /// into, take from, rest at, relieve at, repair, switch, craft at), the room's owner (anything
    /// on the floor, the room's switch). None if it has no owner, is the agent's own, or the
    /// action touches nothing. The engine records this and never acts on it.
    pub fn owner_touched(&self, a: AgentId, action: &crate::action::Action) -> Option<AgentId> {
        use crate::action::Action;
        use crate::infrastructure::Switch;
        let of_object = |o: ObjectId| self.objects.get(o.index()).and_then(|o| o.owner);
        let of_room = |r: Option<RoomId>| r.and_then(|r| self.station.rooms.get(r.index())).and_then(|r| r.owner);
        let here = self.agents.get(a.index()).and_then(|agent| agent.room);
        let owner = match *action {
            Action::GatherFrom { object, .. } | Action::RestAt { object, .. } | Action::Repair { object } => of_object(object),
            Action::Put { into: Some(object), .. } | Action::Take { from: Some(object), .. } | Action::Relieve { at: Some(object) } => of_object(object),
            Action::Operate { switch: Switch::Object(object), .. } => of_object(object),
            Action::Operate { switch: Switch::Room(room), .. } => of_room(Some(room)),
            Action::Put { into: None, .. } | Action::Take { from: None, .. } | Action::Relieve { at: None } => of_room(here),
            // The machine a craft is under way at holds the crafter; before it starts, the one it would go to.
            Action::Craft { recipe } => {
                let kind = self.catalogue.recipes.get(recipe.index()).and_then(|r| r.at);
                let at = self.objects.iter().find(|o| Some(o.kind) == kind && o.users.contains(&a)).map(|o| o.id);
                at.or_else(|| crate::action::machine_for(self, a, recipe)).and_then(of_object)
            }
            Action::Gather { .. } | Action::Consume { .. } | Action::Rest { .. } | Action::Wait { .. } | Action::Move { .. } => None,
        };
        owner.filter(|o| *o != a)
    }

    /// Whether an agreement in force lets the agent do this to the owner's thing.
    pub fn permitted(&self, _a: AgentId, _action: &crate::action::Action) -> bool {
        false
    }

    pub fn carried_weight(&self, a: AgentId) -> f64 {
        let agent = &self.agents[a.index()];
        agent.holdings.iter().zip(&self.catalogue.goods).map(|(q, g)| q.as_f64() * g.weight).sum()
    }

    /// How full a reserve need is: days of supply of the scarcest survival need, against the target.
    pub fn reserve_fill(&self, a: AgentId, need: NeedId) -> f64 {
        reserve_fill(&self.agents[a.index()].holdings, need, &self.catalogue, &self.settings)
    }

    /// Every good that ever entered and has not left must be held by someone, sit in a source or an
    /// object, lie on a floor or be in the air.
    pub fn check_conservation(&self) -> Result<(), ConservationError> {
        for g in 0..self.catalogue.goods.len() {
            let held_by_agents = self.agents.iter().fold(Qty::ZERO, |sum, a| sum.saturating_add(a.holdings[g]));
            let held = self.sources.iter().filter(|s| s.good.index() == g).fold(held_by_agents, |sum, s| sum.saturating_add(s.stock));
            let held = self.objects.iter().fold(held, |sum, o| sum.saturating_add(o.inputs[g]).saturating_add(o.outputs[g]).saturating_add(o.stored[g]));
            let held = self.floor.iter().fold(held, |sum, f| sum.saturating_add(f[g]));
            let held = held.saturating_add(self.air.get(g).copied().unwrap_or_default());
            let (inflow, outflow) = (self.ledger.inflow[g], self.ledger.outflow[g]);
            if inflow.0.checked_sub(outflow.0) != Some(held.0) {
                return Err(ConservationError { good: GoodId(g as u16), inflow, outflow, held });
            }
        }
        Ok(())
    }
}

/// How full a reserve need is as the agent feels it: days of supply of the scarcest survival need
/// against the target, counting only what is left after the present lack of each need is made
/// good. Food one needs now is not a reserve, so eating it when hungry does not spend reserves.
/// What a brain is shown and what it forecasts.
pub fn reserve_fill_net(holdings: &[Qty], fill: &[f64], need: NeedId, cat: &Catalogue, s: &Settings) -> f64 {
    reserve_fill_less(holdings, Some(fill), need, cat, s)
}

/// How full an ambient need is, from what the air holds and how many breathe. Shared by the world
/// and by a brain's forecast.
pub fn ambient_fill_from(air: &[Qty], living: usize, def: &crate::data::NeedDef, s: &Settings) -> f64 {
    let Some(good) = def.good else { return 1.0 };
    let wanted = living as f64 * def.per_agent_per_day.as_f64() * s.ambient_buffer_days;
    if wanted <= 0.0 { 1.0 } else { (air.get(good.index()).copied().unwrap_or_default().as_f64() / wanted).min(1.0) }
}

/// Shared by the world and by a brain's forecast, which only has holdings to go on.
pub fn reserve_fill(holdings: &[Qty], need: NeedId, cat: &Catalogue, s: &Settings) -> f64 {
    reserve_fill_less(holdings, None, need, cat, s)
}

fn reserve_fill_less(holdings: &[Qty], fill: Option<&[f64]>, need: NeedId, cat: &Catalogue, s: &Settings) -> f64 {
    let target_days = cat.needs[need.index()].target_days;
    let mut scarcest: Option<f64> = None;
    for (i, def) in cat.needs.iter().enumerate() {
        if def.kind != NeedKind::Drain || def.level > s.survival_level || def.drain_per_day <= 0.0 {
            continue;
        }
        let mut supply = 0.0;
        let mut any_good_fills_it = false;
        for (good, held) in cat.goods.iter().zip(holdings) {
            for (n, fill) in &good.effects {
                if n.index() == i && *fill > 0.0 {
                    any_good_fills_it = true;
                    supply += held.as_f64() * fill;
                }
            }
        }
        if !any_good_fills_it {
            continue;
        }
        if let Some(fill) = fill {
            supply = (supply - (1.0 - fill[i]).max(0.0)).max(0.0);
        }
        let days = supply / def.drain_per_day;
        scarcest = Some(scarcest.map_or(days, |s: f64| s.min(days)));
    }
    match scarcest {
        Some(days) if target_days > 0.0 => (days / target_days).min(1.0),
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use crate::testkit::*;
    use crate::units::*;

    #[test]
    fn new_world_matches_scenario_and_conserves() {
        let w = world(1);
        assert_eq!(w.agents.len(), 20);
        assert_eq!(w.agents[0].holdings[WATER.index()], Qty::units(2));
        assert_eq!(w.ledger.inflow[WATER.index()], Qty::units(20 * 2 + 60));
        assert_eq!(w.check_conservation(), Ok(()));
    }

    #[test]
    fn same_seed_same_traits_different_seed_different() {
        assert_eq!(world(1).agents[7].traits.iq, world(1).agents[7].traits.iq);
        assert_ne!(world(1).agents[7].traits.iq, world(2).agents[7].traits.iq);
        assert!(world(1).agents.iter().all(|a| (0.0..=1.0).contains(&a.traits.scruples)));
    }

    #[test]
    fn source_fills_to_cap_and_books_inflow() {
        let mut w = world(1);
        w.sources[0].stock = Qty::ZERO;
        w.ledger.inflow[WATER.index()] = Qty::units(40);
        w.advance_source(SourceId(0), Minutes(360));
        assert_eq!(w.sources[0].stock, Qty::units(30));
        w.advance_source(SourceId(0), Minutes(10 * 1440));
        assert_eq!(w.sources[0].stock, Qty::units(60));
        assert_eq!(w.ledger.inflow[WATER.index()], Qty::units(40 + 60));
    }

    #[test]
    fn source_production_loses_nothing_to_rounding() {
        let mut w = world(1);
        w.sources[0].stock = Qty::ZERO;
        w.sources[0].cap = Qty::units(1_000_000);
        for m in 1..=1440u64 {
            w.advance_source(SourceId(0), Minutes(m * 7));
        }
        assert_eq!(w.sources[0].stock, Qty(120_000 * 7));
    }

    #[test]
    fn reserves_are_the_scarcest_survival_good_over_target_days() {
        let mut w = world(1);
        assert!(near(w.reserve_fill(AgentId(0), N_RESERVES), 0.5 / 3.0));
        w.agents[0].holdings[WATER.index()] = Qty::units(40);
        assert!(near(w.reserve_fill(AgentId(0), N_RESERVES), 0.8 / 3.0));
    }

    #[test]
    fn conservation_error_names_the_good() {
        let mut w = world(1);
        w.agents[3].holdings[PLANTS.index()] = Qty::units(99);
        assert_eq!(w.check_conservation().unwrap_err().good, PLANTS);
    }
}
