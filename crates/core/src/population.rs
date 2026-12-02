//! Who comes to the station after the founders.

use crate::data::{Immigration, NeedKind};
use crate::units::*;
use crate::world::{Place, SimRng, World};

/// The wake-ups of immigration carry this in place of an agent, as `INFRASTRUCTURE` does.
pub const IMMIGRATION: AgentId = AgentId(u32::MAX - 1);

/// Whether one more can come now: the living are below the limit, there is a place free to sleep,
/// air to breathe and food to spare.
pub fn room_for_one(w: &World, im: &Immigration) -> bool {
    let living = w.agents.iter().filter(|a| a.alive).count() as u64;
    if living >= im.limit as u64 {
        return false;
    }
    // A place free: the things that fill a need hold more users than there are people.
    let places: u64 = w.objects.iter().map(|o| &w.catalogue.objects[o.kind.index()]).filter(|def| !def.need_effects.is_empty()).map(|def| def.users as u64).sum();
    if places <= living {
        return false;
    }
    // Air to breathe: what the air holds would last everyone, the newcomer too, as long as the food must.
    let air_lasts = w.catalogue.needs.iter().all(|def| match (def.kind, def.good) {
        (NeedKind::Ambient, Some(g)) => w.air[g.index()].as_f64() >= (living + 1) as f64 * def.per_agent_per_day.as_f64() * im.spare_food_days,
        _ => true,
    });
    if !air_lasts {
        return false;
    }
    // Food to spare: what lies in things and on floors, to be taken, would fill every need that
    // drains, kills when empty and is filled by goods, for all the living for so many days.
    w.catalogue.needs.iter().enumerate().filter(|(_, def)| def.kind == NeedKind::Drain && def.health_loss_per_day_when_empty > 0.0).all(|(n, def)| {
        let mut fed_by_goods = false;
        let mut lying = 0.0;
        for (g, good) in w.catalogue.goods.iter().enumerate() {
            let Some(fill) = good.effects.iter().find(|(need, _)| need.index() == n).map(|(_, fill)| *fill) else { continue };
            fed_by_goods = true;
            let there = w.objects.iter().map(|o| o.stored[g].as_f64() + o.outputs[g].as_f64()).sum::<f64>() + w.floor.iter().map(|f| f[g].as_f64()).sum::<f64>();
            lying += there * fill;
        }
        !fed_by_goods || lying >= living as f64 * def.drain_per_day * im.spare_food_days
    })
}

/// Whether one more can come now, and adds the agent if so: the next ID, traits drawn as the
/// founders' are, the recipes the scenario gives, and what it brings booked as inflow.
pub fn arrive(w: &mut World, im: &Immigration, rng: &mut SimRng) -> Option<AgentId> {
    if !room_for_one(w, im) {
        return None;
    }
    let id = AgentId(w.agents.len() as u32);
    let traits = World::draw_traits(&w.settings, rng);
    let agent = World::fresh_agent(id, &w.catalogue, im.start_fill, w.now, traits, im.known_recipes.clone(), im.at, w.station.room_at(im.at));
    w.agents.push(agent);
    for (good, qty) in &im.endowment {
        w.create(Place::Hands(id), *good, *qty, Some(id));
    }
    w.refresh_ambient();
    Some(id)
}
