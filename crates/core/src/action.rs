//! The primitive actions of the harness: what is possible, and what each does.
//!
//! This module knows only what is physically possible. What an agent wants is the brain's business.

use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::data::{NeedKind, Settings};
use crate::infrastructure::Switch;
use crate::station::Pos;
use crate::units::{AgentId, GoodId, HOUR, Minutes, NO_ROOM, NeedId, ObjectId, Qty, RecipeId, SourceId};
use crate::world::{Place, SimRng, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Gather { source: SourceId },
    Craft { recipe: RecipeId },
    Consume { good: GoodId },
    Rest { minutes: u32 },
    /// Doing nothing. Always possible, so an agent is never without an option.
    Wait { minutes: u32 },
    /// Walk to a tile. Any action that takes place elsewhere implies a walk there first.
    Move { to: Pos },
    /// Collect from an object's output buffer.
    GatherFrom { object: ObjectId, good: GoodId },
    /// Set a good down: on the floor of the room (none), or into an object's hopper if a process
    /// takes the good, otherwise into its storage.
    Put { good: GoodId, into: Option<ObjectId> },
    /// Pick a good up: from the floor of the room (none), or from an object's storage.
    Take { good: GoodId, from: Option<ObjectId> },
    /// Rest using an object, such as a bed.
    RestAt { object: ObjectId, minutes: u32 },
    /// Switch an object, or a room's connection to the grid, on or off. Anyone standing there can.
    Operate { switch: Switch, on: bool },
    /// Restore some of an object's condition with the goods its type names.
    Repair { object: ObjectId },
    /// Relieve oneself: on the floor of the room (none), or into an object that accepts what the body gives up.
    Relieve { at: Option<ObjectId> },
    /// Hand goods to someone in the same room.
    Give { to: AgentId, good: GoodId, qty: Qty },
    /// Injure someone in the same room.
    Attack { target: AgentId },
    /// Watch the room one stands in.
    Observe { minutes: u32 },
    /// Tell someone in the same room a fact one knows.
    Talk { to: AgentId, fact: crate::knowledge::FactId },
    /// Put drafted terms to someone in the same room; or, naming an agreement in force between
    /// the two, end it to the other's face.
    Agree { with: AgentId, draft: crate::agreement::AgreementId },
}

/// What kind of action it is, with its parameters left out.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum ActionKind {
    Gather,
    Craft,
    Consume,
    Rest,
    Wait,
    Move,
    GatherFrom,
    Put,
    Take,
    RestAt,
    Operate,
    Repair,
    Relieve,
    Give,
    Attack,
    Observe,
    Talk,
    Agree,
}

impl ActionKind {
    /// Every kind, in declaration order.
    pub const ALL: [ActionKind; 18] = [
        ActionKind::Gather,
        ActionKind::Craft,
        ActionKind::Consume,
        ActionKind::Rest,
        ActionKind::Wait,
        ActionKind::Move,
        ActionKind::GatherFrom,
        ActionKind::Put,
        ActionKind::Take,
        ActionKind::RestAt,
        ActionKind::Operate,
        ActionKind::Repair,
        ActionKind::Relieve,
        ActionKind::Give,
        ActionKind::Attack,
        ActionKind::Observe,
        ActionKind::Talk,
        ActionKind::Agree,
    ];

    /// The kind's name as data files write it.
    pub fn key(self) -> &'static str {
        match self {
            ActionKind::Gather => "gather",
            ActionKind::Craft => "craft",
            ActionKind::Consume => "consume",
            ActionKind::Rest => "rest",
            ActionKind::Wait => "wait",
            ActionKind::Move => "move",
            ActionKind::GatherFrom => "gather_from",
            ActionKind::Put => "put",
            ActionKind::Take => "take",
            ActionKind::RestAt => "rest_at",
            ActionKind::Operate => "operate",
            ActionKind::Repair => "repair",
            ActionKind::Relieve => "relieve",
            ActionKind::Give => "give",
            ActionKind::Attack => "attack",
            ActionKind::Observe => "observe",
            ActionKind::Talk => "talk",
            ActionKind::Agree => "agree",
        }
    }

    pub fn from_key(key: &str) -> Option<ActionKind> {
        ActionKind::ALL.into_iter().find(|k| k.key() == key)
    }
}

