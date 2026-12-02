//! Stage 3: agents near each other, whose a thing is, and what they can do to one another.
mod common;
use colony_core::brain::model::settled;
use colony_core::*;
use common::*;

const A0: AgentId = AgentId(0);
const A1: AgentId = AgentId(1);
const A2: AgentId = AgentId(2);

fn amounts(cat: &Catalogue, list: &[(&str, f64)]) -> Vec<(GoodId, Qty)> {
    list.iter().map(|(k, q)| (good(cat, k), Qty::from_f64(*q))).collect()
}

// ---------------------------------------------------------------- Task 2

#[test]
fn those_in_a_room_are_present_by_id() {
    let mut w = build_social(1, BrainKind::Random).world;
    assert_eq!(w.present(RoomId(0)), vec![A0, A1]);
    assert!(w.together(A0, A1));
    assert!(!w.together(A0, A2));
    assert!(!w.together(A0, A0), "nobody is together with itself");
    w.agents[1].alive = false;
    assert_eq!(w.present(RoomId(0)), vec![A0]);
    assert!(!w.together(A0, A1));
}

#[test]
fn using_another_s_thing_is_recorded_not_stopped() {
    let run = |agent: u32, plan: Vec<Action>| {
        let mut sim = social_with_plans(&[(agent, plan)], |_, _, _| {});
        let mut v = VecSink::default();
        sim.run_until(Minutes(45), &mut v);
        assert_eq!(sim.world.check_conservation(), Ok(()));
        events_of(&v, agent)
    };
    let w = build_social(1, BrainKind::Random).world;
    let (shelf, tap) = (object_of(&w, "shelf"), object_of(&w, "tap"));
    let (plants, water) = (good(&w.catalogue, "plants"), good(&w.catalogue, "water"));
    let take = Action::Take { good: plants, from: Some(shelf) };

    let events = run(1, vec![take]);
    let done = events.iter().position(|e| *e == EventKind::Finished(take, Outcome::Got { good: plants, qty: Qty::units(4) })).expect("the take went through");
    assert_eq!(events[done + 1], EventKind::Used { owner: A0, permitted: false });

    assert!(!run(0, vec![take]).iter().any(|e| matches!(e, EventKind::Used { .. })), "one's own thing");
    let gather = Action::GatherFrom { object: tap, good: water };
    let events = run(2, vec![gather]);
    assert!(events.iter().any(|e| matches!(e, EventKind::Finished(a, _) if *a == gather)));
    assert!(!events.iter().any(|e| matches!(e, EventKind::Used { .. })), "a thing nobody owns");
}

#[test]
fn using_an_owned_room_s_floor_is_recorded() {
    let w = build_social(1, BrainKind::Random).world;
    let water = good(&w.catalogue, "water");
    let put = Action::Put { good: water, into: None };
    let mut sim = social_with_plans(&[(1, vec![put])], |_, _, _| {});
    let mut v = VecSink::default();
    sim.run_until(Minutes(5), &mut v);
    let events = events_of(&v, 1);
    let done = events.iter().position(|e| matches!(e, EventKind::Finished(a, _) if *a == put)).unwrap();
    assert!(matches!(events[done + 1], EventKind::Used { owner: A0, .. }), "{events:?}");
}

#[test]
fn switches_are_offered_and_forecast() {
    let sim = build_social_with(1, BrainKind::Random, |cat, sc, _| {
        let hydro = cat.object("hydroponics").unwrap();
        sc.objects.iter_mut().find(|o| o.kind == hydro).unwrap().inputs = amounts(cat, &[("water", 1.0), ("nutrients", 0.5)]);
    });
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let hydro = object_of(w, "hydroponics");
    let plants = good(cat, "plants");
    let off = Action::Operate { switch: Switch::Object(hydro), on: false };
    let c = candidates(w, A2);
    assert!(c.contains(&off));
    assert!(c.contains(&Action::Operate { switch: Switch::Room(RoomId(1)), on: false }));
    let obs = observe(w, A2);
    assert_eq!(options(&obs, cat, s), c);
    for a in &c {
        assert!(colony_core::brain::model::offered(&obs, a, cat, s), "{a:?}");
    }

    let made = |from: &Observation| {
        let after = forecast(from, &Action::Rest { minutes: 480 }, cat, s);
        settled(&after, cat).iter().find(|v| v.id == hydro).unwrap().outputs[plants.index()]
    };
    assert_eq!(made(&obs), Qty::units(2), "left on, it is expected to finish its run");
    assert_eq!(made(&forecast(&obs, &off, cat, s)), Qty::ZERO, "switched off, it is expected to make nothing");
}

