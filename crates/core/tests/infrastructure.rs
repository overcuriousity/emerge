mod common;
use colony_core::*;
use common::*;
use rand::SeedableRng;

fn rng() -> SimRng {
    SimRng::seed_from_u64(1)
}

fn amounts(cat: &Catalogue, list: &[(&str, f64)]) -> Vec<(GoodId, Qty)> {
    list.iter().map(|(k, q)| (good(cat, k), Qty::from_f64(*q))).collect()
}

fn place(cat: &Catalogue, sc: &mut Scenario, kind: &str, x: u16, y: u16, inputs: &[(&str, f64)]) {
    sc.objects.push(ObjectPlacement { kind: cat.object(kind).unwrap(), pos: at(x, y), owner: None, on: true, inputs: amounts(cat, inputs), outputs: vec![], stored: vec![] });
}

const FED: &[(&str, f64)] = &[("water", 1.0), ("nutrients", 0.5)];
const WELL_FED: &[(&str, f64)] = &[("water", 20.0), ("nutrients", 10.0)];

/// The fixture station with the hydroponics fed and a panel beside it, after letting the caller edit it.
fn station(edit: impl FnOnce(&mut Catalogue, &mut Scenario)) -> World {
    build_station_with(1, BrainKind::Random, |cat, sc, _| {
        let hydro = sc.objects.iter_mut().find(|o| o.kind == cat.object("hydroponics").unwrap()).unwrap();
        hydro.inputs = amounts(cat, FED);
        place(cat, sc, "panel", 7, 1, &[]);
        edit(cat, sc);
    })
    .world
}

fn infra(events: &[InfraEvent], wanted: impl Fn(&InfraEvent) -> bool) -> usize {
    events.iter().filter(|e| wanted(e)).count()
}

/// Ticks every ten minutes up to `to`, collecting the events.
fn tick_to(w: &mut World, to: u64, r: &mut SimRng) -> Vec<InfraEvent> {
    let mut all = Vec::new();
    let mut t = w.last_tick.0;
    while t < to {
        t = (t + 10).min(to);
        all.extend(tick(w, Minutes(t), r));
    }
    all
}

