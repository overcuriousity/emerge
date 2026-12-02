//! Stage 3, Task 3: wherever goods are, they are kept per owner.
mod common;
use colony_core::*;
use common::*;

const A0: AgentId = AgentId(0);
const A1: AgentId = AgentId(1);
const A2: AgentId = AgentId(2);
/// A scripted brain starts its plan again when it ends; a long wait at the end keeps it to one go.
const WAIT: Action = Action::Wait { minutes: 30 };

fn ids(w: &World) -> (ObjectId, ObjectId, ObjectId, GoodId, GoodId) {
    (object_of(w, "shelf"), object_of(w, "tap"), object_of(w, "hydroponics"), good(&w.catalogue, "plants"), good(&w.catalogue, "water"))
}

/// Runs the social fixture with the given plans for `minutes`.
fn run(plans: &[(u32, Vec<Action>)], minutes: u64, edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> (Simulation, VecSink) {
    let mut sim = social_with_plans(plans, edit);
    let mut v = VecSink::default();
    sim.run_until(Minutes(minutes), &mut v);
    assert_eq!(sim.world.check_conservation(), Ok(()));
    (sim, v)
}

#[test]
fn everything_has_an_owner_from_the_start() {
    let w = build_social(1, BrainKind::Random).world;
    let (shelf, tap, _, plants, water) = ids(&w);
    assert_eq!(w.owned(Place::Hands(A1), water, Some(A1)), Qty::units(2));
    assert_eq!(w.owned(Place::Stored(shelf), plants, Some(A0)), Qty::units(5));
    assert_eq!(w.owned(Place::Outputs(tap), water, None), Qty::units(10));
    assert!(w.lots.windows(2).all(|p| (p[0].place, p[0].good, p[0].owner) < (p[1].place, p[1].good, p[1].owner)), "sorted, one lot per place, good and owner");
    assert!(w.lots.iter().all(|l| l.qty > Qty::ZERO));
    assert_eq!(w.check_conservation(), Ok(()));
    assert_eq!(w.owned_units(A1), 4.0);
    assert_eq!(w.owned_units(A0), 4.0 + 5.0);
}

#[test]
fn a_total_that_disagrees_with_its_lots_is_reported() {
    let mut w = build_social(1, BrainKind::Random).world;
    let water = good(&w.catalogue, "water");
    w.agents[0].holdings[water.index()] = Qty::units(3);
    w.ledger.add_inflow(water, Qty::units(1));
    let err = w.check_conservation().unwrap_err();
    assert_eq!((err.place, err.good), (Some(Place::Hands(A0)), water));
    // A hand-edited state is made whole again by taking the totals as they are.
    w.adopt_totals();
    assert_eq!(w.check_conservation(), Ok(()));
    assert_eq!(w.owned(Place::Hands(A0), water, Some(A0)), Qty::units(3));
}

#[test]
fn taken_goods_stay_the_owner_s_in_the_taker_s_hands() {
    let (shelf, _, _, plants, _) = ids(&build_social(1, BrainKind::Random).world);
    let (sim, _) = run(&[(1, vec![Action::Take { good: plants, from: Some(shelf) }, WAIT])], 5, |_, _, _| {});
    let w = &sim.world;
    assert_eq!(w.agents[1].holdings[plants.index()], Qty::units(6));
    assert_eq!(w.owned(Place::Hands(A1), plants, Some(A0)), Qty::units(4));
    assert_eq!(w.owned(Place::Hands(A1), plants, Some(A1)), Qty::units(2));
    assert_eq!(w.owned(Place::Stored(shelf), plants, Some(A0)), Qty::units(1));
}

#[test]
fn a_gift_gives_one_s_own_first() {
    // The move a give makes, by the rule for a gift: the giver's own first, which become the receiver's.
    let mut w = build_social(1, BrainKind::Random).world;
    let (shelf, _, _, plants, _) = ids(&w);
    w.shift(Place::Stored(shelf), Place::Hands(A1), plants, Qty::units(4), Some(A1), Some(A1));
    let moved = w.shift(Place::Hands(A1), Place::Hands(A2), plants, Qty::units(3), Some(A1), Some(A2));
    assert_eq!(moved, vec![(Some(A1), Qty::units(2)), (Some(A0), Qty::units(1))]);
    assert_eq!(w.owned(Place::Hands(A2), plants, Some(A2)), Qty::units(2 + 2));
    assert_eq!(w.owned(Place::Hands(A2), plants, Some(A0)), Qty::units(1));
    assert_eq!(w.owned(Place::Hands(A1), plants, Some(A0)), Qty::units(3));
    assert_eq!(w.others_goods(A2, &moved), vec![A0, A1]);
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn what_nobody_owns_becomes_the_taker_s() {
    let (_, tap, _, _, water) = ids(&build_social(1, BrainKind::Random).world);
    let (sim, v) = run(&[(2, vec![Action::GatherFrom { object: tap, good: water }])], 45, |_, _, s| s.fail_chance_base = 0.0);
    let w = &sim.world;
    let held = w.agents[2].holdings[water.index()];
    assert!(held > Qty::units(2));
    assert_eq!(w.owned(Place::Hands(A2), water, Some(A2)), held);
    assert!(!events_of(&v, 2).iter().any(|e| matches!(e, EventKind::Used { .. })));
}

#[test]
fn eating_another_s_goods_is_recorded() {
    let (shelf, _, _, plants, _) = ids(&build_social(1, BrainKind::Random).world);
    let eat = Action::Consume { good: plants };
    let (sim, v) = run(&[(1, vec![Action::Take { good: plants, from: Some(shelf) }, eat, WAIT])], 30, |cat, sc, s| {
        // Hungry enough to eat three plants in one sitting.
        s.consume_max_units = 3.0;
        sc.start_fill = 0.1;
        let (food, plants) = (cat.need("food").unwrap(), cat.good("plants").unwrap());
        cat.goods[plants.index()].effects = vec![(food, 0.2)];
    });
    let w = &sim.world;
    assert_eq!(w.agents[1].holdings[plants.index()], Qty::units(3));
    assert_eq!(w.owned(Place::Hands(A1), plants, Some(A1)), Qty::ZERO, "its own two went first");
    assert_eq!(w.owned(Place::Hands(A1), plants, Some(A0)), Qty::units(3));
    let events = events_of(&v, 1);
    let done = events.iter().position(|e| matches!(e, EventKind::Finished(a, _) if *a == eat)).unwrap();
    assert_eq!(events[done + 1], EventKind::Used { owner: A0, permitted: false });
    // The take before it is recorded once, though both the shelf and the plants are agent 0's.
    let took = events.iter().position(|e| matches!(e, EventKind::Finished(Action::Take { .. }, _))).unwrap();
    assert_eq!(events[took + 1], EventKind::Used { owner: A0, permitted: false });
    assert!(!matches!(events[took + 2], EventKind::Used { .. }));
}

#[test]
fn a_machine_s_product_is_its_owner_s() {
    let (_, tap, hydro, plants, water) = ids(&build_social(1, BrainKind::Random).world);
    // Agent 2 feeds agent 0's hydroponics with its own water; a panel powers it.
    let (sim, _) = run(&[(2, vec![Action::Put { good: water, into: Some(hydro) }])], 300, |cat, sc, _| {
        let nutrients = cat.good("nutrients").unwrap();
        sc.objects.iter_mut().find(|o| o.kind == cat.object("hydroponics").unwrap()).unwrap().inputs = vec![(nutrients, Qty::units(1))];
        sc.objects.push(ObjectPlacement { kind: cat.object("panel").unwrap(), pos: at(7, 1), owner: None, on: true, inputs: vec![], outputs: vec![], stored: vec![] });
    });
    let w = &sim.world;
    assert_eq!(w.objects[hydro.index()].outputs[plants.index()], Qty::units(2));
    assert_eq!(w.owned(Place::Outputs(hydro), plants, Some(A0)), Qty::units(2));
    let made = w.objects[tap.index()].outputs[water.index()];
    assert!(made > Qty::units(10));
    assert_eq!(w.owned(Place::Outputs(tap), water, None), made);
}

#[test]
fn the_dead_own_nothing() {
    let (shelf, _, hydro, plants, _) = ids(&build_social(1, BrainKind::Random).world);
    let mut sim = social_with_plans(&[(1, vec![Action::Take { good: plants, from: Some(shelf) }, WAIT, WAIT])], |_, _, _| {});
    sim.run_until(Minutes(5), &mut NullSink);
    sim.world.agents[0].needs.health = 0.0;
    let mut v = VecSink::default();
    sim.run_until(Minutes(40), &mut v);
    let w = &sim.world;
    assert!(!w.agents[0].alive);
    assert_eq!(w.owned(Place::Stored(shelf), plants, None), Qty::units(1));
    assert_eq!(w.owned(Place::Hands(A1), plants, None), Qty::units(4));
    assert_eq!(w.owned_units(A0), 0.0);
    // Its things belong to nobody now (spec section 11).
    assert_eq!((w.objects[shelf.index()].owner, w.objects[hydro.index()].owner, w.station.rooms[0].owner), (None, None, None));
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn the_forecast_takes_one_s_own_first() {
    let mut w = build_social(1, BrainKind::Random).world;
    let (shelf, _, _, plants, _) = ids(&w);
    // Agent 1 puts its own two plants on agent 0's shelf: of the 7 there, 2 are its own.
    w.shift(Place::Hands(A1), Place::Stored(shelf), plants, Qty::units(2), Some(A1), None);
    let obs = observe(&w, A1);
    let view = |o: &Observation| o.objects.iter().find(|v| v.id == shelf).unwrap().own[plants.index()];
    assert_eq!((view(&obs), obs.own[plants.index()]), (Qty::units(2), Qty::ZERO));
    let after = forecast(&obs, &Action::Take { good: plants, from: Some(shelf) }, &w.catalogue, &w.settings);
    assert_eq!(after.holdings[plants.index()], Qty::units(4));
    assert_eq!((view(&after), after.own[plants.index()]), (Qty::ZERO, Qty::units(2)), "two of the four taken are not its own");
    // And the world agrees.
    let take = Action::Take { good: plants, from: Some(shelf) };
    w.agents[1].pos = w.objects[shelf.index()].pos;
    start(&mut w, A1, &take);
    finish(&mut w, A1, &take, Minutes(1), &mut rand::SeedableRng::seed_from_u64(1));
    let real = observe(&w, A1);
    assert_eq!((view(&real), real.own[plants.index()]), (view(&after), after.own[plants.index()]));
    // What lies on the floor of one's room is shown the same way.
    w.shift(Place::Hands(A1), Place::Floor(RoomId(0)), plants, Qty::units(1), Some(A1), None);
    assert_eq!(observe(&w, A1).floor_own[plants.index()], Qty::units(1));
    assert_eq!(observe(&w, A0).floor_own[plants.index()], Qty::ZERO);
}

#[test]
fn lots_survive_save_and_load() {
    let (shelf, _, _, plants, _) = ids(&build_social(1, BrainKind::Random).world);
    let (sim, _) = run(&[(1, vec![Action::Take { good: plants, from: Some(shelf) }, WAIT])], 5, |_, _, _| {});
    let back = Simulation::load(&sim.save()).unwrap();
    assert_eq!(back.world.lots, sim.world.lots);
    assert_eq!(back.world.check_conservation(), Ok(()));
    // A lot that names a place or an owner that does not exist is refused.
    let mut broken = Simulation::load(&sim.save()).unwrap();
    broken.world.lots[0].owner = Some(AgentId(99));
    assert!(Simulation::load(&broken.save()).is_err());
}

/// Lots draw no random number and change no total: the history of the station fixture is what it
/// was before them, apart from the new records of whose goods were used.
#[test]
fn lots_change_no_history() {
    let mut sim = build_station(1, BrainKind::Readable);
    let mut v = VecSink::default();
    sim.run_until(Minutes(20 * DAY), &mut v);
    let mut h = HashSink::default();
    for e in v.events.iter().filter(|e| !matches!(e.kind, EventKind::Used { .. })) {
        h.event(e);
    }
    assert_eq!((h.hash, h.events), STATION_20_DAYS, "{:#x} {}", h.hash, h.events);
    assert_eq!(sim.world.check_conservation(), Ok(()));
}

/// The frozen station fixture, readable brains, seed 1, 20 days, without `Used` events: taken at
/// the commit before lots were built.
const STATION_20_DAYS: (u64, u64) = (0xac62_5c0b_0ff1_e1c4, 3_406);
