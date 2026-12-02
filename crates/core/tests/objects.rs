mod common;
use colony_core::*;
use common::*;

fn world() -> World {
    build_station(1, BrainKind::Random).world
}

#[test]
fn the_station_scenario_builds_and_conserves() {
    let w = world();
    assert_eq!(w.agents.len(), 4);
    assert!(w.agents.iter().all(|a| a.pos == at(1, 1) && a.room == Some(RoomId(0))));
    assert_eq!(w.objects.len(), 4);
    assert_eq!(w.objects[0].room, Some(RoomId(1)));
    assert_eq!(w.station.rooms[0].owner, Some(AgentId(0)));
    assert!(w.grid_up);
    assert_eq!(w.check_conservation(), Ok(()));
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    assert_eq!(w.ledger.inflow[water.index()], Qty::units(4 * 2 + 10));
    assert_eq!(w.ledger.inflow[plants.index()], Qty::units(4 * 2 + 5));
}

#[test]
fn access_follows_ownership() {
    let w = world();
    let (hydro, tap) = (object_of(&w, "hydroponics"), object_of(&w, "tap"));
    assert!(w.has_access(AgentId(0), hydro));
    assert!(!w.has_access(AgentId(1), hydro));
    assert!(w.has_access(AgentId(1), tap));
    assert_eq!(w.object_type(hydro).key, "hydroponics");
}

#[test]
fn goods_in_objects_floor_and_air_count_for_conservation() {
    let water = good(&world().catalogue, "water");
    let three = Qty::units(3);
    let places: [&dyn Fn(&mut World); 3] = [
        &|w| w.floor[2][water.index()] = three,
        &|w| w.air[water.index()] = three,
        &|w| w.objects[2].stored[water.index()] = three,
    ];
    for put in places {
        let mut w = world();
        put(&mut w);
        assert_eq!(w.check_conservation().unwrap_err().good, water);
        w.ledger.add_inflow(water, three);
        w.adopt_totals();
        assert_eq!(w.check_conservation(), Ok(()));
    }
    assert_eq!(world().floor(RoomId(2)).len(), world().catalogue.goods.len());
}

fn scenario_error(text: &str) -> DataError {
    parse_scenario(text, &station_catalogue()).unwrap_err()
}