#[test]
fn a_process_turns_inputs_into_outputs_on_time() {
    let mut w = station(|_, _| {});
    let (hydro, plants, water) = (object_of(&w, "hydroponics"), good(&w.catalogue, "plants"), good(&w.catalogue, "water"));
    let mut r = rng();
    tick(&mut w, Minutes(230), &mut r);
    assert_eq!(w.objects[hydro.index()].outputs[plants.index()], Qty::ZERO);
    assert_eq!(w.objects[hydro.index()].inputs[water.index()], Qty::units(1));
    let events = tick(&mut w, Minutes(240), &mut r);
    assert_eq!(w.objects[hydro.index()].outputs[plants.index()], Qty::units(2));
    assert!(w.objects[hydro.index()].inputs.iter().all(|q| *q == Qty::ZERO));
    assert!(events.contains(&InfraEvent::Produced { object: hydro }));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn several_runs_fit_in_one_long_tick() {
    let mut w = station(|_, _| {});
    let (tap, water) = (object_of(&w, "tap"), good(&w.catalogue, "water"));
    tick(&mut w, Minutes(60), &mut rng());
    assert_eq!(w.objects[tap.index()].outputs[water.index()], Qty::units(16));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn a_full_output_buffer_stops_the_machine() {
    let mut w = station(|_, _| {});
    let (tap, water) = (object_of(&w, "tap"), good(&w.catalogue, "water"));
    let events = tick_to(&mut w, 600, &mut rng());
    assert_eq!(w.objects[tap.index()].outputs[water.index()], Qty::units(30));
    assert_eq!(infra(&events, |e| *e == InfraEvent::Stopped { object: tap, why: Stop::OutputFull }), 1);
    assert_eq!(w.check_conservation(), Ok(()));
}

/// Two fed hydroponics drawing 0.5 each on a panel supplying 0.6.
fn overloaded() -> World {
    station(|cat, sc| {
        place(cat, sc, "hydroponics", 4, 3, FED);
        let panel = cat.object("panel").unwrap();
        cat.objects[panel.index()].processes[0].power = -0.6;
    })
}

#[test]
fn demand_above_supply_takes_the_grid_down_and_nothing_is_lost() {
    let mut w = overloaded();
    let mut r = rng();
    let events = tick(&mut w, Minutes(10), &mut r);
    assert_eq!(infra(&events, |e| matches!(e, InfraEvent::GridDown { demand, supply } if (*demand - 1.0).abs() < 1e-9 && (*supply - 0.6).abs() < 1e-9)), 1);
    assert!(!w.grid_up);
    let before = w.objects.clone();
    tick_to(&mut w, 300, &mut r);
    for (a, b) in w.objects.iter().zip(&before) {
        if w.catalogue.objects[a.kind.index()].key == "hydroponics" {
            assert_eq!((a.progress, &a.inputs, a.condition), (0, &b.inputs, 1.0));
        }
    }
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn the_grid_stays_down_until_demand_is_shed() {
    let mut w = overloaded();
    let mut r = rng();
    tick(&mut w, Minutes(10), &mut r);
    let events = tick_to(&mut w, 40, &mut r);
    assert_eq!(infra(&events, |e| *e == InfraEvent::GridUp), 0);
    let h2 = ObjectId(w.objects.len() as u32 - 1);
    w.agents[1].pos = w.objects[h2.index()].pos;
    w.agents[1].room = w.objects[h2.index()].room;
    let off = Action::Operate { switch: Switch::Object(h2), on: false };
    assert!(is_legal(&w, AgentId(1), &off), "anyone standing there may switch");
    let took = start(&mut w, AgentId(1), &off);
    finish(&mut w, AgentId(1), &off, Minutes(40 + took.0), &mut r);
    assert!(!w.objects[h2.index()].on);
    let events = tick(&mut w, Minutes(50), &mut r);
    assert_eq!(infra(&events, |e| *e == InfraEvent::GridUp), 1);
    let hydro = object_of(&w, "hydroponics");
    assert_eq!(w.objects[hydro.index()].progress, 10);
    assert_eq!(w.objects[h2.index()].progress, 0);
}

#[test]
fn a_room_without_power_runs_nothing_and_draws_nothing() {
    // The panel and a second hydroponics stand in room 2; room 1 is cut off.
    let mut w = station(|cat, sc| {
        sc.objects.retain(|o| o.kind != cat.object("panel").unwrap());
        place(cat, sc, "panel", 2, 5, &[]);
        place(cat, sc, "hydroponics", 6, 5, FED);
        let panel = cat.object("panel").unwrap();
        cat.objects[panel.index()].processes[0].power = -0.6;
    });
    let (tap, hydro) = (object_of(&w, "tap"), object_of(&w, "hydroponics"));
    w.station.rooms[1].powered = false;
    let events = tick(&mut w, Minutes(10), &mut rng());
    assert!(events.contains(&InfraEvent::Stopped { object: tap, why: Stop::NoPower }), "{events:?}");
    assert!(events.contains(&InfraEvent::Stopped { object: hydro, why: Stop::NoPower }), "{events:?}");
    assert!(w.grid_up, "only room 2's machine draws: {events:?}");
    w.station.rooms[1].powered = true;
    let events = tick(&mut w, Minutes(20), &mut rng());
    assert!(!w.grid_up, "{events:?}");
}

#[test]
fn supply_scales_with_the_panel_s_condition() {
    let mut w = station(|cat, sc| place(cat, sc, "hydroponics", 4, 3, FED));
    let panel = object_of(&w, "panel");
    w.objects[panel.index()].condition = 0.5;
    let h2 = ObjectId(w.objects.len() as u32 - 1);
    w.objects[h2.index()].on = false;
    tick(&mut w, Minutes(10), &mut rng());
    assert!(w.grid_up);
    w.objects[h2.index()].on = true;
    let events = tick(&mut w, Minutes(20), &mut rng());
    assert_eq!(infra(&events, |e| matches!(e, InfraEvent::GridDown { supply, .. } if (*supply - 0.5).abs() < 1e-9)), 1, "{events:?}");
}

#[test]
fn wear_stops_a_machine_and_repair_restores_it() {
    let mut w = station(|cat, sc| {
        let hydro = cat.object("hydroponics").unwrap();
        cat.objects[hydro.index()].wear_per_day = 1.0;
        sc.objects.iter_mut().find(|o| o.kind == hydro).unwrap().inputs = amounts(cat, WELL_FED);
    });
    let hydro = object_of(&w, "hydroponics");
    let mut r = rng();
    let events = tick_to(&mut w, 1440, &mut r);
    assert_eq!(w.objects[hydro.index()].condition, 0.0);
    let events = [events, tick(&mut w, Minutes(1450), &mut r)].concat();
    assert_eq!(infra(&events, |e| *e == InfraEvent::Stopped { object: hydro, why: Stop::WornOut }), 1);

    let parts = good(&w.catalogue, "parts");
    w.agents[0].holdings[parts.index()] = Qty::units(1);
    w.ledger.add_inflow(parts, Qty::units(1));
    w.agents[0].pos = w.objects[hydro.index()].pos;
    w.agents[0].room = w.objects[hydro.index()].room;
    let fix = Action::Repair { object: hydro };
    assert!(!is_legal(&w, AgentId(1), &fix), "no access and no parts");
    assert!(candidates(&w, AgentId(0)).contains(&fix));
    let took = start(&mut w, AgentId(0), &fix);
    assert_eq!(took, Minutes(60));
    finish(&mut w, AgentId(0), &fix, Minutes(1450 + 60), &mut r);
    assert!((w.objects[hydro.index()].condition - 0.25).abs() < 1e-9);
    assert_eq!(w.agents[0].holdings[parts.index()], Qty::ZERO);
    assert_eq!(w.check_conservation(), Ok(()));
    tick(&mut w, Minutes(1520), &mut r);
    assert!(w.objects[hydro.index()].running);
}

#[test]
fn operate_works_from_the_run_loop_at_a_door() {
    let mut sim = build_station(1, BrainKind::Random);
    for i in 0..4 {
        sim.set_brain(AgentId(i), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(vec![Action::Wait { minutes: 30 }]) }));
    }
    let off = Action::Operate { switch: Switch::Room(RoomId(1)), on: false };
    sim.set_brain(AgentId(0), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(vec![off]) }));
    sim.run_until(Minutes(20), &mut NullSink);
    assert!(!sim.world.station.rooms[1].powered);
    assert_eq!(sim.world.agents[0].pos, at(3, 2), "the nearest door of room 1");
    // Operate is not offered to brains in this stage.
    assert!(!candidates(&sim.world, AgentId(0)).iter().any(|a| matches!(a, Action::Operate { .. })));
}

#[test]
fn the_harness_has_no_infrastructure_events() {
    // Recorded on main before stage 2 changed the run loop.
    for (brain, hash, events) in [(BrainKind::Readable, 0x6fe5_6d43_9f0f_a51c_u64, 82_568), (BrainKind::Random, 0xda74_7c6f_87cc_4bd4, 3_952)] {
        let mut s = build(1, brain);
        let mut h = HashSink::default();
        s.run_until(Minutes(30 * DAY), &mut h);
        assert_eq!((h.hash, h.events), (hash, events));
    }
}

#[test]
fn infrastructure_is_deterministic_with_agents() {
    let run = || {
        let mut sim = build_station(1, BrainKind::Readable);
        let mut v = VecSink::default();
        sim.run_until(Minutes(20 * DAY), &mut v);
        assert_eq!(sim.world.check_conservation(), Ok(()));
        let infra = v.events.iter().filter(|e| matches!(e.kind, EventKind::Infra(_))).count();
        let mut h = HashSink::default();
        for e in &v.events {
            h.event(e);
        }
        (h.hash, infra)
    };
    let (a, b) = (run(), run());
    assert_eq!(a, b);
    assert!(a.1 > 0);
}