#[test]
fn the_forecast_of_a_room_switch_matches_the_world() {
    let off = Action::Operate { switch: Switch::Room(RoomId(1)), on: false };
    let mut sim = social_with_plans(&[(2, vec![off])], |_, _, _| {});
    let hydro = object_of(&sim.world, "hydroponics");
    let before = observe(&sim.world, A2);
    assert!(before.room_powered);
    assert_eq!(before.room_owner, None);
    assert_eq!(observe(&sim.world, A1).room_owner, Some(A0));
    let seen = before.objects.iter().find(|v| v.id == hydro).unwrap();
    assert_eq!((seen.owner, seen.room, seen.powered), (Some(A0), Some(RoomId(1)), true));
    let f = forecast(&before, &off, &sim.world.catalogue, &sim.world.settings);
    assert!(!f.room_powered);
    assert!(!f.objects.iter().find(|v| v.id == hydro).unwrap().powered);

    let mut v = VecSink::default();
    sim.run_until(Minutes(20), &mut v);
    assert!(!sim.world.station.rooms[1].powered);
    assert!(v.events.iter().any(|e| e.kind == EventKind::Infra(InfraEvent::Stopped { object: hydro, why: Stop::NoPower })), "{:?}", v.events);
    let after = observe(&sim.world, A2);
    assert!(!after.room_powered);
    assert!(!after.objects.iter().find(|v| v.id == hydro).unwrap().powered);
}

// ---------------------------------------------------------------- Task 4

const WAIT: Action = Action::Wait { minutes: 30 };

