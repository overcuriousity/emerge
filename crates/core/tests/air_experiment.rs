//! Stage 3, Task 10: the isolated experiment on paying for air. Air cannot be withheld, so do
//! contributions hold up under social pressure alone? Uses the shipped settings and catalogue.
mod common;
use colony_core::*;
use common::*;

const AIR: &str = include_str!("../../../scenarios/air.toml");

fn build_air(seed: u64) -> Simulation {
    let mut settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    // A what-if for reading the result, never the measurement itself: nobody tries things at random.
    if std::env::var("WHAT_IF").is_ok_and(|v| v == "no_experiments") {
        settings.experiment_base = 0.0;
        settings.experiment_urgency_gain = 0.0;
    }
    let catalogue = parse_catalogue(SHIPPED_STATION_CATALOGUE).unwrap();
    let scenario = parse_scenario(AIR, &catalogue).unwrap();
    Simulation::new(settings, catalogue, &scenario, seed, BrainKind::Readable)
}

#[test]
fn the_air_scenario_loads_and_conserves() {
    let mut sim = build_air(1);
    assert_eq!(sim.world.agents.len(), 12);
    assert_eq!(sim.world.in_force.len(), 11);
    for (k, a) in sim.world.agreements.iter().enumerate() {
        assert_eq!((a.status, a.parties.clone(), a.ends), (Status::InForce, vec![AgentId(k as u32 + 1), AgentId(0)], None));
    }
    let electrolyser = object_of(&sim.world, "electrolyser");
    assert_eq!(sim.world.objects[electrolyser.index()].owner, Some(AgentId(0)));
    sim.run_until(Minutes(10 * DAY), &mut NullSink);
    assert_eq!(sim.world.check_conservation(), Ok(()));
}

/// Keeps the events and drops the decisions, which over a year are too many to hold.
#[derive(Default)]
struct Events {
    events: Vec<Event>,
}

impl Sink for Events {
    fn event(&mut self, e: &Event) {
        // What was used and noticed is not counted here.
        if !matches!(e.kind, EventKind::Used { .. } | EventKind::Started(_) | EventKind::Infra(_)) {
            self.events.push(e.clone());
        }
    }
    fn decision(&mut self, _: &DecisionRecord) {}
}

/// One seed of the measurement: per year, what the events and the world show.
fn measure(seed: u64, years: u64) -> String {
    use std::fmt::Write;
    let mut sim = build_air(seed);
    let cat = sim.world.catalogue.clone();
    let oxygen = good(&cat, "oxygen");
    let n = sim.world.agents.len();
    let mut out = String::new();
    // Per agent, over the whole run: terms kept and broken, and the days it broke one.
    let (mut kept_by, mut broke_by) = (vec![0u64; n], vec![0u64; n]);
    let mut broke_days: Vec<Vec<u64>> = vec![Vec::new(); n];
    for year in 0..years {
        let mut v = Events::default();
        let mut lowest = f64::MAX;
        for day in 1..=365 {
            sim.run_until(Minutes((year * 365 + day) * DAY), &mut v);
            lowest = lowest.min(sim.world.air[oxygen.index()].as_f64());
        }
        assert_eq!(sim.world.check_conservation(), Ok(()), "seed {seed}, year {year}");
        let (mut kept, mut broke, mut attacks, mut on_defaulters, mut agreed, mut declined, mut ended) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
        let mut deaths: Vec<(String, u32)> = Vec::new();
        for e in &v.events {
            match &e.kind {
                EventKind::Kept { .. } => {
                    kept += 1;
                    kept_by[e.agent.index()] += 1;
                }
                EventKind::Broke { .. } => {
                    broke += 1;
                    broke_by[e.agent.index()] += 1;
                    broke_days[e.agent.index()].push(e.at.0 / DAY);
                }
                EventKind::Finished(Action::Attack { target }, Outcome::Done) => {
                    attacks += 1;
                    let day = e.at.0 / DAY;
                    if broke_days[target.index()].iter().any(|d| *d <= day && day - *d <= 30) {
                        on_defaulters += 1;
                    }
                }
                EventKind::Agreed { .. } => agreed += 1,
                EventKind::Declined { .. } => declined += 1,
                EventKind::Ended { .. } => ended += 1,
                EventKind::Died { cause, by } => {
                    let name = match (cause, by) {
                        (Some(need), _) => cat.needs[need.index()].key.clone(),
                        (None, Some(_)) => "killed".to_string(),
                        (None, None) => "unknown".to_string(),
                    };
                    match deaths.iter_mut().find(|(k, _)| *k == name) {
                        Some((_, count)) => *count += 1,
                        None => deaths.push((name, 1)),
                    }
                }
                _ => {}
            }
        }
        let share = if kept + broke > 0 { format!("{:.2}", kept as f64 / (kept + broke) as f64) } else { "none due".to_string() };
        writeln!(out, "seed {seed} year {}: alive {} of {n}; contributions kept {kept}, broken {broke}, share kept {share}; lowest oxygen {lowest:.1}; deaths {deaths:?}; attacks {attacks}, of them on someone who broke a term in the 30 days before {on_defaulters}; agreements made {agreed}, declined {declined}, ended {ended}, in force now {}", year + 1, sim.alive(), sim.world.in_force.len()).unwrap();
    }
    // Trust: what the others think of the worst payer against the best, among those who owed.
    let share = |a: usize| if kept_by[a] + broke_by[a] > 0 { Some(kept_by[a] as f64 / (kept_by[a] + broke_by[a]) as f64) } else { None };
    let payers: Vec<usize> = (1..n).filter(|a| share(*a).is_some()).collect();
    let trust_in = |who: usize| {
        let held: Vec<f64> = (0..n)
            .filter(|other| *other != who && sim.world.agents[*other].alive)
            .filter_map(|other| match sim.brain(AgentId(other as u32)) {
                AnyBrain::Readable(b) => Some(b.trust.get(AgentId(who as u32), &sim.world.settings)),
                _ => None,
            })
            .collect();
        if held.is_empty() { f64::NAN } else { held.iter().sum::<f64>() / held.len() as f64 }
    };
    if let (Some(worst), Some(best)) = (payers.iter().copied().min_by(|a, b| share(*a).partial_cmp(&share(*b)).unwrap()), payers.iter().copied().max_by(|a, b| share(*a).partial_cmp(&share(*b)).unwrap())) {
        writeln!(out, "seed {seed}: worst payer agent {worst} (kept {:.2}) is trusted {:.2} by the living; best payer agent {best} (kept {:.2}) is trusted {:.2}", share(worst).unwrap(), trust_in(worst), share(best).unwrap(), trust_in(best)).unwrap();
    }
    out
}

/// A measurement, not a test: run with `cargo test --release --test air_experiment -- --ignored --nocapture`.
/// The rule for judging it was fixed before the run: contributions hold if on at least 4 of 5 seeds
/// the share kept in year 2 is at least 0.5 and nobody died of the air.
#[test]
#[ignore]
fn paying_for_air() {
    let years: u64 = std::env::var("YEARS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
    let outs: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = (1..=5u64).map(|seed| scope.spawn(move || measure(seed, years))).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for out in outs {
        print!("{out}");
    }
}