#[test]
fn an_object_on_a_wall_is_rejected() {
    match scenario_error(&STATION_SCENARIO.replace("pos = { x = 5, y = 1 }", "pos = { x = 0, y = 0 }")) {
        DataError::Invalid { file: "scenario", message, .. } => assert!(message.contains("(0, 0)"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_objects_on_one_tile_are_rejected() {
    let e = scenario_error(&STATION_SCENARIO.replace("pos = { x = 6, y = 1 }", "pos = { x = 5, y = 1 }"));
    assert!(matches!(e, DataError::Invalid { file: "scenario", .. }), "{e:?}");
}

#[test]
fn unknown_object_type_is_named() {
    match scenario_error(&STATION_SCENARIO.replace("kind = \"tap\"", "kind = \"tapp\"")) {
        DataError::UnknownKey { file: "scenario", key, .. } => assert_eq!(key, "tapp"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_bad_start_room_or_owner_is_rejected() {
    for bad in [
        STATION_SCENARIO.replace("agent_start = [{ x = 1, y = 1 }]", "agent_start = [{ x = 3, y = 2 }]"),
        STATION_SCENARIO.replace("[[room]]\nat = { x = 1, y = 1 }", "[[room]]\nat = { x = 0, y = 1 }"),
        STATION_SCENARIO.replace("owner = 0\non = true", "owner = 9\non = true"),
    ] {
        assert!(matches!(scenario_error(&bad), DataError::Invalid { file: "scenario", .. }), "{bad}");
    }
}

#[test]
fn unknown_keys_in_an_object_type_are_named() {
    let bad = STATION_CATALOGUE.replace("outputs = [{ good = \"water\", qty = 1.0 }]", "outputs = [{ good = \"watr\", qty = 1.0 }]");
    match parse_catalogue(&bad) {
        Err(DataError::UnknownKey { file: "catalogue", entry, key }) => {
            assert_eq!(key, "watr");
            assert!(entry.contains("tap"), "{entry}");
        }
        other => panic!("{other:?}"),
    }
    let zero = STATION_CATALOGUE.replace("minutes = 10\n", "minutes = 0\n");
    assert!(matches!(parse_catalogue(&zero), Err(DataError::Invalid { file: "catalogue", .. })));
}

#[test]
fn the_stage_1_harness_still_builds() {
    let w = build(1, BrainKind::Random).world;
    assert!(w.objects.is_empty());
    assert_eq!(w.station, Station::default());
    assert!(w.agents.iter().all(|a| a.room.is_none()));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn a_station_run_saves_and_loads() {
    let mut s = build_station(1, BrainKind::Random);
    s.run_until(Minutes(DAY), &mut NullSink);
    let saved = s.save();
    assert_eq!(Simulation::load(&saved).unwrap().save(), saved);
    let mut v: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    v["world"]["objects"][0]["outputs"].as_array_mut().unwrap().clear();
    assert!(Simulation::load(&serde_json::to_vec(&v).unwrap()).is_err());
}

// ---------------------------------------------------------------- Task 4: using objects

/// The fixture world with luck switched off.
fn calm() -> World {
    let mut w = world();
    w.settings.fail_chance_base = 0.0;
    w.settings.fail_chance_min = 0.0;
    w
}

fn stand_at(w: &mut World, a: u32, object: ObjectId) {
    let p = w.objects[object.index()].pos;
    w.agents[a as usize].pos = p;
    w.agents[a as usize].room = w.station.room_at(p);
}

/// Starts and finishes an action at once, as the run loop would after the walk.
fn act(w: &mut World, a: u32, action: Action) -> Outcome {
    assert!(is_legal(w, AgentId(a), &action), "{action:?} not legal");
    let took = start(w, AgentId(a), &action);
    let end = Minutes(w.now.0 + took.0);
    let out = finish(w, AgentId(a), &action, end, &mut rng());
    w.now = end;
    out
}

fn rng() -> SimRng {
    use rand::SeedableRng;
    SimRng::seed_from_u64(1)
}

#[test]
fn gather_from_moves_goods_from_the_output_buffer() {
    let mut w = calm();
    let (tap, water) = (object_of(&w, "tap"), good(&w.catalogue, "water"));
    assert_eq!(place_of(&w, AgentId(1), &Action::GatherFrom { object: tap, good: water }), Some(at(5, 1)));
    stand_at(&mut w, 1, tap);
    let out = act(&mut w, 1, Action::GatherFrom { object: tap, good: water });
    assert_eq!(out, Outcome::Got { good: water, qty: Qty::units(4) });
    assert_eq!(w.objects[tap.index()].outputs[water.index()], Qty::units(6));
    assert_eq!(w.agents[1].holdings[water.index()], Qty::units(6));
    assert!(w.agents[1].skills.gather > 0.0);
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn gather_from_happens_after_the_walk() {
    let mut sim = build_station(1, BrainKind::Random);
    let (tap, water) = (object_of(&sim.world, "tap"), good(&sim.world.catalogue, "water"));
    for i in 0..4 {
        sim.set_brain(AgentId(i), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(vec![Action::Wait { minutes: 30 }]) }));
    }
    sim.set_brain(AgentId(1), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(vec![Action::GatherFrom { object: tap, good: water }]) }));
    let mut v = VecSink::default();
    sim.run_until(Minutes(20), &mut v);
    let mine: Vec<&EventKind> = v.events.iter().filter(|e| e.agent == AgentId(1)).map(|e| &e.kind).collect();
    assert!(matches!(mine[0], EventKind::Started(Action::Move { .. })), "{mine:?}");
    assert!(mine.contains(&&EventKind::Started(Action::GatherFrom { object: tap, good: water })), "{mine:?}");
    assert_eq!(sim.world.agents[1].pos, at(5, 1));
}

#[test]
fn put_into_a_hopper_and_into_storage() {
    let mut w = calm();
    let (hydro, shelf) = (object_of(&w, "hydroponics"), object_of(&w, "shelf"));
    let (water, plants, meal) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"), good(&w.catalogue, "meal"));
    stand_at(&mut w, 0, hydro);
    act(&mut w, 0, Action::Put { good: water, into: Some(hydro) });
    assert_eq!(w.objects[hydro.index()].inputs[water.index()], Qty::units(2));
    assert_eq!(w.agents[0].holdings[water.index()], Qty::ZERO);
    w.agents[0].holdings[meal.index()] = Qty::units(1);
    w.ledger.add_inflow(meal, Qty::units(1));
    w.adopt_totals();
    assert!(!is_legal(&w, AgentId(0), &Action::Put { good: meal, into: Some(hydro) }));
    stand_at(&mut w, 0, shelf);
    act(&mut w, 0, Action::Put { good: plants, into: Some(shelf) });
    assert_eq!(w.objects[shelf.index()].stored[plants.index()], Qty::units(7));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn put_respects_caps() {
    let mut w = calm();
    let (hydro, water) = (object_of(&w, "hydroponics"), good(&w.catalogue, "water"));
    w.catalogue.objects[w.objects[hydro.index()].kind.index()].input_cap = Qty::units(1);
    w.objects[hydro.index()].inputs[water.index()] = Qty(800);
    w.ledger.add_inflow(water, Qty(800));
    w.adopt_totals();
    stand_at(&mut w, 0, hydro);
    act(&mut w, 0, Action::Put { good: water, into: Some(hydro) });
    assert_eq!(w.objects[hydro.index()].inputs[water.index()], Qty::units(1));
    assert_eq!(w.agents[0].holdings[water.index()], Qty(1800));
    assert!(!is_legal(&w, AgentId(0), &Action::Put { good: water, into: Some(hydro) }), "full");
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn take_from_storage_and_floor() {
    let mut w = calm();
    let (shelf, water, plants) = (object_of(&w, "shelf"), good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    stand_at(&mut w, 2, shelf);
    act(&mut w, 2, Action::Take { good: plants, from: Some(shelf) });
    assert_eq!(w.agents[2].holdings[plants.index()], Qty::units(6));
    assert_eq!(w.objects[shelf.index()].stored[plants.index()], Qty::units(1));
    assert_eq!(w.check_conservation(), Ok(()));
    assert!(!is_legal(&w, AgentId(2), &Action::Take { good: water, from: None }), "nothing on the floor yet");
    act(&mut w, 2, Action::Put { good: water, into: None });
    assert_eq!(w.floor(RoomId(2))[water.index()], Qty::units(2));
    assert_eq!(w.check_conservation(), Ok(()));
    act(&mut w, 2, Action::Take { good: water, from: None });
    assert_eq!(w.agents[2].holdings[water.index()], Qty::units(2));
    assert_eq!(w.floor(RoomId(2))[water.index()], Qty::ZERO);
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn anyone_present_can_use_an_owned_object() {
    // Spec section 5: the engine records ownership but does not protect it.
    let mut w = calm();
    let (hydro, shelf) = (object_of(&w, "hydroponics"), object_of(&w, "shelf"));
    let (water, plants) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"));
    w.objects[shelf.index()].owner = Some(AgentId(0));
    assert!(!w.has_access(AgentId(1), hydro), "ownership is still recorded");
    let c = candidates(&w, AgentId(1));
    assert!(c.contains(&Action::Put { good: water, into: Some(hydro) }), "{c:?}");
    assert!(c.contains(&Action::Take { good: plants, from: Some(shelf) }));
    assert!(w.visible_objects(AgentId(1)).contains(&hydro));
    // The candidates are open, the floor ones included, and end with the wait.
    assert!(c.contains(&Action::Put { good: water, into: None }));
    assert!(matches!(c.last(), Some(Action::Wait { .. })));
    assert!(c.iter().all(|a| is_legal(&w, AgentId(1), a)));
    stand_at(&mut w, 1, shelf);
    act(&mut w, 1, Action::Take { good: plants, from: Some(shelf) });
    assert_eq!(w.agents[1].holdings[plants.index()], Qty::units(6));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn a_bed_takes_one_sleeper() {
    let mut sim = build_station(1, BrainKind::Random);
    let bed = object_of(&sim.world, "bed");
    let sleep = Action::RestAt { object: bed, minutes: 480 };
    for i in 0..4 {
        let plan = if i < 2 { vec![sleep] } else { vec![Action::Wait { minutes: 30 }] };
        sim.set_brain(AgentId(i), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(plan) }));
    }
    let mut v = VecSink::default();
    sim.run_until(Minutes(400), &mut v);
    let started: Vec<AgentId> = v.events.iter().filter(|e| e.kind == EventKind::Started(sleep)).map(|e| e.agent).collect();
    assert_eq!(started.len(), 1, "{started:?}");
    assert_eq!(sim.world.objects[bed.index()].users, started);
    // Leaving the bed frees it.
    let mut w = calm();
    stand_at(&mut w, 3, bed);
    let took = start(&mut w, AgentId(3), &sleep);
    assert_eq!(w.objects[bed.index()].users, vec![AgentId(3)]);
    assert!(!is_legal(&w, AgentId(2), &sleep));
    finish(&mut w, AgentId(3), &sleep, took, &mut rng());
    assert!(w.objects[bed.index()].users.is_empty());
}

#[test]
fn resting_in_a_bed_beats_the_floor() {
    let mut w = calm();
    let bed = object_of(&w, "bed");
    let rest = w.catalogue.need("rest").unwrap().index();
    w.settings.rest_options_minutes = vec![60];
    stand_at(&mut w, 0, bed);
    stand_at(&mut w, 1, bed);
    w.agents[0].needs.fill[rest] = 0.2;
    w.agents[1].needs.fill[rest] = 0.2;
    act(&mut w, 0, Action::RestAt { object: bed, minutes: 60 });
    w.now = Minutes(0);
    act(&mut w, 1, Action::Rest { minutes: 60 });
    let (in_bed, on_floor) = (w.agents[0].needs.fill[rest], w.agents[1].needs.fill[rest]);
    assert!((in_bed - on_floor - 0.25).abs() < 1e-9, "{in_bed} vs {on_floor}");
}

#[test]
fn awareness_is_bounded_and_nearest_first() {
    let sim = build_station_with(1, BrainKind::Random, |cat, sc, _| {
        let tap = cat.object("tap").unwrap();
        let mut proto = sc.objects.iter().find(|o| o.kind == tap).unwrap().clone();
        sc.objects.clear();
        // Path lengths from (1,1): 10, 2, 7, 8, 10. By straight line (1,5) would be second.
        for (x, y) in [(1, 5), (1, 3), (6, 1), (7, 3), (7, 5)] {
            proto.pos = at(x, y);
            sc.objects.push(proto.clone());
        }
    });
    let seen: Vec<Pos> = sim.world.visible_objects(AgentId(0)).iter().map(|o| sim.world.objects[o.index()].pos).collect();
    assert_eq!(seen, vec![at(1, 3), at(6, 1)]);
}

#[test]
fn a_worn_out_object_cannot_be_used() {
    let mut w = calm();
    let (tap, hydro, bed) = (object_of(&w, "tap"), object_of(&w, "hydroponics"), object_of(&w, "bed"));
    let water = good(&w.catalogue, "water");
    for o in [tap, hydro, bed] {
        w.objects[o.index()].condition = 0.0;
    }
    stand_at(&mut w, 0, tap);
    assert!(!is_legal(&w, AgentId(0), &Action::GatherFrom { object: tap, good: water }));
    stand_at(&mut w, 0, hydro);
    assert!(!is_legal(&w, AgentId(0), &Action::Put { good: water, into: Some(hydro) }));
    stand_at(&mut w, 0, bed);
    assert!(!is_legal(&w, AgentId(0), &Action::RestAt { object: bed, minutes: 480 }));
}

#[test]
fn a_scenario_can_name_the_catalogue_it_needs() {
    let named = format!("catalogue = \"data/station-catalogue.toml\"\n{STATION_SCENARIO}");
    assert_eq!(scenario_catalogue(&named), Some("data/station-catalogue.toml".to_string()));
    assert_eq!(scenario_catalogue(STATION_SCENARIO), None);
    assert!(parse_scenario(&named, &station_catalogue()).is_ok());
}