fn run(plans: &[(u32, Vec<Action>)], minutes: u64, edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> (Simulation, VecSink) {
    let mut sim = social_with_plans(plans, edit);
    let mut v = VecSink::default();
    sim.run_until(Minutes(minutes), &mut v);
    assert_eq!(sim.world.check_conservation(), Ok(()));
    (sim, v)
}

fn water(sim: &Simulation, a: u32) -> Qty {
    sim.world.agents[a as usize].holdings[good(&sim.world.catalogue, "water").index()]
}

fn finished(v: &VecSink, a: u32, what: impl Fn(&Action) -> bool) -> Vec<(u64, Outcome)> {
    v.events.iter().filter(|e| e.agent == AgentId(a)).filter_map(|e| match &e.kind { EventKind::Finished(action, outcome) if what(action) => Some((e.at.0, *outcome)), _ => None }).collect()
}

#[test]
fn a_gift_moves_goods_between_people() {
    let w = good(&build_social(1, BrainKind::Random).world.catalogue, "water");
    let give = Action::Give { to: A1, good: w, qty: Qty(1500) };
    let (sim, v) = run(&[(0, vec![give, WAIT])], 10, |_, _, _| {});
    assert_eq!((water(&sim, 0), water(&sim, 1)), (Qty(500), Qty(3500)));
    assert_eq!(finished(&v, 0, |a| *a == give), vec![(1, Outcome::Left { good: w, qty: Qty(1500) })]);
    assert_eq!(sim.world.owned(Place::Hands(A1), w, Some(A1)), Qty(3500), "a gift becomes the receiver's");
    assert!(candidates(&sim.world, A0).contains(&Action::Give { to: A1, good: w, qty: Qty(500) }), "what is held is offered, up to a handful");
    // Not to oneself, not to someone elsewhere, not nothing, not what one does not hold.
    let club = good(&sim.world.catalogue, "club");
    for bad in [Action::Give { to: A0, good: w, qty: Qty(1) }, Action::Give { to: A2, good: w, qty: Qty(1) }, Action::Give { to: A1, good: w, qty: Qty::ZERO }, Action::Give { to: A1, good: club, qty: Qty(1) }, Action::Give { to: AgentId(99), good: w, qty: Qty(1) }, Action::Give { to: A1, good: GoodId(999), qty: Qty(1) }] {
        assert!(!is_legal(&sim.world, A0, &bad), "{bad:?}");
    }
}

#[test]
fn a_gift_to_someone_who_left_fails() {
    let w = good(&build_social(1, BrainKind::Random).world.catalogue, "water");
    let give = Action::Give { to: A1, good: w, qty: Qty::units(1) };
    let (sim, v) = run(&[(0, vec![give, WAIT]), (1, vec![Action::Move { to: at(5, 2) }, WAIT])], 20, |_, _, s| s.give_minutes = 5);
    assert_eq!(finished(&v, 0, |a| *a == give), vec![(5, Outcome::Failed)]);
    assert_eq!((water(&sim, 0), water(&sim, 1)), (Qty::units(2), Qty::units(2)));
}

#[test]
fn a_gift_is_limited_by_what_the_receiver_can_carry() {
    let w = good(&build_social(1, BrainKind::Random).world.catalogue, "water");
    let give = Action::Give { to: A1, good: w, qty: Qty::units(2) };
    // Everyone carries 4 units already.
    let (sim, v) = run(&[(0, vec![give, WAIT])], 10, |_, _, s| s.carry_capacity = 4.5);
    assert_eq!(finished(&v, 0, |a| *a == give), vec![(1, Outcome::Left { good: w, qty: Qty(500) })]);
    assert_eq!((water(&sim, 0), water(&sim, 1)), (Qty(1500), Qty(2500)));
}

fn attack_once(hit_chance: f64, armed: bool) -> (Simulation, VecSink) {
    let mut sim = social_with_plans(&[(0, vec![Action::Attack { target: A1 }, WAIT])], |_, _, s| {
        s.attack_hit_chance = hit_chance;
        s.stress_per_health_lost = 2.0;
    });
    if armed {
        let club = good(&sim.world.catalogue, "club");
        sim.world.create(Place::Hands(A0), club, Qty::units(1), Some(A0));
    }
    let mut v = VecSink::default();
    sim.run_until(Minutes(10), &mut v);
    assert_eq!(sim.world.check_conservation(), Ok(()));
    (sim, v)
}

#[test]
fn an_attack_injures_and_a_weapon_injures_more() {
    let (sim, v) = attack_once(1.0, false);
    let target = &sim.world.agents[1];
    assert!((target.needs.health - 0.85).abs() < 1e-9, "{}", target.needs.health);
    assert_eq!(target.hurt_by, Some(A0));
    assert!((target.needs.stress - 0.3).abs() < 0.01, "{}", target.needs.stress);
    assert_eq!(finished(&v, 0, |a| matches!(a, Action::Attack { .. })), vec![(1, Outcome::Done)]);
    assert!(candidates(&sim.world, A0).contains(&Action::Attack { target: A1 }));
    assert!(!is_legal(&sim.world, A0, &Action::Attack { target: A2 }), "not in the room");
    assert!(!is_legal(&sim.world, A0, &Action::Attack { target: A0 }));

    let (sim, _) = attack_once(1.0, true);
    assert!((sim.world.agents[1].needs.health - 0.70).abs() < 1e-9);
}

#[test]
fn a_miss_changes_nothing() {
    let (sim, v) = attack_once(0.0, false);
    assert_eq!(finished(&v, 0, |a| matches!(a, Action::Attack { .. })), vec![(1, Outcome::Failed)]);
    assert_eq!((sim.world.agents[1].needs.health, sim.world.agents[1].hurt_by), (1.0, None));
    assert!(!v.events.iter().any(|e| matches!(e.kind, EventKind::Finished(_, Outcome::Cut))));
}

#[test]
fn an_attack_wakes_a_sleeper() {
    let bed = object_of(&build_social(1, BrainKind::Random).world, "bed");
    let sleep = Action::RestAt { object: bed, minutes: 480 };
    let mut sim = social_with_plans(&[(0, vec![Action::Wait { minutes: 59 }, Action::Attack { target: A1 }, Action::Wait { minutes: 59 }]), (1, vec![sleep])], |_, sc, s| {
        sc.agent_start[1] = at(2, 3);
        s.attack_hit_chance = 1.0;
        s.wait_minutes = 59;
    });
    let rest = sim.world.catalogue.need("rest").unwrap().index();
    sim.world.agents[1].needs.fill[rest] = 0.2;
    // What an hour in the bed is expected to leave: an hour's rest, and an eighth of the bed's eight hours.
    let mut expected = sim.world.agents[1].needs.clone();
    expected.advance(&sim.world.catalogue, &sim.world.settings, Minutes(60), true);
    let per_hour = sim.world.object_type(bed).need_effects.iter().find(|(n, _)| n.index() == rest).unwrap().1;
    let expected_rest = expected.fill[rest] + per_hour * 480.0 / 60.0 * (60.0 / 480.0);

    let mut v = VecSink::default();
    sim.run_until(Minutes(60), &mut v);
    assert!((sim.world.agents[1].needs.fill[rest] - expected_rest).abs() < 1e-9, "{} vs {expected_rest}", sim.world.agents[1].needs.fill[rest]);
    let mine: Vec<(u64, EventKind)> = v.events.iter().filter(|e| e.agent == A1).map(|e| (e.at.0, e.kind.clone())).collect();
    assert_eq!(mine[0], (0, EventKind::Started(sleep)));
    assert_eq!(mine[1], (60, EventKind::Finished(sleep, Outcome::Cut)));
    assert!(matches!(mine[2], (60, EventKind::Started(_))), "{mine:?}");
    assert_eq!(mine.len(), 3);

    // The bed was freed when the sleep was cut, and the old wake-up at 480 does nothing.
    let mut later = VecSink::default();
    sim.run_until(Minutes(500), &mut later);
    assert!(!later.events.iter().any(|e| e.agent == A1 && e.at == Minutes(480)), "{:?}", later.events.iter().filter(|e| e.agent == A1).collect::<Vec<_>>());
    let starts = v.events.iter().chain(&later.events).filter(|e| e.agent == A1 && matches!(e.kind, EventKind::Started(_))).count();
    let ends = v.events.iter().chain(&later.events).filter(|e| e.agent == A1 && matches!(e.kind, EventKind::Finished(..))).count();
    assert!(starts == ends || starts == ends + 1, "every start but the one under way has its finish");
    assert_eq!(sim.world.check_conservation(), Ok(()));
}

#[test]
fn killed_while_walking() {
    let to = at(7, 5);
    let mut sim = social_with_plans(&[(0, vec![Action::Attack { target: A1 }, WAIT]), (1, vec![Action::Move { to }])], |_, _, s| {
        s.attack_hit_chance = 1.0;
        s.walk_minutes_per_tile = 1.0;
    });
    sim.world.agents[1].needs.health = 0.1;
    let mut v = VecSink::default();
    sim.run_until(Minutes(60), &mut v);
    let mine = events_of(&v, 1);
    assert_eq!(mine, vec![EventKind::Started(Action::Move { to }), EventKind::Finished(Action::Move { to }, Outcome::Cut), EventKind::Died { cause: None, by: Some(A0) }]);
    let w = &sim.world;
    assert!(!w.agents[1].alive);
    let (water, corpse) = (good(&w.catalogue, "water"), good(&w.catalogue, "corpse"));
    assert_eq!((w.floor[0][water.index()], w.floor[0][corpse.index()]), (Qty::units(2), Qty::units(1)), "where it was last: room 0");
    assert_eq!(w.agents[1].holdings[water.index()], Qty::ZERO);
    assert_eq!(w.check_conservation(), Ok(()));
    let events: Vec<Event> = v.events.iter().filter(|e| e.agent == A1).cloned().collect();
    let kinds: Vec<ObjectTypeId> = w.objects.iter().map(|o| o.kind).collect();
    let story = life_history(&events, A1, &w.catalogue, &kinds, Minutes(0), Minutes(100));
    assert!(story.last().unwrap().ends_with("killed by agent 0"), "{story:?}");
}

#[test]
fn killed_at_a_machine_in_a_bed_or_relieving_frees_the_place() {
    // Review focus 2: whatever the victim was doing, one Cut, the place freed, one death.
    let w0 = build_social(1, BrainKind::Random).world;
    let bed = object_of(&w0, "bed");
    for doing in [Action::RestAt { object: bed, minutes: 480 }, Action::Rest { minutes: 480 }, Action::Consume { good: good(&w0.catalogue, "water") }] {
        let mut sim = social_with_plans(&[(0, vec![Action::Attack { target: A1 }, WAIT]), (1, vec![doing])], |_, sc, s| {
            sc.agent_start[1] = at(2, 3);
            s.attack_hit_chance = 1.0;
            s.consume_minutes = 30;
        });
        sim.world.agents[1].needs.health = 0.1;
        let mut v = VecSink::default();
        sim.run_until(Minutes(600), &mut v);
        let mine = events_of(&v, 1);
        assert_eq!(mine.iter().filter(|e| matches!(e, EventKind::Finished(_, Outcome::Cut))).count(), 1, "{doing:?}: {mine:?}");
        assert_eq!(mine.iter().filter(|e| matches!(e, EventKind::Died { .. })).count(), 1);
        assert_eq!(mine.len(), 3, "{mine:?}");
        assert!(sim.world.objects[bed.index()].users.is_empty());
        assert_eq!(sim.world.check_conservation(), Ok(()));
    }
}

#[test]
fn old_event_text_is_unchanged() {
    let died = |by| event_json(&Event { at: Minutes(0), agent: A0, kind: EventKind::Died { cause: None, by } });
    assert_eq!(died(None), r#"{"at":0,"agent":0,"kind":{"Died":{"cause":null}}}"#);
    assert_eq!(died(Some(A1)), r#"{"at":0,"agent":0,"kind":{"Died":{"cause":null,"by":1}}}"#);
    let old: Event = serde_json::from_str(r#"{"at":0,"agent":0,"kind":{"Died":{"cause":null}}}"#).unwrap();
    assert_eq!(old.kind, EventKind::Died { cause: None, by: None });
}

#[test]
fn people_in_view_are_bounded() {
    let w = build_social_with(1, BrainKind::Random, |_, sc, s| {
        sc.agent_start[2] = at(1, 1);
        s.people_seen = 1;
    })
    .world;
    assert_eq!(w.people(A0), vec![A1]);
    assert_eq!(w.people(A1), vec![A2]);
    assert_eq!(w.people(A2), vec![A0], "after the last comes the first");
    assert_eq!(w.people(AgentId(3)), vec![]);
    let all = build_social_with(1, BrainKind::Random, |_, sc, _| sc.agent_start[2] = at(1, 1)).world;
    assert_eq!(all.people(A1), vec![A2, A0]);
    let seen = observe(&all, A1);
    assert_eq!(seen.people.iter().map(|p| p.id).collect::<Vec<_>>(), vec![A2, A0]);
}

#[test]
fn watching_takes_time_and_is_offered() {
    let look = Action::Observe { minutes: 60 };
    let (sim, v) = run(&[(0, vec![look, WAIT])], 70, |_, _, _| {});
    assert_eq!(finished(&v, 0, |a| *a == look), vec![(60, Outcome::Done)]);
    let c = candidates(&sim.world, A2);
    assert!(c.contains(&look) && c.contains(&Action::Observe { minutes: 240 }));
    assert!(!is_legal(&sim.world, A2, &Action::Observe { minutes: 7 }));
    let obs = observe(&sim.world, A2);
    assert_eq!(options(&obs, &sim.world.catalogue, &sim.world.settings), c, "the brain's options mirror the world's, people included");
}
