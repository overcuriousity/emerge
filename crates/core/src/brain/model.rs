//! The brain's own expectation of what an action will do, worked out from the observation alone.
//! It never reads the world, so it can be wrong.

use crate::action::{Action, consume_amount, consume_minutes, fail_chance};
use crate::brain::{ObjectView, Observation};
use crate::data::{Catalogue, NeedKind, Settings};
use std::sync::Arc;

use crate::needs::Needs;
use crate::object::ObjectTypeDef;
use crate::units::{DAY, GoodId, HOUR, Minutes, NO_ROOM, NeedId, ObjectId, Qty, RecipeId};
use crate::world::{ambient_fill_from, reserve_fill_net};

/// What a talk or a gift is expected to do for the needs met by company. The forecast counts the
/// other as well thought of; how much the brain really thinks of them is its own to weigh.
fn company(needs: &mut Needs, cat: &Catalogue) {
    for (i, def) in cat.needs.iter().enumerate() {
        if def.social_fill > 0.0 {
            needs.add(NeedId(i as u16), def.social_fill);
        }
    }
}

/// Adds to what is one's own of a good, where the observation carries that at all.
fn own_more(own: &mut [Qty], good: GoodId, qty: Qty) {
    if let Some(slot) = own.get_mut(good.index()) {
        *slot = slot.saturating_add(qty);
    }
}

/// Takes up to `qty` from what is one's own of a good, and says how much that was: one's own
/// goes first, as in the world.
fn own_less(own: &mut [Qty], good: GoodId, qty: Qty) -> Qty {
    match own.get_mut(good.index()) {
        Some(slot) => {
            let part = qty.min(*slot);
            *slot = slot.saturating_sub(part);
            part
        }
        None => Qty::ZERO,
    }
}

fn minutes_of(obs: &Observation, action: &Action, cat: &Catalogue, s: &Settings) -> u64 {
    let m = match *action {
        Action::Gather { .. } | Action::GatherFrom { .. } => s.gather_minutes,
        Action::Craft { recipe } => cat.recipes[recipe.index()].minutes,
        Action::Consume { good } => {
            let def = &cat.goods[good.index()];
            let amount = consume_amount(&def.effects, &obs.needs, obs.holdings[good.index()], s.consume_max_units);
            return consume_minutes(amount, def.minutes_per_unit, s.consume_minutes);
        }
        Action::Rest { minutes } | Action::Wait { minutes } | Action::RestAt { minutes, .. } | Action::Observe { minutes } => minutes,
        Action::Give { .. } => s.give_minutes,
        Action::Attack { .. } => s.attack_minutes,
        Action::Talk { .. } => s.talk_minutes,
        Action::Agree { .. } => s.agree_minutes,
        Action::Move { .. } => 0,
        Action::Put { .. } => s.put_minutes,
        Action::Take { .. } => s.take_minutes,
        Action::Operate { .. } => s.operate_minutes,
        Action::Repair { .. } => s.repair_minutes,
        Action::Relieve { .. } => s.relieve_minutes,
    };
    m as u64
}

/// How much of the nominal result a brain counts on, given the chance of failure and how
/// much the agent minds risk.
fn counted_on(skill: f64, risk_appetite: f64, s: &Settings) -> f64 {
    let chance = fail_chance(s.fail_chance_base, s.fail_chance_min, skill);
    (1.0 - chance * (s.risk_caution_base - risk_appetite)).clamp(0.0, 1.0)
}

fn scaled(qty: Qty, factor: f64) -> Qty {
    Qty::from_f64(qty.as_f64() * factor)
}

fn view_index(obs: &Observation, id: ObjectId) -> Option<usize> {
    obs.objects.iter().position(|v| v.id == id)
}

/// The machine of the recipe's kind a brain would go to: the nearest in its view that works and has room.
fn machine_view(obs: &Observation, recipe: RecipeId, cat: &Catalogue) -> Option<usize> {
    let kind = cat.recipes.get(recipe.index())?.at?;
    obs.objects
        .iter()
        .enumerate()
        .filter(|(_, v)| v.kind == kind && v.condition > 0.0 && v.free_places)
        .min_by_key(|(_, v)| (v.tiles, v.id))
        .map(|(i, _)| i)
}

/// The object view the action takes place at, if any.
fn place_view(obs: &Observation, action: &Action, cat: &Catalogue) -> Option<usize> {
    match *action {
        Action::GatherFrom { object, .. } | Action::RestAt { object, .. } | Action::Repair { object } => view_index(obs, object),
        Action::Put { into: Some(object), .. } | Action::Take { from: Some(object), .. } | Action::Relieve { at: Some(object) } => view_index(obs, object),
        Action::Operate { switch: crate::infrastructure::Switch::Object(object), .. } => view_index(obs, object),
        Action::Craft { recipe } => machine_view(obs, recipe, cat),
        _ => None,
    }
}

/// How much more of a good the object, as seen, can take.
fn room_in(view: &ObjectView, def: &ObjectTypeDef, good: GoodId) -> Qty {
    if def.takes_input(good) {
        def.input_cap.saturating_sub(view.inputs[good.index()])
    } else {
        let stored = view.stored.iter().fold(Qty::ZERO, |sum, q| sum.saturating_add(*q));
        def.storage.saturating_sub(stored)
    }
}

fn carryable(carry_free: f64, good: GoodId, cat: &Catalogue) -> Qty {
    let weight = cat.goods[good.index()].weight;
    if weight > 0.0 { Qty::from_f64(carry_free / weight) } else { Qty(u64::MAX) }
}

