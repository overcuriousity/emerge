//! The infrastructure tick: machines run their processes, the power grid balances supply against
//! demand, and objects wear. Everything fixed in place advances together, every few minutes.

use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::data::NeedKind;
use crate::station::RoomId;
use crate::units::{DAY, GoodId, Minutes, NeedId, ObjectId, Qty};
use crate::world::{SimRng, World};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum InfraEvent {
    GridDown { demand: f64, supply: f64 },
    GridUp,
    Stopped { object: ObjectId, why: Stop },
    Produced { object: ObjectId },
}

/// Why a machine is not running.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stop {
    NoInput,
    OutputFull,
    NoPower,
    Off,
    WornOut,
}

/// What an operate switches: one object, or a room's connection to the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Switch {
    Object(ObjectId),
    Room(RoomId),
}

/// Below this condition an object counts as worn out. A numerical guard against rounding, not a tuning value.
const WORN: f64 = 1e-9;

/// Why the object cannot run its next process now, apart from the grid; none if it could.
fn blocked(w: &World, i: usize) -> Option<Stop> {
    let o = &w.objects[i];
    let def = &w.catalogue.objects[o.kind.index()];
    let process = def.processes.get(o.next_process)?;
    if !o.on {
        return Some(Stop::Off);
    }
    if o.room.is_some_and(|r| !w.station.rooms[r.index()].powered) {
        return Some(Stop::NoPower);
    }
    if o.condition <= WORN {
        return Some(Stop::WornOut);
    }
    let has_inputs = process.inputs.iter().all(|(g, q)| {
        let there = if def.draws_from_air.contains(g) { w.air[g.index()] } else { o.inputs[g.index()] };
        there >= *q
    });
    if !has_inputs {
        return Some(Stop::NoInput);
    }
    let has_room = process.outputs.iter().all(|(g, q)| def.vents_to_air.contains(g) || o.outputs[g.index()].saturating_add(*q) <= def.output_cap);
    if !has_room {
        return Some(Stop::OutputFull);
    }
    None
}

/// The power the object's next process draws (above 0) or supplies (below 0).
fn power_of(w: &World, i: usize) -> f64 {
    let o = &w.objects[i];
    w.catalogue.objects[o.kind.index()].processes.get(o.next_process).map_or(0.0, |p| p.power)
}

/// Completes one run of the object's current process: inputs out, outputs in, on to the next process.
fn complete_run(w: &mut World, i: usize, rng: &mut SimRng) {
    let kind = w.objects[i].kind.index();
    let def = &w.catalogue.objects[kind];
    let process = def.processes[w.objects[i].next_process].clone();
    let (from_air, to_air) = (def.draws_from_air.clone(), def.vents_to_air.clone());
    let processes = def.processes.len();
    for (g, q) in &process.inputs {
        let slot = if from_air.contains(g) { &mut w.air[g.index()] } else { &mut w.objects[i].inputs[g.index()] };
        let taken = (*q).min(*slot);
        *slot = slot.saturating_sub(taken);
        w.ledger.add_outflow(*g, taken);
    }
    for (g, q) in &process.outputs {
        let slot = if to_air.contains(g) { &mut w.air[g.index()] } else { &mut w.objects[i].outputs[g.index()] };
        *slot = slot.saturating_add(*q);
        w.ledger.add_inflow(*g, *q);
    }
    // A risky process draws one number per completed run; a safe one draws none.
    if process.damage_chance > 0.0 && rng.random::<f64>() < process.damage_chance {
        let o = &mut w.objects[i];
        o.condition = (o.condition - process.damage).max(0.0);
    }
    let o = &mut w.objects[i];
    o.progress -= process.minutes;
    o.next_process = (o.next_process + 1) % processes;
}

