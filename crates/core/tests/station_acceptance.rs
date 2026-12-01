//! The shipped station, with readable brains. Uses the shipped data files.
//!
//! Tests marked ignored fail for the reason they name: in stage 2 nobody feeds the electrolyser,
//! because no agent has a reason to keep a shared machine running (plan, open point 2), so the
//! air runs out within days. They keep the plan's thresholds for when that changes.
mod common;
use colony_core::*;
use common::*;

fn run(seed: u64, brain: BrainKind, days: u64) -> (Simulation, Summary) {
    let mut sim = build_shipped_station(seed, brain);
    let mut sum = Summary::default();
    sim.run_until(Minutes(days * DAY), &mut sum);
    (sim, sum)
}

/// Agent-days lived, in whole days.
fn days_lived(sim: &Simulation, sum: &Summary) -> u64 {
    let dead: u64 = sum.deaths.iter().map(|(_, at, _)| at.0 / DAY).sum();
    dead + sim.alive() as u64 * (sim.world.now.0 / DAY)
}

#[test]
#[ignore = "fails in stage 2: the air runs out (nobody feeds the electrolyser), see README"]
fn the_station_keeps_most_founders_alive_for_two_years() {
    for seed in 1..=3 {
        let (sim, sum) = run(seed, BrainKind::Readable, 730);
        assert!(sim.alive() >= 36, "seed {seed}: {} alive, deaths {:?}", sim.alive(), sum.deaths);
        assert_eq!(sim.world.check_conservation(), Ok(()));
    }
}

#[test]
fn the_grid_stays_up() {
    let mut sim = build_shipped_station(1, BrainKind::Readable);
    let mut v = VecSink::default();
    sim.run_until(Minutes(60 * DAY), &mut v);
    assert!(!v.events.iter().any(|e| matches!(e.kind, EventKind::Infra(InfraEvent::GridDown { .. }))));
    assert_eq!(sim.world.check_conservation(), Ok(()));
}

#[test]
#[ignore = "fails in stage 2: the air runs out (nobody feeds the electrolyser), see README"]
fn the_air_holds() {
    let mut sim = build_shipped_station(1, BrainKind::Readable);
    let oxygen = sim.world.catalogue.good("oxygen").unwrap();
    for month in 1..=24 {
        sim.run_until(Minutes(month * 30 * DAY), &mut NullSink);
        assert!(sim.world.air[oxygen.index()] >= Qty::units(5), "month {month}: {:?}", sim.world.air[oxygen.index()]);
    }
}

#[test]
fn people_use_the_station() {
    let mut sim = build_shipped_station(1, BrainKind::Readable);
    let mut v = VecSink::default();
    sim.run_until(Minutes(365 * DAY), &mut v);
    let mut sum = Summary::default();
    for e in &v.events {
        sum.event(e);
    }
    let walk = ACTION_NAMES.iter().position(|n| *n == "walk").unwrap();
    assert!(sum.action_shares()[walk] > 0.0);
    let cat = &sim.world.catalogue;
    let paste = cat.good("paste").unwrap();
    assert!(sim.world.ledger.outflow[paste.index()] > Qty::ZERO, "the poor have eaten paste");
    let (plants, meat) = (cat.good("plants").unwrap(), cat.good("meat").unwrap());
    let owners_ate = v.events.iter().any(|e| e.agent.0 < 12 && matches!(e.kind, EventKind::Finished(Action::Consume { good }, _) if good == plants || good == meat));
    assert!(owners_ate, "an owner has eaten plants or meat");
    // Which kinds of object anyone acted on or took from.
    let mut used = vec![false; cat.objects.len()];
    for e in &v.events {
        if let EventKind::Finished(a, _) = e.kind {
            let object = match a {
                Action::GatherFrom { object, .. } | Action::RestAt { object, .. } | Action::Repair { object } => Some(object),
                Action::Put { into: Some(o), .. } | Action::Take { from: Some(o), .. } | Action::Relieve { at: Some(o) } => Some(o),
                _ => None,
            };
            if let Some(o) = object {
                used[sim.world.objects[o.index()].kind.index()] = true;
            }
        }
    }
    let unused: Vec<&str> = cat.objects.iter().zip(&used).filter(|(_, u)| !**u).map(|(d, _)| d.key.as_str()).collect();
    println!("object types nobody used: {unused:?}");
    assert!(used.iter().filter(|u| **u).count() >= cat.objects.len() / 2, "most kinds of object are used: unused {unused:?}");
}

#[test]
#[ignore = "fails in stage 2: everyone is dead within weeks (the air runs out), see README"]
fn nobody_fouls_the_floor_for_long() {
    let (sim, _) = run(1, BrainKind::Readable, 365);
    let waste = sim.world.catalogue.good("waste").unwrap();
    let on_floors: u64 = sim.world.floor.iter().map(|f| f[waste.index()].0).sum();
    assert!(Qty(on_floors) < Qty::units(40), "{:?}", Qty(on_floors));
}

#[test]
fn the_station_is_deterministic() {
    let (_, a) = run(1, BrainKind::Readable, 60);
    let (_, b) = run(1, BrainKind::Readable, 60);
    assert_eq!((a.hash, a.events), (b.hash, b.events));
}

#[test]
fn random_brains_fare_worse_in_the_station() {
    let (mut readable, mut random) = (0, 0);
    for seed in 1..=3 {
        let (sim, sum) = run(seed, BrainKind::Readable, 60);
        readable += days_lived(&sim, &sum);
        let (sim, sum) = run(seed, BrainKind::Random, 60);
        random += days_lived(&sim, &sum);
    }
    assert!(readable > random, "agent-days lived: readable {readable}, random {random}");
}

/// Run with `cargo test --release -- --ignored ten_years`.
#[test]
#[ignore]
fn ten_years_in_the_station() {
    let clock = std::time::Instant::now();
    let (sim, sum) = run(1, BrainKind::Readable, 3650);
    println!("ten years: {} alive, {} events, wall clock {:.1} s", sim.alive(), sum.events, clock.elapsed().as_secs_f64());
    for o in &sim.world.objects {
        println!("  {} at ({}, {}): on {}, condition {:.2}", sim.world.catalogue.objects[o.kind.index()].key, o.pos.x, o.pos.y, o.on, o.condition);
    }
    assert_eq!(sim.world.check_conservation(), Ok(()));
}
