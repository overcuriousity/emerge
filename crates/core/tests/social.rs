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
