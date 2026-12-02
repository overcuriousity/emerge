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