/// Advances every object, the grid and the air from the last tick to `now`. Called by the run loop.
pub fn tick(w: &mut World, now: Minutes, rng: &mut SimRng) -> Vec<InfraEvent> {
    let mut events = Vec::new();
    if now <= w.last_tick {
        return events;
    }
    let dt = now.0 - w.last_tick.0;
    w.last_tick = now;

    // 1. Who wants to run.
    let n = w.objects.len();
    let mut wants = vec![false; n];
    let mut why_not: Vec<Option<Stop>> = vec![None; n];
    for (i, want) in wants.iter_mut().enumerate() {
        why_not[i] = blocked(w, i);
        *want = why_not[i].is_none() && !w.catalogue.objects[w.objects[i].kind.index()].processes.is_empty();
    }

    // 2. Power: the grid is down while what is switched on wants more than what supplies gives.
    let (mut supply, mut demand) = (0.0, 0.0);
    for (i, _) in wants.iter().enumerate().filter(|(_, want)| **want) {
        let p = power_of(w, i);
        if p < 0.0 {
            supply += -p * w.objects[i].condition;
        } else {
            demand += p;
        }
    }
    let up = demand <= supply;
    if up != w.grid_up {
        events.push(if up { InfraEvent::GridUp } else { InfraEvent::GridDown { demand, supply } });
        w.grid_up = up;
    }

    // 3. Advance. Inputs are taken only when a run completes, so a blackout loses nothing.
    for (i, want) in wants.iter().enumerate() {
        let runs = *want && (up || power_of(w, i) <= 0.0);
        w.objects[i].running = runs;
        // The final reason, the grid included, is reported only when it changes.
        let why = if *want && !runs { Some(Stop::NoPower) } else { why_not[i] };
        if let Some(why) = why
            && w.objects[i].stopped != Some(why)
        {
            events.push(InfraEvent::Stopped { object: w.objects[i].id, why });
        }
        w.objects[i].stopped = why;
        if !runs {
            continue;
        }
        let o = &mut w.objects[i];
        o.progress = o.progress.saturating_add(dt.min(u32::MAX as u64) as u32);
        loop {
            let o = &w.objects[i];
            let minutes = w.catalogue.objects[o.kind.index()].processes[o.next_process].minutes;
            if o.progress < minutes {
                break;
            }
            complete_run(w, i, rng);
            events.push(InfraEvent::Produced { object: w.objects[i].id });
            // The next run, possibly of another process, needs its own inputs, room and power.
            let next_blocked = blocked(w, i);
            if next_blocked.is_some() || (!up && power_of(w, i) > 0.0) {
                w.objects[i].progress = 0;
                break;
            }
        }
    }

    // 4. Wear, for what ran or was in use.
    for o in &mut w.objects {
        if o.running || !o.users.is_empty() {
            let wear = w.catalogue.objects[o.kind.index()].wear_per_day * dt as f64 / DAY as f64;
            o.condition -= wear;
            if o.condition <= WORN {
                o.condition = 0.0;
            }
        }
    }

    breathe(w, dt);
    spoil(w, dt, rng);
    leak(w, dt, rng);
    foul(w, dt);
    events
}

/// 5. Everyone alive breathes from the shared air, and suffers together when it runs short.
fn breathe(w: &mut World, dt: u64) {
    if w.breath_remainder.len() != w.catalogue.needs.len() {
        w.breath_remainder = vec![0; w.catalogue.needs.len()];
    }
    let living = w.agents.iter().filter(|a| a.alive).count() as u128;
    for i in 0..w.catalogue.needs.len() {
        let def = &w.catalogue.needs[i];
        let (NeedKind::Ambient, Some(good)) = (def.kind, def.good) else { continue };
        let numerator = def.per_agent_per_day.0 as u128 * living * dt as u128 + w.breath_remainder[i] as u128;
        let wanted = Qty((numerator / DAY as u128).min(u64::MAX as u128) as u64);
        w.breath_remainder[i] = (numerator % DAY as u128) as u64;
        let there = &mut w.air[good.index()];
        let used = wanted.min(*there);
        if used < wanted {
            w.breath_remainder[i] = 0;
        }
        *there = there.saturating_sub(used);
        w.ledger.add_outflow(good, used);
        let fill = w.ambient_fill(NeedId(i as u16));
        let loss = if fill <= 0.0 { def.health_loss_per_day_when_empty * dt as f64 / DAY as f64 } else { 0.0 };
        for agent in w.agents.iter_mut().filter(|a| a.alive) {
            agent.needs.fill[i] = fill;
            agent.needs.health = (agent.needs.health - loss).max(0.0);
        }
    }
}