/// What relieving would give as the brain sees it: per pressure need that is not full, the need,
/// the good and how much. At an object, only what it accepts and has room for.
fn relief_seen(needs: &[f64], at: Option<(&ObjectView, &ObjectTypeDef)>, cat: &Catalogue) -> Vec<(NeedId, GoodId, Qty)> {
    let mut out = Vec::new();
    for (i, def) in cat.needs.iter().enumerate() {
        let (NeedKind::Pressure, Some(good)) = (def.kind, def.produces) else { continue };
        if needs[i] >= 1.0 {
            continue;
        }
        let qty = Qty::from_f64(def.per_fill.as_f64() * (1.0 - needs[i]));
        if let Some((view, kind)) = at
            && (!kind.accepts.contains(&good) || qty > kind.output_cap.saturating_sub(view.outputs[good.index()]))
        {
            continue;
        }
        out.push((NeedId(i as u16), good, qty));
    }
    out
}

/// Whether the machine, as seen, would produce anything between its `as_of` and `to`.
fn would_produce(view: &ObjectView, def: &ObjectTypeDef, to: Minutes) -> bool {
    view.on && view.powered && view.condition > 0.0 && !def.processes.is_empty() && to > view.as_of
}

/// Whether anything the object holds, as seen, would leak away between its `as_of` and `to`.
fn would_leak(view: &ObjectView, cat: &Catalogue, to: Minutes) -> bool {
    to > view.as_of
        && cat.goods.iter().enumerate().any(|(g, def)| def.leak_per_day > 0.0 && (view.inputs[g] > Qty::ZERO || view.outputs[g] > Qty::ZERO || view.stored[g] > Qty::ZERO))
}

/// What is left of a quantity that leaks or decays at `per_day` after `days`.
fn kept(qty: Qty, per_day: f64, days: f64) -> Qty {
    qty.saturating_sub(scaled(qty, 1.0 - (-per_day * days).exp()))
}

/// Brings a machine's view up to `to`: the runs it is expected to finish meanwhile, whole runs in
/// turn as the world does them, each needing its whole inputs (the air's counted as there), room
/// for its whole outputs and, if it draws power, a live grid. Progress carries over.
fn settle(view: &mut ObjectView, def: &ObjectTypeDef, cat: &Catalogue, to: Minutes, grid_up: bool, mut air: Option<&mut [Qty]>) {
    if would_leak(view, cat, to) {
        // What it held leaks for the whole time; what it makes meanwhile is counted whole.
        let days = (to.0 - view.as_of.0) as f64 / DAY as f64;
        for (g, good) in cat.goods.iter().enumerate().filter(|(_, good)| good.leak_per_day > 0.0) {
            for slots in [&mut view.inputs, &mut view.outputs, &mut view.stored] {
                slots[g] = kept(slots[g], good.leak_per_day, days);
            }
            if let Some(mine) = view.own.get_mut(g) {
                *mine = kept(*mine, good.leak_per_day, days);
            }
        }
    }
    if !would_produce(view, def, to) {
        view.as_of = view.as_of.max(to);
        return;
    }
    let mut time = view.progress as u64 + (to.0 - view.as_of.0);
    view.as_of = to;
    loop {
        let p = &def.processes[view.next_process % def.processes.len()];
        let can_run = (p.power <= 0.0 || grid_up)
            && p.inputs.iter().all(|(g, q)| {
                if def.draws_from_air.contains(g) {
                    // Without the air at hand (a quick look at one machine), it counts as there.
                    air.as_deref().is_none_or(|air| air[g.index()] >= *q)
                } else {
                    view.inputs[g.index()] >= *q
                }
            })
            && p.outputs.iter().all(|(g, q)| def.vents_to_air.contains(g) || view.outputs[g.index()].saturating_add(*q) <= def.output_cap);
        if !can_run {
            // A stopped machine makes no progress.
            return;
        }
        if time < p.minutes as u64 {
            view.progress = time as u32;
            return;
        }
        // A run wears the machine: by the time it takes, and by the damage it risks, as expected.
        // A machine worn out on the way does not finish the run.
        let wear = def.wear_per_day * p.minutes as f64 / DAY as f64 + p.damage_chance * p.damage;
        if wear > 0.0 {
            if view.condition - wear <= 1e-9 {
                view.condition = 0.0;
                view.progress = 0;
                return;
            }
            view.condition -= wear;
        }
        time -= p.minutes as u64;
        for (g, q) in &p.inputs {
            if !def.draws_from_air.contains(g) {
                view.inputs[g.index()] = view.inputs[g.index()].saturating_sub(*q);
            } else if let Some(air) = air.as_deref_mut() {
                air[g.index()] = air[g.index()].saturating_sub(*q);
            }
        }
        for (g, q) in &p.outputs {
            if !def.vents_to_air.contains(g) {
                view.outputs[g.index()] = view.outputs[g.index()].saturating_add(*q);
            } else if let Some(air) = air.as_deref_mut() {
                air[g.index()] = air[g.index()].saturating_add(*q);
            }
        }
        view.next_process = (view.next_process + 1) % def.processes.len();
        if !view.own.is_empty() {
            for (g, q) in &p.outputs {
                if view.mine && !def.vents_to_air.contains(g) {
                    own_more(&mut view.own, *g, *q);
                }
            }
            for (g, _) in &p.inputs {
                let held = view.inputs[g.index()].saturating_add(view.outputs[g.index()]).saturating_add(view.stored[g.index()]);
                view.own[g.index()] = view.own[g.index()].min(held);
            }
        }
    }
}

