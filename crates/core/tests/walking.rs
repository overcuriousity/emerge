mod common;
use colony_core::*;
use common::*;

fn scripted(sim: &mut Simulation, agent: u32, plan: Vec<Action>) {
    sim.set_brain(AgentId(agent), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(plan) }));
}

/// Every other agent waits, so that only the agent under test does anything.
fn only_agent_0(plan: Vec<Action>, edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> Simulation {
    let mut sim = build_station_with(1, BrainKind::Random, edit);
    for i in 1..sim.world.agents.len() as u32 {
        scripted(&mut sim, i, vec![Action::Wait { minutes: 30 }]);
    }
    scripted(&mut sim, 0, plan);
    sim
}

fn mine(v: &VecSink, a: u32) -> Vec<EventKind> {
    v.events.iter().filter(|e| e.agent == AgentId(a)).map(|e| e.kind.clone()).collect()
}

#[test]
fn a_walk_takes_time_by_its_length() {
    let s = parse_settings(SETTINGS).unwrap();
    assert_eq!(s.walk_minutes_per_tile, 0.012);
    assert_eq!(walk_minutes(84, &s), 2);
    assert_eq!(walk_minutes(1, &s), 1);
    assert_eq!(walk_minutes(0, &s), 0);
}

#[test]
fn moving_changes_position_room_by_room() {
    let to = at(7, 5);
    let mut sim = only_agent_0(vec![Action::Move { to }], |_, _, _| {});
    let mut v = VecSink::default();
    sim.run_until(Minutes(30), &mut v);
    let events = mine(&v, 0);
    assert_eq!(
        &events[..4],
        &[
            EventKind::Started(Action::Move { to }),
            EventKind::Entered { room: RoomId(1) },
            EventKind::Entered { room: RoomId(2) },
            EventKind::Finished(Action::Move { to }, Outcome::Done),
        ]
    );
    let a = &sim.world.agents[0];
    assert_eq!((a.pos, a.room), (to, Some(RoomId(2))));
    assert_eq!(sim.world.check_conservation(), Ok(()));
}

#[test]
fn position_can_be_read_during_a_walk() {
    let mut sim = only_agent_0(vec![Action::Move { to: at(7, 5) }], |_, _, s| s.walk_minutes_per_tile = 1.0);
    sim.run_until(Minutes(3), &mut NullSink);
    let path = sim.world.station.path(at(1, 1), at(7, 5)).unwrap();
    assert_eq!(sim.position_at(AgentId(0), Minutes(3)), path[2]);
    assert_eq!(sim.position_at(AgentId(0), Minutes(0)), at(1, 1));
    sim.run_until(Minutes(6), &mut NullSink);
    assert_eq!(sim.position_at(AgentId(0), Minutes(6)), path[5]);
    // An agent that is not walking is where it stands.
    assert_eq!(sim.position_at(AgentId(1), Minutes(6)), at(1, 1));
}

#[test]
fn a_place_that_cannot_be_reached_is_not_legal() {
    let sim = build_station_with(1, BrainKind::Random, |_, sc, _| sc.map = sc.map.replace("#..D....#", "#..#....#"));
    assert!(!is_legal(&sim.world, AgentId(0), &Action::Move { to: at(5, 1) }));
    assert!(is_legal(&sim.world, AgentId(0), &Action::Move { to: at(2, 3) }));
    assert!(!is_legal(&sim.world, AgentId(0), &Action::Move { to: at(0, 0) }));
}

#[test]
fn walking_drains_food_faster() {
    // Ten tiles at six minutes each: a 60-minute walk.
    let mut sim = only_agent_0(vec![Action::Move { to: at(7, 5) }], |_, _, s| s.walk_minutes_per_tile = 6.0);
    sim.run_until(Minutes(60), &mut NullSink);
    let n = &sim.world.agents[0].needs;
    assert_eq!(n.at, Minutes(60));
    let (water, food) = (sim.world.catalogue.need("water").unwrap().index(), sim.world.catalogue.need("food").unwrap().index());
    assert!((n.fill[food] - (0.8 - 1.5 * 0.5 / 24.0)).abs() < 1e-9, "{}", n.fill[food]);
    assert!((n.fill[water] - (0.8 - 1.0 / 24.0)).abs() < 1e-9, "{}", n.fill[water]);
}

#[test]
fn same_seed_same_walks() {
    let hash = |seed| {
        let mut sim = build_station(seed, BrainKind::Readable);
        let mut h = HashSink::default();
        sim.run_until(Minutes(5 * DAY), &mut h);
        (h.hash, h.events)
    };
    assert_eq!(hash(1), hash(1));
}

// ---------------------------------------------------------------- Task 8: what a brain sees and expects

/// Runs one scripted action of agent 0 to its end, every other agent waiting, luck off.
/// Returns the forecast made at the start and the observation when the action finished.
fn forecast_and_real(action: Action, edit: impl Fn(&mut Catalogue, &mut Scenario, &mut Settings)) -> (Observation, Observation) {
    let mut sim = only_agent_0(vec![action, Action::Wait { minutes: 30 }], |cat, sc, s| {
        s.fail_chance_base = 0.0;
        s.fail_chance_min = 0.0;
        edit(cat, sc, s);
    });
    let before = observe(&sim.world, AgentId(0));
    let expected = forecast(&before, &action, &sim.world.catalogue, &sim.world.settings);
    let mut v = VecSink::default();
    sim.run_until(Minutes(2 * DAY), &mut v);
    let done = v.events.iter().find(|e| e.agent == AgentId(0) && matches!(e.kind, EventKind::Finished(a, _) if a == action)).expect("finished").at;
    let mut again = only_agent_0(vec![action, Action::Wait { minutes: 30 }], |cat, sc, s| {
        s.fail_chance_base = 0.0;
        s.fail_chance_min = 0.0;
        edit(cat, sc, s);
    });
    // Stop just after the finish, before anything else changes the agent.
    again.run_until(done, &mut NullSink);
    (expected, observe(&again.world, AgentId(0)))
}

fn same(f: &Observation, real: &Observation, object: ObjectId) {
    assert_eq!(f.now, real.now, "clock");
    assert_eq!(f.holdings, real.holdings, "holdings");
    for (i, (a, b)) in f.needs.iter().zip(&real.needs).enumerate() {
        assert!((a - b).abs() < 1e-9, "need {i}: {a} vs {b}");
    }
    let (fv, rv) = (f.objects.iter().find(|v| v.id == object).unwrap(), real.objects.iter().find(|v| v.id == object).unwrap());
    assert_eq!((&fv.inputs, &fv.outputs, &fv.stored), (&rv.inputs, &rv.outputs, &rv.stored), "object view");
    assert_eq!(fv.walk_minutes, 0);
}

fn tap_off(cat: &mut Catalogue, sc: &mut Scenario, _: &mut Settings) {
    let tap = cat.object("tap").unwrap();
    sc.objects.iter_mut().find(|o| o.kind == tap).unwrap().on = false;
}

#[test]
fn forecast_of_gather_from_matches_the_world() {
    let w = build_station(1, BrainKind::Random).world;
    let (tap, water) = (object_of(&w, "tap"), good(&w.catalogue, "water"));
    let (f, real) = forecast_and_real(Action::GatherFrom { object: tap, good: water }, tap_off);
    same(&f, &real, tap);
}

#[test]
fn forecast_of_put_matches_the_world() {
    let w = build_station(1, BrainKind::Random).world;
    let (shelf, plants) = (object_of(&w, "shelf"), good(&w.catalogue, "plants"));
    let (f, real) = forecast_and_real(Action::Put { good: plants, into: Some(shelf) }, tap_off);
    same(&f, &real, shelf);
    let hydro = object_of(&w, "hydroponics");
    let water = good(&w.catalogue, "water");
    let (f, real) = forecast_and_real(Action::Put { good: water, into: Some(hydro) }, tap_off);
    same(&f, &real, hydro);
}

#[test]
fn forecast_of_rest_at_matches_the_world() {
    let w = build_station(1, BrainKind::Random).world;
    let bed = object_of(&w, "bed");
    let (f, real) = forecast_and_real(Action::RestAt { object: bed, minutes: 60 }, |cat, sc, s| {
        tap_off(cat, sc, s);
        sc.start_fill = 0.3;
    });
    same(&f, &real, bed);
}

#[test]
fn forecast_of_relieve_matches_the_world() {
    let (f, real) = forecast_and_real(Action::Relieve { at: None }, tap_off);
    assert_eq!(f.now, real.now);
    assert_eq!(f.floor, real.floor);
    for (a, b) in f.needs.iter().zip(&real.needs) {
        assert!((a - b).abs() < 1e-9);
    }
    let waste = good(&build_station(1, BrainKind::Random).world.catalogue, "waste");
    assert!(f.floor[waste.index()] > Qty::ZERO);
}

#[test]
fn forecast_of_a_drink_lowers_relief_as_the_world_does() {
    let w = build_station(1, BrainKind::Random).world;
    let water = good(&w.catalogue, "water");
    let (f, real) = forecast_and_real(Action::Consume { good: water }, tap_off);
    assert_eq!(f.now, real.now);
    for (a, b) in f.needs.iter().zip(&real.needs) {
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }
}

#[test]
fn the_forecast_counts_the_walk() {
    let w = build_station(1, BrainKind::Random).world;
    let (tap, water) = (object_of(&w, "tap"), good(&w.catalogue, "water"));
    let mut o = observe(&w, AgentId(0));
    let view = std::sync::Arc::make_mut(o.objects.iter_mut().find(|v| v.id == tap).unwrap());
    view.walk_minutes = walk_minutes(100, &w.settings) as u32;
    let f = forecast(&o, &Action::GatherFrom { object: tap, good: water }, &w.catalogue, &w.settings);
    assert_eq!(f.now, Minutes(w.settings.gather_minutes as u64 + walk_minutes(100, &w.settings)));
    // The bed is somewhere else, and the brain does not know how far it is from the tap.
    let bed = object_of(&w, "bed");
    let walk = |o: &Observation| o.objects.iter().find(|v| v.id == bed).unwrap().walk_minutes;
    assert_eq!(walk(&f), walk(&o));
}

#[test]
fn a_fed_machine_is_expected_to_produce() {
    let w = build_station_with(1, BrainKind::Random, |cat, sc, _| sc.endowment.push((cat.good("nutrients").unwrap(), Qty::units(1)))).world;
    let (hydro, water, nutrients, plants) = (object_of(&w, "hydroponics"), good(&w.catalogue, "water"), good(&w.catalogue, "nutrients"), good(&w.catalogue, "plants"));
    let (cat, s) = (&w.catalogue, &w.settings);
    let o = observe(&w, AgentId(0));
    let o = forecast(&o, &Action::Put { good: water, into: Some(hydro) }, cat, s);
    let o = forecast(&o, &Action::Put { good: nutrients, into: Some(hydro) }, cat, s);
    // Views are brought up to date when read; `settled` reads them all.
    let view = |o: &Observation| colony_core::brain::model::settled(o, cat).into_iter().find(|v| v.id == hydro).unwrap();
    assert_eq!(view(&o).outputs[plants.index()], Qty::ZERO);
    let o = forecast(&o, &Action::Rest { minutes: 480 }, cat, s);
    assert!(view(&o).outputs[plants.index()] > Qty::units(3), "{:?}", view(&o).outputs[plants.index()]);
    assert!(options(&o, cat, s).contains(&Action::GatherFrom { object: hydro, good: plants }));
}

#[test]
fn options_match_the_world_candidates_in_the_station() {
    let mut sim = build_station_with(1, BrainKind::Readable, |cat, sc, _| {
        sc.known_recipes.push(cat.recipe("make_parts").unwrap());
        sc.endowment.push((cat.good("ore").unwrap(), Qty::units(2)));
        sc.endowment.push((cat.good("parts").unwrap(), Qty::units(1)));
        sc.objects.push(ObjectPlacement { kind: cat.object("workbench").unwrap(), pos: at(2, 2), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
        sc.objects.push(ObjectPlacement { kind: cat.object("toilet").unwrap(), pos: at(1, 3), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
    });
    for step in 0..40 {
        let w = &sim.world;
        for a in w.agents.iter().filter(|a| a.alive) {
            assert_eq!(options(&observe(w, a.id), &w.catalogue, &w.settings), candidates(w, a.id), "step {step}, agent {:?}", a.id);
        }
        sim.run_until(Minutes((step + 1) * 97), &mut NullSink);
    }
}

#[test]
fn observation_stays_bounded_in_a_big_station() {
    let sim = build_station_with(1, BrainKind::Random, |cat, sc, _| {
        sc.objects.clear();
        let kinds = ["tap", "shelf", "bed"];
        let mut n = 0;
        for y in 1..=3u16 {
            for x in 4..=7u16 {
                sc.objects.push(ObjectPlacement { kind: cat.object(kinds[n % 3]).unwrap(), pos: at(x, y), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
                n += 1;
            }
        }
        for x in 1..=7u16 {
            sc.objects.push(ObjectPlacement { kind: cat.object(kinds[n % 3]).unwrap(), pos: at(x, 5), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
            n += 1;
        }
        for (x, y) in [(1, 1), (2, 1), (1, 2), (2, 2), (1, 3), (2, 3)] {
            if n < 30 {
                sc.objects.push(ObjectPlacement { kind: cat.object(kinds[n % 3]).unwrap(), pos: at(x, y), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
                n += 1;
            }
        }
    });
    // Ruling: the fixture map has 25 floor tiles, so 25 objects stand in for the plan's 30.
    assert_eq!(sim.world.objects.len(), 25);
    assert_eq!(observe(&sim.world, AgentId(0)).objects.len(), 6);
}

#[test]
fn a_machine_short_of_one_whole_run_is_not_expected_to_produce() {
    // Found tracing a death: 0.8 waste in a dispenser that needs 1 per run never becomes paste,
    // but the forecast promised 0.8 paste, and a hungry agent chased it until it died of thirst.
    let w = build_station_with(1, BrainKind::Random, |cat, sc, _| {
        let hydro = cat.object("hydroponics").unwrap();
        sc.objects.iter_mut().find(|o| o.kind == hydro).unwrap().inputs = vec![(cat.good("water").unwrap(), Qty(800)), (cat.good("nutrients").unwrap(), Qty::units(5))];
    })
    .world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let (hydro, plants) = (object_of(&w, "hydroponics"), good(cat, "plants"));
    let o = forecast(&observe(&w, AgentId(0)), &Action::Rest { minutes: 480 }, cat, s);
    let view = colony_core::brain::model::settled(&o, cat).into_iter().find(|v| v.id == hydro).unwrap();
    assert_eq!(view.outputs[plants.index()], Qty::ZERO);
    assert!(!options(&o, cat, s).contains(&Action::GatherFrom { object: hydro, good: plants }));
}

#[test]
fn a_machine_is_expected_to_finish_whole_runs_in_order_as_the_world_does() {
    let w = build_station_with(1, BrainKind::Random, |cat, sc, _| {
        let hydro = cat.object("hydroponics").unwrap();
        sc.objects.iter_mut().find(|o| o.kind == hydro).unwrap().inputs = vec![(cat.good("water").unwrap(), Qty::units(5)), (cat.good("nutrients").unwrap(), Qty::units(5))];
    });
    let mut w = w.world;
    let (hydro, plants) = (object_of(&w, "hydroponics"), good(&w.catalogue, "plants"));
    // A run under way for 200 of its 240 minutes.
    w.objects[hydro.index()].progress = 200;
    let (cat, s) = (w.catalogue.clone(), w.settings.clone());
    let o = observe(&w, AgentId(0));
    let plants_after = |o: &Observation| colony_core::brain::model::settled(o, &cat).into_iter().find(|v| v.id == hydro).unwrap().outputs[plants.index()];
    assert_eq!(plants_after(&forecast(&o, &Action::Rest { minutes: 30 }, &cat, &s)), Qty::ZERO, "not finished yet");
    assert_eq!(plants_after(&forecast(&o, &Action::Rest { minutes: 60 }, &cat, &s)), Qty::units(2), "one whole run");
    let later = forecast(&forecast(&o, &Action::Rest { minutes: 60 }, &cat, &s), &Action::Rest { minutes: 480 }, &cat, &s);
    assert_eq!(plants_after(&later), Qty::units(6), "two more whole runs, the progress carried over");
}

// ---------------------------------------------------------------- the forecast sees what the world does over time

fn with_electrolyser(oxygen: f64) -> World {
    build_station_with(1, BrainKind::Random, |cat, sc, _| {
        sc.air = vec![(cat.good("oxygen").unwrap(), Qty::from_f64(oxygen))];
        sc.objects.push(ObjectPlacement { kind: cat.object("electrolyser").unwrap(), pos: at(2, 2), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
    })
    .world
}

#[test]
fn the_forecast_breathes_as_the_world_does() {
    let mut w = with_electrolyser(3.0);
    let oxygen = good(&w.catalogue, "oxygen");
    let air = w.catalogue.need("air").unwrap().index();
    let o = observe(&w, AgentId(0));
    assert_eq!(o.air[oxygen.index()], Qty::units(3));
    // Four agents, 0.5 a day each, against two days' worth: 3 of 4 units is a fill of 0.75.
    assert!((o.needs[air] - 0.75).abs() < 1e-9, "{}", o.needs[air]);
    let f = forecast(&o, &Action::Rest { minutes: 480 }, &w.catalogue, &w.settings);
    tick(&mut w, Minutes(480), &mut rand::SeedableRng::seed_from_u64(1));
    assert!(f.air[oxygen.index()].0.abs_diff(w.air[oxygen.index()].0) <= 1, "{:?} vs {:?}", f.air[oxygen.index()], w.air[oxygen.index()]);
    assert!((f.needs[air] - w.agents[0].needs.fill[air]).abs() < 1e-3, "{} vs {}", f.needs[air], w.agents[0].needs.fill[air]);
}

#[test]
fn feeding_a_machine_that_vents_is_expected_to_raise_the_air() {
    let w = with_electrolyser(3.0);
    let (cat, s) = (&w.catalogue, &w.settings);
    let (oxygen, water) = (good(cat, "oxygen"), good(cat, "water"));
    let e = object_of(&w, "electrolyser");
    let o = observe(&w, AgentId(0));
    let rest = |o: &Observation| forecast(o, &Action::Rest { minutes: 480 }, cat, s);
    let fed = rest(&forecast(&o, &Action::Put { good: water, into: Some(e) }, cat, s));
    let idle = rest(&o);
    // Two water make one oxygen, all of it in the air (breathing is rounded per forecast step).
    assert!((fed.air[oxygen.index()].0 - idle.air[oxygen.index()].0).abs_diff(1000) <= 5);
    let air = cat.need("air").unwrap().index();
    assert!(fed.needs[air] > idle.needs[air]);
}

#[test]
fn feeding_the_electrolyser_is_worth_something_when_air_is_short() {
    // Not when the air is plentiful: then the water is better kept.
    for (oxygen, worth_it) in [(2.0, true), (100.0, false)] {
        let w = with_electrolyser(oxygen);
        let (cat, s) = (&w.catalogue, &w.settings);
        let water = good(cat, "water");
        let e = object_of(&w, "electrolyser");
        let o = observe(&w, AgentId(0));
        let rest = Action::Rest { minutes: 480 };
        let fed = forecast(&forecast(&o, &Action::Put { good: water, into: Some(e) }, cat, s), &rest, cat, s);
        let rested = forecast(&o, &rest, cat, s);
        let rate = |end: &Observation| colony_core::brain::readable::rate_between(&o, end, cat, s);
        assert_eq!(rate(&fed) > rate(&rested) + 1e-4, worth_it, "oxygen {oxygen}: fed {} vs rested {}", rate(&fed), rate(&rested));
    }
}

#[test]
fn the_forecast_counts_a_fouled_room() {
    let w = build_station_with(1, BrainKind::Random, |cat, sc, _| {
        let waste = cat.good("waste").unwrap();
        cat.goods[waste.index()].fouls = 1.0;
        let comfort = cat.need("comfort").unwrap();
        cat.needs[comfort.index()].fouled = true;
        sc.objects.push(ObjectPlacement { kind: cat.object("toilet").unwrap(), pos: at(1, 3), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
    })
    .world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let comfort = cat.need("comfort").unwrap().index();
    let toilet = object_of(&w, "toilet");
    let mut o = observe(&w, AgentId(0));
    o.needs[cat.need("relief").unwrap().index()] = 0.0;
    let after = |first: Action| forecast(&forecast(&o, &first, cat, s), &Action::Rest { minutes: 480 }, cat, s);
    let floor = after(Action::Relieve { at: None });
    let toilet = after(Action::Relieve { at: Some(toilet) });
    assert!(floor.needs[comfort] < toilet.needs[comfort] - 1e-3, "{} vs {}", floor.needs[comfort], toilet.needs[comfort]);
    assert!(floor.health < toilet.health);
}

#[test]
fn the_forecast_expects_food_in_hand_to_spoil() {
    let w = build_station_with(1, BrainKind::Random, |cat, _, _| {
        let plants = cat.good("plants").unwrap();
        cat.goods[plants.index()].spoils_into = cat.good("waste");
        cat.goods[plants.index()].spoil_per_day = 0.5;
    })
    .world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let (plants, waste) = (good(cat, "plants"), good(cat, "waste"));
    let o = observe(&w, AgentId(0));
    let f = forecast(&o, &Action::Rest { minutes: 1440 / 2 }, cat, s);
    // Half a day at half a share a day, compounding as the world's ticks do: e^-0.25 of the two plants.
    assert!((f.holdings[plants.index()].as_f64() - 2.0 * (-0.25f64).exp()).abs() < 0.01, "{:?}", f.holdings[plants.index()]);
    assert!(f.holdings[waste.index()] > Qty::ZERO);
}
