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