/// The machine as the brain expects it to be at `to`, copied only if it would have produced.
fn current<'a>(view: &'a ObjectView, def: &ObjectTypeDef, cat: &Catalogue, to: Minutes, grid_up: bool) -> std::borrow::Cow<'a, ObjectView> {
    if would_produce(view, def, to) || would_leak(view, cat, to) {
        let mut v = view.clone();
        settle(&mut v, def, cat, to, grid_up, None);
        std::borrow::Cow::Owned(v)
    } else {
        std::borrow::Cow::Borrowed(view)
    }
}

/// Every view brought up to the observation's moment. For callers that read many views, such as
/// a test comparing a forecast with the world.
pub fn settled(obs: &Observation, cat: &Catalogue) -> Vec<ObjectView> {
    obs.objects.iter().map(|v| current(v, &cat.objects[v.kind.index()], cat, obs.now, obs.grid_up).into_owned()).collect()
}

/// What the world does to the agent and what it sees while time passes, from what the observation
/// shows: machines that vent into or draw from the air run, everyone breathes, ambient needs follow
/// the air, food in hand spoils, goods that leak dwindle, and a fouled room drags down health and the needs it fouls.
/// Whatever the world does over time, a brain should be able to expect.
fn pass_time(out: &mut Observation, needs: &mut Needs, from: Minutes, cat: &Catalogue, s: &Settings) {
    let minutes = out.now.0.saturating_sub(from.0);
    if minutes == 0 {
        return;
    }
    let days = minutes as f64 / DAY as f64;
    let (now, grid_up) = (out.now, out.grid_up);
    if out.air.len() == cat.goods.len() {
        let Observation { objects, air, .. } = out;
        for view in objects.iter_mut() {
            let def = &cat.objects[view.kind.index()];
            if (!def.vents_to_air.is_empty() || !def.draws_from_air.is_empty()) && would_produce(view, def, now) {
                settle(Arc::make_mut(view), def, cat, now, grid_up, Some(air));
            }
        }
        for def in &cat.needs {
            if let (NeedKind::Ambient, Some(g)) = (def.kind, def.good) {
                let used = Qty::from_f64(out.living as f64 * def.per_agent_per_day.as_f64() * days);
                out.air[g.index()] = out.air[g.index()].saturating_sub(used);
            }
        }
        for (i, def) in cat.needs.iter().enumerate() {
            if def.kind == NeedKind::Ambient {
                let fill = ambient_fill_from(&out.air, out.living as usize, def, s);
                needs.fill[i] = fill;
                if fill <= 0.0 {
                    needs.health = (needs.health - def.health_loss_per_day_when_empty * days).max(0.0);
                }
            }
        }
    }
    for (g, def) in cat.goods.iter().enumerate() {
        if let (Some(into), true) = (def.spoils_into, def.spoil_per_day > 0.0) {
            let share = 1.0 - (-def.spoil_per_day * days).exp();
            let part = scaled(out.holdings[g], share);
            out.holdings[g] = out.holdings[g].saturating_sub(part);
            out.holdings[into.index()] = out.holdings[into.index()].saturating_add(part);
            // What spoils stays its owner's.
            if let Some(mine) = out.own.get(g).copied() {
                let part = own_less(&mut out.own, GoodId(g as u16), scaled(mine, share));
                own_more(&mut out.own, into, part);
            }
        }
    }
    for (g, def) in cat.goods.iter().enumerate() {
        if def.leak_per_day > 0.0 {
            out.holdings[g] = kept(out.holdings[g], def.leak_per_day, days);
            if let Some(mine) = out.own.get_mut(g) {
                *mine = kept(*mine, def.leak_per_day, days);
            }
        }
    }
    if out.room.is_some() {
        let foulness: f64 = out.floor.iter().zip(&cat.goods).map(|(q, g)| q.as_f64() * g.fouls).sum();
        let harm = foulness * s.foul_health_per_day * days;
        if harm > 0.0 {
            needs.health = (needs.health - harm).max(0.0);
            for (i, def) in cat.needs.iter().enumerate() {
                if def.fouled {
                    needs.fill[i] = (needs.fill[i] - harm).max(0.0);
                }
            }
        }
    }
}

/// What a machine, as seen, gives to the grid and asks of it: (supply, demand). Nothing unless it
/// wants to run, as the world decides it: switched on, its room connected, not worn out, with
/// what its next process takes and room for what it makes.
fn grid_load_of(view: &ObjectView, def: &ObjectTypeDef, air: &[Qty]) -> (f64, f64) {
    if def.processes.is_empty() || !view.on || !view.powered || view.condition <= crate::infrastructure::WORN {
        return (0.0, 0.0);
    }
    let p = &def.processes[view.next_process % def.processes.len()];
    let has_inputs = p.inputs.iter().all(|(g, q)| if def.draws_from_air.contains(g) { air.get(g.index()).is_none_or(|there| *there >= *q) } else { view.inputs[g.index()] >= *q });
    let has_room = p.outputs.iter().all(|(g, q)| def.vents_to_air.contains(g) || view.outputs[g.index()].saturating_add(*q) <= def.output_cap);
    if !has_inputs || !has_room {
        (0.0, 0.0)
    } else if p.power < 0.0 {
        (-p.power * view.condition, 0.0)
    } else {
        (0.0, p.power)
    }
}

