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
