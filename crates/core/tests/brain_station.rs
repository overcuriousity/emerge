//! The brain in the station: what goods can become, and routines seeded by the scenario.
mod common;
use colony_core::brain::readable::{ReadableBrain, Routine, rebind, search};
use colony_core::brain::valuation::{Beliefs, potential};
use colony_core::*;
use common::*;
use rand::SeedableRng;

fn recipe(cat: &Catalogue, key: &str, from: &str, to: &str) -> RecipeDef {
    RecipeDef { key: key.into(), minutes: 5, inputs: vec![(good(cat, from), Qty::units(1))], outputs: vec![(good(cat, to), Qty::units(1))], at: None, power: 0.0 }
}

/// The fixture station with `melt` (ice → water) and `crush` (ore → ice) added to the catalogue,
/// known as the caller says.
fn with_chain(know: &[&str], edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> World {
    build_station_with(1, BrainKind::Random, |cat, sc, s| {
        let melt = recipe(cat, "melt", "ice", "water");
        let crush = recipe(cat, "crush", "ore", "ice");
        cat.recipes.push(melt);
        cat.recipes.push(crush);
        for k in know {
            sc.known_recipes.push(cat.recipe(k).unwrap());
        }
        edit(cat, sc, s);
    })
    .world
}

/// Beliefs as a new brain has them: nothing is believed to fetch anything.
fn fresh(w: &World) -> Beliefs {
    Beliefs::new(&w.catalogue, &w.settings)
}

fn holding(w: &World, list: &[(&str, f64)]) -> Vec<Qty> {
    let mut h = vec![Qty::ZERO; w.catalogue.goods.len()];
    for (k, q) in list {
        h[good(&w.catalogue, k).index()] = Qty::from_f64(*q);
    }
    h
}

fn thirsty(w: &World) -> Observation {
    let mut o = observe(w, AgentId(0));
    o.needs[w.catalogue.need("water").unwrap().index()] = 0.1;
    o
}

#[test]
fn ice_counts_as_the_water_it_can_become() {
    let w = with_chain(&["melt"], |_, _, _| {});
    let water = good(&w.catalogue, "water");
    let p = potential(&holding(&w, &[("ice", 2.0)]), &thirsty(&w), &fresh(&w), &w.catalogue, &w.settings);
    assert!((p[water.index()] - 2.0 * 0.8).abs() < 1e-9, "{p:?}");
    let w = with_chain(&[], |_, _, _| {});
    let p = potential(&holding(&w, &[("ice", 2.0)]), &thirsty(&w), &fresh(&w), &w.catalogue, &w.settings);
    assert_eq!(p[water.index()], 0.0);
}

#[test]
fn goods_that_do_something_themselves_count_as_themselves() {
    let w = with_chain(&["melt", "cook"], |_, _, _| {});
    let h = holding(&w, &[("water", 2.0), ("plants", 1.5)]);
    let p = potential(&h, &thirsty(&w), &fresh(&w), &w.catalogue, &w.settings);
    assert_eq!(p, h.iter().map(|q| q.as_f64()).collect::<Vec<_>>());
}

#[test]
fn a_two_step_chain_is_discounted_twice() {
    let w = with_chain(&["melt", "crush"], |_, _, _| {});
    let water = good(&w.catalogue, "water");
    let p = potential(&holding(&w, &[("ore", 1.0)]), &thirsty(&w), &fresh(&w), &w.catalogue, &w.settings);
    assert!((p[water.index()] - 0.64).abs() < 1e-9, "{p:?}");
}

#[test]
fn chains_stop_at_the_step_limit() {
    let w = with_chain(&["melt", "crush"], |_, _, s| s.chain_max_steps = 1);
    let water = good(&w.catalogue, "water");
    let p = potential(&holding(&w, &[("ore", 1.0), ("ice", 1.0)]), &thirsty(&w), &fresh(&w), &w.catalogue, &w.settings);
    assert!((p[water.index()] - 0.8).abs() < 1e-9, "only the ice counts: {p:?}");
}

#[test]
fn a_machine_in_view_turns_inputs_into_what_it_makes() {
    // The hydroponics makes plants from water and nutrients: nutrients count by the water in hand.
    let w = with_chain(&[], |_, sc, _| sc.known_recipes.clear());
    let plants = good(&w.catalogue, "plants");
    let mut o = observe(&w, AgentId(0));
    o.needs[w.catalogue.need("food").unwrap().index()] = 0.1;
    let with_water = potential(&holding(&w, &[("nutrients", 1.0), ("water", 0.25)]), &o, &fresh(&w), &w.catalogue, &w.settings);
    // 0.25 water is enough for 0.125 nutrients: 0.125 x 4 plants per nutrient, at three steps for a
    // machine's process (put in, run, collect; stage 3, Task 1). The other 0.875 nutrients count
    // as all of them would with no water in hand, one discount more for the water to be fetched.
    // (Until stage 3 they counted for nothing, so that a little water in hand made the nutrients
    // worth less than no water did: traced as agents giving their last water away.)
    let process = 0.8f64.powi(3);
    assert!((with_water[plants.index()] - (0.125 * 4.0 * process + 0.875 * 4.0 * process * 0.8)).abs() < 1e-9, "{with_water:?}");
    let without = potential(&holding(&w, &[("nutrients", 1.0)]), &o, &fresh(&w), &w.catalogue, &w.settings);
    // No water in hand: the partner costs one more discount.
    assert!((without[plants.index()] - 4.0 * process * 0.8).abs() < 1e-9, "{without:?}");
    assert!(with_water[plants.index()] > without[plants.index()], "water in hand never makes the nutrients worth less");
}

#[test]
fn a_one_step_agent_fetches_ice_when_thirsty_and_knows_how_to_melt() {
    let w = with_chain(&["melt"], |cat, sc, _| {
        let tap = cat.object("tap").unwrap();
        sc.objects.retain(|o| o.kind != tap);
        sc.endowment.retain(|(g, _)| *g != cat.good("water").unwrap());
        sc.objects.push(ObjectPlacement {
            kind: cat.object("mining_probe").unwrap(),
            pos: at(5, 1),
            owner: None,
            on: false,
            inputs: vec![],
            outputs: vec![(cat.good("ice").unwrap(), Qty::units(8))],
            stored: vec![],
        });
    });
    let mut o = thirsty(&w);
    o.traits.iq = 70.0;
    let probe = object_of(&w, "mining_probe");
    let ice = good(&w.catalogue, "ice");
    let c = candidates(&w, AgentId(0));
    let hits = (0..50u64)
        .filter(|k| search(&o, &c, &w.catalogue, &w.settings, &mut SimRng::seed_from_u64(*k))[0].actions == [Action::GatherFrom { object: probe, good: ice }])
        .count();
    // Ice in hand counts at chain_discount of the water it becomes (stage 3, Task 1), so with this
    // agent's large error eating the plants it holds comes first a little more often: 37 of 50 fetch.
    assert!(hits >= 35, "{hits} of 50");
}

const ROUTINES: &str = r#"
[[routine]]
agents = "all"
prior_rate = 0.2
steps = [{ gather_from = "tap", good = "water" }, { consume = "water" }]

[[routine]]
agents = [1]
prior_rate = 0.1
steps = [{ rest_at = "bed", minutes = 480 }]
"#;

fn seeded(extra: &str, edit: impl FnOnce(&mut Catalogue, &mut Scenario)) -> Simulation {
    let mut settings = parse_settings(SETTINGS).unwrap();
    settings.experiment_base = 0.0;
    let mut cat = station_catalogue();
    let mut sc = parse_scenario(&format!("{STATION_SCENARIO}\n{extra}"), &cat).unwrap();
    edit(&mut cat, &mut sc);
    Simulation::new(settings, cat, &sc, 1, BrainKind::Readable)
}

fn routines(sim: &Simulation, a: u32) -> Vec<Routine> {
    match sim.brain(AgentId(a)) {
        AnyBrain::Readable(b) => b.routines.clone(),
        _ => panic!("readable expected"),
    }
}

#[test]
fn seeded_routines_are_bound_to_the_nearest_object() {
    let sim = seeded(ROUTINES, |cat, sc| {
        sc.agent_start = vec![at(1, 1), at(5, 5)];
        let tap = cat.object("tap").unwrap();
        let mut proto = sc.objects.iter().find(|o| o.kind == tap).unwrap().clone();
        sc.objects.retain(|o| o.kind != tap);
        for (x, y) in [(1, 3), (6, 5)] {
            proto.pos = at(x, y);
            sc.objects.push(proto.clone());
        }
    });
    let w = &sim.world;
    let water = good(&w.catalogue, "water");
    let tap_at = |p: Pos| w.objects.iter().find(|o| o.pos == p).unwrap().id;
    let r0 = routines(&sim, 0);
    assert_eq!(r0.len(), 1);
    assert_eq!(r0[0].actions, vec![Action::GatherFrom { object: tap_at(at(1, 3)), good: water }, Action::Consume { good: water }]);
    assert_eq!((r0[0].runs, r0[0].mean_rate), (1, 0.2));
    let r1 = routines(&sim, 1);
    assert_eq!(r1[0].actions[0], Action::GatherFrom { object: tap_at(at(6, 5)), good: water });
    let bed = object_of(w, "bed");
    assert_eq!(r1[1].actions, vec![Action::RestAt { object: bed, minutes: 480 }]);
}

#[test]
fn a_routine_whose_object_type_is_missing_is_skipped() {
    let sim = seeded(ROUTINES, |cat, sc| {
        let bed = cat.object("bed").unwrap();
        sc.objects.retain(|o| o.kind != bed);
    });
    assert_eq!(routines(&sim, 1).len(), 1, "only the drinking routine");
}

#[test]
fn routine_steps_name_known_keys() {
    let bad = format!("{STATION_SCENARIO}\n[[routine]]\nagents = \"all\"\nprior_rate = 0.1\nsteps = [{{ gather_from = \"tapp\", good = \"water\" }}]\n");
    assert!(matches!(parse_scenario(&bad, &station_catalogue()), Err(DataError::UnknownKey { file: "scenario", .. })));
    let two = format!("{STATION_SCENARIO}\n[[routine]]\nagents = \"all\"\nprior_rate = 0.1\nsteps = [{{ consume = \"water\", craft = \"cook\" }}]\n");
    assert!(matches!(parse_scenario(&two, &station_catalogue()), Err(DataError::Invalid { file: "scenario", .. })));
    let who = format!("{STATION_SCENARIO}\n[[routine]]\nagents = [7]\nprior_rate = 0.1\nsteps = [{{ consume = \"water\" }}]\n");
    assert!(matches!(parse_scenario(&who, &station_catalogue()), Err(DataError::Invalid { file: "scenario", .. })));
}

#[test]
fn a_routine_is_rebound_when_its_object_is_gone() {
    let sim = seeded(ROUTINES, |cat, sc| {
        let tap = cat.object("tap").unwrap();
        let mut proto = sc.objects.iter().find(|o| o.kind == tap).unwrap().clone();
        proto.pos = at(2, 5);
        sc.objects.push(proto);
    });
    let mut w = sim.world.clone();
    let water = good(&w.catalogue, "water");
    let AnyBrain::Readable(brain) = sim.brain(AgentId(0)) else { panic!() };
    let mut brain: ReadableBrain = (**brain).clone();
    let first = brain.routines[0].actions[0];
    let Action::GatherFrom { object: old, .. } = first else { panic!("{first:?}") };
    // The agent moves where another tap is nearer and knows of one tap only: the old one is out of view.
    w.settings.objects_per_type_seen = 1;
    w.agents[0].pos = at(5, 5);
    w.agents[0].room = w.station.room_at(at(5, 5));
    let o = observe(&w, AgentId(0));
    let other = w.objects.iter().find(|x| x.kind == w.objects[old.index()].kind && x.id != old).unwrap().id;
    let rebound = rebind(&brain.routines[0].actions, &o, &brain.object_kinds);
    assert_eq!(rebound, vec![Action::GatherFrom { object: other, good: water }, Action::Consume { good: water }]);
    // And deciding uses it: as a routine it has carried out and done well by (one never tried
    // counts only for what is expected of it now).
    brain.untried = 0;
    brain.routines[0].mean_rate = 99.0;
    brain.aspiration = 100.0;
    let mut o2 = o.clone();
    o2.needs[w.catalogue.need("water").unwrap().index()] = 0.3;
    o2.traits.iq = 70.0;
    let c = candidates(&w, AgentId(0));
    assert_eq!(brain.decide(&o2, &c, &mut SimRng::seed_from_u64(1)), Choice::Plan(rebound));
}

#[test]
fn a_starving_agent_eats_the_food_it_holds() {
    // Found tracing a death: an agent with food at 0.17 held two paste and would not eat them,
    // because eating emptied its reserves, which then outweighed the hunger.
    let w = with_chain(&[], |cat, sc, s| {
        let shelf = cat.object("shelf").unwrap();
        sc.objects.retain(|o| o.kind != shelf);
        // Paste-sized portions, eaten to satiety, as in the shipped station.
        let plants = cat.good("plants").unwrap();
        cat.goods[plants.index()].effects[0].1 = 0.5;
        s.consume_max_units = 8.0;
    });
    let (plants, food) = (good(&w.catalogue, "plants"), w.catalogue.need("food").unwrap().index());
    let mut wo = w.clone();
    wo.agents[0].needs.fill[food] = 0.17;
    let mut o = observe(&wo, AgentId(0));
    o.traits.iq = 100.0;
    let eat = Action::Consume { good: plants };
    // As in the traced death: the food in hand is all the reserve there is, and water is fine.
    o.holdings[good(&w.catalogue, "water").index()] = Qty::units(12);
    o.holdings[plants.index()] = Qty::units(2);
    let reserves = w.catalogue.need("reserves").unwrap().index();
    o.needs[reserves] = colony_core::reserve_fill_net(&o.holdings, &o.needs, w.catalogue.need("reserves").unwrap(), &w.catalogue, &w.settings);
    let f = forecast(&o, &eat, &w.catalogue, &w.settings);
    println!("reserves {} -> {}", o.needs[reserves], f.needs[reserves]);
    assert!(colony_core::brain::readable::rate_between(&o, &f, &w.catalogue, &w.settings) > 0.0, "eating when starving must pay");
    let best = &search(&o, &candidates(&wo, AgentId(0)), &w.catalogue, &w.settings, &mut SimRng::seed_from_u64(1))[0];
    assert_eq!(best.actions[0], eat, "{best:?}");
}

#[test]
fn goods_in_hand_count_with_the_pressure_using_them_would_build() {
    // Found tracing a death: an agent with water and food at 0 held both and rested for a day,
    // because goods in hand counted as if used without the relief they would cost, while using
    // them paid that cost in full.
    let w = with_chain(&[], |cat, _, s| {
        let water = cat.good("water").unwrap();
        cat.goods[water.index()].effects[0].1 = 1.0;
        let plants = cat.good("plants").unwrap();
        cat.goods[plants.index()].effects[0].1 = 0.5;
        s.consume_max_units = 8.0;
    });
    let cat = &w.catalogue;
    let (water, plants) = (good(cat, "water"), good(cat, "plants"));
    let mut o = observe(&w, AgentId(0));
    o.traits.iq = 115.0;
    for (k, v) in [("water", 0.0), ("food", 0.0), ("relief", 0.5)] {
        o.needs[cat.need(k).unwrap().index()] = v;
    }
    o.holdings[water.index()] = Qty::units(4);
    o.holdings[plants.index()] = Qty::units(4);
    let mut f = o.clone();
    for a in [Action::Relieve { at: None }, Action::Consume { good: water }, Action::Consume { good: plants }] {
        f = forecast(&f, &a, cat, &w.settings);
    }
    let rate = colony_core::brain::readable::rate_between(&o, &f, cat, &w.settings);
    assert!(rate > 0.05, "relieving, drinking and eating must pay well: {rate}");
    let best = &search(&o, &candidates(&w, AgentId(0)), cat, &w.settings, &mut SimRng::seed_from_u64(1))[0];
    assert!(!matches!(best.actions[0], Action::Rest { .. } | Action::RestAt { .. }), "{best:?}");
}

#[test]
fn three_rests_are_worth_no_more_per_minute_than_one() {
    // Found tracing the station: measured against idling for a whole day, a day of rest looked ten
    // times better per minute than one rest, so agents slept through thirst and through the air
    // running out. Each step is now measured against idling for that step.
    let w = with_chain(&[], |_, _, _| {});
    let (cat, s) = (&w.catalogue, &w.settings);
    let mut o = observe(&w, AgentId(0));
    o.needs[cat.need("rest").unwrap().index()] = 0.95;
    let rest = Action::Rest { minutes: 480 };
    let c = candidates(&w, AgentId(0));
    let one = colony_core::brain::readable::expected_rate(&[rest], &o, &c, cat, s).unwrap();
    let three = colony_core::brain::readable::expected_rate(&[rest, rest, rest], &o, &c, cat, s).unwrap();
    assert!(three <= one * 1.5, "one rest {one}, three {three}");
}

#[test]
fn a_routine_learns_its_rate_step_by_step() {
    let w = with_chain(&[], |_, _, _| {});
    let (cat, s) = (&w.catalogue, &w.settings);
    let mut o = observe(&w, AgentId(0));
    o.needs[cat.need("rest").unwrap().index()] = 0.95;
    let rest = Action::Rest { minutes: 480 };
    let c = candidates(&w, AgentId(0));
    let mut states = vec![o.clone()];
    for _ in 0..3 {
        let next = forecast(states.last().unwrap(), &rest, cat, s);
        states.push(next);
    }
    let mut b = ReadableBrain::new(cat, s);
    b.feedback_steps(&states, &[rest, rest, rest], true);
    let expected = colony_core::brain::readable::expected_rate(&[rest, rest, rest], &o, &c, cat, s).unwrap();
    assert!((b.routines[0].mean_rate - expected).abs() < 1e-9, "{} vs {expected}", b.routines[0].mean_rate);
}

// ---------------------------------------------------------------- Stage 3, Task 1: defects found by tracing deaths

/// Traced on the shipped station, seed 1, agent 16, day 3.8: dying of thirst a minute from a shelf
/// of water, it rated taking water at nothing, because the hydrogen it carried counted as the 46
/// water the probe and a melt could make of it, which "filled" its thirst already.
#[test]
fn water_in_hand_is_worth_more_than_what_could_become_water() {
    use colony_core::brain::readable::standing_of;
    let w = with_chain(&["melt"], |_, _, _| {});
    let mut o = thirsty(&w);
    o.needs[w.catalogue.need("water").unwrap().index()] = 0.0;
    o.holdings = holding(&w, &[("ice", 40.0)]);
    let before = standing_of(&o, &w.catalogue, &w.settings);
    o.holdings = holding(&w, &[("ice", 40.0), ("water", 4.0)]);
    let after = standing_of(&o, &w.catalogue, &w.settings);
    assert!(after > before + 1.0, "water in hand must count beside ice: {before} -> {after}");
    // And the ice still counts for something while there is no water.
    o.holdings = holding(&w, &[]);
    assert!(before > standing_of(&o, &w.catalogue, &w.settings) + 1.0);
}

/// Traced on the shipped station, seed 1, agent 3, day 8.3: dying of thirst, it would not fetch ice
/// (which it knew how to melt) because the waste it carried counted as water by way of the recycler.
/// What is fewer steps from use counts beside what is more steps away.
#[test]
fn what_is_nearer_to_use_counts_beside_what_is_farther() {
    use colony_core::brain::readable::standing_of;
    let w = with_chain(&["melt"], |cat, sc, _| {
        sc.objects.push(ObjectPlacement { kind: cat.object("mining_probe").unwrap(), pos: at(5, 2), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
    });
    let mut o = thirsty(&w);
    o.needs[w.catalogue.need("water").unwrap().index()] = 0.0;
    // Hydrogen is ice by way of the probe, and so water: plenty of it, on paper.
    o.holdings = holding(&w, &[("hydrogen", 4.0)]);
    let far = standing_of(&o, &w.catalogue, &w.settings);
    o.holdings = holding(&w, &[("hydrogen", 4.0), ("ice", 4.0)]);
    let near = standing_of(&o, &w.catalogue, &w.settings);
    assert!(near > far + 1.0, "ice in hand must count beside hydrogen: {far} -> {near}");
    o.holdings = holding(&w, &[]);
    assert!(far > standing_of(&o, &w.catalogue, &w.settings), "and the hydrogen counts for something");
}

/// Traced on the shipped station: after a week every founder had forgotten the routines the
/// scenario gave it, because sixteen one-step plans it had happened to carry out all remembered a
/// higher rate than the prior of a routine it had never yet tried. A routine never tried is not
/// ranked on a guess; it fades when left unused for `untried_routine_days` (decided by the owner).
#[test]
fn a_routine_never_tried_is_not_ranked_by_its_prior_and_fades_when_unused() {
    let sim = seeded(ROUTINES, |_, _| {});
    let (cat, s) = (&sim.world.catalogue, &sim.world.settings);
    let AnyBrain::Readable(b) = sim.brain(AgentId(1)) else { panic!() };
    let mut b = (**b).clone();
    let given: Vec<Vec<Action>> = b.routines.iter().map(|r| r.actions.clone()).collect();
    assert_eq!((given.len(), b.untried), (2, 2));
    let before = observe(&sim.world, AgentId(1));
    let after = forecast(&before, &Action::Rest { minutes: 60 }, cat, s);
    let crowd = |b: &mut ReadableBrain| {
        for m in 0..40u32 {
            let plan: Vec<Action> = (0..6).map(|i| Action::Rest { minutes: if m >> i & 1 == 1 { 60 } else { 480 } }).collect();
            b.feedback(&before, &after, &plan, true);
        }
    };
    crowd(&mut b);
    for actions in &given {
        assert!(b.routines.iter().any(|r| r.actions == *actions), "forgotten untried: {actions:?}");
    }
    assert_eq!(b.routines.len(), s.max_routines + 2, "what it found itself is still capped");

    // Once tried, a routine stands on what it earned, and can be forgotten like any other.
    let mut tried = b.clone();
    tried.feedback(&before, &after, &given[0], true);
    assert_eq!(tried.untried, 1);
    tried.routines.iter_mut().find(|r| r.actions == given[0]).unwrap().mean_rate = -9.0;
    crowd(&mut tried);
    assert!(!tried.routines.iter().any(|r| r.actions == given[0]), "a tried routine that earns least is forgotten");

    // Left unused long enough, what was never tried is gone.
    let mut later = before.clone();
    later.now = Minutes((s.untried_routine_days * DAY as f64) as u64 + 1);
    b.decide(&later, &options(&later, cat, s), &mut SimRng::seed_from_u64(1));
    assert_eq!(b.untried, 0);
    for actions in &given {
        assert!(!b.routines.iter().any(|r| r.actions == *actions), "still known: {actions:?}");
    }
}

/// Speed work keeps results equal: the check for one action agrees with the whole list, in the
/// fixture and in states forecast from it.
#[test]
fn offered_agrees_with_options_for_every_action() {
    use colony_core::brain::model::offered;
    let w = with_chain(&["melt"], |_, _, _| {});
    let (cat, s) = (&w.catalogue, &w.settings);
    let goods: Vec<GoodId> = (0..cat.goods.len()).map(|g| GoodId(g as u16)).collect();
    let objects: Vec<ObjectId> = w.objects.iter().map(|o| o.id).chain([ObjectId(99)]).collect();
    let mut universe = vec![Action::Wait { minutes: s.wait_minutes }, Action::Wait { minutes: 7 }, Action::Rest { minutes: 60 }, Action::Rest { minutes: 61 }, Action::Relieve { at: None }];
    universe.extend((0..cat.recipes.len() + 1).map(|r| Action::Craft { recipe: RecipeId(r as u16) }));
    for g in &goods {
        universe.extend([Action::Consume { good: *g }, Action::Put { good: *g, into: None }, Action::Take { good: *g, from: None }]);
        for o in &objects {
            universe.extend([Action::GatherFrom { object: *o, good: *g }, Action::Put { good: *g, into: Some(*o) }, Action::Take { good: *g, from: Some(*o) }]);
        }
    }
    for o in &objects {
        universe.extend([Action::RestAt { object: *o, minutes: 480 }, Action::RestAt { object: *o, minutes: 5 }, Action::Repair { object: *o }, Action::Relieve { at: Some(*o) }]);
    }
    let mut states = vec![observe(&w, AgentId(0)), thirsty(&w)];
    for k in 0..3 {
        let from = states[k].clone();
        for a in options(&from, cat, s).into_iter().take(12) {
            states.push(forecast(&from, &a, cat, s));
        }
    }
    let mut holding_all = states[0].clone();
    holding_all.holdings = vec![Qty::units(1); cat.goods.len()];
    holding_all.needs[cat.need("relief").unwrap().index()] = 0.3;
    states.push(holding_all);
    for state in &states {
        let listed = options(state, cat, s);
        for a in &universe {
            assert_eq!(offered(state, a, cat, s), listed.contains(a), "{a:?}");
        }
    }
}

// ---------------------------------------------------------------- Stage 3, Task 2: switches are offered

/// Traced on the shipped station once switches were offered: a thousand switch flips in 30 days,
/// the grid down 18 times. A worthless first step rode along with a good second one, because the
/// agent's error is applied to a plan as a whole. A step the plan gains no less without is dropped.
#[test]
fn a_step_that_adds_nothing_is_dropped_from_a_plan() {
    use colony_core::brain::readable::without_idle_steps;
    let mut w = with_chain(&["melt"], |_, _, s| s.worth_doing_rate = 0.000001);
    let (hydro, tap, water, ice) = (object_of(&w, "hydroponics"), object_of(&w, "tap"), good(&w.catalogue, "water"), good(&w.catalogue, "ice"));
    w.agents[0].holdings[ice.index()] = Qty::units(1);
    w.ledger.add_inflow(ice, Qty::units(1));
    let o = thirsty(&w);
    let c = candidates(&w, AgentId(0));
    let (cat, s) = (&w.catalogue, &w.settings);
    let off = Action::Operate { switch: Switch::Object(hydro), on: false };
    let drink = Action::Consume { good: water };
    let melt = Action::Craft { recipe: cat.recipe("melt").unwrap() };
    assert_eq!(without_idle_steps(vec![off, drink], &o, &c, cat, s), vec![drink]);
    assert_eq!(without_idle_steps(vec![drink, off], &o, &c, cat, s), vec![drink]);
    // A step the later ones need stays, though it gains nothing itself.
    let fetch = Action::GatherFrom { object: tap, good: water };
    let mut dry = o.clone();
    dry.holdings[water.index()] = Qty::ZERO;
    assert_eq!(without_idle_steps(vec![fetch, drink], &dry, &c, cat, s), vec![fetch, drink]);
    assert_eq!(without_idle_steps(vec![off, melt, drink], &dry, &c, cat, s), vec![melt, drink]);
    // A plan of one step is left alone, and so is everything while the setting is zero.
    assert_eq!(without_idle_steps(vec![off], &o, &c, cat, s), vec![off]);
    let mut zero = s.clone();
    zero.worth_doing_rate = 0.0;
    assert_eq!(without_idle_steps(vec![off, drink], &o, &c, cat, &zero), vec![off, drink]);
}
