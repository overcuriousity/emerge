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
    /// The moment the skills were last brought up to date: what is not practised fades.
    #[serde(default)]
    pub at: Minutes,
}

impl Skills {
    /// Lets every skill fade from `at` to `to`: each loses `per_day` of itself a day.
    pub fn fade(&mut self, to: Minutes, per_day: f64) {
        if to <= self.at {
            return;
        }
        if per_day > 0.0 {
            let kept = (1.0 - per_day).clamp(0.0, 1.0).powf((to.0 - self.at.0) as f64 / DAY as f64);
            self.gather *= kept;
            for skill in &mut self.recipes {
                *skill *= kept;
            }
        }
        self.at = to;
    }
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
    /// The owners of goods not its own that the action under way brought into its hands or used
    /// up. Filled as the action starts and finishes; the run loop reports and clears it.
    #[serde(default)]
    pub used_of: Vec<AgentId>,
    /// What it is doing now, the walk while it walks; none between actions and for the dead.
    #[serde(default)]
    pub doing: Option<crate::action::Action>,
    /// Who last injured it.
    #[serde(default)]
    pub hurt_by: Option<AgentId>,
    /// What it knows: oldest first, at most `max_facts`.
    #[serde(default)]
    pub knowledge: Vec<crate::knowledge::Fact>,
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
#[error("good {good:?}: inflow {inflow:?} - outflow {outflow:?} != held {held:?}{}", match place { Some(p) => format!(" (the lots at {p:?} do not add up to what is there)"), None => String::new() })]
pub struct ConservationError {
    pub good: GoodId,
    pub inflow: Qty,
    pub outflow: Qty,
    pub held: Qty,
    /// Set when what is at a place disagrees with the lots that say whose it is: `held` is what is
    /// there, `inflow` what the lots add up to.
    pub place: Option<Place>,
}

/// Where a quantity of a good can be.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Place {
    Hands(AgentId),
    Inputs(ObjectId),
    Outputs(ObjectId),
    Stored(ObjectId),
    Floor(RoomId),
    Air,
}

/// Part of what is at a place: so much of a good, and whose it is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Lot {
    pub place: Place,
    pub good: GoodId,
    pub owner: Option<AgentId>,
    pub qty: Qty,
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
    /// What the machines that want to run supply to the grid and ask of it, as last worked out.
    #[serde(default)]
    pub grid_supply: f64,
    #[serde(default)]
    pub grid_demand: f64,
    /// The moment the infrastructure was last brought up to date.
    #[serde(default)]
    pub last_tick: Minutes,
    /// Per need, thousandth-minutes of breathing not yet booked, so rounding never loses anything.
    #[serde(default)]
    pub breath_remainder: Vec<u64>,
    /// Whose each part of every quantity is: sorted by place, good and owner, none empty. The
    /// quantity vectors above stay the totals; these add up to them.
    #[serde(default)]
    pub lots: Vec<Lot>,
    /// The ID the next fact gets.
    #[serde(default)]
    pub next_fact: u32,
    /// Every agreement ever drafted, by ID: the engine's true record, which no agent sees.
    #[serde(default)]
    pub agreements: Vec<crate::agreement::Agreement>,
    /// The IDs of those in force, ascending.
    #[serde(default)]
    pub in_force: Vec<crate::agreement::AgreementId>,
}

