mod common;
use colony_core::*;
use common::*;

fn run(seed: u64, brain: BrainKind, days: u64) -> (Simulation, Summary) {
    let mut sim = build_shipped(seed, brain);
    let mut sum = Summary::default();
    sim.run_until(Minutes(days * DAY), &mut sum);
    (sim, sum)
}

#[test]
fn readable_brains_keep_the_colony_alive_for_five_years() {
    for seed in 1..=5 {
        let (sim, sum) = run(seed, BrainKind::Readable, 5 * 365);
        assert!(sim.alive() >= 18, "seed {seed}: {} alive, deaths {:?}", sim.alive(), sum.deaths);
        assert_eq!(sim.world.check_conservation(), Ok(()));
    }
}

#[test]
fn the_brain_matters_readable_beats_random() {
    let (mut alive_r, mut alive_x) = (0, 0);
    for seed in 1..=5 {
        alive_r += run(seed, BrainKind::Readable, 365).0.alive();
        alive_x += run(seed, BrainKind::Random, 365).0.alive();
    }
    assert!(alive_r > alive_x, "readable {alive_r} vs random {alive_x}");
}

#[test]
fn agents_form_routines_and_do_not_just_wait() {
    let (sim, sum) = run(1, BrainKind::Readable, 365);
    let shares = sum.action_shares();
    assert!(shares[4] < 0.5, "waiting {:.2}", shares[4]);
    assert!(shares[0] > 0.0 && shares[2] > 0.0 && shares[3] > 0.0);
    // How the colony's decisions were made, taken together.
    let mut made = colony_core::brain::readable::DecisionCounts::default();
    for agent in &sim.world.agents {
        let AnyBrain::Readable(brain) = sim.brain(agent.id) else { panic!("readable brains expected") };
        made.habit += brain.made.habit;
        made.known += brain.made.known;
        made.searched += brain.made.searched;
        made.experiment += brain.made.experiment;
        made.idle += brain.made.idle;
    }
    let total = (made.habit + made.known + made.searched + made.experiment + made.idle) as f64;
    println!("decisions: {made:?}");
    assert_eq!(total as u64, sum.decisions);
    let remembered = (made.habit + made.known) as f64 / total;
    assert!(remembered > 0.10, "only {:.1}% of decisions reuse a remembered routine: {made:?}", remembered * 100.0);
    assert!(made.experiment as f64 / total < 0.25, "agents act at random too often: {made:?}");
    assert!(near_one(shares.iter().sum()));
    assert!(mean_dissatisfaction(&sim).is_finite());
}

fn near_one(x: f64) -> bool {
    (x - 1.0).abs() < 1e-9
}

/// Takes a few minutes. Run with `cargo test --release -- --ignored`.
#[test]
#[ignore]
fn fifty_years_without_overflow_or_drift() {
    let (sim, sum) = run(1, BrainKind::Readable, 50 * 365);
    assert_eq!(sim.world.now, Minutes(50 * YEAR));
    assert_eq!(sim.world.check_conservation(), Ok(()));
    assert!(sum.events > 1_000_000);
}

#[test]
fn summary_hash_equals_hash_sink() {
    let mut a = build_shipped(1, BrainKind::Readable);
    let mut h = HashSink::default();
    a.run_until(Minutes(30 * DAY), &mut h);
    let (_, sum) = run(1, BrainKind::Readable, 30);
    assert_eq!(sum.hash, h.hash);
    assert_eq!(sum.events, h.events);
}
