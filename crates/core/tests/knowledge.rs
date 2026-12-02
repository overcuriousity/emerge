//! Stage 3, Task 5: what agents notice, tell each other, and feel about the people around them.
mod common;
use colony_core::*;
use common::*;
use rand::SeedableRng;

const A0: AgentId = AgentId(0);
const A1: AgentId = AgentId(1);
const A2: AgentId = AgentId(2);
const A3: AgentId = AgentId(3);
const WAIT: Action = Action::Wait { minutes: 30 };

fn run(plans: &[(u32, Vec<Action>)], minutes: u64, edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> Simulation {
    let mut sim = social_with_plans(plans, edit);
    sim.run_until(Minutes(minutes), &mut NullSink);
    assert_eq!(sim.world.check_conservation(), Ok(()));
    sim
}

fn take_plants(w: &World) -> Action {
    Action::Take { good: good(&w.catalogue, "plants"), from: Some(object_of(w, "shelf")) }
}

/// The facts an agent holds about a finished action of this kind.
fn facts_about(w: &World, a: AgentId, kind: ActionKind) -> Vec<Fact> {
    w.agents[a.index()].knowledge.iter().filter(|f| matches!(&f.what, What::Did { action, .. } if action.kind() == kind)).cloned().collect()
}

#[test]
fn the_owner_present_knows_for_certain() {
    let take = take_plants(&build_social(1, BrainKind::Random).world);
    let sim = run(&[(1, vec![take, WAIT])], 5, |_, _, _| {});
    let known = facts_about(&sim.world, A0, ActionKind::Take);
    assert_eq!(known.len(), 1);
    let plants = good(&sim.world.catalogue, "plants");
    assert_eq!(known[0].what, What::Did { actor: A1, action: take, outcome: Outcome::Got { good: plants, qty: Qty::units(4) }, owner: Some(A0) });
    assert_eq!((known[0].source, known[0].detail), (FactSource::Own, true));
    assert!(sim.world.agents[1].knowledge.is_empty(), "the actor stores nothing");

    // Told for certain, the owner costs no random number.
    let mut w = build_social(1, BrainKind::Random).world;
    let mut rng = SimRng::seed_from_u64(7);
    let what = What::Did { actor: A1, action: take, outcome: Outcome::Done, owner: Some(A0) };
    let id = notice(&mut w, RoomId(0), A1, None, what, Minutes(3), &mut rng);
    assert_eq!(rng, SimRng::seed_from_u64(7), "the generator was drawn from");
    assert_eq!((w.agents[0].knowledge[0].id, w.agents[0].knowledge[0].at), (id, Minutes(3)));
    assert_ne!(notice(&mut w, RoomId(0), A1, None, What::Did { actor: A1, action: WAIT, outcome: Outcome::Done, owner: None }, Minutes(4), &mut rng), id);
}

#[test]
fn a_bystander_notices_by_chance_and_in_little_detail() {
    let take = take_plants(&build_social(1, BrainKind::Random).world);
    let with_chance = |chance: f64| {
        run(&[(1, vec![take, WAIT])], 5, |_, sc, s| {
            sc.agent_start[2] = at(1, 1);
            s.notice_chance_idle = chance;
        })
    };
    let sim = with_chance(1.0);
    let seen = facts_about(&sim.world, A2, ActionKind::Take);
    assert_eq!(seen.len(), 1);
    assert_eq!((seen[0].source, seen[0].detail), (FactSource::Saw, false));
    assert_eq!(seen[0].what, What::Did { actor: A1, action: take, outcome: Outcome::Done, owner: Some(A0) }, "the quantity is not seen");
    assert!(facts_about(&with_chance(0.0).world, A2, ActionKind::Take).is_empty());
}

#[test]
fn an_observer_sees_it_all() {
    let take = take_plants(&build_social(1, BrainKind::Random).world);
    let sim = run(&[(1, vec![WAIT, take, WAIT]), (2, vec![Action::Observe { minutes: 60 }])], 40, |_, sc, s| {
        sc.agent_start[2] = at(1, 1);
        s.notice_chance_observing = 1.0;
    });
    let seen = facts_about(&sim.world, A2, ActionKind::Take);
    assert_eq!(seen.len(), 1);
    assert!(seen[0].detail);
    assert!(matches!(seen[0].what, What::Did { outcome: Outcome::Got { qty, .. }, .. } if qty == Qty::units(4)));
}

#[test]
fn an_absent_owner_learns_nothing() {
    let take = take_plants(&build_social(1, BrainKind::Random).world);
    let sim = run(&[(0, vec![Action::Move { to: at(5, 2) }, WAIT]), (1, vec![WAIT, take, WAIT])], 40, |_, _, s| {
        s.notice_chance_idle = 0.0;
        s.notice_chance_busy = 0.0;
    });
    assert!(sim.world.agents[0].knowledge.is_empty());
}

#[test]
fn a_private_act_is_noticed_passively_too() {
    let drink = Action::Consume { good: good(&build_social(1, BrainKind::Random).world.catalogue, "water") };
    let sim = run(&[(3, vec![drink, WAIT])], 10, |_, _, s| s.notice_chance_idle = 1.0);
    let seen = facts_about(&sim.world, A2, ActionKind::Consume);
    assert_eq!(seen.len(), 1);
    assert_eq!((seen[0].source, seen[0].detail), (FactSource::Saw, false));
    assert!(matches!(seen[0].what, What::Did { actor: A3, owner: None, .. }));
}

/// Agent 0 holds one fact (agent 1 took its plants) and tells it.
fn telling(listener_leaves: bool, edit: impl FnOnce(&mut Settings)) -> (Simulation, FactId) {
    let take = take_plants(&build_social(1, BrainKind::Random).world);
    let mut sim = social_with_plans(&[(1, vec![take, WAIT])], |cat, _, s| {
        s.notice_chance_idle = 0.0;
        // So that the gain from a talk is seen exactly.
        let belonging = cat.need("belonging").unwrap();
        cat.needs[belonging.index()].drain_per_day = 0.0;
        edit(s);
    });
    sim.run_until(Minutes(3), &mut NullSink);
    let fact = sim.world.agents[0].knowledge[0].id;
    let tell = Action::Talk { to: A1, fact };
    scripted(&mut sim, 0, vec![tell, WAIT, WAIT, WAIT]);
    scripted(&mut sim, 1, if listener_leaves { vec![Action::Move { to: at(5, 2) }, WAIT, WAIT, WAIT] } else { vec![WAIT] });
    (sim, fact)
}

#[test]
fn telling_passes_a_fact_on_once() {
    let (mut sim, fact) = telling(false, |_| {});
    let original = sim.world.agents[0].knowledge[0].clone();
    assert!(candidates(&sim.world, A0).contains(&Action::Talk { to: A1, fact }));
    assert!(!is_legal(&sim.world, A0, &Action::Talk { to: A1, fact: FactId(999) }), "a fact the speaker does not hold");
    assert!(!is_legal(&sim.world, A1, &Action::Talk { to: A0, fact }));
    sim.run_until(Minutes(60), &mut NullSink);
    let heard: Vec<&Fact> = sim.world.agents[1].knowledge.iter().filter(|f| f.id == fact).collect();
    assert_eq!(heard.len(), 1);
    assert_eq!((heard[0].source, heard[0].at, &heard[0].what), (FactSource::Told(A0), original.at, &original.what));
    // Told again (the scripted plan repeats), nothing is added; and what was told is not offered back.
    scripted(&mut sim, 0, vec![Action::Talk { to: A1, fact }, WAIT]);
    sim.run_until(Minutes(200), &mut NullSink);
    assert_eq!(sim.world.agents[1].knowledge.iter().filter(|f| f.id == fact).count(), 1);
    assert!(!candidates(&sim.world, A1).contains(&Action::Talk { to: A0, fact }));
    // The talk itself is something the listener knows of.
    assert!(!facts_about(&sim.world, A1, ActionKind::Talk).is_empty());
}

#[test]
fn telling_someone_who_left_fails() {
    let (mut sim, fact) = telling(true, |s| s.talk_minutes = 20);
    let belonging = sim.world.catalogue.need("belonging").unwrap().index();
    let before = sim.world.agents[0].needs.fill[belonging];
    let mut v = VecSink::default();
    sim.run_until(Minutes(60), &mut v);
    assert!(v.events.iter().any(|e| matches!(e.kind, EventKind::Finished(Action::Talk { .. }, Outcome::Failed))));
    assert!(!sim.world.agents[1].knowledge.iter().any(|f| f.id == fact));
    assert_eq!(sim.world.agents[0].needs.fill[belonging], before);
}

#[test]
fn knowledge_is_bounded() {
    let mut w = build_social_with(1, BrainKind::Random, |_, _, s| s.max_facts = 2).world;
    let mut rng = SimRng::seed_from_u64(1);
    let ids: Vec<FactId> = (0..3u64).map(|k| notice(&mut w, RoomId(0), A1, Some(A0), What::Did { actor: A1, action: WAIT, outcome: Outcome::Done, owner: None }, Minutes(k), &mut rng)).collect();
    assert_eq!(w.agents[0].knowledge.iter().map(|f| f.id).collect::<Vec<_>>(), vec![ids[1], ids[2]]);
    let shown = build_social_with(1, BrainKind::Random, |_, _, s| s.facts_shown = 1);
    let mut w = shown.world;
    for k in 0..3u64 {
        notice(&mut w, RoomId(0), A1, Some(A0), What::Did { actor: A1, action: WAIT, outcome: Outcome::Done, owner: None }, Minutes(k), &mut rng);
    }
    assert_eq!(observe(&w, A0).facts.iter().map(|f| f.at).collect::<Vec<_>>(), vec![Minutes(2)]);
}

#[test]
fn talking_and_giving_feed_belonging_by_regard() {
    let gain = |regard_of_0: f64, give: bool| {
        let (mut sim, fact) = telling(false, |_| {});
        let w = good(&sim.world.catalogue, "water");
        let act = if give { Action::Give { to: A1, good: w, qty: Qty::units(1) } } else { Action::Talk { to: A1, fact } };
        sim.set_brain(A0, AnyBrain::Stub(StubBrain { choice: Choice::Plan(vec![act, WAIT, WAIT, WAIT]), regard: regard_of_0, reply: Reply::Reject }));
        let belonging = sim.world.catalogue.need("belonging").unwrap().index();
        let before = (sim.world.agents[0].needs.fill[belonging], sim.world.agents[1].needs.fill[belonging]);
        // Agent 0 is in a wait until minute 30; its one talk or gift comes right after.
        sim.run_until(Minutes(50), &mut NullSink);
        (sim.world.agents[0].needs.fill[belonging] - before.0, sim.world.agents[1].needs.fill[belonging] - before.1)
    };
    for give in [false, true] {
        let (mine, theirs) = gain(1.0, give);
        assert!((mine - 0.1).abs() < 1e-9 && (theirs - 0.1).abs() < 1e-9, "{mine} {theirs}");
        assert!((gain(0.3, give).0 - 0.03).abs() < 1e-9);
        assert!((gain(7.0, give).0 - 0.1).abs() < 1e-9, "regard is clamped to 1");
        assert!((gain(-2.0, give).0).abs() < 1e-9);
    }
}

/// Agent 0 attacks agent 1 once, with agent 2 watching and agent 3 elsewhere.
fn after_an_attack(edit: impl FnOnce(&mut Settings)) -> Simulation {
    let mut sim = social_with_plans(&[(0, vec![Action::Attack { target: A1 }, WAIT, WAIT, WAIT])], |_, sc, s| {
        sc.agent_start[2] = at(1, 1);
        s.attack_hit_chance = 1.0;
        s.notice_chance_idle = 1.0;
        s.threat_wealth_gain = 0.0;
        edit(s);
    });
    sim.run_until(Minutes(5), &mut NullSink);
    sim
}

fn security(sim: &Simulation, a: AgentId) -> f64 {
    observe(&sim.world, a).needs[sim.world.catalogue.need("security").unwrap().index()]
}

#[test]
fn security_falls_with_what_one_suffered_and_heard() {
    let mut sim = after_an_attack(|_| {});
    assert!((security(&sim, A1) - 0.75).abs() < 1e-9, "the victim: {}", security(&sim, A1));
    assert!((security(&sim, A2) - 0.925).abs() < 1e-9, "a witness: {}", security(&sim, A2));
    assert_eq!(security(&sim, A3), 1.0, "someone who was not there");
    sim.world.now = Minutes(31 * DAY);
    for a in [A1, A2, A3] {
        assert_eq!(security(&sim, a), 1.0);
    }
    // A use of one's thing without a permit counts as an attack does.
    let take = take_plants(&sim.world);
    let robbed = run(&[(1, vec![take, WAIT])], 5, |_, _, s| s.threat_wealth_gain = 0.0);
    assert!((security(&robbed, A0) - 0.75).abs() < 1e-9);
    // The need holds nothing itself and costs no health.
    let n = robbed.world.catalogue.need("security").unwrap().index();
    assert_eq!(robbed.world.agents[0].needs.fill[n], 0.0);
    assert_eq!(robbed.world.agents[0].needs.first_empty(&robbed.world.catalogue), None);
}

#[test]
fn the_more_one_owns_the_less_safe_one_feels() {
    let mut sim = after_an_attack(|s| {
        s.threat_wealth_gain = 1.0;
        s.threat_wealth_units = 50.0;
    });
    let water = good(&sim.world.catalogue, "water");
    let owned = sim.world.owned_units(A1);
    sim.world.create(Place::Hands(A1), water, Qty::from_f64(25.0 - owned), Some(A1));
    assert!((security(&sim, A1) - 0.625).abs() < 1e-9, "{}", security(&sim, A1));
}

#[test]
fn watching_the_skilled_teaches_a_little() {
    let w0 = build_social(1, BrainKind::Random).world;
    let fetch = Action::GatherFrom { object: object_of(&w0, "tap"), good: good(&w0.catalogue, "water") };
    let mut sim = social_with_plans(&[(2, vec![fetch, WAIT]), (3, vec![Action::Observe { minutes: 240 }])], |_, _, s| {
        s.notice_chance_observing = 1.0;
        s.fail_chance_base = 0.0;
        s.fail_chance_min = 0.0;
    });
    sim.world.agents[2].skills.gather = 0.5;
    sim.run_until(Minutes(60), &mut NullSink);
    assert!((sim.world.agents[3].skills.gather - 0.002).abs() < 1e-12, "{}", sim.world.agents[3].skills.gather);
    // The less skilled teach nothing.
    let mut sim = social_with_plans(&[(2, vec![fetch, WAIT]), (3, vec![Action::Observe { minutes: 240 }])], |_, _, s| s.notice_chance_observing = 1.0);
    sim.world.agents[3].skills.gather = 0.9;
    sim.run_until(Minutes(60), &mut NullSink);
    assert_eq!(sim.world.agents[3].skills.gather, 0.9);
}

#[test]
fn the_observation_shows_who_is_here_and_what_they_carry() {
    let sim = run(&[(1, vec![Action::Rest { minutes: 60 }])], 5, |_, _, _| {});
    let obs = observe(&sim.world, A0);
    assert_eq!(obs.people.len(), 1);
    let other = &obs.people[0];
    assert_eq!((other.id, other.doing, other.health), (A1, Some(ActionKind::Rest), 1.0));
    assert_eq!(other.carrying[good(&sim.world.catalogue, "water").index()], Qty::units(2));
    assert!(observe(&sim.world, A2).people.iter().all(|p| p.id == A3));
}