impl World {
    pub fn new(settings: Settings, catalogue: Catalogue, scenario: &Scenario, rng: &mut SimRng) -> World {
        let goods = catalogue.goods.len();
        let mut ledger = Ledger { inflow: vec![Qty::ZERO; goods], outflow: vec![Qty::ZERO; goods] };

        // The scenario was checked when it was parsed; a hand-built one with a broken map gets an empty station.
        let mut station = scenario.station().unwrap_or_default();
        for setup in &scenario.rooms {
            if let Some(r) = station.room_at(setup.at) {
                station.rooms[r.index()].owner = setup.owner.map(AgentId);
            }
        }

        let mut agents: Vec<Agent> = Vec::with_capacity(scenario.agents as usize);
        for i in 0..scenario.agents {
            let traits = World::draw_traits(&settings, rng);
            let pos = if scenario.agent_start.is_empty() { Pos::default() } else { scenario.agent_start[i as usize % scenario.agent_start.len()] };
            let mut agent = World::fresh_agent(AgentId(i), &catalogue, scenario.start_fill, Minutes(0), traits, scenario.known_recipes.clone(), pos, station.room_at(pos));
            for (good, qty) in &scenario.endowment {
                agent.holdings[good.index()] = agent.holdings[good.index()].saturating_add(*qty);
                ledger.add_inflow(*good, *qty);
            }
            agents.push(agent);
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
        let mut w = World { now: Minutes(0), settings, catalogue, agents, sources, ledger, station, objects, floor, air, grid_up: true, grid_supply: 0.0, grid_demand: 0.0, last_tick: Minutes(0), breath_remainder, lots: Vec::new(), next_fact: 0, agreements: Vec::new(), in_force: Vec::new() };
        w.start_agreements(scenario);
        // Whose everything is at the start: what one holds is one's own, what an object holds is
        // its owner's, the air is nobody's.
        w.adopt_totals();
        w.refresh_ambient();
        (w.grid_supply, w.grid_demand) = crate::infrastructure::grid_load(&w);
        w
    }

    /// The traits of a new agent, drawn as the settings say.
    pub(crate) fn draw_traits(settings: &Settings, rng: &mut SimRng) -> Traits {
        // Settings are validated to be non-negative and finite, so these cannot fail.
        let iq = Normal::new(settings.iq_mean, settings.iq_sd).expect("validated settings");
        let other = Normal::new(settings.trait_mean, settings.trait_sd).expect("validated settings");
        Traits { iq: iq.sample(rng), eq: other.sample(rng).clamp(0.0, 1.0), risk_appetite: other.sample(rng).clamp(0.0, 1.0), scruples: other.sample(rng).clamp(0.0, 1.0) }
    }

    /// An agent with nothing in hand, as it is at the start or on arrival.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fresh_agent(id: AgentId, catalogue: &Catalogue, start_fill: f64, now: Minutes, traits: Traits, known_recipes: Vec<RecipeId>, pos: Pos, room: Option<RoomId>) -> Agent {
        Agent {
            id,
            needs: Needs::new(catalogue, start_fill, now),
            holdings: vec![Qty::ZERO; catalogue.goods.len()],
            consuming: Qty::ZERO,
            traits,
            skills: Skills { gather: 0.0, recipes: vec![0.0; catalogue.recipes.len()], at: now },
            known_recipes,
            alive: true,
            died_of: None,
            pos,
            room,
            used_of: Vec::new(),
            doing: None,
            hurt_by: None,
            knowledge: Vec::new(),
        }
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
    ///
    /// The dead own nothing: whatever was the agent's, anywhere, is nobody's from now on, and so
    /// are its objects and rooms (spec section 11).
    pub fn bury(&mut self, a: AgentId) {
        if let Some(room) = self.agents[a.index()].room {
            for g in 0..self.catalogue.goods.len() {
                let good = GoodId(g as u16);
                let held = self.agents[a.index()].holdings[g];
                if held > Qty::ZERO {
                    self.shift(Place::Hands(a), Place::Floor(room), good, held, Some(a), None);
                }
            }
            for (good, qty) in self.catalogue.body.clone() {
                self.create(Place::Floor(room), good, qty, None);
            }
        }
        self.disown(a);
    }

    /// Everything that was the agent's becomes nobody's.
    fn disown(&mut self, a: AgentId) {
        let mine: Vec<Lot> = self.lots.iter().filter(|l| l.owner == Some(a)).copied().collect();
        self.lots.retain(|l| l.owner != Some(a));
        for lot in mine {
            self.add_lot(lot.place, lot.good, None, lot.qty);
        }
        for o in self.objects.iter_mut().filter(|o| o.owner == Some(a)) {
            o.owner = None;
        }
        for r in self.station.rooms.iter_mut().filter(|r| r.owner == Some(a)) {
            r.owner = None;
        }
    }

    // ------------------------------------------------------------ lots

    /// What is at a place, of one good. Zero for a place that does not exist.
    pub fn total(&self, place: Place, good: GoodId) -> Qty {
        let g = good.index();
        let slot = match place {
            Place::Hands(a) => self.agents.get(a.index()).and_then(|x| x.holdings.get(g)),
            Place::Inputs(o) => self.objects.get(o.index()).and_then(|x| x.inputs.get(g)),
            Place::Outputs(o) => self.objects.get(o.index()).and_then(|x| x.outputs.get(g)),
            Place::Stored(o) => self.objects.get(o.index()).and_then(|x| x.stored.get(g)),
            Place::Floor(r) => self.floor.get(r.index()).and_then(|x| x.get(g)),
            Place::Air => self.air.get(g),
        };
        slot.copied().unwrap_or_default()
    }

    fn total_mut(&mut self, place: Place, good: GoodId) -> Option<&mut Qty> {
        let g = good.index();
        match place {
            Place::Hands(a) => self.agents.get_mut(a.index()).and_then(|x| x.holdings.get_mut(g)),
            Place::Inputs(o) => self.objects.get_mut(o.index()).and_then(|x| x.inputs.get_mut(g)),
            Place::Outputs(o) => self.objects.get_mut(o.index()).and_then(|x| x.outputs.get_mut(g)),
            Place::Stored(o) => self.objects.get_mut(o.index()).and_then(|x| x.stored.get_mut(g)),
            Place::Floor(r) => self.floor.get_mut(r.index()).and_then(|x| x.get_mut(g)),
            Place::Air => self.air.get_mut(g),
        }
    }

    /// The lots at a place of one good, as a range of `lots`.
    fn lots_at(&self, place: Place, good: GoodId) -> std::ops::Range<usize> {
        let from = self.lots.partition_point(|l| (l.place, l.good) < (place, good));
        let to = from + self.lots[from..].partition_point(|l| (l.place, l.good) == (place, good));
        from..to
    }

    /// How much of the good at the place is this owner's.
    pub fn owned(&self, place: Place, good: GoodId, owner: Option<AgentId>) -> Qty {
        match self.lots.binary_search_by(|l| (l.place, l.good, l.owner).cmp(&(place, good, owner))) {
            Ok(i) => self.lots[i].qty,
            Err(_) => Qty::ZERO,
        }
    }

    /// Everything of every good the agent owns, anywhere, in units.
    pub fn owned_units(&self, a: AgentId) -> f64 {
        self.lots.iter().filter(|l| l.owner == Some(a)).map(|l| l.qty.as_f64()).sum()
    }

    fn add_lot(&mut self, place: Place, good: GoodId, owner: Option<AgentId>, qty: Qty) {
        if qty == Qty::ZERO {
            return;
        }
        match self.lots.binary_search_by(|l| (l.place, l.good, l.owner).cmp(&(place, good, owner))) {
            Ok(i) => self.lots[i].qty = self.lots[i].qty.saturating_add(qty),
            Err(i) => self.lots.insert(i, Lot { place, good, owner, qty }),
        }
    }

    /// Takes up to `qty` out of the lots at a place: those of `first`, then nobody's, then the
    /// others' by owner ID. What the lots lack of `qty` counts as nobody's. Totals are not touched.
    fn take_lots(&mut self, place: Place, good: GoodId, qty: Qty, first: Option<AgentId>) -> Vec<(Option<AgentId>, Qty)> {
        let range = self.lots_at(place, good);
        let mut order: Vec<usize> = range.clone().collect();
        // Within the range nobody's lot comes first, then owners by ID; `first` is moved to the front.
        if let Some(at) = first.and_then(|f| order.iter().position(|i| self.lots[*i].owner == Some(f))) {
            let own = order.remove(at);
            order.insert(0, own);
        }
        let mut left = qty;
        let mut out: Vec<(Option<AgentId>, Qty)> = Vec::new();
        for i in order {
            if left == Qty::ZERO {
                break;
            }
            let part = self.lots[i].qty.min(left);
            self.lots[i].qty = self.lots[i].qty.saturating_sub(part);
            left = left.saturating_sub(part);
            out.push((self.lots[i].owner, part));
        }
        if left > Qty::ZERO {
            match out.iter_mut().find(|(owner, _)| owner.is_none()) {
                Some((_, q)) => *q = q.saturating_add(left),
                None => out.push((None, left)),
            }
        }
        self.drop_empty(range);
        out
    }

    /// Takes `part` out of the lots at a place in proportion to their size, as decay does. What
    /// rounding leaves over is taken from the lots in order. Totals are not touched.
    fn take_share(&mut self, place: Place, good: GoodId, part: Qty) -> Vec<(Option<AgentId>, Qty)> {
        let range = self.lots_at(place, good);
        let there: u128 = self.lots[range.clone()].iter().map(|l| l.qty.0 as u128).sum();
        let mut out = Vec::new();
        if there == 0 {
            return vec![(None, part)];
        }
        let part = part.0.min(there.min(u64::MAX as u128) as u64);
        let mut taken = 0u64;
        for i in range.clone() {
            let share = (self.lots[i].qty.0 as u128 * part as u128 / there) as u64;
            self.lots[i].qty = Qty(self.lots[i].qty.0 - share);
            taken += share;
            out.push((self.lots[i].owner, Qty(share)));
        }
        for (k, i) in range.clone().enumerate() {
            let extra = (part - taken).min(self.lots[i].qty.0);
            self.lots[i].qty = Qty(self.lots[i].qty.0 - extra);
            taken += extra;
            out[k].1 = Qty(out[k].1.0 + extra);
        }
        out.retain(|(_, q)| *q > Qty::ZERO);
        self.drop_empty(range);
        out
    }

    fn drop_empty(&mut self, range: std::ops::Range<usize>) {
        if self.lots[range.clone()].iter().any(|l| l.qty == Qty::ZERO) {
            let mut i = range.start;
            let mut end = range.end;
            while i < end {
                if self.lots[i].qty == Qty::ZERO {
                    self.lots.remove(i);
                    end -= 1;
                } else {
                    i += 1;
                }
            }
        }
    }

    /// Goods arrive at a place from outside the ledger's view (a source of the stage 1 harness,
    /// whose stock was booked when it was produced). The total and the lots change, the ledger does not.
    pub(crate) fn receive(&mut self, place: Place, good: GoodId, qty: Qty, owner: Option<AgentId>) {
        if let Some(slot) = self.total_mut(place, good) {
            *slot = slot.saturating_add(qty);
            self.add_lot(place, good, owner, qty);
        }
    }

    /// Goods enter the world at a place, owned by `owner`. Books inflow.
    pub fn create(&mut self, place: Place, good: GoodId, qty: Qty, owner: Option<AgentId>) {
        if self.total_mut(place, good).is_some() {
            self.receive(place, good, qty, owner);
            self.ledger.add_inflow(good, qty);
        }
    }

    /// Goods leave the world from a place: the lots of `first` go first, then nobody's, then the
    /// others'. Books outflow. Returns what left, per owner; never more than was there.
    pub fn destroy(&mut self, place: Place, good: GoodId, qty: Qty, first: Option<AgentId>) -> Vec<(Option<AgentId>, Qty)> {
        let Some(slot) = self.total_mut(place, good) else { return Vec::new() };
        let gone = qty.min(*slot);
        *slot = slot.saturating_sub(gone);
        self.ledger.add_outflow(good, gone);
        if gone == Qty::ZERO { Vec::new() } else { self.take_lots(place, good, gone, first) }
    }

    /// Moves goods between places. Lots owned by `first` go first, then nobody's, then others' by
    /// owner ID. With `to_owner`, the moved lots that were `first`'s or nobody's become that
    /// owner's; the others stay whose they were. Returns what moved, per owner it was taken from.
    pub fn shift(&mut self, from: Place, to: Place, good: GoodId, qty: Qty, first: Option<AgentId>, to_owner: Option<AgentId>) -> Vec<(Option<AgentId>, Qty)> {
        if self.total_mut(to, good).is_none() {
            return Vec::new();
        }
        let Some(slot) = self.total_mut(from, good) else { return Vec::new() };
        let moved = qty.min(*slot);
        if moved == Qty::ZERO {
            return Vec::new();
        }
        *slot = slot.saturating_sub(moved);
        if let Some(slot) = self.total_mut(to, good) {
            *slot = slot.saturating_add(moved);
        }
        let parts = self.take_lots(from, good, moved, first);
        for (owner, part) in &parts {
            let becomes = if to_owner.is_some() && (*owner == first || owner.is_none()) { to_owner } else { *owner };
            self.add_lot(to, good, becomes, *part);
        }
        parts
    }

    /// Part of a good at a place turns into another good there, as spoiling does; each part stays
    /// its owner's. Books the one as outflow and the other as inflow.
    pub(crate) fn turn(&mut self, place: Place, good: GoodId, into: GoodId, part: Qty) {
        let Some(slot) = self.total_mut(place, good) else { return };
        let part = part.min(*slot);
        if part == Qty::ZERO {
            return;
        }
        *slot = slot.saturating_sub(part);
        if let Some(slot) = self.total_mut(place, into) {
            *slot = slot.saturating_add(part);
        }
        for (owner, q) in self.take_share(place, good, part) {
            self.add_lot(place, into, owner, q);
        }
        self.ledger.add_outflow(good, part);
        self.ledger.add_inflow(into, part);
    }

    /// Part of a good at a place is lost, every owner's share alike, as a leak does. Books outflow.
    pub(crate) fn lose(&mut self, place: Place, good: GoodId, part: Qty) {
        let Some(slot) = self.total_mut(place, good) else { return };
        let part = part.min(*slot);
        if part == Qty::ZERO {
            return;
        }
        *slot = slot.saturating_sub(part);
        self.take_share(place, good, part);
        self.ledger.add_outflow(good, part);
    }

    /// Notes whose goods, other than its own, the agent's action brought into its hands or used up.
    pub(crate) fn note_used(&mut self, a: AgentId, moved: &[(Option<AgentId>, Qty)]) {
        for owner in self.others_goods(a, moved) {
            let noted = &mut self.agents[a.index()].used_of;
            if let Err(at) = noted.binary_search(&owner) {
                noted.insert(at, owner);
            }
        }
    }

    /// The owners, other than the agent, of goods that moved or were used up: by ID, each once.
    pub fn others_goods(&self, a: AgentId, moved: &[(Option<AgentId>, Qty)]) -> Vec<AgentId> {
        let mut owners: Vec<AgentId> = moved.iter().filter(|(_, q)| *q > Qty::ZERO).filter_map(|(o, _)| *o).filter(|o| *o != a).collect();
        owners.sort();
        owners.dedup();
        owners
    }

    /// Every place there is, in the order lots are sorted by.
    fn places(&self) -> Vec<Place> {
        let mut out: Vec<Place> = self.agents.iter().map(|a| Place::Hands(a.id)).collect();
        out.extend(self.objects.iter().map(|o| Place::Inputs(o.id)));
        out.extend(self.objects.iter().map(|o| Place::Outputs(o.id)));
        out.extend(self.objects.iter().map(|o| Place::Stored(o.id)));
        out.extend((0..self.floor.len()).map(|r| Place::Floor(RoomId(r as u16))));
        out.push(Place::Air);
        out
    }

    /// Whose goods are at a place when nothing else says so: one's own in one's hands (nobody's
    /// in a dead agent's), the object's owner's in an object, the room's owner's on a floor,
    /// nobody's in the air.
    fn default_owner(&self, place: Place) -> Option<AgentId> {
        match place {
            Place::Hands(a) => self.agents.get(a.index()).filter(|x| x.alive).map(|x| x.id),
            Place::Inputs(o) | Place::Outputs(o) | Place::Stored(o) => self.objects.get(o.index()).and_then(|x| x.owner),
            Place::Floor(r) => self.station.rooms.get(r.index()).and_then(|x| x.owner),
            Place::Air => None,
        }
    }

    /// Makes the lots agree with the totals as they stand: what the lots lack goes to the place's
    /// default owner, what they have too much is taken from them. For a new world, and for states
    /// edited by hand (tests, old saves).
    pub fn adopt_totals(&mut self) {
        for place in self.places() {
            for g in 0..self.catalogue.goods.len() {
                let good = GoodId(g as u16);
                let total = self.total(place, good);
                let in_lots = self.lots[self.lots_at(place, good)].iter().fold(Qty::ZERO, |sum, l| sum.saturating_add(l.qty));
                if in_lots < total {
                    self.add_lot(place, good, self.default_owner(place), total.saturating_sub(in_lots));
                } else if in_lots > total {
                    self.take_lots(place, good, in_lots.saturating_sub(total), None);
                }
            }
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
    /// `objects_per_type_seen` nearest it can reach that are its own or nobody's, and as many of
    /// the nearest that are someone else's, by path length, ties by ID; and for every good, the
    /// nearest of its own or nobody's that holds some of it. (Counting them together
    /// hid the common store behind other people's shelves: traced in stage 3, people died of
    /// thirst not knowing of 400 units of water.) Listed by ID. Both what a brain is shown and
    /// what it is offered are drawn from this.
    pub fn visible_objects_with_distance(&self, a: AgentId) -> Vec<(ObjectId, u32)> {
        if self.objects.is_empty() {
            return Vec::new();
        }
        let table = self.station.distances(self.agents[a.index()].pos);
        // Sorted by type, then whether it is another's, then distance, then ID.
        let mut near: Vec<(u16, bool, u32, ObjectId)> = self
            .objects
            .iter()
            .filter_map(|o| self.station.distance_in(&table, o.pos).map(|d| (o.kind.0, o.owner.is_some_and(|owner| owner != a), d, o.id)))
            .collect();
        near.sort();
        let mut out = Vec::new();
        let mut taken = 0;
        let mut group = None;
        // Which goods the things listed for the group so far hold (to be taken: stored or made).
        let goods = self.catalogue.goods.len();
        let mut covered = vec![false; goods];
        for (k, others, d, id) in near {
            if group != Some((k, others)) {
                group = Some((k, others));
                taken = 0;
                covered.iter_mut().for_each(|c| *c = false);
            }
            let o = &self.objects[id.index()];
            let holds = |g: usize| o.stored[g] > Qty::ZERO || o.outputs[g] > Qty::ZERO;
            // Besides the nearest few: the nearest place, among one's own and nobody's, where each
            // good is to be had. People know where the store that still has water is, not only
            // the nearest shelves. (Traced in stage 3: 200 units of water stood untouched on the
            // two common shelves beyond the two nearest, which held none, while people died of thirst.)
            let news = !others && (0..goods).any(|g| holds(g) && !covered[g]);
            if taken < self.settings.objects_per_type_seen || news {
                out.push((id, d));
                taken += 1;
                for (g, c) in covered.iter_mut().enumerate() {
                    *c |= holds(g);
                }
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

    /// The people an agent takes in: of the living in its room, the next `people_seen` after its
    /// own ID, wrapping round. Both what a brain is shown and what it is offered go by this.
    pub fn people(&self, a: AgentId) -> Vec<AgentId> {
        let Some(room) = self.agents.get(a.index()).filter(|x| x.alive).and_then(|x| x.room) else { return Vec::new() };
        let others: Vec<AgentId> = self.present(room).into_iter().filter(|o| *o != a).collect();
        let from = others.partition_point(|o| *o < a);
        others[from..].iter().chain(&others[..from]).take(self.settings.people_seen).copied().collect()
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
            // What is done to a person, or to nothing, touches nobody's thing.
            Action::Give { .. } | Action::Attack { .. } | Action::Observe { .. } | Action::Talk { .. } | Action::Agree { .. } => None,
        };
        owner.filter(|o| *o != a)
    }

    /// Whether an agreement in force lets the agent do this to the owner's thing: one between the
    /// two with a permit by the owner whose deed covers the action.
    pub fn permitted(&self, a: AgentId, action: &crate::action::Action) -> bool {
        use crate::agreement::Duty;
        let Some(owner) = self.owner_touched(a, action) else { return false };
        self.in_force.iter().filter_map(|id| self.agreement(*id)).any(|x| {
            x.parties.contains(&a) && x.parties.contains(&owner) && x.terms.iter().any(|t| t.by == owner && matches!(&t.duty, Duty::Permit(deed) if deed.covers(a, action, self)))
        })
    }

    /// Puts the scenario's agreements in force at minute 0.
    fn start_agreements(&mut self, scenario: &Scenario) {
        use crate::agreement::{Deed, Duty, Term};
        for setup in &scenario.agreements {
            let (a, b) = (AgentId(setup.a), AgentId(setup.b));
            let party = |is_a: bool| if is_a { a } else { b };
            let terms: Vec<Term> = setup
                .terms
                .iter()
                .map(|t| {
                    let by = party(t.by_a);
                    // An object type means the object of that type the term's party owns, else the first.
                    let object = t.object.and_then(|kind| {
                        let of_kind = || self.objects.iter().filter(move |o| o.kind == kind);
                        of_kind().find(|o| o.owner == Some(by)).or_else(|| of_kind().next()).map(|o| o.id)
                    });
                    let room = if t.room { self.agents.get(by.index()).and_then(|x| x.room) } else { None };
                    let deed = Deed { kind: t.kind, good: t.good, qty: t.qty, object, room, toward: t.toward_a.map(party), minutes: t.minutes };
                    Term { by, duty: if t.permit { Duty::Permit(deed) } else { Duty::Perform(deed) }, schedule: t.schedule }
                })
                .collect();
            let id = self.draft(a, b, terms.clone(), setup.days);
            self.enforce(id, terms, Minutes(0));
        }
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
        // The lots at every place add up to what is there, and no lot is elsewhere.
        let mut at = 0;
        for place in self.places() {
            for g in 0..self.catalogue.goods.len() {
                let good = GoodId(g as u16);
                let mut in_lots = Qty::ZERO;
                while at < self.lots.len() && (self.lots[at].place, self.lots[at].good) == (place, good) {
                    in_lots = in_lots.saturating_add(self.lots[at].qty);
                    at += 1;
                }
                let held = self.total(place, good);
                if in_lots != held {
                    return Err(ConservationError { good, inflow: in_lots, outflow: Qty::ZERO, held, place: Some(place) });
                }
            }
        }
        if let Some(stray) = self.lots.get(at) {
            return Err(ConservationError { good: stray.good, inflow: stray.qty, outflow: Qty::ZERO, held: Qty::ZERO, place: Some(stray.place) });
        }
        for g in 0..self.catalogue.goods.len() {
            let held_by_agents = self.agents.iter().fold(Qty::ZERO, |sum, a| sum.saturating_add(a.holdings[g]));
            let held = self.sources.iter().filter(|s| s.good.index() == g).fold(held_by_agents, |sum, s| sum.saturating_add(s.stock));
            let held = self.objects.iter().fold(held, |sum, o| sum.saturating_add(o.inputs[g]).saturating_add(o.outputs[g]).saturating_add(o.stored[g]));
            let held = self.floor.iter().fold(held, |sum, f| sum.saturating_add(f[g]));
            let held = held.saturating_add(self.air.get(g).copied().unwrap_or_default());
            let (inflow, outflow) = (self.ledger.inflow[g], self.ledger.outflow[g]);
            if inflow.0.checked_sub(outflow.0) != Some(held.0) {
                return Err(ConservationError { good: GoodId(g as u16), inflow, outflow, held, place: None });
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
        w.adopt_totals();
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
