mod common;
use colony_core::*;
use common::*;

fn sim(seed: u64) -> Simulation {
    build(seed, BrainKind::Random)
}

#[test]
fn same_seed_gives_the_same_event_stream() {
    let (mut a, mut b, mut c) = (sim(1), sim(1), sim(2));
    let (mut ha, mut hb, mut hc) = (HashSink::default(), HashSink::default(), HashSink::default());
    a.run_until(Minutes(30 * DAY), &mut ha);
    b.run_until(Minutes(30 * DAY), &mut hb);
    c.run_until(Minutes(30 * DAY), &mut hc);
    assert!(ha.events > 1000);
    assert_eq!((ha.hash, ha.events), (hb.hash, hb.events));
    assert_ne!(ha.hash, hc.hash);
}

#[test]
fn conservation_holds_throughout() {
    let mut s = sim(1);
    for day in 1..=60 {
        s.run_until(Minutes(day * DAY), &mut NullSink);
        assert_eq!(s.world.check_conservation(), Ok(()));
    }
}

#[test]
fn save_and_load_continue_identically() {
    let mut straight = sim(3);
    let mut h1 = HashSink::default();
    straight.run_until(Minutes(20 * DAY), &mut h1);
    straight.run_until(Minutes(40 * DAY), &mut h1);
    let mut first = sim(3);
    let mut h2 = HashSink::default();
    first.run_until(Minutes(20 * DAY), &mut h2);
    let mut resumed = Simulation::load(&first.save()).unwrap();
    resumed.run_until(Minutes(40 * DAY), &mut h2);
    assert_eq!(h1.hash, h2.hash);
    assert!(h1.events > 100);
}

#[test]
fn a_need_nothing_can_satisfy_ends_the_run_cleanly() {
    let mut s = build_with(1, BrainKind::Random, |sc, _| sc.sources.clear());
    let mut v = VecSink::default();
    s.run_until(Minutes(YEAR), &mut v);
    assert_eq!(s.alive(), 0);
    assert_eq!(v.events.iter().filter(|e| matches!(e.kind, EventKind::Died { .. })).count(), 20);
    assert!(v.events.last().unwrap().at < Minutes(60 * DAY));
    let n = v.events.len();
    s.run_until(Minutes(2 * YEAR), &mut v);
    assert_eq!(v.events.len(), n);
}

#[test]
fn bad_choices_from_a_brain_become_a_wait() {
    let w = sim(1).world;
    let c = candidates(&w, AgentId(0));
    let wait = *c.last().unwrap();
    assert_eq!(sanitise(&Choice::Act(c.len() + 7), &c, &w, AgentId(0)), wait);
    assert_eq!(sanitise(&Choice::Plan(vec![]), &c, &w, AgentId(0)), wait);
    let mut w2 = w.clone();
    w2.agents[0].holdings.fill(Qty::ZERO);
    let c2 = candidates(&w2, AgentId(0));
    assert_eq!(sanitise(&Choice::Plan(vec![Action::Craft { recipe: RecipeId(0) }]), &c2, &w2, AgentId(0)), *c2.last().unwrap());
    // A usable choice passes through unchanged.
    assert_eq!(sanitise(&Choice::Act(0), &c, &w, AgentId(0)), c[0]);
    assert_eq!(sanitise(&Choice::Plan(vec![c[3], c[0]]), &c, &w, AgentId(0)), c[3]);
}

#[test]
fn a_brain_that_only_answers_badly_still_lets_time_pass() {
    let mut s = sim(1);
    for i in 0..20 {
        s.set_brain(AgentId(i), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(vec![]) }));
    }
    let mut v = VecSink::default();
    s.run_until(Minutes(DAY), &mut v);
    assert_eq!(s.world.now, Minutes(DAY));
    let started: Vec<_> = v.events.iter().filter_map(|e| if let EventKind::Started(a) = e.kind { Some(a) } else { None }).collect();
    assert!(started.iter().all(|a| matches!(a, Action::Wait { .. })));
    // A 30-minute wait starting at minute 0, 30, ... 1440.
    assert_eq!(started.len(), 20 * 49);
}

#[test]
fn every_action_comes_from_a_logged_decision() {
    let mut s = sim(1);
    let mut v = VecSink::default();
    s.run_until(Minutes(DAY), &mut v);
    assert!(!v.decisions.is_empty());
    assert!(v.decisions.iter().all(|d| !d.candidates.is_empty() && d.observation.needs.len() == 5));
    let started = v.events.iter().filter(|e| matches!(e.kind, EventKind::Started(_))).count();
    assert_eq!(started, v.decisions.len());
}

#[test]
fn observation_is_bounded() {
    let mut s = build_with(1, BrainKind::Random, |sc, _| {
        let src = sc.sources[0].clone();
        for _ in 0..20 {
            sc.sources.push(src.clone());
        }
    });
    assert_eq!(observe(&s.world, AgentId(0)).sources.len(), 8);
    s.run_until(Minutes(DAY), &mut NullSink);
}