/// The grid after machines changed what they give and ask: up while what is asked is not more
/// than what is given, as in the world. If that changes, every machine in view is first brought
/// up to date under the grid as it was.
fn regrid(out: &mut Observation, before: (f64, f64), after: (f64, f64), cat: &Catalogue) {
    out.grid_supply = (out.grid_supply - before.0 + after.0).max(0.0);
    out.grid_demand = (out.grid_demand - before.1 + after.1).max(0.0);
    let up = out.grid_demand <= out.grid_supply;
    if up != out.grid_up {
        let (now, was) = (out.now, out.grid_up);
        for view in out.objects.iter_mut() {
            let def = &cat.objects[view.kind.index()];
            if would_produce(view, def, now) || would_leak(view, cat, now) {
                settle(Arc::make_mut(view), def, cat, now, was, None);
            }
        }
        out.grid_up = up;
    }
}

/// The expected observation after doing `action`: walk to its place first, if it has one; clock
/// moved on, needs drained or rested, holdings, objects in view and the floor changed by the
/// expected result, machines in view producing, reserves recomputed.
pub fn forecast(obs: &Observation, action: &Action, cat: &Catalogue, s: &Settings) -> Observation {
    let mut out = obs.clone();
    let place = place_view(obs, action, cat);
    let walk = place.map_or(0, |v| obs.objects[v].walk_minutes as u64);
    let arrive = Minutes(obs.now.0 + walk);
    out.now = Minutes(arrive.0 + minutes_of(obs, action, cat, s));

    // What is not practised fades, in the forecast as in the world.
    out.skills.fade(out.now, s.skill_fade_per_day);
    let mut needs = Needs { fill: obs.needs.clone(), health: obs.health, stress: obs.stress, at: obs.now };
    needs.advance_walking(cat, s, arrive, false, true);
    needs.advance(cat, s, out.now, matches!(action, Action::Rest { .. } | Action::RestAt { .. }));
    if let Some(v) = place {
        // The brain carries no map: it knows it stands at this object, and nothing new of the rest.
        // Machines elsewhere are brought up to date only when they are looked at.
        let def = &cat.objects[out.objects[v].kind.index()];
        let (now, grid_up) = (out.now, out.grid_up);
        let Observation { objects, air, .. } = &mut out;
        let view = Arc::make_mut(&mut objects[v]);
        view.walk_minutes = 0;
        view.tiles = 0;
        let air = if air.len() == cat.goods.len() { Some(air.as_mut_slice()) } else { None };
        settle(view, def, cat, now, grid_up, air);
    }

    match *action {
        Action::Gather { source } => {
            if let Some(view) = out.sources.iter_mut().find(|v| v.id == source) {
                let weight = cat.goods[view.good.index()].weight;
                let by_skill = Qty::from_f64(s.gather_base_yield * (1.0 + s.skill_yield_bonus * obs.skills.gather));
                let by_weight = if weight > 0.0 { Qty::from_f64(obs.carry_free / weight) } else { Qty(u64::MAX) };
                let nominal = by_skill.min(by_weight).min(view.stock);
                let expected = scaled(nominal, counted_on(obs.skills.gather, obs.traits.risk_appetite, s));
                view.stock = view.stock.saturating_sub(expected);
                let good = view.good;
                let held = &mut out.holdings[good.index()];
                *held = held.saturating_add(expected);
                own_more(&mut out.own, good, expected);
                out.skills.gather = (out.skills.gather + s.skill_gain_per_use).min(1.0);
            }
        }
        Action::GatherFrom { good, .. } => {
            if let Some(v) = place {
                let by_skill = Qty::from_f64(s.handle_units * (1.0 + s.skill_yield_bonus * obs.skills.gather));
                let nominal = by_skill.min(carryable(obs.carry_free, good, cat)).min(out.objects[v].outputs[good.index()]);
                let expected = scaled(nominal, counted_on(obs.skills.gather, obs.traits.risk_appetite, s));
                let slot = &mut Arc::make_mut(&mut out.objects[v]).outputs[good.index()];
                *slot = slot.saturating_sub(expected);
                out.holdings[good.index()] = out.holdings[good.index()].saturating_add(expected);
                take_own(&mut out, Some(v), good, expected);
                out.skills.gather = (out.skills.gather + s.skill_gain_per_use).min(1.0);
            }
        }
        Action::Put { good, into } => {
            let held = out.holdings[good.index()];
            let handle = Qty::from_f64(s.handle_units);
            let qty = match (into, place) {
                (Some(_), Some(v)) => {
                    let def = &cat.objects[out.objects[v].kind.index()];
                    let qty = held.min(handle).min(room_in(&out.objects[v], def, good));
                    let view = Arc::make_mut(&mut out.objects[v]);
                    let slot = if def.takes_input(good) { &mut view.inputs[good.index()] } else { &mut view.stored[good.index()] };
                    *slot = slot.saturating_add(qty);
                    qty
                }
                (None, _) if out.room.is_some() => {
                    let qty = held.min(handle);
                    out.floor[good.index()] = out.floor[good.index()].saturating_add(qty);
                    qty
                }
                _ => Qty::ZERO,
            };
            out.holdings[good.index()] = held.saturating_sub(qty);
            // One's own goes first and stays one's own where it is set down.
            let mine = own_less(&mut out.own, good, qty);
            match (into, place) {
                (Some(_), Some(v)) => own_more(&mut Arc::make_mut(&mut out.objects[v]).own, good, mine),
                _ => own_more(&mut out.floor_own, good, mine),
            }
        }
        Action::Take { good, from } => {
            let limit = Qty::from_f64(s.handle_units).min(carryable(obs.carry_free, good, cat));
            let slot = match (from, place) {
                (Some(_), Some(v)) => Some(&mut Arc::make_mut(&mut out.objects[v]).stored[good.index()]),
                (None, _) if out.room.is_some() => Some(&mut out.floor[good.index()]),
                _ => None,
            };
            if let Some(slot) = slot {
                let qty = limit.min(*slot);
                *slot = slot.saturating_sub(qty);
                out.holdings[good.index()] = out.holdings[good.index()].saturating_add(qty);
                take_own(&mut out, if from.is_some() { place } else { None }, good, qty);
            }
        }
        Action::RestAt { minutes, .. } => {
            if let Some(v) = place {
                let hours = minutes as f64 / HOUR as f64;
                for (need, per_hour) in &cat.objects[out.objects[v].kind.index()].need_effects {
                    needs.add(*need, per_hour * hours);
                }
            }
        }
        Action::Repair { .. } => {
            if let Some(v) = place {
                let def = &cat.objects[out.objects[v].kind.index()];
                for (good, qty) in &def.repair {
                    out.holdings[good.index()] = out.holdings[good.index()].saturating_sub(*qty);
                    own_less(&mut out.own, *good, *qty);
                }
                let view = Arc::make_mut(&mut out.objects[v]);
                view.condition = (view.condition + s.repair_step).min(1.0);
            }
        }
        Action::Relieve { at } => {
            let seen = place.map(|v| (Arc::clone(&out.objects[v]), &cat.objects[out.objects[v].kind.index()]));
            let made = relief_seen(&needs.fill, seen.as_ref().map(|(v, d)| (&**v, *d)), cat);
            for (need, good, qty) in made {
                needs.fill[need.index()] = 1.0;
                match (at, place) {
                    (Some(_), Some(v)) => {
                        let view = Arc::make_mut(&mut out.objects[v]);
                        view.outputs[good.index()] = view.outputs[good.index()].saturating_add(qty);
                        own_more(&mut view.own, good, qty);
                    }
                    (None, _) if out.room.is_some() => {
                        out.floor[good.index()] = out.floor[good.index()].saturating_add(qty);
                        own_more(&mut out.floor_own, good, qty);
                    }
                    _ => {}
                }
            }
        }
        Action::Craft { recipe } => {
            let def = &cat.recipes[recipe.index()];
            let skill = obs.skills.recipes[recipe.index()];
            for (good, qty) in &def.inputs {
                let held = &mut out.holdings[good.index()];
                *held = held.saturating_sub(*qty);
                own_less(&mut out.own, *good, *qty);
            }
            let factor = counted_on(skill, obs.traits.risk_appetite, s) * (1.0 + s.craft_yield_bonus * skill);
            for (good, qty) in &def.outputs {
                let held = &mut out.holdings[good.index()];
                *held = held.saturating_add(scaled(*qty, factor));
                own_more(&mut out.own, *good, scaled(*qty, factor));
            }
            let sk = &mut out.skills.recipes[recipe.index()];
            *sk = (*sk + s.skill_gain_per_use).min(1.0);
        }
        Action::Consume { good } => {
            let amount = consume_amount(&cat.goods[good.index()].effects, &obs.needs, out.holdings[good.index()], s.consume_max_units);
            out.holdings[good.index()] = out.holdings[good.index()].saturating_sub(amount);
            own_less(&mut out.own, good, amount);
            let before = needs.fill.clone();
            for (need, fill) in &cat.goods[good.index()].effects {
                needs.add(*need, fill * amount.as_f64());
            }
            for (p, def) in cat.needs.iter().enumerate() {
                if def.kind == NeedKind::Pressure {
                    let fed: f64 = def.fed_by.iter().map(|n| (needs.fill[n.index()] - before[n.index()]).max(0.0)).sum();
                    needs.add(NeedId(p as u16), -fed * def.pressure_per_fill);
                }
            }
        }
        Action::Operate { switch: crate::infrastructure::Switch::Object(_), on } => {
            // The view was brought up to date above; from here on it runs or stands still, and
            // what it gave to or asked of the grid changes with it.
            if let Some(v) = place {
                let def = &cat.objects[out.objects[v].kind.index()];
                let before = grid_load_of(&out.objects[v], def, &out.air);
                Arc::make_mut(&mut out.objects[v]).on = on;
                let after = grid_load_of(&out.objects[v], def, &out.air);
                regrid(&mut out, before, after, cat);
            }
        }
        Action::Operate { switch: crate::infrastructure::Switch::Room(room), on } => {
            if out.room == Some(room) {
                out.room_powered = on;
            }
            let (now, grid_up) = (out.now, out.grid_up);
            let (mut before, mut after) = ((0.0, 0.0), (0.0, 0.0));
            let Observation { objects, air, .. } = &mut out;
            for view in objects.iter_mut().filter(|v| v.room == Some(room) && v.powered != on) {
                let def = &cat.objects[view.kind.index()];
                let view = Arc::make_mut(view);
                settle(view, def, cat, now, grid_up, None);
                let was = grid_load_of(view, def, air);
                view.powered = on;
                let is = grid_load_of(view, def, air);
                before = (before.0 + was.0, before.1 + was.1);
                after = (after.0 + is.0, after.1 + is.1);
            }
            regrid(&mut out, before, after, cat);
        }
        Action::Give { to, good, qty } => {
            // What is given is gone from one's hands, one's own first, and the other carries it.
            let weight = cat.goods[good.index()].weight;
            if let Some(person) = out.people.iter_mut().find(|p| p.id == to) {
                let carried: f64 = person.carrying.iter().zip(&cat.goods).map(|(q, g)| q.as_f64() * g.weight).sum();
                let room = if weight > 0.0 { Qty::from_f64((s.carry_capacity - carried).max(0.0) / weight) } else { Qty(u64::MAX) };
                let given = qty.min(out.holdings[good.index()]).min(room);
                out.holdings[good.index()] = out.holdings[good.index()].saturating_sub(given);
                own_less(&mut out.own, good, given);
                if let Some(slot) = person.carrying.get_mut(good.index()) {
                    *slot = slot.saturating_add(given);
                }
                // A give that moves nothing fails in the world, and is no company.
                if given > Qty::ZERO {
                    company(&mut needs, cat);
                }
            }
        }
        Action::Talk { to, .. } => {
            if out.people.iter().any(|p| p.id == to) {
                company(&mut needs, cat);
            }
        }
        Action::Attack { target } => {
            // The injury is expected at the chance of a hit. A target expected to die leaves what
            // it carries on the floor.
            if let Some(k) = out.people.iter().position(|p| p.id == target) {
                let weapon = obs.holdings.iter().zip(&cat.goods).filter(|(held, _)| **held >= Qty::UNIT).map(|(_, def)| def.attack).fold(0.0, f64::max);
                let person = &mut out.people[k];
                person.health -= s.attack_injury * (1.0 + weapon) * s.attack_hit_chance;
                if person.health <= 0.0 {
                    let dead = out.people.remove(k);
                    if out.room.is_some() {
                        for (slot, q) in out.floor.iter_mut().zip(dead.carrying) {
                            *slot = slot.saturating_add(q);
                        }
                    }
                }
            }
        }
        Action::Rest { .. } | Action::Wait { .. } | Action::Move { .. } | Action::Observe { .. } | Action::Agree { .. } => {}
    }

    pass_time(&mut out, &mut needs, obs.now, cat, s);
    out.health = needs.health;
    out.stress = needs.stress;
    out.needs = needs.fill;
    let needs_now = out.needs.clone();
    for (i, def) in cat.needs.iter().enumerate() {
        if def.kind == NeedKind::Reserve {
            out.needs[i] = reserve_fill_net(&out.holdings, &needs_now, NeedId(i as u16), cat, s);
        }
    }
    let carried: f64 = out.holdings.iter().zip(&cat.goods).map(|(q, g)| q.as_f64() * g.weight).sum();
    out.carry_free = (s.carry_capacity - carried).max(0.0);
    // Never more one's own than there is.
    for (mine, held) in out.own.iter_mut().zip(&out.holdings) {
        *mine = (*mine).min(*held);
    }
    out
}