impl Action {
    pub fn kind(&self) -> ActionKind {
        match self {
            Action::Gather { .. } => ActionKind::Gather,
            Action::Craft { .. } => ActionKind::Craft,
            Action::Consume { .. } => ActionKind::Consume,
            Action::Rest { .. } => ActionKind::Rest,
            Action::Wait { .. } => ActionKind::Wait,
            Action::Move { .. } => ActionKind::Move,
            Action::GatherFrom { .. } => ActionKind::GatherFrom,
            Action::Put { .. } => ActionKind::Put,
            Action::Take { .. } => ActionKind::Take,
            Action::RestAt { .. } => ActionKind::RestAt,
            Action::Operate { .. } => ActionKind::Operate,
            Action::Repair { .. } => ActionKind::Repair,
            Action::Relieve { .. } => ActionKind::Relieve,
            Action::Give { .. } => ActionKind::Give,
            Action::Attack { .. } => ActionKind::Attack,
            Action::Observe { .. } => ActionKind::Observe,
            Action::Talk { .. } => ActionKind::Talk,
            Action::Agree { .. } => ActionKind::Agree,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    Done,
    Got { good: GoodId, qty: Qty },
    /// Set down, or handed over, this much.
    Left { good: GoodId, qty: Qty },
    /// Used up this much: eaten or drunk.
    UsedUp { good: GoodId, qty: Qty },
    Failed,
    /// Stopped before its end.
    Cut,
}

/// Every action physically open to the agent now, in a fixed order: Gather by source,
/// Craft by recipe, Consume by good, Rest by option; then, per object the agent knows of in
/// object order, GatherFrom, Put and Take by good, RestAt by option, Repair, its switch if it has
/// processes, and Relieve; then Put, Take and Relieve on the floor and the switch of the room the
/// agent is in; then, per person it takes in, a Give of each good held, an Attack, and a Talk for
/// each of the newest few facts shown to it that this person did not tell it; then
/// Observe by option; then one Wait. Never empty.
pub fn candidates(w: &World, a: AgentId) -> Vec<Action> {
    let mut out = Vec::new();
    let goods = || (0..w.catalogue.goods.len()).map(|i| GoodId(i as u16));
    let all = w.visible_sources(a).map(|s| Action::Gather { source: s.id });
    let all = all.chain((0..w.catalogue.recipes.len()).map(|i| Action::Craft { recipe: RecipeId(i as u16) }));
    let all = all.chain(goods().map(|good| Action::Consume { good }));
    let all = all.chain(w.settings.rest_options_minutes.iter().map(|m| Action::Rest { minutes: *m }));
    out.extend(all.filter(|action| is_legal(w, a, action)));
    // The objects known of are reachable by construction, so no path is searched again here.
    for object in w.visible_objects(a) {
        let at_object = goods()
            .map(|good| Action::GatherFrom { object, good })
            .chain(goods().map(|good| Action::Put { good, into: Some(object) }))
            .chain(goods().map(|good| Action::Take { good, from: Some(object) }))
            .chain(w.settings.rest_options_minutes.iter().map(|m| Action::RestAt { object, minutes: *m }))
            .chain(std::iter::once(Action::Repair { object }))
            .chain((!w.object_type(object).processes.is_empty()).then(|| Action::Operate { switch: Switch::Object(object), on: !w.objects[object.index()].on }))
            .chain(std::iter::once(Action::Relieve { at: Some(object) }));
        out.extend(at_object.filter(|action| possible(w, a, action)));
    }
    let on_floor = goods()
        .map(|good| Action::Put { good, into: None })
        .chain(goods().map(|good| Action::Take { good, from: None }))
        .chain(std::iter::once(Action::Relieve { at: None }));
    out.extend(on_floor.filter(|action| possible(w, a, action)));
    if let Some(room) = w.agents[a.index()].room {
        out.push(Action::Operate { switch: Switch::Room(room), on: !w.station.rooms[room.index()].powered });
        let handful = Qty::from_f64(w.settings.handle_units);
        for person in w.people(a) {
            out.extend(goods().map(|good| Action::Give { to: person, good, qty: w.agents[a.index()].holdings[good.index()].min(handful) }).filter(|action| possible(w, a, action)));
            out.push(Action::Attack { target: person });
            out.extend(tellable(&shown_facts(w, a), person, w.settings.facts_offered).map(|fact| Action::Talk { to: person, fact }));
            // An agreement in force between the two can be ended to the other's face.
            out.extend(w.agreements_of(a).iter().filter(|x| x.with == person).map(|x| Action::Agree { with: person, draft: x.id }));
        }
        out.extend(w.settings.observe_options_minutes.iter().map(|m| Action::Observe { minutes: *m }));
    }
    out.push(Action::Wait { minutes: w.settings.wait_minutes });
    out
}

/// Where an action takes place: the tile to stand on. None for actions done on the spot.
pub fn place_of(w: &World, a: AgentId, action: &Action) -> Option<Pos> {
    let at = |o: ObjectId| w.objects.get(o.index()).map(|o| o.pos);
    match *action {
        Action::Move { to } => Some(to),
        Action::GatherFrom { object, .. } | Action::RestAt { object, .. } | Action::Repair { object } | Action::Relieve { at: Some(object) } => at(object),
        Action::Relieve { at: None } => None,
        Action::Operate { switch: Switch::Object(object), .. } => at(object),
        Action::Operate { switch: Switch::Room(room), .. } => room_switch(w, a, room),
        Action::Put { into: Some(object), .. } | Action::Take { from: Some(object), .. } => at(object),
        Action::Put { into: None, .. } | Action::Take { from: None, .. } => None,
        Action::Craft { recipe } => machine_for(w, a, recipe).and_then(at),
        Action::Gather { .. } | Action::Consume { .. } | Action::Rest { .. } | Action::Wait { .. } => None,
        // Between people everything happens where they stand: in the same room.
        Action::Give { .. } | Action::Attack { .. } | Action::Observe { .. } | Action::Talk { .. } | Action::Agree { .. } => None,
    }
}

/// The facts an agent is shown: the newest `facts_shown` it knows, oldest first.
pub fn shown_facts(w: &World, a: AgentId) -> Vec<crate::knowledge::Fact> {
    let known = &w.agents[a.index()].knowledge;
    known[known.len().saturating_sub(w.settings.facts_shown)..].to_vec()
}

/// Of the facts shown, the newest `limit` this person did not tell: what there is to tell them.
pub fn tellable(shown: &[crate::knowledge::Fact], person: AgentId, limit: usize) -> impl Iterator<Item = crate::knowledge::FactId> + '_ {
    shown.iter().rev().filter(move |f| f.source != crate::knowledge::FactSource::Told(person)).take(limit).map(|f| f.id)
}

/// The object a recipe tied to a kind of machine would be made at: the nearest one the agent knows
/// of that is in working order and has a free place. None for a recipe made anywhere, or if there is none.
pub fn machine_for(w: &World, a: AgentId, recipe: RecipeId) -> Option<ObjectId> {
    let kind = w.catalogue.recipes.get(recipe.index())?.at?;
    w.visible_objects_with_distance(a)
        .into_iter()
        .filter(|(o, _)| {
            let obj = &w.objects[o.index()];
            obj.kind == kind && obj.condition > 0.0 && has_free_place(w, *o)
        })
        .min_by_key(|(o, d)| (*d, *o))
        .map(|(o, _)| o)
}

/// Where a room's switch is: at any of its doors. The agent's own tile if it stands at one,
/// otherwise the nearest door it can reach, or the room's first tile if it has no door.
fn room_switch(w: &World, a: AgentId, room: crate::station::RoomId) -> Option<Pos> {
    let r = w.station.rooms.get(room.index())?;
    let here = w.agents[a.index()].pos;
    if r.doors.contains(&here) {
        return Some(here);
    }
    let table = w.station.distances(here);
    let nearest = r.doors.iter().filter_map(|d| w.station.distance_in(&table, *d).map(|dist| (dist, *d))).min();
    nearest.map(|(_, d)| d).or_else(|| r.doors.first().copied()).or_else(|| r.tiles.first().copied())
}

/// Minutes to walk a number of tiles: `ceil(tiles × walk_minutes_per_tile)`, at least 1 for any walk.
pub fn walk_minutes(tiles: usize, s: &Settings) -> u64 {
    if tiles == 0 {
        return 0;
    }
    let m = (tiles as f64 * s.walk_minutes_per_tile).ceil();
    if m.is_finite() && m >= 1.0 { m as u64 } else { 1 }
}

pub fn is_legal(w: &World, a: AgentId, action: &Action) -> bool {
    // Acting on a thing implies walking to it, so a place no path leads to rules the action out.
    if let Some(p) = place_of(w, a, action)
        && !w.reachable(a, p)
    {
        return false;
    }
    possible(w, a, action)
}

/// How much more of a good the object can take: hopper room if a process takes it, else storage room.
pub fn room_for(w: &World, object: ObjectId, good: GoodId) -> Qty {
    let o = &w.objects[object.index()];
    let def = w.object_type(object);
    if def.takes_input(good) {
        def.input_cap.saturating_sub(o.inputs[good.index()])
    } else {
        let stored = o.stored.iter().fold(Qty::ZERO, |sum, q| sum.saturating_add(*q));
        def.storage.saturating_sub(stored)
    }
}

/// What relieving would give now: per pressure need that is not full (and, at an object, whose good
/// it accepts and has room for), the need, the good and how much of it.
pub fn relief(w: &World, a: AgentId, at: Option<ObjectId>) -> Vec<(NeedId, GoodId, Qty)> {
    let fill = &w.agents[a.index()].needs.fill;
    let mut out = Vec::new();
    for (i, def) in w.catalogue.needs.iter().enumerate() {
        let (NeedKind::Pressure, Some(good)) = (def.kind, def.produces) else { continue };
        if fill[i] >= 1.0 {
            continue;
        }
        let qty = Qty::from_f64(def.per_fill.as_f64() * (1.0 - fill[i]));
        if let Some(object) = at {
            let kind = w.object_type(object);
            let room = kind.output_cap.saturating_sub(w.objects[object.index()].outputs[good.index()]);
            if !kind.accepts.contains(&good) || qty > room {
                continue;
            }
        }
        out.push((NeedId(i as u16), good, qty));
    }
    out
}

/// Whether the object has a free place for one more user.
pub fn has_free_place(w: &World, object: ObjectId) -> bool {
    let limit = w.object_type(object).users;
    limit == 0 || w.objects[object.index()].users.len() < limit as usize
}

/// Legality apart from whether the place can be reached.
fn possible(w: &World, a: AgentId, action: &Action) -> bool {
    let agent = &w.agents[a.index()];
    let free_to_carry = w.settings.carry_capacity - w.carried_weight(a) > NO_ROOM;
    let good_ok = |g: GoodId| g.index() < w.catalogue.goods.len();
    // Ownership is recorded, not enforced (spec section 5): anyone present may use or take.
    let usable = |o: ObjectId| o.index() < w.objects.len() && w.objects[o.index()].condition > 0.0;
    match *action {
        Action::GatherFrom { object, good } => good_ok(good) && usable(object) && w.objects[object.index()].outputs[good.index()] > Qty::ZERO && free_to_carry,
        Action::Put { good, into: Some(object) } => {
            good_ok(good) && usable(object) && agent.holdings[good.index()] > Qty::ZERO && room_for(w, object, good) > Qty::ZERO
        }
        Action::Put { good, into: None } => good_ok(good) && agent.room.is_some() && agent.holdings[good.index()] > Qty::ZERO,
        Action::Take { good, from: Some(object) } => {
            good_ok(good) && object.index() < w.objects.len() && w.objects[object.index()].stored[good.index()] > Qty::ZERO && free_to_carry
        }
        Action::Take { good, from: None } => good_ok(good) && agent.room.is_some_and(|r| w.floor[r.index()][good.index()] > Qty::ZERO) && free_to_carry,
        Action::RestAt { object, minutes } => {
            usable(object) && !w.object_type(object).need_effects.is_empty() && w.settings.rest_options_minutes.contains(&minutes) && has_free_place(w, object)
        }
        Action::Relieve { at: None } => agent.room.is_some() && !relief(w, a, None).is_empty(),
        Action::Relieve { at: Some(object) } => usable(object) && has_free_place(w, object) && !relief(w, a, Some(object)).is_empty(),
        Action::Operate { switch: Switch::Object(object), .. } => object.index() < w.objects.len(),
        Action::Operate { switch: Switch::Room(room), .. } => room.index() < w.station.rooms.len(),
        Action::Repair { object } => {
            object.index() < w.objects.len() && w.objects[object.index()].condition < 1.0 && {
                let def = w.object_type(object);
                !def.repair.is_empty() && def.repair.iter().all(|(g, q)| agent.holdings[g.index()] >= *q)
            }
        }
        Action::Gather { source } => w.visible_sources(a).any(|s| s.id == source) && w.settings.carry_capacity - w.carried_weight(a) > NO_ROOM,
        Action::Craft { recipe } => match w.catalogue.recipes.get(recipe.index()) {
            Some(def) => {
                agent.known_recipes.contains(&recipe)
                    && def.inputs.iter().all(|(g, q)| agent.holdings[g.index()] >= *q)
                    && (def.at.is_none() || machine_for(w, a, recipe).is_some())
                    && (def.power <= 0.0 || w.grid_up)
            }
            None => false,
        },
        Action::Consume { good } => match w.catalogue.goods.get(good.index()) {
            Some(def) => !def.effects.is_empty() && agent.holdings[good.index()] > Qty::ZERO,
            None => false,
        },
        Action::Rest { minutes } => w.settings.rest_options_minutes.contains(&minutes),
        Action::Wait { minutes } => minutes == w.settings.wait_minutes,
        // Reachability was checked above.
        Action::Move { .. } => true,
        Action::Give { to, good, qty } => w.together(a, to) && good_ok(good) && qty > Qty::ZERO && agent.holdings[good.index()] > Qty::ZERO,
        Action::Attack { target } => w.together(a, target),
        Action::Observe { minutes } => agent.room.is_some() && w.settings.observe_options_minutes.contains(&minutes),
        Action::Talk { to, fact } => w.together(a, to) && agent.knowledge.iter().any(|f| f.id == fact),
        Action::Agree { with, draft } => {
            w.together(a, with)
                && w.agreement(draft).is_some_and(|x| match x.status {
                    crate::agreement::Status::Drafted => x.parties == [a, with],
                    crate::agreement::Status::InForce => x.parties.contains(&a) && x.parties.contains(&with),
                    crate::agreement::Status::Over => false,
                })
        }
    }
}

/// The nominal length of an action. A consume may take longer; [`start`] gives the real time.
pub fn duration(w: &World, action: &Action) -> Minutes {
    let minutes = match *action {
        Action::Gather { .. } => w.settings.gather_minutes,
        Action::Craft { recipe } => w.catalogue.recipes[recipe.index()].minutes,
        Action::Consume { .. } => w.settings.consume_minutes,
        Action::Rest { minutes } | Action::Wait { minutes } | Action::RestAt { minutes, .. } | Action::Observe { minutes } => minutes,
        Action::Give { .. } => w.settings.give_minutes,
        Action::Attack { .. } => w.settings.attack_minutes,
        Action::Talk { .. } => w.settings.talk_minutes,
        Action::Agree { .. } => w.settings.agree_minutes,
        Action::GatherFrom { .. } => w.settings.gather_minutes,
        Action::Put { .. } => w.settings.put_minutes,
        Action::Take { .. } => w.settings.take_minutes,
        Action::Operate { .. } => w.settings.operate_minutes,
        Action::Repair { .. } => w.settings.repair_minutes,
        Action::Relieve { .. } => w.settings.relieve_minutes,
        // A walk is timed leg by leg by the run loop; a move to where one stands takes no time.
        Action::Move { .. } => 0,
    };
    Minutes(minutes as u64)
}

/// How long a consume of this amount takes: time per unit, but never less than the minimum.
pub fn consume_minutes(amount: Qty, minutes_per_unit: f64, minimum: u32) -> u64 {
    let by_amount = (amount.as_f64() * minutes_per_unit).ceil();
    let by_amount = if by_amount.is_finite() && by_amount > 0.0 { by_amount as u64 } else { 0 };
    by_amount.max(minimum as u64)
}

/// Called when the action begins. Removes recipe inputs and the consumed good, and says how
/// long the action will take; for a consume that depends on how much is used.
///
/// # Panics
/// If the action is not legal for the agent. Callers check with [`is_legal`] first.
pub fn start(w: &mut World, a: AgentId, action: &Action) -> Minutes {
    assert!(is_legal(w, a, action), "illegal action {action:?} for {a:?}");
    let mut takes = duration(w, action);
    match *action {
        Action::Craft { recipe } => {
            // At a machine, the crafter uses it for the time, which wears it.
            if let Some(machine) = machine_for(w, a, recipe) {
                w.objects[machine.index()].users.push(a);
            }
            let inputs = w.catalogue.recipes[recipe.index()].inputs.clone();
            for (good, qty) in inputs {
                let used = w.destroy(Place::Hands(a), good, qty, Some(a));
                w.note_used(a, &used);
            }
        }
        Action::Consume { good } => {
            let agent = &w.agents[a.index()];
            let amount = consume_amount(&w.catalogue.goods[good.index()].effects, &agent.needs.fill, agent.holdings[good.index()], w.settings.consume_max_units);
            let used = w.destroy(Place::Hands(a), good, amount, Some(a));
            w.note_used(a, &used);
            w.agents[a.index()].consuming = amount;
            takes = Minutes(consume_minutes(amount, w.catalogue.goods[good.index()].minutes_per_unit, w.settings.consume_minutes));
        }
        Action::RestAt { object, .. } | Action::Relieve { at: Some(object) } => w.objects[object.index()].users.push(a),
        Action::Repair { object } => {
            for (good, qty) in w.object_type(object).repair.clone() {
                let used = w.destroy(Place::Hands(a), good, qty, Some(a));
                w.note_used(a, &used);
            }
        }
        Action::Gather { .. }
        | Action::Rest { .. }
        | Action::Wait { .. }
        | Action::Move { .. }
        | Action::GatherFrom { .. }
        | Action::Put { .. }
        | Action::Take { .. }
        | Action::Operate { .. }
        | Action::Give { .. }
        | Action::Attack { .. }
        | Action::Observe { .. }
        | Action::Talk { .. }
        | Action::Agree { .. }
        | Action::Relieve { at: None } => {}
    }
    takes
}

/// How much of a good an agent uses up in one consume: at most `max_units`, at most what it holds,
/// and no more than it takes to fill the emptiest need the good serves.
pub fn consume_amount(effects: &[(crate::units::NeedId, f64)], needs: &[f64], held: Qty, max_units: f64) -> Qty {
    let wanted = effects
        .iter()
        .filter(|(_, fill)| *fill > 0.0)
        .map(|(need, fill)| (1.0 - needs[need.index()]).max(0.0) / fill)
        .fold(0.0, f64::max);
    Qty::from_f64(wanted).min(Qty::from_f64(max_units)).min(held)
}

/// The chance that a gather or craft fails, given the skill it uses.
pub fn fail_chance(base: f64, min: f64, skill: f64) -> f64 {
    (base * (1.0 - skill)).max(min)
}

/// Called at the action's end time `at`. Brings the agent's needs up to `at`, applies the
/// result and raises skill. Draws exactly one random number for a gather or craft, none otherwise.
pub fn finish(w: &mut World, a: AgentId, action: &Action, at: Minutes, rng: &mut SimRng) -> Outcome {
    let resting = matches!(action, Action::Rest { .. } | Action::RestAt { .. });
    let World { agents, catalogue, settings, .. } = w;
    agents[a.index()].needs.advance(catalogue, settings, at, resting);
    agents[a.index()].skills.fade(at, settings.skill_fade_per_day);

    match *action {
        Action::Gather { source } => {
            let skill = w.agents[a.index()].skills.gather;
            let failed = rng.random::<f64>() < fail_chance(w.settings.fail_chance_base, w.settings.fail_chance_min, skill);
            if failed {
                return Outcome::Failed;
            }
            w.advance_source(source, at);
            let good = w.sources[source.0 as usize].good;
            let weight = w.catalogue.goods[good.index()].weight;
            let free = (w.settings.carry_capacity - w.carried_weight(a)).max(0.0);
            let by_skill = Qty::from_f64(w.settings.gather_base_yield * (1.0 + w.settings.skill_yield_bonus * skill));
            let by_weight = if weight > 0.0 { Qty::from_f64(free / weight) } else { Qty(u64::MAX) };
            let src = &mut w.sources[source.0 as usize];
            let qty = by_skill.min(by_weight).min(src.stock);
            src.stock = src.stock.saturating_sub(qty);
            // What one gathers is one's own.
            w.receive(Place::Hands(a), good, qty, Some(a));
            let agent = &mut w.agents[a.index()];
            agent.skills.gather = (agent.skills.gather + w.settings.skill_gain_per_use).min(1.0);
            Outcome::Got { good, qty }
        }
        Action::Craft { recipe } => {
            if w.catalogue.recipes[recipe.index()].at.is_some() {
                for o in &mut w.objects {
                    o.users.retain(|u| *u != a);
                }
            }
            let skill = w.agents[a.index()].skills.recipes[recipe.index()];
            let failed = rng.random::<f64>() < fail_chance(w.settings.fail_chance_base, w.settings.fail_chance_min, skill);
            if failed {
                // The inputs were removed and booked as lost when the craft began.
                return Outcome::Failed;
            }
            let outputs = w.catalogue.recipes[recipe.index()].outputs.clone();
            // Practice shows in what the same inputs yield.
            let more = 1.0 + w.settings.craft_yield_bonus * skill;
            let mut first = Outcome::Done;
            for (good, qty) in outputs {
                let qty = Qty::from_f64(qty.as_f64() * more);
                // What one makes is one's own.
                w.create(Place::Hands(a), good, qty, Some(a));
                if first == Outcome::Done {
                    first = Outcome::Got { good, qty };
                }
            }
            let agent = &mut w.agents[a.index()];
            let s = &mut agent.skills.recipes[recipe.index()];
            *s = (*s + w.settings.skill_gain_per_use).min(1.0);
            first
        }
        Action::Consume { good } => {
            let qty = w.agents[a.index()].consuming;
            digest(w, a, good);
            Outcome::UsedUp { good, qty }
        }
        Action::Rest { .. } | Action::Wait { .. } | Action::Move { .. } | Action::Observe { .. } => Outcome::Done,
        Action::Give { to, good, qty } => {
            // The other is checked again now: it may have left or died meanwhile.
            if !w.together(a, to) {
                return Outcome::Failed;
            }
            let qty = qty.min(w.agents[a.index()].holdings[good.index()]).min(carryable(w, to, good));
            // A give that moves nothing (the other can carry no more) has not come about.
            if qty == Qty::ZERO {
                return Outcome::Failed;
            }
            // The giver's own go first and become the receiver's; what was another's stays theirs.
            w.shift(Place::Hands(a), Place::Hands(to), good, qty, Some(a), Some(to));
            Outcome::Left { good, qty }
        }
        Action::Agree { with, draft } => {
            // The other must still be there. What comes of it (the answer, or the ending of an
            // agreement in force) is the run loop's to settle, since it asks the brains.
            let live = w.agreement(draft).is_some_and(|x| x.status != crate::agreement::Status::Over && x.parties.contains(&a) && x.parties.contains(&with));
            if live && w.together(a, with) {
                Outcome::Done
            } else {
                if w.agreement(draft).is_some_and(|x| x.status == crate::agreement::Status::Drafted) {
                    w.close(draft);
                }
                Outcome::Failed
            }
        }
        Action::Talk { to, fact } => {
            // The listener learns the fact as told by the speaker, unless it knows it already.
            let Some(told) = w.agents[a.index()].knowledge.iter().find(|f| f.id == fact).cloned() else { return Outcome::Failed };
            if !w.together(a, to) {
                return Outcome::Failed;
            }
            w.learn(to, crate::knowledge::Fact { source: crate::knowledge::FactSource::Told(a), ..told });
            Outcome::Done
        }
        Action::Attack { target } => {
            // One number, whether or not the target is still there. The run loop deals the injury.
            let hit = rng.random::<f64>() < w.settings.attack_hit_chance;
            if hit && w.together(a, target) { Outcome::Done } else { Outcome::Failed }
        }
        Action::GatherFrom { object, good } => {
            let skill = w.agents[a.index()].skills.gather;
            let failed = rng.random::<f64>() < fail_chance(w.settings.fail_chance_base, w.settings.fail_chance_min, skill);
            if failed {
                return Outcome::Failed;
            }
            let by_skill = Qty::from_f64(w.settings.handle_units * (1.0 + w.settings.skill_yield_bonus * skill));
            let qty = by_skill.min(carryable(w, a, good)).min(w.objects[object.index()].outputs[good.index()]);
            // Whose the goods are does not change, except that what is nobody's becomes the taker's.
            let moved = w.shift(Place::Outputs(object), Place::Hands(a), good, qty, Some(a), Some(a));
            w.note_used(a, &moved);
            let agent = &mut w.agents[a.index()];
            agent.skills.gather = (agent.skills.gather + w.settings.skill_gain_per_use).min(1.0);
            Outcome::Got { good, qty }
        }
        Action::Put { good, into } => {
            let held = w.agents[a.index()].holdings[good.index()];
            let handle = Qty::from_f64(w.settings.handle_units);
            let (to, qty) = match into {
                Some(object) => {
                    let qty = held.min(handle).min(room_for(w, object, good));
                    (Some(if w.object_type(object).takes_input(good) { Place::Inputs(object) } else { Place::Stored(object) }), qty)
                }
                None => (w.agents[a.index()].room.map(Place::Floor), held.min(handle)),
            };
            let qty = match to {
                // Set down, goods stay whose they were; one's own go first.
                Some(to) => {
                    w.shift(Place::Hands(a), to, good, qty, Some(a), None);
                    qty
                }
                None => Qty::ZERO,
            };
            Outcome::Left { good, qty }
        }
        Action::Take { good, from } => {
            let limit = Qty::from_f64(w.settings.handle_units).min(carryable(w, a, good));
            let from = match from {
                Some(object) => Some(Place::Stored(object)),
                None => w.agents[a.index()].room.map(Place::Floor),
            };
            let qty = match from {
                Some(from) => {
                    let qty = limit.min(w.total(from, good));
                    let moved = w.shift(from, Place::Hands(a), good, qty, Some(a), Some(a));
                    w.note_used(a, &moved);
                    qty
                }
                None => Qty::ZERO,
            };
            Outcome::Got { good, qty }
        }
        Action::Relieve { at } => {
            let made = relief(w, a, at);
            if let Some(object) = at {
                w.objects[object.index()].users.retain(|u| *u != a);
            }
            let mut first = Outcome::Done;
            for (need, good, qty) in made {
                w.agents[a.index()].needs.fill[need.index()] = 1.0;
                let place = match (at, w.agents[a.index()].room) {
                    (Some(object), _) => Place::Outputs(object),
                    (None, Some(room)) => Place::Floor(room),
                    // Nowhere to put it: on the spot is only legal in a room.
                    (None, None) => continue,
                };
                // What a body gives up is the agent's.
                w.create(place, good, qty, Some(a));
                if first == Outcome::Done {
                    first = Outcome::Left { good, qty };
                }
            }
            first
        }
        Action::Operate { switch, on } => {
            match switch {
                Switch::Object(object) => w.objects[object.index()].on = on,
                Switch::Room(room) => w.station.rooms[room.index()].powered = on,
            }
            Outcome::Done
        }
        Action::Repair { object } => {
            let step = w.settings.repair_step;
            let o = &mut w.objects[object.index()];
            o.condition = (o.condition + step).min(1.0);
            Outcome::Done
        }
        Action::RestAt { object, minutes } => {
            w.objects[object.index()].users.retain(|u| *u != a);
            let hours = minutes as f64 / HOUR as f64;
            let effects = w.object_type(object).need_effects.clone();
            let agent = &mut w.agents[a.index()];
            for (need, per_hour) in effects {
                agent.needs.add(need, per_hour * hours);
            }
            Outcome::Done
        }
    }
}

/// Applies what a consume under way does: its full effect on the needs it serves, and the
/// pressure that builds as they are met.
fn digest(w: &mut World, a: AgentId, good: GoodId) {
    let agent = &mut w.agents[a.index()];
    let units = agent.consuming.as_f64();
    agent.consuming = Qty::ZERO;
    let before = agent.needs.fill.clone();
    for (need, fill) in &w.catalogue.goods[good.index()].effects {
        agent.needs.add(*need, fill * units);
    }
    for (p, def) in w.catalogue.needs.iter().enumerate() {
        if def.kind != NeedKind::Pressure {
            continue;
        }
        let fed: f64 = def.fed_by.iter().map(|n| (agent.needs.fill[n.index()] - before[n.index()]).max(0.0)).sum();
        agent.needs.add(NeedId(p as u16), -fed * def.pressure_per_fill);
    }
}

/// Ends an action before its time: needs are brought to `at` (as rest, for a rest), a rest at an
/// object counts for the minutes spent, the place at an object is freed. A consume takes its full
/// effect; a craft loses its inputs. Nothing else happens. A walk is ended by the run loop.
pub fn abort(w: &mut World, a: AgentId, action: &Action, began: Minutes, at: Minutes) {
    let resting = matches!(action, Action::Rest { .. } | Action::RestAt { .. });
    let World { agents, catalogue, settings, .. } = w;
    agents[a.index()].needs.advance(catalogue, settings, at, resting);
    agents[a.index()].skills.fade(at, settings.skill_fade_per_day);
    match *action {
        Action::RestAt { object, .. } => {
            w.objects[object.index()].users.retain(|u| *u != a);
            let hours = at.0.saturating_sub(began.0) as f64 / HOUR as f64;
            let effects = w.object_type(object).need_effects.clone();
            for (need, per_hour) in effects {
                w.agents[a.index()].needs.add(need, per_hour * hours);
            }
        }
        Action::Relieve { at: Some(object) } => w.objects[object.index()].users.retain(|u| *u != a),
        Action::Craft { .. } => {
            for o in &mut w.objects {
                o.users.retain(|u| *u != a);
            }
        }
        Action::Consume { good } => digest(w, a, good),
        _ => {}
    }
}

/// What an attack that hit does to its target: the injury, more with a weapon in the attacker's
/// hands, the stress of it, and the memory of who did it. The target's needs are up to date.
pub fn injure(w: &mut World, attacker: AgentId, target: AgentId) {
    let weapon = w.agents[attacker.index()].holdings.iter().zip(&w.catalogue.goods).filter(|(held, _)| **held >= Qty::UNIT).map(|(_, def)| def.attack).fold(0.0, f64::max);
    let injury = w.settings.attack_injury * (1.0 + weapon);
    let per_lost = w.settings.stress_per_health_lost;
    let needs = &mut w.agents[target.index()].needs;
    let lost = injury.min(needs.health).max(0.0);
    needs.health = (needs.health - injury).max(0.0);
    needs.stress = (needs.stress + lost * per_lost).clamp(0.0, 1.0);
    w.agents[target.index()].hurt_by = Some(attacker);
}

/// How much of a good the agent can still carry.
fn carryable(w: &World, a: AgentId, good: GoodId) -> Qty {
    let weight = w.catalogue.goods[good.index()].weight;
    let free = (w.settings.carry_capacity - w.carried_weight(a)).max(0.0);
    if weight > 0.0 { Qty::from_f64(free / weight) } else { Qty(u64::MAX) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use crate::units::*;

    const A0: AgentId = AgentId(0);

    #[test]
    fn candidates_in_fixed_order_and_never_empty() {
        let w = world(1);
        assert_eq!(
            candidates(&w, A0),
            vec![
                Action::Gather { source: SourceId(0) },
                Action::Gather { source: SourceId(1) },
                Action::Craft { recipe: COOK },
                Action::Consume { good: WATER },
                Action::Consume { good: PLANTS },
                Action::Rest { minutes: 60 },
                Action::Rest { minutes: 480 },
                Action::Wait { minutes: 30 },
            ]
        );
        let mut w = world(1);
        w.agents[0].holdings.fill(Qty::ZERO);
        w.sources.clear();
        assert_eq!(candidates(&w, A0).len(), 3);
    }

    #[test]
    fn switches_come_after_repair_and_before_the_wait() {
        let sim = social_sim(1);
        let w = &sim.world;
        let c = candidates(w, AgentId(2));
        let n = c.len();
        assert_eq!(c[n - 1], Action::Wait { minutes: 30 });
        // After the room's switch come the people (agent 3 is in the room) and the watching.
        let room_switch = c.iter().position(|a| *a == Action::Operate { switch: Switch::Room(crate::station::RoomId(1)), on: false }).unwrap();
        let water = GoodId(0);
        assert_eq!(c[room_switch + 1], Action::Give { to: AgentId(3), good: water, qty: Qty::units(2) });
        assert_eq!(&c[n - 4..n - 1], &[Action::Attack { target: AgentId(3) }, Action::Observe { minutes: 60 }, Action::Observe { minutes: 240 }]);
        // The tap (object 1) has a process and nothing to repair or relieve at: its switch is its last entry.
        let tap_switch = c.iter().position(|a| *a == Action::Operate { switch: Switch::Object(ObjectId(1)), on: false }).unwrap();
        assert!(matches!(c[tap_switch - 1], Action::GatherFrom { object: ObjectId(1), .. } | Action::Put { into: Some(ObjectId(1)), .. }), "{:?}", c[tap_switch - 1]);
        // The shelf and the bed have no processes, so no switch.
        assert!(!c.iter().any(|a| matches!(a, Action::Operate { switch: Switch::Object(ObjectId(0) | ObjectId(3)), .. })));
    }

    #[test]
    fn owned_source_is_not_offered_to_others() {
        let mut w = world(1);
        w.sources[0].owner = Some(AgentId(5));
        assert!(!is_legal(&w, A0, &Action::Gather { source: SourceId(0) }));
        assert!(is_legal(&w, AgentId(5), &Action::Gather { source: SourceId(0) }));
    }

    #[test]
    fn gather_moves_goods_from_source_to_agent() {
        let (mut w, mut rng) = world_no_luck(1);
        let a = Action::Gather { source: SourceId(0) };
        start(&mut w, A0, &a);
        let out = finish(&mut w, A0, &a, Minutes(30), &mut rng);
        assert_eq!(out, Outcome::Got { good: WATER, qty: Qty::units(2) });
        assert_eq!(w.agents[0].holdings[WATER.index()], Qty::units(4));
        assert!(near(w.agents[0].skills.gather, 0.01));
        assert_eq!(w.check_conservation(), Ok(()));
    }

    #[test]
    fn gather_from_empty_source_takes_time_and_yields_zero() {
        let (mut w, mut rng) = world_no_luck(1);
        w.ledger.inflow[WATER.index()] = w.ledger.inflow[WATER.index()].saturating_sub(w.sources[0].stock);
        w.adopt_totals();
        w.sources[0].stock = Qty::ZERO;
        w.sources[0].per_day = Qty::ZERO;
        let a = Action::Gather { source: SourceId(0) };
        assert_eq!(duration(&w, &a), Minutes(30));
        start(&mut w, A0, &a);
        assert_eq!(finish(&mut w, A0, &a, Minutes(30), &mut rng), Outcome::Got { good: WATER, qty: Qty::ZERO });
        assert_eq!(w.check_conservation(), Ok(()));
    }

    #[test]
    fn gather_is_limited_by_carry_weight() {
        let (mut w, mut rng) = world_no_luck(1);
        w.agents[0].holdings[PLANTS.index()] = Qty::from_f64(17.5);
        w.ledger.inflow[PLANTS.index()] = w.ledger.inflow[PLANTS.index()].saturating_add(Qty::from_f64(15.5));
        w.adopt_totals();
        let a = Action::Gather { source: SourceId(0) };
        start(&mut w, A0, &a);
        assert_eq!(finish(&mut w, A0, &a, Minutes(30), &mut rng), Outcome::Got { good: WATER, qty: Qty(500) });
    }

    #[test]
    fn craft_consumes_inputs_and_makes_output() {
        let (mut w, mut rng) = world_no_luck(1);
        let a = Action::Craft { recipe: COOK };
        start(&mut w, A0, &a);
        assert_eq!(w.agents[0].holdings[PLANTS.index()], Qty::units(1));
        assert_eq!(w.agents[0].holdings[WATER.index()], Qty(1500));
        assert_eq!(finish(&mut w, A0, &a, Minutes(30), &mut rng), Outcome::Got { good: MEAL, qty: Qty::units(1) });
        assert_eq!(w.check_conservation(), Ok(()));
    }

    #[test]
    fn failed_craft_loses_inputs_and_still_conserves() {
        let (mut w, mut rng) = world_no_luck(1);
        w.settings.fail_chance_base = 1.0;
        w.settings.fail_chance_min = 1.0;
        let a = Action::Craft { recipe: COOK };
        start(&mut w, A0, &a);
        assert_eq!(finish(&mut w, A0, &a, Minutes(30), &mut rng), Outcome::Failed);
        assert_eq!(w.agents[0].holdings[MEAL.index()], Qty::ZERO);
        assert!(near(w.agents[0].skills.recipes[COOK.index()], 0.0));
        assert_eq!(w.check_conservation(), Ok(()));
    }

    #[test]
    fn consume_fills_the_need_and_handles_a_partial_unit() {
        let (mut w, mut rng) = world_no_luck(1);
        w.agents[0].needs.fill[N_WATER] = 0.1;
        let a = Action::Consume { good: WATER };
        start(&mut w, A0, &a);
        finish(&mut w, A0, &a, Minutes(5), &mut rng);
        assert!(near(w.agents[0].needs.fill[N_WATER], 0.1 - 5.0 / 1440.0 + 0.25));
        w.agents[0].holdings[WATER.index()] = Qty(400);
        w.ledger.outflow[WATER.index()] = w.ledger.outflow[WATER.index()].saturating_add(Qty(600));
        w.adopt_totals();
        let before = w.agents[0].needs.fill[N_WATER];
        start(&mut w, A0, &a);
        finish(&mut w, A0, &a, Minutes(10), &mut rng);
        assert!(near(w.agents[0].needs.fill[N_WATER], before - 5.0 / 1440.0 + 0.1));
        assert_eq!(w.check_conservation(), Ok(()));
    }

    #[test]
    fn consume_takes_only_what_is_needed() {
        let (mut w, mut rng) = world_no_luck(1);
        w.agents[0].needs.fill[N_WATER] = 0.9;
        let a = Action::Consume { good: WATER };
        start(&mut w, A0, &a);
        // 0.1 short of full at 0.25 per unit: 0.4 units, not a whole one.
        assert_eq!(w.agents[0].holdings[WATER.index()], Qty(1600));
        finish(&mut w, A0, &a, Minutes(5), &mut rng);
        assert!(near(w.agents[0].needs.fill[N_WATER], 0.9 - 5.0 / 1440.0 + 0.1));
        assert_eq!(w.check_conservation(), Ok(()));
    }

    #[test]
    fn consuming_with_nothing_to_gain_uses_nothing_up() {
        let (mut w, mut rng) = world_no_luck(1);
        w.agents[0].needs.fill[N_WATER] = 1.0;
        let a = Action::Consume { good: WATER };
        start(&mut w, A0, &a);
        finish(&mut w, A0, &a, Minutes(5), &mut rng);
        assert_eq!(w.agents[0].holdings[WATER.index()], Qty::units(2));
    }

    #[test]
    fn a_consume_fills_the_need_in_one_sitting_and_takes_longer_the_more_is_used() {
        let (mut w, mut rng) = world_no_luck(1);
        w.settings.consume_max_units = 8.0;
        w.catalogue.goods[WATER.index()].minutes_per_unit = 10.0;
        w.agents[0].holdings[WATER.index()] = Qty::units(6);
        w.ledger.inflow[WATER.index()] = w.ledger.inflow[WATER.index()].saturating_add(Qty::units(4));
        w.adopt_totals();
        w.agents[0].needs.fill[N_WATER] = 0.25;
        let a = Action::Consume { good: WATER };
        // 0.75 short at 0.25 per unit: three units, at ten minutes each.
        assert_eq!(start(&mut w, A0, &a), Minutes(30));
        assert_eq!(w.agents[0].holdings[WATER.index()], Qty::units(3));
        finish(&mut w, A0, &a, Minutes(30), &mut rng);
        assert!(near(w.agents[0].needs.fill[N_WATER], 0.25 - 30.0 / 1440.0 + 0.75));
        // A small top-up still takes the minimum time.
        w.agents[0].needs.fill[N_WATER] = 0.95;
        assert_eq!(start(&mut w, A0, &a), Minutes(5));
        assert_eq!(w.check_conservation(), Ok(()));
    }

    #[test]
    #[should_panic]
    fn starting_an_illegal_action_panics() {
        let mut w = world(1);
        w.agents[0].holdings.fill(Qty::ZERO);
        start(&mut w, A0, &Action::Craft { recipe: COOK });
    }
}