#[test]
fn a_plan_is_cut_short_when_a_need_turns_urgent() {
    let long_rest = vec![Action::Rest { minutes: 480 }; 3];
    let mut s = build_with(1, BrainKind::Readable, |_, settings| {
        settings.experiment_base = 0.0;
        settings.experiment_urgency_gain = 0.0;
        settings.urgent_fill = 0.15;
    });
    let mut brain = colony_core::brain::readable::ReadableBrain::new(&s.world.catalogue, &s.world.settings);
    brain.routines.push(colony_core::brain::readable::Routine { actions: long_rest.clone(), mean_rate: 0.0001, runs: 5 });
    brain.last = Some(0);
    s.set_brain(AgentId(0), AnyBrain::Readable(Box::new(brain)));
    let mut v = VecSink::default();
    s.run_until(Minutes(2 * DAY), &mut v);
    let mine: Vec<Action> = v.events.iter().filter(|e| e.agent == AgentId(0)).filter_map(|e| if let EventKind::Started(a) = e.kind { Some(a) } else { None }).collect();
    // Water starts at 0.8 and falls by a third per rest: after two rests it is at 0.13, below 0.15.
    assert_eq!(&mine[..2], &long_rest[..2]);
    assert_ne!(mine[2], Action::Rest { minutes: 480 });
}

#[test]
fn a_brain_that_never_objects_has_its_plan_followed_to_the_end() {
    let long_rest = vec![Action::Rest { minutes: 480 }; 3];
    let mut s = sim(1);
    s.set_brain(AgentId(0), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(long_rest.clone()) }));
    let mut v = VecSink::default();
    s.run_until(Minutes(DAY - 1), &mut v);
    let mine: Vec<Action> = v.events.iter().filter(|e| e.agent == AgentId(0)).filter_map(|e| if let EventKind::Started(a) = e.kind { Some(a) } else { None }).collect();
    assert_eq!(mine, long_rest);
    assert_eq!(v.decisions.iter().filter(|d| d.observation.agent == AgentId(0)).count(), 1);
}

#[test]
fn saving_a_loaded_run_gives_the_same_bytes() {
    let mut s = build(4, BrainKind::Readable);
    s.run_until(Minutes(20 * DAY), &mut NullSink);
    let saved = s.save();
    assert_eq!(Simulation::load(&saved).unwrap().save(), saved);
}

#[test]
fn save_and_load_continue_identically_with_readable_brains() {
    let mut straight = build(5, BrainKind::Readable);
    let mut h1 = HashSink::default();
    straight.run_until(Minutes(50 * DAY), &mut h1);
    let mut first = build(5, BrainKind::Readable);
    let mut h2 = HashSink::default();
    first.run_until(Minutes(25 * DAY), &mut h2);
    let mut resumed = Simulation::load(&first.save()).unwrap();
    resumed.run_until(Minutes(50 * DAY), &mut h2);
    assert_eq!(h1.hash, h2.hash);
}

#[test]
fn a_save_file_that_does_not_fit_together_is_an_error_not_a_panic() {
    let mut s = build(1, BrainKind::Readable);
    s.run_until(Minutes(DAY), &mut NullSink);
    let good: serde_json::Value = serde_json::from_slice(&s.save()).unwrap();
    let broken = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v = good.clone();
        edit(&mut v);
        Simulation::load(&serde_json::to_vec(&v).unwrap())
    };
    assert!(broken(&|_| {}).is_ok());
    assert!(broken(&|v| v["brains"].as_array_mut().unwrap().truncate(3)).is_err());
    assert!(broken(&|v| v["courses"].as_array_mut().unwrap().truncate(3)).is_err());
    assert!(broken(&|v| v["world"]["agents"][0]["holdings"].as_array_mut().unwrap().clear()).is_err());
    assert!(broken(&|v| v["world"]["settings"]["wait_minutes"] = 0.into()).is_err());
    assert!(Simulation::load(b"not json").is_err());
}

#[test]
fn candidates_refer_only_to_sources_the_brain_is_shown() {
    let s = build_with(1, BrainKind::Random, |sc, _| {
        let src = sc.sources[0].clone();
        for _ in 0..20 {
            sc.sources.push(src.clone());
        }
    });
    let shown: Vec<SourceId> = observe(&s.world, AgentId(0)).sources.iter().map(|v| v.id).collect();
    let offered: Vec<SourceId> = candidates(&s.world, AgentId(0)).iter().filter_map(|a| if let Action::Gather { source } = a { Some(*source) } else { None }).collect();
    assert_eq!(shown.len(), 8);
    assert_eq!(offered, shown);
}

#[test]
fn trait_mean_and_consume_limit_come_from_settings() {
    let s = build_with(1, BrainKind::Random, |_, settings| {
        settings.trait_mean = 0.9;
        settings.trait_sd = 0.0;
        settings.consume_max_units = 0.5;
    });
    assert!(s.world.agents.iter().all(|a| a.traits.eq == 0.9 && a.traits.scruples == 0.9));
    let mut w = s.world.clone();
    w.agents[0].needs.fill[0] = 0.0;
    start(&mut w, AgentId(0), &Action::Consume { good: GoodId(0) });
    assert_eq!(w.agents[0].holdings[0], Qty(1500));
}

#[test]
fn search_width_and_survival_level_come_from_settings() {
    let mut s = build(1, BrainKind::Random);
    s.world.settings.search_width_per_depth = 3;
    s.world.settings.search_width_base = 1;
    assert_eq!(colony_core::brain::readable::search_width(100.0, &s.world.settings), 10);
    assert!(s.world.reserve_fill(AgentId(0), NeedId(3)) < 1.0);
    s.world.settings.survival_level = 0;
    assert_eq!(s.world.reserve_fill(AgentId(0), NeedId(3)), 1.0);
}
