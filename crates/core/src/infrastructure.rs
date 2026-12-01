//! The infrastructure tick: machines run their processes, the power grid balances supply against
//! demand, and objects wear. Everything fixed in place advances together, every few minutes.

use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::station::RoomId;
use crate::units::{DAY, Minutes, ObjectId};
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
    for (i, want) in wants.iter_mut().enumerate() {
        let why = blocked(w, i);
        *want = why.is_none() && !w.catalogue.objects[w.objects[i].kind.index()].processes.is_empty();
        if let Some(why) = why
            && w.objects[i].stopped != Some(why)
        {
            events.push(InfraEvent::Stopped { object: w.objects[i].id, why });
        }
        w.objects[i].stopped = why;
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
        if !runs {
            if *want && w.objects[i].stopped != Some(Stop::NoPower) {
                events.push(InfraEvent::Stopped { object: w.objects[i].id, why: Stop::NoPower });
                w.objects[i].stopped = Some(Stop::NoPower);
            }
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
    events
}
