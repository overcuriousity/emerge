//! The brain's own expectation of what an action will do, worked out from the observation alone.
//! It never reads the world, so it can be wrong.

use crate::action::{Action, consume_amount, consume_minutes, fail_chance};
use crate::brain::Observation;
use crate::data::{Catalogue, NeedKind, Settings};
use crate::needs::Needs;
use crate::units::{GoodId, Minutes, NO_ROOM, NeedId, Qty, RecipeId};
use crate::world::reserve_fill;

fn minutes_of(obs: &Observation, action: &Action, cat: &Catalogue, s: &Settings) -> u64 {
    let m = match *action {
        Action::Gather { .. } => s.gather_minutes,
        Action::Craft { recipe } => cat.recipes[recipe.index()].minutes,
        Action::Consume { good } => {
            let def = &cat.goods[good.index()];
            let amount = consume_amount(&def.effects, &obs.needs, obs.holdings[good.index()], s.consume_max_units);
            return consume_minutes(amount, def.minutes_per_unit, s.consume_minutes);
        }
        Action::Rest { minutes } | Action::Wait { minutes } | Action::RestAt { minutes, .. } => minutes,
        Action::Move { .. } => 0,
        Action::GatherFrom { .. } => s.gather_minutes,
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

/// The expected observation after doing `action`: clock moved on, needs drained or rested,
/// holdings and observed stock changed by the expected yield, reserves recomputed.
pub fn forecast(obs: &Observation, action: &Action, cat: &Catalogue, s: &Settings) -> Observation {
    let mut out = obs.clone();
    out.now = Minutes(obs.now.0 + minutes_of(obs, action, cat, s));

    let mut needs = Needs { fill: obs.needs.clone(), health: obs.health, stress: obs.stress, at: obs.now };
    needs.advance(cat, s, out.now, matches!(action, Action::Rest { .. }));

    match *action {
        Action::Gather { source } => {
            if let Some(view) = out.sources.iter_mut().find(|v| v.id == source) {
                let weight = cat.goods[view.good.index()].weight;
                let by_skill = Qty::from_f64(s.gather_base_yield * (1.0 + s.skill_yield_bonus * obs.skills.gather));
                let by_weight = if weight > 0.0 { Qty::from_f64(obs.carry_free / weight) } else { Qty(u64::MAX) };
                let nominal = by_skill.min(by_weight).min(view.stock);
                let expected = scaled(nominal, counted_on(obs.skills.gather, obs.traits.risk_appetite, s));
                view.stock = view.stock.saturating_sub(expected);
                let held = &mut out.holdings[view.good.index()];
                *held = held.saturating_add(expected);
                out.skills.gather = (out.skills.gather + s.skill_gain_per_use).min(1.0);
            }
        }
        Action::Craft { recipe } => {
            let def = &cat.recipes[recipe.index()];
            let skill = obs.skills.recipes[recipe.index()];
            for (good, qty) in &def.inputs {
                let held = &mut out.holdings[good.index()];
                *held = held.saturating_sub(*qty);
            }
            let factor = counted_on(skill, obs.traits.risk_appetite, s);
            for (good, qty) in &def.outputs {
                let held = &mut out.holdings[good.index()];
                *held = held.saturating_add(scaled(*qty, factor));
            }
            let sk = &mut out.skills.recipes[recipe.index()];
            *sk = (*sk + s.skill_gain_per_use).min(1.0);
        }
        Action::Consume { good } => {
            let amount = consume_amount(&cat.goods[good.index()].effects, &obs.needs, out.holdings[good.index()], s.consume_max_units);
            out.holdings[good.index()] = out.holdings[good.index()].saturating_sub(amount);
            for (need, fill) in &cat.goods[good.index()].effects {
                needs.add(*need, fill * amount.as_f64());
            }
        }
        Action::Rest { .. } | Action::Wait { .. } | Action::Move { .. } => {}
        // Modelled with the station observation.
        Action::GatherFrom { .. } | Action::Put { .. } | Action::Take { .. } | Action::RestAt { .. } | Action::Operate { .. } | Action::Repair { .. } | Action::Relieve { .. } => {}
    }

    out.health = needs.health;
    out.stress = needs.stress;
    out.needs = needs.fill;
    for (i, def) in cat.needs.iter().enumerate() {
        if def.kind == NeedKind::Reserve {
            out.needs[i] = reserve_fill(&out.holdings, NeedId(i as u16), cat, s);
        }
    }
    let carried: f64 = out.holdings.iter().zip(&cat.goods).map(|(q, g)| q.as_f64() * g.weight).sum();
    out.carry_free = (s.carry_capacity - carried).max(0.0);
    out
}

/// The actions open in a forecast state, by the same rules and order as the world's
/// candidates, using only what the observation holds.
pub fn options(obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<Action> {
    let mut out = Vec::new();
    if obs.carry_free > NO_ROOM {
        out.extend(obs.sources.iter().map(|v| Action::Gather { source: v.id }));
    }
    for (i, def) in cat.recipes.iter().enumerate() {
        let recipe = RecipeId(i as u16);
        if obs.known_recipes.contains(&recipe) && def.inputs.iter().all(|(g, q)| obs.holdings[g.index()] >= *q) {
            out.push(Action::Craft { recipe });
        }
    }
    for (i, def) in cat.goods.iter().enumerate() {
        if !def.effects.is_empty() && obs.holdings[i] > Qty::ZERO {
            out.push(Action::Consume { good: GoodId(i as u16) });
        }
    }
    out.extend(s.rest_options_minutes.iter().map(|m| Action::Rest { minutes: *m }));
    out.push(Action::Wait { minutes: s.wait_minutes });
    out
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
