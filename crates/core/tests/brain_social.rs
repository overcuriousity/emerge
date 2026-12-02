//! Stage 3: the brain in a world with other people. Forecasts of what is done between agents,
//! and what an agent counts when it judges how well off it is.
mod common;
use colony_core::brain::model::settled;
use colony_core::brain::readable::{ReadableBrain, search, standing_of};
use colony_core::brain::valuation::estate;
use colony_core::*;
use common::*;
use rand::SeedableRng;

const A0: AgentId = AgentId(0);
const A1: AgentId = AgentId(1);
const WAIT: Action = Action::Wait { minutes: 30 };

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// What agent 0 forecasts of `action`, and what it sees once the world has really done it.
fn forecast_and_world(action: Action, edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> (Observation, Observation) {
    let mut sim = social_with_plans(&[(0, vec![action, WAIT, WAIT])], |cat, sc, s| {
        s.fail_chance_base = 0.0;
        s.fail_chance_min = 0.0;
        s.notice_chance_idle = 0.0;
        edit(cat, sc, s);
    });
    let before = observe(&sim.world, A0);
    let expected = forecast(&before, &action, &sim.world.catalogue, &sim.world.settings);
    sim.run_until(expected.now, &mut NullSink);
    assert_eq!(sim.world.check_conservation(), Ok(()));
    (expected, observe(&sim.world, A0))
}

fn same_needs(f: &Observation, real: &Observation) {
    assert_eq!(f.now, real.now);
    assert_eq!(f.holdings, real.holdings);
    assert_eq!(f.own, real.own);
    for (i, (a, b)) in f.needs.iter().zip(&real.needs).enumerate() {
        assert!(near(*a, *b), "need {i}: forecast {a}, world {b}");
    }
    assert!(near(f.health, real.health) && near(f.carry_free, real.carry_free));
}

// ---------------------------------------------------------------- Task 7

#[test]
fn forecast_of_give_matches_the_world() {
    let water = good(&build_social(1, BrainKind::Random).world.catalogue, "water");
    let (f, real) = forecast_and_world(Action::Give { to: A1, good: water, qty: Qty(1500) }, |_, _, _| {});
    same_needs(&f, &real);
    assert_eq!(f.holdings[water.index()], Qty(500));
    assert_eq!(f.people[0].carrying, real.people[0].carrying);
    let belonging = 7;
    assert!(f.needs[belonging] > 0.89, "the company counts: {}", f.needs[belonging]);
}

#[test]
fn forecast_of_talk_matches_the_world() {
    // Agent 0 learns a fact first (agent 1 takes its plants), then tells it back.
    let w0 = build_social(1, BrainKind::Random).world;
    let take = Action::Take { good: good(&w0.catalogue, "plants"), from: Some(object_of(&w0, "shelf")) };
    // The take is the first thing to finish, so the fact about it is fact 0. Agent 0 waits half an
    // hour and then tells it; what it sees as it starts to speak is fresh.
    let tell = Action::Talk { to: A1, fact: FactId(0) };
    let mut sim = social_with_plans(&[(0, vec![WAIT, tell, WAIT, WAIT]), (1, vec![take, WAIT, WAIT, WAIT])], |_, _, s| s.notice_chance_idle = 0.0);
    sim.run_until(Minutes(30), &mut NullSink);
    assert_eq!(sim.world.agents[0].knowledge[0].id, FactId(0));
    let before = observe(&sim.world, A0);
    let f = forecast(&before, &tell, &sim.world.catalogue, &sim.world.settings);
    sim.run_until(f.now, &mut NullSink);
    same_needs(&f, &observe(&sim.world, A0));
}

#[test]
fn forecast_of_operate_matches_the_world() {
    let hydro = object_of(&build_social(1, BrainKind::Random).world, "hydroponics");
    let off = Action::Operate { switch: Switch::Object(hydro), on: false };
    let (f, real) = forecast_and_world(off, |_, _, _| {});
    same_needs(&f, &real);
    let (mine, theirs) = (settled(&f, &parse_catalogue(SOCIAL_CATALOGUE).unwrap()), &real.objects);
    let (a, b) = (mine.iter().find(|v| v.id == hydro).unwrap(), theirs.iter().find(|v| v.id == hydro).unwrap());
    assert_eq!((a.on, &a.inputs, &a.outputs), (b.on, &b.inputs, &b.outputs));
    assert!(!a.on);
}

#[test]
fn forecast_of_attack_counts_the_chance() {
    let w = build_social(1, BrainKind::Random).world;
    let before = observe(&w, A0);
    let f = forecast(&before, &Action::Attack { target: A1 }, &w.catalogue, &w.settings);
    assert!(near(f.people[0].health, 1.0 - 0.15 * 0.8), "{}", f.people[0].health);
    assert_eq!(f.now, Minutes(1));
    assert_eq!(f.people.len(), 1);
    // A weapon in hand is expected to do more.
    let mut armed = before.clone();
    armed.holdings[good(&w.catalogue, "club").index()] = Qty::units(1);
    let f = forecast(&armed, &Action::Attack { target: A1 }, &w.catalogue, &w.settings);
    assert!(near(f.people[0].health, 1.0 - 0.30 * 0.8));
}

#[test]
fn a_killing_blow_is_foreseen_to_leave_the_goods() {
    let w = build_social(1, BrainKind::Random).world;
    let water = good(&w.catalogue, "water");
    let mut before = observe(&w, A0);
    before.people[0].health = 0.1;
    let f = forecast(&before, &Action::Attack { target: A1 }, &w.catalogue, &w.settings);
    assert!(f.people.is_empty());
    assert_eq!(f.floor[water.index()], before.floor[water.index()].saturating_add(Qty::units(2)));
    assert!(options(&f, &w.catalogue, &w.settings).contains(&Action::Take { good: water, from: None }), "and they can be picked up");
}

#[test]
fn options_match_the_world_candidates_among_people() {
    // With facts to tell and an agreement that could be ended, too.
    let w0 = build_social(1, BrainKind::Random).world;
    let take = Action::Take { good: good(&w0.catalogue, "plants"), from: Some(object_of(&w0, "shelf")) };
    let mut sim = social_with_plans(&[(1, vec![take, WAIT, WAIT, WAIT])], |_, sc, _| sc.agent_start[2] = at(1, 1));
    sim.run_until(Minutes(30), &mut NullSink);
    let permit = Term { by: A0, duty: Duty::Permit(Deed::of(ActionKind::Take)), schedule: Schedule::Once { within: 1 } };
    let id = sim.world.draft(A0, A1, vec![permit], None);
    sim.world.enforce(id, vec![permit], Minutes(30));
    for a in [A0, A1, AgentId(2)] {
        let c = candidates(&sim.world, a);
        assert_eq!(options(&observe(&sim.world, a), &sim.world.catalogue, &sim.world.settings), c, "agent {}", a.0);
        if a != AgentId(2) {
            assert!(c.iter().any(|x| matches!(x, Action::Agree { .. })));
        }
    }
    assert!(candidates(&sim.world, A0).iter().any(|x| matches!(x, Action::Talk { .. })));
}

/// The social fixture with the hydroponics fed for many runs and a panel to power it.
fn with_farm(edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> World {
    build_social_with(1, BrainKind::Random, |cat, sc, s| {
        let hydro = cat.object("hydroponics").unwrap();
        sc.objects.iter_mut().find(|o| o.kind == hydro).unwrap().inputs = vec![(cat.good("water").unwrap(), Qty::units(20)), (cat.good("nutrients").unwrap(), Qty::units(10))];
        sc.objects.push(ObjectPlacement { kind: cat.object("panel").unwrap(), pos: at(7, 1), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
        edit(cat, sc, s);
    })
    .world
}

#[test]
fn a_machine_is_expected_to_wear_out() {
    let made_after_a_day = |wear: f64| {
        let w = with_farm(|cat, _, _| {
            let hydro = cat.object("hydroponics").unwrap();
            cat.objects[hydro.index()].wear_per_day = wear;
        });
        let (hydro, plants) = (object_of(&w, "hydroponics"), good(&w.catalogue, "plants"));
        let mut state = observe(&w, AgentId(2));
        for _ in 0..3 {
            state = forecast(&state, &Action::Rest { minutes: 480 }, &w.catalogue, &w.settings);
        }
        let view = settled(&state, &w.catalogue).into_iter().find(|v| v.id == hydro).unwrap();
        (view.condition, view.outputs[plants.index()])
    };
    let (sound, full) = made_after_a_day(0.0);
    let (worn, short) = made_after_a_day(1.0);
    assert_eq!((sound, full), (1.0, Qty::units(12)), "six runs of two plants");
    assert_eq!(worn, 0.0);
    assert!(short < full, "{short:?}");
    // The world agrees that it is worn out after a day.
    let mut w = with_farm(|cat, _, _| {
        let hydro = cat.object("hydroponics").unwrap();
        cat.objects[hydro.index()].wear_per_day = 1.0;
    });
    let mut r = SimRng::seed_from_u64(1);
    for t in 1..=144 {
        tick(&mut w, Minutes(t * 10), &mut r);
    }
    assert_eq!(w.objects[object_of(&w, "hydroponics").index()].condition, 0.0);
}

#[test]
fn an_injured_agent_rests_to_heal() {
    let first_step = |health_weight: f64| {
        let w = build_social_with(1, BrainKind::Random, |cat, _, s| {
            s.health_weight = health_weight;
            s.worth_doing_rate = 0.000001;
            s.experiment_base = 0.0;
            s.experiment_urgency_gain = 0.0;
            // Never tired, so that only healing can make a rest worth taking.
            let rest = cat.need("rest").unwrap();
            cat.needs[rest.index()].drain_per_day = 0.0;
        })
        .world;
        let mut o = observe(&w, AgentId(2));
        o.traits.iq = 130.0;
        o.needs.iter_mut().for_each(|n| *n = 1.0);
        o.health = 0.4;
        // Three days of water and food in hand, so that its reserves are full too and stay so.
        o.holdings[good(&w.catalogue, "water").index()] = Qty::from_f64(12.5);
        o.holdings[good(&w.catalogue, "plants").index()] = Qty::from_f64(7.5);
        o.carry_free = 0.0;
        let c = options(&o, &w.catalogue, &w.settings);
        let found = search(&o, &c, &w.catalogue, &w.settings, &mut SimRng::seed_from_u64(1)).swap_remove(0);
        let rest = colony_core::brain::readable::expected_rate(&[Action::Rest { minutes: 480 }], &o, &c, &w.catalogue, &w.settings).unwrap();
        (found.actions[0], rest)
    };
    let (first, rest) = first_step(4.0);
    assert!(matches!(first, Action::Rest { .. } | Action::RestAt { .. }), "{first:?}");
    assert!(rest > 0.0);
    // With health counting for nothing, a rest by itself gains nothing.
    assert!(first_step(0.0).1 <= 0.0);
}

#[test]
fn goods_of_mine_elsewhere_count_for_me_not_for_you() {
    let mut w = build_social_with(1, BrainKind::Random, |cat, _, s| {
        s.owned_value_share = 0.25;
        // Without the pressure that eating builds, so that only the food itself is weighed.
        let relief = cat.need("relief").unwrap();
        cat.needs[relief.index()].pressure_per_fill = 0.0;
    })
    .world;
    let (hydro, plants) = (object_of(&w, "hydroponics"), good(&w.catalogue, "plants"));
    // Both are hungry and see the hydroponics.
    let hungry = |w: &World, a: AgentId| {
        let mut o = observe(w, a);
        o.needs[w.catalogue.need("food").unwrap().index()] = 0.0;
        standing_of(&o, &w.catalogue, &w.settings)
    };
    let before = (hungry(&w, A0), hungry(&w, A1));
    w.create(Place::Outputs(hydro), plants, Qty::units(4), Some(A0));
    let after = (hungry(&w, A0), hungry(&w, A1));
    assert!(after.0 > before.0 + 0.1, "its own: {} -> {}", before.0, after.0);
    assert_eq!(after.1, before.1, "not the other's");
    let mine = estate(&observe(&w, A0), &w.catalogue, &w.settings);
    assert!(near(mine[plants.index()], 0.25 * (4.0 + 5.0)), "a quarter of the four here and the five on its shelf: {mine:?}");
}

#[test]
fn repair_is_worth_it_only_near_the_end() {
    // Agent 0 owns the hydroponics and holds a part. The share is small, so that what the farm
    // would still make does not cover its whole hunger whatever its condition.
    let gain_of_repair = |condition: f64| {
        let mut w = with_farm(|cat, sc, s| {
            let hydro = cat.object("hydroponics").unwrap();
            cat.objects[hydro.index()].wear_per_day = 0.01;
            sc.agent_start[0] = at(5, 2);
            s.durable_share = 0.002;
            s.durable_horizon_days = 30.0;
        });
        let (hydro, parts) = (object_of(&w, "hydroponics"), good(&w.catalogue, "parts"));
        w.objects[hydro.index()].condition = condition;
        w.create(Place::Hands(A0), parts, Qty::units(1), Some(A0));
        let mut o = observe(&w, A0);
        o.needs[w.catalogue.need("food").unwrap().index()] = 0.2;
        let repaired = forecast(&o, &Action::Repair { object: hydro }, &w.catalogue, &w.settings);
        let idle = forecast(&o, &Action::Wait { minutes: (repaired.now.0 - o.now.0) as u32 }, &w.catalogue, &w.settings);
        standing_of(&repaired, &w.catalogue, &w.settings) - standing_of(&idle, &w.catalogue, &w.settings)
    };
    assert!(gain_of_repair(0.9) <= 0.0, "ninety days left of thirty: {}", gain_of_repair(0.9));
    assert!(gain_of_repair(0.1) > 0.0, "ten days left of thirty: {}", gain_of_repair(0.1));
}

#[test]
fn a_move_worth_nothing_is_not_made() {
    let decide = |worth_doing_rate: f64| {
        let w = build_social_with(1, BrainKind::Random, |_, _, s| {
            s.worth_doing_rate = worth_doing_rate;
            s.experiment_base = 0.0;
            s.experiment_urgency_gain = 0.0;
        })
        .world;
        let mut o = observe(&w, AgentId(2));
        o.needs[0] = 0.1;
        let mut b = ReadableBrain::new(&w.catalogue, &w.settings);
        let choice = b.decide(&o, &candidates(&w, AgentId(2)), &mut SimRng::seed_from_u64(1));
        (choice, b.made.idle)
    };
    // Thirsty with water in hand, it drinks: unless nothing below a rate no plan reaches is worth doing.
    let (acts, idle) = decide(0.000001);
    assert!(matches!(acts, Choice::Plan(ref p) if matches!(p[0], Action::Consume { .. })), "{acts:?}");
    assert_eq!(idle, 0);
    assert_eq!(decide(1e9), (Choice::Plan(vec![WAIT]), 1));
}

/// Found while testing healing: the search opened plans with `Observe`, which does nothing for
/// the one who watches, because idling first makes what comes after score better. Stage 1 kept
/// `Wait` out of the search for that reason; the same holds for any step that is waiting by
/// another name.
#[test]
fn the_search_does_not_pad_plans_with_steps_that_only_pass_time() {
    let w = build_social_with(1, BrainKind::Random, |_, _, s| s.worth_doing_rate = 0.000001).world;
    let mut o = observe(&w, AgentId(2));
    o.traits.iq = 130.0;
    let found = search(&o, &options(&o, &w.catalogue, &w.settings), &w.catalogue, &w.settings, &mut SimRng::seed_from_u64(1));
    assert!(found.len() > 10);
    for plan in &found {
        assert!(!plan.actions.iter().any(|a| matches!(a, Action::Observe { .. })), "{:?}", plan.actions);
    }
}

/// Traced on the shipped station after Task 7: everyone dead of the air within two weeks, because
/// nobody fed the electrolyser. Water put in now becomes air over the next hours, and a step was
/// measured only against idling for its own minute, so the feeding never counted. (Before, it
/// happened by accident, as a worthless first step of some other plan.) With foresight a state is
/// judged by where idling on from it would leave the agent.
#[test]
fn what_a_step_does_for_later_is_credited_to_it() {
    let rate_of_feeding = |foresight: u32| {
        let w = build_social_with(1, BrainKind::Random, |cat, sc, s| {
            s.foresight_minutes = foresight;
            // A quarter of the air four people want, and an air machine in room 1.
            sc.air = vec![(cat.good("oxygen").unwrap(), Qty::units(1))];
            sc.objects.push(ObjectPlacement { kind: cat.object("electrolyser").unwrap(), pos: at(7, 1), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
        })
        .world;
        let o = observe(&w, AgentId(2));
        let put = Action::Put { good: good(&w.catalogue, "water"), into: Some(object_of(&w, "electrolyser")) };
        colony_core::brain::readable::expected_rate(&[put], &o, &candidates(&w, AgentId(2)), &w.catalogue, &w.settings).unwrap()
    };
    assert!(rate_of_feeding(0) <= 0.0, "seen only for its own minute, giving water away is a loss: {}", rate_of_feeding(0));
    assert!(rate_of_feeding(480) > 0.0, "{}", rate_of_feeding(480));
}

// ---------------------------------------------------------------- Task 8

use colony_core::brain::valuation::{Beliefs, potential};
use std::sync::Arc;

const A2: AgentId = AgentId(2);

/// What agent 0 sees, with these facts as the ones it is shown.
fn knowing(w: &World, facts: Vec<(FactSource, What)>) -> Observation {
    let mut o = observe(w, A0);
    o.facts = Arc::new(facts.into_iter().enumerate().map(|(k, (source, what))| Fact { id: FactId(100 + k as u32), at: Minutes(0), source, detail: true, what }).collect());
    o
}

fn social_world() -> World {
    build_social(1, BrainKind::Random).world
}

fn brain(w: &World) -> ReadableBrain {
    ReadableBrain::new(&w.catalogue, &w.settings)
}

fn attack(by: AgentId, on: AgentId) -> What {
    What::Did { actor: by, action: Action::Attack { target: on }, outcome: Outcome::Done, owner: None }
}

fn swap(a: AgentId, b: AgentId, a_gives: (GoodId, f64), b_gives: (GoodId, f64)) -> What {
    let give = |by: AgentId, to: AgentId, (good, units): (GoodId, f64)| Term {
        by,
        duty: Duty::Perform(Deed { good: Some(good), qty: Qty::from_f64(units), toward: Some(to), ..Deed::of(ActionKind::Give) }),
        schedule: Schedule::Once { within: 60 },
    };
    What::Agreed { agreement: AgreementId(0), a, b, terms: vec![give(a, b, a_gives), give(b, a, b_gives)] }
}

#[test]
fn trust_follows_what_was_done_to_me() {
    let w = social_world();
    let mut b = brain(&w);
    let s = &w.settings;
    assert_eq!(b.trust.get(A1, s), 0.5, "a stranger");
    b.absorb(&knowing(&w, vec![(FactSource::Own, What::Kept { agreement: AgreementId(0), by: A1, term: 0 })]));
    assert!(near(b.trust.get(A1, s), 0.6));
    b.absorb(&knowing(&w, vec![(FactSource::Own, What::Kept { agreement: AgreementId(0), by: A1, term: 0 }), (FactSource::Own, What::Broke { agreement: AgreementId(0), by: A1, term: 1 })]));
    assert!(near(b.trust.get(A1, s), 0.3), "{}", b.trust.get(A1, s));
    let mut o = knowing(&w, vec![(FactSource::Own, attack(A1, A0))]);
    Arc::make_mut(&mut o.facts)[0].id = FactId(7);
    b.absorb(&o);
    assert_eq!(b.trust.get(A1, s), 0.0);
    assert_eq!(b.trust.get(A2, s), 0.5, "nobody else is touched");
    assert_eq!(colony_core::Brain::regard(&b, A1), 0.0, "what it thinks of someone is its trust in them");

    // A gift outside any agreement raises it a little; a use of my thing without a permit lowers it.
    let mut b = brain(&w);
    let water = good(&w.catalogue, "water");
    let gift = What::Did { actor: A1, action: Action::Give { to: A0, good: water, qty: Qty::units(1) }, outcome: Outcome::Left { good: water, qty: Qty::units(1) }, owner: None };
    b.absorb(&knowing(&w, vec![(FactSource::Own, gift)]));
    assert!(near(b.trust.get(A1, s), 0.55));
    let took = What::Did { actor: A2, action: Action::Take { good: water, from: None }, outcome: Outcome::Done, owner: Some(A0) };
    let mut o = knowing(&w, vec![(FactSource::Own, took)]);
    Arc::make_mut(&mut o.facts)[0].id = FactId(8);
    b.absorb(&o);
    assert!(near(b.trust.get(A2, s), 0.2));
}

#[test]
fn trust_follows_what_i_saw_done_to_others_less() {
    let w = social_world();
    let mut b = brain(&w);
    b.absorb(&knowing(&w, vec![(FactSource::Saw, attack(A1, A2))]));
    assert!(near(b.trust.get(A1, &w.settings), 0.5 - 0.6 * 0.3));
    // What I was only told counts as little, even about myself.
    let mut b = brain(&w);
    b.absorb(&knowing(&w, vec![(FactSource::Told(A2), attack(A1, A0))]));
    assert!(near(b.trust.get(A1, &w.settings), 0.5 - 0.6 * 0.3));
}

#[test]
fn a_fact_is_absorbed_once() {
    let w = social_world();
    let mut b = brain(&w);
    let o = knowing(&w, vec![(FactSource::Saw, attack(A1, A2))]);
    b.absorb(&o);
    b.absorb(&o);
    assert!(near(b.trust.get(A1, &w.settings), 0.32));
    assert_eq!(b.absorbed.len(), 1);
    // The list of what was absorbed is bounded like knowledge itself.
    for k in 0..200u32 {
        let mut next = knowing(&w, vec![(FactSource::Saw, What::Ended { agreement: AgreementId(0) })]);
        Arc::make_mut(&mut next.facts)[0].id = FactId(1000 + k);
        b.absorb(&next);
    }
    assert_eq!(b.absorbed.len(), w.settings.max_facts);
}

#[test]
fn a_deal_teaches_a_ratio() {
    let w = social_world();
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    let mut b = brain(&w);
    b.absorb(&knowing(&w, vec![(FactSource::Own, swap(A0, A1, (water, 3.0), (plants, 1.0)))]));
    assert!(near(b.beliefs.ratio[water.index()][plants.index()], 1.0 / 3.0));
    assert!(near(b.beliefs.ratio[plants.index()][water.index()], 3.0));
    let mut o = knowing(&w, vec![(FactSource::Own, swap(A1, A0, (plants, 1.0), (water, 2.0)))]);
    Arc::make_mut(&mut o.facts)[0].id = FactId(9);
    b.absorb(&o);
    assert!(near(b.beliefs.ratio[water.index()][plants.index()], 1.0 / 3.0 + 0.2 * (0.5 - 1.0 / 3.0)));
    assert!(near(b.beliefs.ratio[plants.index()][water.index()], 3.0 + 0.2 * (2.0 - 3.0)));
}

#[test]
fn a_deal_seen_teaches_less() {
    let w = social_world();
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    let mut b = brain(&w);
    b.beliefs.ratio[water.index()][plants.index()] = 1.0 / 3.0;
    b.absorb(&knowing(&w, vec![(FactSource::Saw, swap(A1, A2, (water, 2.0), (plants, 1.0)))]));
    assert!(near(b.beliefs.ratio[water.index()][plants.index()], 1.0 / 3.0 + 0.2 * 0.3 * (0.5 - 1.0 / 3.0)));
    assert!(near(b.beliefs.ratio[plants.index()][water.index()], 2.0), "an unknown ratio takes the value seen");
    // Seen at a glance, without quantities, a deal teaches no ratio.
    let mut b = brain(&w);
    b.absorb(&knowing(&w, vec![(FactSource::Saw, swap(A1, A2, (water, 0.0), (plants, 0.0)))]));
    assert_eq!(b.beliefs.ratio[water.index()][plants.index()], 0.0);
    // A deal that is not one give each way teaches none either.
    let What::Agreed { terms, .. } = swap(A1, A0, (water, 2.0), (plants, 1.0)) else { unreachable!() };
    let mut b = brain(&w);
    b.absorb(&knowing(&w, vec![(FactSource::Own, What::Agreed { agreement: AgreementId(0), a: A1, b: A0, terms: vec![terms[0]] })]));
    assert_eq!(b.beliefs.ratio[water.index()][plants.index()], 0.0);
}

#[test]
fn being_accepted_makes_a_good_more_acceptable_and_being_declined_less() {
    let w = social_world();
    let (water, plants, club) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"), good(&w.catalogue, "club"));
    let prior = w.settings.acceptability_prior;
    let mut b = brain(&w);
    b.absorb(&knowing(&w, vec![(FactSource::Own, swap(A0, A1, (water, 3.0), (plants, 1.0)))]));
    for g in [water, plants] {
        assert!(near(b.beliefs.acceptability[g.index()], prior + 0.2 * (1.0 - prior)));
    }
    assert_eq!(b.beliefs.acceptability[club.index()], prior);
    // Others' deals count less.
    let mut b = brain(&w);
    b.absorb(&knowing(&w, vec![(FactSource::Saw, swap(A1, A2, (water, 3.0), (plants, 1.0)))]));
    assert!(near(b.beliefs.acceptability[water.index()], prior + 0.2 * 0.3 * (1.0 - prior)));
    // An offer of mine that is declined makes what I offered to give less acceptable.
    let mut b = brain(&w);
    let What::Agreed { terms, .. } = swap(A0, A1, (club, 1.0), (water, 1.0)) else { unreachable!() };
    b.last_offer = Some((A1, terms));
    b.absorb(&knowing(&w, vec![(FactSource::Own, What::Declined { from: A0, by: A1 })]));
    assert!(near(b.beliefs.acceptability[club.index()], prior - 0.2 * prior));
    assert_eq!(b.beliefs.acceptability[water.index()], prior, "what I asked for is not touched");
    assert_eq!(b.last_offer, None);
}

#[test]
fn a_good_i_cannot_use_counts_as_what_it_fetches() {
    let w = social_world();
    let (water, club) = (good(&w.catalogue, "water"), good(&w.catalogue, "club"));
    let mut o = observe(&w, A0);
    o.needs[w.catalogue.need("water").unwrap().index()] = 0.1;
    let mut holdings = vec![Qty::ZERO; w.catalogue.goods.len()];
    holdings[club.index()] = Qty::units(1);
    let mut beliefs = Beliefs::new(&w.catalogue, &w.settings);
    assert_eq!(potential(&holdings, &o, &beliefs, &w.catalogue, &w.settings)[water.index()], 0.0, "with no ratio known, as nothing");
    beliefs.ratio[club.index()][water.index()] = 2.0;
    beliefs.acceptability[club.index()] = 0.5;
    let p = potential(&holdings, &o, &beliefs, &w.catalogue, &w.settings);
    assert!(near(p[water.index()], 1.0), "{p:?}");
    assert_eq!(p[club.index()], 0.0);
    // And the standing rises with it.
    let mut b = brain(&w);
    let before = b.standing(&o);
    o.holdings[club.index()] = Qty::units(1);
    assert_eq!(b.standing(&o), before);
    b.beliefs = beliefs;
    // By 0.2: the water it stands for would fill its thirst further, less the relief that drinking builds.
    assert!(b.standing(&o) > before + 0.1, "{} -> {}", before, b.standing(&o));
}

#[test]
fn a_swap_is_never_chained() {
    let w = build_social_with(1, BrainKind::Random, |cat, sc, _| {
        let (ice, water) = (cat.good("ice").unwrap(), cat.good("water").unwrap());
        cat.recipes.push(RecipeDef { key: "melt".into(), minutes: 5, inputs: vec![(ice, Qty::units(1))], outputs: vec![(water, Qty::units(1))], at: None, power: 0.0 });
        sc.known_recipes.push(cat.recipe("melt").unwrap());
    })
    .world;
    let (water, club, ice) = (good(&w.catalogue, "water"), good(&w.catalogue, "club"), good(&w.catalogue, "ice"));
    let mut o = observe(&w, A0);
    o.needs[w.catalogue.need("water").unwrap().index()] = 0.1;
    let mut holdings = vec![Qty::ZERO; w.catalogue.goods.len()];
    holdings[club.index()] = Qty::units(1);
    let mut beliefs = Beliefs::new(&w.catalogue, &w.settings);
    beliefs.ratio[club.index()][ice.index()] = 5.0;
    beliefs.acceptability[club.index()] = 1.0;
    let p = potential(&holdings, &o, &beliefs, &w.catalogue, &w.settings);
    assert!(p.iter().all(|x| *x == 0.0), "a swap into ice, to melt it then, is a chain: {p:?}");
    // Ice itself still counts as the water it melts into.
    holdings[ice.index()] = Qty::units(1);
    assert!(near(potential(&holdings, &o, &beliefs, &w.catalogue, &w.settings)[water.index()], 0.8));
}

#[test]
fn with_no_beliefs_nothing_changes() {
    // The frozen station fixture, as stage 2 valued it: ice held with melt known, and plain goods.
    let w = build_station_with(1, BrainKind::Random, |cat, sc, _| {
        let (ice, water) = (cat.good("ice").unwrap(), cat.good("water").unwrap());
        cat.recipes.push(RecipeDef { key: "melt".into(), minutes: 5, inputs: vec![(ice, Qty::units(1))], outputs: vec![(water, Qty::units(1))], at: None, power: 0.0 });
        sc.known_recipes.push(cat.recipe("melt").unwrap());
    })
    .world;
    let fresh = Beliefs::new(&w.catalogue, &w.settings);
    let mut o = observe(&w, A0);
    o.needs[0] = 0.1;
    let mut holdings = o.holdings.clone();
    holdings[good(&w.catalogue, "ice").index()] = Qty::units(2);
    holdings[good(&w.catalogue, "nutrients").index()] = Qty::units(1);
    let p = potential(&holdings, &o, &fresh, &w.catalogue, &w.settings);
    assert!(near(p[good(&w.catalogue, "water").index()], 2.0 + 2.0 * 0.8), "{p:?}");
    // One nutrient makes four plants, with two water; the two water in hand allow all of it.
    assert!(near(p[good(&w.catalogue, "plants").index()], 2.0 + 4.0 * 0.8f64.powi(3)), "nutrients by way of the hydroponics: {p:?}");
    // And a brain with fresh beliefs judges a state exactly as the plain function does.
    o.holdings = holdings;
    assert_eq!(brain(&w).standing(&o), standing_of(&o, &w.catalogue, &w.settings));
}

// ---------------------------------------------------------------- Task 9

use colony_core::brain::social::{harm_cost, value_of_terms};

/// The social fixture with experiments off, so that what a brain does is what it judged best.
fn calm_world(edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> World {
    build_social_with(1, BrainKind::Random, |cat, sc, s| {
        s.experiment_base = 0.0;
        s.experiment_urgency_gain = 0.0;
        s.worth_doing_rate = 0.000001;
        edit(cat, sc, s);
    })
    .world
}

fn need(w: &World, key: &str) -> usize {
    w.catalogue.need(key).unwrap().index()
}

fn give_term(by: AgentId, to: AgentId, good: GoodId, units: f64, schedule: Schedule) -> Term {
    Term { by, duty: Duty::Perform(Deed { good: Some(good), qty: Qty::from_f64(units), toward: Some(to), ..Deed::of(ActionKind::Give) }), schedule }
}

const ONCE: Schedule = Schedule::Once { within: 60 };
const DAILY: Schedule = Schedule::Every { period: 1440 };

/// Agent `a` as it sees things, holding exactly these goods, with every need full but those given.
fn seeing(w: &World, a: AgentId, holds: &[(&str, f64)], lacks: &[(&str, f64)]) -> Observation {
    let mut o = observe(w, a);
    o.traits = Traits { iq: 115.0, eq: 0.5, risk_appetite: 0.5, scruples: 0.5 };
    o.holdings.iter_mut().for_each(|q| *q = Qty::ZERO);
    for (key, units) in holds {
        o.holdings[good(&w.catalogue, key).index()] = Qty::from_f64(*units);
    }
    o.own = o.holdings.clone();
    o.needs.iter_mut().for_each(|n| *n = 1.0);
    for (key, fill) in lacks {
        o.needs[need(w, key)] = *fill;
    }
    o
}

#[test]
fn a_thirsty_agent_accepts_water_for_plants_it_has_too_many_of() {
    let w = calm_world(|_, _, _| {});
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    let o = seeing(&w, A1, &[("plants", 6.0)], &[("water", 0.1)]);
    let offer = Proposal { from: A0, terms: vec![give_term(A1, A0, plants, 2.0, ONCE), give_term(A0, A1, water, 2.0, ONCE)], days: None };
    let mut b = brain(&w);
    let (comes, goes) = value_of_terms(&b, &o, A0, &offer.terms, None);
    assert!(comes > goes && comes > 0.0, "{comes} against {goes}");
    assert_eq!(colony_core::Brain::consider(&mut b, &o, &offer, &mut SimRng::seed_from_u64(1)), Reply::Accept);
    // What is promised by someone not trusted at all is worth nothing.
    let mut wary = brain(&w);
    wary.trust.of = vec![(A0, 0.0)];
    assert_ne!(colony_core::Brain::consider(&mut wary, &o, &offer, &mut SimRng::seed_from_u64(1)), Reply::Accept);
}

#[test]
fn a_bad_offer_is_countered_then_refused() {
    let w = calm_world(|_, _, _| {});
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    // Thirsty and hungry: the plants matter to it too.
    let o = seeing(&w, A1, &[("plants", 6.0)], &[("water", 0.1), ("food", 0.6)]);
    let asks = |water_units: f64| Proposal { from: A0, terms: vec![give_term(A1, A0, plants, 6.0, ONCE), give_term(A0, A1, water, water_units, ONCE)], days: None };
    let mut b = brain(&w);
    let Reply::Counter(terms) = colony_core::Brain::consider(&mut b, &o, &asks(0.5), &mut SimRng::seed_from_u64(1)) else { panic!("expected a counter: {:?}", value_of_terms(&b, &o, A0, &asks(0.5).terms, None)) };
    let Duty::Perform(mine) = terms[0].duty else { panic!() };
    assert!(mine.qty < Qty::units(6) && mine.qty >= Qty::from_f64(6.0 * 0.25), "{:?}", mine.qty);
    assert_eq!(terms[1], asks(0.5).terms[1], "what the other offers is left as it was");
    assert_eq!(colony_core::Brain::consider(&mut b, &o, &asks(0.01), &mut SimRng::seed_from_u64(1)), Reply::Reject);
    // A counter to its own offer is never countered again.
    b.last_offer = Some((A0, asks(0.5).terms));
    assert_eq!(colony_core::Brain::consider(&mut b, &o, &asks(0.5), &mut SimRng::seed_from_u64(1)), Reply::Reject);
}

/// Agent 0: thirsty, six plants and no water, with agent 1 in view carrying six water.
fn wanting_water(w: &World) -> Observation {
    let mut o = seeing(w, A0, &[("plants", 6.0)], &[("water", 0.1)]);
    let water = good(&w.catalogue, "water");
    o.people[0].carrying.iter_mut().for_each(|q| *q = Qty::ZERO);
    o.people[0].carrying[water.index()] = Qty::units(6);
    o
}

#[test]
fn an_agent_with_a_surplus_and_a_lack_proposes() {
    let w = calm_world(|_, sc, _| sc.objects.retain(|o| o.pos != at(2, 1)));
    let o = wanting_water(&w);
    let c = options(&o, &w.catalogue, &w.settings);
    let mut offers = 0;
    for seed in 0..50 {
        let mut b = brain(&w);
        if let Choice::Offer { with, terms, days } = b.decide(&o, &c, &mut SimRng::seed_from_u64(seed)) {
            offers += 1;
            let (comes, goes) = value_of_terms(&b, &o, with, &terms, days);
            assert!(comes > goes, "seed {seed}: {comes} against {goes}: {terms:?}");
            assert_eq!((with, terms.len()), (A1, 2));
            assert_eq!(b.last_offer, Some((with, terms)));
            assert_eq!(b.made.offered, 1);
        }
    }
    assert!(offers >= 10, "{offers} of 50");
}

#[test]
fn nobody_in_view_nothing_offered() {
    let w = calm_world(|_, _, _| {});
    let mut o = wanting_water(&w);
    o.people.clear();
    let c = options(&o, &w.catalogue, &w.settings);
    for seed in 0..50 {
        assert!(!matches!(brain(&w).decide(&o, &c, &mut SimRng::seed_from_u64(seed)), Choice::Offer { .. }));
    }
    // Not even as an experiment.
    let eager = calm_world(|_, _, s| s.experiment_base = 1.0);
    for seed in 0..20 {
        assert!(!matches!(brain(&eager).decide(&o, &c, &mut SimRng::seed_from_u64(seed)), Choice::Offer { .. }));
    }
    // With someone in view, an experiment is an offer about half the time, whatever it is worth.
    let o = wanting_water(&eager);
    let tried = (0..40).filter(|seed| matches!(brain(&eager).decide(&o, &c, &mut SimRng::seed_from_u64(*seed)), Choice::Offer { .. })).count();
    assert!((8..=32).contains(&tried), "{tried} of 40");
}

#[test]
fn asking_adjusts_with_experience() {
    let w = social_world();
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    let mut b = brain(&w);
    assert_eq!(b.ask_share, 0.5);
    b.absorb(&knowing(&w, vec![(FactSource::Own, swap(A0, A1, (plants, 1.0), (water, 1.0)))]));
    assert!(near(b.ask_share, 0.45), "accepted as made: it asks for more next time");
    let mut o = knowing(&w, vec![(FactSource::Own, What::Declined { from: A0, by: A1 })]);
    Arc::make_mut(&mut o.facts)[0].id = FactId(50);
    b.absorb(&o);
    assert!(near(b.ask_share, 0.5));
    // Another's offer accepted or declined says nothing about what I can ask.
    let mut o = knowing(&w, vec![(FactSource::Own, swap(A1, A0, (plants, 1.0), (water, 1.0))), (FactSource::Saw, What::Declined { from: A1, by: A2 })]);
    Arc::make_mut(&mut o.facts)[0].id = FactId(51);
    Arc::make_mut(&mut o.facts)[1].id = FactId(52);
    b.absorb(&o);
    assert!(near(b.ask_share, 0.5));
}

/// What agent 0 sees with this agreement with agent 1 in force, owing `due`.
fn bound(mut o: Observation, terms: Vec<Term>, due: Vec<Due>) -> Observation {
    o.agreements = Arc::new(vec![AgreementView { id: AgreementId(0), with: A1, terms, made: Minutes(0), ends: None, due }]);
    o
}

#[test]
fn a_duty_due_is_done_when_the_agreement_is_worth_keeping() {
    let w = calm_world(|_, _, _| {});
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    let mine = give_term(A0, A1, water, 1.0, DAILY);
    let Duty::Perform(deed) = mine.duty else { panic!() };
    let o = bound(seeing(&w, A0, &[("water", 2.0)], &[("food", 0.2)]), vec![mine, give_term(A1, A0, plants, 2.0, DAILY)], vec![Due { term: 0, deed, qty_left: Qty::units(1), minutes_left: 0, by: Minutes(DAY) }]);
    let mut b = brain(&w);
    let Choice::Plan(plan) = b.decide(&o, &options(&o, &w.catalogue, &w.settings), &mut SimRng::seed_from_u64(1)) else { panic!() };
    assert_eq!(plan[0], Action::Give { to: A1, good: water, qty: Qty::units(1) });
    assert_eq!(b.made.duty, 1);
}

#[test]
fn scruples_decide_a_one_off_debt() {
    let w = calm_world(|_, _, _| {});
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    let mine = give_term(A0, A1, water, 1.0, ONCE);
    let Duty::Perform(deed) = mine.duty else { panic!() };
    let first_step = |scruples: f64| {
        // It has had its side: it knows the other's term was kept.
        // With water to spare, so that the one unit owed costs it next to nothing: only its scruples
        // speak for giving it. (Holding two, giving one costs 1.2 in reserves, against scruples of 0.5.)
        let mut o = bound(seeing(&w, A0, &[("water", 13.0), ("plants", 7.0)], &[]), vec![mine, give_term(A1, A0, plants, 2.0, ONCE)], vec![Due { term: 0, deed, qty_left: Qty::units(1), minutes_left: 0, by: Minutes(60) }]);
        o.traits.scruples = scruples;
        o.facts = Arc::new(vec![Fact { id: FactId(1), at: Minutes(0), source: FactSource::Own, detail: true, what: What::Kept { agreement: AgreementId(0), by: A1, term: 1 } }]);
        let Choice::Plan(plan) = brain(&w).decide(&o, &options(&o, &w.catalogue, &w.settings), &mut SimRng::seed_from_u64(1)) else { panic!() };
        plan[0]
    };
    assert_eq!(first_step(1.0), Action::Give { to: A1, good: water, qty: Qty::units(1) });
    assert!(!matches!(first_step(0.0), Action::Give { .. }), "{:?}", first_step(0.0));
}

#[test]
fn the_owner_watching_deters_a_taker() {
    let takes = |owner_in_view: bool, scruples: f64, edit: fn(&mut Settings)| {
        let w = calm_world(|_, _, s| edit(s));
        let shelf = object_of(&w, "shelf");
        let mut o = seeing(&w, A1, &[], &[("food", 0.5)]);
        o.traits.scruples = scruples;
        if !owner_in_view {
            o.people.clear();
        }
        let choice = brain(&w).decide(&o, &options(&o, &w.catalogue, &w.settings), &mut SimRng::seed_from_u64(1));
        matches!(choice, Choice::Plan(ref p) if p.iter().any(|a| matches!(a, Action::Take { from: Some(x), .. } if *x == shelf)))
    };
    assert!(!takes(true, 0.0, |s| s.retaliation_prior = 5.0), "the owner is watching");
    assert!(takes(false, 0.0, |_| {}), "alone and without scruples");
    assert!(!takes(false, 1.0, |s| s.scruple_take = 5.0), "alone, with scruples");
}

#[test]
fn a_permit_removes_the_cost() {
    let w = calm_world(|_, _, _| {});
    let (shelf, plants) = (object_of(&w, "shelf"), good(&w.catalogue, "plants"));
    let take = Action::Take { good: plants, from: Some(shelf) };
    let b = brain(&w);
    let o = seeing(&w, A1, &[], &[("food", 0.1)]);
    assert!(harm_cost(&b, &o, &take) > 0.0);
    assert_eq!(harm_cost(&b, &seeing(&w, A0, &[], &[]), &take), 0.0, "one's own shelf");
    let permit = Term { by: A0, duty: Duty::Permit(Deed { object: Some(shelf), ..Deed::of(ActionKind::Take) }), schedule: ONCE };
    let mut allowed = o.clone();
    allowed.agreements = Arc::new(vec![AgreementView { id: AgreementId(0), with: A0, terms: vec![permit], made: Minutes(0), ends: None, due: vec![] }]);
    assert_eq!(harm_cost(&b, &allowed, &take), 0.0);
    assert!(harm_cost(&b, &allowed, &Action::Attack { target: A0 }) > 0.0, "a permit to take is no permit to attack");
    // The owner in view makes being noticed certain; without anyone there, only scruples are left.
    let mut alone = o.clone();
    alone.people.clear();
    assert!(harm_cost(&b, &alone, &take) < harm_cost(&b, &o, &take));
    assert!(near(harm_cost(&b, &alone, &take), 0.5 * 0.5));
}

#[test]
fn a_grudge_can_outweigh_the_cost_of_attacking() {
    let w = calm_world(|_, _, s| s.grudge_gain = 10.0);
    let mut o = seeing(&w, A0, &[], &[]);
    o.traits.scruples = 0.0;
    let mut b = brain(&w);
    assert!(harm_cost(&b, &o, &Action::Attack { target: A1 }) > 0.0, "a stranger, trusted at 0.5");
    b.trust.of = vec![(A1, 0.0)];
    assert!(harm_cost(&b, &o, &Action::Attack { target: A1 }) < 0.0);
}

#[test]
fn a_deal_that_paid_is_remembered_by_its_shape() {
    let w = calm_world(|_, _, _| {});
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    let mut b = brain(&w);
    // Made while thirsty...
    let mut then = seeing(&w, A0, &[("plants", 6.0)], &[("water", 0.1)]);
    then.facts = knowing(&w, vec![(FactSource::Own, swap(A0, A1, (plants, 2.0), (water, 2.0)))]).facts;
    b.absorb(&then);
    assert_eq!(b.open_deals.len(), 1);
    // ...and gone an hour later, with the thirst gone too.
    let mut now = seeing(&w, A0, &[("plants", 4.0)], &[]);
    now.now = Minutes(60);
    b.decide(&now, &options(&now, &w.catalogue, &w.settings), &mut SimRng::seed_from_u64(1));
    assert!(b.open_deals.is_empty());
    assert_eq!(b.deals.len(), 1);
    let m = &b.deals[0];
    assert_eq!((m.runs, &m.shape.mine, &m.shape.theirs), (1, &vec![(ActionKind::Give, Some(plants))], &vec![(ActionKind::Give, Some(water))]));
    assert!(m.mean_rate > 0.0);
    let text = serde_json::to_string(&m.shape).unwrap();
    assert!(!text.contains("qty") && !text.contains("toward"), "no quantity and no agent in a shape: {text}");
}

#[test]
fn two_readable_brains_strike_a_deal_in_the_world() {
    let mut struck = 0;
    for seed in 1..=20 {
        let mut sim = build_social_with(seed, BrainKind::Readable, |cat, sc, _| {
            // Nothing to be had but what the two carry: no tap, an empty shelf, no endowment.
            let tap = cat.object("tap").unwrap();
            sc.objects.retain(|o| o.kind != tap);
            sc.objects.iter_mut().for_each(|o| o.stored.clear());
            sc.endowment.clear();
        });
        for a in [2, 3] {
            scripted(&mut sim, a, vec![WAIT]);
        }
        let w = &mut sim.world;
        let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
        w.create(Place::Hands(A0), plants, Qty::units(6), Some(A0));
        w.create(Place::Hands(A1), water, Qty::units(6), Some(A1));
        let (thirst, hunger) = (need(w, "water"), need(w, "food"));
        w.agents[0].needs.fill[thirst] = 0.1;
        w.agents[1].needs.fill[hunger] = 0.1;
        let mut v = VecSink::default();
        sim.run_until(Minutes(2 * DAY), &mut v);
        assert_eq!(sim.world.check_conservation(), Ok(()), "seed {seed}");
        let agreed = v.events.iter().position(|e| matches!(e.kind, EventKind::Agreed { .. }));
        let kept = agreed.map_or(0, |at| v.events[at..].iter().filter(|e| matches!(e.kind, EventKind::Kept { .. })).count());
        println!("seed {seed}: agreed {}, declined {}, kept {}, broke {}", v.events.iter().filter(|e| matches!(e.kind, EventKind::Agreed { .. })).count(), v.events.iter().filter(|e| matches!(e.kind, EventKind::Declined { .. })).count(), v.events.iter().filter(|e| matches!(e.kind, EventKind::Kept { .. })).count(), v.events.iter().filter(|e| matches!(e.kind, EventKind::Broke { .. })).count());
        if kept >= 2 {
            struck += 1;
        }
    }
    // Twenty seeds: with five the count swung between two and three on changes that left the
    // rate where it was (12 and 13 of 20 before and after one of them).
    assert!(struck >= 10, "{struck} of 20 runs had an agreement followed by two terms kept");
}

/// The owner's ruling (Dec 2): an agent can set something down when there is something more
/// important to pick up. Traced on the station: an agent died of thirst with its hands full of
/// waste, beside water. Whether what fills the hands is worth nothing (waste) or something
/// (food, when it is not hungry), a thirsty agent frees its hands and fetches water.
#[test]
fn hands_full_of_the_lesser_thing_are_emptied_for_the_greater() {
    for held in ["waste", "plants"] {
        for (seed, iq) in [(1, 100.0), (2, 100.0), (3, 85.0), (4, 115.0), (5, 100.0), (6, 70.0)] {
            let w = build_social_with(1, BrainKind::Random, |_, _, s| {
                s.worth_doing_rate = 0.000001;
                s.noise_keeps_sign = true;
                s.swap_when_full = true;
                s.experiment_base = 0.0;
                s.experiment_urgency_gain = 0.0;
            })
            .world;
            let (water, held) = (good(&w.catalogue, "water"), good(&w.catalogue, held));
            let tap = object_of(&w, "tap");
            let mut o = observe(&w, AgentId(2));
            o.traits.iq = iq;
            o.holdings.fill(Qty::ZERO);
            o.holdings[held.index()] = Qty::from_f64(w.settings.carry_capacity);
            o.own = o.holdings.clone();
            o.carry_free = 0.0;
            o.needs[0] = 0.05;
            o.needs[1] = 1.0;
            let c = options(&o, &w.catalogue, &w.settings);
            let mut b = ReadableBrain::new(&w.catalogue, &w.settings);
            let Choice::Plan(plan) = b.decide(&o, &c, &mut SimRng::seed_from_u64(seed)) else { panic!("a plan") };
            let frees = matches!(plan[0], Action::Put { good, .. } | Action::Give { good, .. } if good == held);
            assert!(frees && plan.get(1) == Some(&Action::GatherFrom { object: tap, good: water }), "{}: seed {seed}, iq {iq}: {plan:?}", w.catalogue.goods[held.index()].key);
        }
    }
}

/// The owner's ruling (Dec 2): a random trial is not drawn evenly over everything possible. What
/// the agent expects to hurt badly it does not try; stress and an appetite for risk make it risk more.
#[test]
fn what_is_expected_to_hurt_badly_is_not_tried() {
    let trials = |tolerance: f64, risk_appetite: f64, stress: f64| {
        let w = build_social_with(1, BrainKind::Random, |_, _, s| {
            s.experiment_base = 1.0;
            s.noise_keeps_sign = true;
            s.trial_harm_tolerance = tolerance;
        })
        .world;
        let mut o = observe(&w, A0);
        o.traits.iq = 130.0;
        o.traits.risk_appetite = risk_appetite;
        o.traits.scruples = 0.5;
        o.stress = stress;
        let c = options(&o, &w.catalogue, &w.settings);
        let mut attacks = 0;
        for seed in 0..400u64 {
            let mut b = ReadableBrain::new(&w.catalogue, &w.settings);
            if let Choice::Plan(plan) = b.decide(&o, &c, &mut SimRng::seed_from_u64(seed))
                && plan.iter().any(|a| matches!(a, Action::Attack { .. }))
            {
                attacks += 1;
            }
        }
        attacks
    };
    assert!(trials(0.0, 0.5, 0.0) > 5, "unbounded, attacks are tried like anything else");
    assert_eq!(trials(0.5, 0.5, 0.0), 0, "an attack costs its scruples and the fear of what follows: more than is risked");
    // Someone who fears nothing and is beside themselves will try it.
    assert!(trials(0.5, 1.0, 1.0) < trials(0.0, 1.0, 1.0));
    assert!(trials(5.0, 1.0, 1.0) > 0);
}

// --- Consequences that come later (the owner's ruling of Dec 2) ---

/// An observation of agent 2 at `at` that holds these facts.
fn at_with(w: &World, at: u64, facts: Vec<Fact>) -> Observation {
    let mut o = observe(w, AgentId(2));
    o.now = Minutes(at);
    o.facts = std::sync::Arc::new(facts);
    o
}

fn saw(id: u32, at: u64, actor: u32, action: Action) -> Fact {
    Fact { id: FactId(id), at: Minutes(at), source: FactSource::Saw, detail: true, what: What::Did { actor: AgentId(actor), action, outcome: Outcome::Done, owner: None } }
}

fn suspecting(edit: impl FnOnce(&mut Settings)) -> (World, ReadableBrain) {
    let w = build_social_with(1, BrainKind::Random, |_, _, s| {
        s.suspicion_days = 2.0;
        s.suspicion_cost = 2.0;
        s.trust_suspect = 0.2;
        s.experiment_base = 0.0;
        s.experiment_urgency_gain = 0.0;
        edit(s);
    })
    .world;
    let b = ReadableBrain::new(&w.catalogue, &w.settings);
    (w, b)
}

#[test]
fn an_act_that_hurt_followed_becomes_suspect() {
    use colony_core::brain::social::harm_cost;
    use colony_core::brain::suspicion::ActKind;
    let (w, mut b) = suspecting(|_| {});
    let s = w.settings.clone();
    let hydro = object_of(&w, "hydroponics");
    let off = Action::Operate { switch: Switch::Object(hydro), on: false };
    let on = Action::Operate { switch: Switch::Object(hydro), on: true };
    let mut rng = SimRng::seed_from_u64(1);

    // Agent 1 is seen switching the thing off; an hour later the grid goes down.
    let o1 = at_with(&w, 100, vec![saw(1, 90, 1, off)]);
    b.decide(&o1, &options(&o1, &w.catalogue, &s), &mut rng);
    let kind = ActKind::of(&off, &b.object_kinds);
    assert_eq!(b.suspicion.get(kind, &s), 0.0, "nothing has gone wrong yet");
    assert_eq!(harm_cost(&b, &o1, &off), 0.0);
    let mut o2 = at_with(&w, 160, vec![saw(1, 90, 1, off)]);
    o2.grid_up = false;
    b.decide(&o2, &options(&o2, &w.catalogue, &s), &mut rng);
    // Met once, hurt followed 70 minutes later (nearly whole, of two days looked back), one
    // meeting without hurt counted in beforehand: just under a half.
    let suspect = (1.0 - 70.0 / (2.0 * DAY as f64)) / 2.0;
    assert!(near(b.suspicion.get(kind, &s), suspect), "{}", b.suspicion.get(kind, &s));
    assert!(near(harm_cost(&b, &o2, &off), 2.0 * suspect), "doing it oneself now costs: {}", harm_cost(&b, &o2, &off));
    assert_eq!(harm_cost(&b, &o2, &on), 0.0, "switching it on is another kind of act");

    // Someone else seen doing the same loses trust; the first, seen before anything had gone wrong, did not.
    let before = (b.trust.get(AgentId(1), &s), b.trust.get(AgentId(3), &s));
    let o3 = at_with(&w, 200, vec![saw(1, 90, 1, off), saw(2, 190, 3, off)]);
    b.decide(&o3, &options(&o3, &w.catalogue, &s), &mut rng);
    assert_eq!(b.trust.get(AgentId(1), &s), before.0);
    assert!(near(b.trust.get(AgentId(3), &s), before.1 - 0.2 * suspect), "{}", b.trust.get(AgentId(3), &s));

    // The same hurt is not counted again while it lasts, and what is older than the look back is let go.
    let again = b.suspicion.get(kind, &s);
    let mut o4 = at_with(&w, 5 * DAY, vec![]);
    o4.grid_up = false;
    b.decide(&o4, &options(&o4, &w.catalogue, &s), &mut rng);
    assert!(b.suspicion.get(kind, &s) <= again);
    assert!(b.suspicion.recent.is_empty());
}

/// Traced on the station after the first fix: the grid went down most days, and by day 33 nearly
/// every kind of act had been followed by a hurt, so all were suspect alike (melting ice at 1.0 to
/// 1.6). Where hurt follows everything, nothing stands out; only what hurt follows more often
/// than the rest is suspect.
#[test]
fn where_things_go_wrong_all_the_time_only_what_stands_out_is_suspect() {
    use colony_core::brain::suspicion::ActKind;
    let (w, mut b) = suspecting(|_| {});
    let s = w.settings.clone();
    let water = good(&w.catalogue, "water");
    let hydro = object_of(&w, "hydroponics");
    let drink = Action::Consume { good: water };
    let rest = Action::Rest { minutes: 60 };
    let off = Action::Operate { switch: Switch::Object(hydro), on: false };
    let mut rng = SimRng::seed_from_u64(1);
    // Thirty days. Every day people drink and rest. On two days in three the grid goes down in
    // the evening; the thing is switched off only on those days, an hour before.
    let mut id = 0;
    for day in 0..30u64 {
        let goes_down = day % 3 != 0;
        let mut facts = Vec::new();
        for (at, action) in [(60, drink), (120, rest), (600, drink)] {
            id += 1;
            facts.push(saw(id, day * DAY + at, 1, action));
        }
        if goes_down {
            id += 1;
            facts.push(saw(id, day * DAY + 1000, 3, off));
        }
        let noon = at_with(&w, day * DAY + 720, facts.clone());
        b.decide(&noon, &options(&noon, &w.catalogue, &s), &mut rng);
        let mut evening = at_with(&w, day * DAY + 1060, facts.clone());
        evening.grid_up = !goes_down;
        b.decide(&evening, &options(&evening, &w.catalogue, &s), &mut rng);
        let night = at_with(&w, day * DAY + 1400, facts);
        b.decide(&night, &options(&night, &w.catalogue, &s), &mut rng);
    }
    let of = |a: &Action| b.suspicion.get(ActKind::of(a, &b.object_kinds), &s);
    assert!(of(&off) > 0.5, "hurt followed it every time, within the hour: {}", of(&off));
    assert!(of(&drink) < 0.15 && of(&rest) < 0.15, "hurt followed these no more often than anything else: drink {}, rest {}", of(&drink), of(&rest));
}

/// Traced on the station the day this was built: within three weeks every agent held nearly
/// every kind of act wholly suspect, melting ice and resting among them, and people died of
/// thirst beside ice. The air thinning as it is breathed counted as a hurt every hour, going
/// thirsty counted as one, and one meeting with an act was blamed for hurt after hurt.
#[test]
fn what_an_agent_can_explain_is_not_held_against_what_it_did() {
    use colony_core::brain::suspicion::ActKind;
    let (w, mut b) = suspecting(|_| {});
    let s = w.settings.clone();
    let water = good(&w.catalogue, "water");
    let drink = Action::Consume { good: water };
    let air = w.catalogue.need("air").unwrap().index();
    let mut rng = SimRng::seed_from_u64(1);
    // Three days: it drinks once a day, the air thins a little every hour, and from the second
    // day it is dry and losing health.
    let mut facts = Vec::new();
    for hour in 0..72u64 {
        if hour % 24 == 0 {
            facts.push(saw(hour as u32, hour * 60 + 5, 1, drink));
        }
        let mut o = at_with(&w, hour * 60 + 30, facts.clone());
        o.needs[air] = 1.0 - hour as f64 / 100.0;
        if hour >= 24 {
            o.needs[0] = 0.0;
            o.health = 1.0 - (hour - 24) as f64 / 100.0;
        }
        b.decide(&o, &options(&o, &w.catalogue, &s), &mut rng);
    }
    let kind = ActKind::of(&drink, &b.object_kinds);
    assert_eq!(b.suspicion.get(kind, &s), 0.0, "{:?}", b.suspicion.of);
    assert!(b.suspicion.of.iter().all(|(k, _)| b.suspicion.get(*k, &s) == 0.0));

    // The air being gone is a hurt; and a meeting is held against its kind once, not hurt after hurt.
    let mut gone = at_with(&w, 73 * 60, facts.clone());
    gone.needs[air] = 0.0;
    b.decide(&gone, &options(&gone, &w.catalogue, &s), &mut rng);
    let once = b.suspicion.get(kind, &s);
    assert!(once > 0.0 && once <= 0.5, "drinking was met three times, twice in the two days before the air went: {once}");
    let mut dark = at_with(&w, 76 * 60, facts.clone());
    dark.needs[air] = 0.0;
    dark.grid_up = false;
    b.decide(&dark, &options(&dark, &w.catalogue, &s), &mut rng);
    assert_eq!(b.suspicion.get(kind, &s), once, "the same meetings are not blamed again");
}

#[test]
fn an_act_met_often_without_hurt_is_cleared_and_one_s_own_acts_count() {
    use colony_core::brain::suspicion::ActKind;
    let (w, mut b) = suspecting(|_| {});
    let s = w.settings.clone();
    let water = good(&w.catalogue, "water");
    let hydro = object_of(&w, "hydroponics");
    let drink = Action::Consume { good: water };
    let off = Action::Operate { switch: Switch::Object(hydro), on: false };
    let mut rng = SimRng::seed_from_u64(1);
    // Twenty days of people drinking; on the last, the thing is switched off and health is lost.
    let mut facts = Vec::new();
    for day in 0..20u64 {
        facts.push(saw(day as u32, day * DAY + 10, 1, drink));
        let o = at_with(&w, day * DAY + 20, facts.clone());
        b.decide(&o, &options(&o, &w.catalogue, &s), &mut rng);
    }
    // Its own act, learnt of through what it did.
    let start = at_with(&w, 20 * DAY, facts.clone());
    let mut end = start.clone();
    end.now = Minutes(20 * DAY + 5);
    b.feedback_steps(&[start, end.clone()], &[off], true);
    let mut hurt = at_with(&w, 20 * DAY + 30, facts.clone());
    hurt.health = 0.8;
    b.decide(&hurt, &options(&hurt, &w.catalogue, &s), &mut rng);
    let (of_drinking, of_switching) = (b.suspicion.get(ActKind::of(&drink, &b.object_kinds), &s), b.suspicion.get(ActKind::of(&off, &b.object_kinds), &s));
    assert!(of_switching >= 0.4, "hurt followed the one time it was met, against once in twenty for the rest: {of_switching}");
    assert!(of_drinking < 0.1, "met twenty times, hurt followed once: {of_drinking}");
}

#[test]
fn with_no_looking_back_nothing_is_linked() {
    let (w, mut b) = suspecting(|s| s.suspicion_days = 0.0);
    let s = w.settings.clone();
    let hydro = object_of(&w, "hydroponics");
    let off = Action::Operate { switch: Switch::Object(hydro), on: false };
    let mut rng = SimRng::seed_from_u64(1);
    let o1 = at_with(&w, 100, vec![saw(1, 90, 1, off)]);
    b.decide(&o1, &options(&o1, &w.catalogue, &s), &mut rng);
    let mut o2 = at_with(&w, 160, vec![saw(1, 90, 1, off)]);
    o2.grid_up = false;
    b.decide(&o2, &options(&o2, &w.catalogue, &s), &mut rng);
    assert_eq!(b.suspicion, Default::default());
}