/// Goods came into the agent's hands from a view (by index) or from the floor: what was its own
/// there comes first and stays its own; of the rest, what is nobody's becomes its own, and what
/// is another's stays theirs. The brain takes a thing's goods to be its owner's.
fn take_own(out: &mut Observation, from_view: Option<usize>, good: GoodId, qty: Qty) {
    let (mine, others) = match from_view {
        Some(v) => {
            let view = Arc::make_mut(&mut out.objects[v]);
            (own_less(&mut view.own, good, qty), view.owner.is_some_and(|o| o != out.agent))
        }
        None => (own_less(&mut out.floor_own, good, qty), out.room_owner.is_some_and(|o| o != out.agent)),
    };
    own_more(&mut out.own, good, if others { mine } else { qty });
}

/// The actions open in a forecast state, by the same rules and order as the world's
/// candidates, using only what the observation holds.
pub fn options(obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<Action> {
    let mut out = Vec::new();
    let free_to_carry = obs.carry_free > NO_ROOM;
    if free_to_carry {
        out.extend(obs.sources.iter().map(|v| Action::Gather { source: v.id }));
    }
    for (i, def) in cat.recipes.iter().enumerate() {
        let recipe = RecipeId(i as u16);
        if obs.known_recipes.contains(&recipe)
            && def.inputs.iter().all(|(g, q)| obs.holdings[g.index()] >= *q)
            && (def.at.is_none() || machine_view(obs, recipe, cat).is_some())
            && (def.power <= 0.0 || obs.grid_up)
        {
            out.push(Action::Craft { recipe });
        }
    }
    for (i, def) in cat.goods.iter().enumerate() {
        if !def.effects.is_empty() && obs.holdings[i] > Qty::ZERO {
            out.push(Action::Consume { good: GoodId(i as u16) });
        }
    }
    out.extend(s.rest_options_minutes.iter().map(|m| Action::Rest { minutes: *m }));
    let goods = || (0..cat.goods.len()).map(|i| GoodId(i as u16));
    for seen in &obs.objects {
        let def = &cat.objects[seen.kind.index()];
        let view = &*current(seen, def, cat, obs.now, obs.grid_up);
        let object = view.id;
        let works = view.condition > 0.0;
        for good in goods() {
            if works && view.outputs[good.index()] > Qty::ZERO && free_to_carry {
                out.push(Action::GatherFrom { object, good });
            }
        }
        for good in goods() {
            if works && obs.holdings[good.index()] > Qty::ZERO && room_in(view, def, good) > Qty::ZERO {
                out.push(Action::Put { good, into: Some(object) });
            }
        }
        for good in goods() {
            if view.stored[good.index()] > Qty::ZERO && free_to_carry {
                out.push(Action::Take { good, from: Some(object) });
            }
        }
        if works && !def.need_effects.is_empty() && view.free_places {
            out.extend(s.rest_options_minutes.iter().map(|m| Action::RestAt { object, minutes: *m }));
        }
        if view.condition < 1.0 && !def.repair.is_empty() && def.repair.iter().all(|(g, q)| obs.holdings[g.index()] >= *q) {
            out.push(Action::Repair { object });
        }
        if !def.processes.is_empty() {
            out.push(Action::Operate { switch: crate::infrastructure::Switch::Object(object), on: !view.on });
        }
        if works && view.free_places && !relief_seen(&obs.needs, Some((view, def)), cat).is_empty() {
            out.push(Action::Relieve { at: Some(object) });
        }
    }
    if obs.room.is_some() {
        out.extend(goods().filter(|g| obs.holdings[g.index()] > Qty::ZERO).map(|good| Action::Put { good, into: None }));
        if free_to_carry {
            out.extend(goods().filter(|g| obs.floor[g.index()] > Qty::ZERO).map(|good| Action::Take { good, from: None }));
        }
        if !relief_seen(&obs.needs, None, cat).is_empty() {
            out.push(Action::Relieve { at: None });
        }
    }
    if let Some(room) = obs.room {
        out.push(Action::Operate { switch: crate::infrastructure::Switch::Room(room), on: !obs.room_powered });
        let handful = Qty::from_f64(s.handle_units);
        for person in &obs.people {
            out.extend(goods().filter(|g| obs.holdings[g.index()] > Qty::ZERO).map(|good| Action::Give { to: person.id, good, qty: obs.holdings[good.index()].min(handful) }));
            out.push(Action::Attack { target: person.id });
            out.extend(crate::action::tellable(&obs.facts, person.id, s.facts_offered).map(|fact| Action::Talk { to: person.id, fact }));
            out.extend(obs.agreements.iter().filter(|x| x.with == person.id).map(|x| Action::Agree { with: person.id, draft: x.id }));
        }
        out.extend(s.observe_options_minutes.iter().map(|m| Action::Observe { minutes: *m }));
    }
    out.push(Action::Wait { minutes: s.wait_minutes });
    out
}

/// Whether [`options`] would list this action in this state, worked out for the one action alone.
/// The same rules, without building the whole list.
pub fn offered(obs: &Observation, action: &Action, cat: &Catalogue, s: &Settings) -> bool {
    let free_to_carry = obs.carry_free > NO_ROOM;
    let good_ok = |g: GoodId| g.index() < cat.goods.len();
    let seen = |object: ObjectId| {
        obs.objects.iter().find(|v| v.id == object).map(|v| {
            let def = &cat.objects[v.kind.index()];
            (current(v, def, cat, obs.now, obs.grid_up), def)
        })
    };
    match *action {
        Action::Gather { source } => free_to_carry && obs.sources.iter().any(|v| v.id == source),
        Action::Craft { recipe } => cat.recipes.get(recipe.index()).is_some_and(|def| {
            obs.known_recipes.contains(&recipe)
                && def.inputs.iter().all(|(g, q)| obs.holdings[g.index()] >= *q)
                && (def.at.is_none() || machine_view(obs, recipe, cat).is_some())
                && (def.power <= 0.0 || obs.grid_up)
        }),
        Action::Consume { good } => good_ok(good) && !cat.goods[good.index()].effects.is_empty() && obs.holdings[good.index()] > Qty::ZERO,
        Action::Rest { minutes } => s.rest_options_minutes.contains(&minutes),
        Action::GatherFrom { object, good } => good_ok(good) && free_to_carry && seen(object).is_some_and(|(v, _)| v.condition > 0.0 && v.outputs[good.index()] > Qty::ZERO),
        Action::Put { good, into: Some(object) } => {
            good_ok(good) && obs.holdings[good.index()] > Qty::ZERO && seen(object).is_some_and(|(v, def)| v.condition > 0.0 && room_in(&v, def, good) > Qty::ZERO)
        }
        Action::Take { good, from: Some(object) } => good_ok(good) && free_to_carry && seen(object).is_some_and(|(v, _)| v.stored[good.index()] > Qty::ZERO),
        Action::RestAt { object, minutes } => {
            s.rest_options_minutes.contains(&minutes) && seen(object).is_some_and(|(v, def)| v.condition > 0.0 && !def.need_effects.is_empty() && v.free_places)
        }
        Action::Repair { object } => seen(object).is_some_and(|(v, def)| v.condition < 1.0 && !def.repair.is_empty() && def.repair.iter().all(|(g, q)| obs.holdings[g.index()] >= *q)),
        Action::Relieve { at: Some(object) } => seen(object).is_some_and(|(v, def)| v.condition > 0.0 && v.free_places && !relief_seen(&obs.needs, Some((&v, def)), cat).is_empty()),
        Action::Put { good, into: None } => obs.room.is_some() && good_ok(good) && obs.holdings[good.index()] > Qty::ZERO,
        Action::Take { good, from: None } => obs.room.is_some() && free_to_carry && good_ok(good) && obs.floor[good.index()] > Qty::ZERO,
        Action::Relieve { at: None } => obs.room.is_some() && !relief_seen(&obs.needs, None, cat).is_empty(),
        Action::Wait { minutes } => minutes == s.wait_minutes,
        Action::Operate { switch: crate::infrastructure::Switch::Object(object), on } => seen(object).is_some_and(|(v, def)| !def.processes.is_empty() && on != v.on),
        Action::Operate { switch: crate::infrastructure::Switch::Room(room), on } => obs.room == Some(room) && on != obs.room_powered,
        Action::Give { to, good, qty } => {
            // Any quantity can be given; the list of options names a handful.
            obs.room.is_some() && good_ok(good) && obs.people.iter().any(|p| p.id == to) && obs.holdings[good.index()] > Qty::ZERO && qty > Qty::ZERO
        }
        Action::Attack { target } => obs.room.is_some() && obs.people.iter().any(|p| p.id == target),
        Action::Observe { minutes } => obs.room.is_some() && s.observe_options_minutes.contains(&minutes),
        Action::Talk { to, fact } => obs.room.is_some() && obs.people.iter().any(|p| p.id == to) && crate::action::tellable(&obs.facts, to, s.facts_offered).any(|f| f == fact),
        Action::Agree { with, draft } => obs.room.is_some() && obs.people.iter().any(|p| p.id == with) && obs.agreements.iter().any(|x| x.id == draft && x.with == with),
        Action::Move { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{finish, start};
    use crate::brain::observe;
    use crate::testkit::*;
    use crate::units::*;

    const A0: AgentId = AgentId(0);

    #[test]
    fn forecast_of_consume_matches_the_world() {
        let (mut w, mut rng) = world_no_luck(1);
        let cat = catalogue();
        let o = observe(&w, A0);
        let a = Action::Consume { good: WATER };
        let f = forecast(&o, &a, &cat, &w.settings);
        start(&mut w, A0, &a);
        finish(&mut w, A0, &a, Minutes(5), &mut rng);
        w.now = Minutes(5);
        let real = observe(&w, A0);
        assert_eq!(f.holdings, real.holdings);
        assert_eq!(f.now, real.now);
        for i in 0..5 {
            assert!(near(f.needs[i], real.needs[i]), "need {i}: {} vs {}", f.needs[i], real.needs[i]);
        }
        assert!(near(f.carry_free, real.carry_free));
    }

    #[test]
    fn forecast_of_gather_matches_the_world_without_luck() {
        let (mut w, mut rng) = world_no_luck(1);
        let cat = catalogue();
        let o = observe(&w, A0);
        let a = Action::Gather { source: SourceId(0) };
        let f = forecast(&o, &a, &cat, &w.settings);
        start(&mut w, A0, &a);
        finish(&mut w, A0, &a, Minutes(30), &mut rng);
        w.now = Minutes(30);
        assert_eq!(f.holdings, observe(&w, A0).holdings);
        // The brain does not know how fast a source refills.
        assert_eq!(f.sources[0].stock, Qty::units(58));
    }

    #[test]
    fn a_cautious_agent_expects_less_from_risky_work() {
        let (cat, s) = (catalogue(), settings());
        let mut o = observe(&world(1), A0);
        let a = Action::Gather { source: SourceId(0) };
        o.traits.risk_appetite = 1.0;
        let bold = forecast(&o, &a, &cat, &s).holdings[WATER.index()];
        o.traits.risk_appetite = 0.0;
        let cautious = forecast(&o, &a, &cat, &s).holdings[WATER.index()];
        assert_eq!(bold, Qty(2000 + 1950));
        assert_eq!(cautious, Qty(2000 + 1850));
    }

    #[test]
    fn forecast_of_a_long_meal_matches_the_world() {
        let (mut w, mut rng) = world_no_luck(1);
        w.settings.consume_max_units = 8.0;
        w.catalogue.goods[PLANTS.index()].minutes_per_unit = 20.0;
        w.agents[0].needs.fill[1] = 0.5;
        let o = observe(&w, A0);
        let a = Action::Consume { good: PLANTS };
        let f = forecast(&o, &a, &w.catalogue, &w.settings);
        let took = start(&mut w, A0, &a);
        assert_eq!(took, Minutes(40));
        finish(&mut w, A0, &a, took, &mut rng);
        w.now = took;
        let real = observe(&w, A0);
        assert_eq!(f.now, real.now);
        assert_eq!(f.holdings, real.holdings);
        assert!(near(f.needs[1], real.needs[1]));
        assert!(near(f.stress, real.stress));
    }

    #[test]
    fn options_follow_the_forecast_holdings() {
        let (cat, s) = (catalogue(), settings());
        let mut o = observe(&world(1), A0);
        o.holdings.fill(Qty::ZERO);
        assert!(!options(&o, &cat, &s).iter().any(|a| matches!(a, Action::Consume { .. } | Action::Craft { .. })));
        let after = forecast(&o, &Action::Gather { source: SourceId(0) }, &cat, &s);
        assert!(options(&after, &cat, &s).contains(&Action::Consume { good: WATER }));
    }

    #[test]
    fn options_match_the_world_candidates() {
        let (cat, s) = (catalogue(), settings());
        let w = world(1);
        assert_eq!(options(&observe(&w, A0), &cat, &s), crate::action::candidates(&w, A0));
    }
}