/// Moves part of a quantity from one good to another, rounding at random so that small
/// quantities decay at the right rate on average. Returns how much moved.
fn decay_part(q: Qty, share: f64, rng: &mut SimRng) -> Qty {
    let x = q.0 as f64 * share;
    let whole = x.floor();
    let frac = x - whole;
    let extra = if frac > 0.0 && rng.random::<f64>() < frac { 1 } else { 0 };
    Qty((whole as u64).saturating_add(extra)).min(q)
}

/// 6. Goods that spoil turn into what they spoil into, wherever they are: carried, in objects, on floors.
fn spoil(w: &mut World, dt: u64, rng: &mut SimRng) {
    for g in 0..w.catalogue.goods.len() {
        let def = &w.catalogue.goods[g];
        let Some(into) = def.spoils_into else { continue };
        if def.spoil_per_day <= 0.0 {
            continue;
        }
        let share = (def.spoil_per_day * dt as f64 / DAY as f64).min(1.0);
        let mut moved = Qty::ZERO;
        let mut turn = |slots: &mut Vec<Qty>| {
            let part = decay_part(slots[g], share, rng);
            if part > Qty::ZERO {
                slots[g] = slots[g].saturating_sub(part);
                slots[into.index()] = slots[into.index()].saturating_add(part);
                moved = moved.saturating_add(part);
            }
        };
        for agent in &mut w.agents {
            turn(&mut agent.holdings);
        }
        for o in &mut w.objects {
            turn(&mut o.inputs);
            turn(&mut o.outputs);
            turn(&mut o.stored);
        }
        for f in &mut w.floor {
            turn(f);
        }
        w.ledger.add_outflow(GoodId(g as u16), moved);
        w.ledger.add_inflow(into, moved);
    }
}

/// Goods that leak are lost at their rate wherever they are: carried, in objects, on floors, in the
/// air. A declared loss, booked as outflow. A good that does not leak draws no random number.
fn leak(w: &mut World, dt: u64, rng: &mut SimRng) {
    for g in 0..w.catalogue.goods.len() {
        let per_day = w.catalogue.goods[g].leak_per_day;
        if per_day <= 0.0 {
            continue;
        }
        let share = (per_day * dt as f64 / DAY as f64).min(1.0);
        let mut lost = Qty::ZERO;
        let mut lose = |slot: &mut Qty| {
            let part = decay_part(*slot, share, rng);
            *slot = slot.saturating_sub(part);
            lost = lost.saturating_add(part);
        };
        for agent in &mut w.agents {
            lose(&mut agent.holdings[g]);
        }
        for o in &mut w.objects {
            lose(&mut o.inputs[g]);
            lose(&mut o.outputs[g]);
            lose(&mut o.stored[g]);
        }
        for f in &mut w.floor {
            lose(&mut f[g]);
        }
        if let Some(slot) = w.air.get_mut(g) {
            lose(slot);
        }
        w.ledger.add_outflow(GoodId(g as u16), lost);
    }
}

/// 7. What lies on a room's floor harms those in the room, and the needs it fouls.
fn foul(w: &mut World, dt: u64) {
    let rate = w.settings.foul_health_per_day * dt as f64 / DAY as f64;
    if rate <= 0.0 {
        return;
    }
    let foulness: Vec<f64> = w.floor.iter().map(|f| f.iter().zip(&w.catalogue.goods).map(|(q, g)| q.as_f64() * g.fouls).sum()).collect();
    let fouled: Vec<usize> = w.catalogue.needs.iter().enumerate().filter(|(_, n)| n.fouled).map(|(i, _)| i).collect();
    for agent in w.agents.iter_mut().filter(|a| a.alive) {
        let Some(room) = agent.room else { continue };
        let harm = foulness[room.index()] * rate;
        if harm <= 0.0 {
            continue;
        }
        agent.needs.health = (agent.needs.health - harm).max(0.0);
        for i in &fouled {
            agent.needs.fill[*i] = (agent.needs.fill[*i] - harm).max(0.0);
        }
    }
}
