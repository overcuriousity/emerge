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
    w.adopt_totals();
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
    // From stage 3 the switch of the room one stands in is offered: here, to switch room 1 back on.
    assert!(candidates(&sim.world, AgentId(0)).iter().any(|a| matches!(a, Action::Operate { switch: Switch::Room(_), .. })));
}

#[test]
fn the_harness_has_no_infrastructure_events() {
    // Recorded on main before stage 2 changed the run loop (random: 0xda74_7c6f_87cc_4bd4, readable:
    // 0x6fe5_6d43_9f0f_a51c). The readable value was recorded again after brain fixes that change what
    // stage 1 brains decide: food needed now is not a reserve (Task 10), and each step of a plan is
    // measured against idling for that step (after the final review).
    // Both were recorded again in stage 3 (Task 12) when a finished consume began to say how much
    // was used up: the same events in the same number, with that one outcome written differently
    // (before: readable 0x095b_818f_62e0_7f62, random 0xda74_7c6f_87cc_4bd4).
    // The readable value was recorded once more in stage 3 when a known routine began to count for
    // what is expected of it now as well as for what it earned before (before: 0xb5b6_9096_fce1_4011, 96,948 events).
    // And once more when the search began to follow at most two steps of one kind further
    // (before: 0xc3f0_641b_b7be_a2d2, 96,910 events).
    for (brain, hash, events) in [(BrainKind::Readable, 0x3637_06e7_8812_665a_u64, 94_534), (BrainKind::Random, 0xee9e_d210_71d9_1527, 3_952)] {
        let mut s = build(1, brain);
        let mut v = VecSink::default();
        s.run_until(Minutes(30 * DAY), &mut v);
        let mut h = HashSink::default();
        for e in &v.events {
            h.event(e);
        }
        assert!(v.events.iter().all(|e| !matches!(e.kind, EventKind::Infra(_) | EventKind::Entered { .. })));
        assert_eq!((h.hash, h.events), (hash, events), "{:#x}", h.hash);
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

// ---------------------------------------------------------------- Task 6: air, relief, waste, decay

fn need(w: &World, key: &str) -> usize {
    w.catalogue.need(key).unwrap().index()
}

fn with_air(oxygen: f64) -> Simulation {
    build_station_with(1, BrainKind::Random, |cat, sc, _| sc.air = amounts(cat, &[("oxygen", oxygen)]))
}

#[test]
fn breathing_uses_up_the_air() {
    let mut w = with_air(10.0).world;
    let oxygen = good(&w.catalogue, "oxygen");
    let out_before = w.ledger.outflow[oxygen.index()];
    tick_to(&mut w, DAY, &mut rng());
    assert_eq!(w.air[oxygen.index()], Qty::units(8));
    assert_eq!(w.ledger.outflow[oxygen.index()].saturating_sub(out_before), Qty::units(2));
    // 8 units against 4 agents x 0.5 a day x 2 days.
    assert!(w.agents.iter().all(|a| (a.needs.fill[need(&w, "air")] - 1.0).abs() < 1e-9));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn everyone_suffers_together_when_the_air_runs_out() {
    let mut sim = with_air(0.0);
    let before: Vec<f64> = sim.world.agents.iter().map(|a| a.needs.health).collect();
    tick(&mut sim.world, Minutes(10), &mut rng());
    let lost: Vec<f64> = sim.world.agents.iter().zip(&before).map(|(a, b)| b - a.needs.health).collect();
    assert!(lost[0] > 0.0 && lost.iter().all(|l| (l - lost[0]).abs() < 1e-12), "{lost:?}");

    let mut sim = with_air(0.0);
    let mut sum = Summary::default();
    sim.run_until(Minutes(30 * DAY), &mut sum);
    let air = sim.world.catalogue.need("air");
    assert_eq!(sim.alive(), 0);
    assert_eq!(sum.deaths.len(), 4);
    assert!(sum.deaths.iter().all(|(_, _, cause)| *cause == air), "{:?}", sum.deaths);
    assert_eq!(sim.world.check_conservation(), Ok(()));
}

#[test]
fn an_electrolyser_feeds_the_air() {
    let mut w = station(|cat, sc| place(cat, sc, "electrolyser", 4, 2, &[("water", 2.0)]));
    let (oxygen, hydrogen) = (good(&w.catalogue, "oxygen"), good(&w.catalogue, "hydrogen"));
    let e = object_of(&w, "electrolyser");
    let air_before = w.air[oxygen.index()];
    tick(&mut w, Minutes(30), &mut rng());
    // Four agents breathe 2 units a day: 0.041 in 30 minutes, rounded down to thousandths.
    assert_eq!(w.air[oxygen.index()], air_before.saturating_add(Qty(500)).saturating_sub(Qty(41)));
    assert_eq!(w.objects[e.index()].outputs[oxygen.index()], Qty::ZERO);
    assert_eq!(w.objects[e.index()].outputs[hydrogen.index()], Qty::units(1));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn eating_and_drinking_build_pressure_and_relief_makes_waste() {
    let mut w = station(|cat, sc| place(cat, sc, "toilet", 1, 2, &[]));
    w.settings.fail_chance_base = 0.0;
    w.settings.fail_chance_min = 0.0;
    let (water, waste) = (good(&w.catalogue, "water"), good(&w.catalogue, "waste"));
    let (n_water, n_relief) = (need(&w, "water"), need(&w, "relief"));
    let mut r = rng();
    w.agents[0].needs.fill[n_water] = 0.0;
    let drink = Action::Consume { good: water };
    let took = start(&mut w, AgentId(0), &drink);
    finish(&mut w, AgentId(0), &drink, took, &mut r);
    // One unit fills water by 0.25, which lowers relief by 0.125 from its start at 0.8.
    assert!((w.agents[0].needs.fill[n_relief] - 0.675).abs() < 1e-9, "{}", w.agents[0].needs.fill[n_relief]);
    let here = Action::Relieve { at: None };
    assert!(candidates(&w, AgentId(0)).contains(&here));
    let took2 = start(&mut w, AgentId(0), &here);
    assert_eq!(took2, Minutes(5));
    finish(&mut w, AgentId(0), &here, Minutes(took.0 + 5), &mut r);
    assert_eq!(w.agents[0].needs.fill[n_relief], 1.0);
    assert_eq!(w.floor(RoomId(0))[waste.index()], Qty(325));
    assert!(!is_legal(&w, AgentId(0), &here), "nothing left to relieve");
    assert_eq!(w.check_conservation(), Ok(()));

    let toilet = object_of(&w, "toilet");
    w.agents[1].needs.fill[n_relief] = 0.4;
    let there = Action::Relieve { at: Some(toilet) };
    assert!(candidates(&w, AgentId(1)).contains(&there));
    w.agents[1].pos = at(1, 2);
    start(&mut w, AgentId(1), &there);
    finish(&mut w, AgentId(1), &there, Minutes(20), &mut r);
    assert_eq!(w.objects[toilet.index()].outputs[waste.index()], Qty(600));
    assert!(w.objects[toilet.index()].users.is_empty());
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn one_toilet_one_user() {
    let mut sim = build_station_with(1, BrainKind::Random, |cat, sc, _| place(cat, sc, "toilet", 1, 3, &[]));
    let toilet = object_of(&sim.world, "toilet");
    let go = Action::Relieve { at: Some(toilet) };
    for i in 0..4 {
        let plan = if i < 2 { vec![go] } else { vec![Action::Wait { minutes: 30 }] };
        sim.set_brain(AgentId(i), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(plan) }));
    }
    let mut v = VecSink::default();
    sim.run_until(Minutes(30), &mut v);
    assert_eq!(v.events.iter().filter(|e| e.kind == EventKind::Started(go)).count(), 1);
    assert_eq!(sim.world.check_conservation(), Ok(()));
}

#[test]
fn food_spoils_into_waste() {
    let mut w = station(|cat, _| {
        let plants = cat.good("plants").unwrap();
        cat.goods[plants.index()].spoils_into = cat.good("waste");
        cat.goods[plants.index()].spoil_per_day = 0.1;
    });
    let (plants, waste) = (good(&w.catalogue, "plants"), good(&w.catalogue, "waste"));
    let shelf = object_of(&w, "shelf");
    let ten = Qty::units(10);
    w.agents[0].holdings[plants.index()] = ten;
    w.objects[shelf.index()].stored[plants.index()] = ten;
    w.floor[2][plants.index()] = ten;
    w.ledger.add_inflow(plants, Qty::units(8 + 5 + 10));
    w.adopt_totals();
    tick(&mut w, Minutes(DAY), &mut rng());
    for slots in [&w.agents[0].holdings, &w.objects[shelf.index()].stored, &w.floor[2]] {
        assert_eq!((slots[plants.index()], slots[waste.index()]), (Qty::units(9), Qty::units(1)));
    }
    assert_eq!(w.check_conservation(), Ok(()));
    // Small amounts spoil too, at the right rate on average.
    let mut w2 = w.clone();
    let mut r = rng();
    let start = w2.agents[1].holdings[plants.index()];
    tick_to(&mut w2, 2 * DAY + 10 * DAY, &mut r);
    let left = w2.agents[1].holdings[plants.index()].as_f64() / start.as_f64();
    // 1440 ticks of 0.1 x 10 / 1440 each: about e^-1 is left.
    assert!((0.33..0.41).contains(&left), "{left}");
    assert_eq!(w2.check_conservation(), Ok(()));
}

#[test]
fn waste_on_the_floor_harms_those_in_the_room_only() {
    let mut w = station(|cat, _| {
        let waste = cat.good("waste").unwrap();
        cat.goods[waste.index()].fouls = 1.0;
        let comfort = cat.need("comfort").unwrap();
        cat.needs[comfort.index()].fouled = true;
    });
    let waste = good(&w.catalogue, "waste");
    w.floor[0][waste.index()] = Qty::units(10);
    w.ledger.add_inflow(waste, Qty::units(10));
    w.adopt_totals();
    w.agents[3].pos = at(5, 5);
    w.agents[3].room = Some(RoomId(2));
    let comfort = need(&w, "comfort");
    tick(&mut w, Minutes(DAY), &mut rng());
    // Foulness 10 x 0.01 a day.
    assert!((w.agents[0].needs.health - 0.9).abs() < 1e-9, "{}", w.agents[0].needs.health);
    assert!((w.agents[0].needs.fill[comfort] - 0.7).abs() < 1e-9);
    assert_eq!(w.agents[3].needs.health, 1.0);
    assert_eq!(w.agents[3].needs.fill[comfort], 0.8);
}

#[test]
fn a_dead_agent_s_goods_and_body_lie_where_it_died() {
    let mut sim = build_station_with(1, BrainKind::Random, |cat, _, _| cat.body = vec![(cat.good("waste").unwrap(), Qty::units(30))]);
    sim.world.agents[0].needs.health = 0.0;
    sim.run_until(Minutes(0), &mut NullSink);
    let w = &sim.world;
    assert!(!w.agents[0].alive);
    let (water, plants, waste) = (good(&w.catalogue, "water"), good(&w.catalogue, "plants"), good(&w.catalogue, "waste"));
    assert!(w.agents[0].holdings.iter().all(|q| *q == Qty::ZERO));
    let floor = w.floor(RoomId(0));
    assert_eq!((floor[water.index()], floor[plants.index()], floor[waste.index()]), (Qty::units(2), Qty::units(2), Qty::units(30)));
    assert_eq!(w.check_conservation(), Ok(()));
    let with_body = format!("body = [{{ good = \"waste\", qty = 30.0 }}]\n{STATION_CATALOGUE}");
    assert_eq!(parse_catalogue(&with_body).unwrap().body, vec![(waste, Qty::units(30))]);
    let unknown = format!("body = [{{ good = \"bodyy\", qty = 30.0 }}]\n{STATION_CATALOGUE}");
    assert!(matches!(parse_catalogue(&unknown), Err(DataError::UnknownKey { file: "catalogue", .. })));
}

// ---------------------------------------------------------------- Task 7: the probe and machine recipes

fn with_probe(hydrogen: f64, edit: impl FnOnce(&mut Catalogue)) -> World {
    station(|cat, sc| {
        place(cat, sc, "mining_probe", 7, 3, &[("hydrogen", hydrogen)]);
        edit(cat);
    })
}

#[test]
fn a_probe_brings_each_raw_good_in_turn() {
    let mut w = with_probe(6.0, |_| {});
    let probe = object_of(&w, "mining_probe");
    let (ice, ore, rare) = (good(&w.catalogue, "ice"), good(&w.catalogue, "ore"), good(&w.catalogue, "rare_earth"));
    let mut r = rng();
    let out = |w: &World| (w.objects[probe.index()].outputs[ice.index()], w.objects[probe.index()].outputs[ore.index()], w.objects[probe.index()].outputs[rare.index()]);
    tick_to(&mut w, 360, &mut r);
    assert_eq!(out(&w), (Qty::units(8), Qty::ZERO, Qty::ZERO));
    tick_to(&mut w, 720, &mut r);
    assert_eq!(out(&w), (Qty::units(8), Qty::units(6), Qty::ZERO));
    tick_to(&mut w, 1080, &mut r);
    assert_eq!(out(&w), (Qty::units(8), Qty::units(6), Qty::units(1)));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn a_probe_can_come_back_damaged_but_never_vanishes() {
    let mut w = with_probe(10.0, |cat| {
        let probe = cat.object("mining_probe").unwrap();
        for p in &mut cat.objects[probe.index()].processes {
            p.damage_chance = 1.0;
            p.damage = 0.3;
        }
    });
    let probe = object_of(&w, "mining_probe");
    let mut r = rng();
    tick_to(&mut w, 360, &mut r);
    assert!((w.objects[probe.index()].condition - 0.7).abs() < 1e-9);
    let events = tick_to(&mut w, 5 * 360 + 10, &mut r);
    assert_eq!(w.objects[probe.index()].condition, 0.0);
    assert!(w.objects.iter().any(|o| o.id == probe));
    assert!(events.contains(&InfraEvent::Stopped { object: probe, why: Stop::WornOut }), "{events:?}");
}

#[test]
fn no_random_number_is_drawn_for_processes_without_risk() {
    let mut w = with_probe(6.0, |_| {});
    let mut r = rng();
    let events = tick_to(&mut w, 2 * DAY, &mut r);
    assert!(events.iter().any(|e| matches!(e, InfraEvent::Produced { .. })));
    assert_eq!(r, rng(), "the generator was drawn from");
}

#[test]
fn a_recipe_tied_to_a_machine_needs_that_machine() {
    let make = |bench: bool| {
        let mut w = build_station_with(1, BrainKind::Random, |cat, sc, _| {
            sc.known_recipes.push(cat.recipe("make_parts").unwrap());
            if bench {
                place(cat, sc, "workbench", 2, 2, &[]);
            }
        })
        .world;
        w.settings.fail_chance_base = 0.0;
        w.settings.fail_chance_min = 0.0;
        let ore = good(&w.catalogue, "ore");
        w.agents[0].holdings[ore.index()] = Qty::units(2);
        w.ledger.add_inflow(ore, Qty::units(2));
        w.adopt_totals();
        w
    };
    let craft = Action::Craft { recipe: make(false).catalogue.recipe("make_parts").unwrap() };
    let w = make(false);
    assert!(!is_legal(&w, AgentId(0), &craft));
    assert!(!candidates(&w, AgentId(0)).contains(&craft));

    let mut w = make(true);
    assert!(candidates(&w, AgentId(0)).contains(&craft));
    assert_eq!(place_of(&w, AgentId(0), &craft), Some(at(2, 2)));
    w.agents[0].pos = at(2, 2);
    let bench = object_of(&w, "workbench");
    let took = start(&mut w, AgentId(0), &craft);
    assert_eq!(w.objects[bench.index()].users, vec![AgentId(0)], "in use while crafting, so it wears");
    finish(&mut w, AgentId(0), &craft, took, &mut rng());
    assert!(w.objects[bench.index()].users.is_empty());
    assert_eq!(w.agents[0].holdings[good(&w.catalogue, "parts").index()], Qty::units(1));
    assert_eq!(w.check_conservation(), Ok(()));

    let mut w = make(true);
    w.grid_up = false;
    assert!(!is_legal(&w, AgentId(0), &craft), "it needs power");
}

// ---------------------------------------------------------------- found by the final review

#[test]
fn resting_does_not_undo_a_death_from_bad_air() {
    let mut sim = with_air(0.0);
    for i in 0..4 {
        sim.set_brain(AgentId(i), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(vec![Action::Rest { minutes: 480 }]) }));
    }
    let mut sum = Summary::default();
    sim.run_until(Minutes(2 * DAY), &mut sum);
    let air = sim.world.catalogue.need("air");
    assert_eq!(sum.deaths.len(), 4, "{:?}", sum.deaths);
    // Twenty health a day without air: dead within the first rest, found dead when it ends.
    assert!(sum.deaths.iter().all(|(_, at, cause)| *cause == air && *at <= Minutes(480)), "{:?}", sum.deaths);
}

#[test]
fn a_blackout_reports_each_stop_once() {
    let mut w = overloaded();
    let events = tick_to(&mut w, 100, &mut rng());
    let hydro = w.catalogue.object("hydroponics").unwrap();
    let stops = infra(&events, |e| matches!(e, InfraEvent::Stopped { object, why: Stop::NoPower } if w.objects[object.index()].kind == hydro));
    assert_eq!(stops, 2, "{events:?}");
}

// ---------------------------------------------------------------- Stage 3, Task 1: goods that leak

/// The fixture station with hydrogen leaking at `per_day`, and ten units in agent 0's hands, in
/// the tap's output buffer and on the floor of room 2.
fn leaking(per_day: f64) -> World {
    let mut w = station(|cat, _| {
        let hydrogen = cat.good("hydrogen").unwrap();
        cat.goods[hydrogen.index()].leak_per_day = per_day;
    });
    let hydrogen = good(&w.catalogue, "hydrogen");
    let tap = object_of(&w, "tap");
    let ten = Qty::units(10);
    w.agents[0].holdings[hydrogen.index()] = ten;
    w.objects[tap.index()].outputs[hydrogen.index()] = ten;
    w.floor[2][hydrogen.index()] = ten;
    w.ledger.add_inflow(hydrogen, Qty::units(30));
    w.adopt_totals();
    w
}

#[test]
fn a_leaking_good_dwindles_wherever_it_is() {
    let mut w = leaking(0.1);
    let hydrogen = good(&w.catalogue, "hydrogen");
    let tap = object_of(&w, "tap");
    tick(&mut w, Minutes(DAY), &mut rng());
    for slots in [&w.agents[0].holdings, &w.objects[tap.index()].outputs, &w.floor[2]] {
        assert_eq!(slots[hydrogen.index()], Qty::units(9));
    }
    assert_eq!(w.ledger.outflow[hydrogen.index()], Qty::units(3), "a leak is a declared loss");
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn a_good_that_does_not_leak_draws_no_random_number() {
    let mut w = leaking(0.0);
    let hydrogen = good(&w.catalogue, "hydrogen");
    let mut r = rng();
    tick_to(&mut w, DAY, &mut r);
    assert_eq!(w.agents[0].holdings[hydrogen.index()], Qty::units(10));
    assert_eq!(r, rng(), "the generator was drawn from");
    // A leaking one does draw, to round small amounts.
    let mut w = leaking(0.1);
    tick_to(&mut w, DAY, &mut r);
    assert_ne!(r, rng());
}

#[test]
fn the_forecast_sees_the_leak() {
    let mut w = leaking(0.1);
    let hydrogen = good(&w.catalogue, "hydrogen");
    let tap = object_of(&w, "tap");
    let before = observe(&w, AgentId(0));
    let f = forecast(&before, &Action::Rest { minutes: 480 }, &w.catalogue, &w.settings);
    let seen = colony_core::brain::model::settled(&f, &w.catalogue);
    tick_to(&mut w, 480, &mut rng());
    let (in_hand, in_tap) = (w.agents[0].holdings[hydrogen.index()].as_f64(), w.objects[tap.index()].outputs[hydrogen.index()].as_f64());
    assert!(in_hand < 9.75 && in_tap < 9.75, "a third of a day at a tenth a day: {in_hand}, {in_tap}");
    assert!((f.holdings[hydrogen.index()].as_f64() - in_hand).abs() < 0.02, "in hand: forecast {:?}, world {in_hand}", f.holdings[hydrogen.index()]);
    let view = seen.iter().find(|v| v.id == tap).unwrap();
    assert!((view.outputs[hydrogen.index()].as_f64() - in_tap).abs() < 0.02, "in the tap: forecast {:?}, world {in_tap}", view.outputs[hydrogen.index()]);
}
